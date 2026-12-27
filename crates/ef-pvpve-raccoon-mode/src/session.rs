//! Playable state machine for Co-op to PvPvE Trashy Raccoon Betrayal raids.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::narrator::{EscalationStage, NarratorCallout, build_narrator_callout};
use crate::types::{
    AllianceState, BACKSTAB_BONUS_DAMAGE, BetrayalGuard, BetrayalResponse, BossState, BountyPool,
    ConservationReport, CurioId, CurioItem, MAX_PLAYERS, MIN_PLAYERS, PendingBetrayalWindow,
    PlayerState, RALLY_BONUS_MANA, RALLY_CARDS_DRAWN, RaccoonEmblem, RaidAction, RaidActionRecord,
    RaidError, RaidOutcome, RaidPhase, SeatId, SharedLootVault, TraitorVictoryReason,
    TrashPandaAgenda,
};

/// Seat configuration passed when constructing a [`RaccoonRaidSession`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatSetup {
    /// Seat identifier.
    pub seat: SeatId,
    /// Display name.
    pub name: String,
    /// Starting and maximum HP.
    pub max_hp: u32,
    /// Starting personal Cosmic Fragments.
    pub starting_fragments: u64,
    /// Secret Trash-Panda agenda dealt to this seat.
    pub agenda: TrashPandaAgenda,
}

/// Authoritative event summary emitted after finalizing a betrayal fracture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BetrayalResolution {
    /// Seat that executed the betrayal.
    pub traitor: SeatId,
    /// Resulting alliance state after fracture.
    pub new_alliance: AllianceState,
    /// Fragments stolen from the shared vault.
    pub heist_fragments: u64,
    /// Curios stolen from the shared vault.
    pub heist_curios: usize,
    /// Fragments carved from remaining vault into bounty escrow.
    pub bounty_fragments: u64,
    /// Curios carved from remaining vault into bounty escrow.
    pub bounty_curios: usize,
    /// Loyalists who received a `BetrayedRally` counterbalance.
    pub rallied_loyalists: Vec<SeatId>,
}

/// Authoritative multiplayer Co-op -> PvPvE Trashy Raccoon Betrayal session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaccoonRaidSession {
    /// Session identifier.
    pub session_id: String,
    /// Current turn counter (starts at `1`).
    pub turn_number: u32,
    /// High-level phase.
    pub phase: RaidPhase,
    /// Current alliance state.
    pub alliance_state: AllianceState,
    /// Anti-griefing betrayal guard configuration.
    pub guard: BetrayalGuard,
    /// Shared Divergent Universe boss.
    pub boss: BossState,
    /// Shared central loot vault.
    pub vault: SharedLootVault,
    /// Per-traitor escrowed bounty pools funded strictly from vault loot.
    pub bounty_escrow: BTreeMap<SeatId, BountyPool>,
    /// Ordered seat states keyed by [`SeatId`].
    pub players: BTreeMap<SeatId, PlayerState>,
    /// Open betrayal warning window awaiting responses/finalization.
    pub pending_warning: Option<PendingBetrayalWindow>,
    /// Turn number when the most recent betrayal finalized.
    pub last_betrayal_turn: Option<u32>,
    /// Total number of seats that have betrayed.
    pub traitor_count: usize,
    /// Monotonic counter used to mint globally unique curio IDs.
    pub next_curio_id: u64,
    /// Exact total Cosmic Fragments minted into this session.
    pub total_minted_fragments: u64,
    /// Exact total Curios minted into this session.
    pub total_minted_curios: usize,
    /// High-level escalation stage across co-op shield, betrayal, bounty shift, and endgame.
    #[serde(default)]
    pub escalation_stage: EscalationStage,
    /// Number of times bounty escrow was created, reassigned, or returned to vault.
    #[serde(default)]
    pub bounty_shift_count: u32,
    /// Public Aeon Aha Commercial-safe narrator callout log.
    #[serde(default)]
    pub narrator_log: Vec<NarratorCallout>,
    /// Terminal outcome once the raid completes.
    pub outcome: Option<RaidOutcome>,
    /// Ordered action log for deterministic replay and digest calculation.
    pub action_log: Vec<RaidActionRecord>,
}

impl RaccoonRaidSession {
    /// Creates a new 2-4 player Co-op raid session with secret agendas and a shared vault.
    pub fn new(
        session_id: impl Into<String>,
        setups: Vec<SeatSetup>,
        boss_name: impl Into<String>,
        boss_hp: u32,
        initial_vault_fragments: u64,
        guard: BetrayalGuard,
    ) -> Result<Self, RaidError> {
        if !(MIN_PLAYERS..=MAX_PLAYERS).contains(&setups.len()) {
            return Err(RaidError::InvalidPlayerCount(setups.len()));
        }
        if guard.base_heist_pct == 0 || guard.base_heist_pct > 90 {
            return Err(RaidError::InvalidGuardConfig(
                "base_heist_pct must be within 1..=90".to_owned(),
            ));
        }
        if guard.bounty_escrow_pct > 80 {
            return Err(RaidError::InvalidGuardConfig(
                "bounty_escrow_pct must be within 0..=80".to_owned(),
            ));
        }

        let mut players = BTreeMap::new();
        let mut minted_fragments = initial_vault_fragments;
        for setup in setups {
            if players.contains_key(&setup.seat) {
                return Err(RaidError::DuplicateSeat(setup.seat));
            }
            minted_fragments = minted_fragments.saturating_add(setup.starting_fragments);
            players.insert(
                setup.seat,
                PlayerState {
                    seat: setup.seat,
                    name: setup.name,
                    hp: setup.max_hp,
                    max_hp: setup.max_hp,
                    fragments: setup.starting_fragments,
                    stolen_fragments: 0,
                    curios: Vec::new(),
                    stolen_curios: Vec::new(),
                    agenda: setup.agenda,
                    is_traitor: false,
                    betrayed_at_boss_hp_pct: None,
                    raccoon_emblem: None,
                    rally: Default::default(),
                    boss_killing_blow: false,
                    eliminations: 0,
                },
            );
        }

        let boss_name_str = boss_name.into();
        let opening_callout = build_narrator_callout(EscalationStage::CoopRaid, &boss_name_str, 0);
        Ok(Self {
            session_id: session_id.into(),
            turn_number: 1,
            phase: RaidPhase::Active,
            alliance_state: AllianceState::CoopRaiders,
            guard,
            boss: BossState {
                name: boss_name_str,
                hp: boss_hp,
                max_hp: boss_hp,
                shield: 0,
                max_shield: 0,
                killed_by: None,
            },
            vault: SharedLootVault {
                fragments: initial_vault_fragments,
                curios: Vec::new(),
            },
            bounty_escrow: BTreeMap::new(),
            players,
            pending_warning: None,
            last_betrayal_turn: None,
            traitor_count: 0,
            next_curio_id: 1,
            total_minted_fragments: minted_fragments,
            total_minted_curios: 0,
            escalation_stage: EscalationStage::CoopRaid,
            bounty_shift_count: 0,
            narrator_log: vec![opening_callout],
            outcome: None,
            action_log: Vec::new(),
        })
    }

