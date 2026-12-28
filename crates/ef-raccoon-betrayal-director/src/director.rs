//! Core Trashy Raccoon 1v3 betrayal director orchestrating hidden contracts, suspicion,
//! Heel-Turn audio shifts, emergency vote-kicks, and conserved settlement.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::PlayerId;
use ef_pvpve_betrayal_engine::{
    BetrayalEvent, BetrayalPlan, DEFAULT_AHA_ANNOUNCEMENT_CUE, DamageOutcome, MAX_LOOT_HEIST_PCT,
    MIN_LOOT_HEIST_PCT, PvPvERaidSession, arm_betrayal_plan, derive_secret_token,
    trigger_raccoon_betrayal,
};
use ef_roguelike_pvpve::{
    Allegiance, BETRAYAL_STINGER_CUE, BetrayalLobbyRule, BetrayalMode,
    DEFAULT_EXTRACTION_STASH_TARGET, FALSE_ACCUSATION_CHAOS_DELTA, FALSE_ACCUSATION_COMPENSATION,
    PvPvERaidState, SuspicionTier, TRUE_ACCUSATION_BOUNTY, UNMASK_SUSPICION_THRESHOLD,
    redact_pvpve_for_seat,
};
use serde::{Deserialize, Serialize};

use crate::audio::{AudioShiftCue, MusicPhase};
use crate::contracts::{ContractProgress, ContractTriggerEvent, DefectionContract};
use crate::error::DirectorError;
use crate::redaction::{
    DirectorRedactedView, DirectorSeatView, RedactionViolation, audit_view_zero_leak,
};
use crate::settlement::{DirectorOutcome, DirectorPayoutLedger, settle_director_ledger};

/// Default mid-boss HP percentage threshold triggering the Heel-Turn (`<= 55%` max HP).
pub const DEFAULT_HEEL_TURN_HP_PCT: u32 = 55;

/// Whether automatic mid-boss Heel-Turn triggers during co-op turns by default.
pub const MID_BOSS_HEEL_TURN_ENABLED_DEFAULT: bool = true;

/// Conserved gold penalty transferred from accusing voters to an innocent on a false vote-kick.
pub const FALSE_VOTE_PENALTY_GOLD: u32 = FALSE_ACCUSATION_COMPENSATION;

/// Conserved gold bounty seized from the covert traitor's stash on a true emergency reveal vote.
pub const TRUE_VOTE_BOUNTY_SEIZE_GOLD: u32 = TRUE_ACCUSATION_BOUNTY;

/// Containment HP damage applied when a passed emergency vote targets the traitor.
pub const EMERGENCY_VOTE_CONTAINMENT_DAMAGE: u32 = 10;

/// Lifecycle phase of [`RaccoonBetrayalDirector`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectorPhase {
    /// Pre-raid staging lobby prior to starting the boss fight.
    PreRaidLobby,
    /// Cooperative boss raid with the Trashy Raccoon still hidden.
    CoOpRaid,
    /// Mid-boss Heel-Turn triggered; betrayal is public and music shifted.
    HeelTurnBetrayal,
    /// Climactic 1v3 Final Heist showdown.
    FinalHeist,
    /// Absorbing terminal outcome ready for or already settled.
    Settled(DirectorOutcome),
}

impl DirectorPhase {
    /// Returns `true` when the raid has reached a terminal outcome.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Settled(_))
    }

    /// Returns `true` when combat turns and boss attacks are legal.
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(
            self,
            Self::CoOpRaid | Self::HeelTurnBetrayal | Self::FinalHeist
        )
    }
}

/// Resolution category of an emergency vote-kick/reveal session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoteOutcome {
    /// Vote failed to reach strict majority; raid continues with minor chaos increase.
    FailedNoQuorum,
    /// Majority rightly exposed the covert Trashy Raccoon and triggered Heel-Turn with penalty.
    TraitorRevealedAndPenalized,
    /// Majority voted to contain an already-revealed traitor, dealing containment damage.
    TraitorContained,
    /// Majority wrongly targeted an innocent Loyalist; conserved restitution paid and chaos raised.
    InnocentFalselyKicked,
}

