//! Wave G203.3: Strict GUI-only 4-player Politics deals, truce expiration,
//! goad/monarch replication, live combat betrayal, commander damage HUD tracking,
//! zero-drift cross-seat life sync, and clean exit E2E.
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//!
//! Exercises 4 real headless Bevy GUI clients over loopback TCP (`ef-commander-tcp-net`):
//! 1. **`[F8]` Politics Deal / Truce / Goad / Monarch Relay**:
//!    - Deal #1: Seat 0 proposes 2-turn truce to Seat 1; verifies only Seat 1 sees
//!      `Accept Deal` / `Reject Deal`; Seat 1 accepts; verifies `Accepted` and
//!      `truce_turns_remaining` `[2, 2, 0, 0]` across all 4 TCP seats.
//!    - Deal #2: Seat 2 proposes 2-turn truce to Seat 3; Seat 3 rejects; verifies
//!      `Rejected` and Seat 2/3 truce stays `0` across all 4 TCP seats.
//!    - Ticks truce turn countdown twice (`2 -> 1 -> 0`) verifying auto-expiry.
//!    - Replicates Goad on Seat 0 and exclusive Monarch crown transfer
//!      (`None -> Some(0) -> Some(1)`, always `active_monarch_count() == 1`).
//! 2. **Live Combat, Commander Damage HUD, & Zero-Drift Cross-Seat Life Sync**:
//!    - Drives lands, commanders (`LegalityStatus::CommanderCastable`), creatures,
//!      post-truce betrayal attacks against Seat 1 when available, and stack passes.
//!    - Asserts bounded-convergence cross-seat life AND commander-damage HUD parity
//!      across all 4 TCP seats (`life_sync_drifts == 0`).
//! 3. **Persistence & Clean Exit**: Verifies Deals #1/#2, Goad, and Monarch persisted
//!    identically across all 4 TCP seats post-combat, checks pure-ASCII text and
//!    finite transforms, then concedes Seat 0 -> `"Eliminated - Match Ongoing"` ->
//!    `ReturnToMenu` -> `MainMenu`.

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
    ModalParityAction, ModalParityTab, PoliticsDealStatus, build_headless_arena_app,
    format_loss_reason, seat_id,
};
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, LegalityStatus, LobbySeatStatus, PrimaryActionKind, SeatKind,
    TargetMode,
};
use ef_commander_live_session::fnv1a_64;
use ef_mtg_rules::{LossReason, PlayerStatus};

const MAX_COMBAT_TICKS: usize = 6_000;
const MAX_COMBAT_WALL: Duration = Duration::from_secs(420);
const MAX_TOTAL_WALL: Duration = Duration::from_secs(480);
const MAX_WAIT_TICKS: usize = 3_000;
const MAX_SYNC_TICKS: usize = 200;

