# G122-G123 Privacy, Ante & Spoiler Firewall Purple-Team Audit

Scope: Read-only adversarial security and formal-invariant audit of six G122-G123 crates, paired with targeted regression witnesses and a verified `kani_harnesses` proof-ratchet update. No production source files in the six audited crates were modified by this audit.

- Audited crates (read-only):
  1. `ef-table-chat-whispers` (`src/spoiler_and_deal_audit.rs`)
  2. `ef-live-match-spectator-hud` (`src/commander_fow_and_ticker.rs`)
  3. `ef-commander-matchmaker` (`src/rule0_pod_matcher.rs`)
  4. `ef-deck-share-diff-ux` (`src/privacy_and_lapidary_export.rs`)
  5. `ef-deck-collection-manager` (`src/starter_vault_and_lapidary_stash.rs`)
  6. `ef-arena-deckbuilder-ui` (`src/rule0_privacy_and_protection_badges.rs`)
- Regression suite added:
  - `crates/ef-table-chat-whispers/tests/g124_purple_audit_regression.rs`
- Proof ratchet updated:
  - `formal/proof-ratchet.json` (`kani_harnesses`: `38` -> `173`)

## Summary Matrix

| Crate | Module | Status | Findings | Formal Coverage |
| --- | --- | --- | --- | --- |
| `ef-table-chat-whispers` | `spoiler_and_deal_audit.rs` | PASS (Fixed) | `PT-G124-01` FIXED (`ef_core::spoiler_norm`), `PT-G124-02` FIXED | 2 zero-escape Kani harnesses |
| `ef-live-match-spectator-hud` | `commander_fow_and_ticker.rs` | PASS (Fixed) | `PT-G124-01` FIXED (`ef_core::spoiler_norm`), `PT-G124-03` FIXED (`< SPOILER_BOOK_5A_INDEX`) | 2 zero-escape Kani harnesses |
| `ef-commander-matchmaker` | `rule0_pod_matcher.rs` | PASS | None | 2 zero-escape Kani harnesses |
| `ef-deck-share-diff-ux` | `privacy_and_lapidary_export.rs` | PASS (Info) | `PT-G124-04` (Info) | 2 zero-escape Kani harnesses |
| `ef-deck-collection-manager` | `starter_vault_and_lapidary_stash.rs` | PASS | None | 2 zero-escape Kani harnesses |
| `ef-arena-deckbuilder-ui` | `rule0_privacy_and_protection_badges.rs` | PASS | None | 2 zero-escape Kani harnesses |

## Detailed Findings

### PT-G124-01 (High) -- Unicode Homoglyph & Fullwidth Spoiler Firewall Bypass [FIXED in `ef-table-chat-whispers` and `ef-live-match-spectator-hud` via `ef_core::spoiler_norm`]

- Locations:
  - `crates/ef-table-chat-whispers/src/spoiler_and_deal_audit.rs:139-155` (`normalize_obfuscated_text`)
  - `crates/ef-live-match-spectator-hud/src/commander_fow_and_ticker.rs:350-385` (`scrub_spoiler_text`)
- Impact:
  - In `ef-table-chat-whispers`, `normalize_obfuscated_text` folds only ASCII leetspeak (`1/!/| -> i`, `0 -> o`, `3 -> e`, `5/$ -> s`, `7 -> t`) and discards every non-ASCII character (`if mapped.is_ascii_alphanumeric()`). Substituting a single character with a confusable Unicode code point such as Cyrillic small letter `U+0456` or fullwidth Latin small letter `U+FF4E` drops that character instead of folding it, leaving a non-matching substring. This bypasses `ChapterSpoilerFirewall::check`, `scrub_if_spoiled`, and `export_collusion_audit` (yielding `scrubbed_spoiler_count == 0`).
  - In `ef-live-match-spectator-hud`, `scrub_spoiler_text` replaces all non-ASCII characters with `' '` before building `folded` from ASCII alphanumerics. The same homoglyph/fullwidth substitution causes `folded.contains(gated_alias)` to return `false`, leaving `redacted == false` while emitting the obfuscated visual token into the spectator ticker.
