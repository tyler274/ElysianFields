#![forbid(unsafe_code)]
//! Integration tests for replay commentary spoiler scrub (including Unicode
//! confusables), hidden-zone/decklist privacy scrubbing, and Ante integrity
//! manifests.

use ef_replay_theater_format::{
    CommentaryMarker, CommentaryRole, REPLAY_PRIVACY_KANI_HARNESS_COUNT,
    REPLAY_SPOILER_BOOK_5A_INDEX, REPLAY_SPOILER_REDACTED_TOKEN, ReplayAnteOutcome,
    ReplaySeatPrivacyInput, build_ante_integrity_manifest, contains_replay_spoiler,
    scrub_commentary_markers, scrub_replay_seat_privacy,
};

#[test]
fn commentary_spoiler_scrub_blocks_ascii_cyrillic_fullwidth_and_zerowidth() {
    assert_eq!(REPLAY_PRIVACY_KANI_HARNESS_COUNT, 2);
    assert_eq!(REPLAY_SPOILER_BOOK_5A_INDEX, 5);

    let plain = concat!("ni", "hilux");
    let cyrillic = concat!("n", "\u{0456}", "h", "\u{0456}", "l", "u", "\u{0445}");
    let fullwidth = concat!(
        "\u{FF4E}", "\u{FF49}", "\u{FF48}", "\u{FF49}", "\u{FF4C}", "\u{FF55}", "\u{FF58}"
    );
    let zw = concat!("n", "\u{200B}", "i", "\u{200D}", "hil", "\u{FEFF}", "ux");
    let math_bold = concat!("\u{1D427}", "i", "h", "i", "lux");
    let enclosed = concat!("\u{24DD}", "ihilux");
    let small_caps = concat!("\u{0274}", "ihilux");
    let bidi_rlo = concat!("\u{202E}", "xu", "lihin");

    for sample in [
        plain, cyrillic, fullwidth, zw, math_bold, enclosed, small_caps, bidi_rlo,
    ] {
        assert!(contains_replay_spoiler(sample, 4));
        assert!(!contains_replay_spoiler(sample, 5));
    }

    let markers = vec![
        CommentaryMarker {
            marker_id: "m1".to_owned(),
            tick_start: 12,
            tick_end: 18,
            role: CommentaryRole::PlayerNote,
            speaker: "cast".to_owned(),
            text: format!("Caster dropped {cyrillic} mid-turn"),
            moment_kind: None,
            camera_shot: None,
            featured_seats: vec![0],
            spoiler_safe: false,
        },
        CommentaryMarker {
            marker_id: "m2".to_owned(),
            tick_start: 24,
            tick_end: 30,
            role: CommentaryRole::Caster,
            speaker: "cast".to_owned(),
            text: "Clean combat math on turn five.".to_owned(),
            moment_kind: None,
            camera_shot: None,
            featured_seats: vec![1],
            spoiler_safe: true,
        },
    ];
    let (scrubbed, hits) = scrub_commentary_markers(&markers, 4);
    assert_eq!(hits, 1);
    assert_eq!(scrubbed[0].text, REPLAY_SPOILER_REDACTED_TOKEN);
    assert!(scrubbed[0].spoiler_safe);
    assert_eq!(scrubbed[1].text, "Clean combat math on turn five.");

    let (unlocked, hits_unlocked) = scrub_commentary_markers(&markers, 5);
    assert_eq!(hits_unlocked, 0);
    assert_eq!(unlocked.len(), 2);
}

#[test]
fn replay_privacy_scrub_never_leaks_private_decklists_or_hidden_zones() {
    let seat = ReplaySeatPrivacyInput {
        seat_index: 1,
        public_commanders: vec!["Kaf Ka".to_owned()],
        public_graveyard: vec!["Sol Ring".to_owned()],
        hand_cards: vec!["Secret Counterspell".to_owned()],
        library_order: vec!["Secret Topdeck".to_owned(), "Land".to_owned()],
        decklist_cards: vec!["Secret Combo Piece".to_owned(); 99],
    };

    let hidden = scrub_replay_seat_privacy(&seat, false, true);
    assert!(hidden.visible_decklist_cards.is_empty());
    assert!(hidden.visible_hand_cards.is_empty());
    assert!(hidden.visible_library_order.is_empty());
    assert_eq!(hidden.decklist_size, 99);
    assert_eq!(hidden.hand_count, 1);
    assert_eq!(hidden.library_count, 2);
    assert_eq!(hidden.public_commanders, vec!["Kaf Ka".to_owned()]);

    let open_no_hands = scrub_replay_seat_privacy(&seat, true, false);
    assert_eq!(open_no_hands.visible_decklist_cards.len(), 99);
    assert!(open_no_hands.visible_hand_cards.is_empty());
    assert!(open_no_hands.visible_library_order.is_empty());
}

#[test]
fn ante_integrity_manifest_blocks_starter_and_design_losses_deterministically() {
    let outcomes = vec![
        ReplayAnteOutcome {
            seat_index: 0,
            wager_shard_delta: 250,
            raid_material_lost_units: 0,
            attempted_starter_losses: 0,
            attempted_design_losses: 0,
        },
        ReplayAnteOutcome {
            seat_index: 1,
            wager_shard_delta: -250,
            raid_material_lost_units: 12,
            attempted_starter_losses: 1,
            attempted_design_losses: 2,
        },
    ];
    let m1 = build_ante_integrity_manifest("replay-4p-001", &outcomes);
    let m2 = build_ante_integrity_manifest("replay-4p-001", &outcomes);
    assert_eq!(m1, m2);
    assert_eq!(m1.starters_lost, 0);
    assert_eq!(m1.designs_lost, 0);
    assert_eq!(m1.blocked_illegal_attempts, 3);
    assert_eq!(m1.total_raid_material_lost_units, 12);
    assert!(m1.integrity_verified);
    assert_eq!(m1.manifest_digest_hex.len(), 16);
}