    /// Equips the raid boss with a co-op shield barrier absorbed before boss HP drops.
    #[must_use]
    pub fn with_boss_shield(mut self, shield: u32) -> Self {
        self.boss.shield = shield;
        self.boss.max_shield = shield;
        if shield > 0 {
            self.escalation_stage = EscalationStage::CoopShielded;
            self.narrator_log = vec![build_narrator_callout(
                EscalationStage::CoopShielded,
                &self.boss.name,
                0,
            )];
        }
        self
    }

    /// Returns the most recent Aeon Aha Commercial narrator callout, if any.
    #[must_use]
    pub fn latest_callout(&self) -> Option<&NarratorCallout> {
        self.narrator_log.last()
    }

    /// Computes effective PvP damage including Arch-Traitor backstab bonus against loyalists.
    #[must_use]
    pub fn backstab_damage_for(&self, attacker: SeatId, target: SeatId, base_damage: u32) -> u32 {
        let is_arch_traitor = self
            .players
            .get(&attacker)
            .is_some_and(|p| p.is_traitor && p.raccoon_emblem.is_some());
        let target_is_loyalist = self.players.get(&target).is_some_and(|p| !p.is_traitor);
        if is_arch_traitor
            && target_is_loyalist
            && self.alliance_state != AllianceState::CoopRaiders
        {
            base_damage.saturating_add(BACKSTAB_BONUS_DAMAGE)
        } else {
            base_damage
        }
    }

    /// Executes an Arch-Traitor backstab strike applying [`BACKSTAB_BONUS_DAMAGE`] when eligible.
    /// Returns `(target_eliminated, effective_damage)`.
    pub fn attack_player_backstab(
        &mut self,
        attacker: SeatId,
        target: SeatId,
        base_damage: u32,
    ) -> Result<(bool, u32), RaidError> {
        let effective = self.backstab_damage_for(attacker, target, base_damage);
        let eliminated = self.attack_player(attacker, target, effective)?;
        Ok((eliminated, effective))
    }

    /// Checks whether `seat` is currently permitted to trigger betrayal, returning the blocking reason otherwise.
    pub fn check_betrayal_eligibility(&self, seat: SeatId) -> Result<(), RaidError> {
        self.ensure_active_no_warning()?;
        let player = self.get_player(seat)?;
        if !player.is_alive() {
            return Err(RaidError::SeatEliminated(seat));
        }
        if player.is_traitor {
            return Err(RaidError::AlreadyTraitor(seat));
        }
        if self.turn_number < self.guard.min_betrayal_turn {
            return Err(RaidError::BetrayalTooEarly {
                current_turn: self.turn_number,
                min_turn: self.guard.min_betrayal_turn,
            });
        }
        let has_loot =
            self.vault.fragments >= self.guard.min_vault_fragments || !self.vault.curios.is_empty();
        if !has_loot {
            return Err(RaidError::VaultEmptyForBetrayal {
                min_fragments: self.guard.min_vault_fragments,
            });
        }
        if let Some(last_turn) = self.last_betrayal_turn {
            let ready_on = last_turn.saturating_add(self.guard.double_betrayal_cooldown_turns);
            if self.turn_number < ready_on {
                return Err(RaidError::DoubleBetrayalCooldown {
                    ready_on_turn: ready_on,
                });
            }
        }
        Ok(())
    }

    /// Applies any [`RaidAction`] through the authoritative state machine.
    pub fn apply_action(&mut self, action: RaidAction) -> Result<(), RaidError> {
        match action {
            RaidAction::AdvanceTurn => self.advance_turn(),
            RaidAction::DepositLoot {
                fragments,
                curio_name,
                curio_rarity,
            } => {
                let curio = curio_name.map(|name| (name, curio_rarity.unwrap_or_default()));
                self.deposit_loot(fragments, curio).map(|_| ())
            }
            RaidAction::AttackBoss { attacker, damage } => {
                self.attack_boss(attacker, damage).map(|_| ())
            }
            RaidAction::AttackPlayer {
                attacker,
                target,
                damage,
            } => self.attack_player(attacker, target, damage).map(|_| ()),
            RaidAction::BossAoeAttack { damage } => self.boss_aoe_attack(damage),
            RaidAction::BossStrikePlayer { target, damage } => {
                self.boss_strike_player(target, damage)
            }
            RaidAction::TriggerBetrayal { seat } => self.trigger_betrayal(seat).map(|_| ()),
            RaidAction::RespondToBetrayal { seat, response } => {
                self.respond_to_betrayal(seat, response)
            }
            RaidAction::FinalizeBetrayalWindow => self.finalize_betrayal_window().map(|_| ()),
            RaidAction::ChaosFlip { traitor } => self.chaos_flip(traitor),
            RaidAction::AttemptTraitorEscape { traitor } => self.attempt_traitor_escape(traitor),
        }
    }

