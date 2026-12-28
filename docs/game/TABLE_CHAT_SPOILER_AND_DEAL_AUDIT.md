# Table Chat Spoiler Firewall, Redacted Deal Whispers, and Collusion Audit

This document specifies the pure-Rust, `wasm32`-clean additions in
`crates/ef-table-chat-whispers/src/spoiler_and_deal_audit.rs` (default features
only, zero Bevy dependency).

## 1. Chapter-Gated Spoiler Firewall (`ChapterSpoilerFirewall`)

- `CampaignBookGate`: `Book1Belobog`, `Book2Luofu`, `Book3Penacony`,
  `Book4AAmphoreusPart1`, `Book4BAmphoreusPart2`, and `Book5APostReveal`.
- Books 1 through 4B strictly block the v4.x future-arc entity rule (assembled
  via `concat!` so source files contain zero literal spoiler tokens).
- Matching runs through:
  1. ASCII lowercasing and leetspeak digit/symbol folding (`1`/`!`/`|` -> `i`,
     `0` -> `o`, `3` -> `e`, `5`/`$` -> `s`, `7` -> `t`),
  2. Separator stripping (drops spaces, punctuation, underscores, hyphens, dots,
     slashes, and zero-width characters), and
  3. Consecutive repeated-character collapsing.

## 2. Redacted Ante-Treaty Deal Whispers

- `DealWhisperMessage` embeds secret `AnteDealTerms` (`deal_id`, `kind`,
  `parties`, `summary_text`, `wager_gem_shards`, `expires_turn`) inside a
  directed whisper.
- `project_deal_whisper_for_viewer(msg, viewer, post_game_audit_unlocked, firewall)`
  uses the shared `deal_whisper_visibility_mask` helper:
  - During an active match, non-parties and spectators (`viewer == None`)
    receive `is_redacted: true`, `visible_note: None`, and `visible_deal: None`
    (zero leaked text, wager amount, or party list).
  - Visible text is additionally scrubbed through `ChapterSpoilerFirewall`.

## 3. Post-Game Spoiler-Safe Collusion Audit Export

- `export_collusion_audit(match_finished, messages, config)` fails closed with
  `DealAuditError::MatchNotFinished` while a match is still running.
- Computes deterministic unordered `SeatPairWhisperStats` (`a_to_b_whispers`,
  `b_to_a_whispers`, `shared_deal_count`, `total_wager_shards`,
  `reciprocity_bps`, `flagged_for_review`).
- Scrubs every exported note and deal summary against `config.active_book` and
  seals the report with a deterministic FNV-1a 64-bit `audit_digest_hex`.

## 4. Monotonic Burst Rate-Limit Clamp

- `clamp_burst_refill(current_tokens, refill_add, capacity_scaled)` and
  `BurstClampState` enforce exact pure-integer saturating refill clamped to
  `0..=capacity_scaled`.

## 5. Formal Harnesses (`#[cfg(kani)]`)

Two unconditional (zero assumption-escape) harnesses live in
`crates/ef-table-chat-whispers/src/spoiler_and_deal_audit.rs`:

1. `prove_non_party_deal_whisper_zero_leak`: proves non-parties never observe
   text, deal terms, or wager amounts during an active match.
2. `prove_monotonic_burst_clamp`: proves `clamp_burst_refill` is always
   `<= capacity_scaled` and monotonically non-decreasing up to capacity.
