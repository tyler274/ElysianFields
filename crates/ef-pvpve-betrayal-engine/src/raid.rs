//! 2-4 player co-op raid session, shared boss HP pool, team economy, and win-condition evaluator.

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_lobby::CommanderRoom;
use ef_currency_wars::{ArchenemyBossPlan, CoOpRaidLedger, CurrencyError};
use ef_mtg_rules::PlayerId;
use ef_roguelike_pvpve::{Allegiance, BetrayalLobbyRule, BetrayalMode, PvPvERaidState};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::betrayal::{BetrayalPlan, MAX_LOOT_HEIST_PCT, MIN_LOOT_HEIST_PCT};

/// Minimum number of seated players required for a PvPvE co-op raid.
pub const MIN_RAID_SEATS: usize = 2;

/// Maximum number of seated players permitted in a PvPvE co-op raid.
pub const MAX_RAID_SEATS: usize = 4;

/// Default personal HP assigned to each raid seat.
pub const DEFAULT_SEAT_HP: i32 = 40;

/// Default personal starting gold for each raid seat.
pub const DEFAULT_SEAT_STARTING_GOLD: u32 = 50;

/// Default unscaled base HP for the shared raid boss.
pub const DEFAULT_BASE_BOSS_HP: u32 = 120;

/// Default unscaled base break toughness passed to the Currency Wars boss scaler.
pub const DEFAULT_BASE_BOSS_TOUGHNESS: u32 = 60;

/// Default shared team vault gold at raid start.
pub const DEFAULT_INITIAL_TEAM_VAULT: u32 = 100;

/// Default astral shard reward pool contributed per seated player.
pub const DEFAULT_SHARD_POOL_PER_SEAT: u32 = 25;

/// Lifecycle phase of a 2-4 player PvPvE betrayal raid session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaidPhase {
    /// Pre-combat staging phase where players prepare decks and contribute to the vault.
    Lobby,
    /// Cooperative boss encounter with friendly fire disabled.
    CoOpBossFight,
    /// A Trashy Raccoon has sprung the betrayal gambit; raid is now 1vN.
    BetrayalRevealed1v3,
    /// Loyal survivors defeated the raid boss while standing.
    SurvivorsWin,
    /// The Arch-Raccoon eliminated all loyal survivors (or outlasted them as the boss fell).
    ArchRaccoonWins,
    /// The raid boss wiped the table with zero loyal survivors (and no victorious betrayer).
    BossWins,
}

impl RaidPhase {
    /// Returns `true` when the raid has reached an absorbing end state.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::SurvivorsWin | Self::ArchRaccoonWins | Self::BossWins
        )
    }

    /// Returns `true` when combat actions are legal.
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(self, Self::CoOpBossFight | Self::BetrayalRevealed1v3)
    }
}

/// Authoritative per-seat combat and economy state inside a [`PvPvERaidSession`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaidSeatState {
    /// Unique identifier for the seated player.
    pub player_id: PlayerId,
    /// Whether this seat has triggered an overt Trashy Raccoon betrayal.
    pub is_betrayer: bool,
    /// Player's personal gold stash outside the shared team vault.
    pub personal_gold: u32,
    /// Active bounty gold placed on this seat's head (non-zero for an unkilled betrayer).
    pub bounty_value: u32,
    /// Current personal HP (clamped at `0` when eliminated).
    pub hp: i32,
    /// Whether this seat is still active in combat.
    pub alive: bool,
    /// Cumulative damage dealt by this seat to the shared raid boss.
    pub damage_dealt_to_boss: u32,
}

/// Target of a resolved damage action during a raid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DamageTarget {
    /// The shared planar raid boss.
    Boss,
    /// Another seated player (only legal during `BetrayalRevealed1v3`).
    Seat(PlayerId),
}

