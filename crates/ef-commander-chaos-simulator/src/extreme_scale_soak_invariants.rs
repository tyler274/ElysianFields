//! Extreme-scale 4-seat Commander chaos soak invariants covering:
//! 1. 10,000+ token swarm batching cap keeping GPU draw calls bounded.
//! 2. Hard LIFO stack depth cap preventing unbounded trigger recursion.
//! 3. Smart auto-pass deadlock breaker terminating consecutive passes within `<= 4` seats.
//! 4. Weather lightning burst clamping honoring `reduced_motion`.
//! 5. Deterministic soak digest reusing `ef_mtg_politics::compute_ledger_digest_64`.
//!
//! Pure-integer, offline-only, `#![forbid(unsafe_code)]`, `wasm32`-clean, and
//! strictly pure ASCII.

use ef_mtg_politics::compute_ledger_digest_64;
use serde::{Deserialize, Serialize};

use crate::sim::SplitMix64;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const EXTREME_CHAOS_KANI_HARNESS_COUNT: usize = 2;

/// Maximum seats in a standard Commander chaos pod.
pub const CHAOS_POD_SEATS: u8 = 4;

/// Hard upper bound on GPU instanced draw calls for any token swarm size.
pub const HARD_MAX_TOKEN_DRAW_CALLS: u32 = 64;

/// Default maximum token instances placed in one standard instanced batch.
pub const DEFAULT_TOKEN_BATCH_SIZE: u32 = 1_024;

/// Hard upper bound on LIFO stack depth preventing unbounded trigger recursion.
pub const HARD_MAX_LIFO_STACK_DEPTH: usize = 256;

/// Maximum lightning flash intensity under standard mode (`100.00%`).
pub const STANDARD_LIGHTNING_PEAK_BPS: u16 = 10_000;

/// Minimum lightning cooldown under standard mode (`< 3 Hz` photosafety floor).
pub const STANDARD_LIGHTNING_MIN_COOLDOWN_MS: u32 = 350;

/// Maximum lightning flash intensity under `reduced_motion` (`35.00%`).
pub const REDUCED_MOTION_LIGHTNING_PEAK_BPS: u16 = 3_500;

/// Minimum lightning cooldown under `reduced_motion` (`<= 1.67 Hz`).
pub const REDUCED_MOTION_LIGHTNING_MIN_COOLDOWN_MS: u32 = 600;

// ---------------------------------------------------------------------------
// 1. Token swarm batching cap solver
// ---------------------------------------------------------------------------

/// Computes `(draw_calls, overflow_tokens_compacted)` guaranteeing
/// `draw_calls <= HARD_MAX_TOKEN_DRAW_CALLS` for arbitrary swarm sizes.
#[must_use]
pub const fn compute_token_batch_draw_count(
    total_tokens: u64,
    batch_size: u32,
    requested_max_draws: u32,
) -> (u32, u64) {
    if total_tokens == 0 {
        return (0, 0);
    }
    let eff_batch = if batch_size == 0 {
        1_u64
    } else {
        batch_size as u64
    };
    let max_draws = if requested_max_draws == 0 {
        1_u32
    } else if requested_max_draws > HARD_MAX_TOKEN_DRAW_CALLS {
        HARD_MAX_TOKEN_DRAW_CALLS
    } else {
        requested_max_draws
    };
    let needed = total_tokens.div_ceil(eff_batch);
    if needed <= max_draws as u64 {
        (needed as u32, 0)
    } else {
        // Reserve the final draw call for one aggregate overflow bucket.
        let standard_draws = max_draws.saturating_sub(1);
        let standard_capacity = (standard_draws as u64).saturating_mul(eff_batch);
        let overflow = total_tokens.saturating_sub(standard_capacity);
        (max_draws, overflow)
    }
}

// ---------------------------------------------------------------------------
// 2. Bounded LIFO chaos stack
// ---------------------------------------------------------------------------

