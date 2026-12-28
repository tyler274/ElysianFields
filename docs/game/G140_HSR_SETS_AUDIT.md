# G140 Deep Audit: `ef-hsr-sets`

Scope: all 10 source files under `crates/ef-hsr-sets/src/` (`lib.rs`, `catalog_integrity_and_spoiler_audit.rs`, `mechanics.rs`, `sets.rs`, `hss.rs`, `jvi.rs`, `penacony_draft.rs`, `penacony_full.rs`, `penacony_set2.rs`, `planar_catalogs.rs`). Zero edits to `Cargo.toml`, `Cargo.lock`, or existing `#[cfg(kani)]` harnesses.

## Findings & Fixes Applied

1. **Crate-Root Unsafe Prohibition & Pure-ASCII Source (`src/lib.rs`, `src/penacony_full.rs`, `src/penacony_set2.rs`, `src/planar_catalogs.rs`)**:
   - Added `#![forbid(unsafe_code)]` to `src/lib.rs`.
   - Replaced non-ASCII doc/comment glyphs in `src/lib.rs`, `src/penacony_full.rs`, and `src/penacony_set2.rs` with ASCII equivalents.
   - Escaped the middle dot in `xlu-002` (`"Dan Heng \u{00B7} Imbibitor Lunae"`) in `src/planar_catalogs.rs` so source is 100% pure ASCII while preserving the canonical lookup key asserted by `tests/planar_expansion.rs`.

2. **Draft Allocation & Div-by-Zero Guards (`src/penacony_draft.rs`)**:
   - Added `MAX_DRAFT_DECK_SIZE = 250` upper bound check on `DraftConfig::target_deck_size` in `validate_config` to prevent OOM panics (`Vec::with_capacity(main_target)`) and unbounded filler loops.
   - Guarded `cmd_colors.is_empty()` before `cmd_colors[basic_filler_count % cmd_colors.len()]` in `simulate_penacony_draft_with_config`, failing closed with `DraftError::DeckLegalityViolation` instead of panicking on divide-by-zero if a colorless commander ever needs basic-land filler.

3. **Spoiler Firewall Coverage (`src/catalog_integrity_and_spoiler_audit.rs`)**:
   - Extended `audit_single_spec` to scan `spec.ultimate.signature_name` and `spec.boss_saga.phases[].title` via `contains_gated_spoiler`, closing blind spots beyond `name`, `rules_summary`, and `back_face_name`.
   - Switched `HSR_SETS_SPOILER_BOOK_5A_INDEX - 1` to `saturating_sub(1)`.
   - Left both zero-escape `#[cfg(kani)]` harnesses untouched.

## Regression Tests Added

`crates/ef-hsr-sets/tests/g140_hsr_sets_audit_tests.rs` (2 tests):
- `draft_config_rejects_oversized_target_deck_size_without_oom`
- `ultimate_names_and_boss_phase_titles_are_checked_by_spoiler_firewall`
