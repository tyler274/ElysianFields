//! Integration QA tests for `ef-story-campaign-ux`.
//!
//! Covers story branch bounds and choice depth caps, chapter-indexed spoiler
//! firewall checks (with runtime-synthesized gated tokens), Stelle canonical
//! protagonist checks, single-fire Boss Phase 2 transitions, and deterministic
//! showcase serialization.
#![forbid(unsafe_code)]

use ef_story_campaign_ux::{
    BOOK_5A_UNLOCK_INDEX, BossPhaseState, GuidanceLevel, MAX_CHAPTERS_PER_BOOK,
    MAX_STORY_BOOK_INDEX, MAX_STORY_BRANCH_DEPTH, PLAYER_SEAT_ID, SPOILER_REDACTED_MARKER,
    STORY_SPOILER_KANI_HARNESS_COUNT, SpoilerFirewallError, StoryBranchState, StoryCampaignError,
    StoryCampaignReport, StoryCursor, StoryEncounterSession, StoryLoreEntry, StorySpoilerGate,
    canonical_story_encounters, filter_lore_entries_at_cursor, run_story_campaign_showcase,
    scrub_lore_line_at_cursor, text_contains_gated_name,
};

fn synthesized_gated_token() -> String {
    String::from_utf8(vec![0x6e, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78]).expect("ascii")
}

#[test]
fn story_branch_bounds_progression_and_choice_depth_cap() {
    assert_eq!(STORY_SPOILER_KANI_HARNESS_COUNT, 2);

    assert_eq!(
        StoryBranchState::new(MAX_STORY_BOOK_INDEX + 1, 0),
        Err(SpoilerFirewallError::InvalidBookIndex {
            book_index: MAX_STORY_BOOK_INDEX + 1
        })
    );
    assert_eq!(
        StoryBranchState::new(0, MAX_CHAPTERS_PER_BOOK + 1),
        Err(SpoilerFirewallError::InvalidChapterIndex {
            chapter_index: MAX_CHAPTERS_PER_BOOK + 1
        })
    );

    let mut branch = StoryBranchState::new(0, 0).expect("valid root");
    assert!(!branch.has_flag(0));
    assert!(!branch.has_flag(64));
    assert_eq!(
        branch.advance_cursor(MAX_STORY_BOOK_INDEX + 1, 0),
        Err(SpoilerFirewallError::InvalidBookIndex {
            book_index: MAX_STORY_BOOK_INDEX + 1
        })
    );
    assert_eq!(
        branch.advance_cursor(0, MAX_CHAPTERS_PER_BOOK + 1),
        Err(SpoilerFirewallError::InvalidChapterIndex {
            chapter_index: MAX_CHAPTERS_PER_BOOK + 1
        })
    );

    for i in 0..MAX_STORY_BRANCH_DEPTH {
        let cid = u32::try_from(i + 1).expect("fits u32");
        let flag = u8::try_from(i).expect("fits u8");
        branch
            .record_branch_choice(cid, flag)
            .expect("record choice");
        assert!(branch.has_flag(flag));
    }
    assert_eq!(branch.choice_history.len(), MAX_STORY_BRANCH_DEPTH);
    assert_eq!(
        branch.record_branch_choice(999, 63),
        Err(SpoilerFirewallError::BranchDepthExceeded {
            max: MAX_STORY_BRANCH_DEPTH
        })
    );

    branch.advance_cursor(3, 12).expect("forward");
    assert!(branch.can_unlock_content(
        StorySpoilerGate {
            min_book: 3,
            valid_from_chapter: 12
        },
        None
    ));
    assert!(!branch.can_unlock_content(
        StorySpoilerGate {
            min_book: 3,
            valid_from_chapter: 13
        },
        None
    ));

    let json = serde_json::to_string(&branch).expect("serialize branch");
    assert!(json.is_ascii());
    let back: StoryBranchState = serde_json::from_str(&json).expect("deserialize branch");
    assert_eq!(back, branch);

    for err in [
        SpoilerFirewallError::InvalidBookIndex { book_index: 9 },
        SpoilerFirewallError::InvalidChapterIndex { chapter_index: 99 },
        SpoilerFirewallError::CursorRegression {
            from_book: 2,
            from_ch: 3,
            to_book: 1,
            to_ch: 1,
        },
        SpoilerFirewallError::GatedEntityLeakBlocked {
            entry_id: 1,
            cursor_book: 3,
        },
        SpoilerFirewallError::BranchDepthExceeded {
            max: MAX_STORY_BRANCH_DEPTH,
        },
        SpoilerFirewallError::FlagOutOfRange { flag_id: 64 },
        SpoilerFirewallError::DuplicateChoiceId { choice_id: 7 },
    ] {
        let msg = err.to_string();
        assert!(!msg.is_empty() && msg.is_ascii());
    }
}

