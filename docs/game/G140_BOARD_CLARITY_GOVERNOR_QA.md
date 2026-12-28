# G140.99 -- Board Clarity Governor Clutter Caps and LOD Governor QA

Integration QA for `ef-board-clarity-governor` verifying bounded token-stack grouping
and overflow conservation, `<= 600 ms` combo-storm compression with `0 ms` instant-skip
parity, silhouette occlusion clamping, multi-profile WCAG contrast halos, and
deterministic showcase reports.

## Added Tests

File: `crates/ef-board-clarity-governor/tests/g140_board_clarity_governor_qa_tests.rs`

1. `token_grouping_caps_extreme_swarm_and_conserves_multiplicity`: verifies visible stack
   capping at `MAX_VISIBLE_TOKEN_STACKS` (16), overflow badge clamping at 999 with exact
   excess conservation, `u64::MAX` safety, zero-cap fail-closed error, and permutation-
   invariant digests.
2. `combo_storm_duration_cap_and_zero_ms_skip_parity`: verifies rejection of duration
   caps above `MAX_COMBO_STORM_DURATION_MS` (600 ms) and bit-exact state/order parity
   between compressed animated playback and `0 ms` instant skip.
3. `silhouette_occlusion_clamping_contrast_and_showcase_determinism`: verifies
   `TacticalFlatOverlay` ghost and elevation clamping, instant-skip suppression,
   all 5 color-vision profile contrast audits, and pure-ASCII deterministic showcase
   JSON output.
