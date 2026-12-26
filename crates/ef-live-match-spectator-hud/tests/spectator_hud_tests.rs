//! Comprehensive tests for `ef-live-match-spectator-hud`.

use std::collections::BTreeMap;

use ef_live_match_spectator_hud::{
    AntiSnipeRingBuffer, BroadcastAccessMode, BroadcastSpectatorHud, DeckCardCategory,
    DecklistEntry, DecklistRedactionMode, DelayBufferError, HighlightKind, LETHAL_COMMANDER_DAMAGE,
    LETHAL_POISON_COUNTERS, MAX_DELAY_TICKS, ODDS_SCALE_BPS, SeatWinProbInput, SeatZoneState,
    SpectatorHudError, TOTAL_WIN_PROB_BPS, build_decklist_sidebar, compute_top_deck_odds,
    compute_win_prob_bps, extract_seat_sparkline, fnv1a_64, hypergeometric_at_least_one_bps,
    showcase_live_match_spectator_hud,
};

fn base_seat(seat_id: u8, life: i32) -> SeatWinProbInput {
    SeatWinProbInput {
        seat_id,
        display_name: format!("Seat {seat_id}"),
        life,
        board_power: 4,
        board_toughness: 4,
        hand_count: 4,
        open_mana: 3,
        commander_damage_taken: 0,
        poison_counters: 0,
        is_monarch: false,
        has_initiative: false,
    }
}

fn sum_bps(probs: &[ef_live_match_spectator_hud::SeatWinProb]) -> u32 {
    probs.iter().map(|p| u32::from(p.win_prob_bps)).sum()
}

fn sample_deck() -> Vec<DecklistEntry> {
    vec![
        DecklistEntry {
            card_name: "Forest".to_owned(),
            category: DeckCardCategory::Land,
            registered_count: 10,
        },
        DecklistEntry {
            card_name: "Beast Within".to_owned(),
            category: DeckCardCategory::Removal,
            registered_count: 3,
        },
        DecklistEntry {
            card_name: "Wrath of God".to_owned(),
            category: DeckCardCategory::BoardWipe,
            registered_count: 2,
        },
        DecklistEntry {
            card_name: "Craterhoof Behemoth".to_owned(),
            category: DeckCardCategory::Wincon,
            registered_count: 1,
        },
        DecklistEntry {
            card_name: "Cultivate".to_owned(),
            category: DeckCardCategory::Other,
            registered_count: 4,
        },
    ]
}

// ---------- Win-probability bar tests ----------

#[test]
fn win_prob_conserved_2p_equal() {
    let probs = compute_win_prob_bps(&[base_seat(1, 20), base_seat(2, 20)]);
    assert_eq!(probs.len(), 2);
    assert_eq!(sum_bps(&probs), u32::from(TOTAL_WIN_PROB_BPS));
    assert_eq!(probs[0].win_prob_bps, 5_000);
    assert_eq!(probs[1].win_prob_bps, 5_000);
}

#[test]
fn win_prob_conserved_4p_equal() {
    let seats = [
        base_seat(1, 40),
        base_seat(2, 40),
        base_seat(3, 40),
        base_seat(4, 40),
    ];
    let probs = compute_win_prob_bps(&seats);
    assert_eq!(probs.len(), 4);
    assert_eq!(sum_bps(&probs), u32::from(TOTAL_WIN_PROB_BPS));
    assert!(probs.iter().all(|p| p.win_prob_bps == 2_500));
}

#[test]
fn win_prob_conserved_across_prime_and_asymmetric_states() {
    let mut s1 = base_seat(1, 37);
    s1.board_power = 19;
    s1.hand_count = 7;
    s1.is_monarch = true;
    let mut s2 = base_seat(2, 13);
    s2.commander_damage_taken = 14;
    s2.poison_counters = 3;
    let mut s3 = base_seat(3, 29);
    s3.open_mana = 9;
    s3.has_initiative = true;
    let s4 = base_seat(4, 2);

    let probs = compute_win_prob_bps(&[s4.clone(), s2.clone(), s1.clone(), s3.clone()]);
    assert_eq!(sum_bps(&probs), u32::from(TOTAL_WIN_PROB_BPS));
    // Sorted deterministically by seat_id regardless of input order.
    let ids: Vec<u8> = probs.iter().map(|p| p.seat_id).collect();
    assert_eq!(ids, vec![1, 2, 3, 4]);
    let same = compute_win_prob_bps(&[s1, s2, s3, s4]);
    assert_eq!(probs, same);
}

