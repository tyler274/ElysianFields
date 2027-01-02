//! Wave G191.3: Partner Commander GUI button rendering fix and 4-player strict-GUI
//! loopback TCP E2E.
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//!
//! Exercises 4 real headless Bevy GUI clients over loopback TCP (`ef-commander-tcp-net`)
//! strictly via spawned `ArenaButtonAction` clicks and `ButtonInput<KeyCode>` events:
//! 1. **Partner Commander Lobby Setup**: Seat 0 hosts a 4-seat pod with a validated
//!    100-card Partner deck (`Himeko, Trailblaze Navigator` + `Welt, Astral Anchor`,
//!    98 main-deck cards). Seats 1-3 join with standard single-commander decks.
//! 2. **Both `Cmdr` Buttons Rendered**: Verifies Seat 0 sees **both** distinct
//!    `CastCommander(id)` and `InspectCard(id)` buttons (`"Cmdr 1 (+0)"` and
//!    `"Cmdr 2 (+0)"`) while single-commander seats render `"Cmdr (+0)"`.
//! 3. **Independent Casts & Per-Commander Tax**: Drives lands, Partner casts, combat,
//!    and stack passes over TCP; verifies Commander #1 and Commander #2 are each cast
//!    via their real GUI buttons, their `commander_tax` entries increment independently
//!    per `ObjectId`, and any commander returning to the Command Zone displays its own
//!    updated `Cmdr (+tax)` badge.
//! 4. **Ongoing Match Summary & `ReturnToMenu`**: Concedes Seat 0 via GUI `Concede`,
//!    verifies `"Eliminated - Match Ongoing"`, and clicks `ReturnToMenu` -> `MainMenu`.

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
use ef_commander_live_session::{DeckId, deck_by_id, fnv1a_64, partner_commander_for_deck};
use ef_mtg_rules::{LossReason, PlayerStatus, validate_commander_deck};

const MAX_COMBAT_TICKS: usize = 9_000;
const MAX_COMBAT_WALL: Duration = Duration::from_secs(420);
const MAX_TOTAL_WALL: Duration = Duration::from_secs(480);
const MAX_WAIT_TICKS: usize = 1_500;

#[derive(Debug, Default)]
struct PartnerMetrics {
    ticks_run: usize,
    turns_reached: u32,
    total_clicks: usize,
    lands_played: usize,
    spells_cast: usize,
    cmdr1_casts: usize,
    cmdr2_casts: usize,
    cmdr1_max_tax: u32,
    cmdr2_max_tax: u32,
    cz_returns_seen: usize,
    attackers_assigned: usize,
    blockers_assigned: usize,
    targets_selected: usize,
    non_empty_stack_passes: usize,
    independent_tax_verified: bool,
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

fn seat0_tax_for(app: &App, object_id: u64) -> u32 {
    let s = app.world().resource::<ArenaGuiSessionResource>();
    let Some(snap) = s.last_snapshot.as_ref() else {
        return 0;
    };
    let pid = seat_id(0);
    snap.seats
        .iter()
        .find(|se| se.player == pid)
        .and_then(|se| se.commander_tax.get(&object_id.to_string()).copied())
        .unwrap_or(0)
}

fn cross_seat_hud_life_mismatch(apps: &[App], labels: &[&str; 4]) -> Option<String> {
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
                if let Some(&auth) = auth_lives.get(&opp.seat)
                    && opp.life != auth
                {
                    return Some(format!(
                        "{}: opp seat {} life mismatch (hud={} vs local={auth})",
                        labels[i], opp.seat, opp.life
                    ));
                }
            }
        }
    }
    None
}

fn assert_cross_seat_hud_life_consistency(apps: &mut [App], labels: &[&str; 4], start: Instant) {
    let Some(mut last_mismatch) = cross_seat_hud_life_mismatch(apps, labels) else {
        return;
    };
    // Bounded TCP snapshot convergence window to absorb 1-frame delivery skew.
    for tick in 0..200_usize {
        if start.elapsed() >= MAX_TOTAL_WALL {
            break;
        }
        for app in apps.iter_mut() {
            app.update();
        }
        match cross_seat_hud_life_mismatch(apps, labels) {
            None => return,
            Some(msg) => last_mismatch = msg,
        }
        if tick % 8 == 7 {
            std::thread::sleep(Duration::from_millis(1));
        } else {
            std::thread::yield_now();
        }
    }
    panic!("{last_mismatch}");
}

struct SeatStepParams<'a> {
    seat_idx: usize,
    seat_label: &'a str,
    cmdr1_id: u64,
    cmdr2_id: u64,
}

