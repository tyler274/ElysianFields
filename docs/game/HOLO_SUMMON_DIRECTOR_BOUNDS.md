# Holo Summon Director Choreography and Camera Bounds

Pure-integer, zero-Bevy default, `#![forbid(unsafe_code)]`, `wasm32`-clean invariants for `crates/ef-holo-summon-director/src/summon_choreography_and_camera_bounds.rs`.

## Invariants

- **Camera clamping (millidegrees / millimeters)**: FOV clamped to `25_000..=90_000` mdeg, distance to `500..=25_000` mm, pitch to `-85_000..=85_000` mdeg; idempotent under re-application.
- **Cut-in budget ceiling**: `MAX_CUTIN_MS = 4_500`, `MIN_CUTIN_MS = 0` (preserving `0 ms` instant tactical skip). `default_tier_cutin_ms` escalates monotonically across all 5 `SummonTier` variants without exceeding `MAX_CUTIN_MS`.
- **Deterministic beat cue ordering**: `validate_beat_cue_sequence` enforces `cutin_ms <= MAX_CUTIN_MS`, `cues.len() <= MAX_BEAT_CUES` (`64`), non-decreasing timestamps, and `timestamp_ms <= cutin_ms`, returning a deterministic digest reusing `crate::hash::{FNV_OFFSET_BASIS, fnv_u32}`.

## Proof Harnesses

- `kani_camera_pose_clamps_within_safe_bounds` (unconditional, zero assumption escapes)
- `kani_cutin_budget_and_beat_cue_order_bounds` (unconditional, zero assumption escapes)

## Verification

- `cargo fmt -p ef-holo-summon-director -- --check`
- `cargo clippy -j 2 -p ef-holo-summon-director --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-holo-summon-director --offline --locked`
- `cargo test -j 2 -p ef-holo-summon-director --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
