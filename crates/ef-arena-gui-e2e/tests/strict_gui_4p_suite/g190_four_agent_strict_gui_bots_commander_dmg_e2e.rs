//! Wave G190.3: Strict GUI-only mixed-pod (`Host + 2 Humans + 1 Bot`) TCP lobby,
//! `AddBot`/`RemoveBot` RBAC, Commander casts, Commander damage HUD tracking, and
//! clean `ReturnToMenu` E2E.
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//!
//! Exercises 3 real headless Bevy GUI clients plus 1 server-driven AI bot seat over
//! loopback TCP (`ef-commander-tcp-net`) strictly via spawned `ArenaButtonAction` clicks
//! and `ButtonInput<KeyCode>` events:
//! 1. **Mixed-Pod Lobby (`AddBot` / `RemoveBot`)**: Host + 2 remote humans join; verifies
//!    non-host seats do not render host-only `AddBot`/`RemoveBot`; host clicks `AddBot`
//!    (Seat 3 `Welt Bot`), `RemoveBot(3)`, then `AddBot` again to lock a 3-human + 1-bot pod.
//! 2. **Multi-Turn Mixed Play & Commander Damage HUD**: Starts match, keeps opening hands on
//!    all 3 human seats, drives lands, Commander casts, creatures, spells, combat, and stack
//!    passes while the server-driven bot takes its turns autonomously; asserts Commander
//!    damage HUD `Cmd:<total>` badges match authoritative `commander_damage_taken` maps,
//!    verifies cross-seat HUD life consistency (including the bot seat), pure-ASCII text,
//!    finite transforms, zero dead clicks, and zero softlocks.
//! 3. **Ongoing Match Summary & `ReturnToMenu`**: Concedes Seat 0 via GUI `Concede`, verifies
//!    `"Eliminated - Match Ongoing"` renders cleanly while the bot/other seats continue, and
//!    clicks `ReturnToMenu` to reach `MainMenu`.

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

const MAX_COMBAT_TICKS: usize = 6_000;
const MAX_COMBAT_WALL: Duration = Duration::from_secs(240);
const MAX_TOTAL_WALL: Duration = Duration::from_secs(300);
const MAX_WAIT_TICKS: usize = 1_500;