/// Structured result emitted after applying damage to the boss or a rival seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DamageOutcome {
    /// Player who initiated the attack, or `None` for boss-initiated damage.
    pub attacker: Option<PlayerId>,
    /// Entity struck by the damage.
    pub target: DamageTarget,
    /// Positive damage amount actually deducted.
    pub applied_damage: u32,
    /// Remaining HP on the target after resolution (`<= 0` for defeated boss, `0` for defeated seat).
    pub target_remaining_hp: i32,
    /// Whether this strike defeated/eliminated the target.
    pub target_defeated: bool,
    /// Session phase immediately after win-condition evaluation.
    pub phase_after: RaidPhase,
    /// Player awarded the betrayer's bounty pool on this strike, if any.
    pub bounty_claimed_by: Option<PlayerId>,
    /// Bounty gold transferred out of escrow on this strike.
    pub bounty_gold_claimed: u32,
}

/// Stored secret betrayal contract awaiting token-verified activation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretPlanEntry {
    /// Public plan parameters (revealed when triggered).
    pub plan: BetrayalPlan,
    /// Expected secret token required to activate the betrayal.
    pub secret_token: String,
    /// Whether this contract has already been executed.
    pub consumed: bool,
}

/// Typed failures emitted by raid session, betrayal, and settlement operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RaidError {
    /// Seat count must be within `2..=4`.
    #[error("invalid raid seat count {count}; expected {MIN_RAID_SEATS}..={MAX_RAID_SEATS}")]
    InvalidSeatCount {
        /// Supplied seat count.
        count: usize,
    },
    /// Duplicate seat ID supplied when constructing a raid session.
    #[error("duplicate raid seat {player_id}")]
    DuplicateSeat {
        /// Duplicated player identifier.
        player_id: PlayerId,
    },
    /// Referenced player ID is not seated in this session.
    #[error("unknown raid seat {player_id}")]
    UnknownSeat {
        /// Missing player identifier.
        player_id: PlayerId,
    },
    /// Action attempted in an incompatible lifecycle phase.
    #[error("invalid raid phase {actual:?}; expected {expected}")]
    InvalidPhase {
        /// Description of expected phase(s).
        expected: &'static str,
        /// Actual phase of the session.
        actual: RaidPhase,
    },
    /// Seat lacks enough personal gold for the requested vault contribution.
    #[error("seat {player_id} lacks gold: requested {requested}, available {available}")]
    InsufficientGold {
        /// Seat attempting the transfer.
        player_id: PlayerId,
        /// Requested gold amount.
        requested: u32,
        /// Available personal gold.
        available: u32,
    },
    /// Dead/eliminated seat attempted an action or was targeted illegally.
    #[error("seat {player_id} is eliminated")]
    PlayerEliminated {
        /// Eliminated player identifier.
        player_id: PlayerId,
    },
    /// Zero amount supplied where a strictly positive value is required.
    #[error("{action} requires a non-zero amount")]
    ZeroAmount {
        /// Action label.
        action: &'static str,
    },
    /// Friendly fire between allied loyalists is prohibited.
    #[error("friendly fire disabled: seat {attacker} cannot attack allied seat {target}")]
    FriendlyFireDisabled {
        /// Attacking loyalist seat.
        attacker: PlayerId,
        /// Allied target seat.
        target: PlayerId,
    },
    /// Player attempted to target an invalid entity (e.g., self-attack).
    #[error("invalid target from seat {attacker} to {target}: {reason}")]
    InvalidTarget {
        /// Attacking seat.
        attacker: PlayerId,
        /// Target seat.
        target: PlayerId,
        /// Human-readable reason.
        reason: &'static str,
    },
    /// Lobby rule forbids betrayal gambits (`PureCoOpOnly`).
    #[error("betrayal is disabled in PureCoOpOnly raids")]
    BetrayalDisabled,
    /// Player attempted to arm or execute a betrayal more than once.
    #[error("seat {player_id} cannot trigger betrayal more than once")]
    DoubleBetrayal {
        /// Offending player identifier.
        player_id: PlayerId,
    },
    /// Another seat has already revealed a 1vN Arch-Raccoon betrayal.
    #[error("betrayal is already active for seat {active_betrayer}")]
    BetrayalAlreadyActive {
        /// Seat currently holding the Arch-Raccoon role.
        active_betrayer: PlayerId,
    },
    /// Betrayal attempted without a pre-armed secret plan.
    #[error("seat {player_id} has no armed betrayal plan")]
    NoBetrayalPlan {
        /// Player identifier lacking a plan.
        player_id: PlayerId,
    },
    /// Secret token did not match the armed plan or was empty.
    #[error("invalid secret betrayal token for seat {player_id}")]
    InvalidSecretToken {
        /// Player identifier submitting the bad token.
        player_id: PlayerId,
    },
    /// Vault heist percentage fell outside the allowed `35..=60` range.
    #[error("invalid loot heist pct {pct}; expected {MIN_LOOT_HEIST_PCT}..={MAX_LOOT_HEIST_PCT}")]
    InvalidLootHeistPct {
        /// Invalid percentage supplied.
        pct: u8,
    },
    /// Operation rejected because the raid has already reached a terminal phase.
    #[error("raid already terminated in phase {phase:?}")]
    RaidAlreadyTerminated {
        /// Terminal phase.
        phase: RaidPhase,
    },
    /// Payout settlement requested before the raid reached a terminal phase.
    #[error("cannot settle raid while in non-terminal phase {phase:?}")]
    RaidNotTerminal {
        /// Current non-terminal phase.
        phase: RaidPhase,
    },
    /// Economy conservation check failed during settlement.
    #[error("economy conservation violation for {resource}: expected {expected}, actual {actual}")]
    EconomyConservationViolation {
        /// Resource name (`"gold"` or `"shards"`).
        resource: &'static str,
        /// Expected total pool.
        expected: u64,
        /// Computed distributed + unallocated total.
        actual: u64,
    },
    /// Underlying Currency Wars raid ledger failed to initialize boss scaling.
    #[error("failed to initialize boss scaling: {reason}")]
    BossScalingFailed {
        /// Diagnostic message from the raid ledger.
        reason: String,
    },
}

