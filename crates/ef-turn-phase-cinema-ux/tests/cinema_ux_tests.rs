//! Integration tests for `ef-turn-phase-cinema-ux`.

use ef_turn_phase_cinema_ux::{
    AutoPassMode, BPS_SCALE, BannerKind, BannerQueue, BannerVisualState, CinemaUxError,
    EMOTE_RATE_LIMIT_MAX, EMOTE_RATE_LIMIT_WINDOW_MS, EmoteDispatchOutcome, EmoteKind,
    EmoteWheelController, FlightAndPopoutTrack, FlightKind, PhaseRailState, PhaseRailStep,
    ScreenPoint, SlotStopPin, SlotTimeline, StopPinScope, StopReason, TurnPhaseCinemaState,
    ease_out_cubic_bps, showcase_turn_phase_cinema_ux, showcase_turn_phase_cinema_ux_json,
};

// -- 11-Step Phase Rail & Stop Pin Tests --------------------------------------

#[test]
fn phase_rail_contains_all_eleven_steps_in_order() {
    let expected = [
        PhaseRailStep::Untap,
        PhaseRailStep::Upkeep,
        PhaseRailStep::Draw,
        PhaseRailStep::Main1,
        PhaseRailStep::BeginCombat,
        PhaseRailStep::DeclareAttackers,
        PhaseRailStep::DeclareBlockers,
        PhaseRailStep::CombatDamage,
        PhaseRailStep::Main2,
        PhaseRailStep::EndStep,
        PhaseRailStep::Cleanup,
    ];
    assert_eq!(PhaseRailStep::ALL, expected);
    for (idx, step) in PhaseRailStep::ALL.iter().copied().enumerate() {
        assert_eq!(step.index(), idx);
        assert_eq!(PhaseRailStep::from_index(idx), Some(step));
        assert!(!step.label().is_empty());
        assert!(!step.short_label().is_empty());
    }
    assert_eq!(PhaseRailStep::from_index(11), None);
    assert_eq!(PhaseRailStep::Untap.prev(), None);
    assert_eq!(PhaseRailStep::Cleanup.next(), None);
    assert!(!PhaseRailStep::Untap.supports_priority());
    assert!(!PhaseRailStep::Cleanup.supports_priority());
    assert!(PhaseRailStep::Main1.supports_priority());
    assert!(PhaseRailStep::BeginCombat.is_combat());
    assert!(PhaseRailStep::Main2.is_main());
}

#[test]
fn stop_pins_respect_own_vs_opponent_vs_both_scopes() {
    let mut rail = PhaseRailState::new(1, 0, 0, PhaseRailStep::Untap);

    rail.set_stop_pin(0, PhaseRailStep::Upkeep, StopPinScope::OwnTurn, true);
    rail.set_stop_pin(0, PhaseRailStep::Draw, StopPinScope::OpponentTurn, true);
    rail.set_stop_pin(0, PhaseRailStep::BeginCombat, StopPinScope::Both, true);

    assert!(rail.is_stop_pinned(0, PhaseRailStep::Upkeep));
    assert!(!rail.is_stop_pinned(0, PhaseRailStep::Draw));
    assert!(rail.is_stop_pinned(0, PhaseRailStep::BeginCombat));

    // Switch active seat to opponent (seat 1).
    rail.active_seat = 1;
    assert!(!rail.is_stop_pinned(0, PhaseRailStep::Upkeep));
    assert!(rail.is_stop_pinned(0, PhaseRailStep::Draw));
    assert!(rail.is_stop_pinned(0, PhaseRailStep::BeginCombat));

    assert!(!rail.toggle_stop_pin(0, PhaseRailStep::BeginCombat, StopPinScope::Both));
    assert!(!rail.is_stop_pinned(0, PhaseRailStep::BeginCombat));
}

