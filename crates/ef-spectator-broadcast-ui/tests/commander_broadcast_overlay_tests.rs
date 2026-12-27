#![forbid(unsafe_code)]
//! Integration tests for 4-seat Commander broadcast overlay, fog-of-war delay
//! redaction, win-probability BPS distribution, Ante escrow protection badge,
//! and pure-ASCII spoiler-safe ticker hook.

use ef_spectator_broadcast_ui::{
    BROADCAST_OVERLAY_KANI_HARNESS_COUNT, BroadcastOverlayConfig, OVERLAY_TICKER_REDACTED,
    OverlaySeatInput, TOTAL_WIN_PROB_BPS, build_commander_broadcast_overlay,
    normalize_four_seat_chart_bps,
};

fn sample_inputs() -> [OverlaySeatInput; 4] {
    std::array::from_fn(|i| OverlaySeatInput {
        seat_index: u8::try_from(i).unwrap(),
        display_name: format!("Seat {i}"),
        life_total: 40 - i32::try_from(i).unwrap(),
        win_prob_weight: [40, 25, 20, 15][i],
        public_commanders: vec![format!("Commander {i}")],
        hand_cards: vec![format!("Hidden Hand {i}")],
        library_order: vec![format!("Hidden Library {i}")],
        decklist_cards: vec![format!("Private 99 Card {i}"); 99],
    })
}

#[test]
fn broadcast_overlay_redacts_hidden_decklists_hands_and_protects_escrow() {
    assert_eq!(BROADCAST_OVERLAY_KANI_HARNESS_COUNT, 2);
    let inputs = sample_inputs();
    let cfg_delayed = BroadcastOverlayConfig {
        delay_ticks: 10,
        frame_age_ticks: 4,
        decklists_visible: false,
        caster_mode: true,
        spoiler_book_index: 4,
        ante_enabled: true,
        locked_wager_shards: 500,
    };
    let o_delayed = build_commander_broadcast_overlay(&inputs, "Turn 3 combat!", cfg_delayed);
    assert!(!o_delayed.delay_cleared);
    assert_eq!(o_delayed.total_win_prob_bps, u32::from(TOTAL_WIN_PROB_BPS));
    assert!(o_delayed.escrow_badge.starter_decks_protected);
    assert!(o_delayed.escrow_badge.learned_designs_protected);
    assert_eq!(o_delayed.escrow_badge.starters_at_risk, 0);
    assert_eq!(o_delayed.escrow_badge.designs_at_risk, 0);
    assert_eq!(o_delayed.overlay_digest_hex.len(), 16);

    for s in &o_delayed.seats {
        assert!(s.visible_hand_cards.is_empty());
        assert!(s.visible_decklist_cards.is_empty());
        assert_eq!(s.decklist_size, 99);
        assert_eq!(s.hand_count, 1);
    }

    // After delay clears in caster mode with decklists still hidden,
    // hands unlock for casters while private decklists remain strictly empty.
    let cfg_cleared = BroadcastOverlayConfig {
        frame_age_ticks: 10,
        ..cfg_delayed
    };
    let o_cleared = build_commander_broadcast_overlay(&inputs, "Turn 3 combat!", cfg_cleared);
    assert!(o_cleared.delay_cleared);
    for s in &o_cleared.seats {
        assert_eq!(s.visible_hand_cards.len(), 1);
        assert!(s.visible_decklist_cards.is_empty());
    }
    let o_dup = build_commander_broadcast_overlay(&inputs, "Turn 3 combat!", cfg_cleared);
    assert_eq!(o_cleared.overlay_digest_hex, o_dup.overlay_digest_hex);
}

#[test]
fn broadcast_overlay_ticker_scrubs_unicode_spoilers_and_bounds_win_prob_chart() {
    let inputs = sample_inputs();
    let cfg = BroadcastOverlayConfig {
        delay_ticks: 5,
        frame_age_ticks: 5,
        decklists_visible: false,
        caster_mode: false,
        spoiler_book_index: 4,
        ante_enabled: false,
        locked_wager_shards: 0,
    };
    let cyrillic = concat!("n", "\u{0456}", "h", "\u{0456}", "l", "u", "\u{0445}");
    let o_spoiled = build_commander_broadcast_overlay(&inputs, &format!("Alert: {cyrillic}"), cfg);
    assert!(o_spoiled.ticker_redacted);
    assert_eq!(o_spoiled.ticker_line, OVERLAY_TICKER_REDACTED);

    let cfg_5a = BroadcastOverlayConfig {
        spoiler_book_index: 5,
        ..cfg
    };
    let o_clean = build_commander_broadcast_overlay(&inputs, "Book 5A revealed", cfg_5a);
    assert!(!o_clean.ticker_redacted);
    assert_eq!(o_clean.escrow_badge.locked_wager_shards, 0);

    // Zero weights yield zero sum without panicking.
    assert_eq!(normalize_four_seat_chart_bps([0, 0, 0, 0]), [0, 0, 0, 0]);
    let odd = normalize_four_seat_chart_bps([1, 1, 1, 0]);
    let odd_sum: u32 = odd.iter().map(|&v| u32::from(v)).sum();
    assert_eq!(odd_sum, u32::from(TOTAL_WIN_PROB_BPS));
}
