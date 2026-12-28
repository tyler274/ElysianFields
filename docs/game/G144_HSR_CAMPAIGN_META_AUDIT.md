# G144 HSR Campaign and Meta-Progression Deep Audit

Scope: `ef-hsr-story-mode-campaign`, `ef-hsr-story-campaign-complete`, and
`ef-campaign-meta`.

## Findings and Targeted Fixes

1. **`ef-hsr-story-mode-campaign/src/save_state.rs` (`player_id` validation)**
   - Added `MAX_PLAYER_ID_BYTES = 128` and shared `validate_player_id` called by
     both `CampaignSaveState::new_default` and `CampaignSaveState::verify`.
   - Rejects empty/whitespace IDs, oversized UTF-8 payloads (`> 128` bytes), and
     any ASCII or Unicode control character (`char::is_control`), closing CRLF,
     NUL, ESC, and NEL spoofing paths on creation, JSON load, and profile import.

2. **`ef-hsr-story-mode-campaign/src/session.rs` (`lint_campaign_text`)**
   - Extended invisible/format character stripping to include `U+00AD` (soft
     hyphen), `U+061C` (Arabic letter mark), `U+180E` (Mongolian vowel
     separator), and `U+2060..=U+2065` (word joiner and invisible math
     operators), matching the full `U+2060..=U+2069` range.

3. **`ef-hsr-story-mode-campaign/src/catalog.rs` (`sanitize_hud_ascii`)**
   - Stripped `U+00AD`, `U+061C`, `U+180E`, `U+200B..=U+200F`,
     `U+202A..=U+202E`, `U+2060..=U+2069`, and `U+FEFF` cleanly instead of
     substituting visible hyphen placeholders via the fallback branch.

4. **`ef-campaign-meta/src/milestone_spoiler_and_starter_guard.rs`**
   - Made `0x180E` and `0x2061..=0x2065` explicit in `fold_confusable_ascii`'s
     invisible/format skip table alongside `0x2060` and `0x2066..=0x2069`.
   - Extended `has_bidi` reversal trigger in `chapter_contains_gated_spoiler`
     to include `0x061C` (ALM) and `0x200F` (RLM) alongside `0x202B`, `0x202E`,
     and `0x2067`.

5. **Non-blocking note**
   - `crates/ef-campaign-meta/src/save.rs` keeps a small inline `Fnv1a64`
     helper to avoid adding extra crate dependencies to `Cargo.toml`.
   - `crates/ef-hsr-story-campaign-complete/src/` already delegates gated
     alias scanning to `ef_core::spoiler_norm` and required zero source edits.

## Added QA Suites

- `crates/ef-hsr-story-mode-campaign/tests/g144_story_mode_campaign_audit_qa.rs`
- `crates/ef-hsr-story-campaign-complete/tests/g144_story_campaign_complete_audit_qa.rs`
- `crates/ef-campaign-meta/tests/g144_campaign_meta_audit_qa.rs`

## Verification

- `cargo fmt -p ef-hsr-story-mode-campaign -p ef-hsr-story-campaign-complete -p ef-campaign-meta -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-hsr-story-mode-campaign -p ef-hsr-story-campaign-complete -p ef-campaign-meta --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-hsr-story-mode-campaign -p ef-hsr-story-campaign-complete -p ef-campaign-meta --lib --tests`: PASS (117/117: `ef-campaign-meta` 29/29, `ef-hsr-story-campaign-complete` 43/43, `ef-hsr-story-mode-campaign` 45/45)
- `python3 scripts/check_wall.py`: PASS (3920 file(s) scanned, 0 violations)
- Clean-room and pure-ASCII scan: PASS (8 files, 0 violations)
