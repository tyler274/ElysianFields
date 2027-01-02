//! Wave G202.3: Strict GUI-only 4-player multi-attacker/blocker combat trade,
//! graveyard increment, life loss, and clean exit E2E.
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//!
//! Exercises 4 real headless Bevy GUI clients over loopback TCP (`ef-commander-tcp-net`):
//! 1. **Board Development**: All 4 human TCP seats play lands and prioritize casting
//!    commanders and creatures to build multi-creature battlefields.
//! 2. **Multi-Attacker Declaration & Blocking Trade**:
//!    - Declares multi-attacker combat (`max_atk_single >= 2`, `atk >= 2`) via
//!      `AttackAllTarget` / `AssignAttacker`, preferring defenders with creatures so
//!      genuine blocking trades occur (`blk >= 1`).
//!    - Assigns blockers via `AssignBlocker`, verifying creature deaths increment
//!      graveyard counts (`gy_delta >= 1`) alongside combat damage (`life_lost > 0`).
//! 3. **Parity & Clean Exit**: Asserts cross-seat HUD life consistency, pure-ASCII
//!    text, finite transforms, zero dead clicks, zero softlocks, ongoing elimination
//!    summary, and `ReturnToMenu` -> `MainMenu`.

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
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, build_headless_arena_app,
    format_loss_reason, seat_id,
};
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, LegalityStatus, LobbySeatStatus, PrimaryActionKind, SeatKind,
    TargetMode,
};
use ef_commander_live_session::fnv1a_64;
use ef_mtg_rules::{LossReason, PlayerStatus};

const MAX_COMBAT_TICKS: usize = 5_000;
const MAX_COMBAT_WALL: Duration = Duration::from_secs(420);
const MAX_TOTAL_WALL: Duration = Duration::from_secs(480);
const MAX_WAIT_TICKS: usize = 3_000;

