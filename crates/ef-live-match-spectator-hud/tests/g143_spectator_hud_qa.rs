#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_live_match_spectator_hud::{
    AntiGhostDelayRing, AntiGhostError, AntiGhostFrame, BroadcastAccessMode, BroadcastSpectatorHud,
    DeckCardCategory, DecklistEntry, DecklistRedactionMode, MAX_ANTI_GHOST_CAPACITY,
    MAX_DELAY_TICKS, ODDS_SCALE_BPS, SeatWinProbInput, SeatZoneState, SpectatorHudError,
    SpectatorSeatRaw, TOTAL_WIN_PROB_BPS, ZoneVisibilityClass, hypergeometric_at_least_one_bps,
    is_tick_visible_anti_ghost, normalize_4seat_win_prob_bps, project_frame_stripped,
    scrub_spoiler_text, should_expose_zone, spectator_exposes_decklist_pure,
    spectator_exposes_private_cards_pure,
};

fn sample_raw_frame(tick: u64, turn: u32) -> AntiGhostFrame {
    AntiGhostFrame {
        tick,
        turn,
        seats: vec![SpectatorSeatRaw {
            seat_id: 0,
            life: 40,
            public_board: vec!["Sol Ring".to_owned()],
            hand_cards: vec!["Force of Will".to_owned(), "Secret Tutor".to_owned()],
            face_down_cards: vec!["Cloaked Threat".to_owned()],
            library_order: vec!["Top Card Alpha".to_owned(), "Second Card Beta".to_owned()],
            decklist_cards: vec!["Sol Ring".to_owned(), "Force of Will".to_owned()],
        }],
    }
}

#[test]
fn g143_anti_ghost_ring_bounds_and_hidden_zone_zero_leak() {
    assert!(matches!(
        AntiGhostDelayRing::new(MAX_DELAY_TICKS + 1, 8),
        Err(AntiGhostError::InvalidDelayTicks { .. })
    ));
    assert!(matches!(
        AntiGhostDelayRing::new(60, 0),
        Err(AntiGhostError::InvalidCapacity { .. })
    ));
    assert!(matches!(
        AntiGhostDelayRing::new(60, MAX_ANTI_GHOST_CAPACITY + 1),
        Err(AntiGhostError::InvalidCapacity { .. })
    ));

    assert!(!is_tick_visible_anti_ghost(200, 199, 0));
    assert!(!is_tick_visible_anti_ghost(100, 279, 180));
    assert!(is_tick_visible_anti_ghost(100, 280, 180));
    assert!(!spectator_exposes_private_cards_pure(
        BroadcastAccessMode::PublicDelayed
    ));
    assert!(!spectator_exposes_private_cards_pure(
        BroadcastAccessMode::PublicLiveRedacted
    ));
    assert!(!spectator_exposes_decklist_pure(
        BroadcastAccessMode::CasterLive,
        false
    ));

    let mut ring = AntiGhostDelayRing::new(180, 2).expect("valid ring");
    ring.push(sample_raw_frame(100, 1)).expect("push 100");
    assert!(matches!(
        ring.push(sample_raw_frame(100, 1)),
        Err(AntiGhostError::NonMonotonicTick { .. })
    ));
    assert!(matches!(
        ring.push(sample_raw_frame(99, 1)),
        Err(AntiGhostError::NonMonotonicTick { .. })
    ));
    ring.push(sample_raw_frame(200, 2)).expect("push 200");
    // Capacity is 2; pushing 300 evicts tick 100.
    ring.push(sample_raw_frame(300, 3)).expect("push 300");
    assert_eq!(ring.len(), 2);
    assert_eq!(ring.evicted_count(), 1);

    // At now_tick 379, tick 200 is still withheld (379 - 200 = 179 < 180).
    assert!(
        ring.project_latest(379, BroadcastAccessMode::PublicDelayed, false)
            .is_none()
    );
    assert!(matches!(
        ring.project_tick(200, 379, BroadcastAccessMode::PublicDelayed, false),
        Err(AntiGhostError::WithheldByDelay { .. })
    ));

    // At now_tick 380, tick 200 clears delay but private/decklist/library remain stripped.
    let stripped = ring
        .project_latest(380, BroadcastAccessMode::PublicDelayed, false)
        .expect("tick 200 visible");
    assert_eq!(stripped.frame_tick, 200);
    assert_eq!(
        stripped.redaction_mode,
        DecklistRedactionMode::RedactedPublic
    );
    let seat = &stripped.seats[0];
    assert_eq!(seat.hand_count, 2);
    assert_eq!(seat.face_down_count, 1);
    assert_eq!(seat.library_count, 2);
    assert!(seat.visible_hand_cards.is_empty());
    assert!(seat.visible_face_down_cards.is_empty());
    assert!(seat.visible_decklist_cards.is_empty());
    assert!(seat.visible_library_order.is_empty());

    // Even authorized casters never receive ordered library sequences.
    let caster = project_frame_stripped(
        &sample_raw_frame(200, 2),
        200,
        180,
        BroadcastAccessMode::CasterLive,
        true,
    );
    assert_eq!(
        caster.redaction_mode,
        DecklistRedactionMode::UnredactedCaster
    );
    assert_eq!(caster.seats[0].visible_hand_cards.len(), 2);
    assert!(caster.seats[0].visible_library_order.is_empty());
}

