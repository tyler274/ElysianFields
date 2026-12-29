//! Integration tests for 4-seat Commander spectator delay buffer, fog-of-war
//! redaction, win-probability sparkline history, key-play bookmarks, and
//! spoiler-safe pure-ASCII narrator ticker hook.

use ef_live_match_spectator_hud::{
    COMMANDER_SEAT_COUNT, CommanderFowConfig, CommanderSeatSnapshot, CommanderSpectatorDelayBuffer,
    HighlightKind, REDACTED_TICKER_ALIAS, SeatWinProbInput, TOTAL_WIN_PROB_BPS,
    ZoneVisibilityClass, build_spoiler_safe_ticker_line, normalize_4seat_win_prob_bps,
    scrub_spoiler_text, should_expose_zone,
};

fn make_seat(seat_id: u8, name: &str, life: i32, power: u32) -> CommanderSeatSnapshot {
    CommanderSeatSnapshot {
        seat_id,
        display_name: name.to_string(),
        win_prob_input: SeatWinProbInput {
            seat_id,
            display_name: name.to_string(),
            life,
            board_power: power,
            board_toughness: power,
            hand_count: 5,
            open_mana: 4,
            commander_damage_taken: 0,
            poison_counters: 0,
            is_monarch: seat_id == 1,
            has_initiative: false,
        },
        public_cards: vec![format!("PUBLIC_COMMANDER_{seat_id}")],
        hand_cards: vec![format!("CANARY_HAND_SECRET_{seat_id}")],
        library_order: vec![format!("CANARY_LIBRARY_TOP_{seat_id}")],
        face_down_cards: vec![format!("CANARY_FACEDOWN_MORPH_{seat_id}")],
        private_decklist: vec![format!("CANARY_DECKLIST_99_{seat_id}")],
    }
}

fn four_seats(life1: i32, p1: u32, p2: u32) -> [CommanderSeatSnapshot; COMMANDER_SEAT_COUNT] {
    [
        make_seat(1, "Seat1", life1, p1),
        make_seat(2, "Seat2", 40, p2),
        make_seat(3, "Seat3", 38, 4),
        make_seat(4, "Seat4", 35, 3),
    ]
}

const ALL_CANARIES: &[&str] = &[
    "CANARY_HAND_SECRET_1",
    "CANARY_HAND_SECRET_2",
    "CANARY_LIBRARY_TOP_1",
    "CANARY_FACEDOWN_MORPH_3",
    "CANARY_DECKLIST_99_4",
];

#[test]
fn delay_buffer_withholds_frames_below_delay_and_redacts_hidden_zones() {
    let cfg = CommanderFowConfig {
        delay_ticks: 180,
        decklists_visible: false,
        replay_unlocked: false,
        max_frames: 64,
        max_sparkline_points: 64,
        spoiler_book_index: 2,
    };
    let mut buf = CommanderSpectatorDelayBuffer::new(cfg);

    let probs = buf.ingest_frame(
        10,
        1,
        1,
        four_seats(40, 2, 2),
        Some("Opening turn plays".to_string()),
    );
    let sum: u32 = probs.iter().map(|&p| u32::from(p)).sum();
    assert_eq!(sum, u32::from(TOTAL_WIN_PROB_BPS));

    // Before delay threshold (10 < 180), nothing is visible to public spectators.
    assert!(buf.latest_visible_frame().is_none());
    assert!(buf.visible_sparkline().is_empty());

    // Advance past delay threshold.
    buf.ingest_frame(
        200,
        3,
        2,
        four_seats(32, 12, 3),
        Some("Alpha strike".to_string()),
    );
    let vis = buf.latest_visible_frame().expect("frame 10 cleared delay");
    assert_eq!(vis.tick, 10);
    assert_eq!(vis.frame_age_ticks, 190);
    assert!(vis.satisfies_redaction_contract());
    assert!(!vis.leaks_any_hidden_canary(ALL_CANARIES));
    // Public zone stays visible; hidden counts remain accurate while names stay empty.
    assert_eq!(vis.seats[0].public_cards, vec!["PUBLIC_COMMANDER_1"]);
    assert_eq!(vis.seats[0].hand_count, 1);
    assert!(vis.seats[0].hand_cards.is_empty());
    assert!(vis.seats[0].library_order.is_empty());
    assert!(vis.seats[0].face_down_cards.is_empty());
    assert!(vis.seats[0].private_decklist.is_empty());
    assert!(buf.visible_frame_at_tick(200).is_none());

    // Enabling decklists_visible still keeps tick 200 withheld until delay clears,
    // while allowing tick 10 hidden zones to be projected.
    buf.set_decklists_visible(true);
    let vis_open = buf.latest_visible_frame().expect("frame 10 visible");
    assert_eq!(vis_open.tick, 10);
    assert!(!vis_open.seats[0].hidden_zones_redacted);
    assert_eq!(vis_open.seats[0].hand_cards, vec!["CANARY_HAND_SECRET_1"]);
    assert!(buf.visible_frame_at_tick(200).is_none());

    // Post-match replay unlocks tick 200 immediately.
    buf.set_replay_unlocked(true);
    let replay = buf.latest_visible_frame().expect("replay frame 200");
    assert_eq!(replay.tick, 200);
}

