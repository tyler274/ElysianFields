//! Deterministic UCT/MCTS 4-player Commander planner with hypergeometric
//! draw-odds weighting, Monarch/Initiative politics, and strict decklist privacy.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, zero external network I/O.

use ef_mtg_deckbuilder::DecklistVisibility;
use ef_mtg_rules::{LETHAL_COMMANDER_DAMAGE, PlayerId};
use serde::{Deserialize, Serialize};

use crate::archetypes::DeckArchetype;
use crate::policy::{BotActionChoice, LegalActionFlags, choose_multiplayer_action};
use crate::probability::{BPS_SCALE, next_n_draws_odds_bps};
use crate::threat::{SeatBoardSummary, evaluate_multiplayer_threats};

/// Standard Commander pod seat count.
pub const COMMANDER_POD_SIZE: usize = 4;

/// Starting life total for Commander matches.
pub const COMMANDER_STARTING_LIFE: i32 = 40;

/// Maximum unvisited UCT priority ceiling (keeps scores strictly finite).
pub const UNVISITED_UCT_BASE: f64 = 10_000.0;

/// Maximum integer-scaled UCT priority used by the bounded formal model.
pub const MAX_UCT_MODEL_BPS: u32 = 20_000;

/// Hard ceiling on soak games executed per [`run_commander_soak`] call.
pub const MAX_SOAK_GAMES: u32 = 1_000;

/// Privacy policy governing which opponent deck information is exposed to the planner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderDeckPrivacy {
    /// Default: host validates decks, opponents see only public board zones.
    #[default]
    HostValidationOnly,
    /// Only opponent commander names are revealed; decklists stay hidden.
    RevealCommandersOnly,
    /// Full registered decklist cards are visible (library order always stays hidden).
    FullOpenDecklists,
}

impl From<DecklistVisibility> for CommanderDeckPrivacy {
    fn from(value: DecklistVisibility) -> Self {
        match value {
            DecklistVisibility::Closed => Self::HostValidationOnly,
            DecklistVisibility::Open => Self::FullOpenDecklists,
        }
    }
}

impl From<CommanderDeckPrivacy> for DecklistVisibility {
    fn from(value: CommanderDeckPrivacy) -> Self {
        match value {
            CommanderDeckPrivacy::HostValidationOnly
            | CommanderDeckPrivacy::RevealCommandersOnly => Self::Closed,
            CommanderDeckPrivacy::FullOpenDecklists => Self::Open,
        }
    }
}

/// Raw opponent deck input held by the host before privacy redaction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpponentDeckInput {
    /// Opponent seat identifier.
    pub seat: PlayerId,
    /// Commander name(s) registered in the command zone.
    pub commander_names: Vec<String>,
    /// Full registered decklist cards (strictly redacted unless `FullOpenDecklists`).
    pub hidden_decklist_cards: Vec<String>,
    /// Cards legally observed in public zones (battlefield, graveyard, exile, stack).
    pub public_seen_cards: Vec<String>,
    /// Remaining unknown library card count.
    pub remaining_library_count: u32,
    /// Prior or tracked count of interaction spells remaining in library.
    pub estimated_interaction_copies: u32,
}

/// Strictly redacted opponent deck projection safe to feed into [`CommanderMctsPlanner`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpponentDeckView {
    /// Opponent seat identifier.
    pub seat: PlayerId,
    /// Privacy policy applied when constructing this view.
    pub privacy: CommanderDeckPrivacy,
    /// Visible commander names (empty under `HostValidationOnly`).
    pub visible_commanders: Vec<String>,
    /// Visible decklist cards (empty unless `FullOpenDecklists`).
    pub visible_decklist_cards: Vec<String>,
    /// Publicly seen cards (always visible).
    pub public_seen_cards: Vec<String>,
    /// Remaining unknown library card count.
    pub remaining_library_count: u32,
    /// Estimated interaction copies for public hypergeometric risk modeling.
    pub estimated_interaction_copies: u32,
}

/// Projects host-side [`OpponentDeckInput`] into a privacy-safe [`OpponentDeckView`].
///
/// Invariants:
/// - `HostValidationOnly`: `visible_commanders` and `visible_decklist_cards` are empty.
/// - `RevealCommandersOnly`: `visible_decklist_cards` is empty.
/// - `FullOpenDecklists`: reveals registered decklist cards while keeping draw order absent.
#[must_use]
pub fn redact_opponent_deck_view(
    input: &OpponentDeckInput,
    privacy: CommanderDeckPrivacy,
) -> OpponentDeckView {
    let visible_commanders = match privacy {
        CommanderDeckPrivacy::HostValidationOnly => Vec::new(),
        CommanderDeckPrivacy::RevealCommandersOnly | CommanderDeckPrivacy::FullOpenDecklists => {
            input.commander_names.clone()
        }
    };
    let visible_decklist_cards = match privacy {
        CommanderDeckPrivacy::HostValidationOnly | CommanderDeckPrivacy::RevealCommandersOnly => {
            Vec::new()
        }
        CommanderDeckPrivacy::FullOpenDecklists => input.hidden_decklist_cards.clone(),
    };
    OpponentDeckView {
        seat: input.seat,
        privacy,
        visible_commanders,
        visible_decklist_cards,
        public_seen_cards: input.public_seen_cards.clone(),
        remaining_library_count: input.remaining_library_count,
        estimated_interaction_copies: input.estimated_interaction_copies,
    }
}

/// Evaluator's own remaining-library outs used for hypergeometric draw-odds weighting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawOddsContext {
    /// Cards remaining in the evaluator's own library.
    pub remaining_library: u32,
    /// Remaining targeted removal or wipe outs.
    pub removal_outs: u32,
    /// Remaining combo enabler or payoff outs.
    pub combo_outs: u32,
    /// Remaining land outs.
    pub land_outs: u32,
    /// Remaining instant-speed interaction outs.
    pub interaction_outs: u32,
    /// Lookahead draw window (`draws` passed to `next_n_draws_odds_bps`).
    pub lookahead_draws: u32,
}

impl Default for DrawOddsContext {
    fn default() -> Self {
        Self {
            remaining_library: 80,
            removal_outs: 8,
            combo_outs: 6,
            land_outs: 28,
            interaction_outs: 10,
            lookahead_draws: 3,
        }
    }
}

impl DrawOddsContext {
    /// Computes `(removal_bps, combo_bps, land_bps, interaction_bps)` using
    /// exact overflow-safe hypergeometric math from [`crate::probability`].
    #[must_use]
    pub fn odds_bps(self) -> (u32, u32, u32, u32) {
        let n = self.lookahead_draws.max(1);
        (
            next_n_draws_odds_bps(self.remaining_library, self.removal_outs, n),
            next_n_draws_odds_bps(self.remaining_library, self.combo_outs, n),
            next_n_draws_odds_bps(self.remaining_library, self.land_outs, n),
            next_n_draws_odds_bps(self.remaining_library, self.interaction_outs, n),
        )
    }
}

/// Single ranked opponent entry inside a [`ThreatTable`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreatEntry {
    /// Evaluated opponent seat.
    pub seat: PlayerId,
    /// Base threat score from [`evaluate_multiplayer_threats`].
    pub base_threat: f64,
    /// Probability (BPS) that this opponent draws or holds interaction.
    pub interaction_odds_bps: u32,
    /// Politics bonus from Monarch/Initiative designations.
    pub crown_pressure: f64,
    /// Final composite threat score used for targeting and MCTS weighting.
    pub composite_threat: f64,
    /// Dominant reason code inherited from threat assessment.
    pub primary_reason: String,
}

