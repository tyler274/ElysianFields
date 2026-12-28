# G124 Spoiler Normalizer, Escrow & Privacy Independent Purple-Team Audit

Scope: Read-only adversarial audit of `ef_core::spoiler_norm` plus three G124
escrow/privacy modules. Zero production source files were modified in this
audit.

- Audited crates (read-only):
  1. `ef-core` (`src/spoiler_norm.rs`)
  2. `ef-mtg-politics` (`src/npc_escrow_and_consent_ledger.rs`)
  3. `ef-library-scry-tutor-ux` (`src/commander_library_fow_and_tutor.rs`)
  4. `ef-commander-smart-bots` (`src/privacy_odds_and_persona_policy.rs`)
- Regression witness suite added:
  - `crates/ef-core/tests/spoiler_norm_purple_audit.rs`

## Summary Matrix

| Crate | Module | Status | Findings | Formal Coverage |
| --- | --- | --- | --- | --- |
| `ef-core` | `spoiler_norm.rs` | FIXED | `PT-G124-22-01` (High, FIXED), `PT-G124-22-02` (Medium, FIXED) | 2 zero-escape Kani harnesses |
| `ef-commander-smart-bots` | `privacy_odds_and_persona_policy.rs` | FIXED | `PT-G124-22-03` (Medium, FIXED) | 2 zero-escape Kani harnesses |
| `ef-mtg-politics` | `npc_escrow_and_consent_ledger.rs` | PASS (Info) | `PT-G124-22-04` (Info) | 2 zero-escape Kani harnesses |
| `ef-library-scry-tutor-ux` | `commander_library_fow_and_tutor.rs` | PASS (Info) | `PT-G124-22-05` (Info) | 2 zero-escape Kani harnesses |

## Detailed Findings

### PT-G124-22-01 (High, FIXED) -- Unfolded Unicode Families & Symbol Leetspeak Bypass `ef_core::spoiler_norm`

- Location:
  - `crates/ef-core/src/spoiler_norm.rs:25-93` (`fold_confusable_ascii`)
- Impact:
  - `fold_confusable_ascii` returns `None` for any character outside ASCII alphanumerics, fullwidth `U+FF01..=U+FF5E`, and its small explicit Cyrillic/Greek/Latin-extended lists. Dropping an unmapped letter deletes it from the normalized scan key and lets single-character substitutions bypass `contains_gated_spoiler` and `scrub_gated_spoiler`:
    - **Mathematical Alphanumeric Symbols** (`U+1D400..=U+1D7FF`): bold `U+1D427`, italic `U+1D456`, etc.
    - **Enclosed Alphanumerics** (`U+24B6..=U+24E9`): circled `U+24DD`, etc.
    - **Latin small capitals / IPA lookalikes**: `U+0274`, `U+026A`, `U+029C`, `U+029F`, `U+1D1C`.
    - **Roman numeral forms**: `U+2170` (small Roman numeral `i`).
    - **ASCII symbol leetspeak**: `'!'` and `'|'` hit `_ => None` at line 51 (regression vs legacy `ef-table-chat-whispers` folding `'!' | '|' => 'i'`; `'$'` -> `'s'` and `'@'` -> `'a'` also unmapped).
  - Note: variation selectors (`U+FE0E`, `U+FE0F`) and combining grapheme joiner (`U+034F`) are already dropped via `_ => None`, so they do not bypass detection.
- Witness:
  - `witness_pt_g124_22_01_unfolded_unicode_and_symbol_leetspeak_bypass` in `crates/ef-core/tests/spoiler_norm_purple_audit.rs`
- Remediation:
  - Extend `fold_confusable_ascii` to fold `'!' | '|' => 'i'`, `'$' => 's'`, `'@' => 'a'`, common math-alphanumeric blocks (offset folding by `0x1D400`..`0x1D6A3` ranges), enclosed letters (`U+24B6..=U+24CF` / `U+24D0..=U+24E9`), Latin small capitals (`U+0274`, `U+026A`, `U+029C`, `U+029F`, `U+1D1C`), Roman numerals (`U+2160..=U+217F` for single-letter `i`), and additional Cyrillic/Greek lookalikes (`U+0455`/`U+0405`, `U+0458`/`U+0408`, `U+03F2`/`U+03F9`).
  - Consider adding a dedicated Kani harness proving math-bold/italic/circled ranges fold identically to lowercase ASCII.