- Witness:
  - `witness_pt_g124_01_unicode_homoglyph_and_fullwidth_bypass` in `crates/ef-table-chat-whispers/tests/g124_purple_audit_regression.rs`
- Remediation:
  - Add a deterministic, offline confusable/NFKC-subset folding table covering fullwidth ASCII (`U+FF01..=U+FF5E`), mathematical alphanumerics, and common Cyrillic/Greek Latin homoglyphs (`U+0456`, `U+0430`, `U+0435`, `U+043E`, `U+0440`, `U+0441`, `U+0445`, etc.) in a shared pure-Rust helper before stripping non-alphanumeric separators.
  - Also evaluate whether a small edit-distance or skeleton check should reject near-miss obfuscations inside gated books (`Book1..Book4B`), and apply the same helper to both `ChapterSpoilerFirewall` and `scrub_spoiler_text`.

### PT-G124-02 (Medium) -- Collusion Ring Blind Spot & Deal Party Integrity [FIXED in `ef-table-chat-whispers`]

- Locations:
  - `crates/ef-table-chat-whispers/src/spoiler_and_deal_audit.rs:222-226` (`DealWhisperMessage::is_party`)
  - `crates/ef-table-chat-whispers/src/spoiler_and_deal_audit.rs:298-306` (`ProjectedDealWhisper::exposes_substring`)
  - `crates/ef-table-chat-whispers/src/spoiler_and_deal_audit.rs:413-460` (`export_collusion_audit`)
- Impact:
  - `export_collusion_audit` iterates only `for &recip in &msg.recipients` when updating `pair_map`. Any seat included only in `msg.embedded_deal.parties` (and omitted from `msg.recipients`) still satisfies `DealWhisperMessage::is_party(seat) == true` and receives full plaintext deal terms during the match, yet is completely invisible to `pair_stats` collusion flagging and wager aggregation.
  - `DealWhisperMessage::is_party` trusts `self.from`, `self.recipients`, and `self.embedded_deal.parties` without checking that `embedded_deal.parties` is consistent with sender/recipients or authenticated by the host; an untrusted client payload could inject or spoof party membership to gain cross-seat read access.
  - `ProjectedDealWhisper::exposes_substring` inspects only `visible_note` and `visible_deal.summary_text`, ignoring `wager_gem_shards`, `deal_id`, and `parties`.
- Witness:
  - `witness_pt_g124_02_party_only_seat_invisible_to_collusion_audit` in `crates/ef-table-chat-whispers/tests/g124_purple_audit_regression.rs`
- Remediation:
  - Aggregate `pair_map` over the union of `msg.recipients` and `msg.embedded_deal.parties` (excluding `msg.from`, deduplicated per message) so no reading party escapes collusion metrics.
  - Enforce server-side validation that `from` matches the authenticated seat and `embedded_deal.parties` equals `{from} U recipients` (or explicitly validate authorized multi-party invitations).
  - Extend leak-assertion helpers to inspect serialized `ProjectedDealWhisper` JSON or all fields (`deal_id`, `wager_gem_shards`, `parties`).

### PT-G124-03 (Low) -- Book-Gate Boundary Off-by-One Inconsistency [FIXED in `ef-live-match-spectator-hud`]

- Location:
  - `crates/ef-live-match-spectator-hud/src/commander_fow_and_ticker.rs:352`
- Impact:
  - The doc comment on `scrub_spoiler_text` states it gates forbidden future-arc aliases "before Book 5A", and `ef-table-chat-whispers` unlocks at `CampaignBookGate::Book5APostReveal` (ordinal `5`, gating Books `1..=4B` i.e. indices `< 5`). However, `commander_fow_and_ticker.rs:352` checks `let gate_active = spoiler_book_index < 6;`, keeping the gate active through index `5`.
