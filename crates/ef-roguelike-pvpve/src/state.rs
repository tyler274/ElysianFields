//! Authoritative headless state machine for PvPvE Trashy Raccoon betrayal raids.

use std::collections::BTreeMap;

use ef_mtg_rules::PlayerId;
use ef_roguelike_core::{NodeId, RunRng};
use serde::{Deserialize, Serialize};

use crate::actions::{PvPvEError, PvPvEEvent, RaccoonAction};
use crate::allegiance::{
    Allegiance, BETRAYAL_STINGER_CUE, BetrayalLobbyRule, BetrayalMode, BossStatus,
    DEFAULT_RACCOON_PERSONAL_HP, FALSE_ACCUSATION_CHAOS_DELTA, FALSE_ACCUSATION_COMPENSATION,
    PvPvEOutcome, TRUE_ACCUSATION_BOUNTY, UNMASK_SUSPICION_THRESHOLD,
};

const CONTRABAND_CURIO_POOL: [&str; 5] = [
    "rusted-trash-lid",
    "void-grease-vial",
    "bent-express-ticket",
    "rattling-can-charm",
    "tarnished-bounty-badge",
];

const CURIO_STASH_VALUE: u32 = 10;
const CURIO_PLANT_SUSPICION: u8 = 30;
const RUMMAGE_NODE_MIX: u64 = 0x9e37_79b9_7f4a_7c15;
const MAX_CURIO_ID_BYTES: usize = 128;

/// Maximum permitted raw JSON byte length for [`PvPvERaidState::from_snapshot_json`] (1 MiB).
pub const MAX_PVPVE_SNAPSHOT_BYTES: usize = 1024 * 1024;

/// Complete deterministic state for an experimental PvPvE betrayal raid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PvPvERaidState {
    /// Lobby rule governing whether betrayal is active and extraction/syndicate bounds.
    pub lobby_rule: BetrayalLobbyRule,
    /// Authoritative allegiance map keyed deterministically by seat ID.
    pub seats: BTreeMap<PlayerId, Allegiance>,
    /// Shared gold pool defended by Loyalists and targeted by covert skimming.
    pub shared_loot_gold: u32,
    /// Shared health pool representing the Loyalist squad.
    pub loyalist_squad_hp: u32,
    /// Negative curios secretly planted onto `(victim, curio_id)`.
    pub planted_curios: Vec<(PlayerId, String)>,
    /// Ordered history of presentation cues emitted during the raid.
    pub emitted_cues: Vec<String>,
    /// Table disruption score incremented by false accusations and overt chaos.
    pub chaos_meter: u32,
    /// Cumulative compensation gold awarded following false accusations.
    pub table_compensation_paid: u32,
    /// Monotonic identifier allocated to each newly formed Trash Syndicate.
    pub next_syndicate_id: u8,
    /// Recorded winners once a Dumpster Escape Pod extraction succeeds.
    pub extraction_winners: Option<Vec<PlayerId>>,
}

impl PvPvERaidState {
    /// Creates a new raid where every seat starts as a faithful [`Allegiance::Loyalist`].
    #[must_use]
    pub fn new(
        lobby_rule: BetrayalLobbyRule,
        seat_ids: impl IntoIterator<Item = PlayerId>,
        shared_loot_gold: u32,
        loyalist_squad_hp: u32,
    ) -> Self {
        let mut seats = BTreeMap::new();
        for seat in seat_ids {
            seats.insert(seat, Allegiance::Loyalist);
        }
        Self {
            lobby_rule,
            seats,
            shared_loot_gold,
            loyalist_squad_hp,
            planted_curios: Vec::new(),
            emitted_cues: Vec::new(),
            chaos_meter: 0,
            table_compensation_paid: 0,
            next_syndicate_id: 1,
            extraction_winners: None,
        }
    }

