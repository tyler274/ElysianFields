//! G140 QA verification suite for `ef-live-match-spectator-hud`.
//!
//! Covers HUD state transitions, hidden-hand and fog-of-war redaction (including
//! `u64::MAX` overflow safety), caster overlay clamping and ticker truncation,
//! extreme-input win-probability conservation, malformed JSON rejection, and
//! deterministic digest parity.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_live_match_spectator_hud::{
    AntiGhostDelayRing, AntiGhostError, AntiGhostFrame, AntiSnipeRingBuffer, BroadcastAccessMode,
    BroadcastSpectatorHud, COMMANDER_SEAT_COUNT, CommanderFowConfig, CommanderSeatSnapshot,
    CommanderSpectatorDelayBuffer, DeckCardCategory, DecklistEntry, DecklistRedactionMode,
    DelayBufferError, HighlightKind, MAX_ANTI_GHOST_CAPACITY, MAX_DELAY_TICKS, MAX_TICKER_LEN,
    SeatWinProbInput, SeatZoneState, SpectatorHudError, SpectatorSeatRaw, TOTAL_WIN_PROB_BPS,
    build_decklist_sidebar, build_spoiler_safe_ticker_line, compute_win_prob_bps,
    is_tick_visible_anti_ghost, project_frame_stripped, scrub_spoiler_text,
    showcase_live_match_spectator_hud, spectator_exposes_decklist_pure,
    spectator_exposes_private_cards_pure,
};

fn seat_input(seat_id: u8, life: i32) -> SeatWinProbInput {
    SeatWinProbInput {
        seat_id,
        display_name: format!("P{seat_id}"),
        life,
        board_power: 3,
        board_toughness: 3,
        hand_count: 4,
        open_mana: 2,
        commander_damage_taken: 0,
        poison_counters: 0,
        is_monarch: false,
        has_initiative: false,
    }
}

fn commander_seat(seat_id: u8, life: i32, power: u32) -> CommanderSeatSnapshot {
    CommanderSeatSnapshot {
        seat_id,
        display_name: format!("Seat{seat_id}"),
        win_prob_input: SeatWinProbInput {
            seat_id,
            display_name: format!("Seat{seat_id}"),
            life,
            board_power: power,
            board_toughness: power,
            hand_count: 5,
            open_mana: 3,
            commander_damage_taken: 0,
            poison_counters: 0,
            is_monarch: false,
            has_initiative: false,
        },
        public_cards: vec![format!("PUBLIC_{seat_id}")],
        hand_cards: vec![format!("SECRET_HAND_{seat_id}")],
        library_order: vec![format!("SECRET_LIB_{seat_id}")],
        face_down_cards: vec![format!("SECRET_FACE_DOWN_{seat_id}")],
        private_decklist: vec![format!("SECRET_DECK_{seat_id}")],
    }
}

fn four_commander_seats(power_a: u32) -> [CommanderSeatSnapshot; COMMANDER_SEAT_COUNT] {
    [
        commander_seat(1, 40, power_a),
        commander_seat(2, 40, 2),
        commander_seat(3, 40, 2),
        commander_seat(4, 40, 2),
    ]
}

fn sample_deck() -> Vec<DecklistEntry> {
    vec![
        DecklistEntry {
            card_name: "Plains".to_owned(),
            category: DeckCardCategory::Land,
            registered_count: 4,
        },
        DecklistEntry {
            card_name: "Swords".to_owned(),
            category: DeckCardCategory::Removal,
            registered_count: 2,
        },
    ]
}

fn sample_raw_frame(tick: u64) -> AntiGhostFrame {
    AntiGhostFrame {
        tick,
        turn: 4,
        seats: vec![SpectatorSeatRaw {
            seat_id: 1,
            life: 36,
            public_board: vec!["Sol Ring".to_owned()],
            hand_cards: vec!["Hidden Card".to_owned()],
            face_down_cards: vec!["Hidden Morph".to_owned()],
            library_order: vec!["Hidden Top".to_owned()],
            decklist_cards: vec!["Sol Ring".to_owned(), "Hidden Card".to_owned()],
        }],
    }
}

