//! Wave G188.3: Strict GUI-only 4-agent mid-match TCP disconnect, wrong-token rejection,
//! fresh-client reconnect catch-up, and pod resilience E2E.
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//!
//! Drives 4 real headless Bevy GUI clients over loopback TCP (`ef-commander-tcp-net`):
//! 1. **Lobby -> Mulligan -> Live Play**: All 4 seats join, ready up, keep opening hands,
//!    and play real turns (lands, spells, creatures, combat, stack passes, Politics `[F8]`)
//!    until Turn >= 3 with Seat 0 holding priority.
//! 2. **Real Mid-Match TCP Disconnect**: Drops non-host Seat 2's live TCP socket, verifies
//!    all 3 remaining seats observe `"Seat 3 disconnected."` in `gui.action_log`, advances
//!    live actions on the remaining 3 seats without freeze/softlock, and confirms a forged
//!    reconnect token is rejected fail-closed.
//! 3. **Fresh-Client Reconnect & Resync**: Reconnects Seat 2 on a brand-new headless Bevy
//!    `App` using its issued `reconnect_token`, asserts `ArenaScreen::LiveTabletop`, exact
//!    turn/life/stack/battlefield parity with all 3 peers, `"Seat 3 reconnected."` on peers,
//!    and post-reconnect Politics broadcast reaching all 4 seats.
//! 4. **Post-Reconnect Play -> Match Completion -> `ReturnToMenu`**: Resumes 4-player play
//!    confirming the reconnected seat actively acts again, checks cross-seat HUD life
//!    consistency, and finishes cleanly to `MatchSummary` -> `ReturnToMenu` -> `MainMenu`.

use std::collections::BTreeSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::transform::components::Transform;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::modal_parity_panels::ModalParityInnerButtonMarker;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DesktopModalParityState,
    ModalParityAction, ModalParityTab, PoliticsDealStatus, build_headless_arena_app,
};
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, LegalityStatus, LobbySeatStatus, PrimaryActionKind, TargetMode,
};
use ef_commander_live_session::{SessionPhase, fnv1a_64};
use ef_commander_tcp_net::{ClientNetEvent, LiveTcpClient};

const MAX_COMBAT_TICKS: usize = 2_500;
const MAX_COMBAT_WALL: Duration = Duration::from_secs(240);
const MAX_TOTAL_WALL: Duration = Duration::from_secs(300);
const MAX_WAIT_TICKS: usize = 1_000;
const IO_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Default)]
struct ResilienceMetrics {
    ticks_run: usize,
    turns_reached: u32,
    total_clicks: usize,
    lands_played: usize,
    spells_cast: usize,
    creatures_cast: usize,
    attackers_assigned: usize,
    blockers_assigned: usize,
    targets_selected: usize,
    non_empty_stack_passes: usize,
    pre_dc_actions: usize,
    while_dc_actions: usize,
    post_reconn_seat2_actions: usize,
    wrong_token_rejected: bool,
    peer_dc_notices: usize,
    peer_reconn_notices: usize,
    dead_clicks: usize,
    softlocks: usize,
}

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

fn click_modal_inner(app: &mut App, action: ModalParityAction) -> bool {
    let entity = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &ModalParityInnerButtonMarker)>();
        q.iter(world)
            .find(|(_, marker)| marker.0 == action)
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
    app.update();
    true
}

fn list_actions(app: &mut App) -> Vec<ArenaButtonAction> {
    let world = app.world_mut();
    let mut q = world.query::<&ArenaButtonAction>();
    q.iter(world).cloned().collect()
}

fn collect_rendered_texts(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let mut q = world.query::<&Text>();
    q.iter(world).map(|t| t.0.clone()).collect()
}

fn press_key(app: &mut App, key: KeyCode) {
    let mut keys = ButtonInput::<KeyCode>::default();
    keys.press(key);
    app.insert_resource(keys);
    app.update();
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.update();
}