    /// Advances the session turn counter.
    pub fn advance_turn(&mut self) -> Result<(), RaidError> {
        self.ensure_active_no_warning()?;
        self.turn_number = self.turn_number.saturating_add(1);
        self.record_action(RaidAction::AdvanceTurn);
        Ok(())
    }

    /// Deposits newly earned Cosmic Fragments and an optional curio into the shared vault.
    pub fn deposit_loot(
        &mut self,
        fragments: u64,
        curio: Option<(String, String)>,
    ) -> Result<Option<CurioId>, RaidError> {
        self.ensure_active_no_warning()?;
        self.vault.fragments = self.vault.fragments.saturating_add(fragments);
        self.total_minted_fragments = self.total_minted_fragments.saturating_add(fragments);

        let curio_name = curio.as_ref().map(|(n, _)| n.clone());
        let curio_rarity = curio.as_ref().map(|(_, r)| r.clone());
        let minted_id = if let Some((name, rarity)) = curio {
            let id = CurioId(self.next_curio_id);
            self.next_curio_id = self.next_curio_id.saturating_add(1);
            self.vault.curios.push(CurioItem { id, name, rarity });
            self.total_minted_curios = self.total_minted_curios.saturating_add(1);
            Some(id)
        } else {
            None
        };

        self.record_action(RaidAction::DepositLoot {
            fragments,
            curio_name,
            curio_rarity,
        });
        Ok(minted_id)
    }

    /// Deals damage from a surviving raider to the shared boss and evaluates terminal victory.
    pub fn attack_boss(&mut self, attacker: SeatId, damage: u32) -> Result<bool, RaidError> {
        self.ensure_active_no_warning()?;
        if self.boss.is_defeated() {
            return Err(RaidError::BossAlreadyDefeated);
        }
        let player = self.get_player(attacker)?;
        if !player.is_alive() {
            return Err(RaidError::SeatEliminated(attacker));
        }

        let had_shield = self.boss.shield_active();
        let (_absorbed, _hp_dmg) = self.boss.apply_damage(damage);
        if had_shield && !self.boss.shield_active() && self.boss.hp > 0 {
            self.escalation_stage = EscalationStage::CoopRaid;
            self.narrator_log.push(build_narrator_callout(
                EscalationStage::CoopRaid,
                &self.boss.name,
                self.total_bounty_fragments(),
            ));
        }
        let killed = self.boss.hp == 0;
        if killed {
            self.boss.killed_by = Some(attacker);
            if let Some(p) = self.players.get_mut(&attacker) {
                p.boss_killing_blow = true;
            }
        }

        self.record_action(RaidAction::AttackBoss { attacker, damage });
        self.evaluate_outcome();
        Ok(killed)
    }

    /// Deals player-vs-player damage once betrayal has fractured the co-op alliance.
    pub fn attack_player(
        &mut self,
        attacker: SeatId,
        target: SeatId,
        damage: u32,
    ) -> Result<bool, RaidError> {
        self.ensure_active_no_warning()?;
        if self.alliance_state == AllianceState::CoopRaiders {
            return Err(RaidError::PvpDisabledInCoop);
        }
        if attacker == target {
            return Err(RaidError::SelfTargetNotAllowed(attacker));
        }
        if !self.get_player(attacker)?.is_alive() {
            return Err(RaidError::SeatEliminated(attacker));
        }
        if !self.get_player(target)?.is_alive() {
            return Err(RaidError::SeatEliminated(target));
        }

        let eliminated = self.apply_damage_to_player(target, damage);
        if eliminated {
            if let Some(att) = self.players.get_mut(&attacker) {
                att.eliminations = att.eliminations.saturating_add(1);
            }
            self.settle_eliminated_player_loot(target, Some(attacker));
        }

        self.record_action(RaidAction::AttackPlayer {
            attacker,
            target,
            damage,
        });
        self.evaluate_outcome();
        Ok(eliminated)
    }

    /// Boss lashes out against every surviving player (remains hostile to everyone in all modes).
    pub fn boss_aoe_attack(&mut self, damage: u32) -> Result<(), RaidError> {
        self.ensure_active_no_warning()?;
        if self.boss.is_defeated() {
            return Err(RaidError::BossAlreadyDefeated);
        }

        let targets: Vec<SeatId> = self
            .players
            .values()
            .filter(|p| p.is_alive())
            .map(|p| p.seat)
            .collect();
        for seat in targets {
            let eliminated = self.apply_damage_to_player(seat, damage);
            if eliminated {
                self.settle_eliminated_player_loot(seat, None);
            }
        }

        self.record_action(RaidAction::BossAoeAttack { damage });
        self.evaluate_outcome();
        Ok(())
    }

    /// Boss targets a single surviving player (hostile to loyalists and traitors alike).
    pub fn boss_strike_player(&mut self, target: SeatId, damage: u32) -> Result<(), RaidError> {
        self.ensure_active_no_warning()?;
        if self.boss.is_defeated() {
            return Err(RaidError::BossAlreadyDefeated);
        }
        if !self.get_player(target)?.is_alive() {
            return Err(RaidError::SeatEliminated(target));
        }

        let eliminated = self.apply_damage_to_player(target, damage);
        if eliminated {
            self.settle_eliminated_player_loot(target, None);
        }

        self.record_action(RaidAction::BossStrikePlayer { target, damage });
        self.evaluate_outcome();
        Ok(())
    }

