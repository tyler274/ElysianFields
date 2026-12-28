# Kinetic Combat Choreography Juice, Weather Sync & Intaglio Finisher VFX

This document describes the pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean
combat choreography juice layer in
`crates/ef-combat-choreography-ux/src/kinetic_combat_juice.rs`.

## 1. Kinetic Blocker Slash Curves

`build_blocker_slash_curve` reuses the crate's integer quadratic Bezier math
(`compute_quadratic_control_bps` and `sample_quadratic_bezier_bps`) to generate
normalized `0..=10_000` BPS slash arcs with parabolic width tapering for six
styles: `StandardArc`, `FirstStrikeFlash`, `DoubleStrikeTwin` (sets
`twin_trail = true`), `DeathtouchVenom`, `TrampleBreakthrough`, and
`LifelinkSiphon`.

## 2. Keyword Hit-Stop Schedules (`REDUCED_MOTION`-Safe)

`compute_hit_stop_schedule` builds an ordered list of 60 Hz freeze/slow-motion
windows driven by `CombatKeywordFlags` (`FirstStrike`, `DoubleStrike`,
`Trample`, `Deathtouch`, `Lifelink`), impact damage, and Commander lethality:

| `CombatMotionMode` | Frame Cap (60 Hz) | Max Total Duration | Minimum `time_scale_bps` |
| --- | ---: | ---: | ---: |
| `Standard` | `12` | `192 ms` | `0` (full freeze) |
| `ReducedMotion` | `2` | `32 ms` | `2_500` (soft slow-mo) |

## 3. Lethal Commander Lightning-Flash & `343 m/s` Thunder Sync

`build_commander_lightning_cue` couples lethal Commander hits to weather
lighting and spatial thunder timing:

- Acoustic delay: `thunder_delay_ms = (clamped_distance_m * 1_000) / 343`
  (so `343 m` delays exactly `1_000 ms`).
- Distance attenuation drops thunder gain smoothly from `10_000` BPS at `0 m`
  to `2_500` BPS at `MAX_THUNDER_DISTANCE_M` (`10_000 m`).
- Photosensitive caps:
  - `Standard`: `min_cooldown_ms >= 350` (`< 3 Hz`).
  - `ReducedMotion`: `flash_intensity_bps <= 3_500` and
    `min_cooldown_ms >= 600` (`<= 1.67 Hz`).

## 4. Intaglio / Essex Crystal Masterwork Finisher Envelopes

`build_intaglio_finisher_cue` emits deterministic VFX bloom, chromatic
dispersion, damped `CameraShakeEnvelope`, and sidechain `AudioDuckingEnvelope`
for each `FinisherTier` (`None`, `FrontSignet`, `ReversePavilion`,
`EssexCrystalMasterwork`):

- `sample_shake_envelope_bps` uses quadratic decay strictly bounded in
  `[0, peak_amplitude_bps]`; under `ReducedMotion`, `peak_amplitude_bps == 0`
  and `disabled_by_motion_mode == true`.
- `sample_ducking_gain_bps` ramps attack -> hold -> release while clamping gain
  strictly in `[master_floor_bps, 10_000]` (`master_floor_bps >= 1_500`).

## 5. Formal Kani Verification

Two unconditional (no assumption-escape primitive) harnesses live under
`#[cfg(kani)]` in `kinetic_combat_juice.rs`:

1. `verify_hit_stop_and_flash_respect_reduced_motion_caps`: proves hit-stop
   frame caps, flash luminance caps, `< 3 Hz` cooldown minimums, and exact
   `343 m/s` thunder delay math across symbolic inputs.
2. `verify_finisher_shake_and_ducking_bounds`: proves camera shake is bounded
   and zero under `ReducedMotion`, and audio-ducking gain always stays within
   `[master_floor_bps, 10_000]`.

## 6. Offline Verification Commands

```bash
cargo fmt -p ef-combat-choreography-ux -- --check
cargo clippy --offline -j 2 -p ef-combat-choreography-ux --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-combat-choreography-ux
cargo test --offline -j 2 -p ef-combat-choreography-ux
python3 scripts/check_wall.py
```
