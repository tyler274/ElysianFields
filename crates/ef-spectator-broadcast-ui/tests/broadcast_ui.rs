//! Integration tests for delayed caster overlay, win-probability curves, and clip reels.

use ef_arena_table_ux::{
    ComboLoopBanner, LoopAction, StackCluster, StackOverlayLayout, StackVisualEntry,
};
use ef_commander_lobby::{DEFAULT_SPECTATOR_DELAY_TICKS, SeatZoneSnapshot};
use ef_mtg_rules::{CardDefId, PlayerId};
use ef_spectator_broadcast_ui::{
    BroadcastClipReel, BroadcastOverlayError, ClipBookmark, DelayedCasterFeed,
    LETHAL_COMMANDER_DAMAGE, MomentKind, MomentReelError, SeatBroadcastTelemetry,
    SpectatorOverlayMode, TOTAL_WIN_PROB_BPS, WinProbHistory, WinProbInput,
    bookmark_from_combo_banner, compute_win_probability_bps, simulate_spectator_broadcast_showcase,
    summarize_stack_highlight,
};

fn seat_snapshot(
    id: u32,
    hand: &[&str],
    library: &[&str],
    face_down_exile: &[&str],
) -> SeatZoneSnapshot {
    SeatZoneSnapshot {
        player_id: PlayerId(id),
        battlefield: vec!["Sol Ring".to_owned()],
        graveyard: vec![],
        exile_face_up: vec![],
        command_zone: vec![format!("Commander {id}")],
        stack: vec![],
        hand: hand.iter().map(|s| (*s).to_owned()).collect(),
        library_order: library.iter().map(|s| (*s).to_owned()).collect(),
        exile_face_down: face_down_exile.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn telemetry_row(
    id: u32,
    name: &str,
    life: i32,
    cmdr_dmg: i32,
    threat: u32,
) -> SeatBroadcastTelemetry {
    SeatBroadcastTelemetry {
        player_id: PlayerId(id),
        display_name: name.to_owned(),
        life,
        commander_damage_taken: cmdr_dmg,
        board_threat: threat,
    }
}

fn prob_input(id: u32, life: i32, hand: usize, threat: u32, cmdr_dmg: i32) -> WinProbInput {
    WinProbInput {
        player_id: PlayerId(id),
        life,
        hand_count: hand,
        board_threat: threat,
        commander_damage_taken: cmdr_dmg,
    }
}

fn sample_clip(id: &str, kind: MomentKind, start: u64, end: u64, players: &[u32]) -> ClipBookmark {
    ClipBookmark {
        bookmark_id: id.to_owned(),
        kind,
        tick_start: start,
        tick_end: end,
        headline: format!("Headline for {id}"),
        featured_players: players.iter().copied().map(PlayerId).collect(),
    }
}

#[test]
fn delay_gate_blocks_both_modes_before_delay_expiry() {
    let mut feed = DelayedCasterFeed::new(30);
    let seats = vec![
        seat_snapshot(1, &["SecretA"], &["TopA"], &["HiddenA"]),
        seat_snapshot(2, &["SecretB"], &["TopB"], &["HiddenB"]),
    ];
    let tel = vec![
        telemetry_row(1, "Alpha", 40, 0, 5),
        telemetry_row(2, "Beta", 40, 0, 5),
    ];
    feed.push_snapshot(10, &seats, &tel, PlayerId(1), None, None);

    assert!(
        feed.build_frame(0, SpectatorOverlayMode::DelayRedacted)
            .is_none()
    );
    assert!(
        feed.build_frame(39, SpectatorOverlayMode::DelayRedacted)
            .is_none()
    );
    assert!(
        feed.build_frame(39, SpectatorOverlayMode::CasterHandRevealDelayed)
            .is_none()
    );
    assert!(feed.latest_cleared_spectator_frame(39).is_none());
    assert_eq!(
        feed.latest_cleared_spectator_frame(40).map(|f| f.tick),
        Some(10)
    );
}

#[test]
fn delay_redacted_mode_never_reveals_hands_after_expiry() {
    let mut feed = DelayedCasterFeed::new(15);
    let seats = vec![
        seat_snapshot(1, &["Force of Will", "Island"], &["Top1"], &["Ex1"]),
        seat_snapshot(2, &["Lightning Bolt"], &["Top2"], &["Ex2"]),
    ];
    let tel = vec![
        telemetry_row(1, "Alpha", 38, 2, 10),
        telemetry_row(2, "Beta", 32, 0, 8),
    ];
    feed.push_snapshot(
        5,
        &seats,
        &tel,
        PlayerId(1),
        Some("Stack Spell".to_owned()),
        None,
    );

    let frame = feed
        .build_frame(20, SpectatorOverlayMode::DelayRedacted)
        .expect("frame must clear at tick 20");
    assert_eq!(frame.tick, 5);
    assert_eq!(frame.delay_ticks, 15);
    assert_eq!(frame.mode, SpectatorOverlayMode::DelayRedacted);
    assert!(!frame.has_revealed_hands());
    assert!(!frame.exposes_card_name("Force of Will"));
    assert!(!frame.exposes_card_name("Lightning Bolt"));
    assert_eq!(frame.seats[0].hand_count, 2);
    assert_eq!(frame.seats[1].hand_count, 1);
    assert_eq!(frame.total_win_prob_bps(), u32::from(TOTAL_WIN_PROB_BPS));
}

#[test]
fn caster_mode_reveals_only_cleared_frame_hands_not_newer_live_frame() {
    let mut feed = DelayedCasterFeed::new(20);
    let tel = vec![
        telemetry_row(1, "Alpha", 40, 0, 5),
        telemetry_row(2, "Beta", 40, 0, 5),
    ];
    let old_seats = vec![
        seat_snapshot(1, &["OldHand1"], &["OldTop1"], &["OldEx1"]),
        seat_snapshot(2, &["OldHand2"], &["OldTop2"], &["OldEx2"]),
    ];
    let live_seats = vec![
        seat_snapshot(1, &["LiveSecretCard"], &["LiveTop1"], &["LiveEx1"]),
        seat_snapshot(2, &["LiveOtherSecret"], &["LiveTop2"], &["LiveEx2"]),
    ];
    feed.push_snapshot(10, &old_seats, &tel, PlayerId(1), None, None);
    feed.push_snapshot(25, &live_seats, &tel, PlayerId(2), None, None);

    let caster_at_35 = feed
        .build_frame(35, SpectatorOverlayMode::CasterHandRevealDelayed)
        .expect("tick 10 must be cleared at tick 35");
    assert_eq!(caster_at_35.tick, 10);
    assert!(caster_at_35.exposes_card_name("OldHand1"));
    assert!(caster_at_35.exposes_card_name("OldHand2"));
    assert!(!caster_at_35.exposes_card_name("LiveSecretCard"));
    assert!(!caster_at_35.exposes_card_name("LiveOtherSecret"));

    let caster_at_45 = feed
        .build_frame(45, SpectatorOverlayMode::CasterHandRevealDelayed)
        .expect("tick 25 must be cleared at tick 45");
    assert_eq!(caster_at_45.tick, 25);
    assert!(caster_at_45.exposes_card_name("LiveSecretCard"));
    assert!(caster_at_45.exposes_card_name("LiveOtherSecret"));
}

#[test]
fn library_order_and_face_down_exile_never_leak_in_either_mode() {
    let mut feed = DelayedCasterFeed::new(DEFAULT_SPECTATOR_DELAY_TICKS);
    let seats = vec![
        seat_snapshot(
            1,
            &["PublicDelayedHand"],
            &["TopDeckSecret"],
            &["FaceDownSecret"],
        ),
        seat_snapshot(2, &["OtherDelayedHand"], &["OtherTop"], &["OtherFaceDown"]),
    ];
    let tel = vec![
        telemetry_row(1, "Alpha", 40, 0, 5),
        telemetry_row(2, "Beta", 40, 0, 5),
    ];
    feed.push_snapshot(1, &seats, &tel, PlayerId(1), None, None);

    for mode in [
        SpectatorOverlayMode::DelayRedacted,
        SpectatorOverlayMode::CasterHandRevealDelayed,
    ] {
        let frame = feed.build_frame(100, mode).expect("frame must clear");
        for forbidden in [
            "TopDeckSecret",
            "FaceDownSecret",
            "OtherTop",
            "OtherFaceDown",
        ] {
            assert!(!frame.exposes_card_name(forbidden));
        }
    }
}

#[test]
fn try_reveal_hand_at_rejects_live_tick_and_allows_cleared_tick() {
    let mut feed = DelayedCasterFeed::new(10);
    let seats = vec![seat_snapshot(1, &["Counterspell"], &["Top"], &["Ex"])];
    let tel = vec![telemetry_row(1, "Alpha", 40, 0, 4)];
    feed.push_snapshot(50, &seats, &tel, PlayerId(1), None, None);

    let err = feed
        .try_reveal_hand_at(59, 50, PlayerId(1))
        .expect_err("tick 50 must stay locked at current tick 59");
    assert_eq!(
        err,
        BroadcastOverlayError::FrameNotYetCleared {
            requested_tick: 50,
            current_tick: 59,
            delay_ticks: 10,
        }
    );

    let revealed = feed
        .try_reveal_hand_at(60, 50, PlayerId(1))
        .expect("tick 50 must clear at current tick 60");
    assert_eq!(revealed, vec!["Counterspell".to_owned()]);
}

#[test]
fn try_reveal_hand_at_reports_evicted_and_missing_seat_errors() {
    let mut feed = DelayedCasterFeed::new(2);
    let tel = vec![telemetry_row(1, "Alpha", 40, 0, 4)];
    for tick in 1..=10 {
        let seats = vec![seat_snapshot(1, &[&format!("Card{tick}")], &[], &[])];
        feed.push_snapshot(tick, &seats, &tel, PlayerId(1), None, None);
    }

    assert!(feed.buffered_len() <= 4);
    let missing_frame = feed.try_reveal_hand_at(20, 1, PlayerId(1));
    assert_eq!(
        missing_frame.expect_err("tick 1 must be evicted"),
        BroadcastOverlayError::FrameUnavailable { requested_tick: 1 }
    );

    let missing_seat = feed.try_reveal_hand_at(20, 10, PlayerId(99));
    assert_eq!(
        missing_seat.expect_err("seat 99 must not exist"),
        BroadcastOverlayError::SeatNotFound {
            tick: 10,
            player_id: PlayerId(99),
        }
    );
}

#[test]
fn summarize_stack_highlight_formats_loop_banner_cluster_and_empty() {
    let empty = StackOverlayLayout::default();
    assert_eq!(summarize_stack_highlight(&empty), None);

    let entry = StackVisualEntry {
        stack_id: 1,
        source_card_def: CardDefId("grapeshot".to_owned()),
        controller: PlayerId(1),
        ability_id: None,
        target_signature: "player:2".to_owned(),
        label: "Grapeshot".to_owned(),
        estimated_damage: 1,
        estimated_life_gain: 0,
        estimated_cards_drawn: 0,
        seat_color_hex: "#FFFFFF".to_owned(),
    };
    let clustered = StackOverlayLayout {
        clusters: vec![StackCluster {
            cluster_id: 1,
            count: 5,
            is_expanded: false,
            cumulative_damage: 5,
            cumulative_life_gain: 0,
            cumulative_cards_drawn: 0,
            cumulative_summary: "5 dmg".to_owned(),
            representative_entry: entry,
            member_ids: vec![1, 2, 3, 4, 5],
            resolves_rank: 1,
        }],
        ..StackOverlayLayout::default()
    };
    assert_eq!(
        summarize_stack_highlight(&clustered).as_deref(),
        Some("Grapeshot (x5: 5 dmg)")
    );

    let looped = StackOverlayLayout {
        loop_banners: vec![ComboLoopBanner {
            cluster_id: 1,
            trigger_label: "Astral Trigger".to_owned(),
            repetition_count: 12,
            cumulative_summary: "12 dmg".to_owned(),
            available_actions: vec![LoopAction::ResolveAllIdentical],
        }],
        ..clustered
    };
    assert_eq!(
        summarize_stack_highlight(&looped).as_deref(),
        Some("Astral Trigger (x12 loop: 12 dmg)")
    );
}

#[test]
fn win_prob_sums_to_10000_across_varied_multiplayer_states() {
    let cases = vec![
        vec![prob_input(1, 40, 7, 0, 0), prob_input(2, 40, 7, 0, 0)],
        vec![
            prob_input(1, 40, 7, 1, 0),
            prob_input(2, 40, 7, 1, 0),
            prob_input(3, 40, 7, 1, 0),
        ],
        vec![
            prob_input(1, 120, 12, 35, 0),
            prob_input(2, 17, 3, 8, 12),
            prob_input(3, 1, 0, 0, 20),
            prob_input(4, 39, 6, 14, 4),
        ],
        vec![
            prob_input(1, 25, 2, 5, 3),
            prob_input(2, 33, 5, 9, 1),
            prob_input(3, 12, 1, 18, 7),
            prob_input(4, 40, 4, 2, 0),
            prob_input(5, 8, 0, 1, 19),
            prob_input(6, 30, 6, 11, 2),
        ],
    ];
    for seats in cases {
        let probs = compute_win_probability_bps(&seats);
        let sum: u32 = probs.iter().map(|(_, bps)| u32::from(*bps)).sum();
        assert_eq!(sum, u32::from(TOTAL_WIN_PROB_BPS));
    }
}

#[test]
fn win_prob_eliminated_by_zero_life_or_lethal_commander_damage() {
    let seats = vec![
        prob_input(1, 0, 7, 20, 0),
        prob_input(2, 35, 5, 10, LETHAL_COMMANDER_DAMAGE),
        prob_input(3, 12, 2, 3, 4),
    ];
    let probs = compute_win_probability_bps(&seats);
    assert_eq!(
        probs,
        vec![(PlayerId(1), 0), (PlayerId(2), 0), (PlayerId(3), 10_000)]
    );
}

#[test]
fn win_prob_all_eliminated_and_empty_edge_cases() {
    assert!(compute_win_probability_bps(&[]).is_empty());

    let eliminated = vec![
        prob_input(1, 0, 0, 0, 0),
        prob_input(2, -4, 3, 10, 0),
        prob_input(3, 20, 2, 5, 21),
    ];
    let probs = compute_win_probability_bps(&eliminated);
    let sum: u32 = probs.iter().map(|(_, bps)| u32::from(*bps)).sum();
    assert_eq!(sum, u32::from(TOTAL_WIN_PROB_BPS));
    assert_eq!(
        probs,
        vec![
            (PlayerId(1), 3334),
            (PlayerId(2), 3333),
            (PlayerId(3), 3333)
        ]
    );
}

#[test]
fn win_prob_order_independence_and_deterministic_tie_breaking() {
    let a = vec![
        prob_input(3, 30, 4, 7, 0),
        prob_input(1, 30, 4, 7, 0),
        prob_input(2, 30, 4, 7, 0),
    ];
    let b = vec![
        prob_input(2, 30, 4, 7, 0),
        prob_input(3, 30, 4, 7, 0),
        prob_input(1, 30, 4, 7, 0),
    ];
    let pa = compute_win_probability_bps(&a);
    let pb = compute_win_probability_bps(&b);
    assert_eq!(pa, pb);
    assert_eq!(
        pa,
        vec![
            (PlayerId(1), 3334),
            (PlayerId(2), 3333),
            (PlayerId(3), 3333)
        ]
    );
}

#[test]
fn win_prob_commander_damage_pressure_reduces_share() {
    let seats = vec![prob_input(1, 40, 5, 10, 0), prob_input(2, 40, 5, 10, 18)];
    let probs = compute_win_probability_bps(&seats);
    assert!(probs[0].1 > probs[1].1);
    assert_eq!(u32::from(probs[0].1) + u32::from(probs[1].1), 10_000);
}

#[test]
fn win_prob_history_trendline_leader_and_largest_swing() {
    let mut history = WinProbHistory::new();
    let _ = history.record(
        10,
        &[prob_input(1, 40, 5, 4, 0), prob_input(2, 40, 5, 4, 0)],
    );
    let _ = history.record(
        20,
        &[prob_input(1, 40, 7, 25, 0), prob_input(2, 8, 1, 1, 15)],
    );
    assert!(history.is_balanced());
    assert_eq!(history.leader_at(10).map(|(id, _)| id), Some(PlayerId(1)));
    assert_eq!(history.leader_at(20).map(|(id, _)| id), Some(PlayerId(1)));
    assert_eq!(history.trendline_for(PlayerId(1)).len(), 2);

    let swing = history.largest_swing().expect("swing must exist");
    assert_eq!(swing.from_tick, 10);
    assert_eq!(swing.to_tick, 20);
    assert!(swing.delta_bps.unsigned_abs() > 3000);

    let p2_swing = history
        .largest_swing_for(PlayerId(2))
        .expect("p2 swing must exist");
    assert!(p2_swing.delta_bps < 0);
}

#[test]
fn win_prob_history_replaces_duplicate_tick_and_keeps_sorted() {
    let mut history = WinProbHistory::new();
    let _ = history.record(
        30,
        &[prob_input(1, 40, 4, 10, 0), prob_input(2, 20, 2, 2, 0)],
    );
    let _ = history.record(
        10,
        &[prob_input(1, 40, 4, 5, 0), prob_input(2, 40, 4, 5, 0)],
    );
    let _ = history.record(
        10,
        &[prob_input(1, 40, 7, 15, 0), prob_input(2, 10, 1, 1, 0)],
    );

    assert_eq!(history.len(), 2);
    assert_eq!(history.samples()[0].tick, 10);
    assert_eq!(history.samples()[1].tick, 30);
    assert!(history.leader_at(10).expect("leader at 10").1 > 5000);
}

#[test]
fn clip_reel_sorts_chronologically_and_dedups_featured_players() {
    let mut reel = BroadcastClipReel::new("reel-01");
    let _ = reel
        .pin_moment(sample_clip(
            "late",
            MomentKind::LethalSwing,
            50,
            60,
            &[4, 1, 4, 2],
        ))
        .expect("late clip");
    let _ = reel
        .pin_moment(sample_clip(
            "early",
            MomentKind::CommanderCast,
            5,
            10,
            &[3, 1],
        ))
        .expect("early clip");
    let _ = reel
        .pin_moment(sample_clip("mid", MomentKind::CounterWar, 20, 30, &[2, 2]))
        .expect("mid clip");

    let ids: Vec<&str> = reel
        .bookmarks()
        .iter()
        .map(|b| b.bookmark_id.as_str())
        .collect();
    assert_eq!(ids, vec!["early", "mid", "late"]);
    assert_eq!(
        reel.bookmarks()[2].featured_players,
        vec![PlayerId(1), PlayerId(2), PlayerId(4)]
    );
    assert_eq!(reel.bookmarks()[1].duration_ticks(), 11);
}

#[test]
fn clip_reel_rejects_overlap_invalid_range_empty_headline_and_duplicate_id() {
    let mut reel = BroadcastClipReel::new("reel-validation");
    let _ = reel
        .pin_moment(sample_clip("base", MomentKind::BossPhaseTwo, 10, 20, &[1]))
        .expect("base clip");

    assert!(matches!(
        reel.pin_moment(sample_clip(
            "bad-range",
            MomentKind::CounterWar,
            35,
            30,
            &[1]
        )),
        Err(MomentReelError::InvalidTickRange { .. })
    ));

    let mut empty = sample_clip("empty-hl", MomentKind::CommanderCast, 40, 45, &[1]);
    empty.headline = "   ".to_owned();
    assert!(matches!(
        reel.pin_moment(empty),
        Err(MomentReelError::EmptyHeadline { .. })
    ));

    assert!(matches!(
        reel.pin_moment(sample_clip("base", MomentKind::LethalSwing, 50, 60, &[1])),
        Err(MomentReelError::DuplicateBookmarkId { .. })
    ));

    assert!(matches!(
        reel.pin_moment(sample_clip(
            "touching",
            MomentKind::RaccoonBetrayal,
            20,
            25,
            &[2]
        )),
        Err(MomentReelError::OverlappingWindow { .. })
    ));

    assert!(matches!(
        reel.pin_moment(sample_clip(
            "inside",
            MomentKind::ComboLoopDetected,
            12,
            15,
            &[2]
        )),
        Err(MomentReelError::OverlappingWindow { .. })
    ));
    assert_eq!(reel.len(), 1);
}

#[test]
fn clip_reel_filter_remove_active_at_and_deterministic_json_roundtrip() {
    let mut reel = BroadcastClipReel::new("reel-export");
    let _ = reel
        .pin_moment(sample_clip("a", MomentKind::CounterWar, 1, 5, &[1, 2]))
        .expect("a");
    let _ = reel
        .pin_moment(sample_clip(
            "b",
            MomentKind::RaccoonBetrayal,
            10,
            15,
            &[1, 3],
        ))
        .expect("b");
    let _ = reel
        .pin_moment(sample_clip("c", MomentKind::CounterWar, 20, 25, &[2, 4]))
        .expect("c");

    assert_eq!(
        reel.active_at(12).map(|b| b.bookmark_id.as_str()),
        Some("b")
    );
    assert!(reel.active_at(8).is_none());
    assert_eq!(reel.filter_by_kind(MomentKind::CounterWar).len(), 2);

    let json1 = reel.export_json().expect("json1");
    let json2 = reel.export_json().expect("json2");
    assert_eq!(json1, json2);

    let decoded: BroadcastClipReel = serde_json::from_str(&json1).expect("roundtrip");
    assert_eq!(decoded, reel);

    let removed = reel.remove_bookmark("b");
    assert_eq!(removed.map(|b| b.bookmark_id), Some("b".to_owned()));
    assert_eq!(reel.len(), 2);
}

#[test]
fn bookmark_from_combo_banner_integrates_with_arena_table_ux() {
    let banner = ComboLoopBanner {
        cluster_id: 99,
        trigger_label: "Impact Tremors".to_owned(),
        repetition_count: 8,
        cumulative_summary: "8 dmg".to_owned(),
        available_actions: vec![LoopAction::ResolveAllIdentical],
    };
    let clip = bookmark_from_combo_banner("combo-99", 40, 48, &banner, PlayerId(3));
    assert_eq!(clip.kind, MomentKind::ComboLoopDetected);
    assert_eq!(clip.featured_players, vec![PlayerId(3)]);
    assert!(clip.headline.contains("Impact Tremors x8"));
    assert_eq!(clip.kind.label(), "Combo Loop Detected");
}

#[test]
fn showcase_simulation_is_deterministic_and_verifies_all_gates() {
    let r1 = simulate_spectator_broadcast_showcase();
    let r2 = simulate_spectator_broadcast_showcase();
    assert_eq!(r1, r2);
    assert_eq!(r1.delay_ticks, DEFAULT_SPECTATOR_DELAY_TICKS);
    assert!(r1.redaction_gate_verified);
    assert!(r1.caster_reveal_verified);
    assert!(r1.zero_live_leak_verified);
    assert_eq!(r1.frames_rendered, 12);
    assert!(r1.win_prob_history.is_balanced());
    assert!(r1.largest_swing.is_some());
    assert_eq!(r1.clip_reel.len(), 6);
    assert!(!r1.exported_reel_json.is_empty());
    let parsed: BroadcastClipReel =
        serde_json::from_str(&r1.exported_reel_json).expect("exported JSON must parse");
    assert_eq!(parsed, r1.clip_reel);
}