#[test]
fn win_prob_empty_returns_empty() {
    assert!(compute_win_prob_bps(&[]).is_empty());
}

#[test]
fn win_prob_eliminated_by_life_commander_and_poison() {
    let mut life_out = base_seat(1, 0);
    life_out.board_power = 50;
    let mut cmdr_out = base_seat(2, 40);
    cmdr_out.commander_damage_taken = LETHAL_COMMANDER_DAMAGE;
    let mut poison_out = base_seat(3, 40);
    poison_out.poison_counters = LETHAL_POISON_COUNTERS;
    let survivor = base_seat(4, 1);

    let probs = compute_win_prob_bps(&[life_out, cmdr_out, poison_out, survivor]);
    assert_eq!(sum_bps(&probs), u32::from(TOTAL_WIN_PROB_BPS));
    assert!(probs[0].eliminated && probs[0].win_prob_bps == 0);
    assert!(probs[1].eliminated && probs[1].win_prob_bps == 0);
    assert!(probs[2].eliminated && probs[2].win_prob_bps == 0);
    assert!(!probs[3].eliminated && probs[3].win_prob_bps == TOTAL_WIN_PROB_BPS);
}

#[test]
fn win_prob_all_eliminated_splits_evenly_and_conserves() {
    let seats = [
        base_seat(1, 0),
        base_seat(2, -5),
        base_seat(3, 0),
        base_seat(4, -1),
    ];
    let probs = compute_win_prob_bps(&seats);
    assert_eq!(sum_bps(&probs), u32::from(TOTAL_WIN_PROB_BPS));
    assert!(probs.iter().all(|p| p.eliminated));
    assert!(probs.iter().all(|p| p.win_prob_bps == 2_500));
}

#[test]
fn win_prob_monarch_and_initiative_boost_share() {
    let plain = base_seat(1, 40);
    let mut monarch = base_seat(2, 40);
    monarch.is_monarch = true;
    let mut initiative = base_seat(3, 40);
    initiative.has_initiative = true;
    let mut both = base_seat(4, 40);
    both.is_monarch = true;
    both.has_initiative = true;

    let probs = compute_win_prob_bps(&[plain, monarch, initiative, both]);
    assert_eq!(sum_bps(&probs), u32::from(TOTAL_WIN_PROB_BPS));
    assert!(probs[1].win_prob_bps > probs[0].win_prob_bps);
    assert!(probs[2].win_prob_bps > probs[1].win_prob_bps);
    assert!(probs[3].win_prob_bps > probs[2].win_prob_bps);
}

#[test]
fn win_prob_commander_damage_and_poison_reduce_share_monotonically() {
    let healthy = base_seat(1, 40);
    let mut damaged = base_seat(2, 40);
    damaged.commander_damage_taken = 15;
    let mut poisoned = base_seat(3, 40);
    poisoned.poison_counters = 8;

    let probs = compute_win_prob_bps(&[healthy, damaged, poisoned]);
    assert_eq!(sum_bps(&probs), u32::from(TOTAL_WIN_PROB_BPS));
    assert!(probs[0].win_prob_bps > probs[1].win_prob_bps);
    assert!(probs[0].win_prob_bps > probs[2].win_prob_bps);
}

