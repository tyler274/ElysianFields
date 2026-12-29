//! Bounded pod player count, turn cap clamping, deterministic seed derivation,
//! and token-spawn storm budget enforcement for headless Commander chaos runs.
//!
//! Pure integer, zero floats, zero unordered maps, zero wall-clock calls, zero
//! randomness, `wasm32`-clean, and strictly ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::sim::{SplitMix64, derive_pod_seed, fnv1a_64};

/// Minimum players allowed in a Commander chaos pod.
pub const MIN_CHAOS_POD_PLAYERS: u8 = 2;
/// Maximum players allowed in a Commander chaos pod.
pub const MAX_CHAOS_POD_PLAYERS: u8 = 6;
/// Minimum allowed pod turn cap.
pub const MIN_CHAOS_TURN_CAP: u32 = 1;
/// Maximum allowed pod turn cap.
pub const MAX_CHAOS_TURN_CAP: u32 = 200;
/// Default token-spawn storm ceiling per pod.
pub const DEFAULT_TOKEN_STORM_CAP: u32 = 10_000;
/// Hard ceiling on configurable token-spawn storm budgets.
pub const MAX_TOKEN_STORM_CAP: u32 = 1_000_000;
/// Count of unconditional Kani proof harnesses in this module.
pub const CHAOS_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

const TURN_SEED_DOMAIN_SALT: u64 = 0x517C_C1B7_2722_0A95;

/// Fail-closed termination state for a bounded Commander chaos pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChaosTerminationReason {
    /// Pod is still running within all configured bounds.
    Active,
    /// Pod reached its configured turn ceiling.
    TurnCapReached,
    /// Pod saturated or exceeded its token-spawn storm ceiling.
    TokenStormCapExceeded,
    /// Exactly one surviving seat remains.
    SingleSurvivor,
    /// Zero surviving seats remain after simultaneous elimination.
    AllEliminated,
}

impl ChaosTerminationReason {
    /// Returns `true` when the pod is no longer accepting actions.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        !matches!(self, Self::Active)
    }
}

/// Errors emitted by bounded chaos pod configuration and transitions.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ChaosBoundsError {
    /// Player count fell outside `MIN_CHAOS_POD_PLAYERS..=MAX_CHAOS_POD_PLAYERS`.
    #[error(
        "invalid chaos pod player count {players}; expected {MIN_CHAOS_POD_PLAYERS}..={MAX_CHAOS_POD_PLAYERS}"
    )]
    InvalidPodPlayerCount {
        /// Requested player count.
        players: u8,
    },
    /// Turn cap fell outside `MIN_CHAOS_TURN_CAP..=MAX_CHAOS_TURN_CAP`.
    #[error(
        "invalid chaos turn cap {turn_cap}; expected {MIN_CHAOS_TURN_CAP}..={MAX_CHAOS_TURN_CAP}"
    )]
    InvalidTurnCap {
        /// Requested turn cap.
        turn_cap: u32,
    },
    /// Token storm ceiling fell outside `1..=MAX_TOKEN_STORM_CAP`.
    #[error("invalid token storm cap {cap}; expected 1..={MAX_TOKEN_STORM_CAP}")]
    InvalidTokenStormCap {
        /// Requested token storm cap.
        cap: u32,
    },
    /// Token spawn request must be positive.
    #[error("token spawn request must be greater than zero")]
    ZeroTokenSpawnRequest,
    /// Token storm pool has zero remaining headroom.
    #[error("token storm budget exhausted: active {active} >= cap {cap}")]
    TokenStormBudgetExhausted {
        /// Current active token count.
        active: u32,
        /// Configured ceiling.
        cap: u32,
    },
    /// Pod already terminated and rejects further transitions fail-closed.
    #[error("chaos pod already terminated: {reason:?}")]
    PodAlreadyTerminated {
        /// Existing terminal reason.
        reason: ChaosTerminationReason,
    },
}

/// Clamps raw pod player count into `MIN_CHAOS_POD_PLAYERS..=MAX_CHAOS_POD_PLAYERS`.
#[must_use]
pub const fn clamp_pod_player_count_pure(raw: u8) -> u8 {
    if raw < MIN_CHAOS_POD_PLAYERS {
        MIN_CHAOS_POD_PLAYERS
    } else if raw > MAX_CHAOS_POD_PLAYERS {
        MAX_CHAOS_POD_PLAYERS
    } else {
        raw
    }
}

