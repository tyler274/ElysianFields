//! Adversarial purple-team regression suite for G122-G123 table-chat spoiler
//! firewall, cross-seat whisper redaction, and collusion ring auditing.
//!
//! Includes explicit witnesses for open audit findings (`PT-G124-01`,
//! `PT-G124-02`) without masking or patching production crates in place.

use std::collections::BTreeSet;

use ef_table_chat_whispers::{
    AnteDealKind, AnteDealTerms, BurstClampState, CampaignBookGate, ChapterSpoilerFirewall,
    CollusionAuditConfig, DealAuditError, DealWhisperMessage, SEAT_0, SEAT_1, SEAT_2, SEAT_3,
    SeatId, clamp_burst_refill, export_collusion_audit, normalize_obfuscated_text,
    project_deal_whisper_for_viewer,
};

fn seats(list: &[SeatId]) -> BTreeSet<SeatId> {
    list.iter().copied().collect()
}

fn gated_token() -> String {
    concat!("ni", "hilux").to_owned()
}

fn build_deal_whisper(
    msg_id: u64,
    tick: u64,
    from: SeatId,
    recipients: &[SeatId],
    parties: &[SeatId],
    texts: (&str, &str),
    wager_gem_shards: u32,
) -> DealWhisperMessage {
    DealWhisperMessage {
        msg_id,
        tick,
        from,
        recipients: seats(recipients),
        note_text: texts.0.to_owned(),
        embedded_deal: AnteDealTerms {
            deal_id: 900 + msg_id,
            kind: AnteDealKind::AnteStakeEscrow,
            parties: seats(parties),
            summary_text: texts.1.to_owned(),
            wager_gem_shards,
            expires_turn: 9,
        },
    }
}

#[test]
fn ascii_obfuscated_spoilers_are_blocked_before_book_5a() {
    let token = gated_token();
    let upper = token.to_ascii_uppercase();
    let punctuated = token
        .chars()
        .map(|c| c.to_string())
        .collect::<Vec<_>>()
        .join("._- ");
    let stretched = token.chars().flat_map(|c| [c, c, c]).collect::<String>();
    let leetspeak = token.replace('i', "1");
    let bang_leet = token.replace('i', "!");
    let pipe_leet = token.replace('i', "|");
    let zero_width = format!("{}i\u{200B}{}", &token[..1], &token[2..]);

    let variants = [
        token, upper, punctuated, stretched, leetspeak, bang_leet, pipe_leet, zero_width,
    ];

    for book in [
        CampaignBookGate::Book1Belobog,
        CampaignBookGate::Book2Luofu,
        CampaignBookGate::Book3Penacony,
        CampaignBookGate::Book4AAmphoreusPart1,
        CampaignBookGate::Book4BAmphoreusPart2,
    ] {
        let fw = ChapterSpoilerFirewall::for_book(book);
        for variant in &variants {
            assert!(
                matches!(
                    fw.check(variant),
                    Err(DealAuditError::SpoilerBlocked { .. })
                ),
                "expected block for variant={variant:?} in book={book:?}"
            );
            let (scrubbed, did_scrub) = fw.scrub_if_spoiled(variant);
            assert!(did_scrub);
            assert_eq!(scrubbed, "[REDACTED_SPOILER]");
        }
    }

    let post_reveal = ChapterSpoilerFirewall::for_book(CampaignBookGate::Book5APostReveal);
    for variant in &variants {
        assert!(post_reveal.check(variant).is_ok());
    }
}