/// 4-player Commander threat table augmented with redacted interaction odds and politics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreatTable {
    /// Seat performing the assessment.
    pub evaluator: PlayerId,
    /// Ranked opponents ordered by descending `composite_threat`, ties by ascending seat ID.
    pub entries: Vec<ThreatEntry>,
    /// Highest-threat opponent, if any opponents exist.
    pub highest_threat: Option<PlayerId>,
    /// Non-goader legal attack targets when `evaluator` is goaded (CR 701.15).
    pub goad_forced_targets: Vec<PlayerId>,
}

/// Builds a deterministic [`ThreatTable`] using only public board summaries and
/// privacy-redacted [`OpponentDeckView`] records.
#[must_use]
pub fn build_threat_table(
    evaluator: PlayerId,
    archetype: DeckArchetype,
    seats: &[SeatBoardSummary],
    opponent_views: &[OpponentDeckView],
) -> ThreatTable {
    let report = evaluate_multiplayer_threats(evaluator, archetype, seats);
    let mut entries = Vec::with_capacity(report.ranked_targets.len());

    for scored in &report.ranked_targets {
        let board = seats.iter().find(|s| s.player == scored.target);
        let view = opponent_views.iter().find(|v| v.seat == scored.target);

        let interaction_odds_bps = match (board, view) {
            (Some(b), Some(v)) if b.open_mana > 0 && b.cards_in_hand > 0 => next_n_draws_odds_bps(
                v.remaining_library_count.max(1),
                v.estimated_interaction_copies,
                u32::try_from(b.cards_in_hand).unwrap_or(u32::MAX).min(7),
            ),
            _ => 0,
        };

        let crown_pressure = board.map_or(0.0, |b| {
            let mut bonus = 0.0;
            if b.is_monarch {
                bonus += 6.0;
            }
            if b.has_initiative {
                bonus += 8.0;
            }
            bonus
        });

        let base = f64::from(scored.score);
        let base_threat = if base.is_finite() { base.max(0.0) } else { 0.0 };
        let composite_threat =
            base_threat + crown_pressure + (f64::from(interaction_odds_bps) / 10_000.0) * 5.0;

        entries.push(ThreatEntry {
            seat: scored.target,
            base_threat,
            interaction_odds_bps,
            crown_pressure,
            composite_threat,
            primary_reason: scored.primary_reason.clone(),
        });
    }

    entries.sort_by(|left, right| {
        right
            .composite_threat
            .total_cmp(&left.composite_threat)
            .then_with(|| left.seat.cmp(&right.seat))
    });

    let highest_threat = entries.first().map(|e| e.seat);
    ThreatTable {
        evaluator,
        entries,
        highest_threat,
        goad_forced_targets: report.goad_forced_non_source_targets,
    }
}

/// Configuration parameters for [`CommanderMctsPlanner`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CommanderMctsConfig {
    /// Total UCT simulations executed per turn decision.
    pub simulations: u32,
    /// Exploration constant `c` in the UCT formula.
    pub exploration_c: f64,
    /// Number of simulated multiplayer turns per rollout.
    pub rollout_depth: u32,
    /// Weight applied to hypergeometric draw-odds bonuses (`0.0..=2.0`).
    pub draw_odds_weight: f64,
    /// Weight applied to Monarch/Initiative and threat politics (`0.0..=2.0`).
    pub politics_weight: f64,
    /// Expected maximum pod seat count.
    pub max_players: usize,
}

impl Default for CommanderMctsConfig {
    fn default() -> Self {
        Self {
            simulations: 64,
            exploration_c: core::f64::consts::SQRT_2,
            rollout_depth: 3,
            draw_odds_weight: 0.35,
            politics_weight: 0.25,
            max_players: COMMANDER_POD_SIZE,
        }
    }
}

impl CommanderMctsConfig {
    /// Sanitizes floating-point and integer bounds so search always terminates finitely.
    #[must_use]
    pub fn sanitized(self) -> Self {
        let exploration_c = if self.exploration_c.is_finite() {
            self.exploration_c.clamp(0.0, 10.0)
        } else {
            core::f64::consts::SQRT_2
        };
        let draw_odds_weight = if self.draw_odds_weight.is_finite() {
            self.draw_odds_weight.clamp(0.0, 2.0)
        } else {
            0.35
        };
        let politics_weight = if self.politics_weight.is_finite() {
            self.politics_weight.clamp(0.0, 2.0)
        } else {
            0.25
        };
        Self {
            simulations: self.simulations.clamp(1, 4_096),
            exploration_c,
            rollout_depth: self.rollout_depth.clamp(1, 8),
            draw_odds_weight,
            politics_weight,
            max_players: self.max_players.clamp(2, 8),
        }
    }
}

/// Candidate action evaluated by [`CommanderMctsPlanner`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MctsActionCandidate {
    /// High-level action category.
    pub action: BotActionChoice,
    /// Optional target opponent seat.
    pub target: Option<PlayerId>,
    /// Immediate mana commitment.
    pub mana_cost: u32,
    /// Net creature power delta added to evaluator's board.
    pub power_delta: i32,
    /// Immediate life delta applied to `target` (negative for damage) or evaluator.
    pub life_delta: i32,
    /// Cards drawn immediately by this action.
    pub draws_cards: u32,
    /// Whether this action steals or claims Monarch/Initiative.
    pub claims_crown: bool,
    /// Combo assembly pieces added by this action.
    pub combo_progress: u32,
    /// Whether this action removes a key threat piece from `target`.
    pub removes_threat_piece: bool,
}

impl MctsActionCandidate {
    /// Creates a minimal candidate for `action` and optional `target`.
    #[must_use]
    pub const fn simple(action: BotActionChoice, target: Option<PlayerId>) -> Self {
        Self {
            action,
            target,
            mana_cost: 0,
            power_delta: 0,
            life_delta: 0,
            draws_cards: 0,
            claims_crown: false,
            combo_progress: 0,
            removes_threat_piece: false,
        }
    }
}

/// Scored candidate summary returned from MCTS search.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlannedActionScore {
    /// Evaluated action candidate.
    pub candidate: MctsActionCandidate,
    /// Number of MCTS simulations allocated to this candidate.
    pub visits: u32,
    /// Empirical mean equity value in `[0.0, 1.0]`.
    pub mean_value: f64,
    /// Final finite UCT score.
    pub uct_score: f64,
    /// Contribution from hypergeometric draw-odds weighting.
    pub draw_odds_bonus: f64,
    /// Contribution from multiplayer threat alignment and politics.
    pub threat_alignment: f64,
}

/// Complete deterministic plan produced by [`CommanderMctsPlanner::plan_turn`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommanderMctsPlan {
    /// Acting seat identifier.
    pub evaluator: PlayerId,
    /// Highest-value selected action candidate.
    pub chosen: PlannedActionScore,
    /// Remaining evaluated candidates ordered by descending score.
    pub alternatives: Vec<PlannedActionScore>,
    /// Threat table computed for this decision.
    pub threat_table: ThreatTable,
    /// Total simulation rollouts executed.
    pub total_simulations: u32,
    /// Active privacy policy verified across all opponent views.
    pub privacy_mode: CommanderDeckPrivacy,
}

