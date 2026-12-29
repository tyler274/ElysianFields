#![forbid(unsafe_code)]

use ef_commander_lobby::DecklistPrivacyMode;
use ef_mtg_rules::PlayerId;
use ef_spectator_broadcast_ui::{
    AntiSnipeDelayRing, AntiSnipeFrame, AntiSnipeRingConfig, AntiSnipeSeatPayload,
    BroadcastOverlayConfig, MAX_OVERLAY_TICKER_LEN, OVERLAY_TICKER_REDACTED, OverlaySeatInput,
    SpectatorOverlayMode, build_commander_broadcast_overlay, compute_top_deck_odds_bps,
    normalize_four_seat_chart_bps, project_caster_frame_redacted, scrub_overlay_ticker_ascii,
    validate_win_prob_bps_distribution,
};

#[test]
fn overlay_ticker_blocks_soft_hyphen_mongolian_and_bidi_spoiler_obfuscation() {
    let obfuscated = [
        concat!("Ni\u{00AD}", "hilux"),
        concat!("Ni\u{180E}", "hilux"),
        concat!("Ni\u{2061}", "hilux"),
        concat!("\u{200F}xuli", "hin"),
        concat!("\u{061C}xuli", "hin"),
        concat!("\u{202E}xuli", "hin"),
    ];
    for raw in obfuscated {
        let (clean, redacted) = scrub_overlay_ticker_ascii(raw, 4);
        assert!(redacted, "expected redaction before Book 5A for {raw:?}");
        assert_eq!(clean, OVERLAY_TICKER_REDACTED);
    }

    let long_clean = "a".repeat(MAX_OVERLAY_TICKER_LEN + 50);
    let (capped, redacted) = scrub_overlay_ticker_ascii(&long_clean, 4);
    assert!(!redacted);
    assert_eq!(capped.len(), MAX_OVERLAY_TICKER_LEN);
}

#[test]
fn anti_snipe_delay_hidden_decklists_and_bps_bounds_fail_closed() {
    let mut ring = AntiSnipeDelayRing::new(AntiSnipeRingConfig {
        required_delay_ticks: 10,
        capacity: 4,
    })
    .expect("valid ring");
    let frame = AntiSnipeFrame {
        tick: 100,
        seats: vec![AntiSnipeSeatPayload {
            player_id: PlayerId(1),
            commanders: vec!["Astra".to_owned()],
            hand_cards: vec!["SECRET_HAND_CARD".to_owned()],
            decklist_cards: vec!["SECRET_DECK_CARD".to_owned()],
            validation_messages: vec!["ok".to_owned()],
            library_count: 88,
            exile_face_down_count: 2,
        }],
    };
    ring.push(frame.clone()).expect("push");
    assert!(ring.push(frame.clone()).is_err());
    assert!(ring.peek_latest_cleared(109).is_none());
    assert!(
        project_caster_frame_redacted(
            &frame,
            109,
            10,
            DecklistPrivacyMode::HostValidationOnly,
            SpectatorOverlayMode::CasterHandRevealDelayed,
        )
        .is_none()
    );
    let cleared = project_caster_frame_redacted(
        &frame,
        110,
        10,
        DecklistPrivacyMode::HostValidationOnly,
        SpectatorOverlayMode::DelayRedacted,
    )
    .expect("cleared after delay");
    assert!(!cleared.exposes_any_hand());
    assert!(!cleared.exposes_any_decklist());

    let seats = std::array::from_fn(|i| OverlaySeatInput {
        seat_index: i as u8,
        display_name: format!("Seat {i}"),
        life_total: 40,
        win_prob_weight: 10,
        public_commanders: vec!["Commander".to_owned()],
        hand_cards: vec!["HAND_CANARY".to_owned()],
        library_order: vec!["LIB_CANARY".to_owned()],
        decklist_cards: vec!["DECK_CANARY".to_owned()],
    });
    let overlay = build_commander_broadcast_overlay(
        &seats,
        "Clean headline",
        BroadcastOverlayConfig {
            delay_ticks: 10,
            frame_age_ticks: 10,
            decklists_visible: false,
            caster_mode: false,
            spoiler_book_index: 2,
            ante_enabled: true,
            locked_wager_shards: 25,
        },
    );
    assert!(overlay.total_win_prob_bps <= 10_000);
    assert!(overlay.escrow_badge.starter_decks_protected);
    assert_eq!(overlay.escrow_badge.starters_at_risk, 0);
    for seat in &overlay.seats {
        assert!(seat.visible_hand_cards.is_empty());
        assert!(seat.visible_decklist_cards.is_empty());
    }

    let odds = compute_top_deck_odds_bps(5, 0);
    assert_eq!(odds.draw_bps, 0);
    assert_eq!(odds.miss_bps, 0);
    assert!(validate_win_prob_bps_distribution(&[5_000, 5_001]).is_err());
    let chart = normalize_four_seat_chart_bps([u32::MAX, u32::MAX, u32::MAX, u32::MAX]);
    let sum: u32 = chart.iter().map(|&v| u32::from(v)).sum();
    assert_eq!(sum, 10_000);
}
