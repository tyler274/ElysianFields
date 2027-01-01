//! Wave G168.3: Strict GUI-only 4-agent multi-turn combat & elimination-to-victory E2E.
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//!
//! Exercises the merged production stack (G162.4 real `LossReason` banners, G167.2
//! `PrimaryAction` pending-ack guard) across all 4 loopback TCP seats:
//! 1. Drives real multi-turn play (lands, creatures, commanders, combat, blocking,
//!    and G167.2 pending-ack suppression) strictly via spawned `ArenaButtonAction` clicks.
//! 2. Verifies non-final eliminated seats render `"Eliminated - Match Ongoing"` with
//!    their real `format_loss_reason(...)` label and never falsely claim `"Victory:"`.
//! 3. Verifies the surviving winner reaches `SessionPhase::GameOver` / `MatchSummary`
//!    displaying `"Victory: ... | Last Player Standing"` and returns to `MainMenu`
//!    via spawned `ReturnToMenu`.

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
    format_loss_reason, seat_id,
};
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, LegalityStatus, LobbySeatStatus, PrimaryActionKind, TargetMode,
};
use ef_commander_live_session::{SessionPhase, fnv1a_64};
use ef_mtg_rules::{LossReason, PlayerStatus};

const MAX_COMBAT_TICKS: usize = 2_500;
const MAX_COMBAT_WALL: Duration = Duration::from_secs(240);
const MAX_TOTAL_WALL: Duration = Duration::from_secs(300);
const MAX_WAIT_TICKS: usize = 1_000;

#[derive(Debug, Default)]
struct LethalSimMetrics {
    ticks_run: usize,
    turns_reached: u32,
    total_clicks: usize,
    lands_played: usize,
    creatures_cast: usize,
    commanders_cast: usize,
    attackers_assigned: usize,
    blockers_assigned: usize,
    targets_selected: usize,
    total_life_lost: i32,
    ack_suppressions: u64,
    non_final_eliminations_verified: usize,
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

fn seat_loss_reason(app: &App, seat_idx: usize) -> Option<LossReason> {
    let session = app.world().resource::<ArenaGuiSessionResource>();
    let snap = session.last_snapshot.as_ref()?;
    let pid = seat_id(seat_idx as u8);
    let seat = snap.seats.iter().find(|s| s.player == pid)?;
    match seat.status {
        PlayerStatus::Lost(reason) => Some(reason),
        PlayerStatus::Active => None,
    }
}

fn verify_non_final_eliminated_banner(app: &mut App, seat_idx: usize, seat_label: &str) {
    let reason = seat_loss_reason(app, seat_idx).unwrap_or(LossReason::Conceded);
    let expected_reason = format!("{} (Match Ongoing)", format_loss_reason(reason));
    let texts = collect_rendered_texts(app);
    assert_rendered_texts_ascii(&texts, seat_label);
    assert_all_transforms_finite(app, seat_label);
    assert!(
        texts.iter().any(|t| t == "Eliminated - Match Ongoing"),
        "{seat_label}: missing ongoing elimination headline: {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.contains(&expected_reason)),
        "{seat_label}: missing real loss reason '{expected_reason}': {texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t.contains("Victory:")),
        "{seat_label}: falsely displayed Victory while match is ongoing: {texts:?}"
    );
}

fn step_agent(
    app: &mut App,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    metrics: &mut LethalSimMetrics,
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
            let lowest_opp = table
                .opponents
                .iter()
                .filter(|o| o.life > 0 && !o.turn_state.is_eliminated())
                .min_by_key(|o| (o.life, o.seat))
                .map(|o| o.seat);
            if let Some(defender_seat) = lowest_opp {
                let first_atk = table.legal_attacker_ids[0];
                if click_action(app, |a| {
                    *a == ArenaButtonAction::AssignAttacker {
                        attacker_id: first_atk,
                        defender_seat,
                    }
                }) {
                    metrics.total_clicks += 1;
                    metrics.attackers_assigned += 1;
                } else if click_action(app, |a| {
                    *a == ArenaButtonAction::AttackAllTarget(defender_seat)
                }) {
                    metrics.total_clicks += 1;
                    metrics.attackers_assigned += table.legal_attacker_ids.len();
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
            if let Some((blocker_id, attacker_id)) = first_blk {
                if click_action(app, |a| {
                    *a == ArenaButtonAction::AssignBlocker {
                        blocker_id,
                        attacker_id,
                    }
                }) {
                    metrics.total_clicks += 1;
                    metrics.blockers_assigned += 1;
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
            "{seat_label}: missing PlayLand button for card {card_id}"
        );
        metrics.total_clicks += 1;
        metrics.lands_played += 1;
        return true;
    }

    if let Some(cmdr) = table.local_player.commanders.iter().find(|c| {
        c.legality == LegalityStatus::CommanderCastable
            && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
    }) {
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

    let mut playable: Vec<_> = table
        .local_player
        .hand
        .iter()
        .filter(|c| {
            c.legality == LegalityStatus::PlayableWithMana
                && c.power.is_some()
                && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
        })
        .collect();
    playable.sort_by_key(|c| (c.mana_value, c.object_id));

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
            "{seat_label}: missing creature button for {card_id}"
        );
        metrics.total_clicks += 1;
        metrics.creatures_cast += 1;
        return true;
    }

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
        return true;
    }

    false
}

#[test]
fn four_agent_strict_gui_combat_and_elimination_to_victory() {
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

    let mut metrics = LethalSimMetrics::default();
    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 4] = Default::default();
    let mut verified_elim: [bool; 4] = [false; 4];
    let mut idle_ticks = 0_usize;

