//! Wave G141 QA integration tests for `ef-story-campaign-ux`.
//!
//! Covers five-world HSR story progression invariants, chapter-indexed spoiler
//! firewall gating across obfuscation variants, Commercial narrator fallback
//! UUID parity via `ef-hsr-sets`, zero-delay skip/outcome parity, and
//! deterministic serialized report digests.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_campaign_meta::{WorldArc, find_chapter};
use ef_hsr_sets::{
    HSR_SETS_COMMERCIAL_NARRATOR_UUID, resolve_card_narrator_fallback, validate_card_voice_fallback,
};
use ef_story_campaign_ux::{
    BOOK_5A_UNLOCK_INDEX, BossPhaseState, GuidanceLevel, MAX_CHAPTERS_PER_BOOK,
    MAX_STORY_BOOK_INDEX, MAX_STORY_BRANCH_DEPTH, PLAYER_SEAT_ID, SPOILER_REDACTED_MARKER,
    SpoilerFirewallError, StoryBranchState, StoryCampaignReport, StoryCursor,
    StoryEncounterSession, StoryLoreEntry, StorySpoilerGate, canonical_story_encounters,
    filter_lore_entries_at_cursor, is_line_spoiler_blocked_pure, is_story_entry_visible_pure,
    run_story_campaign_showcase, scrub_lore_line_at_cursor, text_contains_gated_name,
};

const COMMERCIAL_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

#[test]
fn five_world_story_progression_and_branch_cursor_invariants() {
    let encounters = canonical_story_encounters();
    assert_eq!(encounters.len(), 5);

    let expected_worlds = [
        WorldArc::HertaSpaceStation,
        WorldArc::JariloVI,
        WorldArc::XianzhouLuofu,
        WorldArc::Penacony,
        WorldArc::Amphoreus,
    ];
    let mut seen_encounter_ids = BTreeSet::new();
    let mut seen_chapter_ids = BTreeSet::new();
    let mut seen_boss_cards = BTreeSet::new();
    let mut seen_unlocks = BTreeSet::new();
    let mut prev_xp = 0u32;
    let mut prev_boss_life = 0i32;

    for (enc, expected_world) in encounters.iter().zip(expected_worlds) {
        assert_eq!(enc.world, expected_world);
        assert!(seen_encounter_ids.insert(enc.encounter_id.clone()));
        assert!(seen_chapter_ids.insert(enc.chapter_id.clone()));
        assert!(seen_boss_cards.insert(enc.boss_card_id.clone()));

        let chapter = find_chapter(&enc.chapter_id).expect("linked campaign chapter must exist");
        assert_eq!(chapter.world, expected_world);

        assert!(
            enc.xp_reward > prev_xp,
            "expected strictly increasing xp reward at {}",
            enc.encounter_id
        );
        assert!(
            enc.boss_starting_life >= prev_boss_life,
            "expected non-decreasing boss starting life at {}",
            enc.encounter_id
        );
        assert!(
            enc.boss_phase_trigger.hp_threshold > 0
                && enc.boss_phase_trigger.hp_threshold < enc.boss_starting_life
        );
        prev_xp = enc.xp_reward;
        prev_boss_life = enc.boss_starting_life;

        for unlock in &enc.card_unlocks {
            assert!(
                seen_unlocks.insert(unlock.clone()),
                "duplicate unlock card id {unlock}"
            );
        }
    }
    assert_eq!(seen_unlocks.len(), 15);

    let mut branch = StoryBranchState::new(0, 0).expect("root branch");
    for book in 0..=MAX_STORY_BOOK_INDEX {
        let ch = if book == MAX_STORY_BOOK_INDEX {
            MAX_CHAPTERS_PER_BOOK
        } else {
            book as u16
        };
        branch.advance_cursor(book, ch).expect("monotonic advance");
    }
    assert_eq!(branch.cursor.book_index, MAX_STORY_BOOK_INDEX);
    assert_eq!(branch.cursor.chapter_index, MAX_CHAPTERS_PER_BOOK);

    let mut capped = StoryBranchState::new(1, 1).expect("valid start");
    for idx in 0..MAX_STORY_BRANCH_DEPTH {
        let choice_id = u32::try_from(idx + 100).expect("fits u32");
        let flag_id = u8::try_from(idx).expect("fits u8");
        capped
            .record_branch_choice(choice_id, flag_id)
            .expect("within depth cap");
    }
    assert_eq!(
        capped.record_branch_choice(9999, 63),
        Err(SpoilerFirewallError::BranchDepthExceeded {
            max: MAX_STORY_BRANCH_DEPTH
        })
    );
    assert!(!capped.has_flag(63));
    assert!(capped.can_unlock_content(
        StorySpoilerGate {
            min_book: 1,
            valid_from_chapter: 1,
        },
        Some(0),
    ));
    assert!(!capped.can_unlock_content(
        StorySpoilerGate {
            min_book: 1,
            valid_from_chapter: 2,
        },
        Some(0),
    ));
    assert!(!capped.can_unlock_content(
        StorySpoilerGate {
            min_book: 1,
            valid_from_chapter: 1,
        },
        Some(63),
    ));
}