/// Deterministic LIFO stack enforcing [`HARD_MAX_LIFO_STACK_DEPTH`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedChaosStack {
    /// Stack object identifiers stored bottom-to-top.
    pub items: Vec<u64>,
    /// Maximum observed stack depth during the soak.
    pub peak_depth: usize,
    /// Number of pushes rejected because the hard cap was reached.
    pub truncated_pushes: u64,
}

impl Default for BoundedChaosStack {
    fn default() -> Self {
        Self::new()
    }
}

impl BoundedChaosStack {
    /// Initializes an empty bounded LIFO stack.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            items: Vec::new(),
            peak_depth: 0,
            truncated_pushes: 0,
        }
    }

    /// Pushes `item_id` if below `HARD_MAX_LIFO_STACK_DEPTH`; otherwise increments
    /// `truncated_pushes` and returns `false` without growing memory.
    pub fn push_bounded(&mut self, item_id: u64) -> bool {
        if self.items.len() >= HARD_MAX_LIFO_STACK_DEPTH {
            self.truncated_pushes = self.truncated_pushes.saturating_add(1);
            return false;
        }
        self.items.push(item_id);
        if self.items.len() > self.peak_depth {
            self.peak_depth = self.items.len();
        }
        true
    }

    /// Pops the top object in LIFO order.
    pub fn pop_top(&mut self) -> Option<u64> {
        self.items.pop()
    }
}

// ---------------------------------------------------------------------------
// 3. Smart auto-pass deadlock breaker
// ---------------------------------------------------------------------------

/// Advances the consecutive auto-pass counter by one priority slot.
///
/// Returns `(next_consecutive_passes, cycle_closed)`:
/// - If `has_legal_action == true`, the counter resets to `0` (`cycle_closed = false`).
/// - Otherwise increments up to `clamped_seats` (`1..=CHAOS_POD_SEATS`); upon
///   reaching all active seats passing in sequence, resets to `0` and sets
///   `cycle_closed = true` so the stack resolves or phase advances immediately.
#[must_use]
pub const fn step_auto_pass_cycle(
    consecutive_passes: u8,
    active_seats: u8,
    has_legal_action: bool,
) -> (u8, bool) {
    let seats = if active_seats == 0 {
        1
    } else if active_seats > CHAOS_POD_SEATS {
        CHAOS_POD_SEATS
    } else {
        active_seats
    };
    if has_legal_action {
        return (0, false);
    }
    let next = consecutive_passes.saturating_add(1);
    if next >= seats {
        (0, true)
    } else {
        (next, false)
    }
}

// ---------------------------------------------------------------------------
// 4. Weather lightning burst clamping
// ---------------------------------------------------------------------------

/// Photosafe clamped lightning flash parameters emitted during chaos storms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClampedLightningBurst {
    /// Clamped flash peak intensity in basis points (`0..=10_000`, `<= 3_500` when reduced motion).
    pub peak_bps: u16,
    /// Clamped cooldown floor in milliseconds (`>= 350`, `>= 600` when reduced motion).
    pub cooldown_ms: u32,
    /// Whether `reduced_motion` limits were applied.
    pub reduced_motion: bool,
}

/// Clamps raw lightning burst intensity and cooldown to photosafe limits.
#[must_use]
pub const fn clamp_chaos_lightning_burst(
    raw_peak_bps: u16,
    raw_cooldown_ms: u32,
    reduced_motion: bool,
) -> ClampedLightningBurst {
    let peak_cap = if reduced_motion {
        REDUCED_MOTION_LIGHTNING_PEAK_BPS
    } else {
        STANDARD_LIGHTNING_PEAK_BPS
    };
    let min_cooldown = if reduced_motion {
        REDUCED_MOTION_LIGHTNING_MIN_COOLDOWN_MS
    } else {
        STANDARD_LIGHTNING_MIN_COOLDOWN_MS
    };
    let peak_bps = if raw_peak_bps > peak_cap {
        peak_cap
    } else {
        raw_peak_bps
    };
    let cooldown_ms = if raw_cooldown_ms < min_cooldown {
        min_cooldown
    } else {
        raw_cooldown_ms
    };
    ClampedLightningBurst {
        peak_bps,
        cooldown_ms,
        reduced_motion,
    }
}

