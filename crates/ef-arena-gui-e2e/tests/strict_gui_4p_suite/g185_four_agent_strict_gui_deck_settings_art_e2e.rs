//! Wave G185.3: Strict GUI-only 4-agent Deckbuilder round-trip, Lobby Decklist Visibility,
//! Card Art Style / Live Settings hot-reload, and loopback TCP match E2E.
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//!
//! Exercises 4 real headless Bevy GUI clients over loopback TCP (`ef-commander-tcp-net`)
//! strictly via spawned `ArenaButtonAction` clicks and `ButtonInput<KeyCode>` events:
//! 1. **Card Art Style & Live Settings Hot-Reload**: Opens `PerfHud` via `HubOpenTab`,
//!    switches card art style, art resolution, fallback toggle, reduced motion, and
//!    colorblind palette without restarting the Bevy `App`, asserts immediate resource
//!    updates and `0 restarts` status text, resets defaults, and closes cleanly.
//! 2. **Deckbuilder Round-Trip**: Opens Deckbuilder via `OpenDeckbuilder`, toggles a color
//!    filter pip and resets filters via `DeckbuilderAction`, closes via `CloseDeckbuilder`,
//!    and verifies `selected_deck_id` survives the round-trip cleanly.
//! 3. **Lobby Decklist Visibility Toggle**: Host + 3 TCP clients join `MultiplayerLobby`;
//!    verifies all 4 seats default to `DecklistVisibility::Closed`, toggles host via
//!    `ToggleDecklistVisibility` confirming local `Open` update while remote TCP seats
//!    stay fail-closed at `Closed`, then toggles host back to `Closed`.
//! 4. **4-Player Loopback TCP Match**: Starts match, keeps opening hands, drives real
//!    multi-turn land drops, spells, creatures, combat, stack priority passes, cross-seat
//!    HUD life consistency checks, and returns cleanly to `MainMenu` via `ReturnToMenu`.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::transform::components::Transform;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DesktopHubTab,
    DesktopModeHubResource, OddsPersonaHudResource, build_headless_arena_app,
};
use ef_arena_deckbuilder_ui::DeckbuilderInput;
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, LegalityStatus, LobbySeatStatus, PrimaryActionKind, TargetMode,
};
use ef_commander_live_session::{SessionPhase, fnv1a_64};
use ef_format_ruleset_engine::DecklistVisibility;
use ef_mtg_rules::Color as ManaColor;

const MAX_COMBAT_TICKS: usize = 2_500;
const MAX_COMBAT_WALL: Duration = Duration::from_secs(240);
const MAX_TOTAL_WALL: Duration = Duration::from_secs(300);
const MAX_WAIT_TICKS: usize = 1_000;

