#![forbid(unsafe_code)]

use ef_live_match_spectator_hud::{
    AntiGhostDelayRing, AntiGhostFrame, BroadcastAccessMode, MAX_TICKER_LEN, SeatWinProbInput,
    SpectatorSeatRaw, TOTAL_WIN_PROB_BPS, compute_win_prob_bps, normalize_4seat_win_prob_bps,
    scrub_spoiler_text,
};

#[test]
fn anti_ghost_delay_redacts_hidden_zones_and_conserves_win_probs() {
    let mut ring = AntiGhostDelayRing::new(120, 4).expect("ring");
    ring.push(AntiGhostFrame {
        tick: 100,
        turn: 3,
        seats: vec![SpectatorSeatRaw {
            seat_id: 1,
            life: 40,
            public_board: vec!["Sol Ring".to_owned()],
            hand_cards: vec!["HIDDEN_HAND".to_owned()],
            face_down_cards: vec!["HIDDEN_MORPH".to_owned()],
            library_order: vec!["HIDDEN_LIBRARY".to_owned()],
            decklist_cards: vec!["HIDDEN_DECKLIST".to_owned()],
        }],
    })
    .expect("push");

    assert!(
        ring.project_latest(219, BroadcastAccessMode::PublicDelayed, false)
            .is_none()
    );
    let view = ring
        .project_latest(220, BroadcastAccessMode::PublicDelayed, false)
        .expect("delayed view");
    let seat = &view.seats[0];
    assert!(seat.visible_hand_cards.is_empty());
    assert!(seat.visible_face_down_cards.is_empty());
    assert!(seat.visible_library_order.is_empty());
    assert!(seat.visible_decklist_cards.is_empty());

    let p = normalize_4seat_win_prob_bps([u16::MAX, u16::MAX, 1, 0]);
    let total: u32 = p.iter().map(|&x| u32::from(x)).sum();
    assert_eq!(total, u32::from(TOTAL_WIN_PROB_BPS));

    let seats = vec![
        SeatWinProbInput {
            seat_id: 1,
            display_name: "Seat 1".to_owned(),
            life: 40,
            board_power: 10,
            board_toughness: 10,
            hand_count: 5,
            open_mana: 4,
            commander_damage_taken: 0,
            poison_counters: 0,
            is_monarch: true,
            has_initiative: false,
        },
        SeatWinProbInput {
            seat_id: 2,
            display_name: "Seat 2".to_owned(),
            life: 40,
            board_power: 0,
            board_toughness: 0,
            hand_count: 3,
            open_mana: 2,
            commander_damage_taken: 99,
            poison_counters: 99,
            is_monarch: false,
            has_initiative: false,
        },
    ];
    let dist = compute_win_prob_bps(&seats);
    let sum: u32 = dist.iter().map(|d| u32::from(d.win_prob_bps)).sum();
    assert_eq!(sum, u32::from(TOTAL_WIN_PROB_BPS));
}

#[test]
fn ticker_scrub_blocks_obfuscated_spoiler_and_enforces_ascii_limit() {
    let obfuscated = concat!("ni\u{200b}hi", "\u{0301}lux");
    let (clean, redacted) = scrub_spoiler_text(obfuscated, 2);
    assert!(redacted);
    assert!(clean.is_ascii());
    assert!(clean.len() <= MAX_TICKER_LEN);

    let rlo = format!(
        "\u{202e}{}",
        concat!("ni", "hilux").chars().rev().collect::<String>()
    );
    let (clean_rlo, redacted_rlo) = scrub_spoiler_text(&rlo, 3);
    assert!(redacted_rlo);
    assert!(clean_rlo.is_ascii());
    assert!(clean_rlo.len() <= MAX_TICKER_LEN);
}
