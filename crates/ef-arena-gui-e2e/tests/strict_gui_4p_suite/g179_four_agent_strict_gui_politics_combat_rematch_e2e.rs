//! Wave G179.1: Strict GUI-only 4-agent full-cycle E2E (Politics, Combat/Stack & TCP Rematch).
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//!
//! Drives 4 real headless Bevy GUI clients over loopback TCP (`ef-commander-tcp-net`)
//! through one continuous two-match lifecycle:
//! 1. **Lobby -> Mulligan -> Live Tabletop**: Host + 3 TCP clients ready up, start Match 1,
//!    keep opening hands, and verify Turn 1 / 40 life / 0 commander tax on all 4 seats.
//! 2. **Cross-seat TCP Politics (`[F8]`)**: Seat 0 proposes Deal #1 to Seat 1 (accepted,
//!    truce active across all 4 seats); Seat 2 proposes Deal #2 to Seat 3 (rejected,
//!    observed across all 4 seats); goad, Monarch crown transfer, and ante escrow toggle.
//! 3. **Multi-turn Combat, Stack Priority & Match 1 Completion**: land drops, spells,
//!    creature casts, attacker/blocker declarations, non-empty stack priority passes, and
//!    Match 1 completion (verifying cross-seat HUD life consistency and ongoing loss reason).
//! 4. **Real 4-player TCP Rematch & Clean Politics Reset**: host clicks `Rematch`, all 4
//!    seats enter Match 2 (Turn 1, 40 life, 0 commander tax, fresh `MulliganModal` ->
//!    `LiveTabletop`), verify zero stale Match 1 deals/truce/goad/crown/ante leak into
//!    Match 2, and confirm a fresh Match 2 Deal #1 relays cleanly over TCP.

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
    ArenaScreen, CombatStepMode, LegalityStatus, LobbySeatStatus, PrimaryActionKind, TargetMode,
};
use ef_commander_live_session::{SessionPhase, fnv1a_64};
use ef_mtg_rules::{LossReason, PlayerStatus};

const MAX_COMBAT_TICKS: usize = 2_500;
const MAX_COMBAT_WALL: Duration = Duration::from_secs(240);
const MAX_TOTAL_WALL: Duration = Duration::from_secs(300);
const MAX_WAIT_TICKS: usize = 1_000;

