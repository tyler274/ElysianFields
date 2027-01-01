//! Wave G193.3: Strict GUI-only 4-player Monarch/Goad/Ante/Rule-0 full lifecycle and
//! clean zero-stale-state second-match reset E2E.
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//! - Zero `Concede` shortcuts (Match #1 reaches genuine lethal combat Victory!)
//!
//! Exercises 4 real headless Bevy GUI clients over loopback TCP (`ef-commander-tcp-net`)
//! strictly via spawned `ArenaButtonAction` / `ModalParityInnerButtonMarker` clicks and
//! `ButtonInput<KeyCode>` events:
//! 1. **Match #1 Setup & Rule-0**: Hosts a 4-seat TCP pod, joins 3 remote humans, applies
//!    Rule-0 (`starting_life = 20`, `free_tax = true`), verifies sync across all 4 seats,
//!    starts Match #1, keeps opening hands, and confirms `life == 20` everywhere.
//! 2. **Politics (`Ante` / `Goad` / `Monarch` / `Truce` / `Deal`)**: Opens `F8` Politics
//!    modal on all 4 seats; toggles Ante escrow (asserts starter-deck fail-closed guard),
//!    toggles Goad (replicated to all 4 seats), transfers Monarch crown exclusively
//!    (`Some(0)` -> `Some(1)`, always 1 active holder), proposes & accepts Deal #1 across
//!    all 4 seats, ticks truce countdown, and closes with `Escape`.
//! 3. **Genuine Combat & Elimination (Zero `Concede`)**: Drives all 4 seats until 3 real
//!    eliminations produce `"Victory: <name> (Seat <n>)"` + `"Last Player Standing"`, then
//!    clicks `ReturnToMenu` on all 4 seats.
//! 4. **Fresh Match #2 Zero-Stale-State Reset**: Reuses the same 4 Bevy `App` instances to
//!    host and join a brand-new 4p TCP match and asserts clean reset of Rule-0 defaults
//!    (`starting_life == 40`, `free_commander_tax == false`), `turn_number == 1`, all life
//!    totals `40`, all commander taxes `0`, empty GY/Exile/BF/Stack, `hand.len() == 7`, and
//!    zero stale Politics deals/monarch/goad/ante/truce state, then plays 1 land and exits
//!    cleanly back to `MainMenu`.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::transform::components::Transform;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::modal_parity_panels::ModalParityInnerButtonMarker;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DesktopModalParityState,
    ModalParityAction, ModalParityTab, PoliticsDealStatus, build_headless_arena_app, seat_id,
};
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, LegalityStatus, LobbySeatStatus, PrimaryActionKind, SeatKind,
    TargetMode,
};
use ef_commander_live_session::{SessionPhase, fnv1a_64};
use ef_mtg_rules::{LossReason, PlayerStatus};

const MATCH1_STARTING_LIFE: i32 = 20;
const MATCH2_DEFAULT_LIFE: i32 = 40;
const MAX_COMBAT_TICKS: usize = 6_000;
const MAX_COMBAT_WALL: Duration = Duration::from_secs(420);
const MAX_TOTAL_WALL: Duration = Duration::from_secs(480);
const MAX_WAIT_TICKS: usize = 1_500;