/// Authoritative coordinator for a 2-4 player Co-Op / 1vN Trashy Raccoon betrayal raid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PvPvERaidSession {
    /// Stable identifier for this raid session.
    pub session_id: String,
    /// Current lifecycle phase.
    pub phase: RaidPhase,
    /// Lobby-level opt-in rule controlling whether betrayal is allowed.
    pub lobby_rule: BetrayalLobbyRule,
    /// Deterministic map of seated players keyed by `PlayerId`.
    pub seats: BTreeMap<PlayerId, RaidSeatState>,
    /// Display name of the shared raid boss.
    pub boss_name: String,
    /// Scaled maximum boss HP computed via `ef_currency_wars::CoOpRaidLedger`.
    pub boss_max_hp: u32,
    /// Current remaining boss HP.
    pub boss_hp: i32,
    /// Full Currency Wars boss scaling blueprint.
    pub boss_plan: ArchenemyBossPlan,
    /// Shared team vault gold defended by loyalists and targeted by betrayal heist.
    pub team_vault_gold: u32,
    /// Bounty gold currently held in escrow for an active betrayer's head.
    pub bounty_escrow_gold: u32,
    /// Total gold pool present at session initialization (conserved across all transitions).
    pub initial_total_gold: u32,
    /// Total astral shard reward pool allocated at initialization (conserved at settlement).
    pub initial_total_shards: u32,
    /// Seat currently holding the revealed Arch-Raccoon role, if any.
    pub active_betrayer: Option<PlayerId>,
    /// Loyal seat that landed the killing blow on the Arch-Raccoon, if any.
    pub betrayer_killer: Option<PlayerId>,
    /// Secret betrayal plans keyed by player ID.
    pub secret_plans: BTreeMap<PlayerId, SecretPlanEntry>,
    /// Ordered history of emitted audio/stage announcement cues.
    pub emitted_cues: Vec<String>,
}