#[test]
fn win_prob_sparkline_tracks_turn_history() {
    let mut hud = BroadcastSpectatorHud::new("spark-test", 0, 16).unwrap();
    hud.ingest_frame(
        1,
        1,
        10,
        1,
        vec![base_seat(1, 40), base_seat(2, 40)],
        BTreeMap::new(),
        None,
    )
    .unwrap();
    let mut strong = base_seat(1, 40);
    strong.board_power = 25;
    strong.is_monarch = true;
    hud.ingest_frame(
        2,
        2,
        20,
        2,
        vec![strong, base_seat(2, 25)],
        BTreeMap::new(),
        None,
    )
    .unwrap();

    let spark = hud.visible_sparkline(BroadcastAccessMode::Replay);
    let line = extract_seat_sparkline(&spark.into_iter().cloned().collect::<Vec<_>>(), 1);
    assert_eq!(line.len(), 2);
    assert_eq!(line[0].0, 1);
    assert_eq!(line[1].0, 2);
    assert!(line[1].1 > line[0].1);
}

// ---------- Top-deck odds ticker tests ----------

#[test]
fn hypergeometric_edge_cases() {
    assert_eq!(hypergeometric_at_least_one_bps(0, 0, 1), 0);
    assert_eq!(hypergeometric_at_least_one_bps(60, 0, 3), 0);
    assert_eq!(hypergeometric_at_least_one_bps(60, 10, 0), 0);
    assert_eq!(hypergeometric_at_least_one_bps(10, 10, 1), ODDS_SCALE_BPS);
    assert_eq!(hypergeometric_at_least_one_bps(10, 4, 7), ODDS_SCALE_BPS);
    assert_eq!(hypergeometric_at_least_one_bps(4, 1, 1), 2_500);
    assert_eq!(hypergeometric_at_least_one_bps(10, 2, 2), 3_778);
}

#[test]
fn hypergeometric_monotonic_in_successes_and_draws() {
    let mut prev = 0;
    for k in 0..=15 {
        let p = hypergeometric_at_least_one_bps(60, k, 2);
        assert!(p >= prev, "odds dropped at k={k}: {p} < {prev}");
        prev = p;
    }

    let mut prev_d = 0;
    for d in 0..=10 {
        let p = hypergeometric_at_least_one_bps(40, 4, d);
        assert!(p >= prev_d, "odds dropped at d={d}: {p} < {prev_d}");
        prev_d = p;
    }
}

#[test]
fn top_deck_odds_empty_library_returns_zero_probability() {
    let deck = vec![DecklistEntry {
        card_name: "Sol Ring".to_owned(),
        category: DeckCardCategory::Wincon,
        registered_count: 1,
    }];
    let zones = SeatZoneState {
        public_revealed: BTreeMap::from([("Sol Ring".to_owned(), 1)]),
        private_hand: BTreeMap::new(),
        hand_count: 0,
    };
    let ticker = compute_top_deck_odds(1, &deck, &zones, 1, &[], false);
    assert_eq!(ticker.unseen_pool_size, 0);
    assert!(ticker.entries.iter().all(|e| e.probability_bps == 0));
}

#[test]
fn top_deck_odds_private_hand_changes_remaining_only_when_allowed() {
    let deck = sample_deck();
    let zones = SeatZoneState {
        public_revealed: BTreeMap::from([("Forest".to_owned(), 4)]),
        private_hand: BTreeMap::from([("Craterhoof Behemoth".to_owned(), 1)]),
        hand_count: 1,
    };

    let public_ticker = compute_top_deck_odds(
        1,
        &deck,
        &zones,
        1,
        &["Craterhoof Behemoth".to_owned()],
        false,
    );
    let caster_ticker = compute_top_deck_odds(
        1,
        &deck,
        &zones,
        1,
        &["Craterhoof Behemoth".to_owned()],
        true,
    );

    assert_eq!(public_ticker.unseen_pool_size, 16);
    assert_eq!(caster_ticker.unseen_pool_size, 15);
    assert!(!public_ticker.includes_private_hand);
    assert!(caster_ticker.includes_private_hand);

    let pub_hoof = public_ticker
        .entries
        .iter()
        .find(|e| e.category == DeckCardCategory::NamedOut("Craterhoof Behemoth".to_owned()))
        .unwrap();
    let cast_hoof = caster_ticker
        .entries
        .iter()
        .find(|e| e.category == DeckCardCategory::NamedOut("Craterhoof Behemoth".to_owned()))
        .unwrap();
    assert_eq!(pub_hoof.remaining_copies, 1);
    assert!(pub_hoof.probability_bps > 0);
    assert_eq!(cast_hoof.remaining_copies, 0);
    assert_eq!(cast_hoof.probability_bps, 0);
}

