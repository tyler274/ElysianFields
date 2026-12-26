//! Deterministic 1,000-pod headless multiplayer Commander chaos simulator.
//!
//! Exercises 4-player, 5-player Star, and 6-player Grand Melee Commander pods using
//! `ef-mtg-tournament` format specifications, `ef-mtg-full-rules-audit` CR 104.4b loop
//! guards, `ef-mtg-politics` Undercity/Monarch/Goad rules, and `ef-mtg-subgames` CR 727
//! life-loss penalties and depth-cap semantics.
//!
//! Pure-Rust, zero `unsafe`, zero wall-clock calls (`wasm32`-clean), and strictly
//! deterministic via `SplitMix64` and `BTreeMap`/`BTreeSet`.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_full_rules_audit::{
    DEFAULT_AUDIT_MAX_DEPTH, LoopGuardOutcome, evaluate_mandatory_loop_guard,
};
use ef_mtg_politics::UndercityRoom;
use ef_mtg_subgames::{SubgameLossPenalty, compute_life_loss};
use ef_mtg_tournament::{TournamentFormat, format_spec};
use serde::{Deserialize, Serialize};

use crate::error::ChaosSimError;
use crate::invariants::{InvariantAuditSummary, check_pod_invariants};

/// Default pod count executed by the chaos simulator showcase.
pub const DEFAULT_TOTAL_PODS: usize = 1_000;
/// Default root deterministic SplitMix64 seed.
pub const DEFAULT_CHAOS_SEED: u64 = 0xC4A0_51A7_2026_1528;
/// Default turn ceiling per simulated pod.
pub const DEFAULT_MAX_TURNS_PER_POD: u32 = 32;
/// Default loop-guard step ceiling per CR 104.4b cycle evaluation.
pub const DEFAULT_MAX_LOOP_STEPS: usize = 64;
/// Default CR 727 recursive subgame nesting ceiling.
pub const DEFAULT_MAX_SUBGAME_DEPTH: usize = DEFAULT_AUDIT_MAX_DEPTH;
/// Number of initial cards tracked per seat (1 commander + 6 opening cards).
pub const INITIAL_CARDS_PER_SEAT: usize = 7;

/// Configuration governing a headless multiplayer Commander chaos simulation run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChaosSimConfig {
    /// Root deterministic SplitMix64 seed driving all pod setups and events.
    pub seed: u64,
    /// Total multiplayer pods to execute (`1_000` by default).
    pub total_pods: usize,
    /// Maximum turns executed per pod before recording a turn-cap exit.
    pub max_turns_per_pod: u32,
    /// Maximum state transitions evaluated by the CR 104.4b loop guard.
    pub max_loop_steps: usize,
    /// Maximum recursive CR 727 subgame nesting depth permitted.
    pub max_subgame_depth: usize,
    /// Enforce strict post-pod invariants and return [`ChaosSimError::InvariantViolation`] on failure.
    pub fail_on_violation: bool,
}

impl Default for ChaosSimConfig {
    fn default() -> Self {
        Self {
            seed: DEFAULT_CHAOS_SEED,
            total_pods: DEFAULT_TOTAL_PODS,
            max_turns_per_pod: DEFAULT_MAX_TURNS_PER_POD,
            max_loop_steps: DEFAULT_MAX_LOOP_STEPS,
            max_subgame_depth: DEFAULT_MAX_SUBGAME_DEPTH,
            fail_on_violation: true,
        }
    }
}

/// Validates a [`ChaosSimConfig`] before launching any pods.
pub fn validate_chaos_config(config: &ChaosSimConfig) -> Result<(), ChaosSimError> {
    if config.total_pods == 0 {
        return Err(ChaosSimError::InvalidConfig {
            reason: "total_pods must be at least 1".to_owned(),
        });
    }
    if config.max_turns_per_pod == 0 {
        return Err(ChaosSimError::InvalidConfig {
            reason: "max_turns_per_pod must be at least 1".to_owned(),
        });
    }
    if config.max_loop_steps == 0 {
        return Err(ChaosSimError::InvalidConfig {
            reason: "max_loop_steps must be at least 1".to_owned(),
        });
    }
    if config.max_subgame_depth == 0 {
        return Err(ChaosSimError::InvalidConfig {
            reason: "max_subgame_depth must be at least 1".to_owned(),
        });
    }
    Ok(())
}

/// Primary chaos stress scenario scheduled for a simulated pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChaosScenario {
    /// CR 104.4b mandatory repeating cycle with no optional exit.
    MandatoryLoopDraw,
    /// Simultaneous lethal loss removing 2+ seats during the same SBA pass.
    SimultaneousElimination,
    /// CR 903.10a single-commander lethal combat damage (`>= 21`).
    CommanderDamageLethal,
    /// CR 903.8 repeated command-zone casts inflating commander tax monotonically.
    CommanderTaxDrift,
    /// CR 724 Monarch transfers, CR 701.15 Goad constraints, and CR 725 Undercity progression.
    PoliticsMonarchGoad,
    /// CR 727 recursive subgame nesting reaching and rejecting beyond `max_subgame_depth`.
    RecursiveSubgameCap,
    /// Combined randomized stress exercising all mechanisms inside one chaotic pod.
    CombinedChaos,
}

impl ChaosScenario {
    /// Canonical ordered list of all chaos scenarios.
    pub const ALL: [Self; 7] = [
        Self::MandatoryLoopDraw,
        Self::SimultaneousElimination,
        Self::CommanderDamageLethal,
        Self::CommanderTaxDrift,
        Self::PoliticsMonarchGoad,
        Self::RecursiveSubgameCap,
        Self::CombinedChaos,
    ];
}

/// Cause recorded when a player is eliminated from a chaos pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EliminationCause {
    /// Life total reached zero or less (CR 704.5a).
    LifeZeroOrLess,
    /// Received `>= threshold` (21) combat damage from a single commander (CR 903.10a).
    LethalCommanderDamage {
        /// Player ID controlling the lethal commander.
        source_player_id: u32,
    },
    /// Lost simultaneously with at least one other seat in the same SBA batch.
    SimultaneousDrain,
}