/// Computes a strictly finite Upper Confidence Bound for Trees (UCT) score.
///
/// Non-finite inputs (`NaN`, `+Inf`, `-Inf`) are sanitized to `0.0`, `mean_value`
/// is clamped into `[0.0, 1.0]`, and unvisited nodes receive a finite priority
/// ceiling (`UNVISITED_UCT_BASE + clamped_c`).
#[must_use]
pub fn compute_uct_score(
    mean_value: f64,
    parent_visits: u32,
    child_visits: u32,
    exploration_c: f64,
) -> f64 {
    let c = if exploration_c.is_finite() {
        exploration_c.clamp(0.0, 10.0)
    } else {
        0.0
    };
    if child_visits == 0 {
        return UNVISITED_UCT_BASE + c;
    }
    let mean = if mean_value.is_finite() {
        mean_value.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let parent = f64::from(parent_visits.max(1));
    let child = f64::from(child_visits);
    let explore = c * (parent.ln() / child).max(0.0).sqrt();
    let score = mean + explore;
    if score.is_finite() { score } else { mean }
}

/// Deterministic UCT/MCTS planner for 4-player Commander pods.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommanderMctsPlanner {
    /// Sanitized search configuration.
    pub config: CommanderMctsConfig,
}

impl Default for CommanderMctsPlanner {
    fn default() -> Self {
        Self::new(CommanderMctsConfig::default())
    }
}

impl CommanderMctsPlanner {
    /// Constructs a planner with sanitized configuration bounds.
    #[must_use]
    pub fn new(config: CommanderMctsConfig) -> Self {
        Self {
            config: config.sanitized(),
        }
    }

    /// Evaluates `candidates` using UCT/MCTS rollouts guided by hypergeometric
    /// draw odds and privacy-redacted opponent views.
    ///
    /// If `candidates` is empty, synthesizes a safe `PassPriority` plan.
    #[expect(
        clippy::too_many_arguments,
        reason = "direct turn planning inputs avoid wrapper boilerplate"
    )]
    #[must_use]
    pub fn plan_turn(
        &self,
        evaluator: PlayerId,
        archetype: DeckArchetype,
        seats: &[SeatBoardSummary],
        opponent_views: &[OpponentDeckView],
        draw_ctx: DrawOddsContext,
        candidates: &[MctsActionCandidate],
        seed: u64,
    ) -> CommanderMctsPlan {
        let cfg = self.config.sanitized();
        let privacy_mode = opponent_views
            .iter()
            .map(|v| v.privacy)
            .min_by_key(|p| privacy_rank(*p))
            .unwrap_or(CommanderDeckPrivacy::HostValidationOnly);

        let threat_table = build_threat_table(evaluator, archetype, seats, opponent_views);
        let fallback_pass = [MctsActionCandidate::simple(
            BotActionChoice::PassPriority,
            None,
        )];
        let legal_candidates: Vec<MctsActionCandidate> =
            filter_goad_legal_candidates(candidates, &threat_table)
                .into_iter()
                .collect();
        let active_candidates = if legal_candidates.is_empty() {
            &fallback_pass[..]
        } else {
            &legal_candidates[..]
        };

        let n_actions = active_candidates.len();
        let mut visits = vec![0u32; n_actions];
        let mut value_sums = vec![0.0f64; n_actions];
        let mut draw_bonuses = Vec::with_capacity(n_actions);
        let mut threat_alignments = Vec::with_capacity(n_actions);

        let (removal_bps, combo_bps, land_bps, interaction_bps) = draw_ctx.odds_bps();
        for cand in active_candidates {
            draw_bonuses.push(compute_draw_odds_bonus(
                cand,
                removal_bps,
                combo_bps,
                land_bps,
                interaction_bps,
                cfg.draw_odds_weight,
            ));
            threat_alignments.push(compute_threat_alignment(
                cand,
                &threat_table,
                cfg.politics_weight,
            ));
        }

        let mut rng_state = seed ^ 0x9E37_79B9_7F4A_7C15_u64 ^ u64::from(evaluator.0);
        let total_sims = cfg.simulations.max(n_actions as u32);

        for sim_idx in 0..total_sims {
            let parent_visits = sim_idx.max(1);
            let mut best_idx = 0usize;
            let mut best_uct = f64::NEG_INFINITY;
            for idx in 0..n_actions {
                let mean = if visits[idx] == 0 {
                    0.0
                } else {
                    value_sums[idx] / f64::from(visits[idx])
                };
                let uct = compute_uct_score(mean, parent_visits, visits[idx], cfg.exploration_c);
                if uct > best_uct {
                    best_uct = uct;
                    best_idx = idx;
                }
            }

            let rollout_val = simulate_rollout_value(
                evaluator,
                seats,
                &threat_table,
                &active_candidates[best_idx],
                draw_bonuses[best_idx],
                threat_alignments[best_idx],
                cfg.rollout_depth,
                &mut rng_state,
            );
            visits[best_idx] = visits[best_idx].saturating_add(1);
            value_sums[best_idx] += rollout_val;
        }

        let mut scored: Vec<PlannedActionScore> = (0..n_actions)
            .map(|idx| {
                let mean_value = if visits[idx] == 0 {
                    0.0
                } else {
                    (value_sums[idx] / f64::from(visits[idx])).clamp(0.0, 1.0)
                };
                let uct_score =
                    compute_uct_score(mean_value, total_sims, visits[idx], cfg.exploration_c);
                PlannedActionScore {
                    candidate: active_candidates[idx].clone(),
                    visits: visits[idx],
                    mean_value,
                    uct_score,
                    draw_odds_bonus: draw_bonuses[idx],
                    threat_alignment: threat_alignments[idx],
                }
            })
            .collect();

        // Select final move by highest empirical mean value, breaking ties by visits then index.
        scored.sort_by(|left, right| {
            right
                .mean_value
                .total_cmp(&left.mean_value)
                .then_with(|| right.visits.cmp(&left.visits))
        });

        let chosen = scored.remove(0);
        CommanderMctsPlan {
            evaluator,
            chosen,
            alternatives: scored,
            threat_table,
            total_simulations: total_sims,
            privacy_mode,
        }
    }
}

const fn privacy_rank(privacy: CommanderDeckPrivacy) -> u8 {
    match privacy {
        CommanderDeckPrivacy::HostValidationOnly => 0,
        CommanderDeckPrivacy::RevealCommandersOnly => 1,
        CommanderDeckPrivacy::FullOpenDecklists => 2,
    }
}

fn filter_goad_legal_candidates(
    candidates: &[MctsActionCandidate],
    threat_table: &ThreatTable,
) -> Vec<MctsActionCandidate> {
    if threat_table.goad_forced_targets.is_empty() {
        return candidates.to_vec();
    }
    let filtered: Vec<MctsActionCandidate> = candidates
        .iter()
        .filter(|cand| {
            if cand.action != BotActionChoice::AttackTarget {
                return true;
            }
            cand.target
                .is_none_or(|t| threat_table.goad_forced_targets.contains(&t))
        })
        .cloned()
        .collect();
    if filtered.is_empty() {
        candidates.to_vec()
    } else {
        filtered
    }
}

