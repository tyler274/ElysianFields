# G140.52 Roguelike Bevy Screens Navigation, DAG, and Blessing Pick QA

Integration QA suite in `crates/ef-roguelike-bevy-screens/tests/g140_roguelike_bevy_screens_qa_tests.rs` verifying headless screen-navigation transitions, back-stack history bounds, Star-Map DAG traversal, Blessing Draft skip/reopen and out-of-range pick safety, and Raccoon Raid HUD secret-agenda redaction (`#![forbid(unsafe_code)]`).

## Covered Flows

1. **Screen navigation, history stack, and depth bounds** (`screen_navigation_history_stack_and_depth_bounds_fail_closed`): validates `clamp_map_depth_pure`, `validate_map_depth_pure`, `push_depth_checked_pure`, `pop_depth_checked_pure`, `clamp_screen_history_cap_pure`, disallowed transition rejection, and `ScreenHistoryStack` push/pop symmetry.
2. **Star-Map DAG traversal and Blessing Draft bounds** (`star_map_dag_traversal_and_blessing_draft_bounds_hold`): confirms unreachable node travel fails closed, steps across real DAG edges while checking `verify_invariants()`, rejects out-of-range `PickBlessing { option_index: 99 }`, and verifies `SkipBlessingDraft` / `ReopenBlessingDraft` round-trip.
3. **Raccoon Raid HUD secret-agenda redaction** (`raccoon_raid_hud_enforces_secret_redaction_and_extraction_safety`): verifies seat-scoped secret-agenda projection across seats `0` and `1` and confirms `raccoon_raid_hud()` returns `None` when no raid session is attached.
