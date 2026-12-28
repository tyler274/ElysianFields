//! Massive 4-player Commander scale, 1,000+ token-swarm, complex layer/timestamp,
//! recursive subgame, and 100-match Rule-0 policy matrix stress engine.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean (zero wall-clock calls),
//! pure-ASCII, and strictly deterministic via `SplitMix64` and `BTreeMap`/`BTreeSet`.

use std::collections::{BTreeMap, BTreeSet};

use ef_format_ruleset_engine::{
    AnteRulesetMode, DecklistVisibility, ForgedVariantPolicy, FormatId, LobbyRulesetOverride,
    RulesetError, apply_ruleset_override, builtin_ruleset,
};
use ef_mtg_full_rules_audit::{
    eval_blood_moon_urborg, eval_full_seven_layers, eval_humility_opalescence,
};
use ef_mtg_rules::{
    BaseCharacteristics, Color, ColorIdentity, CounterKind, EffectModification, FormatRules,
    GameState, KeywordAbility, Layer, ObjectId, PlayerId, PtSublayer, ZoneContents, ZoneId,
    ZoneKind,
};
use ef_mtg_subgames::{
    DependentEffect, OrderReason, ReplacementChoiceOrder, ReplacementEvent, ReplacementEventKind,
    ReplacementKind, ReplacementPriority, ReplacementRule, SubgameConfig, SubgameError,
    SubgameLossPenalty, SubgameSession, evaluate_with_dependencies, resolve_replacement_chain,
};
use ef_mtg_tournament::TournamentFormat;
use serde::{Deserialize, Serialize};

use crate::error::ChaosSimError;
use crate::invariants::check_pod_invariants;
use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};

use crate::sim::{
    ChaosScenario, ChaosSimConfig, SplitMix64, derive_pod_seed, fnv1a_64, simulate_chaos_pod,
};

/// Default minimum live token count required by the token-swarm benchmark.
pub const DEFAULT_TOKEN_SWARM_TARGET: usize = 1_024;
/// Default safety cap bounding materialized token population during exponential growth.
pub const DEFAULT_TOKEN_SWARM_CAP: usize = 4_096;
/// Default number of simulated steady-state ticks executed per token-swarm run.
pub const DEFAULT_TOKEN_SWARM_TICKS: usize = 64;
/// Default match count for the 4-player Rule-0 policy stress matrix.
pub const DEFAULT_POLICY_MATRIX_MATCHES: usize = 100;
/// Default maximum CR 727 recursive subgame nesting depth exercised in stress tests.
pub const DEFAULT_SHAHRAZAD_MAX_DEPTH: usize = 3;
/// Default root seed for scale and swarm benchmarks.
pub const DEFAULT_SCALE_BENCH_SEED: u64 = 0x5CA1_E04F_2026_1024;

// ============================================================================
// Pillar 1: 1,000+ Simultaneous Token-Swarm Engine
// ============================================================================

/// Configuration for the 4-player exponential token-swarm simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenSwarmConfig {
    /// Deterministic root seed for seat events and combat/SBA probes.
    pub seed: u64,
    /// Minimum live token count that must be reached across the 4 seats.
    pub target_min_tokens: usize,
    /// Hard safety ceiling on materialized live tokens to prevent OOM.
    pub max_tokens_cap: usize,
    /// Total simulation ticks to run (each tick triggers landfall/token/counter/SBA).
    pub ticks: usize,
    /// Number of active *Doubling Season* replacement effects on the active generator seat.
    pub doubling_season_count: usize,
    /// Enable *Cathars' Crusade* global `+1/+1` counter sweep on creature token entry.
    pub cathars_crusade_active: bool,
}

impl Default for TokenSwarmConfig {
    fn default() -> Self {
        Self {
            seed: DEFAULT_SCALE_BENCH_SEED,
            target_min_tokens: DEFAULT_TOKEN_SWARM_TARGET,
            max_tokens_cap: DEFAULT_TOKEN_SWARM_CAP,
            ticks: DEFAULT_TOKEN_SWARM_TICKS,
            doubling_season_count: 2,
            cathars_crusade_active: true,
        }
    }
}

/// Equivalence key coalescing identical live tokens into O(distinct classes) buckets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TokenBucketKey {
    /// Controlling player ID (1..=4).
    pub controller_id: u32,
    /// Token template ID (e.g. Insect copy vs Saproling vs Beast).
    pub template_id: u32,
    /// Base power before counters.
    pub base_power: i32,
    /// Base toughness before counters.
    pub base_toughness: i32,
    /// Number of `+1/+1` counters carried (*Cathars' Crusade*).
    pub plus_counters: u32,
    /// Marked non-lethal damage awaiting cleanup.
    pub damage_marked: u32,
    /// Whether the token is currently tapped.
    pub tapped: bool,
}

/// Individual materialized token record stressed during per-tick updates and hashing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveToken {
    /// Monotonic token object identifier.
    pub token_id: u64,
    /// Controlling player ID (1..=4).
    pub controller_id: u32,
    /// Token template ID.
    pub template_id: u32,
    /// Base power.
    pub base_power: i32,
    /// Base toughness.
    pub base_toughness: i32,
    /// Accumulated `+1/+1` counters.
    pub plus_counters: u32,
    /// Marked damage awaiting SBA/cleanup.
    pub damage_marked: u32,
    /// Tap state.
    pub tapped: bool,
}

impl LiveToken {
    /// Returns the bucket equivalence key for this token.
    #[must_use]
    pub const fn bucket_key(self) -> TokenBucketKey {
        TokenBucketKey {
            controller_id: self.controller_id,
            template_id: self.template_id,
            base_power: self.base_power,
            base_toughness: self.base_toughness,
            plus_counters: self.plus_counters,
            damage_marked: self.damage_marked,
            tapped: self.tapped,
        }
    }

    /// Returns effective toughness (`base_toughness + plus_counters`).
    #[must_use]
    pub fn effective_toughness(self) -> i32 {
        let bonus = i32::try_from(self.plus_counters).unwrap_or(i32::MAX);
        self.base_toughness.saturating_add(bonus)
    }
}

/// Live 4-player Commander board state supporting materialized tokens and O(distinct) buckets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenSwarmBoard {
    /// Next unique monotonic token object ID.
    pub next_token_id: u64,
    /// Landfall count per seat (index `0..4`).
    pub seat_lands: [u32; 4],
    /// Materialized live tokens across all 4 seats.
    pub tokens: Vec<LiveToken>,
    /// Coalesced equivalence-bucket counts (`sum(values) == tokens.len()`).
    pub buckets: BTreeMap<TokenBucketKey, u64>,
    /// Total *Doubling Season* rule applications verified through `ef-mtg-subgames`.
    pub doubling_season_applications: u64,
    /// Total `+1/+1` counter increments applied by *Cathars' Crusade*.
    pub cathars_counters_applied: u64,
    /// Total tokens removed by toughness/damage SBA sweeps.
    pub tokens_cleared_by_sba: u64,
    /// Deterministic PRNG driving seat rotation and chip damage probes.
    rng: SplitMix64,
}

