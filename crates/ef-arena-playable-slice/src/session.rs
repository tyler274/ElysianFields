#![forbid(unsafe_code)]
//! End-to-end headless playable arena session driving player onboarding,
//! adaptive tutorial hand-holding, live match table framing, victory settlement,
//! and rematch loops with deterministic state digests.

use bevy::MinimalPlugins;
use bevy::prelude::App;
use bevy::state::app::StatesPlugin;
use ef_arena_table_ux::{
    AnimClipState, ArenaTableLayoutFrame, ArrowFilterMode, Board3dBudget, CameraFocusTarget,
    DEFAULT_ARROW_AUTO_FILTER_THRESHOLD, DEFAULT_MAX_HERO_3D_MODELS, DEFAULT_MAX_TOTAL_3D_ENTITIES,
    FullControlMode, HandCardInput, PeripheralCastDock, PermanentVisualSnapshot, SeatSnapshotInput,
    StackVisualEntry, TableArrow, TacticalClarityMode, build_arrow_set, build_battlefield_layout,
    build_hand_fan, build_phase_strip, build_stack_overlay, cluster_permanents,
};
use ef_bevy_renderer::{CompiledEfRenderGraph, EfRendererPlugin};
use ef_bevy_table_3d::{
    BudgetTelemetryResource, PendingTableFrame, Tabletop3dRuntimePlugin, TabletopSyncEvent,
    VfxTriggerQueue,
};
use ef_live_client_loop::{
    ActiveSessionKind, ClientEvent, ClientScreen, DEFAULT_FRAME_DELTA_TICKS, LiveClientDriver,
    PlayableSessionConfig,
};
use ef_mtg_tutorial::{GuidanceDirector, GuidanceLevel, HintTriggerReason, LessonId, PlayerEvent};
use serde::{Deserialize, Serialize};

use crate::PlayableSliceError;
use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};

/// Canonical default seed for reproducible playable slice runs.
pub const DEFAULT_SLICE_SEED: u64 = 0x00A3_4002_2026_0001;

/// Canonical default player display name.
pub const DEFAULT_PLAYER_NAME: &str = "Stelle";

/// Hard upper bound on `token_count` accepted by [`build_playable_table_frame`].
pub const MAX_PLAYABLE_FRAME_TOKENS: u32 = 10_000;

/// High-level phase reached during a playable arena session run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlicePhase {
    /// Initial landing screen before onboarding.
    Onboarding,
    /// Guided tutorial lesson active with adaptive coaching.
    TutorialHandHolding,
    /// Live match table running with Bevy ECS tabletop and renderer plugins.
    LiveMatchTable,
    /// Post-match victory state after settlement and meta-progression save.
    VictorySettled,
    /// Clean second match started on rematch loop.
    RematchActive,
    /// Graceful return to title screen after rematch completion.
    ReturnedToTitle,
}

/// Deterministic summary of the adaptive tutorial hand-holding walkthrough.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent tutorial walkthrough check outcomes serialized directly in the summary."
)]
pub struct TutorialWalkthroughSummary {
    /// Lesson completed during onboarding.
    pub lesson_id: LessonId,
    /// Starting guidance level (always [`GuidanceLevel::HandHeld`] on onboarding).
    pub starting_guidance: GuidanceLevel,
    /// Guidance level after optional player-selected step-down.
    pub post_mastery_guidance: GuidanceLevel,
    /// Whether an off-goal click triggered [`HintTriggerReason::GentleRecovery`].
    pub gentle_recovery_verified: bool,
    /// Whether exceeding the hesitation threshold triggered [`HintTriggerReason::HesitationAssist`].
    pub hesitation_assist_verified: bool,
    /// Whether explicit coach press triggered [`HintTriggerReason::PlayerRequestedCoach`].
    pub on_demand_coach_verified: bool,
    /// Number of lesson steps matched and completed.
    pub steps_completed: usize,
    /// Whether a step-down recommendation was offered after clean mastery streak.
    pub step_down_recommended: Option<GuidanceLevel>,
    /// Whether the active lesson finished cleanly.
    pub lesson_complete: bool,
}