#[test]
fn qa_hud_state_transitions_draw_horizon_and_bookmark_access_gates() {
    assert!(matches!(
        BroadcastSpectatorHud::new("bad-delay", MAX_DELAY_TICKS + 1, 8),
        Err(SpectatorHudError::Delay(
            DelayBufferError::DelayOutOfRange { .. }
        ))
    ));
    assert!(matches!(
        BroadcastSpectatorHud::new("bad-cap", 0, 0),
        Err(SpectatorHudError::Delay(DelayBufferError::ZeroCapacity))
    ));

    let mut hud = BroadcastSpectatorHud::new("qa-transitions", 60, 16).expect("valid hud");
    assert!(!hud.is_caster_live_enabled());
    hud.register_decklist(1, sample_deck());

    // Draw horizon 0 must clamp to at least 1.
    hud.set_draw_horizon(0);

    let zones = BTreeMap::from([(
        1,
        SeatZoneState {
            public_revealed: BTreeMap::from([("Plains".to_owned(), 1)]),
            private_hand: BTreeMap::from([("Swords".to_owned(), 1)]),
            hand_count: 1,
        },
    )]);
    hud.ingest_frame(0, 1, 0, 1, vec![seat_input(1, 40)], zones.clone(), None)
        .expect("frame 0");
    hud.ingest_frame(100, 3, 100, 1, vec![seat_input(1, 30)], zones, None)
        .expect("frame 100");
    hud.add_bookmark("bm-0", 0, 1, 0, HighlightKind::CommanderCast, "early", 1);
    hud.add_bookmark(
        "bm-100",
        100,
        3,
        100,
        HighlightKind::LethalThreat,
        "late",
        1,
    );

    // Delay 60 at current tick 100 exposes tick 0 (cutoff = 40) and withholds tick 100.
    let v_pub = hud
        .latest_view(BroadcastAccessMode::PublicDelayed)
        .expect("tick 0 visible");
    assert_eq!(v_pub.tick, 0);
    assert_eq!(v_pub.odds_tickers[&1].draw_count, 1);
    assert!(!v_pub.sidebars[&1].exposes_hand_identities());
    assert!(matches!(
        hud.view_at_tick(100, BroadcastAccessMode::PublicDelayed),
        Err(SpectatorHudError::Delay(
            DelayBufferError::WithheldByDelay { .. }
        ))
    ));
    assert!(matches!(
        hud.view_at_tick(999, BroadcastAccessMode::Replay),
        Err(SpectatorHudError::Delay(DelayBufferError::FrameNotFound {
            requested_tick: 999
        }))
    ));
    assert_eq!(
        hud.visible_sparkline(BroadcastAccessMode::PublicDelayed)
            .len(),
        1
    );

    // Tightening delay to 150 hides even tick 0 until relaxed again.
    hud.set_delay_ticks(150).expect("set delay 150");
    assert_eq!(hud.delay_ticks(), 150);
    assert!(
        hud.latest_view(BroadcastAccessMode::PublicDelayed)
            .is_none()
    );
    assert!(
        hud.visible_sparkline(BroadcastAccessMode::PublicDelayed)
            .is_empty()
    );

    // Without override, CasterLive falls back to PublicDelayed and stays hidden under delay 150.
    assert!(hud.latest_view(BroadcastAccessMode::CasterLive).is_none());
}