#[test]
fn chapter_indexed_spoiler_firewall_blocks_obfuscated_pre_5a_tokens() {
    assert_eq!(BOOK_5A_UNLOCK_INDEX, 5);

    assert!(!is_story_entry_visible_pure(4, 64, 5, 0));
    assert!(is_story_entry_visible_pure(5, 0, 5, 0));
    assert!(!is_story_entry_visible_pure(2, 9, 2, 10));
    assert!(is_story_entry_visible_pure(2, 10, 2, 10));
    assert!(is_line_spoiler_blocked_pure(0, true));
    assert!(is_line_spoiler_blocked_pure(BOOK_5A_UNLOCK_INDEX - 1, true));
    assert!(!is_line_spoiler_blocked_pure(BOOK_5A_UNLOCK_INDEX, true));
    assert!(!is_line_spoiler_blocked_pure(0, false));

    let plain = concat!("ni", "hilux");
    let leetspeak = concat!("n1", "h1", "lux");
    let zw_split = format!("{}\u{200B}{}", "ni", "hilux");
    let repeated = concat!("nnii", "hhiilluuxx");
    let fullwidth = "\u{FF2E}\u{FF29}\u{FF28}\u{FF29}\u{FF2C}\u{FF35}\u{FF38}";
    let bidi_rev = format!("\u{202E}{}\u{202C}", concat!("xul", "ihin"));

    for sample in [plain, leetspeak, &zw_split, repeated, fullwidth, &bidi_rev] {
        assert!(
            text_contains_gated_name(sample),
            "expected gated name detection on obfuscated sample"
        );
        let (scrubbed, redacted) = scrub_lore_line_at_cursor(BOOK_5A_UNLOCK_INDEX - 1, sample);
        assert!(redacted);
        assert_eq!(scrubbed, SPOILER_REDACTED_MARKER);
    }

    let entries = vec![
        StoryLoreEntry {
            entry_id: 1,
            gate: StorySpoilerGate {
                min_book: 0,
                valid_from_chapter: 0,
            },
            text: "Astral Express departs Herta Space Station.".to_owned(),
        },
        StoryLoreEntry {
            entry_id: 2,
            gate: StorySpoilerGate {
                min_book: 4,
                valid_from_chapter: 12,
            },
            text: format!("Restricted alias: {plain}"),
        },
        StoryLoreEntry {
            entry_id: 3,
            gate: StorySpoilerGate {
                min_book: BOOK_5A_UNLOCK_INDEX,
                valid_from_chapter: 0,
            },
            text: format!("Book 5A archive entry: {plain}"),
        },
    ];

    let before_leak = filter_lore_entries_at_cursor(
        StoryCursor {
            book_index: 4,
            chapter_index: 11,
        },
        &entries,
    )
    .expect("entry 2 not yet visible at 4.11");
    assert_eq!(before_leak.len(), 1);
    assert_eq!(before_leak[0].entry_id, 1);

    assert_eq!(
        filter_lore_entries_at_cursor(
            StoryCursor {
                book_index: 4,
                chapter_index: 12,
            },
            &entries,
        ),
        Err(SpoilerFirewallError::GatedEntityLeakBlocked {
            entry_id: 2,
            cursor_book: 4,
        })
    );

    let at_5a = filter_lore_entries_at_cursor(
        StoryCursor {
            book_index: BOOK_5A_UNLOCK_INDEX,
            chapter_index: 0,
        },
        &entries,
    )
    .expect("Book 5A unlocks gated entries");
    assert_eq!(at_5a.len(), 3);

    for enc in canonical_story_encounters() {
        for field in [
            enc.title.as_str(),
            enc.synopsis.as_str(),
            enc.boss_name.as_str(),
            enc.boss_phase_trigger.phase2_title.as_str(),
            enc.boss_phase_trigger.granted_ability_note.as_str(),
            enc.boss_phase_trigger.music_track_id.as_str(),
            enc.boss_phase_trigger.vfx_cutin_cue_id.as_str(),
        ] {
            assert!(
                !text_contains_gated_name(field),
                "encounter {} leaked gated token in field `{field}`",
                enc.encounter_id
            );
        }
    }
}