#[test]
fn witness_pt_g124_01_unicode_homoglyph_and_fullwidth_bypass() {
    // Regression pass for PT-G124-01 (FIXED via ef_core::spoiler_norm):
    // Cyrillic 'i' (U+0456) and fullwidth 'n' (U+FF4E) now fold cleanly onto the
    // canonical ASCII token and are strictly blocked and scrubbed before Book 5A.
    let token = gated_token();
    let cyrillic_i = format!("{}\u{0456}{}", &token[..1], &token[2..]);
    let fullwidth_n = format!("\u{FF4E}{}", &token[1..]);

    assert_eq!(normalize_obfuscated_text(&cyrillic_i), token);
    assert_eq!(normalize_obfuscated_text(&fullwidth_n), token);

    let fw = ChapterSpoilerFirewall::for_book(CampaignBookGate::Book1Belobog);
    assert!(matches!(
        fw.check(&cyrillic_i),
        Err(DealAuditError::SpoilerBlocked { .. })
    ));
    assert!(matches!(
        fw.check(&fullwidth_n),
        Err(DealAuditError::SpoilerBlocked { .. })
    ));

    let (scrubbed_cyr, did_scrub_cyr) = fw.scrub_if_spoiled(&cyrillic_i);
    assert!(did_scrub_cyr);
    assert_eq!(scrubbed_cyr, "[REDACTED_SPOILER]");

    let (scrubbed_fw, did_scrub_fw) = fw.scrub_if_spoiled(&fullwidth_n);
    assert!(did_scrub_fw);
    assert_eq!(scrubbed_fw, "[REDACTED_SPOILER]");

    // Post-game collusion audit export scrubs both Unicode confusable fields.
    let msg = build_deal_whisper(
        1,
        10,
        SEAT_0,
        &[SEAT_1],
        &[SEAT_0, SEAT_1],
        (&cyrillic_i, &fullwidth_n),
        5,
    );
    let report = export_collusion_audit(true, &[msg], &CollusionAuditConfig::default())
        .expect("finished match exports audit");
    assert_eq!(report.scrubbed_spoiler_count, 2);
    assert_eq!(
        report.scrubbed_entries[0].visible_note.as_deref(),
        Some("[REDACTED_SPOILER]")
    );
    assert_eq!(
        report.scrubbed_entries[0]
            .visible_deal
            .as_ref()
            .map(|d| d.summary_text.as_str()),
        Some("[REDACTED_SPOILER]")
    );
}

#[test]
fn cross_seat_whisper_and_spectator_redaction_holds_during_match() {
    let fw = ChapterSpoilerFirewall::for_book(CampaignBookGate::Book1Belobog);
    let msg = build_deal_whisper(
        7,
        42,
        SEAT_0,
        &[SEAT_1],
        &[SEAT_0, SEAT_1],
        ("secret truce code ORION-99", "hold board wipe until turn 8"),
        25,
    );

    // Non-parties and spectators receive zero text, zero deal, zero wager.
    for viewer in [Some(SEAT_2), Some(SEAT_3), None] {
        let proj = project_deal_whisper_for_viewer(&msg, viewer, false, &fw);
        assert!(proj.is_redacted);
        assert!(proj.visible_note.is_none());
        assert!(proj.visible_deal.is_none());
        assert!(!proj.exposes_substring("ORION-99"));
        assert!(!proj.exposes_substring("board wipe"));
    }

    // Named parties see the message during the match.
    for party in [SEAT_0, SEAT_1] {
        let proj = project_deal_whisper_for_viewer(&msg, Some(party), false, &fw);
        assert!(!proj.is_redacted);
        assert!(proj.exposes_substring("ORION-99"));
        assert_eq!(
            proj.visible_deal.as_ref().map(|d| d.wager_gem_shards),
            Some(25)
        );
    }

    // Post-game audit unlocks visibility for spectators while scrubbing spoilers.
    let note = format!("check {}", gated_token());
    let spoiler_msg = build_deal_whisper(
        8,
        43,
        SEAT_0,
        &[SEAT_1],
        &[SEAT_0, SEAT_1],
        (&note, "clean deal summary"),
        10,
    );
    let unlocked = project_deal_whisper_for_viewer(&spoiler_msg, None, true, &fw);
    assert!(!unlocked.is_redacted);
    assert_eq!(unlocked.visible_note.as_deref(), Some("[REDACTED_SPOILER]"));
    assert!(!unlocked.exposes_substring(&gated_token()));
}