### PT-G124-22-02 (Medium, FIXED) -- Bidi Override (`U+202E`) Visual Reversal Bypass

- Location:
  - `crates/ef-core/src/spoiler_norm.rs:29,124-135`
- Impact:
  - Wrapping the reversed ASCII token in `U+202E` (`RIGHT-TO-LEFT OVERRIDE`) and `U+202C` causes visual readers to see the gated alias while `normalize_spoiler_scan_key` drops the bidi control and scans forward as the reversed string, returning `false`.
  - When `contains_gated_spoiler` returns `false`, `scrub_gated_spoiler` also returns the raw input unchanged, leaving bidi control characters intact in downstream strings.
- Witness:
  - `witness_pt_g124_22_02_bidi_override_reversed_spoiler_bypass` in `crates/ef-core/tests/spoiler_norm_purple_audit.rs`
- Remediation:
  - Detect bidi override/isolate controls (`U+202A..=U+202E`, `U+2066..=U+2069`). When present, scan both the forward normalized key and its reversed form, and strip bidi override controls from scrubbed output.

### PT-G124-22-03 (Medium, FIXED) -- Smart-Bot Persona Firewall Bypasses `ef_core::spoiler_norm`

- Location:
  - `crates/ef-commander-smart-bots/src/privacy_odds_and_persona_policy.rs:18-20,305-372`
- Impact:
  - `scrub_persona_spoilers` uses a private ASCII-only `normalize_for_spoiler_match` that replaces all non-ASCII characters with `' '` instead of delegating to `ef_core::spoiler_norm`, leaving it vulnerable to Cyrillic (`U+0456`) and fullwidth (`U+FF4E`) homoglyph bypasses.
  - `SPOILER_UNLOCK_BOOK_INDEX` is set to `6` (off-by-one inconsistency vs `ef_core::spoiler_norm::SPOILER_BOOK_5A_INDEX = 5`).
- Clean checks in same module:
  - `estimate_public_only_threat_bps` strictly ignores `private_decklist_threat_bps` and `hidden_hand_threat_bps` when `decklists_visible == false` (verified by zero-escape Kani harness).
  - `evaluate_deal_proposal` unconditionally rejects `StarterDeck`, `LearnedDesign`, and non-opted-in Ante deals.
- Remediation:
  - Wire `scrub_persona_spoilers` directly to `ef_core::spoiler_norm::{contains_gated_spoiler, scrub_gated_spoiler, SPOILER_BOOK_5A_INDEX}` and retain pure-ASCII output sanitization.

### PT-G124-22-04 (Info) -- Escrow Ledger Audit (`ef-mtg-politics`)

- Location:
  - `crates/ef-mtg-politics/src/npc_escrow_and_consent_ledger.rs`
- Verification (PASS):
  - `can_enter_escrow` and `can_lock_ante_wager` unconditionally reject `StarterDeckProtected` and `LearnedGemDesignPermanent`.
  - `has_unanimous_consent` masks to `0x0F`, rejects empty party masks, and requires every party bit to be set.
  - Both Kani harnesses contain zero assumption escapes.
- Informational notes:
  - `propose_deal` permits `stake_units == 0` and does not spoiler-scrub `summary` via `ef_core::spoiler_norm`.
  - `settle_honored` and `record_breach` assume trusted single-host caller authority (add seat/host authentication at the network layer).
  - `compute_ledger_digest_64` duplicates FNV-1a 64-bit rather than reusing `ef_core::digest::fnv1a_64`.

### PT-G124-22-05 (Info) -- Library FoW & Partition Audit (`ef-library-scry-tutor-ux`)

- Location:
  - `crates/ef-library-scry-tutor-ux/src/commander_library_fow_and_tutor.rs`
- Verification (PASS):
  - `can_view_library_order` and `project_library_for_viewer` empty both `visible_library_ids` and `visible_decklist_ids` whenever `!is_owner && !decklists_visible`.
  - Both Kani harnesses contain zero assumption escapes.
- Informational notes:
  - `LibraryPartitionQueue::new` does not reject duplicate `card_id` values; callers should supply unique instance IDs so `set_zone` / `reorder_in_zone` target unambiguous entries.
  - Aggregate `library_count` and `decklist_count` remain visible under redaction (standard public game-state telemetry).