/// Deterministic summary of one live `ArenaTableLayoutFrame` + Bevy ECS match tick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchTableFrameSummary {
    /// 1-based match index (`1` = initial match, `2` = rematch).
    pub match_index: u32,
    /// Total clustered permanent entries visible on the board.
    pub cluster_count: usize,
    /// Exact total permanent count represented across all clusters.
    pub total_permanents_represented: u64,
    /// Number of fanned hand slots constructed.
    pub hand_card_count: usize,
    /// Number of phase strip slots constructed (canonical 12-step strip).
    pub phase_strip_steps: usize,
    /// Number of visible tabletop arrows after filtering.
    pub visible_arrow_count: usize,
    /// Number of stack clusters after LIFO compression.
    pub stack_cluster_count: usize,
    /// Clarity mode before toggle.
    pub initial_clarity_mode: TacticalClarityMode,
    /// Clarity mode after player toggle (`Tab` / `V`).
    pub toggled_clarity_mode: TacticalClarityMode,
    /// Whether toggling emitted `ClarityToggleWhoosh`.
    pub clarity_toggle_sfx_emitted: bool,
    /// Number of live Bevy ECS tabletop entities after `app.update()`.
    pub ecs_active_entities: usize,
    /// Exact token count tracked by Bevy `BudgetTelemetryResource`.
    pub ecs_tokens_represented: u64,
    /// Whether Bevy `BudgetTelemetryResource` stayed within density caps.
    pub ecs_budget_ok: bool,
    /// Whether the renderer plugin compiled its 6-stage `CompiledEfRenderGraph`.
    pub render_graph_node_count: usize,
    /// Number of summon trigger events emitted by the Bevy tabletop sync system.
    pub summon_triggers_emitted: usize,
    /// Deterministic digest covering this match snapshot.
    pub match_digest: u64,
}

/// End-to-end deterministic report for [`run_playable_arena_session`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent session lifecycle gate flags serialized directly in the summary."
)]
pub struct PlayableSessionReport {
    /// Root seed driving the session.
    pub seed: u64,
    /// Player display name.
    pub player_name: String,
    /// Ordered sequence of high-level slice phases traversed.
    pub phases_traversed: Vec<SlicePhase>,
    /// Distinct client screens visited across onboarding, match, victory, and rematch.
    pub screens_visited: Vec<ClientScreen>,
    /// Tutorial walkthrough verification metrics.
    pub tutorial: TutorialWalkthroughSummary,
    /// Initial match table + Bevy ECS execution summary.
    pub initial_match: MatchTableFrameSummary,
    /// Rematch table + Bevy ECS execution summary.
    pub rematch: MatchTableFrameSummary,
    /// Whether pause/resume blocked stepping and recovered cleanly inside the live match.
    pub pause_resume_verified: bool,
    /// Whether disconnect/reconnect blocked navigation/stepping and recovered cleanly.
    pub disconnect_reconnect_verified: bool,
    /// Whether all eight client mode smokes passed via `LiveClientDriver`.
    pub all_client_modes_verified: bool,
    /// Whether `rematch.match_digest != initial_match.match_digest`.
    pub rematch_reset_distinct: bool,
    /// Total client frames stepped across the full session lifecycle.
    pub total_frames: u64,
    /// Total client ticks accumulated.
    pub total_ticks: u64,
    /// Total accepted client FSM transitions.
    pub transition_count: u64,
    /// Final combined FNV-1a 64-bit session digest.
    pub session_digest: u64,
}

