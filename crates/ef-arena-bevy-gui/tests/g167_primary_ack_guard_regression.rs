#![forbid(unsafe_code)]
//! Wave G167.2 regression tests for the `PrimaryAction` pending-ack guard.

use std::collections::BTreeMap;

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, build_headless_arena_app,
    seat_id,
};
use ef_arena_gui_state::{ArenaScreen, ArenaUiInput, LobbySeatStatus};
use ef_commander_live_session::{
    CombatView, DeckId, PublicSeatView, RedactedTableSnapshot, SeatRole, SessionPhase,
};
use ef_mtg_rules::{ManaPool, Phase, PlayerStatus};

fn click_action(app: &mut App, pred: impl Fn(&ArenaButtonAction) -> bool) -> bool {
    let entity = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &ArenaButtonAction)>();
        q.iter(world)
            .find(|(_, action)| pred(action))
            .map(|(entity, _)| entity)
    };
    let Some(entity) = entity else {
        return false;
    };
    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    if let Ok(mut ent) = app.world_mut().get_entity_mut(entity) {
        ent.remove::<Pressed>();
    }
    true
}

fn has_rendered_text(app: &mut App, needle: &str) -> bool {
    let world = app.world_mut();
    let mut q = world.query::<&Text>();
    q.iter(world).any(|t| t.0.contains(needle))
}

fn sample_snapshot(turn: u32) -> RedactedTableSnapshot {
    let seats = (0..2_u8)
        .map(|s| PublicSeatView {
            player: seat_id(s),
            display_name: format!("Seat {s}"),
            role: SeatRole::Human,
            deck_id: DeckId::AstralExpress,
            life: 40,
            poison_counters: 0,
            status: PlayerStatus::Active,
            hand_count: 7,
            library_count: 92,
            graveyard_count: 0,
            graveyard: Vec::new(),
            battlefield: Vec::new(),
            command_zone: Vec::new(),
            commander_tax: BTreeMap::new(),
            mana_pool: ManaPool::default(),
            land_drops_used: 0,
            max_land_drops: 1,
            mulligans_taken: 0,
            has_kept_hand: true,
            awaiting_bottom_count: 0,
        })
        .collect();
    RedactedTableSnapshot {
        viewer: seat_id(0),
        session_phase: SessionPhase::ActiveGame,
        turn_number: turn,
        phase: Phase::PrecombatMain,
        active_player: seat_id(0),
        priority_player: Some(seat_id(0)),
        winner: None,
        viewer_hand: Vec::new(),
        viewer_library_count: 92,
        seats,
        stack_top_to_bottom: Vec::new(),
        exile_zone: Vec::new(),
        combat: CombatView::default(),
        commander_damage_matrix: BTreeMap::new(),
        commander_damage_entries: Vec::new(),
        legal_actions: Vec::new(),
        recent_log: Vec::new(),
        recent_emotes: Vec::new(),
        replay_digest: u64::from(turn),
    }
}

