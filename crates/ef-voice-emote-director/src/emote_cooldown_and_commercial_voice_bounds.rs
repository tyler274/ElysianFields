//! Per-seat voice emote/voiceline rate-limit, cooldown bounds, mute overrides,
//! and fail-closed `DistributionProfile::Commercial` narrator fallback guard.
//!
//! Zero-Bevy (`default = []`), `#![forbid(unsafe_code)]`, pure integer, zero
//! floats, zero `HashMap`/`HashSet`/`std::time`/`rand`, `wasm32`-clean, and
//! pure ASCII. Reuses `crate::weather_and_commercial_cues::resolve_commercial_voice_route`,
//! `crate::local_llm_persona::COMMERCIAL_NARRATOR_FALLBACK_UUID`, and
//! `crate::types::{FNV1A_OFFSET_BASIS, fnv1a_u64}`.

use ef_stage3d_core::DistributionProfile;
use serde::{Deserialize, Serialize};

use crate::local_llm_persona::{COMMERCIAL_NARRATOR_FALLBACK_UUID, PersonaId};
use crate::weather_and_commercial_cues::{CommercialVoiceRoute, resolve_commercial_voice_route};
use ef_core::digest::Fnv1a64Hasher;

/// Maximum seats tracked in the fixed per-seat emote rate limiter.
pub const MAX_VOICE_SEATS: usize = 4;

/// Minimum allowed per-seat emote cooldown in milliseconds.
pub const MIN_EMOTE_COOLDOWN_MS: u64 = 1_000;

/// Maximum allowed per-seat emote cooldown in milliseconds.
pub const MAX_EMOTE_COOLDOWN_MS: u64 = 60_000;

/// Default per-seat emote cooldown in milliseconds.
pub const DEFAULT_EMOTE_COOLDOWN_MS: u64 = 4_000;

/// Sliding rate-limit window duration in milliseconds.
pub const EMOTE_WINDOW_MS: u64 = 15_000;

/// Maximum emotes a single seat may emit inside one [`EMOTE_WINDOW_MS`] window.
pub const MAX_EMOTES_PER_WINDOW: u8 = 3;

/// Reasons a voice emote/voiceline request was suppressed fail-closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmoteSuppressionReason {
    SeatOutOfBounds,
    SenderMuted,
    GlobalMuteActive,
    OnCooldown,
    RateWindowExceeded,
}

/// Result returned by [`EmoteRateLimiter::try_emit_emote`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmoteRateDecision {
    Allowed {
        seat: u8,
        next_allowed_ms: u64,
        window_count: u8,
        route: CommercialVoiceRoute,
    },
    Suppressed {
        seat: u8,
        reason: EmoteSuppressionReason,
    },
}

/// Clamps any raw cooldown duration strictly into `1_000..=60_000` ms.
#[must_use]
pub const fn clamp_emote_cooldown_ms(raw_ms: u64) -> u64 {
    if raw_ms < MIN_EMOTE_COOLDOWN_MS {
        MIN_EMOTE_COOLDOWN_MS
    } else if raw_ms > MAX_EMOTE_COOLDOWN_MS {
        MAX_EMOTE_COOLDOWN_MS
    } else {
        raw_ms
    }
}

/// Pure mute, cooldown, and window-cap gate shared with Kani proofs.
///
/// # Errors
///
/// Returns [`EmoteSuppressionReason`] whenever a mute, cooldown, or window cap blocks emission.
pub const fn can_emit_emote_pure(
    global_muted: bool,
    sender_muted: bool,
    has_previous_emit: bool,
    elapsed_ms: u64,
    cooldown_ms: u64,
    window_emits: u8,
) -> Result<(), EmoteSuppressionReason> {
    if global_muted {
        return Err(EmoteSuppressionReason::GlobalMuteActive);
    }
    if sender_muted {
        return Err(EmoteSuppressionReason::SenderMuted);
    }
    let eff_cooldown = clamp_emote_cooldown_ms(cooldown_ms);
    if has_previous_emit && elapsed_ms < eff_cooldown {
        return Err(EmoteSuppressionReason::OnCooldown);
    }
    if window_emits >= MAX_EMOTES_PER_WINDOW {
        return Err(EmoteSuppressionReason::RateWindowExceeded);
    }
    Ok(())
}

/// Per-seat fixed-size emote timing state (zero heap allocation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SeatEmoteSlotState {
    pub has_emitted: bool,
    pub last_emit_ms: u64,
    pub window_start_ms: u64,
    pub window_emits: u8,
}

/// Fixed 4-seat voice emote cooldown limiter with mute overrides and Commercial routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmoteRateLimiter {
    pub global_muted: bool,
    pub muted_seats_mask: u8,
    pub cooldown_ms: u64,
    pub seats: [SeatEmoteSlotState; MAX_VOICE_SEATS],
}

impl Default for EmoteRateLimiter {
    fn default() -> Self {
        Self::new(DEFAULT_EMOTE_COOLDOWN_MS)
    }
}

impl EmoteRateLimiter {
    /// Creates a new limiter with cooldown clamped to `1_000..=60_000` ms.
    #[must_use]
    pub const fn new(raw_cooldown_ms: u64) -> Self {
        Self {
            global_muted: false,
            muted_seats_mask: 0,
            cooldown_ms: clamp_emote_cooldown_ms(raw_cooldown_ms),
            seats: [SeatEmoteSlotState {
                has_emitted: false,
                last_emit_ms: 0,
                window_start_ms: 0,
                window_emits: 0,
            }; MAX_VOICE_SEATS],
        }
    }

