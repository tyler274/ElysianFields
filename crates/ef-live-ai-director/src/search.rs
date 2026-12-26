//! Deterministic bounded MCTS / beam lookahead with UCB1 scoring and fast heuristic evaluation.

use std::collections::{BTreeMap, BTreeSet};

use ef_interactive_duel::{InteractiveSession, LegalAction};
use ef_mtg_bot_ai::{
    BotActionChoice, LegalActionFlags, SeatBoardSummary, ThreatAssessmentReport,
    choose_multiplayer_action, evaluate_multiplayer_threats,
};
use ef_mtg_rules::{COMMANDER_TAX_PER_CAST, LETHAL_COMMANDER_DAMAGE, PlayerId};
use serde::{Deserialize, Serialize};

use crate::error::{AiDirectorError, Result};
use crate::profiles::{AiProfile, DifficultyTier};

/// Base reward bonus granted when a candidate line achieves immediate lethal.
const LETHAL_BONUS_BASE: f64 = 1_000.0;

/// Portable deterministic FNV-1a 64-bit hash function (`wasm32`-clean, zero external deps).
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Deterministic SplitMix64 generator used exclusively for bounded rollout sampling.
#[derive(Debug, Clone, Copy)]
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Returns a deterministic unit sample in `[0.0, 1.0)`.
    fn next_unit_f64(&mut self) -> f64 {
        let bits = self.next_u64() >> 11;
        (bits as f64) * (1.0 / ((1_u64 << 53) as f64))
    }

    /// Returns a deterministic signed sample in `[-1.0, 1.0)`.
    fn next_signed_f64(&mut self) -> f64 {
        self.next_unit_f64() * 2.0 - 1.0
    }
}

/// Candidate tactical line evaluated by the bounded lookahead search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateAction {
    /// Stable action identifier (matches `ef-interactive-duel` action IDs when bridged).
    pub action_id: String,
    /// High-level bot action classification from `ef-mtg-bot-ai`.
    pub choice: BotActionChoice,
    /// Target opponent seat, if applicable.
    pub target_player: Option<PlayerId>,
    /// Base mana cost before CR 903.8 commander tax.
    pub mana_cost: u32,
    /// Net card-advantage delta (`+` draws/value, `-` card spent).
    pub card_delta: i32,
    /// Direct combat or burn damage dealt to `target_player`.
    pub damage_to_target: i32,
    /// Commander combat damage dealt to `target_player` (CR 903.10a).
    pub commander_damage_to_target: u32,
    /// Net life change for the evaluating player.
    pub life_delta_self: i32,
    /// Whether this action disrupts an active opponent combo line.
    pub disrupts_combo: bool,
    /// Whether this action casts the evaluator's commander from the command zone.
    pub casts_commander: bool,
    /// Political goodwill delta (`+` eases retaliation, `-` draws table aggro).
    pub political_favor_delta: i32,
    /// Short human-readable label for decision traces.
    pub label: String,
}

impl CandidateAction {
    /// Convenience constructor for a minimal candidate action.
    #[must_use]
    pub fn simple(
        action_id: impl Into<String>,
        choice: BotActionChoice,
        target_player: Option<PlayerId>,
        label: impl Into<String>,
    ) -> Self {
        Self {
            action_id: action_id.into(),
            choice,
            target_player,
            mana_cost: 0,
            card_delta: 0,
            damage_to_target: 0,
            commander_damage_to_target: 0,
            life_delta_self: 0,
            disrupts_combo: false,
            casts_commander: false,
            political_favor_delta: 0,
            label: label.into(),
        }
    }
}

/// Public board snapshot bridging `ef-mtg-bot-ai` seat summaries and CR 903 rules state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardSnapshot {
    /// Seat performing the decision search.
    pub evaluator: PlayerId,
    /// Current 1-based turn number.
    pub turn_number: u32,
    /// Observed public seat summaries.
    pub seats: Vec<SeatBoardSummary>,
    /// Prior casts from the command zone per player (for CR 903.8 commander tax).
    pub commander_casts_from_zone: BTreeMap<PlayerId, u32>,
    /// Cumulative commander combat damage already dealt by `evaluator` to each opponent.
    pub commander_damage_taken: BTreeMap<PlayerId, u32>,
    /// Mana currently available to `evaluator` this decision window.
    pub available_mana: u32,
    /// Total mana capacity `evaluator` controls this turn.
    pub max_mana: u32,
    /// Number of castable spells currently in `evaluator`'s hand.
    pub evaluator_spells_in_hand: u32,
    /// Whether `evaluator` holds instant-speed interaction.
    pub has_instant_interaction: bool,
    /// Compact legal action bitmask from `ef-mtg-bot-ai`.
    pub legal_flags: LegalActionFlags,
    /// Explicit candidate actions (when empty, generated deterministically from `legal_flags`).
    pub candidate_actions: Vec<CandidateAction>,
}