/// Public audit record emitted after resolving an emergency vote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoteResolution {
    /// Raid turn when the vote occurred.
    pub turn: u32,
    /// Seat initiating the emergency vote.
    pub caller: PlayerId,
    /// Target seat nominated for kick/reveal.
    pub target: PlayerId,
    /// Count of `yes` ballots cast.
    pub yes_votes: usize,
    /// Count of `no` ballots cast.
    pub no_votes: usize,
    /// Required strict majority threshold (`> eligible / 2`).
    pub required_yes: usize,
    /// Final vote outcome.
    pub outcome: VoteOutcome,
    /// Conserved gold transferred between seats by this vote resolution.
    pub penalty_gold_transferred: u32,
    /// Chaos meter delta applied by this vote.
    pub chaos_delta: u32,
    /// Audio shift cue emitted if the vote forced a Heel-Turn reveal.
    pub audio_cue_emitted: Option<AudioShiftCue>,
}

/// Authoritative real-time 1v3 Trashy Raccoon betrayal director.
#[derive(Debug, Clone)]
pub struct RaccoonBetrayalDirector {
    session: PvPvERaidSession,
    pvpve_state: PvPvERaidState,
    traitor_seat: PlayerId,
    secret_token: String,
    contract: DefectionContract,
    phase: DirectorPhase,
    music_phase: MusicPhase,
    turn: u32,
    revealed: bool,
    reveal_turn: Option<u32>,
    skimmed_gold: u32,
    suspicion_scores: BTreeMap<PlayerId, u8>,
    vote_penalties_paid: BTreeMap<PlayerId, u32>,
    vote_ejected_seats: BTreeSet<PlayerId>,
    audio_cues: Vec<AudioShiftCue>,
    contract_events: Vec<ContractTriggerEvent>,
    vote_history: Vec<VoteResolution>,
    last_betrayal_event: Option<BetrayalEvent>,
    auto_heel_turn: bool,
    heel_turn_hp_pct: u32,
}

impl RaccoonBetrayalDirector {
    /// Creates a new deterministic 4-player Co-Op vs 1v3 Trashy Raccoon betrayal raid.
    ///
    /// The `seed` deterministically selects the covert traitor seat and hidden defection contract.
    #[allow(clippy::too_many_arguments)]
    pub fn new_1v3(
        session_id: impl Into<String>,
        seed: u64,
        boss_name: impl Into<String>,
        base_boss_hp: u32,
        starting_gold: u32,
        initial_team_vault: u32,
        base_heist_pct: u8,
    ) -> Result<Self, DirectorError> {
        if !(MIN_LOOT_HEIST_PCT..=MAX_LOOT_HEIST_PCT).contains(&base_heist_pct) {
            return Err(DirectorError::InvalidLootHeistPct {
                pct: base_heist_pct,
            });
        }

        let session_id_str = session_id.into();
        let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
        let rule = BetrayalLobbyRule::PvPvEBetrayalEnabled {
            extraction_stash_target: DEFAULT_EXTRACTION_STASH_TARGET,
            max_syndicate_size: 2,
        };

        let mut session = PvPvERaidSession::new(
            session_id_str.clone(),
            seats.clone(),
            rule,
            boss_name,
            base_boss_hp,
            starting_gold,
            initial_team_vault,
        )?;
        let _ = session.start_boss_fight()?;

        let traitor_idx = usize::try_from(seed % 4).unwrap_or(0);
        let traitor_seat = seats[traitor_idx];
        let secret_token = derive_secret_token(&session_id_str, traitor_seat, seed);
        let plan = BetrayalPlan::new(traitor_seat, base_heist_pct, DEFAULT_AHA_ANNOUNCEMENT_CUE)?;
        arm_betrayal_plan(&mut session, plan, secret_token.clone())?;

        let contract = DefectionContract::assign_for_seed(&session_id_str, seed);

        let squad_hp: u32 = session.seats.values().fold(0u32, |acc, seat| {
            acc.saturating_add(u32::try_from(seat.hp.max(0)).unwrap_or(0))
        });
        let mut pvpve_state =
            PvPvERaidState::new(rule, seats.iter().copied(), initial_team_vault, squad_hp);
        pvpve_state.seats.insert(
            traitor_seat,
            Allegiance::CovertRaccoon {
                suspicion: 0,
                stolen_gold: 0,
                contraband_curios: Vec::new(),
            },
        );

        let mut suspicion_scores = BTreeMap::new();
        for seat in seats {
            suspicion_scores.insert(seat, 0);
        }

        Ok(Self {
            session,
            pvpve_state,
            traitor_seat,
            secret_token,
            contract,
            phase: DirectorPhase::PreRaidLobby,
            music_phase: MusicPhase::CoOpRaid,
            turn: 0,
            revealed: false,
            reveal_turn: None,
            skimmed_gold: 0,
            suspicion_scores,
            vote_penalties_paid: BTreeMap::new(),
            vote_ejected_seats: BTreeSet::new(),
            audio_cues: Vec::new(),
            contract_events: Vec::new(),
            vote_history: Vec::new(),
            last_betrayal_event: None,
            auto_heel_turn: MID_BOSS_HEEL_TURN_ENABLED_DEFAULT,
            heel_turn_hp_pct: DEFAULT_HEEL_TURN_HP_PCT,
        })
    }