    /// Returns all seats currently inside the public Loyalist pool (including covert raccoons).
    #[must_use]
    pub fn loyalist_seats(&self) -> Vec<PlayerId> {
        self.seats
            .iter()
            .filter_map(|(&player, allegiance)| match allegiance {
                Allegiance::Loyalist | Allegiance::CovertRaccoon { .. } => Some(player),
                Allegiance::OvertRaccoon { .. } | Allegiance::RaccoonSyndicate { .. } => None,
            })
            .collect()
    }

    /// Returns all publicly exposed raccoons (`OvertRaccoon` and `RaccoonSyndicate`).
    #[must_use]
    pub fn raccoon_seats(&self) -> Vec<PlayerId> {
        self.seats
            .iter()
            .filter_map(|(&player, allegiance)| match allegiance {
                Allegiance::OvertRaccoon { .. } | Allegiance::RaccoonSyndicate { .. } => {
                    Some(player)
                }
                Allegiance::Loyalist | Allegiance::CovertRaccoon { .. } => None,
            })
            .collect()
    }

    /// Returns `true` when `attacker` may legally target `defender` for PvP effects.
    ///
    /// Rules:
    /// - Self-targeting and unknown seats return `false`.
    /// - Loyalist-aligned seats (including covert raccoons) cannot PvP-target each other.
    /// - Members sharing the same `RaccoonSyndicate` `syndicate_id` cannot target each other.
    /// - Loyalist <-> overt raccoon/syndicate, rival solo raccoons, and distinct syndicates return `true`.
    #[must_use]
    pub fn can_target_pvp(&self, attacker: PlayerId, defender: PlayerId) -> bool {
        if attacker == defender {
            return false;
        }
        let (Some(att), Some(def)) = (self.seats.get(&attacker), self.seats.get(&defender)) else {
            return false;
        };
        match (att, def) {
            (
                Allegiance::Loyalist | Allegiance::CovertRaccoon { .. },
                Allegiance::Loyalist | Allegiance::CovertRaccoon { .. },
            ) => false,
            (
                Allegiance::RaccoonSyndicate {
                    syndicate_id: a_id, ..
                },
                Allegiance::RaccoonSyndicate {
                    syndicate_id: b_id, ..
                },
            ) => a_id != b_id,
            (
                Allegiance::Loyalist
                | Allegiance::CovertRaccoon { .. }
                | Allegiance::OvertRaccoon { .. }
                | Allegiance::RaccoonSyndicate { .. },
                Allegiance::Loyalist
                | Allegiance::CovertRaccoon { .. }
                | Allegiance::OvertRaccoon { .. }
                | Allegiance::RaccoonSyndicate { .. },
            ) => true,
        }
    }

    /// Evaluates whether the raid is ongoing or has reached a terminal outcome.
    #[must_use]
    pub fn evaluate_outcome(&self, boss_status: BossStatus) -> PvPvEOutcome {
        if let Some(winners) = &self.extraction_winners
            && !winners.is_empty()
        {
            return PvPvEOutcome::RaccoonHeistVictory {
                winners: winners.clone(),
            };
        }
        if self.loyalist_squad_hp == 0 {
            return PvPvEOutcome::BossWipeDefeat;
        }
        match boss_status {
            BossStatus::Defeated => PvPvEOutcome::LoyalistVictory,
            BossStatus::Alive => PvPvEOutcome::Ongoing,
        }
    }