#[test]
fn spoiler_firewall_scrubs_pre_5a_confusables_and_preserves_stelle_canon() {
    let encounters = canonical_story_encounters();
    assert_eq!(encounters.len(), 5);
    assert!(encounters[0].synopsis.contains("Stelle"));

    for enc in &encounters {
        assert!(!text_contains_gated_name(&enc.title));
        assert!(!text_contains_gated_name(&enc.synopsis));
        assert!(!text_contains_gated_name(&enc.boss_name));
        assert!(!text_contains_gated_name(
            &enc.boss_phase_trigger.phase2_title
        ));
    }

    // Verify canonical protagonist display name is stamped onto PLAYER_SEAT_ID.
    let session =
        StoryEncounterSession::start(encounters[0].clone(), 42, GuidanceLevel::FullHandHolding)
            .expect("start session");
    let transcript = session.controller().transcript();
    assert_eq!(
        transcript
            .display_names
            .get(&PLAYER_SEAT_ID)
            .map(String::as_str),
        Some("Stelle, Trailblazer")
    );

    // Out-of-bounds cursors fail closed.
    assert_eq!(
        filter_lore_entries_at_cursor(
            StoryCursor {
                book_index: MAX_STORY_BOOK_INDEX + 1,
                chapter_index: 0,
            },
            &[]
        ),
        Err(SpoilerFirewallError::InvalidBookIndex {
            book_index: MAX_STORY_BOOK_INDEX + 1
        })
    );
    assert_eq!(
        filter_lore_entries_at_cursor(
            StoryCursor {
                book_index: 0,
                chapter_index: MAX_CHAPTERS_PER_BOOK + 1,
            },
            &[]
        ),
        Err(SpoilerFirewallError::InvalidChapterIndex {
            chapter_index: MAX_CHAPTERS_PER_BOOK + 1
        })
    );

    let gated = synthesized_gated_token();
    let entries = vec![StoryLoreEntry {
        entry_id: 7,
        gate: StorySpoilerGate {
            min_book: 1,
            valid_from_chapter: 1,
        },
        text: format!("Mention of {gated}"),
    }];
    assert_eq!(
        filter_lore_entries_at_cursor(
            StoryCursor {
                book_index: BOOK_5A_UNLOCK_INDEX - 1,
                chapter_index: 1,
            },
            &entries
        ),
        Err(SpoilerFirewallError::GatedEntityLeakBlocked {
            entry_id: 7,
            cursor_book: BOOK_5A_UNLOCK_INDEX - 1,
        })
    );

    let (scrubbed, redacted) = scrub_lore_line_at_cursor(BOOK_5A_UNLOCK_INDEX - 1, &gated);
    assert!(redacted);
    assert_eq!(scrubbed, SPOILER_REDACTED_MARKER);

    let (allowed, redacted_5a) =
        scrub_lore_line_at_cursor(BOOK_5A_UNLOCK_INDEX, "Safe \u{2014} text");
    assert!(!redacted_5a);
    assert!(allowed.is_ascii());
}

#[test]
fn boss_phase2_single_fire_and_loss_xp_scaling_hold() {
    assert!(matches!(
        StoryEncounterSession::start_by_id("unknown-enc", 1, GuidanceLevel::ContextualTips),
        Err(StoryCampaignError::UnknownEncounter { .. })
    ));

    let enc = canonical_story_encounters().remove(0);
    let expected_win_xp = enc.xp_reward;
    let expected_loss_xp = enc.xp_reward / 4;
    let threshold = enc.boss_phase_trigger.hp_threshold;
    let turn_limit = enc.boss_phase_trigger.turn_threshold.expect("turn limit");

    let mut session =
        StoryEncounterSession::start(enc, 77, GuidanceLevel::ContextualTips).expect("start");
    assert_eq!(session.boss_phase(), BossPhaseState::Phase1);
    assert!(session.phase2_events().is_empty());

    // Below turn limit and above HP threshold: no trigger.
    assert!(
        session
            .evaluate_boss_phase_transition(threshold + 1, turn_limit - 1)
            .is_none()
    );
    // Turn threshold fires Phase 2 exactly once.
    let ev = session
        .evaluate_boss_phase_transition(threshold + 1, turn_limit)
        .expect("turn trigger fires");
    assert_eq!(ev.trigger_reason, "turn_threshold");
    assert_eq!(session.boss_phase(), BossPhaseState::Phase2Triggered);
    assert!(
        session
            .evaluate_boss_phase_transition(0, turn_limit + 5)
            .is_none()
    );
    assert_eq!(session.phase2_events().len(), 1);

    let loss = session.finish_encounter(false);
    assert!(!loss.player_won);
    assert_eq!(loss.xp_awarded, expected_loss_xp);
    assert!(loss.cards_unlocked.is_empty());

    let win = session.finish_encounter(true);
    assert!(win.player_won);
    assert_eq!(win.xp_awarded, expected_win_xp);
    assert!(!win.cards_unlocked.is_empty());
}

#[test]
fn story_campaign_showcase_and_json_roundtrip_are_deterministic() {
    let r1 = run_story_campaign_showcase();
    let r2 = run_story_campaign_showcase();
    assert_eq!(r1, r2);
    assert_eq!(r1.encounters_completed, 5);
    assert_eq!(r1.worlds_covered.len(), 5);
    assert_eq!(r1.boss_phase2_triggers, 5);
    assert!(r1.total_xp_awarded > 0);
    assert!(r1.total_cards_unlocked > 0);

    let json = serde_json::to_string_pretty(&r1).expect("serialize showcase");
    assert!(json.is_ascii());
    let decoded: StoryCampaignReport = serde_json::from_str(&json).expect("deserialize showcase");
    assert_eq!(decoded, r1);
}
