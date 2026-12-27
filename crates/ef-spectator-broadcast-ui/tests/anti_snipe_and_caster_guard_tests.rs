//! Integration tests for anti-snipe delay ring buffering, caster/spectator
//! closed-decklist redaction (reusing `ef_commander_lobby::DecklistPrivacyMode`),
//! and pure-integer BPS win-probability / top-deck odds bounds.

use ef_commander_lobby::DecklistPrivacyMode;
use ef_mtg_rules::PlayerId;
use ef_spectator_broadcast_ui::{
    ANTI_SNIPE_GUARD_KANI_HARNESS_COUNT, AntiSnipeDelayRing, AntiSnipeError, AntiSnipeFrame,
    AntiSnipeRingConfig, AntiSnipeSeatPayload, MAX_ANTI_SNIPE_DELAY_TICKS,
    MAX_ANTI_SNIPE_RING_CAPACITY, SpectatorOverlayMode, TOTAL_WIN_PROB_BPS, clamp_bps,
    compute_top_deck_odds_bps, is_frame_delay_cleared, project_caster_frame_redacted,
    validate_win_prob_bps_distribution,
};

fn sample_frame(tick: u64) -> AntiSnipeFrame {
    AntiSnipeFrame {
        tick,
        seats: vec![
            AntiSnipeSeatPayload {
                player_id: PlayerId(1),
                commanders: vec!["Stelle, Trailblazer".to_owned()],
                hand_cards: vec!["Secret Counterspell".to_owned()],
                decklist_cards: vec!["Sol Ring".to_owned(), "Force of Will".to_owned()],
                validation_messages: vec!["Legal Commander 100".to_owned()],
                library_count: 82,
                exile_face_down_count: 1,
            },
            AntiSnipeSeatPayload {
                player_id: PlayerId(2),
                commanders: vec!["March 7th, Preservation".to_owned()],
                hand_cards: vec!["Hidden Shield".to_owned()],
                decklist_cards: vec!["Arcane Signet".to_owned()],
                validation_messages: vec!["Legal Commander 100".to_owned()],
                library_count: 85,
                exile_face_down_count: 0,
            },
        ],
    }
}

#[test]
fn anti_snipe_ring_enforces_delay_monotonicity_and_bounded_eviction() {
    assert_eq!(ANTI_SNIPE_GUARD_KANI_HARNESS_COUNT, 2);

    assert!(matches!(
        AntiSnipeDelayRing::new(AntiSnipeRingConfig {
            required_delay_ticks: 30,
            capacity: 0,
        }),
        Err(AntiSnipeError::InvalidCapacity { capacity: 0 })
    ));
    assert!(matches!(
        AntiSnipeDelayRing::new(AntiSnipeRingConfig {
            required_delay_ticks: 30,
            capacity: MAX_ANTI_SNIPE_RING_CAPACITY + 1,
        }),
        Err(AntiSnipeError::InvalidCapacity { .. })
    ));
    assert!(matches!(
        AntiSnipeDelayRing::new(AntiSnipeRingConfig {
            required_delay_ticks: MAX_ANTI_SNIPE_DELAY_TICKS + 1,
            capacity: 4,
        }),
        Err(AntiSnipeError::InvalidDelayTicks { .. })
    ));

    let mut ring = AntiSnipeDelayRing::new(AntiSnipeRingConfig {
        required_delay_ticks: 30,
        capacity: 3,
    })
    .expect("valid ring config");

    ring.push(sample_frame(10)).expect("push 10");
    assert!(matches!(
        ring.push(sample_frame(10)),
        Err(AntiSnipeError::NonMonotonicTick {
            frame_tick: 10,
            last_tick: 10
        })
    ));
    assert!(matches!(
        ring.push(sample_frame(5)),
        Err(AntiSnipeError::NonMonotonicTick {
            frame_tick: 5,
            last_tick: 10
        })
    ));

    // Frame at tick 10 is strictly blocked until tick 40.
    assert!(!is_frame_delay_cleared(10, 9, 30));
    assert!(!is_frame_delay_cleared(10, 39, 30));
    assert!(is_frame_delay_cleared(10, 40, 30));
    assert!(ring.peek_latest_cleared(39).is_none());
    assert!(ring.pop_oldest_cleared(39).is_none());

    ring.push(sample_frame(20)).expect("push 20");
    ring.push(sample_frame(30)).expect("push 30");
    ring.push(sample_frame(40)).expect("push 40 evicts 10");
    assert_eq!(ring.len(), 3);
    assert_eq!(ring.evicted_count(), 1);

    // At tick 55, only tick 20 has cleared (age 35 >= 30); tick 30 (age 25) stays buffered.
    assert_eq!(ring.peek_latest_cleared(55).map(|f| f.tick), Some(20));
    assert_eq!(ring.pop_oldest_cleared(55).map(|f| f.tick), Some(20));
    assert!(ring.pop_oldest_cleared(55).is_none());
    assert_eq!(ring.len(), 2);
}