#[test]
fn qa_hud_caster_override_and_ring_monotonic_current_tick() {
    let mut hud = BroadcastSpectatorHud::new("qa-override", 120, 8).expect("valid hud");
    hud.register_decklist(1, sample_deck());
    let zones = BTreeMap::from([(
        1,
        SeatZoneState {
            public_revealed: BTreeMap::new(),
            private_hand: BTreeMap::from([("Swords".to_owned(), 1)]),
            hand_count: 1,
        },
    )]);
    hud.ingest_frame(0, 1, 0, 1, vec![seat_input(1, 40)], zones.clone(), None)
        .expect("frame 0");
    hud.ingest_frame(200, 4, 200, 1, vec![seat_input(1, 25)], zones, None)
        .expect("frame 200");

    // Disabled override -> falls back to PublicDelayed (tick 0, redacted).
    let off_a = hud
        .latest_view(BroadcastAccessMode::CasterLive)
        .expect("off_a");
    assert_eq!(off_a.access_mode, BroadcastAccessMode::PublicDelayed);
    assert_eq!(off_a.tick, 0);
    assert!(!off_a.sidebars[&1].exposes_hand_identities());

    // Enabled override -> live tick 200, unredacted.
    hud.set_caster_live_override(true);
    let on = hud
        .latest_view(BroadcastAccessMode::CasterLive)
        .expect("on");
    assert_eq!(on.access_mode, BroadcastAccessMode::CasterLive);
    assert_eq!(on.tick, 200);
    assert!(on.sidebars[&1].exposes_hand_identities());

    // Re-disabling override returns strictly to PublicDelayed.
    hud.set_caster_live_override(false);
    let off_b = hud
        .latest_view(BroadcastAccessMode::CasterLive)
        .expect("off_b");
    assert_eq!(off_b.access_mode, BroadcastAccessMode::PublicDelayed);
    assert_eq!(off_b.tick, 0);
    assert!(!off_b.sidebars[&1].exposes_hand_identities());

    // AntiSnipeRingBuffer keeps current_tick monotonic when given an older tick.
    let mut ring = AntiSnipeRingBuffer::new(10, 4).expect("ring");
    ring.push(50, "fifty");
    ring.push(20, "twenty");
    assert_eq!(ring.current_tick(), Some(50));
    assert_eq!(ring.public_cutoff_tick(), Some(40));
}

#[test]
fn qa_hidden_hand_redaction_and_anti_ghost_u64_max_safety() {
    // Overflow-safe boundary checks near u64::MAX and future ticks.
    assert!(is_tick_visible_anti_ghost(u64::MAX, u64::MAX, 0));
    assert!(!is_tick_visible_anti_ghost(u64::MAX, u64::MAX, 1));
    assert!(!is_tick_visible_anti_ghost(u64::MAX - 9, u64::MAX, 10));
    assert!(is_tick_visible_anti_ghost(u64::MAX - 10, u64::MAX, 10));
    assert!(!is_tick_visible_anti_ghost(u64::MAX, u64::MAX - 1, 0));

    // Rejects strictly decreasing ticks and honors MAX_ANTI_GHOST_CAPACITY.
    let mut ring = AntiGhostDelayRing::new(30, MAX_ANTI_GHOST_CAPACITY).expect("max cap ring");
    ring.push(sample_raw_frame(100)).expect("push 100");
    assert!(matches!(
        ring.push(sample_raw_frame(99)),
        Err(AntiGhostError::NonMonotonicTick {
            frame_tick: 99,
            last_tick: 100
        })
    ));
    assert!(
        ring.project_latest(99, BroadcastAccessMode::CasterLive, true)
            .is_none()
    );
    assert!(
        ring.project_latest(99, BroadcastAccessMode::Replay, true)
            .is_none()
    );
    assert!(
        ring.project_latest(129, BroadcastAccessMode::PublicDelayed, false)
            .is_none()
    );
    assert!(
        ring.project_latest(130, BroadcastAccessMode::PublicDelayed, false)
            .is_some()
    );

    // Exhaustive matrix across all 4 access modes x decklists_visible.
    let frame = sample_raw_frame(50);
    for mode in [
        BroadcastAccessMode::PublicDelayed,
        BroadcastAccessMode::PublicLiveRedacted,
        BroadcastAccessMode::CasterLive,
        BroadcastAccessMode::Replay,
    ] {
        for deck_vis in [false, true] {
            let proj = project_frame_stripped(&frame, 200, 30, mode, deck_vis);
            let show_private = spectator_exposes_private_cards_pure(mode);
            let show_deck = spectator_exposes_decklist_pure(mode, deck_vis);
            assert_eq!(show_deck, deck_vis);
            assert_eq!(
                proj.redaction_mode,
                if show_private && show_deck {
                    DecklistRedactionMode::UnredactedCaster
                } else {
                    DecklistRedactionMode::RedactedPublic
                }
            );
            let s = &proj.seats[0];
            assert_eq!(!s.visible_hand_cards.is_empty(), show_private);
            assert_eq!(!s.visible_face_down_cards.is_empty(), show_private);
            assert_eq!(!s.visible_decklist_cards.is_empty(), show_deck);
            // Library order is never exposed in any mode.
            assert!(s.visible_library_order.is_empty());
        }
    }

    // Sidebar clamps revealed counts to registered_count without underflow.
    let over_zones = SeatZoneState {
        public_revealed: BTreeMap::from([("Plains".to_owned(), 99)]),
        private_hand: BTreeMap::from([("Swords".to_owned(), 99)]),
        hand_count: 99,
    };
    let sb = build_decklist_sidebar(
        1,
        &sample_deck(),
        &over_zones,
        DecklistRedactionMode::UnredactedCaster,
    );
    assert_eq!(sb.find_card("Plains").expect("plains").drawn_count, 4);
    assert_eq!(sb.find_card("Plains").expect("plains").remaining_count, 0);
    assert_eq!(sb.find_card("Swords").expect("swords").drawn_count, 2);
    assert_eq!(sb.find_card("Swords").expect("swords").remaining_count, 0);
    assert_eq!(sb.total_drawn, sb.total_registered);
    assert_eq!(sb.total_remaining, 0);
}

