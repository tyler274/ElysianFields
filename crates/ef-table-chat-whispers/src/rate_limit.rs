#![forbid(unsafe_code)]
//! Exact pure-integer token-bucket rate limiter (zero floats, zero rounding loss).
//!
//! Internally represents tokens scaled by `window_ticks`:
//! - One full message costs `window_ticks` scaled units.
//! - Maximum bucket capacity is `capacity_tokens * window_ticks`.
//! - Every elapsed tick adds `refill_tokens` scaled units.
//!
//! Because addition and multiplication happen in `u128` before clamping to
//! `capacity_tokens * window_ticks`, fractional rates like "3 messages per 10 ticks"
//! are exact without floating point or dropped remainders.

use crate::error::TableChatError;
use crate::types::{COMMANDER_SEAT_COUNT, SeatId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Default burst capacity (messages).
pub const DEFAULT_RATE_CAPACITY: u64 = 5;
/// Default tokens refilled per window.
pub const DEFAULT_RATE_REFILL: u64 = 2;
/// Default refill window length in integer ticks.
pub const DEFAULT_RATE_WINDOW_TICKS: u64 = 10;

/// Integer token-bucket configuration shared across all seats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RateLimitConfig {
    /// Maximum burst size in whole messages.
    pub capacity_tokens: u64,
    /// Number of messages refilled per `window_ticks`.
    pub refill_tokens: u64,
    /// Refill window duration in integer ticks.
    pub window_ticks: u64,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            capacity_tokens: DEFAULT_RATE_CAPACITY,
            refill_tokens: DEFAULT_RATE_REFILL,
            window_ticks: DEFAULT_RATE_WINDOW_TICKS,
        }
    }
}

impl RateLimitConfig {
    /// Validates that all rate-limit parameters are strictly positive.
    pub fn validate(&self) -> Result<(), TableChatError> {
        if self.capacity_tokens == 0 {
            return Err(TableChatError::InvalidRateLimitConfig {
                reason: "capacity_tokens must be >= 1".to_owned(),
            });
        }
        if self.refill_tokens == 0 {
            return Err(TableChatError::InvalidRateLimitConfig {
                reason: "refill_tokens must be >= 1".to_owned(),
            });
        }
        if self.window_ticks == 0 {
            return Err(TableChatError::InvalidRateLimitConfig {
                reason: "window_ticks must be >= 1".to_owned(),
            });
        }
        if self
            .capacity_tokens
            .checked_mul(self.window_ticks)
            .is_none()
        {
            return Err(TableChatError::InvalidRateLimitConfig {
                reason: "capacity_tokens * window_ticks overflows u64".to_owned(),
            });
        }
        Ok(())
    }

    /// Scaled maximum capacity (`capacity_tokens * window_ticks`).
    #[must_use]
    pub const fn max_scaled(&self) -> u64 {
        self.capacity_tokens.saturating_mul(self.window_ticks)
    }

    /// Scaled cost for sending one message (`window_ticks`).
    #[must_use]
    pub const fn cost_scaled(&self) -> u64 {
        self.window_ticks
    }
}

/// Per-seat integer token bucket state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenBucket {
    /// Current balance in scaled units (`window_ticks` units = 1 message).
    pub tokens_scaled: u64,
    /// Last tick at which refill was applied.
    pub last_tick: u64,
}

impl TokenBucket {
    /// Starts full at tick `0`.
    #[must_use]
    pub const fn new_full(config: &RateLimitConfig) -> Self {
        Self {
            tokens_scaled: config.max_scaled(),
            last_tick: 0,
        }
    }

    /// Refills up to `config.max_scaled()` based on elapsed integer ticks.
    pub fn refill(&mut self, config: &RateLimitConfig, now_tick: u64) {
        if now_tick <= self.last_tick {
            return;
        }
        let elapsed = u128::from(now_tick - self.last_tick);
        let added = elapsed.saturating_mul(u128::from(config.refill_tokens));
        let max_scaled = u128::from(config.max_scaled());
        let updated = u128::from(self.tokens_scaled)
            .saturating_add(added)
            .min(max_scaled);
        self.tokens_scaled = u64::try_from(updated).unwrap_or(config.max_scaled());
        self.last_tick = now_tick;
    }

    /// Computes whole messages currently available.
    #[must_use]
    pub const fn available_whole_tokens(&self, config: &RateLimitConfig) -> u64 {
        if config.window_ticks == 0 {
            return 0;
        }
        self.tokens_scaled / config.window_ticks
    }

    /// Computes exact ticks required before one message can be sent.
    #[must_use]
    pub const fn retry_after_ticks(&self, config: &RateLimitConfig) -> u64 {
        let cost = config.cost_scaled();
        if self.tokens_scaled >= cost {
            return 0;
        }
        if config.refill_tokens == 0 {
            return u64::MAX;
        }
        let deficit = cost - self.tokens_scaled;
        deficit.div_ceil(config.refill_tokens)
    }

    /// Attempts to consume one message token at `now_tick`.
    pub fn try_consume(
        &mut self,
        seat: SeatId,
        config: &RateLimitConfig,
        now_tick: u64,
    ) -> Result<(), TableChatError> {
        if now_tick < self.last_tick {
            return Err(TableChatError::NonMonotonicTick {
                current: now_tick,
                previous: self.last_tick,
            });
        }
        self.refill(config, now_tick);
        let cost = config.cost_scaled();
        if self.tokens_scaled < cost {
            return Err(TableChatError::RateLimitExceeded {
                seat,
                retry_after_ticks: self.retry_after_ticks(config),
            });
        }
        self.tokens_scaled -= cost;
        Ok(())
    }
}

/// Deterministic per-seat token-bucket limiter for a 4-player pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatRateLimiter {
    config: RateLimitConfig,
    buckets: BTreeMap<SeatId, TokenBucket>,
}

impl SeatRateLimiter {
    /// Creates a new limiter with full buckets for all 4 seats.
    pub fn new(config: RateLimitConfig) -> Result<Self, TableChatError> {
        config.validate()?;
        let mut buckets = BTreeMap::new();
        for idx in 0..COMMANDER_SEAT_COUNT {
            let seat = SeatId::new(idx)?;
            let _prev = buckets.insert(seat, TokenBucket::new_full(&config));
        }
        Ok(Self { config, buckets })
    }

    /// Returns the active limiter configuration.
    #[must_use]
    pub const fn config(&self) -> &RateLimitConfig {
        &self.config
    }

    /// Checks and consumes one message token for `seat` at `now_tick`.
    pub fn check_and_consume(&mut self, seat: SeatId, now_tick: u64) -> Result<(), TableChatError> {
        let bucket = self
            .buckets
            .entry(seat)
            .or_insert_with(|| TokenBucket::new_full(&self.config));
        bucket.try_consume(seat, &self.config, now_tick)
    }

    /// Returns whole tokens currently available for `seat` as of `now_tick` without mutating state.
    #[must_use]
    pub fn peek_available(&self, seat: SeatId, now_tick: u64) -> u64 {
        let Some(bucket) = self.buckets.get(&seat) else {
            return self.config.capacity_tokens;
        };
        let mut snapshot = bucket.clone();
        snapshot.refill(&self.config, now_tick);
        snapshot.available_whole_tokens(&self.config)
    }

    /// Returns immutable access to the seat bucket map (for canonical hashing).
    #[must_use]
    pub const fn buckets(&self) -> &BTreeMap<SeatId, TokenBucket> {
        &self.buckets
    }
}