#[test]
fn duplicate_primary_click_suppressed_and_cleared_on_snapshot_advance() {
    let mut host = build_headless_arena_app(ArenaGuiLaunchConfig::HostPod {
        bind_addr: "127.0.0.1:0".to_owned(),
        seats: 2,
        bots: 0,
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
    });
    host.update();
    host.update();
    assert!(click_action(&mut host, |a| *a == ArenaButtonAction::HostPod));

    let addr = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .room_address
        .clone();
    let mut client = build_headless_arena_app(ArenaGuiLaunchConfig::JoinPod {
        server_addr: addr,
        player_name: "Kafka".to_owned(),
        deck_id: "penacony-reverie".to_owned(),
    });
    client.update();
    client.update();
    assert!(click_action(&mut client, |a| *a == ArenaButtonAction::JoinPod));

    for _ in 0..80 {
        host.update();
        client.update();
        if host
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen
            == ArenaScreen::MultiplayerLobby
            && host
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .lobby
                .seats
                .len()
                == 2
            && client
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .screen
                == ArenaScreen::MultiplayerLobby
        {
            break;
        }
    }

    for (idx, app) in [(0_u8, &mut host), (1_u8, &mut client)] {
        let ready = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .lobby
            .seats
            .iter()
            .find(|s| s.seat == idx)
            .is_some_and(|s| s.status == LobbySeatStatus::Ready);
        if !ready {
            assert!(click_action(app, |a| *a == ArenaButtonAction::ToggleReady));
        }
    }
    for _ in 0..40 {
        host.update();
        client.update();
        if host
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .lobby
            .seats
            .iter()
            .all(|s| s.status == LobbySeatStatus::Ready)
        {
            break;
        }
    }
    assert!(click_action(&mut host, |a| *a == ArenaButtonAction::StartMatch));
    for _ in 0..80 {
        host.update();
        client.update();
        if host
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen
            == ArenaScreen::MulliganModal
            && client
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .screen
                == ArenaScreen::MulliganModal
        {
            break;
        }
    }
    assert!(click_action(&mut host, |a| *a == ArenaButtonAction::KeepHand));
    assert!(click_action(&mut client, |a| *a == ArenaButtonAction::KeepHand));
    for _ in 0..80 {
        host.update();
        client.update();
        if host
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen
            == ArenaScreen::LiveTabletop
            && client
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .screen
                == ArenaScreen::LiveTabletop
        {
            break;
        }
    }

    // First PrimaryAction on active host sets pending_primary_ack_rev immediately.
    assert!(click_action(&mut host, |a| *a == ArenaButtonAction::PrimaryAction));
    {
        let s = host.world().resource::<ArenaGuiSessionResource>();
        assert!(s.is_awaiting_primary_ack());
        assert_eq!(s.pending_primary_ack_rev, Some(s.snapshot_revision));
    }
    assert!(has_rendered_text(&mut host, "Waiting..."));

    // Second click before server snapshot advances is suppressed.
    assert!(click_action(&mut host, |a| *a == ArenaButtonAction::PrimaryAction));
    let suppressed = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .primary_ack_suppressed_count;
    assert!(suppressed >= 1, "expected duplicate click suppression");

    // Pumping both apps delivers the updated TCP snapshot, clearing the guard automatically.
    for _ in 0..40 {
        host.update();
        client.update();
        if !host
            .world()
            .resource::<ArenaGuiSessionResource>()
            .is_awaiting_primary_ack()
        {
            break;
        }
    }
    assert!(
        !host
            .world()
            .resource::<ArenaGuiSessionResource>()
            .is_awaiting_primary_ack()
    );
}

#[test]
fn pending_ack_clears_on_server_error_snapshot_and_disconnect() {
    let mut res = ArenaGuiSessionResource::new(ArenaGuiLaunchConfig::default());
    let snap_rev_0 = res.snapshot_revision;

    res.pending_primary_ack_rev = Some(snap_rev_0);
    assert!(res.is_awaiting_primary_ack());

    // 1. Cleared on server rejection / error.
    res.push_rules_error("RULES_VIOLATION", "test rejection".to_owned());
    assert!(!res.is_awaiting_primary_ack());

    // 2. Cleared on snapshot revision advance.
    res.pending_primary_ack_rev = Some(res.snapshot_revision);
    res.apply_redacted_snapshot(sample_snapshot(2));
    assert!(res.snapshot_revision > snap_rev_0);
    assert!(!res.is_awaiting_primary_ack());

    // 3. Cleared on disconnect / return to menu.
    res.pending_primary_ack_rev = Some(res.snapshot_revision);
    res.disconnect_network();
    assert!(!res.is_awaiting_primary_ack());
}

#[test]
fn solo_mode_never_sets_pending_ack_guard() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: 42,
    });
    app.update();
    app.update();
    assert!(click_action(&mut app, |a| *a == ArenaButtonAction::PlaySoloVsBots));
    app.update();
    if app.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::MulliganModal {
        assert!(click_action(&mut app, |a| *a == ArenaButtonAction::KeepHand));
        app.update();
    }
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickPrimaryAction);
    app.update();
    assert!(
        !app.world()
            .resource::<ArenaGuiSessionResource>()
            .is_awaiting_primary_ack()
    );
}