/// Deterministic elimination record ordered by `(turn, step, player_id)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EliminationRecord {
    /// Eliminated player identifier (1-based seat ID).
    pub player_id: u32,
    /// Turn number on which elimination occurred.
    pub turn: u32,
    /// Monotonic step index within the turn.
    pub step: u32,
    /// Cause of elimination.
    pub cause: EliminationCause,
}

/// Terminal outcome classification for one simulated chaos pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PodOutcomeKind {
    /// Sole surviving player won the pod.
    WinnerDecided,
    /// All remaining seats lost simultaneously during the same SBA pass.
    SimultaneousDraw,
    /// CR 104.4b mandatory repeating cycle ended the pod in a draw.
    MandatoryLoopDraw,
    /// CR 104.4b safety step limit halted a non-repeating runaway sequence.
    LoopStepCapExit,
    /// Pod reached `max_turns_per_pod` cleanly without a sole survivor.
    TurnCapReached,
}

/// Pending stack entry tracked for CR 800.4a cleanup and orphan-item auditing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackItem {
    /// Unique card/spell object identifier currently residing on the stack.
    pub object_id: u64,
    /// Controller player identifier.
    pub controller_id: u32,
}

/// Per-seat runtime state audited by `crate::invariants::check_pod_invariants`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatState {
    /// Zero-based seat index at the table.
    pub seat_index: usize,
    /// One-based player identifier.
    pub player_id: u32,
    /// Current life total (initialized from `ef_mtg_tournament::format_spec`).
    pub life: i32,
    /// Current floating mana pool (must never go negative).
    pub mana_pool: i32,
    /// Whether the seat is still active in the pod.
    pub alive: bool,
    /// Cumulative casts from the command zone (CR 903.8).
    pub command_zone_casts: u32,
    /// Cumulative commander tax (`2 * command_zone_casts`).
    pub commander_tax: u32,
    /// Combat damage received keyed by attacking commander's player ID (CR 903.10a).
    pub commander_damage_taken: BTreeMap<u32, u32>,
    /// Current Undercity room if this seat has ventured via the Initiative (CR 725).
    pub undercity_room: Option<UndercityRoom>,
    /// Cards currently in library.
    pub library: Vec<u64>,
    /// Cards currently in hand.
    pub hand: Vec<u64>,
    /// Cards currently on the battlefield.
    pub battlefield: Vec<u64>,
    /// Cards currently in graveyard.
    pub graveyard: Vec<u64>,
    /// Cards currently in the command zone.
    pub command_zone: Vec<u64>,
    /// Cards moved out of play upon CR 800.4a departure cleanup.
    pub departed_exile: Vec<u64>,
}

/// Active CR 701.15 Goad designation tracked inside the chaos simulator kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveGoad {
    /// Creature object ID currently goaded.
    pub creature_id: u64,
    /// Player ID who applied the goad effect.
    pub goaded_by: u32,
    /// Player ID whose next turn expires this goad entry.
    pub expires_before_player: u32,
}

/// Full deterministic state of a single simulated multiplayer Commander pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodState {
    /// Pod format (`Commander4p`, `Commander5pStar`, or `Commander6pGrandMelee`).
    pub format: TournamentFormat,
    /// Total initial registered card objects across all seats.
    pub initial_card_count: usize,
    /// Per-seat states in canonical seat order.
    pub seats: Vec<SeatState>,
    /// Shared stack zone.
    pub stack: Vec<StackItem>,
    /// Current CR 724 Monarch holder, if claimed.
    pub monarch_holder: Option<u32>,
    /// Current CR 725 Initiative holder, if claimed.
    pub initiative_holder: Option<u32>,
    /// Active CR 701.15 goad designations.
    pub goads: Vec<ActiveGoad>,
    /// Active CR 727 recursive subgame nesting depth (must return to `0` at end of pod).
    pub active_subgame_depth: usize,
    /// Lethal single-commander damage threshold read from `ef_mtg_tournament::format_spec`.
    pub commander_damage_threshold: u32,
    /// CR 801 range of influence from `ef_mtg_tournament::format_spec` (`Some(1)` for 6p Grand Melee).
    pub range_of_influence: Option<usize>,
}

/// Deterministic summary result emitted for one completed chaos pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodResult {
    /// Zero-based pod index within the run.
    pub pod_index: usize,
    /// Derived deterministic seed for this pod.
    pub seed: u64,
    /// Tournament format executed (`4p`, `5p`, or `6p`).
    pub format: TournamentFormat,
    /// Seated player count (`4`, `5`, or `6`).
    pub seat_count: usize,
    /// Primary chaos scenario scheduled for this pod.
    pub scenario: ChaosScenario,
    /// Terminal pod outcome.
    pub outcome: PodOutcomeKind,
    /// Sole surviving player ID when `outcome == PodOutcomeKind::WinnerDecided`.
    pub winner_player_id: Option<u32>,
    /// Total turns played in this pod.
    pub turns_played: u32,
    /// Ordered elimination log.
    pub eliminations: Vec<EliminationRecord>,
    /// Count of lethal single-commander damage kills (`>= 21`).
    pub commander_damage_kills: usize,
    /// Count of command-zone casts observed (tax drift verification).
    pub commander_casts_observed: u32,
    /// Highest commander tax reached by any seat in this pod.
    pub max_commander_tax: u32,
    /// Total CR 724 Monarch transfers observed.
    pub monarch_swings: u32,
    /// Total CR 701.15 Goad applications observed.
    pub goad_applications: u32,
    /// Total CR 725 Undercity room advances observed.
    pub undercity_advances: u32,
    /// Total CR 104.4b loop guard checks executed.
    pub loop_steps_executed: usize,
    /// Whether an optional loop exit was cleanly distinguished from a mandatory draw.
    pub optional_loop_escape_seen: bool,
    /// Highest CR 727 recursive subgame nesting depth reached.
    pub max_subgame_depth_reached: usize,
    /// Count of recursive subgame entry attempts rejected at `max_subgame_depth`.
    pub subgame_cap_rejections: usize,
    /// Deterministic count of simultaneous multi-player eliminations observed.
    pub simultaneous_elim_events: usize,
    /// FNV-1a 64-bit digest covering the complete pod outcome.
    pub pod_digest: u64,
}