    /// Configures whether the mid-boss HP threshold automatically fires Heel-Turn during turns.
    pub fn set_auto_heel_turn(&mut self, enabled: bool) {
        self.auto_heel_turn = enabled;
    }

    /// Configures the mid-boss HP percentage threshold (`1..=99`) for Heel-Turn triggering.
    pub fn set_heel_turn_hp_pct(&mut self, pct: u32) {
        self.heel_turn_hp_pct = pct.clamp(1, 99);
    }

    /// Transitions from `PreRaidLobby` into active `CoOpRaid` and emits the opening music stem.
    pub fn start_raid(&mut self) -> Result<AudioShiftCue, DirectorError> {
        if self.phase != DirectorPhase::PreRaidLobby {
            return Err(DirectorError::InvalidPhase {
                expected: "pre_raid_lobby",
                actual: self.phase,
            });
        }
        self.phase = DirectorPhase::CoOpRaid;
        self.music_phase = MusicPhase::CoOpRaid;
        let cue = AudioShiftCue::opening_coop(self.turn);
        self.audio_cues.push(cue.clone());
        Ok(cue)
    }

    /// Returns the current lifecycle phase.
    #[must_use]
    pub const fn phase(&self) -> DirectorPhase {
        self.phase
    }

    /// Returns the current music phase.
    #[must_use]
    pub const fn music_phase(&self) -> MusicPhase {
        self.music_phase
    }

    /// Returns the current turn number.
    #[must_use]
    pub const fn turn(&self) -> u32 {
        self.turn
    }

    /// Returns the raid session identifier.
    #[must_use]
    pub fn session_id(&self) -> &str {
        &self.session.session_id
    }

    /// Returns the authoritative covert/revealed traitor seat (for server/audit/test use only).
    #[must_use]
    pub const fn authoritative_traitor(&self) -> PlayerId {
        self.traitor_seat
    }

    /// Returns `true` once the traitor has been publicly revealed.
    #[must_use]
    pub const fn is_revealed(&self) -> bool {
        self.revealed
    }

    /// Returns the turn on which the betrayal was revealed, if any.
    #[must_use]
    pub const fn reveal_turn(&self) -> Option<u32> {
        self.reveal_turn
    }

    /// Returns a reference to the authoritative hidden defection contract.
    #[must_use]
    pub const fn authoritative_contract(&self) -> &DefectionContract {
        &self.contract
    }

    /// Returns current remaining boss HP.
    #[must_use]
    pub const fn boss_hp(&self) -> i32 {
        self.session.boss_hp
    }

    /// Returns maximum scaled boss HP.
    #[must_use]
    pub const fn boss_max_hp(&self) -> u32 {
        self.session.boss_max_hp
    }

    /// Returns the mid-boss HP value at or below which Heel-Turn is legal.
    #[must_use]
    pub fn heel_turn_threshold_hp(&self) -> i32 {
        let raw = (u64::from(self.session.boss_max_hp) * u64::from(self.heel_turn_hp_pct)) / 100;
        i32::try_from(raw).unwrap_or(i32::MAX)
    }

    /// Returns total gold currently in circulation across all seats, vault, and escrow.
    #[must_use]
    pub fn total_gold_in_circulation(&self) -> u64 {
        self.session.total_gold_in_circulation()
    }

    /// Returns the initial conserved gold pool captured at session creation.
    #[must_use]
    pub fn initial_gold_pool(&self) -> u64 {
        u64::from(self.session.initial_total_gold)
    }

    /// Returns all emitted audio shift cues in chronological order.
    #[must_use]
    pub fn audio_cues(&self) -> &[AudioShiftCue] {
        &self.audio_cues
    }

    /// Returns all triggered hidden defection contract events.
    #[must_use]
    pub fn contract_events(&self) -> &[ContractTriggerEvent] {
        &self.contract_events
    }

    /// Returns the resolved betrayal event emitted at Heel-Turn, if triggered.
    #[must_use]
    pub const fn betrayal_event(&self) -> Option<&BetrayalEvent> {
        self.last_betrayal_event.as_ref()
    }