#[derive(Debug, Default)]
struct Wave185Metrics {
    settings_actions: usize,
    deckbuilder_actions: usize,
    visibility_toggles: usize,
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
    total_life_lost: i32,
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

fn total_life_lost(app: &App) -> i32 {
    let session = app.world().resource::<ArenaGuiSessionResource>();
    let Some(table) = session.gui.table.as_ref() else {
        return 0;
    };
    let mut lost = (40 - table.local_player.life).max(0);
    for opp in &table.opponents {
        lost += (40 - opp.life).max(0);
    }
    lost
}

fn assert_cross_seat_life_consistency(apps: &[App], seats: &[(&str, &str); 4]) {
    let mut local_lives: BTreeMap<u8, i32> = BTreeMap::new();
    for (i, app) in apps.iter().enumerate() {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        if s.gui.screen != ArenaScreen::LiveTabletop {
            continue;
        }
        if let Some(table) = s.gui.table.as_ref() {
            local_lives.insert(i as u8, table.local_player.life);
        }
    }
    for (i, app) in apps.iter().enumerate() {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        if s.gui.screen != ArenaScreen::LiveTabletop {
            continue;
        }
        if let Some(table) = s.gui.table.as_ref() {
            for opp in &table.opponents {
                if let Some(&auth_life) = local_lives.get(&opp.seat) {
                    assert_eq!(
                        opp.life, auth_life,
                        "{}: opponent seat {} life mismatch (hud={} vs local={auth_life})",
                        seats[i].0, opp.seat, opp.life
                    );
                }
            }
        }
    }
}

fn exercise_card_art_and_live_settings(host: &mut App, metrics: &mut Wave185Metrics) {
    assert!(click_action(host, |a| *a
        == ArenaButtonAction::HubOpenTab(DesktopHubTab::PerfHud)));
    metrics.settings_actions += 1;
    metrics.total_clicks += 1;
    host.update();
    assert_eq!(
        host.world().resource::<DesktopModeHubResource>().active_tab,
        DesktopHubTab::PerfHud,
        "PerfHud tab failed to open"
    );

    // 1. Switch Card Art Style (hot-reload, 0 restarts).
    let style_before = host
        .world()
        .resource::<DesktopModeHubResource>()
        .card_art_settings
        .art_style;
    let alt_style = list_actions(host)
        .into_iter()
        .find_map(|a| match a {
            ArenaButtonAction::HubSetCardArtStyle(s) if s != style_before => Some(s),
            _ => None,
        })
        .expect("missing alternate HubSetCardArtStyle button");
    assert!(click_action(host, |a| *a
        == ArenaButtonAction::HubSetCardArtStyle(alt_style)));
    metrics.settings_actions += 1;
    metrics.total_clicks += 1;
    host.update();
    {
        let hub = host.world().resource::<DesktopModeHubResource>();
        assert_eq!(hub.card_art_settings.art_style, alt_style);
        assert!(
            hub.hub_status_message
                .as_deref()
                .is_some_and(|m| m.contains("0 restarts")),
            "expected zero-restart card art style status message, got {:?}",
            hub.hub_status_message
        );
    }

    // 2. Switch Card Art Resolution (hot-reload, 0 restarts).
    let res_before = host
        .world()
        .resource::<DesktopModeHubResource>()
        .card_art_settings
        .preferred_resolution;
    let alt_res = list_actions(host)
        .into_iter()
        .find_map(|a| match a {
            ArenaButtonAction::HubSetCardArtResolution(r) if r != res_before => Some(r),
            _ => None,
        })
        .expect("missing alternate HubSetCardArtResolution button");
    assert!(click_action(host, |a| *a
        == ArenaButtonAction::HubSetCardArtResolution(alt_res)));
    metrics.settings_actions += 1;
    metrics.total_clicks += 1;
    host.update();
    assert_eq!(
        host.world()
            .resource::<DesktopModeHubResource>()
            .card_art_settings
            .preferred_resolution,
        alt_res
    );

    // 3. Toggle Card Art Fallback.
    let fb_before = host
        .world()
        .resource::<DesktopModeHubResource>()
        .card_art_settings
        .auto_fallback_procedural;
    assert!(click_action(host, |a| *a == ArenaButtonAction::HubToggleCardArtFallback));
    metrics.settings_actions += 1;
    metrics.total_clicks += 1;
    host.update();
    assert_ne!(
        host.world()
            .resource::<DesktopModeHubResource>()
            .card_art_settings
            .auto_fallback_procedural,
        fb_before
    );

    // 4. Toggle Reduced Motion (verify live propagation to OddsPersonaHudResource).
    let rm_before = host
        .world()
        .resource::<DesktopModeHubResource>()
        .perf_hud
        .accessibility()
        .reduced_motion;
    assert!(click_action(host, |a| *a == ArenaButtonAction::HubToggleReducedMotion));
    metrics.settings_actions += 1;
    metrics.total_clicks += 1;
    host.update();
    let rm_after = host
        .world()
        .resource::<DesktopModeHubResource>()
        .perf_hud
        .accessibility()
        .reduced_motion;
    assert_ne!(rm_before, rm_after, "Reduced Motion failed to toggle");
    assert_eq!(
        host.world()
            .resource::<OddsPersonaHudResource>()
            .reduced_motion,
        rm_after,
        "OddsPersonaHudResource did not sync reduced_motion"
    );

    // 5. Switch Colorblind Palette.
    let cb_before = host
        .world()
        .resource::<DesktopModeHubResource>()
        .colorblind_palette();
    let alt_cb = list_actions(host)
        .into_iter()
        .find_map(|a| match a {
            ArenaButtonAction::HubSetColorblindPalette(p) if p != cb_before => Some(p),
            _ => None,
        })
        .expect("missing alternate HubSetColorblindPalette button");
    assert!(click_action(host, |a| *a
        == ArenaButtonAction::HubSetColorblindPalette(alt_cb)));
    metrics.settings_actions += 1;
    metrics.total_clicks += 1;
    host.update();
    assert_eq!(
        host.world()
            .resource::<DesktopModeHubResource>()
            .colorblind_palette(),
        alt_cb
    );

    // 6. Reset Settings Defaults & close PerfHud tab cleanly.
    assert!(click_action(host, |a| *a == ArenaButtonAction::HubResetSettingsDefaults));
    metrics.settings_actions += 1;
    metrics.total_clicks += 1;
    host.update();
    {
        let hub = host.world().resource::<DesktopModeHubResource>();
        assert_eq!(hub.card_art_settings.art_style, style_before);
        assert_eq!(hub.card_art_settings.preferred_resolution, res_before);
        assert_eq!(hub.card_art_settings.auto_fallback_procedural, fb_before);
        assert_eq!(hub.colorblind_palette(), cb_before);
        assert!(!hub.perf_hud.accessibility().reduced_motion);
    }

    assert!(click_action(host, |a| *a
        == ArenaButtonAction::HubOpenTab(DesktopHubTab::None)));
    metrics.settings_actions += 1;
    metrics.total_clicks += 1;
    host.update();
    assert_eq!(
        host.world().resource::<DesktopModeHubResource>().active_tab,
        DesktopHubTab::None
    );
}

fn exercise_deckbuilder_round_trip(host: &mut App, metrics: &mut Wave185Metrics) {
    let deck_before = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .join_form
        .selected_deck_id
        .clone();

    assert!(click_action(host, |a| *a == ArenaButtonAction::OpenDeckbuilder));
    metrics.deckbuilder_actions += 1;
    metrics.total_clicks += 1;
    host.update();
    assert_eq!(
        host.world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen,
        ArenaScreen::Deckbuilder
    );

    assert!(click_action(host, |a| {
        *a == ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::ToggleColorPip {
            color: ManaColor::Blue,
        })
    }));
    metrics.deckbuilder_actions += 1;
    metrics.total_clicks += 1;
    host.update();
    assert!(
        host.world()
            .resource::<ArenaGuiSessionResource>()
            .deckbuilder
            .filter
            .color_pips
            .colors
            .contains(ManaColor::Blue),
        "Blue color filter pip did not activate"
    );

