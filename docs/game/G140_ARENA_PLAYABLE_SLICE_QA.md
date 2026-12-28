# G140 Arena Playable Slice QA

Integration QA report for `crates/ef-arena-playable-slice`, implemented in
`crates/ef-arena-playable-slice/tests/g140_arena_playable_slice_qa_tests.rs`.

## Scope

1. **Turn loop, hand limit, life, and legal-action menu bounds**:
   - Verifies `clamp_slice_turn_cap_pure`, `validate_slice_turn_pure`,
     `validate_legal_action_index_pure` (empty menu and out-of-range index
     rejection), saturating `apply_life_delta_clamped_pure`, and opening/cleanup
     hand-size bounds (`SLICE_DEFAULT_HAND_LIMIT == 7`, `MAX_SLICE_HAND_SIZE`).
   - Note: full London Mulligan/Keep state-machine logic lives in core
     rules/duel crates; this slice enforces the opening/cleanup hand-size caps
     and live session flow.
2. **Table frame lifecycle and zero-token guard**:
   - Confirms exact permanent clustering conservation, 12-step phase strip, hand
     fan slots, stack compression, clarity toggle SFX, and fail-closed
     rejection of `token_count == 0`.
3. **Full session lifecycle and deterministic replay digests**:
   - Verifies identical `session_digest` for identical seeds and divergence for
     distinct seeds across `Onboarding`, `TutorialHandHolding`,
     `LiveMatchTable`, `VictorySettled`, `RematchActive`, and `ReturnedToTitle`.
   - Verifies pause/resume blocking, disconnect/reconnect gating, all client
     mode smokes, and distinct rematch digests.
4. **Showcase and ECS schedule audit determinism**:
   - Verifies conflict-free schedule audit, hazard-detector self-test, Bevy
     barrier flush, identical showcase `report_digest`, and JSON round-trip.
