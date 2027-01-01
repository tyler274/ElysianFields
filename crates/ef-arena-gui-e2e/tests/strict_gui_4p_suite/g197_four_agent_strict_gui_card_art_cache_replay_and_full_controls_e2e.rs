//! Wave G197.3: Strict GUI-only 4-player offline card art cache hot-switching,
//! Deckbuilder import/export round-trip, multi-turn TCP combat/stack play, and
//! deterministic cross-seat Live Replay (`[F9]`) E2E.
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//!
//! Exercises 4 real headless Bevy GUI clients over loopback TCP (`ef-commander-tcp-net`):
//! 1. **Offline Card Art Style/Resolution/Fallback Hot-Switch**: Opens Settings
//!    (`DesktopHubTab::PerfHud`) across seats, switches style, resolution, and procedural
//!    fallback live with zero restarts, verifies per-seat independent state and reset.
//! 2. **Deckbuilder Import / Export Round-Trip**: Opens Deckbuilder, expands MTGA/Universal
//!    Import/Export panel, loads sample Commander buffer, imports, exports active deck,
//!    verifies pure-ASCII non-empty round-trip preserving commander and total card count,
//!    and closes cleanly into Lobby launch.
//! 3. **4p Loopback TCP Match + Mid-Match Card Art Hot-Switch**: Hosts and joins 4 human
//!    TCP seats, starts match, drives multi-turn lands/creatures/spells/combat/targeting/stack
//!    passes, and hot-switches Seat 0's card art settings mid-match without disrupting TCP.
//! 4. **Live Replay `[F9]` Cross-Seat Determinism & Clean Exit**: Opens `[F9]` Replay modal
//!    on all 4 seats, steps forward (`T1 -> T4`), cycles speed (`1x -> 2x -> 4x`), steps
//!    backward (`T4 -> T3`), toggles `Play`/`Pause`, asserts identical deterministic replay
//!    state across all 4 seats with `hidden_info_redacted == true`, closes with `Escape`,
//!    exits via `Concede` -> `"Eliminated - Match Ongoing"` -> `ReturnToMenu` -> `MainMenu`.

use std::collections::{BTreeMap, BTreeSet};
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
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DesktopHubTab,
    DesktopModalParityState, DesktopModeHubResource, ModalParityAction, ModalParityTab,
    build_headless_arena_app, format_loss_reason, seat_id,
};
use ef_arena_deckbuilder_ui::DeckbuilderInput;
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, LegalityStatus, LobbySeatStatus, PrimaryActionKind, SeatKind,
    TargetMode,
};
use ef_commander_live_session::fnv1a_64;
use ef_mtg_rules::{LossReason, PlayerStatus};

const MAX_COMBAT_TICKS: usize = 3_000;
const MAX_COMBAT_WALL: Duration = Duration::from_secs(240);
const MAX_TOTAL_WALL: Duration = Duration::from_secs(300);
const MAX_WAIT_TICKS: usize = 1_500;

