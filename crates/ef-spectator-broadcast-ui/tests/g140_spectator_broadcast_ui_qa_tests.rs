#![forbid(unsafe_code)]
//! G140 QA integration tests for `ef-spectator-broadcast-ui`.
//!
//! Covers broadcast delay clamping and extreme tick boundaries, full 2x2x2
//! redaction truth tables for hands/decklists/spoilers, ASCII/bidi/leetspeak
//! ticker sanitization and length bounds, overflow-safe win-probability and
//! top-deck odds math, and deterministic digest/JSON parity.

use ef_commander_lobby::{DecklistPrivacyMode, SpectatorFeed};
use ef_mtg_rules::PlayerId;
use ef_spectator_broadcast_ui::{
    ANTI_SNIPE_GUARD_KANI_HARNESS_COUNT, AntiSnipeDelayRing, AntiSnipeError, AntiSnipeFrame,
    AntiSnipeRingConfig, AntiSnipeSeatPayload, BROADCAST_OVERLAY_KANI_HARNESS_COUNT,
    BroadcastOverlayConfig, BroadcastOverlayError, CasterRedactedProjection,
    CommanderBroadcastOverlay, DelayedCasterFeed, MAX_ANTI_SNIPE_DELAY_TICKS,
    MAX_ANTI_SNIPE_RING_CAPACITY, MAX_OVERLAY_TICKER_LEN, OVERLAY_SPOILER_BOOK_5A_INDEX,
    OVERLAY_TICKER_REDACTED, OverlaySeatInput, SeatBroadcastTelemetry, SpectatorBroadcastReport,
    SpectatorOverlayMode, TOTAL_WIN_PROB_BPS, build_commander_broadcast_overlay, clamp_bps,
    compute_top_deck_odds_bps, is_frame_delay_cleared, normalize_four_seat_chart_bps,
    overlay_exposed_decklist_len, project_caster_frame_redacted, scrub_overlay_ticker_ascii,
    simulate_spectator_broadcast_showcase, validate_win_prob_bps_distribution,
};

fn overlay_inputs() -> [OverlaySeatInput; 4] {
    std::array::from_fn(|i| OverlaySeatInput {
        seat_index: u8::try_from(i).expect("seat fits u8"),
        display_name: format!("Player {i}"),
        life_total: 40,
        win_prob_weight: [25, 25, 25, 25][i],
        public_commanders: vec![format!("Commander {i}")],
        hand_cards: vec![format!("HandCard {i}")],
        library_order: vec![format!("TopLibrary {i}")],
        decklist_cards: vec![format!("DeckCard {i}"); 99],
    })
}

fn anti_snipe_frame(tick: u64) -> AntiSnipeFrame {
    AntiSnipeFrame {
        tick,
        seats: vec![AntiSnipeSeatPayload {
            player_id: PlayerId(1),
            commanders: vec!["Stelle, Trailblazer".to_owned()],
            hand_cards: vec!["Secret Hand Card".to_owned()],
            decklist_cards: vec!["Sol Ring".to_owned()],
            validation_messages: vec!["OK".to_owned()],
            library_count: 88,
            exile_face_down_count: 2,
        }],
    }
}

