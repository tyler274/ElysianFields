# Oracle Mana-Cost Parser Bounds & Trigger Classifier

Module: `crates/ef-mtg-oracle/src/oracle_cost_and_trigger_parser_bounds.rs`
Tests: `crates/ef-mtg-oracle/tests/oracle_cost_and_trigger_parser_bounds_tests.rs`

Pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean guard module
reusing `oracle_text_bounds_and_keywords::MAX_ORACLE_BYTES` (zero new local hash
helpers).

## Invariants

1. **Mana-Cost String Parser Bounds**:
   - Caps: `64` bytes, `16` tokens, generic `{0}..={99}`, `4` `{X}` pips,
     `8` hybrid pips, `8` Phyrexian pips.
   - Rejects unbalanced/nested braces, empty tokens, unknown pip codes, and
     overflows fail-closed.
2. **Deterministic Trigger Keyword Classifier**:
   - Classifies `Etb`, `Dies`, `Attack`, `Upkeep`, `EndStep`, and `Cast` into
     sorted deduplicated lists plus a unique 6-bit mask.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`ORACLE_COST_TRIGGER_KANI_HARNESS_COUNT == 2`):

1. `verify_mana_cost_envelope_and_pip_values`
2. `verify_trigger_mask_injective_and_bounded`