impl BoardSnapshot {
    /// Builds a snapshot from `seats` and `legal_flags` with sensible defaults.
    #[must_use]
    pub fn from_seats(
        evaluator: PlayerId,
        turn_number: u32,
        seats: Vec<SeatBoardSummary>,
        legal_flags: LegalActionFlags,
    ) -> Self {
        let eval_seat = seats.iter().find(|s| s.player == evaluator);
        let available_mana = eval_seat.map_or(0, |s| s.open_mana);
        let evaluator_spells_in_hand = eval_seat.map_or(0, |s| s.cards_in_hand as u32);
        Self {
            evaluator,
            turn_number,
            seats,
            commander_casts_from_zone: BTreeMap::new(),
            commander_damage_taken: BTreeMap::new(),
            available_mana,
            max_mana: available_mana,
            evaluator_spells_in_hand,
            has_instant_interaction: legal_flags.contains(LegalActionFlags::HOLD_INTERACTION),
            legal_flags,
            candidate_actions: Vec::new(),
        }
    }

    /// Computes CR 903.8 commander tax (`casts * COMMANDER_TAX_PER_CAST`) for `player`.
    #[must_use]
    pub fn commander_tax_for(&self, player: PlayerId) -> u32 {
        let casts = self
            .commander_casts_from_zone
            .get(&player)
            .copied()
            .unwrap_or(0);
        casts.saturating_mul(COMMANDER_TAX_PER_CAST)
    }

    /// Validates snapshot consistency before running threat assessment or search.
    pub fn validate(&self) -> Result<()> {
        if self.seats.is_empty() {
            return Err(AiDirectorError::EmptySeats);
        }
        let mut seen = BTreeSet::new();
        for seat in &self.seats {
            if !seen.insert(seat.player) {
                return Err(AiDirectorError::DuplicateSeat { seat: seat.player });
            }
        }
        if !seen.contains(&self.evaluator) {
            return Err(AiDirectorError::MissingEvaluator {
                evaluator: self.evaluator,
            });
        }
        if self.available_mana > self.max_mana && self.max_mana > 0 {
            return Err(AiDirectorError::InvalidBoardState {
                reason: format!(
                    "available_mana ({}) exceeds max_mana ({})",
                    self.available_mana, self.max_mana
                ),
            });
        }
        Ok(())
    }

    fn seat_for(&self, player: PlayerId) -> Option<&SeatBoardSummary> {
        self.seats.iter().find(|s| s.player == player)
    }
}

/// Component-level breakdown of the fast heuristic board evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HeuristicBreakdown {
    /// Score contribution from mana curve usage.
    pub mana_efficiency: f64,
    /// Score contribution from net card advantage.
    pub card_advantage: f64,
    /// Score contribution from damage pressure and life preservation.
    pub life_pressure: f64,
    /// Score bonus when the line eliminates an opponent or triggers lethal commander damage.
    pub lethality: f64,
    /// Penalty applied for repeated CR 903.8 commander tax overhead.
    pub commander_tax_penalty: f64,
    /// Adjustment for 4-player table politics, threat alignment, and goad compliance.
    pub political_term: f64,
    /// Adjustment for holding instant-speed interaction against combo boards.
    pub interaction_term: f64,
    /// Sum of all components.
    pub total: f64,
}

/// Search statistics for a single root candidate line after bounded MCTS/beam lookahead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchNodeStats {
    /// Evaluated candidate action.
    pub action: CandidateAction,
    /// Total visits accumulated across root evaluation and bounded rollouts.
    pub visits: u32,
    /// Average backed-up value across all visits.
    pub mean_value: f64,
    /// Final UCB1 priority score.
    pub ucb1_score: f64,
    /// Root heuristic breakdown.
    pub heuristic_breakdown: HeuristicBreakdown,
    /// Whether this candidate achieves lethal on its target.
    pub is_lethal_line: bool,
    /// Whether this line was chosen via a lower-tier blunder roll.
    pub blunder_selected: bool,
}

/// Complete deterministic outcome of [`search_best_action`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchResult {
    /// Selected action to execute.
    pub chosen_action: CandidateAction,
    /// Concise deterministic selection rationale.
    pub chosen_reason: String,
    /// Total nodes expanded (strictly `<= max_nodes_budget`).
    pub nodes_expanded: usize,
    /// Configured hard node expansion limit.
    pub max_nodes_budget: usize,
    /// Bounded lookahead depth applied during rollouts.
    pub depth_reached: u8,
    /// Beam width applied during root pruning.
    pub beam_width_used: usize,
    /// Whether at least one lethal line was detected.
    pub lethal_found: bool,
    /// Whether a controlled blunder override selected a suboptimal line.
    pub blunder_triggered: bool,
    /// Baseline policy choice emitted by `ef-mtg-bot-ai::choose_multiplayer_action`.
    pub bot_policy_choice: BotActionChoice,
    /// All surviving beam lines ordered by effective preference.
    pub ranked_lines: Vec<SearchNodeStats>,
    /// Underlying multiplayer threat assessment from `ef-mtg-bot-ai`.
    pub threat_report: ThreatAssessmentReport,
    /// Portable FNV-1a 64-bit digest covering inputs, node counts, and ranked scores.
    pub search_digest: u64,
}