#[test]
fn qa_caster_overlay_clamping_ticker_truncation_and_spoiler_bounds() {
    let clamped = CommanderFowConfig {
        delay_ticks: u64::MAX,
        decklists_visible: false,
        replay_unlocked: false,
        max_frames: 0,
        max_sparkline_points: 0,
        spoiler_book_index: 1,
    }
    .sanitized();
    assert_eq!(clamped.delay_ticks, MAX_DELAY_TICKS);
    assert_eq!(clamped.max_frames, 1);
    assert_eq!(clamped.max_sparkline_points, 1);

    // Single-slot buffer evicts cleanly and reports no swing with < 2 points.
    let mut buf = CommanderSpectatorDelayBuffer::new(CommanderFowConfig {
        delay_ticks: 0,
        max_frames: 1,
        max_sparkline_points: 1,
        ..CommanderFowConfig::default()
    });
    buf.ingest_frame(1, 1, 1, four_commander_seats(2), None);
    assert!(buf.biggest_visible_swing().is_none());
    buf.ingest_frame(2, 2, 1, four_commander_seats(20), None);
    assert!(buf.visible_frame_at_tick(1).is_none());
    assert!(buf.visible_frame_at_tick(2).is_some());
    assert_eq!(buf.visible_sparkline().len(), 1);
    assert!(buf.biggest_visible_swing().is_none());

    // Ticker truncation & ASCII/control sanitization.
    let long_input = "A".repeat(MAX_TICKER_LEN + 50);
    let (trunc, redacted) = scrub_spoiler_text(&long_input, 1);
    assert!(!redacted);
    assert_eq!(trunc.len(), MAX_TICKER_LEN);

    let (ctrl_clean, ctrl_redacted) = scrub_spoiler_text("Hi\x07\nworld\u{2605}", 1);
    assert!(!ctrl_redacted);
    assert!(ctrl_clean.is_ascii());
    assert!(!ctrl_clean.chars().any(|c| c.is_ascii_control()));

    // Ticker bps suffix formatting and spoiler book 4 vs 5 boundary.
    let no_swing = build_spoiler_safe_ticker_line(10, 2, "Astra", "Draws", 0, 4);
    assert!(!no_swing.text.contains("bps"));
    let with_swing = build_spoiler_safe_ticker_line(10, 2, "Astra", "Swings", 1250, 4);
    assert!(with_swing.text.contains("+1250 bps"));

    let gated = concat!("ni", "hilux");
    let blocked = build_spoiler_safe_ticker_line(10, 2, "Aha", gated, -300, 4);
    assert!(blocked.spoiler_redacted);
    assert!(!blocked.text.to_ascii_lowercase().contains(gated));
    let unblocked = build_spoiler_safe_ticker_line(10, 2, "Aha", gated, -300, 5);
    assert!(!unblocked.spoiler_redacted);
    assert!(unblocked.text.to_ascii_lowercase().contains(gated));

    // Extreme SeatWinProbInput values never overflow and always sum to TOTAL_WIN_PROB_BPS.
    let extreme_a = SeatWinProbInput {
        seat_id: 1,
        display_name: "Max".to_owned(),
        life: i32::MAX,
        board_power: u32::MAX,
        board_toughness: u32::MAX,
        hand_count: u32::MAX,
        open_mana: u32::MAX,
        commander_damage_taken: i32::MIN,
        poison_counters: 0,
        is_monarch: true,
        has_initiative: true,
    };
    let extreme_b = SeatWinProbInput {
        seat_id: 2,
        display_name: "Min".to_owned(),
        life: i32::MIN,
        board_power: u32::MAX,
        board_toughness: u32::MAX,
        hand_count: u32::MAX,
        open_mana: u32::MAX,
        commander_damage_taken: i32::MAX,
        poison_counters: u32::MAX,
        is_monarch: false,
        has_initiative: false,
    };
    let probs = compute_win_prob_bps(&[extreme_a, extreme_b]);
    let total: u32 = probs.iter().map(|p| u32::from(p.win_prob_bps)).sum();
    assert_eq!(total, u32::from(TOTAL_WIN_PROB_BPS));
    assert!(!probs[0].eliminated && probs[0].win_prob_bps == TOTAL_WIN_PROB_BPS);
    assert!(probs[1].eliminated && probs[1].win_prob_bps == 0);
}