/// Construct a deterministic [`ArenaTableLayoutFrame`] through `ef-arena-table-ux` builders.
///
/// The `match_index` parameter seeds unique object IDs and card counts so initial match and
/// rematch frames stay cleanly distinguishable.
pub fn build_playable_table_frame(
    match_index: u32,
    token_count: u32,
    clarity_mode: TacticalClarityMode,
) -> Result<ArenaTableLayoutFrame, PlayableSliceError> {
    if token_count == 0 {
        return Err(PlayableSliceError::InvalidConfig(
            "token_count must be at least 1",
        ));
    }
    if token_count > MAX_PLAYABLE_FRAME_TOKENS {
        return Err(PlayableSliceError::InvalidConfig(
            "token_count exceeds playable slice frame cap",
        ));
    }

    let id_base = u64::from(match_index).saturating_mul(100_000);
    let mut snapshots = Vec::with_capacity(token_count as usize);
    for idx in 0..token_count {
        let object_id = id_base.saturating_add(u64::from(idx)).saturating_add(1);
        let (card_def_id, name, is_commander, is_mythic, is_token, power, aura, combat_role) =
            if idx == 0 {
                (
                    "hsr:commander:trailblazer",
                    "Trailblazer, Astral Anchor",
                    true,
                    true,
                    false,
                    4,
                    Some("path:preservation"),
                    serde_json::json!("idle"),
                )
            } else if idx == 1 && token_count > 1 {
                (
                    "hsr:mythic:express_conductor",
                    "Express Navigator",
                    false,
                    true,
                    false,
                    3,
                    Some("path:harmony"),
                    serde_json::json!("idle"),
                )
            } else {
                match idx % 3 {
                    0 => (
                        "hsr:token:curio_drone",
                        "Curio Drone Token",
                        false,
                        false,
                        true,
                        1,
                        None,
                        serde_json::json!("idle"),
                    ),
                    1 => (
                        "hsr:token:curio_drone",
                        "Curio Drone Token",
                        false,
                        false,
                        true,
                        1,
                        None,
                        serde_json::json!({ "attacking_player": 1 }),
                    ),
                    _ => (
                        "hsr:token:shield_construct",
                        "Shield Construct Token",
                        false,
                        false,
                        true,
                        1,
                        None,
                        serde_json::json!({ "blocking": id_base.saturating_add(99_999) }),
                    ),
                }
            };

        let raw = serde_json::json!({
            "object_id": object_id,
            "owner": 0,
            "controller": 0,
            "card_def_id": card_def_id,
            "name": name,
            "is_token": is_token,
            "is_commander": is_commander,
            "is_mythic": is_mythic,
            "is_land": false,
            "is_creature": true,
            "tapped_state": if idx % 3 == 1 && idx >= 2 { "tapped" } else { "untapped" },
            "summoning_sickness": "ready",
            "base_power": power,
            "base_toughness": power,
            "effective_power": power,
            "effective_toughness": power,
            "marked_damage": 0,
            "counters": {},
            "keywords": if is_commander { vec!["vigilance"] } else { vec![] },
            "attachment_signature": [],
            "combat_role": combat_role,
            "path_aura_id": aura
        });
        let snap: PermanentVisualSnapshot = serde_json::from_value(raw)
            .map_err(|err| PlayableSliceError::FrameSynthesis(err.to_string()))?;
        snapshots.push(snap);
    }

    let budget = Board3dBudget {
        max_hero_3d_models: DEFAULT_MAX_HERO_3D_MODELS,
        max_total_3d_entities: DEFAULT_MAX_TOTAL_3D_ENTITIES,
    };
    let mut clusters = cluster_permanents(&snapshots, &budget, clarity_mode);
    // Prime newly spawned hero/mythic clusters with SummonEntry so Bevy tabletop emits summon VFX.
    for cluster in &mut clusters {
        if cluster.is_commander || cluster.is_mythic {
            cluster.champion_3d_model.anim_clip = AnimClipState::SummonEntry;
            if cluster.champion_3d_model.path_aura_id.is_none() {
                cluster.champion_3d_model.path_aura_id = Some("path:preservation".to_owned());
            }
        }
    }

    let seats_raw = serde_json::json!([
        {
            "player_id": 0,
            "display_name": DEFAULT_PLAYER_NAME,
            "life": if match_index == 1 { 40 } else { 36 },
            "commander_damage_received": {},
            "hand_count": 3,
            "library_count": 88,
            "graveyard_count": if match_index == 1 { 1 } else { 4 },
            "mana_pool": { "white": 2, "blue": 1, "black": 0, "red": 0, "green": 0, "colorless": 1 },
            "static_badges": [],
            "seat_color_hex": "#4FB0FF",
            "is_active_turn": true,
            "has_priority": true
        },
        {
            "player_id": 1,
            "display_name": "Voidrangers",
            "life": if match_index == 1 { 38 } else { 24 },
            "commander_damage_received": {},
            "hand_count": 4,
            "library_count": 86,
            "graveyard_count": 2,
            "mana_pool": { "white": 0, "blue": 0, "black": 1, "red": 1, "green": 0, "colorless": 0 },
            "static_badges": ["tax"],
            "seat_color_hex": "#FF9F45",
            "is_active_turn": false,
            "has_priority": false
        }
    ]);
    let seats: Vec<SeatSnapshotInput> = serde_json::from_value(seats_raw)
        .map_err(|err| PlayableSliceError::FrameSynthesis(err.to_string()))?;
    let local_player = seats[0].player_id;
    let battlefield =
        build_battlefield_layout(local_player, &seats, &clusters, CameraFocusTarget::Overview);

    let hand_raw = serde_json::json!([
        {
            "object_id": id_base.saturating_add(50_001),
            "card_def_id": "hsr:spell:starlight_ward",
            "title": "Starlight Ward",
            "mana_cost_label": "{W}",
            "glow": "castable_now_blue",
            "is_hovered": false
        },
        {
            "object_id": id_base.saturating_add(50_002),
            "card_def_id": "hsr:spell:phase_shift",
            "title": "Phase Shift",
            "mana_cost_label": "{1}{U}",
            "glow": "castable_with_auto_tap_cyan",
            "is_hovered": true
        },
        {
            "object_id": id_base.saturating_add(50_003),
            "card_def_id": "hsr:spell:stellar_nova",
            "title": "Stellar Nova",
            "mana_cost_label": "{3}{W}{U}",
            "glow": "mana_short_amber",
            "is_hovered": false
        }
    ]);
    let hand_inputs: Vec<HandCardInput> = serde_json::from_value(hand_raw)
        .map_err(|err| PlayableSliceError::FrameSynthesis(err.to_string()))?;
    let hand_fan = build_hand_fan(&hand_inputs);

    let active_step = serde_json::from_value(serde_json::json!("precombat_main"))
        .map_err(|err| PlayableSliceError::FrameSynthesis(err.to_string()))?;
    let phase_strip = build_phase_strip(
        active_step,
        local_player,
        &[],
        FullControlMode::Off,
        Vec::new(),
        Vec::new(),
    );

    let stack_raw = serde_json::json!([
        {
            "stack_id": id_base.saturating_add(901),
            "source_card_def": "hsr:trigger:astral_echo",
            "controller": 0,
            "ability_id": 11,
            "target_signature": "player:1",
            "label": "Astral Echo",
            "estimated_damage": 1,
            "estimated_life_gain": 0,
            "estimated_cards_drawn": 0,
            "seat_color_hex": "#4FB0FF"
        },
        {
            "stack_id": id_base.saturating_add(900),
            "source_card_def": "hsr:trigger:astral_echo",
            "controller": 0,
            "ability_id": 11,
            "target_signature": "player:1",
            "label": "Astral Echo",
            "estimated_damage": 1,
            "estimated_life_gain": 0,
            "estimated_cards_drawn": 0,
            "seat_color_hex": "#4FB0FF"
        }
    ]);
    let stack_entries: Vec<StackVisualEntry> = serde_json::from_value(stack_raw)
        .map_err(|err| PlayableSliceError::FrameSynthesis(err.to_string()))?;
    let stack_overlay = build_stack_overlay(&stack_entries);

    let arrow_raw = serde_json::json!([
        {
            "arrow_id": id_base.saturating_add(701),
            "kind": "attack_red",
            "source_cluster_id": clusters.first().map(|c| c.cluster_id),
            "source_object_id": id_base.saturating_add(1),
            "target_player_id": 1,
            "target_object_id": null,
            "count": u64::from(token_count.max(1)),
            "total_damage": i32::try_from(token_count).unwrap_or(i32::MAX),
            "is_lethal": token_count >= 38,
            "label": format!("x{token_count} -> Seat 2"),
            "is_highlighted": true
        }
    ]);
    let raw_arrows: Vec<TableArrow> = serde_json::from_value(arrow_raw)
        .map_err(|err| PlayableSliceError::FrameSynthesis(err.to_string()))?;
    let arrows = build_arrow_set(
        &raw_arrows,
        ArrowFilterMode::AllActive,
        DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
        None,
    );

    Ok(ArenaTableLayoutFrame {
        clarity_mode,
        budget,
        clusters,
        stack_overlay,
        battlefield,
        hand_fan,
        peripheral_dock: PeripheralCastDock::default(),
        phase_strip,
        arrows,
        hover_inspector: None,
        active_sfx_cues: Vec::new(),
    })
}