    /// Returns the ordered emergency vote history.
    #[must_use]
    pub fn vote_history(&self) -> &[VoteResolution] {
        &self.vote_history
    }

    /// Returns the current suspicion score for `seat` (server/test inspection only).
    #[must_use]
    pub fn suspicion_score(&self, seat: PlayerId) -> u8 {
        self.suspicion_scores.get(&seat).copied().unwrap_or(0)
    }

    /// Returns the table chaos meter.
    #[must_use]
    pub const fn chaos_meter(&self) -> u32 {
        self.pvpve_state.chaos_meter
    }

    /// Returns whether `seat` is currently alive in the raid.
    #[must_use]
    pub fn is_seat_alive(&self, seat: PlayerId) -> bool {
        self.session.seats.get(&seat).is_some_and(|s| s.alive)
    }

    /// Returns the living loyalist seat IDs in deterministic order.
    #[must_use]
    pub fn living_loyalists(&self) -> Vec<PlayerId> {
        self.session
            .seats
            .iter()
            .filter_map(|(&id, s)| (s.alive && id != self.traitor_seat).then_some(id))
            .collect()
    }

    /// Executes a cooperative combat round, advancing the turn counter, applying player damage
    /// to the raid boss, applying optional boss AoE, evaluating hidden contract triggers, and
    /// firing the mid-boss Heel-Turn if enabled and HP drops to/below the threshold.
    pub fn execute_coop_turn(
        &mut self,
        boss_attacks: &[(PlayerId, u32)],
        boss_aoe_damage: u32,
    ) -> Result<(Vec<ContractTriggerEvent>, Option<AudioShiftCue>), DirectorError> {
        if !self.phase.is_active() {
            return Err(DirectorError::InvalidPhase {
                expected: "co_op_raid, heel_turn_betrayal, or final_heist",
                actual: self.phase,
            });
        }
        self.turn = self.turn.saturating_add(1);

        for &(attacker, dmg) in boss_attacks {
            if dmg > 0 && self.is_seat_alive(attacker) && !self.session.phase.is_terminal() {
                let _ = self.session.attack_boss(attacker, dmg)?;
            }
        }

        if boss_aoe_damage > 0 && !self.session.phase.is_terminal() {
            let _ = self.session.apply_boss_aoe(boss_aoe_damage)?;
        }

        self.sync_pvpve_snapshot();
        let mut emitted_contracts = Vec::new();
        if let Some(ev) = self.evaluate_contract(false) {
            emitted_contracts.push(ev);
        }

        let mut shift_cue = None;
        if self.session.phase.is_terminal() {
            self.promote_terminal_phase();
        } else if self.auto_heel_turn
            && !self.revealed
            && self.phase == DirectorPhase::CoOpRaid
            && self.session.boss_hp <= self.heel_turn_threshold_hp()
        {
            shift_cue = Some(self.trigger_mid_boss_heel_turn(false)?);
        }

        Ok((emitted_contracts, shift_cue))
    }

    /// Executes a covert gold skim from the shared team vault into the traitor's personal stash.
    ///
    /// Strictly conserves total gold (`team_vault_gold -> traitor.personal_gold`), raises covert
    /// suspicion, evaluates hidden contracts, and auto-unmasks if suspicion reaches `100`.
    pub fn perform_covert_skim(
        &mut self,
        actor: PlayerId,
        amount: u32,
    ) -> Result<(u32, Option<ContractTriggerEvent>, Option<AudioShiftCue>), DirectorError> {
        if self.phase != DirectorPhase::CoOpRaid || self.revealed {
            return Err(DirectorError::UnauthorizedCovertAction(actor));
        }
        if actor != self.traitor_seat || !self.is_seat_alive(actor) {
            return Err(DirectorError::UnauthorizedCovertAction(actor));
        }
        let actual = amount.min(self.session.team_vault_gold);
        if actual == 0 {
            return Ok((0, None, None));
        }

        self.session.team_vault_gold = self.session.team_vault_gold.saturating_sub(actual);
        if let Some(seat) = self.session.seats.get_mut(&actor) {
            seat.personal_gold = seat.personal_gold.saturating_add(actual);
        }
        self.skimmed_gold = self.skimmed_gold.saturating_add(actual);

        let delta = u8::try_from((actual / 2).clamp(10, 100)).unwrap_or(100);
        let new_suspicion = self
            .suspicion_scores
            .get(&actor)
            .copied()
            .unwrap_or(0)
            .saturating_add(delta);
        self.suspicion_scores.insert(actor, new_suspicion);

        self.sync_pvpve_snapshot();
        let contract_ev = self.evaluate_contract(false);

        let cue = if new_suspicion >= UNMASK_SUSPICION_THRESHOLD {
            Some(self.trigger_mid_boss_heel_turn(true)?)
        } else {
            None
        };

        Ok((actual, contract_ev, cue))
    }