#[derive(Debug, Default)]
struct FullCycleMetrics {
    politics_modal_opens: usize,
    politics_actions_clicked: usize,
    deals_proposed: usize,
    deals_accepted: usize,
    deals_rejected: usize,
    match2_deals_proposed: usize,
    ticks_run: usize,
    turns_reached: u32,
    total_clicks: usize,
    lands_played: usize,
    spells_cast: usize,
    creatures_cast: usize,
    attackers_assigned: usize,
    blockers_assigned: usize,
    targets_selected: usize,
    non_empty_stack_passes: usize,
    stack_depth_max: usize,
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

fn has_modal_inner(app: &mut App, action: ModalParityAction) -> bool {
    let world = app.world_mut();
    let mut q = world.query::<&ModalParityInnerButtonMarker>();
    q.iter(world).any(|m| m.0 == action)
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

fn has_toast_code(app: &App, code: &str) -> bool {
    app.world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .toasts
        .iter()
        .any(|t| t.code == code)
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

fn assert_fresh_table_state(app: &App, label: &str) {
    let session = app.world().resource::<ArenaGuiSessionResource>();
    let table = session
        .gui
        .table
        .as_ref()
        .unwrap_or_else(|| panic!("{label}: table view missing"));
    assert_eq!(table.turn_number, 1, "{label}: expected Turn 1");
    assert_eq!(table.local_player.life, 40, "{label}: expected 40 life");
    assert_eq!(table.local_player.graveyard_count, 0);
    assert_eq!(table.local_player.exile_count, 0);
    assert!(table.local_player.battlefield.is_empty());
    assert_eq!(table.local_player.commanders.len(), 1);
    assert_eq!(table.local_player.commanders[0].commander_tax, 0);
    for opp in &table.opponents {
        assert_eq!(opp.life, 40, "{label}: opp {} expected 40 life", opp.seat);
        assert_eq!(opp.graveyard_count, 0);
        assert_eq!(opp.exile_count, 0);
        assert!(opp.battlefield.is_empty());
        assert_eq!(opp.commander_tax, 0);
    }
}

fn assert_politics_state_reset(app: &App, label: &str) {
    let pol = &app.world().resource::<DesktopModalParityState>().politics;
    assert!(
        pol.deals.is_empty(),
        "{label}: Match 1 deals leaked into Match 2: {:?}",
        pol.deals
    );
    assert_eq!(
        pol.next_deal_id, 1,
        "{label}: expected next_deal_id reset to 1, got {}",
        pol.next_deal_id
    );
    assert_eq!(
        pol.truce_turns_remaining, [0; 4],
        "{label}: stale truce_turns_remaining leaked into Match 2"
    );
    assert_eq!(
        pol.goaded_seats, [false; 4],
        "{label}: stale goaded_seats leaked into Match 2"
    );
    assert_eq!(
        pol.monarch_holder, None,
        "{label}: stale monarch_holder leaked into Match 2"
    );
    assert!(
        !pol.ante_escrow_enabled,
        "{label}: stale ante_escrow_enabled leaked into Match 2"
    );
    assert!(
        pol.pending_outbound.is_empty(),
        "{label}: stale pending_outbound leaked into Match 2"
    );
}

fn assert_cross_seat_hud_life_consistency(apps: &[App], seat_labels: &[(&str, &str); 4]) {
    let mut local_lives: BTreeMap<u8, i32> = BTreeMap::new();
    for (i, app) in apps.iter().enumerate() {
        let table = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .table
            .as_ref()
            .expect("table present on LiveTabletop");
        assert_eq!(
            table.local_player.seat, i as u8,
            "{}: mismatched local seat index",
            seat_labels[i].0
        );
        local_lives.insert(table.local_player.seat, table.local_player.life);
    }
    let expected_sum: i32 = local_lives.values().sum();
    for (i, app) in apps.iter().enumerate() {
        let table = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .table
            .as_ref()
            .expect("table present on LiveTabletop");
        let mut seen_sum = table.local_player.life;
        for opp in &table.opponents {
            let auth_life = *local_lives
                .get(&opp.seat)
                .expect("opponent seat present in local_lives");
            assert_eq!(
                opp.life, auth_life,
                "{}: opponent seat {} life mismatch (hud={} vs local={auth_life})",
                seat_labels[i].0, opp.seat, opp.life
            );
            seen_sum += opp.life;
        }
        assert_eq!(
            seen_sum, expected_sum,
            "{}: total table life sum mismatch ({seen_sum} vs {expected_sum})",
            seat_labels[i].0
        );
    }
}

fn run_match1_politics(
    apps: &mut [App],
    start: Instant,
    seats: &[(&str, &str); 4],
    metrics: &mut FullCycleMetrics,
) {
    for (i, app) in apps.iter_mut().enumerate() {
        press_key(app, KeyCode::F8);
        assert_eq!(
            app.world().resource::<DesktopModalParityState>().open_modal,
            Some(ModalParityTab::Politics),
            "{}: F8 did not open Politics modal",
            seats[i].0
        );
        metrics.politics_modal_opens += 1;
    }

    // Deal #1: Seat 0 proposes 2-turn truce to Seat 1 -> Seat 1 ACCEPTS.
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsProposeDeal {
            target_seat: 1,
            turns: 2,
        }
    ));
    metrics.politics_actions_clicked += 1;
    metrics.deals_proposed += 1;
    pump_until(apps, start, "m1_deal_1_pending_all_4", |slice| {
        slice.iter().all(|a| {
            a.world()
                .resource::<DesktopModalParityState>()
                .politics
                .deals
                .iter()
                .any(|d| {
                    d.deal_id == 1
                        && d.from_seat == 0
                        && d.target_seat == 1
                        && d.status == PoliticsDealStatus::Pending
                })
        })
    });
    assert!(has_modal_inner(
        &mut apps[1],
        ModalParityAction::PoliticsAcceptDeal { deal_id: 1 }
    ));
    for idx in [0, 2, 3] {
        assert!(!has_modal_inner(
            &mut apps[idx],
            ModalParityAction::PoliticsAcceptDeal { deal_id: 1 }
        ));
    }
    assert!(click_modal_inner(
        &mut apps[1],
        ModalParityAction::PoliticsAcceptDeal { deal_id: 1 }
    ));
    metrics.politics_actions_clicked += 1;
    metrics.deals_accepted += 1;
    pump_until(apps, start, "m1_deal_1_accepted_all_4", |slice| {
        slice.iter().all(|a| {
            let pol = &a.world().resource::<DesktopModalParityState>().politics;
            pol.deals
                .iter()
                .any(|d| d.deal_id == 1 && d.status == PoliticsDealStatus::Accepted)
                && pol.truce_turns_remaining[0] == 2
                && pol.truce_turns_remaining[1] == 2
        })
    });
    assert!(
        collect_rendered_texts(&mut apps[0])
            .iter()
            .any(|t| t.contains("Deal #1: P1->P2 (2t) [Accepted]")),
        "Stelle: missing accepted Deal #1 label"
    );

    // Deal #2: Seat 2 proposes 2-turn truce to Seat 3 -> Seat 3 REJECTS.
    assert!(click_modal_inner(
        &mut apps[2],
        ModalParityAction::PoliticsProposeDeal {
            target_seat: 3,
            turns: 2,
        }
    ));
    metrics.politics_actions_clicked += 1;
    metrics.deals_proposed += 1;
    pump_until(apps, start, "m1_deal_2_pending_all_4", |slice| {
        slice.iter().all(|a| {
            a.world()
                .resource::<DesktopModalParityState>()
                .politics
                .deals
                .iter()
                .any(|d| {
                    d.deal_id == 2
                        && d.from_seat == 2
                        && d.target_seat == 3
                        && d.status == PoliticsDealStatus::Pending
                })
        })
    });
    assert!(has_modal_inner(
        &mut apps[3],
        ModalParityAction::PoliticsRejectDeal { deal_id: 2 }
    ));
    for idx in [0, 1, 2] {
        assert!(!has_modal_inner(
            &mut apps[idx],
            ModalParityAction::PoliticsRejectDeal { deal_id: 2 }
        ));
    }
    assert!(click_modal_inner(
        &mut apps[3],
        ModalParityAction::PoliticsRejectDeal { deal_id: 2 }
    ));
    metrics.politics_actions_clicked += 1;
    metrics.deals_rejected += 1;
    pump_until(apps, start, "m1_deal_2_rejected_all_4", |slice| {
        slice.iter().all(|a| {
            a.world()
                .resource::<DesktopModalParityState>()
                .politics
                .deals
                .iter()
                .any(|d| d.deal_id == 2 && d.status == PoliticsDealStatus::Rejected)
        })
    });
    assert!(
        collect_rendered_texts(&mut apps[0])
            .iter()
            .any(|t| t.contains("Deal #2: P3->P4 (2t) [Rejected]")),
        "Stelle: missing rejected Deal #2 label"
    );

    // Goad, Monarch crown, and Ante escrow toggle (so all reset fields are dirty before rematch).
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsToggleGoad { seat: 0 }
    ));
    metrics.politics_actions_clicked += 1;
    pump_until(apps, start, "m1_goad_synced_all_4", |slice| {
        slice.iter().all(|a| {
            a.world()
                .resource::<DesktopModalParityState>()
                .politics
                .goaded_seats[0]
        })
    });
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsTransferCrownNext
    ));
    metrics.politics_actions_clicked += 1;
    pump_until(apps, start, "m1_crown_synced_all_4", |slice| {
        slice.iter().all(|a| {
            a.world()
                .resource::<DesktopModalParityState>()
                .politics
                .monarch_holder
                == Some(0)
        })
    });
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsToggleAnteEscrow
    ));
    metrics.politics_actions_clicked += 1;
    assert!(
        apps[0]
            .world()
            .resource::<DesktopModalParityState>()
            .politics
            .ante_escrow_enabled
    );

    // Close [F8] cleanly on all 4 seats via Escape.
    for (i, app) in apps.iter_mut().enumerate() {
        press_key(app, KeyCode::Escape);
        assert!(
            app.world()
                .resource::<DesktopModalParityState>()
                .open_modal
                .is_none(),
            "{}: Escape failed to close Politics modal",
            seats[i].0
        );
    }
}