#[derive(Debug, Default)]
struct CombatTradeMetrics {
    ticks_run: usize,
    turns_reached: u32,
    total_clicks: usize,
    lands_played: usize,
    spells_cast: usize,
    creatures_cast: usize,
    commanders_cast: usize,
    attackers_assigned: usize,
    max_atk_single: usize,
    blockers_assigned: usize,
    targets_selected: usize,
    stack_passes: usize,
    gy_total_max: u32,
    combat_gy_delta: u32,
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

fn total_life_lost(app: &App) -> i32 {
    let s = app.world().resource::<ArenaGuiSessionResource>();
    let Some(t) = s.gui.table.as_ref() else {
        return 0;
    };
    let mut lost = (40 - t.local_player.life).max(0);
    for opp in &t.opponents {
        lost += (40 - opp.life).max(0);
    }
    lost
}

fn total_graveyard_count(app: &App) -> u32 {
    let s = app.world().resource::<ArenaGuiSessionResource>();
    let Some(t) = s.gui.table.as_ref() else {
        return 0;
    };
    let mut sum = t.local_player.graveyard_count;
    for opp in &t.opponents {
        sum = sum.saturating_add(opp.graveyard_count);
    }
    sum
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

fn step_seat_combat_trade(
    app: &mut App,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    metrics: &mut CombatTradeMetrics,
    gy_before_combat: &mut Option<u32>,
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
            // Prefer attacking a defender that has untapped creatures so blocking trades happen.
            let defender_opt = table
                .opponents
                .iter()
                .filter(|o| o.life > 0 && !o.turn_state.is_eliminated())
                .max_by_key(|o| {
                    let untapped_creatures = o
                        .battlefield
                        .iter()
                        .filter(|c| !c.tapped && c.power.is_some())
                        .count();
                    (untapped_creatures > 0, untapped_creatures, -o.life)
                })
                .map(|o| o.seat);
            if let Some(defender_seat) = defender_opt {
                if click_action(app, |a| {
                    *a == ArenaButtonAction::AttackAllTarget(defender_seat)
                }) {
                    let count = table.legal_attacker_ids.len();
                    metrics.total_clicks += 1;
                    metrics.attackers_assigned += count;
                    metrics.max_atk_single = metrics.max_atk_single.max(count);
                    if gy_before_combat.is_none() {
                        *gy_before_combat = Some(total_graveyard_count(app));
                    }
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
                        metrics.max_atk_single = metrics.max_atk_single.max(1);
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
            let blk_actions: Vec<(u64, u64)> = list_actions(app)
                .into_iter()
                .filter_map(|a| match a {
                    ArenaButtonAction::AssignBlocker {
                        blocker_id,
                        attacker_id,
                    } => Some((blocker_id, attacker_id)),
                    _ => None,
                })
                .collect();
            if let Some(&(blocker_id, attacker_id)) = blk_actions.first()
                && click_action(app, |a| {
                    *a == ArenaButtonAction::AssignBlocker {
                        blocker_id,
                        attacker_id,
                    }
                })
            {
                metrics.total_clicks += 1;
                metrics.blockers_assigned += 1;
                if gy_before_combat.is_none() {
                    *gy_before_combat = Some(total_graveyard_count(app));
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

    if !table.local_player.turn_state.has_priority() || awaiting_ack {
        return false;
    }

    // Play a land first.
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

    // Cast affordable commander to accelerate multi-creature combat & trades.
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

    // Prioritize creatures (lowest MV first) so boards fill quickly for multi-attackers/blockers.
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
fn four_agent_strict_gui_multi_combat_trade_and_clean_exit() {
    let _suite_permit = crate::acquire_suite_permit();
    let start = Instant::now();
    let labels = ["Stelle", "Kafka", "Herta", "Aventurine"];
    let decks = [
        ("Stelle", "astral-express"),
        ("Kafka", "penacony-reverie"),
        ("Herta", "xianzhou-luofu"),
        ("Aventurine", "belobog-citadel"),
    ];
    let mut metrics = CombatTradeMetrics::default();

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
    for app in &mut apps {
        assert!(click_action(app, |a| *a == ArenaButtonAction::KeepHand));
        metrics.total_clicks += 1;
    }
    pump_until(&mut apps, start, "live_tabletop_4", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        })
    });

    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 4] = Default::default();
    let mut idle_ticks = 0_usize;
    let mut gy_before_combat: Option<u32> = None;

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
        let gy_now = total_graveyard_count(&apps[0]);
        metrics.gy_total_max = metrics.gy_total_max.max(gy_now);
        if let Some(before) = gy_before_combat
            && gy_now > before
        {
            metrics.combat_gy_delta = metrics.combat_gy_delta.max(gy_now - before);
        }
        metrics.total_life_lost = metrics.total_life_lost.max(total_life_lost(&apps[0]));

        let mut any_acted = false;
        for (i, app) in apps.iter_mut().enumerate() {
            if step_seat_combat_trade(
                app,
                labels[i],
                &mut attempted_by_seat[i],
                &mut metrics,
                &mut gy_before_combat,
            ) {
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

        if metrics.max_atk_single >= 2
            && metrics.attackers_assigned >= 2
            && metrics.blockers_assigned >= 1
            && metrics.combat_gy_delta >= 1
            && metrics.total_life_lost > 0
        {
            break;
        }
        if metrics.turns_reached >= 36 {
            break;
        }
    }

    assert_eq!(metrics.softlocks, 0, "multi-combat trade sim softlocked");
    assert_eq!(
        metrics.dead_clicks, 0,
        "multi-combat trade sim had dead clicks"
    );
    assert!(
        metrics.attackers_assigned >= 2,
        "expected >= 2 attackers declared (got {})",
        metrics.attackers_assigned
    );
    assert!(
        metrics.max_atk_single >= 2,
        "expected a multi-attacker combat with >= 2 attackers (got {})",
        metrics.max_atk_single
    );
    assert!(
        metrics.blockers_assigned >= 1,
        "expected >= 1 blocker declared (got {})",
        metrics.blockers_assigned
    );
    assert!(
        metrics.total_life_lost > 0,
        "expected positive combat damage / life loss (got {})",
        metrics.total_life_lost
    );
    assert!(
        metrics.combat_gy_delta >= 1,
        "expected >= 1 graveyard increment after combat trade (got {})",
        metrics.combat_gy_delta
    );

    for (i, app) in apps.iter_mut().enumerate() {
        let tx = collect_rendered_texts(app);
        assert_rendered_texts_ascii(&tx, labels[i]);
        assert_all_transforms_finite(app, labels[i]);
    }

    // Ongoing elimination summary & ReturnToMenu.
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
        "g202_3|T{}|L{}|SP{}|CR{}|CMD{}|ATK{}|MAXA{}|BLK{}|GYD{}|GYM{}|LOSS{}|TGT{}|SPASS{}|MENU:MainMenu",
        metrics.turns_reached,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.commanders_cast,
        metrics.attackers_assigned,
        metrics.max_atk_single,
        metrics.blockers_assigned,
        metrics.combat_gy_delta,
        metrics.gy_total_max,
        metrics.total_life_lost,
        metrics.targets_selected,
        metrics.stack_passes,
    );
    let digest = fnv1a_64(digest_payload.as_bytes());
    println!(
        "G202_3_COMBAT_TRADE_E2E: elapsed_ms={} ticks={} turns={} clicks={} lands={} spells={} creatures={} cmdrs={} atk={} max_atk={} blk={} gy_delta={} gy_max={} life_lost={} tgt={} stack_pass={} dead={} softlocks={} digest=0x{digest:016x}",
        elapsed_ms,
        metrics.ticks_run,
        metrics.turns_reached,
        metrics.total_clicks,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.commanders_cast,
        metrics.attackers_assigned,
        metrics.max_atk_single,
        metrics.blockers_assigned,
        metrics.combat_gy_delta,
        metrics.gy_total_max,
        metrics.total_life_lost,
        metrics.targets_selected,
        metrics.stack_passes,
        metrics.dead_clicks,
        metrics.softlocks,
    );
}