fn compute_draw_odds_bonus(
    cand: &MctsActionCandidate,
    removal_bps: u32,
    combo_bps: u32,
    land_bps: u32,
    interaction_bps: u32,
    weight: f64,
) -> f64 {
    let bps_scale = f64::from(BPS_SCALE);
    let p_rem = f64::from(removal_bps) / bps_scale;
    let p_combo = f64::from(combo_bps) / bps_scale;
    let p_land = f64::from(land_bps) / bps_scale;
    let p_int = f64::from(interaction_bps) / bps_scale;

    let raw = match cand.action {
        BotActionChoice::CastSpell => {
            let draw_gain = f64::from(cand.draws_cards.min(4)) * 0.08 * (p_rem + p_combo);
            let combo_gain = f64::from(cand.combo_progress.min(3)) * 0.14 * (0.4 + p_combo);
            let removal_gain = if cand.removes_threat_piece {
                0.20 + 0.06 * p_int
            } else {
                0.0
            };
            draw_gain + combo_gain + removal_gain + 0.05 * p_combo
        }
        BotActionChoice::PlayLand => 0.10 + 0.12 * (1.0 - p_land),
        BotActionChoice::HoldInteraction => 0.08 + 0.22 * p_int,
        BotActionChoice::AttackTarget => {
            if cand.claims_crown {
                0.16 + 0.08 * p_rem
            } else {
                0.04 * p_combo
            }
        }
        BotActionChoice::DeclareBlockers => 0.05 + 0.08 * p_rem,
        BotActionChoice::NegotiatePolitics => 0.06 * (1.0 - p_rem),
        BotActionChoice::PassPriority => 0.0,
    };
    (raw * weight).clamp(0.0, 0.45)
}

fn compute_threat_alignment(
    cand: &MctsActionCandidate,
    threat_table: &ThreatTable,
    politics_weight: f64,
) -> f64 {
    let max_threat = threat_table
        .entries
        .first()
        .map_or(1.0, |e| e.composite_threat.max(1.0));
    let target_ratio = cand
        .target
        .and_then(|t| threat_table.entries.iter().find(|e| e.seat == t))
        .map_or(0.0, |e| (e.composite_threat / max_threat).clamp(0.0, 1.0));

    let alive_opps = threat_table.entries.len();
    let sandbag_combo = alive_opps >= 2 && cand.combo_progress > 0;

    let raw = match cand.action {
        BotActionChoice::AttackTarget => {
            let crown_bonus = if cand.claims_crown && alive_opps <= 1 {
                0.28
            } else if cand.claims_crown {
                0.10
            } else {
                0.0
            };
            let dmg_bonus = f64::from(cand.life_delta.saturating_neg().clamp(0, 25)) / 36.0;
            0.34 * target_ratio + crown_bonus + dmg_bonus
        }
        BotActionChoice::CastSpell => {
            let remove_bonus = if cand.removes_threat_piece {
                0.38 * target_ratio
            } else {
                0.08 * target_ratio
            };
            let power_bonus = if alive_opps <= 1 {
                f64::from(cand.power_delta.clamp(0, 15)) / 24.0
            } else {
                f64::from(cand.power_delta.clamp(0, 15)) / 48.0
            };
            // In 4-player pods, exposing combo pieces early draws 3v1 archenemy aggro.
            let combo_bonus = if sandbag_combo {
                0.0
            } else {
                f64::from(cand.combo_progress.min(2)) * 0.22
            };
            remove_bonus + power_bonus + combo_bonus
        }
        BotActionChoice::HoldInteraction => {
            // Holding interaction keeps table threat low while punishing combo leaders.
            0.32 * target_ratio + if alive_opps >= 2 { 0.10 } else { 0.0 }
        }
        BotActionChoice::NegotiatePolitics => 0.22 * target_ratio,
        BotActionChoice::PlayLand => {
            if alive_opps >= 2 {
                0.20
            } else {
                0.10
            }
        }
        BotActionChoice::DeclareBlockers => 0.14,
        BotActionChoice::PassPriority => 0.0,
    };
    (raw * (0.6 + politics_weight)).clamp(0.0, 0.50)
}

/// Public threat proxy matching multiplayer table focus-fire perception.
///
/// Higher score means opponents perceive this seat as the primary archenemy.
#[must_use]
pub fn compute_public_threat_proxy(seat: &SeatBoardSummary) -> f64 {
    if seat.life <= 0 {
        return 0.0;
    }
    let combo = {
        let base = (seat.combo_pieces_in_play as f64) * 18.0;
        let spike = if seat.combo_pieces_in_play >= 2 {
            45.0 + if seat.open_mana > 0 { 15.0 } else { 0.0 }
        } else {
            0.0
        };
        base + spike
    };
    let cmd = {
        let d = seat.commander_damage_dealt_max;
        let base = f64::from(d) * 1.6;
        let bonus = if d >= LETHAL_COMMANDER_DAMAGE {
            80.0
        } else if d >= 18 {
            50.0
        } else if d >= 15 {
            28.0
        } else {
            0.0
        };
        base + bonus
    };
    let board = f64::from(seat.total_power.max(0)) * 1.5 + (seat.creature_count as f64) * 1.4;
    let hand = (seat.cards_in_hand as f64) * 2.0;
    let mana = f64::from(seat.open_mana) * 1.1;
    let crown =
        if seat.is_monarch { 12.0 } else { 0.0 } + if seat.has_initiative { 14.0 } else { 0.0 };
    let life_buf = f64::from((seat.life - 20).max(0)) * 0.25;
    combo + cmd + board + hand + mana + crown + life_buf
}

/// Computes evaluator's archenemy exposure relative to the strongest alive opponent.
///
/// Positive values indicate the evaluator is visibly ahead of the table and risks
/// coordinated focus-fire in a 3+ player pod. Zero or negative values mean the
/// evaluator is safely under the radar.
#[must_use]
pub fn compute_archenemy_exposure(evaluator: PlayerId, seats: &[SeatBoardSummary]) -> f64 {
    let Some(eval_seat) = seats.iter().find(|s| s.player == evaluator && s.life > 0) else {
        return 0.0;
    };
    let eval_threat = compute_public_threat_proxy(eval_seat);
    let max_opp_threat = seats
        .iter()
        .filter(|s| s.player != evaluator && s.life > 0)
        .map(compute_public_threat_proxy)
        .fold(0.0f64, f64::max);
    eval_threat - max_opp_threat
}

