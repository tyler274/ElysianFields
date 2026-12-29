#![forbid(unsafe_code)]

use bevy::MinimalPlugins;
use bevy::app::App;
use ef_arena_bevy_gui::{G124TabletopUxBridgePlugin, G124TabletopUxBridgeState};
use ef_live_match_spectator_hud::SeatWinProbInput;
use ef_live_match_spectator_hud::commander_fow_and_ticker::{
    CommanderFowConfig, CommanderSeatSnapshot, CommanderSpectatorDelayBuffer,
};
use ef_mana_autotapper_ux::commander_autotap_solver::{
    CommanderAutotapRequest, CommanderManaAtom, CommanderManaCost,
};
use ef_mana_autotapper_ux::{ManaColor, ManaSource, ManaSymbol};
use ef_stack_trigger_ux::lifo_chain_and_apnap_reorder::{InterruptBannerMode, StackChainNode};
use ef_stack_trigger_ux::{SeatId, StackItemId, StackItemKind};
use ef_tabletop_hand_layout::arena_fan_polish::{ArenaFanCardInput, PlayableHaloKind};
use ef_turn_phase_cinema_ux::phase_stops_and_fast_forward::ArenaStopStep;

const BRIDGE_SRC: &str = include_str!("../src/g124_tabletop_ux_bridge.rs");

fn make_seat(seat: u8) -> CommanderSeatSnapshot {
    CommanderSeatSnapshot {
        seat_id: seat,
        display_name: format!("Seat{seat}"),
        win_prob_input: SeatWinProbInput {
            seat_id: seat,
            display_name: format!("Seat{seat}"),
            life: 40,
            board_power: 2,
            board_toughness: 3,
            hand_count: 7,
            open_mana: 2,
            commander_damage_taken: 0,
            poison_counters: 0,
            is_monarch: false,
            has_initiative: false,
        },
        public_cards: vec![format!("Cmdr{seat}")],
        hand_cards: vec![format!("Hidden{seat}")],
        library_order: vec![format!("Lib{seat}")],
        face_down_cards: vec![],
        private_decklist: vec![],
    }
}

#[test]
fn g124_tabletop_ux_bridge_is_pure_ascii_integer_safe_and_b0004_free() {
    assert!(BRIDGE_SRC.is_ascii());
    assert!(!BRIDGE_SRC.contains("unsafe "));
    assert!(!BRIDGE_SRC.contains('\u{2014}'));
    let gated = std::str::from_utf8(&[0x6e, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78]).expect("utf8");
    assert!(!BRIDGE_SRC.to_ascii_lowercase().contains(gated));
    let dab = std::str::from_utf8(&[0x44, 0x41, 0x42, 0x2d]).expect("utf8");
    assert!(!BRIDGE_SRC.contains(dab));

    // Pure integer basis-point state: zero float transforms/scales in the bridge module.
    assert!(!BRIDGE_SRC.contains("f32"));
    assert!(!BRIDGE_SRC.contains("f64"));
    assert!(!BRIDGE_SRC.contains("Transform::"));

    // Zero UI hierarchy spawning -> zero B0004 warning risk.
    assert!(!BRIDGE_SRC.contains("with_children"));
    assert!(!BRIDGE_SRC.contains("ChildOf("));
}