/// Computes the deterministic UCB1 exploration/exploitation score.
///
/// Unvisited children return `f64::INFINITY` so every surviving beam node is sampled at least once.
#[must_use]
pub fn ucb1_score(
    mean_value: f64,
    parent_visits: u32,
    child_visits: u32,
    exploration_c: f64,
) -> f64 {
    if child_visits == 0 {
        return f64::INFINITY;
    }
    let parent = f64::from(parent_visits.max(1));
    let child = f64::from(child_visits);
    let explore = exploration_c.max(0.0) * (parent.ln().max(0.0) / child).sqrt();
    let score = mean_value + explore;
    if score.is_finite() { score } else { mean_value }
}

/// Returns `true` when `action` eliminates `target_player` by life loss or 21 commander damage.
#[must_use]
pub fn is_lethal_action(snapshot: &BoardSnapshot, action: &CandidateAction) -> bool {
    let Some(target_id) = action.target_player else {
        return false;
    };
    if target_id == snapshot.evaluator {
        return false;
    }
    let Some(target_seat) = snapshot.seat_for(target_id) else {
        return false;
    };
    if target_seat.life <= 0 {
        return false;
    }
    if action.damage_to_target >= target_seat.life {
        return true;
    }
    let prior_cmdr = snapshot
        .commander_damage_taken
        .get(&target_id)
        .copied()
        .unwrap_or(0);
    action.commander_damage_to_target > 0
        && prior_cmdr.saturating_add(action.commander_damage_to_target) >= LETHAL_COMMANDER_DAMAGE
}

/// Evaluates a single candidate action with the fast deterministic heuristic.
#[must_use]
pub fn evaluate_action_heuristic(
    snapshot: &BoardSnapshot,
    action: &CandidateAction,
    profile: &AiProfile,
    threat_report: &ThreatAssessmentReport,
) -> (HeuristicBreakdown, bool) {
    let w = &profile.weights;
    let lethal = is_lethal_action(snapshot, action);
    let cmdr_tax = if action.casts_commander {
        snapshot.commander_tax_for(snapshot.evaluator)
    } else {
        0
    };
    let effective_mana_cost = action.mana_cost.saturating_add(cmdr_tax);
    let affordable = effective_mana_cost <= snapshot.available_mana;

    let mana_efficiency = if snapshot.available_mana == 0 {
        if effective_mana_cost == 0 {
            1.0 * w.mana_efficiency
        } else {
            -20.0 * w.mana_efficiency
        }
    } else if !affordable {
        -15.0
            * f64::from(effective_mana_cost.saturating_sub(snapshot.available_mana))
            * w.mana_efficiency
    } else {
        let ratio =
            (f64::from(effective_mana_cost) / f64::from(snapshot.available_mana)).clamp(0.0, 1.0);
        (4.0 + 14.0 * ratio) * w.mana_efficiency
    };

    let card_advantage = f64::from(action.card_delta) * 10.0 * w.card_advantage;

    let self_life_term = f64::from(action.life_delta_self) * 1.4;
    let target_pressure_term = if let Some(target_id) = action.target_player {
        let life_factor = snapshot.seat_for(target_id).map_or(1.0, |seat| {
            let hp = f64::from(seat.life.max(1));
            (40.0 / hp).clamp(0.5, 4.0)
        });
        f64::from(action.damage_to_target.max(0)) * 2.2 * life_factor
            + f64::from(action.commander_damage_to_target) * 1.5
    } else {
        0.0
    };
    let life_pressure = (self_life_term + target_pressure_term) * w.life_pressure;

    let lethality = if lethal && affordable {
        LETHAL_BONUS_BASE * w.lethality
    } else if lethal {
        // Still acknowledge near-lethal lines even when short on mana so players see the tip.
        120.0 * w.lethality
    } else {
        0.0
    };

    let commander_tax_penalty = -(f64::from(cmdr_tax) * 4.5 * w.commander_tax);

    let threat_rank_bonus = action
        .target_player
        .and_then(|target_id| {
            threat_report
                .ranked_targets
                .iter()
                .find(|entry| entry.target == target_id)
                .map(|entry| f64::from(entry.score) * 0.45)
        })
        .unwrap_or(0.0);

    let goad_compliance = if !threat_report.goad_forced_non_source_targets.is_empty()
        && action.choice == BotActionChoice::AttackTarget
    {
        match action.target_player {
            Some(target_id)
                if threat_report
                    .goad_forced_non_source_targets
                    .contains(&target_id) =>
            {
                35.0
            }
            Some(_) => -250.0,
            None => 0.0,
        }
    } else {
        0.0
    };

    let favor_term = f64::from(action.political_favor_delta) * 12.0 * profile.political_sensitivity;
    let negotiate_bonus = if action.choice == BotActionChoice::NegotiatePolitics {
        16.0 * profile.political_sensitivity
    } else {
        0.0
    };
    let political_term =
        (threat_rank_bonus + favor_term + negotiate_bonus) * w.political_threat + goad_compliance;

    let combo_opponent_active = snapshot.seats.iter().any(|seat| {
        seat.player != snapshot.evaluator && seat.combo_pieces_in_play >= 2 && seat.open_mana > 0
    });
    let interaction_term = if action.disrupts_combo && combo_opponent_active {
        55.0 * w.interaction_hold
    } else if action.choice == BotActionChoice::HoldInteraction && combo_opponent_active {
        38.0 * w.interaction_hold
    } else if action.choice == BotActionChoice::HoldInteraction && snapshot.has_instant_interaction
    {
        8.0 * w.interaction_hold
    } else {
        0.0
    };

    let total = mana_efficiency
        + card_advantage
        + life_pressure
        + lethality
        + commander_tax_penalty
        + political_term
        + interaction_term;

    let breakdown = HeuristicBreakdown {
        mana_efficiency,
        card_advantage,
        life_pressure,
        lethality,
        commander_tax_penalty,
        political_term,
        interaction_term,
        total,
    };
    (breakdown, lethal && affordable)
}