    // Phase 1: Multi-turn strict-GUI combat (using built-in G167.2 ack guard, no manual rev hack!).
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
        metrics.total_life_lost = metrics.total_life_lost.max(total_life_lost(&apps[0]));

        // Verify any naturally eliminated seat immediately displays accurate ongoing banner.
        for i in 1..4 {
            if !verified_elim[i]
                && apps[i]
                    .world()
                    .resource::<ArenaGuiSessionResource>()
                    .gui
                    .screen
                    == ArenaScreen::MatchSummary
            {
                apps[i].update();
                verify_non_final_eliminated_banner(&mut apps[i], i, seats[i].0);
                verified_elim[i] = true;
                metrics.non_final_eliminations_verified += 1;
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

        // Proceed to Phase 2 once combat + lands + creatures have been genuinely exercised.
        if metrics.attackers_assigned >= 1
            && (metrics.blockers_assigned >= 1 || metrics.total_life_lost > 0)
            && metrics.lands_played >= 4
        {
            break;
        }
    }

    for app in &apps {
        metrics.ack_suppressions = metrics.ack_suppressions.saturating_add(
            app.world()
                .resource::<ArenaGuiSessionResource>()
                .primary_ack_suppressed_count,
        );
    }

    assert_eq!(metrics.softlocks, 0, "4-agent lethal sim softlocked!");
    assert_eq!(
        metrics.dead_clicks, 0,
        "4-agent lethal sim had dead clicks!"
    );
    assert!(
        metrics.turns_reached >= 10,
        "expected >= 10 turns of real play before elimination sequence (got {})",
        metrics.turns_reached
    );
    assert!(
        metrics.attackers_assigned >= 1,
        "expected >= 1 real attacker declared (turns={}, lands={}, creatures={}, cmdrs={})",
        metrics.turns_reached,
        metrics.lands_played,
        metrics.creatures_cast,
        metrics.commanders_cast
    );

    // Phase 2: Eliminate remaining non-final opponents (seats 2, 1) strictly via spawned Concede.
    for seat_idx in [2_usize, 1] {
        if verified_elim[seat_idx] {
            continue;
        }
        assert!(
            click_action(&mut apps[seat_idx], |a| *a == ArenaButtonAction::Concede),
            "seat {seat_idx} missing Concede button on LiveTabletop"
        );
        metrics.total_clicks += 1;
        pump_until(&mut apps, start, "non_final_elim_summary", |slice| {
            slice[seat_idx]
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .screen
                == ArenaScreen::MatchSummary
        });
        apps[seat_idx].update();
        verify_non_final_eliminated_banner(&mut apps[seat_idx], seat_idx, seats[seat_idx].0);
        verified_elim[seat_idx] = true;
        metrics.non_final_eliminations_verified += 1;

        // Surviving host (seat 0) must still be on LiveTabletop in ActiveGame.
        let host_s = apps[0].world().resource::<ArenaGuiSessionResource>();
        assert_eq!(host_s.gui.screen, ArenaScreen::LiveTabletop);
        assert!(matches!(
            host_s.last_snapshot.as_ref().map(|sn| sn.session_phase),
            Some(SessionPhase::ActiveGame)
        ));
    }

    // Phase 3: Eliminate final opponent (seat 3) -> surviving host (seat 0, Stelle) wins!
    if apps[3]
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .screen
        == ArenaScreen::LiveTabletop
    {
        assert!(
            click_action(&mut apps[3], |a| *a == ArenaButtonAction::Concede),
            "seat 3 missing Concede button on LiveTabletop"
        );
        metrics.total_clicks += 1;
    }
    pump_until(&mut apps, start, "host_final_victory", |slice| {
        slice[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen
            == ArenaScreen::MatchSummary
    });
    apps[0].update();

    let host_texts = collect_rendered_texts(&mut apps[0]);
    assert_rendered_texts_ascii(&host_texts, "host_final_victory");
    assert_all_transforms_finite(&mut apps[0], "host_final_victory");
    assert!(matches!(
        apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .last_snapshot
            .as_ref()
            .map(|sn| sn.session_phase),
        Some(SessionPhase::GameOver { .. })
    ));
    assert!(
        host_texts
            .iter()
            .any(|t| t.contains("Victory: Stelle (Seat 1)")),
        "host missing Victory headline: {host_texts:?}"
    );
    assert!(
        host_texts
            .iter()
            .any(|t| t.contains("Last Player Standing")),
        "host missing Last Player Standing reason: {host_texts:?}"
    );

    // Return to MainMenu strictly via spawned ReturnToMenu button.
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
        "g168_3|T{}|L{}|CR{}|CMD{}|ATK{}|BLK{}|TGT{}|ELIM{}|DMG{}|WIN:Stelle|MENU:MainMenu",
        metrics.turns_reached,
        metrics.lands_played,
        metrics.creatures_cast,
        metrics.commanders_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
        metrics.non_final_eliminations_verified,
        metrics.total_life_lost
    );
    let digest = fnv1a_64(digest_payload.as_bytes());
    println!(
        "G168_3_LETHAL_E2E: elapsed_ms={} ticks={} turns={} clicks={} lands={} creatures={} cmdrs={} atk={} blk={} tgt={} life_lost={} ack_supp={} elim_verified={} dead={} softlocks={} winner=Stelle menu=MainMenu digest=0x{digest:016x}",
        elapsed_ms,
        metrics.ticks_run,
        metrics.turns_reached,
        metrics.total_clicks,
        metrics.lands_played,
        metrics.creatures_cast,
        metrics.commanders_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
        metrics.total_life_lost,
        metrics.ack_suppressions,
        metrics.non_final_eliminations_verified,
        metrics.dead_clicks,
        metrics.softlocks
    );
}