    /// Raises the fair warning banner and opens the loyalist response priority window.
    pub fn trigger_betrayal(&mut self, seat: SeatId) -> Result<PendingBetrayalWindow, RaidError> {
        self.check_betrayal_eligibility(seat)?;

        let priority_order: Vec<SeatId> = self
            .players
            .values()
            .filter(|p| p.seat != seat && p.is_alive() && !p.is_traitor)
            .map(|p| p.seat)
            .collect();

        let instigator_name = self
            .players
            .get(&seat)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("Seat {}", seat.0));

        let banner = match &self.alliance_state {
            AllianceState::CoopRaiders => format!(
                "RACCOON ALERT: {instigator_name} (Seat {}) reaches for the Shared Vault! Loyalists may respond.",
                seat.0
            ),
            AllianceState::ArchTraitorVsLoyalists { .. } => format!(
                "DOUBLE BETRAYAL: {instigator_name} (Seat {}) breaks ranks! Free-For-All imminent!",
                seat.0
            ),
            AllianceState::AllAgainstAll => format!(
                "TRASH FRENZY: {instigator_name} (Seat {}) claims the Raccoon Emblem!",
                seat.0
            ),
        };

        let window = PendingBetrayalWindow {
            instigator: seat,
            turn_number: self.turn_number,
            warning_banner: banner,
            priority_order,
            responses: BTreeMap::new(),
        };