#[test]
fn top_deck_odds_zero_remaining_category_has_zero_bps() {
    let deck = sample_deck();
    let zones = SeatZoneState {
        public_revealed: BTreeMap::from([("Wrath of God".to_owned(), 2)]),
        private_hand: BTreeMap::new(),
        hand_count: 0,
    };
    let ticker = compute_top_deck_odds(1, &deck, &zones, 3, &[], false);
    let wipes = ticker
        .entries
        .iter()
        .find(|e| e.category == DeckCardCategory::BoardWipe)
        .unwrap();
    assert_eq!(wipes.remaining_copies, 0);
    assert_eq!(wipes.probability_bps, 0);
}

// ---------- Caster decklist sidebar tests ----------

#[test]
fn sidebar_unredacted_counts_remaining_accurately() {
    let deck = sample_deck();
    let zones = SeatZoneState {
        public_revealed: BTreeMap::from([("Forest".to_owned(), 3), ("Beast Within".to_owned(), 1)]),
        private_hand: BTreeMap::from([("Forest".to_owned(), 2), ("Wrath of God".to_owned(), 1)]),
        hand_count: 3,
    };

    let sb = build_decklist_sidebar(1, &deck, &zones, DecklistRedactionMode::UnredactedCaster);
    assert_eq!(sb.total_registered, 20);
    assert_eq!(sb.total_drawn, 7);
    assert_eq!(sb.total_remaining, 13);
    assert_eq!(sb.public_hand_count, 3);
    assert!(sb.exposes_hand_identities());

    let forest = sb.find_card("Forest").unwrap();
    assert_eq!(forest.total_count, 10);
    assert_eq!(forest.drawn_count, 5);
    assert_eq!(forest.in_hand_count, Some(2));
    assert_eq!(forest.remaining_count, 5);
}

#[test]
fn sidebar_redacted_hides_hand_identities_and_prevents_subtraction_leak() {
    let deck = sample_deck();
    let zones = SeatZoneState {
        public_revealed: BTreeMap::from([("Forest".to_owned(), 3)]),
        private_hand: BTreeMap::from([("Craterhoof Behemoth".to_owned(), 1)]),
        hand_count: 1,
    };

    let sb = build_decklist_sidebar(1, &deck, &zones, DecklistRedactionMode::RedactedPublic);
    assert!(!sb.exposes_hand_identities());
    assert_eq!(sb.total_registered, 20);
    assert_eq!(sb.total_drawn, 3);
    assert_eq!(sb.total_remaining, 17);
    assert_eq!(sb.public_hand_count, 1);

    let hoof = sb.find_card("Craterhoof Behemoth").unwrap();
    assert_eq!(hoof.in_hand_count, None);
    assert_eq!(hoof.drawn_count, 0);
    assert_eq!(hoof.remaining_count, 1);
}

#[test]
fn sidebar_category_group_totals_match_rows() {
    let deck = sample_deck();
    let zones = SeatZoneState {
        public_revealed: BTreeMap::from([("Forest".to_owned(), 4), ("Cultivate".to_owned(), 2)]),
        private_hand: BTreeMap::new(),
        hand_count: 0,
    };
    let sb = build_decklist_sidebar(2, &deck, &zones, DecklistRedactionMode::UnredactedCaster);
    for g in &sb.groups {
        let sum_total: u32 = g.cards.iter().map(|c| c.total_count).sum();
        let sum_drawn: u32 = g.cards.iter().map(|c| c.drawn_count).sum();
        let sum_rem: u32 = g.cards.iter().map(|c| c.remaining_count).sum();
        assert_eq!(g.total_count, sum_total);
        assert_eq!(g.drawn_count, sum_drawn);
        assert_eq!(g.remaining_count, sum_rem);
    }
}

// ---------- Anti-snipe delay ring buffer tests ----------

