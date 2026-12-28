# G140 Library Scry Tutor UX Audit

## Scope

Audited all source files under `crates/ef-library-scry-tutor-ux/src/`:
- `lib.rs`
- `bevy_plugin.rs`
- `cascade.rs`
- `commander_library_fow_and_tutor.rs`
- `controller.rs`
- `digest.rs`
- `error.rs`
- `mulligan.rs`
- `scry_surveil.rs`
- `showcase.rs`
- `tutor.rs`
- `types.rs`

Zero edits were made to `Cargo.toml`, `Cargo.lock`, `assets/rules/`, or the two zero-escape `#[cfg(kani)]` harnesses in `commander_library_fow_and_tutor.rs`.

## Findings and Fixes

1. **`TutorSearchModal::commit_pick` missed `max_picks` check (`src/tutor.rs`)**
   - A deserialized `TutorSearchModal` carrying more distinct valid cards in `selected_card_ids` than `max_picks` passed conservation checks and returned all of them.
   - Added upfront `self.selected_card_ids.len() > self.max_picks` validation returning `LibraryModalError::TutorPickLimitExceeded`.

2. **`MulliganBottomModal::commit` accepted foreign bottom card IDs (`src/mulligan.rs`)**
   - Using `filter_map` on `lookup.get(id)` silently dropped foreign IDs while allowing `kept_hand.len() + bottom_cards.len() == opening_hand.len()` to pass with fewer than `required_bottom` cards placed on bottom.
   - Switched to explicit uniqueness (`DuplicateCardId`) and membership (`CardNotFound`) checks plus `bottom_cards.len() != self.required_bottom` conservation verification.

3. **`CascadeRevealModal::resolve` silently converted missing `hit_card_id` into decline (`src/cascade.rs`)**
   - On a tampered state where `hit_card_id` was `Some(...)` but absent from `revealed_strip`, `CastWithoutPayingManaCost` silently resolved with `cast_card: None`.
   - Added `if cast.is_none()` returning `LibraryModalError::NoCascadeHit`.

4. **Saturating `order_slot` casts (`src/commander_library_fow_and_tutor.rs`)**
   - Replaced truncating `as u16` casts in `LibraryPartitionQueue::{new, reorder_in_zone, renumber_zone}` with `u16::try_from(...).unwrap_or(u16::MAX)`.

5. **Stale hover/selection clearing on `LibraryFailToFindEvent` (`src/bevy_plugin.rs`)**
   - Cleared `hovered_card_id` and `selected_card_id` on `Ok(_)` inside `apply_control_events` to match `on_fail_to_find_button_click` and avoid retaining card IDs after modal close.

## Hidden-Info Verification

- `ScrySurveilModal::view_for_seat`: non-owners see only opaque `RedactedCard` slots.
- `MulliganBottomModal::view_for_seat`: non-owners see only opaque `RedactedCard` slots and empty `selected_bottom_ids`.
- `TutorSearchModal::view_for_seat`: non-owners see `filter: None`, empty `candidates`, and empty `selected_card_ids`.
- `CascadeRevealModal::view_for_seat`: `remaining_deck` is omitted for every seat; only face-up exiled cards are visible.
- `project_library_for_viewer`: returns empty ID lists with `hidden_redacted: true` whenever `!can_view_library_order(...)`.

## Regression Tests

Added `crates/ef-library-scry-tutor-ux/tests/g140_library_scry_tutor_ux_audit_tests.rs`:
- `tutor_commit_pick_enforces_max_picks_on_tampered_state`
- `mulligan_commit_rejects_foreign_and_duplicate_bottom_ids`
- `cascade_resolve_rejects_missing_hit_card_id_on_cast`

## Clean-Room & Safety Checklist

- `#![forbid(unsafe_code)]` enforced at crate root (`src/lib.rs`) and in the new audit test file.
- 100% pure ASCII across all `src/*.rs`, the audit test file, and this report.
- Zero `.unwrap()`, zero `.expect()`, zero `panic!`, zero `unsafe`, zero `f32`/`f64`, zero Kani assumption escapes.
- Reuses `ef_core::digest::fnv1a_64` via `src/digest.rs` (zero new duplicate hash helpers).