    /// Triggers the mid-boss Heel-Turn transition (`CoOpRaid -> HeelTurnBetrayal`), invoking
    /// `ef_pvpve_betrayal_engine::trigger_raccoon_betrayal` atomically and emitting the audio
    /// shift cue paired with `BETRAYAL_STINGER_CUE`.
    pub fn trigger_mid_boss_heel_turn(
        &mut self,
        force: bool,
    ) -> Result<AudioShiftCue, DirectorError> {
        if self.phase != DirectorPhase::CoOpRaid || self.revealed {
            return Err(DirectorError::InvalidPhase {
                expected: "co_op_raid (unrevealed)",
                actual: self.phase,
            });
        }
        if !force {
            let threshold_hp = self.heel_turn_threshold_hp();
            if self.session.boss_hp > threshold_hp {
                return Err(DirectorError::HeelTurnThresholdNotReached {
                    boss_hp: self.session.boss_hp,
                    boss_max_hp: self.session.boss_max_hp,
                    threshold_hp,
                });
            }
        }

        // Evaluate SuspicionShadow or other pre-reveal triggers right as Heel-Turn fires.
        let _ = self.evaluate_contract(true);

        // Apply contract bonus heist percentage (strictly clamped inside 35..=60).
        if self.contract.completed
            && let Some(entry) = self.session.secret_plans.get_mut(&self.traitor_seat)
        {
            entry.plan.loot_heist_pct = entry
                .plan
                .loot_heist_pct
                .saturating_add(self.contract.bonus_heist_pct_points)
                .clamp(MIN_LOOT_HEIST_PCT, MAX_LOOT_HEIST_PCT);
        }

        let betrayal_ev =
            trigger_raccoon_betrayal(&mut self.session, self.traitor_seat, &self.secret_token)?;
        self.last_betrayal_event = Some(betrayal_ev);
        self.revealed = true;
        self.reveal_turn = Some(self.turn);
        self.phase = DirectorPhase::HeelTurnBetrayal;
        self.music_phase = MusicPhase::HeelTurnBetrayal;
        self.sync_pvpve_snapshot();

        let cue = AudioShiftCue::heel_turn(self.turn, BETRAYAL_STINGER_CUE);
        self.audio_cues.push(cue.clone());
        Ok(cue)
    }

    /// Transitions music and phase from `HeelTurnBetrayal` to the climactic `FinalHeist`.
    pub fn enter_final_heist(&mut self) -> Result<AudioShiftCue, DirectorError> {
        if self.phase != DirectorPhase::HeelTurnBetrayal {
            return Err(DirectorError::InvalidPhase {
                expected: "heel_turn_betrayal",
                actual: self.phase,
            });
        }
        if !self.music_phase.can_transition_to(MusicPhase::FinalHeist) {
            return Err(DirectorError::InvalidMusicTransition {
                from: self.music_phase,
                to: MusicPhase::FinalHeist,
            });
        }
        self.phase = DirectorPhase::FinalHeist;
        self.music_phase = MusicPhase::FinalHeist;
        let cue = AudioShiftCue::final_heist(self.turn);
        self.audio_cues.push(cue.clone());
        Ok(cue)
    }