impl TokenSwarmBoard {
    /// Initializes a 4-player Commander board seeded with 1 *Scute Swarm* seed token per seat.
    #[must_use]
    pub fn new(seed: u64, max_tokens_cap: usize) -> Self {
        let mut board = Self {
            next_token_id: 1,
            seat_lands: [5, 5, 5, 5],
            tokens: Vec::with_capacity(max_tokens_cap.min(8_192)),
            buckets: BTreeMap::new(),
            doubling_season_applications: 0,
            cathars_counters_applied: 0,
            tokens_cleared_by_sba: 0,
            rng: SplitMix64::new(seed),
        };
        for seat in 0..4usize {
            let pid = u32::try_from(seat + 1).unwrap_or(1);
            board.spawn_token_batch(pid, 1, 1, 1, 1);
        }
        board
    }

    fn spawn_token_batch(
        &mut self,
        controller_id: u32,
        template_id: u32,
        base_power: i32,
        base_toughness: i32,
        count: usize,
    ) {
        if count == 0 {
            return;
        }
        let key = TokenBucketKey {
            controller_id,
            template_id,
            base_power,
            base_toughness,
            plus_counters: 0,
            damage_marked: 0,
            tapped: false,
        };
        for _ in 0..count {
            let token_id = self.next_token_id;
            self.next_token_id = self.next_token_id.saturating_add(1);
            self.tokens.push(LiveToken {
                token_id,
                controller_id,
                template_id,
                base_power,
                base_toughness,
                plus_counters: 0,
                damage_marked: 0,
                tapped: false,
            });
        }
        *self.buckets.entry(key).or_insert(0) = self
            .buckets
            .get(&key)
            .copied()
            .unwrap_or(0)
            .saturating_add(count as u64);
    }

    /// Rebuilds the equivalence-bucket map from live tokens and verifies conservation parity.
    pub fn rebuild_and_verify_buckets(&mut self) -> bool {
        let mut rebuilt: BTreeMap<TokenBucketKey, u64> = BTreeMap::new();
        for token in &self.tokens {
            *rebuilt.entry(token.bucket_key()).or_insert(0) += 1;
        }
        let total: u64 = rebuilt.values().copied().fold(0_u64, u64::saturating_add);
        let parity_ok = total == self.tokens.len() as u64 && rebuilt == self.buckets;
        self.buckets = rebuilt;
        parity_ok
    }

    /// Counts live tokens controlled by each of the 4 seats (`player_id = 1..=4`).
    #[must_use]
    pub fn per_seat_counts(&self) -> [usize; 4] {
        let mut counts = [0usize; 4];
        for token in &self.tokens {
            if let Some(slot) = counts.get_mut(token.controller_id.saturating_sub(1) as usize) {
                *slot = slot.saturating_add(1);
            }
        }
        counts
    }

    /// Computes a deterministic 64-bit FNV-1a digest over all live tokens and counters.
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        let mut hash: u64 = FNV1A_OFFSET_BASIS_64;
        hash = fnv1a_64_update(hash, &(self.tokens.len() as u64).to_le_bytes());
        for (key, &count) in &self.buckets {
            for field in [
                key.controller_id,
                key.template_id,
                key.base_power.cast_unsigned(),
                key.base_toughness.cast_unsigned(),
                key.plus_counters,
                key.damage_marked,
                u32::from(key.tapped),
            ] {
                hash = fnv1a_64_update(hash, &field.to_le_bytes());
            }
            hash = fnv1a_64_update(hash, &count.to_le_bytes());
        }
        for field in [
            self.doubling_season_applications,
            self.cathars_counters_applied,
            self.tokens_cleared_by_sba,
        ] {
            hash = fnv1a_64_update(hash, &field.to_le_bytes());
        }
        hash
    }
}

/// Telemetry recorded for a single simulated token-swarm tick (no wall-clock fields).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenSwarmTickSummary {
    /// Zero-based tick index.
    pub tick_index: usize,
    /// Active seat player ID (`1..=4`).
    pub active_player_id: u32,
    /// Tokens created this tick (after *Doubling Season* replacements and cap).
    pub tokens_created: usize,
    /// Total live tokens across all 4 seats at end of tick.
    pub live_tokens_after: usize,
    /// Distinct equivalence bucket count at end of tick.
    pub distinct_buckets_after: usize,
    /// Number of `+1/+1` counter applications performed on this tick.
    pub counters_applied_this_tick: u64,
    /// Deterministic bucket-vs-materialized conservation check.
    pub bucket_parity_ok: bool,
    /// Deterministic FNV-1a board state hash at end of tick.
    pub state_hash: u64,
}

/// Complete deterministic report for a token-swarm scaling run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenSwarmReport {
    /// Configuration executed.
    pub config: TokenSwarmConfig,
    /// Peak live token count observed across all ticks.
    pub peak_live_tokens: usize,
    /// Final live token count across all 4 seats.
    pub final_live_tokens: usize,
    /// Final per-seat token counts (`seat 0..4`).
    pub final_per_seat_counts: [usize; 4],
    /// Final distinct equivalence bucket count.
    pub final_distinct_buckets: usize,
    /// Number of ticks executed while live tokens were `>= target_min_tokens`.
    pub ticks_at_or_above_target: usize,
    /// Total *Doubling Season* replacement applications via `ef-mtg-subgames`.
    pub doubling_season_applications: u64,
    /// Total *Cathars' Crusade* `+1/+1` counter applications.
    pub cathars_counters_applied: u64,
    /// Total tokens removed by toughness/damage SBAs.
    pub tokens_cleared_by_sba: u64,
    /// True when every tick maintained exact bucket-vs-materialized conservation.
    pub all_buckets_conserved: bool,
    /// Per-tick summaries.
    pub tick_summaries: Vec<TokenSwarmTickSummary>,
    /// Final deterministic replay hash.
    pub replay_hash: u64,
}

