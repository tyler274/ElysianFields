//! G144.27 QA audit suite for `ef-hsr-story-campaign-complete`:
//! - Full catalog Spoiler Firewall audit across all early volumes and planar cards
//! - Obfuscated alias rejection (zero-width, soft hyphen, MVS, word joiner, bidi RLO, fullwidth)
//! - Deterministic Book 1 -> 5B completion, boss-gate enforcement, replay non-duplication, reset
//! - Future-book planar card access gating

#![forbid(unsafe_code)]

use ef_hsr_story_campaign_complete::{
    CampaignCompleteError, CampaignProgressionState, LATE_V4_FORBIDDEN_ALIAS_HASH,
    build_campaign_catalog, check_card_access_for_book, contains_forbidden_token_hash,
    sanitize_stage_caption_for_book, text_passes_stage_spoiler_firewall,
};

#[test]
fn firewall_blocks_obfuscated_and_bidi_aliases_before_book_5a() {
    let plain = concat!("ni", "hi", "lux");
    let reversed = concat!("xu", "li", "hi", "n");
    let samples = [
        plain.to_owned(),
        "n\u{00AD}i\u{200B}h\u{180E}i\u{2060}l\u{FEFF}ux".to_owned(),
        format!("prefix \u{202E}{reversed}\u{202C} suffix"),
        "\u{FF4E}\u{FF49}\u{FF48}\u{FF49}\u{FF4C}\u{FF55}\u{FF58}".to_owned(),
        format!("{plain} dossier"),
    ];

    for sample in &samples {
        assert!(
            contains_forbidden_token_hash(sample, &[LATE_V4_FORBIDDEN_ALIAS_HASH]),
            "hash gate missed obfuscated alias"
        );
        for book in 0..=4 {
            assert!(
                !text_passes_stage_spoiler_firewall(book, sample),
                "stage firewall missed book {book}"
            );
            let scrubbed = sanitize_stage_caption_for_book(book, sample);
            assert_eq!(scrubbed, "[redacted: future-arc alias gated]");
        }
        assert!(text_passes_stage_spoiler_firewall(5, sample));
        assert_eq!(sanitize_stage_caption_for_book(5, sample), *sample);
    }

    let safe_line = "The Astral Express glides past the Jarilo-VI frost line.";
    for book in 1..=5 {
        assert!(text_passes_stage_spoiler_firewall(book, safe_line));
        assert_eq!(sanitize_stage_caption_for_book(book, safe_line), safe_line);
    }
}

#[test]
fn full_catalog_firewall_and_card_access_gate_hold() {
    let catalog = build_campaign_catalog().expect("catalog builds");
    let state = CampaignProgressionState::new_book_one(&catalog).expect("book 1 state");
    let audit = state
        .audit_full_campaign_firewall(&catalog, &[])
        .expect("full firewall audit ok");
    assert!(audit.passed);
    assert_eq!(audit.violations, 0);
    assert!(audit.early_volumes_checked > 0);
    assert!(audit.early_cards_checked > 0);

    assert!(matches!(
        check_card_access_for_book(&catalog, "nonexistent-card-id", 5),
        Err(CampaignCompleteError::UnknownCard { .. })
    ));

    let future_card = catalog
        .cards
        .iter()
        .find(|card| card.spoiler_book_gate > 1)
        .expect("at least one gated future card");
    assert!(matches!(
        check_card_access_for_book(&catalog, &future_card.card_id, 1),
        Err(CampaignCompleteError::SpoilerCardLocked { .. })
    ));
    assert!(
        check_card_access_for_book(
            &catalog,
            &future_card.card_id,
            future_card.spoiler_book_gate
        )
        .is_ok()
    );
}

#[test]
fn progression_enforces_boss_gates_replay_non_duplication_and_atomic_reset() {
    let catalog = build_campaign_catalog().expect("catalog builds");
    let mut state = CampaignProgressionState::new_book_one(&catalog).expect("book 1");

    // Boss act of Book 1 must fail closed before prior acts are cleared.
    assert!(matches!(
        state.complete_act(&catalog, "book-01-act-05"),
        Err(CampaignCompleteError::BossGateLocked { .. })
    ));
    assert!(matches!(
        state.replay_act(&catalog, "book-01-act-01"),
        Err(CampaignCompleteError::ActNotCompletedForReplay { .. })
    ));

    let completed = CampaignProgressionState::complete_all_acts_deterministically(&catalog)
        .expect("full playthrough completes");
    assert_eq!(completed.completed_volumes.len(), catalog.volumes.len());
    assert_eq!(completed.max_unlocked_book, 5);
    assert_eq!(completed.unlocked_card_ids.len(), catalog.cards.len());

    let xp_before_replay = completed.total_xp_awarded;
    let mut replayed = completed;
    let r1 = replayed
        .replay_act(&catalog, "book-01-act-05")
        .expect("replay 1 ok");
    let r2 = replayed
        .replay_act(&catalog, "book-01-act-05")
        .expect("replay 2 ok");
    assert_eq!((r1, r2), (1, 2));
    assert_eq!(replayed.total_xp_awarded, xp_before_replay);
    assert_eq!(replayed.total_replays, 2);

    replayed.reset_to_book_one(&catalog).expect("reset ok");
    assert_eq!(replayed.max_unlocked_book, 1);
    assert_eq!(replayed.total_xp_awarded, 0);
    assert_eq!(replayed.total_replays, 0);
    assert!(replayed.completed_volumes.is_empty());
    assert!(replayed.completed_acts.is_empty());
}