    /// Resolves an emergency vote-kick/reveal session with strict majority quorum and strictly
    /// conserved integer gold penalties.
    pub fn call_emergency_vote(
        &mut self,
        caller: PlayerId,
        target: PlayerId,
        ballots: &[(PlayerId, bool)],
    ) -> Result<VoteResolution, DirectorError> {
        if !self.phase.is_active() {
            return Err(DirectorError::InvalidPhase {
                expected: "co_op_raid, heel_turn_betrayal, or final_heist",
                actual: self.phase,
            });
        }
        if !self.session.seats.contains_key(&caller) {
            return Err(DirectorError::UnknownSeat(caller));
        }
        if !self.session.seats.contains_key(&target) {
            return Err(DirectorError::UnknownSeat(target));
        }
        if caller == target {
            return Err(DirectorError::SelfVoteTarget(caller));
        }
        if ballots.is_empty() {
            return Err(DirectorError::EmptyBallots);
        }

        let mut seen = BTreeSet::new();
        let mut yes_voters = Vec::new();
        let mut no_votes = 0usize;
        for &(voter, vote_yes) in ballots {
            if !self.session.seats.contains_key(&voter) {
                return Err(DirectorError::UnknownSeat(voter));
            }
            if !seen.insert(voter) {
                return Err(DirectorError::DuplicateBallot(voter));
            }
            if self.is_seat_alive(voter) {
                if vote_yes {
                    yes_voters.push(voter);
                } else {
                    no_votes = no_votes.saturating_add(1);
                }
            }
        }
        if yes_voters.is_empty() && no_votes == 0 {
            return Err(DirectorError::EmptyBallots);
        }

        let eligible = yes_voters.len() + no_votes;
        let required_yes = (eligible / 2) + 1;
        let yes_votes = yes_voters.len();

        let (outcome, penalty_gold_transferred, chaos_delta, audio_cue_emitted) =
            if yes_votes < required_yes {
                self.pvpve_state.chaos_meter = self.pvpve_state.chaos_meter.saturating_add(2);
                (VoteOutcome::FailedNoQuorum, 0, 2, None)
            } else if target == self.traitor_seat && !self.revealed {
                // True emergency reveal! Trigger Heel-Turn before mutating gold so errors
                // cannot leave partial bounty transfers behind.
                let cue = self.trigger_mid_boss_heel_turn(true)?;
                let seized = self.transfer_gold_conserved(
                    self.traitor_seat,
                    caller,
                    TRUE_VOTE_BOUNTY_SEIZE_GOLD,
                    true,
                );
                if let Some(seat) = self.session.seats.get_mut(&self.traitor_seat) {
                    let dmg = i32::try_from(EMERGENCY_VOTE_CONTAINMENT_DAMAGE).unwrap_or(10);
                    seat.hp = seat.hp.saturating_sub(dmg).max(1);
                }
                self.vote_ejected_seats.insert(target);
                self.sync_pvpve_snapshot();
                (
                    VoteOutcome::TraitorRevealedAndPenalized,
                    seized,
                    0,
                    Some(cue),
                )
            } else if target == self.traitor_seat && self.revealed {
                // Already revealed traitor gets voted for containment damage (may eliminate).
                // Resolve the containment strike before seizing gold so errors stay atomic.
                let dmg = EMERGENCY_VOTE_CONTAINMENT_DAMAGE;
                if self.is_seat_alive(self.traitor_seat) {
                    let _ = self.session.attack_seat(caller, self.traitor_seat, dmg)?;
                }
                let seized = self.transfer_gold_conserved(
                    self.traitor_seat,
                    caller,
                    TRUE_VOTE_BOUNTY_SEIZE_GOLD / 2,
                    true,
                );
                self.vote_ejected_seats.insert(target);
                self.sync_pvpve_snapshot();
                if self.session.phase.is_terminal() {
                    self.promote_terminal_phase();
                }
                (VoteOutcome::TraitorContained, seized, 0, None)
            } else {
                // False vote-kick against an innocent Loyalist! Conserved penalty transfer
                // from caller (then yes-voters deterministically) to the wronged target.
                let mut remaining = FALSE_VOTE_PENALTY_GOLD;
                let mut paid_total = 0u32;
                let mut payers = Vec::with_capacity(yes_voters.len() + 1);
                payers.push(caller);
                for &v in &yes_voters {
                    if v != caller && v != target {
                        payers.push(v);
                    }
                }
                for payer in payers {
                    if remaining == 0 {
                        break;
                    }
                    let moved = self.transfer_gold_conserved(payer, target, remaining, true);
                    paid_total = paid_total.saturating_add(moved);
                    remaining = remaining.saturating_sub(moved);
                }
                self.vote_ejected_seats.insert(target);
                self.pvpve_state.chaos_meter = self
                    .pvpve_state
                    .chaos_meter
                    .saturating_add(FALSE_ACCUSATION_CHAOS_DELTA);
                self.pvpve_state.table_compensation_paid = self
                    .pvpve_state
                    .table_compensation_paid
                    .saturating_add(paid_total);
                self.sync_pvpve_snapshot();
                (
                    VoteOutcome::InnocentFalselyKicked,
                    paid_total,
                    FALSE_ACCUSATION_CHAOS_DELTA,
                    None,
                )
            };

        let resolution = VoteResolution {
            turn: self.turn,
            caller,
            target,
            yes_votes,
            no_votes,
            required_yes,
            outcome,
            penalty_gold_transferred,
            chaos_delta,
            audio_cue_emitted,
        };
        self.vote_history.push(resolution.clone());
        Ok(resolution)
    }