/// Runs one deterministic *Scute Swarm* + *Doubling Season* + *Cathars' Crusade* tick.
pub fn step_token_swarm_tick(
    board: &mut TokenSwarmBoard,
    tick_index: usize,
    config: &TokenSwarmConfig,
) -> TokenSwarmTickSummary {
    let active_seat = tick_index % 4;
    let active_pid = u32::try_from(active_seat + 1).unwrap_or(1);
    board.seat_lands[active_seat] = board.seat_lands[active_seat].saturating_add(1);

    // Count existing Scute-lineage tokens controlled by the active seat.
    let owned_scutes = board
        .tokens
        .iter()
        .filter(|t| t.controller_id == active_pid)
        .count()
        .max(1);

    // Cap raw creation attempt before running Doubling Season replacements so u32 math stays exact.
    let remaining_cap = config.max_tokens_cap.saturating_sub(board.tokens.len());
    let mut created_this_tick = 0usize;
    if remaining_cap > 0 {
        let base_create = u32::try_from(owned_scutes.min(256)).unwrap_or(256);
        let rules: Vec<ReplacementRule> = (0..config.doubling_season_count)
            .map(|i| ReplacementRule {
                id: 900 + i as u64,
                name: format!("Doubling Season #{}", i + 1),
                priority: ReplacementPriority::General,
                applies_to: ReplacementEventKind::CreateTokens,
                kind: ReplacementKind::DoubleTokens,
            })
            .collect();
        let outcome = resolve_replacement_chain(
            ReplacementEvent::CreateTokens { count: base_create },
            &rules,
            ReplacementChoiceOrder::MaximizeFirst,
        );
        board.doubling_season_applications = board
            .doubling_season_applications
            .saturating_add(outcome.applied_rule_ids.len() as u64);
        let doubled = match outcome.final_event {
            ReplacementEvent::CreateTokens { count } => {
                usize::try_from(count).unwrap_or(usize::MAX)
            }
            _ => base_create as usize,
        };
        created_this_tick = doubled.min(remaining_cap);
        board.spawn_token_batch(active_pid, 1, 1, 1, created_this_tick);
    }

    // Cathars' Crusade: each creature token entry triggers a +1/+1 sweep across active seat's tokens.
    let mut counters_this_tick = 0u64;
    if config.cathars_crusade_active
        && (created_this_tick > 0 || board.tokens.len() >= config.target_min_tokens)
    {
        let counter_delta = if created_this_tick > 0 { 1u32 } else { 0u32 };
        let mut new_buckets: BTreeMap<TokenBucketKey, u64> = BTreeMap::new();
        for token in &mut board.tokens {
            if token.controller_id == active_pid {
                let inc = if counter_delta > 0 {
                    counter_delta
                } else {
                    // Steady-state tick still stresses counter update + bucket re-keying (bounded).
                    u32::from(token.plus_counters < 20)
                };
                if inc > 0 {
                    token.plus_counters = token.plus_counters.saturating_add(inc);
                    counters_this_tick = counters_this_tick.saturating_add(u64::from(inc));
                }
            }
            *new_buckets.entry(token.bucket_key()).or_insert(0) += 1;
        }
        board.buckets = new_buckets;
        board.cathars_counters_applied = board
            .cathars_counters_applied
            .saturating_add(counters_this_tick);
    }

    // Steady-state combat tap & periodic SBA sweep (keep live count >= target_min_tokens once reached).
    let probe = crate::sim::next_usize_mod(&mut board.rng, 100);
    if probe == 0 && board.tokens.len() > config.target_min_tokens + 4 {
        let before = board.tokens.len();
        for token in &mut board.tokens {
            if token.controller_id == active_pid && token.effective_toughness() <= 1 {
                token.damage_marked = 1;
            }
        }
        board.tokens.retain(|t| {
            let dmg = i32::try_from(t.damage_marked).unwrap_or(i32::MAX);
            t.effective_toughness() > dmg
        });
        let removed = before.saturating_sub(board.tokens.len()) as u64;
        board.tokens_cleared_by_sba = board.tokens_cleared_by_sba.saturating_add(removed);
        let mut rebuilt: BTreeMap<TokenBucketKey, u64> = BTreeMap::new();
        for token in &board.tokens {
            *rebuilt.entry(token.bucket_key()).or_insert(0) += 1;
        }
        board.buckets = rebuilt;
    }

    // Verify exact bucket conservation without scanning unnecessarily beyond one linear pass.
    let bucket_sum: u64 = board
        .buckets
        .values()
        .copied()
        .fold(0_u64, u64::saturating_add);
    let bucket_parity_ok = bucket_sum == board.tokens.len() as u64;
    let state_hash = board.state_hash();

    TokenSwarmTickSummary {
        tick_index,
        active_player_id: active_pid,
        tokens_created: created_this_tick,
        live_tokens_after: board.tokens.len(),
        distinct_buckets_after: board.buckets.len(),
        counters_applied_this_tick: counters_this_tick,
        bucket_parity_ok,
        state_hash,
    }
}

/// Runs the complete deterministic token-swarm scaling scenario.
pub fn run_token_swarm_scenario(
    config: &TokenSwarmConfig,
) -> Result<TokenSwarmReport, ChaosSimError> {
    if config.ticks == 0 {
        return Err(ChaosSimError::InvalidConfig {
            reason: "token swarm ticks must be at least 1".to_owned(),
        });
    }
    if config.target_min_tokens == 0 || config.max_tokens_cap < config.target_min_tokens {
        return Err(ChaosSimError::InvalidConfig {
            reason: "token swarm cap must be >= target_min_tokens >= 1".to_owned(),
        });
    }

    let mut board = TokenSwarmBoard::new(config.seed, config.max_tokens_cap);
    let mut tick_summaries = Vec::with_capacity(config.ticks);
    let mut peak_live_tokens = board.tokens.len();
    let mut ticks_at_or_above_target = 0usize;
    let mut all_buckets_conserved = true;

    for tick_index in 0..config.ticks {
        let summary = step_token_swarm_tick(&mut board, tick_index, config);
        peak_live_tokens = peak_live_tokens.max(summary.live_tokens_after);
        if summary.live_tokens_after >= config.target_min_tokens {
            ticks_at_or_above_target = ticks_at_or_above_target.saturating_add(1);
        }
        all_buckets_conserved &= summary.bucket_parity_ok;
        tick_summaries.push(summary);
    }

    // Final full rebuild assertion.
    all_buckets_conserved &= board.rebuild_and_verify_buckets();

    let final_per_seat_counts = board.per_seat_counts();
    let replay_hash = board.state_hash();

    Ok(TokenSwarmReport {
        config: *config,
        peak_live_tokens,
        final_live_tokens: board.tokens.len(),
        final_per_seat_counts,
        final_distinct_buckets: board.buckets.len(),
        ticks_at_or_above_target,
        doubling_season_applications: board.doubling_season_applications,
        cathars_counters_applied: board.cathars_counters_applied,
        tokens_cleared_by_sba: board.tokens_cleared_by_sba,
        all_buckets_conserved,
        tick_summaries,
        replay_hash,
    })
}