#[test]
fn next_meaningful_stop_tracks_defaults_pins_and_auto_pass() {
    let mut rail = PhaseRailState::new(2, 0, 0, PhaseRailStep::Untap);

    // Default active-turn stop is Main1.
    let default_stop = rail.next_meaningful_stop(0).expect("default stop expected");
    assert_eq!(default_stop.step, PhaseRailStep::Main1);
    assert_eq!(default_stop.reason, StopReason::DefaultPhaseStop);
    assert_eq!(default_stop.steps_ahead, 3);

    // Default opponent-turn stop is DeclareBlockers.
    let opp_stop = rail.next_meaningful_stop(1).expect("opponent default stop");
    assert_eq!(opp_stop.step, PhaseRailStep::DeclareBlockers);
    assert_eq!(opp_stop.steps_ahead, 6);

    // F2 skips defaults and lands on explicit pin.
    rail.set_stop_pin(0, PhaseRailStep::EndStep, StopPinScope::OwnTurn, true);
    rail.set_auto_pass(0, AutoPassMode::PassUntilResponse);
    assert!(rail.is_f2_highlighted(0));
    assert!(!rail.is_f6_highlighted(0));
    let f2_stop = rail.next_meaningful_stop(0).expect("pinned stop expected");
    assert_eq!(f2_stop.step, PhaseRailStep::EndStep);
    assert_eq!(f2_stop.reason, StopReason::PinnedStop);
    assert_eq!(f2_stop.steps_ahead, 9);

    // F6 suppresses even pinned stops for the rest of the turn.
    rail.set_auto_pass(0, AutoPassMode::PassTurn);
    assert!(rail.is_f6_highlighted(0));
    assert!(!rail.is_f2_highlighted(0));
    assert_eq!(rail.next_meaningful_stop(0), None);

    // FullControl stops at the very next priority-bearing step (Upkeep).
    rail.set_auto_pass(0, AutoPassMode::FullControl);
    let fc_stop = rail.next_meaningful_stop(0).expect("full control stop");
    assert_eq!(fc_stop.step, PhaseRailStep::Upkeep);
    assert_eq!(fc_stop.reason, StopReason::FullControlStop);
    assert_eq!(fc_stop.steps_ahead, 1);
}

#[test]
fn next_meaningful_stop_honors_pending_trigger_and_cleanup_exception() {
    let mut rail = PhaseRailState::new(4, 0, 0, PhaseRailStep::EndStep);
    rail.set_force_cleanup_stop(true);
    let cleanup = rail
        .next_meaningful_stop(0)
        .expect("cleanup exception should stop");
    assert_eq!(cleanup.step, PhaseRailStep::Cleanup);
    assert_eq!(cleanup.reason, StopReason::CleanupException);

    rail.set_pending_stack_or_trigger(true);
    let pending = rail
        .next_meaningful_stop(0)
        .expect("pending trigger should stop now");
    assert_eq!(pending.step, PhaseRailStep::EndStep);
    assert_eq!(pending.reason, StopReason::PendingStackOrTrigger);
    assert_eq!(pending.steps_ahead, 0);
}

#[test]
fn advance_step_wraps_cleanup_increments_turn_and_clears_f6() {
    let mut rail = PhaseRailState::new(5, 0, 0, PhaseRailStep::EndStep);
    rail.set_auto_pass(0, AutoPassMode::PassTurn);
    rail.set_force_cleanup_stop(true);

    assert_eq!(rail.advance_step(1), PhaseRailStep::Cleanup);
    assert_eq!(rail.turn_number, 5);
    assert!(rail.is_f6_highlighted(0));

    assert_eq!(rail.advance_step(1), PhaseRailStep::Untap);
    assert_eq!(rail.turn_number, 6);
    assert_eq!(rail.active_seat, 1);
    assert_eq!(rail.priority_seat, 1);
    assert_eq!(rail.auto_pass_mode(0), AutoPassMode::None);
    assert!(!rail.force_cleanup_stop);
}

#[test]
fn rail_snapshot_reflects_active_passed_next_stop_and_priority() {
    let mut rail = PhaseRailState::new(1, 0, 0, PhaseRailStep::BeginCombat);
    rail.set_stop_pin(0, PhaseRailStep::Main2, StopPinScope::OwnTurn, true);
    rail.set_auto_pass(0, AutoPassMode::PassUntilResponse);

    let snapshot = rail.rail_snapshot(0);
    assert_eq!(snapshot.len(), 11);
    assert_eq!(snapshot[0].timeline, SlotTimeline::Passed);
    assert_eq!(snapshot[3].timeline, SlotTimeline::Passed);
    assert_eq!(snapshot[4].timeline, SlotTimeline::Active);
    assert!(snapshot[4].has_priority_indicator);
    assert_eq!(
        snapshot[4].auto_pass_highlight,
        AutoPassMode::PassUntilResponse
    );
    assert_eq!(snapshot[8].timeline, SlotTimeline::Upcoming);
    assert_eq!(snapshot[8].stop_pin, SlotStopPin::Own);
    assert!(snapshot[8].is_next_stop);
}

// -- Banner Queue & Reduced-Motion Tests --------------------------------------

