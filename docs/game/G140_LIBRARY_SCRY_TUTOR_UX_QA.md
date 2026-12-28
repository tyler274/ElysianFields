# G140 Library Scry/Tutor UX QA

Scope: `crates/ef-library-scry-tutor-ux` (`src/scry_surveil.rs` atomic bounds-check fix and integration test `tests/g140_library_scry_tutor_ux_qa_tests.rs`; zero `Cargo.toml` or `Cargo.lock` edits).

## Verified Invariants

1. **Scry/Surveil & Partition Queue Conservation**:
   - `ScrySurveilModal` enforces atomic `IndexOutOfBounds` checks on `move_to_top` and `move_to_secondary` (accounting for same-lane removal length shift before calling `remove_from_lanes`), enforces `IndexOutOfBounds` on `reorder_secondary`, returns `CardNotFound` on missing `move_top_up`/`move_top_down`, clamps swaps at lane boundaries, and conserves the full card-ID set across `TopOfLibrary`, `BottomOfLibrary`, and `Graveyard`.
   - `LibraryPartitionQueue` rejects illegal destinations per `LibraryQueueKind`, returns `CardNotFound` for unknown IDs, enforces `InvalidBrainstormTopCount`, clamps `reorder_in_zone` past end, preserves multiset conservation, and covers `PartitionZone::from_u8_mod` across `0..=255`.
2. **Tutor Privacy Redaction & Empty-Library Safety**:
   - `TutorSearchModal::view_for_seat` strips `filter`, `candidates`, and `selected_card_ids` for opponents under both `KeepHidden` and `RevealToOpponents`.
   - `KeepHidden` commits omit card names from `public_log` and leave `revealed_cards` empty; `with_max_picks(0)` clamps to `1`; re-selecting the same card is idempotent.
   - `ScrySurveilModal::view_for_seat` emits only `ModalCardSlot::Hidden` for opponents; `can_view_library_order` and `project_library_for_viewer` block opponents and spectators (`None`) unless `decklists_visible` is `true`.
   - `search_commander_tutor` masks color-identity bits outside `CI_WUBRG_MASK`.
   - Empty libraries succeed safely for Scry, Surveil, Brainstorm (`required_top_count = Some(0)`), unconstrained Tutor (`FailToFind` allowed), and Cascade (rejects cast before reveal and with `NoCascadeHit` after reveal; `Decline` resolves cleanly).
3. **Deterministic Digest & Showcase**:
   - `showcase_library_scry_tutor_ux`, `showcase_library_scry_tutor_ux_json`, `LibraryModalController::state_digest`, `PartitionCommitResult::digest_hex`, `CommanderTutorSearchResult::digest_hex`, and `LibraryFowView::digest_hex` emit deterministic 16-char lowercase hex FNV-1a digests.
   - Serialized showcase JSON is pure ASCII and free of absolute host/temp paths.

## Findings (Resolved)

- **`ScrySurveilModal::move_to_top` / `move_to_secondary` non-atomic bounds check (fixed)**: Previously both methods called `self.remove_from_lanes(card_id)` before verifying `idx <= post_len`, so an out-of-bounds `target_index` returned `Err(LibraryModalError::IndexOutOfBounds)` while leaving `card_id` absent from both lanes. Bounds are now checked before removal (accounting for same-lane length shift via `len - usize::from(already_in_lane)`), leaving both lanes intact and `validate_conservation() == Ok(())` on error.