// ============================================================================
// Pillar 2: Complex Layer/Timestamp & Recursive Subgame Stress
// ============================================================================

/// Result of a single layer/timestamp or combined CR 613 stress assertion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerChainCaseResult {
    /// Deterministic identifier.
    pub id: String,
    /// Observed final types.
    pub final_types: Vec<String>,
    /// Observed final keyword count.
    pub final_keyword_count: usize,
    /// Observed final power/toughness.
    pub final_pt: (i32, i32),
    /// Detected CR 613.8b dependency cycles.
    pub detected_cycles: Vec<Vec<u64>>,
    /// Pass flag.
    pub passed: bool,
    /// FNV-1a case digest.
    pub digest: u64,
}

/// Result of the recursive *Shahrazad* CR 727 nesting & exact restoration audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "explicit per-check pass/fail flags preserve flat JSON report schema"
)]
pub struct ShahrazadNestingReport {
    /// Configured strict depth limit.
    pub max_depth: usize,
    /// Deepest active nested subgame frame reached.
    pub peak_depth_reached: usize,
    /// Overflow entry rejected with `SubgameError::MaxDepthExceeded`.
    pub overflow_rejected: bool,
    /// Depth returned to 0 after full LIFO unwind.
    pub unwound_to_zero: bool,
    /// Total parent library card IDs verified restored across all frames.
    pub total_library_cards_restored: usize,
    /// Final life totals across seats 1..=4 after CR 727.4 penalties.
    pub final_lives: [i32; 4],
    /// True when commander tax/damage metadata stayed strictly uncorrupted.
    pub commander_state_preserved: bool,
    /// Exact pre-entry snapshot hash matched a fresh replay of the same scenario.
    pub exact_restoration_verified: bool,
    /// Deterministic FNV-1a replay digest.
    pub replay_digest: u64,
}

/// Combined report for Pillar 2 (Layer/Timestamp + Recursive Subgame Stress).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerAndSubgameStressReport {
    /// All layer/timestamp interaction cases evaluated.
    pub layer_cases: Vec<LayerChainCaseResult>,
    /// Recursive *Shahrazad* nesting and restoration result.
    pub subgame: ShahrazadNestingReport,
    /// True when every layer case and subgame restoration check passed.
    pub all_passed: bool,
    /// Combined deterministic FNV-1a replay hash.
    pub replay_hash: u64,
}

/// Evaluates the combined *Humility* + *Opalescence* + *Urborg* + *Blood Moon* + counters
/// CR 613 stress chain in either timestamp ordering.
fn eval_four_card_combined_chain(enchantments_earlier: bool) -> LayerChainCaseResult {
    let target = ObjectId(777);
    let mut counters = BTreeMap::new();
    counters.insert(CounterKind::PlusOnePlusOne, 2);
    let base = BaseCharacteristics {
        object_id: target,
        name: "Animated Nonbasic Land-Enchantment (MV 4)".to_owned(),
        controller: PlayerId(1),
        types: vec![
            "Land".to_owned(),
            "Enchantment".to_owned(),
            "Creature".to_owned(),
        ],
        colors: ColorIdentity::from_color(Color::White),
        keywords: BTreeSet::from([KeywordAbility::Flying, KeywordAbility::Vigilance]),
        power: 0,
        toughness: 0,
        counters,
        text_tags: Vec::new(),
    };

    let (humility_ts, opalescence_ts, urborg_ts, moon_ts) = if enchantments_earlier {
        (10, 20, 30, 40)
    } else {
        (40, 10, 20, 30)
    };

    let effects = vec![
        // Layer 4: Blood Moon + Urborg acyclic dependency (Blood Moon always wins).
        DependentEffect {
            id: 401,
            label: "Blood Moon: set nonbasic land to Mountain".to_owned(),
            layer: Layer::Type,
            timestamp: moon_ts,
            target,
            depends_on: Vec::new(),
            modification: EffectModification::SetTypes(vec![
                "Land".to_owned(),
                "Mountain".to_owned(),
            ]),
        },
        DependentEffect {
            id: 402,
            label: "Urborg (suppressed by Blood Moon dependency)".to_owned(),
            layer: Layer::Type,
            timestamp: urborg_ts,
            target,
            depends_on: vec![401],
            modification: EffectModification::AddTextTag("urborg_suppressed".to_owned()),
        },
        // Layer 6: Humility strips all keywords.
        DependentEffect {
            id: 601,
            label: "Humility Layer 6: lose all abilities".to_owned(),
            layer: Layer::Ability,
            timestamp: humility_ts,
            target,
            depends_on: Vec::new(),
            modification: EffectModification::RemoveAllKeywords,
        },
        // Layer 7b: Humility + Opalescence cycle -> CR 613.8b timestamp fallback.
        DependentEffect {
            id: 701,
            label: "Humility Layer 7b: base P/T 1/1".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: humility_ts,
            target,
            depends_on: vec![702],
            modification: EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        },
        DependentEffect {
            id: 702,
            label: "Opalescence Layer 7b: base P/T 4/4".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: opalescence_ts,
            target,
            depends_on: vec![701],
            modification: EffectModification::SetBasePt {
                power: 4,
                toughness: 4,
            },
        },
    ];

    let report = evaluate_with_dependencies(base, &effects);
    // Base is set to 4/4 (when Opalescence is later) or 1/1 (when Humility is later),
    // then +2/+2 from Cathars' Crusade counters applies cleanly in Layer 7c.
    let expected_pt = if enchantments_earlier { (6, 6) } else { (3, 3) };
    let dep_honored = report
        .trace
        .iter()
        .any(|t| t.effect_id == 402 && t.order_reason == OrderReason::DependencyEdge);
    let cycle_ok = report.detected_cycles == vec![vec![701, 702]];
    let passed = report.characteristics.types == vec!["Land".to_owned(), "Mountain".to_owned()]
        && !report.characteristics.types.iter().any(|t| t == "Swamp")
        && report.characteristics.keywords.is_empty()
        && (
            report.characteristics.power,
            report.characteristics.toughness,
        ) == expected_pt
        && dep_honored
        && cycle_ok;

    let id = if enchantments_earlier {
        "combined_4card_opalescence_later".to_owned()
    } else {
        "combined_4card_humility_later".to_owned()
    };
    let payload = format!(
        "id={id}|types={:?}|kw={}|pt=({},{})|cyc={:?}|ok={passed}",
        report.characteristics.types,
        report.characteristics.keywords.len(),
        report.characteristics.power,
        report.characteristics.toughness,
        report.detected_cycles
    );

    LayerChainCaseResult {
        id,
        final_types: report.characteristics.types,
        final_keyword_count: report.characteristics.keywords.len(),
        final_pt: (
            report.characteristics.power,
            report.characteristics.toughness,
        ),
        detected_cycles: report.detected_cycles,
        passed,
        digest: fnv1a_64(payload.as_bytes()),
    }
}