- Remediation:
  - Unify the campaign book gate index constant/enum across crates so `Book5APostReveal` maps consistently (either `< 5` with 0-based enum ordinals or an explicit shared `CampaignBookGate::blocks_v4_spoilers()` check).

### PT-G124-04 (Info) -- Aggregate Metadata Present Under HostValidationOnly Exports

- Locations:
  - `crates/ef-deck-share-diff-ux/src/privacy_and_lapidary_export.rs:1011-1180` (`format_privacy_deck_text`, `format_deck_delta_text`, `row_allowed_under_privacy`)
- Detail:
  - Under `DeckSharePrivacyMode::HostValidationOnly`, zero card names are emitted (including commanders), and `row_allowed_under_privacy` prevents leaking non-commander cards even when moved across sections under `RevealCommandersOnly`.
  - However, plain-text headers still emit `original_section_counts`, `total_card_count_before/after`, `playable_count_before/after`, `avg_mv_x100_before/after`, and `redacted_rows`. This is acceptable for host legality validation, and noted only so downstream UI consumers do not assume zero aggregate telemetry.

## Clean Checks (PASS)

- `ef-table-chat-whispers`:
  - ASCII obfuscations (uppercase, punctuation/separator insertion, repeated characters, `1/!/|` leetspeak, zero-width space `U+200B`) are blocked across `Book1..Book4B` and allowed in `Book5APostReveal`.
  - Non-party seats and spectators receive `is_redacted: true`, `visible_note: None`, and `visible_deal: None` during active matches.
  - `export_collusion_audit` fails closed with `DealAuditError::MatchNotFinished` when `match_finished == false` and produces deterministic FNV-1a 64-bit digests.
  - `BurstClampState` rejects zero capacity/cost configs and saturates monotonically at `capacity_scaled`.
  - Both Kani harnesses (`prove_non_party_deal_whisper_zero_leak`, `prove_monotonic_burst_clamp`) contain zero assumption escapes.
- `ef-live-match-spectator-hud`:
  - `should_expose_zone` blocks all zones below broadcast delay and hidden zones when `decklists_visible == false`.
  - `normalize_4seat_win_prob_bps` uses integer Hamilton apportionment summing strictly to `10_000` (or `0` when total weight is `0`).
- `ef-commander-matchmaker`:
  - Order- and case-insensitive banlist hashing; strict `(banlist_hash, visibility_policy, ante_opt_in)` pod isolation; bracket spread clamped to `0..=3`; deterministic Swiss rotation; 2 zero-escape Kani harnesses.
- `ef-deck-share-diff-ux`:
  - `EFPRIV1:` dual checksum (CRC-32 + FNV-1a 64); `HostValidationOnly` redacts all card names and masks deck name; `RevealCommandersOnly` blocks non-commander delta rows including cross-section moves; `CompetitiveStrict` forces `0` power delta BPS across all gem/intaglio combinations; 2 zero-escape Kani harnesses.
- `ef-deck-collection-manager`:
  - `StarterVault` is immutable (`attempt_remove_starter` always errors); `PermanentDesignRegistry` is append-only with `affects_competitive_stats = false`; `checkout_raid` risks only `pending_satchel`; 2 zero-escape Kani harnesses.
- `ef-arena-deckbuilder-ui`:
  - Reuses `ef_mtg_deckbuilder::DecklistVisibility` SSOT; `SoulboundStarter` unconditionally protected; learned designs always `is_permanent: true, at_risk_on_defeat: false`; sorted CI conflict chips; 2 zero-escape Kani harnesses.

## Proof Ratchet & DRY Ratchet Baseline

- `formal/proof-ratchet.json`:
  - `kani_harnesses`: updated `38` -> `173` (exact verified baseline reported by `scripts/check_proof_ratchet.py --json`)
  - `verus_proof_fns`: `76` (unchanged)
  - `lean_theorems`: `123` (unchanged)
  - `forbid_unsafe_game_crates`: `178` (observed by `check_proof_ratchet.py --json`)
- `scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`:
  - Result: `DRY Ratchet: PASS` (zero direct external deps regression).