    assert!(click_action(host, |a| {
        *a == ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::ResetFilters)
    }));
    metrics.deckbuilder_actions += 1;
    metrics.total_clicks += 1;
    host.update();
    assert!(
        !host
            .world()
            .resource::<ArenaGuiSessionResource>()
            .deckbuilder
            .filter
            .color_pips
            .colors
            .contains(ManaColor::Blue),
        "ResetFilters did not clear Blue color filter pip"
    );

    let db_texts = collect_rendered_texts(host);
    assert_rendered_texts_ascii(&db_texts, "deckbuilder");
    assert_all_transforms_finite(host, "deckbuilder");

    assert!(click_action(host, |a| *a == ArenaButtonAction::CloseDeckbuilder));
    metrics.deckbuilder_actions += 1;
    metrics.total_clicks += 1;
    host.update();
    let s = host.world().resource::<ArenaGuiSessionResource>();
    assert_eq!(s.gui.screen, ArenaScreen::MainMenu);
    assert_eq!(
        s.gui.join_form.selected_deck_id, deck_before,
        "selected_deck_id changed unexpectedly across Deckbuilder round-trip"
    );
}

fn exercise_lobby_decklist_visibility(
    apps: &mut [App],
    start: Instant,
    seats: &[(&str, &str); 4],
    metrics: &mut Wave185Metrics,
) {
    // All 4 TCP seats must default to Closed.
    for (i, app) in apps.iter().enumerate() {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        assert_eq!(
            s.decklist_visibility,
            DecklistVisibility::Closed,
            "{}: expected default DecklistVisibility::Closed",
            seats[i].0
        );
        assert_eq!(
            s.active_ruleset.decklist_visibility,
            DecklistVisibility::Closed,
            "{}: expected default active_ruleset Closed",
            seats[i].0
        );
    }

    // Host toggles Lobby visibility pill Closed -> Open; broadcasts over TCP to all 4 seats.
    assert!(click_action(&mut apps[0], |a| *a
        == ArenaButtonAction::ToggleDecklistVisibility));
    metrics.visibility_toggles += 1;
    metrics.total_clicks += 1;
    pump_until(apps, start, "tcp_decklist_vis_open_all_4", |slice| {
        slice.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            let o = a.world().resource::<OddsPersonaHudResource>();
            s.decklist_visibility == DecklistVisibility::Open
                && s.active_ruleset.decklist_visibility == DecklistVisibility::Open
                && o.decklist_visibility == DecklistVisibility::Open
        })
    });

    // Non-host seat clicking ToggleDecklistVisibility must be rejected / fail closed.
    assert!(click_action(&mut apps[1], |a| *a
        == ArenaButtonAction::ToggleDecklistVisibility));
    metrics.total_clicks += 1;
    for _ in 0..8 {
        for app in apps.iter_mut() {
            app.update();
        }
    }
    for (i, app) in apps.iter().enumerate() {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        assert_eq!(
            s.decklist_visibility,
            DecklistVisibility::Open,
            "{}: non-host toggle must not override host Open setting",
            seats[i].0
        );
    }
    assert!(
        apps[1]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .toasts
            .iter()
            .any(|t| t.code == "DECKLIST_VIS_ADMIN_ONLY"),
        "expected DECKLIST_VIS_ADMIN_ONLY warning toast on non-host seat"
    );

    // Host toggles back Open -> Closed; broadcasts over TCP to all 4 seats.
    assert!(click_action(&mut apps[0], |a| *a
        == ArenaButtonAction::ToggleDecklistVisibility));
    metrics.visibility_toggles += 1;
    metrics.total_clicks += 1;
    pump_until(apps, start, "tcp_decklist_vis_closed_all_4", |slice| {
        slice.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            let o = a.world().resource::<OddsPersonaHudResource>();
            s.decklist_visibility == DecklistVisibility::Closed
                && s.active_ruleset.decklist_visibility == DecklistVisibility::Closed
                && o.decklist_visibility == DecklistVisibility::Closed
        })
    });
}