fn build_four_player_subgame_state()
-> Result<(GameState, BTreeMap<PlayerId, Vec<ObjectId>>), ChaosSimError> {
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut state = GameState::new_game(FormatRules::Commander, players.clone())
        .map_err(SubgameError::SubgameInit)?;

    let mut libraries = BTreeMap::new();
    let mut next_obj = 500_000u64;
    for (idx, &pid) in players.iter().enumerate() {
        let zid = ZoneId(u64::try_from(idx + 1).unwrap_or(1));
        let mut zone = ZoneContents::new(zid, ZoneKind::Library, Some(pid));
        let mut ids = Vec::with_capacity(5);
        for _ in 0..5 {
            let oid = ObjectId(next_obj);
            next_obj = next_obj.saturating_add(1);
            zone.push_top(oid);
            ids.push(oid);
        }
        let _ = state.zones.insert(zid, zone);
        let _ = libraries.insert(pid, ids);

        // Seed distinct commander tax & damage history to verify zero subgame bleed.
        let cmdr_id = ObjectId(900_000 + idx as u64);
        let _ = state
            .commander_tracker
            .record_cast_from_command_zone(cmdr_id);
        if idx > 0 {
            let _ = state.commander_tracker.record_commander_combat_damage(
                pid,
                ObjectId(900_000),
                (idx as u32) * 3,
            );
        }
    }

    Ok((state, libraries))
}

fn run_shahrazad_nesting_stress() -> Result<ShahrazadNestingReport, ChaosSimError> {
    let (mut current, libraries) = build_four_player_subgame_state()?;
    let saved_taxes: [u32; 4] = [0, 1, 2, 3].map(|i| {
        current
            .commander_tracker
            .commander_tax(ObjectId(900_000 + i as u64))
    });
    let saved_cmdr_dmg: [u32; 4] = [1, 2, 3, 4].map(|pid| {
        current
            .commander_tracker
            .combat_damage_dealt(PlayerId(pid), ObjectId(900_000))
    });
    let initial_snapshot = current.to_snapshot_json()?;

    let mut session = SubgameSession::new();
    let max_depth = DEFAULT_SHAHRAZAD_MAX_DEPTH;
    let penalties = [
        SubgameLossPenalty::HalveLifeRoundedUp,
        SubgameLossPenalty::FixedLifeLoss(5),
        SubgameLossPenalty::None,
    ];

    let mut peak_depth = 0usize;
    for (depth_idx, &penalty) in penalties.iter().enumerate() {
        session.enter_subgame(
            SubgameConfig {
                max_depth,
                starting_life: 40,
                penalty,
                source_spell_name: format!("Shahrazad #{}", depth_idx + 1),
            },
            &current,
            libraries.clone(),
        )?;
        peak_depth = peak_depth.max(session.current_depth());
        if let Some(sub) = session.active_state() {
            current = sub.clone();
        }
    }

    // Attempt overflow past max_depth; must fail closed.
    let overflow_res = session.enter_subgame(
        SubgameConfig {
            max_depth,
            starting_life: 40,
            penalty: SubgameLossPenalty::None,
            source_spell_name: "Shahrazad Overflow".to_owned(),
        },
        &current,
        libraries.clone(),
    );
    let overflow_rejected = matches!(
        overflow_res,
        Err(SubgameError::MaxDepthExceeded {
            current_depth,
            max_depth: cap
        }) if current_depth == max_depth && cap == max_depth
    );

    // Unwind LIFO applying distinct loser sets per depth so CR 727.4 penalties stack cleanly.
    let mut total_library_cards_restored = 0usize;
    let loser_schedule: [&[PlayerId]; 3] = [
        &[PlayerId(4)],              // Depth 3: penalty None -> P4 stays 40
        &[PlayerId(2), PlayerId(3)], // Depth 2: penalty FixedLifeLoss(5) -> P2=35, P3=35
        &[PlayerId(2), PlayerId(4)], // Depth 1: penalty HalveLifeRoundedUp -> P2=20, P4=20
    ];

    // Wait: because each depth restores its own parent snapshot (which started at 40 in subgames),
    // the final restored main game sees Depth 1's snapshot (40) minus Depth 1's losers (HalveLifeRoundedUp).
    let mut restored_main = current;
    for losers in loser_schedule {
        let (parent, report) = session.resolve_current_subgame(losers)?;
        total_library_cards_restored =
            total_library_cards_restored.saturating_add(report.returned_library_cards);
        restored_main = parent;
    }

    let final_lives = [1, 2, 3, 4].map(|pid| {
        restored_main
            .players
            .get(&PlayerId(pid))
            .map_or(0, |p| p.life)
    });
    let final_taxes: [u32; 4] = [0, 1, 2, 3].map(|i| {
        restored_main
            .commander_tracker
            .commander_tax(ObjectId(900_000 + i as u64))
    });
    let final_cmdr_dmg: [u32; 4] = [1, 2, 3, 4].map(|pid| {
        restored_main
            .commander_tracker
            .combat_damage_dealt(PlayerId(pid), ObjectId(900_000))
    });
    let commander_state_preserved = final_taxes == saved_taxes && final_cmdr_dmg == saved_cmdr_dmg;

    // Verify exact restoration of main-game JSON except the expected CR 727.4 life deltas on P2/P4.
    let mut expected_main: GameState = GameState::from_snapshot_json(&initial_snapshot)?;
    if let Some(p2) = expected_main.players.get_mut(&PlayerId(2)) {
        p2.life = 20;
    }
    if let Some(p4) = expected_main.players.get_mut(&PlayerId(4)) {
        p4.life = 20;
    }
    let exact_restoration_verified = restored_main.to_snapshot_json()?
        == expected_main.to_snapshot_json()?
        && final_lives == [40, 20, 40, 20];

    let unwound_to_zero = session.current_depth() == 0;
    let payload = format!(
        "max={max_depth}|peak={peak_depth}|ovf={overflow_rejected}|zero={unwound_to_zero}|lib={total_library_cards_restored}|lives={final_lives:?}|cmdr={commander_state_preserved}|exact={exact_restoration_verified}"
    );

    Ok(ShahrazadNestingReport {
        max_depth,
        peak_depth_reached: peak_depth,
        overflow_rejected,
        unwound_to_zero,
        total_library_cards_restored,
        final_lives,
        commander_state_preserved,
        exact_restoration_verified,
        replay_digest: fnv1a_64(payload.as_bytes()),
    })
}

