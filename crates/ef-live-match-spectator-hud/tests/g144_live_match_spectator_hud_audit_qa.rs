#![forbid(unsafe_code)]
//! G144 audit QA tests for `ef-live-match-spectator-hud` covering pure-ASCII
//! spoiler-scrubbed ticker truncation safety, closed-decklist privacy gating,
//! and 4-seat win-probability basis-point conservation.

use ef_live_match_spectator_hud::{
    AntiGhostDelayRing, AntiGhostFrame, BroadcastAccessMode, MAX_TICKER_LEN, SpectatorSeatRaw,
    TOTAL_WIN_PROB_BPS, ZoneVisibilityClass, normalize_4seat_win_prob_bps, scrub_spoiler_text,
    should_expose_zone,
};

#[test]
fn ticker_scrub_stays_pure_ascii_and_never_panics_on_long_unicode_text() {
    let long_unicode = format!(
        "{} {}",
        "\u{00e9}\u{00f1}\u{202e}".repeat(80),
        "turn update"
    );
    let (clean, redacted) = scrub_spoiler_text(&long_unicode, 1);
    assert!(!redacted);
    assert!(clean.len() <= MAX_TICKER_LEN);
    assert!(clean.is_ascii());
    assert!(!clean.bytes().any(|b| b < 0x20 || b == 0x7f));

    let gated = format!(
        "{} {} {}",
        "\u{00e9}".repeat(90),
        "n\u{200b}ihilux",
        "event"
    );
    let (scrubbed, was_redacted) = scrub_spoiler_text(&gated, 1);
    assert!(was_redacted);
    assert!(scrubbed.len() <= MAX_TICKER_LEN);
    assert!(scrubbed.is_ascii());
    assert!(!scrubbed.bytes().any(|b| b < 0x20 || b == 0x7f));
}

#[test]
fn spectator_fow_blocks_early_and_hidden_zones_and_conserves_win_prob_sum() {
    for zone in ZoneVisibilityClass::ALL {
        assert!(!should_expose_zone(zone, 179, 180, true, false));
        if zone.is_hidden() {
            assert!(!should_expose_zone(zone, 500, 180, false, false));
        } else {
            assert!(should_expose_zone(zone, 500, 180, false, false));
        }
    }

    let mut ring = AntiGhostDelayRing::new(100, 4).expect("ring");
    ring.push(AntiGhostFrame {
        tick: 50,
        turn: 2,
        seats: vec![SpectatorSeatRaw {
            seat_id: 1,
            life: 40,
            public_board: vec!["Sol Ring".to_owned()],
            hand_cards: vec!["SECRET_HAND_CANARY".to_owned()],
            face_down_cards: vec!["SECRET_MORPH_CANARY".to_owned()],
            library_order: vec!["SECRET_LIB_CANARY".to_owned()],
            decklist_cards: vec!["SECRET_DECK_CANARY".to_owned()],
        }],
    })
    .expect("push");
    assert!(
        ring.project_latest(149, BroadcastAccessMode::PublicDelayed, false)
            .is_none()
    );
    let projected = ring
        .project_latest(150, BroadcastAccessMode::PublicDelayed, false)
        .expect("delayed visible");
    let seat = &projected.seats[0];
    assert!(seat.visible_hand_cards.is_empty());
    assert!(seat.visible_face_down_cards.is_empty());
    assert!(seat.visible_library_order.is_empty());
    assert!(seat.visible_decklist_cards.is_empty());

    let probs = normalize_4seat_win_prob_bps([3, 5, 7, 11]);
    let sum: u32 = probs.iter().map(|&p| u32::from(p)).sum();
    assert_eq!(sum, u32::from(TOTAL_WIN_PROB_BPS));
    assert_eq!(normalize_4seat_win_prob_bps([0, 0, 0, 0]), [0, 0, 0, 0]);
}
