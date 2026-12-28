# G143.58 Lapidary Extraction, Oracle Rule Compiler, and Catalog Scale QA

## Scope

Branch: `feat/g143-lapidary-oracle-scale-qa` (base `64a868f4`).
Target crates audited:
- `crates/ef-lapidary-extraction`
- `crates/ef-oracle-rule-compiler`
- `crates/ef-mtg-catalog-scale`

No `Cargo.toml`, `Cargo.lock`, production code, or rules files were modified.

## Audit Findings

Zero blocking production defects were found across the three audited crates:
- `ef-lapidary-extraction`: `PlayerVault` preserves soulbound starter decks and idempotent learned designs across wipes and bench forging; `lock_ante_escrow_pool` / `settle_ante_escrow_pool` enforce `2..=4` unique seats, double-settlement rejection, and exact `u128` conservation; `compute_npc_escrow_split` caps broker fees at `1_000` bps with zero rounding loss; `RaiderIntaglioLedger` and `RaidMaterialLedger` enforce append-only design permanence and `banked + pending + forfeited == initial + gathered`.
- `ef-oracle-rule-compiler`: strict tokenizer and modal compiler reject unbalanced braces and empty modal blocks; self-name normalization handles legendary short names and `~`; bytecode instruction cap (`1..=4_096`), jump target bounds, and execution fuel/op budgets fail closed with exact subtraction conservation; showcase output is deterministic and pure ASCII.
- `ef-mtg-catalog-scale`: shard routing (`1..=256`), cache capacity clamping (`64..=65_536`), and lookup page slicing (`<= 4_096`, overflow-checked) fail closed; streaming `AtomicCards` parser rejects missing/duplicate `"data"`, trailing commas, and trailing bytes while gracefully returning `Ok(None)` for absent optional offline files; coverage ratchet enforces fail-closed monotonicity.

## Added QA Suites

1. `crates/ef-lapidary-extraction/tests/g143_lapidary_extraction_qa.rs` (3 tests)
2. `crates/ef-oracle-rule-compiler/tests/g143_oracle_rule_compiler_qa.rs` (3 tests)
3. `crates/ef-mtg-catalog-scale/tests/g143_mtg_catalog_scale_qa.rs` (3 tests)

## Verification

All commands ran offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-lapidary-extraction -p ef-oracle-rule-compiler -p ef-mtg-catalog-scale -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-lapidary-extraction -p ef-oracle-rule-compiler -p ef-mtg-catalog-scale --all-targets -- -D warnings`: PASS (0 warnings, `0.34s`)
- `cargo test -j 2 --offline --locked -p ef-lapidary-extraction -p ef-oracle-rule-compiler -p ef-mtg-catalog-scale --lib --tests`: PASS (`98/98`)
  - `ef-lapidary-extraction`: `31/31` (lib 0, `bench_minting_tests` 3, `escrow_conservation_guards_tests` 4, `formal_property_tests` 6, `g140_gemcad_lapidary_qa_tests` 3, `g140_lapidary_extraction_audit_tests` 2, `g143_lapidary_extraction_qa` 3, `intaglio_escrow_and_starter_protection_tests` 3, `intaglio_tier_tests` 3, `lapidary_extraction_tests` 4)
  - `ef-mtg-catalog-scale`: `33/33` (lib 0, `catalog_scale` 21, `catalog_shard_and_lookup_bounds_tests` 2, `g140_mtg_catalog_scale_audit_tests` 4, `g140_mtg_catalog_scale_qa_tests` 3, `g143_mtg_catalog_scale_qa` 3)
  - `ef-oracle-rule-compiler`: `34/34` (lib 0, `g140_oracle_rule_compiler_audit_tests` 2, `g140_oracle_rule_compiler_qa_tests` 3, `g143_oracle_rule_compiler_qa` 3, `oracle_rule_compiler_tests` 23, `rule_bytecode_and_op_cap_bounds_tests` 3)
- `python3 scripts/check_wall.py`: PASS (`3838 file(s) scanned, 0 violations`)
- Clean-room scan: `CLEAN_ROOM_PASS: 4 files, 0 issues`