/// Runs the adaptive tutorial hand-holding walkthrough for [`LessonId::ManaAndCasting`].
pub fn run_tutorial_walkthrough() -> Result<TutorialWalkthroughSummary, PlayableSliceError> {
    let mut director = GuidanceDirector::new(GuidanceLevel::HandHeld);
    director.start_lesson(LessonId::ManaAndCasting)?;

    // 1. Wrong action triggers gentle recovery coaching.
    let recovery = director.on_player_event(PlayerEvent::WrongAction {
        attempted_label: "Cast spell without mana".to_owned(),
        reason: "no lands are tapped yet".to_owned(),
    });
    let gentle_recovery_verified = matches!(recovery, Some((HintTriggerReason::GentleRecovery, _)));

    // 2. Hesitation past threshold triggers hesitation assist.
    let hesitate = director.on_player_event(PlayerEvent::Hesitated {
        elapsed_secs: director.hesitation_threshold_secs() + 2,
    });
    let hesitation_assist_verified =
        matches!(hesitate, Some((HintTriggerReason::HesitationAssist, _)));

    // 3. Explicit hint button triggers on-demand coach prompt.
    let coach = director.on_player_event(PlayerEvent::AskedForHint);
    let on_demand_coach_verified =
        matches!(coach, Some((HintTriggerReason::PlayerRequestedCoach, _)));

    // 4. Complete every step in the active lesson cleanly.
    let expected_steps = director
        .active_lesson_spec()
        .map(|lesson| lesson.steps.len())
        .unwrap_or(0);
    let mut steps_completed = 0usize;
    let mut step_down_recommended = None;

    while let Some(step) = director.current_step() {
        let step_id = step.step_id.clone();
        let _ = director.on_player_event(PlayerEvent::MatchedGoal { step_id });
        steps_completed = steps_completed.saturating_add(1);
        if step_down_recommended.is_none() {
            step_down_recommended = director.recommended_step_down();
        }
    }

    let lesson_complete = director.is_lesson_complete() && steps_completed == expected_steps;
    if !lesson_complete {
        return Err(PlayableSliceError::TutorialIncomplete {
            lesson: LessonId::ManaAndCasting.slug().to_owned(),
        });
    }

    // 5. Simulate optional player-chosen step-down after mastery without losing progress.
    if let Some(next_tier) = step_down_recommended {
        director.set_guidance_level(next_tier);
    }

    Ok(TutorialWalkthroughSummary {
        lesson_id: LessonId::ManaAndCasting,
        starting_guidance: GuidanceLevel::HandHeld,
        post_mastery_guidance: director.guidance_level(),
        gentle_recovery_verified,
        hesitation_assist_verified,
        on_demand_coach_verified,
        steps_completed,
        step_down_recommended,
        lesson_complete,
    })
}