        self.pending_warning = Some(window.clone());
        self.phase = RaidPhase::BetrayalPending;
        self.escalation_stage = EscalationStage::HeelTurnWarning;
        self.narrator_log.push(build_narrator_callout(
            EscalationStage::HeelTurnWarning,
            &instigator_name,
            self.total_bounty_fragments(),
        ));
        self.record_action(RaidAction::TriggerBetrayal { seat });
        Ok(window)
    }

    /// Records a loyalist response inside the open betrayal warning priority window.
    pub fn respond_to_betrayal(
        &mut self,
        seat: SeatId,
        response: BetrayalResponse,
    ) -> Result<(), RaidError> {
        if self.phase == RaidPhase::Finished {
            return Err(RaidError::SessionFinished);
        }
        let window = self
            .pending_warning
            .as_mut()
            .ok_or(RaidError::NoBetrayalWindow)?;
        if !window.priority_order.contains(&seat) {
            return Err(RaidError::NotInResponseQueue(seat));
        }
        window.responses.insert(seat, response);
        self.record_action(RaidAction::RespondToBetrayal { seat, response });
        Ok(())
    }

    /// Commits the pending betrayal window: executes vault heist, places bounty escrow,
    /// bestows the Raccoon Emblem, grants loyalists `BetrayedRally`, and fractures alliances.
    pub fn finalize_betrayal_window(&mut self) -> Result<BetrayalResolution, RaidError> {
        if self.phase == RaidPhase::Finished {
            return Err(RaidError::SessionFinished);
        }
        let window = self
            .pending_warning
            .take()
            .ok_or(RaidError::NoBetrayalWindow)?;
        self.phase = RaidPhase::Active;

        let traitor = window.instigator;
        let fortify_count = window
            .responses
            .values()
            .filter(|r| matches!(r, BetrayalResponse::FortifyStash))
            .count();

        let reduction = u64::try_from(fortify_count)
            .unwrap_or(0)
            .saturating_mul(crate::types::FORTIFY_STASH_REDUCTION_PCT);
        let effective_heist_pct = self
            .guard
            .base_heist_pct
            .saturating_sub(reduction)
            .max(crate::types::MIN_VAULT_HEIST_PCT);

        let heist_fragments = compute_cut(self.vault.fragments, effective_heist_pct);
        self.vault.fragments = self.vault.fragments.saturating_sub(heist_fragments);

        let heist_curio_count = if self.vault.curios.is_empty() {
            0
        } else {
            let num = u128::from(self.vault.curios.len() as u64)
                .saturating_mul(u128::from(effective_heist_pct));
            let count = usize::try_from(num.div_ceil(100)).unwrap_or(self.vault.curios.len());
            count.min(self.vault.curios.len()).max(1)
        };
        let drain_start = self.vault.curios.len().saturating_sub(heist_curio_count);
        let stolen_curios: Vec<CurioItem> = self.vault.curios.drain(drain_start..).collect();
        let heist_curios = stolen_curios.len();

        let bounty_fragments = compute_cut(self.vault.fragments, self.guard.bounty_escrow_pct);
        self.vault.fragments = self.vault.fragments.saturating_sub(bounty_fragments);
        let bounty_curios_vec: Vec<CurioItem> =
            if !self.vault.curios.is_empty() && self.guard.bounty_escrow_pct > 0 {
                vec![self.vault.curios.remove(0)]
            } else {
                Vec::new()
            };
        let bounty_curios = bounty_curios_vec.len();

        let boss_hp_pct = self.boss.hp_percent();
        let is_first_traitor = self.traitor_count == 0;
        let emblem_title = if is_first_traitor {
            "Golden Trash Crown"
        } else {
            "Splintered Dumpster Signet"
        };

        if let Some(p) = self.players.get_mut(&traitor) {
            p.is_traitor = true;
            p.betrayed_at_boss_hp_pct = Some(boss_hp_pct);
            p.stolen_fragments = p.stolen_fragments.saturating_add(heist_fragments);
            p.stolen_curios.extend(stolen_curios);
            p.raccoon_emblem = Some(RaccoonEmblem {
                title: emblem_title.to_owned(),
                claimed_on_turn: self.turn_number,
                heist_fragments_claimed: heist_fragments,
            });
        }

        let escrow = self.bounty_escrow.entry(traitor).or_default();
        escrow.fragments = escrow.fragments.saturating_add(bounty_fragments);
        escrow.curios.extend(bounty_curios_vec);

        self.traitor_count = self.traitor_count.saturating_add(1);
        self.last_betrayal_turn = Some(self.turn_number);
        if bounty_fragments > 0 || bounty_curios > 0 {
            self.bounty_shift_count = self.bounty_shift_count.saturating_add(1);
        }
        let traitor_name = self
            .players
            .get(&traitor)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("Seat {}", traitor.0));

        let rallied_loyalists = if is_first_traitor {
            let rallied = window.priority_order.clone();
            self.alliance_state = AllianceState::ArchTraitorVsLoyalists { traitor };
            self.escalation_stage = EscalationStage::ArchTraitorActive;
            self.narrator_log.push(build_narrator_callout(
                EscalationStage::ArchTraitorActive,
                &traitor_name,
                self.total_bounty_fragments(),
            ));
            for &loyalist in &rallied {
                let response = window
                    .responses
                    .get(&loyalist)
                    .copied()
                    .unwrap_or(BetrayalResponse::Pass);
                if let Some(p) = self.players.get_mut(&loyalist) {
                    p.rally.rally_stacks = p.rally.rally_stacks.saturating_add(1);
                    let extra_card = u32::from(response == BetrayalResponse::BraceForCounterattack);
                    p.rally.bonus_cards_drawn = p
                        .rally
                        .bonus_cards_drawn
                        .saturating_add(RALLY_CARDS_DRAWN)
                        .saturating_add(extra_card);
                    p.rally.bonus_mana = p.rally.bonus_mana.saturating_add(RALLY_BONUS_MANA);
                    if response == BetrayalResponse::FortifyStash {
                        p.rally.barrier = p
                            .rally
                            .barrier
                            .saturating_add(crate::types::FORTIFY_BARRIER_BONUS);
                    }
                }
            }
            rallied
        } else {
            // Double betrayal escalates cleanly into Free-For-All PvPvE!
            self.alliance_state = AllianceState::AllAgainstAll;
            self.escalation_stage = EscalationStage::FfaEscalation;
            self.narrator_log.push(build_narrator_callout(
                EscalationStage::FfaEscalation,
                &traitor_name,
                self.total_bounty_fragments(),
            ));
            Vec::new()
        };

        self.record_action(RaidAction::FinalizeBetrayalWindow);
        self.evaluate_outcome();

        Ok(BetrayalResolution {
            traitor,
            new_alliance: self.alliance_state.clone(),
            heist_fragments,
            heist_curios,
            bounty_fragments,
            bounty_curios,
            rallied_loyalists,
        })
    }

    /// Allows the active Arch-Traitor in 1vN mode to flip the table into Free-For-All PvPvE.
    pub fn chaos_flip(&mut self, traitor: SeatId) -> Result<(), RaidError> {
        self.ensure_active_no_warning()?;
        match self.alliance_state {
            AllianceState::ArchTraitorVsLoyalists {
                traitor: active_traitor,
            } if active_traitor == traitor => {
                if !self.get_player(traitor)?.is_alive() {
                    return Err(RaidError::SeatEliminated(traitor));
                }
                let traitor_name = self
                    .players
                    .get(&traitor)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| format!("Seat {}", traitor.0));
                self.alliance_state = AllianceState::AllAgainstAll;
                self.escalation_stage = EscalationStage::FfaEscalation;
                self.narrator_log.push(build_narrator_callout(
                    EscalationStage::FfaEscalation,
                    &traitor_name,
                    self.total_bounty_fragments(),
                ));
                self.record_action(RaidAction::ChaosFlip { traitor });
                self.evaluate_outcome();
                Ok(())
            }
            _ => Err(RaidError::ChaosFlipNotAllowed),
        }
    }

    /// Allows an active Arch-Traitor holding enough loot to escape and claim heist victory.
    pub fn attempt_traitor_escape(&mut self, traitor: SeatId) -> Result<(), RaidError> {
        self.ensure_active_no_warning()?;
        let active_traitor = match self.alliance_state {
            AllianceState::ArchTraitorVsLoyalists { traitor: t } => t,
            _ => {
                return Err(RaidError::EscapeNotAllowed {
                    reason: "escape is only valid during Arch-Traitor 1vN showdown".to_owned(),
                });
            }
        };
        if active_traitor != traitor {
            return Err(RaidError::EscapeNotAllowed {
                reason: "only the active Arch-Traitor may escape".to_owned(),
            });
        }
        let player = self.get_player(traitor)?;
        if !player.is_alive() {
            return Err(RaidError::SeatEliminated(traitor));
        }
        let held = player.total_fragments();
        if held < self.guard.escape_fragment_threshold {
            return Err(RaidError::EscapeNotAllowed {
                reason: format!(
                    "holds {held} fragments, needs at least {}",
                    self.guard.escape_fragment_threshold
                ),
            });
        }

        // Sweeping the remaining vault and releasing own bounty escrow upon clean escape.
        let (escrow_frags, escrow_curios) = self.take_escrow(traitor);
        let vault_frags = self.vault.fragments;
        self.vault.fragments = 0;
        let vault_curios: Vec<CurioItem> = std::mem::take(&mut self.vault.curios);

        let loot_escaped = if let Some(p) = self.players.get_mut(&traitor) {
            p.fragments = p
                .fragments
                .saturating_add(vault_frags)
                .saturating_add(escrow_frags);
            p.curios.extend(vault_curios);
            p.curios.extend(escrow_curios);
            p.total_fragments()
        } else {
            0
        };

        self.record_action(RaidAction::AttemptTraitorEscape { traitor });
        let traitor_name = self
            .players
            .get(&traitor)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("Seat {}", traitor.0));
        self.escalation_stage = EscalationStage::TraitorVictory;
        self.narrator_log.push(build_narrator_callout(
            EscalationStage::TraitorVictory,
            &traitor_name,
            loot_escaped,
        ));
        let agendas_completed = self.completed_agendas();
        self.outcome = Some(RaidOutcome::ArchTraitorHeistVictory {
            traitor,
            reason: TraitorVictoryReason::ExtractedWithLoot,
            loot_escaped,
            agendas_completed,
        });
        self.phase = RaidPhase::Finished;
        Ok(())
    }

    /// Returns an exact conservation audit across fragments and unique curio IDs.
    pub fn verify_loot_conservation(&self) -> ConservationReport {
        let mut actual_fragments = self.vault.fragments;
        let mut curio_ids = Vec::new();
        curio_ids.extend(self.vault.curios.iter().map(|c| c.id));

        for escrow in self.bounty_escrow.values() {
            actual_fragments = actual_fragments.saturating_add(escrow.fragments);
            curio_ids.extend(escrow.curios.iter().map(|c| c.id));
        }

        for player in self.players.values() {
            actual_fragments = actual_fragments
                .saturating_add(player.fragments)
                .saturating_add(player.stolen_fragments);
            curio_ids.extend(player.curios.iter().map(|c| c.id));
            curio_ids.extend(player.stolen_curios.iter().map(|c| c.id));
        }

        let actual_curios = curio_ids.len();
        let unique_ids: BTreeSet<CurioId> = curio_ids.into_iter().collect();
        let all_curios_unique = unique_ids.len() == actual_curios;

        let conserved = actual_fragments == self.total_minted_fragments
            && actual_curios == self.total_minted_curios
            && all_curios_unique;

        ConservationReport {
            expected_fragments: self.total_minted_fragments,
            actual_fragments,
            expected_curios: self.total_minted_curios,
            actual_curios,
            all_curios_unique,
            conserved,
        }
    }

    /// Returns total Cosmic Fragments currently escrowed across all traitor bounties.
    pub fn total_bounty_fragments(&self) -> u64 {
        self.bounty_escrow
            .values()
            .fold(0u64, |acc, b| acc.saturating_add(b.fragments))
    }

    /// Computes a deterministic 64-bit FNV-1a hex digest over the session history and state.
    pub fn replay_digest(&self) -> String {
        let snapshot = serde_json::json!({
            "session_id": self.session_id,
            "turn_number": self.turn_number,
            "phase": self.phase,
            "alliance_state": self.alliance_state,
            "boss_hp": self.boss.hp,
            "boss_shield": self.boss.shield,
            "vault": self.vault,
            "bounty_escrow": self.bounty_escrow,
            "bounty_shift_count": self.bounty_shift_count,
            "players": self.players,
            "outcome": self.outcome,
            "action_log": self.action_log,
        });
        let encoded = serde_json::to_vec(&snapshot).unwrap_or_default();
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in encoded {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        format!("{hash:016x}")
    }

    /// Evaluates whether a given player satisfied their secret Trash-Panda agenda.
    pub fn is_agenda_completed(&self, seat: SeatId) -> bool {
        let Some(p) = self.players.get(&seat) else {
            return false;
        };
        match p.agenda {
            TrashPandaAgenda::HoardCurios { target } => p.total_curio_count() >= target,
            TrashPandaAgenda::DealKillingBlowToBoss => p.boss_killing_blow,
            TrashPandaAgenda::BetrayWhenBossBelowHpPct { hp_pct_threshold } => p
                .betrayed_at_boss_hp_pct
                .is_some_and(|pct| pct < hp_pct_threshold),
            TrashPandaAgenda::SurviveAsLoyalTrailblazer => p.is_alive() && !p.is_traitor,
        }
    }

    pub(crate) fn completed_agendas(&self) -> Vec<SeatId> {
        self.players
            .keys()
            .copied()
            .filter(|&seat| self.is_agenda_completed(seat))
            .collect()
    }

    fn ensure_active_no_warning(&self) -> Result<(), RaidError> {
        match self.phase {
            RaidPhase::Active => Ok(()),
            RaidPhase::BetrayalPending => Err(RaidError::BetrayalWindowPending),
            RaidPhase::Finished => Err(RaidError::SessionFinished),
        }
    }

    fn get_player(&self, seat: SeatId) -> Result<&PlayerState, RaidError> {
        self.players.get(&seat).ok_or(RaidError::UnknownSeat(seat))
    }

    fn record_action(&mut self, action: RaidAction) {
        let seq = u64::try_from(self.action_log.len()).unwrap_or(0);
        self.action_log.push(RaidActionRecord {
            seq,
            turn_number: self.turn_number,
            action,
        });
    }

    fn apply_damage_to_player(&mut self, target: SeatId, damage: u32) -> bool {
        let Some(player) = self.players.get_mut(&target) else {
            return false;
        };
        let absorbed = player.rally.barrier.min(damage);
        player.rally.barrier = player.rally.barrier.saturating_sub(absorbed);
        let remaining = damage.saturating_sub(absorbed);
        player.hp = player.hp.saturating_sub(remaining);
        player.hp == 0
    }

    fn take_escrow(&mut self, target: SeatId) -> (u64, Vec<CurioItem>) {
        if let Some(pool) = self.bounty_escrow.remove(&target) {
            (pool.fragments, pool.curios)
        } else {
            (0, Vec::new())
        }
    }

    fn settle_eliminated_player_loot(&mut self, victim: SeatId, killer: Option<SeatId>) {
        let (mut pool_frags, mut pool_curios) = self.take_escrow(victim);
        if let Some(v) = self.players.get_mut(&victim) {
            pool_frags = pool_frags.saturating_add(v.stolen_fragments);
            v.stolen_fragments = 0;
            pool_curios.append(&mut v.stolen_curios);
        }

        if pool_frags == 0 && pool_curios.is_empty() {
            return;
        }

        self.bounty_shift_count = self.bounty_shift_count.saturating_add(1);
        let subject_name = killer
            .and_then(|k| self.players.get(&k).map(|p| p.name.clone()))
            .unwrap_or_else(|| self.boss.name.clone());
        self.escalation_stage = EscalationStage::BountyShifted;
        self.narrator_log.push(build_narrator_callout(
            EscalationStage::BountyShifted,
            &subject_name,
            pool_frags,
        ));

        match (&self.alliance_state, killer) {
            (AllianceState::ArchTraitorVsLoyalists { .. }, Some(killer_seat)) => {
                let mut recipients: Vec<SeatId> = self
                    .players
                    .values()
                    .filter(|p| p.is_alive() && !p.is_traitor)
                    .map(|p| p.seat)
                    .collect();
                if recipients.is_empty() {
                    self.return_to_vault(pool_frags, pool_curios);
                } else {
                    prioritize_seat(&mut recipients, killer_seat);
                    self.distribute_evenly(&recipients, pool_frags, pool_curios);
                }
            }
            (AllianceState::AllAgainstAll, Some(killer_seat))
                if self.players.get(&killer_seat).is_some_and(|p| p.is_alive()) =>
            {
                if let Some(k) = self.players.get_mut(&killer_seat) {
                    k.fragments = k.fragments.saturating_add(pool_frags);
                    k.curios.extend(pool_curios);
                }
            }
            _ => {
                self.return_to_vault(pool_frags, pool_curios);
            }
        }
    }

    fn return_to_vault(&mut self, fragments: u64, curios: Vec<CurioItem>) {
        self.vault.fragments = self.vault.fragments.saturating_add(fragments);
        self.vault.curios.extend(curios);
    }

    fn distribute_evenly(&mut self, recipients: &[SeatId], fragments: u64, curios: Vec<CurioItem>) {
        if recipients.is_empty() {
            self.return_to_vault(fragments, curios);
            return;
        }
        let n = recipients.len() as u64;
        let base = fragments / n;
        let rem = fragments % n;
        for (idx, &seat) in recipients.iter().enumerate() {
            let bonus = u64::from((idx as u64) < rem);
            if let Some(p) = self.players.get_mut(&seat) {
                p.fragments = p.fragments.saturating_add(base.saturating_add(bonus));
            }
        }
        for (idx, curio) in curios.into_iter().enumerate() {
            let seat = recipients[idx % recipients.len()];
            if let Some(p) = self.players.get_mut(&seat) {
                p.curios.push(curio);
            }
        }
    }

    fn return_all_escrow_to_vault(&mut self) {
        let keys: Vec<SeatId> = self.bounty_escrow.keys().copied().collect();
        for key in keys {
            let (frags, curios) = self.take_escrow(key);
            self.return_to_vault(frags, curios);
        }
    }

    fn evaluate_outcome(&mut self) {
        if self.phase == RaidPhase::Finished {
            return;
        }

        let alive_seats: Vec<SeatId> = self
            .players
            .values()
            .filter(|p| p.is_alive())
            .map(|p| p.seat)
            .collect();

        if alive_seats.is_empty() {
            self.return_all_escrow_to_vault();
            self.escalation_stage = EscalationStage::BossWipe;
            self.narrator_log.push(build_narrator_callout(
                EscalationStage::BossWipe,
                &self.boss.name,
                self.vault.fragments,
            ));
            self.outcome = Some(RaidOutcome::BossWipe {
                boss_hp_remaining: self.boss.hp,
            });
            self.phase = RaidPhase::Finished;
            return;
        }

        match self.alliance_state.clone() {
            AllianceState::CoopRaiders => {
                if self.boss.is_defeated() {
                    let mut payout_order = alive_seats.clone();
                    if let Some(killer) = self.boss.killed_by {
                        prioritize_seat(&mut payout_order, killer);
                    }
                    let frags = self.vault.fragments;
                    self.vault.fragments = 0;
                    let curios: Vec<CurioItem> = std::mem::take(&mut self.vault.curios);
                    self.distribute_evenly(&payout_order, frags, curios);
                    self.escalation_stage = EscalationStage::CoopVictory;
                    self.narrator_log.push(build_narrator_callout(
                        EscalationStage::CoopVictory,
                        "Astral Crew",
                        frags,
                    ));
                    let agendas_completed = self.completed_agendas();
                    self.outcome = Some(RaidOutcome::CoopJointVictory {
                        survivors: alive_seats,
                        agendas_completed,
                    });
                    self.phase = RaidPhase::Finished;
                }
            }
            AllianceState::ArchTraitorVsLoyalists { traitor } => {
                let traitor_alive = self.players.get(&traitor).is_some_and(|p| p.is_alive());
                let loyalists_alive: Vec<SeatId> = alive_seats
                    .iter()
                    .copied()
                    .filter(|&s| s != traitor)
                    .collect();

                if traitor_alive && loyalists_alive.is_empty() {
                    let (ef, ec) = self.take_escrow(traitor);
                    let vf = self.vault.fragments;
                    self.vault.fragments = 0;
                    let vc: Vec<CurioItem> = std::mem::take(&mut self.vault.curios);
                    let loot_escaped = if let Some(p) = self.players.get_mut(&traitor) {
                        p.fragments = p.fragments.saturating_add(vf).saturating_add(ef);
                        p.curios.extend(vc);
                        p.curios.extend(ec);
                        p.total_fragments()
                    } else {
                        0
                    };
                    let traitor_name = self
                        .players
                        .get(&traitor)
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| format!("Seat {}", traitor.0));
                    self.escalation_stage = EscalationStage::TraitorVictory;
                    self.narrator_log.push(build_narrator_callout(
                        EscalationStage::TraitorVictory,
                        &traitor_name,
                        loot_escaped,
                    ));
                    let agendas_completed = self.completed_agendas();
                    self.outcome = Some(RaidOutcome::ArchTraitorHeistVictory {
                        traitor,
                        reason: TraitorVictoryReason::EliminatedAllLoyalists,
                        loot_escaped,
                        agendas_completed,
                    });
                    self.phase = RaidPhase::Finished;
                } else if self.boss.is_defeated() {
                    if self.boss.killed_by == Some(traitor) && traitor_alive {
                        let (ef, ec) = self.take_escrow(traitor);
                        let vf = self.vault.fragments;
                        self.vault.fragments = 0;
                        let vc: Vec<CurioItem> = std::mem::take(&mut self.vault.curios);
                        let loot_escaped = if let Some(p) = self.players.get_mut(&traitor) {
                            p.fragments = p.fragments.saturating_add(vf).saturating_add(ef);
                            p.curios.extend(vc);
                            p.curios.extend(ec);
                            p.total_fragments()
                        } else {
                            0
                        };
                        let traitor_name = self
                            .players
                            .get(&traitor)
                            .map(|p| p.name.clone())
                            .unwrap_or_else(|| format!("Seat {}", traitor.0));
                        self.escalation_stage = EscalationStage::TraitorVictory;
                        self.narrator_log.push(build_narrator_callout(
                            EscalationStage::TraitorVictory,
                            &traitor_name,
                            loot_escaped,
                        ));
                        let agendas_completed = self.completed_agendas();
                        self.outcome = Some(RaidOutcome::ArchTraitorHeistVictory {
                            traitor,
                            reason: TraitorVictoryReason::StoleBossKillingBlow,
                            loot_escaped,
                            agendas_completed,
                        });
                        self.phase = RaidPhase::Finished;
                    } else {
                        // Loyalists killed the boss -> joint co-op victory for surviving loyalists!
                        self.return_all_escrow_to_vault();
                        let mut payout_order = loyalists_alive.clone();
                        if let Some(killer) = self.boss.killed_by {
                            prioritize_seat(&mut payout_order, killer);
                        }
                        let vf = self.vault.fragments;
                        self.vault.fragments = 0;
                        let vc: Vec<CurioItem> = std::mem::take(&mut self.vault.curios);
                        self.distribute_evenly(&payout_order, vf, vc);
                        self.escalation_stage = EscalationStage::CoopVictory;
                        self.narrator_log.push(build_narrator_callout(
                            EscalationStage::CoopVictory,
                            "Loyalists",
                            vf,
                        ));
                        let agendas_completed = self.completed_agendas();
                        self.outcome = Some(RaidOutcome::CoopJointVictory {
                            survivors: loyalists_alive,
                            agendas_completed,
                        });
                        self.phase = RaidPhase::Finished;
                    }
                }
            }
            AllianceState::AllAgainstAll => {
                if alive_seats.len() == 1 {
                    let winner = alive_seats[0];
                    self.award_ffa_winner(winner);
                } else if self.boss.is_defeated() {
                    let winner = alive_seats
                        .iter()
                        .copied()
                        .max_by_key(|&seat| {
                            let Some(p) = self.players.get(&seat) else {
                                return (0u64, 0u8, 0usize, std::cmp::Reverse(seat.0));
                            };
                            (
                                p.total_fragments(),
                                u8::from(p.boss_killing_blow),
                                p.total_curio_count(),
                                std::cmp::Reverse(seat.0),
                            )
                        })
                        .unwrap_or(alive_seats[0]);
                    self.award_ffa_winner(winner);
                }
            }
        }
    }

    fn award_ffa_winner(&mut self, winner: SeatId) {
        self.return_all_escrow_to_vault();
        let vf = self.vault.fragments;
        self.vault.fragments = 0;
        let vc: Vec<CurioItem> = std::mem::take(&mut self.vault.curios);
        if let Some(p) = self.players.get_mut(&winner) {
            p.fragments = p.fragments.saturating_add(vf);
            p.curios.extend(vc);
        }
        let winner_name = self
            .players
            .get(&winner)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("Seat {}", winner.0));
        self.escalation_stage = EscalationStage::FfaVictory;
        self.narrator_log.push(build_narrator_callout(
            EscalationStage::FfaVictory,
            &winner_name,
            vf,
        ));
        let agendas_completed = self.completed_agendas();
        self.outcome = Some(RaidOutcome::FfaLastRaccoonStanding {
            winner,
            agendas_completed,
        });
        self.phase = RaidPhase::Finished;
    }
}

fn compute_cut(available: u64, pct: u64) -> u64 {
    if available == 0 || pct == 0 {
        return 0;
    }
    let cut = (u128::from(available) * u128::from(pct)) / 100;
    u64::try_from(cut)
        .unwrap_or(available)
        .max(1)
        .min(available)
}

fn prioritize_seat(order: &mut Vec<SeatId>, first: SeatId) {
    if let Some(pos) = order.iter().position(|&s| s == first) {
        let item = order.remove(pos);
        order.insert(0, item);
    }
}
