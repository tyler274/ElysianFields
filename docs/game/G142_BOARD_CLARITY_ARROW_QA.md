# Wave G142 Board Clarity and Targeting Arrow QA (`DAB-3026`)

Targeted QA audit of `ef-board-clarity-governor` and `ef-targeting-arrow-ux` on
branch `feat/g142-board-clarity-arrow-qa` (base `a0ae9c3f`). Zero `Cargo.toml`,
`Cargo.lock`, or production source files were modified.

## New Test Suites

1. `crates/ef-board-clarity-governor/tests/g142_board_clarity_qa.rs`
   (`#![forbid(unsafe_code)]`, 4 tests):
   - `token_grouping_caps_overflow_conservation_and_badge_ceilings`: validates
     `max_visible_stacks == 0` rejection, zero-count filtering, 24-stack
     overflow capping at `MAX_VISIBLE_TOKEN_STACKS` (`16`), `conservation_verified`,
     badge capping at `MAX_DISPLAY_BADGE_MULTIPLICITY` (`999`) with exact excess,
     `u64::MAX` overflow check, swarm threshold boundary (`1023` vs `1024`), and
     order-independent deterministic digest.
   - `four_player_arrow_declutter_preserves_lethal_and_respects_budget`: verifies
     zero-budget rejection, duplicate arrow bundling, lethal priority under a
     tight budget (`2`), `hovered_id` focusing, `is_highlighted` + lethal
     coexistence inside cap `2`, seat summaries, and deterministic digest.
   - `occlusion_and_viewport_reject_non_finite_limits_and_tiny_viewports`:
     rejects `0x0` / sub-minimum viewports and non-finite or out-of-range
     occlusion limits, verifies non-finite silhouette bounds/opacity/elevation
     sanitize safely, and confirms instant skip hides silhouettes completely.
   - `combo_storm_duration_budget_skip_parity_and_showcase_determinism`: checks
     `<= MAX_COMBO_STORM_DURATION_MS` (`600 ms`), `0 ms` instant skip, bit-exact
     terminal digest and LIFO order parity, and repeatable
     `run_board_clarity_governor_showcase()` digest.

2. `crates/ef-targeting-arrow-ux/tests/g142_targeting_arrow_qa.rs`
   (`#![forbid(unsafe_code)]`, 3 tests):
   - `self_targeting_zero_length_and_clamped_bezier_viewport_bounds`: checks
     degenerate zero-span self-targeting curve safety, inverted
     `ArrowViewportBounds` rejection, `BezierControlPoints::clamp_to_viewport`,
     segment/arrow clamping, and `ActiveArrowPoolState` acquire/release guards.
   - `colorblind_dash_distinction_and_overlay_validation_guards`: verifies
     distinct `stroke-dasharray` styles (`Legal` solid, `LegalWithWard`
     `14 4`, `Illegal` `10 6`), unique DOM `path_id`/`marker_id` values, overlay
     option validation errors, and `0 ms` `clear_overlay`.
   - `deterministic_overlay_digests_and_multi_target_chain_ordering`: checks
     ordered `build_multi_target_chain` indices (`1..=N`), byte-identical SVG
     and `digest_hex`, and digest/dimming sensitivity to `hovered_arrow_index`.

## Audit Notes (Non-Blocking)

- `ef-targeting-arrow-ux` uses pure-integer `Point2i` coordinates throughout, so
  floating-point `NaN`/`Infinity` coordinates cannot enter its geometry APIs.
- In sibling crate `ef-arena-table-ux` (`src/arrows_and_inspector.rs`),
  `build_arrow_set` filters `HoveredOrActiveOnly` with
  `arrow.is_highlighted || matches_hover || (hovered_id.is_none() && arrow.is_lethal)`.
  Consequently, hovering a non-lethal object suppresses unhighlighted lethal
  arrows until hover clears; left untouched here as `ef-arena-table-ux` is
  outside G142.40 crate scope.

## Verification Gates

Executed via `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-board-clarity-governor -p ef-targeting-arrow-ux -- --check`: pass
- `cargo clippy -j 2 --offline --locked -p ef-board-clarity-governor -p ef-targeting-arrow-ux --all-targets -- -D warnings`: pass (`0` warnings)
- `cargo test -j 2 --offline --locked -p ef-board-clarity-governor -p ef-targeting-arrow-ux --lib --tests`: pass (`77/77` total, `0` failed, `0` ignored)
  - `ef-board-clarity-governor`: `33/33` (lib `0`, `board_clarity_governor_tests` `21`, `g140_board_clarity_governor_audit_tests` `3`, `g140_board_clarity_governor_qa_tests` `3`, `g142_board_clarity_qa` `4`, `token_stack_grouping_and_cap_bounds_tests` `2`)
  - `ef-targeting-arrow-ux`: `44/44` (lib `28`, `bevy_plugin_tests` `0`, `bezier_and_arrow_cap_bounds_tests` `2`, `g140_targeting_arrow_ux_audit_tests` `5`, `g140_targeting_arrow_ux_qa_tests` `3`, `g141_arena_tabletop_ux_qa` `3`, `g142_targeting_arrow_qa` `3`)
- `python3 scripts/check_wall.py`: pass (`3697 file(s) scanned, 0 violations`)