#[derive(Debug, Default)]
struct PoliticsSyncMetrics {
    ticks_run: usize,
    turns_reached: u32,
    total_clicks: usize,
    deals_accepted: usize,
    deals_rejected: usize,
    truce_ticks: usize,
    goad_synced: bool,
    monarch_transfers: usize,
    lands_played: usize,
    spells_cast: usize,
    commanders_cast: usize,
    attackers_assigned: usize,
    betrayal_attacks: usize,
    targets_selected: usize,
    stack_passes: usize,
    total_life_lost: i32,
    cmdr_dmg_max: u16,
    life_sync_checks: usize,
    life_sync_retries: usize,
    life_sync_drifts: usize,
    cmdr_dmg_sync_checks: usize,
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

fn click_modal_inner(app: &mut App, target: ModalParityAction) -> bool {
    let entity = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &ModalParityInnerButtonMarker)>();
        q.iter(world)
            .find(|(_, marker)| marker.0 == target)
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

fn has_modal_inner(app: &mut App, target: ModalParityAction) -> bool {
    let world = app.world_mut();
    let mut q = world.query::<&ModalParityInnerButtonMarker>();
    q.iter(world).any(|m| m.0 == target)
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

fn total_cmdr_dmg(app: &App) -> u16 {
    let s = app.world().resource::<ArenaGuiSessionResource>();
    let Some(t) = s.gui.table.as_ref() else {
        return 0;
    };
    let mut total: u16 = t
        .local_player
        .commander_damage_taken
        .values()
        .copied()
        .sum();
    for opp in &t.opponents {
        total = total.saturating_add(opp.commander_damage_taken.values().copied().sum());
    }
    total
}

fn cross_seat_life_and_cmdr_dmg_mismatch(apps: &[App], labels: &[&str; 4]) -> Option<String> {
    let mut auth_lives: BTreeMap<u8, i32> = BTreeMap::new();
    let mut auth_cmdr_dmg: BTreeMap<u8, BTreeMap<u8, u16>> = BTreeMap::new();
    for (i, app) in apps.iter().enumerate() {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        if s.gui.screen != ArenaScreen::LiveTabletop {
            continue;
        }
        if let Some(t) = s.gui.table.as_ref() {
            auth_lives.insert(i as u8, t.local_player.life);
            auth_cmdr_dmg.insert(i as u8, t.local_player.commander_damage_taken.clone());
        }
    }
    for (i, app) in apps.iter().enumerate() {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        if s.gui.screen != ArenaScreen::LiveTabletop {
            continue;
        }
        if let Some(t) = s.gui.table.as_ref() {
            for opp in &t.opponents {
                if let Some(&auth) = auth_lives.get(&opp.seat)
                    && opp.life != auth
                {
                    return Some(format!(
                        "{}: opp seat {} life mismatch (hud={} vs local={auth})",
                        labels[i], opp.seat, opp.life
                    ));
                }
                if let Some(auth_map) = auth_cmdr_dmg.get(&opp.seat)
                    && opp.commander_damage_taken != *auth_map
                {
                    return Some(format!(
                        "{}: opp seat {} cmdr_dmg mismatch (hud={:?} vs local={auth_map:?})",
                        labels[i], opp.seat, opp.commander_damage_taken
                    ));
                }
            }
        }
    }
    None
}

fn verify_cross_seat_hud_convergence(
    apps: &mut [App],
    labels: &[&str; 4],
    start: Instant,
    metrics: &mut PoliticsSyncMetrics,
) {
    metrics.life_sync_checks += 1;
    let had_cmdr_dmg = apps.iter().any(|a| total_cmdr_dmg(a) > 0);
    if had_cmdr_dmg {
        metrics.cmdr_dmg_sync_checks += 1;
    }
    let Some(mut last_err) = cross_seat_life_and_cmdr_dmg_mismatch(apps, labels) else {
        return;
    };
    metrics.life_sync_retries += 1;
    for tick in 0..MAX_SYNC_TICKS {
        if start.elapsed() >= MAX_TOTAL_WALL {
            break;
        }
        for app in apps.iter_mut() {
            app.update();
        }
        match cross_seat_life_and_cmdr_dmg_mismatch(apps, labels) {
            None => return,
            Some(msg) => last_err = msg,
        }
        if tick % 8 == 7 {
            std::thread::sleep(Duration::from_millis(1));
        } else {
            std::thread::yield_now();
        }
    }
    metrics.life_sync_drifts += 1;
    panic!("{last_err}");
}

fn exercise_politics_deals_truce_and_crown(
    apps: &mut [App],
    start: Instant,
    labels: &[&str; 4],
    metrics: &mut PoliticsSyncMetrics,
) {
    for app in apps.iter_mut() {
        press_key(app, KeyCode::F8);
        assert_eq!(
            app.world().resource::<DesktopModalParityState>().open_modal,
            Some(ModalParityTab::Politics)
        );
    }

    // Deal #1: Seat 0 proposes 2-turn truce to Seat 1 -> Seat 1 ACCEPTS.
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

    // Only Seat 1 (target) sees Accept/Reject controls for Deal #1.
    assert!(has_modal_inner(
        &mut apps[1],
        ModalParityAction::PoliticsAcceptDeal { deal_id: 1 }
    ));
    assert!(has_modal_inner(
        &mut apps[1],
        ModalParityAction::PoliticsRejectDeal { deal_id: 1 }
    ));
    for seat in [0_usize, 2, 3] {
        assert!(
            !has_modal_inner(
                &mut apps[seat],
                ModalParityAction::PoliticsAcceptDeal { deal_id: 1 }
            ),
            "{}: non-target seat must not see Accept Deal for Deal #1",
            labels[seat]
        );
    }

    assert!(click_modal_inner(
        &mut apps[1],
        ModalParityAction::PoliticsAcceptDeal { deal_id: 1 }
    ));
    metrics.total_clicks += 1;
    pump_until(apps, start, "deal1_accepted_all_4", |slice| {
        slice.iter().all(|a| {
            let pol = &a.world().resource::<DesktopModalParityState>().politics;
            pol.deals
                .iter()
                .any(|d| d.deal_id == 1 && d.status == PoliticsDealStatus::Accepted)
                && pol.truce_turns_remaining == [2, 2, 0, 0]
        })
    });
    metrics.deals_accepted += 1;

    // Deal #2: Seat 2 proposes 2-turn truce to Seat 3 -> Seat 3 REJECTS.
    assert!(click_modal_inner(
        &mut apps[2],
        ModalParityAction::PoliticsProposeDeal {
            target_seat: 3,
            turns: 2,
        }
    ));
    metrics.total_clicks += 1;
    pump_until(apps, start, "deal2_pending_all_4", |slice| {
        slice.iter().all(|a| {
            a.world()
                .resource::<DesktopModalParityState>()
                .politics
                .deals
                .iter()
                .any(|d| d.deal_id == 2 && d.status == PoliticsDealStatus::Pending)
        })
    });
    assert!(click_modal_inner(
        &mut apps[3],
        ModalParityAction::PoliticsRejectDeal { deal_id: 2 }
    ));
    metrics.total_clicks += 1;
    pump_until(apps, start, "deal2_rejected_all_4", |slice| {
        slice.iter().all(|a| {
            let pol = &a.world().resource::<DesktopModalParityState>().politics;
            pol.deals
                .iter()
                .any(|d| d.deal_id == 2 && d.status == PoliticsDealStatus::Rejected)
                && pol.truce_turns_remaining[2] == 0
                && pol.truce_turns_remaining[3] == 0
        })
    });
    metrics.deals_rejected += 1;

    // Tick truce countdown on Seat 0 twice (2 -> 1 -> 0) verifying auto-expiry.
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsTickTruceTurn
    ));
    metrics.total_clicks += 1;
    metrics.truce_ticks += 1;
    assert_eq!(
        apps[0]
            .world()
            .resource::<DesktopModalParityState>()
            .politics
            .truce_turns_remaining,
        [1, 1, 0, 0]
    );
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsTickTruceTurn
    ));
    metrics.total_clicks += 1;
    metrics.truce_ticks += 1;
    assert_eq!(
        apps[0]
            .world()
            .resource::<DesktopModalParityState>()
            .politics
            .truce_turns_remaining,
        [0, 0, 0, 0]
    );

    // Goad on Seat 0 replicated across all 4 TCP seats (modal button targets seat 0).
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsToggleGoad { seat: 0 }
    ));
    metrics.total_clicks += 1;
    pump_until(apps, start, "goad_seat0_all_4", |slice| {
        slice.iter().all(|a| {
            a.world()
                .resource::<DesktopModalParityState>()
                .politics
                .goaded_seats[0]
        })
    });
    metrics.goad_synced = true;

    // Exclusive Monarch crown transfer: None -> Some(0) -> Some(1).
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
    metrics.monarch_transfers += 1;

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
    metrics.monarch_transfers += 1;

    for (i, app) in apps.iter_mut().enumerate() {
        let tx = collect_rendered_texts(app);
        assert_rendered_texts_ascii(&tx, labels[i]);
        press_key(app, KeyCode::Escape);
        assert_eq!(
            app.world().resource::<DesktopModalParityState>().open_modal,
            None,
            "{}: Escape did not close Politics modal",
            labels[i]
        );
    }
}

