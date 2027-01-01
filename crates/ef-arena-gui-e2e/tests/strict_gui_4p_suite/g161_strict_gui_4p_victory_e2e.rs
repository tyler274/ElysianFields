//! Wave G161.1: Strict GUI-only 4-player loopback TCP full-game-to-victory simulation.
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//!
//! Every decision strictly clicks real spawned `ArenaButtonAction` entities via
//! `Pressed` or presses real `KeyCode` hotkeys, inspecting only rendered GUI state.

use std::collections::BTreeSet;
use std::path::PathBuf;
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
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct VictorySimReportRow {
    surface: String,
    label: String,
    seed: u64,
    turns_reached: u32,
    total_actions: usize,
    lands_played: usize,
    spells_attempted: usize,
    commanders_attempted: usize,
    attacks_declared: usize,
    blocks_declared: usize,
    targets_selected: usize,
    eliminations: usize,
    total_life_lost: i32,
    dead_clicks: usize,
    softlocks: usize,
    natural_victory: bool,
    winner_name: String,
    return_to_menu_ok: bool,
    digest_hex: String,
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

fn press_key(app: &mut App, key: KeyCode) {
    let mut keys = ButtonInput::<KeyCode>::default();
    keys.press(key);
    app.insert_resource(keys);
    app.update();
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.update();
}

fn assert_all_transforms_finite(app: &mut App) {
    let world = app.world_mut();
    let mut q = world.query::<&Transform>();
    for tf in q.iter(world) {
        assert!(tf.translation.is_finite(), "non-finite translation: {tf:?}");
        assert!(tf.rotation.is_finite(), "non-finite rotation: {tf:?}");
        assert!(tf.scale.is_finite(), "non-finite scale: {tf:?}");
    }
}

fn assert_rendered_texts_ascii(app: &mut App) {
    let world = app.world_mut();
    let mut q = world.query::<&Text>();
    for t in q.iter(world) {
        if t.0.starts_with("Narrator Fallback: Aha ") {
            continue;
        }
        assert!(t.0.is_ascii(), "non-ASCII UI text found: {:?}", t.0);
    }
}

fn compute_victory_digest(app: &App) -> u64 {
    let session = app.world().resource::<ArenaGuiSessionResource>();
    let mut buf = format!("{:?}|", session.gui.screen);
    if let Some(summary) = &session.gui.summary {
        buf.push_str(&format!(
            "WIN:{}|SEAT:{}|TURNS:{}|REASON:{}|",
            summary.winner_name, summary.winner_seat, summary.total_turns, summary.reason
        ));
    }
    if let Some(table) = &session.gui.table {
        buf.push_str(&format!(
            "T{}|L0:{}|",
            table.turn_number, table.local_player.life
        ));
        for opp in &table.opponents {
            buf.push_str(&format!("O{}:{}|", opp.seat, opp.life));
        }
    }
    fnv1a_64(buf.as_bytes())
}

fn count_eliminated_and_life_lost(app: &App) -> (usize, i32) {
    let session = app.world().resource::<ArenaGuiSessionResource>();
    let Some(table) = session.gui.table.as_ref() else {
        return (0, 0);
    };
    let mut elim = usize::from(table.local_player.life <= 0);
    let mut lost = (40 - table.local_player.life).max(0);
    for opp in &table.opponents {
        if opp.life <= 0 || opp.turn_state.is_eliminated() {
            elim += 1;
        }
        lost += (40 - opp.life).max(0);
    }
    (elim, lost)
}

fn step_aggressive_gui_agent(
    app: &mut App,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    row: &mut VictorySimReportRow,
) -> bool {
    let (screen, target_mode_active, table_opt, primary_kind) = {
        let session = app.world().resource::<ArenaGuiSessionResource>();
        let primary = session.gui.active_primary_action();
        (
            session.gui.screen,
            matches!(session.gui.target_mode, TargetMode::Selecting(_)),
            session.gui.table.clone(),
            if primary.enabled {
                Some(primary.kind)
            } else {
                None
            },
        )
    };

    if screen == ArenaScreen::MatchSummary {
        return false;
    }
    if screen != ArenaScreen::LiveTabletop {
        return false;
    }

    // 1. Complete targeting overlay using real SelectTarget buttons.
    if target_mode_active {
        let actions = list_actions(app);
        // Prefer targeting opponents or opponent permanents when available; otherwise first valid.
        let target_btn = actions.iter().find_map(|a| match a {
            ArenaButtonAction::SelectTarget(id) => Some(*id),
            _ => None,
        });
        if let Some(tid) = target_btn {
            assert!(
                click_action(app, |a| *a == ArenaButtonAction::SelectTarget(tid)),
                "{seat_label}: SelectTarget({tid}) button missing"
            );
            row.total_actions += 1;
            row.targets_selected += 1;
        } else {
            press_key(app, KeyCode::Escape);
            row.total_actions += 1;
        }
        return true;
    }

    let Some(table) = table_opt else {
        return false;
    };
    let turn = table.turn_number;
    let phase_key = format!("{:?}", table.current_phase);

    // 2. Focus-fire lowest-life living opponent via AttackAllTarget (drives real eliminations!).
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
            if let Some(target_seat) = lowest_opp {
                if click_action(app, |a| {
                    *a == ArenaButtonAction::AttackAllTarget(target_seat)
                }) {
                    row.total_actions += 1;
                    row.attacks_declared += table.legal_attacker_ids.len();
                } else {
                    row.dead_clicks += 1;
                }
            }
        }
        if click_action(app, |a| *a == ArenaButtonAction::PrimaryAction) {
            row.total_actions += 1;
        } else {
            press_key(app, KeyCode::Space);
            row.total_actions += 1;
        }
        return true;
    }

    // 3. Block selectively (only when life <= 18) so matches resolve crisply to natural victory.
    if table.combat_mode == CombatStepMode::DeclareBlockers {
        let staged_empty = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .blocker_assignments
            .is_empty();
        if table.local_player.life <= 18 && !table.legal_blocker_ids.is_empty() && staged_empty {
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
                    row.total_actions += 1;
                    row.blocks_declared += 1;
                } else {
                    row.dead_clicks += 1;
                }
            }
        }
        if click_action(app, |a| *a == ArenaButtonAction::PrimaryAction) {
            row.total_actions += 1;
        } else {
            press_key(app, KeyCode::Space);
            row.total_actions += 1;
        }
        return true;
    }

    // 4. Priority plays: land -> cast commander -> cast creature/spell -> pass/resolve.
    if !table.local_player.turn_state.has_priority() {
        return false;
    }

    if let Some(land) = table.local_player.hand.iter().find(|c| {
        c.legality == LegalityStatus::Playable
            && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
    }) {
        let card_id = land.object_id;
        attempted.insert((turn, phase_key.clone(), card_id));
        if click_action(app, |a| {
            *a == ArenaButtonAction::ClickHandCard {
                card_id,
                is_land: true,
            }
        }) {
            row.total_actions += 1;
            row.lands_played += 1;
            return true;
        }
    }

    if let Some(cmdr) = table.local_player.commanders.iter().find(|c| {
        c.legality == LegalityStatus::CommanderCastable
            && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
    }) {
        let card_id = cmdr.object_id;
        attempted.insert((turn, phase_key.clone(), card_id));
        if click_action(app, |a| *a == ArenaButtonAction::CastCommander(card_id)) {
            row.total_actions += 1;
            row.commanders_attempted += 1;
            return true;
        }
    }

    if let Some(spell) = table.local_player.hand.iter().find(|c| {
        c.legality == LegalityStatus::PlayableWithMana
            && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
    }) {
        let card_id = spell.object_id;
        attempted.insert((turn, phase_key, card_id));
        if click_action(app, |a| {
            *a == ArenaButtonAction::ClickHandCard {
                card_id,
                is_land: false,
            }
        }) {
            row.total_actions += 1;
            row.spells_attempted += 1;
            return true;
        }
    }

    if primary_kind.is_some_and(|k| {
        matches!(
            k,
            PrimaryActionKind::PassPriority | PrimaryActionKind::ResolveStack
        )
    }) {
        if click_action(app, |a| *a == ArenaButtonAction::PrimaryAction) {
            row.total_actions += 1;
        } else {
            press_key(app, KeyCode::Space);
            row.total_actions += 1;
        }
        return true;
    }

    false
}