    /// Resolves a PvP strike between opposing factions once betrayal is revealed.
    pub fn resolve_combat_attack_seat(
        &mut self,
        attacker: PlayerId,
        target: PlayerId,
        damage: u32,
    ) -> Result<DamageOutcome, DirectorError> {
        if !self.phase.is_active() {
            return Err(DirectorError::InvalidPhase {
                expected: "active raid phase",
                actual: self.phase,
            });
        }
        let outcome = self.session.attack_seat(attacker, target, damage)?;
        self.sync_pvpve_snapshot();
        if self.session.phase.is_terminal() {
            self.promote_terminal_phase();
        }
        Ok(outcome)
    }

    /// Resolves a direct strike from a living seat against the raid boss.
    pub fn resolve_combat_attack_boss(
        &mut self,
        attacker: PlayerId,
        damage: u32,
    ) -> Result<DamageOutcome, DirectorError> {
        if !self.phase.is_active() {
            return Err(DirectorError::InvalidPhase {
                expected: "active raid phase",
                actual: self.phase,
            });
        }
        let outcome = self.session.attack_boss(attacker, damage)?;
        self.sync_pvpve_snapshot();
        if self.session.phase.is_terminal() {
            self.promote_terminal_phase();
        }
        Ok(outcome)
    }

    /// Resolves AoE boss damage across all living seats.
    pub fn resolve_boss_aoe(
        &mut self,
        damage_per_seat: u32,
    ) -> Result<Vec<DamageOutcome>, DirectorError> {
        if !self.phase.is_active() {
            return Err(DirectorError::InvalidPhase {
                expected: "active raid phase",
                actual: self.phase,
            });
        }
        let outcomes = self.session.apply_boss_aoe(damage_per_seat)?;
        self.sync_pvpve_snapshot();
        if self.session.phase.is_terminal() {
            self.promote_terminal_phase();
        }
        Ok(outcomes)
    }

    /// Settles a terminal raid into a strictly conserved [`DirectorPayoutLedger`].
    pub fn settle(&self) -> Result<DirectorPayoutLedger, DirectorError> {
        let ejected: Vec<PlayerId> = self.vote_ejected_seats.iter().copied().collect();
        settle_director_ledger(
            &self.session,
            self.traitor_seat,
            &ejected,
            &self.vote_penalties_paid,
        )
    }

    /// Projects the current authoritative state into a fog-of-war safe view for `viewer`.
    #[must_use]
    pub fn redact_for_seat(&self, viewer: PlayerId) -> DirectorRedactedView {
        let is_terminal = self.phase.is_terminal();
        let show_traitor_identity = self.revealed || is_terminal;
        let show_private_contract = viewer == self.traitor_seat || is_terminal;

        let seats = self
            .session
            .seats
            .iter()
            .map(|(&id, seat)| {
                let raw_suspicion = self.suspicion_scores.get(&id).copied().unwrap_or(0);
                let is_self = id == viewer;
                let exact_suspicion = if is_self || show_traitor_identity {
                    Some(raw_suspicion)
                } else {
                    None
                };
                let self_role_known = if is_self || show_traitor_identity {
                    Some(id == self.traitor_seat)
                } else {
                    None
                };

                let view = DirectorSeatView {
                    player_id: id,
                    alive: seat.alive,
                    suspicion_tier: SuspicionTier::from_suspicion(raw_suspicion),
                    exact_suspicion,
                    is_revealed_traitor: show_traitor_identity && id == self.traitor_seat,
                    self_role_known,
                    personal_gold: seat.personal_gold,
                    bounty_value: seat.bounty_value,
                    hp: seat.hp,
                    damage_dealt_to_boss: seat.damage_dealt_to_boss,
                    vote_ejected: self.vote_ejected_seats.contains(&id),
                };
                (id, view)
            })
            .collect();

        let private_contract = if show_private_contract {
            Some(self.contract.clone())
        } else {
            None
        };

        let private_objective_notes = if show_private_contract {
            vec![format!(
                "contract:{} completed={} turn={:?}",
                self.contract.kind.label(),
                self.contract.completed,
                self.contract.triggered_turn
            )]
        } else {
            Vec::new()
        };

        let pvpve_projection = redact_pvpve_for_seat(&self.pvpve_state, viewer);

        DirectorRedactedView {
            viewer,
            phase: self.phase,
            music_phase: self.music_phase,
            turn: self.turn,
            boss_hp: self.session.boss_hp,
            boss_max_hp: self.session.boss_max_hp,
            team_vault_gold: self.session.team_vault_gold,
            bounty_escrow_gold: self.session.bounty_escrow_gold,
            chaos_meter: self.pvpve_state.chaos_meter,
            revealed_traitor: show_traitor_identity.then_some(self.traitor_seat),
            private_contract,
            private_objective_notes,
            seats,
            pvpve_projection,
            emitted_audio_cues: self.audio_cues.clone(),
            vote_history: self.vote_history.clone(),
            economy_ledger_total: self.total_gold_in_circulation(),
        }
    }

