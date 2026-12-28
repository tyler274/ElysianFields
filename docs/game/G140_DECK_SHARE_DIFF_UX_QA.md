# G140.123: Deck Share Code, Diff Conservation & Export QA

Scope: headless pure-Rust QA coverage for `crates/ef-deck-share-diff-ux` verifying
`EFDECK1:` and `EFPRIV1:` share code round-trips, dual-checksum tamper rejection,
symmetric diff conservation, bounded export sanitization, and deterministic digests.

## Covered Invariants

1. **Share Code Round-Trip & Tamper Rejection** (`share_code_roundtrip_canonicalization_and_tamper_rejection`)
   - Verifies canonical sorting/coalescing across `encode_share_code` / `decode_share_code`.
   - Rejects bad prefixes, missing checksum framing, flipped CRC-32 characters, oversized
     codes (`MAX_SHARE_CODE_LEN + 1`), and invalid card quantities (`0`, `MAX_CARD_QUANTITY + 1`).

2. **Privacy-Safe Dual-Checksum Share Codes** (`privacy_share_code_roundtrip_redaction_and_dual_checksum_rejection`)
   - Round-trips `EFPRIV1:` across `HostValidationOnly`, `RevealCommandersOnly`, and
     `FullOpenDecklists`, verifying `satisfies_privacy_contract()`, canary non-leakage,
     and identical full-deck commitments (`deck_commitment_fnv1a64`, `deck_commitment_crc32`).
   - Rejects bad prefixes, malformed dual-checksum framing, flipped CRC-32, and flipped FNV-1a.

3. **Symmetric Diff Conservation, Sanitization & Legality Bounds** (`symmetric_diff_conservation_sanitization_and_legality_guards`)
   - Verifies `diff_qty_conservation_pure` at `0` / `u64::MAX`, `Maybeboard` exclusion,
     case-insensitive coalescing, forward/reverse `(added, removed)` symmetry, and
     strict `before_total + added_total == after_total + removed_total` conservation.
   - Verifies `is_sanitized_export_safe_pure` rejects control bytes, non-ASCII, and markup
     delimiters, and rejects invalid quantities and empty sanitized names.
   - Verifies `CompetitiveStrict` yields `0` bps upgrade delta while `RoguelikeExtraction`
     caps at `MAX_ROGUELIKE_UPGRADE_BPS` (`1_500`).

4. **Deterministic Showcase & Digest Verification** (`showcase_diff_digest_verification_and_json_roundtrip`)
   - Verifies `showcase_deck_share_diff()` and `showcase_deck_share_diff_json()` are
     byte-identical and pure ASCII, `verify_diff_digest` accepts valid reports and rejects
     tampered counts, and `ShowcaseDeckShareDiff` round-trips cleanly.

## Verification Files

- `crates/ef-deck-share-diff-ux/tests/g140_deck_share_diff_ux_qa_tests.rs`
- `docs/game/G140_DECK_SHARE_DIFF_UX_QA.md`
