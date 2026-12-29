//! 1,000-token clarity LOD telemetry, draw-call budget verification, and hesitation hint prioritizer.

use ef_arena_table_ux::{
    Board3dBudget, DEFAULT_LOOP_BANNER_THRESHOLD, DEFAULT_MAX_HERO_3D_MODELS,
    DEFAULT_MAX_TOTAL_3D_ENTITIES, ModelLodTier, PermanentCluster, PermanentVisualSnapshot,
    StackOverlayLayout, StackVisualEntry, TacticalClarityMode, build_stack_overlay,
    cluster_permanents,
};
use ef_bevy_table_3d::{BudgetTelemetryResource, ClarityTransitionState};
use ef_live_client_loop::{
    ActiveSessionKind, ClientEvent, ClientScreen, ClientSessionState, DEFAULT_FRAME_DELTA_TICKS,
};
use ef_mtg_tutorial::{
    DEFAULT_HESITATION_THRESHOLD_SECS, GuidanceDirector, GuidanceLevel, HintTriggerReason,
    LessonId, PlayerEvent,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::accessibility::{
    AccessibilityError, AccessibleManaToken, ColorVisionProfile, NarrationEvent,
    all_shape_glyphs_unique, build_accessible_mana_palette, build_match_narration_stream,
};

/// Default draw-call budget ceiling enforced for 1,000+ token board states.
pub const DEFAULT_MAX_DRAW_CALL_BUDGET: u32 = 128;

/// Maximum token count accepted by [`build_arena_telemetry_hud`] to bound headless evaluation.
pub const MAX_SUPPORTED_TOKEN_COUNT: u32 = 10_000;

/// Maximum hesitation interval in seconds accepted by [`build_arena_telemetry_hud`].
pub const MAX_SUPPORTED_HESITATION_SECS: u32 = 86_400;

/// Token threshold at which clarity automatically steps down from `Cinematic3d` to `CombatFocus3d`.
pub const COMBAT_FOCUS_TOKEN_THRESHOLD: u32 = 250;

/// Token threshold at which clarity automatically escalates to `TacticalFlatOverlay`.
pub const TACTICAL_FLAT_TOKEN_THRESHOLD: u32 = 800;

/// Hesitation threshold in seconds for elevated urgency hints.
pub const ELEVATED_HESITATION_SECS: u32 = 30;

/// Hesitation threshold in seconds for critical urgency hints and clarity suggestions.
pub const CRITICAL_HESITATION_SECS: u32 = 60;

/// Estimated base draw calls reserved for the HUD shell, mana tray, and phase strip.
const BASE_HUD_DRAW_CALLS: u32 = 6;
/// Estimated draw calls consumed per full hero 3D model.
const DRAW_CALLS_PER_HERO_3D: u32 = 6;
/// Estimated draw calls consumed per hologram bust 3D entity.
const DRAW_CALLS_PER_BUST_3D: u32 = 3;
/// Estimated draw calls consumed per instanced card slab or ghost cluster.
const DRAW_CALLS_PER_CLUSTER_SLAB: u32 = 1;
/// Estimated draw calls consumed per collapsed stack cluster card.
const DRAW_CALLS_PER_STACK_CLUSTER: u32 = 1;

/// Deterministic root seed used for headless HUD client-state verification.
const HUD_CLIENT_SESSION_SEED: u64 = 0x00EF_2703_0000_0001;

/// Typed errors emitted by [`build_arena_telemetry_hud`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TelemetryHudError {
    /// Token count must be within `1..=MAX_SUPPORTED_TOKEN_COUNT`.
    #[error("invalid token count {token_count} (expected 1..={max})")]
    InvalidTokenCount {
        /// Supplied token count.
        token_count: u32,
        /// Inclusive upper bound.
        max: u32,
    },
    /// Hesitation duration exceeded the maximum supported interval.
    #[error("invalid hesitation duration {hesitation_secs}s (expected 0..={max}s)")]
    InvalidHesitationSecs {
        /// Supplied hesitation duration in seconds.
        hesitation_secs: u32,
        /// Inclusive upper bound.
        max: u32,
    },
    /// Accessibility palette validation failed.
    #[error(transparent)]
    Accessibility(#[from] AccessibilityError),
    /// Headless client session transition failed.
    #[error("client session error: {0}")]
    ClientLoop(String),
    /// Snapshot synthesis failed to deserialize into upstream tabletop types.
    #[error("tabletop snapshot synthesis failed: {0}")]
    SnapshotSynthesis(String),
}

/// Prioritized coaching hint entry surfaced by the hesitation hint prioritizer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HintPriorityItem {
    /// 1-based queue rank after sorting descending by `urgency_score`.
    pub rank: u8,
    /// Trigger reason reported by [`GuidanceDirector`].
    pub trigger_reason: HintTriggerReason,
    /// Guidance tier that emitted this hint.
    pub guidance_level: GuidanceLevel,
    /// Deterministic urgency score (`higher` = shown first).
    pub urgency_score: u32,
    /// Concise coaching headline.
    pub headline: String,
    /// Plain-language actionable hint text.
    pub plain_language_hint: String,
    /// Comprehensive Rules citation backing the hint.
    pub cr_reference: String,
    /// Whether safe rewind should be surfaced alongside this hint.
    pub allow_safe_rewind: bool,
}