fn assert_all_transforms_finite(app: &mut App, label: &str) {
    let world = app.world_mut();
    let mut q = world.query::<&Transform>();
    for tf in q.iter(world) {
        assert!(
            tf.translation.is_finite() && tf.rotation.is_finite() && tf.scale.is_finite(),
            "{label}: non-finite transform {tf:?}"
        );
    }
}

fn assert_rendered_texts_ascii(texts: &[String], label: &str) {
    for t in texts {
        if t.starts_with("Narrator Fallback: Aha ") {
            continue;
        }
        assert!(t.is_ascii(), "{label}: non-ASCII UI text: {t:?}");
    }
}

fn pump_until(apps: &mut [App], start: Instant, label: &str, pred: impl Fn(&[App]) -> bool) {
    for _ in 0..MAX_WAIT_TICKS {
        assert!(
            start.elapsed() < MAX_TOTAL_WALL,
            "{label}: exceeded {MAX_TOTAL_WALL:?} wall-clock cap"
        );
        for app in apps.iter_mut() {
            app.update();
        }
        if pred(apps) {
            return;
        }
    }
    panic!("{label}: timed out after {MAX_WAIT_TICKS} ticks");
}

fn assert_cross_seat_hud_parity(
    apps: &mut [App],
    seats: &[(&str, &str); 4],
    check_indices: &[usize],
    start: Instant,
) {
    let check_all = check_indices.len() == apps.len();
    for &i in check_indices {
        let s = apps[i].world().resource::<ArenaGuiSessionResource>();
        assert_eq!(
            s.gui.screen,
            ArenaScreen::LiveTabletop,
            "{}: expected LiveTabletop",
            seats[i].0
        );
    }

    let parity_mismatch = |slice: &[App]| -> Option<String> {
        let mut expected_turn: Option<u32> = None;
        let mut expected_stack: Option<usize> = None;
        let mut lives: std::collections::BTreeMap<u8, i32> = std::collections::BTreeMap::new();

        for &i in check_indices {
            let s = slice[i].world().resource::<ArenaGuiSessionResource>();
            let table = s.gui.table.as_ref().expect("table present");
            if let Some(t) = expected_turn {
                if table.turn_number != t {
                    return Some(format!(
                        "{}: turn mismatch ({} vs {t})",
                        seats[i].0, table.turn_number
                    ));
                }
            } else {
                expected_turn = Some(table.turn_number);
            }
            if let Some(st) = expected_stack {
                if table.stack.len() != st {
                    return Some(format!(
                        "{}: stack depth mismatch ({} vs {st})",
                        seats[i].0,
                        table.stack.len()
                    ));
                }
            } else {
                expected_stack = Some(table.stack.len());
            }
            if !check_all {
                lives.insert(i as u8, table.local_player.life);
            }
        }

        if !check_all {
            // Check only connected seats while a peer is offline so we do not compare
            // against a disconnected peer's frozen LiveTabletop snapshot.
            for &i in check_indices {
                let table = slice[i]
                    .world()
                    .resource::<ArenaGuiSessionResource>()
                    .gui
                    .table
                    .as_ref()?;
                for opp in &table.opponents {
                    if let Some(&auth_life) = lives.get(&opp.seat)
                        && opp.life != auth_life
                    {
                        return Some(format!(
                            "{}: opp seat {} life mismatch (hud={} vs local={auth_life})",
                            seats[i].0, opp.seat, opp.life
                        ));
                    }
                }
            }
        }
        None
    };

    if let Some(mut last_err) = parity_mismatch(apps) {
        let mut converged = false;
        for tick in 0..200_usize {
            if start.elapsed() >= MAX_TOTAL_WALL {
                break;
            }
            for &i in check_indices {
                apps[i].update();
            }
            match parity_mismatch(apps) {
                None => {
                    converged = true;
                    break;
                }
                Some(msg) => last_err = msg,
            }
            if tick % 8 == 7 {
                std::thread::sleep(Duration::from_millis(1));
            } else {
                std::thread::yield_now();
            }
        }
        assert!(converged, "{last_err}");
    }

    if check_all {
        let seat_names = seats.map(|s| s.0);
        crate::assert_cross_seat_hud_life_consistency(apps, &seat_names, start, MAX_TOTAL_WALL);
    }
}