/// Clamps raw turn cap into `MIN_CHAOS_TURN_CAP..=MAX_CHAOS_TURN_CAP`.
#[must_use]
pub const fn clamp_chaos_turn_cap_pure(raw: u32) -> u32 {
    if raw < MIN_CHAOS_TURN_CAP {
        MIN_CHAOS_TURN_CAP
    } else if raw > MAX_CHAOS_TURN_CAP {
        MAX_CHAOS_TURN_CAP
    } else {
        raw
    }
}

/// Clamps raw token storm cap into `1..=MAX_TOKEN_STORM_CAP`.
#[must_use]
pub const fn clamp_token_storm_cap_pure(raw: u32) -> u32 {
    if raw == 0 {
        1
    } else if raw > MAX_TOKEN_STORM_CAP {
        MAX_TOKEN_STORM_CAP
    } else {
        raw
    }
}

/// Pure, overflow-free deterministic seed mixer using wrapping xorshift steps.
#[must_use]
pub const fn mix_turn_seed_pure(root_seed: u64, turn_index: u32, salt: u64) -> u64 {
    let mut x = root_seed
        ^ ((turn_index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        ^ salt.rotate_left(17);
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    x.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

/// Derives a reproducible per-turn seed by reusing `crate::sim::derive_pod_seed`.
#[must_use]
pub fn derive_chaos_turn_seed(root_seed: u64, pod_index: usize, turn_index: u32) -> u64 {
    let pod_seed = derive_pod_seed(root_seed, pod_index);
    mix_turn_seed_pure(pod_seed, turn_index, TURN_SEED_DOMAIN_SALT)
}

/// Constructs a deterministic `SplitMix64` PRNG seeded for a specific pod turn.
#[must_use]
pub fn derive_deterministic_rng(root_seed: u64, pod_index: usize, turn_index: u32) -> SplitMix64 {
    SplitMix64::new(derive_chaos_turn_seed(root_seed, pod_index, turn_index))
}

/// Advances a pod turn monotonically without exceeding `clamp_chaos_turn_cap_pure(turn_cap)`.
///
/// Returns `(next_turn, reached_cap)`.
#[must_use]
pub const fn advance_pod_turn_pure(current_turn: u32, turn_cap: u32) -> (u32, bool) {
    let safe_cap = clamp_chaos_turn_cap_pure(turn_cap);
    if current_turn >= safe_cap {
        (safe_cap, true)
    } else {
        let next = current_turn + 1;
        (next, next == safe_cap)
    }
}

/// Pure, saturating token-storm allocation helper preserving `new_active <= cap`
/// and exact conservation `granted + dropped == requested`.
///
/// Returns `(new_active, granted, dropped, capped)`.
#[must_use]
pub const fn allocate_storm_tokens_pure(
    active: u32,
    cap: u32,
    requested: u32,
) -> (u32, u32, u32, bool) {
    let effective_active = if active < cap { active } else { cap };
    let headroom = cap - effective_active;
    let granted = if requested < headroom {
        requested
    } else {
        headroom
    };
    let dropped = requested - granted;
    let new_active = effective_active + granted;
    (new_active, granted, dropped, dropped > 0)
}

/// Bounded Commander chaos pod state enforcing player, turn, seed, and token limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedChaosPod {
    players: u8,
    alive_players: u8,
    turn: u32,
    turn_cap: u32,
    token_cap: u32,
    active_tokens: u32,
    total_tokens_granted: u64,
    total_tokens_dropped: u64,
    total_tokens_destroyed: u64,
    pod_seed: u64,
    termination: ChaosTerminationReason,
}

impl BoundedChaosPod {
    /// Creates a new validated chaos pod bound state.
    ///
    /// # Errors
    /// Returns [`ChaosBoundsError`] if player count, turn cap, or token cap is invalid.
    pub fn new(
        root_seed: u64,
        pod_index: usize,
        players: u8,
        turn_cap: u32,
        token_cap: u32,
    ) -> Result<Self, ChaosBoundsError> {
        if !(MIN_CHAOS_POD_PLAYERS..=MAX_CHAOS_POD_PLAYERS).contains(&players) {
            return Err(ChaosBoundsError::InvalidPodPlayerCount { players });
        }
        if !(MIN_CHAOS_TURN_CAP..=MAX_CHAOS_TURN_CAP).contains(&turn_cap) {
            return Err(ChaosBoundsError::InvalidTurnCap { turn_cap });
        }
        if !(1..=MAX_TOKEN_STORM_CAP).contains(&token_cap) {
            return Err(ChaosBoundsError::InvalidTokenStormCap { cap: token_cap });
        }
        Ok(Self {
            players,
            alive_players: players,
            turn: 0,
            turn_cap,
            token_cap,
            active_tokens: 0,
            total_tokens_granted: 0,
            total_tokens_dropped: 0,
            total_tokens_destroyed: 0,
            pod_seed: derive_pod_seed(root_seed, pod_index),
            termination: ChaosTerminationReason::Active,
        })
    }

    /// Configured player count in `2..=6`.
    #[must_use]
    pub const fn players(&self) -> u8 {
        self.players
    }

    /// Surviving player count.
    #[must_use]
    pub const fn alive_players(&self) -> u8 {
        self.alive_players
    }

    /// Current turn counter (`0..=turn_cap`).
    #[must_use]
    pub const fn turn(&self) -> u32 {
        self.turn
    }

    /// Configured turn ceiling.
    #[must_use]
    pub const fn turn_cap(&self) -> u32 {
        self.turn_cap
    }

    /// Configured token storm ceiling.
    #[must_use]
    pub const fn token_cap(&self) -> u32 {
        self.token_cap
    }

    /// Current active token count.
    #[must_use]
    pub const fn active_tokens(&self) -> u32 {
        self.active_tokens
    }

    /// Cumulative granted tokens.
    #[must_use]
    pub const fn total_tokens_granted(&self) -> u64 {
        self.total_tokens_granted
    }

    /// Cumulative dropped tokens.
    #[must_use]
    pub const fn total_tokens_dropped(&self) -> u64 {
        self.total_tokens_dropped
    }

    /// Cumulative destroyed tokens.
    #[must_use]
    pub const fn total_tokens_destroyed(&self) -> u64 {
        self.total_tokens_destroyed
    }

    /// Derived deterministic pod seed.
    #[must_use]
    pub const fn pod_seed(&self) -> u64 {
        self.pod_seed
    }

    /// Deterministic seed derived for the pod's current turn.
    #[must_use]
    pub const fn current_turn_seed(&self) -> u64 {
        mix_turn_seed_pure(self.pod_seed, self.turn, TURN_SEED_DOMAIN_SALT)
    }

    /// Current termination state.
    #[must_use]
    pub const fn termination(&self) -> ChaosTerminationReason {
        self.termination
    }

    /// Checks `active_tokens <= token_cap` and `active_tokens + destroyed == granted`.
    #[must_use]
    pub const fn is_token_conserved(&self) -> bool {
        self.active_tokens <= self.token_cap
            && (self.active_tokens as u64).saturating_add(self.total_tokens_destroyed)
                == self.total_tokens_granted
    }

    /// Spawns tokens subject to the storm budget cap.
    ///
    /// Returns `(granted, dropped)`. If the request saturates the cap, the pod
    /// transitions to [`ChaosTerminationReason::TokenStormCapExceeded`].
    ///
    /// # Errors
    /// Rejects already-terminated pods, zero requests, and zero remaining headroom.
    pub fn spawn_tokens(&mut self, requested: u32) -> Result<(u32, u32), ChaosBoundsError> {
        self.ensure_active()?;
        if requested == 0 {
            return Err(ChaosBoundsError::ZeroTokenSpawnRequest);
        }
        if self.active_tokens >= self.token_cap {
            self.termination = ChaosTerminationReason::TokenStormCapExceeded;
            return Err(ChaosBoundsError::TokenStormBudgetExhausted {
                active: self.active_tokens,
                cap: self.token_cap,
            });
        }
        let (new_active, granted, dropped, capped) =
            allocate_storm_tokens_pure(self.active_tokens, self.token_cap, requested);
        self.active_tokens = new_active;
        self.total_tokens_granted = self.total_tokens_granted.saturating_add(u64::from(granted));
        self.total_tokens_dropped = self.total_tokens_dropped.saturating_add(u64::from(dropped));
        if capped {
            self.termination = ChaosTerminationReason::TokenStormCapExceeded;
        }
        Ok((granted, dropped))
    }

    /// Destroys up to `count` active tokens, preserving conservation.
    pub fn destroy_tokens(&mut self, count: u32) -> u32 {
        let removed = if count < self.active_tokens {
            count
        } else {
            self.active_tokens
        };
        self.active_tokens -= removed;
        self.total_tokens_destroyed = self
            .total_tokens_destroyed
            .saturating_add(u64::from(removed));
        removed
    }

    /// Eliminates one surviving player and updates terminal state when `<= 1` remain.
    ///
    /// # Errors
    /// Rejects already-terminated pods.
    pub fn eliminate_player(&mut self) -> Result<ChaosTerminationReason, ChaosBoundsError> {
        self.ensure_active()?;
        self.alive_players = self.alive_players.saturating_sub(1);
        if self.alive_players == 0 {
            self.termination = ChaosTerminationReason::AllEliminated;
        } else if self.alive_players == 1 {
            self.termination = ChaosTerminationReason::SingleSurvivor;
        }
        Ok(self.termination)
    }

    /// Advances the pod turn counter and terminates at `turn_cap`.
    ///
    /// # Errors
    /// Rejects already-terminated pods.
    pub fn advance_turn(&mut self) -> Result<ChaosTerminationReason, ChaosBoundsError> {
        self.ensure_active()?;
        let (next_turn, reached_cap) = advance_pod_turn_pure(self.turn, self.turn_cap);
        self.turn = next_turn;
        if reached_cap {
            self.termination = ChaosTerminationReason::TurnCapReached;
        }
        Ok(self.termination)
    }

    /// Computes a deterministic 64-bit state digest reusing `crate::sim::fnv1a_64`.
    #[must_use]
    pub fn digest_u64(&self) -> u64 {
        let mut buf = Vec::with_capacity(56);
        buf.push(self.players);
        buf.push(self.alive_players);
        buf.extend_from_slice(&self.turn.to_le_bytes());
        buf.extend_from_slice(&self.turn_cap.to_le_bytes());
        buf.extend_from_slice(&self.token_cap.to_le_bytes());
        buf.extend_from_slice(&self.active_tokens.to_le_bytes());
        buf.extend_from_slice(&self.total_tokens_granted.to_le_bytes());
        buf.extend_from_slice(&self.total_tokens_dropped.to_le_bytes());
        buf.extend_from_slice(&self.total_tokens_destroyed.to_le_bytes());
        buf.extend_from_slice(&self.pod_seed.to_le_bytes());
        buf.push(self.termination as u8);
        fnv1a_64(&buf)
    }

    const fn ensure_active(&self) -> Result<(), ChaosBoundsError> {
        if self.termination.is_terminal() {
            return Err(ChaosBoundsError::PodAlreadyTerminated {
                reason: self.termination,
            });
        }
        Ok(())
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_pod_player_turn_cap_and_seed_bounds() {
        let raw_players: u8 = kani::any();
        let clamped_players = clamp_pod_player_count_pure(raw_players);
        assert!((MIN_CHAOS_POD_PLAYERS..=MAX_CHAOS_POD_PLAYERS).contains(&clamped_players));

        let raw_turn_cap: u32 = kani::any();
        let safe_cap = clamp_chaos_turn_cap_pure(raw_turn_cap);
        assert!((MIN_CHAOS_TURN_CAP..=MAX_CHAOS_TURN_CAP).contains(&safe_cap));

        let current_turn: u32 = kani::any();
        let (next_turn, reached) = advance_pod_turn_pure(current_turn, raw_turn_cap);
        assert!(next_turn <= safe_cap);
        assert!(reached == (next_turn == safe_cap));
        if current_turn <= safe_cap {
            assert!(next_turn >= current_turn);
        }

        let root_seed: u64 = kani::any();
        let turn_idx: u32 = kani::any();
        let salt: u64 = kani::any();
        assert!(
            mix_turn_seed_pure(root_seed, turn_idx, salt)
                == mix_turn_seed_pure(root_seed, turn_idx, salt)
        );
    }

    #[kani::proof]
    fn kani_token_storm_budget_and_cap_invariants() {
        let active: u32 = kani::any();
        let raw_cap: u32 = kani::any();
        let requested: u32 = kani::any();

        let cap = clamp_token_storm_cap_pure(raw_cap);
        assert!((1..=MAX_TOKEN_STORM_CAP).contains(&cap));

        let (new_active, granted, dropped, capped) =
            allocate_storm_tokens_pure(active, cap, requested);
        assert!(new_active <= cap);
        assert!(granted <= requested);
        assert!(granted.checked_add(dropped) == Some(requested));
        assert!(capped == (dropped > 0));
    }
}