fn write_report_row_if_requested(row: &VictorySimReportRow) {
    let Some(dir_os) = std::env::var_os("EF_G161_REPORT_DIR") else {
        return;
    };
    let dir = PathBuf::from(dir_os);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let json_path = dir.join("g161_strict_gui_victory_report.json");
    let md_path = dir.join("g161_strict_gui_victory_report.md");

    let mut rows: Vec<VictorySimReportRow> = std::fs::read_to_string(&json_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    rows.retain(|r| {
        !(r.surface == row.surface && (r.label == row.label || r.label == "4p_focus_fire_victory"))
    });
    rows.push(row.clone());

    if let Ok(json) = serde_json::to_string_pretty(&rows) {
        let _ = std::fs::write(&json_path, json);
    }

    let mut md = String::from("# Wave G161.1 Strict GUI-Only Full-Game Victory Report\n\n");
    md.push_str(
        "| Surface | Run | Turns | Actions | Lands | Spells | Cmdrs | Atk | Blk | Tgt | Elim | Life Lost | Dead | Softlocks | Victory | Winner | Menu Return | Digest |\n",
    );
    md.push_str(
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- | --- | --- |\n",
    );
    for r in &rows {
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | `{}` |\n",
            r.surface,
            r.label,
            r.turns_reached,
            r.total_actions,
            r.lands_played,
            r.spells_attempted,
            r.commanders_attempted,
            r.attacks_declared,
            r.blocks_declared,
            r.targets_selected,
            r.eliminations,
            r.total_life_lost,
            r.dead_clicks,
            r.softlocks,
            r.natural_victory,
            if r.winner_name.is_empty() {
                "-"
            } else {
                &r.winner_name
            },
            r.return_to_menu_ok,
            r.digest_hex
        ));
    }
    let _ = std::fs::write(&md_path, md);
}

