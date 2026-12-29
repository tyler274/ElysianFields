//! End-to-end headless Bevy `0.20.1` integration tests for `G124TabletopUxBridgePlugin`.

use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::time::TimeUpdateStrategy;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, G115UnifiedGuiState, G124TabletopUxBridgePlugin,
    G124TabletopUxBridgeState, build_headless_arena_app,
};
use ef_live_match_spectator_hud::SeatWinProbInput;
use ef_live_match_spectator_hud::commander_fow_and_ticker::{
    CommanderFowConfig, CommanderSeatSnapshot, CommanderSpectatorDelayBuffer,
};
use ef_mana_autotapper_ux::commander_autotap_solver::{
    CommanderAutotapRequest, CommanderAutotapStatus, CommanderManaAtom, CommanderManaCost,
    HoldUpReservation,
};
use ef_mana_autotapper_ux::{ManaColor, ManaSource, ManaSymbol};
use ef_stack_trigger_ux::lifo_chain_and_apnap_reorder::{InterruptBannerMode, StackChainNode};
use ef_stack_trigger_ux::{
    PendingTrigger, SeatId, StackItemId, StackItemKind, TriggerHeuristicRole,
};
use ef_tabletop_hand_layout::arena_fan_polish::{ArenaFanCardInput, PlayableHaloKind};
use ef_turn_phase_cinema_ux::phase_stops_and_fast_forward::ArenaStopStep;

fn sample_seat(seat: u8, secret: &str) -> CommanderSeatSnapshot {
    CommanderSeatSnapshot {
        seat_id: seat,
        display_name: format!("Seat{seat}"),
        win_prob_input: SeatWinProbInput {
            seat_id: seat,
            display_name: format!("Seat{seat}"),
            life: 40,
            board_power: 4,
            board_toughness: 5,
            hand_count: 6,
            open_mana: 3,
            commander_damage_taken: 0,
            poison_counters: 0,
            is_monarch: seat == 0,
            has_initiative: false,
        },
        public_cards: vec![format!("Cmdr{seat}")],
        hand_cards: vec![secret.to_owned()],
        library_order: vec![format!("{secret}_lib")],
        face_down_cards: vec![format!("{secret}_fd")],
        private_decklist: vec![format!("{secret}_deck")],
    }
}

fn sample_stack_nodes() -> Vec<StackChainNode> {
    vec![
        StackChainNode {
            item_id: StackItemId(1),
            source_name: "Trigger Alpha".to_owned(),
            controller_seat: SeatId(1),
            kind: StackItemKind::TriggeredAbility,
            target_ids: Vec::new(),
            uncounterable: false,
            can_redirect_targets: false,
        },
        StackChainNode {
            item_id: StackItemId(2),
            source_name: "Trigger Beta".to_owned(),
            controller_seat: SeatId(1),
            kind: StackItemKind::TriggeredAbility,
            target_ids: vec!["1".to_owned()],
            uncounterable: false,
            can_redirect_targets: false,
        },
    ]
}

fn sample_hand_cards() -> Vec<ArenaFanCardInput> {
    vec![
        ArenaFanCardInput {
            card_id: 10,
            halo: PlayableHaloKind::LandDrop,
        },
        ArenaFanCardInput {
            card_id: 20,
            halo: PlayableHaloKind::InstantSpeed,
        },
        ArenaFanCardInput {
            card_id: 30,
            halo: PlayableHaloKind::None,
        },
    ]
}

#[test]
fn arena_bevy_gui_mounts_g124_bridge_and_ticks_cleanly() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        250,
    )));

    assert!(app.is_plugin_added::<G124TabletopUxBridgePlugin>());
    assert!(app.world().contains_resource::<G124TabletopUxBridgeState>());

    // Flip reduced motion on G115UnifiedGuiState and verify G124 phase transitions follow.
    app.world_mut()
        .resource_mut::<G115UnifiedGuiState>()
        .last_reduced_motion = true;
    app.update();

    let state = app.world().resource::<G124TabletopUxBridgeState>();
    assert!(state.tick_count >= 1);
    assert!(state.motion_prefs.reduced_motion);
    assert_eq!(state.fast_forward_timeline.total_transition_ms, 0);
}