/// Complete aggregate metrics produced by executing all pods in a chaos simulation run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChaosBatchMetrics {
    /// Total pods executed.
    pub total_pods: usize,
    /// Pods executed at 4-player Commander (`Commander4p`).
    pub pods_4p: usize,
    /// Pods executed at 5-player Star Commander (`Commander5pStar`).
    pub pods_5p: usize,
    /// Pods executed at 6-player Grand Melee Commander (`Commander6pGrandMelee`).
    pub pods_6p: usize,
    /// Pods concluding with a sole surviving winner.
    pub winner_pods: usize,
    /// Pods concluding via simultaneous multi-player lethal draw.
    pub simultaneous_draw_pods: usize,
    /// Pods concluding via CR 104.4b mandatory loop draw.
    pub mandatory_loop_draw_pods: usize,
    /// Pods concluding via CR 104.4b step-cap guard.
    pub loop_step_cap_pods: usize,
    /// Pods concluding at `max_turns_per_pod`.
    pub turn_cap_pods: usize,
    /// Total player eliminations recorded across all pods.
    pub total_eliminations: usize,
    /// Total lethal single-commander damage kills (`>= 21`).
    pub total_commander_damage_kills: usize,
    /// Total simultaneous multi-player elimination events.
    pub total_simultaneous_elim_events: usize,
    /// Total command-zone casts observed across all pods.
    pub total_commander_casts: u64,
    /// Maximum single-seat commander tax observed.
    pub max_commander_tax_observed: u32,
    /// Total Monarch designation transfers across all pods.
    pub total_monarch_swings: u64,
    /// Total Goad applications across all pods.
    pub total_goad_applications: u64,
    /// Total Undercity room advances across all pods.
    pub total_undercity_advances: u64,
    /// Total pods reaching the CR 727 recursive subgame depth cap and rejecting overflow.
    pub total_subgame_cap_rejections: usize,
    /// Total pods observing an optional loop exit distinct from a mandatory draw.
    pub total_optional_loop_escapes: usize,
    /// Scenario execution counts keyed by canonical scenario name.
    pub by_scenario: BTreeMap<String, usize>,
    /// Strict runtime invariant audit summary.
    pub invariants: InvariantAuditSummary,
    /// Deterministic FNV-1a 64-bit digest covering all pods and metrics.
    pub batch_digest: u64,
}

/// Deterministic SplitMix64 PRNG (zero external dependencies, `wasm32`-clean).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Creates a new SplitMix64 generator seeded with `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Emits the next pseudo-random `u64` value.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Emits a deterministic index in `0..bound` (returns `0` when `bound == 0`).
    pub fn next_usize(&mut self, bound: usize) -> usize {
        if bound == 0 {
            return 0;
        }
        let val = self.next_u64();
        let rem = val % (bound as u64);
        usize::try_from(rem).unwrap_or(0)
    }
}

/// Deterministic 64-bit FNV-1a hash used for platform-independent digests.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Selects the Commander pod format across a deterministic 60% 4p / 25% 5p / 15% 6p mix.
#[must_use]
pub const fn select_pod_format(pod_index: usize) -> TournamentFormat {
    let bucket = pod_index % 20;
    if bucket < 12 {
        TournamentFormat::Commander4p
    } else if bucket < 17 {
        TournamentFormat::Commander5pStar
    } else {
        TournamentFormat::Commander6pGrandMelee
    }
}

/// Selects the primary chaos scenario deterministically so every stress class is covered.
#[must_use]
pub const fn select_pod_scenario(pod_index: usize) -> ChaosScenario {
    ChaosScenario::ALL[pod_index % ChaosScenario::ALL.len()]
}

/// Derives an independent per-pod seed from the root seed and pod index.
#[must_use]
pub fn derive_pod_seed(root_seed: u64, pod_index: usize) -> u64 {
    let mut rng =
        SplitMix64::new(root_seed ^ (pod_index as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93));
    rng.next_u64()
}