#[test]
fn delay_buffer_validates_bounds() {
    assert_eq!(
        AntiSnipeRingBuffer::<u32>::new(MAX_DELAY_TICKS + 1, 10).unwrap_err(),
        DelayBufferError::DelayOutOfRange {
            requested: MAX_DELAY_TICKS + 1,
            max_allowed: MAX_DELAY_TICKS,
        }
    );
    assert_eq!(
        AntiSnipeRingBuffer::<u32>::new(0, 0).unwrap_err(),
        DelayBufferError::ZeroCapacity
    );
    let mut ok = AntiSnipeRingBuffer::<u32>::new(MAX_DELAY_TICKS, 4).unwrap();
    assert_eq!(ok.delay_ticks(), MAX_DELAY_TICKS);
    assert!(ok.set_delay_ticks(0).is_ok());
    assert!(ok.set_delay_ticks(MAX_DELAY_TICKS + 5).is_err());
}

#[test]
fn delay_buffer_withholds_all_frames_during_cold_start() {
    let mut buf = AntiSnipeRingBuffer::new(180, 32).unwrap();
    buf.push(0, "t0");
    buf.push(60, "t60");
    buf.push(179, "t179");

    assert_eq!(buf.public_cutoff_tick(), None);
    assert_eq!(buf.latest_visible(BroadcastAccessMode::PublicDelayed), None);
    assert!(
        buf.visible_frames(BroadcastAccessMode::PublicDelayed)
            .is_empty()
    );
    assert!(matches!(
        buf.get_tick(0, BroadcastAccessMode::PublicDelayed),
        Err(DelayBufferError::WithheldByDelay { .. })
    ));
    // Live redacted & caster/replay bypass delay.
    assert_eq!(
        buf.latest_visible(BroadcastAccessMode::PublicLiveRedacted),
        Some((179, &"t179"))
    );
    assert_eq!(
        buf.latest_visible(BroadcastAccessMode::CasterLive),
        Some((179, &"t179"))
    );
    assert_eq!(
        buf.latest_visible(BroadcastAccessMode::Replay),
        Some((179, &"t179"))
    );
}

#[test]
fn delay_buffer_enforces_exact_cutoff_tick() {
    let mut buf = AntiSnipeRingBuffer::new(100, 32).unwrap();
    for tick in [0, 50, 100, 150, 200, 250] {
        buf.push(tick, tick);
    }
    assert_eq!(buf.public_cutoff_tick(), Some(150));
    assert_eq!(
        buf.latest_visible(BroadcastAccessMode::PublicDelayed),
        Some((150, &150))
    );
    assert!(
        buf.get_tick(150, BroadcastAccessMode::PublicDelayed)
            .is_ok()
    );
    assert!(matches!(
        buf.get_tick(200, BroadcastAccessMode::PublicDelayed),
        Err(DelayBufferError::WithheldByDelay {
            requested_tick: 200,
            cutoff_tick: 150,
            current_tick: 250,
            delay_ticks: 100,
        })
    ));
    assert_eq!(buf.get_tick(250, BroadcastAccessMode::CasterLive), Ok(&250));
}

#[test]
fn delay_buffer_evicts_oldest_at_capacity() {
    let mut buf = AntiSnipeRingBuffer::new(0, 3).unwrap();
    buf.push(1, "a");
    buf.push(2, "b");
    buf.push(3, "c");
    buf.push(4, "d");

    assert_eq!(buf.len(), 3);
    assert_eq!(buf.index_of_tick(1), None);
    assert_eq!(buf.index_of_tick(2), Some(0));
    assert!(matches!(
        buf.get_tick(1, BroadcastAccessMode::Replay),
        Err(DelayBufferError::FrameNotFound { requested_tick: 1 })
    ));
}

