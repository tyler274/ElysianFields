# G140.526 Audit Report: `ef-table-chat-whispers`

## Scope

Deep code, logic, security, and clean-room audit of `crates/ef-table-chat-whispers`:
- All 10 source files under `src/` inspected (`lib.rs`, `error.rs`, `types.rs`,
  `firewall.rs`, `rate_limit.rs`, `log.rs`, `showcase.rs`,
  `spoiler_and_deal_audit.rs`, `whisper_guard.rs`, `bevy_plugin.rs`).
- All 4 existing zero-escape Kani harnesses left intact.
- Pure-Rust, `#![forbid(unsafe_code)]`, default features only.

## Findings and Fixes

1. **HIGH - Unicode confusable and leetspeak bypass in `SpoilerFirewall`**
   (`src/firewall.rs`, `src/spoiler_and_deal_audit.rs`):
   - `SpoilerFirewall::check` previously used an ASCII-only `normalize_for_scan`,
     allowing fullwidth/Cyrillic/Greek confusables and punctuation leetspeak
     (`!`, `|`, `$`) to bypass `TableChatLog` spoiler filtering.
   - Fix: updated `normalize_for_scan` to fold `!`/`|` -> `i`, `$` -> `s` and
     delegate to `ef_core::spoiler_norm::normalize_spoiler_scan_key`; re-normalized
     rules during `check`; made `spoiler_and_deal_audit::normalize_obfuscated_text`
     delegate to `normalize_for_scan` to avoid duplication.

2. **HIGH - Division-by-zero panic in `TokenBucket::retry_after_ticks`**
   (`src/rate_limit.rs`):
   - `deficit.div_ceil(config.refill_tokens)` panicked if `refill_tokens == 0`
     (via direct call or tampered deserialized config).
   - Fix: return `u64::MAX` when `tokens_scaled < cost` and `refill_tokens == 0`.

3. **MEDIUM - Unbounded JSON deserialization**
   (`src/types.rs`, `src/log.rs`, `src/lib.rs`):
   - Added and re-exported `MAX_CHAT_JSON_BYTES = 1024 * 1024` (1 MiB) and
     enforced it before `serde_json::from_str` in both `TableChatLog::from_json`
     and `ProjectedFeed::from_json`.

4. **LOW - Pure-ASCII source compliance and trimmed replication text**
   (`src/types.rs`, `src/bevy_plugin.rs`):
   - Replaced the U+2014 em-dash in `QuickCallout::HoldPriority::default_text`
     with ASCII `-`.
   - Escaped `'\\u{2014}'` in `bevy_plugin::format_projected_entry` so all 10
     source files are 100% pure ASCII.
   - Passed `send_text.trim()` to `queue_replication_for_latest` so replicated
     entries match the trimmed body stored in `TableChatLog`.

## Verification

- Regression tests added in `tests/g140_table_chat_whispers_audit_tests.rs`.
- Offline gates executed via `nix develop --offline . --no-write-lock-file`:
  `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`,
  `scripts/check_wall.py`, `scripts/audit_dry_duplication.py`, and clean-room
  ASCII/path/attribution scan.
