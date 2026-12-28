# Voice Emote Cooldown & Commercial Fallback Bounds

`ef-voice-emote-director::emote_cooldown_and_commercial_voice_bounds` provides a fixed 4-seat, zero-heap, pure-integer voice emote rate limiter with mute overrides and fail-closed `DistributionProfile::Commercial` routing.

## Guarantees

- **Cooldown & Window Bounds**: `clamp_emote_cooldown_ms` bounds cooldowns to `1_000..=60_000` ms (`DEFAULT_EMOTE_COOLDOWN_MS = 4_000` ms). Each seat may emit at most `MAX_EMOTES_PER_WINDOW` (`3`) emotes per `EMOTE_WINDOW_MS` (`15_000` ms) rolling window.
- **Mute & Seat Overrides**: `global_muted`, per-seat `muted_seats_mask`, and `seat >= 4` checks fail closed before updating window counters.
- **Commercial Narrator Fallback**: Accepted lines delegate to `resolve_commercial_voice_route`, preserving `COMMERCIAL_NARRATOR_FALLBACK_UUID` (`00613a3b-6460-4b4c-81df-13b06418310e`) and blocking `non_commercial_only` emissions under `DistributionProfile::Commercial`.
- **Zero New Local Hash Helpers**: `EmoteRateLimiter::state_digest` reuses `crate::types::{FNV1A_OFFSET_BASIS, fnv1a_u64}`.

## Formal Proof Harnesses

- `kani_emote_cooldown_and_mute_never_bypassed`: proves clamped cooldown bounds and that accepted emissions never bypass global mute, sender mute, cooldown, or window caps.
- `kani_commercial_voice_preserves_canonical_fallback`: proves `DistributionProfile::Commercial` routes never emit `non_commercial_only` flags and always preserve `COMMERCIAL_NARRATOR_FALLBACK_UUID`.