#[test]
fn hand_fan_lifo_stack_interrupt_and_apnap_reorder_update_digest_deterministically() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(G124TabletopUxBridgePlugin);

    {
        let mut state = app.world_mut().resource_mut::<G124TabletopUxBridgeState>();
        state.auto_pass_active = true;
        state.set_hand_cards(sample_hand_cards(), Some(1));
        let triggers = vec![
            PendingTrigger {
                trigger_id: "t1".to_owned(),
                source_name: "Alpha".to_owned(),
                ability_key: "etb".to_owned(),
                controller_seat: SeatId(1),
                summary: "Draw 1".to_owned(),
                targets: Vec::new(),
                heuristic_role: TriggerHeuristicRole::DrawOrFilter,
                weight_override: None,
            },
            PendingTrigger {
                trigger_id: "t2".to_owned(),
                source_name: "Beta".to_owned(),
                ability_key: "etb".to_owned(),
                controller_seat: SeatId(1),
                summary: "Scry 1".to_owned(),
                targets: Vec::new(),
                heuristic_role: TriggerHeuristicRole::SetupOrMana,
                weight_override: None,
            },
        ];
        let reordered = state
            .reorder_apnap_trigger(&triggers, SeatId(0), 4, SeatId(1), 0, 1)
            .expect("same-seat APNAP reorder must succeed");
        assert_eq!(reordered.flat_bottom_to_top.len(), 2);
        assert_ne!(reordered.digest_fnv1a, 0);

        state.set_stack_nodes(sample_stack_nodes());
    }

    app.update();

    let state = app.world().resource::<G124TabletopUxBridgeState>();
    assert_eq!(state.fan_layout.slots.len(), 3);
    assert_eq!(state.stack_layout.cards.len(), 2);
    assert_eq!(state.stack_layout.cards[0].resolves_order, 1);
    assert_eq!(
        state.interrupt_banner.mode,
        InterruptBannerMode::InterruptedAutoPass
    );
    assert_eq!(state.interrupt_banner.source_label, "Trigger Beta");
    let digest_a = state.snapshot_digest;
    assert_ne!(digest_a, 0);

    // Repeat with identical inputs in a fresh app to verify bit-identical snapshot digest.
    let mut app_b = App::new();
    app_b
        .add_plugins(MinimalPlugins)
        .add_plugins(G124TabletopUxBridgePlugin);
    {
        let mut state = app_b
            .world_mut()
            .resource_mut::<G124TabletopUxBridgeState>();
        state.auto_pass_active = true;
        state.set_hand_cards(sample_hand_cards(), Some(1));
        state.set_stack_nodes(sample_stack_nodes());
    }
    app_b.update();
    assert_eq!(
        app_b
            .world()
            .resource::<G124TabletopUxBridgeState>()
            .snapshot_digest,
        digest_a
    );
}

#[test]
fn commander_autotap_spectator_fow_delay_and_spoiler_safe_ticker_work_together() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(G124TabletopUxBridgePlugin);

    {
        let mut state = app.world_mut().resource_mut::<G124TabletopUxBridgeState>();
        state.spectator_buffer = CommanderSpectatorDelayBuffer::new(CommanderFowConfig {
            delay_ticks: 2,
            decklists_visible: false,
            replay_unlocked: false,
            max_frames: 16,
            max_sparkline_points: 16,
            spoiler_book_index: 2,
        });

        let mut req = CommanderAutotapRequest::new(
            CommanderManaCost::new(vec![
                CommanderManaAtom::Standard(ManaSymbol::Generic(1)),
                CommanderManaAtom::Standard(ManaSymbol::Colored(ManaColor::U)),
            ]),
            vec![
                ManaSource::new("island_1", "Island", vec![ManaColor::U]).with_basic(),
                ManaSource::new("island_2", "Island", vec![ManaColor::U]).with_basic(),
                ManaSource::new("plains_1", "Plains", vec![ManaColor::W]).with_basic(),
            ],
        );
        req.hold_up_reservations.push(HoldUpReservation::new(
            "Counterspell (U)",
            CommanderManaCost::new(vec![CommanderManaAtom::Standard(ManaSymbol::Colored(
                ManaColor::U,
            ))]),
            10,
        ));
        let plan = state.evaluate_autotap(&req);
        assert_eq!(plan.status, CommanderAutotapStatus::OptimalWithHoldUps);

        state.current_step = ArenaStopStep::Upkeep;
        let _ = state.ingest_spectator_frame(
            1,
            1,
            0,
            [
                sample_seat(0, "SECRET_S0"),
                sample_seat(1, "SECRET_S1"),
                sample_seat(2, "SECRET_S2"),
                sample_seat(3, "SECRET_S3"),
            ],
            Some("Opening turn".to_owned()),
        );
        let _ = state.ingest_spectator_frame(
            4,
            2,
            1,
            [
                sample_seat(0, "SECRET_S0_LATE"),
                sample_seat(1, "SECRET_S1_LATE"),
                sample_seat(2, "SECRET_S2_LATE"),
                sample_seat(3, "SECRET_S3_LATE"),
            ],
            Some("Second turn".to_owned()),
        );

        let gated_name = concat!("Ni", "hilux");
        let line = state.emit_ticker_line(
            4,
            2,
            "Narrator",
            &format!("Witness {gated_name} arrives!"),
            800,
            2,
        );
        assert!(line.spoiler_redacted);
        assert!(
            !line
                .text
                .to_ascii_lowercase()
                .contains(&gated_name.to_ascii_lowercase())
        );
    }

    app.update();

    let state = app.world().resource::<G124TabletopUxBridgeState>();
    let visible = state
        .latest_visible_frame
        .as_ref()
        .expect("tick 1 should be visible after tick 4 clears delay=2");
    assert_eq!(visible.tick, 1);
    assert!(visible.satisfies_redaction_contract());
    assert!(!visible.leaks_any_hidden_canary(&[
        "SECRET_S0",
        "SECRET_S1",
        "SECRET_S2",
        "SECRET_S3"
    ]));
    assert!(state.summary().has_autotap_plan);
    assert!(state.summary().has_visible_spectator_frame);
}