/// Density, clarity LOD, draw-call budget, and hesitation hint telemetry snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HudLodTelemetry {
    /// Total board tokens represented (exact even after clustering).
    pub token_count: u32,
    /// Number of rules-distinguishable visual clusters emitted by `ef-arena-table-ux`.
    pub cluster_count: u32,
    /// Active clarity mode chosen for the current token density.
    pub active_clarity_mode: TacticalClarityMode,
    /// Estimated total draw calls across HUD chrome, clustered permanents, and stack overlay.
    pub estimated_draw_calls: u32,
    /// Maximum allowed draw calls before flagging a budget violation.
    pub draw_call_budget: u32,
    /// `true` when draw calls and 3D entity counts remain within their configured budgets.
    pub budget_ok: bool,
    /// Count of clusters allocated to `ModelLodTier::Hero3dFull`.
    pub hero_3d_count: usize,
    /// Count of clusters allocated to `Hero3dFull` or `HologramBust3d`.
    pub total_3d_count: usize,
    /// Transition duration in seconds reported by `ef-bevy-table-3d`.
    pub clarity_transition_secs: f32,
    /// Raw LIFO stack entries before consecutive combo compression.
    pub stack_raw_entries: usize,
    /// Compressed LIFO stack clusters after combo compression.
    pub stack_cluster_count: usize,
    /// Number of combo loop shortcut banners emitted for the stack.
    pub loop_banner_count: usize,
    /// Prioritized adaptive coaching hints ordered highest urgency first.
    pub hint_priority_queue: Vec<HintPriorityItem>,
}

/// Complete deterministic accessibility and LOD telemetry report for the match HUD.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArenaTelemetryHudReport {
    /// Active color-vision profile.
    pub color_vision_profile: ColorVisionProfile,
    /// Reference background hex color used for WCAG contrast scoring.
    pub hud_background_hex: String,
    /// Six canonical color-vision-safe mana tokens with shape redundancy and contrast scores.
    pub mana_tokens: Vec<AccessibleManaToken>,
    /// Minimum WCAG contrast ratio (`x100`) observed across all mana tokens.
    pub min_contrast_ratio_x100: u32,
    /// `true` when every mana token uses a unique non-color shape glyph.
    pub all_shape_glyphs_unique: bool,
    /// Active client screen validated via `ef-live-client-loop`.
    pub active_screen: ClientScreen,
    /// Active session kind validated via `ef-live-client-loop`.
    pub session_kind: ActiveSessionKind,
    /// Deterministic client state digest emitted by `ef-live-client-loop`.
    pub client_digest: u64,
    /// Priority-ordered AccessKit narration events.
    pub narration_events: Vec<NarrationEvent>,
    /// 1,000-token clarity LOD telemetry and hesitation hint queue.
    pub hud_lod_telemetry: HudLodTelemetry,
    /// Headless 3D budget resource snapshot bridging `ef-bevy-table-3d`.
    pub ecs_budget_telemetry: BudgetTelemetryResource,
    /// Deterministic FNV-1a 64-bit digest covering the full report.
    pub digest: u64,
}