    /// Applies one player action atomically and returns the resulting deterministic events.
    pub fn apply_action(
        &mut self,
        actor: PlayerId,
        action: RaccoonAction,
    ) -> Result<Vec<PvPvEEvent>, PvPvEError> {
        let (extraction_stash_target, max_syndicate_size) = match self.lobby_rule {
            BetrayalLobbyRule::PureCoOpOnly => return Err(PvPvEError::BetrayalDisabled),
            BetrayalLobbyRule::PvPvEBetrayalEnabled {
                extraction_stash_target,
                max_syndicate_size,
            } => (extraction_stash_target, max_syndicate_size),
        };

        self.require_seat(actor)?;

        match action {
            RaccoonAction::EnterCovertRaccoon => self.handle_enter_covert(actor),
            RaccoonAction::RummageTrashcan { node_id, seed_roll } => {
                self.handle_rummage(actor, node_id, seed_roll)
            }
            RaccoonAction::SkimSharedLoot { amount } => self.handle_skim_loot(actor, amount),
            RaccoonAction::SlipNegativeCurio { victim, curio_id } => {
                self.handle_slip_curio(actor, victim, curio_id)
            }
            RaccoonAction::TriggerOvertBetrayal { mode } => self.handle_overt_betrayal(actor, mode),
            RaccoonAction::AcceptSyndicate { inviter } => {
                self.handle_accept_syndicate(actor, inviter, max_syndicate_size)
            }
            RaccoonAction::AccuseSeat { suspect } => self.handle_accuse(actor, suspect),
            RaccoonAction::AttemptDumpsterExtraction => {
                self.handle_extraction(actor, extraction_stash_target)
            }
        }
    }

    /// Serializes the full authoritative raid state to deterministic JSON.
    pub fn to_snapshot_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// Restores an authoritative raid state from a JSON snapshot.
    pub fn from_snapshot_json(json: &str) -> Result<Self, serde_json::Error> {
        if json.len() > MAX_PVPVE_SNAPSHOT_BYTES {
            return Err(serde::de::Error::custom(format!(
                "PvPvE snapshot byte length {} exceeds limit {MAX_PVPVE_SNAPSHOT_BYTES}",
                json.len()
            )));
        }
        serde_json::from_str(json)
    }

    fn require_seat(&self, seat: PlayerId) -> Result<(), PvPvEError> {
        if self.seats.contains_key(&seat) {
            Ok(())
        } else {
            Err(PvPvEError::UnknownSeat(seat))
        }
    }

    fn emit_betrayal_stinger(&mut self, events: &mut Vec<PvPvEEvent>) {
        self.emitted_cues.push(BETRAYAL_STINGER_CUE.to_owned());
        events.push(PvPvEEvent::Stage3dCue {
            cue_id: BETRAYAL_STINGER_CUE.to_owned(),
        });
    }

    fn compute_initial_personal_hp(&self) -> u32 {
        self.loyalist_squad_hp.clamp(1, DEFAULT_RACCOON_PERSONAL_HP)
    }

    fn compute_stash_and_bounty(stolen_gold: u32, contraband_count: usize) -> (u32, u32) {
        let curio_bonus = u32::try_from(contraband_count)
            .map_or(u32::MAX, |n| n.saturating_mul(CURIO_STASH_VALUE));
        let stash_value = stolen_gold.saturating_add(curio_bonus);
        let bounty_gold = (stash_value / 2).max(TRUE_ACCUSATION_BOUNTY);
        (stash_value, bounty_gold)
    }

    fn unmask_covert_seat(
        &mut self,
        player: PlayerId,
        by_accuser: Option<PlayerId>,
        events: &mut Vec<PvPvEEvent>,
    ) {
        let (stolen_gold, contraband_count) = match self.seats.get(&player) {
            Some(Allegiance::CovertRaccoon {
                stolen_gold,
                contraband_curios,
                ..
            }) => (*stolen_gold, contraband_curios.len()),
            _ => return,
        };
        let (stash_value, bounty_gold) =
            Self::compute_stash_and_bounty(stolen_gold, contraband_count);
        let personal_hp = self.compute_initial_personal_hp();
        self.seats.insert(
            player,
            Allegiance::OvertRaccoon {
                personal_hp,
                bounty_gold,
                stash_value,
                mode: BetrayalMode::SoloHeist,
            },
        );
        events.push(PvPvEEvent::RaccoonUnmasked {
            player,
            by_accuser,
            mode: BetrayalMode::SoloHeist,
            bounty_gold,
        });
        self.emit_betrayal_stinger(events);
    }