#[test]
fn banner_headlines_match_all_seven_iconic_variants() {
    assert_eq!(
        BannerKind::YourTurn { turn_number: 4 }.headline(),
        "YOUR TURN - TURN 4"
    );
    assert_eq!(
        BannerKind::PlayerTurn {
            player_name: "March 7th".to_owned(),
            turn_number: 4,
        }
        .headline(),
        "March 7th's TURN"
    );
    assert_eq!(BannerKind::CombatPhase.headline(), "COMBAT PHASE");
    assert_eq!(
        BannerKind::TriggeredAbility {
            source_name: "Jing Yuan".to_owned()
        }
        .headline(),
        "TRIGGERED ABILITY"
    );
    assert_eq!(
        BannerKind::CommanderCast {
            commander_name: "Dan Heng".to_owned(),
            cast_count: 2
        }
        .headline(),
        "COMMANDER CAST!"
    );
    assert_eq!(
        BannerKind::BossPhaseTransition {
            phase_number: 2,
            boss_name: "Cocolia".to_owned()
        }
        .headline(),
        "BOSS PHASE TRANSITION"
    );
    assert_eq!(
        BannerKind::RaccoonBetrayal {
            traitor_name: "Stelle".to_owned()
        }
        .headline(),
        "RACCOON BETRAYAL!"
    );
}

#[test]
fn banner_queue_prioritizes_higher_urgency_and_progresses_phases() {
    let mut queue = BannerQueue::new(false);
    let first_id = queue.enqueue(BannerKind::CombatPhase);
    let trig_id = queue.enqueue(BannerKind::TriggeredAbility {
        source_name: "Asta".to_owned(),
    });
    let betrayal_id = queue.enqueue(BannerKind::RaccoonBetrayal {
        traitor_name: "Trash Panda".to_owned(),
    });

    assert_eq!(queue.active_banner().map(|b| b.id), Some(first_id));
    assert_eq!(queue.pending_count(), 2);
    assert_eq!(queue.queue[0].id, betrayal_id);
    assert_eq!(queue.queue[1].id, trig_id);

    // Entering phase at 90 ms (half of CombatPhase 180 ms enter).
    assert!(queue.tick(90).is_empty());
    let active = queue.active_banner().expect("active banner");
    assert_eq!(active.state, BannerVisualState::Entering);
    assert!(active.opacity_bps > 0 && active.opacity_bps < BPS_SCALE);

    // Holding phase.
    assert!(queue.tick(200).is_empty());
    assert_eq!(
        queue.active_banner().map(|b| b.state),
        Some(BannerVisualState::Holding)
    );
    assert_eq!(
        queue.active_banner().map(|b| b.opacity_bps),
        Some(BPS_SCALE)
    );

    // Finish CombatPhase (total 180 + 900 + 220 = 1300 ms); already elapsed 290 ms.
    let done = queue.tick(1_010);
    assert_eq!(done, vec![first_id]);
    assert_eq!(queue.active_banner().map(|b| b.id), Some(betrayal_id));
}

#[test]
fn banner_queue_reduced_motion_skips_in_zero_ms() {
    let mut queue = BannerQueue::new(true);
    let id = queue.enqueue(BannerKind::YourTurn { turn_number: 1 });
    assert!(queue.active_banner().is_none());
    assert_eq!(queue.pending_count(), 0);
    assert_eq!(queue.history.len(), 1);
    assert_eq!(queue.history[0].id, id);
    assert_eq!(queue.history[0].state, BannerVisualState::Skipped);
    assert!(queue.history[0].instant_skipped);
    assert_eq!(queue.history[0].total_duration_ms(), 0);
}

#[test]
fn enabling_reduced_motion_mid_banner_immediately_flushes_active_and_pending() {
    let mut queue = BannerQueue::new(false);
    let id1 = queue.enqueue(BannerKind::CombatPhase);
    let id2 = queue.enqueue(BannerKind::CommanderCast {
        commander_name: "Blade".to_owned(),
        cast_count: 1,
    });
    assert!(queue.active_banner().is_some());
    assert_eq!(queue.pending_count(), 1);

    queue.set_reduced_motion(true);
    assert!(queue.active_banner().is_none());
    assert_eq!(queue.pending_count(), 0);
    let ids: Vec<u64> = queue.history.iter().map(|b| b.id).collect();
    assert_eq!(ids, vec![id1, id2]);
    assert!(queue.history.iter().all(|b| b.instant_skipped));
}

#[test]
fn banner_manual_skip_promotes_next_queued_banner() {
    let mut queue = BannerQueue::new(false);
    let id1 = queue.enqueue(BannerKind::CombatPhase);
    let id2 = queue.enqueue(BannerKind::BossPhaseTransition {
        phase_number: 3,
        boss_name: "Phantylia".to_owned(),
    });
    assert_eq!(queue.skip_active(), Some(id1));
    assert_eq!(queue.active_banner().map(|b| b.id), Some(id2));
    assert_eq!(queue.history[0].state, BannerVisualState::Skipped);
}

