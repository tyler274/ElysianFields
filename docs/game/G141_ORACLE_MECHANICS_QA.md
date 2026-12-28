# `ef-mtg-oracle` and `ef-mtg-mechanics` Extended QA

## Scope

- Crates: `crates/ef-mtg-oracle`, `crates/ef-mtg-mechanics`
- Added tests (zero runtime/Cargo edits):
  - `crates/ef-mtg-oracle/tests/g141_oracle_mechanics_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests)
  - `crates/ef-mtg-mechanics/tests/g141_mechanics_edge_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests)

## Verified Invariants

### `ef-mtg-oracle`
- Empty Oracle text compiles deterministically to 0 clauses (`coverage_pct == 100.0`) with zero bounds errors.
- `validate_oracle_text_bounds` fails closed on `> MAX_ORACLE_BYTES`, `> MAX_ORACLE_LINES`, BiDi override control characters (`U+202E`), and unbalanced/cross-nested delimiters (`(`, `{W(U}).`).
- `extract_keywords_bounded` parses parameterized keywords (`ward`, `toxic`, `crew`) alongside reminder text deterministically and rejects parameters above `MAX_KEYWORD_PARAM`.
- `parse_mana_cost_bounded` parses mixed `{X}`, generic, hybrid, 2-brid, and Phyrexian costs accurately and enforces byte, token, generic-value, X, hybrid, Phyrexian, brace-balance, and pip-token caps.
- `classify_oracle_triggers_bounded` classifies `Etb`, `Dies`, `Attack`, `Upkeep`, `EndStep`, and `Cast` triggers deterministically and rejects oversized inputs; `ingest_atomic_cards_json` rejects malformed JSON cleanly.

### `ef-mtg-mechanics`
- `run_mechanics_parity_suite` is deterministic and passes all 7 extended mechanics modules.
- CR 613 layer/sublayer validation rejects out-of-range layers (`0`, `> 7`), non-zero sublayers outside Layer 7, and sublayers above `MAX_CR613_SUBLAYER_ORDER`; `sort_cr613_stamps` produces a monotonic CR 613 ordering verified by `verify_cr613_monotonic`.
- Legend Rule survivor count guards reject zero-size and out-of-range keep indices; `audit_legend_resolution_uniqueness` verifies unique survival; missing keep choices fail closed with `LegendMissingChoice`.
- `flip_tdfc_preserving_identity` and `toggle_face_u8` preserve object identity across face transitions.

## Observations

- No blocking bugs found during QA.

## Verification

- `cargo fmt -p ef-mtg-oracle -p ef-mtg-mechanics -- --check`: PASS
- `cargo clippy -j 2 -p ef-mtg-oracle -p ef-mtg-mechanics --all-targets --offline --locked -- -D warnings`: PASS (0 warnings, 0.39s)
- `cargo test -j 2 -p ef-mtg-oracle -p ef-mtg-mechanics --lib --tests --offline --locked`: PASS (`54/54`: `ef-mtg-oracle` `24/24` [lib 0, `g140_mtg_oracle_audit_tests` 3, `g140_mtg_oracle_qa_tests` 4, `g141_oracle_mechanics_qa` 4, `oracle_cost_and_trigger_parser_bounds_tests` 2, `oracle_text_bounds_and_keywords_tests` 2, `universal_oracle` 9]; `ef-mtg-mechanics` `30/30` [lib 0, `g140_mtg_mechanics_audit_tests` 3, `g140_mtg_mechanics_qa_tests` 3, `g141_mechanics_edge_qa` 3, `legend_saga_dfc_layer_guards_tests` 4, `mechanics_parity` 17])
- `python3 scripts/check_wall.py`: PASS (`3519` file(s) scanned, `0` violations)
- Clean-room scan: `CLEAN_ROOM_DIFF_OK files=3`