#[test]
fn qa_deterministic_digests_and_malformed_json_rejection() {
    assert!(matches!(
        BroadcastSpectatorHud::from_json(""),
        Err(SpectatorHudError::Json(_))
    ));
    assert!(matches!(
        BroadcastSpectatorHud::from_json("{not valid json"),
        Err(SpectatorHudError::Json(_))
    ));

    let mut hud = BroadcastSpectatorHud::new("qa-digest", 30, 8).expect("valid hud");
    hud.register_decklist(1, sample_deck());
    hud.ingest_frame(0, 1, 0, 1, vec![seat_input(1, 40)], BTreeMap::new(), None)
        .expect("ingest");
    let base_digest = hud.fnv1a_64_digest().expect("base digest");
    assert_ne!(base_digest, 0);

    let json = hud.to_json().expect("json");
    let restored = BroadcastSpectatorHud::from_json(&json).expect("restore");
    assert_eq!(restored.fnv1a_64_digest().expect("restored"), base_digest);

    hud.set_draw_horizon(3);
    assert_ne!(hud.fnv1a_64_digest().expect("horizon digest"), base_digest);
    hud.set_delay_ticks(90).expect("delay");
    let delay_digest = hud.fnv1a_64_digest().expect("delay digest");
    assert_ne!(delay_digest, base_digest);

    // CommanderSpectatorDelayBuffer & ProjectedCommanderFrame digest sensitivity.
    let mut cbuf = CommanderSpectatorDelayBuffer::new(CommanderFowConfig {
        delay_ticks: 0,
        decklists_visible: false,
        ..CommanderFowConfig::default()
    });
    cbuf.ingest_frame(5, 1, 1, four_commander_seats(4), Some("Play".to_owned()));
    let c_digest_closed = cbuf.digest_fnv1a64();
    let f_closed = cbuf.latest_visible_frame().expect("closed").digest_fnv1a64;
    assert_ne!(c_digest_closed, 0);
    assert_ne!(f_closed, 0);

    cbuf.set_decklists_visible(true);
    let c_digest_open = cbuf.digest_fnv1a64();
    let f_open = cbuf.latest_visible_frame().expect("open").digest_fnv1a64;
    assert_ne!(c_digest_closed, c_digest_open);
    assert_ne!(f_closed, f_open);

    // Anti-ghost stripped projection digest sensitivity.
    let raw = sample_raw_frame(20);
    let p_closed = project_frame_stripped(&raw, 100, 30, BroadcastAccessMode::PublicDelayed, false);
    let p_open = project_frame_stripped(&raw, 100, 30, BroadcastAccessMode::PublicDelayed, true);
    let p_caster = project_frame_stripped(&raw, 100, 30, BroadcastAccessMode::CasterLive, true);
    assert_ne!(p_closed.digest, p_open.digest);
    assert_ne!(p_open.digest, p_caster.digest);

    // Repeated showcase runs are byte-identical with matching digest.
    let s1 = showcase_live_match_spectator_hud();
    let s2 = showcase_live_match_spectator_hud();
    assert_eq!(s1.snapshot_json, s2.snapshot_json);
    assert_eq!(s1.digest_fnv1a_64, s2.digest_fnv1a_64);
}
