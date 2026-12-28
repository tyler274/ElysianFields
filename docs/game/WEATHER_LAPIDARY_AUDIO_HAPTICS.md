# Thunder-Delay Haptics, Lapidary Chimes, and Headphone Profile Switch

Pure-ASCII specification for
`crates/ef-tabletop-audio-haptics/src/weather_lapidary_spatial_cues.rs`. The
crate uses pure-integer basis-point (`0..=10_000`) and millihertz math with zero
floating point, `#![forbid(unsafe_code)]`, default zero-Bevy features, and
`wasm32-unknown-unknown` compatibility.

## 1. Components

1. **Distance-Delayed Thunder & Haptic Rumble (`build_thunder_cue`)**
   - Pure-integer acoustic propagation delay `distance_m * 1_000 / 343`
     (matching `distance_m / 343.0` s speed of sound), clamped to
     `MAX_THUNDER_DISTANCE_M = 20_000 m`.
   - Distance attenuation, rain-coupled low-pass muffling, and haptic rumble
     clamped to `0..=10_000` BPS (and `<= REDUCED_HAPTICS_CEILING_BPS` under
     reduced haptics).

2. **Lapidary Gem-Cut & Reverse-Intaglio Reveal Cues (`build_lapidary_reveal_cue`)**
   - Five tiers (`StandardCut`, `Radiant`, `PrismaticFrontSignet`,
     `FlawlessReverseIntaglio`, `EssexCrystalMasterwork`) with escalating pitch,
     harmonic shimmer, gain, and dual-pulse haptics for reverse-intaglio and
     Essex Crystal masterworks.

3. **Smart Auto-Pass Fast-Forward Tick Throttling (`AutoPassTickThrottle`)**
   - Suppresses routine ticks on skipped phases (`SuppressSkippedPhase`) and
     rapid non-critical ticks (`SuppressCooldown`) while letting critical
     interrupts cut through at full `10_000` BPS.

4. **Spatial Output Profile Switch (`SpatialAudioProfile`, `pan_for_profile`)**
   - Switches cleanly between `HeadphoneBinauralHrtf` (full HRTF, zero
     crossfeed), `StereoSpeakers` (20% crossfeed, 75% width), and
     `MonoAccessible` (equal L/R sum).

5. **Formal Verification (`#[cfg(kani)]`)**
   - `verify_thunder_delay_monotonic_and_non_negative`: proves propagation delay
     is non-negative and monotonically non-decreasing in distance.
   - `verify_haptic_amplitude_clamped_to_bps`: proves haptic amplitude is always
     bounded to `0..=10_000` BPS and honors `REDUCED_HAPTICS_CEILING_BPS`.

## 2. Verification Commands

Run offline with `CARGO_BUILD_JOBS=2` and `-j 2`:

```bash
cargo fmt -p ef-tabletop-audio-haptics -- --check
cargo clippy --offline -j 2 -p ef-tabletop-audio-haptics --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-tabletop-audio-haptics
cargo test --offline -j 2 -p ef-tabletop-audio-haptics
python3 scripts/check_wall.py
```