// -- Card-Flight Cubic Arc Tweens & Trigger Popout Tests ----------------------

#[test]
fn ease_out_cubic_bps_is_exact_at_anchors_and_monotonic() {
    assert_eq!(ease_out_cubic_bps(0), 0);
    assert_eq!(ease_out_cubic_bps(5_000), 8_750);
    assert_eq!(ease_out_cubic_bps(10_000), 10_000);
    assert_eq!(ease_out_cubic_bps(12_000), 10_000);

    let mut prev = 0;
    for step in (0..=10_000).step_by(250) {
        let cur = ease_out_cubic_bps(step);
        assert!(cur >= prev, "curve must be monotonic at t={step}");
        prev = cur;
    }
}

#[test]
fn card_flight_arc_samples_start_mid_and_end_accurately() {
    let mut track = FlightAndPopoutTrack::new(false);
    let start = ScreenPoint::new(1_000, 8_000);
    let end = ScreenPoint::new(9_000, 4_000);
    let id = track
        .spawn_flight_with_points(
            "c-1",
            "Lightning Lord",
            0,
            FlightKind::CommandZoneToStack,
            (start, end),
            400,
        )
        .expect("valid flight");

    assert_eq!(track.flights[0].id, id);
    assert_eq!(track.flights[0].current_pos, start);

    // Midpoint (200 ms -> t=5_000 bps -> eased=8_750 bps, peak arc loft=1_400).
    let (done_flights, _) = track.tick(200);
    assert!(done_flights.is_empty());
    let mid = track.flights[0].current_pos;
    assert_eq!(mid.x_bps, 8_000);
    let expected_linear_y = 8_000 + ((-4_000_i64 * 8_750) / 10_000) as i32;
    assert_eq!(mid.y_bps, expected_linear_y - 1_400);
    assert_eq!(track.flights[0].eased_bps, 8_750);

    // End (400 ms total) snaps cleanly to end and cleans up.
    let (done_flights, _) = track.tick(200);
    assert_eq!(done_flights, vec![id]);
    assert!(track.flights.is_empty());
    assert_eq!(track.completed_flights_count, 1);
}

#[test]
fn all_six_flight_kinds_spawn_and_complete_cleanly() {
    let mut track = FlightAndPopoutTrack::new(false);
    let ids: Vec<u64> = FlightKind::ALL
        .iter()
        .copied()
        .enumerate()
        .map(|(i, kind)| track.spawn_flight(format!("card-{i}"), "Test Card", 0, kind))
        .collect();
    assert_eq!(ids.len(), 6);
    assert_eq!(track.flights.len(), 6);

    let (done, _) = track.tick(1_000);
    assert_eq!(done, ids);
    assert!(track.flights.is_empty());
    assert_eq!(track.completed_flights_count, 6);
}

#[test]
fn flight_and_popout_reject_zero_duration_when_motion_enabled() {
    let mut track = FlightAndPopoutTrack::new(false);
    assert_eq!(
        track.spawn_flight_with_points(
            "c-0",
            "Bad",
            0,
            FlightKind::HandToStack,
            (ScreenPoint::new(0, 0), ScreenPoint::new(100, 100)),
            0,
        ),
        Err(CinemaUxError::ZeroFlightDuration)
    );
    assert_eq!(
        track.spawn_trigger_popout("p-0", "Bad", 0, "Zero ms", 0, 0),
        Err(CinemaUxError::ZeroPopoutDuration)
    );
}

#[test]
fn trigger_popout_animates_enter_hold_exit_and_cleans_up() {
    let mut track = FlightAndPopoutTrack::new(false);
    let id = track
        .spawn_trigger_popout(
            "perm-1",
            "Silver Wolf",
            0,
            "Implant Weakness until end of turn.",
            1,
            1_000,
        )
        .expect("popout spawned");

    assert!(track.tick(100).1.is_empty()); // 10% -> entering
    assert!(track.popouts[0].opacity_bps > 0 && track.popouts[0].opacity_bps < BPS_SCALE);

    assert!(track.tick(400).1.is_empty()); // 50% -> holding
    assert_eq!(track.popouts[0].opacity_bps, BPS_SCALE);
    assert_eq!(track.popouts[0].slide_offset_bps, 0);

    assert!(track.tick(400).1.is_empty()); // 90% -> exiting
    assert!(track.popouts[0].opacity_bps < BPS_SCALE);

    let (_, done_popouts) = track.tick(100);
    assert_eq!(done_popouts, vec![id]);
    assert!(track.popouts.is_empty());
    assert_eq!(track.completed_popouts_count, 1);
}

