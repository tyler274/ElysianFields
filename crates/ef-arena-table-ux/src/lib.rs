#![forbid(unsafe_code)]
//! Headless Beyond-Arena tabletop UX, animated 3D card models, combo/token clustering,
//! and 4p Commander layout.

pub mod arrows_and_inspector;
#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod card_hover_explainer;
pub mod clustering;
pub mod complex_board_clarity_ux;
pub mod hand_and_phase;
pub mod layout;
pub mod model_3d;
pub mod stack_overlay;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::ArenaTableUxBevyPlugin;

pub use arrows_and_inspector::{
    ArrowFilterMode, ArrowKind, CardHoverInspector, DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
    HoverInspectorInput, SfxCue, TableArrow, TableArrowSet, build_arrow_set, build_hover_inspector,
    format_arrow_label,
};
pub use card_hover_explainer::{
    CardHoverExplainerInput, CardHoverExplainerTooltip, ColorblindPipBadge, ReminderFoldResult,
    build_card_hover_explainer, colorblind_pip_badge, colorblind_pip_badges_for_cost,
    fold_reminder_clauses,
};
pub use clustering::{
    ClusterError, ClusterSignature, ClusterSplitRequest, CombatRole, PermanentCluster,
    PermanentVisualSnapshot, cluster_permanents, format_count_badge, split_cluster,
};
pub use complex_board_clarity_ux::{
    ARROW_LANES_PER_SEAT, AssignedArrowLane, COMMANDER_SEAT_COUNT,
    COMPLEX_BOARD_CLARITY_KANI_HARNESS_COUNT, CollapsedTokenGroup, FoldedStackView,
    MAX_ARROW_LANES, STACK_FOLD_THRESHOLD, STACK_VISIBLE_BOTTOM_ITEMS, STACK_VISIBLE_TOP_ITEMS,
    StackFoldSummary, TOKEN_COLLAPSE_THRESHOLD, TargetingArrowSpec, TokenCollapseOutcome,
    TokenGroupInput, assign_arrow_lanes, assign_seat_arrow_lane_pure, collapse_token_count_pure,
    collapse_token_groups, compute_stack_fold_summary, fold_stack_entries,
    verify_cross_seat_lanes_disjoint,
};
pub use hand_and_phase::{
    CastZoneSource, CastabilityGlow, FullControlMode, HandCardInput, HandCardSlot, HandFanLayout,
    PeripheralCastDock, PeripheralCastItem, PhaseStepSlot, PhaseStripModel, StopPip,
    build_hand_fan, build_phase_strip, step_short_label,
};
pub use layout::{
    BattlefieldLayout, CameraFocusTarget, LandColorGroup, ManaPoolSummary, NormalizedRect,
    OpponentSeatRibbon, SeatSnapshotInput, StaticAbilityBadge, TableViewportMode,
    build_battlefield_layout,
};
pub use model_3d::{
    AnimClipState, Board3dBudget, Card3dModelState, DEFAULT_MAX_HERO_3D_MODELS,
    DEFAULT_MAX_TOTAL_3D_ENTITIES, ModelCandidate, ModelLodTier, ModelPriorityKind,
    TACTICAL_GHOST_MAX_OPACITY, TacticalClarityMode, allocate_3d_model_budgets,
};
pub use stack_overlay::{
    ComboLoopBanner, DEFAULT_LOOP_BANNER_THRESHOLD, LoopAction, StackCluster, StackOverlayLayout,
    StackSlotPlacement, StackVisualEntry, build_stack_overlay, compress_stack_lifo,
};

use serde::{Deserialize, Serialize};

/// Complete headless tabletop presentation frame serialized cleanly for native or WebAssembly clients.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArenaTableLayoutFrame {
    /// Active 3D vs tactical clarity toggle mode.
    pub clarity_mode: TacticalClarityMode,
    /// Active adaptive 3D density budget.
    pub budget: Board3dBudget,
    /// Deterministic permanent clusters across all players.
    pub clusters: Vec<PermanentCluster>,
    /// Center-screen LIFO cascading stack overlay and combo loop banners.
    pub stack_overlay: StackOverlayLayout,
    /// Adaptive 1v1 or 3-6p Commander battlefield geometry and opponent ribbons.
    pub battlefield: BattlefieldLayout,
    /// Bottom-edge fanned hand arc geometry.
    pub hand_fan: HandFanLayout,
    /// Peripheral cast dock for Graveyard / Exile / Adventure / Foretell / Command Zone.
    pub peripheral_dock: PeripheralCastDock,
    /// Horizontal 12-step phase strip with stops, full control, and mana previews.
    pub phase_strip: PhaseStripModel,
    /// Bundled hover-filtered tabletop relationship arrows.
    pub arrows: TableArrowSet,
    /// Optional Layer-modified hover inspector card.
    pub hover_inspector: Option<CardHoverInspector>,
    /// SFX cues emitted for the current frame transition.
    pub active_sfx_cues: Vec<SfxCue>,
}

impl ArenaTableLayoutFrame {
    /// Toggles [`Self::clarity_mode`], refreshes cluster champion 3D states, and emits
    /// [`SfxCue::ClarityToggleWhoosh`].
    pub fn toggle_clarity_mode(&mut self) {
        self.clarity_mode = self.clarity_mode.toggle_next();
        let candidates: Vec<ModelCandidate> = self
            .clusters
            .iter()
            .map(|cluster| {
                let priority_kind = if cluster.is_commander {
                    ModelPriorityKind::Commander
                } else if cluster.is_mythic {
                    ModelPriorityKind::MythicOrTopStack
                } else if cluster.signature.combat_role.is_active_combatant() {
                    ModelPriorityKind::ActiveCombatant
                } else if cluster.count > 1 && cluster.is_creature {
                    ModelPriorityKind::SwarmChampion
                } else if cluster.is_creature {
                    ModelPriorityKind::StandardCreature
                } else if cluster.is_land {
                    ModelPriorityKind::Land
                } else {
                    ModelPriorityKind::NonCreaturePermanent
                };

                ModelCandidate {
                    object_id: cluster.representative_id,
                    card_def_id: cluster.signature.card_def_id.clone(),
                    priority_kind,
                    is_top_of_stack: false,
                    is_hovered_or_targeted: false,
                    is_swarm_champion: cluster.count > 1,
                    anim_clip: cluster.champion_3d_model.anim_clip,
                    path_aura_id: cluster.champion_3d_model.path_aura_id.clone(),
                    power_hint: cluster.signature.effective_power.unwrap_or(0),
                }
            })
            .collect();

        let allocated = allocate_3d_model_budgets(&candidates, &self.budget, self.clarity_mode);
        for cluster in &mut self.clusters {
            if let Some(updated) = allocated
                .iter()
                .find(|state| state.object_id == cluster.representative_id)
            {
                cluster.champion_3d_model = updated.clone();
            }
        }
        if let Some(inspector) = &mut self.hover_inspector {
            if let Some(updated) = allocated
                .iter()
                .find(|state| state.object_id == inspector.object_id)
            {
                inspector.active_model_state = updated.clone();
            } else if self.clarity_mode == TacticalClarityMode::TacticalFlatOverlay {
                inspector.active_model_state.lod_tier = ModelLodTier::GhostSilhouette;
                inspector.active_model_state.mesh_opacity = 0.20;
                inspector.active_model_state.elevation_scale = 0.0;
                inspector.active_model_state.cloth_hair_lod_active = false;
            }
        }
        self.active_sfx_cues.push(SfxCue::ClarityToggleWhoosh);
    }
}
