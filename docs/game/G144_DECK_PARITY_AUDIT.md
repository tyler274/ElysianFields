# G144.9 QA Report: `ef-deck-upgrade-advisor`, `ef-deck-share-diff-ux`, `ef-deck-collection-manager`

- Branch: `feat/g144-deck-parity-audit` (base `1acc948a`)
- Scope: read-only audit + additive `g144_*_qa.rs` suites (zero `Cargo.*`/runtime/rules edits).
- Blocking production defects found: **0**.

## Added QA Suites

1. `crates/ef-deck-upgrade-advisor/tests/g144_advisor_parity_qa.rs` (2 tests):
   - Verifies starter-backup and learned-design slots retain zero loss risk under Ante+Wager flags with order-independent deterministic report digests.
   - Verifies deterministic pure-ASCII showcase JSON.
2. `crates/ef-deck-share-diff-ux/tests/g144_share_diff_closed_qa.rs` (2 tests):
   - Verifies `ClosedHostOnly` decklist projections and privacy share codes leak zero card names across Commander/Main/Sideboard/Maybeboard.
   - Verifies deterministic `diff_decks` output, `verify_diff_digest`, and pure-ASCII showcase JSON.
3. `crates/ef-deck-collection-manager/tests/g144_collection_manager_parity_qa.rs` (2 tests):
   - Verifies `SoulboundStarter` blocks staking/trading/salvaging, `StarterVault` blocks removal, and `PermanentDesignRegistry` stays append-only and cosmetic-only.
   - Verifies deterministic pure-ASCII showcase JSON.
