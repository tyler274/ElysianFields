# G140.193 Stage3D Theater Player QA

## Scope

Adds integration QA coverage in
`crates/ef-stage3d-theater-player/tests/g140_stage3d_theater_player_qa_tests.rs`
(`#![forbid(unsafe_code)]`, pure ASCII, reusing the existing public API, zero literal gated tokens):

- **Act granularity, speed modes & weather bounds** (`act_granularity_speed_modes_and_weather_bounds_hold`):
  - Enforces 5-Act Main Book and 1-Act Novella rules, rejecting `0` and out-of-range act numbers.
  - Verifies pure-ASCII `PlaybackSpeedMode::ALL` labels (`Normal1x`, `Turbo2x`, `SkipInstant`), reduced-motion flash clamping, and monotonic `343 m/s` thunder delay offsets.
- **Spoiler Firewall & book ordinal bounds** (`spoiler_firewall_and_book_ordinal_bounds_hold`):
  - Runtime-synthesized Cyrillic obfuscation is blocked before Book 5A and scrubbed to pure-ASCII `STAGE_SPOILER_MARKER`, while allowed at Book 5A+.
  - Weather-act sync bundle digests are reproducible and 16 hex chars long.
- **Commercial profile & playback digest determinism** (`showcase_playback_digest_and_commercial_profile_are_deterministic`):
  - Repeated `run_stage3d_theater_showcase()` runs match identically with distinct non-zero `Normal1x`/`Turbo2x`/`SkipInstant` digests.
  - `Stage3dTheaterPlayer` separates `Commercial` vs `NonCommercial` digests deterministically and fails closed on out-of-range `select_act`, `seek_ms`, and `step_ms` when no act is loaded. (Play/pause toggle state lives on the optional Bevy plugin resource.)
