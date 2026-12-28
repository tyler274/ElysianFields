# HSR Story Campaign: Chapter Unlock & Firewall Bounds

Pure-integer guards for monotonic planetary chapter unlock ordering,
book-indexed spoiler firewall filtering, and idempotent bounded reward claims
in `crates/ef-hsr-story-mode-campaign/src/chapter_unlock_and_firewall_bounds.rs`.

## Components

- **Monotonic chapter unlocks (`chapter_is_unlocked_pure`, `try_mark_chapter_cleared_pure`)**:
  Reuses `CAMPAIGN_CHAPTER_COUNT` and `CAMPAIGN_CLEAR_VALID_MASK`. Chapter `0`
  starts unlocked; each subsequent chapter requires the prior chapter bit to be
  set, rejecting reserved bits and out-of-range indices fail-closed.
- **Spoiler firewall (`is_content_visible_for_book_pure`, `is_late_arc_alias_allowed_pure`, `filter_visible_entries_for_book`)**:
  Enforces `min_book <= current_book <= MAX_BOOK_INDEX` (`7`) and gates the
  restricted late-arc alias strictly to books `>= 6`. Zero literal gated tokens
  appear in code, tests, or documentation.
- **Idempotent reward claims (`try_claim_chapter_reward_pure`, `ChapterRewardClaimState`)**:
  Enforces cleared-before-claim, single-claim bitmask guards,
  `MAX_CHAPTER_REWARD_CREDITS = 10_000`, and overflow-checked credit totals.

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_spoiler_firewall_blocks_future_and_pre_5a`
- `proof_chapter_unlock_and_reward_claim_idempotent`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-hsr-story-mode-campaign -- --check`
- `cargo clippy -p ef-hsr-story-mode-campaign --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-hsr-story-mode-campaign --offline --locked -j 2`
- `cargo test -p ef-hsr-story-mode-campaign --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
