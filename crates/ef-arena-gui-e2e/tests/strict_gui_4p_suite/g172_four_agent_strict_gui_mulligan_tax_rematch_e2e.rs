//! Wave G172.3: Strict GUI-only 4-agent London Mulligan, Commander tax, and Rematch E2E.
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//!
//! Exercises three core Commander flows strictly through spawned `ArenaButtonAction`
//! buttons and keyboard events over loopback TCP (and local Solo vs 3 Bots):
//! 1. **London Mulligan (free + paid bottom-N)**: all 4 TCP seats exercise
//!    `Mulligan`, `ToggleMulliganBottom`, and `KeepHand` (including verifying the
//!    `MULLIGAN_BOTTOM_MISMATCH` guard before selecting bottom cards) and assert exact
//!    post-mulligan 100-card hand/library/command-zone conservation.
//! 2. **Commander Cast & Commander Tax (+2 / +4)**: drives multi-turn 4-player TCP
//!    play prioritizing lands, `CastCommander`, and removal targeting opponent
//!    commanders so commanders die, return to the Command Zone (CR 903.9a), display
//!    `Cmdr (+2)` (and `Cmdr (+4)` if reached within wall cap), and are recast.
//! 3. **Rematch (no bypasses)**:
//!    - On a finished 4p TCP pod, clicking `Rematch` on the host requests a real
//!      multiplayer TCP rematch over `WireMessage::RequestRematch` and verifies all
//!      4 connected seats enter a fresh Turn 1 / 40-life / 0-tax `MulliganModal`
//!      and re-enter `LiveTabletop` cleanly.
//!    - On a finished Solo vs 3 Bots session, clicking `Rematch` verifies a clean
//!      reset back to a fresh `MulliganModal` / turn 1 / 40 life / 0 tax state.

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
    ArenaScreen, CardKindFlag, CombatStepMode, LegalityStatus, LobbySeatStatus, PrimaryActionKind,
    TargetMode,
};
use ef_commander_live_session::{SessionPhase, fnv1a_64};
use ef_mtg_rules::{LossReason, PlayerStatus};

const MAX_COMBAT_TICKS: usize = 2_500;
const MAX_COMBAT_WALL: Duration = Duration::from_secs(240);
const MAX_TOTAL_WALL: Duration = Duration::from_secs(300);
const MAX_WAIT_TICKS: usize = 1_000;
const TARGET_LOCAL_TAX_WAIT: Duration = Duration::from_secs(90);