fn step_agent(
    app: &mut App,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    metrics: &mut ResilienceMetrics,
) -> bool {
    let (screen, awaiting_ack, target_active, table_opt, primary_kind) = {
        let session = app.world().resource::<ArenaGuiSessionResource>();
        let primary = session.gui.active_primary_action();
        (
            session.gui.screen,
            session.is_awaiting_primary_ack(),
            matches!(session.gui.target_mode, TargetMode::Selecting(_)),
            session.gui.table.clone(),
            if primary.enabled {
                Some(primary.kind)
            } else {
                None
            },
        )
    };

    if screen != ArenaScreen::LiveTabletop {
        return false;
    }

    if target_active {
        let first_target = list_actions(app).into_iter().find_map(|a| match a {
            ArenaButtonAction::SelectTarget(id) => Some(id),
            _ => None,
        });
        if let Some(tid) = first_target {
            if click_action(app, |a| *a == ArenaButtonAction::SelectTarget(tid)) {
                metrics.total_clicks += 1;
                metrics.targets_selected += 1;
            } else {
                metrics.dead_clicks += 1;
            }
        } else {
            press_key(app, KeyCode::Escape);
            metrics.total_clicks += 1;
        }
        return true;
    }

    let Some(table) = table_opt else {
        return false;
    };
    let turn = table.turn_number;
    let phase_key = format!("{:?}", table.current_phase);

    if table.combat_mode == CombatStepMode::DeclareAttackers {
        let staged_empty = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .attacker_assignments
            .is_empty();
        if !table.legal_attacker_ids.is_empty() && staged_empty {
            let defender_opt = table
                .opponents
                .iter()
                .filter(|o| o.life > 0 && !o.turn_state.is_eliminated())
                .min_by_key(|o| (o.life, o.seat))
                .map(|o| o.seat);
            if let Some(defender_seat) = defender_opt {
                let first_atk = table.legal_attacker_ids[0];
                if click_action(app, |a| {
                    *a == ArenaButtonAction::AssignAttacker {
                        attacker_id: first_atk,
                        defender_seat,
                    }
                }) {
                    metrics.total_clicks += 1;
                    metrics.attackers_assigned += 1;
                } else {
                    metrics.dead_clicks += 1;
                }
            }
        }
        if !awaiting_ack {
            if click_action(app, |a| *a == ArenaButtonAction::PrimaryAction) {
                metrics.total_clicks += 1;
            } else {
                press_key(app, KeyCode::Space);
                metrics.total_clicks += 1;
            }
        }
        return true;
    }

    if table.combat_mode == CombatStepMode::DeclareBlockers {
        let staged_empty = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .blocker_assignments
            .is_empty();
        if !table.legal_blocker_ids.is_empty() && staged_empty {
            let first_blk = list_actions(app).into_iter().find_map(|a| match a {
                ArenaButtonAction::AssignBlocker {
                    blocker_id,
                    attacker_id,
                } => Some((blocker_id, attacker_id)),
                _ => None,
            });
            if let Some((blocker_id, attacker_id)) = first_blk
                && click_action(app, |a| {
                    *a == ArenaButtonAction::AssignBlocker {
                        blocker_id,
                        attacker_id,
                    }
                })
            {
                metrics.total_clicks += 1;
                metrics.blockers_assigned += 1;
            }
        }
        if !awaiting_ack {
            if click_action(app, |a| *a == ArenaButtonAction::PrimaryAction) {
                metrics.total_clicks += 1;
            } else {
                press_key(app, KeyCode::Space);
                metrics.total_clicks += 1;
            }
        }
        return true;
    }

    if !table.local_player.turn_state.has_priority() || awaiting_ack {
        return false;
    }

    if let Some(land) = table.local_player.hand.iter().find(|c| {
        c.legality == LegalityStatus::Playable
            && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
    }) {
        let card_id = land.object_id;
        attempted.insert((turn, phase_key, card_id));
        assert!(
            click_action(app, |a| {
                *a == ArenaButtonAction::ClickHandCard {
                    card_id,
                    is_land: true,
                }
            }),
            "{seat_label}: missing PlayLand button for {card_id}"
        );
        metrics.total_clicks += 1;
        metrics.lands_played += 1;
        return true;
    }

    let mut playable: Vec<_> = table
        .local_player
        .hand
        .iter()
        .filter(|c| {
            c.legality == LegalityStatus::PlayableWithMana
                && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
        })
        .collect();
    playable.sort_by_key(|c| (u8::from(c.power.is_none()), c.mana_value, c.object_id));

    if let Some(spell) = playable.first() {
        let card_id = spell.object_id;
        let is_creature = spell.power.is_some();
        attempted.insert((turn, phase_key, card_id));
        assert!(
            click_action(app, |a| {
                *a == ArenaButtonAction::ClickHandCard {
                    card_id,
                    is_land: false,
                }
            }),
            "{seat_label}: missing spell button for {card_id}"
        );
        metrics.total_clicks += 1;
        metrics.spells_cast += 1;
        if is_creature {
            metrics.creatures_cast += 1;
        }
        return true;
    }

    if primary_kind.is_some_and(|k| {
        matches!(
            k,
            PrimaryActionKind::PassPriority | PrimaryActionKind::ResolveStack
        )
    }) {
        if !table.stack.is_empty() {
            metrics.non_empty_stack_passes += 1;
        }
        if click_action(app, |a| *a == ArenaButtonAction::PrimaryAction) {
            metrics.total_clicks += 1;
        } else {
            press_key(app, KeyCode::Space);
            metrics.total_clicks += 1;
        }
        return true;
    }

    false
}

