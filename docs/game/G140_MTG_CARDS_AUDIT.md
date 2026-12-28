# G140 Deep Audit: `ef-mtg-cards`

## Scope
Deep code, logic, security, arithmetic, and clean-room audit of all 5 source files under `crates/ef-mtg-cards/src/`.

## Findings and Fixes

1. **`src/lib.rs`** (Low - safety invariant):
   - Added crate-root `#![forbid(unsafe_code)]`.

2. **`src/mtgjson.rs`** (Medium - input validation, DoS bounding, & clean-room ASCII):
   - `parse_mana_symbol` called `token.parse::<u32>()` directly, which accepted `+`-prefixed tokens such as `{+5}` as valid generic mana. Restricted parsing to non-empty ASCII digits only.
   - `extract_number_between` called `num_str.parse::<u32>()` directly, allowing signed strings such as `"draw +2 cards"` to compile into `EffectNode::DrawCards { count: 2 }`. Restricted parsing to non-empty ASCII digits only.
   - Added `MAX_MANA_TOKEN_BYTES = 32` and `MAX_MANA_SYMBOLS = 64` guards in `parse_mana_cost`, returning `CardImportError::InvalidManaCost` to bound per-symbol and per-card allocations without altering public error enum variants.
   - Replaced non-ASCII `U+2014` em-dash in `MtgJsonCard::type_line` doc comment with ASCII `-`.

## Observations (Non-Blocking)
- `src/staples.rs`: `beast_within()` carries oracle text `"Destroy target permanent."` while its compiled effect uses `TargetFilter::NonlandPermanent`. Left unchanged to avoid breaking downstream expectation/balance semantics.

## Proof & Clean-Room Verification
- All 5 `src/*.rs` files are strictly pure ASCII (`ast.rs` already escapes `\u{2014}`).
- Both unconditional zero-escape proof harnesses in `src/catalog_integrity_audit.rs` remain intact.
- Added regression tests in `crates/ef-mtg-cards/tests/g140_mtg_cards_audit_tests.rs`.