impl PvPvERaidSession {
    /// Constructs a new raid session enforcing `2..=4` unique seats and scaling the boss.
    pub fn new(
        session_id: impl Into<String>,
        seat_ids: Vec<PlayerId>,
        lobby_rule: BetrayalLobbyRule,
        boss_name: impl Into<String>,
        base_boss_hp: u32,
        starting_gold: u32,
        initial_team_vault: u32,
    ) -> Result<Self, RaidError> {
        let count = seat_ids.len();
        if !(MIN_RAID_SEATS..=MAX_RAID_SEATS).contains(&count) {
            return Err(RaidError::InvalidSeatCount { count });
        }

        let mut seen = BTreeSet::new();
        let mut seats = BTreeMap::new();
        for player_id in &seat_ids {
            if !seen.insert(*player_id) {
                return Err(RaidError::DuplicateSeat {
                    player_id: *player_id,
                });
            }
            seats.insert(
                *player_id,
                RaidSeatState {
                    player_id: *player_id,
                    is_betrayer: false,
                    personal_gold: starting_gold,
                    bounty_value: 0,
                    hp: DEFAULT_SEAT_HP,
                    alive: true,
                    damage_dealt_to_boss: 0,
                },
            );
        }

        let boss_name_str = boss_name.into();
        let boss_plan = CoOpRaidLedger::new(seat_ids, starting_gold, 0)
            .map_err(|currency_err| match currency_err {
                CurrencyError::InvalidSeatCount { count: bad } => {
                    RaidError::InvalidSeatCount { count: bad }
                }
                CurrencyError::DuplicateSeat { player } => {
                    RaidError::DuplicateSeat { player_id: player }
                }
                other => RaidError::BossScalingFailed {
                    reason: other.to_string(),
                },
            })?
            .scale_archenemy_boss(
                boss_name_str.clone(),
                base_boss_hp,
                DEFAULT_BASE_BOSS_TOUGHNESS,
            );

        let seat_count_u32 = u32::try_from(count).unwrap_or(u32::MAX);
        let initial_total_gold = seat_count_u32
            .checked_mul(starting_gold)
            .and_then(|seat_sum| seat_sum.checked_add(initial_team_vault))
            .ok_or_else(|| RaidError::EconomyConservationViolation {
                resource: "gold",
                expected: u64::from(u32::MAX),
                actual: u64::from(seat_count_u32)
                    .saturating_mul(u64::from(starting_gold))
                    .saturating_add(u64::from(initial_team_vault)),
            })?;
        let initial_total_shards = seat_count_u32
            .checked_mul(DEFAULT_SHARD_POOL_PER_SEAT)
            .ok_or_else(|| RaidError::EconomyConservationViolation {
                resource: "shards",
                expected: u64::from(u32::MAX),
                actual: u64::from(seat_count_u32)
                    .saturating_mul(u64::from(DEFAULT_SHARD_POOL_PER_SEAT)),
            })?;

        let boss_max_hp = boss_plan.max_hp;
        let boss_hp = i32::try_from(boss_max_hp).unwrap_or(i32::MAX);

        Ok(Self {
            session_id: session_id.into(),
            phase: RaidPhase::Lobby,
            lobby_rule,
            seats,
            boss_name: boss_name_str,
            boss_max_hp,
            boss_hp,
            boss_plan,
            team_vault_gold: initial_team_vault,
            bounty_escrow_gold: 0,
            initial_total_gold,
            initial_total_shards,
            active_betrayer: None,
            betrayer_killer: None,
            secret_plans: BTreeMap::new(),
            emitted_cues: Vec::new(),
        })
    }

    /// Creates a raid session from an existing `ef_commander_lobby::CommanderRoom`.
    pub fn from_commander_room(
        room: &CommanderRoom,
        lobby_rule: BetrayalLobbyRule,
        boss_name: impl Into<String>,
        base_boss_hp: u32,
        starting_gold: u32,
        initial_team_vault: u32,
    ) -> Result<Self, RaidError> {
        let seat_ids: Vec<PlayerId> = room.seats.iter().map(|seat| seat.player_id).collect();
        Self::new(
            room.room_id.clone(),
            seat_ids,
            lobby_rule,
            boss_name,
            base_boss_hp,
            starting_gold,
            initial_team_vault,
        )
    }