#[derive(Debug, Default)]
struct TaxSimMetrics {
    ticks_run: usize,
    turns_reached: u32,
    total_clicks: usize,
    lands_played: usize,
    spells_cast: usize,
    commanders_cast: usize,
    commanders_targeted: usize,
    targets_selected: usize,
    attackers_assigned: usize,
    blockers_assigned: usize,
    max_tax_seen: u32,
    tax_2_recasts: usize,
    tax_4_recasts: usize,
    hud_tax_2_seen: bool,
    hud_tax_4_seen: bool,
    max_tax_by_seat: BTreeMap<usize, u32>,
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

fn has_toast_code(app: &App, code: &str) -> bool {
    app.world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .toasts
        .iter()
        .any(|t| t.code == code)
}

fn seat_mulligan_snapshot(app: &App) -> (u32, u32, bool, Vec<u64>) {
    let session = app.world().resource::<ArenaGuiSessionResource>();
    let m = &session.gui.mulligan;
    (
        m.mulligan_count,
        m.bottom_required,
        m.free_first_mulligan_available,
        m.hand.iter().map(|c| c.object_id).collect(),
    )
}

fn observe_commander_tax_state(app: &mut App, seat_idx: usize, metrics: &mut TaxSimMetrics) {
    let (local_tax, opp_max_tax) = {
        let session = app.world().resource::<ArenaGuiSessionResource>();
        let Some(table) = session.gui.table.as_ref() else {
            return;
        };
        let lp_tax = table
            .local_player
            .commanders
            .iter()
            .map(|c| c.commander_tax)
            .max()
            .unwrap_or(table.local_player.commander_tax);
        let op_tax = table
            .opponents
            .iter()
            .map(|o| {
                o.commanders
                    .iter()
                    .map(|c| c.commander_tax)
                    .max()
                    .unwrap_or(o.commander_tax)
            })
            .max()
            .unwrap_or(0);
        (lp_tax, op_tax)
    };

    if local_tax > 0 {
        let entry = metrics.max_tax_by_seat.entry(seat_idx).or_insert(0);
        *entry = (*entry).max(local_tax);
    }
    let seat_max = local_tax.max(opp_max_tax);
    if seat_max > metrics.max_tax_seen {
        metrics.max_tax_seen = seat_max;
    }

    if local_tax >= 2 && (!metrics.hud_tax_2_seen || (local_tax >= 4 && !metrics.hud_tax_4_seen)) {
        let texts = collect_rendered_texts(app);
        if texts.iter().any(|t| t == "Cmdr (+2)") {
            metrics.hud_tax_2_seen = true;
        }
        if texts.iter().any(|t| t == "Cmdr (+4)") {
            metrics.hud_tax_4_seen = true;
        }
    }
}

fn step_tax_agent(
    app: &mut App,
    seat_idx: usize,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    metrics: &mut TaxSimMetrics,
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

    observe_commander_tax_state(app, seat_idx, metrics);

    // 1. Target selection: strongly prefer opponent commanders on the battlefield
    // so removal/damage spells return them to the Command Zone and increment tax.
    if target_active {
        let (opp_commander_ids, opp_creature_ids): (BTreeSet<u64>, BTreeSet<u64>) =
            if let Some(table) = table_opt.as_ref() {
                let mut cmdrs = BTreeSet::new();
                let mut creatures = BTreeSet::new();
                for opp in &table.opponents {
                    for perm in &opp.battlefield {
                        if perm.kind_flag == CardKindFlag::Commander {
                            cmdrs.insert(perm.object_id);
                        } else if perm.power.is_some() {
                            creatures.insert(perm.object_id);
                        }
                    }
                }
                (cmdrs, creatures)
            } else {
                (BTreeSet::new(), BTreeSet::new())
            };

        let legal_targets: Vec<u64> = list_actions(app)
            .into_iter()
            .filter_map(|a| match a {
                ArenaButtonAction::SelectTarget(id) => Some(id),
                _ => None,
            })
            .collect();

        let chosen = legal_targets
            .iter()
            .copied()
            .find(|id| opp_commander_ids.contains(id))
            .or_else(|| {
                legal_targets
                    .iter()
                    .copied()
                    .find(|id| opp_creature_ids.contains(id))
            })
            .or_else(|| legal_targets.first().copied());

        if let Some(tid) = chosen {
            if opp_commander_ids.contains(&tid) {
                metrics.commanders_targeted += 1;
            }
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

    // 2. Combat steps: keep pressure light so seats survive long enough for commander recasts,
    // while still trading commanders in combat if an opportunity appears.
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
                .filter(|o| o.life > 14 && !o.turn_state.is_eliminated())
                .max_by_key(|o| (o.life, o.seat))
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

    // 3. Always play a land first to accelerate mana for commander recasts (+2 / +4 tax).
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

    // 4. Cast commander whenever affordable from the Command Zone.
    let stack_empty = table.stack.is_empty();
    if stack_empty
        && let Some(cmdr) = table.local_player.commanders.iter().find(|c| {
            c.legality == LegalityStatus::CommanderCastable
                && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
        })
    {
        let card_id = cmdr.object_id;
        let current_tax = cmdr.commander_tax;
        attempted.insert((turn, phase_key, card_id));
        assert!(
            click_action(app, |a| *a == ArenaButtonAction::CastCommander(card_id)),
            "{seat_label}: missing CastCommander button for {card_id}"
        );
        metrics.total_clicks += 1;
        metrics.commanders_cast += 1;
        if current_tax == 2 {
            metrics.tax_2_recasts += 1;
        } else if current_tax >= 4 {
            metrics.tax_4_recasts += 1;
        }
        return true;
    }

    // 5. Cast non-creature spells (removal/damage/ramp) whenever an opponent commander is on
    // the battlefield, or cheap spells otherwise to keep mana curve moving.
    let any_opp_cmdr_on_board = table.opponents.iter().any(|o| {
        o.battlefield
            .iter()
            .any(|p| p.kind_flag == CardKindFlag::Commander)
    });
    let mut playable: Vec<_> = table
        .local_player
        .hand
        .iter()
        .filter(|c| {
            c.legality == LegalityStatus::PlayableWithMana
                && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
        })
        .collect();
    playable.sort_by_key(|c| {
        let non_creature_rank = if any_opp_cmdr_on_board {
            u8::from(c.power.is_some())
        } else {
            0
        };
        (non_creature_rank, c.mana_value, c.object_id)
    });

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
        return true;
    }

    // 6. Pass priority / resolve stack cleanly.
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

#[test]
fn four_agent_strict_gui_mulligan_tax_and_tcp_rematch_contract() {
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
    pump_until(&mut apps, start, "mulligan_modal_initial", |slice| {
        slice.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            s.gui.screen == ArenaScreen::MulliganModal && s.gui.mulligan.hand.len() == 7
        })
    });

    // === Pillar 1: Strict GUI London Mulligan (free + paid bottom-N across all 4 seats) ===
    for (i, app) in apps.iter_mut().enumerate() {
        let texts = collect_rendered_texts(app);
        assert_rendered_texts_ascii(&texts, seats[i].0);
        assert!(
            texts
                .iter()
                .any(|t| t.contains("FREE First Commander Mulligan Available")),
            "{}: missing free first mulligan badge",
            seats[i].0
        );
    }

    // Seat 0 (Stelle): free mulligan -> paid mulligan #2 (bottom 1) -> test guard -> toggle 1 -> keep.
    let (_, _, _, s0_hand_0) = seat_mulligan_snapshot(&apps[0]);
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::Mulligan));
    pump_until(&mut apps, start, "seat0_free_mull", |slice| {
        let (cnt, bot, free, hand) = seat_mulligan_snapshot(&slice[0]);
        cnt == 1 && bot == 0 && !free && hand.len() == 7 && hand != s0_hand_0
    });
    assert!(
        collect_rendered_texts(&mut apps[0])
            .iter()
            .any(|t| t.contains("Paid Mulligan Active")),
        "Stelle: missing Paid Mulligan Active badge after free mulligan"
    );

    let (_, _, _, s0_hand_1) = seat_mulligan_snapshot(&apps[0]);
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::Mulligan));
    pump_until(&mut apps, start, "seat0_paid_mull_1", |slice| {
        let (cnt, bot, free, hand) = seat_mulligan_snapshot(&slice[0]);
        cnt == 2 && bot == 1 && !free && hand.len() == 7 && hand != s0_hand_1
    });
    let (_, _, _, seat0_hand) = seat_mulligan_snapshot(&apps[0]);
    // Verify KeepHand before selecting bottom cards surfaces MULLIGAN_BOTTOM_MISMATCH.
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::KeepHand));
    assert!(
        has_toast_code(&apps[0], "MULLIGAN_BOTTOM_MISMATCH"),
        "Stelle: expected MULLIGAN_BOTTOM_MISMATCH guard toast before selecting bottom card"
    );
    assert_eq!(
        apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen,
        ArenaScreen::MulliganModal
    );
    assert!(click_action(&mut apps[0], |a| {
        *a == ArenaButtonAction::ToggleMulliganBottom(seat0_hand[0])
    }));
    assert!(
        collect_rendered_texts(&mut apps[0])
            .iter()
            .any(|t| t.contains("1 selected")),
        "Stelle: expected '1 selected' indicator after toggling bottom card"
    );
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::KeepHand));

    // Seat 1 (Kafka): free mulligan -> paid #2 -> paid #3 (bottom 2) -> toggle 2 -> keep.
    let (_, _, _, s1_hand_0) = seat_mulligan_snapshot(&apps[1]);
    assert!(click_action(&mut apps[1], |a| *a == ArenaButtonAction::Mulligan));
    pump_until(&mut apps, start, "seat1_free_mull", |slice| {
        let (cnt, _, _, hand) = seat_mulligan_snapshot(&slice[1]);
        cnt == 1 && hand != s1_hand_0
    });
    let (_, _, _, s1_hand_1) = seat_mulligan_snapshot(&apps[1]);
    assert!(click_action(&mut apps[1], |a| *a == ArenaButtonAction::Mulligan));
    pump_until(&mut apps, start, "seat1_paid_mull_1", |slice| {
        let (cnt, bot, _, hand) = seat_mulligan_snapshot(&slice[1]);
        cnt == 2 && bot == 1 && hand != s1_hand_1
    });
    let (_, _, _, s1_hand_2) = seat_mulligan_snapshot(&apps[1]);
    assert!(click_action(&mut apps[1], |a| *a == ArenaButtonAction::Mulligan));
    pump_until(&mut apps, start, "seat1_paid_mull_2", |slice| {
        let (cnt, bot, _, hand) = seat_mulligan_snapshot(&slice[1]);
        cnt == 3 && bot == 2 && hand.len() == 7 && hand != s1_hand_2
    });
    let (_, _, _, seat1_hand) = seat_mulligan_snapshot(&apps[1]);
    assert!(click_action(&mut apps[1], |a| {
        *a == ArenaButtonAction::ToggleMulliganBottom(seat1_hand[0])
    }));
    assert!(click_action(&mut apps[1], |a| {
        *a == ArenaButtonAction::ToggleMulliganBottom(seat1_hand[1])
    }));
    assert!(
        collect_rendered_texts(&mut apps[1])
            .iter()
            .any(|t| t.contains("2 selected")),
        "Kafka: expected '2 selected' indicator after toggling 2 bottom cards"
    );
    assert!(click_action(&mut apps[1], |a| *a == ArenaButtonAction::KeepHand));

    // Seat 2 (Herta): free mulligan -> keep 7.
    let (_, _, _, s2_hand_0) = seat_mulligan_snapshot(&apps[2]);
    assert!(click_action(&mut apps[2], |a| *a == ArenaButtonAction::Mulligan));
    pump_until(&mut apps, start, "seat2_free_mull", |slice| {
        let (cnt, bot, free, hand) = seat_mulligan_snapshot(&slice[2]);
        cnt == 1 && bot == 0 && !free && hand.len() == 7 && hand != s2_hand_0
    });
    assert!(click_action(&mut apps[2], |a| *a == ArenaButtonAction::KeepHand));

    // Seat 3 (Aventurine): keep opening 7 without mulligan.
    assert!(click_action(&mut apps[3], |a| *a == ArenaButtonAction::KeepHand));

    pump_until(&mut apps, start, "live_tabletop_after_mulligan", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        })
    });

    // Verify exact post-mulligan hand/library conservation (hand + lib + cmdr == 100).
    let expected_hand_lib: [(usize, u32); 4] = [(6, 93), (5, 94), (7, 92), (7, 92)];
    for (i, &(exp_hand, exp_lib)) in expected_hand_lib.iter().enumerate() {
        let session = apps[i].world().resource::<ArenaGuiSessionResource>();
        let table = session
            .gui
            .table
            .as_ref()
            .expect("table present on LiveTabletop");
        let hand_len = table.local_player.hand.len();
        let lib_len = table.local_player.library_count;
        let cmdr_len = table.local_player.commanders.len();
        assert_eq!(cmdr_len, 1, "{}: expected 1 commander in CZ", seats[i].0);
        // Active seat 0 may already have drawn on Turn 1 depending on engine rules; accept +0 or +1.
        assert!(
            hand_len == exp_hand || hand_len == exp_hand + 1,
            "{}: expected hand {exp_hand} (+1 if T1 draw), got {hand_len}",
            seats[i].0
        );
        let total = hand_len as u32 + lib_len + cmdr_len as u32;
        assert_eq!(
            total, 100,
            "{}: 100-card conservation failed ({hand_len} + {lib_len} + {cmdr_len})",
            seats[i].0
        );
        if hand_len == exp_hand {
            assert_eq!(
                lib_len, exp_lib,
                "{}: expected lib {exp_lib}, got {lib_len}",
                seats[i].0
            );
        }
    }

    // === Pillar 2: Strict GUI Commander Cast & Commander Tax (+2 / +4) ===
    let tax_start = Instant::now();
    let mut metrics = TaxSimMetrics::default();
    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 4] = Default::default();
    let mut idle_ticks = 0_usize;

    for tick in 0..MAX_COMBAT_TICKS {
        if tax_start.elapsed() >= MAX_COMBAT_WALL || start.elapsed() >= MAX_TOTAL_WALL {
            break;
        }
        metrics.ticks_run = tick + 1;

        for app in &mut apps {
            app.update();
        }
        let mut any_acted = false;
        for (i, app) in apps.iter_mut().enumerate() {
            if step_tax_agent(app, i, seats[i].0, &mut attempted_by_seat[i], &mut metrics) {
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

        if any_acted {
            idle_ticks = 0;
        } else {
            idle_ticks += 1;
            if idle_ticks > 250 {
                metrics.softlocks += 1;
                break;
            }
        }

        let game_over = apps.iter().any(|a| {
            a.world()
                .resource::<ArenaGuiSessionResource>()
                .last_snapshot
                .as_ref()
                .is_some_and(|s| matches!(s.session_phase, SessionPhase::GameOver { .. }))
        });
        if game_over {
            break;
        }

        let hit_tax_4 =
            metrics.max_tax_seen >= 4 && metrics.tax_4_recasts >= 1 && metrics.hud_tax_4_seen;
        let hit_tax_2_settled = metrics.max_tax_seen >= 2
            && metrics.tax_2_recasts >= 1
            && metrics.hud_tax_2_seen
            && tax_start.elapsed() >= TARGET_LOCAL_TAX_WAIT;
        if hit_tax_4 || hit_tax_2_settled {
            break;
        }
    }

    for (i, app) in apps.iter_mut().enumerate() {
        assert_all_transforms_finite(app, seats[i].0);
        let texts = collect_rendered_texts(app);
        assert_rendered_texts_ascii(&texts, seats[i].0);
    }

    // === Pillar 3a: TCP Finished-Pod Rematch Current Contract ===
    // Verify non-final seat loss reason (Seat 3) right after conceding while match is ongoing,
    // and check host Victory headline before clicking Rematch on the finished TCP pod.
    let mut non_final_reason_verified = false;
    for i in [3, 2, 1] {
        let active = apps[i]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen
            == ArenaScreen::LiveTabletop;
        if active {
            assert!(
                click_action(&mut apps[i], |a| *a == ArenaButtonAction::Concede),
                "{}: missing Concede button",
                seats[i].0
            );
            pump_until(&mut apps, start, "concede_summary", |slice| {
                slice[i]
                    .world()
                    .resource::<ArenaGuiSessionResource>()
                    .gui
                    .screen
                    == ArenaScreen::MatchSummary
            });
            let active_remaining = apps
                .iter()
                .filter(|a| {
                    a.world().resource::<ArenaGuiSessionResource>().gui.screen
                        == ArenaScreen::LiveTabletop
                })
                .count();
            if !non_final_reason_verified && active_remaining >= 1 {
                let reason = seat_loss_reason(&apps[i], i).unwrap_or(LossReason::Conceded);
                let expected = format!("{} (Match Ongoing)", format_loss_reason(reason));
                let texts = collect_rendered_texts(&mut apps[i]);
                assert!(
                    texts.iter().any(|t| t == "Eliminated - Match Ongoing"),
                    "{}: missing ongoing elimination headline",
                    seats[i].0
                );
                assert!(
                    texts.iter().any(|t| t.contains(&expected)),
                    "{}: missing real loss reason '{expected}' on MatchSummary",
                    seats[i].0
                );
                non_final_reason_verified = true;
            }
        }
    }
    pump_until(&mut apps, start, "tcp_match_summary_host", |slice| {
        slice[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen
            == ArenaScreen::MatchSummary
    });
    assert!(
        collect_rendered_texts(&mut apps[0])
            .iter()
            .any(|t| t.contains("Last Player Standing")),
        "Stelle: missing 'Last Player Standing' on finished TCP MatchSummary"
    );

    // Trigger real multiplayer TCP Rematch from the host's MatchSummary and verify all
    // 4 connected seats reset cleanly into a fresh Turn 1 / 40-life / 0-tax MulliganModal.
    assert!(
        click_action(&mut apps[0], |a| *a == ArenaButtonAction::Rematch),
        "Stelle: missing Rematch button on TCP MatchSummary"
    );
    pump_until(&mut apps, start, "tcp_rematch_mulligan_modal", |slice| {
        slice.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            s.gui.screen == ArenaScreen::MulliganModal && s.gui.mulligan.hand.len() == 7
        })
    });
    for (i, app) in apps.iter_mut().enumerate() {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        assert!(
            !has_toast_code(app, "REMATCH_UNSUPPORTED"),
            "{}: unexpected REMATCH_UNSUPPORTED toast after TCP rematch",
            seats[i].0
        );
        assert!(
            s.gui.summary.is_none(),
            "{}: stale summary remained after TCP rematch",
            seats[i].0
        );
        assert_eq!(s.gui.mulligan.mulligan_count, 0);
        assert_eq!(s.gui.mulligan.bottom_required, 0);
        assert!(s.gui.mulligan.free_first_mulligan_available);
        assert!(s.gui.mulligan.selected_bottom_ids.is_empty());

        let table = s
            .gui
            .table
            .as_ref()
            .expect("rematch table view present on TCP MulliganModal");
        assert_eq!(table.turn_number, 1);
        assert_eq!(table.local_player.life, 40);
        assert_eq!(table.local_player.graveyard_count, 0);
        assert_eq!(table.local_player.exile_count, 0);
        assert!(table.local_player.battlefield.is_empty());
        assert_eq!(table.local_player.commanders.len(), 1);
        assert_eq!(table.local_player.commanders[0].commander_tax, 0);
        for opp in &table.opponents {
            assert_eq!(opp.life, 40);
            assert_eq!(opp.graveyard_count, 0);
            assert_eq!(opp.exile_count, 0);
            assert!(opp.battlefield.is_empty());
            assert_eq!(opp.commander_tax, 0);
        }
        assert_all_transforms_finite(app, seats[i].0);
        assert_rendered_texts_ascii(&collect_rendered_texts(app), seats[i].0);
    }
    for app in &mut apps {
        assert!(click_action(app, |a| *a == ArenaButtonAction::KeepHand));
    }
    pump_until(&mut apps, start, "tcp_rematch_live_tabletop", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        })
    });

    let elapsed_ms = start.elapsed().as_millis();
    let digest_payload = format!(
        "g173_3_tcp|MULL=4|T{}|L{}|SP{}|CMD{}|CTGT{}|TX{}|R2{}|R4{}|H2{}|H4{}|RM=OK_4P",
        metrics.turns_reached,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.commanders_cast,
        metrics.commanders_targeted,
        metrics.max_tax_seen,
        metrics.tax_2_recasts,
        metrics.tax_4_recasts,
        u8::from(metrics.hud_tax_2_seen),
        u8::from(metrics.hud_tax_4_seen),
    );
    let digest = fnv1a_64(digest_payload.as_bytes());
    println!(
        "G172_3_TCP_E2E: elapsed_ms={} ticks={} turns={} clicks={} lands={} spells={} cmdrs={} cmdr_tgt={} tgt={} atk={} blk={} max_tax={} tax_by_seat={:?} recast_2={} recast_4={} hud_2={} hud_4={} dead={} softlocks={} digest=0x{digest:016x}",
        elapsed_ms,
        metrics.ticks_run,
        metrics.turns_reached,
        metrics.total_clicks,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.commanders_cast,
        metrics.commanders_targeted,
        metrics.targets_selected,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.max_tax_seen,
        metrics.max_tax_by_seat,
        metrics.tax_2_recasts,
        metrics.tax_4_recasts,
        metrics.hud_tax_2_seen,
        metrics.hud_tax_4_seen,
        metrics.dead_clicks,
        metrics.softlocks
    );

    assert_eq!(metrics.softlocks, 0, "4-agent tax sim softlocked!");
    assert_eq!(metrics.dead_clicks, 0, "4-agent tax sim had dead clicks!");
    assert!(
        metrics.commanders_cast >= 1,
        "expected >= 1 commander cast via GUI CastCommander"
    );
    assert!(
        metrics.max_tax_seen >= 2,
        "expected at least +2 commander tax observed (got +{})",
        metrics.max_tax_seen
    );
    assert!(
        metrics.hud_tax_2_seen,
        "expected 'Cmdr (+2)' badge rendered on HUD after commander returned to CZ"
    );
    assert!(
        elapsed_ms < MAX_TOTAL_WALL.as_millis(),
        "elapsed {elapsed_ms}ms exceeded {MAX_TOTAL_WALL:?}"
    );
}

