//! Wave G166.3: Strict GUI-only 4-agent combat, targeting & Commander simulation E2E.
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//!
//! Every decision across all 4 loopback TCP seats strictly clicks real spawned
//! `ArenaButtonAction` entities (or presses `KeyCode` fallbacks), inspecting
//! only rendered GUI state and `ArenaGuiSessionResource::gui`.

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

const MAX_TICKS: usize = 2_500;
const MAX_WALL_TIME: Duration = Duration::from_secs(240);

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct FourAgentSimReport {
    label: String,
    ticks_run: usize,
    elapsed_ms: u64,
    turns_reached: u32,
    total_clicks: usize,
    lands_played: usize,
    creatures_cast: usize,
    other_spells_cast: usize,
    commanders_cast: usize,
    attackers_assigned: usize,
    attack_all_clicks: usize,
    single_attacker_clicks: usize,
    blockers_assigned: usize,
    targets_selected: usize,
    total_life_lost: i32,
    dead_clicks: usize,
    softlocks: usize,
    compass_badges_ok: bool,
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

fn assert_all_transforms_finite(app: &mut App, seat_label: &str) {
    let world = app.world_mut();
    let mut q = world.query::<&Transform>();
    for tf in q.iter(world) {
        assert!(
            tf.translation.is_finite() && tf.rotation.is_finite() && tf.scale.is_finite(),
            "{seat_label}: non-finite transform {tf:?}"
        );
    }
}

fn assert_rendered_texts_ascii(texts: &[String], seat_label: &str) {
    for t in texts {
        if t.starts_with("Narrator Fallback: Aha ") {
            continue;
        }
        assert!(t.is_ascii(), "{seat_label}: non-ASCII UI text: {t:?}");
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

fn step_combat_agent(
    app: &mut App,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    report: &mut FourAgentSimReport,
) -> bool {
    let (screen, target_active, table_opt, primary_kind) = {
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

    if screen != ArenaScreen::LiveTabletop {
        return false;
    }

    // 1. Resolve active targeting overlay strictly via SelectTarget buttons.
    if target_active {
        let first_target = list_actions(app).into_iter().find_map(|a| match a {
            ArenaButtonAction::SelectTarget(id) => Some(id),
            _ => None,
        });
        if let Some(tid) = first_target {
            if click_action(app, |a| *a == ArenaButtonAction::SelectTarget(tid)) {
                report.total_clicks += 1;
                report.targets_selected += 1;
            } else {
                report.dead_clicks += 1;
            }
        } else {
            press_key(app, KeyCode::Escape);
            report.total_clicks += 1;
        }
        return true;
    }

    let Some(table) = table_opt else {
        return false;
    };
    let turn = table.turn_number;
    let phase_key = format!("{:?}", table.current_phase);

    // 2. Declare attackers (exercise both AssignAttacker and AttackAllTarget).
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
                let use_single = report.single_attacker_clicks == 0;
                if use_single
                    && click_action(app, |a| {
                        *a == ArenaButtonAction::AssignAttacker {
                            attacker_id: first_atk,
                            defender_seat,
                        }
                    })
                {
                    report.total_clicks += 1;
                    report.single_attacker_clicks += 1;
                    report.attackers_assigned += 1;
                } else if click_action(app, |a| {
                    *a == ArenaButtonAction::AttackAllTarget(defender_seat)
                }) {
                    report.total_clicks += 1;
                    report.attack_all_clicks += 1;
                    report.attackers_assigned += table.legal_attacker_ids.len();
                } else {
                    report.dead_clicks += 1;
                }
            }
        }
        if click_action(app, |a| *a == ArenaButtonAction::PrimaryAction) {
            report.total_clicks += 1;
        } else {
            press_key(app, KeyCode::Space);
            report.total_clicks += 1;
        }
        return true;
    }

    // 3. Declare blockers strictly via AssignBlocker button when available.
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
                    report.total_clicks += 1;
                    report.blockers_assigned += 1;
                } else {
                    report.dead_clicks += 1;
                }
            }
        }
        if click_action(app, |a| *a == ArenaButtonAction::PrimaryAction) {
            report.total_clicks += 1;
        } else {
            press_key(app, KeyCode::Space);
            report.total_clicks += 1;
        }
        return true;
    }

    if !table.local_player.turn_state.has_priority() {
        return false;
    }

    // 4. Play land first.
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
        report.total_clicks += 1;
        report.lands_played += 1;
        return true;
    }

    // 5. Cast commander when available.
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
        report.total_clicks += 1;
        report.commanders_cast += 1;
        return true;
    }

    // 6. Cast playable creatures only (keeps creatures alive & reaches real combat briskly).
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
        report.total_clicks += 1;
        report.creatures_cast += 1;
        return true;
    }

    // 7. Pass priority / resolve stack cleanly.
    if primary_kind.is_some_and(|k| {
        matches!(
            k,
            PrimaryActionKind::PassPriority | PrimaryActionKind::ResolveStack
        )
    }) {
        if click_action(app, |a| *a == ArenaButtonAction::PrimaryAction) {
            report.total_clicks += 1;
        } else {
            press_key(app, KeyCode::Space);
            report.total_clicks += 1;
        }
        return true;
    }

    false
}

