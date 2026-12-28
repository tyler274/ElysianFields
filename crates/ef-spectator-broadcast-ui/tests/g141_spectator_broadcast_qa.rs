#![forbid(unsafe_code)]
//! Integration QA covering broadcast delay bypass guards (including `u64::MAX`),
//! hidden-zone spectator/caster redaction, anti-snipe ring invariants, and
//! deterministic showcase reports for `ef-spectator-broadcast-ui`.

use ef_commander_lobby::{DecklistPrivacyMode, SeatZoneSnapshot};
use ef_mtg_rules::PlayerId;
use ef_spectator_broadcast_ui::{
    AntiSnipeDelayRing, AntiSnipeError, AntiSnipeFrame, AntiSnipeRingConfig, AntiSnipeSeatPayload,
    BroadcastClipReel, ClipBookmark, DelayedCasterFeed, MAX_ANTI_SNIPE_DELAY_TICKS,
    MAX_ANTI_SNIPE_RING_CAPACITY, MomentKind, MomentReelError, SeatBroadcastTelemetry,
    SpectatorOverlayMode, TOTAL_WIN_PROB_BPS, is_frame_delay_cleared,
    project_caster_frame_redacted, simulate_spectator_broadcast_showcase,
    validate_win_prob_bps_distribution,
};

fn anti_snipe_frame(tick: u64) -> AntiSnipeFrame {
    AntiSnipeFrame {
        tick,
        seats: vec![
            AntiSnipeSeatPayload {
                player_id: PlayerId(1),
                commanders: vec!["Stelle, Trailblazer".to_owned()],
                hand_cards: vec!["SecretP1HandCard".to_owned()],
                decklist_cards: vec!["SecretP1DeckCard".to_owned()],
                validation_messages: vec!["SecretP1Diag".to_owned()],
                library_count: 84,
                exile_face_down_count: 2,
            },
            AntiSnipeSeatPayload {
                player_id: PlayerId(2),
                commanders: vec!["March 7th, Preservation".to_owned()],
                hand_cards: vec!["SecretP2HandCard".to_owned()],
                decklist_cards: vec!["SecretP2DeckCard".to_owned()],
                validation_messages: vec!["SecretP2Diag".to_owned()],
                library_count: 88,
                exile_face_down_count: 0,
            },
        ],
    }
}

#[test]
fn broadcast_delay_guards_block_u64_max_and_wrap_attempts() {
    // Scalar predicate edge cases including u64::MAX and tick regressions.
    assert!(!is_frame_delay_cleared(u64::MAX, 0, 0));
    assert!(!is_frame_delay_cleared(u64::MAX, u64::MAX - 1, 0));
    assert!(!is_frame_delay_cleared(u64::MAX, u64::MAX, 1));
    assert!(is_frame_delay_cleared(u64::MAX, u64::MAX, 0));
    assert!(is_frame_delay_cleared(0, u64::MAX, u32::MAX));
    assert!(!is_frame_delay_cleared(u64::MAX - 5, u64::MAX, 6,));
    assert!(is_frame_delay_cleared(u64::MAX - 5, u64::MAX, 5,));

    // DelayedCasterFeed with max u32 delay and near-u64::MAX timestamps.
    let mut feed = DelayedCasterFeed::new(u32::MAX);
    let seats = vec![SeatZoneSnapshot {
        player_id: PlayerId(1),
        battlefield: vec!["Sol Ring".to_owned()],
        graveyard: vec![],
        exile_face_up: vec![],
        command_zone: vec!["Stelle, Trailblazer".to_owned()],
        stack: vec![],
        hand: vec!["HiddenHandCard".to_owned()],
        library_order: vec!["HiddenLibraryTop".to_owned()],
        exile_face_down: vec!["HiddenFaceDown".to_owned()],
    }];
    let telemetry = vec![SeatBroadcastTelemetry {
        player_id: PlayerId(1),
        display_name: "Stelle".to_owned(),
        life: 40,
        commander_damage_taken: 0,
        board_threat: 3,
    }];
    feed.push_snapshot(u64::MAX - 2, &seats, &telemetry, PlayerId(1), None, None);

    assert!(
        feed.build_frame(u64::MAX, SpectatorOverlayMode::CasterHandRevealDelayed)
            .is_none()
    );
    assert!(
        feed.build_frame(0, SpectatorOverlayMode::DelayRedacted)
            .is_none()
    );

    // AntiSnipeDelayRing bounds and u64::MAX monotonic tick enforcement.
    assert!(matches!(
        AntiSnipeDelayRing::new(AntiSnipeRingConfig {
            required_delay_ticks: MAX_ANTI_SNIPE_DELAY_TICKS + 1,
            capacity: 4,
        }),
        Err(AntiSnipeError::InvalidDelayTicks { .. })
    ));
    assert!(matches!(
        AntiSnipeDelayRing::new(AntiSnipeRingConfig {
            required_delay_ticks: 10,
            capacity: MAX_ANTI_SNIPE_RING_CAPACITY + 1,
        }),
        Err(AntiSnipeError::InvalidCapacity { .. })
    ));
    let mut ring = AntiSnipeDelayRing::new(AntiSnipeRingConfig {
        required_delay_ticks: 10,
        capacity: 2,
    })
    .expect("valid ring");
    ring.push(anti_snipe_frame(u64::MAX - 5))
        .expect("push near max");
    assert!(ring.peek_latest_cleared(u64::MAX).is_none());
    assert!(ring.pop_oldest_cleared(u64::MAX).is_none());
    assert!(matches!(
        ring.push(anti_snipe_frame(0)),
        Err(AntiSnipeError::NonMonotonicTick { .. })
    ));
    ring.push(anti_snipe_frame(u64::MAX))
        .expect("push u64::MAX");
    assert_eq!(ring.len(), 2);
}