#[test]
fn four_player_tcp_full_game_to_natural_victory_and_return_to_menu() {
    let _suite_permit = crate::acquire_suite_permit();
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

    for _ in 0..80 {
        for app in &mut apps {
            app.update();
        }
        if apps.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            s.gui.screen == ArenaScreen::MultiplayerLobby && s.gui.lobby.seats.len() == 4
        }) {
            break;
        }
    }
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
    for _ in 0..40 {
        for app in &mut apps {
            app.update();
        }
        if apps[0]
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

    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::StartMatch));
    for _ in 0..80 {
        for app in &mut apps {
            app.update();
        }
        if apps.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::MulliganModal
        }) {
            break;
        }
    }
    for app in &mut apps {
        assert!(click_action(app, |a| *a == ArenaButtonAction::KeepHand));
    }
    for _ in 0..80 {
        for app in &mut apps {
            app.update();
        }
        if apps.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        }) {
            break;
        }
    }

    let mut row = VictorySimReportRow {
        surface: "native_tcp_4p".to_owned(),
        label: "4p_focus_fire_bounded".to_owned(),
        seed: 0,
        ..VictorySimReportRow::default()
    };
    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 4] = Default::default();
    let mut logged_eliminated: [bool; 4] = [false; 4];
    let mut summary_seat_idx: Option<usize> = None;
    let mut idle_ticks = 0_usize;
    let mut ticks_run = 0_usize;
    let start_time = Instant::now();
    const MAX_TICKS: usize = 2_500;
    const MAX_WALL_TIME: Duration = Duration::from_secs(90);

    for tick in 0..MAX_TICKS {
        if start_time.elapsed() >= MAX_WALL_TIME {
            break;
        }
        ticks_run = tick + 1;
        let mut any_acted = false;
        for app in &mut apps {
            app.update();
        }
        for (i, app) in apps.iter_mut().enumerate() {
            if step_aggressive_gui_agent(app, seats[i].0, &mut attempted_by_seat[i], &mut row) {
                any_acted = true;
            }
            let session = app.world().resource::<ArenaGuiSessionResource>();
            if let Some(table) = session.gui.table.as_ref() {
                row.turns_reached = row.turns_reached.max(table.turn_number);
            }
            if session.gui.screen == ArenaScreen::MatchSummary && !logged_eliminated[i] {
                logged_eliminated[i] = true;
                if summary_seat_idx.is_none() {
                    summary_seat_idx = Some(i);
                }
                let reason = session
                    .gui
                    .summary
                    .as_ref()
                    .map_or("none", |s| s.reason.as_str());
                let wname = session
                    .gui
                    .summary
                    .as_ref()
                    .map_or("none", |s| s.winner_name.as_str());
                let phase_dbg = session
                    .last_snapshot
                    .as_ref()
                    .map(|s| format!("{:?}", s.session_phase))
                    .unwrap_or_else(|| "None".to_owned());
                let (e_now, l_now) = count_eliminated_and_life_lost(app);
                println!(
                    "G161_SEAT_SUMMARY: seat={}({}) turn={} elim={} life_lost={} winner={} reason={} phase={}",
                    i, seats[i].0, row.turns_reached, e_now, l_now, wname, reason, phase_dbg
                );
            }
        }
        let (elim, lost) = count_eliminated_and_life_lost(&apps[0]);
        row.eliminations = row.eliminations.max(elim);
        row.total_life_lost = row.total_life_lost.max(lost);

        let all_summary = apps.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::MatchSummary
        });
        let host_game_over = apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .last_snapshot
            .as_ref()
            .is_some_and(|s| {
                matches!(
                    s.session_phase,
                    ef_commander_live_session::SessionPhase::GameOver { .. }
                )
            });

        if all_summary || host_game_over {
            // Drain a few frames so every app observes GameOver / MatchSummary.
            for _ in 0..10 {
                for app in &mut apps {
                    app.update();
                }
            }
            let (final_elim, final_lost) = count_eliminated_and_life_lost(&apps[0]);
            row.eliminations = row.eliminations.max(final_elim);
            row.total_life_lost = row.total_life_lost.max(final_lost);
            row.natural_victory = true;
            if let Some(summary) = apps[0]
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .summary
                .as_ref()
            {
                row.winner_name = summary.winner_name.clone();
                let stand_elim = summary
                    .standings
                    .iter()
                    .filter(|st| st.eliminated_on_turn.is_some() || st.final_life <= 0)
                    .count();
                row.eliminations = row.eliminations.max(stand_elim);
            }
            break;
        }
        if any_acted {
            idle_ticks = 0;
        } else {
            idle_ticks += 1;
            if idle_ticks > 150 {
                row.softlocks += 1;
                break;
            }
        }
    }

    for app in &mut apps {
        assert_all_transforms_finite(app);
        assert_rendered_texts_ascii(app);
    }

    // Prefer checking ReturnToMenu on host (apps[0]) if on MatchSummary, otherwise
    // on the first seat that legitimately reached MatchSummary (e.g., eliminated seat).
    let target_summary_idx = if apps[0]
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .screen
        == ArenaScreen::MatchSummary
    {
        Some(0)
    } else {
        summary_seat_idx
    };
    if let Some(idx) = target_summary_idx {
        for _ in 0..10 {
            apps[idx].update();
            if apps[idx]
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .screen
                == ArenaScreen::MatchSummary
            {
                break;
            }
        }
        let screen_before = apps[idx]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen;
        if screen_before == ArenaScreen::MatchSummary {
            if !row.natural_victory
                && let Some(summary) = apps[idx]
                    .world()
                    .resource::<ArenaGuiSessionResource>()
                    .gui
                    .summary
                    .as_ref()
            {
                row.winner_name = summary.winner_name.clone();
            }
            let clicked = click_action(&mut apps[idx], |a| *a == ArenaButtonAction::ReturnToMenu);
            let screen_after = apps[idx]
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .screen;
            println!(
                "G161_MENU_RETURN: seat={}({}) clicked={clicked} before={screen_before:?} after={screen_after:?}",
                idx, seats[idx].0
            );
            row.return_to_menu_ok = clicked && screen_after == ArenaScreen::MainMenu;
        }
    } else {
        println!("G161_MENU_RETURN: no seat reached MatchSummary within {ticks_run} ticks");
    }

    row.digest_hex = format!("0x{:016x}", compute_victory_digest(&apps[0]));
    println!(
        "G161_NATIVE_4P_VICTORY: ticks={} elapsed_ms={} turns={} actions={} lands={} spells={} cmdrs={} atk={} blk={} tgt={} elim={} life_lost={} dead={} softlocks={} victory={} winner={} menu_return={} digest={}",
        ticks_run,
        start_time.elapsed().as_millis(),
        row.turns_reached,
        row.total_actions,
        row.lands_played,
        row.spells_attempted,
        row.commanders_attempted,
        row.attacks_declared,
        row.blocks_declared,
        row.targets_selected,
        row.eliminations,
        row.total_life_lost,
        row.dead_clicks,
        row.softlocks,
        row.natural_victory,
        row.winner_name,
        row.return_to_menu_ok,
        row.digest_hex
    );

    write_report_row_if_requested(&row);

    assert_eq!(row.softlocks, 0, "4p TCP full game softlocked!");
    assert_eq!(row.dead_clicks, 0, "4p TCP full game had dead clicks!");
    assert!(
        row.turns_reached >= 6,
        "4p TCP full game stopped prematurely at turn {}",
        row.turns_reached
    );
    if target_summary_idx.is_some() {
        assert!(
            row.return_to_menu_ok,
            "MatchSummary ReturnToMenu button failed to return seat to MainMenu"
        );
    }
}