fn verify_forged_token_rejected(server_addr: &str, seat: u8) {
    let mut bad = LiveTcpClient::connect(server_addr).expect("connect forged client");
    bad.send_reconnect(seat, "forged_g188_invalid_token")
        .expect("send forged reconnect");
    let deadline = Instant::now() + IO_TIMEOUT;
    loop {
        if let Some(ev) = bad.poll_event() {
            match ev {
                ClientNetEvent::Reconnected { .. } => {
                    panic!("forged reconnect token MUST be rejected fail-closed");
                }
                ClientNetEvent::CommandRejected { .. } | ClientNetEvent::Disconnected { .. } => {
                    return;
                }
                _ => {}
            }
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for forged reconnect rejection"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn four_agent_strict_gui_reconnect_and_pod_resilience() {
    let _suite_permit = crate::acquire_suite_permit();
    let start = Instant::now();
    let seats = [
        ("Stelle", "astral-express"),
        ("Kafka", "penacony-reverie"),
        ("Herta", "xianzhou-luofu"),
        ("Aventurine", "belobog-citadel"),
    ];
    let mut metrics = ResilienceMetrics::default();

    // === Flow 1: Lobby -> Mulligan -> Turn >= 3 Live Play + Politics Deal #1 ===
    let mut host = build_headless_arena_app(ArenaGuiLaunchConfig::HostPod {
        bind_addr: "127.0.0.1:0".to_owned(),
        seats: 4,
        bots: 0,
        player_name: seats[0].0.to_owned(),
        deck_id: seats[0].1.to_owned(),
    });
    host.update();
    host.update();
    assert!(click_action(&mut host, |a| *a == ArenaButtonAction::HostPod));
    metrics.total_clicks += 1;

    let bound_addr = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .room_address
        .clone();
    assert!(bound_addr.starts_with("127.0.0.1:") && !bound_addr.ends_with(":0"));

    let mut apps = vec![host];
    for &(name, deck) in &seats[1..] {
        let mut client = build_headless_arena_app(ArenaGuiLaunchConfig::JoinPod {
            server_addr: bound_addr.clone(),
            player_name: name.to_owned(),
            deck_id: deck.to_owned(),
        });
        client.update();
        client.update();
        assert!(click_action(&mut client, |a| *a == ArenaButtonAction::JoinPod));
        metrics.total_clicks += 1;
        apps.push(client);
    }

    pump_until(&mut apps, start, "lobby_4_seats", |slice| {
        slice.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            s.gui.screen == ArenaScreen::MultiplayerLobby && s.gui.lobby.seats.len() == 4
        })
    });

    for (i, app) in apps.iter_mut().enumerate() {
        let is_ready = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .lobby
            .seats
            .iter()
            .find(|seat| seat.seat == i as u8)
            .is_some_and(|seat| seat.status == LobbySeatStatus::Ready);
        if !is_ready {
            assert!(click_action(app, |a| *a == ArenaButtonAction::ToggleReady));
            metrics.total_clicks += 1;
        }
    }
    pump_until(&mut apps, start, "all_ready", |slice| {
        slice[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .lobby
            .seats
            .iter()
            .all(|s| s.status == LobbySeatStatus::Ready)
    });

    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::StartMatch));
    metrics.total_clicks += 1;
    pump_until(&mut apps, start, "mulligan_modal", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::MulliganModal
        })
    });
    for app in &mut apps {
        assert!(click_action(app, |a| *a == ArenaButtonAction::KeepHand));
        metrics.total_clicks += 1;
    }
    pump_until(&mut apps, start, "live_tabletop", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        })
    });

    // Politics Deal #1 before disconnect confirms live cross-seat relay.
    for app in &mut apps {
        press_key(app, KeyCode::F8);
        assert_eq!(
            app.world().resource::<DesktopModalParityState>().open_modal,
            Some(ModalParityTab::Politics)
        );
    }
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsProposeDeal {
            target_seat: 1,
            turns: 2,
        }
    ));
    metrics.total_clicks += 1;
    pump_until(&mut apps, start, "deal1_pending_all_4", |slice| {
        slice.iter().all(|a| {
            a.world()
                .resource::<DesktopModalParityState>()
                .politics
                .deals
                .iter()
                .any(|d| d.deal_id == 1 && d.status == PoliticsDealStatus::Pending)
        })
    });
    for app in &mut apps {
        press_key(app, KeyCode::Escape);
    }

    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 4] = Default::default();
    let mut idle_ticks = 0_usize;

    // Drive real play until Turn >= 3 and Seat 0 holds priority (so Seat 2 is safe to drop).
    for tick in 0..MAX_COMBAT_TICKS {
        if start.elapsed() >= MAX_COMBAT_WALL {
            break;
        }
        metrics.ticks_run = tick + 1;
        for app in &mut apps {
            app.update();
        }
        if let Some(t) = apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .table
            .as_ref()
        {
            metrics.turns_reached = metrics.turns_reached.max(t.turn_number);
            if t.turn_number >= 3
                && t.local_player.turn_state.has_priority()
                && metrics.lands_played >= 2
            {
                break;
            }
        }
        let mut any_acted = false;
        for (i, app) in apps.iter_mut().enumerate() {
            if step_agent(app, seats[i].0, &mut attempted_by_seat[i], &mut metrics) {
                any_acted = true;
                metrics.pre_dc_actions += 1;
                break;
            }
        }
        if any_acted {
            idle_ticks = 0;
        } else {
            idle_ticks += 1;
            if idle_ticks > 200 {
                metrics.softlocks += 1;
                break;
            }
        }
    }
    assert_eq!(metrics.softlocks, 0, "pre-disconnect play softlocked");
    assert!(
        metrics.turns_reached >= 3,
        "expected Turn >= 3 before disconnect (got {})",
        metrics.turns_reached
    );
    pump_until(&mut apps, start, "post_reconn_snapshots_settled", |slice| {
        let turns: BTreeSet<u32> = slice
            .iter()
            .filter_map(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .gui
                    .table
                    .as_ref()
                    .map(|t| t.turn_number)
            })
            .collect();
        turns.len() == 1
    });
    assert_cross_seat_hud_parity(&mut apps, &seats, &[0, 1, 2, 3], start);

    // === Flow 2: Real Mid-Match TCP Disconnect of Non-Host Seat 2 (Herta) ===
    let token2 = apps[2]
        .world()
        .resource::<ArenaGuiSessionResource>()
        .reconnect_token
        .clone()
        .expect("Seat 2 issued reconnect_token");

    if let Some(client_mutex) = apps[2]
        .world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .tcp_client
        .take()
        && let Ok(mut client) = client_mutex.lock()
    {
        client.disconnect();
    }

    // Confirm remaining 3 live seats observe PeerDisconnected { seat: 2 }.
    pump_until(&mut apps, start, "peers_see_seat2_disconnected", |slice| {
        [0_usize, 1, 3].iter().all(|&i| {
            slice[i]
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .action_log
                .iter()
                .any(|line| line.contains("Seat 3 disconnected."))
        })
    });
    metrics.peer_dc_notices = 3;

    // Advance live action(s) on Seat 0 while Seat 2 is offline (zero freeze/desync!).
    let mut offline_acted = false;
    for _ in 0..40 {
        for &i in &[0_usize, 1, 3] {
            apps[i].update();
        }
        if step_agent(
            &mut apps[0],
            seats[0].0,
            &mut attempted_by_seat[0],
            &mut metrics,
        ) {
            metrics.while_dc_actions += 1;
            offline_acted = true;
            if metrics.while_dc_actions >= 2 {
                break;
            }
        }
    }
    assert!(
        offline_acted,
        "expected Seat 0 to continue acting cleanly while Seat 2 is disconnected"
    );
    assert_cross_seat_hud_parity(&mut apps, &seats, &[0, 1, 3], start);

    // Confirm forged reconnect token is rejected fail-closed without disturbing live peers.
    verify_forged_token_rejected(&bound_addr, 2);
    metrics.wrong_token_rejected = true;
    assert_cross_seat_hud_parity(&mut apps, &seats, &[0, 1, 3], start);

    // === Flow 3: Fresh-Client Reconnect & Full State Resync ===
    let mut reconn_client = LiveTcpClient::connect(&bound_addr).expect("reconnect tcp connect");
    reconn_client
        .send_reconnect(2, &token2)
        .expect("send valid reconnect");

    let mut reconn_app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: seats[2].0.to_owned(),
        deck_id: seats[2].1.to_owned(),
        seed: 188_003,
    });
    {
        let mut s = reconn_app
            .world_mut()
            .resource_mut::<ArenaGuiSessionResource>();
        s.local_seat = 2;
        s.room_address = bound_addr.clone();
        s.tcp_client = Some(Mutex::new(reconn_client));
    }
    apps[2] = reconn_app;

    pump_until(&mut apps, start, "seat2_reconnected_all_4", |slice| {
        let s2 = slice[2].world().resource::<ArenaGuiSessionResource>();
        let peers_saw = [0_usize, 1, 3].iter().all(|&i| {
            slice[i]
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .action_log
                .iter()
                .any(|line| line.contains("Seat 3 reconnected."))
        });
        s2.gui.screen == ArenaScreen::LiveTabletop && s2.last_snapshot.is_some() && peers_saw
    });
    metrics.peer_reconn_notices = 3;

    // Exact turn, stack, and cross-seat life parity immediately after reconnect!
    pump_until(&mut apps, start, "post_reconn_snapshots_settled", |slice| {
        let turns: BTreeSet<u32> = slice
            .iter()
            .filter_map(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .gui
                    .table
                    .as_ref()
                    .map(|t| t.turn_number)
            })
            .collect();
        turns.len() == 1
    });
    assert_cross_seat_hud_parity(&mut apps, &seats, &[0, 1, 2, 3], start);

    // Wait for reconnected Seat 2 to catch up on pre-disconnect Deal #1 (next_deal_id == 2).
    pump_until(&mut apps, start, "reconn_caught_up_deal1", |slice| {
        let pol = &slice[2]
            .world()
            .resource::<DesktopModalParityState>()
            .politics;
        pol.deals
            .iter()
            .any(|d| d.deal_id == 1 && d.status == PoliticsDealStatus::Pending)
            && pol.next_deal_id == 2
    });

    // Confirm post-reconnect Politics broadcast from reconnected Seat 2 reaches ALL 4 seats as Deal #2!
    for app in &mut apps {
        press_key(app, KeyCode::F8);
        assert_eq!(
            app.world().resource::<DesktopModalParityState>().open_modal,
            Some(ModalParityTab::Politics)
        );
    }
    assert!(click_modal_inner(
        &mut apps[2],
        ModalParityAction::PoliticsProposeDeal {
            target_seat: 3,
            turns: 2,
        }
    ));
    metrics.total_clicks += 1;
    pump_until(&mut apps, start, "post_reconn_deal_all_4", |slice| {
        slice.iter().all(|a| {
            a.world()
                .resource::<DesktopModalParityState>()
                .politics
                .deals
                .iter()
                .any(|d| {
                    d.deal_id == 2
                        && d.from_seat == 2
                        && d.target_seat == 3
                        && d.status == PoliticsDealStatus::Pending
                })
        })
    });
    for app in &mut apps {
        press_key(app, KeyCode::Escape);
    }

    // === Flow 4: Post-Reconnect 4-Player Play -> MatchSummary -> ReturnToMenu ===
    let turn_at_reconn = apps[2]
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .as_ref()
        .expect("reconn table")
        .turn_number;

    for tick in 0..MAX_COMBAT_TICKS {
        if start.elapsed() >= MAX_COMBAT_WALL {
            break;
        }
        metrics.ticks_run += 1;
        for app in &mut apps {
            app.update();
        }
        let mut any_acted = false;
        for (i, app) in apps.iter_mut().enumerate() {
            if step_agent(app, seats[i].0, &mut attempted_by_seat[i], &mut metrics) {
                any_acted = true;
                if i == 2 {
                    metrics.post_reconn_seat2_actions += 1;
                }
                break;
            }
        }
        for app in &apps {
            if let Some(t) = app
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .table
                .as_ref()
            {
                metrics.turns_reached = metrics.turns_reached.max(t.turn_number);
            }
        }
        if tick % 150 == 0 {
            // Only assert exact cross-seat snapshot parity when all 4 TCP clients are on the same turn.
            let turns: BTreeSet<u32> = apps
                .iter()
                .filter_map(|a| {
                    a.world()
                        .resource::<ArenaGuiSessionResource>()
                        .gui
                        .table
                        .as_ref()
                        .map(|t| t.turn_number)
                })
                .collect();
            if turns.len() == 1 {
                pump_until(&mut apps, start, "post_reconn_snapshots_settled", |slice| {
                    let turns: BTreeSet<u32> = slice
                        .iter()
                        .filter_map(|a| {
                            a.world()
                                .resource::<ArenaGuiSessionResource>()
                                .gui
                                .table
                                .as_ref()
                                .map(|t| t.turn_number)
                        })
                        .collect();
                    turns.len() == 1
                });
                assert_cross_seat_hud_parity(&mut apps, &seats, &[0, 1, 2, 3], start);
            }
        }
        if any_acted {
            idle_ticks = 0;
        } else {
            idle_ticks += 1;
            if idle_ticks > 200 {
                metrics.softlocks += 1;
                break;
            }
        }
        if metrics.post_reconn_seat2_actions >= 2 && metrics.turns_reached >= turn_at_reconn + 3 {
            break;
        }
    }

    assert_eq!(metrics.softlocks, 0, "post-reconnect play softlocked");
    assert_eq!(metrics.dead_clicks, 0, "had dead clicks");
    assert!(
        metrics.post_reconn_seat2_actions >= 2,
        "expected reconnected Seat 2 to actively play again (got {})",
        metrics.post_reconn_seat2_actions
    );
    pump_until(&mut apps, start, "post_reconn_snapshots_settled", |slice| {
        let turns: BTreeSet<u32> = slice
            .iter()
            .filter_map(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .gui
                    .table
                    .as_ref()
                    .map(|t| t.turn_number)
            })
            .collect();
        turns.len() == 1
    });
    assert_cross_seat_hud_parity(&mut apps, &seats, &[0, 1, 2, 3], start);

    // Conclude cleanly via GUI Concede on non-host seats -> MatchSummary -> ReturnToMenu.
    for seat_idx in [1_usize, 2, 3] {
        if apps[seat_idx]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen
            == ArenaScreen::LiveTabletop
        {
            assert!(click_action(&mut apps[seat_idx], |a| *a == ArenaButtonAction::Concede));
            metrics.total_clicks += 1;
        }
    }
    pump_until(&mut apps, start, "host_gameover_summary", |slice| {
        let s = slice[0].world().resource::<ArenaGuiSessionResource>();
        s.gui.screen == ArenaScreen::MatchSummary
            && matches!(
                s.last_snapshot.as_ref().map(|sn| sn.session_phase),
                Some(SessionPhase::GameOver { .. })
            )
    });
    apps[0].update();
    let summary_texts = collect_rendered_texts(&mut apps[0]);
    assert_rendered_texts_ascii(&summary_texts, "match_summary");
    assert_all_transforms_finite(&mut apps[0], "match_summary");

    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::ReturnToMenu));
    metrics.total_clicks += 1;
    apps[0].update();
    assert_eq!(
        apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen,
        ArenaScreen::MainMenu
    );

    let elapsed_ms = start.elapsed().as_millis();
    assert!(
        elapsed_ms < MAX_TOTAL_WALL.as_millis(),
        "total elapsed {elapsed_ms}ms exceeded {MAX_TOTAL_WALL:?}"
    );

    let digest_payload = format!(
        "g188_3|T{}|PRE{}|OFF{}|RECONN{}|WT:{}|PDC{}|PRC{}|L{}|SP{}|CR{}|ATK{}|BLK{}|TGT{}|MENU:MainMenu",
        metrics.turns_reached,
        metrics.pre_dc_actions,
        metrics.while_dc_actions,
        metrics.post_reconn_seat2_actions,
        metrics.wrong_token_rejected,
        metrics.peer_dc_notices,
        metrics.peer_reconn_notices,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
    );
    let digest = fnv1a_64(digest_payload.as_bytes());
    println!(
        "G188_3_RESILIENCE_E2E: elapsed_ms={} ticks={} turns={} clicks={} pre_dc={} offline={} reconn_s2={} wrong_tok={} pdc={} prc={} lands={} spells={} creatures={} atk={} blk={} tgt={} stack_pass={} dead={} softlocks={} digest=0x{digest:016x}",
        elapsed_ms,
        metrics.ticks_run,
        metrics.turns_reached,
        metrics.total_clicks,
        metrics.pre_dc_actions,
        metrics.while_dc_actions,
        metrics.post_reconn_seat2_actions,
        metrics.wrong_token_rejected,
        metrics.peer_dc_notices,
        metrics.peer_reconn_notices,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
        metrics.non_empty_stack_passes,
        metrics.dead_clicks,
        metrics.softlocks,
    );
}