#[test]
fn witness_pt_g124_02_party_only_seat_invisible_to_collusion_audit() {
    // Regression pass for PT-G124-02 (FIXED):
    // Seat 2 is placed in `embedded_deal.parties` (not in `msg.recipients`),
    // and `export_collusion_audit` now aggregates the union of recipients and
    // parties so BOTH (SEAT_0, SEAT_1) and (SEAT_0, SEAT_2) are tracked and flagged.
    let fw = ChapterSpoilerFirewall::for_book(CampaignBookGate::Book1Belobog);
    let msgs: Vec<DealWhisperMessage> = (0..4)
        .map(|i| {
            build_deal_whisper(
                i + 1,
                100 + i,
                SEAT_0,
                &[SEAT_1],
                &[SEAT_0, SEAT_1, SEAT_2],
                ("split targeting away from seat 0", "hidden three-way pact"),
                50,
            )
        })
        .collect();

    assert!(msgs[0].has_consistent_parties());
    assert!(msgs[0].is_party(SEAT_2));
    let proj_s2 = project_deal_whisper_for_viewer(&msgs[0], Some(SEAT_2), false, &fw);
    assert!(!proj_s2.is_redacted);

    // Spoofed payload omitting `from` from `embedded_deal.parties` fails closed for SEAT_2.
    let spoofed = build_deal_whisper(
        99,
        200,
        SEAT_0,
        &[SEAT_1],
        &[SEAT_2],
        ("spoofed note", "spoofed summary"),
        50,
    );
    assert!(!spoofed.has_consistent_parties());
    assert!(!spoofed.is_party(SEAT_2));
    assert!(project_deal_whisper_for_viewer(&spoofed, Some(SEAT_2), false, &fw).is_redacted);

    let cfg = CollusionAuditConfig {
        active_book: CampaignBookGate::Book1Belobog,
        whisper_flag_threshold: 6,
        deal_flag_threshold: 3,
    };
    let report = export_collusion_audit(true, &msgs, &cfg).expect("audit export ok");

    // Both (SEAT_0, SEAT_1) and (SEAT_0, SEAT_2) are tracked and flagged.
    assert_eq!(report.pair_stats.len(), 2);
    for pair in &report.pair_stats {
        assert_eq!(pair.seat_a, SEAT_0);
        assert!(pair.flagged_for_review);
        assert_eq!(pair.shared_deal_count, 4);
        assert_eq!(pair.total_wager_shards, 200);
    }
    assert!(
        report
            .pair_stats
            .iter()
            .any(|p| p.seat_a == SEAT_0 && p.seat_b == SEAT_2),
        "SEAT_2 in embedded_deal.parties must be audited in pair_stats"
    );

    // `exposes_substring` now inspects deal_id and wager_gem_shards too.
    assert!(proj_s2.exposes_substring("50"));
    assert!(proj_s2.exposes_substring("901"));
    let redacted_s3 = project_deal_whisper_for_viewer(&msgs[0], Some(SEAT_3), false, &fw);
    assert!(!redacted_s3.exposes_substring("50"));
    assert!(!redacted_s3.exposes_substring("901"));
}

#[test]
fn collusion_audit_fails_closed_before_match_end_and_scrubs_ascii_spoilers() {
    let first_note = format!("ping {}", gated_token().replace('i', "1"));
    let msgs = vec![
        build_deal_whisper(
            1,
            10,
            SEAT_0,
            &[SEAT_1],
            &[SEAT_0, SEAT_1],
            (&first_note, "truce"),
            15,
        ),
        build_deal_whisper(
            2,
            12,
            SEAT_1,
            &[SEAT_0],
            &[SEAT_0, SEAT_1],
            ("ack", "mutual defense"),
            15,
        ),
        build_deal_whisper(
            3,
            14,
            SEAT_0,
            &[SEAT_1],
            &[SEAT_0, SEAT_1],
            ("hold", "escrow locked"),
            15,
        ),
    ];
    let cfg = CollusionAuditConfig::default();

    assert_eq!(
        export_collusion_audit(false, &msgs, &cfg),
        Err(DealAuditError::MatchNotFinished)
    );

    let r1 = export_collusion_audit(true, &msgs, &cfg).expect("audit export ok");
    let r2 = export_collusion_audit(true, &msgs, &cfg).expect("deterministic re-export");
    assert_eq!(r1.audit_digest_hex, r2.audit_digest_hex);
    assert_eq!(r1.scrubbed_spoiler_count, 1);
    assert_eq!(
        r1.scrubbed_entries[0].visible_note.as_deref(),
        Some("[REDACTED_SPOILER]")
    );
    assert_eq!(r1.pair_stats.len(), 1);
    assert_eq!(r1.pair_stats[0].reciprocity_bps, 5_000);
    assert!(r1.pair_stats[0].flagged_for_review);
}

#[test]
fn burst_clamp_rejects_zero_config_and_stays_monotonic() {
    assert!(matches!(
        BurstClampState::new(0, 1, 1),
        Err(DealAuditError::InvalidBurstConfig { .. })
    ));
    assert!(matches!(
        BurstClampState::new(10, 1, 0),
        Err(DealAuditError::InvalidBurstConfig { .. })
    ));

    let mut limiter = BurstClampState::new(100, 10, 40).expect("valid limiter");
    assert!(limiter.try_consume(0));
    assert!(limiter.try_consume(0));
    assert!(!limiter.try_consume(0));
    assert_eq!(limiter.tokens_scaled, 20);

    // Massive elapsed tick saturates cleanly at capacity_scaled.
    assert!(limiter.try_consume(u64::MAX));
    assert_eq!(limiter.tokens_scaled, 60);

    assert_eq!(clamp_burst_refill(u64::MAX, u64::MAX, 50), 50);
    assert_eq!(clamp_burst_refill(25, 0, 100), 25);
}
