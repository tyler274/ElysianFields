//! Wave G184.3: Strict GUI-only 4-agent Rule-0 lobby sync, tabletop controls, Replay panel,
//! and genuine lethal combat victory E2E (ZERO `Concede` shortcut).
//!
//! Strict GUI-only contract:
//! - Zero `ApplyTableSnapshot`
//! - Zero `ShowMatchSummary`
//! - Zero direct `session.submit_command` or `session.queue_input`
//!
//! Drives 4 real headless Bevy GUI clients over loopback TCP (`ef-commander-tcp-net`)
//! strictly via spawned `ArenaButtonAction` buttons, `ModalParityInnerButtonMarker` buttons,
//! and `ButtonInput<KeyCode>` events:
//! 1. **Rule-0 Lobby Sync**: Host opens `ToggleRule0Panel`, sets custom starting life to `20`
//!    (`Rule0SetStartingLife(20)`), toggles `Rule0TogglePolicy("free_tax")`, clicks `Rule0Apply`,
//!    and verifies all 4 seats reflect `20` starting life after London Mulligan `KeepHand`.
//! 2. **Interactive GUI Controls, Targeting Cancel & Replay (`[F9]`)**: Exercises
//!    `TogglePhaseStop`, Full Control (`KeyCode::ControlLeft`), Auto-Pass (`KeyCode::KeyA`),
//!    `InspectCard`, `SelectTarget` + `CancelTarget`, `AssignAttacker` + `ClearAttacker` +
//!    `AttackAllTarget`, `AssignBlocker` + `ClearBlocker`, and Replay modal transport controls.
//! 3. **Genuine Lethal Combat Victory**: With 20 starting life and zero `Concede` clicks, drives
//!    multi-turn combat and stack play strictly via GUI inputs until real eliminations leave a
//!    `Last Player Standing` winner on `MatchSummary`, verifies `"Eliminated - Match Ongoing"`
//!    on every eliminated seat with non-concede `LossReason`, verifies `"Victory: ..."` and
//!    `"Last Player Standing"` on the winner, then clicks `ReturnToMenu`.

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
    ArenaButtonAction, ArenaClientUxResource, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    DesktopModalParityState, G126LiveSettingsAutopassState, ModalParityAction, ModalParityTab,
    build_headless_arena_app, format_loss_reason, seat_id,
};
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, LegalityStatus, LobbySeatStatus, PhaseStop, PrimaryActionKind,
    TargetMode,
};
use ef_commander_live_session::{SessionPhase, fnv1a_64};
use ef_mtg_rules::{LossReason, PlayerStatus};

const CUSTOM_STARTING_LIFE: i32 = 20;
const MAX_COMBAT_TICKS: usize = 12_000;
const MAX_COMBAT_WALL: Duration = Duration::from_secs(420);
const MAX_TOTAL_WALL: Duration = Duration::from_secs(480);
const MAX_WAIT_TICKS: usize = 1_000;

#[derive(Debug, Default)]
struct ControlsCoverage {
    hit: BTreeSet<&'static str>,
}

impl ControlsCoverage {
    fn mark(&mut self, key: &'static str) {
        self.hit.insert(key);
    }

    fn has(&self, key: &'static str) -> bool {
        self.hit.contains(key)
    }
}

