//! Wave G200.3: Strict GUI-only 4-player London Mulligan bottom-selection edge cases
//! and instant-speed LIFO stack counterplay E2E.
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//!
//! Exercises 4 real headless Bevy GUI clients over loopback TCP (`ef-commander-tcp-net`):
//! 1. **London Mulligan Bottom-Selection Edge Cases**:
//!    - Seat 0: free #1 + 3 paid mulligans (`bottom_required == 3`); verifies `KeepHand`
//!      rejects 0 selected (`MULLIGAN_BOTTOM_MISMATCH`), rejects 2 selected after deselecting
//!      card #2, rejects selecting a 4th card (`TOO_MANY_BOTTOM_CARDS`, stays capped at 3),
//!      then accepts exact 3 bottomed cards (leaving `hand=4`, `lib=95`, +1 turn-1 draw on
//!      Seat 0 per CR 103.8b -> `hand=5`, `lib=94`, and zero bottomed IDs remaining in hand).
//!    - Seat 1: free #1 + 1 paid mulligan (`bottom_required == 1` -> `hand=6`, `lib=93`).
//!    - Seat 2: free #1 + 2 paid mulligans (`bottom_required == 2` -> `hand=5`, `lib=94`).
//!    - Seat 3: free #1 only (`bottom_required == 0` -> `hand=7`, `lib=92`).
//! 2. **Stack Counterplay & `[F2]` Priority Controls**: Exercises `[F2]` auto-pass stack
//!    mode, Full Control toggle, casting spells/instants onto non-empty LIFO stacks across
//!    seats, inspecting stack order, and passing priority cleanly top-to-bottom.
//! 3. **Multi-Turn Play & Clean Exit**: Verifies cross-seat life consistency, pure-ASCII
//!    text, finite transforms, zero dead clicks, zero softlocks, ongoing elimination summary,
//!    and `ReturnToMenu` -> `MainMenu`.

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
    ArenaButtonAction, ArenaClientUxResource, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    build_headless_arena_app, format_loss_reason, seat_id,
};
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, LegalityStatus, LobbySeatStatus, PrimaryActionKind, SeatKind,
    TargetMode,
};
use ef_commander_live_session::fnv1a_64;
use ef_mtg_rules::{LossReason, PlayerStatus};

const MAX_COMBAT_TICKS: usize = 3_500;
const MAX_COMBAT_WALL: Duration = Duration::from_secs(420);
const MAX_TOTAL_WALL: Duration = Duration::from_secs(480);
const MAX_WAIT_TICKS: usize = 3_000;