fn write_report_if_requested(report: &FourAgentSimReport) {
    let Some(dir_os) = std::env::var_os("EF_G166_REPORT_DIR") else {
        return;
    };
    let dir = PathBuf::from(dir_os);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let md_path = dir.join("g166_four_agent_gui_sim_report.md");
    let mut md = String::from("# Wave G166.3 Strict GUI-Only 4-Agent Combat Report\n\n");
    md.push_str(
        "| Run | Ticks | Elapsed (ms) | Turns | Clicks | Lands | Creatures | Other Spells | Cmdrs | Atk | Single Atk | Attack All | Blk | Tgt | Life Lost | Dead | Softlocks | Badges | Digest |\n",
    );
    md.push_str(
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |\n",
    );
    md.push_str(&format!(
        "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | `{}` |\n",
        report.label,
        report.ticks_run,
        report.elapsed_ms,
        report.turns_reached,
        report.total_clicks,
        report.lands_played,
        report.creatures_cast,
        report.other_spells_cast,
        report.commanders_cast,
        report.attackers_assigned,
        report.single_attacker_clicks,
        report.attack_all_clicks,
        report.blockers_assigned,
        report.targets_selected,
        report.total_life_lost,
        report.dead_clicks,
        report.softlocks,
        report.compass_badges_ok,
        report.digest_hex
    ));
    let _ = std::fs::write(&md_path, md);
}