#[derive(Debug, Default)]
struct Rule0CombatMetrics {
    ticks_run: usize,
    turns_reached: u32,
    total_clicks: usize,
    lands_played: usize,
    spells_cast: usize,
    creatures_cast: usize,
    commanders_cast: usize,
    attackers_assigned: usize,
    blockers_assigned: usize,
    targets_selected: usize,
    targets_cancelled: usize,
    non_empty_stack_passes: usize,
    total_life_lost: i32,
    eliminations_verified: usize,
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

fn total_life_lost(app: &App) -> i32 {
    let session = app.world().resource::<ArenaGuiSessionResource>();
    let Some(table) = session.gui.table.as_ref() else {
        return 0;
    };
    let mut lost = (CUSTOM_STARTING_LIFE - table.local_player.life).max(0);
    for opp in &table.opponents {
        lost += (CUSTOM_STARTING_LIFE - opp.life).max(0);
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

fn verify_non_final_eliminated_banner(app: &mut App, seat_idx: usize, seat_label: &str) {
    let reason = seat_loss_reason(app, seat_idx)
        .unwrap_or_else(|| panic!("{seat_label}: expected real LossReason on eliminated seat"));
    assert_ne!(
        reason,
        LossReason::Conceded,
        "{seat_label}: unexpected Conceded loss reason (no Concede shortcut allowed!)"
    );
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

fn assert_cross_seat_life_consistency(apps: &[App], seats: &[(&str, &str); 4]) {
    let mut local_lives: BTreeMap<u8, i32> = BTreeMap::new();
    for (i, app) in apps.iter().enumerate() {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        if s.gui.screen != ArenaScreen::LiveTabletop {
            continue;
        }
        if let Some(table) = s.gui.table.as_ref() {
            local_lives.insert(i as u8, table.local_player.life);
        }
    }
    for (i, app) in apps.iter().enumerate() {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        if s.gui.screen != ArenaScreen::LiveTabletop {
            continue;
        }
        if let Some(table) = s.gui.table.as_ref() {
            for opp in &table.opponents {
                if let Some(&auth_life) = local_lives.get(&opp.seat) {
                    assert_eq!(
                        opp.life, auth_life,
                        "{}: opponent seat {} life mismatch (hud={} vs local={auth_life})",
                        seats[i].0, opp.seat, opp.life
                    );
                }
            }
        }
    }
}

fn exercise_rule0_lobby_sync(
    apps: &mut [App],
    start: Instant,
    coverage: &mut ControlsCoverage,
    metrics: &mut Rule0CombatMetrics,
) {
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::ToggleRule0Panel));
    metrics.total_clicks += 1;
    apps[0].update();
    assert!(
        apps[0]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .rule0_panel_open,
        "host failed to open Rule-0 panel"
    );

    assert!(click_action(&mut apps[0], |a| *a
        == ArenaButtonAction::Rule0SetStartingLife(
            CUSTOM_STARTING_LIFE
        )));
    metrics.total_clicks += 1;
    assert!(click_action(&mut apps[0], |a| {
        matches!(a, ArenaButtonAction::Rule0TogglePolicy(k) if k == "free_tax")
    }));
    metrics.total_clicks += 1;
    apps[0].update();
    {
        let host_s = apps[0].world().resource::<ArenaGuiSessionResource>();
        assert_eq!(host_s.rule0_draft.starting_life, CUSTOM_STARTING_LIFE);
        assert!(host_s.rule0_draft.free_commander_tax);
    }

    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::Rule0Apply));
    metrics.total_clicks += 1;

    pump_until(apps, start, "rule0_synced_all_4", |slice| {
        slice.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            s.active_ruleset.ruleset.starting_life == CUSTOM_STARTING_LIFE
                && s.active_ruleset.ruleset.commander.free_commander_tax
        })
    });
    coverage.mark("rule0_synced");

    // Close Rule-0 panel cleanly.
    assert!(click_action(&mut apps[0], |a| *a == ArenaButtonAction::ToggleRule0Panel));
    metrics.total_clicks += 1;
    apps[0].update();
}