    fn handle_enter_covert(&mut self, actor: PlayerId) -> Result<Vec<PvPvEEvent>, PvPvEError> {
        match self.seats.get(&actor) {
            Some(Allegiance::Loyalist) => {
                self.seats.insert(
                    actor,
                    Allegiance::CovertRaccoon {
                        suspicion: 0,
                        stolen_gold: 0,
                        contraband_curios: Vec::new(),
                    },
                );
                Ok(vec![PvPvEEvent::EnteredCovert { player: actor }])
            }
            _ => Err(PvPvEError::InvalidTransition {
                player: actor,
                action: "enter_covert_raccoon",
            }),
        }
    }

    fn handle_rummage(
        &mut self,
        actor: PlayerId,
        node_id: NodeId,
        seed_roll: u64,
    ) -> Result<Vec<PvPvEEvent>, PvPvEError> {
        let mixed_seed = seed_roll ^ u64::from(node_id.0).wrapping_mul(RUMMAGE_NODE_MIX);
        let mut rng = RunRng::new(mixed_seed);
        let gold_found = 10 + u32::try_from(rng.next_u64() % 21).unwrap_or(0);
        let curio_found = if rng.next_u64().is_multiple_of(2) {
            let idx = rng.gen_range(CONTRABAND_CURIO_POOL.len());
            Some(CONTRABAND_CURIO_POOL[idx].to_owned())
        } else {
            None
        };

        let mut events = Vec::new();
        match self.seats.get_mut(&actor) {
            Some(Allegiance::CovertRaccoon {
                suspicion,
                stolen_gold,
                contraband_curios,
            }) => {
                let suspicion_delta = 20 + u8::try_from(rng.next_u64() % 16).unwrap_or(0);
                *suspicion = suspicion.saturating_add(suspicion_delta);
                *stolen_gold = stolen_gold.saturating_add(gold_found);
                if let Some(curio) = &curio_found {
                    contraband_curios.push(curio.clone());
                }
                let new_suspicion = *suspicion;
                events.push(PvPvEEvent::TrashcanRummaged {
                    player: actor,
                    node_id,
                    gold_found,
                    curio_found,
                    suspicion_delta,
                    new_suspicion,
                });
                if new_suspicion >= UNMASK_SUSPICION_THRESHOLD {
                    self.unmask_covert_seat(actor, None, &mut events);
                }
                Ok(events)
            }
            Some(Allegiance::OvertRaccoon { stash_value, .. })
            | Some(Allegiance::RaccoonSyndicate { stash_value, .. }) => {
                let curio_bonus = if curio_found.is_some() {
                    CURIO_STASH_VALUE
                } else {
                    0
                };
                *stash_value = stash_value
                    .saturating_add(gold_found)
                    .saturating_add(curio_bonus);
                events.push(PvPvEEvent::TrashcanRummaged {
                    player: actor,
                    node_id,
                    gold_found,
                    curio_found,
                    suspicion_delta: 0,
                    new_suspicion: 0,
                });
                Ok(events)
            }
            _ => Err(PvPvEError::InvalidTransition {
                player: actor,
                action: "rummage_trashcan",
            }),
        }
    }

    fn handle_skim_loot(
        &mut self,
        actor: PlayerId,
        amount: u32,
    ) -> Result<Vec<PvPvEEvent>, PvPvEError> {
        if amount == 0 {
            return Err(PvPvEError::InvalidTransition {
                player: actor,
                action: "skim_shared_loot",
            });
        }
        if !matches!(
            self.seats.get(&actor),
            Some(Allegiance::CovertRaccoon { .. })
        ) {
            return Err(PvPvEError::InvalidTransition {
                player: actor,
                action: "skim_shared_loot",
            });
        }
        if amount > self.shared_loot_gold {
            return Err(PvPvEError::InsufficientSharedLoot {
                requested: amount,
                available: self.shared_loot_gold,
            });
        }

        self.shared_loot_gold -= amount;
        let suspicion_delta = u8::try_from((amount / 2).clamp(10, 100)).unwrap_or(100);
        let mut events = Vec::new();
        let new_suspicion = match self.seats.get_mut(&actor) {
            Some(Allegiance::CovertRaccoon {
                suspicion,
                stolen_gold,
                ..
            }) => {
                *stolen_gold = stolen_gold.saturating_add(amount);
                *suspicion = suspicion.saturating_add(suspicion_delta);
                *suspicion
            }
            _ => return Ok(events),
        };
        events.push(PvPvEEvent::SharedLootSkimmed {
            player: actor,
            amount,
            suspicion_delta,
            new_suspicion,
        });
        if new_suspicion >= UNMASK_SUSPICION_THRESHOLD {
            self.unmask_covert_seat(actor, None, &mut events);
        }
        Ok(events)
    }

