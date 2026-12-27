# G140 Audit Report: `m1-accessibility`

## Scope

- Crate: `crates/m1-accessibility`
- Branch: `feat/g140-m1-accessibility-audit`
- Source files inspected in full:
  - `crates/m1-accessibility/src/a11y_scale_and_contrast_bounds.rs`
  - `crates/m1-accessibility/src/bridge.rs`
  - `crates/m1-accessibility/src/contrast.rs`
  - `crates/m1-accessibility/src/domain.rs`
  - `crates/m1-accessibility/src/focus.rs`
  - `crates/m1-accessibility/src/live_region.rs`
  - `crates/m1-accessibility/src/plugin.rs`
  - `crates/m1-accessibility/src/preferences.rs`
  - `crates/m1-accessibility/src/tree.rs`
- Added regression test:
  - `crates/m1-accessibility/tests/g140_m1_accessibility_audit_tests.rs`

## Baseline Posture

- Crate root (`src/lib.rs`) enforces `#![forbid(unsafe_code)]`.
- All 10 `src/*.rs` files are pure ASCII with zero literal gated tokens and zero proof escapes.
- Both zero-escape `#[cfg(kani)]` harnesses in `a11y_scale_and_contrast_bounds.rs` (`A11Y_BOUNDS_KANI_HARNESS_COUNT == 2`) remain intact.

## Findings and Remediations

1. **HIGH - Non-finite `f32` bypass in `verify_zoom_layout` (`src/preferences.rs`)**
   - `NaN` coordinates/dimensions and `NaN` viewport widths bypassed `<`/`>` comparisons and returned `Ok(...)`.
   - **Fix**: Explicitly check `is_finite()` on `rect.x`, `rect.y`, `rect.width`, `rect.height`, `rect.right()`, `rect.bottom()`, and `viewport.width_px`, failing closed with existing `ZoomLayoutError` variants. Added regression test `verify_zoom_layout_rejects_nan_and_infinite_geometry`.

2. **HIGH - Unbounded live announcement history (`src/live_region.rs`)**
   - `LiveAnnouncementQueue::emitted` grew without bound across long streaming sessions.
   - **Fix**: Added `MAX_EMITTED_HISTORY = 512` with FIFO eviction via `push_emitted`, and switched `next_sequence` and `token_count` increments to `saturating_add(1)`. Added regression test `live_announcement_queue_caps_emitted_history_and_evicts_oldest`.

3. **MEDIUM - Non-deterministic `HashMap`/`HashSet` iteration in bridge diff and tree audit (`src/bridge.rs`, `src/tree.rs`)**
   - `NarrowSemanticBridge::diff` emitted `BridgePatch::RemoveElement` in randomized `HashMap` order, and `AccessibilityTreeSnapshot::verify_zero_duplicate_nodes` emitted `DuplicateSemanticControl` in randomized `HashMap` order.
   - **Fix**: Replaced `HashMap`/`HashSet` in both modules with `BTreeMap`/`BTreeSet` keyed by `node_id.0` and `control.stable_key()`. Switched counters in `tree.rs` to `saturating_add(1)` and structural landmark subtraction in `bridge.rs` to `saturating_sub`.

## Verification

Offline gates executed inside `nix develop`:
- `cargo fmt -p m1-accessibility -- --check`
- `cargo clippy -j 2 -p m1-accessibility --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p m1-accessibility --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room and pure-ASCII scan across all scoped source, test, and doc files.