/// Runs one match frame through a headless upstream Bevy `0.20.1` `App` with both
/// [`Tabletop3dRuntimePlugin`] and [`EfRendererPlugin`].
fn execute_match_frame_in_bevy(
    match_index: u32,
    token_count: u32,
) -> Result<MatchTableFrameSummary, PlayableSliceError> {
    let mut frame =
        build_playable_table_frame(match_index, token_count, TacticalClarityMode::Cinematic3d)?;
    let initial_clarity_mode = frame.clarity_mode;
    let cluster_count = frame.clusters.len();
    let total_permanents_represented: u64 = frame.clusters.iter().map(|c| c.count).sum();
    let hand_card_count = frame.hand_fan.slots.len();
    let phase_strip_steps = frame.phase_strip.steps.len();
    let visible_arrow_count = frame.arrows.visible_arrows.len();
    let stack_cluster_count = frame.stack_overlay.clusters.len();

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        Tabletop3dRuntimePlugin,
        EfRendererPlugin::default(),
    ));

    // Ingest initial frame into headless Bevy ECS and tick two deterministic updates.
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame.clone());
    app.update();
    app.update();

    let summon_triggers_emitted = app
        .world()
        .resource::<VfxTriggerQueue>()
        .events
        .iter()
        .filter(|ev| matches!(ev, TabletopSyncEvent::SummonTriggered { .. }))
        .count();

    // Exercise player clarity toggle (`Tab` / `V`) and feed the toggled frame back into Bevy.
    frame.toggle_clarity_mode();
    let toggled_clarity_mode = frame.clarity_mode;
    let clarity_toggle_sfx_emitted = !frame.active_sfx_cues.is_empty();
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame);
    app.update();

    let budget_res = app.world().resource::<BudgetTelemetryResource>().clone();
    let render_graph_node_count = app
        .world()
        .resource::<CompiledEfRenderGraph>()
        .execution_order
        .len();

    let mut match_digest = FNV1A_OFFSET_BASIS_64;
    match_digest = fnv1a_64_update(match_digest, &match_index.to_le_bytes());
    match_digest = fnv1a_64_update(match_digest, &token_count.to_le_bytes());
    match_digest = fnv1a_64_update(match_digest, &(cluster_count as u64).to_le_bytes());
    match_digest = fnv1a_64_update(match_digest, &total_permanents_represented.to_le_bytes());
    match_digest = fnv1a_64_update(match_digest, &(hand_card_count as u64).to_le_bytes());
    match_digest = fnv1a_64_update(
        match_digest,
        &(budget_res.active_entities as u64).to_le_bytes(),
    );
    match_digest = fnv1a_64_update(
        match_digest,
        &budget_res.total_tokens_represented.to_le_bytes(),
    );
    match_digest = fnv1a_64_update(match_digest, &[u8::from(budget_res.budget_ok)]);
    match_digest = fnv1a_64_update(
        match_digest,
        &(render_graph_node_count as u64).to_le_bytes(),
    );
    match_digest = fnv1a_64_update(
        match_digest,
        &(summon_triggers_emitted as u64).to_le_bytes(),
    );

    Ok(MatchTableFrameSummary {
        match_index,
        cluster_count,
        total_permanents_represented,
        hand_card_count,
        phase_strip_steps,
        visible_arrow_count,
        stack_cluster_count,
        initial_clarity_mode,
        toggled_clarity_mode,
        clarity_toggle_sfx_emitted,
        ecs_active_entities: budget_res.active_entities,
        ecs_tokens_represented: budget_res.total_tokens_represented,
        ecs_budget_ok: budget_res.budget_ok,
        render_graph_node_count,
        summon_triggers_emitted,
        match_digest,
    })
}

