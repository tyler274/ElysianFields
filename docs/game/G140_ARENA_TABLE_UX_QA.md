# G140.83 -- Arena Table UX Zone Inspection and Combat Flow QA

Integration QA for `ef-arena-table-ux` verifying 12-step phase/combat flow controls,
hand fan arc geometry, targeting arrow auto-filtering and cross-seat disjoint lane
assignment, hover inspector keyword diffs, peripheral zone cast dock snapshots, token
collapse, and deep stack overflow folding.

## Added Tests

File: `crates/ef-arena-table-ux/tests/g140_arena_table_ux_qa_tests.rs`

1. `phase_strip_combat_stops_and_hand_fan_geometry_bounds`: verifies all 12 canonical
   phase steps and pure-ASCII 2-char codes, stop pip toggles into `PriorityStopConfig`,
   `FullControlMode` hotkey mapping, manual pre-tap deduplication/clearing, and bounded
   hand fan arc coordinates and hovered card detachment.
2. `arrow_auto_filter_targeting_lanes_and_hover_inspector_diff`: verifies automatic
   spaghetti filtering above `DEFAULT_ARROW_AUTO_FILTER_THRESHOLD`, `CombatOnly`
   filtering, pure-ASCII arrow labels, deterministic cross-seat disjoint arrow lanes
   with wrapping, and exact keyword added/removed diffs in `CardHoverInspector`.
3. `zone_inspection_peripheral_dock_token_collapse_and_stack_fold_determinism`: verifies
   `PeripheralCastDock` bounds and pure-ASCII JSON determinism across graveyard, exile,
   adventure, foretell, and command-zone sources, `collapse_token_groups` conservation,
   and `fold_stack_entries` anchor preservation at boundary depths.