/// Selects the appropriate [`TacticalClarityMode`] for a given token density.
#[must_use]
pub const fn recommended_clarity_mode(token_count: u32) -> TacticalClarityMode {
    if token_count >= TACTICAL_FLAT_TOKEN_THRESHOLD {
        TacticalClarityMode::TacticalFlatOverlay
    } else if token_count >= COMBAT_FOCUS_TOKEN_THRESHOLD {
        TacticalClarityMode::CombatFocus3d
    } else {
        TacticalClarityMode::Cinematic3d
    }
}

/// Builds a complete accessibility, AccessKit narration, and clarity LOD telemetry report
/// bridging `ef-arena-table-ux`, `ef-bevy-table-3d`, `ef-mtg-tutorial`, and `ef-live-client-loop`.
pub fn build_arena_telemetry_hud(
    profile: ColorVisionProfile,
    token_count: u32,
    hesitation_secs: u32,
) -> Result<ArenaTelemetryHudReport, TelemetryHudError> {
    if token_count == 0 || token_count > MAX_SUPPORTED_TOKEN_COUNT {
        return Err(TelemetryHudError::InvalidTokenCount {
            token_count,
            max: MAX_SUPPORTED_TOKEN_COUNT,
        });
    }
    if hesitation_secs > MAX_SUPPORTED_HESITATION_SECS {
        return Err(TelemetryHudError::InvalidHesitationSecs {
            hesitation_secs,
            max: MAX_SUPPORTED_HESITATION_SECS,
        });
    }

    // 1. Validate color-vision-safe mana palette and WCAG contrast floor.
    let mana_tokens = build_accessible_mana_palette(profile)?;
    let min_contrast_ratio_x100 = mana_tokens
        .iter()
        .map(|token| token.contrast_ratio_x100)
        .min()
        .unwrap_or(0);
    let glyphs_unique = all_shape_glyphs_unique(&mana_tokens);

    // 2. Drive ef-live-client-loop into an active MatchTable session.
    let mut client = ClientSessionState::new(HUD_CLIENT_SESSION_SEED);
    client
        .apply(ClientEvent::StartSession {
            kind: ActiveSessionKind::StoryCampaign,
            target_screen: ClientScreen::MatchTable,
        })
        .map_err(|err| TelemetryHudError::ClientLoop(err.to_string()))?;
    client
        .apply(ClientEvent::StepFrame {
            delta_ticks: DEFAULT_FRAME_DELTA_TICKS,
        })
        .map_err(|err| TelemetryHudError::ClientLoop(err.to_string()))?;
    let active_screen = client.current_screen();
    let session_kind = client.active_session();
    let client_digest = client.digest();

    // 3. Build clustered battlefield & compressed LIFO stack overlay via ef-arena-table-ux.
    let active_clarity_mode = recommended_clarity_mode(token_count);
    let budget = Board3dBudget {
        max_hero_3d_models: DEFAULT_MAX_HERO_3D_MODELS,
        max_total_3d_entities: DEFAULT_MAX_TOTAL_3D_ENTITIES,
    };
    let snapshots = synthesize_token_swarm_snapshots(token_count)?;
    let clusters = cluster_permanents(&snapshots, &budget, active_clarity_mode);

    let stack_entries = synthesize_combo_stack_entries(token_count)?;
    let stack_overlay = build_stack_overlay(&stack_entries);

    // 4. Bridge ef-bevy-table-3d clarity transition and budget telemetry resource.
    let mut clarity_transition = ClarityTransitionState::default();
    clarity_transition.begin_transition(active_clarity_mode);
    let ecs_budget_telemetry = build_ecs_budget_telemetry(&clusters, &budget);

    // 5. Compute draw-call estimate and verify combined budget compliance.
    let estimated_draw_calls = estimate_draw_calls(&clusters, &stack_overlay);
    let draw_call_budget = DEFAULT_MAX_DRAW_CALL_BUDGET;
    let budget_ok = ecs_budget_telemetry.budget_ok && estimated_draw_calls <= draw_call_budget;

    // 6. Build prioritized hesitation hints using real ef-mtg-tutorial GuidanceDirector state.
    let hint_priority_queue =
        build_hesitation_hint_queue(hesitation_secs, active_clarity_mode, &stack_overlay);

    // 7. Build AccessKit narration stream sorted by priority.
    let narration_events = build_match_narration_stream(
        profile,
        active_screen,
        active_clarity_mode,
        &clusters,
        &stack_overlay,
        hesitation_secs,
    );

    let cluster_count = u32::try_from(clusters.len()).unwrap_or(u32::MAX);
    let hud_lod_telemetry = HudLodTelemetry {
        token_count,
        cluster_count,
        active_clarity_mode,
        estimated_draw_calls,
        draw_call_budget,
        budget_ok,
        hero_3d_count: ecs_budget_telemetry.hero_3d_count,
        total_3d_count: ecs_budget_telemetry.total_3d_count,
        clarity_transition_secs: clarity_transition.transition_duration_secs,
        stack_raw_entries: stack_overlay.total_raw_entries,
        stack_cluster_count: stack_overlay.clusters.len(),
        loop_banner_count: stack_overlay.loop_banners.len(),
        hint_priority_queue,
    };

    let digest = compute_report_digest(
        profile,
        &mana_tokens,
        active_screen,
        client_digest,
        &narration_events,
        &hud_lod_telemetry,
        &ecs_budget_telemetry,
    );

    Ok(ArenaTelemetryHudReport {
        color_vision_profile: profile,
        hud_background_hex: profile.background_hex().to_owned(),
        mana_tokens,
        min_contrast_ratio_x100,
        all_shape_glyphs_unique: glyphs_unique,
        active_screen,
        session_kind,
        client_digest,
        narration_events,
        hud_lod_telemetry,
        ecs_budget_telemetry,
        digest,
    })
}

