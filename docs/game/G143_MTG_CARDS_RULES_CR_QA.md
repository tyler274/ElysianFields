# G143.57 QA Report: `ef-mtg-cards`, `ef-mtg-rules`, `ef-mtg-cr`

- Branch: `feat/g143-mtg-cards-rules-cr-qa` (base `63bc5d38`)
- Scope: read-only audit + complementary `g143_*_qa.rs` suites (preserving existing `g143_mtg_cards_qa.rs` and `g143_mtg_rules_edge_qa.rs`; zero `Cargo.*`/runtime/rules edits).
- Blocking production defects found: **0**.

## Added QA Suites

1. `crates/ef-mtg-cards/tests/g143_mtg_cards_ascii_qa.rs` (2 tests):
   - Verifies all evergreen staple card names, IDs, and oracle text stay pure ASCII with bounded mana values and matching order-independent catalog digest.
   - Verifies malformed MTGJSON set payloads and invalid mana costs fail closed with pure-ASCII diagnostics.
2. `crates/ef-mtg-cr/tests/g143_mtg_cr_lookup_qa.rs` (2 tests):
   - Verifies CR section (`100..=999`) and subrule (`1..=999`) clamping/validation, orphan subrule letter rejection, strictly monotonic canonical sort keys, and `RuleSection::from_major`.
   - Verifies deterministic parsing and lookup on a synthetic Comprehensive Rules document (`613.1`, `704.5f`, missing `999`).
3. `crates/ef-mtg-rules/tests/g143_mtg_rules_layers_sba_qa.rs` (2 tests):
   - Verifies CR 613 seven-layer evaluation (`7b` set base P/T -> `7c` modify P/T + `+1/+1` counters -> `7d` switch P/T) produces identical output regardless of input slice order.
   - Verifies `TokenStackLedger` count conservation, atomic rejection on total-token cap overflow, and pure split/destroy helpers.