    /// Audits every seat's redacted view simultaneously and returns any detected leaks.
    #[must_use]
    pub fn verify_all_views_redacted(&self) -> Vec<RedactionViolation> {
        let mut violations = Vec::new();
        for &seat_id in self.session.seats.keys() {
            let view = self.redact_for_seat(seat_id);
            violations.extend(audit_view_zero_leak(
                &view,
                self.traitor_seat,
                &self.contract.contract_id,
                &self.secret_token,
                self.revealed,
            ));
        }
        violations
    }

    fn evaluate_contract(&mut self, heel_turn_firing: bool) -> Option<ContractTriggerEvent> {
        let traitor_state = self.session.seats.get(&self.traitor_seat)?;
        let progress = ContractProgress {
            turn: self.turn,
            skimmed_gold: self.skimmed_gold,
            boss_damage_dealt: traitor_state.damage_dealt_to_boss,
            suspicion: self.suspicion_score(self.traitor_seat),
            personal_gold: traitor_state.personal_gold,
            heel_turn_firing,
        };
        let ev = self.contract.evaluate_trigger(progress)?;
        self.contract_events.push(ev.clone());
        Some(ev)
    }

    fn transfer_gold_conserved(
        &mut self,
        from: PlayerId,
        to: PlayerId,
        requested: u32,
        record_penalty: bool,
    ) -> u32 {
        if from == to || requested == 0 {
            return 0;
        }
        let available = self
            .session
            .seats
            .get(&from)
            .map_or(0, |seat| seat.personal_gold);
        let moved = requested.min(available);
        if moved == 0 {
            return 0;
        }
        if let Some(src) = self.session.seats.get_mut(&from) {
            src.personal_gold = src.personal_gold.saturating_sub(moved);
        }
        if let Some(dst) = self.session.seats.get_mut(&to) {
            dst.personal_gold = dst.personal_gold.saturating_add(moved);
        }
        if record_penalty {
            let entry = self.vote_penalties_paid.entry(from).or_insert(0);
            *entry = entry.saturating_add(moved);
        }
        moved
    }

    fn sync_pvpve_snapshot(&mut self) {
        self.pvpve_state.shared_loot_gold = self.session.team_vault_gold;
        self.pvpve_state.loyalist_squad_hp = self
            .session
            .seats
            .values()
            .filter(|s| s.alive && !s.is_betrayer)
            .fold(0u32, |acc, s| {
                acc.saturating_add(u32::try_from(s.hp.max(0)).unwrap_or(0))
            });
        self.pvpve_state
            .emitted_cues
            .clone_from(&self.session.emitted_cues);

        if let Some(traitor) = self.session.seats.get(&self.traitor_seat) {
            if self.revealed || traitor.is_betrayer {
                self.pvpve_state.seats.insert(
                    self.traitor_seat,
                    Allegiance::OvertRaccoon {
                        personal_hp: u32::try_from(traitor.hp.max(0)).unwrap_or(0),
                        bounty_gold: traitor.bounty_value,
                        stash_value: traitor.personal_gold,
                        mode: BetrayalMode::SoloHeist,
                    },
                );
            } else {
                let suspicion = self.suspicion_score(self.traitor_seat);
                self.pvpve_state.seats.insert(
                    self.traitor_seat,
                    Allegiance::CovertRaccoon {
                        suspicion,
                        stolen_gold: self.skimmed_gold,
                        contraband_curios: Vec::new(),
                    },
                );
            }
        }
    }

    fn promote_terminal_phase(&mut self) {
        if let Some(outcome) = DirectorOutcome::from_raid_phase(self.session.phase) {
            self.phase = DirectorPhase::Settled(outcome);
        }
    }
}