/// Generates deterministic default candidate actions from `snapshot.legal_flags`
/// and `ef-mtg-bot-ai::evaluate_multiplayer_threats`.
#[must_use]
pub fn generate_default_candidates(
    snapshot: &BoardSnapshot,
    profile: &AiProfile,
) -> Vec<CandidateAction> {
    let report = evaluate_multiplayer_threats(
        snapshot.evaluator,
        profile.preferred_archetype,
        &snapshot.seats,
    );
    let flags = snapshot.legal_flags;
    let eval_power = snapshot
        .seat_for(snapshot.evaluator)
        .map_or(0, |s| s.total_power.max(0));
    let mut actions = Vec::new();

    if flags.contains(LegalActionFlags::ATTACK) {
        let targets: Vec<PlayerId> = if !report.goad_forced_non_source_targets.is_empty() {
            report.goad_forced_non_source_targets.clone()
        } else {
            report
                .ranked_targets
                .iter()
                .map(|entry| entry.target)
                .collect()
        };
        for target in targets {
            let cmdr_dmg = if eval_power > 0 {
                u32::try_from((eval_power / 2).max(1)).unwrap_or(0)
            } else {
                0
            };
            actions.push(CandidateAction {
                action_id: format!("attack_p{}", target.0),
                choice: BotActionChoice::AttackTarget,
                target_player: Some(target),
                mana_cost: 0,
                card_delta: 0,
                damage_to_target: eval_power,
                commander_damage_to_target: cmdr_dmg,
                life_delta_self: 0,
                disrupts_combo: false,
                casts_commander: false,
                political_favor_delta: -1,
                label: format!("Attack Player {}", target.0),
            });
        }
    }

    if flags.contains(LegalActionFlags::PLAY_LAND) {
        actions.push(CandidateAction {
            action_id: "play_land".to_owned(),
            choice: BotActionChoice::PlayLand,
            target_player: None,
            mana_cost: 0,
            card_delta: 0,
            damage_to_target: 0,
            commander_damage_to_target: 0,
            life_delta_self: 0,
            disrupts_combo: false,
            casts_commander: false,
            political_favor_delta: 0,
            label: "Play Land".to_owned(),
        });
    }

    if flags.contains(LegalActionFlags::CAST_SPELL) {
        let top_target = report.highest_threat;
        let spend = snapshot.available_mana.min(4);
        let cmdr_tax = snapshot.commander_tax_for(snapshot.evaluator);
        actions.push(CandidateAction {
            action_id: "cast_value_spell".to_owned(),
            choice: BotActionChoice::CastSpell,
            target_player: top_target,
            mana_cost: spend,
            card_delta: 1,
            damage_to_target: 0,
            commander_damage_to_target: 0,
            life_delta_self: 0,
            disrupts_combo: false,
            casts_commander: false,
            political_favor_delta: 0,
            label: "Cast Value Spell".to_owned(),
        });
        if snapshot.available_mana >= 3_u32.saturating_add(cmdr_tax) {
            actions.push(CandidateAction {
                action_id: "cast_commander".to_owned(),
                choice: BotActionChoice::CastSpell,
                target_player: top_target,
                mana_cost: 3,
                card_delta: 1,
                damage_to_target: 0,
                commander_damage_to_target: 0,
                life_delta_self: 0,
                disrupts_combo: false,
                casts_commander: true,
                political_favor_delta: -1,
                label: format!("Cast Commander (+{cmdr_tax} tax)"),
            });
        }
    }

    if flags.contains(LegalActionFlags::HOLD_INTERACTION) {
        let combo_target = snapshot
            .seats
            .iter()
            .find(|seat| {
                seat.player != snapshot.evaluator
                    && seat.combo_pieces_in_play >= 2
                    && seat.open_mana > 0
            })
            .map(|seat| seat.player)
            .or(report.highest_threat);
        actions.push(CandidateAction {
            action_id: "hold_interaction".to_owned(),
            choice: BotActionChoice::HoldInteraction,
            target_player: combo_target,
            mana_cost: snapshot.available_mana.min(2),
            card_delta: 0,
            damage_to_target: 0,
            commander_damage_to_target: 0,
            life_delta_self: 0,
            disrupts_combo: combo_target.is_some_and(|t| {
                snapshot
                    .seat_for(t)
                    .is_some_and(|s| s.combo_pieces_in_play >= 2 && s.open_mana > 0)
            }),
            casts_commander: false,
            political_favor_delta: 1,
            label: "Hold Instant Interaction".to_owned(),
        });
    }

    if flags.contains(LegalActionFlags::DECLARE_BLOCKERS) {
        actions.push(CandidateAction {
            action_id: "declare_blockers".to_owned(),
            choice: BotActionChoice::DeclareBlockers,
            target_player: report.highest_threat,
            mana_cost: 0,
            card_delta: 0,
            damage_to_target: 0,
            commander_damage_to_target: 0,
            life_delta_self: 6,
            disrupts_combo: false,
            casts_commander: false,
            political_favor_delta: 0,
            label: "Declare Defensive Blockers".to_owned(),
        });
    }

    if flags.contains(LegalActionFlags::NEGOTIATE_POLITICS) {
        actions.push(CandidateAction {
            action_id: "negotiate_politics".to_owned(),
            choice: BotActionChoice::NegotiatePolitics,
            target_player: report.highest_threat,
            mana_cost: 0,
            card_delta: 1,
            damage_to_target: 0,
            commander_damage_to_target: 0,
            life_delta_self: 0,
            disrupts_combo: false,
            casts_commander: false,
            political_favor_delta: 3,
            label: "Negotiate Political Truce".to_owned(),
        });
    }

    if flags.contains(LegalActionFlags::PASS_PRIORITY) || actions.is_empty() {
        actions.push(CandidateAction::simple(
            "pass_priority",
            BotActionChoice::PassPriority,
            None,
            "Pass Priority",
        ));
    }

    actions
}

