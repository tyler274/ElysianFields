# HSR Story Campaign Weather, 3D Room Acoustics, and Spoiler-Safe Stage Director

Extends `crates/ef-hsr-story-campaign-complete/` (`#![forbid(unsafe_code)]`,
`wasm32-unknown-unknown`-clean, zero `Cargo.toml`/`Cargo.lock` edits) with
`stage_atmosphere_director.rs`, binding all **7 main books, 16 novellas, and
51 stage-play acts** to G110 weather presets, G111 3D room acoustic profiles,
`343.0 m/s` thunder sync cues, Commercial narrator licensing fallback, and the
chapter-indexed Spoiler Firewall.

## 1. Stage Weather and 3D Acoustic Matrix

| Stage (`StoryWorldStage`) | Normal Weather | Boss Weather | Primary / Secondary Material | Volume (m3) | Outdoor (bps) | RT60 `[250, 1k, 4k]` (ms) |
| --- | --- | --- | --- | ---: | ---: | --- |
| `herta_space_station` | `clear` | `overcast` | `metal` / `glass` | 1,200 | 0 | `[1450, 1100, 780]` |
| `belobog_surface` | `blizzard` | `blizzard` | `stone` / `concrete` | 18,000 | 7,800 | `[320, 240, 160]` |
| `belobog_underworld` | `dense_fog` | `ash_storm` | `concrete` / `stone` | 4,800 | 0 | `[2400, 1900, 1250]` |
| `xianzhou_luofu` | `downpour` | `thunderstorm` | `wood` / `water_surface` | 6,500 | 4,500 | `[980, 740, 490]` |
| `penacony` | `overcast` | `thunderstorm` | `carpet` / `glass` | 9,200 | 500 | `[1950, 1350, 720]` |
| `amphoreus` | `clear` | `thunderstorm` | `stone` / `stone` | 24,000 | 2,200 | `[4800, 3900, 2450]` |

## 2. Thunder Sync and Photosensitivity Caps

- Speed of sound: `343.0 m/s` (`delay_ms = (min(distance_m, 50_000) * 1000) / 343`).
- `reduced_motion == true`:
  - `min_cooldown_ms >= 600` (`<= 1.67 Hz`, strictly below WCAG 2.3.1 `3 Hz`).
  - `flash_peak_bps <= 3_500` (`0.35`).
  - `STAGE_REDUCED_MOTION_MAX_DELTA_BPS = 2_500` (`0.25`).

## 3. Spoiler Firewall and Commercial Narrator Fallback

- **Spoiler Firewall**: strictly blocks the late v4.x restricted alias
  (plaintext, case-folded, separator-obfuscated, and FNV-1a hashed forms) in
  Books 1-4B (`book_ordinal <= 4`), replacing offending captions with
  `[redacted: future-arc alias gated]`.
- **Commercial licensing gate**: `resolve_stage_narrator_voice_id` routes any
  `non_commercial_only` wiki-cloned voice or empty voice ID under
  `DistributionProfile::Commercial` to the locked fallback UUID
  `00613a3b-6460-4b4c-81df-13b06418310e`.

## 4. Zero-Escape Kani Proof Harnesses (`STAGE_ATMOSPHERE_KANI_HARNESS_COUNT = 2`)

1. `proof_stage_thunder_delay_and_reduced_motion_bounded`: arbitrary `u16`
   distances/strength + `bool` reduced-motion flag; proves delay monotonicity,
   distance ceiling, flash peak cap (`<= 3_500` bps), and cooldown floor
   (`>= 600 ms`).
2. `proof_spoiler_firewall_blocks_books_1_to_4b`: arbitrary `book_ordinal: u8`;
   proves Books 1-4B block the restricted v4.x alias and all 6 canonical stage
   acoustic profiles stay within valid physical bounds.