#[test]
fn g143_hud_caster_override_degrades_fail_closed_and_roundtrips() {
    let mut hud = BroadcastSpectatorHud::new("g143-match-01", 120, 8).expect("valid hud");
    assert!(matches!(
        hud.set_delay_ticks(MAX_DELAY_TICKS + 1),
        Err(SpectatorHudError::Delay(_))
    ));
    hud.register_decklist(
        0,
        vec![
            DecklistEntry {
                card_name: "Island".to_owned(),
                category: DeckCardCategory::Land,
                registered_count: 10,
            },
            DecklistEntry {
                card_name: "Counterspell".to_owned(),
                category: DeckCardCategory::Removal,
                registered_count: 2,
            },
        ],
    );

    let mut zones = BTreeMap::new();
    zones.insert(
        0,
        SeatZoneState {
            public_revealed: BTreeMap::from([("Island".to_owned(), 2)]),
            private_hand: BTreeMap::from([("Counterspell".to_owned(), 1)]),
            hand_count: 1,
        },
    );

    assert!(matches!(
        hud.ingest_frame(50, 1, 50, 0, Vec::new(), BTreeMap::new(), None),
        Err(SpectatorHudError::EmptySeats)
    ));

    let seat_input = SeatWinProbInput {
        seat_id: 0,
        display_name: "Stelle".to_owned(),
        life: 40,
        board_power: 10,
        board_toughness: 10,
        hand_count: 1,
        open_mana: 4,
        commander_damage_taken: 0,
        poison_counters: 0,
        is_monarch: false,
        has_initiative: false,
    };
    hud.ingest_frame(
        100,
        1,
        100,
        0,
        vec![seat_input.clone()],
        zones.clone(),
        None,
    )
    .expect("ingest 100");
    hud.ingest_frame(150, 2, 150, 0, vec![seat_input], zones, None)
        .expect("ingest 150");

    // With caster_live_override disabled, CasterLive degrades to PublicDelayed.
    assert!(hud.latest_view(BroadcastAccessMode::CasterLive).is_none());
    let public_live = hud
        .latest_view(BroadcastAccessMode::PublicLiveRedacted)
        .expect("public live redacted");
    assert_eq!(public_live.tick, 150);
    assert!(!public_live.odds_tickers[&0].includes_private_hand);
    assert!(!public_live.sidebars[&0].exposes_hand_identities());
    assert_eq!(
        public_live.sidebars[&0]
            .find_card("Counterspell")
            .expect("row")
            .in_hand_count,
        None
    );

    // JSON round-trip preserves exact FNV-1a digest.
    let d1 = hud.fnv1a_64_digest().expect("digest 1");
    let json = hud.to_json().expect("to json");
    let restored = BroadcastSpectatorHud::from_json(&json).expect("from json");
    let d2 = restored.fnv1a_64_digest().expect("digest 2");
    assert_eq!(d1, d2);
}

#[test]
fn g143_zone_matrix_odds_bounds_and_spoiler_scrub() {
    for zone in ZoneVisibilityClass::ALL {
        assert!(should_expose_zone(zone, 0, 180, false, true));
        assert!(!should_expose_zone(zone, 179, 180, true, false));
        if zone.is_hidden() {
            assert!(!should_expose_zone(zone, 180, 180, false, false));
            assert!(should_expose_zone(zone, 180, 180, true, false));
        } else {
            assert!(should_expose_zone(zone, 180, 180, false, false));
        }
    }

    assert_eq!(hypergeometric_at_least_one_bps(0, 1, 1), 0);
    assert_eq!(hypergeometric_at_least_one_bps(10, 0, 5), 0);
    assert_eq!(hypergeometric_at_least_one_bps(10, 4, 0), 0);
    assert_eq!(hypergeometric_at_least_one_bps(10, 5, 6), ODDS_SCALE_BPS);
    assert!(hypergeometric_at_least_one_bps(60, 4, 1) <= ODDS_SCALE_BPS);

    assert_eq!(normalize_4seat_win_prob_bps([0, 0, 0, 0]), [0, 0, 0, 0]);
    let probs = normalize_4seat_win_prob_bps([1, 2, 3, 4]);
    let sum: u32 = probs.iter().map(|&p| u32::from(p)).sum();
    assert_eq!(sum, u32::from(TOTAL_WIN_PROB_BPS));

    let gated_alias = concat!("Nihi", "lux");
    let (scrubbed, redacted) = scrub_spoiler_text(&format!("Echo of {gated_alias}"), 1);
    assert!(redacted);
    assert!(!scrubbed.to_ascii_lowercase().contains(gated_alias));
    assert!(scrubbed.is_ascii());
}