    fn handle_slip_curio(
        &mut self,
        actor: PlayerId,
        victim: PlayerId,
        curio_id: String,
    ) -> Result<Vec<PvPvEEvent>, PvPvEError> {
        self.require_seat(victim)?;
        if !matches!(
            self.seats.get(&actor),
            Some(Allegiance::CovertRaccoon { .. })
        ) {
            return Err(PvPvEError::InvalidTransition {
                player: actor,
                action: "slip_negative_curio",
            });
        }
        if actor == victim {
            return Err(PvPvEError::CannotTargetSameFaction {
                actor,
                target: victim,
            });
        }
        if curio_id.trim().is_empty()
            || curio_id.len() > MAX_CURIO_ID_BYTES
            || curio_id
                .chars()
                .any(ef_core::spoiler_norm::is_control_or_invisible_char)
        {
            return Err(PvPvEError::InvalidTransition {
                player: actor,
                action: "slip_negative_curio",
            });
        }

        let mut events = Vec::new();
        let new_suspicion = match self.seats.get_mut(&actor) {
            Some(Allegiance::CovertRaccoon {
                suspicion,
                contraband_curios,
                ..
            }) => {
                if let Some(pos) = contraband_curios.iter().position(|c| c == &curio_id) {
                    contraband_curios.remove(pos);
                }
                *suspicion = suspicion.saturating_add(CURIO_PLANT_SUSPICION);
                *suspicion
            }
            _ => return Ok(events),
        };
        self.planted_curios.push((victim, curio_id.clone()));
        events.push(PvPvEEvent::NegativeCurioPlanted {
            actor,
            victim,
            curio_id,
            suspicion_delta: CURIO_PLANT_SUSPICION,
            new_suspicion,
        });
        if new_suspicion >= UNMASK_SUSPICION_THRESHOLD {
            self.unmask_covert_seat(actor, None, &mut events);
        }
        Ok(events)
    }

    fn handle_overt_betrayal(
        &mut self,
        actor: PlayerId,
        mode: BetrayalMode,
    ) -> Result<Vec<PvPvEEvent>, PvPvEError> {
        let (stolen_gold, contraband_count) = match self.seats.get(&actor) {
            Some(Allegiance::Loyalist) => (0, 0),
            Some(Allegiance::CovertRaccoon {
                stolen_gold,
                contraband_curios,
                ..
            }) => (*stolen_gold, contraband_curios.len()),
            _ => {
                return Err(PvPvEError::InvalidTransition {
                    player: actor,
                    action: "trigger_overt_betrayal",
                });
            }
        };

        let (stash_value, bounty_gold) =
            Self::compute_stash_and_bounty(stolen_gold, contraband_count);
        let personal_hp = self.compute_initial_personal_hp();
        self.seats.insert(
            actor,
            Allegiance::OvertRaccoon {
                personal_hp,
                bounty_gold,
                stash_value,
                mode,
            },
        );

        let mut events = vec![PvPvEEvent::OvertBetrayalTriggered {
            player: actor,
            mode,
            personal_hp,
            bounty_gold,
            stash_value,
        }];
        self.emit_betrayal_stinger(&mut events);
        Ok(events)
    }

