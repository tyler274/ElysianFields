# G140 Arena UX Turn-Stop Precedence, Mulligan/Bo3 Conservation, and Tooltip QA

Integration QA suite added at
`crates/ef-arena-ux/tests/g140_arena_ux_qa_tests.rs` exercising `ef-arena-ux`
public APIs (this crate owns auto-tapper, priority/turn-stop overrides, London
Mulligan and Bo3 sideboard conservation, combat/stack previews, adaptive
tooltips, and card anatomy explainer stacks; shortcut bindings and notification
cadence live in sibling UX shell crates).

## Verified Invariants

1. **Turn-Stop Override Precedence & Smart Pass**:
   - Verifies `evaluate_turn_stop_override_pure` and
     `evaluate_phase_stop_with_config` strictly prioritize `FullControl` over
     explicit stops, explicit stops over legal-action pauses, and emit
     `AutoPass` only when zero stops and zero legal actions exist.
2. **London Mulligan & Bo3 Sideboard Conservation**:
   - Exercises `compute_london_mulligan_pure`, `apply_london_mulligan_partition`
     (exact hand/library conservation, fail-closed `BottomCardNotInHand` and
     `WrongBottomCount`), `apply_bo3_swap_pure`, and `Bo3DecklistPool`
     (`main >= 60`, `side <= 15`, `total == 75`).
3. **Adaptive Legal Tooltips & Explainer Stack Bounds**:
   - Checks pure-ASCII legal `UiTooltipCard` output across all four
     `GuidanceLevel` tiers, `tokenize_mana_cost`,
     `extract_mechanics_from_text`, bounded `build_explainer_stack_bounded`,
     and `compute_layout_height_clamped`.