// ---------------------------------------------------------------------------
// 5. Extreme-scale chaos soak runner & deterministic digest
// ---------------------------------------------------------------------------

/// Configuration for [`run_extreme_scale_chaos_soak`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtremeScaleSoakConfig {
    /// Deterministic PRNG seed.
    pub seed: u64,
    /// Number of chaotic 4-seat pods to execute.
    pub pod_count: u32,
    /// Minimum token count injected per wave (`>= 10_000` for swarm stress).
    pub base_tokens_per_pod: u64,
    /// Whether `reduced_motion` photosafety clamping is active.
    pub reduced_motion: bool,
}

impl Default for ExtremeScaleSoakConfig {
    fn default() -> Self {
        Self {
            seed: 0x00C0_FFEE_2026_1258,
            pod_count: 16,
            base_tokens_per_pod: 12_000,
            reduced_motion: true,
        }
    }
}

/// Deterministic summary emitted by [`run_extreme_scale_chaos_soak`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtremeScaleSoakReport {
    /// Number of pods simulated.
    pub pods_simulated: u32,
    /// Peak logical token count observed across all pods.
    pub peak_logical_tokens: u64,
    /// Peak GPU instanced draw calls computed (strictly `<= HARD_MAX_TOKEN_DRAW_CALLS`).
    pub peak_token_draw_calls: u32,
    /// Total overflow tokens compacted into aggregate draw buckets.
    pub total_overflow_tokens: u64,
    /// Peak LIFO stack depth observed (strictly `<= HARD_MAX_LIFO_STACK_DEPTH`).
    pub peak_stack_depth: usize,
    /// Total pushes cleanly truncated at the LIFO cap.
    pub total_truncated_pushes: u64,
    /// Total auto-pass priority cycles cleanly closed without deadlock.
    pub auto_pass_cycles_closed: u64,
    /// Maximum lightning flash peak BPS observed across all storms.
    pub max_lightning_peak_bps: u16,
    /// Minimum lightning cooldown ms observed across all storms.
    pub min_lightning_cooldown_ms: u32,
    /// Deterministic 16-hex FNV-1a digest reusing `ef_mtg_politics::compute_ledger_digest_64`.
    pub soak_digest_hex: String,
}