/// Runs the canonical 1,000-token deuteranopia-safe HUD telemetry showcase with hesitation coaching.
#[must_use]
pub fn run_arena_telemetry_hud_showcase() -> ArenaTelemetryHudReport {
    build_arena_telemetry_hud(ColorVisionProfile::Deuteranopia, 1_000, 18)
        .expect("canonical telemetry HUD showcase parameters are always valid")
}

fn synthesize_token_swarm_snapshots(
    token_count: u32,
) -> Result<Vec<PermanentVisualSnapshot>, TelemetryHudError> {
    let mut snapshots = Vec::with_capacity(token_count as usize);

    for idx in 0..token_count {
        let object_id = u64::from(idx) + 1;
        // Partition tokens into a small number of rules-distinguishable cohorts so clustering
        // accurately mirrors real extreme token boards (commander, mythic engine, tapped/untapped
        // attacking/blocking/idle token swarms across 4 distinct archetype signatures).
        let (card_def_id, name, is_commander, is_mythic, tapped, sick, power, combat_role) =
            if idx == 0 {
                (
                    "hsr:commander:trailblazer",
                    "Stelle, Trailblazer",
                    true,
                    true,
                    "untapped",
                    "ready",
                    4,
                    serde_json::json!("idle"),
                )
            } else if idx == 1 && token_count > 1 {
                (
                    "hsr:mythic:swarmlord",
                    "Propagating Engine",
                    false,
                    true,
                    "untapped",
                    "ready",
                    5,
                    serde_json::json!("idle"),
                )
            } else {
                match idx % 4 {
                    0 => (
                        "hsr:token:curio_drone",
                        "Curio Drone Token",
                        false,
                        false,
                        "untapped",
                        "ready",
                        1,
                        serde_json::json!("idle"),
                    ),
                    1 => (
                        "hsr:token:curio_drone",
                        "Curio Drone Token",
                        false,
                        false,
                        "tapped",
                        "ready",
                        1,
                        serde_json::json!({ "attacking_player": 1 }),
                    ),
                    2 => (
                        "hsr:token:void_beetle",
                        "Void Beetle Token",
                        false,
                        false,
                        "untapped",
                        "sick",
                        2,
                        serde_json::json!("idle"),
                    ),
                    _ => (
                        "hsr:token:shield_construct",
                        "Shield Construct Token",
                        false,
                        false,
                        "untapped",
                        "ready",
                        1,
                        serde_json::json!({ "blocking": 9001 }),
                    ),
                }
            };

        let raw = serde_json::json!({
            "object_id": object_id,
            "owner": 0,
            "controller": 0,
            "card_def_id": card_def_id,
            "name": name,
            "is_token": idx >= 2,
            "is_commander": is_commander,
            "is_mythic": is_mythic,
            "is_land": false,
            "is_creature": true,
            "tapped_state": tapped,
            "summoning_sickness": sick,
            "base_power": power,
            "base_toughness": power,
            "effective_power": power,
            "effective_toughness": power,
            "marked_damage": 0,
            "counters": {},
            "keywords": [],
            "attachment_signature": [],
            "combat_role": combat_role,
            "path_aura_id": null
        });
        let snapshot: PermanentVisualSnapshot = serde_json::from_value(raw)
            .map_err(|err| TelemetryHudError::SnapshotSynthesis(err.to_string()))?;
        snapshots.push(snapshot);
    }

    Ok(snapshots)
}

