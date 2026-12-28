# Commander Deckbuilder Admin Overrides

Server-authoritative, pure-Rust, zero-`unsafe`, `wasm32`-clean Commander
validation module in
`crates/ef-mtg-deckbuilder/src/commander_legality_and_admin_override.rs`.

## Guarantees

1. **SSOT Reuse**: Reuses `crate::canonical_rule0_validation`
   (`WUBRG_CI_MASK`, `is_card_ci_legal`, `partner_ci_union`,
   `DecklistViewerRole`, `can_read_decklist`), `crate::rule0`
   (`DecklistVisibility`, `BanlistPolicy`), and `ef_core::digest::fnv1a_64`.
2. **Customizable Admin Overrides**: Supports bounded exact deck size
   (`40..=250`), copy limit (`1..=10`), color-identity toggle, standard banlist
   unban allowlist, extra house banlist (highest precedence), and bounded ASCII
   house-rule tags (`<= 16` tags, `<= 48` bytes each).
3. **Honest Audit Record** (`AdminOverrideAuditRecord`): Distinguishes
   `StandardLegal` from `AdminOverrideLegal` and `Illegal` with a deterministic
   override digest.
4. **Hidden-Decklist Redaction**: `HostValidator` and `Owner` see full cards
   and issues while `Opponent` and `Spectator` receive redacted views under
   `DecklistVisibility::Closed`.

## Verification

- `cargo fmt -p ef-mtg-deckbuilder -- --check`
- `cargo clippy -j 2 -p ef-mtg-deckbuilder --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-mtg-deckbuilder --offline --locked`
- `cargo test -j 2 -p ef-mtg-deckbuilder --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`

Two unconditional zero-escape `#[cfg(kani)]` harnesses verify closed-decklist
redaction, extra-ban precedence, and override bounds.