#[test]
fn spectator_and_caster_redaction_never_leaks_hidden_zones_or_premature_hands() {
    let frame = anti_snipe_frame(100);

    // Before delay clears, even FullOpenDecklists + CasterHandRevealDelayed returns None.
    assert!(
        project_caster_frame_redacted(
            &frame,
            129,
            30,
            DecklistPrivacyMode::FullOpenDecklists,
            SpectatorOverlayMode::CasterHandRevealDelayed,
        )
        .is_none()
    );

    // Public spectator after delay never sees hands; HostValidationOnly also hides decks/commanders.
    let public_host = project_caster_frame_redacted(
        &frame,
        130,
        30,
        DecklistPrivacyMode::HostValidationOnly,
        SpectatorOverlayMode::DelayRedacted,
    )
    .expect("cleared frame");
    assert!(!public_host.exposes_any_hand());
    assert!(!public_host.exposes_any_decklist());
    assert!(public_host.seats.iter().all(|seat| {
        seat.is_redacted
            && seat.visible_commanders.is_empty()
            && seat.visible_validation_messages.is_empty()
    }));

    // DelayedCasterFeed never exposes library order or face-down exile even in caster mode.
    let mut feed = DelayedCasterFeed::new(30);
    let seats = vec![SeatZoneSnapshot {
        player_id: PlayerId(1),
        battlefield: vec!["Sol Ring".to_owned()],
        graveyard: vec![],
        exile_face_up: vec![],
        command_zone: vec!["Stelle, Trailblazer".to_owned()],
        stack: vec![],
        hand: vec!["DelayedHandSecret".to_owned()],
        library_order: vec!["NeverLeakTopDeck".to_owned()],
        exile_face_down: vec!["NeverLeakFaceDown".to_owned()],
    }];
    let telemetry = vec![SeatBroadcastTelemetry {
        player_id: PlayerId(1),
        display_name: "Stelle".to_owned(),
        life: 40,
        commander_damage_taken: 0,
        board_threat: 4,
    }];
    feed.push_snapshot(100, &seats, &telemetry, PlayerId(1), None, None);

    let delayed_public = feed
        .build_frame(130, SpectatorOverlayMode::DelayRedacted)
        .expect("public frame");
    assert!(!delayed_public.exposes_card_name("DelayedHandSecret"));
    assert!(!delayed_public.exposes_card_name("NeverLeakTopDeck"));
    assert!(!delayed_public.exposes_card_name("NeverLeakFaceDown"));

    let delayed_caster = feed
        .build_frame(130, SpectatorOverlayMode::CasterHandRevealDelayed)
        .expect("caster frame");
    assert!(delayed_caster.exposes_card_name("DelayedHandSecret"));
    assert!(!delayed_caster.exposes_card_name("NeverLeakTopDeck"));
    assert!(!delayed_caster.exposes_card_name("NeverLeakFaceDown"));
}

#[test]
fn broadcast_showcase_is_deterministic_and_bps_clip_bounds_hold() {
    let report_a = simulate_spectator_broadcast_showcase();
    let report_b = simulate_spectator_broadcast_showcase();
    assert_eq!(report_a, report_b);
    assert!(report_a.redaction_gate_verified);
    assert!(report_a.caster_reveal_verified);
    assert!(report_a.zero_live_leak_verified);

    assert_eq!(
        validate_win_prob_bps_distribution(&[2_500, 2_500, 2_500, 2_500]),
        Ok(u32::from(TOTAL_WIN_PROB_BPS))
    );
    assert!(matches!(
        validate_win_prob_bps_distribution(&[7_000, 4_000]),
        Err(AntiSnipeError::BpsSumExceeded { sum: 11_000 })
    ));

    let mut reel = BroadcastClipReel::new("qa-reel");
    assert!(matches!(
        reel.pin_moment(ClipBookmark {
            bookmark_id: "   ".to_owned(),
            kind: MomentKind::CounterWar,
            tick_start: 10,
            tick_end: 20,
            headline: "bad".to_owned(),
            featured_players: vec![PlayerId(1)],
        }),
        Err(MomentReelError::EmptyBookmarkId)
    ));
}