#[test]
fn reduced_motion_flights_and_popouts_complete_instantly() {
    let mut track = FlightAndPopoutTrack::new(true);
    let _ = track.spawn_flight("c-1", "Quick", 0, FlightKind::LibraryToHand);
    let _ = track
        .spawn_trigger_popout("p-1", "Quick Trigger", 0, "Draw a card", 0, 0)
        .expect("allowed under reduced_motion");
    assert!(track.flights.is_empty());
    assert!(track.popouts.is_empty());
    assert_eq!(track.completed_flights_count, 1);
    assert_eq!(track.completed_popouts_count, 1);
}

// -- Emote Wheel, Anti-Spam Token Bucket & Mute Tests -------------------------

#[test]
fn emote_wheel_exposes_all_ten_hsr_commander_emotes() {
    let labels: Vec<&str> = EmoteKind::ALL
        .iter()
        .copied()
        .map(EmoteKind::label)
        .collect();
    assert_eq!(
        labels,
        vec![
            "Hello!",
            "Nice!",
            "Thinking...",
            "Your Go",
            "Oops",
            "Good Game",
            "Truce?",
            "Threat Detected!",
            "Watch the Trash Panda!",
            "Rules Are Made to Be Broken!",
        ]
    );
    for emote in EmoteKind::ALL {
        assert!(!emote.code().is_empty());
    }
}

#[test]
fn emote_token_bucket_allows_three_per_ten_seconds_then_refills() {
    let mut wheel = EmoteWheelController::new(3_000);
    assert_eq!(EMOTE_RATE_LIMIT_MAX, 3);
    assert_eq!(EMOTE_RATE_LIMIT_WINDOW_MS, 10_000);

    assert!(matches!(
        wheel.send_emote(0, EmoteKind::Hello, 1_000),
        EmoteDispatchOutcome::Displayed(_)
    ));
    assert!(matches!(
        wheel.send_emote(0, EmoteKind::Nice, 2_000),
        EmoteDispatchOutcome::Displayed(_)
    ));
    assert!(matches!(
        wheel.send_emote(0, EmoteKind::RulesAreMadeToBeBroken, 3_000),
        EmoteDispatchOutcome::Displayed(_)
    ));
    assert_eq!(wheel.remaining_quota(0, 3_000), 0);

    // 4th emote within 10s window is throttled with exact retry_after_ms.
    match wheel.send_emote(0, EmoteKind::Oops, 5_000) {
        EmoteDispatchOutcome::RateLimited { retry_after_ms } => {
            assert_eq!(retry_after_ms, 6_000);
        }
        other => panic!("expected rate limit, got {other:?}"),
    }
    assert_eq!(wheel.rate_limited_count, 1);

    // Other seats have independent token buckets.
    assert!(matches!(
        wheel.send_emote(1, EmoteKind::Truce, 5_000),
        EmoteDispatchOutcome::Displayed(_)
    ));

    // Once oldest emote ages out at 11_000 ms, a new emote succeeds.
    assert_eq!(wheel.remaining_quota(0, 11_000), 1);
    assert!(matches!(
        wheel.send_emote(0, EmoteKind::GoodGame, 11_000),
        EmoteDispatchOutcome::Displayed(_)
    ));
}

#[test]
fn emote_per_seat_mute_and_mute_all_filter_output() {
    let mut wheel = EmoteWheelController::new(3_000);
    assert!(matches!(
        wheel.send_emote(2, EmoteKind::ThreatDetected, 0),
        EmoteDispatchOutcome::Displayed(_)
    ));
    assert_eq!(wheel.visible_emotes(500).len(), 1);

    // Muting seat 2 clears active emotes and suppresses future ones.
    wheel.mute_seat(2, true);
    assert!(wheel.is_seat_muted(2));
    assert!(wheel.visible_emotes(500).is_empty());
    assert_eq!(
        wheel.send_emote(2, EmoteKind::Oops, 600),
        EmoteDispatchOutcome::MutedByViewer
    );
    assert_eq!(wheel.suppressed_count, 1);

    // Unmuting restores delivery while seat 1 still unaffected.
    wheel.mute_seat(2, false);
    assert!(matches!(
        wheel.send_emote(2, EmoteKind::YourGo, 700),
        EmoteDispatchOutcome::Displayed(_)
    ));

    // Global mute blocks everyone.
    wheel.mute_all(true);
    assert!(wheel.is_seat_muted(0));
    assert!(wheel.visible_emotes(800).is_empty());
    assert_eq!(
        wheel.send_emote(0, EmoteKind::Hello, 800),
        EmoteDispatchOutcome::MutedByViewer
    );
}