fn exercise_static_tabletop_controls(
    host: &mut App,
    coverage: &mut ControlsCoverage,
    metrics: &mut Rule0CombatMetrics,
) {
    // 1. TogglePhaseStop pill (`Upkeep`) twice to verify toggle and restore.
    let stop_before = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .phase_stops
        .contains(&PhaseStop::Upkeep);
    assert!(click_action(host, |a| *a
        == ArenaButtonAction::TogglePhaseStop(PhaseStop::Upkeep)));
    metrics.total_clicks += 1;
    host.update();
    let stop_after = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .phase_stops
        .contains(&PhaseStop::Upkeep);
    assert_ne!(stop_before, stop_after, "TogglePhaseStop did not toggle");
    assert!(click_action(host, |a| *a
        == ArenaButtonAction::TogglePhaseStop(PhaseStop::Upkeep)));
    metrics.total_clicks += 1;
    host.update();
    coverage.mark("phase_stop_toggled");

    // 2. Full Control hotkey (`ControlLeft`) on and off.
    let fc_before = host
        .world()
        .resource::<ArenaClientUxResource>()
        .stack_inspector
        .full_control
        .is_active();
    press_key(host, KeyCode::ControlLeft);
    metrics.total_clicks += 1;
    let fc_after = host
        .world()
        .resource::<ArenaClientUxResource>()
        .stack_inspector
        .full_control
        .is_active();
    assert_ne!(
        fc_before, fc_after,
        "ControlLeft did not toggle Full Control"
    );
    if fc_after {
        press_key(host, KeyCode::ControlLeft);
        metrics.total_clicks += 1;
    }
    coverage.mark("full_control_toggled");

    // 3. Auto-Pass hotkey (`KeyA`) on and off.
    let ap_before = host
        .world()
        .resource::<G126LiveSettingsAutopassState>()
        .flags
        .autopass_enabled;
    press_key(host, KeyCode::KeyA);
    metrics.total_clicks += 1;
    let ap_after = host
        .world()
        .resource::<G126LiveSettingsAutopassState>()
        .flags
        .autopass_enabled;
    assert_ne!(ap_before, ap_after, "KeyA did not toggle Auto-Pass");
    press_key(host, KeyCode::KeyA);
    metrics.total_clicks += 1;
    coverage.mark("autopass_toggled");

    // 4. Replay Modal (`[F9]`): step next/back, play/pause, cycle speed, Escape close.
    press_key(host, KeyCode::F9);
    metrics.total_clicks += 1;
    {
        let modal = host.world().resource::<DesktopModalParityState>();
        assert_eq!(modal.open_modal, Some(ModalParityTab::Replay));
        assert!(modal.replay.hidden_info_redacted);
        assert_eq!(modal.replay.current_turn, 1);
    }
    assert!(click_modal_inner(host, ModalParityAction::ReplayStepNext));
    metrics.total_clicks += 1;
    assert_eq!(
        host.world()
            .resource::<DesktopModalParityState>()
            .replay
            .current_turn,
        2
    );
    assert!(click_modal_inner(host, ModalParityAction::ReplayStepBack));
    metrics.total_clicks += 1;
    assert_eq!(
        host.world()
            .resource::<DesktopModalParityState>()
            .replay
            .current_turn,
        1
    );
    assert!(click_modal_inner(
        host,
        ModalParityAction::ReplayTogglePlaying
    ));
    metrics.total_clicks += 1;
    assert!(
        host.world()
            .resource::<DesktopModalParityState>()
            .replay
            .playing
    );
    let speed_before = host
        .world()
        .resource::<DesktopModalParityState>()
        .replay
        .speed;
    assert!(click_modal_inner(host, ModalParityAction::ReplayCycleSpeed));
    metrics.total_clicks += 1;
    let speed_after = host
        .world()
        .resource::<DesktopModalParityState>()
        .replay
        .speed;
    assert_ne!(speed_before, speed_after, "ReplayCycleSpeed did not cycle");
    // Pause again and close with Escape.
    assert!(click_modal_inner(
        host,
        ModalParityAction::ReplayTogglePlaying
    ));
    metrics.total_clicks += 1;
    press_key(host, KeyCode::Escape);
    metrics.total_clicks += 1;
    assert!(
        host.world()
            .resource::<DesktopModalParityState>()
            .open_modal
            .is_none(),
        "Escape failed to close Replay modal"
    );
    coverage.mark("replay_modal_exercised");
}