/// Runs the full configured batch of headless Commander chaos pods and audits all invariants.
pub fn run_chaos_simulation(config: &ChaosSimConfig) -> Result<ChaosBatchMetrics, ChaosSimError> {
    validate_chaos_config(config)?;

    let mut pods_4p = 0usize;
    let mut pods_5p = 0usize;
    let mut pods_6p = 0usize;
    let mut winner_pods = 0usize;
    let mut simultaneous_draw_pods = 0usize;
    let mut mandatory_loop_draw_pods = 0usize;
    let mut loop_step_cap_pods = 0usize;
    let mut turn_cap_pods = 0usize;
    let mut total_eliminations = 0usize;
    let mut total_commander_damage_kills = 0usize;
    let mut total_simultaneous_elim_events = 0usize;
    let mut total_commander_casts = 0u64;
    let mut max_commander_tax_observed = 0u32;
    let mut total_monarch_swings = 0u64;
    let mut total_goad_applications = 0u64;
    let mut total_undercity_advances = 0u64;
    let mut total_subgame_cap_rejections = 0usize;
    let mut total_optional_loop_escapes = 0usize;
    let mut by_scenario: BTreeMap<String, usize> = BTreeMap::new();
    let mut invariants = InvariantAuditSummary::default();
    let mut batch_hash: u64 = 0xcbf2_9ce4_8422_2325;

    for pod_index in 0..config.total_pods {
        let format = select_pod_format(pod_index);
        let scenario = select_pod_scenario(pod_index);
        let pod_seed = derive_pod_seed(config.seed, pod_index);

        let (state, result) = simulate_chaos_pod(pod_index, pod_seed, format, scenario, config);
        let violations = check_pod_invariants(&state, &result, config);
        invariants.record_pod(&violations);

        if config.fail_on_violation
            && let Some(first) = violations.first()
        {
            return Err(ChaosSimError::InvariantViolation {
                pod_index,
                violation_count: violations.len(),
                first_detail: first.detail.clone(),
            });
        }

        match result.seat_count {
            4 => pods_4p = pods_4p.saturating_add(1),
            5 => pods_5p = pods_5p.saturating_add(1),
            6 => pods_6p = pods_6p.saturating_add(1),
            _ => {}
        }

        match result.outcome {
            PodOutcomeKind::WinnerDecided => winner_pods = winner_pods.saturating_add(1),
            PodOutcomeKind::SimultaneousDraw => {
                simultaneous_draw_pods = simultaneous_draw_pods.saturating_add(1);
            }
            PodOutcomeKind::MandatoryLoopDraw => {
                mandatory_loop_draw_pods = mandatory_loop_draw_pods.saturating_add(1);
            }
            PodOutcomeKind::LoopStepCapExit => {
                loop_step_cap_pods = loop_step_cap_pods.saturating_add(1);
            }
            PodOutcomeKind::TurnCapReached => turn_cap_pods = turn_cap_pods.saturating_add(1),
        }

        total_eliminations = total_eliminations.saturating_add(result.eliminations.len());
        total_commander_damage_kills =
            total_commander_damage_kills.saturating_add(result.commander_damage_kills);
        total_simultaneous_elim_events =
            total_simultaneous_elim_events.saturating_add(result.simultaneous_elim_events);
        total_commander_casts =
            total_commander_casts.saturating_add(u64::from(result.commander_casts_observed));
        max_commander_tax_observed = max_commander_tax_observed.max(result.max_commander_tax);
        total_monarch_swings =
            total_monarch_swings.saturating_add(u64::from(result.monarch_swings));
        total_goad_applications =
            total_goad_applications.saturating_add(u64::from(result.goad_applications));
        total_undercity_advances =
            total_undercity_advances.saturating_add(u64::from(result.undercity_advances));
        total_subgame_cap_rejections =
            total_subgame_cap_rejections.saturating_add(result.subgame_cap_rejections);
        if result.optional_loop_escape_seen {
            total_optional_loop_escapes = total_optional_loop_escapes.saturating_add(1);
        }

        let scenario_key = format!("{scenario:?}");
        *by_scenario.entry(scenario_key).or_insert(0) += 1;

        for byte in result.pod_digest.to_le_bytes() {
            batch_hash ^= u64::from(byte);
            batch_hash = batch_hash.wrapping_mul(0x0100_0000_01b3);
        }
    }

    // Fold aggregate totals into the final batch digest so summary drift is always detected.
    let summary_bytes = format!(
        "pods={}|4p={pods_4p}|5p={pods_5p}|6p={pods_6p}|w={winner_pods}|sim={simultaneous_draw_pods}|loop={mandatory_loop_draw_pods}|cap={loop_step_cap_pods}|turn={turn_cap_pods}|el={total_eliminations}|ck={total_commander_damage_kills}|tax={max_commander_tax_observed}|mon={total_monarch_swings}|goad={total_goad_applications}|sub={total_subgame_cap_rejections}|inv={}",
        config.total_pods, invariants.total_violations
    );
    for byte in summary_bytes.as_bytes() {
        batch_hash ^= u64::from(*byte);
        batch_hash = batch_hash.wrapping_mul(0x0100_0000_01b3);
    }

    Ok(ChaosBatchMetrics {
        total_pods: config.total_pods,
        pods_4p,
        pods_5p,
        pods_6p,
        winner_pods,
        simultaneous_draw_pods,
        mandatory_loop_draw_pods,
        loop_step_cap_pods,
        turn_cap_pods,
        total_eliminations,
        total_commander_damage_kills,
        total_simultaneous_elim_events,
        total_commander_casts,
        max_commander_tax_observed,
        total_monarch_swings,
        total_goad_applications,
        total_undercity_advances,
        total_subgame_cap_rejections,
        total_optional_loop_escapes,
        by_scenario,
        invariants,
        batch_digest: batch_hash,
    })
}

/// Initializes a fresh deterministic [`PodState`] from `ef_mtg_tournament::format_spec`.
#[must_use]
pub fn init_pod_state(pod_index: usize, format: TournamentFormat) -> PodState {
    let spec = format_spec(format);
    let mut seats = Vec::with_capacity(spec.seat_count);
    let mut next_obj = 1_000_000_u64.saturating_add((pod_index as u64).saturating_mul(1_000));

    for seat_index in 0..spec.seat_count {
        let player_id = u32::try_from(seat_index + 1).unwrap_or(1);
        let cmdr_id = next_obj;
        next_obj = next_obj.saturating_add(1);

        let mut hand = Vec::with_capacity(2);
        let mut battlefield = Vec::with_capacity(2);
        let mut library = Vec::with_capacity(2);
        for _ in 0..2 {
            hand.push(next_obj);
            next_obj = next_obj.saturating_add(1);
        }
        for _ in 0..2 {
            battlefield.push(next_obj);
            next_obj = next_obj.saturating_add(1);
        }
        for _ in 0..2 {
            library.push(next_obj);
            next_obj = next_obj.saturating_add(1);
        }

        seats.push(SeatState {
            seat_index,
            player_id,
            life: spec.starting_life,
            mana_pool: 0,
            alive: true,
            command_zone_casts: 0,
            commander_tax: 0,
            commander_damage_taken: BTreeMap::new(),
            undercity_room: None,
            library,
            hand,
            battlefield,
            graveyard: Vec::new(),
            command_zone: vec![cmdr_id],
            departed_exile: Vec::new(),
        });
    }

    PodState {
        format,
        initial_card_count: spec.seat_count.saturating_mul(INITIAL_CARDS_PER_SEAT),
        seats,
        stack: Vec::new(),
        monarch_holder: None,
        initiative_holder: None,
        goads: Vec::new(),
        active_subgame_depth: 0,
        commander_damage_threshold: spec.commander_damage_threshold.unwrap_or(21),
        range_of_influence: spec.range_of_influence,
    }
}