fn synthesize_combo_stack_entries(
    token_count: u32,
) -> Result<Vec<StackVisualEntry>, TelemetryHudError> {
    let repeat_count = if token_count >= TACTICAL_FLAT_TOKEN_THRESHOLD {
        DEFAULT_LOOP_BANNER_THRESHOLD + 4
    } else if token_count >= COMBAT_FOCUS_TOKEN_THRESHOLD {
        DEFAULT_LOOP_BANNER_THRESHOLD
    } else {
        2
    };

    let mut entries = Vec::with_capacity(repeat_count + 1);
    for idx in 0..repeat_count {
        let stack_id = u64::try_from(repeat_count - idx + 1).unwrap_or(1);
        let raw = serde_json::json!({
            "stack_id": stack_id,
            "source_card_def": "hsr:trigger:propagation_ping",
            "controller": 0,
            "ability_id": 7,
            "target_signature": "player:1",
            "label": "Propagation Ping",
            "estimated_damage": 1,
            "estimated_life_gain": 0,
            "estimated_cards_drawn": 0,
            "seat_color_hex": "#4FB0FF"
        });
        let entry: StackVisualEntry = serde_json::from_value(raw)
            .map_err(|err| TelemetryHudError::SnapshotSynthesis(err.to_string()))?;
        entries.push(entry);
    }

    let bottom_raw = serde_json::json!({
        "stack_id": 1,
        "source_card_def": "hsr:spell:tactical_sweep",
        "controller": 1,
        "ability_id": null,
        "target_signature": "board:all",
        "label": "Tactical Sweep",
        "estimated_damage": 0,
        "estimated_life_gain": 0,
        "estimated_cards_drawn": 1,
        "seat_color_hex": "#FF9F45"
    });
    let bottom: StackVisualEntry = serde_json::from_value(bottom_raw)
        .map_err(|err| TelemetryHudError::SnapshotSynthesis(err.to_string()))?;
    entries.push(bottom);

    Ok(entries)
}