#[test]
fn hud_caster_live_override_defaults_to_delayed_until_enabled() {
    let mut hud = BroadcastSpectatorHud::new("override-test", 120, 16).unwrap();
    hud.register_decklist(1, sample_deck());
    let z = BTreeMap::from([(
        1,
        SeatZoneState {
            public_revealed: BTreeMap::new(),
            private_hand: BTreeMap::from([("Craterhoof Behemoth".to_owned(), 1)]),
            hand_count: 1,
        },
    )]);
    hud.ingest_frame(0, 1, 0, 1, vec![base_seat(1, 40)], z.clone(), None)
        .unwrap();
    hud.ingest_frame(200, 5, 200, 1, vec![base_seat(1, 20)], z, None)
        .unwrap();

    // Without override, CasterLive falls back to PublicDelayed (redacted & delayed).
    let before = hud.latest_view(BroadcastAccessMode::CasterLive).unwrap();
    assert_eq!(before.tick, 0);
    assert_eq!(before.access_mode, BroadcastAccessMode::PublicDelayed);
    assert!(!before.sidebars[&1].exposes_hand_identities());

    // With override enabled, CasterLive sees live tick 200 with full hand visibility.
    hud.set_caster_live_override(true);
    let after = hud.latest_view(BroadcastAccessMode::CasterLive).unwrap();
    assert_eq!(after.tick, 200);
    assert_eq!(after.access_mode, BroadcastAccessMode::CasterLive);
    assert!(after.sidebars[&1].exposes_hand_identities());
}

#[test]
fn hud_public_live_redacted_shows_current_tick_without_hand_leak() {
    let mut hud = BroadcastSpectatorHud::new("live-redacted", 300, 16).unwrap();
    hud.register_decklist(1, sample_deck());
    let z = BTreeMap::from([(
        1,
        SeatZoneState {
            public_revealed: BTreeMap::new(),
            private_hand: BTreeMap::from([("Wrath of God".to_owned(), 1)]),
            hand_count: 1,
        },
    )]);
    hud.ingest_frame(50, 2, 50, 1, vec![base_seat(1, 35)], z, None)
        .unwrap();

    assert!(
        hud.latest_view(BroadcastAccessMode::PublicDelayed)
            .is_none()
    );
    let live = hud
        .latest_view(BroadcastAccessMode::PublicLiveRedacted)
        .unwrap();
    assert_eq!(live.tick, 50);
    assert!(!live.sidebars[&1].exposes_hand_identities());
    assert!(!live.odds_tickers[&1].includes_private_hand);
}

// ---------- Highlight bookmarks tests ----------

#[test]
fn highlight_bookmarks_cover_all_six_kinds_and_jump_to_frame() {
    let mut hud = BroadcastSpectatorHud::new("bm-test", 100, 32).unwrap();
    for tick in [0, 50, 100, 150, 200, 250] {
        hud.ingest_frame(
            tick,
            (tick / 50) as u32 + 1,
            tick,
            1,
            vec![base_seat(1, 40), base_seat(2, 40)],
            BTreeMap::new(),
            Some(format!("tick-{tick}")),
        )
        .unwrap();
    }

    let kinds = [
        (0, HighlightKind::CommanderCast, "Commander Cast"),
        (50, HighlightKind::CounterWar, "Counter War"),
        (100, HighlightKind::BoardWipe, "Board Wipe"),
        (150, HighlightKind::Betrayal, "Betrayal"),
        (200, HighlightKind::TopdeckOut, "Top-Deck Out"),
        (250, HighlightKind::LethalThreat, "Lethal Threat"),
    ];
    for (idx, (tick, kind, expected_label)) in kinds.into_iter().enumerate() {
        assert_eq!(kind.label(), expected_label);
        let bm = hud
            .add_bookmark(
                format!("bm-{idx}"),
                tick,
                idx as u32 + 1,
                tick,
                kind,
                expected_label,
                1,
            )
            .unwrap();
        assert_eq!(bm.frame_index, idx);
    }

    // Public cutoff is 250 - 100 = 150: bookmarks at 200 & 250 are withheld.
    let pub_bms = hud.visible_bookmarks(BroadcastAccessMode::PublicDelayed);
    assert_eq!(pub_bms.len(), 4);
    assert!(pub_bms.iter().all(|b| b.tick <= 150));

    let jumped = hud
        .jump_to_bookmark("bm-3", BroadcastAccessMode::PublicDelayed)
        .unwrap();
    assert_eq!(jumped.tick, 150);

    assert!(matches!(
        hud.jump_to_bookmark("bm-5", BroadcastAccessMode::PublicDelayed),
        Err(SpectatorHudError::Delay(
            DelayBufferError::WithheldByDelay { .. }
        ))
    ));
    assert!(matches!(
        hud.jump_to_bookmark("missing", BroadcastAccessMode::Replay),
        Err(SpectatorHudError::BookmarkNotFound { .. })
    ));

    let replay_jumped = hud
        .jump_to_bookmark("bm-5", BroadcastAccessMode::Replay)
        .unwrap();
    assert_eq!(replay_jumped.tick, 250);
    assert_eq!(hud.bookmarks().by_kind(HighlightKind::BoardWipe).len(), 1);
}

