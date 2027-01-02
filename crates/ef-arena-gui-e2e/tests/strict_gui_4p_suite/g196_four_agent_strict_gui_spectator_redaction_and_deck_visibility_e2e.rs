//! Wave G196.3: Strict GUI-only 5-client (`4 Human Players + 1 Live Spectator`)
//! dedicated-server TCP E2E verifying real-time public board sync, strict
//! hidden-information redaction, host-authoritative `decklist_visibility`
//! (`Closed -> Open -> Closed`) fail-closed purging, and mid-match spectator
//! disconnect/reconnect with zero disruption to the 4 players.
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//! - Zero `Concede` shortcuts

use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::transform::components::Transform;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaClientUxResource, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    build_headless_arena_app, seat_id,
};
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, LegalityStatus, PrimaryActionKind, TargetMode,
};
use ef_commander_dedicated_server::DedicatedCommanderServer;
use ef_commander_live_session::fnv1a_64;
use ef_format_ruleset_engine::DecklistVisibility;

const MAX_COMBAT_TICKS: usize = 3_000;
const MAX_COMBAT_WALL: Duration = Duration::from_secs(240);
const MAX_TOTAL_WALL: Duration = Duration::from_secs(300);
const MAX_WAIT_TICKS: usize = 2_000;

#[derive(Debug, Default)]
struct SpectatorMetrics {
    ticks_run: usize,
    pre_dc_turns: u32,
    post_rc_turns: u32,
    total_clicks: usize,
    lands_played: usize,
    spells_cast: usize,
    creatures_cast: usize,
    attackers_assigned: usize,
    targets_selected: usize,
    stack_passes: usize,
    redaction_checks: usize,
    hidden_leaks_seen: usize,
    vis_cycles: usize,
    spectator_reconnect_ok: bool,
    dead_clicks: usize,
    softlocks: usize,
}

fn loopback() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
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

fn pump_until_all(
    apps: &mut [App],
    spec: Option<&mut App>,
    start: Instant,
    label: &str,
    pred: impl Fn(&[App], Option<&App>) -> bool,
) {
    let mut spec_opt = spec;
    for tick in 0..MAX_WAIT_TICKS {
        assert!(
            start.elapsed() < MAX_TOTAL_WALL,
            "{label}: exceeded {MAX_TOTAL_WALL:?} wall-clock cap"
        );
        for app in apps.iter_mut() {
            app.update();
        }
        if let Some(s) = spec_opt.as_deref_mut() {
            s.update();
        }
        if pred(apps, spec_opt.as_deref()) {
            return;
        }
        if tick % 16 == 15 {
            std::thread::sleep(Duration::from_millis(1));
        } else {
            std::thread::yield_now();
        }
    }
    panic!("{label}: timed out after {MAX_WAIT_TICKS} ticks");
}