fn build_ecs_budget_telemetry(
    clusters: &[PermanentCluster],
    budget: &Board3dBudget,
) -> BudgetTelemetryResource {
    let mut hero_3d_count = 0usize;
    let mut total_3d_count = 0usize;
    let mut total_tokens_represented = 0u64;

    for cluster in clusters {
        match cluster.champion_3d_model.lod_tier {
            ModelLodTier::Hero3dFull => {
                hero_3d_count += 1;
                total_3d_count += 1;
            }
            ModelLodTier::HologramBust3d => {
                total_3d_count += 1;
            }
            ModelLodTier::TacticalCardSlab | ModelLodTier::GhostSilhouette => {}
        }
        total_tokens_represented = total_tokens_represented.saturating_add(cluster.count);
    }

    let budget_ok = hero_3d_count <= budget.max_hero_3d_models
        && total_3d_count <= budget.max_total_3d_entities;

    BudgetTelemetryResource {
        active_entities: clusters.len(),
        hero_3d_count,
        total_3d_count,
        max_hero_budget: budget.max_hero_3d_models,
        max_total_budget: budget.max_total_3d_entities,
        budget_ok,
        total_tokens_represented,
        sync_ticks: 1,
    }
}

fn estimate_draw_calls(clusters: &[PermanentCluster], stack_overlay: &StackOverlayLayout) -> u32 {
    let mut calls = BASE_HUD_DRAW_CALLS;
    for cluster in clusters {
        let cluster_calls = match cluster.champion_3d_model.lod_tier {
            ModelLodTier::Hero3dFull => DRAW_CALLS_PER_HERO_3D,
            ModelLodTier::HologramBust3d => DRAW_CALLS_PER_BUST_3D,
            ModelLodTier::TacticalCardSlab | ModelLodTier::GhostSilhouette => {
                DRAW_CALLS_PER_CLUSTER_SLAB
            }
        };
        calls = calls.saturating_add(cluster_calls);
    }
    let stack_calls = u32::try_from(stack_overlay.clusters.len())
        .unwrap_or(u32::MAX)
        .saturating_mul(DRAW_CALLS_PER_STACK_CLUSTER);
    calls.saturating_add(stack_calls)
}

fn build_hesitation_hint_queue(
    hesitation_secs: u32,
    clarity_mode: TacticalClarityMode,
    stack_overlay: &StackOverlayLayout,
) -> Vec<HintPriorityItem> {
    let mut items = Vec::new();
    let hesitation_bonus = if hesitation_secs >= CRITICAL_HESITATION_SECS {
        300
    } else if hesitation_secs >= ELEVATED_HESITATION_SECS {
        150
    } else if hesitation_secs >= DEFAULT_HESITATION_THRESHOLD_SECS {
        60
    } else {
        0
    };

    // Query real GuidanceDirector instances for both Stack and Combat lessons.
    let probes = [
        (
            GuidanceLevel::ContextualHints,
            LessonId::InstantsAndTheStack,
            240u32,
        ),
        (GuidanceLevel::HandHeld, LessonId::CombatAndBlocking, 180u32),
    ];

    for (level, lesson_id, base_score) in probes {
        let mut director = GuidanceDirector::new(level);
        if director.start_lesson(lesson_id).is_ok()
            && let Some((reason, prompt)) = director.on_player_event(PlayerEvent::Hesitated {
                elapsed_secs: hesitation_secs,
            })
        {
            items.push(HintPriorityItem {
                rank: 0,
                trigger_reason: reason,
                guidance_level: level,
                urgency_score: base_score.saturating_add(hesitation_bonus),
                headline: prompt.headline,
                plain_language_hint: prompt.plain_language_explanation,
                cr_reference: prompt.cr_reference,
                allow_safe_rewind: prompt.allow_safe_rewind,
            });
        }
    }

    // Surface combo-loop shortcut coaching when consecutive triggers exceed threshold.
    if let Some(banner) = stack_overlay.loop_banners.first() {
        let loop_urgency = 260u32.saturating_add(hesitation_bonus / 2);
        items.push(HintPriorityItem {
            rank: 0,
            trigger_reason: HintTriggerReason::ActiveLessonStep,
            guidance_level: GuidanceLevel::ContextualHints,
            urgency_score: loop_urgency,
            headline: format!("Loop Shortcut Ready: {}", banner.trigger_label),
            plain_language_hint: format!(
                "{} consecutive triggers ({}). Use Resolve All Identical or Stop at Next Distinct.",
                banner.repetition_count, banner.cumulative_summary
            ),
            cr_reference: "CR 405.5".to_owned(),
            allow_safe_rewind: hesitation_secs >= DEFAULT_HESITATION_THRESHOLD_SECS,
        });
    }

    // Surface critical hesitation clarity-overlay coaching when paused for 60s+.
    if hesitation_secs >= CRITICAL_HESITATION_SECS {
        let mode_note = if clarity_mode == TacticalClarityMode::TacticalFlatOverlay {
            "Tactical Flat Overlay is active so rules text stays dominant."
        } else {
            "Press Tab to switch to Tactical Flat Overlay for flatter silhouettes."
        };
        items.push(HintPriorityItem {
            rank: 0,
            trigger_reason: HintTriggerReason::HesitationAssist,
            guidance_level: GuidanceLevel::HandHeld,
            urgency_score: 520u32.saturating_add(hesitation_secs.min(600)),
            headline: "Take Your Time - Clarity & Rewind Available".to_owned(),
            plain_language_hint: format!(
                "Paused for {hesitation_secs}s. {mode_note} Safe rewind is enabled."
            ),
            cr_reference: "CR 117.3".to_owned(),
            allow_safe_rewind: true,
        });
    }

    items.sort_by(|a, b| {
        b.urgency_score
            .cmp(&a.urgency_score)
            .then_with(|| a.cr_reference.cmp(&b.cr_reference))
            .then_with(|| a.headline.cmp(&b.headline))
    });

    for (idx, item) in items.iter_mut().enumerate() {
        item.rank = u8::try_from(idx + 1).unwrap_or(u8::MAX);
    }

    items
}