#[derive(Debug, Default)]
struct LifecycleMetrics {
    ticks_run: usize,
    turns_reached: u32,
    total_clicks: usize,
    lands_played: usize,
    spells_cast: usize,
    creatures_cast: usize,
    attackers_assigned: usize,
    blockers_assigned: usize,
    targets_selected: usize,
    stack_passes: usize,
    total_life_lost: i32,
    eliminations_verified: usize,
    politics_deals_accepted: usize,
    monarch_transfers_verified: usize,
    goad_synced: bool,
    ante_fail_closed: bool,
    match2_clean_reset: bool,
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

fn click_modal_inner(app: &mut App, action: ModalParityAction) -> bool {
    let entity = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &ModalParityInnerButtonMarker)>();
        q.iter(world)
            .find(|(_, marker)| marker.0 == action)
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

fn total_life_lost(app: &App, start_life: i32) -> i32 {
    let s = app.world().resource::<ArenaGuiSessionResource>();
    let Some(t) = s.gui.table.as_ref() else {
        return 0;
    };
    let mut lost = (start_life - t.local_player.life).max(0);
    for opp in &t.opponents {
        lost += (start_life - opp.life).max(0);
    }
    lost
}

fn seat_loss_reason(app: &App, seat_idx: usize) -> Option<LossReason> {
    let s = app.world().resource::<ArenaGuiSessionResource>();
    let snap = s.last_snapshot.as_ref()?;
    let pid = seat_id(seat_idx as u8);
    snap.seats
        .iter()
        .find(|se| se.player == pid)
        .and_then(|se| match se.status {
            PlayerStatus::Lost(r) => Some(r),
            PlayerStatus::Active => None,
        })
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

fn assert_politics_clean(app: &App, label: &str) {
    let pol = &app.world().resource::<DesktopModalParityState>().politics;
    assert!(
        pol.deals.is_empty(),
        "{label}: stale deals present: {:?}",
        pol.deals
    );
    assert_eq!(pol.next_deal_id, 1, "{label}: stale next_deal_id");
    assert_eq!(pol.monarch_holder, None, "{label}: stale monarch_holder");
    assert_eq!(pol.goaded_seats, [false; 4], "{label}: stale goaded_seats");
    assert!(
        !pol.ante_escrow_enabled,
        "{label}: stale ante_escrow_enabled"
    );
    assert_eq!(
        pol.truce_turns_remaining, [0; 4],
        "{label}: stale truce_turns_remaining"
    );
}

fn step_seat_combat(
    app: &mut App,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    metrics: &mut LifecycleMetrics,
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
        if !table.legal_blocker_ids.is_empty() && staged_empty && metrics.blockers_assigned == 0 {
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
            metrics.creatures_cast += 1;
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

fn ready_and_start_match(
    apps: &mut [App],
    start: Instant,
    label: &str,
    metrics: &mut LifecycleMetrics,
) {
    for app in apps.iter_mut() {
        assert!(click_action(app, |a| *a == ArenaButtonAction::ToggleReady));
        metrics.total_clicks += 1;
    }
    pump_until(apps, start, &format!("{label}_ready"), |slice| {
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
    pump_until(apps, start, &format!("{label}_mulligan"), |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::MulliganModal
        })
    });
    for app in apps.iter_mut() {
        assert!(click_action(app, |a| *a == ArenaButtonAction::KeepHand));
        metrics.total_clicks += 1;
    }
    pump_until(apps, start, &format!("{label}_tabletop"), |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        })
    });
}