#[test]
fn sparkline_and_key_play_bookmarks_respect_delay_and_track_biggest_swing() {
    let cfg = CommanderFowConfig {
        delay_ticks: 10,
        decklists_visible: false,
        replay_unlocked: false,
        max_frames: 64,
        max_sparkline_points: 64,
        spoiler_book_index: 3,
    };
    let mut buf = CommanderSpectatorDelayBuffer::new(cfg);

    buf.ingest_frame(0, 1, 1, four_seats(40, 2, 2), None);
    buf.ingest_frame(
        10,
        2,
        2,
        four_seats(40, 20, 2),
        Some("Huge threat".to_string()),
    );
    buf.ingest_frame(
        20,
        3,
        3,
        four_seats(15, 2, 18),
        Some("Board wipe swing".to_string()),
    );

    buf.record_key_play(
        10,
        2,
        1,
        HighlightKind::CommanderCast,
        2200,
        "Commander lands",
    );
    buf.record_key_play(
        20,
        3,
        2,
        HighlightKind::BoardWipe,
        -3100,
        "Wrath clears board",
    );

    // Public cutoff is 20 - 10 = 10, so bookmark at tick 20 must stay hidden.
    let bm = buf.visible_bookmarks();
    assert_eq!(bm.len(), 1);
    assert_eq!(bm[0].tick, 10);

    let spark = buf.visible_sparkline();
    assert_eq!(spark.len(), 2);
    for point in &spark {
        assert_eq!(point.total_bps(), u32::from(TOTAL_WIN_PROB_BPS));
    }

    let (swing_tick, swing_seat, swing_delta) = buf.biggest_visible_swing().expect("swing present");
    assert_eq!(swing_tick, 10);
    assert_eq!(swing_seat, 1);
    assert!(swing_delta > 0);
}

#[test]
fn spoiler_safe_ticker_scrubs_gated_alias_and_non_ascii_characters() {
    let gated = concat!("ni", "hilux");
    let obf = format!("A {} twist!", concat!("N", "i-h_i l u x"));
    let (clean, redacted) = scrub_spoiler_text(&obf, 4);
    assert!(redacted);
    assert!(clean.is_ascii());
    assert!(!clean.to_ascii_lowercase().contains(gated));
    assert_eq!(clean, REDACTED_TICKER_ALIAS);

    let line =
        build_spoiler_safe_ticker_line(50, 4, "Aha", &format!("Mentions {gated} here"), 420, 2);
    assert!(line.spoiler_redacted);
    assert!(line.text.is_ascii());
    assert!(!line.text.to_ascii_lowercase().contains(gated));

    // Exact Book 4 (4, blocked) vs Book 5A (5, unlocked) boundary.
    let (book4_out, book4_redacted) = scrub_spoiler_text(&format!("Plot {gated}"), 4);
    assert!(book4_redacted);
    assert_eq!(book4_out, REDACTED_TICKER_ALIAS);

    let (book5a_out, book5a_redacted) = scrub_spoiler_text(&format!("Plot {gated}"), 5);
    assert!(!book5a_redacted);
    assert!(book5a_out.is_ascii());
    assert!(book5a_out.to_ascii_lowercase().contains(gated));
}

