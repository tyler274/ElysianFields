//! Wave G174.4: Strict GUI-only 4-agent Politics [F8], HUD panel toggles, and combat E2E.
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//!
//! Exercises the real existing GUI controls across all 4 connected loopback TCP seats:
//! 1. **`[F8]` Politics modal (`ModalParityTab::Politics`) & cross-seat TCP deal relay**:
//!    opens with `KeyCode::F8`, tests real cross-seat deal proposal (`Propose Truce`),
//!    server-authenticated `Accept Deal` (Deal #1 accepted by Seat 1, truce active on
//!    all 4 seats) and `Reject Deal` (Deal #2 rejected by Seat 2, observed by all 4 seats),
//!    plus TCP-relayed goad and Monarch crown transfer and local truce/ante controls,
//!    and closes with `Escape`.
//! 2. **HUD overlay toggles**: exercises spawned `G76ToggleTargetingArrows`,
//!    `ToggleTabletopInspector`, `ToggleTabletopLog`, `ToggleOddsRail`, and
//!    `OddsSetMode(OverlayMode::OpponentSeen / MyDeckOdds)` across turns with zero dead buttons.
//! 3. **Multi-seat combat + non-zero damage + cross-seat HUD consistency**: drives real
//!    4-player TCP turns using G167.2 `is_awaiting_primary_ack()`, verifies non-zero combat
//!    damage dealt, and asserts life totals match across all 4 seats' projected HUD views.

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
    DesktopModeHubResource, G76UxResource, ModalParityAction, ModalParityTab,
    OddsPersonaHudResource, PoliticsDealStatus, build_headless_arena_app,
};
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, LegalityStatus, LobbySeatStatus, PrimaryActionKind, TargetMode,
};
use ef_commander_live_session::fnv1a_64;
use ef_tabletop_hud_ux::OverlayMode;

const MAX_COMBAT_TICKS: usize = 2_500;
const MAX_COMBAT_WALL: Duration = Duration::from_secs(240);
const MAX_TOTAL_WALL: Duration = Duration::from_secs(300);
const MAX_WAIT_TICKS: usize = 1_000;