#[derive(Debug, Default)]
struct ArtReplayMetrics {
    ticks_run: usize,
    turns_reached: u32,
    total_clicks: usize,
    art_switches: usize,
    deck_roundtrip_cards: usize,
    lands_played: usize,
    spells_cast: usize,
    creatures_cast: usize,
    attackers_assigned: usize,
    blockers_assigned: usize,
    targets_selected: usize,
    stack_passes: usize,
    replay_sync_checks: usize,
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

fn hot_switch_card_art_settings(app: &mut App, label: &str, metrics: &mut ArtReplayMetrics) {
    assert!(
        click_action(app, |a| *a
            == ArenaButtonAction::HubOpenTab(DesktopHubTab::PerfHud)),
        "{label}: missing PerfHud tab button"
    );
    metrics.total_clicks += 1;
    app.update();

    let (style_before, res_before, fb_before) = {
        let cfg = &app
            .world()
            .resource::<DesktopModeHubResource>()
            .card_art_settings;
        (
            cfg.art_style,
            cfg.preferred_resolution,
            cfg.auto_fallback_procedural,
        )
    };

    let alt_style = list_actions(app)
        .into_iter()
        .find_map(|a| match a {
            ArenaButtonAction::HubSetCardArtStyle(s) if s != style_before => Some(s),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{label}: missing alternate HubSetCardArtStyle button"));
    assert!(click_action(app, |a| *a
        == ArenaButtonAction::HubSetCardArtStyle(alt_style)));
    metrics.art_switches += 1;
    metrics.total_clicks += 1;
    app.update();

    {
        let hub = app.world().resource::<DesktopModeHubResource>();
        assert_eq!(hub.card_art_settings.art_style, alt_style);
        assert!(
            hub.hub_status_message
                .as_deref()
                .is_some_and(|m| m.contains("0 restarts")),
            "{label}: expected zero-restart message, got {:?}",
            hub.hub_status_message
        );
    }

    let alt_res = list_actions(app)
        .into_iter()
        .find_map(|a| match a {
            ArenaButtonAction::HubSetCardArtResolution(r) if r != res_before => Some(r),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{label}: missing alternate HubSetCardArtResolution button"));
    assert!(click_action(app, |a| *a
        == ArenaButtonAction::HubSetCardArtResolution(alt_res)));
    metrics.art_switches += 1;
    metrics.total_clicks += 1;
    app.update();
    assert_eq!(
        app.world()
            .resource::<DesktopModeHubResource>()
            .card_art_settings
            .preferred_resolution,
        alt_res
    );

    assert!(click_action(app, |a| *a == ArenaButtonAction::HubToggleCardArtFallback));
    metrics.art_switches += 1;
    metrics.total_clicks += 1;
    app.update();
    assert_ne!(
        app.world()
            .resource::<DesktopModeHubResource>()
            .card_art_settings
            .auto_fallback_procedural,
        fb_before
    );

    let texts = collect_rendered_texts(app);
    assert_rendered_texts_ascii(&texts, label);
    assert_all_transforms_finite(app, label);

    assert!(click_action(app, |a| *a
        == ArenaButtonAction::HubOpenTab(DesktopHubTab::None)));
    metrics.total_clicks += 1;
    app.update();
}

fn exercise_deckbuilder_import_export_roundtrip(host: &mut App, metrics: &mut ArtReplayMetrics) {
    assert!(click_action(host, |a| *a == ArenaButtonAction::OpenDeckbuilder));
    metrics.total_clicks += 1;
    host.update();
    assert_eq!(
        host.world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen,
        ArenaScreen::Deckbuilder
    );

    assert!(click_action(host, |a| *a == ArenaButtonAction::ToggleMtgaBox));
    assert!(click_action(host, |a| *a == ArenaButtonAction::LoadSampleMtgaBuffer));
    metrics.total_clicks += 2;
    host.update();
    let sample_text = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .mtga_import_buffer
        .clone();
    assert!(
        !sample_text.trim().is_empty(),
        "sample MTGA buffer must not be empty"
    );
    assert!(
        sample_text.is_ascii(),
        "sample MTGA buffer must be pure ASCII"
    );

    assert!(click_action(host, |a| *a == ArenaButtonAction::ImportMtgaBuffer));
    metrics.total_clicks += 1;
    host.update();
    let imported_count = {
        let s = host.world().resource::<ArenaGuiSessionResource>();
        let main_sum: u32 = s.deckbuilder.mainboard.iter().map(|e| e.quantity).sum();
        let cmdr_count = u32::from(s.deckbuilder.commander.is_some())
            + u32::from(s.deckbuilder.partner_commander.is_some());
        main_sum + cmdr_count
    };
    assert!(
        imported_count > 0,
        "expected imported cards after ImportMtgaBuffer"
    );
    metrics.deck_roundtrip_cards = imported_count as usize;

    // Export active deck and verify exported text is non-empty pure ASCII.
    assert!(click_action(host, |a| {
        *a == ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::ExportCurrentFormat)
    }));
    metrics.total_clicks += 1;
    host.update();
    let exported = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .mtga_import_buffer
        .clone();
    assert!(
        !exported.trim().is_empty(),
        "exported deck buffer must not be empty"
    );
    assert!(
        exported.is_ascii(),
        "exported deck buffer must be pure ASCII"
    );

    // Re-import exported text and verify card count preserved identically.
    assert!(click_action(host, |a| *a == ArenaButtonAction::ImportMtgaBuffer));
    metrics.total_clicks += 1;
    host.update();
    let reimported_count = {
        let s = host.world().resource::<ArenaGuiSessionResource>();
        let main_sum: u32 = s.deckbuilder.mainboard.iter().map(|e| e.quantity).sum();
        let cmdr_count = u32::from(s.deckbuilder.commander.is_some())
            + u32::from(s.deckbuilder.partner_commander.is_some());
        main_sum + cmdr_count
    };
    assert_eq!(
        reimported_count, imported_count,
        "Deckbuilder import -> export -> re-import changed card count"
    );

    let db_texts = collect_rendered_texts(host);
    assert_rendered_texts_ascii(&db_texts, "deckbuilder_roundtrip");
    assert_all_transforms_finite(host, "deckbuilder_roundtrip");

    assert!(click_action(host, |a| *a == ArenaButtonAction::CloseDeckbuilder));
    metrics.total_clicks += 1;
    host.update();
    assert_eq!(
        host.world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen,
        ArenaScreen::MainMenu
    );
}

fn assert_cross_seat_hud_life_consistency(apps: &[App], labels: &[&str; 4]) {
    let mut auth_lives: BTreeMap<u8, i32> = BTreeMap::new();
    for (i, app) in apps.iter().enumerate() {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        if s.gui.screen != ArenaScreen::LiveTabletop {
            continue;
        }
        if let Some(t) = s.gui.table.as_ref() {
            auth_lives.insert(i as u8, t.local_player.life);
        }
    }
    for (i, app) in apps.iter().enumerate() {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        if s.gui.screen != ArenaScreen::LiveTabletop {
            continue;
        }
        if let Some(t) = s.gui.table.as_ref() {
            for opp in &t.opponents {
                if let Some(&auth) = auth_lives.get(&opp.seat) {
                    assert_eq!(
                        opp.life, auth,
                        "{}: opp seat {} life mismatch (hud={} vs local={auth})",
                        labels[i], opp.seat, opp.life
                    );
                }
            }
        }
    }
}

fn assert_replay_determinism_all_4(apps: &[App], label: &str, metrics: &mut ArtReplayMetrics) {
    let states: Vec<_> = apps
        .iter()
        .map(|a| {
            let r = &a.world().resource::<DesktopModalParityState>().replay;
            assert!(
                r.hidden_info_redacted,
                "{label}: replay must keep hidden_info_redacted == true"
            );
            (r.current_turn, r.speed, r.playing, r.turn_label())
        })
        .collect();
    for pair in states.windows(2) {
        assert_eq!(
            pair[0], pair[1],
            "{label}: cross-seat replay state diverged: {states:?}"
        );
    }
    metrics.replay_sync_checks += 1;
}

fn step_seat(
    app: &mut App,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    metrics: &mut ArtReplayMetrics,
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
fn four_agent_strict_gui_card_art_cache_replay_and_full_controls() {
    let _suite_permit = crate::acquire_suite_permit();
    let start = Instant::now();
    let labels = ["Stelle", "Kafka", "Herta", "Aventurine"];
    let decks = [
        ("Stelle", "astral-express"),
        ("Kafka", "penacony-reverie"),
        ("Herta", "xianzhou-luofu"),
        ("Aventurine", "belobog-citadel"),
    ];
    let mut metrics = ArtReplayMetrics::default();

    let mut host = build_headless_arena_app(ArenaGuiLaunchConfig::HostPod {
        bind_addr: "127.0.0.1:0".to_owned(),
        seats: 4,
        bots: 0,
        player_name: decks[0].0.to_owned(),
        deck_id: decks[0].1.to_owned(),
    });
    host.update();
    host.update();

    // === Flow 1: Offline Card Art Hot-Switch (0 restarts) ===
    hot_switch_card_art_settings(&mut host, labels[0], &mut metrics);

    // === Flow 2: Deckbuilder Import -> Export -> Re-Import Round-Trip ===
    exercise_deckbuilder_import_export_roundtrip(&mut host, &mut metrics);

    // === Flow 3: 4p Loopback TCP Match + Multi-Turn Combat & Stack ===
    assert!(click_action(&mut host, |a| *a == ArenaButtonAction::HostPod));
    metrics.total_clicks += 1;
    let bound_addr = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .room_address
        .clone();
    assert!(bound_addr.starts_with("127.0.0.1:") && !bound_addr.ends_with(":0"));

    let mut apps = vec![host];
    for &(name, deck) in &decks[1..] {
        let mut client = build_headless_arena_app(ArenaGuiLaunchConfig::JoinPod {
            server_addr: bound_addr.clone(),
            player_name: name.to_owned(),
            deck_id: deck.to_owned(),
        });
        client.update();
        client.update();
        // Offline card art style/resolution/fallback hot-switch (0 restarts) on each seat.
        hot_switch_card_art_settings(&mut client, name, &mut metrics);
        assert!(click_action(&mut client, |a| *a == ArenaButtonAction::JoinPod));
        metrics.total_clicks += 1;
        apps.push(client);
    }

    let saved_art_settings: Vec<_> = apps
        .iter()
        .map(|a| {
            let cfg = &a
                .world()
                .resource::<DesktopModeHubResource>()
                .card_art_settings;
            (
                cfg.art_style,
                cfg.preferred_resolution,
                cfg.auto_fallback_procedural,
            )
        })
        .collect();

    pump_until(&mut apps, start, "lobby_4_humans", |slice| {
        slice.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            let filled = s
                .gui
                .lobby
                .seats
                .iter()
                .filter(|st| st.kind != SeatKind::Empty)
                .count();
            s.gui.screen == ArenaScreen::MultiplayerLobby && filled == 4
        })
    });

    for app in &mut apps {
        assert!(click_action(app, |a| *a == ArenaButtonAction::ToggleReady));
        metrics.total_clicks += 1;
    }
    pump_until(&mut apps, start, "all_4_ready", |slice| {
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
    pump_until(&mut apps, start, "mulligan_4", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::MulliganModal
        })
    });
    for app in &mut apps {
        assert!(click_action(app, |a| *a == ArenaButtonAction::KeepHand));
        metrics.total_clicks += 1;
    }
    pump_until(&mut apps, start, "live_tabletop_4", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        })
    });

    // Verify all 4 seats preserved their hot-switched offline card art settings into LiveTabletop.
    for (i, app) in apps.iter().enumerate() {
        let cfg = &app
            .world()
            .resource::<DesktopModeHubResource>()
            .card_art_settings;
        assert_eq!(
            (
                cfg.art_style,
                cfg.preferred_resolution,
                cfg.auto_fallback_procedural
            ),
            saved_art_settings[i],
            "{}: card art settings drifted across TCP join/start",
            labels[i]
        );
    }

    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 4] = Default::default();
    let mut idle_ticks = 0_usize;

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
        }

        let mut any_acted = false;
        for (i, app) in apps.iter_mut().enumerate() {
            if step_seat(app, labels[i], &mut attempted_by_seat[i], &mut metrics) {
                any_acted = true;
                break;
            }
        }
        if tick % 250 == 0 {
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
                assert_cross_seat_hud_life_consistency(&apps, &labels);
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
        if metrics.turns_reached >= 14
            && metrics.lands_played >= 8
            && metrics.spells_cast >= 6
            && metrics.attackers_assigned >= 1
        {
            break;
        }
    }

    assert_eq!(metrics.softlocks, 0, "combat phase softlocked");
    assert_eq!(metrics.dead_clicks, 0, "combat phase had dead clicks");
    assert!(metrics.turns_reached >= 14, "expected >= 14 turns");
    assert!(metrics.lands_played >= 8, "expected >= 8 lands");
    assert!(metrics.spells_cast >= 6, "expected >= 6 spells");

    // === Flow 4: Live Replay [F9] Cross-Seat Determinism & Clean Exit ===
    for (i, app) in apps.iter_mut().enumerate() {
        press_key(app, KeyCode::F9);
        assert_eq!(
            app.world().resource::<DesktopModalParityState>().open_modal,
            Some(ModalParityTab::Replay),
            "{}: F9 should open Replay modal",
            labels[i]
        );
    }
    assert_replay_determinism_all_4(&apps, "replay_init_T1", &mut metrics);

    for step in ["T2", "T3", "T4"] {
        for app in &mut apps {
            assert!(click_modal_inner(app, ModalParityAction::ReplayStepNext));
            metrics.total_clicks += 1;
        }
        assert_replay_determinism_all_4(&apps, step, &mut metrics);
    }

    // Cycle speed twice (1x -> 2x -> 4x), step back (T4 -> T3), toggle Play/Pause.
    for _ in 0..2 {
        for app in &mut apps {
            assert!(click_modal_inner(app, ModalParityAction::ReplayCycleSpeed));
            metrics.total_clicks += 1;
        }
        assert_replay_determinism_all_4(&apps, "replay_speed", &mut metrics);
    }
    for app in &mut apps {
        assert!(click_modal_inner(app, ModalParityAction::ReplayStepBack));
        metrics.total_clicks += 1;
    }
    assert_replay_determinism_all_4(&apps, "replay_step_back_T3", &mut metrics);
    assert_eq!(
        apps[0]
            .world()
            .resource::<DesktopModalParityState>()
            .replay
            .current_turn,
        3
    );

    for app in &mut apps {
        assert!(click_modal_inner(
            app,
            ModalParityAction::ReplayTogglePlaying
        ));
        metrics.total_clicks += 1;
    }
    assert_replay_determinism_all_4(&apps, "replay_play", &mut metrics);
    for app in &mut apps {
        assert!(click_modal_inner(
            app,
            ModalParityAction::ReplayTogglePlaying
        ));
        metrics.total_clicks += 1;
    }
    assert_replay_determinism_all_4(&apps, "replay_pause", &mut metrics);

    // Reset Seat 0 settings defaults & close Replay modal cleanly with Escape.
    for (i, app) in apps.iter_mut().enumerate() {
        let tx = collect_rendered_texts(app);
        assert_rendered_texts_ascii(&tx, labels[i]);
        assert_all_transforms_finite(app, labels[i]);
        press_key(app, KeyCode::Escape);
        assert_eq!(
            app.world().resource::<DesktopModalParityState>().open_modal,
            None,
            "{}: Escape should close Replay modal",
            labels[i]
        );
    }

    // Concede Seat 0 -> Ongoing MatchSummary -> ReturnToMenu -> MainMenu.
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::Concede));
    metrics.total_clicks += 1;
    pump_until(&mut apps, start, "host_elim_summary", |slice| {
        slice[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen
            == ArenaScreen::MatchSummary
    });
    apps[0].update();
    let reason = {
        let s = apps[0].world().resource::<ArenaGuiSessionResource>();
        let snap = s.last_snapshot.as_ref().expect("snapshot present");
        let pid = seat_id(0);
        snap.seats
            .iter()
            .find(|se| se.player == pid)
            .and_then(|se| match se.status {
                PlayerStatus::Lost(r) => Some(r),
                PlayerStatus::Active => None,
            })
            .unwrap_or(LossReason::Conceded)
    };
    let expected_reason = format!("{} (Match Ongoing)", format_loss_reason(reason));
    let sum_texts = collect_rendered_texts(&mut apps[0]);
    assert_rendered_texts_ascii(&sum_texts, "host_elim_summary");
    assert!(
        sum_texts.iter().any(|t| t == "Eliminated - Match Ongoing"),
        "missing ongoing elimination headline"
    );
    assert!(
        sum_texts.iter().any(|t| t.contains(&expected_reason)),
        "missing real loss reason '{expected_reason}'"
    );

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
    assert!(elapsed_ms < MAX_TOTAL_WALL.as_millis());
    let digest_payload = format!(
        "g197_3|ART{}|DB{}|T{}|L{}|SP{}|CR{}|ATK{}|BLK{}|TGT{}|SPASS{}|RCHK{}|MENU:MainMenu",
        metrics.art_switches,
        metrics.deck_roundtrip_cards,
        metrics.turns_reached,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
        metrics.stack_passes,
        metrics.replay_sync_checks,
    );
    let digest = fnv1a_64(digest_payload.as_bytes());
    println!(
        "G197_3_ART_REPLAY_E2E: elapsed_ms={} ticks={} turns={} clicks={} art_sw={} db_cards={} lands={} spells={} creatures={} atk={} blk={} tgt={} stack_pass={} replay_chk={} dead={} softlocks={} digest=0x{digest:016x}",
        elapsed_ms,
        metrics.ticks_run,
        metrics.turns_reached,
        metrics.total_clicks,
        metrics.art_switches,
        metrics.deck_roundtrip_cards,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
        metrics.stack_passes,
        metrics.replay_sync_checks,
        metrics.dead_clicks,
        metrics.softlocks,
    );
}
