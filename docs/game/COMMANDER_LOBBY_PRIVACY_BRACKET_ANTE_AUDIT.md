# Commander Lobby Privacy, Bracket, and Ante Audit

Pure-Rust, zero-`unsafe`, `wasm32`-clean gate module in
`crates/ef-commander-lobby/src/lobby_privacy_bracket_and_ante_audit.rs`.

## Guarantees

1. **Seat-Scoped Privacy Masking** (`evaluate_lobby_privacy_mask_for_viewer`):
   Reuses canonical `DecklistPrivacyMode` and `decklist_projection_mask` (zero
   duplicate enums) to strictly redact decklists and commanders for
   non-owner/non-host viewers under `HostValidationOnly`.
2. **Commander Bracket `1..=5` Advisory** (`evaluate_lobby_bracket_advisory`):
   Validates unique seats `0..4` and bracket bounds `1..=5`, handles unranked
   (`None`) seats gracefully, and flags seats differing from the target bracket
   by more than `1`.
3. **Unanimous 4-Seat Ante Consensus** (`evaluate_lobby_ante_consensus`): Fails
   closed to `ante_enabled = false` unless Ante is requested and all 4 seats opt
   in, while keeping starter decks and learned GemCAD/Intaglio designs
   unloseable.

## Verification

- `cargo fmt -p ef-commander-lobby -- --check`
- `cargo clippy -p ef-commander-lobby --all-targets --offline --locked -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-commander-lobby --offline --locked`
- `cargo test -p ef-commander-lobby --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`

Two unconditional zero-escape `#[cfg(kani)]` harnesses verify closed-mode
redaction, unanimous Ante consensus, and bracket bounds.
