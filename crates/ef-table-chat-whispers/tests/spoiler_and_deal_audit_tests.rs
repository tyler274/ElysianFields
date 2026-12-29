//! Integration tests for chapter spoiler firewall, redacted Ante-treaty deal whispers,
//! post-game spoiler-safe collusion audit export, and monotonic burst rate-limit clamping.

use std::collections::BTreeSet;

use ef_table_chat_whispers::{
    AnteDealKind, AnteDealTerms, BurstClampState, CampaignBookGate, ChapterSpoilerFirewall,
    CollusionAuditConfig, DealAuditError, DealWhisperMessage, SEAT_0, SEAT_1, SEAT_2, SEAT_3,
    clamp_burst_refill, export_collusion_audit, project_deal_whisper_for_viewer,
};

fn make_deal_whisper(
    msg_id: u64,
    from: ef_table_chat_whispers::SeatId,
    to: ef_table_chat_whispers::SeatId,
    note_text: &str,
    summary_text: &str,
    wager: u32,
) -> DealWhisperMessage {
    let mut recipients = BTreeSet::new();
    recipients.insert(to);
    let mut parties = BTreeSet::new();
    parties.insert(from);
    parties.insert(to);
    DealWhisperMessage {
        msg_id,
        tick: msg_id * 5,
        from,
        recipients,
        note_text: note_text.to_owned(),
        embedded_deal: AnteDealTerms {
            deal_id: 900 + msg_id,
            kind: AnteDealKind::AnteStakeEscrow,
            parties,
            summary_text: summary_text.to_owned(),
            wager_gem_shards: wager,
            expires_turn: 8,
        },
    }
}

#[test]
fn spoiler_firewall_blocks_obfuscated_v4_term_in_books_1_to_4b_and_allows_book_5a() {
    let blocked_books = [
        CampaignBookGate::Book1Belobog,
        CampaignBookGate::Book2Luofu,
        CampaignBookGate::Book3Penacony,
        CampaignBookGate::Book4AAmphoreusPart1,
        CampaignBookGate::Book4BAmphoreusPart2,
    ];
    let p_a = concat!("ni", "hi");
    let p_b = "lux";
    let obfuscations = [
        format!("{p_a}{p_b}"),
        "n-i-h-i-l-u-x".to_owned(),
        "n . i _ h   i / l u x".to_owned(),
        "n1h1lux".to_owned(),
        "nniiihhhiilluuxx".to_owned(),
    ];

    for book in blocked_books {
        let fw = ChapterSpoilerFirewall::for_book(book);
        for sample in &obfuscations {
            assert!(
                matches!(fw.check(sample), Err(DealAuditError::SpoilerBlocked { .. })),
                "book {book:?} failed to block obfuscation"
            );
        }
        assert!(
            fw.check("Let us form a truce against the archenemy.")
                .is_ok()
        );
    }

    let post_fw = ChapterSpoilerFirewall::for_book(CampaignBookGate::Book5APostReveal);
    assert!(post_fw.check(&format!("{p_a}{p_b}")).is_ok());
}

#[test]
fn deal_whisper_redacts_non_parties_and_spectators_completely() {
    let fw = ChapterSpoilerFirewall::for_book(CampaignBookGate::Book2Luofu);
    let msg = make_deal_whisper(
        1,
        SEAT_0,
        SEAT_1,
        "SECRET_ALPHA_NOTE hold counterspell",
        "SECRET_TREATY_ESCROW truce until turn 8",
        250,
    );

    // Sender and recipient see full note & treaty terms.
    for party in [SEAT_0, SEAT_1] {
        let view = project_deal_whisper_for_viewer(&msg, Some(party), false, &fw);
        assert!(!view.is_redacted);
        assert!(view.exposes_substring("SECRET_ALPHA_NOTE"));
        assert!(view.exposes_substring("SECRET_TREATY_ESCROW"));
        assert_eq!(view.visible_deal.unwrap().wager_gem_shards, 250);
    }

    // Non-parties and spectators see ZERO text, deal terms, or wager metadata.
    for viewer in [Some(SEAT_2), Some(SEAT_3), None] {
        let view = project_deal_whisper_for_viewer(&msg, viewer, false, &fw);
        assert!(view.is_redacted);
        assert!(view.visible_note.is_none());
        assert!(view.visible_deal.is_none());
        assert!(!view.exposes_substring("SECRET_ALPHA_NOTE"));
        assert!(!view.exposes_substring("SECRET_TREATY_ESCROW"));
    }
}

#[test]
fn collusion_audit_gates_midgame_scrubs_spoilers_and_flags_heavy_pairs() {
    let spoiler = format!("{}{}", concat!("ni", "hi"), "lux");
    let msgs = vec![
        make_deal_whisper(1, SEAT_0, SEAT_1, "Deal one", "Mutual defense", 50),
        make_deal_whisper(2, SEAT_1, SEAT_0, "Deal two", "Confirmed truce", 75),
        make_deal_whisper(
            3,
            SEAT_0,
            SEAT_1,
            &format!("Secret mention of {spoiler}"),
            "Escrow bump",
            100,
        ),
    ];
    let config = CollusionAuditConfig {
        active_book: CampaignBookGate::Book3Penacony,
        whisper_flag_threshold: 4,
        deal_flag_threshold: 3,
    };

    // Must fail closed before match finishes.
    assert_eq!(
        export_collusion_audit(false, &msgs, &config),
        Err(DealAuditError::MatchNotFinished)
    );

    let report = export_collusion_audit(true, &msgs, &config).unwrap();
    let report_repeat = export_collusion_audit(true, &msgs, &config).unwrap();
    assert_eq!(report.audit_digest_hex, report_repeat.audit_digest_hex);
    assert_eq!(report.total_deal_whispers, 3);
    assert_eq!(report.scrubbed_spoiler_count, 1);
    assert_eq!(
        report.scrubbed_entries[2].visible_note.as_deref(),
        Some("[REDACTED_SPOILER]")
    );
    assert_eq!(report.pair_stats.len(), 1);
    let pair = &report.pair_stats[0];
    assert_eq!(pair.a_to_b_whispers, 2);
    assert_eq!(pair.b_to_a_whispers, 1);
    assert_eq!(pair.shared_deal_count, 3);
    assert_eq!(pair.total_wager_shards, 225);
    assert_eq!(pair.reciprocity_bps, 5_000);
    assert!(pair.flagged_for_review);
}

#[test]
fn burst_clamp_refills_monotonically_and_rejects_floods() {
    let mut clamp = BurstClampState::new(30, 5, 10).unwrap();
    assert!(clamp.try_consume(0));
    assert!(clamp.try_consume(0));
    assert!(clamp.try_consume(0));
    assert!(!clamp.try_consume(0));

    // After 2 ticks (+10 tokens), exactly one more whisper passes.
    assert!(clamp.try_consume(2));
    assert!(!clamp.try_consume(2));

    // Very large elapsed ticks clamp cleanly to capacity without overflow.
    assert_eq!(clamp_burst_refill(12, u64::MAX, 30), 30);
    assert!(clamp.try_consume(1_000));
    assert!(clamp.tokens_scaled <= clamp.capacity_scaled);
}
