# G140 ef-hsr-set-dfc-sagas Deep Audit

## Scope

Deep code, logic, security, spoiler-firewall, and clean-room audit of all 5
source files under `crates/ef-hsr-set-dfc-sagas/src/` (2,648 lines total):
- `src/lib.rs` (578 lines)
- `src/builders.rs` (81 lines)
- `src/cards_dfc_pw_sagas.rs` (761 lines)
- `src/cards_support.rs` (933 lines)
- `src/dfc_transform_and_saga_chapter_bounds.rs` (295 lines)

Baseline checks:
- `#![forbid(unsafe_code)]` already present at crate root.
- Pure ASCII across all 5 `src/*.rs` files.
- Zero gated v4.x spoiler tokens anywhere in the crate.
- All 48 blueprints carry explicit `min_spoiler_book` in `1..=4` (Amphoreus cards gated to book 4, Penacony to book 3, Luofu to book 2).
- Both zero-escape `#[cfg(kani)]` harnesses in `src/dfc_transform_and_saga_chapter_bounds.rs` left untouched.

## Findings and Fixes

1. **DFC transform parity break at `u64::MAX` (`src/dfc_transform_and_saga_chapter_bounds.rs`)**:
   - `DfcCardState::toggle_transform` flipped `face` while updating `transform_count` with `saturating_add(1)`. At `transform_count == u64::MAX` (odd), a subsequent toggle switched `Back -> Front` while keeping `transform_count` odd, breaking `is_parity_consistent`.
   - Fix: use `wrapping_add(1)` so odd/even parity stays strictly invariant (`u64::MAX + 1 == 0`).

2. **Tampered deserialized `SagaProgressState::final_chapter` accepted by `advance_chapter` (`src/dfc_transform_and_saga_chapter_bounds.rs`)**:
   - `SagaProgressState` derives `Deserialize` with private fields. A deserialized state with `final_chapter == 255` bypassed `new()` validation and advanced `lore_counters` to `1` while leaving `is_conserved() == false`.
   - Fix: validate `MIN_SAGA_CHAPTER..=MAX_SAGA_FINAL_CHAPTER` at the top of `advance_chapter`, returning `DfcSagaBoundsError::InvalidFinalChapter`.

## Non-Blocking Notes

Minor summary-vs-`rules_text` wording drift observed on 6 cards (no functional/security impact, left untouched to keep diff minimal):
- `efx-001b`: triggered ability summary mentions "deal 2 damage split via break counters", whereas `rules_text` puts a `+1/+1` counter on creatures with vigilance.
- `efx-004a`: ETB summary adds "and investigate", omitted from `rules_text`.
- `efx-004b`: ETB summary refers to "a Shifu creature you control", whereas `rules_text` checks "another creature you control with the greatest power".
- `efx-005`: `-7` emblem summary adds "and lose haste", omitted from `rules_text`.
- `efx-031`: spell summary omits "Scry 1" present in `rules_text`.
- `efx-040`: spell summary says "target creature", whereas `rules_text` says "any target".

## Tests Added

- `crates/ef-hsr-set-dfc-sagas/tests/g140_hsr_set_dfc_sagas_audit_tests.rs` (2 tests covering `u64::MAX` DFC toggle parity and tampered deserialized `SagaProgressState::advance_chapter` rejection).