fn step_seat(
    app: &mut App,
    params: &SeatStepParams<'_>,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    metrics: &mut PartnerMetrics,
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
        let target_ids: Vec<u64> = list_actions(app)
            .into_iter()
            .filter_map(|a| match a {
                ArenaButtonAction::SelectTarget(id) => Some(id),
                _ => None,
            })
            .collect();
        // On non-host seats, prefer targeting Seat 0's commanders so CZ return & recast tax trigger.
        let chosen = if params.seat_idx != 0 {
            target_ids
                .iter()
                .copied()
                .find(|id| *id == params.cmdr1_id || *id == params.cmdr2_id)
                .or_else(|| target_ids.first().copied())
        } else {
            target_ids.first().copied()
        };
        if let Some(tid) = chosen {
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

    // Play a land first on every seat.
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
            "{}: missing PlayLand button for {card_id}",
            params.seat_label
        );
        metrics.total_clicks += 1;
        metrics.lands_played += 1;
        return true;
    }

    // On Seat 0, prioritize casting both Partner commanders (lowest tax / MV first).
    if params.seat_idx == 0 {
        let mut castable: Vec<_> = table
            .local_player
            .commanders
            .iter()
            .filter(|c| {
                matches!(
                    c.legality,
                    LegalityStatus::CommanderCastable | LegalityStatus::PlayableWithMana
                ) && !attempted.contains(&(turn, phase_key.clone(), c.object_id))
            })
            .collect();
        castable.sort_by_key(|c| {
            let prior = if c.object_id == params.cmdr1_id {
                metrics.cmdr1_casts
            } else {
                metrics.cmdr2_casts
            };
            (
                prior,
                u32::from(c.mana_value).saturating_add(c.commander_tax),
                c.object_id,
            )
        });
        if let Some(cmdr) = castable.first() {
            let cid = cmdr.object_id;
            attempted.insert((turn, phase_key, cid));
            assert!(
                click_action(app, |a| *a == ArenaButtonAction::CastCommander(cid)),
                "{}: missing CastCommander button for Partner {cid}",
                params.seat_label
            );
            metrics.total_clicks += 1;
            if cid == params.cmdr1_id {
                metrics.cmdr1_casts += 1;
            } else if cid == params.cmdr2_id {
                metrics.cmdr2_casts += 1;
            }
            return true;
        }
    }

    // On Seat 0, hold mana for Partner commanders until both have been cast at least once.
    let hold_mana_for_partner = params.seat_idx == 0
        && (metrics.cmdr1_casts == 0 || metrics.cmdr2_casts == 0)
        && table.local_player.available_mana <= 6;

    if !hold_mana_for_partner {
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
                "{}: missing spell button for {card_id}",
                params.seat_label
            );
            metrics.total_clicks += 1;
            metrics.spells_cast += 1;
            return true;
        }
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
fn four_agent_strict_gui_partner_commanders_buttons_and_independent_tax() {
    let _suite_permit = crate::acquire_suite_permit();
    let start = Instant::now();
    let labels = ["Stelle", "Kafka", "Herta", "Aventurine"];
    let decks = [
        ("Stelle", "astral-express"),
        ("Kafka", "belobog-citadel"),
        ("Herta", "xianzhou-luofu"),
        ("Aventurine", "penacony-reverie"),
    ];
    let mut metrics = PartnerMetrics::default();

    // Validate the Partner deck blueprint against full CR 903 rules before hosting.
    let partner_blueprint = deck_by_id(DeckId::AstralExpress)
        .with_partner_commander(partner_commander_for_deck(DeckId::AstralExpress));
    assert_eq!(partner_blueprint.total_cards(), 100);
    assert!(partner_blueprint.partner_commander.is_some());
    validate_commander_deck(&partner_blueprint.to_commander_deck_spec())
        .expect("partner deck must satisfy CR 903 validation");

    // === Flow 1: Host 4p TCP Pod with Partner Deck Override on Seat 0 ===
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

    // Configure Seat 0's Partner deck on the live lobby handler before StartMatch.
    {
        let session = host.world().resource::<ArenaGuiSessionResource>();
        let handler = session
            .host_handler
            .as_ref()
            .expect("host_handler must be present");
        handler
            .lock()
            .expect("handler lock")
            .set_seat_blueprint_override(0, partner_blueprint)
            .expect("partner override accepted during lobby");
    }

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
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::MulliganModal
        })
    });
    for app in &mut apps {
        assert!(click_action(app, |a| *a == ArenaButtonAction::KeepHand));
        metrics.total_clicks += 1;
    }
    pump_until(&mut apps, start, "live_tabletop_4_humans", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        })
    });

    // === Flow 2: Verify BOTH Distinct Partner Cmdr Buttons Render on Seat 0 ===
    let (cmdr1_id, cmdr2_id) = {
        let table = apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .table
            .as_ref()
            .expect("table present");
        assert_eq!(
            table.local_player.commanders.len(),
            2,
            "expected 2 Partner commanders in Seat 0 command zone"
        );
        (
            table.local_player.commanders[0].object_id,
            table.local_player.commanders[1].object_id,
        )
    };
    assert_ne!(
        cmdr1_id, cmdr2_id,
        "Partner commanders must have distinct ObjectIds"
    );

    let host_actions = list_actions(&mut apps[0]);
    assert!(
        host_actions.contains(&ArenaButtonAction::CastCommander(cmdr1_id)),
        "missing CastCommander button for Partner #1 ({cmdr1_id})"
    );
    assert!(
        host_actions.contains(&ArenaButtonAction::CastCommander(cmdr2_id)),
        "missing CastCommander button for Partner #2 ({cmdr2_id})"
    );
    assert!(
        host_actions.contains(&ArenaButtonAction::InspectCard(cmdr1_id)),
        "missing InspectCard button for Partner #1 ({cmdr1_id})"
    );
    assert!(
        host_actions.contains(&ArenaButtonAction::InspectCard(cmdr2_id)),
        "missing InspectCard button for Partner #2 ({cmdr2_id})"
    );
    let host_texts = collect_rendered_texts(&mut apps[0]);
    assert_rendered_texts_ascii(&host_texts, "seat0_partner_init");
    assert!(
        host_texts.iter().any(|t| t == "Cmdr 1 (+0)"),
        "missing 'Cmdr 1 (+0)' pill label on Seat 0"
    );
    assert!(
        host_texts.iter().any(|t| t == "Cmdr 2 (+0)"),
        "missing 'Cmdr 2 (+0)' pill label on Seat 0"
    );

    // Single-commander seats must continue rendering backwards-compatible 'Cmdr (+0)'.
    for (i, app) in apps.iter_mut().enumerate().skip(1) {
        let texts = collect_rendered_texts(app);
        assert!(
            texts.iter().any(|t| t == "Cmdr (+0)"),
            "{}: expected single-commander 'Cmdr (+0)' label",
            labels[i]
        );
        let opp0_cmdrs = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .table
            .as_ref()
            .expect("table present")
            .opponents
            .iter()
            .find(|o| o.seat == 0)
            .expect("opp seat 0")
            .commanders
            .len();
        assert_eq!(
            opp0_cmdrs, 2,
            "{}: expected opponent view to expose both of Seat 0's Partner commanders",
            labels[i]
        );
    }

    // === Flow 3: Cast Partner #1 & #2 via Real GUI Buttons; Check Independent Tax ===
    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 4] = Default::default();
    let mut idle_ticks = 0_usize;
    let mut seen_cmdr1_out_of_cz = false;
    let mut seen_cmdr2_out_of_cz = false;

    let combat_start = Instant::now();
    for tick in 0..MAX_COMBAT_TICKS {
        if combat_start.elapsed() >= MAX_COMBAT_WALL {
            break;
        }
        metrics.ticks_run = tick + 1;
        for app in &mut apps {
            app.update();
        }

        // Observe authoritative per-ObjectId taxes and CZ returns for Seat 0.
        let t1 = seat0_tax_for(&apps[0], cmdr1_id);
        let t2 = seat0_tax_for(&apps[0], cmdr2_id);
        metrics.cmdr1_max_tax = metrics.cmdr1_max_tax.max(t1);
        metrics.cmdr2_max_tax = metrics.cmdr2_max_tax.max(t2);
        if (t1 > 0 && t2 == 0) || (t2 > 0 && t1 == 0) {
            metrics.independent_tax_verified = true;
        }

        if let Some(table) = apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .table
            .as_ref()
        {
            metrics.turns_reached = metrics.turns_reached.max(table.turn_number);
            let c1_in_cz = table
                .local_player
                .commanders
                .iter()
                .any(|c| c.object_id == cmdr1_id);
            let c2_in_cz = table
                .local_player
                .commanders
                .iter()
                .any(|c| c.object_id == cmdr2_id);
            if !c1_in_cz {
                seen_cmdr1_out_of_cz = true;
            } else if seen_cmdr1_out_of_cz {
                seen_cmdr1_out_of_cz = false;
                metrics.cz_returns_seen += 1;
                let tx = collect_rendered_texts(&mut apps[0]);
                let need = format!("(+{t1})");
                assert!(
                    tx.iter()
                        .any(|txt| txt.contains("Cmdr") && txt.contains(&need)),
                    "missing updated tax badge containing {need} after Partner #1 returned to CZ"
                );
            }
            if !c2_in_cz {
                seen_cmdr2_out_of_cz = true;
            } else if seen_cmdr2_out_of_cz {
                seen_cmdr2_out_of_cz = false;
                metrics.cz_returns_seen += 1;
                let tx = collect_rendered_texts(&mut apps[0]);
                let need = format!("(+{t2})");
                assert!(
                    tx.iter()
                        .any(|txt| txt.contains("Cmdr") && txt.contains(&need)),
                    "missing updated tax badge containing {need} after Partner #2 returned to CZ"
                );
            }
        }

        let mut any_acted = false;
        for (i, app) in apps.iter_mut().enumerate() {
            let params = SeatStepParams {
                seat_idx: i,
                seat_label: labels[i],
                cmdr1_id,
                cmdr2_id,
            };
            if step_seat(app, &params, &mut attempted_by_seat[i], &mut metrics) {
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
                assert_cross_seat_hud_life_consistency(&mut apps, &labels, start);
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

        if metrics.cmdr1_casts >= 1
            && metrics.cmdr2_casts >= 1
            && metrics.cmdr1_max_tax >= 2
            && metrics.cmdr2_max_tax >= 2
            && metrics.independent_tax_verified
            && metrics.cz_returns_seen >= 1
        {
            break;
        }
        if metrics.cmdr1_casts >= 1
            && metrics.cmdr2_casts >= 1
            && metrics.cmdr1_max_tax >= 2
            && metrics.cmdr2_max_tax >= 2
            && metrics.independent_tax_verified
            && metrics.turns_reached >= 36
        {
            break;
        }
    }

    assert_eq!(metrics.softlocks, 0, "partner-commander sim softlocked!");
    assert_eq!(
        metrics.dead_clicks, 0,
        "partner-commander sim had dead clicks!"
    );
    assert!(
        metrics.cmdr1_casts >= 1,
        "expected Partner #1 cast click via CastCommander button"
    );
    assert!(
        metrics.cmdr2_casts >= 1,
        "expected Partner #2 cast click via CastCommander button"
    );
    assert!(
        metrics.cmdr1_max_tax >= 2 && metrics.cmdr1_max_tax.is_multiple_of(2),
        "expected Partner #1 server tax >= 2 in increments of 2, got {}",
        metrics.cmdr1_max_tax
    );
    assert!(
        metrics.cmdr2_max_tax >= 2 && metrics.cmdr2_max_tax.is_multiple_of(2),
        "expected Partner #2 server tax >= 2 in increments of 2, got {}",
        metrics.cmdr2_max_tax
    );
    assert!(
        metrics.independent_tax_verified,
        "expected independent per-ObjectId commander tax (one at +2 while the other at +0)"
    );
    let c1_confirmed = (metrics.cmdr1_max_tax / 2) as usize;
    let c2_confirmed = (metrics.cmdr2_max_tax / 2) as usize;
    assert!(
        c1_confirmed >= 1 && c1_confirmed <= metrics.cmdr1_casts,
        "Partner #1 confirmed casts ({c1_confirmed}) out of range [1, {}]",
        metrics.cmdr1_casts
    );
    assert!(
        c2_confirmed >= 1 && c2_confirmed <= metrics.cmdr2_casts,
        "Partner #2 confirmed casts ({c2_confirmed}) out of range [1, {}]",
        metrics.cmdr2_casts
    );

    for (i, app) in apps.iter_mut().enumerate() {
        let tx = collect_rendered_texts(app);
        assert_rendered_texts_ascii(&tx, labels[i]);
        assert_all_transforms_finite(app, labels[i]);
    }

    // === Flow 4: Ongoing Elimination Summary & ReturnToMenu ===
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
        "g191_3|T{}|L{}|SP{}|C1:{}|C2:{}|TAX1:{}|TAX2:{}|IND:{}|CZRET:{}|ATK:{}|BLK:{}|TGT:{}|MENU:MainMenu",
        metrics.turns_reached,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.cmdr1_casts,
        metrics.cmdr2_casts,
        metrics.cmdr1_max_tax,
        metrics.cmdr2_max_tax,
        metrics.independent_tax_verified,
        metrics.cz_returns_seen,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
    );
    let digest = fnv1a_64(digest_payload.as_bytes());
    println!(
        "G191_3_PARTNER_CMDR_E2E: elapsed_ms={} ticks={} turns={} clicks={} lands={} spells={} c1_casts={} c2_casts={} tax1={} tax2={} indep_tax={} cz_ret={} atk={} blk={} tgt={} stack_pass={} dead={} softlocks={} digest=0x{digest:016x}",
        elapsed_ms,
        metrics.ticks_run,
        metrics.turns_reached,
        metrics.total_clicks,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.cmdr1_casts,
        metrics.cmdr2_casts,
        metrics.cmdr1_max_tax,
        metrics.cmdr2_max_tax,
        metrics.independent_tax_verified,
        metrics.cz_returns_seen,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_selected,
        metrics.non_empty_stack_passes,
        metrics.dead_clicks,
        metrics.softlocks,
    );
}