#[test]
fn emote_prune_expired_removes_only_elapsed_bubbles() {
    let mut wheel = EmoteWheelController::new(2_000);
    let _ = wheel.send_emote(0, EmoteKind::Thinking, 100);
    let _ = wheel.send_emote(1, EmoteKind::Nice, 1_500);
    assert_eq!(wheel.prune_expired(2_100), 1);
    assert_eq!(wheel.active_emotes.len(), 1);
    assert_eq!(wheel.active_emotes[0].seat, 1);
}

// -- Unified State, FNV-1a Digest, JSON Round-Trip & Showcase Tests -----------

#[test]
fn unified_state_coordinates_ability_alert_and_clock_ticks() {
    let mut state = TurnPhaseCinemaState::new(7, 0, 0, PhaseRailStep::Main1, false);
    let _ = state.trigger_turn_banner(1, 0, "Stelle", 7);
    assert_eq!(
        state.banners.active_banner().map(|b| b.headline.as_str()),
        Some("Stelle's TURN")
    );
    let (banner_id, popout_id) = state
        .trigger_ability_alert(
            "perm-9",
            "Welt Yang",
            0,
            "Detain target creature until end of turn",
            0,
            500,
        )
        .expect("alert created");
    assert!(banner_id > 0 && popout_id > 0);
    let _ = state.emotes.send_emote(0, EmoteKind::Hello, 0);

    let report = state.advance_clock_ms(600);
    assert_eq!(report.clock_ms, 600);
    assert_eq!(report.completed_popout_ids, vec![popout_id]);
    assert_eq!(report.pruned_emote_count, 0);

    let report2 = state.advance_clock_ms(2_500);
    assert_eq!(report2.clock_ms, 3_100);
    assert_eq!(report2.pruned_emote_count, 1);
    assert!(report2.completed_banner_ids.contains(&banner_id));
}

#[test]
fn state_digest_is_deterministic_and_sensitive_to_mutations() {
    let build = || {
        let mut s = TurnPhaseCinemaState::new(2, 0, 1, PhaseRailStep::DeclareBlockers, false);
        s.phase_rail
            .set_stop_pin(1, PhaseRailStep::EndStep, StopPinScope::OpponentTurn, true);
        let _ = s.trigger_combat_banner();
        let _ = s
            .motion
            .spawn_flight("c-77", "Astral Express", 0, FlightKind::StackToBattlefield);
        let _ = s.emotes.send_emote(1, EmoteKind::Thinking, 250);
        s
    };
    let s1 = build();
    let s2 = build();
    assert_eq!(s1.digest_hex(), s2.digest_hex());
    assert_eq!(s1.digest_hex().len(), 16);

    let mut s3 = build();
    s3.set_reduced_motion(true);
    assert_ne!(s1.digest_hex(), s3.digest_hex());
}

#[test]
fn state_json_round_trip_preserves_full_fidelity_and_digest() {
    let mut state = TurnPhaseCinemaState::new(9, 2, 2, PhaseRailStep::CombatDamage, false);
    state
        .phase_rail
        .set_stop_pin(0, PhaseRailStep::Upkeep, StopPinScope::OpponentTurn, true);
    state
        .phase_rail
        .set_auto_pass(0, AutoPassMode::PassUntilResponse);
    let _ = state.trigger_boss_phase(2, "Sunday, Harmonious Choir");
    let _ = state.trigger_raccoon_betrayal("Stelle");
    let _ = state.motion.spawn_flight(
        "c-42",
        "Stellar Jade",
        2,
        FlightKind::GraveyardToCommandZone,
    );
    let _ = state.motion.spawn_trigger_popout(
        "perm-3",
        "Robin",
        2,
        "All attacking creatures get +1/+1.",
        0,
        1_200,
    );
    let _ = state
        .emotes
        .send_emote(2, EmoteKind::WatchTheTrashPanda, 50);
    state.emotes.mute_seat(3, true);
    let _ = state.advance_clock_ms(125);

    let json = serde_json::to_string(&state).expect("serialize");
    let decoded: TurnPhaseCinemaState = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, state);
    assert_eq!(decoded.digest_hex(), state.digest_hex());
}

#[test]
fn showcase_helper_produces_valid_summary_and_json() {
    let a = showcase_turn_phase_cinema_ux();
    let b = showcase_turn_phase_cinema_ux();
    assert_eq!(a, b);
    assert_eq!(a.phase_step_count, 11);
    assert_eq!(a.active_step, PhaseRailStep::Main1);
    assert_eq!(a.next_meaningful_stop, Some(PhaseRailStep::EndStep));
    assert_eq!(
        a.active_banner_headline.as_deref(),
        Some("YOUR TURN - TURN 3")
    );
    assert_eq!(a.active_flight_count, 1);
    assert_eq!(a.active_popout_count, 1);
    assert_eq!(a.emote_catalog_count, 10);
    assert_eq!(a.visible_emote_count, 2);
    assert_eq!(a.rate_limited_count, 0);

    let json = showcase_turn_phase_cinema_ux_json();
    assert!(json.contains("YOUR TURN - TURN 3"));
    assert!(json.contains(&a.digest_hex));
}