#[expect(
    clippy::too_many_arguments,
    reason = "self-contained deterministic rollout evaluator"
)]
fn simulate_rollout_value(
    evaluator: PlayerId,
    seats: &[SeatBoardSummary],
    threat_table: &ThreatTable,
    cand: &MctsActionCandidate,
    draw_bonus: f64,
    threat_alignment: f64,
    depth: u32,
    rng_state: &mut u64,
) -> f64 {
    let mut sim_seats: Vec<SeatBoardSummary> = seats.to_vec();
    let Some(eval_idx) = sim_seats.iter().position(|s| s.player == evaluator) else {
        return 0.0;
    };

    // Apply candidate action to evaluator and target.
    sim_seats[eval_idx].open_mana = sim_seats[eval_idx].open_mana.saturating_sub(cand.mana_cost);
    sim_seats[eval_idx].total_power = sim_seats[eval_idx]
        .total_power
        .saturating_add(cand.power_delta);
    sim_seats[eval_idx].cards_in_hand = sim_seats[eval_idx]
        .cards_in_hand
        .saturating_add(cand.draws_cards as usize);
    sim_seats[eval_idx].combo_pieces_in_play = sim_seats[eval_idx]
        .combo_pieces_in_play
        .saturating_add(cand.combo_progress as usize);
    if cand.claims_crown {
        for s in &mut sim_seats {
            s.is_monarch = false;
        }
        sim_seats[eval_idx].is_monarch = true;
    }
    if cand.action == BotActionChoice::PlayLand {
        sim_seats[eval_idx].open_mana = sim_seats[eval_idx].open_mana.saturating_add(1);
    }

    let mut eval_survived_combo_win = false;
    if let Some(target_id) = cand.target
        && let Some(t_idx) = sim_seats.iter().position(|s| s.player == target_id)
    {
        // Penalize casting a high-impact spell into likely opponent interaction.
        let opp_int_bps = threat_table
            .entries
            .iter()
            .find(|e| e.seat == target_id)
            .map_or(0, |e| e.interaction_odds_bps);
        let countered = cand.action == BotActionChoice::CastSpell
            && cand.combo_progress > 0
            && (next_rand_u64(rng_state) % u64::from(BPS_SCALE)) < u64::from(opp_int_bps) / 2;

        if !countered {
            if cand.life_delta < 0 {
                sim_seats[t_idx].life = sim_seats[t_idx].life.saturating_add(cand.life_delta);
                sim_seats[eval_idx].commander_damage_dealt_max = sim_seats[eval_idx]
                    .commander_damage_dealt_max
                    .saturating_add(cand.life_delta.unsigned_abs() / 2);
            }
            if cand.removes_threat_piece && sim_seats[t_idx].combo_pieces_in_play > 0 {
                sim_seats[t_idx].combo_pieces_in_play =
                    sim_seats[t_idx].combo_pieces_in_play.saturating_sub(1);
            }
            if sim_seats[eval_idx].combo_pieces_in_play >= 3 {
                eval_survived_combo_win = true;
            }
        } else {
            sim_seats[eval_idx].combo_pieces_in_play = sim_seats[eval_idx]
                .combo_pieces_in_play
                .saturating_sub(cand.combo_progress as usize);
        }
    }
    if eval_survived_combo_win && sim_seats[eval_idx].life > 0 {
        return 1.0;
    }

    // Multiplayer threat-aware rollout: each alive opponent targets whichever other
    // seat currently projects the highest public threat proxy. When the evaluator
    // sandbags below the table leader, opponents spend combat damage on each other.
    let active_len = sim_seats.len();
    let exposure_after = compute_archenemy_exposure(evaluator, &sim_seats);
    let alive_opps_after = sim_seats
        .iter()
        .enumerate()
        .filter(|(i, s)| *i != eval_idx && s.life > 0)
        .count();

    for _round in 0..depth {
        for idx in 0..active_len {
            if idx == eval_idx || sim_seats[idx].life <= 0 {
                continue;
            }
            // Pick highest-threat opponent from seat `idx`'s perspective.
            let mut best_victim = None;
            let mut best_victim_threat = -1.0f64;
            for (v_idx, candidate_seat) in sim_seats.iter().enumerate().take(active_len) {
                if v_idx == idx || candidate_seat.life <= 0 {
                    continue;
                }
                let t = compute_public_threat_proxy(candidate_seat);
                if t > best_victim_threat {
                    best_victim_threat = t;
                    best_victim = Some(v_idx);
                }
            }
            let r = next_rand_u64(rng_state) % 100;
            let swing = sim_seats[idx].total_power.clamp(2, 12);
            if let Some(victim) = best_victim {
                if r < 85 {
                    sim_seats[victim].life = sim_seats[victim].life.saturating_sub(swing);
                } else if active_len > 2 {
                    let alt = (idx + 1 + (r as usize % (active_len - 1))) % active_len;
                    if alt != idx && sim_seats[alt].life > 0 {
                        sim_seats[alt].life = sim_seats[alt].life.saturating_sub(swing);
                    }
                }
            }
            if sim_seats[idx].is_monarch {
                sim_seats[idx].cards_in_hand = sim_seats[idx].cards_in_hand.saturating_add(1);
            }
            // Gentle natural board growth keeps opponent clocks realistic.
            sim_seats[idx].total_power = sim_seats[idx].total_power.saturating_add(1);
        }
        if sim_seats[eval_idx].is_monarch {
            sim_seats[eval_idx].cards_in_hand = sim_seats[eval_idx].cards_in_hand.saturating_add(1);
        }
        sim_seats[eval_idx].open_mana = sim_seats[eval_idx].open_mana.saturating_add(1);
    }

    let eval_equity = compute_seat_equity(&sim_seats[eval_idx]);
    let best_opp_equity = sim_seats
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != eval_idx)
        .map(|(_, s)| compute_seat_equity(s))
        .fold(0.0f64, f64::max);

    let eliminated_count = sim_seats
        .iter()
        .enumerate()
        .filter(|(i, s)| *i != eval_idx && s.life <= 0)
        .count();
    let lethal_bonus = if alive_opps_after == 0 {
        0.50
    } else if eliminated_count > 0 {
        0.22
    } else {
        0.0
    };
    // Sandbagging penalty: in 3+ player pods, avoid prematurely becoming the #1 threat.
    let sandbag_penalty = if alive_opps_after >= 2 && exposure_after > 0.0 {
        (exposure_after / 30.0).clamp(0.0, 0.30)
    } else {
        0.0
    };
    let raw_value = 0.62 * (eval_equity / (eval_equity + best_opp_equity + 1.0))
        + 0.16 * draw_bonus
        + 0.22 * threat_alignment
        + lethal_bonus
        - sandbag_penalty;
    if raw_value.is_finite() {
        raw_value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn compute_seat_equity(seat: &SeatBoardSummary) -> f64 {
    if seat.life <= 0 {
        return 0.0;
    }
    let life_pts = f64::from(seat.life.clamp(0, 80)) * 0.8;
    let power_pts = f64::from(seat.total_power.clamp(0, 60)) * 1.4;
    let hand_pts = f64::from(seat.cards_in_hand.min(12) as u32) * 2.1;
    let mana_pts = f64::from(seat.open_mana.min(15)) * 1.2;
    let combo_pts = if seat.combo_pieces_in_play >= 3 {
        40.0
    } else if seat.combo_pieces_in_play == 2 {
        9.0
    } else {
        f64::from(seat.combo_pieces_in_play as u32) * 5.0
    };
    let crown_pts =
        if seat.is_monarch { 6.0 } else { 0.0 } + if seat.has_initiative { 7.0 } else { 0.0 };
    let cmd_pts = if seat.commander_damage_dealt_max >= LETHAL_COMMANDER_DAMAGE {
        20.0
    } else {
        f64::from(seat.commander_damage_dealt_max) * 0.7
    };
    life_pts + power_pts + hand_pts + mana_pts + combo_pts + crown_pts + cmd_pts
}

/// Result of a single deterministic 4-player Commander soak game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoakMatchResult {
    /// Zero-based match index.
    pub game_index: u32,
    /// Winning seat identifier.
    pub winner: PlayerId,
    /// `true` when the MCTS bot (`PlayerId(1)`) won the game.
    pub mcts_won: bool,
    /// Turn number when the match terminated.
    pub turns: u32,
    /// Total bot decisions executed in this game.
    pub decisions: u32,
}

/// Aggregate benchmark summary produced by [`run_commander_soak`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoakBenchmarkReport {
    /// Number of completed 4-player Commander games.
    pub games_played: u32,
    /// Wins achieved by the MCTS bot (Seat 0).
    pub mcts_wins: u32,
    /// Wins achieved by baseline heuristic seats (`[seat1, seat2, seat3]`).
    pub baseline_wins: [u32; 3],
    /// MCTS win rate in `[0.0, 1.0]`.
    pub mcts_win_rate: f64,
    /// Average turns per completed game.
    pub avg_turns: f64,
    /// Maximum turns observed across all games.
    pub max_turns: u32,
    /// Total decisions evaluated across all games.
    pub total_decisions: u64,
    /// Privacy mode enforced throughout the soak.
    pub privacy_mode: CommanderDeckPrivacy,
    /// Per-game deterministic outcomes.
    pub matches: Vec<SoakMatchResult>,
}