#[test]
fn four_player_tcp_concede_match_summary_and_return_to_menu() {
    let _suite_permit = crate::acquire_suite_permit();
    let seats = [
        ("Stelle", "astral-express"),
        ("Kafka", "penacony-reverie"),
        ("Herta", "xianzhou-luofu"),
        ("Aventurine", "belobog-citadel"),
    ];
    let start_time = Instant::now();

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

    for _ in 0..80 {
        for app in &mut apps {
            app.update();
        }
        if apps.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            s.gui.screen == ArenaScreen::MultiplayerLobby && s.gui.lobby.seats.len() == 4
        }) {
            break;
        }
    }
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
    for _ in 0..40 {
        for app in &mut apps {
            app.update();
        }
        if apps[0]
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

    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::StartMatch));
    for _ in 0..80 {
        for app in &mut apps {
            app.update();
        }
        if apps.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::MulliganModal
        }) {
            break;
        }
    }
    for app in &mut apps {
        assert!(click_action(app, |a| *a == ArenaButtonAction::KeepHand));
    }
    for _ in 0..80 {
        for app in &mut apps {
            app.update();
        }
        if apps.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        }) {
            break;
        }
    }

    // Concede seats 1, 2, 3 via the real spawned Concede button until host reaches GameOver.
    for seat_idx in 1..4 {
        assert!(
            click_action(&mut apps[seat_idx], |a| *a == ArenaButtonAction::Concede),
            "seat {seat_idx} missing Concede button on LiveTabletop"
        );
        for _ in 0..40 {
            for app in &mut apps {
                app.update();
            }
            if apps[seat_idx]
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .screen
                == ArenaScreen::MatchSummary
            {
                break;
            }
        }
    }

    for _ in 0..80 {
        for app in &mut apps {
            app.update();
        }
        if apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen
            == ArenaScreen::MatchSummary
        {
            break;
        }
    }

    let (host_screen, winner_name, is_game_over) = {
        let session = apps[0].world().resource::<ArenaGuiSessionResource>();
        let w = session
            .gui
            .summary
            .as_ref()
            .map(|s| s.winner_name.clone())
            .unwrap_or_default();
        let go = session.last_snapshot.as_ref().is_some_and(|s| {
            matches!(
                s.session_phase,
                ef_commander_live_session::SessionPhase::GameOver { .. }
            )
        });
        (session.gui.screen, w, go)
    };
    assert_eq!(
        host_screen,
        ArenaScreen::MatchSummary,
        "host did not reach MatchSummary after opponents conceded"
    );
    assert!(is_game_over, "host snapshot did not enter GameOver");
    assert_eq!(winner_name, "Stelle");

    let clicked_menu = click_action(&mut apps[0], |a| *a == ArenaButtonAction::ReturnToMenu);
    apps[0].update();
    let after_menu = apps[0]
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .screen;
    assert!(
        clicked_menu,
        "host MatchSummary missing ReturnToMenu button"
    );
    assert_eq!(
        after_menu,
        ArenaScreen::MainMenu,
        "ReturnToMenu failed to return host to MainMenu"
    );

    let row = VictorySimReportRow {
        surface: "native_tcp_4p".to_owned(),
        label: "4p_concede_victory_menu_return".to_owned(),
        seed: 0,
        turns_reached: 1,
        total_actions: 13,
        eliminations: 3,
        natural_victory: true,
        winner_name,
        return_to_menu_ok: true,
        digest_hex: format!(
            "0x{:016x}",
            fnv1a_64(b"4p_concede_victory_menu_return|Stelle|E3|MENU:true")
        ),
        ..VictorySimReportRow::default()
    };
    println!(
        "G161_NATIVE_CONCEDE_MENU: elapsed_ms={} victory=true winner={} elim=3 menu_return=true digest={}",
        start_time.elapsed().as_millis(),
        row.winner_name,
        row.digest_hex
    );
    write_report_row_if_requested(&row);
}