#[test]
fn all_user_facing_cinema_strings_are_ascii_safe() {
    for step in PhaseRailStep::ALL {
        assert!(step.label().is_ascii(), "non-ASCII step label");
        assert!(step.short_label().is_ascii(), "non-ASCII step short label");
    }

    let banners = [
        BannerKind::YourTurn { turn_number: 1 },
        BannerKind::PlayerTurn {
            player_name: "Stelle".to_owned(),
            turn_number: 2,
        },
        BannerKind::CombatPhase,
        BannerKind::TriggeredAbility {
            source_name: "Jing Yuan".to_owned(),
        },
        BannerKind::CommanderCast {
            commander_name: "Dan Heng".to_owned(),
            cast_count: 3,
        },
        BannerKind::BossPhaseTransition {
            phase_number: 2,
            boss_name: "Cocolia".to_owned(),
        },
        BannerKind::RaccoonBetrayal {
            traitor_name: "Stelle".to_owned(),
        },
    ];
    for kind in banners {
        let headline = kind.headline();
        let subtitle = kind.subtitle();
        assert!(headline.is_ascii(), "non-ASCII banner headline: {headline}");
        assert!(subtitle.is_ascii(), "non-ASCII banner subtitle: {subtitle}");
    }

    for emote in EmoteKind::ALL {
        assert!(emote.label().is_ascii(), "non-ASCII emote label");
        assert!(emote.code().is_ascii(), "non-ASCII emote code");
    }

    let errors = [
        CinemaUxError::ZeroFlightDuration,
        CinemaUxError::ZeroPopoutDuration,
        CinemaUxError::InvalidStepIndex(11),
        CinemaUxError::EmoteRateLimited {
            seat: 0,
            retry_after_ms: 4_000,
        },
    ];
    for err in errors {
        assert!(err.to_string().is_ascii(), "non-ASCII error display: {err}");
    }

    let showcase = showcase_turn_phase_cinema_ux();
    if let Some(headline) = &showcase.active_banner_headline {
        assert!(headline.is_ascii());
    }
    assert!(showcase_turn_phase_cinema_ux_json().is_ascii());
}