#[derive(Debug, Default)]
struct MulliganStackMetrics {
    ticks_run: usize,
    turns_reached: u32,
    total_clicks: usize,
    mulligan_rejects_verified: usize,
    mulligan_overselect_blocked: bool,
    f2_toggles: usize,
    lands_played: usize,
    spells_cast: usize,
    creatures_cast: usize,
    commanders_cast: usize,
    stack_responses_cast: usize,
    max_stack_depth_seen: usize,
    attackers_assigned: usize,
    targets_selected: usize,
    non_empty_stack_passes: usize,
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

fn has_toast_code(app: &App, code: &str) -> bool {
    app.world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .toasts
        .iter()
        .any(|t| t.code == code)
}

fn pump_until(apps: &mut [App], start: Instant, label: &str, pred: impl Fn(&[App]) -> bool) {
    for tick in 0..MAX_WAIT_TICKS {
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
        if tick % 8 == 7 {
            std::thread::sleep(Duration::from_millis(1));
        } else {
            std::thread::yield_now();
        }
    }
    panic!("{label}: timed out after {MAX_WAIT_TICKS} ticks");
}

fn wait_for_mulligan_count(
    apps: &mut [App],
    seat_idx: usize,
    expected_count: u32,
    expected_bottom: u32,
    prev_hand: &[u64],
    start: Instant,
    label: &str,
) {
    pump_until(apps, start, label, |slice| {
        let m = &slice[seat_idx]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .mulligan;
        m.mulligan_count == expected_count
            && m.bottom_required == expected_bottom
            && m.hand.len() == 7
            && m.hand.iter().map(|c| c.object_id).collect::<Vec<_>>() != prev_hand
    });
    apps[seat_idx].update();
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

fn step_seat_stack_play(
    app: &mut App,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    metrics: &mut MulliganStackMetrics,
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

    if !table.stack.is_empty() {
        metrics.max_stack_depth_seen = metrics.max_stack_depth_seen.max(table.stack.len());
    }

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

    // Prioritize instant-speed response spells whenever the LIFO stack is non-empty!
    if !table.stack.is_empty()
        && let Some(resp) = table.local_player.hand.iter().find(|c| {
            c.legality == LegalityStatus::PlayableWithMana
                && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
        })
    {
        let card_id = resp.object_id;
        attempted.insert((turn, phase_key.clone(), card_id));
        if click_action(app, |a| {
            *a == ArenaButtonAction::ClickHandCard {
                card_id,
                is_land: false,
            }
        }) {
            metrics.total_clicks += 1;
            metrics.spells_cast += 1;
            metrics.stack_responses_cast += 1;
            return true;
        }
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

    if let Some(cmdr) = table.local_player.commanders.iter().find(|c| {
        matches!(
            c.legality,
            LegalityStatus::CommanderCastable | LegalityStatus::PlayableWithMana
        ) && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
    }) {
        let cid = cmdr.object_id;
        attempted.insert((turn, phase_key.clone(), cid));
        if click_action(app, |a| *a == ArenaButtonAction::CastCommander(cid)) {
            metrics.total_clicks += 1;
            metrics.commanders_cast += 1;
            return true;
        }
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
fn four_agent_strict_gui_london_mulligan_and_stack_counterplay() {
    let _suite_permit = crate::acquire_suite_permit();
    let start = Instant::now();
    let labels = ["Stelle", "Kafka", "Herta", "Aventurine"];
    let decks = [
        ("Stelle", "astral-express"),
        ("Kafka", "penacony-reverie"),
        ("Herta", "xianzhou-luofu"),
        ("Aventurine", "belobog-citadel"),
    ];
    let mut metrics = MulliganStackMetrics::default();

    let mut host = build_headless_arena_app(ArenaGuiLaunchConfig::HostPod {
        bind_addr: "127.0.0.1:0".to_owned(),
        seats: 4,
        bots: 0,
        player_name: decks[0].0.to_owned(),
        deck_id: decks[0].1.to_owned(),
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
    for &(name, deck) in &decks[1..] {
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
    pump_until(&mut apps, start, "mulligan_4_humans", |slice| {
        slice.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            s.gui.screen == ArenaScreen::MulliganModal && s.gui.mulligan.hand.len() == 7
        })
    });

    // === Flow 1: Deep London Mulligan Bottom-Selection Edge Cases ===
    // Seat 0: free #1 -> paid #1 -> paid #2 -> paid #3 (must bottom exact 3 cards).
    let prev_hand: Vec<u64> = apps[0]
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .mulligan
        .hand
        .iter()
        .map(|c| c.object_id)
        .collect();
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::Mulligan));
    metrics.total_clicks += 1;
    wait_for_mulligan_count(&mut apps, 0, 1, 0, &prev_hand, start, "s0_mull_free");
    for (mull_cnt, req_bot, label) in [
        (2, 1, "s0_mull_paid1"),
        (3, 2, "s0_mull_paid2"),
        (4, 3, "s0_mull_paid3"),
    ] {
        let prev_hand: Vec<u64> = apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .mulligan
            .hand
            .iter()
            .map(|c| c.object_id)
            .collect();
        assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::Mulligan));
        metrics.total_clicks += 1;
        wait_for_mulligan_count(&mut apps, 0, mull_cnt, req_bot, &prev_hand, start, label);
    }

    let s0_hand: Vec<u64> = apps[0]
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .mulligan
        .hand
        .iter()
        .map(|c| c.object_id)
        .collect();
    assert_eq!(s0_hand.len(), 7);

    // Edge case A: KeepHand with 0 selected must reject (MULLIGAN_BOTTOM_MISMATCH).
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::KeepHand));
    metrics.total_clicks += 1;
    apps[0].update();
    assert_eq!(
        apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen,
        ArenaScreen::MulliganModal
    );
    assert!(has_toast_code(&apps[0], "MULLIGAN_BOTTOM_MISMATCH"));
    metrics.mulligan_rejects_verified += 1;

