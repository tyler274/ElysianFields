# G144 Corpus, Subgames, Mechanics, and Oracle Audit Report

## Scope

Deep audit, targeted sanitization fix, and regression QA across four crates:

- `crates/ef-mtg-corpus`
- `crates/ef-mtg-subgames`
- `crates/ef-mtg-mechanics`
- `crates/ef-mtg-oracle`

No `Cargo.toml`, `Cargo.lock`, or rules corpus edits were made.

## Findings and Changes

### 1. `ef-mtg-oracle` (`src/oracle_text_bounds_and_keywords.rs`)

- **Fix**: `is_forbidden_char` previously blocked control chars (except `\n`, `\r`, `\t`) and bidi ranges `U+202A..=U+202E` / `U+2066..=U+2069`, missing soft hyphen (`U+00AD`), Arabic letter mark (`U+061C`), Mongolian vowel separator (`U+180E`), zero-width/directional marks (`U+200B..=U+200F`), word joiner and invisible math operators (`U+2060..=U+2065`), and BOM (`U+FEFF`). Extended `is_forbidden_char` to reject all of them fail-closed in `validate_oracle_text_bounds`.
- **Added QA**: `crates/ef-mtg-oracle/tests/g144_oracle_sanitization_qa.rs` (1 test).

### 2. `ef-mtg-subgames`

- **Audit**: clean. `can_push_subgame_pure` enforces `1..=HARD_SUBGAME_DEPTH_CAP` (`8`) and fails closed at `DepthLimitReached`; `resolve_parent_life_after_subgame_pure` applies CR 727.4 penalties strictly to losers.
- **Added QA**: `crates/ef-mtg-subgames/tests/g144_subgame_depth_bounds_qa.rs` (1 test).

### 3. `ef-mtg-mechanics`

- **Audit**: clean. `run_mechanics_parity_suite` is deterministic and passes all modules; `normalize_cr613_sublayer` clamps Layer 7 sublayers to `0..=4`; `apply_dfc_flips_pure` preserves object identity; `saga_chapter_step_pure` gates sacrifice on stack clearance.
- **Added QA**: `crates/ef-mtg-mechanics/tests/g144_mechanics_determinism_qa.rs` (1 test).

### 4. `ef-mtg-corpus`

- **Audit**: clean. All 24 four-seat permutations are verified bijective with distinct domain-separated FNV-1a digests; out-of-bounds and duplicate seats fail closed.
- **Added QA**: `crates/ef-mtg-corpus/tests/g144_corpus_permutation_qa.rs` (1 test).

## Verification

Offline gates run with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-mtg-corpus -p ef-mtg-subgames -p ef-mtg-mechanics -p ef-mtg-oracle -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-mtg-corpus -p ef-mtg-subgames -p ef-mtg-mechanics -p ef-mtg-oracle --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-mtg-corpus -p ef-mtg-subgames -p ef-mtg-mechanics -p ef-mtg-oracle --lib --tests`: PASS (`117/117`):
  - `ef-mtg-corpus`: `18/18` (lib `0`, `commander_corpus_invariants_tests` `3`, `corpus_suite` `6`, `g140_mtg_corpus_audit_tests` `3`, `g140_mtg_corpus_qa_tests` `3`, `g143_mtg_corpus_qa` `2`, `g144_corpus_permutation_qa` `1`)
  - `ef-mtg-mechanics`: `39/39` (lib `0`, `g140_mtg_mechanics_audit_tests` `3`, `g140_mtg_mechanics_qa_tests` `3`, `g141_mechanics_edge_qa` `3`, `g142_mechanics_sba_commander_qa` `6`, `g143_mtg_mechanics_qa` `2`, `g144_mechanics_determinism_qa` `1`, `legend_saga_dfc_layer_guards_tests` `4`, `mechanics_parity` `17`)
  - `ef-mtg-oracle`: `31/31` (lib `0`, `g140_mtg_oracle_audit_tests` `3`, `g140_mtg_oracle_qa_tests` `4`, `g141_oracle_mechanics_qa` `4`, `g142_oracle_layers_loop_qa` `6`, `g144_oracle_sanitization_qa` `1`, `oracle_cost_and_trigger_parser_bounds_tests` `2`, `oracle_text_bounds_and_keywords_tests` `2`, `universal_oracle` `9`)
  - `ef-mtg-subgames`: `29/29` (lib `4`, `boundary_and_cycle_guards_tests` `2`, `g140_mtg_subgames_audit_tests` `3`, `g140_mtg_subgames_qa_tests` `3`, `g143_mtg_subgames_qa` `2`, `g144_subgame_depth_bounds_qa` `1`, `subgame_stack_depth_and_return_bounds_tests` `2`, `wild_rules` `12`)
- `python3 scripts/check_wall.py`: PASS (`3972 file(s) scanned, 0 violations`)