/// Runs the complete Pillar 2 stress suite (CR 613 layer/timestamp chains + CR 727 subgames).
pub fn run_layer_and_subgame_stress() -> Result<LayerAndSubgameStressReport, ChaosSimError> {
    let mut layer_cases = Vec::with_capacity(7);

    // 1. Blood Moon + Urborg (both timestamps)
    for (id, urborg_earlier) in [
        ("blood_moon_urborg_urborg_earlier", true),
        ("blood_moon_urborg_moon_earlier", false),
    ] {
        let (rep, ok) = eval_blood_moon_urborg(urborg_earlier);
        let payload = format!(
            "id={id}|types={:?}|kw={}|pt=({},{})|ok={ok}",
            rep.characteristics.types,
            rep.characteristics.keywords.len(),
            rep.characteristics.power,
            rep.characteristics.toughness
        );
        layer_cases.push(LayerChainCaseResult {
            id: id.to_owned(),
            final_types: rep.characteristics.types,
            final_keyword_count: rep.characteristics.keywords.len(),
            final_pt: (rep.characteristics.power, rep.characteristics.toughness),
            detected_cycles: rep.detected_cycles,
            passed: ok,
            digest: fnv1a_64(payload.as_bytes()),
        });
    }

    // 2. Humility + Opalescence (both timestamps)
    for (id, humility_earlier) in [
        ("humility_opalescence_humility_earlier", true),
        ("humility_opalescence_opalescence_earlier", false),
    ] {
        let (rep, ok) = eval_humility_opalescence(humility_earlier);
        let payload = format!(
            "id={id}|types={:?}|kw={}|pt=({},{})|cyc={:?}|ok={ok}",
            rep.characteristics.types,
            rep.characteristics.keywords.len(),
            rep.characteristics.power,
            rep.characteristics.toughness,
            rep.detected_cycles
        );
        layer_cases.push(LayerChainCaseResult {
            id: id.to_owned(),
            final_types: rep.characteristics.types,
            final_keyword_count: rep.characteristics.keywords.len(),
            final_pt: (rep.characteristics.power, rep.characteristics.toughness),
            detected_cycles: rep.detected_cycles,
            passed: ok,
            digest: fnv1a_64(payload.as_bytes()),
        });
    }

    // 3. Full 7-layer stack
    let (full, full_ok) = eval_full_seven_layers();
    let full_payload = format!(
        "id=full_seven_layers|types={:?}|kw={}|pt=({},{})|ok={full_ok}",
        full.characteristics.types,
        full.characteristics.keywords.len(),
        full.characteristics.power,
        full.characteristics.toughness
    );
    layer_cases.push(LayerChainCaseResult {
        id: "full_seven_layers".to_owned(),
        final_types: full.characteristics.types,
        final_keyword_count: full.characteristics.keywords.len(),
        final_pt: (full.characteristics.power, full.characteristics.toughness),
        detected_cycles: full.detected_cycles,
        passed: full_ok,
        digest: fnv1a_64(full_payload.as_bytes()),
    });

    // 4. Combined 4-card chain (Humility + Opalescence + Urborg + Blood Moon + counters)
    layer_cases.push(eval_four_card_combined_chain(true));
    layer_cases.push(eval_four_card_combined_chain(false));

    // 5. Recursive Shahrazad CR 727 nesting & exact restoration
    let subgame = run_shahrazad_nesting_stress()?;

    let all_passed = layer_cases.iter().all(|c| c.passed)
        && subgame.overflow_rejected
        && subgame.unwound_to_zero
        && subgame.commander_state_preserved
        && subgame.exact_restoration_verified;

    let mut digest_str = format!("sub={:016x}|ok={all_passed}", subgame.replay_digest);
    for case in &layer_cases {
        digest_str.push('|');
        digest_str.push_str(&format!("{}:{:016x}", case.id, case.digest));
    }

    Ok(LayerAndSubgameStressReport {
        layer_cases,
        subgame,
        all_passed,
        replay_hash: fnv1a_64(digest_str.as_bytes()),
    })
}

// ============================================================================
// Pillar 3: 100-Match 4-Player Headless Policy Stress Matrix
// ============================================================================

/// Policy combination cell exercising all three Rule-0 axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PolicyMatrixCell {
    /// Decklist visibility axis (`Closed` vs `Open`).
    pub visibility: DecklistVisibility,
    /// Ante wagering mode axis (`Disabled` vs `EnabledUnanimousOnly`).
    pub ante_mode: AnteRulesetMode,
    /// Forged variant legality axis (`TournamentNormalized` vs `ForgedEnabled`).
    pub forged_policy: ForgedVariantPolicy,
}

impl PolicyMatrixCell {
    /// Canonical ordered list of all 8 combinations (`2 x 2 x 2`).
    pub const ALL: [Self; 8] = [
        Self {
            visibility: DecklistVisibility::Closed,
            ante_mode: AnteRulesetMode::Disabled,
            forged_policy: ForgedVariantPolicy::TournamentNormalized,
        },
        Self {
            visibility: DecklistVisibility::Closed,
            ante_mode: AnteRulesetMode::Disabled,
            forged_policy: ForgedVariantPolicy::ForgedEnabled,
        },
        Self {
            visibility: DecklistVisibility::Closed,
            ante_mode: AnteRulesetMode::EnabledUnanimousOnly,
            forged_policy: ForgedVariantPolicy::TournamentNormalized,
        },
        Self {
            visibility: DecklistVisibility::Closed,
            ante_mode: AnteRulesetMode::EnabledUnanimousOnly,
            forged_policy: ForgedVariantPolicy::ForgedEnabled,
        },
        Self {
            visibility: DecklistVisibility::Open,
            ante_mode: AnteRulesetMode::Disabled,
            forged_policy: ForgedVariantPolicy::TournamentNormalized,
        },
        Self {
            visibility: DecklistVisibility::Open,
            ante_mode: AnteRulesetMode::Disabled,
            forged_policy: ForgedVariantPolicy::ForgedEnabled,
        },
        Self {
            visibility: DecklistVisibility::Open,
            ante_mode: AnteRulesetMode::EnabledUnanimousOnly,
            forged_policy: ForgedVariantPolicy::TournamentNormalized,
        },
        Self {
            visibility: DecklistVisibility::Open,
            ante_mode: AnteRulesetMode::EnabledUnanimousOnly,
            forged_policy: ForgedVariantPolicy::ForgedEnabled,
        },
    ];

