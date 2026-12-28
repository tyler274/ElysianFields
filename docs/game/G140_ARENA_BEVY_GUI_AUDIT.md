# G140 Audit Report: `ef-arena-bevy-gui`

## Scope
- Crate: `crates/ef-arena-bevy-gui` (default features)
- Base commit: `69d627bd`
- Files modified:
  - `crates/ef-arena-bevy-gui/src/kinetic_stage.rs`
  - `crates/ef-arena-bevy-gui/src/g126_live_settings_autopass_bridge.rs`
  - `crates/ef-arena-bevy-gui/src/arena_polish.rs`
  - `crates/ef-arena-bevy-gui/src/lib.rs`
  - `crates/ef-arena-bevy-gui/tests/g140_arena_bevy_gui_audit_tests.rs`
  - `docs/game/G140_ARENA_BEVY_GUI_AUDIT.md`
- Unchanged: `Cargo.toml`, `Cargo.lock`, rules corpus, and previously audited modules.

## Findings & Fixes

### 1. Non-finite camera & rig math poisoning (`src/kinetic_stage.rs`)
- **Severity**: Medium-High (NaN / Inf propagation)
- `camera_shot_to_world_pose` relied on `pitch_deg.clamp(-85.0, 85.0)` (preserves `NaN`) and `focus_distance.max(0.25)` (preserves `+INFINITY`), and passed unvalidated `orbit_yaw_deg` and `subject_screen_offset_x` into trig/vector math.
- `compute_stage_rig` allowed negative or extreme finite `elapsed_secs` (where `elapsed_secs * spin_deg_per_sec` overflows to `+INFINITY`, turning `sin()`/`cos()` into `NaN`).
- `MenuStageCameraState::step_frame` incremented `self.elapsed_secs` without first recovering from non-finite or negative state.
- **Fix**: Sanitized yaw/pitch/distance/offset in `camera_shot_to_world_pose`, clamped `elapsed_secs` into `[0.0, 1.0e6]` in `compute_stage_rig` and `step_frame`, and recovered invalid `self.elapsed_secs` to `0.0`.

### 2. Unbounded SFX queue in headless stage camera (`src/kinetic_stage.rs`, `src/lib.rs`)
- **Severity**: Medium (memory growth)
- `MenuStageCameraState::pending_sfx` grew without bound if a caller never invoked `drain_sfx()`.
- **Fix**: Exported and re-exported `MAX_PENDING_SFX_EVENTS = 256` and evicted oldest entries in `push_pending_sfx`.

### 3. Unbounded `seat_snapshots` vector in G126 bridge (`src/g126_live_settings_autopass_bridge.rs`, `src/lib.rs`)
- **Severity**: Medium (OOM / DoS)
- `G126LiveSettingsAutopassState::apply_command` cloned arbitrary-length `seat_snapshots` into state, feeding `evaluate_all_seats()` and `recompute_digest()`.
- **Fix**: Exported and re-exported `G126_MAX_SEAT_SNAPSHOTS = 64` and enforced the cap in `apply_command`, `evaluate_all_seats`, and `recompute_digest`.

### 4. Unchecked `.sum()` totals (`src/arena_polish.rs`)
- **Severity**: Low (overflow hygiene)
- Replaced unchecked `.sum()` folds for `main_qty` (`build_hsr_pack_catalog`) and `blocker_count` (combat choreography header) with `saturating_add`.

## Invariants & Non-Findings
- `#![forbid(unsafe_code)]` enforced at crate root `src/lib.rs` and new audit test file.
- Pure ASCII across all 30 `src/*.rs` files, zero `DAB-` tokens or machine-local paths in `crates/`.
- `src/gui_layout_and_modal_bounds.rs`: pure-integer, overflow-safe, 2 intact zero-escape `#[cfg(kani)]` harnesses (`GUI_LAYOUT_BOUNDS_KANI_HARNESS_COUNT = 2`).
- `src/g115_unified_mount.rs`: `sanitize_rain_bps` and `sanitize_thunder_delay_ms` properly reject non-finite inputs and clamp ranges; `reset_for_match_restart` cleanly isolates transient match state.
- `src/showcase.rs` retains invariant `assert_eq!` checks for headless showcase verification.
- Reuses `ef_arena_deckbuilder_ui::fnv1a_64` and `ef_mtg_deckbuilder::DecklistVisibility` (zero duplicate hash/PRNG/visibility helpers).

## Verification
Run offline inside `nix develop` (default features):
- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `CARGO_BUILD_JOBS=2 cargo clippy -j 2 -p ef-arena-bevy-gui --lib --tests --offline --locked -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test -j 2 -p ef-arena-bevy-gui --lib --test g140_arena_bevy_gui_audit_tests --test g140_autopass_hud_badge_tests --test g126_live_settings_autopass_bridge_tests --test gui_layout_and_modal_bounds_tests --test kinetic_stage_tests --test g115_unified_mount_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room ASCII and hygiene scan on all touched files.
