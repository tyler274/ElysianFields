# G140 Design Workbench Audit (`ef-design-workbench`)

## Scope

Audited `crates/ef-design-workbench/src/` on branch `feat/g140-design-workbench-audit` (base `53c9bef3`).

Modified files:
- `crates/ef-design-workbench/src/schema.rs`
- `crates/ef-design-workbench/src/balance.rs`
- `crates/ef-design-workbench/src/validator.rs`
- `crates/ef-design-workbench/src/lint.rs`

Added files:
- `crates/ef-design-workbench/tests/g140_design_workbench_audit_tests.rs`
- `docs/game/G140_DESIGN_WORKBENCH_AUDIT.md`

Unchanged:
- `Cargo.toml`, `Cargo.lock`, `assets/rules/`
- `crates/ef-design-workbench/src/lib.rs` (`#![forbid(unsafe_code)]`, pure ASCII)
- `crates/ef-design-workbench/src/showcase.rs` (built-in deterministic showcase; 2 invariant `.expect()` calls retained)
- `crates/ef-design-workbench/src/pack_balance_and_curve_bounds.rs` (2 zero-escape `#[cfg(kani)]` harnesses intact)

## Findings and Fixes

1. **Pure ASCII source and Markdown hygiene (`schema.rs`, `balance.rs`)**:
   - Converted non-ASCII doc-comment dashes (`U+2013`, `U+2014`) to ASCII `-`.
   - Escaped runtime MTG typography em-dashes in `CardBlueprint::type_line()` and `summarize_ability()` as `\u{2014}` so runtime strings remain bit-identical while `src/` stays strictly pure ASCII.
   - Changed the separator in `DesignBalanceReport::to_markdown()` power-budget anomaly lines from `U+2014` to ASCII `-` so rendered Markdown stays pure ASCII even when anomalies are present.
2. **Saturating counters (`schema.rs`, `balance.rs`)**:
   - Replaced unchecked `+=` increments in `CardBlueprint::color_pips()` and `analyze_balance()` (`total_cards`, `total_precons`, `total_encounters`, `total_relics`, `curve_counts`, `color_counts`, `rarity_counts`) with `saturating_add`.
3. **Trimmed collision detection and precon slot validation (`validator.rs`)**:
   - Trimmed `pack_id`, `card_id`, `(set_code, collector_number)`, `precon_id`, `encounter_id`, and `relic_id` before inserting into collision sets/maps in `validate_merged_packs`, closing whitespace-padded duplicate bypasses and aligning with `validate_unique_pack_card_ids`.
   - Trimmed `enc.deck_ref` when resolving against `all_precon_ids`.
   - Added `EmptyRequiredField` validation errors in `validate_precon` for blank commander names, `quantity == 0` mainboard slots, and blank mainboard `card_name` entries.
4. **Hardened spoiler-firewall coverage (`lint.rs`)**:
   - Reused `ef_core::spoiler_norm::{contains_gated_spoiler, normalize_spoiler_scan_key}` when `0 < max_allowed_book < 5` to detect homoglyph, fullwidth, zero-width, repeat-stretched, and `U+202E`/`U+2067` bidi-reversed spoiler tokens while preserving `max_allowed_book == 0` as the opt-out sentinel.
   - Added a local `U+202B` (RLE) reversed-scan fallback (note: `ef-core::spoiler_norm::has_bidi_override` currently checks `U+202E` and `U+2067` only; `ef-core` was left untouched outside crate scope).
   - Extended `lint_design_pack_text` to scan `card.subtypes`, `card.keywords`, `card.abilities` (triggers, costs, summaries, modes), `precon.archetype_tag`, `precon.commanders`, `precon.mainboard[].card_name`, `enc.boss_name`, `enc.starting_emblems`, and `enc.phases[].title`.

## Verification

- `cargo fmt -p ef-design-workbench -- --check`: PASS
- `cargo clippy -j 2 -p ef-design-workbench --lib --tests --offline --locked -- -D warnings`: PASS (1.16s)
- `cargo test -j 2 -p ef-design-workbench --lib --test g140_design_workbench_audit_tests --test g140_design_workbench_qa_tests --test pack_balance_and_curve_bounds_tests --test workbench_tests --offline --locked`: PASS (`0` lib + `4` audit + `3` qa + `2` bounds + `25` workbench = `34 passed; 0 failed`)
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3362 file(s) scanned, 0 violations.`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: `DRY Ratchet: PASS` (`merge_candidates=0`, `Direct External Deps=0`)