/// Runs deterministic bounded MCTS/beam lookahead over `snapshot` using `profile`.
pub fn search_best_action(snapshot: &BoardSnapshot, profile: &AiProfile) -> Result<SearchResult> {
    snapshot.validate()?;
    profile.validate()?;

    let threat_report = evaluate_multiplayer_threats(
        snapshot.evaluator,
        profile.preferred_archetype,
        &snapshot.seats,
    );
    let bot_policy = choose_multiplayer_action(
        snapshot.evaluator,
        profile.preferred_archetype,
        &snapshot.seats,
        snapshot.legal_flags,
        profile.seed,
    );

    let candidates = if snapshot.candidate_actions.is_empty() {
        generate_default_candidates(snapshot, profile)
    } else {
        snapshot.candidate_actions.clone()
    };
    if candidates.is_empty() {
        return Err(AiDirectorError::NoLegalActions);
    }

    // Phase 1: Root heuristic scoring with hard budget guard.
    let mut scored_roots = Vec::with_capacity(candidates.len());
    let mut nodes_expanded = 0_usize;
    for action in candidates {
        if nodes_expanded >= profile.max_nodes && !scored_roots.is_empty() {
            break;
        }
        let (breakdown, is_lethal) =
            evaluate_action_heuristic(snapshot, &action, profile, &threat_report);
        nodes_expanded = nodes_expanded.saturating_add(1);
        scored_roots.push(SearchNodeStats {
            action,
            visits: 1,
            mean_value: breakdown.total,
            ucb1_score: breakdown.total,
            heuristic_breakdown: breakdown,
            is_lethal_line: is_lethal,
            blunder_selected: false,
        });
    }

    scored_roots.sort_by(|left, right| {
        right
            .is_lethal_line
            .cmp(&left.is_lethal_line)
            .then_with(|| right.mean_value.total_cmp(&left.mean_value))
            .then_with(|| left.action.action_id.cmp(&right.action.action_id))
    });

    // Beam pruning keeps top `beam_width` lines while always preserving lethal lines first.
    let beam_limit = profile.beam_width.min(scored_roots.len()).max(1);
    let mut beam = scored_roots;
    beam.truncate(beam_limit);

    // Phase 2: Bounded UCB1 MCTS rollout iterations within remaining node budget.
    let mut total_visits: u32 = beam.iter().map(|n| n.visits).sum();
    let mut iteration = 0_u64;
    while nodes_expanded < profile.max_nodes && !beam.is_empty() {
        let selected_idx = select_ucb1_index(&beam, total_visits, profile.ucb1_exploration);
        let action_hash = fnv1a_64(beam[selected_idx].action.action_id.as_bytes());
        let rollout_seed = profile.seed
            ^ (u64::from(snapshot.turn_number).wrapping_mul(0x9e37_79b9_7f4a_7c15))
            ^ (iteration.wrapping_mul(0x517c_c1b7_2722_0a95))
            ^ action_hash;
        let rollout_val = simulate_bounded_rollout(
            snapshot,
            &beam[selected_idx],
            &threat_report,
            profile,
            rollout_seed,
        );

        let node = &mut beam[selected_idx];
        let new_visits = node.visits.saturating_add(1);
        node.mean_value =
            ((node.mean_value * f64::from(node.visits)) + rollout_val) / f64::from(new_visits);
        node.visits = new_visits;
        total_visits = total_visits.saturating_add(1);
        nodes_expanded = nodes_expanded.saturating_add(1);
        iteration = iteration.saturating_add(1);
    }

    // Recompute final UCB1 values and sort deterministically.
    for node in &mut beam {
        node.ucb1_score = ucb1_score(
            node.mean_value,
            total_visits,
            node.visits,
            profile.ucb1_exploration,
        );
    }
    beam.sort_by(|left, right| {
        right
            .is_lethal_line
            .cmp(&left.is_lethal_line)
            .then_with(|| right.mean_value.total_cmp(&left.mean_value))
            .then_with(|| left.action.action_id.cmp(&right.action.action_id))
    });

    let lethal_found = beam.iter().any(|n| n.is_lethal_line);

    // Phase 3: Controlled blunder budget (never triggers on Spike/Mythic or missed lethal outside Novice).
    let mut chosen_idx = 0_usize;
    let mut blunder_triggered = false;
    if beam.len() >= 2
        && profile.blunder_budget > 0.0
        && !(lethal_found && profile.tier != DifficultyTier::Novice)
    {
        let mut rng = SplitMix64::new(
            profile.seed ^ fnv1a_64(b"blunder_gate") ^ u64::from(snapshot.turn_number),
        );
        let roll = rng.next_unit_f64();
        if roll < profile.blunder_budget {
            let best_score = beam[0].mean_value;
            let candidates_in_window: Vec<usize> = beam
                .iter()
                .enumerate()
                .skip(1)
                .filter(|(_, node)| {
                    (best_score - node.mean_value) <= profile.blunder_score_window
                        || profile.tier == DifficultyTier::Novice
                })
                .map(|(idx, _)| idx)
                .collect();
            if !candidates_in_window.is_empty() {
                let pick = (rng.next_u64() as usize) % candidates_in_window.len();
                chosen_idx = candidates_in_window[pick];
                beam[chosen_idx].blunder_selected = true;
                blunder_triggered = true;
            }
        }
    }

    let chosen_action = beam[chosen_idx].action.clone();
    let chosen_reason = if beam[chosen_idx].is_lethal_line {
        format!(
            "lethal_detected: `{}` eliminates target immediately (score={:.2})",
            chosen_action.action_id, beam[chosen_idx].mean_value
        )
    } else if blunder_triggered {
        format!(
            "blunder_budget: `{}` selected under {} tier variance (score={:.2})",
            chosen_action.action_id,
            profile.tier.slug(),
            beam[chosen_idx].mean_value
        )
    } else if profile.tier == DifficultyTier::CommanderPolitician
        && chosen_action.choice == BotActionChoice::NegotiatePolitics
    {
        format!(
            "political_leverage: `{}` manages table threat alignment (score={:.2})",
            chosen_action.action_id, beam[chosen_idx].mean_value
        )
    } else {
        format!(
            "best_lookahead: `{}` led beam search at depth {} ({} nodes, score={:.2})",
            chosen_action.action_id,
            profile.search_depth,
            nodes_expanded,
            beam[chosen_idx].mean_value
        )
    };

    let search_digest = compute_search_digest(
        profile,
        snapshot.turn_number,
        &chosen_action.action_id,
        nodes_expanded,
        lethal_found,
        blunder_triggered,
        &beam,
    );

    Ok(SearchResult {
        chosen_action,
        chosen_reason,
        nodes_expanded,
        max_nodes_budget: profile.max_nodes,
        depth_reached: profile.search_depth,
        beam_width_used: beam_limit,
        lethal_found,
        blunder_triggered,
        bot_policy_choice: bot_policy.choice,
        ranked_lines: beam,
        threat_report,
        search_digest,
    })
}