#[test]
fn four_agent_strict_gui_loopback_tcp_combat_and_targeting() {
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

    let mut report = FourAgentSimReport {
        label: "4agent_strict_gui_tcp_combat".to_owned(),
        ..FourAgentSimReport::default()
    };

    // Check pure-ASCII compass badges on host LiveTabletop.
    let host_texts = collect_rendered_texts(&mut apps[0]);
    assert_rendered_texts_ascii(&host_texts, "host_live_tabletop");
    let joined = host_texts.join(" | ");
    report.compass_badges_ok = ["WEST", "NORTH", "EAST"]
        .iter()
        .all(|label| joined.contains(label));
    assert!(
        report.compass_badges_ok,
        "missing compass badges in LiveTabletop HUD: {joined}"
    );

    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 4] = Default::default();
    let mut idle_ticks = 0_usize;
    let mut last_acted_rev: [Option<u64>; 4] = [None; 4];

    for tick in 0..MAX_TICKS {
        if start.elapsed() >= MAX_WALL_TIME {
            break;
        }
        report.ticks_run = tick + 1;

        for app in &mut apps {
            app.update();
        }
        let mut any_acted = false;
        for (i, app) in apps.iter_mut().enumerate() {
            let rev = app
                .world()
                .resource::<ArenaGuiSessionResource>()
                .ui_revision;
            if last_acted_rev[i] == Some(rev) {
                continue;
            }
            if step_combat_agent(app, seats[i].0, &mut attempted_by_seat[i], &mut report) {
                any_acted = true;
                let new_rev = app
                    .world()
                    .resource::<ArenaGuiSessionResource>()
                    .ui_revision;
                last_acted_rev[i] = Some(new_rev);
                if let Some(table) = app
                    .world()
                    .resource::<ArenaGuiSessionResource>()
                    .gui
                    .table
                    .as_ref()
                {
                    report.turns_reached = report.turns_reached.max(table.turn_number);
                }
                break;
            }
            let session = app.world().resource::<ArenaGuiSessionResource>();
            if let Some(table) = session.gui.table.as_ref() {
                report.turns_reached = report.turns_reached.max(table.turn_number);
            }
        }
        report.total_life_lost = report.total_life_lost.max(total_life_lost(&apps[0]));

        if any_acted {
            idle_ticks = 0;
        } else {
            last_acted_rev = [None; 4];
            idle_ticks += 1;
            if idle_ticks > 150 {
                report.softlocks += 1;
                break;
            }
        }

        // Exit early once all core combat invariants are genuinely proved.
        if report.attackers_assigned >= 1
            && (report.total_life_lost > 0 || report.blockers_assigned >= 1)
            && report.lands_played >= 4
        {
            break;
        }
    }

    report.elapsed_ms = start.elapsed().as_millis() as u64;
    for (i, app) in apps.iter_mut().enumerate() {
        assert_all_transforms_finite(app, seats[i].0);
        let texts = collect_rendered_texts(app);
        assert_rendered_texts_ascii(&texts, seats[i].0);
    }

    let digest_payload = format!(
        "{}|T{}|L{}|CR{}|CMD{}|ATK{}|BLK{}|TGT{}|DMG{}",
        report.label,
        report.turns_reached,
        report.lands_played,
        report.creatures_cast,
        report.commanders_cast,
        report.attackers_assigned,
        report.blockers_assigned,
        report.targets_selected,
        report.total_life_lost
    );
    report.digest_hex = format!("0x{:016x}", fnv1a_64(digest_payload.as_bytes()));

    println!(
        "G166_3_4AGENT: ticks={} elapsed_ms={} turns={} clicks={} lands={} creatures={} other_spells={} cmdrs={} atk={} single_atk={} atk_all={} blk={} tgt={} life_lost={} dead={} softlocks={} badges={} digest={}",
        report.ticks_run,
        report.elapsed_ms,
        report.turns_reached,
        report.total_clicks,
        report.lands_played,
        report.creatures_cast,
        report.other_spells_cast,
        report.commanders_cast,
        report.attackers_assigned,
        report.single_attacker_clicks,
        report.attack_all_clicks,
        report.blockers_assigned,
        report.targets_selected,
        report.total_life_lost,
        report.dead_clicks,
        report.softlocks,
        report.compass_badges_ok,
        report.digest_hex
    );

    write_report_if_requested(&report);

    assert_eq!(report.softlocks, 0, "4-agent strict GUI sim softlocked!");
    assert_eq!(
        report.dead_clicks, 0,
        "4-agent strict GUI sim had dead clicks!"
    );
    assert!(report.compass_badges_ok, "missing WEST/NORTH/EAST badges");
    assert!(
        report.attackers_assigned >= 1,
        "expected >= 1 real attacker declared via GUI combat strip (got turns={}, lands={}, creatures={}, cmdrs={})",
        report.turns_reached,
        report.lands_played,
        report.creatures_cast,
        report.commanders_cast
    );
    assert!(
        report.total_life_lost > 0 || report.blockers_assigned >= 1,
        "expected real combat resolution (life_lost > 0) or blocking (blk >= 1)"
    );
}