    /// Sets or clears mute override for a specific seat (`0..4`).
    pub fn set_seat_muted(&mut self, seat: u8, muted: bool) {
        if usize::from(seat) >= MAX_VOICE_SEATS {
            return;
        }
        let bit = 1_u8 << seat;
        if muted {
            self.muted_seats_mask |= bit;
        } else {
            self.muted_seats_mask &= !bit;
        }
    }

    /// Returns `true` when `seat` is muted directly or by global mute.
    #[must_use]
    pub const fn is_seat_muted(&self, seat: u8) -> bool {
        if self.global_muted {
            return true;
        }
        if (seat as usize) >= MAX_VOICE_SEATS {
            return true;
        }
        (self.muted_seats_mask & (1_u8 << seat)) != 0
    }

    /// Evaluates mute overrides, cooldown, and sliding rate window for `seat`,
    /// routing accepted lines through [`resolve_commercial_voice_route`].
    pub fn try_emit_emote(
        &mut self,
        seat: u8,
        now_ms: u64,
        persona: PersonaId,
        is_non_commercial_clone: bool,
        profile: DistributionProfile,
    ) -> EmoteRateDecision {
        let idx = usize::from(seat);
        if idx >= MAX_VOICE_SEATS {
            return EmoteRateDecision::Suppressed {
                seat,
                reason: EmoteSuppressionReason::SeatOutOfBounds,
            };
        }
        let slot = &mut self.seats[idx];
        // Roll sliding rate window forward when EMOTE_WINDOW_MS has elapsed.
        if slot.has_emitted && now_ms.saturating_sub(slot.window_start_ms) >= EMOTE_WINDOW_MS {
            slot.window_start_ms = now_ms;
            slot.window_emits = 0;
        }

        let elapsed_ms = if slot.has_emitted {
            now_ms.saturating_sub(slot.last_emit_ms)
        } else {
            self.cooldown_ms
        };
        let sender_muted = (self.muted_seats_mask & (1_u8 << seat)) != 0;

        if let Err(reason) = can_emit_emote_pure(
            self.global_muted,
            sender_muted,
            slot.has_emitted,
            elapsed_ms,
            self.cooldown_ms,
            slot.window_emits,
        ) {
            return EmoteRateDecision::Suppressed { seat, reason };
        }

        if !slot.has_emitted {
            slot.window_start_ms = now_ms;
        }
        slot.has_emitted = true;
        slot.last_emit_ms = now_ms;
        slot.window_emits = slot.window_emits.saturating_add(1);

        let route = resolve_commercial_voice_route(persona, is_non_commercial_clone, profile);
        EmoteRateDecision::Allowed {
            seat,
            next_allowed_ms: now_ms.saturating_add(self.cooldown_ms),
            window_count: slot.window_emits,
            route,
        }
    }

    /// Computes a deterministic digest of the limiter state reusing `crate::types::fnv1a_u64`.
    #[must_use]
    pub fn state_digest(&self) -> u64 {
        let mut h = Fnv1a64Hasher::new();
        h.write_u64(u64::from(self.global_muted));
        h.write_u64(u64::from(self.muted_seats_mask));
        h.write_u64(self.cooldown_ms);
        for slot in &self.seats {
            h.write_u64(u64::from(slot.has_emitted));
            h.write_u64(slot.last_emit_ms);
            h.write_u64(slot.window_start_ms);
            h.write_u64(u64::from(slot.window_emits));
        }
        h.finish()
    }
}

/// Returns `true` strictly when a `Commercial` route carries the canonical
/// narrator fallback UUID (`00613a3b-6460-4b4c-81df-13b06418310e`) and never
/// leaks a `non_commercial_only` voice flag.
#[must_use]
pub fn is_commercial_route_verified(route: CommercialVoiceRoute) -> bool {
    !route.non_commercial_only_emitted && route.voice_uuid == COMMERCIAL_NARRATOR_FALLBACK_UUID
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_emote_cooldown_and_mute_never_bypassed() {
        let global_muted: bool = kani::any();
        let sender_muted: bool = kani::any();
        let has_prev: bool = kani::any();
        let elapsed_ms: u64 = kani::any();
        let raw_cooldown: u64 = kani::any();
        let window_emits: u8 = kani::any();

        let eff_cd = clamp_emote_cooldown_ms(raw_cooldown);
        assert!(eff_cd >= MIN_EMOTE_COOLDOWN_MS && eff_cd <= MAX_EMOTE_COOLDOWN_MS);

        let res = can_emit_emote_pure(
            global_muted,
            sender_muted,
            has_prev,
            elapsed_ms,
            raw_cooldown,
            window_emits,
        );
        if res.is_ok() {
            assert!(!global_muted);
            assert!(!sender_muted);
            assert!(!has_prev || elapsed_ms >= eff_cd);
            assert!(window_emits < MAX_EMOTES_PER_WINDOW);
        }
    }

    #[kani::proof]
    fn kani_commercial_voice_preserves_canonical_fallback() {
        let is_clone: bool = kani::any();
        let route = resolve_commercial_voice_route(
            PersonaId::AhaFrameNarrator,
            is_clone,
            DistributionProfile::Commercial,
        );
        assert!(!route.non_commercial_only_emitted);
        assert_eq!(route.voice_uuid, COMMERCIAL_NARRATOR_FALLBACK_UUID);
    }
}
