# G141 Sideboard & Table Chat QA (`ef-sideboard-bo3-ux`, `ef-table-chat-whispers`)

## Scope

Integration QA covering Best-of-3 sideboard swap conservation, timer auto-lock
bounds, duplicate-copy rejection, wishboard singleton enforcement, obfuscated
spoiler blocking, rate-limit `retry_after_ticks` guards, and private whisper /
alliance redaction (zero runtime or `Cargo.toml` / `Cargo.lock` edits).

## Verified Scenarios

### `crates/ef-sideboard-bo3-ux/tests/g141_sideboard_qa.rs`

1. **`bo3_swap_conservation_timer_lock_and_digest_determinism`**:
   - Enforces `main >= 60`, `side <= 15`, `main + side == registered_total`,
     and checked `u32` overflow safety (`validate_bo3_pool_counts_pure`).
   - Verifies `apply_bo3_swap_in_pure`, `apply_bo3_swap_out_pure`, and
     `apply_bo3_swap_pair_pure` preserve exact conservation and deterministic
     digests, while rejecting swaps exceeding source availability.
   - Verifies `SideboardTimerAuditState` rejects `0` and `> 120s`, locks
     cleanly on manual lock, and auto-locks on timeout (`u64::MAX` ticks).

2. **`sideboard_guide_rejects_excess_and_wishboard_preserves_singleton`**:
   - Rejects guides requesting more copies than exist in the sideboard
     (`TournamentClockError::InsufficientCopies`).
   - Applies balanced guides while conserving `main + side`.
   - Rejects wishboard swaps creating duplicate non-basics
     (`TournamentClockError::WishboardNotSingleton`).

### `crates/ef-table-chat-whispers/tests/g141_chat_whispers_qa.rs`

1. **`spoiler_firewall_and_normalizer_block_obfuscated_gated_tokens`**:
   - Blocks direct, zero-width (`U+200B`), leetspeak (`1`), separator, and
     spaced obfuscations of the gated v4.x entity token (constructed via
     `concat!` without embedding the literal token in source).
   - Confirms benign Commander banter passes without false positives.

2. **`private_whispers_are_strictly_redacted_and_zero_leak_holds`**:
   - Under `WhisperPrivacyMode::StrictHidden`, sender and recipient see both
     whisper and alliance entries while bystanders (`SEAT_2`, `SEAT_3`) and
     spectators see zero entries and pass `verify_no_leak`.
   - Rejects non-monotonic ticks (`TableChatError::NonMonotonicTick`).

3. **`token_bucket_retry_after_ticks_guards_zero_refill_and_window_bounds`**:
   - Returns `u64::MAX` without division-by-zero panic when `refill_tokens == 0`
     and `tokens_scaled < cost`.
   - Returns `0` without panicking when `window_ticks == 0` (since
     `cost_scaled() == 0`), while `RateLimitConfig::validate` rejects the
     config and `available_whole_tokens` returns `0`.
   - Returns a positive wait under normal refill.

## Observations

- No blocking bugs were discovered during QA expansion.
- Non-blocking note: bypassing `RateLimitConfig::validate` with
  `window_ticks == 0` yields `available_whole_tokens == 0` and
  `retry_after_ticks == 0` because `cost_scaled()` is `0`. Normal callers
  cannot reach this state because `TableChatLog::new` calls `config.validate()`.