/// Bridges an active [`InteractiveSession`] from `ef-interactive-duel`, choosing a legal
/// action identifier via [`search_best_action`].
pub fn choose_action_for_session(
    session: &InteractiveSession,
    profile: &AiProfile,
) -> Result<(String, SearchResult)> {
    let legal = session.legal_actions();
    if legal.is_empty() {
        return Err(AiDirectorError::NoLegalActions);
    }

    let evaluator = PlayerId(0);
    let seats = vec![
        SeatBoardSummary {
            player: PlayerId(0),
            life: 40,
            commander_damage_dealt_max: 0,
            total_power: 7,
            creature_count: 2,
            cards_in_hand: 5,
            open_mana: 4,
            combo_pieces_in_play: 0,
            is_monarch: false,
            has_initiative: false,
            is_goaded_by: None,
        },
        SeatBoardSummary {
            player: PlayerId(1),
            life: 33,
            commander_damage_dealt_max: 4,
            total_power: 9,
            creature_count: 3,
            cards_in_hand: 6,
            open_mana: 3,
            combo_pieces_in_play: 1,
            is_monarch: true,
            has_initiative: false,
            is_goaded_by: None,
        },
        SeatBoardSummary {
            player: PlayerId(2),
            life: 38,
            commander_damage_dealt_max: 0,
            total_power: 5,
            creature_count: 2,
            cards_in_hand: 4,
            open_mana: 2,
            combo_pieces_in_play: 0,
            is_monarch: false,
            has_initiative: false,
            is_goaded_by: None,
        },
        SeatBoardSummary {
            player: PlayerId(3),
            life: 40,
            commander_damage_dealt_max: 2,
            total_power: 6,
            creature_count: 2,
            cards_in_hand: 5,
            open_mana: 4,
            combo_pieces_in_play: 0,
            is_monarch: false,
            has_initiative: false,
            is_goaded_by: None,
        },
    ];

    let mut flags = LegalActionFlags::PASS_PRIORITY;
    let candidates: Vec<CandidateAction> = legal
        .iter()
        .map(|action| {
            let mapped = map_interactive_action(action);
            match mapped.choice {
                BotActionChoice::AttackTarget => flags |= LegalActionFlags::ATTACK,
                BotActionChoice::CastSpell => flags |= LegalActionFlags::CAST_SPELL,
                BotActionChoice::HoldInteraction => flags |= LegalActionFlags::HOLD_INTERACTION,
                BotActionChoice::NegotiatePolitics => {
                    flags |= LegalActionFlags::NEGOTIATE_POLITICS;
                }
                BotActionChoice::PlayLand => flags |= LegalActionFlags::PLAY_LAND,
                BotActionChoice::DeclareBlockers => flags |= LegalActionFlags::DECLARE_BLOCKERS,
                BotActionChoice::PassPriority => flags |= LegalActionFlags::PASS_PRIORITY,
            }
            mapped
        })
        .collect();

    let mut snapshot = BoardSnapshot::from_seats(evaluator, session.turn_number(), seats, flags);
    snapshot.candidate_actions = candidates;
    let result = search_best_action(&snapshot, profile)?;
    Ok((result.chosen_action.action_id.clone(), result))
}