/// Computes legal attack targets for `attacker_id` honoring CR 701.15 Goad constraints.
#[must_use]
pub fn valid_goad_attack_targets(state: &PodState, attacker_id: u32, creature_id: u64) -> Vec<u32> {
    let active_opponents: Vec<u32> = state
        .seats
        .iter()
        .filter(|s| s.alive && s.player_id != attacker_id)
        .map(|s| s.player_id)
        .collect();

    let goaders: BTreeSet<u32> = state
        .goads
        .iter()
        .filter(|g| g.creature_id == creature_id && g.goaded_by != attacker_id)
        .map(|g| g.goaded_by)
        .collect();

    if goaders.is_empty() {
        return active_opponents;
    }

    let non_goaders: Vec<u32> = active_opponents
        .iter()
        .copied()
        .filter(|pid| !goaders.contains(pid))
        .collect();

    if non_goaders.is_empty() {
        active_opponents
    } else {
        non_goaders
    }
}

/// Simulates a single deterministic multiplayer Commander chaos pod and returns `(final_state, result)`.
#[must_use]
pub fn simulate_chaos_pod(
    pod_index: usize,
    pod_seed: u64,
    format: TournamentFormat,
    scenario: ChaosScenario,
    config: &ChaosSimConfig,
) -> (PodState, PodResult) {
    let mut rng = SplitMix64::new(pod_seed);
    let mut state = init_pod_state(pod_index, format);
    let seat_count = state.seats.len();

    let mut eliminations = Vec::new();
    let mut commander_damage_kills = 0usize;
    let mut commander_casts_observed = 0u32;
    let mut max_commander_tax = 0u32;
    let mut monarch_swings = 0u32;
    let mut goad_applications = 0u32;
    let mut undercity_advances = 0u32;
    let mut loop_steps_executed = 0usize;
    let mut optional_loop_escape_seen = false;
    let mut max_subgame_depth_reached = 0usize;
    let mut subgame_cap_rejections = 0usize;
    let mut simultaneous_elim_events = 0usize;
    let mut turns_played = 0u32;
    let mut outcome = PodOutcomeKind::TurnCapReached;
    let mut winner_player_id = None;

    let starting_offset = rng.next_usize(seat_count);

    for turn in 1..=config.max_turns_per_pod {
        let alive_indices = alive_seat_indices(&state);
        if alive_indices.len() <= 1 {
            winner_player_id = alive_indices.first().map(|&idx| state.seats[idx].player_id);
            outcome = if winner_player_id.is_some() {
                PodOutcomeKind::WinnerDecided
            } else {
                PodOutcomeKind::SimultaneousDraw
            };
            break;
        }

        turns_played = turn;
        let active_idx = alive_indices[(starting_offset + turn as usize) % alive_indices.len()];
        let active_pid = state.seats[active_idx].player_id;
        let mut step = 0u32;

        // Expire any goad entries ending before this player's turn (CR 701.15a).
        state
            .goads
            .retain(|g| g.expires_before_player != active_pid);

        // Mana generation & checked spending: never allows negative mana pools.
        let mana_added = 2 + i32::try_from(rng.next_usize(4)).unwrap_or(0);
        state.seats[active_idx].mana_pool =
            state.seats[active_idx].mana_pool.saturating_add(mana_added);

        // Scenario-directed stress events interleaved with deterministic chaos.
        match scenario {
            ChaosScenario::MandatoryLoopDraw if turn >= 2 => {
                step = step.saturating_add(1);
                push_spell_from_hand(&mut state, active_idx);
                let trace = build_repeating_trace(pod_seed, turn, config.max_loop_steps);
                loop_steps_executed = trace.len().min(config.max_loop_steps);
                match evaluate_mandatory_loop_guard(&trace, false, config.max_loop_steps) {
                    LoopGuardOutcome::DrawByLoop { .. } => {
                        outcome = PodOutcomeKind::MandatoryLoopDraw;
                        break;
                    }
                    LoopGuardOutcome::StepCapExceeded { .. } => {
                        outcome = PodOutcomeKind::LoopStepCapExit;
                        break;
                    }
                    LoopGuardOutcome::OptionalExitAvailable { .. } => {
                        optional_loop_escape_seen = true;
                    }
                    LoopGuardOutcome::NoLoopDetected { .. } => {}
                }
            }
            ChaosScenario::SimultaneousElimination if turn >= 2 => {
                step = step.saturating_add(1);
                // Symmetric lethal drain hits all seats simultaneously on a coin flip (all-out draw)
                // or leaves exactly one survivor (multi-kill finish).
                let all_die = pod_seed.is_multiple_of(2);
                let victims: Vec<usize> = if all_die {
                    alive_indices.clone()
                } else {
                    alive_indices
                        .iter()
                        .copied()
                        .filter(|&i| i != active_idx)
                        .collect()
                };
                for idx in &victims {
                    state.seats[*idx].life = state.seats[*idx].life.saturating_sub(45);
                }
                let batch = run_sba_eliminations(
                    &mut state,
                    turn,
                    step,
                    Some(EliminationCause::SimultaneousDrain),
                );
                if batch.len() >= 2 {
                    simultaneous_elim_events = simultaneous_elim_events.saturating_add(1);
                }
                eliminations.extend(batch);
                let remaining = alive_seat_indices(&state);
                if remaining.is_empty() {
                    outcome = PodOutcomeKind::SimultaneousDraw;
                    break;
                } else if remaining.len() == 1 {
                    winner_player_id = Some(state.seats[remaining[0]].player_id);
                    outcome = PodOutcomeKind::WinnerDecided;
                    break;
                }
            }
            ChaosScenario::CommanderDamageLethal => {
                step = step.saturating_add(1);
                if let Some(target_idx) = pick_opponent_idx(&state, active_idx, &mut rng) {
                    let dmg = 7 + u32::try_from(rng.next_usize(8)).unwrap_or(0);
                    let entry = state.seats[target_idx]
                        .commander_damage_taken
                        .entry(active_pid)
                        .or_insert(0);
                    *entry = entry.saturating_add(dmg);
                    state.seats[target_idx].life = state.seats[target_idx]
                        .life
                        .saturating_sub(i32::try_from(dmg).unwrap_or(0));
                }
            }
            ChaosScenario::CommanderTaxDrift => {
                step = step.saturating_add(1);
                let (casts, tax) = cast_commander_with_tax(&mut state, active_idx);
                if casts {
                    commander_casts_observed = commander_casts_observed.saturating_add(1);
                    max_commander_tax = max_commander_tax.max(tax);
                }
                // Apply steady chip damage so the pod terminates decisively.
                if let Some(target_idx) = pick_opponent_idx(&state, active_idx, &mut rng) {
                    state.seats[target_idx].life = state.seats[target_idx].life.saturating_sub(10);
                }
            }
            ChaosScenario::PoliticsMonarchGoad => {
                step = step.saturating_add(1);
                let (ms, ga, ua) = run_politics_turn(&mut state, active_idx, &mut rng);
                monarch_swings = monarch_swings.saturating_add(ms);
                goad_applications = goad_applications.saturating_add(ga);
                undercity_advances = undercity_advances.saturating_add(ua);
                if let Some(target_idx) = pick_opponent_idx(&state, active_idx, &mut rng) {
                    state.seats[target_idx].life = state.seats[target_idx].life.saturating_sub(9);
                }
            }
            ChaosScenario::RecursiveSubgameCap if turn == 2 => {
                step = step.saturating_add(1);
                let (max_d, rejects) =
                    run_recursive_subgame_stress(&mut state, config.max_subgame_depth, active_idx);
                max_subgame_depth_reached = max_subgame_depth_reached.max(max_d);
                subgame_cap_rejections = subgame_cap_rejections.saturating_add(rejects);
                // Also verify optional loop exit recognition during unwind.
                let trace = build_repeating_trace(pod_seed, turn, config.max_loop_steps);
                loop_steps_executed =
                    loop_steps_executed.max(trace.len().min(config.max_loop_steps));
                if matches!(
                    evaluate_mandatory_loop_guard(&trace, true, config.max_loop_steps),
                    LoopGuardOutcome::OptionalExitAvailable { .. }
                ) {
                    optional_loop_escape_seen = true;
                }
            }
            ChaosScenario::CombinedChaos => {
                step = step.saturating_add(1);
                if rng.next_usize(3) == 0 {
                    let (casts, tax) = cast_commander_with_tax(&mut state, active_idx);
                    if casts {
                        commander_casts_observed = commander_casts_observed.saturating_add(1);
                        max_commander_tax = max_commander_tax.max(tax);
                    }
                }
                if rng.next_usize(2) == 0 {
                    let (ms, ga, ua) = run_politics_turn(&mut state, active_idx, &mut rng);
                    monarch_swings = monarch_swings.saturating_add(ms);
                    goad_applications = goad_applications.saturating_add(ga);
                    undercity_advances = undercity_advances.saturating_add(ua);
                }
                if rng.next_usize(5) == 0 {
                    let (max_d, rejects) = run_recursive_subgame_stress(
                        &mut state,
                        config.max_subgame_depth,
                        active_idx,
                    );
                    max_subgame_depth_reached = max_subgame_depth_reached.max(max_d);
                    subgame_cap_rejections = subgame_cap_rejections.saturating_add(rejects);
                }
                if let Some(target_idx) = pick_opponent_idx(&state, active_idx, &mut rng) {
                    let dmg = 6 + u32::try_from(rng.next_usize(10)).unwrap_or(0);
                    let entry = state.seats[target_idx]
                        .commander_damage_taken
                        .entry(active_pid)
                        .or_insert(0);
                    *entry = entry.saturating_add(dmg);
                    state.seats[target_idx].life = state.seats[target_idx]
                        .life
                        .saturating_sub(i32::try_from(dmg).unwrap_or(0));
                }
                if rng.next_usize(12) == 0 && turn >= 3 {
                    push_spell_from_hand(&mut state, active_idx);
                    let trace = build_repeating_trace(pod_seed, turn, config.max_loop_steps);
                    loop_steps_executed =
                        loop_steps_executed.max(trace.len().min(config.max_loop_steps));
                    if matches!(
                        evaluate_mandatory_loop_guard(&trace, false, config.max_loop_steps),
                        LoopGuardOutcome::DrawByLoop { .. }
                    ) {
                        outcome = PodOutcomeKind::MandatoryLoopDraw;
                        break;
                    }
                }
            }
            _ => {
                step = step.saturating_add(1);
                if let Some(target_idx) = pick_opponent_idx(&state, active_idx, &mut rng) {
                    state.seats[target_idx].life = state.seats[target_idx].life.saturating_sub(8);
                }
            }
        }

        // Push and resolve one stack spell cleanly on active turn so stack transitions are exercised.
        if push_spell_from_hand(&mut state, active_idx) {
            resolve_top_of_stack(&mut state);
        }

        // Spend available mana safely (clamped at 0 so underflow never happens).
        let spend = state.seats[active_idx].mana_pool.min(2);
        state.seats[active_idx].mana_pool = state.seats[active_idx].mana_pool.saturating_sub(spend);

        // Drain floating mana at end of turn/phase (CR 500.4).
        for seat in &mut state.seats {
            seat.mana_pool = 0;
        }

        // Run deterministic SBA elimination check + CR 800.4a departure cleanup.
        let batch = run_sba_eliminations(&mut state, turn, step.saturating_add(1), None);
        if batch.len() >= 2 {
            simultaneous_elim_events = simultaneous_elim_events.saturating_add(1);
        }
        for rec in &batch {
            if matches!(rec.cause, EliminationCause::LethalCommanderDamage { .. }) {
                commander_damage_kills = commander_damage_kills.saturating_add(1);
            }
        }
        eliminations.extend(batch);

        let remaining = alive_seat_indices(&state);
        if remaining.is_empty() {
            outcome = PodOutcomeKind::SimultaneousDraw;
            break;
        } else if remaining.len() == 1 {
            winner_player_id = Some(state.seats[remaining[0]].player_id);
            outcome = PodOutcomeKind::WinnerDecided;
            break;
        }
    }

    // Drain any leftover non-loop stack entries on normal turn-cap exit (safety).
    if outcome != PodOutcomeKind::MandatoryLoopDraw {
        while !state.stack.is_empty() {
            resolve_top_of_stack(&mut state);
        }
    }

    let digest_input = format!(
        "pod={pod_index}|seed={pod_seed}|fmt={}|sc={scenario:?}|out={outcome:?}|win={winner_player_id:?}|t={turns_played}|el={}|ck={commander_damage_kills}|cc={commander_casts_observed}|tax={max_commander_tax}|mon={monarch_swings}|goad={goad_applications}|und={undercity_advances}|ls={loop_steps_executed}|sd={max_subgame_depth_reached}|sr={subgame_cap_rejections}|sim={simultaneous_elim_events}",
        format.as_str(),
        eliminations.len()
    );
    let pod_digest = fnv1a_64(digest_input.as_bytes());

    let result = PodResult {
        pod_index,
        seed: pod_seed,
        format,
        seat_count,
        scenario,
        outcome,
        winner_player_id,
        turns_played,
        eliminations,
        commander_damage_kills,
        commander_casts_observed,
        max_commander_tax,
        monarch_swings,
        goad_applications,
        undercity_advances,
        loop_steps_executed,
        optional_loop_escape_seen,
        max_subgame_depth_reached,
        subgame_cap_rejections,
        simultaneous_elim_events,
        pod_digest,
    };

    (state, result)
}