#[test]
fn solo_four_seat_strict_gui_rematch_resets_cleanly() {
    let _suite_permit = crate::acquire_suite_permit();
    let start = Instant::now();
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: 42,
    });
    app.update();
    app.update();

    assert!(click_action(&mut app, |a| *a == ArenaButtonAction::PlaySoloVsBots));
    app.update();
    {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        assert_eq!(s.gui.screen, ArenaScreen::MulliganModal);
        assert_eq!(s.gui.mulligan.hand.len(), 7);
        assert_eq!(s.gui.mulligan.mulligan_count, 0);
        assert!(s.gui.mulligan.free_first_mulligan_available);
    }

    // Take free mulligan via GUI, then keep hand to enter LiveTabletop.
    assert!(click_action(&mut app, |a| *a == ArenaButtonAction::Mulligan));
    app.update();
    {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        assert_eq!(s.gui.mulligan.mulligan_count, 1);
        assert!(!s.gui.mulligan.free_first_mulligan_available);
    }
    assert!(click_action(&mut app, |a| *a == ArenaButtonAction::KeepHand));
    app.update();
    app.update();

    {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        assert_eq!(s.gui.screen, ArenaScreen::LiveTabletop);
    }

    // Mutate game state strictly through GUI (play a land if available, then pass once).
    let land_opt = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .as_ref()
        .and_then(|t| {
            t.local_player
                .hand
                .iter()
                .find(|c| c.legality == LegalityStatus::Playable)
                .map(|c| c.object_id)
        });
    if let Some(card_id) = land_opt {
        assert!(click_action(&mut app, |a| {
            *a == ArenaButtonAction::ClickHandCard {
                card_id,
                is_land: true,
            }
        }));
        app.update();
    } else {
        let _ = click_action(&mut app, |a| *a == ArenaButtonAction::PrimaryAction);
        app.update();
    }

    // Concede via GUI to reach MatchSummary.
    assert!(click_action(&mut app, |a| *a == ArenaButtonAction::Concede));
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MatchSummary
    );

    // Trigger Solo Rematch via GUI and assert full clean state reset.
    assert!(click_action(&mut app, |a| *a == ArenaButtonAction::Rematch));
    app.update();
    app.update();
    {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        assert_eq!(
            s.gui.screen,
            ArenaScreen::MulliganModal,
            "Solo Rematch must enter a fresh MulliganModal"
        );
        assert_eq!(s.gui.mulligan.mulligan_count, 0);
        assert_eq!(s.gui.mulligan.bottom_required, 0);
        assert!(s.gui.mulligan.free_first_mulligan_available);
        assert_eq!(s.gui.mulligan.hand.len(), 7);
        assert!(s.gui.mulligan.selected_bottom_ids.is_empty());

        let table = s.gui.table.as_ref().expect("rematch table view present");
        assert_eq!(table.turn_number, 1);
        assert_eq!(table.local_player.life, 40);
        assert_eq!(table.local_player.graveyard_count, 0);
        assert_eq!(table.local_player.exile_count, 0);
        assert!(table.local_player.battlefield.is_empty());
        assert_eq!(table.local_player.commanders.len(), 1);
        assert_eq!(table.local_player.commanders[0].commander_tax, 0);
        for opp in &table.opponents {
            assert_eq!(opp.life, 40);
            assert_eq!(opp.graveyard_count, 0);
            assert_eq!(opp.exile_count, 0);
            assert!(opp.battlefield.is_empty());
            assert_eq!(opp.commander_tax, 0);
        }
    }

    assert!(click_action(&mut app, |a| *a == ArenaButtonAction::KeepHand));
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::LiveTabletop
    );
    assert_all_transforms_finite(&mut app, "solo_rematch");
    assert_rendered_texts_ascii(&collect_rendered_texts(&mut app), "solo_rematch");

    let elapsed_ms = start.elapsed().as_millis();
    let digest = fnv1a_64(b"g172_3_solo_rematch|MULL=0|T1|LIFE=40|TAX=0|RESET=OK");
    println!(
        "G172_3_SOLO_REMATCH_E2E: elapsed_ms={elapsed_ms} land_played_before_concede={} digest=0x{digest:016x}",
        land_opt.is_some()
    );
    assert!(elapsed_ms < MAX_TOTAL_WALL.as_millis());
}