#[test]
fn broadcast_delay_clamping_extreme_ticks_and_ring_boundaries() {
    assert_eq!(ANTI_SNIPE_GUARD_KANI_HARNESS_COUNT, 2);
    assert_eq!(BROADCAST_OVERLAY_KANI_HARNESS_COUNT, 2);

    // Exact delay ceilings pass validation; ceiling + 1 fails closed.
    let min_ring = AntiSnipeDelayRing::new(AntiSnipeRingConfig {
        required_delay_ticks: 0,
        capacity: 1,
    })
    .expect("zero delay and cap 1 allowed");
    assert_eq!(min_ring.required_delay_ticks(), 0);
    assert_eq!(min_ring.capacity(), 1);
    assert!(min_ring.is_empty());

    let max_ring = AntiSnipeDelayRing::new(AntiSnipeRingConfig {
        required_delay_ticks: MAX_ANTI_SNIPE_DELAY_TICKS,
        capacity: MAX_ANTI_SNIPE_RING_CAPACITY,
    })
    .expect("exact max bounds allowed");
    assert_eq!(max_ring.required_delay_ticks(), MAX_ANTI_SNIPE_DELAY_TICKS);
    assert_eq!(max_ring.capacity(), MAX_ANTI_SNIPE_RING_CAPACITY);

    assert_eq!(
        AntiSnipeDelayRing::new(AntiSnipeRingConfig {
            required_delay_ticks: MAX_ANTI_SNIPE_DELAY_TICKS + 1,
            capacity: 1,
        })
        .expect_err("delay above cap must fail"),
        AntiSnipeError::InvalidDelayTicks {
            delay_ticks: MAX_ANTI_SNIPE_DELAY_TICKS + 1,
        }
    );

    // Zero-delay frame clears at same tick, never for a future frame tick.
    assert!(is_frame_delay_cleared(100, 100, 0));
    assert!(!is_frame_delay_cleared(101, 100, 0));
    assert!(!is_frame_delay_cleared(u64::MAX, u64::MAX - 1, 0));
    assert!(is_frame_delay_cleared(
        u64::MAX - u64::from(MAX_ANTI_SNIPE_DELAY_TICKS),
        u64::MAX,
        MAX_ANTI_SNIPE_DELAY_TICKS
    ));
    assert!(!is_frame_delay_cleared(
        u64::MAX - u64::from(MAX_ANTI_SNIPE_DELAY_TICKS) + 1,
        u64::MAX,
        MAX_ANTI_SNIPE_DELAY_TICKS
    ));

    // Capacity-1 ring retains only the latest frame and counts evictions.
    let mut ring = min_ring;
    ring.push(anti_snipe_frame(1)).expect("push 1");
    ring.push(anti_snipe_frame(2)).expect("push 2");
    assert_eq!(ring.len(), 1);
    assert_eq!(ring.evicted_count(), 1);
    assert_eq!(ring.pop_oldest_cleared(2).map(|f| f.tick), Some(2));
    assert!(ring.is_empty());

    // Future frame tick never leaks through project_caster_frame_redacted.
    let future = anti_snipe_frame(500);
    assert!(
        project_caster_frame_redacted(
            &future,
            499,
            0,
            DecklistPrivacyMode::FullOpenDecklists,
            SpectatorOverlayMode::CasterHandRevealDelayed,
        )
        .is_none()
    );

    // Overflow-safe delay subtraction blocks u64::MAX ticks across
    // is_frame_delay_cleared, DelayedCasterFeed, and SpectatorFeed.
    assert!(!is_frame_delay_cleared(u64::MAX, u64::MAX, 10));
    let mut feed = DelayedCasterFeed::new(10);
    let tel = vec![SeatBroadcastTelemetry {
        player_id: PlayerId(1),
        display_name: "Alpha".to_owned(),
        life: 40,
        commander_damage_taken: 0,
        board_threat: 5,
    }];
    feed.push_snapshot(u64::MAX, &[], &tel, PlayerId(1), None, None);
    assert!(feed.latest_cleared_spectator_frame(u64::MAX).is_none());
    assert_eq!(
        feed.try_reveal_hand_at(u64::MAX, u64::MAX, PlayerId(1)),
        Err(BroadcastOverlayError::FrameNotYetCleared {
            requested_tick: u64::MAX,
            current_tick: u64::MAX,
            delay_ticks: 10,
        })
    );
    let mut raw_feed = SpectatorFeed::new(10);
    raw_feed.push_frame(u64::MAX - 9, &[]);
    assert!(raw_feed.latest_visible(u64::MAX).is_none());
    assert!(raw_feed.drain_ready(u64::MAX).is_empty());
    let mut exact_feed = SpectatorFeed::new(10);
    exact_feed.push_frame(u64::MAX - 10, &[]);
    assert_eq!(
        exact_feed.latest_visible(u64::MAX).map(|f| f.tick),
        Some(u64::MAX - 10)
    );
    assert_eq!(exact_feed.drain_ready(u64::MAX).len(), 1);
}

