# G140 Audit Report: `ef-tabletop-audio-haptics`

## Scope
- Crate: `crates/ef-tabletop-audio-haptics`
- Base commit: `4743e2bd`
- Files modified:
  - `crates/ef-tabletop-audio-haptics/src/director.rs`
  - `crates/ef-tabletop-audio-haptics/src/lib.rs`
  - `crates/ef-tabletop-audio-haptics/src/haptics.rs`
  - `crates/ef-tabletop-audio-haptics/tests/g140_tabletop_audio_haptics_audit_tests.rs`
  - `docs/game/G140_TABLETOP_AUDIO_HAPTICS_AUDIT.md`
- Unchanged: `Cargo.toml`, `Cargo.lock`, rules corpus, `src/bevy_plugin.rs`, `src/error.rs`, `src/governor.rs`, `src/haptic_pulse_and_sfx_polyphony_bounds.rs`, `src/showcase.rs`, `src/types.rs`, `src/weather_lapidary_spatial_cues.rs`.

## Findings & Fixes

### 1. Unbounded JSON input and unchecked governor/config consistency (`src/director.rs`, `src/lib.rs`)
- **Severity**: Medium (DoS / deserialization invariant)
- `TabletopAudioHapticsDirector::from_json` deserialized arbitrary-sized JSON strings without checking size, and only validated `director.config` without ensuring `director.governor.max_simultaneous_voices == director.config.max_simultaneous_voices` or `active_voices.len() <= config.max_simultaneous_voices`.
- **Fix**: Added and re-exported `MAX_DIRECTOR_JSON_BYTES = 1024 * 1024`, rejecting oversized payloads before `serde_json::from_str`, and validated governor voice-cap and active-voice count consistency post-decode.

### 2. Saturating reduced-haptics duration scaling (`src/haptics.rs`)
- **Severity**: Low (overflow hygiene)
- Replaced `duration_ms * 6_000` with `duration_ms.saturating_mul(6_000)` in `compute_haptic_pulse`.

## Non-Blocking Notes
- Feature-gated `src/bevy_plugin.rs` (disabled under default features) retains session telemetry vectors (`dispatched_reports`, `emitted_haptics`, `emitted_mana_chimes`) without FIFO caps. Left unchanged to avoid unverified edits to feature-gated code.

## Invariants & Non-Findings
- Crate-root `#![forbid(unsafe_code)]` already present in `src/lib.rs`.
- All 10 `src/*.rs` files are strictly pure ASCII with zero production `.unwrap()`, `.expect()`, or `panic!`.
- Reuses `ef_core::digest` FNV-1a helpers with zero local hash duplicates.
- All 4 unconditional zero-escape `#[cfg(kani)]` harnesses across `src/haptic_pulse_and_sfx_polyphony_bounds.rs` (2) and `src/weather_lapidary_spatial_cues.rs` (2) remain intact.
- Zero machine-local absolute paths, zero `DAB-` tokens in `crates/`, zero literal gated v4.x tokens.

## Verification
Run offline inside `nix develop`:
- `cargo fmt -p ef-tabletop-audio-haptics -- --check`
- `CARGO_BUILD_JOBS=2 cargo clippy -j 2 -p ef-tabletop-audio-haptics --lib --tests --offline --locked -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test -j 2 -p ef-tabletop-audio-haptics --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room ASCII and hygiene scan on all crate source, test, and audit doc files.