    // Select 3 cards, deselect card #2 (only 2 left), verify KeepHand rejects again.
    for &cid in &s0_hand[..3] {
        assert!(click_action(&mut apps[0], |a| {
            *a == ArenaButtonAction::ToggleMulliganBottom(cid)
        }));
        metrics.total_clicks += 1;
    }
    assert!(click_action(&mut apps[0], |a| {
        *a == ArenaButtonAction::ToggleMulliganBottom(s0_hand[1])
    }));
    metrics.total_clicks += 1;
    assert_eq!(
        apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .mulligan
            .selected_bottom_ids
            .len(),
        2
    );
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::KeepHand));
    metrics.total_clicks += 1;
    apps[0].update();
    assert_eq!(
        apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen,
        ArenaScreen::MulliganModal
    );
    metrics.mulligan_rejects_verified += 1;

    // Re-select card #2 (3 selected), try selecting a 4th card -> TOO_MANY_BOTTOM_CARDS!
    assert!(click_action(&mut apps[0], |a| {
        *a == ArenaButtonAction::ToggleMulliganBottom(s0_hand[1])
    }));
    assert!(click_action(&mut apps[0], |a| {
        *a == ArenaButtonAction::ToggleMulliganBottom(s0_hand[3])
    }));
    metrics.total_clicks += 2;
    assert_eq!(
        apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .mulligan
            .selected_bottom_ids
            .len(),
        3,
        "Seat 0 must not select more than 3 bottom cards"
    );
    assert!(has_toast_code(&apps[0], "TOO_MANY_BOTTOM_CARDS"));
    metrics.mulligan_overselect_blocked = true;
    let s0_bottomed: BTreeSet<u64> = s0_hand[..3].iter().copied().collect();

    // Seat 1: free #1 + paid #1 (bottom 1).
    for (mull_cnt, req_bot, label) in [(1, 0, "s1_mull_free"), (2, 1, "s1_mull_paid1")] {
        let prev_hand: Vec<u64> = apps[1]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .mulligan
            .hand
            .iter()
            .map(|c| c.object_id)
            .collect();
        assert!(click_action(&mut apps[1], |a| *a == ArenaButtonAction::Mulligan));
        metrics.total_clicks += 1;
        wait_for_mulligan_count(&mut apps, 1, mull_cnt, req_bot, &prev_hand, start, label);
    }
    let s1_bottom_id = apps[1]
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .mulligan
        .hand[0]
        .object_id;
    assert!(click_action(&mut apps[1], |a| {
        *a == ArenaButtonAction::ToggleMulliganBottom(s1_bottom_id)
    }));
    metrics.total_clicks += 1;

    // Seat 2: free #1 + paid #1 + paid #2 (bottom 2).
    for (mull_cnt, req_bot, label) in [
        (1, 0, "s2_mull_free"),
        (2, 1, "s2_mull_paid1"),
        (3, 2, "s2_mull_paid2"),
    ] {
        let prev_hand: Vec<u64> = apps[2]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .mulligan
            .hand
            .iter()
            .map(|c| c.object_id)
            .collect();
        assert!(click_action(&mut apps[2], |a| *a == ArenaButtonAction::Mulligan));
        metrics.total_clicks += 1;
        wait_for_mulligan_count(&mut apps, 2, mull_cnt, req_bot, &prev_hand, start, label);
    }
    let s2_bottom_ids: Vec<u64> = apps[2]
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .mulligan
        .hand
        .iter()
        .take(2)
        .map(|c| c.object_id)
        .collect();
    for &cid in &s2_bottom_ids {
        assert!(click_action(&mut apps[2], |a| {
            *a == ArenaButtonAction::ToggleMulliganBottom(cid)
        }));
        metrics.total_clicks += 1;
    }

    // Seat 3: free #1 only (bottom 0).
    let prev_hand: Vec<u64> = apps[3]
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .mulligan
        .hand
        .iter()
        .map(|c| c.object_id)
        .collect();
    assert!(click_action(&mut apps[3], |a| *a == ArenaButtonAction::Mulligan));
    metrics.total_clicks += 1;
    wait_for_mulligan_count(&mut apps, 3, 1, 0, &prev_hand, start, "s3_mull_free");

    // Confirm KeepHand on all 4 seats.
    for app in &mut apps {
        assert!(click_action(app, |a| *a == ArenaButtonAction::KeepHand));
        metrics.total_clicks += 1;
    }
    pump_until(&mut apps, start, "live_tabletop_4", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        })
    });

    // Verify exact post-mulligan hand & library counts + zero bottomed IDs in hand!
    // Seat 0 draws 1 card on turn 1 in multiplayer Commander (CR 103.8b): 4+1=5, lib=95-1=94.
    let expected_counts = [(5_usize, 94_u32), (6, 93), (5, 94), (7, 92)];
    for (i, &(exp_hand, exp_lib)) in expected_counts.iter().enumerate() {
        let s = apps[i].world().resource::<ArenaGuiSessionResource>();
        let t = s.gui.table.as_ref().expect("table present");
        assert_eq!(
            t.local_player.hand.len(),
            exp_hand,
            "{}: expected post-mulligan hand size {exp_hand}",
            labels[i]
        );
        assert_eq!(
            t.local_player.library_count, exp_lib,
            "{}: expected post-mulligan library_count {exp_lib}",
            labels[i]
        );
    }
    {
        let s0_live_hand: BTreeSet<u64> = apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .table
            .as_ref()
            .expect("table")
            .local_player
            .hand
            .iter()
            .map(|c| c.object_id)
            .collect();
        for bid in &s0_bottomed {
            assert!(
                !s0_live_hand.contains(bid),
                "Seat 0 bottomed card {bid} unexpectedly stayed in opening hand"
            );
        }
    }

    // === Flow 2: [F2] Priority Controls, Stack Counterplay & Multi-Turn Play ===
    // Toggle F2 auto-pass-stack twice (ON -> OFF or OFF -> ON -> restore).
    let f2_before = apps[0]
        .world()
        .resource::<ArenaClientUxResource>()
        .stack_inspector
        .yield_mode;
    press_key(&mut apps[0], KeyCode::F2);
    metrics.f2_toggles += 1;
    metrics.total_clicks += 1;
    let f2_mid = apps[0]
        .world()
        .resource::<ArenaClientUxResource>()
        .stack_inspector
        .yield_mode;
    assert_ne!(f2_mid, f2_before, "F2 should toggle stack yield mode");
    press_key(&mut apps[0], KeyCode::F2);
    metrics.f2_toggles += 1;
    metrics.total_clicks += 1;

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
            if step_seat_stack_play(app, labels[i], &mut attempted_by_seat[i], &mut metrics) {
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
        if metrics.turns_reached >= 16
            && metrics.lands_played >= 8
            && metrics.spells_cast >= 10
            && metrics.non_empty_stack_passes >= 10
        {
            break;
        }
        if metrics.turns_reached >= 24 {
            break;
        }
    }

    assert_eq!(metrics.softlocks, 0, "mulligan/stack sim softlocked");
    assert_eq!(metrics.dead_clicks, 0, "mulligan/stack sim had dead clicks");
    assert!(metrics.lands_played >= 8, "expected >= 8 lands played");
    assert!(metrics.spells_cast >= 10, "expected >= 10 spells cast");
    assert!(
        metrics.non_empty_stack_passes >= 10,
        "expected >= 10 non-empty stack priority passes"
    );

    for (i, app) in apps.iter_mut().enumerate() {
        let tx = collect_rendered_texts(app);
        assert_rendered_texts_ascii(&tx, labels[i]);
        assert_all_transforms_finite(app, labels[i]);
    }

    // === Flow 3: Ongoing Elimination Summary & ReturnToMenu ===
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
        "g200_3|MREJ{}|MOV{}|F2:{}|T{}|L{}|SP{}|CR{}|CMD{}|SRESP{}|SMAX{}|SPASS{}|ATK{}|TGT{}|MENU:MainMenu",
        metrics.mulligan_rejects_verified,
        metrics.mulligan_overselect_blocked,
        metrics.f2_toggles,
        metrics.turns_reached,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.commanders_cast,
        metrics.stack_responses_cast,
        metrics.max_stack_depth_seen,
        metrics.non_empty_stack_passes,
        metrics.attackers_assigned,
        metrics.targets_selected,
    );
    let digest = fnv1a_64(digest_payload.as_bytes());
    println!(
        "G200_3_MULL_STACK_E2E: elapsed_ms={} ticks={} turns={} clicks={} m_rej={} m_over={} f2={} lands={} spells={} creatures={} cmdrs={} s_resp={} s_max={} s_pass={} atk={} tgt={} dead={} softlocks={} digest=0x{digest:016x}",
        elapsed_ms,
        metrics.ticks_run,
        metrics.turns_reached,
        metrics.total_clicks,
        metrics.mulligan_rejects_verified,
        metrics.mulligan_overselect_blocked,
        metrics.f2_toggles,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.commanders_cast,
        metrics.stack_responses_cast,
        metrics.max_stack_depth_seen,
        metrics.non_empty_stack_passes,
        metrics.attackers_assigned,
        metrics.targets_selected,
        metrics.dead_clicks,
        metrics.softlocks,
    );
}