fn compute_report_digest(
    profile: ColorVisionProfile,
    mana_tokens: &[AccessibleManaToken],
    active_screen: ClientScreen,
    client_digest: u64,
    narration_events: &[NarrationEvent],
    hud_lod: &HudLodTelemetry,
    ecs_budget: &BudgetTelemetryResource,
) -> u64 {
    let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
    let feed_bytes = |h: &mut u64, bytes: &[u8]| {
        for &byte in bytes {
            *h ^= u64::from(byte);
            *h = h.wrapping_mul(0x0100_0000_01B3);
        }
    };

    feed_bytes(&mut hash, profile.as_str().as_bytes());
    for token in mana_tokens {
        feed_bytes(&mut hash, &[token.symbol as u8]);
        feed_bytes(&mut hash, token.hex_rgb.as_bytes());
        feed_bytes(&mut hash, &token.contrast_ratio_x100.to_le_bytes());
    }
    feed_bytes(&mut hash, active_screen.as_str().as_bytes());
    feed_bytes(&mut hash, &client_digest.to_le_bytes());
    for event in narration_events {
        feed_bytes(&mut hash, &event.seq.to_le_bytes());
        feed_bytes(&mut hash, &[event.priority]);
        feed_bytes(&mut hash, event.compact_badge.as_bytes());
    }
    feed_bytes(&mut hash, &hud_lod.token_count.to_le_bytes());
    feed_bytes(&mut hash, &hud_lod.cluster_count.to_le_bytes());
    feed_bytes(&mut hash, &hud_lod.estimated_draw_calls.to_le_bytes());
    feed_bytes(&mut hash, &[u8::from(hud_lod.budget_ok)]);
    feed_bytes(
        &mut hash,
        &ecs_budget.total_tokens_represented.to_le_bytes(),
    );
    for hint in &hud_lod.hint_priority_queue {
        feed_bytes(&mut hash, &[hint.rank]);
        feed_bytes(&mut hash, &hint.urgency_score.to_le_bytes());
        feed_bytes(&mut hash, hint.cr_reference.as_bytes());
    }

    hash
}