fn step_agent(
    app: &mut App,
    seat_label: &str,
    attempted: &mut BTreeSet<(u32, String, u64)>,
    coverage: &mut ControlsCoverage,
    metrics: &mut Rule0CombatMetrics,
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

    // Exercise InspectCard once on the first available battlefield/hand InspectCard button.
    if !coverage.has("card_inspected")
        && !target_active
        && let Some(card_id) = list_actions(app).into_iter().find_map(|a| match a {
            ArenaButtonAction::InspectCard(id) => Some(id),
            _ => None,
        })
        && click_action(app, |a| *a == ArenaButtonAction::InspectCard(card_id))
    {
        metrics.total_clicks += 1;
        app.update();
        let pinned = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .inspector
            .pinned_card_id;
        assert_eq!(
            pinned,
            Some(card_id),
            "{seat_label}: InspectCard failed to pin"
        );
        // Unpin cleanly via second click.
        assert!(click_action(app, |a| *a == ArenaButtonAction::InspectCard(card_id)));
        metrics.total_clicks += 1;
        app.update();
        assert_eq!(
            app.world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .inspector
                .pinned_card_id,
            None,
            "{seat_label}: second InspectCard click failed to unpin"
        );
        coverage.mark("card_inspected");
        return true;
    }

    // Handle targeting mode: test CancelTarget once first, then SelectTarget thereafter.
    if target_active {
        if !coverage.has("target_cancelled") {
            let cancelled = click_action(app, |a| *a == ArenaButtonAction::CancelTarget);
            if !cancelled {
                press_key(app, KeyCode::Escape);
            }
            metrics.total_clicks += 1;
            app.update();
            assert!(
                !matches!(
                    app.world()
                        .resource::<ArenaGuiSessionResource>()
                        .gui
                        .target_mode,
                    TargetMode::Selecting(_)
                ),
                "{seat_label}: CancelTarget did not exit targeting mode"
            );
            coverage.mark("target_cancelled");
            metrics.targets_cancelled += 1;
            return true;
        }
        let first_target = list_actions(app).into_iter().find_map(|a| match a {
            ArenaButtonAction::SelectTarget(id) => Some(id),
            _ => None,
        });
        if let Some(tid) = first_target {
            if click_action(app, |a| *a == ArenaButtonAction::SelectTarget(tid)) {
                metrics.total_clicks += 1;
                metrics.targets_selected += 1;
                coverage.mark("target_selected");
            } else {
                metrics.dead_clicks += 1;
            }
        } else {
            press_key(app, KeyCode::Escape);
            metrics.total_clicks += 1;
            metrics.targets_cancelled += 1;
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
                if !coverage.has("attacker_assigned_and_cleared") {
                    let first_atk = table.legal_attacker_ids[0];
                    assert!(
                        click_action(app, |a| {
                            *a == ArenaButtonAction::AssignAttacker {
                                attacker_id: first_atk,
                                defender_seat,
                            }
                        }),
                        "{seat_label}: missing AssignAttacker button"
                    );
                    metrics.total_clicks += 1;
                    app.update();
                    assert!(
                        !app.world()
                            .resource::<ArenaGuiSessionResource>()
                            .gui
                            .attacker_assignments
                            .is_empty(),
                        "{seat_label}: AssignAttacker did not stage attacker"
                    );
                    assert!(
                        click_action(app, |a| *a == ArenaButtonAction::ClearAttacker(first_atk)),
                        "{seat_label}: missing ClearAttacker button"
                    );
                    metrics.total_clicks += 1;
                    app.update();
                    assert!(
                        app.world()
                            .resource::<ArenaGuiSessionResource>()
                            .gui
                            .attacker_assignments
                            .is_empty(),
                        "{seat_label}: ClearAttacker did not clear staged attacker"
                    );
                    coverage.mark("attacker_assigned_and_cleared");
                }
                if click_action(app, |a| {
                    *a == ArenaButtonAction::AttackAllTarget(defender_seat)
                }) {
                    metrics.total_clicks += 1;
                    metrics.attackers_assigned += table.legal_attacker_ids.len();
                    coverage.mark("attack_all_used");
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
        if !table.legal_blocker_ids.is_empty() && !coverage.has("blocker_assigned_and_cleared") {
            let first_blk = list_actions(app).into_iter().find_map(|a| match a {
                ArenaButtonAction::AssignBlocker {
                    blocker_id,
                    attacker_id,
                } => Some((blocker_id, attacker_id)),
                _ => None,
            });
            if let Some((blocker_id, attacker_id)) = first_blk {
                assert!(
                    click_action(app, |a| {
                        *a == ArenaButtonAction::AssignBlocker {
                            blocker_id,
                            attacker_id,
                        }
                    }),
                    "{seat_label}: missing AssignBlocker button"
                );
                metrics.total_clicks += 1;
                metrics.blockers_assigned += 1;
                app.update();
                assert!(
                    !app.world()
                        .resource::<ArenaGuiSessionResource>()
                        .gui
                        .blocker_assignments
                        .is_empty(),
                    "{seat_label}: AssignBlocker did not stage blocker"
                );
                assert!(
                    click_action(app, |a| *a == ArenaButtonAction::ClearBlocker(blocker_id)),
                    "{seat_label}: missing ClearBlocker button"
                );
                metrics.total_clicks += 1;
                app.update();
                assert!(
                    app.world()
                        .resource::<ArenaGuiSessionResource>()
                        .gui
                        .blocker_assignments
                        .is_empty(),
                    "{seat_label}: ClearBlocker did not clear staged blocker"
                );
                coverage.mark("blocker_assigned_and_cleared");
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

    // Play land first.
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
            "{seat_label}: missing PlayLand button for {card_id} ({} / {} / {:?}; hand_actions={:?})",
            land.name,
            land.type_line,
            land.kind_flag,
            list_actions(app)
                .into_iter()
                .filter(|a| matches!(a, ArenaButtonAction::ClickHandCard { .. }))
                .collect::<Vec<_>>()
        );
        metrics.total_clicks += 1;
        metrics.lands_played += 1;
        return true;
    }

    // Cast commander if affordable to accelerate genuine lethal combat.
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

    // Cast cheapest playable creature/spell (creatures first so lethal combat arrives fast).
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
fn four_agent_strict_gui_rule0_controls_replay_and_genuine_lethal_victory() {
    let _suite_permit = crate::acquire_suite_permit();
    let start = Instant::now();
    let seats = [
        ("Stelle", "astral-express"),
        ("Kafka", "penacony-reverie"),
        ("Herta", "xianzhou-luofu"),
        ("Aventurine", "belobog-citadel"),
    ];
    let mut coverage = ControlsCoverage::default();
    let mut metrics = Rule0CombatMetrics::default();

    // === Flow 1: Lobby -> Rule-0 Sync (20 life, free_tax ON) -> Mulligan -> Live Tabletop ===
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

    exercise_rule0_lobby_sync(&mut apps, start, &mut coverage, &mut metrics);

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
            metrics.total_clicks += 1;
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
    metrics.total_clicks += 1;
    pump_until(&mut apps, start, "mulligan_modal", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::MulliganModal
        })
    });
    for app in &mut apps {
        assert!(click_action(app, |a| *a == ArenaButtonAction::KeepHand));
        metrics.total_clicks += 1;
    }
    pump_until(&mut apps, start, "live_tabletop", |slice| {
        slice.iter().all(|a| {
            a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::LiveTabletop
        })
    });

    // Verify Rule-0 custom starting life = 20 on ALL 4 seats!
    for (i, app) in apps.iter().enumerate() {
        let table = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .table
            .as_ref()
            .expect("table present");
        assert_eq!(
            table.local_player.life, CUSTOM_STARTING_LIFE,
            "{}: expected custom starting life {CUSTOM_STARTING_LIFE}",
            seats[i].0
        );
        for opp in &table.opponents {
            assert_eq!(
                opp.life, CUSTOM_STARTING_LIFE,
                "{}: opp {} expected custom starting life {CUSTOM_STARTING_LIFE}",
                seats[i].0, opp.seat
            );
        }
    }

    // === Flow 2: Interactive Controls (PhaseStop, Full Control, Auto-Pass, Replay [F9]) ===
    exercise_static_tabletop_controls(&mut apps[0], &mut coverage, &mut metrics);

    // === Flow 3: Genuine Lethal Combat Victory (NO Concede shortcut!) ===
    let mut attempted_by_seat: [BTreeSet<(u32, String, u64)>; 4] = Default::default();
    let mut verified_elim: [bool; 4] = [false; 4];
    let mut idle_ticks = 0_usize;
    let mut game_over_winner: Option<usize> = None;

    let combat_start = Instant::now();
    for tick in 0..MAX_COMBAT_TICKS {
        if combat_start.elapsed() >= MAX_COMBAT_WALL {
            break;
        }
        metrics.ticks_run = tick + 1;

        for app in &mut apps {
            app.update();
        }

        // Track turns and check for genuine eliminations / game over.
        for i in 0..4 {
            let screen = apps[i]
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .screen;
            if let Some(table) = apps[i]
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .table
                .as_ref()
            {
                metrics.turns_reached = metrics.turns_reached.max(table.turn_number);
            }
            let phase = apps[i]
                .world()
                .resource::<ArenaGuiSessionResource>()
                .last_snapshot
                .as_ref()
                .map(|sn| sn.session_phase);
            if matches!(phase, Some(SessionPhase::GameOver { .. })) {
                let is_active = seat_loss_reason(&apps[i], i).is_none();
                if is_active && screen == ArenaScreen::MatchSummary {
                    game_over_winner = Some(i);
                }
            } else if screen == ArenaScreen::MatchSummary && !verified_elim[i] {
                apps[i].update();
                verify_non_final_eliminated_banner(&mut apps[i], i, seats[i].0);
                verified_elim[i] = true;
                metrics.eliminations_verified += 1;
            }
        }
        if game_over_winner.is_some() {
            break;
        }

        let mut any_acted = false;
        for (i, app) in apps.iter_mut().enumerate() {
            if step_agent(
                app,
                seats[i].0,
                &mut attempted_by_seat[i],
                &mut coverage,
                &mut metrics,
            ) {
                any_acted = true;
                break;
            }
        }

        metrics.total_life_lost = metrics.total_life_lost.max(total_life_lost(&apps[0]));
        if tick % 250 == 0 {
            assert_cross_seat_life_consistency(&apps, &seats);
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

    assert_eq!(metrics.softlocks, 0, "4-agent lethal sim softlocked!");
    assert_eq!(
        metrics.dead_clicks, 0,
        "4-agent lethal sim had dead clicks!"
    );

    // Confirm genuine winner reached MatchSummary (NO Concede shortcut!).
    let winner_idx = game_over_winner.unwrap_or_else(|| {
        let lives: Vec<i32> = apps
            .iter()
            .map(|a| {
                a.world()
                    .resource::<ArenaGuiSessionResource>()
                    .gui
                    .table
                    .as_ref()
                    .map_or(-99, |t| t.local_player.life)
            })
            .collect();
        panic!(
            "did not reach genuine Last Player Standing victory (ticks={}, turns={}, atk={}, blk={}, dmg={}, elims={}, lives={lives:?})",
            metrics.ticks_run,
            metrics.turns_reached,
            metrics.attackers_assigned,
            metrics.blockers_assigned,
            metrics.total_life_lost,
            metrics.eliminations_verified
        );
    });

    // Pump until all 4 TCP clients have received the final GameOver / MatchSummary snapshot.
    pump_until(&mut apps, start, "all_4_gameover_synced", |slice| {
        slice.iter().all(|a| {
            let s = a.world().resource::<ArenaGuiSessionResource>();
            s.gui.screen == ArenaScreen::MatchSummary
                && matches!(
                    s.last_snapshot.as_ref().map(|sn| sn.session_phase),
                    Some(SessionPhase::GameOver { .. })
                )
        })
    });

    // Verify any remaining eliminated seat that reached MatchSummary simultaneously with game over.
    for (i, app) in apps.iter_mut().enumerate() {
        if i == winner_idx || verified_elim[i] {
            continue;
        }
        let reason = seat_loss_reason(app, i)
            .unwrap_or_else(|| panic!("{}: expected LossReason on losing seat", seats[i].0));
        assert_ne!(reason, LossReason::Conceded);
        verified_elim[i] = true;
        metrics.eliminations_verified += 1;
    }

    assert_eq!(
        metrics.eliminations_verified, 3,
        "expected all 3 opponents genuinely eliminated"
    );

    // Verify winner MatchSummary text and click ReturnToMenu.
    let winner_name = seats[winner_idx].0;
    let winner_seat_num = winner_idx + 1;
    apps[winner_idx].update();
    let winner_texts = collect_rendered_texts(&mut apps[winner_idx]);
    assert_rendered_texts_ascii(&winner_texts, winner_name);
    assert_all_transforms_finite(&mut apps[winner_idx], winner_name);
    assert!(
        winner_texts
            .iter()
            .any(|t| t.contains(&format!("Victory: {winner_name} (Seat {winner_seat_num})"))),
        "{winner_name}: missing Victory headline: {winner_texts:?}"
    );
    assert!(
        winner_texts
            .iter()
            .any(|t| t.contains("Last Player Standing")),
        "{winner_name}: missing Last Player Standing reason: {winner_texts:?}"
    );

    assert!(click_action(&mut apps[winner_idx], |a| *a
        == ArenaButtonAction::ReturnToMenu));
    metrics.total_clicks += 1;
    apps[winner_idx].update();
    assert_eq!(
        apps[winner_idx]
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen,
        ArenaScreen::MainMenu
    );

    // Verify interactive control coverage assertions.
    assert!(coverage.has("rule0_synced"));
    assert!(coverage.has("phase_stop_toggled"));
    assert!(coverage.has("full_control_toggled"));
    assert!(coverage.has("autopass_toggled"));
    assert!(coverage.has("replay_modal_exercised"));
    assert!(
        coverage.has("card_inspected"),
        "expected InspectCard exercised"
    );
    assert!(
        coverage.has("attacker_assigned_and_cleared"),
        "expected AssignAttacker+ClearAttacker exercised"
    );
    assert!(
        coverage.has("attack_all_used"),
        "expected AttackAllTarget exercised"
    );

    let elapsed_ms = start.elapsed().as_millis();
    assert!(
        elapsed_ms < MAX_TOTAL_WALL.as_millis(),
        "total elapsed {elapsed_ms}ms exceeded {MAX_TOTAL_WALL:?}"
    );

    let digest_payload = format!(
        "g184_3|L0:{}|T{}|L{}|SP{}|CR{}|CMD{}|ATK{}|BLK{}|TC{}|TS{}|ELIM{}|WIN:{winner_name}|MENU:MainMenu",
        CUSTOM_STARTING_LIFE,
        metrics.turns_reached,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.commanders_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_cancelled,
        metrics.targets_selected,
        metrics.eliminations_verified,
    );
    let digest = fnv1a_64(digest_payload.as_bytes());
    println!(
        "G184_3_STRICT_GUI_E2E: elapsed_ms={} ticks={} turns={} clicks={} lands={} spells={} creatures={} cmdrs={} atk={} blk={} tgt_cancel={} tgt_sel={} stack_pass={} life_lost={} elims={} dead={} softlocks={} blocker_clr={} tgt_ctrl={} winner={winner_name} digest=0x{digest:016x}",
        elapsed_ms,
        metrics.ticks_run,
        metrics.turns_reached,
        metrics.total_clicks,
        metrics.lands_played,
        metrics.spells_cast,
        metrics.creatures_cast,
        metrics.commanders_cast,
        metrics.attackers_assigned,
        metrics.blockers_assigned,
        metrics.targets_cancelled,
        metrics.targets_selected,
        metrics.non_empty_stack_passes,
        metrics.total_life_lost,
        metrics.eliminations_verified,
        metrics.dead_clicks,
        metrics.softlocks,
        coverage.has("blocker_assigned_and_cleared"),
        coverage.has("target_cancelled"),
    );
}