fn alive_seat_indices(state: &PodState) -> Vec<usize> {
    state
        .seats
        .iter()
        .enumerate()
        .filter_map(|(idx, s)| s.alive.then_some(idx))
        .collect()
}

fn pick_opponent_idx(state: &PodState, active_idx: usize, rng: &mut SplitMix64) -> Option<usize> {
    let opps: Vec<usize> = state
        .seats
        .iter()
        .enumerate()
        .filter_map(|(idx, s)| (s.alive && idx != active_idx).then_some(idx))
        .collect();
    if opps.is_empty() {
        None
    } else {
        Some(opps[rng.next_usize(opps.len())])
    }
}

fn cast_commander_with_tax(state: &mut PodState, seat_idx: usize) -> (bool, u32) {
    let seat = &mut state.seats[seat_idx];
    // Move commander command_zone -> battlefield -> command_zone (simulating cast + removal/return)
    // while strictly enforcing CR 903.8 (+2 generic tax per command-zone cast).
    if let Some(cmdr_id) = seat.command_zone.pop() {
        seat.battlefield.push(cmdr_id);
        seat.command_zone_casts = seat.command_zone_casts.saturating_add(1);
        seat.commander_tax = seat.command_zone_casts.saturating_mul(2);
        // Immediately return to command zone so the next stress cycle can recast and drift tax up.
        if let Some(returned) = seat.battlefield.pop() {
            seat.command_zone.push(returned);
        }
        return (true, seat.commander_tax);
    }
    (false, seat.commander_tax)
}