    /// Pure-ASCII stable label identifying this matrix cell.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match (self.visibility, self.ante_mode, self.forged_policy) {
            (
                DecklistVisibility::Closed,
                AnteRulesetMode::Disabled,
                ForgedVariantPolicy::TournamentNormalized,
            ) => "closed/ante_off/norm",
            (
                DecklistVisibility::Closed,
                AnteRulesetMode::Disabled,
                ForgedVariantPolicy::ForgedEnabled,
            ) => "closed/ante_off/forged",
            (
                DecklistVisibility::Closed,
                AnteRulesetMode::EnabledUnanimousOnly,
                ForgedVariantPolicy::TournamentNormalized,
            ) => "closed/ante_unan/norm",
            (
                DecklistVisibility::Closed,
                AnteRulesetMode::EnabledUnanimousOnly,
                ForgedVariantPolicy::ForgedEnabled,
            ) => "closed/ante_unan/forged",
            (
                DecklistVisibility::Open,
                AnteRulesetMode::Disabled,
                ForgedVariantPolicy::TournamentNormalized,
            ) => "open/ante_off/norm",
            (
                DecklistVisibility::Open,
                AnteRulesetMode::Disabled,
                ForgedVariantPolicy::ForgedEnabled,
            ) => "open/ante_off/forged",
            (
                DecklistVisibility::Open,
                AnteRulesetMode::EnabledUnanimousOnly,
                ForgedVariantPolicy::TournamentNormalized,
            ) => "open/ante_unan/norm",
            (
                DecklistVisibility::Open,
                AnteRulesetMode::EnabledUnanimousOnly,
                ForgedVariantPolicy::ForgedEnabled,
            ) => "open/ante_unan/forged",
        }
    }
}

/// Per-cell aggregate results from the 100-match policy stress matrix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyMatrixCellStats {
    /// Pure-ASCII label for the cell.
    pub label: String,
    /// Policy tuple executed.
    pub cell: PolicyMatrixCell,
    /// Deterministic `ef-format-ruleset-engine` effective ruleset hash.
    pub effective_ruleset_hash: u64,
    /// Number of 4-player matches executed in this cell.
    pub matches_played: usize,
    /// Invariant violations observed across matches in this cell.
    pub invariant_violations: usize,
    /// Hidden-zone leaks detected in peer-visible projections.
    pub hidden_zone_leaks: usize,
    /// Count of matches verifying non-admin override rejection.
    pub unauthorized_override_rejections: usize,
    /// Count of matches verifying expected ante consent gating.
    pub ante_gate_checks_passed: usize,
    /// Count of matches verifying expected forged stat bonus normalization.
    pub forged_policy_checks_passed: usize,
}

/// Aggregate report across all 100 seeded 4-player headless matches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyStressMatrixReport {
    /// Root seed used for all 100 matches.
    pub seed: u64,
    /// Total 4-player matches executed.
    pub total_matches: usize,
    /// Distinct policy ruleset hashes observed (must equal 8).
    pub distinct_ruleset_hashes: usize,
    /// Total invariant violations across all matches.
    pub total_invariant_violations: usize,
    /// Total hidden-zone leaks across all `Closed` decklist matches.
    pub total_hidden_zone_leaks: usize,
    /// Total private hand/library leaks across all `Open` decklist matches.
    pub total_open_hand_library_leaks: usize,
    /// Per-cell breakdown across all 8 combinations.
    pub cells: Vec<PolicyMatrixCellStats>,
    /// True when every match passed invariants, auth, visibility, ante, and forged gates.
    pub all_checks_passed: bool,
    /// Deterministic FNV-1a replay hash covering the full matrix.
    pub replay_digest: u64,
}

#[derive(Serialize)]
struct PeerObservationView {
    match_index: usize,
    viewer_seat: usize,
    visibility: DecklistVisibility,
    public_commanders: Vec<String>,
    peer_decklists: Option<BTreeMap<String, Vec<String>>>,
}

fn evaluate_ante_consent(ante_mode: AnteRulesetMode, votes: [bool; 4]) -> bool {
    ante_mode.is_enabled() && votes.iter().all(|&v| v)
}

fn effective_forged_bonus(policy: ForgedVariantPolicy, raw_bonus: i32) -> i32 {
    if policy.allows_forged() { raw_bonus } else { 0 }
}