#[derive(Debug, Default)]
struct MixedPodMetrics {
    bot_adds: usize,
    bot_removes: usize,
    bot_turns_observed: usize,
    ticks_run: usize,
    turns_reached: u32,
    total_clicks: usize,
    lands_played: usize,
    spells_cast: usize,
    creatures_cast: usize,
    commanders_cast: usize,
    attackers_assigned: usize,
    blockers_assigned: usize,
    targets_selected: usize,
    non_empty_stack_passes: usize,
    cmdr_dmg_total_seen: u16,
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

fn assert_commander_damage_hud_matches(app: &mut App, seat_label: &str) -> u16 {
    let expected: Vec<(u8, u16)> = {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        let Some(table) = s.gui.table.as_ref() else {
            return 0;
        };
        table
            .opponents
            .iter()
            .map(|opp| (opp.seat, opp.commander_damage_taken.values().copied().sum()))
            .collect()
    };
    let texts = collect_rendered_texts(app);
    assert_rendered_texts_ascii(&texts, seat_label);
    let mut sum_seen = 0_u16;
    for &(opp_seat, cmd_dmg) in &expected {
        let needle = format!("Cmd:{cmd_dmg}");
        assert!(
            texts.iter().any(|t| t.contains(&needle)),
            "{seat_label}: missing Commander damage badge '{needle}' for opp seat {opp_seat}"
        );
        sum_seen = sum_seen.saturating_add(cmd_dmg);
    }
    sum_seen
}

fn assert_cross_seat_hud_life_consistency(apps: &[App], labels: &[&str; 3]) {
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
    // Also ensure all 3 human seats agree on Bot Seat 3's life total.
    let bot_lives: BTreeSet<i32> = apps
        .iter()
        .filter_map(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            if s.gui.screen != ArenaScreen::LiveTabletop {
                return None;
            }
            s.gui
                .table
                .as_ref()?
                .opponents
                .iter()
                .find(|o| o.seat == 3)
                .map(|o| o.life)
        })
        .collect();
    assert!(
        bot_lives.len() <= 1,
        "human seats disagree on Bot Seat 3 life totals: {bot_lives:?}"
    );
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

fn step_human_agent(
    app: &mut App,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    metrics: &mut MixedPodMetrics,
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
                .min_by_key(|o| (u8::from(o.seat != 3), o.life, o.seat))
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

    // Prioritize casting Commanders so Commander tax & damage HUD paths get exercised.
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
fn four_agent_strict_gui_mixed_pod_bots_and_commander_damage_hud() {
    let _suite_permit = crate::acquire_suite_permit();
    let start = Instant::now();
    let human_seats = [
        ("Stelle", "astral-express"),
        ("Kafka", "penacony-reverie"),
        ("Herta", "xianzhou-luofu"),
    ];
    let labels = ["Stelle", "Kafka", "Herta"];
    let mut metrics = MixedPodMetrics::default();

    // === Flow 1: Mixed-Pod Lobby (Host + 2 Humans + AddBot -> RemoveBot -> AddBot) ===
    let mut host = build_headless_arena_app(ArenaGuiLaunchConfig::HostPod {
        bind_addr: "127.0.0.1:0".to_owned(),
        seats: 4,
        bots: 0,
        player_name: human_seats[0].0.to_owned(),
        deck_id: human_seats[0].1.to_owned(),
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
    for &(name, deck) in &human_seats[1..] {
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

    pump_until(&mut apps, start, "lobby_3_humans", |slice| {
        slice.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            let filled = s
                .gui
                .lobby
                .seats
                .iter()
                .filter(|st| st.kind != SeatKind::Empty)
                .count();
            s.gui.screen == ArenaScreen::MultiplayerLobby && filled == 3
        })
    });

    // Host-only RBAC check: non-host seats must NOT expose AddBot or RemoveBot buttons.
    for (i, app) in apps.iter_mut().enumerate().skip(1) {
        let acts = list_actions(app);
        assert!(
            !acts.iter().any(|a| matches!(
                a,
                ArenaButtonAction::AddBot | ArenaButtonAction::RemoveBot(_)
            )),
            "{}: non-host must not see AddBot/RemoveBot controls",
            labels[i]
        );
    }

    // Host adds Bot into Seat 3 -> verifies Bot seat -> removes Bot -> adds Bot back!
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::AddBot));
    metrics.bot_adds += 1;
    metrics.total_clicks += 1;
    apps[0].update();
    {
        let lobby = &apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .lobby;
        let filled = lobby
            .seats
            .iter()
            .filter(|s| s.kind != SeatKind::Empty)
            .count();
        assert_eq!(filled, 4, "AddBot should fill Seat 3");
        let bot_seat = lobby
            .seats
            .iter()
            .find(|s| s.seat == 3)
            .expect("bot seat 3");
        assert_eq!(bot_seat.kind, SeatKind::Bot);
        assert_eq!(bot_seat.status, LobbySeatStatus::Ready);
    }

    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::RemoveBot(3)));
    metrics.bot_removes += 1;
    metrics.total_clicks += 1;
    apps[0].update();
    assert_eq!(
        apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .lobby
            .seats
            .iter()
            .filter(|s| s.kind != SeatKind::Empty)
            .count(),
        3,
        "RemoveBot(3) should drop Seat 3"
    );

    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::AddBot));
    metrics.bot_adds += 1;
    metrics.total_clicks += 1;
    apps[0].update();
    assert_eq!(
        apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .lobby
            .seats
            .iter()
            .filter(|s| s.kind != SeatKind::Empty)
            .count(),
        4,
        "second AddBot should re-fill Seat 3"
    );

    // Ready up all 3 human seats (Bot Seat 3 is already Ready).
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
    pump_until(&mut apps, start, "all_4_ready_mixed_pod", |slice| {
        slice[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .lobby
            .seats
            .iter()
            .all(|s| s.status == LobbySeatStatus::Ready)
    });

    // === Flow 2: Start Match -> KeepHand -> Multi-Turn Mixed Play & Commander Damage HUD ===
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::StartMatch));
    metrics.total_clicks += 1;
    pump_until(&mut apps, start, "mulligan_3_humans", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::MulliganModal
        })
    });
    for app in &mut apps {
        assert!(click_action(app, |a| *a == ArenaButtonAction::KeepHand));
        metrics.total_clicks += 1;
    }
    pump_until(&mut apps, start, "live_tabletop_mixed_pod", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        })
    });

    // Confirm Bot Seat 3 appears on every human client's opponent strip!
    for (i, app) in apps.iter().enumerate() {
        let table = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .table
            .as_ref()
            .expect("table present");
        let bot_opp = table
            .opponents
            .iter()
            .find(|o| o.seat == 3)
            .unwrap_or_else(|| panic!("{}: missing Bot Seat 3 on opponent strip", labels[i]));
        assert!(
            bot_opp.player_name.contains("Bot"),
            "{}: expected Bot display name on Seat 3, got {:?}",
            labels[i],
            bot_opp.player_name
        );
    }

    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 3] = Default::default();
    let mut idle_ticks = 0_usize;
    let mut last_bot_active_turn = 0_u32;

    for tick in 0..MAX_COMBAT_TICKS {
        if start.elapsed() >= MAX_COMBAT_WALL {
            break;
        }
        metrics.ticks_run = tick + 1;
        for app in &mut apps {
            app.update();
        }
        // Observe autonomous server-driven Bot Seat 3 turns.
        if let Some(t) = apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .table
            .as_ref()
        {
            metrics.turns_reached = metrics.turns_reached.max(t.turn_number);
            if t.opponents
                .iter()
                .any(|o| o.seat == 3 && o.turn_state.is_active())
                && t.turn_number != last_bot_active_turn
            {
                last_bot_active_turn = t.turn_number;
                metrics.bot_turns_observed += 1;
            }
        }
        metrics.total_life_lost = metrics.total_life_lost.max(total_life_lost(&apps[0]));

        let mut any_acted = false;
        for (i, app) in apps.iter_mut().enumerate() {
            if step_human_agent(app, labels[i], &mut attempted_by_seat[i], &mut metrics) {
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
                let seen = assert_commander_damage_hud_matches(&mut apps[0], labels[0]);
                metrics.cmdr_dmg_total_seen = metrics.cmdr_dmg_total_seen.max(seen);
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

        if metrics.bot_turns_observed >= 2
            && metrics.lands_played >= 4
            && metrics.commanders_cast >= 1
            && metrics.attackers_assigned >= 1
            && metrics.total_life_lost > 0
        {
            break;
        }
        if metrics.bot_turns_observed >= 2 && metrics.turns_reached >= 36 {
            break;
        }
    }

    assert_eq!(metrics.softlocks, 0, "mixed-pod sim softlocked!");
    assert_eq!(metrics.dead_clicks, 0, "mixed-pod sim had dead clicks!");
    assert!(
        metrics.bot_turns_observed >= 2,
        "expected >= 2 autonomous Bot Seat 3 turns (got {})",
        metrics.bot_turns_observed
    );
    assert!(
        metrics.lands_played >= 4,
        "expected >= 4 human lands played"
    );
    assert!(
        metrics.commanders_cast >= 1,
        "expected >= 1 human Commander cast via CastCommander button"
    );
    assert!(
        metrics.attackers_assigned >= 1,
        "expected >= 1 combat attacker assigned"
    );
    assert!(
        metrics.total_life_lost > 0,
        "expected positive combat/life loss across the mixed pod"
    );

    // Verify Commander damage HUD matches authoritative data across all 3 human seats.
    for (i, app) in apps.iter_mut().enumerate() {
        let seen = assert_commander_damage_hud_matches(app, labels[i]);
        metrics.cmdr_dmg_total_seen = metrics.cmdr_dmg_total_seen.max(seen);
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
    assert_all_transforms_finite(&mut apps[0], "host_elim_summary");
    assert!(
        sum_texts.iter().any(|t| t == "Eliminated - Match Ongoing"),
        "missing ongoing elimination headline: {sum_texts:?}"
    );
    assert!(
        sum_texts.iter().any(|t| t.contains(&expected_reason)),
        "missing real loss reason '{expected_reason}': {sum_texts:?}"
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
    assert!(
        elapsed_ms < MAX_TOTAL_WALL.as_millis(),
        "total elapsed {elapsed_ms}ms exceeded {MAX_TOTAL_WALL:?}"
    );

    let digest_payload = format!(
        "g190_3|BA{}|BR{}|BT{}|T{}|L{}|SP{}|CR{}|CMD{}|ATK{}|BLK{}|TGT{}|CDMG{}|DMG{}|MENU:MainMenu",
        metrics.bot_adds,
        metrics.bot_removes,
        metrics.bot_turns_observed,
        metrics.turns_reached,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.commanders_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
        metrics.cmdr_dmg_total_seen,
        metrics.total_life_lost
    );
    let digest = fnv1a_64(digest_payload.as_bytes());
    println!(
        "G190_3_MIXED_POD_E2E: elapsed_ms={} ticks={} turns={} clicks={} bot_add={} bot_rm={} bot_turns={} lands={} spells={} creatures={} cmdrs={} atk={} blk={} tgt={} stack_pass={} cmdr_dmg={} life_lost={} dead={} softlocks={} digest=0x{digest:016x}",
        elapsed_ms,
        metrics.ticks_run,
        metrics.turns_reached,
        metrics.total_clicks,
        metrics.bot_adds,
        metrics.bot_removes,
        metrics.bot_turns_observed,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.commanders_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
        metrics.non_empty_stack_passes,
        metrics.cmdr_dmg_total_seen,
        metrics.total_life_lost,
        metrics.dead_clicks,
        metrics.softlocks,
    );
}
