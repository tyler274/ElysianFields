# G144 Stage, Net Transport, and Bulk Hardening Report

## Scope

Hardening audit and regression QA across three crates:

- `crates/ef-stage3d-theater-player`
- `crates/ef-net-transport`
- `crates/ef-mtg-bulk`

No `Cargo.toml`, `Cargo.lock`, or rules corpus edits were made.

## Findings and Changes

### 1. `ef-stage3d-theater-player` (`src/timeline.rs`)

- **Fix**: `validate_cue_timeline` previously rejected only `frame.end_ms < frame.frame_ms` without verifying consistency with `frame.duration_ms`. Added an exact saturating check:
  `let expected_end_ms = frame.frame_ms.saturating_add(frame.duration_ms);`
  returning `TheaterPlayerError::TimelineNotMonotonic` when `frame.end_ms != expected_end_ms`.
- All existing fixtures already satisfied exact duration consistency.
- **Added QA**: `crates/ef-stage3d-theater-player/tests/g144_timeline_duration_qa.rs` (1 test):
  - `g144_validate_cue_timeline_enforces_exact_end_ms_consistency`: checks valid frames, short `end_ms` mismatch (`>= frame_ms`), long `end_ms` mismatch, and `u64::MAX` saturation.

### 2. `ef-net-transport` (`src/fault.rs`, `src/commander_reconnect_privacy.rs`)

- **Audit**:
  - `SplitMix64` wraps `ef_core::prng::SplitMix64` with `#[serde(transparent)]` JSON layout (`{"state": ...}`).
  - `FaultInjector` maintains exact accounting `delivered_immediate + dropped + reordered == injected_total`.
  - `ReorderReceiver` suppresses `seq == 0`, duplicates, and past sequences; enforces `MAX_REORDER_BUFFER_LEN` (`1_024`) on speculative future frames while still admitting `next_expected_seq` to prevent starvation; `reset_to_ack` clears stale buffered frames using saturating cursor advance.
  - `SeqReplayValidator` rejects `seq == 0`, duplicates within the 64-packet sliding window (`REPLAY_WINDOW_SIZE == 64`), and stale sequences with `age >= 64`.
- No production bugs found.
- **Added QA**: `crates/ef-net-transport/tests/g144_net_transport_hardening_qa.rs` (3 tests):
  - `g144_splitmix64_serde_transparent_and_fault_injector_conservation`
  - `g144_reorder_receiver_anti_starvation_and_reset_to_ack`
  - `g144_replay_window_bounds_and_stale_rejection`

### 3. `ef-mtg-bulk` (`src/campaign.rs`)

- **Audit**:
  - `MAX_BULK_SWARM_LANES` (`256`) caps worklist lane allocation and `clamp_bulk_chunk_size_pure(0)` clamps chunk size to `>= 1`.
  - `crates/ef-mtg-bulk/Cargo.toml` does not depend on `ef-core` (dependencies: `ef-mtg-cards`, `ef-mtg-cr`, `ef-mtg-importer`, `ef-mtg-oracle`, `ef-mtg-rules`, `serde`, `serde_json`, `thiserror`). Under the zero `Cargo.*` edit constraint, the local `struct Fnv1a64` in `crates/ef-mtg-bulk/src/campaign.rs` was left untouched.
- No production bugs found.
- **Added QA**: `crates/ef-mtg-bulk/tests/g144_mtg_bulk_hardening_qa.rs` (1 test):
  - `g144_bulk_lane_cap_clamping_and_deterministic_campaign`: verifies `MAX_BULK_SWARM_LANES == 256`, `clamp_bulk_chunk_size_pure(0) >= 1`, and identical `campaign_hash` / `total_cards` between `lane_count: usize::MAX` and `MAX_BULK_SWARM_LANES` on `archetype_100_atomic_json()`.

## Verification

Offline gates run with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-stage3d-theater-player -p ef-net-transport -p ef-mtg-bulk -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-stage3d-theater-player -p ef-net-transport -p ef-mtg-bulk --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-stage3d-theater-player -p ef-net-transport -p ef-mtg-bulk --lib --tests`: PASS (`102/102`):
  - `ef-mtg-bulk`: `20/20` (lib `0`, `bulk_catalog_index_and_chunk_bounds_tests` `2`, `g140_mtg_bulk_audit_tests` `4`, `g140_mtg_bulk_qa_tests` `3`, `g142_mtg_bulk_scale_qa` `3`, `g143_mtg_bulk_qa` `2`, `g144_mtg_bulk_hardening_qa` `1`, `mtg_bulk` `5`)
  - `ef-net-transport`: `42/42` (lib `0`, `bevy_plugin_tests` `0`, `commander_reconnect_privacy_tests` `2`, `g140_net_transport_audit_tests` `3`, `g140_net_transport_qa_tests` `3`, `g141_net_transport_qa` `3`, `g144_net_transport_hardening_qa` `3`, `security_redaction_fuzz` `4`, `transport_tests` `24`)
  - `ef-stage3d-theater-player`: `40/40` (lib `26`, `bevy_plugin_tests` `0`, `g100_stage3d_pmx_physics_tests` `0`, `g140_stage3d_theater_player_audit_tests` `4`, `g140_stage3d_theater_player_qa_tests` `3`, `g143_theater_player_qa` `3`, `g144_timeline_duration_qa` `1`, `weather_lighting_and_act_sync_tests` `3`)
- `python3 scripts/check_wall.py`: PASS (`3869 file(s) scanned, 0 violations`)