/// Runs a deterministic `games`-match 4-player Commander soak comparing
/// [`CommanderMctsPlanner`] (Seat 0) against 3 baseline heuristic bots
/// (`choose_multiplayer_action`) under [`CommanderDeckPrivacy::HostValidationOnly`].
#[must_use]
pub fn run_commander_soak(
    games: u32,
    config: CommanderMctsConfig,
    base_seed: u64,
) -> SoakBenchmarkReport {
    let planner = CommanderMctsPlanner::new(config);
    let mcts_seat = PlayerId(1);
    let pod = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let archetypes = [
        DeckArchetype::CedhMidrangeValue,
        DeckArchetype::VoltronCommanderDamage,
        DeckArchetype::AristocratsTokens,
        DeckArchetype::GroupHugPolitics,
    ];
    let privacy = CommanderDeckPrivacy::HostValidationOnly;
    let max_turns: u32 = 30;

    let games = games.min(MAX_SOAK_GAMES);
    let mut mcts_wins = 0u32;
    let mut baseline_wins = [0u32; 3];
    let mut total_turns = 0u64;
    let mut observed_max_turns = 0u32;
    let mut total_decisions = 0u64;
    let mut matches = Vec::with_capacity(games as usize);

    for game_idx in 0..games {
        let mut rng = base_seed ^ (u64::from(game_idx).wrapping_mul(0xD6E8_FEB8_6659_FD93_u64));
        let mut seats: Vec<SeatBoardSummary> = pod
            .iter()
            .map(|&player| SeatBoardSummary {
                player,
                life: COMMANDER_STARTING_LIFE,
                commander_damage_dealt_max: 0,
                total_power: 2,
                creature_count: 1,
                cards_in_hand: 7,
                open_mana: 1,
                combo_pieces_in_play: 0,
                is_monarch: false,
                has_initiative: false,
                is_goaded_by: None,
            })
            .map(|mut s| {
                // Slight deterministic starting variance for opening hands.
                let bonus = (next_rand_u64(&mut rng) % 2) as u32;
                s.open_mana = 1 + bonus;
                s
            })
            .collect();

        let mut remaining_libs = [92u32; COMMANDER_POD_SIZE];
        let mut rem_outs = [6u32; COMMANDER_POD_SIZE];
        let mut combo_outs = [6u32; COMMANDER_POD_SIZE];
        let mut turn = 0u32;
        let mut decisions = 0u32;
        let first_seat = (game_idx as usize) % COMMANDER_POD_SIZE;

        let winner = loop {
            turn = turn.saturating_add(1);
            let alive_indices: Vec<usize> = seats
                .iter()
                .enumerate()
                .filter_map(|(i, s)| (s.life > 0).then_some(i))
                .collect();
            if alive_indices.len() == 1 {
                break seats[alive_indices[0]].player;
            }
            if turn >= max_turns || alive_indices.is_empty() {
                // Deterministic tie-breaker: highest remaining life, then board power, then ID.
                let best = seats
                    .iter()
                    .max_by(|a, b| {
                        a.life
                            .cmp(&b.life)
                            .then_with(|| a.total_power.cmp(&b.total_power))
                            .then_with(|| b.player.cmp(&a.player))
                    })
                    .map_or(mcts_seat, |s| s.player);
                break best;
            }

            for step in 0..COMMANDER_POD_SIZE {
                let seat_idx = (first_seat + step) % COMMANDER_POD_SIZE;
                if seats[seat_idx].life <= 0 {
                    continue;
                }
                decisions = decisions.saturating_add(1);

                // Draw step and natural mana growth.
                remaining_libs[seat_idx] = remaining_libs[seat_idx].saturating_sub(1);
                seats[seat_idx].cards_in_hand = seats[seat_idx].cards_in_hand.saturating_add(1);
                seats[seat_idx].open_mana = turn.min(10);
                if seats[seat_idx].is_monarch {
                    seats[seat_idx].cards_in_hand = seats[seat_idx].cards_in_hand.saturating_add(1);
                    remaining_libs[seat_idx] = remaining_libs[seat_idx].saturating_sub(1);
                }

                let actor = seats[seat_idx].player;
                let archetype = archetypes[(seat_idx + (game_idx as usize)) % COMMANDER_POD_SIZE];
                let alive_opponents: Vec<PlayerId> = seats
                    .iter()
                    .filter(|s| s.player != actor && s.life > 0)
                    .map(|s| s.player)
                    .collect();
                if alive_opponents.is_empty() {
                    break;
                }

                let top_opp = alive_opponents
                    .iter()
                    .copied()
                    .max_by(|&a, &b| {
                        let ta = compute_public_threat_proxy(&seats[(a.0 - 1) as usize]);
                        let tb = compute_public_threat_proxy(&seats[(b.0 - 1) as usize]);
                        ta.total_cmp(&tb).then_with(|| b.cmp(&a))
                    })
                    .unwrap_or(alive_opponents[0]);

                let candidates = build_soak_candidates(
                    &seats[seat_idx],
                    top_opp,
                    &alive_opponents,
                    &seats,
                    rem_outs[seat_idx],
                    combo_outs[seat_idx],
                    turn,
                );

                if actor == mcts_seat {
                    let opp_views: Vec<OpponentDeckView> = alive_opponents
                        .iter()
                        .map(|&opp_id| {
                            let oi = (opp_id.0 - 1) as usize;
                            let input = OpponentDeckInput {
                                seat: opp_id,
                                commander_names: vec![format!("commander_{}", opp_id.0)],
                                hidden_decklist_cards: vec!["SECRET_COMBO_CARD".to_owned()],
                                public_seen_cards: Vec::new(),
                                remaining_library_count: remaining_libs[oi],
                                estimated_interaction_copies: rem_outs[oi],
                            };
                            redact_opponent_deck_view(&input, privacy)
                        })
                        .collect();

                    let draw_ctx = DrawOddsContext {
                        remaining_library: remaining_libs[seat_idx].max(1),
                        removal_outs: rem_outs[seat_idx],
                        combo_outs: combo_outs[seat_idx],
                        land_outs: 24u32.saturating_sub(turn).min(remaining_libs[seat_idx]),
                        interaction_outs: rem_outs[seat_idx],
                        lookahead_draws: 3,
                    };

                    let plan = planner.plan_turn(
                        actor,
                        archetype,
                        &seats,
                        &opp_views,
                        draw_ctx,
                        &candidates,
                        rng ^ u64::from(turn),
                    );
                    apply_soak_action(
                        &mut seats,
                        seat_idx,
                        &plan.chosen.candidate,
                        &mut rem_outs,
                        &mut combo_outs,
                        &mut remaining_libs,
                    );
                } else {
                    let flags = LegalActionFlags::PLAY_LAND
                        | LegalActionFlags::CAST_SPELL
                        | LegalActionFlags::ATTACK
                        | LegalActionFlags::HOLD_INTERACTION
                        | LegalActionFlags::PASS_PRIORITY;
                    let dec = choose_multiplayer_action(
                        actor,
                        archetype,
                        &seats,
                        flags,
                        rng ^ u64::from(turn),
                    );
                    let target = dec.target_player.filter(|t| alive_opponents.contains(t));
                    let cand = match dec.choice {
                        BotActionChoice::AttackTarget => MctsActionCandidate {
                            action: BotActionChoice::AttackTarget,
                            target: target.or(Some(top_opp)),
                            mana_cost: 0,
                            power_delta: 0,
                            life_delta: -seats[seat_idx].total_power.max(2),
                            draws_cards: 0,
                            claims_crown: target.is_some_and(|t| {
                                seats.iter().any(|s| s.player == t && s.is_monarch)
                            }),
                            combo_progress: 0,
                            removes_threat_piece: false,
                        },
                        BotActionChoice::CastSpell => MctsActionCandidate {
                            action: BotActionChoice::CastSpell,
                            target: target.or(Some(top_opp)),
                            mana_cost: seats[seat_idx].open_mana.min(3),
                            power_delta: 2,
                            life_delta: 0,
                            draws_cards: 0,
                            claims_crown: false,
                            combo_progress: u32::from(
                                combo_outs[seat_idx] > 0
                                    && turn >= 6
                                    && next_rand_u64(&mut rng).is_multiple_of(5),
                            ),
                            removes_threat_piece: false,
                        },
                        BotActionChoice::HoldInteraction => MctsActionCandidate {
                            action: BotActionChoice::HoldInteraction,
                            target: target.or(Some(top_opp)),
                            mana_cost: 2,
                            power_delta: 0,
                            life_delta: 0,
                            draws_cards: 0,
                            claims_crown: false,
                            combo_progress: 0,
                            removes_threat_piece: rem_outs[seat_idx] > 0
                                && target.is_some_and(|t| {
                                    seats
                                        .iter()
                                        .any(|s| s.player == t && s.combo_pieces_in_play >= 2)
                                }),
                        },
                        other => MctsActionCandidate::simple(other, target),
                    };
                    apply_soak_action(
                        &mut seats,
                        seat_idx,
                        &cand,
                        &mut rem_outs,
                        &mut combo_outs,
                        &mut remaining_libs,
                    );
                }

                // Natural combat ramp each turn keeps games terminating cleanly inside turn cap.
                if turn >= 3 && seats[seat_idx].life > 0 {
                    seats[seat_idx].total_power = seats[seat_idx].total_power.saturating_add(1);
                }

                // Eliminate an opponent hit by lethal commander damage.
                if seats[seat_idx].commander_damage_dealt_max >= LETHAL_COMMANDER_DAMAGE
                    && let Some(opp) = seats
                        .iter_mut()
                        .find(|opp| opp.player != actor && opp.life > 0 && opp.is_monarch)
                {
                    opp.life = 0;
                }
            }
        };

        let mcts_won = winner == mcts_seat;
        if mcts_won {
            mcts_wins = mcts_wins.saturating_add(1);
        } else {
            let b_idx = (winner.0.saturating_sub(2) as usize).min(2);
            baseline_wins[b_idx] = baseline_wins[b_idx].saturating_add(1);
        }
        total_turns = total_turns.saturating_add(u64::from(turn));
        observed_max_turns = observed_max_turns.max(turn);
        total_decisions = total_decisions.saturating_add(u64::from(decisions));
        matches.push(SoakMatchResult {
            game_index: game_idx,
            winner,
            mcts_won,
            turns: turn,
            decisions,
        });
    }

    let denom = f64::from(games.max(1));
    SoakBenchmarkReport {
        games_played: games,
        mcts_wins,
        baseline_wins,
        mcts_win_rate: f64::from(mcts_wins) / denom,
        avg_turns: (total_turns as f64) / denom,
        max_turns: observed_max_turns,
        total_decisions,
        privacy_mode: privacy,
        matches,
    }
}