    fn handle_accept_syndicate(
        &mut self,
        actor: PlayerId,
        inviter: PlayerId,
        max_syndicate_size: usize,
    ) -> Result<Vec<PvPvEEvent>, PvPvEError> {
        self.require_seat(inviter)?;
        if actor == inviter {
            return Err(PvPvEError::InvalidTransition {
                player: actor,
                action: "accept_syndicate",
            });
        }

        let (actor_was_overt, actor_hp, actor_bounty, actor_stash) = match self.seats.get(&actor) {
            Some(Allegiance::Loyalist) => {
                let (stash, bounty) = Self::compute_stash_and_bounty(0, 0);
                (false, self.compute_initial_personal_hp(), bounty, stash)
            }
            Some(Allegiance::CovertRaccoon {
                stolen_gold,
                contraband_curios,
                ..
            }) => {
                let (stash, bounty) =
                    Self::compute_stash_and_bounty(*stolen_gold, contraband_curios.len());
                (false, self.compute_initial_personal_hp(), bounty, stash)
            }
            Some(Allegiance::OvertRaccoon {
                personal_hp,
                bounty_gold,
                stash_value,
                ..
            }) => (true, *personal_hp, *bounty_gold, *stash_value),
            _ => {
                return Err(PvPvEError::InvalidTransition {
                    player: actor,
                    action: "accept_syndicate",
                });
            }
        };

        let syndicate_id = match self.seats.get(&inviter) {
            Some(Allegiance::RaccoonSyndicate { syndicate_id, .. }) => {
                let current_size = self
                    .seats
                    .values()
                    .filter(|allegiance| {
                        matches!(
                            allegiance,
                            Allegiance::RaccoonSyndicate {
                                syndicate_id: id, ..
                            } if id == syndicate_id
                        )
                    })
                    .count();
                if current_size >= max_syndicate_size {
                    return Err(PvPvEError::SyndicateFull {
                        syndicate_id: *syndicate_id,
                        max_size: max_syndicate_size,
                    });
                }
                *syndicate_id
            }
            Some(Allegiance::OvertRaccoon {
                mode: BetrayalMode::FormTrashSyndicate,
                personal_hp,
                bounty_gold,
                stash_value,
            }) => {
                let mut new_id = self.next_syndicate_id.max(1);
                if max_syndicate_size < 2 {
                    return Err(PvPvEError::SyndicateFull {
                        syndicate_id: new_id,
                        max_size: max_syndicate_size,
                    });
                }
                let mut attempts = 0usize;
                while self.seats.values().any(|allegiance| {
                    matches!(
                        allegiance,
                        Allegiance::RaccoonSyndicate {
                            syndicate_id, ..
                        } if *syndicate_id == new_id
                    )
                }) {
                    if attempts >= usize::from(u8::MAX) {
                        return Err(PvPvEError::SyndicateFull {
                            syndicate_id: new_id,
                            max_size: max_syndicate_size,
                        });
                    }
                    new_id = if new_id == u8::MAX { 1 } else { new_id + 1 };
                    attempts = attempts.saturating_add(1);
                }
                let inviter_hp = *personal_hp;
                let inviter_bounty = *bounty_gold;
                let inviter_stash = *stash_value;
                self.next_syndicate_id = if new_id == u8::MAX { 1 } else { new_id + 1 };
                self.seats.insert(
                    inviter,
                    Allegiance::RaccoonSyndicate {
                        syndicate_id: new_id,
                        personal_hp: inviter_hp,
                        bounty_gold: inviter_bounty,
                        stash_value: inviter_stash,
                    },
                );
                new_id
            }
            _ => {
                return Err(PvPvEError::InvalidTransition {
                    player: actor,
                    action: "accept_syndicate",
                });
            }
        };

        self.seats.insert(
            actor,
            Allegiance::RaccoonSyndicate {
                syndicate_id,
                personal_hp: actor_hp,
                bounty_gold: actor_bounty,
                stash_value: actor_stash,
            },
        );

        let mut events = vec![PvPvEEvent::SyndicateFormedOrJoined {
            syndicate_id,
            inviter,
            member: actor,
        }];
        if !actor_was_overt {
            self.emit_betrayal_stinger(&mut events);
        }
        Ok(events)
    }

