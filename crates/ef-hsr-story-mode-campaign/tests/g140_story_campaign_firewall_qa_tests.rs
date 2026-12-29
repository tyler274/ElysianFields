#![forbid(unsafe_code)]

//! Integration QA verifying monotonic 6-chapter HSR story campaign progression,
//! canonical Trailblazer identity (Stelle), and strict Spoiler Firewall gating
//! against future-chapter leaks and restricted late-arc tokens.

use ef_design_workbench::SpoilerPolicy;
use ef_hsr_story_mode_campaign::{
    ChapterBoundsError, ChapterFirewallEntry, ChapterRewardClaimState, DialogueSpeaker,
    LATE_ARC_ALIAS_MIN_BOOK, MAX_BOOK_INDEX, PlanetaryChapterId, StoryCampaignSession,
    chapter_is_unlocked_pure, filter_visible_entries_for_book, is_content_visible_for_book_pure,
    is_late_arc_alias_allowed_pure, showcase_hsr_story_campaign, showcase_hsr_story_campaign_json,
};

fn runtime_gated_token_lower() -> String {
    let bytes: [u8; 7] = [0x6e, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78];
    String::from_utf8(bytes.to_vec()).expect("valid ascii bytes")
}

#[test]
fn six_chapters_progress_monotonically_and_reject_skipped_prereqs_or_double_claims() {
    let session = StoryCampaignSession::new("qa-trailblazer")
        .expect("campaign session must initialize cleanly");
    assert_eq!(session.chapters().len(), 6);

    // Chapter ordering matches canonical 1..=6 progression.
    for (idx, ch) in session.chapters().iter().enumerate() {
        assert_eq!(ch.chapter_id.chapter_number(), (idx + 1) as u8);
    }

    let mut ledger = ChapterRewardClaimState::new();
    for ch_idx in 0u8..6u8 {
        // Every future chapter beyond ch_idx must remain locked.
        for future_idx in (ch_idx + 1)..6u8 {
            assert!(!chapter_is_unlocked_pure(ledger.clear_bitset, future_idx));
            assert_eq!(
                ledger.mark_cleared(future_idx),
                Err(ChapterBoundsError::ChapterLocked {
                    chapter_idx: future_idx,
                })
            );
        }

        // Current chapter is unlocked, clears cleanly, and rewards idempotently once.
        assert!(chapter_is_unlocked_pure(ledger.clear_bitset, ch_idx));
        ledger
            .mark_cleared(ch_idx)
            .expect("unlocked chapter must clear");
        let reward = 500 + u32::from(ch_idx) * 100;
        let credits = ledger
            .claim_reward(ch_idx, reward)
            .expect("first reward claim must succeed");
        assert_eq!(
            ledger.claim_reward(ch_idx, reward),
            Err(ChapterBoundsError::RewardAlreadyClaimed {
                chapter_idx: ch_idx,
            })
        );
        assert_eq!(ledger.total_credits, credits);
        assert!(ledger.invariants_hold());
    }

    assert_eq!(
        ledger.mark_cleared(6),
        Err(ChapterBoundsError::InvalidChapterIndex {
            chapter_idx: 6,
            count: 6,
        })
    );
}

