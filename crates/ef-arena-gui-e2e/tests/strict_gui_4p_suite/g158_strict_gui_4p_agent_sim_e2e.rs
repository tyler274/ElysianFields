//! Wave G158.1: Strict GUI-only 4-player multi-agent TCP Commander simulation
//! and 3-seed solo human-agent vs 3 bots simulation.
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

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::transform::components::Transform;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::modal_parity_panels::ModalParityTab;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaFullSuiteResource, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    DesktopModalParityState, build_headless_arena_app,
};
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, LegalityStatus, LobbySeatStatus, PrimaryActionKind, TargetMode,
};
use ef_commander_live_session::fnv1a_64;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct SimMetrics {
    label: String,
    seed: u64,
    turns_reached: u32,
    total_clicks: usize,
    lands_played: usize,
    spells_attempted: usize,
    commanders_attempted: usize,
    attackers_assigned: usize,
    blockers_assigned: usize,
    targets_selected: usize,
    dead_clicks: usize,
    softlocks: usize,
    total_life_lost: i32,
    ended_by_victory: bool,
    gui_digest_hex: String,
}

impl SimMetrics {
    fn clicks_per_turn(&self) -> f64 {
        let turns = self.turns_reached.max(1) as f64;
        self.total_clicks as f64 / turns
    }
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
    app.update();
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

fn gui_state_digest(app: &App) -> u64 {
    let session = app.world().resource::<ArenaGuiSessionResource>();
    let mut buf = String::new();
    buf.push_str(&format!("{:?}|", session.gui.screen));
    if let Some(table) = &session.gui.table {
        buf.push_str(&format!(
            "T{}|A{}|P{}|{:?}|{:?}|",
            table.turn_number,
            table.active_seat,
            table.priority_seat,
            table.current_phase,
            table.combat_mode
        ));
        buf.push_str(&format!(
            "L0:{}:{}|",
            table.local_player.life,
            table.local_player.battlefield.len()
        ));
        for opp in &table.opponents {
            buf.push_str(&format!(
                "O{}:{}:{}|",
                opp.seat,
                opp.life,
                opp.battlefield.len()
            ));
        }
    }
    fnv1a_64(buf.as_bytes())
}

fn step_strict_gui_agent(
    app: &mut App,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    metrics: &mut SimMetrics,
    defender_cursor: &mut usize,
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
        metrics.ended_by_victory = true;
        return true;
    }
    if screen != ArenaScreen::LiveTabletop {
        return false;
    }