    fn handle_accuse(
        &mut self,
        actor: PlayerId,
        suspect: PlayerId,
    ) -> Result<Vec<PvPvEEvent>, PvPvEError> {
        self.require_seat(suspect)?;
        if actor == suspect {
            return Err(PvPvEError::SelfAccusation(actor));
        }
        if !matches!(
            self.seats.get(&actor),
            Some(Allegiance::Loyalist | Allegiance::CovertRaccoon { .. })
        ) {
            return Err(PvPvEError::InvalidTransition {
                player: actor,
                action: "accuse_seat",
            });
        }

        match self.seats.get(&suspect) {
            Some(Allegiance::CovertRaccoon { .. }) => {
                let mut events = Vec::new();
                self.unmask_covert_seat(suspect, Some(actor), &mut events);
                self.shared_loot_gold =
                    self.shared_loot_gold.saturating_add(TRUE_ACCUSATION_BOUNTY);
                events.push(PvPvEEvent::TrueAccusationRewarded {
                    accuser: actor,
                    suspect,
                    bounty_awarded: TRUE_ACCUSATION_BOUNTY,
                });
                Ok(events)
            }
            Some(Allegiance::Loyalist) => {
                self.table_compensation_paid = self
                    .table_compensation_paid
                    .saturating_add(FALSE_ACCUSATION_COMPENSATION);
                self.shared_loot_gold = self
                    .shared_loot_gold
                    .saturating_add(FALSE_ACCUSATION_COMPENSATION);
                self.chaos_meter = self
                    .chaos_meter
                    .saturating_add(FALSE_ACCUSATION_CHAOS_DELTA);
                Ok(vec![PvPvEEvent::FalseAccusationPenalized {
                    accuser: actor,
                    suspect,
                    compensation_paid: FALSE_ACCUSATION_COMPENSATION,
                    chaos_delta: FALSE_ACCUSATION_CHAOS_DELTA,
                }])
            }
            _ => Err(PvPvEError::InvalidTransition {
                player: actor,
                action: "accuse_seat",
            }),
        }
    }

    fn handle_extraction(
        &mut self,
        actor: PlayerId,
        extraction_stash_target: u32,
    ) -> Result<Vec<PvPvEEvent>, PvPvEError> {
        if self.extraction_winners.is_some() {
            return Err(PvPvEError::InvalidTransition {
                player: actor,
                action: "attempt_dumpster_extraction",
            });
        }
        let (winners, stash_value) = match self.seats.get(&actor) {
            Some(Allegiance::OvertRaccoon { stash_value, .. }) => (vec![actor], *stash_value),
            Some(Allegiance::RaccoonSyndicate { syndicate_id, .. }) => {
                let mut members = Vec::new();
                let mut total_stash = 0u32;
                for (&player, allegiance) in &self.seats {
                    if let Allegiance::RaccoonSyndicate {
                        syndicate_id: id,
                        stash_value,
                        ..
                    } = allegiance
                        && id == syndicate_id
                    {
                        members.push(player);
                        total_stash = total_stash.saturating_add(*stash_value);
                    }
                }
                (members, total_stash)
            }
            _ => {
                return Err(PvPvEError::InvalidTransition {
                    player: actor,
                    action: "attempt_dumpster_extraction",
                });
            }
        };

        if stash_value < extraction_stash_target {
            return Err(PvPvEError::InsufficientStash {
                current: stash_value,
                required: extraction_stash_target,
            });
        }

        self.extraction_winners = Some(winners.clone());
        Ok(vec![PvPvEEvent::DumpsterExtractionSucceeded {
            winners,
            stash_value,
        }])
    }
}