fn step_seat_politics_combat(
    app: &mut App,
    seat_idx: usize,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    metrics: &mut PoliticsSyncMetrics,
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
            // After Deal #1 truce expires, Seat 0 betrays Seat 1 if Seat 1 is still alive.
            let defender_opt = if seat_idx == 0
                && table
                    .opponents
                    .iter()
                    .any(|o| o.seat == 1 && o.life > 0 && !o.turn_state.is_eliminated())
            {
                Some(1_u8)
            } else {
                table
                    .opponents
                    .iter()
                    .filter(|o| o.life > 0 && !o.turn_state.is_eliminated())
                    .min_by_key(|o| o.life)
                    .map(|o| o.seat)
            };
            if let Some(defender_seat) = defender_opt {
                if click_action(app, |a| {
                    *a == ArenaButtonAction::AttackAllTarget(defender_seat)
                }) {
                    let count = table.legal_attacker_ids.len();
                    metrics.total_clicks += 1;
                    metrics.attackers_assigned += count;
                    if seat_idx == 0 && defender_seat == 1 {
                        metrics.betrayal_attacks += count;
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
                        if seat_idx == 0 && defender_seat == 1 {
                            metrics.betrayal_attacks += 1;
                        }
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

    // Prioritize casting commanders so commander damage HUD tracking activates live.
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

    // Cast affordable spells (creatures first) to keep boards active.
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
fn four_agent_strict_gui_politics_deal_betrayal_and_life_sync() {
    let _suite_permit = crate::acquire_suite_permit();
    let start = Instant::now();
    let labels = ["Stelle", "Kafka", "Herta", "Aventurine"];
    let decks = [
        ("Stelle", "astral-express"),
        ("Kafka", "penacony-reverie"),
        ("Herta", "xianzhou-luofu"),
        ("Aventurine", "belobog-citadel"),
    ];
    let mut metrics = PoliticsSyncMetrics::default();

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

    // Phase 1: [F8] Politics Deal #1 (accepted) / Deal #2 (rejected) / truce expiry / goad / crown.
    exercise_politics_deals_truce_and_crown(&mut apps, start, &labels, &mut metrics);

    // Phase 2: Live combat, post-truce betrayal, commander damage HUD, and cross-seat life sync.
    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 4] = Default::default();
    let mut idle_ticks = 0_usize;
    let mut checked_after_damage = false;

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
        metrics.total_life_lost = metrics.total_life_lost.max(total_life_lost(&apps[0]));
        metrics.cmdr_dmg_max = metrics.cmdr_dmg_max.max(total_cmdr_dmg(&apps[0]));

        if tick % 150 == 0 || (!checked_after_damage && metrics.total_life_lost > 0) {
            verify_cross_seat_hud_convergence(&mut apps, &labels, start, &mut metrics);
            if metrics.total_life_lost > 0 {
                checked_after_damage = true;
            }
        }

        let mut any_acted = false;
        for (i, app) in apps.iter_mut().enumerate() {
            if step_seat_politics_combat(app, i, labels[i], &mut attempted_by_seat[i], &mut metrics)
            {
                any_acted = true;
                break;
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

        if metrics.commanders_cast >= 1
            && metrics.attackers_assigned >= 1
            && metrics.total_life_lost > 0
            && metrics.cmdr_dmg_max > 0
        {
            break;
        }
        if metrics.turns_reached >= 40 {
            break;
        }
    }

    // Final cross-seat convergence check after combat.
    verify_cross_seat_hud_convergence(&mut apps, &labels, start, &mut metrics);

    assert_eq!(metrics.softlocks, 0, "G203.3 sim softlocked");
    assert_eq!(metrics.dead_clicks, 0, "G203.3 sim had dead clicks");
    assert_eq!(
        metrics.life_sync_drifts, 0,
        "cross-seat life/cmdr_dmg drift"
    );
    assert_eq!(metrics.deals_accepted, 1);
    assert_eq!(metrics.deals_rejected, 1);
    assert_eq!(metrics.truce_ticks, 2);
    assert!(metrics.goad_synced);
    assert_eq!(metrics.monarch_transfers, 2);
    assert!(
        metrics.total_life_lost > 0,
        "expected positive combat life loss (got {})",
        metrics.total_life_lost
    );
    assert!(
        metrics.commanders_cast >= 1,
        "expected >= 1 commander cast (got {})",
        metrics.commanders_cast
    );

    // Phase 3: Confirm Politics state persisted identically across all 4 TCP seats post-combat.
    for (i, app) in apps.iter_mut().enumerate() {
        let pol = &app.world().resource::<DesktopModalParityState>().politics;
        assert!(
            pol.deals
                .iter()
                .any(|d| d.deal_id == 1 && d.status == PoliticsDealStatus::Accepted),
            "{}: Deal #1 did not persist",
            labels[i]
        );
        assert!(
            pol.deals
                .iter()
                .any(|d| d.deal_id == 2 && d.status == PoliticsDealStatus::Rejected),
            "{}: Deal #2 did not persist",
            labels[i]
        );
        assert!(pol.goaded_seats[0], "{}: goad did not persist", labels[i]);
        assert_eq!(
            pol.monarch_holder,
            Some(1),
            "{}: monarch did not persist",
            labels[i]
        );
        assert_eq!(pol.active_monarch_count(), 1);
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
        "g203_3|T{}|DA{}|DR{}|TT{}|G{}|M{}|L{}|SP{}|CMD{}|ATK{}|BET{}|LOSS{}|CDMG{}|SYNC{}|RET{}|DRIFT{}|CSYNC{}|MENU:MainMenu",
        metrics.turns_reached,
        metrics.deals_accepted,
        metrics.deals_rejected,
        metrics.truce_ticks,
        u8::from(metrics.goad_synced),
        metrics.monarch_transfers,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.commanders_cast,
        metrics.attackers_assigned,
        metrics.betrayal_attacks,
        metrics.total_life_lost,
        metrics.cmdr_dmg_max,
        metrics.life_sync_checks,
        metrics.life_sync_retries,
        metrics.life_sync_drifts,
        metrics.cmdr_dmg_sync_checks,
    );
    let digest = fnv1a_64(digest_payload.as_bytes());
    println!(
        "G203_3_POLITICS_SYNC_E2E: elapsed_ms={} ticks={} turns={} clicks={} deals_acc={} deals_rej={} truce_ticks={} goad={} monarch={} lands={} spells={} cmdrs={} atk={} betrayal={} life_lost={} cmdr_dmg={} sync_chk={} sync_retry={} drifts={} cmdr_sync={} tgt={} stack_pass={} dead={} softlocks={} digest=0x{digest:016x}",
        elapsed_ms,
        metrics.ticks_run,
        metrics.turns_reached,
        metrics.total_clicks,
        metrics.deals_accepted,
        metrics.deals_rejected,
        metrics.truce_ticks,
        metrics.goad_synced,
        metrics.monarch_transfers,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.commanders_cast,
        metrics.attackers_assigned,
        metrics.betrayal_attacks,
        metrics.total_life_lost,
        metrics.cmdr_dmg_max,
        metrics.life_sync_checks,
        metrics.life_sync_retries,
        metrics.life_sync_drifts,
        metrics.cmdr_dmg_sync_checks,
        metrics.targets_selected,
        metrics.stack_passes,
        metrics.dead_clicks,
        metrics.softlocks,
    );
}