#[test]
fn caster_redaction_reuses_lobby_privacy_mode_and_gates_hands() {
    let frame = sample_frame(10);

    // Premature request fails closed even in caster mode and full-open mode.
    assert!(
        project_caster_frame_redacted(
            &frame,
            39,
            30,
            DecklistPrivacyMode::FullOpenDecklists,
            SpectatorOverlayMode::CasterHandRevealDelayed,
        )
        .is_none()
    );

    // HostValidationOnly hides commanders, decklists, and diagnostics even after delay.
    let host_only = project_caster_frame_redacted(
        &frame,
        40,
        30,
        DecklistPrivacyMode::HostValidationOnly,
        SpectatorOverlayMode::DelayRedacted,
    )
    .expect("cleared at tick 40");
    assert!(!host_only.exposes_any_hand());
    assert!(!host_only.exposes_any_decklist());
    assert!(host_only.seats.iter().all(|s| {
        s.is_redacted && s.visible_commanders.is_empty() && s.visible_validation_messages.is_empty()
    }));

    // RevealCommandersOnly shows commanders only, never decklists; caster mode adds delayed hands.
    let cmdr_caster = project_caster_frame_redacted(
        &frame,
        40,
        30,
        DecklistPrivacyMode::RevealCommandersOnly,
        SpectatorOverlayMode::CasterHandRevealDelayed,
    )
    .expect("cleared at tick 40");
    assert!(cmdr_caster.exposes_any_hand());
    assert!(!cmdr_caster.exposes_any_decklist());
    assert!(cmdr_caster.seats[0].is_redacted);
    assert_eq!(
        cmdr_caster.seats[0].visible_commanders,
        vec!["Stelle, Trailblazer".to_owned()]
    );
    assert_eq!(
        cmdr_caster.seats[0].visible_hand_cards,
        vec!["Secret Counterspell".to_owned()]
    );

    // FullOpenDecklists exposes decklists and diagnostics; public mode still hides hands.
    let open_public = project_caster_frame_redacted(
        &frame,
        40,
        30,
        DecklistPrivacyMode::FullOpenDecklists,
        SpectatorOverlayMode::DelayRedacted,
    )
    .expect("cleared at tick 40");
    assert!(!open_public.exposes_any_hand());
    assert!(open_public.exposes_any_decklist());
    assert!(!open_public.seats[0].is_redacted);
    assert_eq!(open_public.seats[0].visible_decklist_cards.len(), 2);
    assert_eq!(open_public.seats[0].visible_validation_messages.len(), 1);
}

#[test]
fn top_deck_odds_and_bps_distribution_stay_strictly_bounded() {
    assert_eq!(clamp_bps(0), 0);
    assert_eq!(clamp_bps(5_000), 5_000);
    assert_eq!(clamp_bps(99_999), TOTAL_WIN_PROB_BPS);

    let empty = compute_top_deck_odds_bps(5, 0);
    assert_eq!(empty.draw_bps, 0);
    assert_eq!(empty.miss_bps, 0);

    let normal = compute_top_deck_odds_bps(4, 80);
    assert_eq!(normal.draw_bps, 500);
    assert_eq!(normal.miss_bps, 9_500);

    let overflow_outs = compute_top_deck_odds_bps(200, 50);
    assert_eq!(overflow_outs.draw_bps, TOTAL_WIN_PROB_BPS);
    assert_eq!(overflow_outs.miss_bps, 0);

    assert_eq!(
        validate_win_prob_bps_distribution(&[2_500, 2_500, 2_500, 2_500]),
        Ok(10_000)
    );
    assert_eq!(
        validate_win_prob_bps_distribution(&[3_000, 2_000, 1_500]),
        Ok(6_500)
    );
    assert!(matches!(
        validate_win_prob_bps_distribution(&[10_001]),
        Err(AntiSnipeError::BpsEntryOutOfRange { value: 10_001 })
    ));
    assert!(matches!(
        validate_win_prob_bps_distribution(&[6_000, 5_000]),
        Err(AntiSnipeError::BpsSumExceeded { sum: 11_000 })
    ));
}
