# G140 Six-Chapter HSR Story Campaign and Spoiler Firewall QA

Integration QA suite added at
`crates/ef-hsr-story-mode-campaign/tests/g140_story_campaign_firewall_qa_tests.rs`
exercising `ef-hsr-story-mode-campaign` public APIs.

## Verified Invariants

1. **Monotonic Six-Chapter Progression**:
   - Verifies chapter numbering `1..=6` across all 6 planetary chapters.
   - Proves future chapters stay locked until every prerequisite is cleared,
     out-of-order clears fail with `ChapterBoundsError::ChapterLocked`, and
     chapter reward claims succeed exactly once (`RewardAlreadyClaimed` on
     duplicates) with `invariants_hold() == true`.
2. **Canonical Protagonist & Zero Restricted-Token Leaks**:
   - Confirms `DialogueSpeaker::Stelle` is present as canonical Trailblazer
     dialogue across the campaign.
   - Runs `showcase_hsr_story_campaign()`, `lint_campaign_text()`, and a full
     scan of titles, briefings, dialogue lines, speaker labels, boss phases,
     and showcase JSON against the gated late-arc token (constructed purely at
     runtime from ASCII hex bytes; never written literally in source or docs).
3. **Book-Indexed Spoiler Firewall**:
   - Verifies `filter_visible_entries_for_book` and
     `is_late_arc_alias_allowed_pure` block future chapters and gated late-arc
     entries before `LATE_ARC_ALIAS_MIN_BOOK` and fail closed above
     `MAX_BOOK_INDEX`.