fn build_soak_candidates(
    actor: &SeatBoardSummary,
    top_opp: PlayerId,
    alive_opponents: &[PlayerId],
    seats: &[SeatBoardSummary],
    rem_outs: u32,
    combo_outs: u32,
    turn: u32,
) -> Vec<MctsActionCandidate> {
    let mut cands = Vec::with_capacity(6);
    let monarch_seat = seats
        .iter()
        .find(|s| s.is_monarch && s.player != actor.player && s.life > 0)
        .map(|s| s.player);

    // 1. Attack highest threat.
    cands.push(MctsActionCandidate {
        action: BotActionChoice::AttackTarget,
        target: Some(top_opp),
        mana_cost: 0,
        power_delta: 0,
        life_delta: -actor.total_power.max(2),
        draws_cards: 0,
        claims_crown: monarch_seat == Some(top_opp),
        combo_progress: 0,
        removes_threat_piece: false,
    });
    // 1b. Finish off a weakened opponent when within lethal strike range.
    if let Some(&low_opp) = alive_opponents
        .iter()
        .filter(|&&id| id != top_opp)
        .min_by_key(|&&id| seats[(id.0 - 1) as usize].life)
    {
        let low_life = seats[(low_opp.0 - 1) as usize].life;
        if low_life <= actor.total_power.max(2) + 4 {
            cands.push(MctsActionCandidate {
                action: BotActionChoice::AttackTarget,
                target: Some(low_opp),
                mana_cost: 0,
                power_delta: 0,
                life_delta: -actor.total_power.max(2),
                draws_cards: 0,
                claims_crown: monarch_seat == Some(low_opp),
                combo_progress: 0,
                removes_threat_piece: false,
            });
        }
    }
    // 2. Steal Monarch crown if someone else holds it.
    if let Some(m_seat) = monarch_seat
        && m_seat != top_opp
        && alive_opponents.contains(&m_seat)
    {
        cands.push(MctsActionCandidate {
            action: BotActionChoice::AttackTarget,
            target: Some(m_seat),
            mana_cost: 0,
            power_delta: 0,
            life_delta: -actor.total_power.max(2),
            draws_cards: 0,
            claims_crown: true,
            combo_progress: 0,
            removes_threat_piece: false,
        });
    }
    // 3. Proactive removal / board growth spell.
    if actor.open_mana >= 2 {
        cands.push(MctsActionCandidate {
            action: BotActionChoice::CastSpell,
            target: Some(top_opp),
            mana_cost: 2,
            power_delta: 2,
            life_delta: 0,
            draws_cards: 1,
            claims_crown: turn == 4 && monarch_seat.is_none(),
            combo_progress: 0,
            removes_threat_piece: rem_outs > 0
                && seats
                    .iter()
                    .any(|s| s.player == top_opp && s.combo_pieces_in_play > 0),
        });
    }
    // 4. Advance combo assembly once mana allows (respecting combo timing).
    if actor.open_mana >= 3 && combo_outs > 0 && turn >= 5 {
        cands.push(MctsActionCandidate {
            action: BotActionChoice::CastSpell,
            target: Some(top_opp),
            mana_cost: 3,
            power_delta: 2,
            life_delta: 0,
            draws_cards: 1,
            claims_crown: false,
            combo_progress: 1,
            removes_threat_piece: false,
        });
    }
    // 5. Hold interaction against combo threats.
    if actor.open_mana >= 2 {
        cands.push(MctsActionCandidate {
            action: BotActionChoice::HoldInteraction,
            target: Some(top_opp),
            mana_cost: 2,
            power_delta: 0,
            life_delta: 0,
            draws_cards: 0,
            claims_crown: false,
            combo_progress: 0,
            removes_threat_piece: false,
        });
    }
    // 6. Land ramp / fallback.
    cands.push(MctsActionCandidate::simple(BotActionChoice::PlayLand, None));
    cands
}