/// Execute the full end-to-end playable arena session:
/// onboarding -> tutorial hand-holding -> live match table -> victory settlement -> rematch -> title.
pub fn run_playable_arena_session(
    seed: u64,
    player_name: impl Into<String>,
) -> Result<PlayableSessionReport, PlayableSliceError> {
    let player_name = player_name.into();
    let mut phases_traversed = Vec::with_capacity(6);

    // 1. Player onboarding via LiveClientDriver.
    phases_traversed.push(SlicePhase::Onboarding);
    let mut driver = LiveClientDriver::new(PlayableSessionConfig {
        seed,
        player_name: player_name.clone(),
        guidance_enabled: true,
    });
    let _ = driver.step_frame(DEFAULT_FRAME_DELTA_TICKS)?;
    let _ = driver.run_deckbuilder_smoke()?;
    let _ = driver.run_story_campaign_smoke()?;
    let _ = driver.run_roguelike_smoke()?;
    let _ = driver.run_pvpve_smoke()?;
    let _ = driver.run_commander_lobby_smoke()?;

    // 2. Adaptive tutorial hand-holding.
    phases_traversed.push(SlicePhase::TutorialHandHolding);
    let tutorial = run_tutorial_walkthrough()?;

    // 3. Live match table (Match 1) + pause/resume + theater disconnect/reconnect checks.
    phases_traversed.push(SlicePhase::LiveMatchTable);
    let _ = driver.run_match_table_smoke()?;
    let initial_match = execute_match_frame_in_bevy(1, 24)?;

    let _ = driver.dispatch(ClientEvent::Pause)?;
    let pause_blocked = driver.step_frame(DEFAULT_FRAME_DELTA_TICKS).is_err();
    let _ = driver.dispatch(ClientEvent::ResumeFromPause)?;
    let pause_resume_verified =
        pause_blocked && driver.step_frame(DEFAULT_FRAME_DELTA_TICKS).is_ok();

    let _ = driver.run_stage3d_theater_smoke()?;
    let _ = driver.dispatch(ClientEvent::Disconnect {
        reason: "simulated_slice_drop".to_owned(),
    })?;
    let nav_blocked = driver
        .dispatch(ClientEvent::NavigateTo {
            screen: ClientScreen::MetaProgress,
        })
        .is_err();
    let step_blocked = driver.step_frame(DEFAULT_FRAME_DELTA_TICKS).is_err();
    let _ = driver.dispatch(ClientEvent::Reconnect)?;
    let disconnect_reconnect_verified =
        nav_blocked && step_blocked && driver.step_frame(DEFAULT_FRAME_DELTA_TICKS).is_ok();

    // 4. Victory settlement -> spectator broadcast + meta progression save envelope.
    phases_traversed.push(SlicePhase::VictorySettled);
    let _ = driver.run_spectator_broadcast_smoke()?;
    let _ = driver.run_meta_progress_smoke()?;
    let all_client_modes_verified = driver.smoke_summary().all_verified();

    // 5. Rematch loop (Match 2) with fresh session start and distinct table snapshot.
    phases_traversed.push(SlicePhase::RematchActive);
    let _ = driver.dispatch(ClientEvent::StartSession {
        kind: ActiveSessionKind::StoryCampaign,
        target_screen: ClientScreen::MatchTable,
    })?;
    let _ = driver.step_frame(DEFAULT_FRAME_DELTA_TICKS)?;
    let rematch = execute_match_frame_in_bevy(2, 42)?;
    let rematch_reset_distinct = rematch.match_digest != initial_match.match_digest;

    // 6. Clean exit back to Title.
    phases_traversed.push(SlicePhase::ReturnedToTitle);
    let _ = driver.dispatch(ClientEvent::ExitToTitle)?;

    let mut session_digest = FNV1A_OFFSET_BASIS_64;
    session_digest = fnv1a_64_update(session_digest, &seed.to_le_bytes());
    session_digest = fnv1a_64_update(session_digest, player_name.as_bytes());
    session_digest = fnv1a_64_update(session_digest, &driver.final_digest().to_le_bytes());
    session_digest = fnv1a_64_update(session_digest, &initial_match.match_digest.to_le_bytes());
    session_digest = fnv1a_64_update(session_digest, &rematch.match_digest.to_le_bytes());
    session_digest = fnv1a_64_update(
        session_digest,
        &(tutorial.steps_completed as u64).to_le_bytes(),
    );
    session_digest = fnv1a_64_update(
        session_digest,
        &[
            u8::from(pause_resume_verified),
            u8::from(disconnect_reconnect_verified),
            u8::from(all_client_modes_verified),
            u8::from(rematch_reset_distinct),
        ],
    );

    Ok(PlayableSessionReport {
        seed,
        player_name,
        phases_traversed,
        screens_visited: driver.screens_visited().to_vec(),
        tutorial,
        initial_match,
        rematch,
        pause_resume_verified,
        disconnect_reconnect_verified,
        all_client_modes_verified,
        rematch_reset_distinct,
        total_frames: driver.state().frame_index(),
        total_ticks: driver.state().total_ticks(),
        transition_count: driver.state().transition_count(),
        session_digest,
    })
}