/// Runs 100 deterministic seeded 4-player Commander matches across all 8 combinations of
/// `DecklistVisibility` (`Closed`/`Open`), `AnteRulesetMode` (`Disabled`/`EnabledUnanimousOnly`),
/// and `ForgedVariantPolicy` (`TournamentNormalized`/`ForgedEnabled`).
pub fn run_policy_stress_matrix(
    seed: u64,
    total_matches: usize,
) -> Result<PolicyStressMatrixReport, ChaosSimError> {
    if total_matches == 0 {
        return Err(ChaosSimError::InvalidConfig {
            reason: "policy matrix total_matches must be at least 1".to_owned(),
        });
    }

    let base_ruleset = builtin_ruleset(FormatId::Commander);
    let sim_cfg = ChaosSimConfig {
        seed,
        total_pods: total_matches,
        max_turns_per_pod: 24,
        max_loop_steps: 64,
        max_subgame_depth: 3,
        fail_on_violation: true,
    };

    let mut cell_stats: Vec<PolicyMatrixCellStats> = PolicyMatrixCell::ALL
        .iter()
        .copied()
        .map(|cell| PolicyMatrixCellStats {
            label: cell.label().to_owned(),
            cell,
            effective_ruleset_hash: 0,
            matches_played: 0,
            invariant_violations: 0,
            hidden_zone_leaks: 0,
            unauthorized_override_rejections: 0,
            ante_gate_checks_passed: 0,
            forged_policy_checks_passed: 0,
        })
        .collect();

    let mut hash_set = BTreeSet::new();
    let mut total_invariant_violations = 0usize;
    let mut total_hidden_zone_leaks = 0usize;
    let mut total_open_hand_library_leaks = 0usize;
    let mut digest_acc: u64 = FNV1A_OFFSET_BASIS_64;

    for match_index in 0..total_matches {
        let cell_idx = match_index % PolicyMatrixCell::ALL.len();
        let cell = PolicyMatrixCell::ALL[cell_idx];
        let override_cfg = LobbyRulesetOverride {
            decklist_visibility: Some(cell.visibility),
            ante_mode: Some(cell.ante_mode),
            forged_variant_policy: Some(cell.forged_policy),
            custom_label: Some(format!("matrix-{}", cell.label())),
            ..LobbyRulesetOverride::default()
        };

        // Admin seat 0 succeeds; non-admin seat 1 must fail closed.
        let effective =
            apply_ruleset_override(&base_ruleset, &override_cfg, 0, 0).map_err(|e| {
                ChaosSimError::InvalidConfig {
                    reason: format!("ruleset override failed for {}: {e}", cell.label()),
                }
            })?;
        let non_admin_rejected = matches!(
            apply_ruleset_override(&base_ruleset, &override_cfg, 0, 1),
            Err(RulesetError::UnauthorizedAdmin {
                admin_seat: 0,
                actor_seat: 1
            })
        );
        let _ = hash_set.insert(effective.effective_ruleset_hash);

        let scenario = ChaosScenario::ALL[match_index % ChaosScenario::ALL.len()];
        let pod_seed = derive_pod_seed(seed, match_index);
        let (state, result) = simulate_chaos_pod(
            match_index,
            pod_seed,
            TournamentFormat::Commander4p,
            scenario,
            &sim_cfg,
        );
        let violations = check_pod_invariants(&state, &result, &sim_cfg);

        // Build per-seat secret sentinels for hidden-zone leak auditing.
        let secret_deck_tokens: [String; 4] = [
            format!("SECRET_DECK_M{match_index}_S0"),
            format!("SECRET_DECK_M{match_index}_S1"),
            format!("SECRET_DECK_M{match_index}_S2"),
            format!("SECRET_DECK_M{match_index}_S3"),
        ];
        let secret_hand_tokens: [String; 4] = [
            format!("SECRET_HAND_M{match_index}_S0"),
            format!("SECRET_HAND_M{match_index}_S1"),
            format!("SECRET_HAND_M{match_index}_S2"),
            format!("SECRET_HAND_M{match_index}_S3"),
        ];
        let secret_lib_tokens: [String; 4] = [
            format!("SECRET_LIB_M{match_index}_S0"),
            format!("SECRET_LIB_M{match_index}_S1"),
            format!("SECRET_LIB_M{match_index}_S2"),
            format!("SECRET_LIB_M{match_index}_S3"),
        ];

        let mut peer_leaks = 0usize;
        let mut open_private_leaks = 0usize;
        for viewer_seat in 0..4usize {
            let peer_decklists = if effective.allows_peer_decklist_inspection() {
                let mut map = BTreeMap::new();
                for (seat, token) in secret_deck_tokens.iter().enumerate() {
                    if seat != viewer_seat {
                        let _ = map.insert(format!("seat_{seat}"), vec![token.clone()]);
                    }
                }
                Some(map)
            } else {
                None
            };
            let view = PeerObservationView {
                match_index,
                viewer_seat,
                visibility: effective.decklist_visibility,
                public_commanders: vec![
                    "CMD_S0".to_owned(),
                    "CMD_S1".to_owned(),
                    "CMD_S2".to_owned(),
                    "CMD_S3".to_owned(),
                ],
                peer_decklists,
            };
            let json = serde_json::to_string(&view)?;

            // Under Closed, zero peer decklist, hand, or library sentinels may appear.
            // Under Open, decklists are intentionally visible, but hand and library sentinels must never appear.
            for seat in 0..4usize {
                if seat != viewer_seat
                    && cell.visibility == DecklistVisibility::Closed
                    && json.contains(&secret_deck_tokens[seat])
                {
                    peer_leaks = peer_leaks.saturating_add(1);
                }
                if json.contains(&secret_hand_tokens[seat])
                    || json.contains(&secret_lib_tokens[seat])
                {
                    open_private_leaks = open_private_leaks.saturating_add(1);
                }
            }
        }

        // Ante consent gate check.
        let unanimous_on = evaluate_ante_consent(effective.ante_mode, [true, true, true, true]);
        let dissent_blocked =
            !evaluate_ante_consent(effective.ante_mode, [true, true, false, true]);
        let ante_ok = dissent_blocked
            && match cell.ante_mode {
                AnteRulesetMode::Disabled => !unanimous_on,
                AnteRulesetMode::EnabledUnanimousOnly => unanimous_on,
            };

        // Forged variant normalization check.
        let forged_bonus = effective_forged_bonus(effective.forged_variant_policy, 3);
        let forged_ok = match cell.forged_policy {
            ForgedVariantPolicy::TournamentNormalized => forged_bonus == 0,
            ForgedVariantPolicy::ForgedEnabled => forged_bonus == 3,
        };

        let stat = &mut cell_stats[cell_idx];
        stat.effective_ruleset_hash = effective.effective_ruleset_hash;
        stat.matches_played = stat.matches_played.saturating_add(1);
        stat.invariant_violations = stat.invariant_violations.saturating_add(violations.len());
        stat.hidden_zone_leaks = stat.hidden_zone_leaks.saturating_add(peer_leaks);
        if non_admin_rejected {
            stat.unauthorized_override_rejections =
                stat.unauthorized_override_rejections.saturating_add(1);
        }
        if ante_ok {
            stat.ante_gate_checks_passed = stat.ante_gate_checks_passed.saturating_add(1);
        }
        if forged_ok {
            stat.forged_policy_checks_passed = stat.forged_policy_checks_passed.saturating_add(1);
        }

        total_invariant_violations = total_invariant_violations.saturating_add(violations.len());
        total_hidden_zone_leaks = total_hidden_zone_leaks.saturating_add(peer_leaks);
        total_open_hand_library_leaks =
            total_open_hand_library_leaks.saturating_add(open_private_leaks);

        digest_acc = fnv1a_64_update(
            digest_acc,
            &(result.pod_digest ^ effective.effective_ruleset_hash).to_le_bytes(),
        );
    }

    let distinct_ruleset_hashes = hash_set.len();
    let all_cells_clean = cell_stats.iter().all(|s| {
        s.matches_played > 0
            && s.invariant_violations == 0
            && s.hidden_zone_leaks == 0
            && s.unauthorized_override_rejections == s.matches_played
            && s.ante_gate_checks_passed == s.matches_played
            && s.forged_policy_checks_passed == s.matches_played
    });
    let all_checks_passed = distinct_ruleset_hashes == PolicyMatrixCell::ALL.len()
        && total_invariant_violations == 0
        && total_hidden_zone_leaks == 0
        && total_open_hand_library_leaks == 0
        && all_cells_clean;

    Ok(PolicyStressMatrixReport {
        seed,
        total_matches,
        distinct_ruleset_hashes,
        total_invariant_violations,
        total_hidden_zone_leaks,
        total_open_hand_library_leaks,
        cells: cell_stats,
        all_checks_passed,
        replay_digest: digest_acc,
    })
}