#[test]
fn g124_tabletop_ux_bridge_resets_match_state_cleanly_while_preserving_prefs() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(G124TabletopUxBridgePlugin);

    {
        let mut state = app.world_mut().resource_mut::<G124TabletopUxBridgeState>();
        state.motion_prefs.reduced_motion = true;
        state.motion_prefs.skip_transitions_0ms = true;
        state.auto_pass_active = true;
        state.interrupt_override = true;
        state.current_step = ArenaStopStep::CombatDamage;
        state.spectator_buffer = CommanderSpectatorDelayBuffer::new(CommanderFowConfig {
            delay_ticks: 0,
            decklists_visible: false,
            replay_unlocked: false,
            max_frames: 8,
            max_sparkline_points: 8,
            spoiler_book_index: 2,
        });
        state.set_hand_cards(
            vec![ArenaFanCardInput {
                card_id: 1,
                halo: PlayableHaloKind::InstantSpeed,
            }],
            Some(0),
        );
        state.set_stack_nodes(vec![StackChainNode {
            item_id: StackItemId(9),
            source_name: "Test Trigger".to_owned(),
            controller_seat: SeatId(0),
            kind: StackItemKind::TriggeredAbility,
            target_ids: Vec::new(),
            uncounterable: false,
            can_redirect_targets: false,
        }]);
        let req = CommanderAutotapRequest::new(
            CommanderManaCost::new(vec![CommanderManaAtom::Standard(ManaSymbol::Colored(
                ManaColor::U,
            ))]),
            vec![ManaSource::new("i1", "Island", vec![ManaColor::U]).with_basic()],
        );
        let _ = state.evaluate_autotap(&req);
        let _ = state.ingest_spectator_frame(
            5,
            3,
            1,
            [make_seat(0), make_seat(1), make_seat(2), make_seat(3)],
            Some("Old match event".to_owned()),
        );
        let _ = state.emit_ticker_line(5, 3, "Narrator", "Old match line", 200, 2);
    }

    app.update();

    let dirty_digest = {
        let state = app.world().resource::<G124TabletopUxBridgeState>();
        assert_eq!(state.fan_layout.slots.len(), 1);
        assert_eq!(state.stack_layout.cards.len(), 1);
        assert_eq!(
            state.interrupt_banner.mode,
            InterruptBannerMode::InterruptedAutoPass
        );
        assert!(state.last_autotap_plan.is_some());
        assert!(state.latest_visible_frame.is_some());
        assert!(state.latest_ticker_line.is_some());
        assert!(state.tick_count >= 1);
        state.snapshot_digest
    };

    app.world_mut()
        .resource_mut::<G124TabletopUxBridgeState>()
        .reset_for_new_match();
    app.update();

    let reset = app.world().resource::<G124TabletopUxBridgeState>();
    assert!(reset.hand_cards.is_empty());
    assert_eq!(reset.hovered_hand_index, None);
    assert!(!reset.auto_pass_active);
    assert!(!reset.interrupt_override);
    assert!(reset.fan_layout.slots.is_empty());
    assert!(reset.stack_nodes.is_empty());
    assert!(reset.stack_layout.cards.is_empty());
    assert_eq!(reset.interrupt_banner.mode, InterruptBannerMode::Hidden);
    assert_eq!(reset.current_step, ArenaStopStep::Upkeep);
    assert!(reset.last_autotap_plan.is_none());
    assert!(reset.latest_visible_frame.is_none());
    assert!(reset.latest_ticker_line.is_none());
    assert_eq!(reset.tick_count, 1);
    assert_ne!(reset.snapshot_digest, dirty_digest);
    // Accessibility/motion preferences survive match restart.
    assert!(reset.motion_prefs.reduced_motion);
    assert!(reset.motion_prefs.skip_transitions_0ms);
    assert_eq!(reset.fast_forward_timeline.total_transition_ms, 0);
}

#[test]
fn g124_tabletop_ux_bridge_repeated_restarts_produce_identical_digest() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(G124TabletopUxBridgePlugin);

    app.world_mut()
        .resource_mut::<G124TabletopUxBridgeState>()
        .reset_for_new_match();
    app.update();
    let digest_1 = app
        .world()
        .resource::<G124TabletopUxBridgeState>()
        .snapshot_digest;

    {
        let mut state = app.world_mut().resource_mut::<G124TabletopUxBridgeState>();
        state.set_hand_cards(
            vec![ArenaFanCardInput {
                card_id: 77,
                halo: PlayableHaloKind::None,
            }],
            None,
        );
    }
    app.update();
    assert_ne!(
        app.world()
            .resource::<G124TabletopUxBridgeState>()
            .snapshot_digest,
        digest_1
    );

    app.world_mut()
        .resource_mut::<G124TabletopUxBridgeState>()
        .reset_for_new_match();
    app.update();
    assert_eq!(
        app.world()
            .resource::<G124TabletopUxBridgeState>()
            .snapshot_digest,
        digest_1
    );
}