#[test]
fn redaction_truth_table_and_ticker_spoiler_firewall_hold() {
    let inputs = overlay_inputs();

    // Exhaustive 2x2x2 truth table across decklists_visible, delay_cleared, caster_mode.
    for decklists_visible in [false, true] {
        for delay_cleared in [false, true] {
            for caster_mode in [false, true] {
                let exposed_len =
                    overlay_exposed_decklist_len(decklists_visible, delay_cleared, caster_mode, 99);
                assert_eq!(exposed_len, if decklists_visible { 99 } else { 0 });

                let frame_age_ticks = if delay_cleared { 10 } else { 9 };
                let cfg = BroadcastOverlayConfig {
                    delay_ticks: 10,
                    frame_age_ticks,
                    decklists_visible,
                    caster_mode,
                    spoiler_book_index: OVERLAY_SPOILER_BOOK_5A_INDEX - 1,
                    ante_enabled: false,
                    locked_wager_shards: 0,
                };
                let overlay = build_commander_broadcast_overlay(&inputs, "Clean ticker", cfg);
                assert_eq!(overlay.delay_cleared, delay_cleared);
                let expect_hands = delay_cleared && caster_mode;
                for seat in &overlay.seats {
                    assert_eq!(seat.visible_hand_cards.is_empty(), !expect_hands);
                    assert_eq!(seat.visible_decklist_cards.len(), exposed_len);
                    assert_eq!(seat.library_count, 1);
                    assert_eq!(seat.decklist_size, 99);
                }
            }
        }
    }

    // Construct gated spoiler test strings without emitting any literal gated token.
    let leetspeak = concat!("N", "1", "h", "1", "l", "u", "x");
    let zero_width = concat!("n", "i", "\u{200B}", "h", "i", "l", "u", "x");
    let bidi_rev = concat!("\u{202E}", "x", "u", "l", "i", "h", "i", "n");
    let fullwidth = concat!(
        "\u{FF2E}", "\u{FF49}", "\u{FF48}", "\u{FF49}", "\u{FF4C}", "\u{FF55}", "\u{FF58}"
    );
    for attempt in [leetspeak, zero_width, bidi_rev, fullwidth] {
        let (line, redacted) = scrub_overlay_ticker_ascii(attempt, 4);
        assert!(redacted, "spoiler attempt must be redacted");
        assert_eq!(line, OVERLAY_TICKER_REDACTED);
    }

    // Unlocked at Book 5A index (>= 5) and caps raw ASCII length strictly.
    let long_clean = "A".repeat(MAX_OVERLAY_TICKER_LEN + 45);
    let (capped, redacted) = scrub_overlay_ticker_ascii(&long_clean, OVERLAY_SPOILER_BOOK_5A_INDEX);
    assert!(!redacted);
    assert_eq!(capped.len(), MAX_OVERLAY_TICKER_LEN);

    // Control characters are stripped and non-ASCII whitespace folds to space.
    let (sanitized, redacted) = scrub_overlay_ticker_ascii("Turn\t3\x07\u{00A0}Play!", 4);
    assert!(!redacted);
    assert_eq!(sanitized, "Turn 3 Play!");
    assert!(sanitized.is_ascii());

    // Player display name is also scrubbed by the spoiler firewall prior to Book 5A.
    let mut poisoned = overlay_inputs();
    poisoned[0].display_name = leetspeak.to_owned();
    let cfg = BroadcastOverlayConfig {
        delay_ticks: 1,
        frame_age_ticks: 1,
        decklists_visible: false,
        caster_mode: false,
        spoiler_book_index: 3,
        ante_enabled: true,
        locked_wager_shards: 250,
    };
    let overlay = build_commander_broadcast_overlay(&poisoned, "Pod live", cfg);
    assert_eq!(overlay.seats[0].display_name, OVERLAY_TICKER_REDACTED);
}

