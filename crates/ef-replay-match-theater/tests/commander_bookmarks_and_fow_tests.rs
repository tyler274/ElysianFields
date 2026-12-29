//! Integration tests for replay bookmarks, FoW decklist redaction, and Ante header.

use ef_replay_match_theater::{
    HighlightKind, REPLAY_BOOK_5A_INDEX, REPLAY_BOOKMARK_SPOILER_MARKER, REPLAY_POD_SEATS,
    ReplayAuthoritativeSeat, build_commander_replay_bookmark_bundle,
    build_replay_ante_integrity_header, project_replay_seat, scrub_replay_bookmark_label,
    should_expose_replay_decklist, should_expose_replay_hidden_zone,
};

fn seat(id: u8) -> ReplayAuthoritativeSeat {
    ReplayAuthoritativeSeat {
        seat: id,
        public_cards: vec![format!("PUBLIC_CMDR_{id}")],
        hand_cards: vec![format!("CANARY_HAND_{id}")],
        library_order: vec![format!("CANARY_LIB_{id}")],
        face_down_cards: vec![format!("CANARY_MORPH_{id}")],
        private_decklist: vec![format!("CANARY_DECK_{id}")],
    }
}

#[test]
fn fow_redacts_private_decklists_and_hidden_zones_and_ante_header_protects_all() {
    let seats = [seat(0), seat(1), seat(2), seat(3)];
    let header = build_replay_ante_integrity_header(true, 3, 7, 2, 4, 15);
    assert_eq!(header.starters_lost, 0);
    assert_eq!(header.designs_lost, 0);
    assert_eq!(header.starters_remaining, 3);
    assert_eq!(header.designs_remaining, 7);
    assert_eq!(header.pending_satchel_forfeited, 15);
    assert_eq!(header.blocked_illegal_attempts, 6);
    assert!(header.integrity_verified);

    let bundle = build_commander_replay_bookmark_bundle(
        Some(0),
        false,
        4,
        header,
        &seats,
        &[(20, 3, 1, HighlightKind::CounterspellWar, "Big stack battle")],
    );
    assert!(!bundle.seats[0].hidden_redacted);
    assert!(!bundle.seats[0].decklist_redacted);

    for idx in 1..REPLAY_POD_SEATS {
        assert!(bundle.seats[idx].hidden_redacted);
        assert!(bundle.seats[idx].decklist_redacted);
        assert!(!bundle.seats[idx].leaks_any_canary(&[
            "CANARY_HAND_1",
            "CANARY_LIB_2",
            "CANARY_DECK_3",
        ]));
    }

    // Even with decklists_visible == true, opponent live hands remain hidden.
    let open = project_replay_seat(&seats[1], Some(0), true);
    assert!(open.hidden_redacted);
    assert!(!open.decklist_redacted);
    assert!(open.hand_cards.is_empty());
    assert_eq!(open.private_decklist, vec!["CANARY_DECK_1"]);

    // Exhaustive spot check matching Harness 1.
    for owner in 0u8..4 {
        for viewer in [None, Some(0), Some(1), Some(2), Some(3)] {
            for vis in [false, true] {
                if viewer != Some(owner) {
                    assert!(!should_expose_replay_hidden_zone(owner, viewer));
                    if !vis {
                        assert!(!should_expose_replay_decklist(owner, viewer, vis));
                    }
                }
            }
        }
    }
}

#[test]
fn bookmark_labels_scrub_unicode_confusables_bidi_and_enforce_book_5a_gate() {
    let gated = concat!("ni", "hilux");
    let cyr = concat!("n", "\u{0456}", "h", "\u{0456}", "lux");
    let fw = concat!("\u{FF4E}", "ihilux");
    let bidi = concat!("\u{202E}", "xul", "ihin");
    let math = concat!("\u{1D427}", "ihilux");
    let zw = concat!("n\u{200B}i\u{0301}", "h\u{200B}ilux");

    for payload in [gated, cyr, fw, bidi, math, zw] {
        let (out, red) = scrub_replay_bookmark_label(payload, 4);
        assert!(red, "Book 4 must block obfuscated payload");
        assert_eq!(out, REPLAY_BOOKMARK_SPOILER_MARKER);
        assert!(out.is_ascii());
    }

    // Book 5A (index 5) unlocks while remaining pure ASCII.
    let (out5, red5) = scrub_replay_bookmark_label(gated, REPLAY_BOOK_5A_INDEX);
    assert!(!red5);
    assert!(out5.is_ascii());
    assert!(out5.contains(gated));
}