    /// Transitions the raid from [`RaidPhase::Lobby`] into [`RaidPhase::CoOpBossFight`].
    pub fn start_boss_fight(&mut self) -> Result<RaidPhase, RaidError> {
        if self.phase != RaidPhase::Lobby {
            return Err(RaidError::InvalidPhase {
                expected: "lobby",
                actual: self.phase,
            });
        }
        self.phase = RaidPhase::CoOpBossFight;
        Ok(self.phase)
    }

    /// Moves `amount` gold from a seat's personal stash into the shared team vault.
    pub fn contribute_to_vault(
        &mut self,
        player_id: PlayerId,
        amount: u32,
    ) -> Result<u32, RaidError> {
        if self.phase.is_terminal() {
            return Err(RaidError::RaidAlreadyTerminated { phase: self.phase });
        }
        if amount == 0 {
            return Err(RaidError::ZeroAmount {
                action: "contribute_to_vault",
            });
        }
        let next_vault = self.team_vault_gold.checked_add(amount).ok_or(
            RaidError::EconomyConservationViolation {
                resource: "gold",
                expected: u64::from(self.initial_total_gold),
                actual: u64::from(self.team_vault_gold).saturating_add(u64::from(amount)),
            },
        )?;
        let seat = self
            .seats
            .get_mut(&player_id)
            .ok_or(RaidError::UnknownSeat { player_id })?;
        if !seat.alive {
            return Err(RaidError::PlayerEliminated { player_id });
        }
        if seat.personal_gold < amount {
            return Err(RaidError::InsufficientGold {
                player_id,
                requested: amount,
                available: seat.personal_gold,
            });
        }
        seat.personal_gold -= amount;
        self.team_vault_gold = next_vault;
        Ok(self.team_vault_gold)
    }

    /// Resolves damage dealt by an alive seat to the shared raid boss.
    pub fn attack_boss(
        &mut self,
        attacker: PlayerId,
        damage: u32,
    ) -> Result<DamageOutcome, RaidError> {
        self.require_active_phase()?;
        if damage == 0 {
            return Err(RaidError::ZeroAmount {
                action: "attack_boss",
            });
        }
        let seat = self
            .seats
            .get_mut(&attacker)
            .ok_or(RaidError::UnknownSeat {
                player_id: attacker,
            })?;
        if !seat.alive {
            return Err(RaidError::PlayerEliminated {
                player_id: attacker,
            });
        }

        let dmg_i32 = i32::try_from(damage).unwrap_or(i32::MAX);
        self.boss_hp = self.boss_hp.saturating_sub(dmg_i32).max(0);
        seat.damage_dealt_to_boss = seat.damage_dealt_to_boss.saturating_add(damage);
        let boss_defeated = self.boss_hp <= 0;
        let phase_after = self.evaluate_win_condition();

        Ok(DamageOutcome {
            attacker: Some(attacker),
            target: DamageTarget::Boss,
            applied_damage: damage,
            target_remaining_hp: self.boss_hp,
            target_defeated: boss_defeated,
            phase_after,
            bounty_claimed_by: None,
            bounty_gold_claimed: 0,
        })
    }