fn assert_spectator_redaction_and_sync(
    players: &mut [App],
    spectator: &mut App,
    labels: &[&str; 4],
    metrics: &mut SpectatorMetrics,
    check_turn_match: bool,
    start: Instant,
) {
    crate::assert_cross_seat_hud_life_consistency(players, labels, start, MAX_TOTAL_WALL);

    let enforce_redaction_and_check_parity = |players: &[App],
                                              spectator: &App,
                                              metrics: &mut SpectatorMetrics|
     -> Option<String> {
        let spec_res = spectator.world().resource::<ArenaGuiSessionResource>();
        let Some(spec_redacted) = spec_res.last_snapshot.as_ref() else {
            panic!("spectator missing redacted snapshot");
        };
        let Some(spec_raw) = spec_res.last_spectator_snapshot.as_ref() else {
            panic!("spectator missing SpectatorTableSnapshot");
        };
        assert!(
            spec_redacted.viewer_hand.is_empty(),
            "spectator must never receive viewer_hand cards"
        );
        assert!(
            spec_redacted.legal_actions.is_empty(),
            "spectator must never receive private legal_actions"
        );

        // Collect every hidden hand card ObjectId across all 4 players.
        let mut hidden_hand_ids: BTreeSet<u64> = BTreeSet::new();
        let mut player_lives: BTreeMap<u32, i32> = BTreeMap::new();
        let mut player_bf_ids: BTreeSet<u64> = BTreeSet::new();
        for (i, p) in players.iter().enumerate() {
            let pres = p.world().resource::<ArenaGuiSessionResource>();
            let Some(snap) = pres.last_snapshot.as_ref() else {
                continue;
            };
            let pid = seat_id(i as u8);
            for c in &snap.viewer_hand {
                hidden_hand_ids.insert(c.object_id.0);
            }
            if let Some(se) = snap.seats.iter().find(|s| s.player == pid) {
                player_lives.insert(pid.0, se.life);
                for card in &se.battlefield {
                    player_bf_ids.insert(card.object_id.0);
                }
            }
        }

        // Redaction invariants hold unconditionally on every tick so hidden
        // cards can never leak even transiently.
        for hidden_id in &hidden_hand_ids {
            if spec_raw.public_object_ids.contains(hidden_id) {
                metrics.hidden_leaks_seen += 1;
            }
            assert!(
                !spec_raw.public_object_ids.contains(hidden_id),
                "hidden hand card {hidden_id} leaked in spectator public_object_ids"
            );
        }

        for se in &spec_raw.seats {
            if let Some(&auth_life) = player_lives.get(&se.player.0)
                && se.life != auth_life
            {
                return Some(format!(
                    "spectator life mismatch for seat {} (spec={} vs player={auth_life})",
                    se.player.0, se.life
                ));
            }
        }

        if check_turn_match {
            let host_turn = players[0]
                .world()
                .resource::<ArenaGuiSessionResource>()
                .last_snapshot
                .as_ref()
                .map(|s| s.turn_number);
            if let Some(ht) = host_turn
                && spec_raw.turn_number != ht
            {
                return Some(format!(
                    "spectator turn ({}) lagged host turn ({ht})",
                    spec_raw.turn_number
                ));
            }
            for bf_id in &player_bf_ids {
                if !spec_raw.public_object_ids.contains(bf_id) {
                    return Some(format!(
                        "public battlefield permanent {bf_id} missing from spectator public_object_ids"
                    ));
                }
            }
        }

        None
    };

    if let Some(mut last_err) = enforce_redaction_and_check_parity(players, spectator, metrics) {
        let mut converged = false;
        for tick in 0..200_usize {
            if start.elapsed() >= MAX_TOTAL_WALL {
                break;
            }
            for p in players.iter_mut() {
                p.update();
            }
            spectator.update();
            match enforce_redaction_and_check_parity(players, spectator, metrics) {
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

    metrics.redaction_checks += 1;
}

fn step_player(
    app: &mut App,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    metrics: &mut SpectatorMetrics,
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
                if click_action(app, |a| {
                    *a == ArenaButtonAction::AttackAllTarget(defender_seat)
                }) {
                    metrics.total_clicks += 1;
                    metrics.attackers_assigned += table.legal_attacker_ids.len();
                } else {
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
            metrics.stack_passes += 1;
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

#[test]
fn four_agent_strict_gui_spectator_redaction_visibility_and_reconnect() {
    let _suite_permit = crate::acquire_suite_permit();
    let start = Instant::now();
    let labels = ["Stelle", "Kafka", "Herta", "Aventurine"];
    let decks = [
        ("Stelle", "astral-express"),
        ("Kafka", "belobog-bastion"),
        ("Herta", "xianzhou-vanguard"),
        ("Aventurine", "penacony-velvet"),
    ];
    let mut metrics = SpectatorMetrics::default();

    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind dedicated server");
    let addr = server.local_addr();

    // === Flow 1: Connect 4 Human Players + 1 Live Spectator over TCP ===
    let mut players: Vec<App> = decks
        .iter()
        .map(|&(name, deck)| {
            build_headless_arena_app(ArenaGuiLaunchConfig::ConnectDedicatedServer {
                server_addr: addr.to_string(),
                player_name: name.to_owned(),
                deck_id: deck.to_owned(),
            })
        })
        .collect();
    let mut spectator = build_headless_arena_app(ArenaGuiLaunchConfig::ConnectDedicatedServer {
        server_addr: addr.to_string(),
        player_name: "Watcher".to_owned(),
        deck_id: "astral-express".to_owned(),
    });

    pump_until_all(
        &mut players,
        Some(&mut spectator),
        start,
        "all_5_connected",
        |ps, sp| {
            ps.iter().all(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .dedicated_connected
            }) && sp.is_some_and(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .dedicated_connected
            })
        },
    );

    // Host creates room.
    assert!(click_action(&mut players[0], |a| {
        *a == ArenaButtonAction::LobbyToggleCreateModal
    }));
    assert!(click_action(&mut players[0], |a| {
        *a == ArenaButtonAction::LobbySubmitCreateRoom
    }));
    metrics.total_clicks += 2;
    pump_until_all(
        &mut players,
        Some(&mut spectator),
        start,
        "room_created",
        |ps, _| {
            ps[0]
                .world()
                .resource::<ArenaGuiSessionResource>()
                .dedicated_room_id
                .is_some()
        },
    );
    let room_id = players[0]
        .world()
        .resource::<ArenaGuiSessionResource>()
        .dedicated_room_id
        .as_ref()
        .expect("host room id")
        .0
        .clone();

    // Seats 1-3 refresh & join; Spectator refreshes & spectates.
    for p in players.iter_mut().skip(1) {
        assert!(click_action(p, |a| *a == ArenaButtonAction::LobbyRefreshRooms));
        metrics.total_clicks += 1;
    }
    assert!(click_action(&mut spectator, |a| {
        *a == ArenaButtonAction::LobbyRefreshRooms
    }));
    metrics.total_clicks += 1;
    pump_until_all(
        &mut players,
        Some(&mut spectator),
        start,
        "rooms_listed",
        |ps, sp| {
            let ok_p = ps.iter().skip(1).all(|a| {
                a.world()
                    .resource::<ArenaClientUxResource>()
                    .lobby_browser
                    .rooms
                    .iter()
                    .any(|r| r.room_id == room_id)
            });
            let ok_s = sp.is_some_and(|a| {
                a.world()
                    .resource::<ArenaClientUxResource>()
                    .lobby_browser
                    .rooms
                    .iter()
                    .any(|r| r.room_id == room_id)
            });
            ok_p && ok_s
        },
    );

    for p in players.iter_mut().skip(1) {
        assert!(click_action(p, |a| {
            matches!(a, ArenaButtonAction::LobbyJoinRoom(id) if id == &room_id)
        }));
        metrics.total_clicks += 1;
    }
    assert!(click_action(&mut spectator, |a| {
        matches!(a, ArenaButtonAction::LobbySpectateRoom(id) if id == &room_id)
    }));
    metrics.total_clicks += 1;
    pump_until_all(
        &mut players,
        Some(&mut spectator),
        start,
        "all_5_in_room",
        |ps, sp| {
            let ok_p = ps.iter().all(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .dedicated_room_id
                    .is_some()
            });
            let ok_s = sp.is_some_and(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .dedicated_spectating
            });
            ok_p && ok_s
        },
    );

    // Non-host seats & Spectator must NOT see host-only lobby admin controls.
    for (i, p) in players.iter_mut().enumerate().skip(1) {
        let acts = list_actions(p);
        assert!(
            !acts.iter().any(|a| matches!(
                a,
                ArenaButtonAction::LobbyToggleDecklistVisibility
                    | ArenaButtonAction::LobbyStartMatch
                    | ArenaButtonAction::LobbyAddBot
            )),
            "{}: non-host must not see admin lobby buttons",
            labels[i]
        );
    }
    let spec_lobby_acts = list_actions(&mut spectator);
    assert!(
        !spec_lobby_acts.iter().any(|a| matches!(
            a,
            ArenaButtonAction::LobbyToggleDecklistVisibility
                | ArenaButtonAction::LobbyStartMatch
                | ArenaButtonAction::LobbyAddBot
                | ArenaButtonAction::LobbyToggleReady
        )),
        "spectator must not see admin or Ready buttons"
    );

    // === Flow 2: Host-Authoritative Decklist Visibility (Closed -> Open -> Closed) ===
    assert!(click_action(&mut spectator, |a| {
        *a == ArenaButtonAction::LobbyRequestSeatDecklists
    }));
    assert!(click_action(&mut players[1], |a| {
        *a == ArenaButtonAction::LobbyRequestSeatDecklists
    }));
    metrics.total_clicks += 2;
    pump_until_all(
        &mut players,
        Some(&mut spectator),
        start,
        "decklists_closed",
        |ps, sp| {
            ps[1]
                .world()
                .resource::<ArenaGuiSessionResource>()
                .seat_decklists
                .len()
                == 4
                && sp.is_some_and(|a| {
                    a.world()
                        .resource::<ArenaGuiSessionResource>()
                        .seat_decklists
                        .len()
                        == 4
                })
        },
    );
    {
        let s_entries = &spectator
            .world()
            .resource::<ArenaGuiSessionResource>()
            .seat_decklists;
        assert!(
            s_entries.iter().all(|e| e.visible_decklist.is_none()),
            "spectator must see 0 decklists while Closed"
        );
        let p1_entries = &players[1]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .seat_decklists;
        assert_eq!(
            p1_entries
                .iter()
                .filter(|e| e.visible_decklist.is_some())
                .count(),
            1,
            "seat 1 must see only its own decklist while Closed"
        );
    }

    // Host toggles Closed -> Open.
    assert!(click_action(&mut players[0], |a| {
        *a == ArenaButtonAction::LobbyToggleDecklistVisibility
    }));
    metrics.total_clicks += 1;
    pump_until_all(
        &mut players,
        Some(&mut spectator),
        start,
        "vis_open_all_5",
        |ps, sp| {
            ps.iter().all(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .active_ruleset
                    .decklist_visibility
                    == DecklistVisibility::Open
            }) && sp.is_some_and(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .active_ruleset
                    .decklist_visibility
                    == DecklistVisibility::Open
            })
        },
    );
    assert!(click_action(&mut spectator, |a| {
        *a == ArenaButtonAction::LobbyRequestSeatDecklists
    }));
    metrics.total_clicks += 1;
    pump_until_all(
        &mut players,
        Some(&mut spectator),
        start,
        "spec_decklists_open",
        |_, sp| {
            sp.is_some_and(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .seat_decklists
                    .iter()
                    .filter(|e| e.visible_decklist.is_some())
                    .count()
                    == 4
            })
        },
    );
    metrics.vis_cycles += 1;

    // Host toggles Open -> Closed (must purge cached spectator decklists fail-closed!).
    assert!(click_action(&mut players[0], |a| {
        *a == ArenaButtonAction::LobbyToggleDecklistVisibility
    }));
    metrics.total_clicks += 1;
    pump_until_all(
        &mut players,
        Some(&mut spectator),
        start,
        "vis_closed_again",
        |ps, sp| {
            ps.iter().all(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .active_ruleset
                    .decklist_visibility
                    == DecklistVisibility::Closed
            }) && sp.is_some_and(|a| {
                let s = a.world().resource::<ArenaGuiSessionResource>();
                s.active_ruleset.decklist_visibility == DecklistVisibility::Closed
                    && s.seat_decklists
                        .iter()
                        .all(|e| e.visible_decklist.is_none())
            })
        },
    );
    metrics.vis_cycles += 1;

    // === Flow 3: Start 4p Match & Verify Live Spectator Sync + Redaction ===
    for p in &mut players {
        assert!(click_action(p, |a| *a == ArenaButtonAction::LobbyToggleReady));
        metrics.total_clicks += 1;
    }
    assert!(click_action(&mut players[0], |a| {
        *a == ArenaButtonAction::LobbyStartMatch
    }));
    metrics.total_clicks += 1;
    pump_until_all(
        &mut players,
        Some(&mut spectator),
        start,
        "match_started_5",
        |ps, sp| {
            let ok_p = ps.iter().all(|a| {
                a.world().resource::<ArenaGuiSessionResource>().gui.screen
                    == ArenaScreen::MulliganModal
            });
            let ok_s = sp.is_some_and(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .last_spectator_snapshot
                    .is_some()
            });
            ok_p && ok_s
        },
    );

    for p in &mut players {
        assert!(click_action(p, |a| *a == ArenaButtonAction::KeepHand));
        metrics.total_clicks += 1;
    }
    pump_until_all(
        &mut players,
        Some(&mut spectator),
        start,
        "live_tabletop_4",
        |ps, _| {
            ps.iter().all(|a| {
                a.world().resource::<ArenaGuiSessionResource>().gui.screen
                    == ArenaScreen::LiveTabletop
            })
        },
    );

    // Initial post-keep redaction check.
    assert_spectator_redaction_and_sync(
        &mut players,
        &mut spectator,
        &labels,
        &mut metrics,
        true,
        start,
    );

    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 4] = Default::default();
    let mut idle_ticks = 0_usize;

    for tick in 0..MAX_COMBAT_TICKS {
        if start.elapsed() >= MAX_COMBAT_WALL {
            break;
        }
        metrics.ticks_run = tick + 1;
        for p in &mut players {
            p.update();
        }
        spectator.update();

        if let Some(t) = players[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .table
            .as_ref()
        {
            metrics.pre_dc_turns = metrics.pre_dc_turns.max(t.turn_number);
        }

        let mut any_acted = false;
        for (i, p) in players.iter_mut().enumerate() {
            if step_player(p, labels[i], &mut attempted_by_seat[i], &mut metrics) {
                any_acted = true;
                break;
            }
        }

        if tick % 150 == 0 {
            let turns: BTreeSet<u32> = players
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
                assert_spectator_redaction_and_sync(
                    &mut players,
                    &mut spectator,
                    &labels,
                    &mut metrics,
                    true,
                    start,
                );
            }
        }

        if any_acted {
            idle_ticks = 0;
        } else {
            idle_ticks += 1;
            if idle_ticks > 250 {
                metrics.softlocks += 1;
                break;
            }
        }

        if metrics.pre_dc_turns >= 6 && metrics.lands_played >= 4 && metrics.spells_cast >= 1 {
            break;
        }
    }

    assert_eq!(metrics.softlocks, 0, "pre-disconnect phase softlocked");
    assert_eq!(
        metrics.dead_clicks, 0,
        "pre-disconnect phase had dead clicks"
    );
    assert!(
        metrics.pre_dc_turns >= 6,
        "expected >= 6 turns before spectator disconnect"
    );

    // Settle all 5 clients on the same turn before disconnect.
    let target_pre_turn = metrics.pre_dc_turns;
    pump_until_all(
        &mut players,
        Some(&mut spectator),
        start,
        "pre_dc_settle",
        |ps, sp| {
            let p_ok = ps.iter().all(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .last_snapshot
                    .as_ref()
                    .is_some_and(|sn| sn.turn_number == target_pre_turn)
            });
            let s_ok = sp.is_some_and(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .last_spectator_snapshot
                    .as_ref()
                    .is_some_and(|sn| sn.turn_number == target_pre_turn)
            });
            p_ok && s_ok
        },
    );
    assert_spectator_redaction_and_sync(
        &mut players,
        &mut spectator,
        &labels,
        &mut metrics,
        true,
        start,
    );

    // === Flow 4: Spectator Mid-Match Disconnect & Reconnect (Zero Player Disruption) ===
    drop(spectator);

    // Players keep playing smoothly across >= 2 additional turns while spectator is offline.
    let post_dc_target_turn = target_pre_turn.saturating_add(2);
    let mut offline_idle = 0_usize;
    for tick in 0..MAX_COMBAT_TICKS {
        if start.elapsed() >= MAX_COMBAT_WALL {
            break;
        }
        metrics.ticks_run += 1;
        for p in &mut players {
            p.update();
        }
        if let Some(t) = players[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .table
            .as_ref()
        {
            metrics.post_rc_turns = metrics.post_rc_turns.max(t.turn_number);
        }
        if metrics.post_rc_turns >= post_dc_target_turn {
            break;
        }
        let mut acted = false;
        for (i, p) in players.iter_mut().enumerate() {
            if step_player(p, labels[i], &mut attempted_by_seat[i], &mut metrics) {
                acted = true;
                break;
            }
        }
        if acted {
            offline_idle = 0;
        } else {
            offline_idle += 1;
            if offline_idle > 250 {
                metrics.softlocks += 1;
                break;
            }
        }
        if tick % 200 == 0 {
            for p in &mut players {
                assert_all_transforms_finite(p, "offline_play");
            }
        }
    }
    assert_eq!(
        metrics.softlocks, 0,
        "players disrupted while spectator offline"
    );
    assert!(
        metrics.post_rc_turns >= post_dc_target_turn,
        "expected >= {post_dc_target_turn} turns while spectator offline (got {})",
        metrics.post_rc_turns
    );

    // Fresh 5th Spectator reconnects mid-match via real GUI buttons.
    let mut spectator_reconn =
        build_headless_arena_app(ArenaGuiLaunchConfig::ConnectDedicatedServer {
            server_addr: addr.to_string(),
            player_name: "WatcherBack".to_owned(),
            deck_id: "astral-express".to_owned(),
        });
    pump_until_all(
        &mut players,
        Some(&mut spectator_reconn),
        start,
        "spec_reconn_connected",
        |_, sp| {
            sp.is_some_and(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .dedicated_connected
            })
        },
    );
    assert!(click_action(&mut spectator_reconn, |a| {
        *a == ArenaButtonAction::LobbyRefreshRooms
    }));
    metrics.total_clicks += 1;
    pump_until_all(
        &mut players,
        Some(&mut spectator_reconn),
        start,
        "spec_reconn_listed",
        |_, sp| {
            sp.is_some_and(|a| {
                a.world()
                    .resource::<ArenaClientUxResource>()
                    .lobby_browser
                    .rooms
                    .iter()
                    .any(|r| r.room_id == room_id)
            })
        },
    );
    spectator_reconn.update();
    assert!(click_action(&mut spectator_reconn, |a| {
        matches!(a, ArenaButtonAction::LobbySpectateRoom(id) if id == &room_id)
    }));
    metrics.total_clicks += 1;

    let final_turn = metrics.post_rc_turns;
    pump_until_all(
        &mut players,
        Some(&mut spectator_reconn),
        start,
        "spec_reconn_synced_midmatch",
        |ps, sp| {
            let p_ok = ps.iter().all(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .last_snapshot
                    .as_ref()
                    .is_some_and(|sn| sn.turn_number == final_turn)
            });
            let s_ok = sp.is_some_and(|a| {
                let s = a.world().resource::<ArenaGuiSessionResource>();
                s.dedicated_spectating
                    && s.last_spectator_snapshot
                        .as_ref()
                        .is_some_and(|sn| sn.turn_number == final_turn)
            });
            p_ok && s_ok
        },
    );

    assert_spectator_redaction_and_sync(
        &mut players,
        &mut spectator_reconn,
        &labels,
        &mut metrics,
        true,
        start,
    );
    metrics.spectator_reconnect_ok = true;

    for (i, p) in players.iter_mut().enumerate() {
        let tx = collect_rendered_texts(p);
        assert_rendered_texts_ascii(&tx, labels[i]);
        assert_all_transforms_finite(p, labels[i]);
    }
    let spec_tx = collect_rendered_texts(&mut spectator_reconn);
    assert_rendered_texts_ascii(&spec_tx, "SpectatorReconnect");
    assert_all_transforms_finite(&mut spectator_reconn, "SpectatorReconnect");

    server.shutdown();

    let elapsed_ms = start.elapsed().as_millis();
    assert!(elapsed_ms < MAX_TOTAL_WALL.as_millis());
    let digest_payload = format!(
        "g196_3|PRE{}|POST{}|L{}|SP{}|CR{}|ATK{}|TGT{}|RED{}|LEAK{}|VIS{}|RC{}|DEAD{}|SL{}",
        metrics.pre_dc_turns,
        metrics.post_rc_turns,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.attackers_assigned,
        metrics.targets_selected,
        metrics.redaction_checks,
        metrics.hidden_leaks_seen,
        metrics.vis_cycles,
        metrics.spectator_reconnect_ok,
        metrics.dead_clicks,
        metrics.softlocks,
    );
    let digest = fnv1a_64(digest_payload.as_bytes());
    println!(
        "G196_3_SPECTATOR_E2E: elapsed_ms={} ticks={} pre_t={} post_t={} clicks={} lands={} spells={} creatures={} atk={} tgt={} stack_pass={} red_chk={} leaks={} vis={} reconn={} dead={} softlocks={} digest=0x{digest:016x}",
        elapsed_ms,
        metrics.ticks_run,
        metrics.pre_dc_turns,
        metrics.post_rc_turns,
        metrics.total_clicks,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.attackers_assigned,
        metrics.targets_selected,
        metrics.stack_passes,
        metrics.redaction_checks,
        metrics.hidden_leaks_seen,
        metrics.vis_cycles,
        metrics.spectator_reconnect_ok,
        metrics.dead_clicks,
        metrics.softlocks,
    );
}
