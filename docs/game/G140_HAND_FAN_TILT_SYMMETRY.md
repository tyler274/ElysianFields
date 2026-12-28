# G140.218 Fix Report: Exact Hand-Fan Tilt Mirror Antisymmetry

- **Ticket**: `DAB-2556` (`[G140.218]`)
- **Branch**: `feat/g140-hand-fan-tilt-symmetry-fix` (local commit only; not pushed)
- **Base**: `d2f5970f` (`ef-g63-unified`)
- **Owned Files**:
  - `crates/ef-tabletop-hand-layout/src/arena_fan_polish.rs`
  - `crates/ef-tabletop-hand-layout/tests/g140_tabletop_hand_layout_qa_tests.rs`
  - `docs/game/G140_HAND_FAN_TILT_SYMMETRY.md`
- **Cargo / Rules Edits**: None

## Root Cause

In `compute_arena_fan_layout`, `tilt_cdeg` was previously derived from the already-truncated integer parameter `t_bps = floor(idx * 10_000 / (count - 1))`. Whenever `count - 1` did not evenly divide `10_000` (e.g., `count = 7`, `gaps = 6`), floor truncation broke symmetry:

- `idx = 2`: `t_bps = 3_333`, `centered_t = -1_667`, `Tablet` (`max_tilt_cdeg = 1_650`) tilt = `-550` cdeg
- `idx = 4`: `t_bps = 6_666`, `centered_t = +1_666`, `Tablet` (`max_tilt_cdeg = 1_650`) tilt = `+549` cdeg

## Fix

Compute `tilt_cdeg` directly from the exact symmetric signed integer step without intermediate `t_bps` quantization:

```rust
let mut tilt_cdeg = if count <= 1 {
    0
} else {
    let gaps = (count - 1) as i64;
    let signed_step = (2 * idx as i64) - gaps;
    let scaled = signed_step.saturating_mul(i64::from(config.max_tilt_cdeg));
    i32::try_from(scaled / gaps).unwrap_or(0)
};
```

Because `signed_step(i) == -signed_step(count - 1 - i)` identically and integer division truncates symmetrically around zero (`(-a) / b == -(a / b)`), every resting hand guarantees exact `tilt[i] == -tilt[n - 1 - i]` across all odd and even hand sizes (`1..=15`) and all viewport presets (`Desktop`, `Tablet`, `Mobile`), with `tilt[n / 2] == 0` for odd `n`.

For `count = 7`, `Tablet` (`max_tilt_cdeg = 1_650`):

| Index | Before (cdeg) | After (cdeg) |
| --- | --- | --- |
| `0` | `-1_650` | `-1_650` |
| `1` | `-1_100` | `-1_100` |
| `2` | `-550` | `-550` |
| `3` | `0` | `0` |
| `4` | `+549` | `+550` |
| `5` | `+1_099` | `+1_100` |
| `6` | `+1_650` | `+1_650` |

## Verification

- Tightened `arc_symmetry_and_viewport_bounds_clamping_hold` in `crates/ef-tabletop-hand-layout/tests/g140_tabletop_hand_layout_qa_tests.rs` to assert exact `tilt[i] == -tilt[n - 1 - i]` across all `n` in `1..=15`, all 3 presets (`Desktop`, `Tablet`, `Mobile`), center `0` for odd `n`, and mirrored hover indices (`Some(0)` vs `Some(n - 1)`).
- `cargo fmt -p ef-tabletop-hand-layout -- --check`: PASS
- `cargo clippy -j 2 -p ef-tabletop-hand-layout --all-targets --offline --locked -- -D warnings`: PASS
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-tabletop-hand-layout --offline --locked`: PASS
- `cargo test -j 2 -p ef-tabletop-hand-layout --offline --locked`: PASS (50/50: `lib` 0, `arena_fan_polish_tests` 3, `arena_hand_qa` 13, `bevy_plugin_tests` 0, `g140_tabletop_hand_layout_qa_tests` 3, `hand_fan_overlap_and_hit_bounds_tests` 2, `hand_fan_tests` 29, doc-tests 0)
- `python3 scripts/check_wall.py`: PASS (3194 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn`: 93, `sha256_fn`: 17, `merge_candidates`: 0, direct external deps: 0)
- Clean-room pure-ASCII & gated-token scan on owned files: PASS (`CLEAN_ROOM_PASS`)
