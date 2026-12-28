# Story Campaign Spoiler Firewall & Branch Bounds

Module: `crates/ef-story-campaign-ux/src/spoiler_firewall_and_branch_bounds.rs`

Pure-integer, zero-float, zero-`unsafe`, `wasm32`-clean chapter-indexed
spoiler firewall and deterministic story branch state.

## Guarantees

1. **Chapter-Indexed `min_book` / `valid_from` Firewall**:
   `is_story_entry_visible_pure` and `filter_lore_entries_at_cursor` hide all
   future books/chapters and fail closed if any visible pre-Book-5A entry leaks
   the obfuscated gated entity name (no literal gated token anywhere in source,
   tests, or docs).
2. **Deterministic Story Branch State**: `StoryBranchState` enforces monotonic
   cursor progression (`book 0..=7`, `chapter 0..=64`), unique choice IDs,
   bounded branch history (`<= 32`), and append-only flag bits (`0..64`).

## Formal Proof Harnesses

- `proof_story_cursor_never_leaks_future_chapters` (zero escapes)
- `proof_book_gate_blocks_all_pre_5a_spoilers` (zero escapes)