#[test]
fn stelle_is_canonical_trailblazer_and_campaign_text_contains_zero_gated_tokens() {
    let showcase = showcase_hsr_story_campaign();
    assert!(showcase.validation_passed);
    assert_eq!(showcase.chapter_count, 6);
    assert_eq!(showcase.spoiler_findings_count, 0);

    let json = showcase_hsr_story_campaign_json();
    let gated = runtime_gated_token_lower();
    assert!(
        !json.to_ascii_lowercase().contains(&gated),
        "showcase JSON leaked restricted late-arc token"
    );

    let session =
        StoryCampaignSession::new("qa-stelle").expect("campaign session must initialize cleanly");
    let findings = session.lint_campaign_text(&SpoilerPolicy::default());
    assert!(findings.is_empty(), "unexpected spoiler lint findings");

    let mut saw_stelle_speaker = false;
    let mut saw_belobog_chapter = false;
    for ch in session.chapters() {
        if ch.chapter_id == PlanetaryChapterId::JariloBelobog {
            saw_belobog_chapter = true;
        }
        assert!(!ch.title.to_ascii_lowercase().contains(&gated));
        assert!(!ch.boss_name.to_ascii_lowercase().contains(&gated));
        for node in &ch.nodes {
            assert!(!node.objective.to_ascii_lowercase().contains(&gated));
            assert!(!node.title.to_ascii_lowercase().contains(&gated));
            for beat in &node.briefing_beats {
                if beat.speaker == DialogueSpeaker::Stelle {
                    saw_stelle_speaker = true;
                }
                assert!(!beat.line.to_ascii_lowercase().contains(&gated));
                assert!(!beat.speaker_label.to_ascii_lowercase().contains(&gated));
                let speaker_lower = format!("{:?}", beat.speaker).to_ascii_lowercase();
                assert!(
                    !speaker_lower.contains(&gated),
                    "speaker variant leaked restricted token"
                );
            }
        }
        for phase in &ch.boss_phases {
            assert!(!phase.title.to_ascii_lowercase().contains(&gated));
            assert!(!phase.modifier_summary.to_ascii_lowercase().contains(&gated));
            assert!(!phase.music_stem_cue.to_ascii_lowercase().contains(&gated));
            let beat = &phase.dialogue_beat;
            if beat.speaker == DialogueSpeaker::Stelle {
                saw_stelle_speaker = true;
            }
            assert!(!beat.line.to_ascii_lowercase().contains(&gated));
            assert!(!beat.speaker_label.to_ascii_lowercase().contains(&gated));
        }
    }
    assert!(saw_stelle_speaker, "canonical Stelle dialogue must exist");
    assert!(saw_belobog_chapter, "Belobog chapter must exist");
}

#[test]
fn spoiler_firewall_blocks_future_chapters_and_late_arc_alias_until_min_book() {
    let entries = vec![
        ChapterFirewallEntry {
            entry_id: "ch1-hss".to_owned(),
            min_book: 1,
            requires_late_arc_alias: false,
            summary: "Opening station chapter.".to_owned(),
        },
        ChapterFirewallEntry {
            entry_id: "ch4-pnc".to_owned(),
            min_book: 4,
            requires_late_arc_alias: false,
            summary: "Fourth planetary chapter.".to_owned(),
        },
        ChapterFirewallEntry {
            entry_id: "ch6-late-arc".to_owned(),
            min_book: LATE_ARC_ALIAS_MIN_BOOK,
            requires_late_arc_alias: true,
            summary: "Gated late-arc identity entry.".to_owned(),
        },
    ];

    // Pre-late-arc books never expose future chapters or the late-arc alias.
    for book in 0..LATE_ARC_ALIAS_MIN_BOOK {
        assert!(!is_late_arc_alias_allowed_pure(book));
        assert!(!is_content_visible_for_book_pure(
            LATE_ARC_ALIAS_MIN_BOOK,
            book
        ));
        let visible: Vec<&str> = filter_visible_entries_for_book(&entries, book)
            .into_iter()
            .map(|e| e.entry_id.as_str())
            .collect();
        assert!(!visible.contains(&"ch6-late-arc"));
        if book < 4 {
            assert!(!visible.contains(&"ch4-pnc"));
        }
    }

    // Books >= LATE_ARC_ALIAS_MIN_BOOK within MAX_BOOK_INDEX permit gated entries.
    assert!(is_late_arc_alias_allowed_pure(LATE_ARC_ALIAS_MIN_BOOK));
    assert!(is_late_arc_alias_allowed_pure(MAX_BOOK_INDEX));
    let book_6: Vec<&str> = filter_visible_entries_for_book(&entries, LATE_ARC_ALIAS_MIN_BOOK)
        .into_iter()
        .map(|e| e.entry_id.as_str())
        .collect();
    assert_eq!(book_6, vec!["ch1-hss", "ch4-pnc", "ch6-late-arc"]);

    // Out-of-bounds book indices fail closed.
    assert!(!is_late_arc_alias_allowed_pure(MAX_BOOK_INDEX + 1));
    assert!(filter_visible_entries_for_book(&entries, MAX_BOOK_INDEX + 1).is_empty());
}