#[derive(Debug, Default)]
struct PoliticsHudMetrics {
    politics_modal_opens: usize,
    politics_actions_clicked: usize,
    deals_proposed: usize,
    deals_accepted: usize,
    deals_rejected: usize,
    hud_toggles_clicked: usize,
    ticks_run: usize,
    turns_reached: u32,
    total_clicks: usize,
    lands_played: usize,
    creatures_cast: usize,
    attackers_assigned: usize,
    blockers_assigned: usize,
    targets_selected: usize,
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

fn has_modal_inner(app: &mut App, action: ModalParityAction) -> bool {
    let world = app.world_mut();
    let mut q = world.query::<&ModalParityInnerButtonMarker>();
    q.iter(world).any(|m| m.0 == action)
}

fn verify_cross_seat_tcp_politics(
    apps: &mut [App],
    start: Instant,
    seats: &[(&str, &str); 4],
    metrics: &mut PoliticsHudMetrics,
) {
    // Open [F8] Politics modal on all 4 seats.
    for (i, app) in apps.iter_mut().enumerate() {
        press_key(app, KeyCode::F8);
        assert_eq!(
            app.world().resource::<DesktopModalParityState>().open_modal,
            Some(ModalParityTab::Politics),
            "{}: F8 did not open Politics modal",
            seats[i].0
        );
        metrics.politics_modal_opens += 1;
        let texts = collect_rendered_texts(app);
        assert_rendered_texts_ascii(&texts, seats[i].0);
        assert!(
            texts.iter().any(|t| t.contains("Starter Decks Protected")),
            "{}: missing Starter Decks Protected badge in Politics modal",
            seats[i].0
        );
    }

    // --- Deal #1: Seat 0 proposes 2-turn truce to Seat 1 -> Seat 1 ACCEPTS ---
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsProposeDeal {
            target_seat: 1,
            turns: 2,
        }
    ));
    metrics.politics_actions_clicked += 1;
    metrics.deals_proposed += 1;
    pump_until(apps, start, "deal_1_pending_all_4", |slice| {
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

    // Only Seat 1 (target_seat) sees Accept Deal / Reject Deal buttons for Deal #1.
    assert!(has_modal_inner(
        &mut apps[1],
        ModalParityAction::PoliticsAcceptDeal { deal_id: 1 }
    ));
    assert!(has_modal_inner(
        &mut apps[1],
        ModalParityAction::PoliticsRejectDeal { deal_id: 1 }
    ));
    for idx in [0, 2, 3] {
        assert!(
            !has_modal_inner(
                &mut apps[idx],
                ModalParityAction::PoliticsAcceptDeal { deal_id: 1 }
            ),
            "{}: non-target seat should not see Accept Deal button",
            seats[idx].0
        );
    }
    assert!(
        collect_rendered_texts(&mut apps[1])
            .iter()
            .any(|t| t == "Accept Deal"),
        "Kafka: missing rendered 'Accept Deal' button"
    );
    assert!(click_modal_inner(
        &mut apps[1],
        ModalParityAction::PoliticsAcceptDeal { deal_id: 1 }
    ));
    metrics.politics_actions_clicked += 1;
    metrics.deals_accepted += 1;
    pump_until(apps, start, "deal_1_accepted_all_4", |slice| {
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

    // --- Deal #2: Seat 1 proposes 2-turn truce to Seat 2 -> Seat 2 REJECTS ---
    assert!(click_modal_inner(
        &mut apps[1],
        ModalParityAction::PoliticsProposeDeal {
            target_seat: 2,
            turns: 2,
        }
    ));
    metrics.politics_actions_clicked += 1;
    metrics.deals_proposed += 1;
    pump_until(apps, start, "deal_2_pending_all_4", |slice| {
        slice.iter().all(|a| {
            a.world()
                .resource::<DesktopModalParityState>()
                .politics
                .deals
                .iter()
                .any(|d| {
                    d.deal_id == 2
                        && d.from_seat == 1
                        && d.target_seat == 2
                        && d.status == PoliticsDealStatus::Pending
                })
        })
    });
    assert!(click_modal_inner(
        &mut apps[2],
        ModalParityAction::PoliticsRejectDeal { deal_id: 2 }
    ));
    metrics.politics_actions_clicked += 1;
    metrics.deals_rejected += 1;
    pump_until(apps, start, "deal_2_rejected_all_4", |slice| {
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
        collect_rendered_texts(&mut apps[3])
            .iter()
            .any(|t| t.contains("Deal #2: P2->P3 (2t) [Rejected]")),
        "Aventurine: missing rejected Deal #2 label"
    );

    // --- TCP-relayed Goad & Monarch Crown transfer ---
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsToggleGoad { seat: 0 }
    ));
    metrics.politics_actions_clicked += 1;
    pump_until(apps, start, "goad_synced_all_4", |slice| {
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
    pump_until(apps, start, "crown_p0_all_4", |slice| {
        slice.iter().all(|a| {
            a.world()
                .resource::<DesktopModalParityState>()
                .politics
                .monarch_holder
                == Some(0)
        })
    });
    assert!(click_modal_inner(
        &mut apps[2],
        ModalParityAction::PoliticsTransferCrownNext
    ));
    metrics.politics_actions_clicked += 1;
    pump_until(apps, start, "crown_p1_all_4", |slice| {
        slice.iter().all(|a| {
            let p = &a.world().resource::<DesktopModalParityState>().politics;
            p.monarch_holder == Some(1) && p.active_monarch_count() == 1
        })
    });

    // Local truce countdown & ante escrow protection on Seat 0.
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsTickTruceTurn
    ));
    metrics.politics_actions_clicked += 1;
    assert_eq!(
        apps[0]
            .world()
            .resource::<DesktopModalParityState>()
            .politics
            .truce_turns_remaining[0],
        1
    );
    assert!(click_modal_inner(
        &mut apps[0],
        ModalParityAction::PoliticsToggleAnteEscrow
    ));
    metrics.politics_actions_clicked += 1;
    {
        let p = &apps[0]
            .world()
            .resource::<DesktopModalParityState>()
            .politics;
        assert!(p.ante_escrow_enabled);
        assert!(!p.can_wager_card(true));
    }

    // Close [F8] modal cleanly on all 4 seats via Escape.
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

fn verify_hud_toggles(
    app: &mut App,
    seat_label: &str,
    full_suite: bool,
    metrics: &mut PoliticsHudMetrics,
) {
    // 1. Targeting arrows overlay toggle.
    let arrows_before = app.world().resource::<G76UxResource>().arrows_enabled;
    assert!(
        click_action(app, |a| *a == ArenaButtonAction::G76ToggleTargetingArrows),
        "{seat_label}: missing Arrows toggle button"
    );
    metrics.hud_toggles_clicked += 1;
    assert_eq!(
        app.world().resource::<G76UxResource>().arrows_enabled,
        !arrows_before,
        "{seat_label}: Arrows button did not flip arrows_enabled"
    );
    let expected_arrows_label = if !arrows_before {
        "Arrows: ON"
    } else {
        "Arrows"
    };
    assert!(
        collect_rendered_texts(app)
            .iter()
            .any(|t| t == expected_arrows_label),
        "{seat_label}: missing '{expected_arrows_label}' label after toggle"
    );
    assert!(click_action(app, |a| {
        *a == ArenaButtonAction::G76ToggleTargetingArrows
    }));
    metrics.hud_toggles_clicked += 1;
    assert_eq!(
        app.world().resource::<G76UxResource>().arrows_enabled,
        arrows_before
    );

    if full_suite {
        // 2. Card Inspector toggle.
        assert!(
            click_action(app, |a| *a == ArenaButtonAction::ToggleTabletopInspector),
            "{seat_label}: missing Inspector toggle button"
        );
        metrics.hud_toggles_clicked += 1;
        assert!(
            app.world()
                .resource::<DesktopModeHubResource>()
                .tabletop_inspector_open
        );
        assert!(click_action(app, |a| {
            *a == ArenaButtonAction::ToggleTabletopInspector
        }));
        metrics.hud_toggles_clicked += 1;
        assert!(
            !app.world()
                .resource::<DesktopModeHubResource>()
                .tabletop_inspector_open
        );

        // 3. Action Log toggle.
        assert!(
            click_action(app, |a| *a == ArenaButtonAction::ToggleTabletopLog),
            "{seat_label}: missing Log toggle button"
        );
        metrics.hud_toggles_clicked += 1;
        assert!(
            app.world()
                .resource::<DesktopModeHubResource>()
                .tabletop_log_open
        );
        assert!(
            collect_rendered_texts(app)
                .iter()
                .any(|t| t == "Action Log"),
            "{seat_label}: missing 'Action Log' heading when log drawer is open"
        );
        assert!(click_action(app, |a| {
            *a == ArenaButtonAction::ToggleTabletopLog
        }));
        metrics.hud_toggles_clicked += 1;
        assert!(
            !app.world()
                .resource::<DesktopModeHubResource>()
                .tabletop_log_open
        );
    }

    // 4. Odds side-rail toggle + Deck/Opp tabs.
    assert!(
        click_action(app, |a| *a == ArenaButtonAction::ToggleOddsRail),
        "{seat_label}: missing Odds toggle button"
    );
    metrics.hud_toggles_clicked += 1;
    assert!(
        app.world()
            .resource::<OddsPersonaHudResource>()
            .is_rail_expanded(),
        "{seat_label}: Odds rail failed to expand"
    );
    assert!(
        collect_rendered_texts(app)
            .iter()
            .any(|t| t == "Odds Tracker"),
        "{seat_label}: missing 'Odds Tracker' title when Odds rail expanded"
    );
    if full_suite {
        assert!(
            click_action(app, |a| {
                *a == ArenaButtonAction::OddsSetMode(OverlayMode::OpponentSeen)
            }),
            "{seat_label}: missing Opp tab button inside Odds rail"
        );
        metrics.hud_toggles_clicked += 1;
        assert_eq!(
            app.world()
                .resource::<OddsPersonaHudResource>()
                .overlay_mode,
            OverlayMode::OpponentSeen
        );
        assert!(
            click_action(app, |a| {
                *a == ArenaButtonAction::OddsSetMode(OverlayMode::MyDeckOdds)
            }),
            "{seat_label}: missing Deck tab button inside Odds rail"
        );
        metrics.hud_toggles_clicked += 1;
        assert_eq!(
            app.world()
                .resource::<OddsPersonaHudResource>()
                .overlay_mode,
            OverlayMode::MyDeckOdds
        );
    }
    assert!(click_action(app, |a| *a == ArenaButtonAction::ToggleOddsRail));
    metrics.hud_toggles_clicked += 1;
    assert!(
        !app.world()
            .resource::<OddsPersonaHudResource>()
            .is_rail_expanded()
    );
}

fn step_combat_agent(
    app: &mut App,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    metrics: &mut PoliticsHudMetrics,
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

    // Play a land first to reach creature mana quickly.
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

    // Cast cheapest creature first so combat damage lands rapidly.
    let mut creatures: Vec<_> = table
        .local_player
        .hand
        .iter()
        .filter(|c| {
            c.legality == LegalityStatus::PlayableWithMana
                && c.power.is_some()
                && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
        })
        .collect();
    creatures.sort_by_key(|c| (c.mana_value, c.object_id));

    if let Some(spell) = creatures.first() {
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

#[test]
fn four_agent_strict_gui_politics_and_hud_consistency() {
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

    let mut metrics = PoliticsHudMetrics::default();

    // === Pillar 1: Cross-seat TCP Politics deals (propose/accept/reject/goad/crown) ===
    verify_cross_seat_tcp_politics(&mut apps, start, &seats, &mut metrics);

    // === Pillar 2: HUD overlay toggles across all 4 TCP seats ===
    for (i, app) in apps.iter_mut().enumerate() {
        verify_hud_toggles(app, seats[i].0, i == 0, &mut metrics);
    }

    // === Pillar 3: Multi-seat combat + non-zero damage + cross-seat HUD consistency ===
    let combat_start = Instant::now();
    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 4] = Default::default();
    let mut idle_ticks = 0_usize;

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
            if step_combat_agent(app, seats[i].0, &mut attempted_by_seat[i], &mut metrics) {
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
        if metrics.attackers_assigned >= 1
            && metrics.total_life_lost >= 1
            && metrics.lands_played >= 4
            && metrics.creatures_cast >= 2
        {
            break;
        }
    }

    // Pump briefly so all TCP clients converge on the latest authoritative snapshot.
    for _ in 0..10 {
        for app in &mut apps {
            app.update();
        }
    }

    assert_cross_seat_hud_life_consistency(&apps, &seats);
    for (i, app) in apps.iter_mut().enumerate() {
        assert_all_transforms_finite(app, seats[i].0);
        assert_rendered_texts_ascii(&collect_rendered_texts(app), seats[i].0);
    }

    let elapsed_ms = start.elapsed().as_millis();
    let digest_payload = format!(
        "g175_3|POL{}|PA{}|DP{}|DA{}|DR{}|HUD{}|T{}|L{}|CR{}|ATK{}|BLK{}|DMG{}",
        metrics.politics_modal_opens,
        metrics.politics_actions_clicked,
        metrics.deals_proposed,
        metrics.deals_accepted,
        metrics.deals_rejected,
        metrics.hud_toggles_clicked,
        metrics.turns_reached,
        metrics.lands_played,
        metrics.creatures_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.total_life_lost
    );
    let digest = fnv1a_64(digest_payload.as_bytes());
    println!(
        "G175_3_TCP_POLITICS_HUD_E2E: elapsed_ms={} ticks={} turns={} clicks={} pol_opens={} pol_acts={} deals_prop={} deals_acc={} deals_rej={} hud_toggles={} lands={} creatures={} atk={} blk={} tgt={} life_lost={} dead={} softlocks={} digest=0x{digest:016x}",
        elapsed_ms,
        metrics.ticks_run,
        metrics.turns_reached,
        metrics.total_clicks,
        metrics.politics_modal_opens,
        metrics.politics_actions_clicked,
        metrics.deals_proposed,
        metrics.deals_accepted,
        metrics.deals_rejected,
        metrics.hud_toggles_clicked,
        metrics.lands_played,
        metrics.creatures_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
        metrics.total_life_lost,
        metrics.dead_clicks,
        metrics.softlocks
    );

    assert_eq!(metrics.softlocks, 0, "4-agent politics/HUD sim softlocked!");
    assert_eq!(
        metrics.dead_clicks, 0,
        "4-agent politics/HUD sim had dead clicks!"
    );
    assert_eq!(metrics.politics_modal_opens, 4);
    assert_eq!(metrics.deals_proposed, 2);
    assert_eq!(metrics.deals_accepted, 1);
    assert_eq!(metrics.deals_rejected, 1);
    assert!(metrics.politics_actions_clicked >= 9);
    assert!(metrics.hud_toggles_clicked >= 20);
    assert!(
        metrics.attackers_assigned >= 1,
        "expected >= 1 attacker assigned via GUI"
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