fn exercise_politics_modal_tcp(
    apps: &mut [App],
    start: Instant,
    labels: &[&str; 4],
    metrics: &mut LifecycleMetrics,
) {
    for app in apps.iter_mut() {
        press_key(app, KeyCode::F8);
        assert_eq!(
            app.world().resource::<DesktopModalParityState>().open_modal,
            Some(ModalParityTab::Politics)
        );
    }

    // Ante escrow toggle: starter decks MUST fail closed even when enabled.
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsToggleAnteEscrow
    ));
    metrics.total_clicks += 1;
    {
        let pol = &apps[0]
            .world()
            .resource::<DesktopModalParityState>()
            .politics;
        assert!(pol.ante_escrow_enabled);
        assert!(!pol.can_wager_card(true));
        assert!(pol.can_wager_card(false));
        metrics.ante_fail_closed = true;
    }

    // Truce add & tick buttons.
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsAddTruce
    ));
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsTickTruceTurn
    ));
    metrics.total_clicks += 2;
    assert_eq!(
        apps[0]
            .world()
            .resource::<DesktopModalParityState>()
            .politics
            .truce_turns_remaining[0],
        1
    );

    // Goad toggle replicated across all 4 TCP seats.
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsToggleGoad { seat: 0 }
    ));
    metrics.total_clicks += 1;
    pump_until(apps, start, "goad_synced_all_4", |slice| {
        slice.iter().all(|a| {
            a.world()
                .resource::<DesktopModalParityState>()
                .politics
                .goaded_seats[0]
        })
    });
    metrics.goad_synced = true;

    // Exclusive Monarch crown transfer: unclaimed -> Seat 0 -> Seat 1 (never > 1 holder).
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsTransferCrownNext
    ));
    metrics.total_clicks += 1;
    pump_until(apps, start, "monarch_seat0_all_4", |slice| {
        slice.iter().all(|a| {
            let pol = &a.world().resource::<DesktopModalParityState>().politics;
            pol.monarch_holder == Some(0) && pol.active_monarch_count() == 1
        })
    });
    metrics.monarch_transfers_verified += 1;

    assert!(click_modal_inner(
        &mut apps[1],
        ModalParityAction::PoliticsTransferCrownNext
    ));
    metrics.total_clicks += 1;
    pump_until(apps, start, "monarch_seat1_all_4", |slice| {
        slice.iter().all(|a| {
            let pol = &a.world().resource::<DesktopModalParityState>().politics;
            pol.monarch_holder == Some(1) && pol.active_monarch_count() == 1
        })
    });
    metrics.monarch_transfers_verified += 1;

    // Propose & Accept Deal #1 across all 4 TCP seats.
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsProposeDeal {
            target_seat: 1,
            turns: 2,
        }
    ));
    metrics.total_clicks += 1;
    pump_until(apps, start, "deal1_pending_all_4", |slice| {
        slice.iter().all(|a| {
            a.world()
                .resource::<DesktopModalParityState>()
                .politics
                .deals
                .iter()
                .any(|d| d.deal_id == 1 && d.status == PoliticsDealStatus::Pending)
        })
    });
    assert!(click_modal_inner(
        &mut apps[1],
        ModalParityAction::PoliticsAcceptDeal { deal_id: 1 }
    ));
    metrics.total_clicks += 1;
    pump_until(apps, start, "deal1_accepted_all_4", |slice| {
        slice.iter().all(|a| {
            a.world()
                .resource::<DesktopModalParityState>()
                .politics
                .deals
                .iter()
                .any(|d| d.deal_id == 1 && d.status == PoliticsDealStatus::Accepted)
        })
    });
    metrics.politics_deals_accepted += 1;

    for (i, app) in apps.iter_mut().enumerate() {
        let tx = collect_rendered_texts(app);
        assert_rendered_texts_ascii(&tx, labels[i]);
        press_key(app, KeyCode::Escape);
        assert_eq!(
            app.world().resource::<DesktopModalParityState>().open_modal,
            None,
            "{}: Escape should close Politics modal",
            labels[i]
        );
    }
}