/// Executes a deterministic extreme-scale 4-seat Commander chaos soak verifying
/// token batch caps, LIFO stack depth caps, auto-pass cycle termination, and
/// lightning photosafety bounds.
#[must_use]
pub fn run_extreme_scale_chaos_soak(cfg: ExtremeScaleSoakConfig) -> ExtremeScaleSoakReport {
    let mut rng = SplitMix64::new(cfg.seed);
    let mut peak_logical_tokens = 0_u64;
    let mut peak_token_draw_calls = 0_u32;
    let mut total_overflow_tokens = 0_u64;
    let mut peak_stack_depth = 0_usize;
    let mut total_truncated_pushes = 0_u64;
    let mut auto_pass_cycles_closed = 0_u64;
    let mut max_lightning_peak_bps = 0_u16;
    let mut min_lightning_cooldown_ms = u32::MAX;

    let pods = cfg.pod_count.max(1);
    for pod in 0..pods {
        // 1. Extreme token swarm wave (>= base_tokens_per_pod).
        let extra = rng.next_u64() % 120_000;
        let tokens = cfg.base_tokens_per_pod.saturating_add(extra);
        let (draws, overflow) = compute_token_batch_draw_count(
            tokens,
            DEFAULT_TOKEN_BATCH_SIZE,
            HARD_MAX_TOKEN_DRAW_CALLS,
        );
        peak_logical_tokens = peak_logical_tokens.max(tokens);
        peak_token_draw_calls = peak_token_draw_calls.max(draws);
        total_overflow_tokens = total_overflow_tokens.saturating_add(overflow);

        // 2. Hostile deep LIFO trigger loop beyond HARD_MAX_LIFO_STACK_DEPTH.
        let mut stack = BoundedChaosStack::new();
        let push_count =
            HARD_MAX_LIFO_STACK_DEPTH + usize::try_from(rng.next_u64() % 64).unwrap_or(0);
        for item in 0..push_count {
            let _ = stack.push_bounded((u64::from(pod) << 16) | (item as u64));
        }
        peak_stack_depth = peak_stack_depth.max(stack.peak_depth);
        total_truncated_pushes = total_truncated_pushes.saturating_add(stack.truncated_pushes);

        // 3. Auto-pass deadlock breaker over LIFO stack resolution.
        let mut consec = 0_u8;
        while stack.pop_top().is_some() {
            for _ in 0..usize::from(CHAOS_POD_SEATS) {
                let (next_c, closed) = step_auto_pass_cycle(consec, CHAOS_POD_SEATS, false);
                consec = next_c;
                if closed {
                    auto_pass_cycles_closed = auto_pass_cycles_closed.saturating_add(1);
                }
            }
        }

        // 4. Lightning burst storm clamping.
        let raw_peak = (rng.next_u64() % 15_000) as u16;
        let raw_cd = (rng.next_u64() % 1_000) as u32;
        let burst = clamp_chaos_lightning_burst(raw_peak, raw_cd, cfg.reduced_motion);
        max_lightning_peak_bps = max_lightning_peak_bps.max(burst.peak_bps);
        min_lightning_cooldown_ms = min_lightning_cooldown_ms.min(burst.cooldown_ms);
    }

    let summary_bytes = format!(
        "CHAOS-SOAK:{}:{pods}:{peak_logical_tokens}:{peak_token_draw_calls}:{total_overflow_tokens}:{peak_stack_depth}:{total_truncated_pushes}:{auto_pass_cycles_closed}:{max_lightning_peak_bps}:{min_lightning_cooldown_ms}",
        cfg.seed
    );
    let soak_digest_hex = format!(
        "{:016x}",
        compute_ledger_digest_64(summary_bytes.as_bytes())
    );

    ExtremeScaleSoakReport {
        pods_simulated: pods,
        peak_logical_tokens,
        peak_token_draw_calls,
        total_overflow_tokens,
        peak_stack_depth,
        total_truncated_pushes,
        auto_pass_cycles_closed,
        max_lightning_peak_bps,
        min_lightning_cooldown_ms,
        soak_digest_hex,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: token batch draw call count never exceeds `HARD_MAX_TOKEN_DRAW_CALLS`.
    #[kani::proof]
    fn proof_token_draw_count_strictly_bounded() {
        let total_tokens: u64 = kani::any();
        let batch_size: u32 = kani::any();
        let max_draws: u32 = kani::any();
        let (draws, _overflow) =
            compute_token_batch_draw_count(total_tokens, batch_size, max_draws);
        assert!(draws <= HARD_MAX_TOKEN_DRAW_CALLS);
    }

    /// Zero-escape proof: consecutive auto-pass counter stays strictly `< CHAOS_POD_SEATS`
    /// and closes cleanly when all active seats pass without legal actions.
    #[kani::proof]
    fn proof_consecutive_auto_pass_terminates_within_pod_seats() {
        let consec: u8 = kani::any();
        let active_seats: u8 = kani::any();
        let has_action: bool = kani::any();
        let (next, closed) = step_auto_pass_cycle(consec, active_seats, has_action);
        assert!(next < CHAOS_POD_SEATS);
        if has_action {
            assert_eq!(next, 0);
            assert!(!closed);
        } else if closed {
            assert_eq!(next, 0);
        }
    }
}