#[test]
fn spoiler_safe_ticker_blocks_unicode_homoglyphs_fullwidth_and_zero_width() {
    // Cyrillic small letter byelorussian-ukrainian i (\u{0456})
    let cyrillic = concat!("n", "\u{0456}", "h", "\u{0456}", "lux");
    let (out_cyr, red_cyr) = scrub_spoiler_text(&format!("Reveal {cyrillic}"), 4);
    assert!(red_cyr);
    assert_eq!(out_cyr, REDACTED_TICKER_ALIAS);
    assert!(out_cyr.is_ascii());

    // Fullwidth Latin small letter n (\u{FF4E})
    let fullwidth = concat!("\u{FF4E}", "ihilux");
    let (out_fw, red_fw) = scrub_spoiler_text(&format!("Reveal {fullwidth}"), 4);
    assert!(red_fw);
    assert_eq!(out_fw, REDACTED_TICKER_ALIAS);

    // Zero-width space (\u{200B}) and combining acute accent (\u{0301})
    let zwsp = concat!("n\u{200B}i\u{0301}", "h\u{200B}ilux");
    let (out_zw, red_zw) = scrub_spoiler_text(&format!("Reveal {zwsp}"), 4);
    assert!(red_zw);
    assert_eq!(out_zw, REDACTED_TICKER_ALIAS);

    // Book 5A (index 5) unlocks cleanly while sanitizing non-ASCII to pure ASCII.
    let unlocked = build_spoiler_safe_ticker_line(60, 5, "Aha", &format!("Note {fullwidth}"), 0, 5);
    assert!(!unlocked.spoiler_redacted);
    assert!(unlocked.text.is_ascii());
}

#[test]
fn digest_is_deterministic_and_matches_redaction_and_probability_bounds() {
    let cfg = CommanderFowConfig::default();
    let mut b1 = CommanderSpectatorDelayBuffer::new(cfg);
    let mut b2 = CommanderSpectatorDelayBuffer::new(cfg);
    b1.ingest_frame(
        200,
        2,
        1,
        four_seats(40, 5, 3),
        Some("Turn two".to_string()),
    );
    b2.ingest_frame(
        200,
        2,
        1,
        four_seats(40, 5, 3),
        Some("Turn two".to_string()),
    );
    assert_eq!(b1.digest_fnv1a64(), b2.digest_fnv1a64());

    // Exhaustive spot-check of zone predicate matching Harness 1.
    for zone in ZoneVisibilityClass::ALL {
        for (age, delay) in [(0u64, 10u64), (9, 10), (10, 10), (100, 10)] {
            for deck_vis in [false, true] {
                let exposed = should_expose_zone(zone, age, delay, deck_vis, false);
                if age < delay {
                    assert!(!exposed);
                }
                if zone.is_hidden() && !deck_vis {
                    assert!(!exposed);
                }
            }
        }
    }

    // Check probability normalization edge cases matching Harness 2.
    assert_eq!(normalize_4seat_win_prob_bps([0, 0, 0, 0]), [0, 0, 0, 0]);
    for sample in [
        [1u16, 1, 1, 1],
        [1, 0, 0, 0],
        [u16::MAX, u16::MAX, u16::MAX, u16::MAX],
        [3, 7, 11, 13],
    ] {
        let norm = normalize_4seat_win_prob_bps(sample);
        let sum: u32 = norm.iter().map(|&p| u32::from(p)).sum();
        assert_eq!(sum, u32::from(TOTAL_WIN_PROB_BPS));
    }
}