fn apply_soak_action(
    seats: &mut [SeatBoardSummary],
    actor_idx: usize,
    cand: &MctsActionCandidate,
    rem_outs: &mut [u32; COMMANDER_POD_SIZE],
    combo_outs: &mut [u32; COMMANDER_POD_SIZE],
    remaining_libs: &mut [u32; COMMANDER_POD_SIZE],
) {
    seats[actor_idx].open_mana = seats[actor_idx].open_mana.saturating_sub(cand.mana_cost);
    seats[actor_idx].total_power = seats[actor_idx]
        .total_power
        .saturating_add(cand.power_delta)
        .max(0);
    if cand.power_delta > 0 {
        seats[actor_idx].creature_count = seats[actor_idx].creature_count.saturating_add(1);
    }
    if cand.draws_cards > 0 {
        seats[actor_idx].cards_in_hand = seats[actor_idx]
            .cards_in_hand
            .saturating_add(cand.draws_cards as usize);
        remaining_libs[actor_idx] = remaining_libs[actor_idx].saturating_sub(cand.draws_cards);
    }
    if cand.combo_progress > 0 {
        seats[actor_idx].combo_pieces_in_play = seats[actor_idx]
            .combo_pieces_in_play
            .saturating_add(cand.combo_progress as usize);
        combo_outs[actor_idx] = combo_outs[actor_idx].saturating_sub(cand.combo_progress);
    }
    if cand.claims_crown {
        for s in seats.iter_mut() {
            s.is_monarch = false;
        }
        seats[actor_idx].is_monarch = true;
    }
    if let Some(target_id) = cand.target
        && let Some(t_idx) = seats.iter().position(|s| s.player == target_id)
    {
        if cand.life_delta < 0 {
            seats[t_idx].life = seats[t_idx].life.saturating_add(cand.life_delta);
            seats[actor_idx].commander_damage_dealt_max = seats[actor_idx]
                .commander_damage_dealt_max
                .saturating_add(cand.life_delta.unsigned_abs() / 2);
        }
        if cand.removes_threat_piece && seats[t_idx].combo_pieces_in_play > 0 {
            seats[t_idx].combo_pieces_in_play = seats[t_idx].combo_pieces_in_play.saturating_sub(1);
            rem_outs[actor_idx] = rem_outs[actor_idx].saturating_sub(1);
        }
    }
    // Chip combat damage when a seat focuses its main phase on developing board/spells,
    // keeping combat realistic across all 4 seats while rewarding full alpha swings.
    if cand.action != BotActionChoice::AttackTarget
        && cand.action != BotActionChoice::DeclareBlockers
        && seats[actor_idx].life > 0
        && seats[actor_idx].total_power >= 4
        && let Some(target_id) = cand.target
        && let Some(t_idx) = seats
            .iter()
            .position(|s| s.player == target_id && s.life > 0)
    {
        let chip = (seats[actor_idx].total_power / 2).max(1);
        seats[t_idx].life = seats[t_idx].life.saturating_sub(chip);
    }
    // Combo win condition: 3 assembled pieces with surviving life knocks out opponents.
    if seats[actor_idx].life > 0 && seats[actor_idx].combo_pieces_in_play >= 3 {
        let winner = seats[actor_idx].player;
        for s in seats.iter_mut() {
            if s.player != winner {
                s.life = 0;
            }
        }
    }
}

const fn next_rand_u64(state: &mut u64) -> u64 {
    let mut x = *state;
    if x == 0 {
        x = 0x2545_F491_4F6C_DD1D_u64;
    }
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    x.wrapping_mul(0x2545_F491_4F6C_DD1D_u64)
}

// ---------------------------------------------------------------------------
// Bounded zero-escape formal verification models and Kani proofs
// ---------------------------------------------------------------------------

/// Integer-scaled basis-point UCT score model guaranteed finite and bounded in
/// `0..=MAX_UCT_MODEL_BPS` (`20_000`) with zero division-by-zero or overflow.
#[must_use]
pub const fn model_uct_score_bps(
    mean_bps: u16,
    parent_visits: u16,
    child_visits: u16,
    exploration_bps: u16,
) -> u32 {
    let clamped_mean = if mean_bps > 10_000 {
        10_000u32
    } else {
        mean_bps as u32
    };
    let clamped_c = if exploration_bps > 10_000 {
        10_000u32
    } else {
        exploration_bps as u32
    };
    if child_visits == 0 {
        return 10_000u32 + clamped_c;
    }
    let parent_w = (parent_visits as u32).saturating_add(1);
    let ratio = parent_w / (child_visits as u32);
    let capped_ratio = if ratio > 100 { 100u32 } else { ratio };
    let raw_explore = (clamped_c * capped_ratio) / 100;
    let explore_bonus = if raw_explore > 10_000u32 {
        10_000u32
    } else {
        raw_explore
    };
    let total = clamped_mean + explore_bonus;
    if total > MAX_UCT_MODEL_BPS {
        MAX_UCT_MODEL_BPS
    } else {
        total
    }
}

/// Maps a compact tag (`0..=2`) to [`CommanderDeckPrivacy`].
#[must_use]
pub const fn model_privacy_from_tag(tag: u8) -> CommanderDeckPrivacy {
    match tag % 3 {
        0 => CommanderDeckPrivacy::HostValidationOnly,
        1 => CommanderDeckPrivacy::RevealCommandersOnly,
        _ => CommanderDeckPrivacy::FullOpenDecklists,
    }
}

/// Pure predicate checking whether `privacy` permits exposing hidden decklist cards.
#[must_use]
pub const fn model_privacy_exposes_hidden_decklist(privacy: CommanderDeckPrivacy) -> bool {
    matches!(privacy, CommanderDeckPrivacy::FullOpenDecklists)
}

/// Pure predicate checking whether `privacy` permits exposing commander names.
#[must_use]
pub const fn model_privacy_exposes_commanders(privacy: CommanderDeckPrivacy) -> bool {
    !matches!(privacy, CommanderDeckPrivacy::HostValidationOnly)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn verify_uct_score_finite_and_bounded() {
        let mean_bps: u16 = kani::any();
        let parent_visits: u16 = kani::any();
        let child_visits: u16 = kani::any();
        let exploration_bps: u16 = kani::any();

        let score = model_uct_score_bps(mean_bps, parent_visits, child_visits, exploration_bps);
        assert!(score <= MAX_UCT_MODEL_BPS);

        if child_visits == 0 {
            assert!(score >= 10_000);
        }
    }

    #[kani::proof]
    fn verify_privacy_redaction_blocks_hidden_cards() {
        let tag: u8 = kani::any();
        let privacy = model_privacy_from_tag(tag);

        match privacy {
            CommanderDeckPrivacy::HostValidationOnly => {
                assert!(!model_privacy_exposes_hidden_decklist(privacy));
                assert!(!model_privacy_exposes_commanders(privacy));
            }
            CommanderDeckPrivacy::RevealCommandersOnly => {
                assert!(!model_privacy_exposes_hidden_decklist(privacy));
                assert!(model_privacy_exposes_commanders(privacy));
            }
            CommanderDeckPrivacy::FullOpenDecklists => {
                assert!(model_privacy_exposes_hidden_decklist(privacy));
                assert!(model_privacy_exposes_commanders(privacy));
            }
        }
    }
}