#[test]
fn integer_bounds_overflow_safety_and_deterministic_digest_parity() {
    // 4-seat chart BPS apportionment stays overflow-safe at u32::MAX extremes.
    let max_all = normalize_four_seat_chart_bps([u32::MAX; 4]);
    assert_eq!(max_all, [2_500, 2_500, 2_500, 2_500]);
    assert_eq!(
        validate_win_prob_bps_distribution(&max_all),
        Ok(u32::from(TOTAL_WIN_PROB_BPS))
    );

    let single_max = normalize_four_seat_chart_bps([u32::MAX, 0, 0, 0]);
    assert_eq!(single_max, [TOTAL_WIN_PROB_BPS, 0, 0, 0]);

    // Top-deck odds and BPS clamp remain bounded at u32::MAX.
    let max_odds = compute_top_deck_odds_bps(u32::MAX, u32::MAX);
    assert_eq!(max_odds.draw_bps, TOTAL_WIN_PROB_BPS);
    assert_eq!(max_odds.miss_bps, 0);
    assert_eq!(clamp_bps(u32::MAX), TOTAL_WIN_PROB_BPS);

    // Deterministic overlay digest parity and sensitivity.
    let inputs = overlay_inputs();
    let base_cfg = BroadcastOverlayConfig {
        delay_ticks: 10,
        frame_age_ticks: 10,
        decklists_visible: false,
        caster_mode: false,
        spoiler_book_index: 4,
        ante_enabled: true,
        locked_wager_shards: 100,
    };
    let o1 = build_commander_broadcast_overlay(&inputs, "Match start", base_cfg);
    let o2 = build_commander_broadcast_overlay(&inputs, "Match start", base_cfg);
    assert_eq!(o1, o2);
    assert_eq!(o1.overlay_digest_hex, o2.overlay_digest_hex);
    assert_eq!(o1.overlay_digest_hex.len(), 16);

    let o_diff_ticker = build_commander_broadcast_overlay(&inputs, "Turn 2", base_cfg);
    assert_ne!(o1.overlay_digest_hex, o_diff_ticker.overlay_digest_hex);

    let o_diff_escrow = build_commander_broadcast_overlay(
        &inputs,
        "Match start",
        BroadcastOverlayConfig {
            locked_wager_shards: 200,
            ..base_cfg
        },
    );
    assert_ne!(o1.overlay_digest_hex, o_diff_escrow.overlay_digest_hex);

    // JSON round-trip parity for overlay, caster projection, and full showcase report.
    let o_json = serde_json::to_string(&o1).expect("encode overlay");
    let o_back: CommanderBroadcastOverlay = serde_json::from_str(&o_json).expect("decode overlay");
    assert_eq!(o_back, o1);

    let proj = project_caster_frame_redacted(
        &anti_snipe_frame(5),
        10,
        5,
        DecklistPrivacyMode::RevealCommandersOnly,
        SpectatorOverlayMode::CasterHandRevealDelayed,
    )
    .expect("cleared projection");
    let p_json = serde_json::to_string(&proj).expect("encode projection");
    let p_back: CasterRedactedProjection =
        serde_json::from_str(&p_json).expect("decode projection");
    assert_eq!(p_back, proj);

    let report_a = simulate_spectator_broadcast_showcase();
    let report_b = simulate_spectator_broadcast_showcase();
    assert_eq!(report_a, report_b);
    let r_json = serde_json::to_string(&report_a).expect("encode report");
    let r_back: SpectatorBroadcastReport = serde_json::from_str(&r_json).expect("decode report");
    assert_eq!(r_back, report_a);
}