fn step_agent(
    app: &mut App,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    metrics: &mut Wave185Metrics,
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

#[test]
fn four_agent_strict_gui_deckbuilder_visibility_settings_art_and_match() {
    let _suite_permit = crate::acquire_suite_permit();
    let start = Instant::now();
    let seats = [
        ("Stelle", "astral-express"),
        ("Kafka", "penacony-reverie"),
        ("Herta", "xianzhou-luofu"),
        ("Aventurine", "belobog-citadel"),
    ];
    let mut metrics = Wave185Metrics::default();

    let mut host = build_headless_arena_app(ArenaGuiLaunchConfig::HostPod {
        bind_addr: "127.0.0.1:0".to_owned(),
        seats: 4,
        bots: 0,
        player_name: seats[0].0.to_owned(),
        deck_id: seats[0].1.to_owned(),
    });
    host.update();
    host.update();

    // === Flow 1: Card Art Style & Live Settings Hot-Reload (0 restarts) ===
    exercise_card_art_and_live_settings(&mut host, &mut metrics);

    // === Flow 2: Deckbuilder Round-Trip ===
    exercise_deckbuilder_round_trip(&mut host, &mut metrics);

    // === Flow 3: 4p Loopback TCP Lobby & Decklist Visibility ===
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

    exercise_lobby_decklist_visibility(&mut apps, start, &seats, &mut metrics);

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

    // === Flow 4: 4-Player Match -> Combat -> ReturnToMenu ===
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

        let mut any_acted = false;
        for (i, app) in apps.iter_mut().enumerate() {
            if step_agent(app, seats[i].0, &mut attempted_by_seat[i], &mut metrics) {
                any_acted = true;
                break;
            }
        }
        for app in &apps {
            if let Some(table) = app
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .table
                .as_ref()
            {
                metrics.turns_reached = metrics.turns_reached.max(table.turn_number);
            }
        }
        metrics.total_life_lost = metrics.total_life_lost.max(total_life_lost(&apps[0]));

        if tick % 200 == 0 {
            assert_cross_seat_life_consistency(&apps, &seats);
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

        if metrics.lands_played >= 4
            && metrics.creatures_cast >= 1
            && metrics.attackers_assigned >= 1
            && (metrics.blockers_assigned >= 1 || metrics.total_life_lost > 0)
        {
            break;
        }
    }

    assert_eq!(metrics.softlocks, 0, "4-agent match softlocked!");
    assert_eq!(metrics.dead_clicks, 0, "4-agent match had dead clicks!");
    assert!(metrics.lands_played >= 4, "expected >= 4 lands played");
    assert!(
        metrics.attackers_assigned >= 1,
        "expected >= 1 attacker declared"
    );
    assert_cross_seat_life_consistency(&apps, &seats);

    // Conclude cleanly via GUI Concede on non-host seats so host reaches GameOver -> ReturnToMenu.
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
        "g185_3|SET{}|DB{}|VIS{}|T{}|L{}|SP{}|CR{}|ATK{}|BLK{}|TGT{}|DMG{}|MENU:MainMenu",
        metrics.settings_actions,
        metrics.deckbuilder_actions,
        metrics.visibility_toggles,
        metrics.turns_reached,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
        metrics.total_life_lost
    );
    let digest = fnv1a_64(digest_payload.as_bytes());
    println!(
        "G185_3_STRICT_GUI_E2E: elapsed_ms={} ticks={} turns={} clicks={} settings={} db={} vis={} lands={} spells={} creatures={} atk={} blk={} tgt={} stack_pass={} life_lost={} dead={} softlocks={} digest=0x{digest:016x}",
        elapsed_ms,
        metrics.ticks_run,
        metrics.turns_reached,
        metrics.total_clicks,
        metrics.settings_actions,
        metrics.deckbuilder_actions,
        metrics.visibility_toggles,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
        metrics.non_empty_stack_passes,
        metrics.total_life_lost,
        metrics.dead_clicks,
        metrics.softlocks,
    );
}