#[test]
fn add_bookmark_returns_none_for_unbuffered_tick() {
    let mut hud = BroadcastSpectatorHud::new("no-tick", 0, 4).unwrap();
    assert!(
        hud.add_bookmark("bm-x", 999, 1, 999, HighlightKind::TopdeckOut, "ghost", 1)
            .is_none()
    );
}

// ---------- Serialization, digest, error, and showcase tests ----------

#[test]
fn json_roundtrip_and_fnv1a_digest_are_lossless_and_deterministic() {
    let mut hud = BroadcastSpectatorHud::new("roundtrip-pod", 90, 16).unwrap();
    hud.set_draw_horizon(2);
    hud.register_decklist(1, sample_deck());
    hud.set_named_outs(1, vec!["Beast Within".to_owned()]);
    hud.ingest_frame(
        0,
        1,
        0,
        1,
        vec![base_seat(1, 40), base_seat(2, 38)],
        BTreeMap::new(),
        Some("opening".to_owned()),
    )
    .unwrap();
    hud.add_bookmark("bm-0", 0, 1, 0, HighlightKind::CommanderCast, "cmdr", 1);

    let json = hud.to_json().unwrap();
    let digest = hud.fnv1a_64_digest().unwrap();
    let restored = BroadcastSpectatorHud::from_json(&json).unwrap();

    assert_eq!(restored, hud);
    assert_eq!(restored.fnv1a_64_digest().unwrap(), digest);
    assert_eq!(restored.to_json().unwrap(), json);

    // Mutating state must change the digest.
    let mut mutated = restored;
    mutated.set_caster_live_override(true);
    assert_ne!(mutated.fnv1a_64_digest().unwrap(), digest);
}

#[test]
fn fnv1a_64_known_vectors() {
    assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert_ne!(fnv1a_64(b"abc"), fnv1a_64(b"abd"));
}

#[test]
fn ingest_empty_seats_rejected() {
    let mut hud = BroadcastSpectatorHud::new("empty-seats", 0, 4).unwrap();
    assert_eq!(
        hud.ingest_frame(0, 1, 0, 1, vec![], BTreeMap::new(), None),
        Err(SpectatorHudError::EmptySeats)
    );
}

#[test]
fn showcase_verifies_all_subsystems() {
    let sc = showcase_live_match_spectator_hud();
    assert!(sc.win_prob_conservation_verified);
    assert!(sc.anti_snipe_redaction_verified);
    assert_eq!(sc.bookmark_count, 6);
    assert_eq!(sc.sparkline_len, 5);
    assert_eq!(sc.public_delayed_view.tick, 120);
    assert_eq!(sc.caster_live_view.tick, 240);
    assert_eq!(
        sc.public_delayed_view
            .win_probs
            .iter()
            .map(|p| u32::from(p.win_prob_bps))
            .sum::<u32>(),
        u32::from(TOTAL_WIN_PROB_BPS)
    );
    assert_eq!(
        sc.caster_live_view
            .win_probs
            .iter()
            .map(|p| u32::from(p.win_prob_bps))
            .sum::<u32>(),
        u32::from(TOTAL_WIN_PROB_BPS)
    );
    assert_eq!(fnv1a_64(sc.snapshot_json.as_bytes()), sc.digest_fnv1a_64);
}