    /// Resolves PvP damage between opposing factions during [`RaidPhase::BetrayalRevealed1v3`].
    pub fn attack_seat(
        &mut self,
        attacker: PlayerId,
        target: PlayerId,
        damage: u32,
    ) -> Result<DamageOutcome, RaidError> {
        if self.phase.is_terminal() {
            return Err(RaidError::RaidAlreadyTerminated { phase: self.phase });
        }
        if self.phase != RaidPhase::BetrayalRevealed1v3 {
            return Err(RaidError::InvalidPhase {
                expected: "betrayal_revealed_1v3",
                actual: self.phase,
            });
        }
        if damage == 0 {
            return Err(RaidError::ZeroAmount {
                action: "attack_seat",
            });
        }
        if attacker == target {
            return Err(RaidError::InvalidTarget {
                attacker,
                target,
                reason: "cannot target self",
            });
        }

        let att_state = self.seats.get(&attacker).ok_or(RaidError::UnknownSeat {
            player_id: attacker,
        })?;
        if !att_state.alive {
            return Err(RaidError::PlayerEliminated {
                player_id: attacker,
            });
        }
        let att_is_betrayer = att_state.is_betrayer;

        let tgt_state = self
            .seats
            .get(&target)
            .ok_or(RaidError::UnknownSeat { player_id: target })?;
        if !tgt_state.alive {
            return Err(RaidError::PlayerEliminated { player_id: target });
        }
        let tgt_is_betrayer = tgt_state.is_betrayer;

        if att_is_betrayer == tgt_is_betrayer {
            return Err(RaidError::FriendlyFireDisabled { attacker, target });
        }

        let dmg_i32 = i32::try_from(damage).unwrap_or(i32::MAX);
        let mut target_remaining_hp = 0;
        let mut target_defeated = false;
        let mut bounty_to_claim = 0;

        if let Some(tgt) = self.seats.get_mut(&target) {
            tgt.hp = tgt.hp.saturating_sub(dmg_i32).max(0);
            target_remaining_hp = tgt.hp;
            if tgt.hp == 0 {
                tgt.alive = false;
                target_defeated = true;
                if tgt.is_betrayer && tgt.bounty_value > 0 {
                    bounty_to_claim = tgt.bounty_value;
                    tgt.bounty_value = 0;
                }
            }
        }

        let mut bounty_claimed_by = None;
        if target_defeated && tgt_is_betrayer {
            self.betrayer_killer = Some(attacker);
            if bounty_to_claim > 0 {
                let transferable = bounty_to_claim.min(self.bounty_escrow_gold);
                self.bounty_escrow_gold -= transferable;
                if let Some(att) = self.seats.get_mut(&attacker) {
                    att.personal_gold = att.personal_gold.saturating_add(transferable);
                }
                bounty_to_claim = transferable;
                bounty_claimed_by = Some(attacker);
            }
        }

        let phase_after = self.evaluate_win_condition();

        Ok(DamageOutcome {
            attacker: Some(attacker),
            target: DamageTarget::Seat(target),
            applied_damage: damage,
            target_remaining_hp,
            target_defeated,
            phase_after,
            bounty_claimed_by,
            bounty_gold_claimed: bounty_to_claim,
        })
    }

    /// Applies single-target boss damage to a living seat.
    pub fn apply_boss_strike(
        &mut self,
        target: PlayerId,
        damage: u32,
    ) -> Result<DamageOutcome, RaidError> {
        self.require_active_phase()?;
        if damage == 0 {
            return Err(RaidError::ZeroAmount {
                action: "apply_boss_strike",
            });
        }
        let dmg_i32 = i32::try_from(damage).unwrap_or(i32::MAX);
        let seat = self
            .seats
            .get_mut(&target)
            .ok_or(RaidError::UnknownSeat { player_id: target })?;
        if !seat.alive {
            return Err(RaidError::PlayerEliminated { player_id: target });
        }
        seat.hp = seat.hp.saturating_sub(dmg_i32).max(0);
        let target_defeated = seat.hp == 0;
        if target_defeated {
            seat.alive = false;
        }
        let remaining_hp = seat.hp;
        let phase_after = self.evaluate_win_condition();

        Ok(DamageOutcome {
            attacker: None,
            target: DamageTarget::Seat(target),
            applied_damage: damage,
            target_remaining_hp: remaining_hp,
            target_defeated,
            phase_after,
            bounty_claimed_by: None,
            bounty_gold_claimed: 0,
        })
    }

    /// Applies AoE boss damage across all currently living seats in deterministic `PlayerId` order.
    pub fn apply_boss_aoe(
        &mut self,
        damage_per_seat: u32,
    ) -> Result<Vec<DamageOutcome>, RaidError> {
        self.require_active_phase()?;
        if damage_per_seat == 0 {
            return Err(RaidError::ZeroAmount {
                action: "apply_boss_aoe",
            });
        }
        let alive_ids: Vec<PlayerId> = self
            .seats
            .iter()
            .filter_map(|(&id, seat)| seat.alive.then_some(id))
            .collect();
        let dmg_i32 = i32::try_from(damage_per_seat).unwrap_or(i32::MAX);

        let mut pending = Vec::with_capacity(alive_ids.len());
        for player_id in alive_ids {
            if let Some(seat) = self.seats.get_mut(&player_id) {
                seat.hp = seat.hp.saturating_sub(dmg_i32).max(0);
                let defeated = seat.hp == 0;
                if defeated {
                    seat.alive = false;
                }
                pending.push((player_id, seat.hp, defeated));
            }
        }

        let phase_after = self.evaluate_win_condition();
        Ok(pending
            .into_iter()
            .map(
                |(player_id, target_remaining_hp, target_defeated)| DamageOutcome {
                    attacker: None,
                    target: DamageTarget::Seat(player_id),
                    applied_damage: damage_per_seat,
                    target_remaining_hp,
                    target_defeated,
                    phase_after,
                    bounty_claimed_by: None,
                    bounty_gold_claimed: 0,
                },
            )
            .collect())
    }