#[test]
fn deterministic_snapshot_phase_rail_flight_tweens_and_emote_wheel() {
    let mut rail = PhaseRailState::new(3, 0, 0, PhaseRailStep::Main1);
    rail.set_stop_pin(0, PhaseRailStep::EndStep, StopPinScope::OwnTurn, true);
    rail.set_stop_pin(0, PhaseRailStep::Upkeep, StopPinScope::Both, true);
    rail.set_auto_pass(0, AutoPassMode::PassUntilResponse);

    let slots: Vec<(u8, PhaseRailStep, SlotTimeline, SlotStopPin, bool, bool)> = rail
        .rail_snapshot(0)
        .into_iter()
        .map(|s| {
            (
                s.index,
                s.step,
                s.timeline,
                s.stop_pin,
                s.is_next_stop,
                s.has_priority_indicator,
            )
        })
        .collect();
    assert_eq!(slots.len(), 11);
    assert_eq!(
        slots,
        vec![
            (
                0,
                PhaseRailStep::Untap,
                SlotTimeline::Passed,
                SlotStopPin::None,
                false,
                false
            ),
            (
                1,
                PhaseRailStep::Upkeep,
                SlotTimeline::Passed,
                SlotStopPin::Both,
                false,
                false
            ),
            (
                2,
                PhaseRailStep::Draw,
                SlotTimeline::Passed,
                SlotStopPin::None,
                false,
                false
            ),
            (
                3,
                PhaseRailStep::Main1,
                SlotTimeline::Active,
                SlotStopPin::None,
                false,
                true
            ),
            (
                4,
                PhaseRailStep::BeginCombat,
                SlotTimeline::Upcoming,
                SlotStopPin::None,
                false,
                false
            ),
            (
                5,
                PhaseRailStep::DeclareAttackers,
                SlotTimeline::Upcoming,
                SlotStopPin::None,
                false,
                false
            ),
            (
                6,
                PhaseRailStep::DeclareBlockers,
                SlotTimeline::Upcoming,
                SlotStopPin::None,
                false,
                false
            ),
            (
                7,
                PhaseRailStep::CombatDamage,
                SlotTimeline::Upcoming,
                SlotStopPin::None,
                false,
                false
            ),
            (
                8,
                PhaseRailStep::Main2,
                SlotTimeline::Upcoming,
                SlotStopPin::None,
                false,
                false
            ),
            (
                9,
                PhaseRailStep::EndStep,
                SlotTimeline::Upcoming,
                SlotStopPin::Own,
                true,
                false
            ),
            (
                10,
                PhaseRailStep::Cleanup,
                SlotTimeline::Upcoming,
                SlotStopPin::None,
                false,
                false
            ),
        ]
    );

    let mut track = FlightAndPopoutTrack::new(false);
    let mut flight_samples = Vec::new();
    for kind in FlightKind::ALL {
        let _id = track.spawn_flight("c-snap", "Snapshot Card", 0, kind);
        let tween = track.flights.last().unwrap();
        let samples: Vec<(i32, i32, u32, u32)> = [0_u32, 2_500, 5_000, 7_500, 10_000]
            .into_iter()
            .map(|t| {
                let (pt, scale, eased) = tween.sample_at_bps(t);
                (pt.x_bps, pt.y_bps, scale, eased)
            })
            .collect();
        flight_samples.push((kind, samples));
    }
    assert_eq!(
        flight_samples,
        vec![
            (
                FlightKind::LibraryToHand,
                vec![
                    (8_900, 7_900, 6_500, 0),
                    (6_646, 7_745, 8_523, 5_781),
                    (5_488, 7_787, 9_562, 8_750),
                    (5_061, 8_110, 9_945, 9_844),
                    (5_000, 8_800, 10_000, 10_000),
                ]
            ),
            (
                FlightKind::HandToStack,
                vec![
                    (5_000, 8_800, 10_000, 0),
                    (6_503, 5_547, 9_538, 5_781),
                    (7_275, 4_025, 9_300, 8_750),
                    (7_559, 3_841, 9_213, 9_844),
                    (7_600, 4_600, 9_200, 10_000),
                ]
            ),
            (
                FlightKind::StackToBattlefield,
                vec![
                    (7_600, 4_600, 9_200, 0),
                    (6_097, 4_731, 8_276, 5_781),
                    (5_325, 4_900, 7_800, 8_750),
                    (5_041, 5_219, 7_625, 9_844),
                    (5_000, 5_800, 7_600, 10_000),
                ]
            ),
            (
                FlightKind::BattlefieldToGraveyard,
                vec![
                    (5_000, 5_800, 7_600, 0),
                    (7_370, 5_812, 6_676, 5_781),
                    (8_587, 5_900, 6_200, 8_750),
                    (9_036, 6_137, 6_025, 9_844),
                    (9_100, 6_600, 6_000, 10_000),
                ]
            ),
            (
                FlightKind::CommandZoneToStack,
                vec![
                    (1_100, 7_600, 8_200, 0),
                    (4_857, 4_816, 9_529, 5_781),
                    (6_787, 3_575, 10_212, 8_750),
                    (7_498, 3_597, 10_464, 9_844),
                    (7_600, 4_600, 10_500, 10_000),
                ]
            ),
            (
                FlightKind::GraveyardToCommandZone,
                vec![
                    (9_100, 6_600, 6_000, 0),
                    (4_476, 6_203, 7_271, 5_781),
                    (2_100, 6_175, 7_925, 8_750),
                    (1_225, 6_609, 8_165, 9_844),
                    (1_100, 7_600, 8_200, 10_000),
                ]
            ),
        ]
    );

    let mut wheel = EmoteWheelController::new(3_000);
    let e1 = wheel.send_emote(0, EmoteKind::Hello, 100);
    let e2 = wheel.send_emote(0, EmoteKind::Truce, 200);
    let e3 = wheel.send_emote(0, EmoteKind::RulesAreMadeToBeBroken, 300);
    let e4 = wheel.send_emote(0, EmoteKind::Oops, 400);
    assert!(matches!(e1, EmoteDispatchOutcome::Displayed(_)));
    assert!(matches!(e2, EmoteDispatchOutcome::Displayed(_)));
    assert!(matches!(e3, EmoteDispatchOutcome::Displayed(_)));
    assert_eq!(
        e4,
        EmoteDispatchOutcome::RateLimited {
            retry_after_ms: 9_700
        }
    );

    let showcase = showcase_turn_phase_cinema_ux();
    assert_eq!(showcase.digest_hex, "5898c0dacdc186e6");
    let json = showcase_turn_phase_cinema_ux_json();
    assert!(json.is_ascii());
    let decoded: ef_turn_phase_cinema_ux::TurnPhaseCinemaShowcase =
        serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, showcase);
}