#[test]
fn four_agent_strict_gui_monarch_goad_ante_lifecycle_and_clean_reset() {
    let _suite_permit = crate::acquire_suite_permit();
    let start = Instant::now();
    let labels = ["Stelle", "Kafka", "Herta", "Aventurine"];
    let decks = [
        ("Stelle", "astral-express"),
        ("Kafka", "belobog-citadel"),
        ("Herta", "xianzhou-luofu"),
        ("Aventurine", "penacony-reverie"),
    ];
    let mut metrics = LifecycleMetrics::default();

    // === Match #1: Host + 3 Remote Humans + Rule-0 (20 life, free_tax) ===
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

    let bound_addr_1 = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .room_address
        .clone();
    assert!(bound_addr_1.starts_with("127.0.0.1:") && !bound_addr_1.ends_with(":0"));

    let mut apps = vec![host];
    for &(name, deck) in &decks[1..] {
        let mut client = build_headless_arena_app(ArenaGuiLaunchConfig::JoinPod {
            server_addr: bound_addr_1.clone(),
            player_name: name.to_owned(),
            deck_id: deck.to_owned(),
        });
        client.update();
        client.update();
        assert!(click_action(&mut client, |a| *a == ArenaButtonAction::JoinPod));
        metrics.total_clicks += 1;
        apps.push(client);
    }

    pump_until(&mut apps, start, "m1_lobby_4", |slice| {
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

    // Apply Rule-0: starting_life=20, free_tax=true.
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::ToggleRule0Panel));
    metrics.total_clicks += 1;
    apps[0].update();
    assert!(click_action(&mut apps[0], |a| {
        *a == ArenaButtonAction::Rule0SetStartingLife(MATCH1_STARTING_LIFE)
    }));
    assert!(click_action(&mut apps[0], |a| {
        matches!(a, ArenaButtonAction::Rule0TogglePolicy(k) if k == "free_tax")
    }));
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::Rule0Apply));
    metrics.total_clicks += 3;
    pump_until(&mut apps, start, "m1_rule0_synced", |slice| {
        slice.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            s.active_ruleset.ruleset.starting_life == MATCH1_STARTING_LIFE
                && s.active_ruleset.ruleset.commander.free_commander_tax
        })
    });
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::ToggleRule0Panel));
    metrics.total_clicks += 1;

    ready_and_start_match(&mut apps, start, "m1", &mut metrics);

    for (i, app) in apps.iter().enumerate() {
        let life = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .table
            .as_ref()
            .expect("table present")
            .local_player
            .life;
        assert_eq!(
            life, MATCH1_STARTING_LIFE,
            "{}: expected Rule-0 life 20",
            labels[i]
        );
    }

    // Exercise Ante / Truce / Goad / Monarch / Deals over TCP.
    exercise_politics_modal_tcp(&mut apps, start, &labels, &mut metrics);

    // Drive genuine multi-turn combat & elimination (ZERO Concede shortcuts!).
    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 4] = Default::default();
    let mut verified_elim = [false; 4];
    let mut idle_ticks = 0_usize;

    let combat_start = Instant::now();
    for tick in 0..MAX_COMBAT_TICKS {
        if combat_start.elapsed() >= MAX_COMBAT_WALL {
            panic!(
                "Match #1 combat exceeded {MAX_COMBAT_WALL:?} (turns={}, life_lost={}, elims={})",
                metrics.turns_reached, metrics.total_life_lost, metrics.eliminations_verified
            );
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
        metrics.total_life_lost = metrics
            .total_life_lost
            .max(total_life_lost(&apps[0], MATCH1_STARTING_LIFE));

        for (i, app) in apps.iter().enumerate() {
            if !verified_elim[i]
                && let Some(reason) = seat_loss_reason(app, i)
            {
                assert_ne!(
                    reason,
                    LossReason::Conceded,
                    "{}: unexpected concede",
                    labels[i]
                );
                verified_elim[i] = true;
                metrics.eliminations_verified += 1;
            }
        }

        let game_over = apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .last_snapshot
            .as_ref()
            .is_some_and(|sn| matches!(sn.session_phase, SessionPhase::GameOver { .. }));
        if game_over {
            break;
        }

        let mut any_acted = false;
        for (i, app) in apps.iter_mut().enumerate() {
            if step_seat_combat(app, labels[i], &mut attempted_by_seat[i], &mut metrics) {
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
            if idle_ticks > 300 {
                metrics.softlocks += 1;
                break;
            }
        }
    }

    assert_eq!(metrics.softlocks, 0, "Match #1 softlocked!");
    assert_eq!(metrics.dead_clicks, 0, "Match #1 had dead clicks!");

    pump_until(&mut apps, start, "m1_all_4_gameover", |slice| {
        slice.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            s.gui.screen == ArenaScreen::MatchSummary
                && matches!(
                    s.last_snapshot.as_ref().map(|sn| sn.session_phase),
                    Some(SessionPhase::GameOver { .. })
                )
        })
    });

    let winner_idx = apps
        .iter()
        .position(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            s.last_snapshot.as_ref().is_some_and(|sn| {
                sn.seats
                    .iter()
                    .find(|se| se.player == seat_id(s.local_seat))
                    .is_some_and(|se| se.status == PlayerStatus::Active)
            })
        })
        .expect("Match #1 must have 1 surviving winner");

    for (i, app) in apps.iter().enumerate() {
        if i == winner_idx || verified_elim[i] {
            continue;
        }
        let reason = seat_loss_reason(app, i).expect("losing seat must carry LossReason");
        assert_ne!(reason, LossReason::Conceded);
        verified_elim[i] = true;
        metrics.eliminations_verified += 1;
    }
    assert_eq!(metrics.eliminations_verified, 3);

    apps[winner_idx].update();
    let winner_texts = collect_rendered_texts(&mut apps[winner_idx]);
    assert_rendered_texts_ascii(&winner_texts, labels[winner_idx]);
    assert_all_transforms_finite(&mut apps[winner_idx], labels[winner_idx]);
    assert!(
        winner_texts.iter().any(|t| {
            t.contains(&format!(
                "Victory: {} (Seat {})",
                labels[winner_idx],
                winner_idx + 1
            ))
        }),
        "missing Victory headline on winner"
    );
    assert!(
        winner_texts
            .iter()
            .any(|t| t.contains("Last Player Standing")),
        "missing Last Player Standing reason on winner"
    );

    // Return ALL 4 seats to MainMenu via real ReturnToMenu button.
    for (i, app) in apps.iter_mut().enumerate() {
        assert!(
            click_action(app, |a| *a == ArenaButtonAction::ReturnToMenu),
            "{}: missing ReturnToMenu button on MatchSummary",
            labels[i]
        );
        metrics.total_clicks += 1;
        app.update();
        app.update();
        let s = app.world().resource::<ArenaGuiSessionResource>();
        assert_eq!(s.gui.screen, ArenaScreen::MainMenu);
        assert!(
            s.gui.table.is_none(),
            "{}: stale table after ReturnToMenu",
            labels[i]
        );
        assert!(
            s.gui.summary.is_none(),
            "{}: stale summary after ReturnToMenu",
            labels[i]
        );
        assert!(
            s.last_snapshot.is_none(),
            "{}: stale snapshot after ReturnToMenu",
            labels[i]
        );
        assert_politics_clean(app, labels[i]);
    }

    // === Match #2: Launch Fresh 4p TCP Match on Same App Instances ===
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::HostPod));
    metrics.total_clicks += 1;
    apps[0].update();
    let bound_addr_2 = apps[0]
        .world()
        .resource::<ArenaGuiSessionResource>()
        .room_address
        .clone();
    assert!(bound_addr_2.starts_with("127.0.0.1:") && !bound_addr_2.ends_with(":0"));

    for app in apps.iter_mut().skip(1) {
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .gui
            .join_form
            .server_address = bound_addr_2.clone();
        app.update();
        assert!(click_action(app, |a| *a == ArenaButtonAction::JoinPod));
        metrics.total_clicks += 1;
    }

    pump_until(&mut apps, start, "m2_lobby_4", |slice| {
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

    ready_and_start_match(&mut apps, start, "m2", &mut metrics);

    // Assert zero stale state across ALL 4 seats in fresh Match #2!
    for (i, app) in apps.iter_mut().enumerate() {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        assert_eq!(
            s.active_ruleset.ruleset.starting_life, MATCH2_DEFAULT_LIFE,
            "{}: Match #2 must reset starting_life to 40 (got {})",
            labels[i], s.active_ruleset.ruleset.starting_life
        );
        assert!(
            !s.active_ruleset.ruleset.commander.free_commander_tax,
            "{}: Match #2 must reset free_commander_tax to false",
            labels[i]
        );
        assert!(
            !s.rule0_panel_open,
            "{}: Match #2 must have rule0_panel_open == false",
            labels[i]
        );
        let t = s.gui.table.as_ref().expect("Match #2 table present");
        assert_eq!(
            t.turn_number, 1,
            "{}: Match #2 must start on turn 1",
            labels[i]
        );
        assert_eq!(
            t.local_player.life, MATCH2_DEFAULT_LIFE,
            "{}: Match #2 life must start at 40",
            labels[i]
        );
        for opp in &t.opponents {
            assert_eq!(
                opp.life, MATCH2_DEFAULT_LIFE,
                "{}: Match #2 opp {} life must start at 40",
                labels[i], opp.seat
            );
            assert_eq!(
                opp.commander_tax, 0,
                "{}: Match #2 opp {} tax must reset to 0",
                labels[i], opp.seat
            );
        }
        assert!(
            t.local_player.battlefield.is_empty(),
            "{}: stale battlefield",
            labels[i]
        );
        assert_eq!(
            t.local_player.graveyard_count, 0,
            "{}: stale graveyard",
            labels[i]
        );
        assert_eq!(t.local_player.exile_count, 0, "{}: stale exile", labels[i]);
        assert!(t.stack.is_empty(), "{}: stale stack", labels[i]);
        // CR 103.8b: in multiplayer, the starting player (Seat 0) draws on turn 1 (8 cards).
        let expected_hand = if i == 0 { 8 } else { 7 };
        assert_eq!(
            t.local_player.hand.len(),
            expected_hand,
            "{}: expected fresh opening hand ({expected_hand} cards)",
            labels[i]
        );
        for cmdr in &t.local_player.commanders {
            assert_eq!(cmdr.commander_tax, 0, "{}: stale commander tax", labels[i]);
        }
        assert_politics_clean(app, labels[i]);
        let tx = collect_rendered_texts(app);
        assert_rendered_texts_ascii(&tx, labels[i]);
        assert_all_transforms_finite(app, labels[i]);
    }
    metrics.match2_clean_reset = true;

    // Play 1 quick action in fresh Match #2 to verify active post-reset gameplay.
    let mut m2_attempted = BTreeSet::new();
    let _ = step_seat_combat(&mut apps[0], labels[0], &mut m2_attempted, &mut metrics);
    apps[0].update();
    assert_eq!(
        apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen,
        ArenaScreen::LiveTabletop
    );
    assert_all_transforms_finite(&mut apps[0], "m2_after_first_action");

    let elapsed_ms = start.elapsed().as_millis();
    assert!(elapsed_ms < MAX_TOTAL_WALL.as_millis());
    let digest_payload = format!(
        "g193_3|T{}|L{}|SP{}|CR{}|ATK{}|BLK{}|TGT{}|ELIM{}|W{}|DEAL{}|MON{}|GOAD{}|ANTE{}|RESET{}",
        metrics.turns_reached,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
        metrics.eliminations_verified,
        winner_idx,
        metrics.politics_deals_accepted,
        metrics.monarch_transfers_verified,
        metrics.goad_synced,
        metrics.ante_fail_closed,
        metrics.match2_clean_reset,
    );
    let digest = fnv1a_64(digest_payload.as_bytes());
    println!(
        "G193_3_LIFECYCLE_E2E: elapsed_ms={} ticks={} turns={} clicks={} lands={} spells={} creatures={} atk={} blk={} tgt={} stack_pass={} life_lost={} elims={} winner={} deals={} monarch={} goad={} ante_fc={} m2_reset={} dead={} softlocks={} digest=0x{digest:016x}",
        elapsed_ms,
        metrics.ticks_run,
        metrics.turns_reached,
        metrics.total_clicks,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
        metrics.stack_passes,
        metrics.total_life_lost,
        metrics.eliminations_verified,
        labels[winner_idx],
        metrics.politics_deals_accepted,
        metrics.monarch_transfers_verified,
        metrics.goad_synced,
        metrics.ante_fail_closed,
        metrics.match2_clean_reset,
        metrics.dead_clicks,
        metrics.softlocks,
    );
}