fn run_politics_turn(
    state: &mut PodState,
    active_idx: usize,
    rng: &mut SplitMix64,
) -> (u32, u32, u32) {
    let active_pid = state.seats[active_idx].player_id;
    let mut monarch_swings = 0u32;
    let mut goad_applications = 0u32;
    let mut undercity_advances = 0u32;

    // Monarch claim / combat steal (CR 724).
    if state.monarch_holder != Some(active_pid) {
        state.monarch_holder = Some(active_pid);
        monarch_swings = monarch_swings.saturating_add(1);
    }
    // Monarch draws a card from library to hand at end step when available.
    if let Some(card) = state.seats[active_idx].library.pop() {
        state.seats[active_idx].hand.push(card);
    }

    // Undercity room advance (CR 725) using real `ef_mtg_politics::UndercityRoom`.
    state.initiative_holder = Some(active_pid);
    let next_room = match state.seats[active_idx].undercity_room {
        Some(room) => room.default_next().unwrap_or(UndercityRoom::SecretEntrance),
        None => UndercityRoom::SecretEntrance,
    };
    state.seats[active_idx].undercity_room = Some(next_room);
    undercity_advances = undercity_advances.saturating_add(1);

    // Goad a random opponent's battlefield permanent (CR 701.15).
    if let Some(target_idx) = pick_opponent_idx(state, active_idx, rng)
        && let Some(&creature_id) = state.seats[target_idx].battlefield.first()
    {
        let target_pid = state.seats[target_idx].player_id;
        state.goads.push(ActiveGoad {
            creature_id,
            goaded_by: active_pid,
            expires_before_player: active_pid,
        });
        goad_applications = goad_applications.saturating_add(1);
        // Query legal attack targets to exercise goad filtering & fallback.
        let _targets = valid_goad_attack_targets(state, target_pid, creature_id);
    }

    (monarch_swings, goad_applications, undercity_advances)
}

