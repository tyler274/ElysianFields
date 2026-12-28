# G141.28 QA Report: Replay Match Theater & Spectator Broadcast UI

## Scope

- Crates inspected and tested:
  - `crates/ef-replay-match-theater` (`tests/g141_replay_theater_qa.rs`)
  - `crates/ef-spectator-broadcast-ui` (`tests/g141_spectator_broadcast_qa.rs`)
- Zero `Cargo.toml`, `Cargo.lock`, or runtime source edits.

## Verified Invariants

### `ef-replay-match-theater`

- **Timeline scrub/rewind bounds**: `resolve_seek_index` and `clamp_scrub_index` reject empty timelines and out-of-bounds indices (including `usize::MAX`) without overflow or panic; `PlaybackCursor::{scrub,rewind,seek,step_forward}` and `BoundedScrubCursor::scrub_by` clamp `i64::MIN`/`i64::MAX` cleanly within `0..frame_count`.
- **Anti-tamper archive envelope**: `encode_signed_theater_payload` / `verify_signed_theater_payload` verify header length, magic bytes, schema version, payload byte length, and constant-time FNV-1a digest, failing closed on single-bit tampering.
- **Hidden-zone and Ante integrity**: `project_frame_fow` blocks `PerspectiveMode::Omniscient` during live games and isolates `Seat(i)` hands; `project_replay_seat` redacts hand, library, face-down exile, and closed decklists for spectators and opposing seats; `build_replay_ante_integrity_header` preserves `starters_lost == 0` and `designs_lost == 0`.
- **Deterministic replay digests**: Repeated `run_and_verify_commander_gauntlet` runs emit identical JSONL and final digests; `verify_commander_gauntlet_archive` detects single-bit expected-digest mismatches.

### `ef-spectator-broadcast-ui`

- **Broadcast delay bypass guards (`u64::MAX`)**: `is_frame_delay_cleared`, `DelayedCasterFeed::new(u32::MAX)`, and `AntiSnipeDelayRing` handle `u64::MAX` and near-`u64::MAX` timestamps plus tick regressions without wraparound or premature release.
- **Hidden-zone spectator/caster redaction**: `project_caster_frame_redacted` returns `None` prior to delay expiry even under `FullOpenDecklists` + `CasterHandRevealDelayed`, and `DelayedCasterFeed` never exposes `library_order` or `exile_face_down` even in caster reveal mode.
- **Determinism and bounds**: `simulate_spectator_broadcast_showcase` reproduces identically with verified redaction and zero-live-leak flags; `validate_win_prob_bps_distribution` rejects sums above `TOTAL_WIN_PROB_BPS`; `BroadcastClipReel::pin_moment` rejects blank bookmark IDs.

## Gaps Observed

- No blocking bugs were encountered during QA execution.
- `ef-replay-match-theater::anti_tamper_and_privacy_guard` still imports `ef_commander_live_session::fnv1a_64` directly rather than `ef_core::digest::fnv1a_64` (already tracked by the DRY Phase 2 consolidation wave).

## Verification

Offline gates executed inside `nix develop`:
- `cargo fmt -p ef-replay-match-theater -p ef-spectator-broadcast-ui -- --check`
- `cargo clippy -j 2 --offline --locked -p ef-replay-match-theater -p ef-spectator-broadcast-ui --all-targets -- -D warnings`
- `cargo test -j 2 --offline --locked -p ef-replay-match-theater -p ef-spectator-broadcast-ui --lib --tests`
- `python3 scripts/check_wall.py`
- Pure-ASCII and clean-room scan over all 3 added files.