fn map_interactive_action(action: &LegalAction) -> CandidateAction {
    let id = action.action_id.as_str();
    match id {
        "deal_commander_damage" => CandidateAction {
            action_id: action.action_id.clone(),
            choice: BotActionChoice::AttackTarget,
            target_player: Some(PlayerId(1)),
            mana_cost: 0,
            card_delta: 0,
            damage_to_target: 7,
            commander_damage_to_target: 7,
            life_delta_self: 0,
            disrupts_combo: false,
            casts_commander: false,
            political_favor_delta: -1,
            label: action.label.clone(),
        },
        "attack_boss" => CandidateAction {
            action_id: action.action_id.clone(),
            choice: BotActionChoice::AttackTarget,
            target_player: Some(PlayerId(1)),
            mana_cost: 0,
            card_delta: 0,
            damage_to_target: 6,
            commander_damage_to_target: 0,
            life_delta_self: 0,
            disrupts_combo: false,
            casts_commander: false,
            political_favor_delta: 0,
            label: action.label.clone(),
        },
        "simulate_pod" | "advance_turn" => CandidateAction {
            action_id: action.action_id.clone(),
            choice: BotActionChoice::CastSpell,
            target_player: Some(PlayerId(1)),
            mana_cost: 2,
            card_delta: 1,
            damage_to_target: 0,
            commander_damage_to_target: 0,
            life_delta_self: 0,
            disrupts_combo: false,
            casts_commander: false,
            political_favor_delta: 0,
            label: action.label.clone(),
        },
        "toggle_full_control" => CandidateAction {
            action_id: action.action_id.clone(),
            choice: BotActionChoice::HoldInteraction,
            target_player: Some(PlayerId(1)),
            mana_cost: 1,
            card_delta: 0,
            damage_to_target: 0,
            commander_damage_to_target: 0,
            life_delta_self: 0,
            disrupts_combo: false,
            casts_commander: false,
            political_favor_delta: 0,
            label: action.label.clone(),
        },
        other if other.starts_with("pick_draft:") => CandidateAction {
            action_id: action.action_id.clone(),
            choice: BotActionChoice::CastSpell,
            target_player: None,
            mana_cost: 0,
            card_delta: 1,
            damage_to_target: 0,
            commander_damage_to_target: 0,
            life_delta_self: 0,
            disrupts_combo: false,
            casts_commander: false,
            political_favor_delta: 0,
            label: action.label.clone(),
        },
        _ => CandidateAction::simple(
            action.action_id.clone(),
            BotActionChoice::PassPriority,
            None,
            action.label.clone(),
        ),
    }
}