    // 1. If targeting overlay is open, click a real SelectTarget button (or Esc if none).
    if target_mode_active {
        let target_btn = list_actions(app).into_iter().find_map(|a| match a {
            ArenaButtonAction::SelectTarget(id) => Some(id),
            _ => None,
        });
        if let Some(tid) = target_btn {
            assert!(
                click_action(app, |a| *a == ArenaButtonAction::SelectTarget(tid)),
                "{seat_label}: SelectTarget({tid}) button disappeared before click"
            );
            metrics.total_clicks += 1;
            metrics.targets_selected += 1;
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

    // 2. Declare Attackers via real clickable combat strip buttons.
    if table.combat_mode == CombatStepMode::DeclareAttackers {
        let staged_empty = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .attacker_assignments
            .is_empty();
        if !table.legal_attacker_ids.is_empty() && staged_empty {
            let living_opps: Vec<u8> = table
                .opponents
                .iter()
                .filter(|o| o.life > 0 && !o.turn_state.is_eliminated())
                .map(|o| o.seat)
                .collect();
            if !living_opps.is_empty() {
                for &attacker_id in &table.legal_attacker_ids {
                    let defender_seat = living_opps[*defender_cursor % living_opps.len()];
                    *defender_cursor = defender_cursor.wrapping_add(1);
                    if click_action(app, |a| {
                        *a == ArenaButtonAction::AssignAttacker {
                            attacker_id,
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
        if click_action(app, |a| *a == ArenaButtonAction::PrimaryAction) {
            metrics.total_clicks += 1;
        } else {
            press_key(app, KeyCode::Space);
            metrics.total_clicks += 1;
        }
        return true;
    }

    // 3. Declare Blockers via real clickable combat blocker strip buttons.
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
        if click_action(app, |a| *a == ArenaButtonAction::PrimaryAction) {
            metrics.total_clicks += 1;
        } else {
            press_key(app, KeyCode::Space);
            metrics.total_clicks += 1;
        }
        return true;
    }

    // 4. Priority plays: land -> spell -> commander -> pass/resolve.
    if !table.local_player.turn_state.has_priority() {
        return false;
    }

    // Play a legal land drop once per turn/phase.
    let playable_land = table.local_player.hand.iter().find(|c| {
        c.legality == LegalityStatus::Playable
            && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
    });
    if let Some(land) = playable_land {
        let card_id = land.object_id;
        attempted.insert((turn, phase_key.clone(), card_id));
        if click_action(app, |a| {
            *a == ArenaButtonAction::ClickHandCard {
                card_id,
                is_land: true,
            }
        }) {
            metrics.total_clicks += 1;
            metrics.lands_played += 1;
            return true;
        }
    }

    // Cast a legal spell once per turn/phase.
    let castable_spell = table.local_player.hand.iter().find(|c| {
        c.legality == LegalityStatus::PlayableWithMana
            && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
    });
    if let Some(spell) = castable_spell {
        let card_id = spell.object_id;
        attempted.insert((turn, phase_key.clone(), card_id));
        if click_action(app, |a| {
            *a == ArenaButtonAction::ClickHandCard {
                card_id,
                is_land: false,
            }
        }) {
            metrics.total_clicks += 1;
            metrics.spells_attempted += 1;
            return true;
        }
    }

    // Cast a castable commander once per turn/phase.
    let castable_cmdr = table.local_player.commanders.iter().find(|c| {
        c.legality == LegalityStatus::CommanderCastable
            && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
    });
    if let Some(cmdr) = castable_cmdr {
        let card_id = cmdr.object_id;
        attempted.insert((turn, phase_key, card_id));
        if click_action(app, |a| *a == ArenaButtonAction::CastCommander(card_id)) {
            metrics.total_clicks += 1;
            metrics.commanders_attempted += 1;
            return true;
        }
    }

    // Pass priority / resolve stack using the primary button (or Space).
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

fn total_life_lost_from_gui(app: &App) -> i32 {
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

fn write_report_if_requested(key: &str, metrics: &[SimMetrics]) {
    let Some(dir_os) = std::env::var_os("EF_G158_REPORT_DIR") else {
        return;
    };
    let dir = PathBuf::from(dir_os);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let json_path = dir.join("g158_strict_gui_4p_sim_report.json");
    let md_path = dir.join("g158_strict_gui_4p_sim_report.md");

    let mut all_rows: Vec<SimMetrics> = std::fs::read_to_string(&json_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    all_rows.retain(|r| !r.label.starts_with(key));
    all_rows.extend_from_slice(metrics);

    if let Ok(json) = serde_json::to_string_pretty(&all_rows) {
        let _ = std::fs::write(&json_path, json);
    }

    let mut md = String::from("# Wave G158.1 Strict GUI-Only Simulation Report\n\n");
    md.push_str(
        "| Run | Seed | Turns | Clicks | Clicks/Turn | Lands | Spells | Cmdrs | Atk | Blk | Tgt | Dead | Softlocks | Life Lost | Victory | Digest |\n",
    );
    md.push_str("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |\n");
    for r in &all_rows {
        md.push_str(&format!(
            "| {} | `0x{:08x}` | {} | {} | {:.2} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | `{}` |\n",
            r.label,
            r.seed,
            r.turns_reached,
            r.total_clicks,
            r.clicks_per_turn(),
            r.lands_played,
            r.spells_attempted,
            r.commanders_attempted,
            r.attackers_assigned,
            r.blockers_assigned,
            r.targets_selected,
            r.dead_clicks,
            r.softlocks,
            r.total_life_lost,
            r.ended_by_victory,
            r.gui_digest_hex
        ));
    }
    let _ = std::fs::write(&md_path, md);
}

#[test]
fn four_player_tcp_multi_agent_strict_gui_simulation() {
    let _suite_permit = crate::acquire_suite_permit();
    let seats = [
        ("Stelle", "astral-express"),
        ("Kafka", "penacony-reverie"),
        ("Herta", "xianzhou-luofu"),
        ("Aventurine", "belobog-citadel"),
    ];

    // Boot P1 host Bevy GUI app and click real HostPod button.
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

    let bound_addr = {
        let s = host.world().resource::<ArenaGuiSessionResource>();
        s.room_address.clone()
    };
    assert!(
        bound_addr.starts_with("127.0.0.1:") && !bound_addr.ends_with(":0"),
        "expected live bound loopback TCP address, got {bound_addr}"
    );

    // Boot P2, P3, P4 independent Bevy GUI apps and click real JoinPod buttons.
    let mut apps = vec![host];
    for &(name, deck) in &seats[1..] {
        let mut client = build_headless_arena_app(ArenaGuiLaunchConfig::JoinPod {
            server_addr: bound_addr.clone(),
            player_name: name.to_owned(),
            deck_id: deck.to_owned(),
        });
        client.update();
        client.update();
        assert!(
            click_action(&mut client, |a| *a == ArenaButtonAction::JoinPod),
            "{name}: missing JoinPod button"
        );
        apps.push(client);
    }

    // Pump apps until all 4 lobbies see 4 seated players.
    for _ in 0..80 {
        for app in &mut apps {
            app.update();
        }
        let all_joined = apps.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            s.gui.screen == ArenaScreen::MultiplayerLobby && s.gui.lobby.seats.len() == 4
        });
        if all_joined {
            break;
        }
    }
    for (i, app) in apps.iter().enumerate() {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        assert_eq!(
            s.gui.screen,
            ArenaScreen::MultiplayerLobby,
            "seat {i} failed to enter MultiplayerLobby"
        );
        assert_eq!(
            s.gui.lobby.seats.len(),
            4,
            "seat {i} did not see all 4 seats"
        );
    }

    // Each agent clicks real ToggleReady button if not yet ready.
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
            assert!(
                click_action(app, |a| *a == ArenaButtonAction::ToggleReady),
                "seat {i}: missing ToggleReady button"
            );
        }
    }
    for _ in 0..40 {
        for app in &mut apps {
            app.update();
        }
        let all_ready = apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .lobby
            .seats
            .iter()
            .all(|s| s.status == LobbySeatStatus::Ready);
        if all_ready {
            break;
        }
    }

    // Host clicks real StartMatch button.
    assert!(
        click_action(&mut apps[0], |a| *a == ArenaButtonAction::StartMatch),
        "host missing StartMatch button"
    );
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
    for (i, app) in apps.iter().enumerate() {
        assert_eq!(
            app.world().resource::<ArenaGuiSessionResource>().gui.screen,
            ArenaScreen::MulliganModal,
            "seat {i} did not reach MulliganModal"
        );
    }

    // Every agent clicks real KeepHand button.
    for (i, app) in apps.iter_mut().enumerate() {
        assert!(
            click_action(app, |a| *a == ArenaButtonAction::KeepHand),
            "seat {i}: missing KeepHand button"
        );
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
    for (i, app) in apps.iter_mut().enumerate() {
        assert_eq!(
            app.world().resource::<ArenaGuiSessionResource>().gui.screen,
            ArenaScreen::LiveTabletop,
            "seat {i} did not reach LiveTabletop"
        );
        assert_rendered_texts_ascii(app);
    }

    // Strict GUI-only 4-player turn loop (>= 12 turns or natural victory).
    let mut metrics = SimMetrics {
        label: "4p_tcp_multi_agent".to_owned(),
        seed: 0,
        ..SimMetrics::default()
    };
    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 4] = Default::default();
    let mut defender_cursor = 0_usize;
    let mut idle_ticks = 0_usize;
    let target_turns = 24_u32;

    for _ in 0..4_500 {
        let mut any_acted = false;
        for app in &mut apps {
            app.update();
        }
        for (i, app) in apps.iter_mut().enumerate() {
            if step_strict_gui_agent(
                app,
                seats[i].0,
                &mut attempted_by_seat[i],
                &mut metrics,
                &mut defender_cursor,
            ) {
                any_acted = true;
            }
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
        if metrics.ended_by_victory || metrics.turns_reached >= target_turns {
            break;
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

    for app in &mut apps {
        assert_all_transforms_finite(app);
        assert_rendered_texts_ascii(app);
    }
    metrics.total_life_lost = total_life_lost_from_gui(&apps[0]);
    metrics.gui_digest_hex = format!("0x{:016x}", gui_state_digest(&apps[0]));

    println!(
        "G158_4P_TCP_METRICS: turns={} clicks={} cpt={:.2} lands={} spells={} cmdrs={} atk={} blk={} tgt={} dead={} softlocks={} life_lost={} victory={} digest={}",
        metrics.turns_reached,
        metrics.total_clicks,
        metrics.clicks_per_turn(),
        metrics.lands_played,
        metrics.spells_attempted,
        metrics.commanders_attempted,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
        metrics.dead_clicks,
        metrics.softlocks,
        metrics.total_life_lost,
        metrics.ended_by_victory,
        metrics.gui_digest_hex
    );

    write_report_if_requested("4p_tcp_multi_agent", std::slice::from_ref(&metrics));

    assert_eq!(metrics.softlocks, 0, "4p TCP simulation softlocked!");
    assert_eq!(metrics.dead_clicks, 0, "4p TCP simulation had dead clicks!");
    assert!(
        metrics.ended_by_victory || metrics.turns_reached >= target_turns,
        "4p TCP sim stopped early at turn {}",
        metrics.turns_reached
    );
}

#[test]
fn solo_human_vs_three_bots_multi_seed_strict_gui_simulation() {
    let _suite_permit = crate::acquire_suite_permit();
    let seeds = [0x1580_0001_u64, 0x1580_0002_u64, 0x1580_0003_u64];
    let target_turns = 10_u32;
    let mut rows = Vec::with_capacity(seeds.len());

    for (idx, &seed) in seeds.iter().enumerate() {
        let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
            player_name: "Stelle".to_owned(),
            deck_id: "astral-express".to_owned(),
            seed,
        });
        app.update();
        app.update();

        assert!(click_action(&mut app, |a| {
            *a == ArenaButtonAction::SelectDeck("astral-express".to_owned())
        }));
        assert!(click_action(&mut app, |a| *a == ArenaButtonAction::PlaySoloVsBots));
        for _ in 0..80 {
            app.update();
            if app.world().resource::<ArenaGuiSessionResource>().gui.screen
                == ArenaScreen::MulliganModal
            {
                break;
            }
        }
        assert_eq!(
            app.world().resource::<ArenaGuiSessionResource>().gui.screen,
            ArenaScreen::MulliganModal
        );
        assert!(click_action(&mut app, |a| *a == ArenaButtonAction::KeepHand));
        for _ in 0..80 {
            app.update();
            if app.world().resource::<ArenaGuiSessionResource>().gui.screen
                == ArenaScreen::LiveTabletop
            {
                break;
            }
        }
        assert_eq!(
            app.world().resource::<ArenaGuiSessionResource>().gui.screen,
            ArenaScreen::LiveTabletop
        );

        // Exercise HUD hotkeys on clean LiveTabletop (A toggle + restore, F7/F8/F9/Esc).
        let ap_before = app
            .world()
            .resource::<ArenaFullSuiteResource>()
            .auto_pass_when_no_legal_moves(0);
        press_key(&mut app, KeyCode::KeyA);
        assert_ne!(
            app.world()
                .resource::<ArenaFullSuiteResource>()
                .auto_pass_when_no_legal_moves(0),
            ap_before,
            "KeyA must toggle Auto-Pass on clean LiveTabletop"
        );
        press_key(&mut app, KeyCode::KeyA);
        for (key, expected) in [
            (KeyCode::F7, ModalParityTab::Modes),
            (KeyCode::F8, ModalParityTab::Politics),
            (KeyCode::F9, ModalParityTab::Replay),
        ] {
            press_key(&mut app, key);
            assert_eq!(
                app.world().resource::<DesktopModalParityState>().open_modal,
                Some(expected)
            );
        }
        press_key(&mut app, KeyCode::Escape);
        assert_eq!(
            app.world().resource::<DesktopModalParityState>().open_modal,
            None
        );

        let mut metrics = SimMetrics {
            label: format!("solo_vs_3bots_seed_{}", idx + 1),
            seed,
            ..SimMetrics::default()
        };
        let mut attempted = BTreeSet::new();
        let mut defender_cursor = 0_usize;
        let mut idle_ticks = 0_usize;

        for _ in 0..2_000 {
            app.update();
            let acted = step_strict_gui_agent(
                &mut app,
                "Stelle",
                &mut attempted,
                &mut metrics,
                &mut defender_cursor,
            );
            if let Some(table) = app
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .table
                .as_ref()
            {
                metrics.turns_reached = metrics.turns_reached.max(table.turn_number);
            }
            if metrics.ended_by_victory || metrics.turns_reached >= target_turns {
                break;
            }
            if acted {
                idle_ticks = 0;
            } else {
                idle_ticks += 1;
                if idle_ticks > 200 {
                    metrics.softlocks += 1;
                    break;
                }
            }
        }

        assert_all_transforms_finite(&mut app);
        assert_rendered_texts_ascii(&mut app);
        metrics.total_life_lost = total_life_lost_from_gui(&app);
        metrics.gui_digest_hex = format!("0x{:016x}", gui_state_digest(&app));

        println!(
            "G158_SOLO_METRICS[{}]: seed=0x{:08x} turns={} clicks={} cpt={:.2} lands={} spells={} cmdrs={} atk={} blk={} tgt={} dead={} softlocks={} life_lost={} victory={} digest={}",
            idx + 1,
            metrics.seed,
            metrics.turns_reached,
            metrics.total_clicks,
            metrics.clicks_per_turn(),
            metrics.lands_played,
            metrics.spells_attempted,
            metrics.commanders_attempted,
            metrics.attackers_assigned,
            metrics.blockers_assigned,
            metrics.targets_selected,
            metrics.dead_clicks,
            metrics.softlocks,
            metrics.total_life_lost,
            metrics.ended_by_victory,
            metrics.gui_digest_hex
        );

        assert_eq!(
            metrics.softlocks, 0,
            "solo seed 0x{seed:08x} softlocked at turn {}",
            metrics.turns_reached
        );
        assert_eq!(
            metrics.dead_clicks, 0,
            "solo seed 0x{seed:08x} had dead clicks"
        );
        assert!(
            metrics.ended_by_victory || metrics.turns_reached >= target_turns,
            "solo seed 0x{seed:08x} stopped early at turn {}",
            metrics.turns_reached
        );
        rows.push(metrics);
    }

    write_report_if_requested("solo_vs_3bots_seed_", &rows);
}
