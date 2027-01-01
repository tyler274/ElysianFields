//! Wave G170.2: Strict GUI-only 4-agent stack response & target-mode E2E simulation.
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//!
//! Exercises multi-turn 4-player loopback TCP stack/instant-speed responses, target
//! selection, `Esc` cancel target mode, and priority handoffs strictly through
//! spawned `ArenaButtonAction` buttons and `KeyCode::Escape` using the merged
//! G167.2 `is_awaiting_primary_ack()` guard.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::transform::components::Transform;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, build_headless_arena_app,
};
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, LegalityStatus, LobbySeatStatus, PrimaryActionKind, TargetMode,
};
use ef_commander_live_session::fnv1a_64;

const MAX_TICKS: usize = 1_600;
const MAX_TOTAL_WALL: Duration = Duration::from_secs(300);
const MAX_WAIT_TICKS: usize = 1_000;

#[derive(Debug, Default)]
struct StackSimMetrics {
    ticks_run: usize,
    turns_reached: u32,
    total_clicks: usize,
    lands_played: usize,
    spells_cast: usize,
    commanders_cast: usize,
    targets_selected: usize,
    esc_cancels: usize,
    max_stack_depth: usize,
    stack_observations: usize,
    stack_priority_passes: usize,
    instant_responses: usize,
    stack_badge_seen: bool,
    target_badge_seen: bool,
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

fn step_stack_agent(
    app: &mut App,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    metrics: &mut StackSimMetrics,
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

    // 1. Target mode: cancel via Esc once to verify rollback, then select real targets.
    if target_active {
        let texts = collect_rendered_texts(app);
        assert_rendered_texts_ascii(&texts, seat_label);
        if texts
            .iter()
            .any(|t| t.contains("Target") || t.contains("Select") || t.contains("Esc"))
        {
            metrics.target_badge_seen = true;
        }

        if metrics.esc_cancels == 0 {
            press_key(app, KeyCode::Escape);
            metrics.total_clicks += 1;
            let still_targeting = matches!(
                app.world()
                    .resource::<ArenaGuiSessionResource>()
                    .gui
                    .target_mode,
                TargetMode::Selecting(_)
            );
            assert!(
                !still_targeting,
                "{seat_label}: Esc failed to cancel TargetMode"
            );
            metrics.esc_cancels += 1;
            return true;
        }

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
    let stack_non_empty = !table.stack.is_empty();

    if stack_non_empty {
        metrics.stack_observations += 1;
        metrics.max_stack_depth = metrics.max_stack_depth.max(table.stack.len());
        let texts = collect_rendered_texts(app);
        assert_rendered_texts_ascii(&texts, seat_label);
        if texts
            .iter()
            .any(|t| t.contains("Stack") || t.contains("Resolve") || t.contains("Pass"))
        {
            metrics.stack_badge_seen = true;
        }
    }

    if table.combat_mode == CombatStepMode::DeclareAttackers
        || table.combat_mode == CombatStepMode::DeclareBlockers
    {
        if !awaiting_ack {
            if click_action(app, |a| *a == ArenaButtonAction::PrimaryAction) {
                metrics.total_clicks += 1;
            } else {
                press_key(app, KeyCode::Space);
                metrics.total_clicks += 1;
            }
            return true;
        }
        return false;
    }

    if !table.local_player.turn_state.has_priority() || awaiting_ack {
        return false;
    }

    // 2. Play land first to unlock mana quickly for stack/targeted spells.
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

    // 3. Cast non-creature / instant-speed spells first to trigger targeting & stack responses!
    let mut playable: Vec<_> = table
        .local_player
        .hand
        .iter()
        .filter(|c| {
            c.legality == LegalityStatus::PlayableWithMana
                && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
        })
        .collect();
    // Prefer non-creatures (often targeted/instants) and lowest mana value.
    playable.sort_by_key(|c| (c.power.is_some(), c.mana_value, c.object_id));

    if let Some(spell) = playable.first() {
        let card_id = spell.object_id;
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
        if stack_non_empty {
            metrics.instant_responses += 1;
        }
        return true;
    }

    // 4. Cast commander when affordable and stack is empty.
    if !stack_non_empty
        && let Some(cmdr) = table.local_player.commanders.iter().find(|c| {
            c.legality == LegalityStatus::CommanderCastable
                && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
        })
    {
        let card_id = cmdr.object_id;
        attempted.insert((turn, phase_key, card_id));
        assert!(
            click_action(app, |a| *a == ArenaButtonAction::CastCommander(card_id)),
            "{seat_label}: missing CastCommander button for {card_id}"
        );
        metrics.total_clicks += 1;
        metrics.commanders_cast += 1;
        return true;
    }

    // 5. Pass priority / resolve top of stack cleanly.
    if primary_kind.is_some_and(|k| {
        matches!(
            k,
            PrimaryActionKind::PassPriority | PrimaryActionKind::ResolveStack
        )
    }) {
        if click_action(app, |a| *a == ArenaButtonAction::PrimaryAction) {
            metrics.total_clicks += 1;
        } else {
            press_key(app, KeyCode::Space);
            metrics.total_clicks += 1;
        }
        if stack_non_empty {
            metrics.stack_priority_passes += 1;
        }
        return true;
    }

    false
}

#[test]
fn four_agent_strict_gui_stack_response_and_target_mode() {
    let _suite_permit = crate::acquire_suite_permit();
    let start = Instant::now();
    let seats = [
        ("Stelle", "astral-express"),
        ("Kafka", "penacony-reverie"),
        ("Herta", "xianzhou-luofu"),
        ("Aventurine", "belobog-citadel"),
    ];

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
    pump_until(&mut apps, start, "mulligan_modal", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::MulliganModal
        })
    });
    for app in &mut apps {
        assert!(click_action(app, |a| *a == ArenaButtonAction::KeepHand));
    }
    pump_until(&mut apps, start, "live_tabletop", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        })
    });

    let mut metrics = StackSimMetrics::default();
    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 4] = Default::default();
    let mut idle_ticks = 0_usize;

    for tick in 0..MAX_TICKS {
        if start.elapsed() >= MAX_TOTAL_WALL {
            break;
        }
        metrics.ticks_run = tick + 1;

        for app in &mut apps {
            app.update();
        }
        let mut any_acted = false;
        for (i, app) in apps.iter_mut().enumerate() {
            if step_stack_agent(app, seats[i].0, &mut attempted_by_seat[i], &mut metrics) {
                any_acted = true;
                if let Some(table) = app
                    .world()
                    .resource::<ArenaGuiSessionResource>()
                    .gui
                    .table
                    .as_ref()
                {
                    metrics.turns_reached = metrics.turns_reached.max(table.turn_number);
                }
                break;
            }
            let session = app.world().resource::<ArenaGuiSessionResource>();
            if let Some(table) = session.gui.table.as_ref() {
                metrics.turns_reached = metrics.turns_reached.max(table.turn_number);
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

        if metrics.targets_selected >= 1
            && metrics.esc_cancels >= 1
            && metrics.max_stack_depth >= 1
            && metrics.stack_priority_passes >= 1
            && metrics.spells_cast >= 2
            && metrics.lands_played >= 2
        {
            break;
        }
    }

    for (i, app) in apps.iter_mut().enumerate() {
        assert_all_transforms_finite(app, seats[i].0);
        let texts = collect_rendered_texts(app);
        assert_rendered_texts_ascii(&texts, seats[i].0);
    }

    let elapsed_ms = start.elapsed().as_millis();
    let digest_payload = format!(
        "g170_2|T{}|L{}|SP{}|CMD{}|TGT{}|ESC{}|STK{}|PASS{}|INST{}",
        metrics.turns_reached,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.commanders_cast,
        metrics.targets_selected,
        metrics.esc_cancels,
        metrics.max_stack_depth,
        metrics.stack_priority_passes,
        metrics.instant_responses
    );
    let digest = fnv1a_64(digest_payload.as_bytes());
    println!(
        "G170_2_STACK_E2E: elapsed_ms={} ticks={} turns={} clicks={} lands={} spells={} cmdrs={} tgt={} esc_cancel={} max_stack={} stack_obs={} stack_passes={} instant_resp={} stack_badge={} target_badge={} dead={} softlocks={} digest=0x{digest:016x}",
        elapsed_ms,
        metrics.ticks_run,
        metrics.turns_reached,
        metrics.total_clicks,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.commanders_cast,
        metrics.targets_selected,
        metrics.esc_cancels,
        metrics.max_stack_depth,
        metrics.stack_observations,
        metrics.stack_priority_passes,
        metrics.instant_responses,
        metrics.stack_badge_seen,
        metrics.target_badge_seen,
        metrics.dead_clicks,
        metrics.softlocks
    );

    assert_eq!(metrics.softlocks, 0, "4-agent stack sim softlocked!");
    assert_eq!(metrics.dead_clicks, 0, "4-agent stack sim had dead clicks!");
    assert!(
        metrics.lands_played >= 2,
        "expected >= 2 lands played (got {})",
        metrics.lands_played
    );
    assert!(
        metrics.spells_cast >= 2,
        "expected >= 2 spells cast (got {})",
        metrics.spells_cast
    );
    assert!(
        metrics.esc_cancels >= 1,
        "expected >= 1 Esc target-mode cancel"
    );
    assert!(
        metrics.targets_selected >= 1,
        "expected >= 1 target selected via SelectTarget button"
    );
    assert!(
        metrics.max_stack_depth >= 1,
        "expected real stack entry observed (max_stack_depth >= 1)"
    );
    assert!(
        metrics.stack_priority_passes >= 1,
        "expected >= 1 stack priority handoff pass"
    );
    assert!(
        elapsed_ms < MAX_TOTAL_WALL.as_millis(),
        "elapsed {elapsed_ms}ms exceeded {MAX_TOTAL_WALL:?}"
    );
}