#[test]
fn commercial_narrator_fallback_uuid_holds_for_all_encounter_cards() {
    assert_eq!(HSR_SETS_COMMERCIAL_NARRATOR_UUID, COMMERCIAL_NARRATOR_UUID);
    assert_eq!(
        resolve_card_narrator_fallback(true, true),
        COMMERCIAL_NARRATOR_UUID
    );
    assert_eq!(
        resolve_card_narrator_fallback(false, false),
        COMMERCIAL_NARRATOR_UUID
    );

    for enc in canonical_story_encounters() {
        let boss_clone = validate_card_voice_fallback(
            &enc.boss_card_id,
            format!("{}:boss", enc.encounter_id),
            "",
            true,
        );
        assert!(boss_clone.preserves_canonical_fallback);
        assert_eq!(boss_clone.fallback_narrator_uuid, COMMERCIAL_NARRATOR_UUID);

        let boss_empty = validate_card_voice_fallback(
            &enc.boss_card_id,
            format!("{}:boss", enc.encounter_id),
            "   ",
            false,
        );
        assert!(boss_empty.preserves_canonical_fallback);
        assert_eq!(boss_empty.fallback_narrator_uuid, COMMERCIAL_NARRATOR_UUID);

        for unlock in &enc.card_unlocks {
            let check = validate_card_voice_fallback(
                unlock,
                format!("{}:unlock:{unlock}", enc.encounter_id),
                COMMERCIAL_NARRATOR_UUID,
                false,
            );
            assert!(check.preserves_canonical_fallback);
        }
    }

    let mismatched = validate_card_voice_fallback(
        "hss-007",
        "hss-act-00-doomsday-beast:boss",
        "non-canonical-voice-id",
        false,
    );
    assert!(!mismatched.preserves_canonical_fallback);
}

#[test]
fn zero_delay_skip_parity_across_guidance_and_phase_jumps() {
    let report = run_story_campaign_showcase();

    for (idx, enc) in canonical_story_encounters().into_iter().enumerate() {
        let seed = 0x5702_CAFE_0001u64.wrapping_add(idx as u64);

        let mut direct_session =
            StoryEncounterSession::start(enc.clone(), seed, enc.recommended_guidance)
                .expect("start direct session");
        let direct_outcome = direct_session
            .play_deterministic_showcase()
            .expect("direct showcase");
        assert_eq!(direct_outcome, report.outcomes[idx]);

        let mut expert_session =
            StoryEncounterSession::start(enc.clone(), seed, GuidanceLevel::ExpertOff)
                .expect("start expert session");
        let expert_outcome = expert_session
            .play_deterministic_showcase()
            .expect("expert showcase");
        assert_eq!(expert_outcome.winner, direct_outcome.winner);
        assert_eq!(expert_outcome.xp_awarded, direct_outcome.xp_awarded);
        assert_eq!(expert_outcome.cards_unlocked, direct_outcome.cards_unlocked);
        assert_eq!(
            expert_outcome.boss_phase2_triggered,
            direct_outcome.boss_phase2_triggered
        );
        assert_eq!(expert_outcome.phase2_events, direct_outcome.phase2_events);
        assert_eq!(
            expert_outcome.final_boss_life,
            direct_outcome.final_boss_life
        );
        assert_eq!(expert_outcome.tips_shown, 0);
        assert_eq!(expert_outcome.undo_offers_made, 0);

        let mut instant_kill =
            StoryEncounterSession::start(enc.clone(), seed, GuidanceLevel::ExpertOff)
                .expect("start instant-kill session");
        let ev_jump = instant_kill
            .apply_boss_damage(enc.boss_starting_life)
            .expect("instant lethal triggers Phase 2");
        assert_eq!(ev_jump.trigger_reason, "hp_threshold");
        assert_eq!(instant_kill.boss_phase(), BossPhaseState::Phase2Triggered);
        assert_eq!(instant_kill.boss_life(), 0);
        assert!(instant_kill.apply_boss_damage(100).is_none());

        let mut stepped = StoryEncounterSession::start(enc.clone(), seed, GuidanceLevel::ExpertOff)
            .expect("start stepped session");
        let to_threshold = enc
            .boss_starting_life
            .saturating_sub(enc.boss_phase_trigger.hp_threshold);
        let ev_step = stepped
            .apply_boss_damage(to_threshold)
            .expect("threshold hit triggers Phase 2");
        let _ = stepped.apply_boss_damage(stepped.boss_life());
        assert_eq!(ev_jump, ev_step);
        assert_eq!(
            instant_kill.finish_encounter(true).cards_unlocked,
            stepped.finish_encounter(true).cards_unlocked
        );
        assert_eq!(
            instant_kill.finish_encounter(true).xp_awarded,
            stepped.finish_encounter(true).xp_awarded
        );
        assert_eq!(instant_kill.finish_encounter(true).winner, PLAYER_SEAT_ID);
    }
}

#[test]
fn canonical_encounters_and_report_json_bytes_are_deterministic_and_ascii() {
    let enc_bytes_a =
        serde_json::to_vec(&canonical_story_encounters()).expect("serialize encounters a");
    let enc_bytes_b =
        serde_json::to_vec(&canonical_story_encounters()).expect("serialize encounters b");
    assert_eq!(enc_bytes_a, enc_bytes_b);
    assert!(enc_bytes_a.is_ascii());

    let report_a = run_story_campaign_showcase();
    let report_b = run_story_campaign_showcase();
    let json_a = serde_json::to_string(&report_a).expect("serialize report a");
    let json_b = serde_json::to_string(&report_b).expect("serialize report b");
    assert_eq!(json_a, json_b);
    assert!(json_a.is_ascii());
    assert!(!json_a.to_ascii_lowercase().contains(concat!("ni", "hilux")));

    let decoded: StoryCampaignReport =
        serde_json::from_str(&json_a).expect("round-trip story campaign report");
    assert_eq!(decoded, report_a);
}