fn run_recursive_subgame_stress(
    state: &mut PodState,
    max_subgame_depth: usize,
    active_idx: usize,
) -> (usize, usize) {
    // Snapshot commander tax and commander damage before entering subgames to assert zero bleed.
    let saved_taxes: Vec<u32> = state.seats.iter().map(|s| s.commander_tax).collect();
    let saved_cmdr_dmg: Vec<BTreeMap<u32, u32>> = state
        .seats
        .iter()
        .map(|s| s.commander_damage_taken.clone())
        .collect();

    let mut max_depth_reached = 0usize;
    let mut rejections = 0usize;

    // Push nested subgame frames up to max_subgame_depth, then attempt one overflow push.
    for _ in 0..=max_subgame_depth {
        if state.active_subgame_depth >= max_subgame_depth {
            rejections = rejections.saturating_add(1);
            break;
        }
        state.active_subgame_depth = state.active_subgame_depth.saturating_add(1);
        max_depth_reached = max_depth_reached.max(state.active_subgame_depth);
    }

    // Unwind LIFO and apply CR 727.4 life-loss penalty via `ef_mtg_subgames::compute_life_loss`.
    while state.active_subgame_depth > 0 {
        state.active_subgame_depth -= 1;
        let penalty = if state.active_subgame_depth == 0 {
            SubgameLossPenalty::HalveLifeRoundedUp
        } else {
            SubgameLossPenalty::FixedLifeLoss(2)
        };
        for (idx, seat) in state.seats.iter_mut().enumerate() {
            if seat.alive && idx != active_idx {
                let loss = compute_life_loss(seat.life, penalty);
                // Keep simulation safe from instantaneous negative overflow while still applying loss.
                seat.life = seat.life.saturating_sub(loss.min(6));
            }
        }
    }

    // Restore parent commander trackers strictly (zero subgame bleed).
    for (idx, seat) in state.seats.iter_mut().enumerate() {
        seat.commander_tax = saved_taxes[idx];
        seat.commander_damage_taken = saved_cmdr_dmg[idx].clone();
    }

    (max_depth_reached, rejections)
}

fn push_spell_from_hand(state: &mut PodState, seat_idx: usize) -> bool {
    let seat = &mut state.seats[seat_idx];
    if let Some(obj_id) = seat.hand.pop() {
        let controller_id = seat.player_id;
        state.stack.push(StackItem {
            object_id: obj_id,
            controller_id,
        });
        true
    } else {
        false
    }
}

fn resolve_top_of_stack(state: &mut PodState) {
    if let Some(item) = state.stack.pop()
        && let Some(owner) = state
            .seats
            .iter_mut()
            .find(|s| s.player_id == item.controller_id)
    {
        if owner.alive {
            owner.graveyard.push(item.object_id);
        } else {
            owner.departed_exile.push(item.object_id);
        }
    }
}

fn run_sba_eliminations(
    state: &mut PodState,
    turn: u32,
    step: u32,
    override_cause: Option<EliminationCause>,
) -> Vec<EliminationRecord> {
    let threshold = state.commander_damage_threshold;
    let mut pending: Vec<(usize, u32, EliminationCause)> = Vec::new();

    for (idx, seat) in state.seats.iter().enumerate() {
        if !seat.alive {
            continue;
        }
        let lethal_cmdr = seat
            .commander_damage_taken
            .iter()
            .find_map(|(&src, &dmg)| (dmg >= threshold).then_some(src));

        if let Some(src_pid) = lethal_cmdr {
            pending.push((
                idx,
                seat.player_id,
                override_cause.unwrap_or(EliminationCause::LethalCommanderDamage {
                    source_player_id: src_pid,
                }),
            ));
        } else if seat.life <= 0 {
            pending.push((
                idx,
                seat.player_id,
                override_cause.unwrap_or(EliminationCause::LifeZeroOrLess),
            ));
        }
    }

    // Sort deterministically by player_id within the same `(turn, step)` SBA pass.
    pending.sort_by_key(|&(_, pid, _)| pid);

    let mut records = Vec::with_capacity(pending.len());
    for (idx, player_id, cause) in pending {
        state.seats[idx].alive = false;
        cleanup_departed_seat(state, idx, player_id);
        records.push(EliminationRecord {
            player_id,
            turn,
            step,
            cause,
        });
    }

    records
}

/// Applies CR 800.4a departure cleanup while conserving every `ObjectId` in `departed_exile`.
fn cleanup_departed_seat(state: &mut PodState, seat_idx: usize, player_id: u32) {
    // Exile any stack items controlled by the departing player (zero orphans, zero loss).
    let mut remaining_stack = Vec::with_capacity(state.stack.len());
    let mut exiled_from_stack = Vec::new();
    for item in state.stack.drain(..) {
        if item.controller_id == player_id {
            exiled_from_stack.push(item.object_id);
        } else {
            remaining_stack.push(item);
        }
    }
    state.stack = remaining_stack;

    // Clear monarch / initiative designations if held by the departing player.
    if state.monarch_holder == Some(player_id) {
        state.monarch_holder = None;
    }
    if state.initiative_holder == Some(player_id) {
        state.initiative_holder = None;
    }
    state.goads.retain(|g| g.goaded_by != player_id);

    let seat = &mut state.seats[seat_idx];
    seat.mana_pool = 0;
    seat.departed_exile.extend(exiled_from_stack);
    seat.departed_exile.append(&mut seat.library);
    seat.departed_exile.append(&mut seat.hand);
    seat.departed_exile.append(&mut seat.battlefield);
    seat.departed_exile.append(&mut seat.graveyard);
    seat.departed_exile.append(&mut seat.command_zone);
}

fn build_repeating_trace(seed: u64, turn: u32, max_steps: usize) -> Vec<u64> {
    let base = seed ^ u64::from(turn).wrapping_mul(0x9E37_79B9);
    let len = max_steps.clamp(4, 8);
    let mut trace = Vec::with_capacity(len);
    trace.push(base);
    trace.push(base.wrapping_add(1));
    trace.push(base.wrapping_add(2));
    // Deterministic cycle back to index 1.
    trace.push(base.wrapping_add(1));
    trace
}