fn step_full_cycle_agent(
    app: &mut App,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    metrics: &mut FullCycleMetrics,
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
    metrics.stack_depth_max = metrics.stack_depth_max.max(table.stack.len());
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

    // Cast cheapest playable spell (creatures first if stack is empty so combat arrives fast).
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
fn four_agent_strict_gui_politics_combat_stack_and_tcp_rematch_reset() {
    let _suite_permit = crate::acquire_suite_permit();
    let start = Instant::now();
    let seats = [
        ("Stelle", "astral-express"),
        ("Kafka", "penacony-reverie"),
        ("Herta", "xianzhou-luofu"),
        ("Aventurine", "belobog-citadel"),
    ];

    // === Phase 1: Lobby -> Mulligan -> Live Tabletop (Turn 1, 40 life) ===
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
    pump_until(&mut apps, start, "m1_mulligan_modal", |slice| {
        slice.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            s.gui.screen == ArenaScreen::MulliganModal && s.gui.mulligan.hand.len() == 7
        })
    });
    for app in &mut apps {
        assert!(click_action(app, |a| *a == ArenaButtonAction::KeepHand));
    }
    pump_until(&mut apps, start, "m1_live_tabletop", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        })
    });
    for (i, app) in apps.iter().enumerate() {
        assert_fresh_table_state(app, seats[i].0);
    }

    let mut metrics = FullCycleMetrics::default();

    // === Phase 2: Cross-seat TCP Politics ([F8]) ===
    run_match1_politics(&mut apps, start, &seats, &mut metrics);

    // === Phase 3: Multi-turn gameplay (land/spell/combat/stack) -> Match 1 completion ===
    let combat_start = Instant::now();
    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 4] = Default::default();
    let mut idle_ticks = 0_usize;
    let mut natural_gameover = false;

    for tick in 0..MAX_COMBAT_TICKS {
        if combat_start.elapsed() >= MAX_COMBAT_WALL || start.elapsed() >= MAX_TOTAL_WALL {
            break;
        }
        metrics.ticks_run = tick + 1;

        for app in &mut apps {
            app.update();
        }
        let mut any_acted = false;
        for (i, app) in apps.iter_mut().enumerate() {
            if step_full_cycle_agent(app, seats[i].0, &mut attempted_by_seat[i], &mut metrics) {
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

        metrics.total_life_lost = metrics.total_life_lost.max(total_life_lost(&apps[0]));

        if apps.iter().any(|a| {
            a.world()
                .resource::<ArenaGuiSessionResource>()
                .last_snapshot
                .as_ref()
                .is_some_and(|s| matches!(s.session_phase, SessionPhase::GameOver { .. }))
        }) {
            natural_gameover = true;
            break;
        }

        if metrics.attackers_assigned >= 2
            && metrics.total_life_lost >= 1
            && metrics.non_empty_stack_passes >= 1
            && metrics.lands_played >= 4
            && metrics.spells_cast >= 3
        {
            break;
        }
    }

    for _ in 0..10 {
        for app in &mut apps {
            app.update();
        }
    }
    assert_cross_seat_hud_life_consistency(&apps, &seats);

    // Finish Match 1 cleanly through GUI Concede buttons if natural GameOver wasn't reached yet.
    let mut non_final_reason_verified = false;
    if !natural_gameover {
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
                pump_until(&mut apps, start, "m1_concede_summary", |slice| {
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
                        "{}: missing real loss reason '{expected}'",
                        seats[i].0
                    );
                    non_final_reason_verified = true;
                }
            }
        }
    }

    pump_until(&mut apps, start, "m1_match_summary_host", |slice| {
        slice[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen
            == ArenaScreen::MatchSummary
    });
    let match1_end_mode = if natural_gameover {
        "natural_gameover"
    } else {
        "gui_concede_after_combat"
    };
    if !natural_gameover {
        assert!(
            collect_rendered_texts(&mut apps[0])
                .iter()
                .any(|t| t.contains("Last Player Standing")),
            "Stelle: missing 'Last Player Standing' on finished Match 1 summary"
        );
    }

    // === Phase 4: Real 4-player TCP Rematch & Clean Politics Reset ===
    assert!(
        click_action(&mut apps[0], |a| *a == ArenaButtonAction::Rematch),
        "Stelle: missing Rematch button on Match 1 summary"
    );
    pump_until(&mut apps, start, "m2_rematch_mulligan_modal", |slice| {
        slice.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            s.gui.screen == ArenaScreen::MulliganModal && s.gui.mulligan.hand.len() == 7
        })
    });

    for (i, app) in apps.iter().enumerate() {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        assert!(
            !has_toast_code(app, "REMATCH_UNSUPPORTED"),
            "{}: unexpected REMATCH_UNSUPPORTED toast after TCP rematch",
            seats[i].0
        );
        assert!(
            s.gui.summary.is_none(),
            "{}: stale summary leaked into Match 2",
            seats[i].0
        );
        assert_eq!(s.gui.mulligan.mulligan_count, 0);
        assert_eq!(s.gui.mulligan.bottom_required, 0);
        assert!(s.gui.mulligan.free_first_mulligan_available);
        assert!(s.gui.mulligan.selected_bottom_ids.is_empty());
        assert_fresh_table_state(app, seats[i].0);
        assert_politics_state_reset(app, seats[i].0);
    }

    for app in &mut apps {
        assert!(click_action(app, |a| *a == ArenaButtonAction::KeepHand));
    }
    pump_until(&mut apps, start, "m2_live_tabletop", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        })
    });

    // Verify rendered [F8] Politics modal contains zero stale Match 1 deals.
    for (i, app) in apps.iter_mut().enumerate() {
        press_key(app, KeyCode::F8);
        assert_eq!(
            app.world().resource::<DesktopModalParityState>().open_modal,
            Some(ModalParityTab::Politics)
        );
        let texts = collect_rendered_texts(app);
        assert!(
            texts.iter().all(|t| !t.contains("Deal #1:")
                && !t.contains("Deal #2:")
                && !t.contains("[Accepted]")
                && !t.contains("[Rejected]")),
            "{}: stale Match 1 deal text rendered in Match 2 [F8] modal",
            seats[i].0
        );
        assert_rendered_texts_ascii(&texts, seats[i].0);
    }

    // Smoke-test fresh Match 2 Deal #1 over TCP to prove next_deal_id reset & relay health.
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsProposeDeal {
            target_seat: 1,
            turns: 2,
        }
    ));
    metrics.match2_deals_proposed += 1;
    pump_until(&mut apps, start, "m2_deal_1_pending_all_4", |slice| {
        slice.iter().all(|a| {
            let pol = &a.world().resource::<DesktopModalParityState>().politics;
            pol.deals.len() == 1
                && pol.deals[0].deal_id == 1
                && pol.deals[0].from_seat == 0
                && pol.deals[0].target_seat == 1
                && pol.deals[0].status == PoliticsDealStatus::Pending
        })
    });
    for (i, app) in apps.iter_mut().enumerate() {
        press_key(app, KeyCode::Escape);
        assert_all_transforms_finite(app, seats[i].0);
        assert_rendered_texts_ascii(&collect_rendered_texts(app), seats[i].0);
    }

    let elapsed_ms = start.elapsed().as_millis();
    let digest_payload = format!(
        "g179_1|POL{}|DP{}|DA{}|DR{}|M2D{}|T{}|L{}|SP{}|CR{}|ATK{}|BLK{}|STK{}|DMG{}|END={}",
        metrics.politics_modal_opens,
        metrics.deals_proposed,
        metrics.deals_accepted,
        metrics.deals_rejected,
        metrics.match2_deals_proposed,
        metrics.turns_reached,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.non_empty_stack_passes,
        metrics.total_life_lost,
        match1_end_mode,
    );
    let digest = fnv1a_64(digest_payload.as_bytes());
    println!(
        "G179_1_FULL_CYCLE_E2E: elapsed_ms={} ticks={} turns={} clicks={} pol_opens={} pol_acts={} deals_prop={} deals_acc={} deals_rej={} m2_deals={} lands={} spells={} creatures={} atk={} blk={} tgt={} stack_max={} stack_passes={} life_lost={} end={} dead={} softlocks={} digest=0x{digest:016x}",
        elapsed_ms,
        metrics.ticks_run,
        metrics.turns_reached,
        metrics.total_clicks,
        metrics.politics_modal_opens,
        metrics.politics_actions_clicked,
        metrics.deals_proposed,
        metrics.deals_accepted,
        metrics.deals_rejected,
        metrics.match2_deals_proposed,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
        metrics.stack_depth_max,
        metrics.non_empty_stack_passes,
        metrics.total_life_lost,
        match1_end_mode,
        metrics.dead_clicks,
        metrics.softlocks,
    );

    assert_eq!(metrics.softlocks, 0, "4-agent full-cycle sim softlocked!");
    assert_eq!(
        metrics.dead_clicks, 0,
        "4-agent full-cycle sim had dead clicks!"
    );
    assert_eq!(metrics.politics_modal_opens, 4);
    assert_eq!(metrics.deals_proposed, 2);
    assert_eq!(metrics.deals_accepted, 1);
    assert_eq!(metrics.deals_rejected, 1);
    assert_eq!(metrics.match2_deals_proposed, 1);
    assert!(metrics.lands_played >= 4);
    assert!(metrics.spells_cast >= 3);
    assert!(metrics.attackers_assigned >= 1);
    assert!(
        metrics.non_empty_stack_passes >= 1,
        "expected >= 1 non-empty stack priority pass"
    );
    assert!(
        metrics.total_life_lost >= 1,
        "expected non-zero combat damage dealt (got {})",
        metrics.total_life_lost
    );
    assert!(
        elapsed_ms < MAX_TOTAL_WALL.as_millis(),
        "elapsed {elapsed_ms}ms exceeded {MAX_TOTAL_WALL:?}"
    );
}
