# G140.127: Draft/Sealed GUI UX State, Timer & Legality QA

Scope: headless pure-Rust QA coverage for `crates/ef-draft-sealed-gui-ux`
verifying pick timer clamping, pack-card conservation, draft/sealed state
transitions, deck validation indicators, and deterministic showcase digests.

## Covered Invariants

1. **Pick Timer Clamping & Pack Balance Edge Cases** (`pick_timer_clamping_monotonicity_and_pack_balance_edge_cases`)
   - Verifies `clamp_pick_window_ms_pure` and `clamp_remaining_ms_pure` across minimum,
     default, maximum, and `u32::MAX` boundaries, plus monotonic `tick_pick_countdown_pure`.
   - Verifies `DraftPackBalance::is_conserved()` rejects zero, oversized, and overflowing
     sums, `resolve_autopick_index_pure` wraps `usize::MAX`, and `next_pass_seat_bounded_pure`
     handles `seat >= seat_count` and `seat_count == 0`.

2. **Draft/Sealed State Transitions & Fail-Closed Guards** (`draft_state_transitions_and_error_guards_fail_closed`)
   - Verifies `P1L`/`P2R`/`P3L` pass codes, pure-ASCII color names and error strings.
   - Verifies invalid seat, unreserved lock, missing card UID, incomplete draft deckbuilder
     transition, and draft-only operations on Sealed sessions all fail closed.

3. **Sealed Deckbuilder Filters & Legality Indicators** (`sealed_deckbuilder_filters_and_legality_indicators`)
   - Verifies empty mainboard reports `!is_legal` (`min_mainboard == SEALED_MIN_DECK_SIZE`).
   - Verifies `LimitedCardFilter` (`ColorlessOnly`, CMC range) and `auto_build_recommended()`
     yielding a legal 40+ card deck with suggested basic lands.

4. **Showcase Report Determinism & Digest Verification** (`showcase_gui_report_determinism_and_digest_verification`)
   - Verifies `try_showcase_draft_sealed_gui_ux()` and `showcase_draft_sealed_gui_ux_json()`
     are byte-identical and pure ASCII, verifying `report_hash` against recomputed
     `json_digest`, seat redaction, timeout auto-pick, 45 human picks, and 360 pod cards.

## Verification Files

- `crates/ef-draft-sealed-gui-ux/tests/g140_draft_sealed_gui_ux_qa_tests.rs`
- `docs/game/G140_DRAFT_SEALED_GUI_UX_QA.md`