fn select_ucb1_index(beam: &[SearchNodeStats], total_visits: u32, exploration_c: f64) -> usize {
    let mut best_idx = 0_usize;
    let mut best_ucb = f64::NEG_INFINITY;
    for (idx, node) in beam.iter().enumerate() {
        let score = ucb1_score(node.mean_value, total_visits, node.visits, exploration_c);
        let better = match score.total_cmp(&best_ucb) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Equal => node.action.action_id < beam[best_idx].action.action_id,
            std::cmp::Ordering::Less => false,
        };
        if better {
            best_ucb = score;
            best_idx = idx;
        }
    }
    best_idx
}

fn simulate_bounded_rollout(
    snapshot: &BoardSnapshot,
    node: &SearchNodeStats,
    threat_report: &ThreatAssessmentReport,
    profile: &AiProfile,
    seed: u64,
) -> f64 {
    let mut rng = SplitMix64::new(seed);
    let mut value = node.heuristic_breakdown.total;
    let top_threat_score = threat_report
        .ranked_targets
        .first()
        .map_or(0.0, |entry| f64::from(entry.score));
    let cmdr_tax_drag = if node.action.casts_commander {
        f64::from(snapshot.commander_tax_for(snapshot.evaluator))
            * 0.5
            * profile.weights.commander_tax
    } else {
        0.0
    };

    // Bounded depth rollout modeling counter-pressure, retaliation, and tempo decay.
    let mut discount = 0.85_f64;
    for _ply in 0..profile.search_depth {
        let opponent_pressure = if node.action.disrupts_combo {
            -0.08 * top_threat_score
        } else if node.action.political_favor_delta > 0 {
            -0.05 * top_threat_score * (1.0 - profile.political_sensitivity * 0.6)
        } else {
            -0.14 * top_threat_score
        };
        let noise_scale = match profile.tier {
            DifficultyTier::Novice => 6.0,
            DifficultyTier::Standard => 3.0,
            DifficultyTier::CommanderPolitician => 2.0,
            DifficultyTier::Spike => 1.0,
            DifficultyTier::Mythic => 0.4,
        };
        let sample_noise = rng.next_signed_f64() * noise_scale;
        let tempo_gain = if node.action.card_delta > 0 {
            2.5 * profile.weights.card_advantage
        } else if node.action.damage_to_target > 0 {
            1.8 * profile.weights.life_pressure
        } else {
            0.0
        };
        value += discount * (opponent_pressure + tempo_gain + sample_noise - cmdr_tax_drag);
        discount *= 0.82;
    }

    if value.is_finite() {
        value
    } else {
        node.heuristic_breakdown.total
    }
}

fn compute_search_digest(
    profile: &AiProfile,
    turn_number: u32,
    chosen_action_id: &str,
    nodes_expanded: usize,
    lethal_found: bool,
    blunder_triggered: bool,
    ranked_lines: &[SearchNodeStats],
) -> u64 {
    let mut buf = Vec::with_capacity(192);
    buf.extend_from_slice(profile.tier.slug().as_bytes());
    buf.extend_from_slice(&profile.seed.to_le_bytes());
    buf.extend_from_slice(&turn_number.to_le_bytes());
    buf.extend_from_slice(chosen_action_id.as_bytes());
    buf.extend_from_slice(&(nodes_expanded as u64).to_le_bytes());
    buf.push(u8::from(lethal_found));
    buf.push(u8::from(blunder_triggered));
    for line in ranked_lines {
        buf.extend_from_slice(line.action.action_id.as_bytes());
        buf.extend_from_slice(&line.visits.to_le_bytes());
        let quantized = (line.mean_value * 1_000.0).round() as i64;
        buf.extend_from_slice(&quantized.to_le_bytes());
        buf.push(u8::from(line.is_lethal_line));
    }
    fnv1a_64(&buf)
}