    /// Re-evaluates raid victory/defeat conditions and transitions to a terminal phase if met.
    pub fn evaluate_win_condition(&mut self) -> RaidPhase {
        if self.phase.is_terminal() || self.phase == RaidPhase::Lobby {
            return self.phase;
        }

        let alive_loyalists = self
            .seats
            .values()
            .filter(|seat| seat.alive && !seat.is_betrayer)
            .count();
        let alive_betrayers = self
            .seats
            .values()
            .filter(|seat| seat.alive && seat.is_betrayer)
            .count();

        if self.boss_hp <= 0 {
            self.phase = if alive_loyalists > 0 {
                RaidPhase::SurvivorsWin
            } else if alive_betrayers > 0 {
                RaidPhase::ArchRaccoonWins
            } else {
                RaidPhase::BossWins
            };
        } else if alive_loyalists == 0 && alive_betrayers == 0 {
            self.phase = RaidPhase::BossWins;
        } else if self.phase == RaidPhase::BetrayalRevealed1v3
            && alive_loyalists == 0
            && alive_betrayers > 0
        {
            self.phase = RaidPhase::ArchRaccoonWins;
        }

        self.phase
    }

    /// Computes total gold currently held across all seats, team vault, and bounty escrow.
    #[must_use]
    pub fn total_gold_in_circulation(&self) -> u64 {
        let personal_sum: u64 = self
            .seats
            .values()
            .map(|seat| u64::from(seat.personal_gold))
            .sum();
        personal_sum
            .saturating_add(u64::from(self.team_vault_gold))
            .saturating_add(u64::from(self.bounty_escrow_gold))
    }

    /// Projects this raid session into an `ef_roguelike_pvpve::PvPvERaidState` snapshot.
    #[must_use]
    pub fn to_pvpve_state(&self) -> PvPvERaidState {
        let squad_hp: u32 = self
            .seats
            .values()
            .filter(|seat| !seat.is_betrayer && seat.alive)
            .map(|seat| u32::try_from(seat.hp.max(0)).unwrap_or(0))
            .sum();
        let mut state = PvPvERaidState::new(
            self.lobby_rule,
            self.seats.keys().copied(),
            self.team_vault_gold,
            squad_hp,
        );
        for (&player_id, seat) in &self.seats {
            if seat.is_betrayer {
                state.seats.insert(
                    player_id,
                    Allegiance::OvertRaccoon {
                        personal_hp: u32::try_from(seat.hp.max(0)).unwrap_or(0),
                        bounty_gold: seat.bounty_value,
                        stash_value: seat.personal_gold,
                        mode: BetrayalMode::SoloHeist,
                    },
                );
            }
        }
        state.emitted_cues.clone_from(&self.emitted_cues);
        state
    }

    /// Serializes the authoritative raid session to deterministic JSON.
    pub fn to_snapshot_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// Restores a raid session from a JSON snapshot.
    pub fn from_snapshot_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    fn require_active_phase(&self) -> Result<(), RaidError> {
        if self.phase.is_terminal() {
            return Err(RaidError::RaidAlreadyTerminated { phase: self.phase });
        }
        if !self.phase.is_active() {
            return Err(RaidError::InvalidPhase {
                expected: "co_op_boss_fight or betrayal_revealed_1v3",
                actual: self.phase,
            });
        }
        Ok(())
    }
}
