//! Animated 3D card models, tactical clarity toggles, and deterministic LOD budget allocation.

use std::cmp::Reverse;

use ef_mtg_rules::{CardDefId, ObjectId};
use serde::{Deserialize, Serialize};

/// Default maximum count of full hero 3D character models on the board simultaneously.
pub const DEFAULT_MAX_HERO_3D_MODELS: usize = 12;

/// Default maximum count of elevated 3D entities (`Hero3dFull` + `HologramBust3d`).
pub const DEFAULT_MAX_TOTAL_3D_ENTITIES: usize = 32;

/// Upper bound on mesh opacity when [`TacticalClarityMode::TacticalFlatOverlay`] is active.
pub const TACTICAL_GHOST_MAX_OPACITY: f32 = 0.25;

/// Mesh fidelity tier assigned to a board permanent or stack showcase.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum ModelLodTier {
    /// Full animated 3D hero rig with cloth/hair secondary simulation.
    Hero3dFull,
    /// Lightweight elevated 3D holographic bust.
    HologramBust3d,
    /// Crisp angled 2.5D tactical card slab without full character mesh.
    #[default]
    TacticalCardSlab,
    /// Low-opacity flat ghost silhouette keeping rules text and counters dominant.
    GhostSilhouette,
}

impl ModelLodTier {
    /// Returns `true` when this tier consumes a full hero 3D rig slot.
    #[must_use]
    pub const fn is_hero_3d(self) -> bool {
        matches!(self, Self::Hero3dFull)
    }

    /// Returns `true` when this tier consumes a 3D entity budget slot (`Hero3dFull` or `HologramBust3d`).
    #[must_use]
    pub const fn is_3d_entity(self) -> bool {
        matches!(self, Self::Hero3dFull | Self::HologramBust3d)
    }
}

/// Animation clip currently active on a card's 3D model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnimClipState {
    /// Dramatic entrance burst when entering the battlefield.
    SummonEntry,
    /// Subtle breathing or hover idle loop.
    #[default]
    Idle,
    /// Casting or activating an ability channel pose.
    CastChannel,
    /// Forward lunge during attack declaration or combat damage.
    AttackStrike,
    /// Defensive stance when blocking an attacker.
    BlockBrace,
    /// Recoil reaction after taking marked damage.
    TakeHit,
    /// High-impact mythic or commander ultimate burst.
    UltimateBurst,
    /// Dissolve fade when destroyed, sacrificed, or exiled.
    DestructionDissolve,
}

/// Instant viewport clarity mode toggled via `Tab` / `V`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TacticalClarityMode {
    /// Full cinematic 3D presentation with maximum permitted hero models.
    #[default]
    Cinematic3d,
    /// Highlights active combatants, commanders, and top-of-stack while dimming background models.
    CombatFocus3d,
    /// Drops every 3D mesh to a translucent flat silhouette so rules text and stats dominate.
    TacticalFlatOverlay,
}

impl TacticalClarityMode {
    /// Cycles deterministically to the next clarity mode (`Tab` / `V` toggle).
    #[must_use]
    pub const fn toggle_next(self) -> Self {
        match self {
            Self::Cinematic3d => Self::CombatFocus3d,
            Self::CombatFocus3d => Self::TacticalFlatOverlay,
            Self::TacticalFlatOverlay => Self::Cinematic3d,
        }
    }
}

/// Adaptive density caps preventing frame drops even during 1,000+ token swarms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board3dBudget {
    /// Maximum number of simultaneous [`ModelLodTier::Hero3dFull`] rigs.
    pub max_hero_3d_models: usize,
    /// Maximum number of simultaneous 3D entities (`Hero3dFull` + `HologramBust3d`).
    pub max_total_3d_entities: usize,
}

impl Default for Board3dBudget {
    fn default() -> Self {
        Self {
            max_hero_3d_models: DEFAULT_MAX_HERO_3D_MODELS,
            max_total_3d_entities: DEFAULT_MAX_TOTAL_3D_ENTITIES,
        }
    }
}

/// Strict priority band used by [`allocate_3d_model_budgets`].
///
/// Ordering guarantees: Commanders > Mythics/Top-of-Stack > Active Attackers/Blockers >
/// Hovered/Targeted > Swarm Champions > Standard Creatures > Non-Creature Permanents > Lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelPriorityKind {
    /// Basic or nonbasic land.
    Land,
    /// Artifact, enchantment, or other non-creature permanent.
    NonCreaturePermanent,
    /// Ordinary creature permanent.
    StandardCreature,
    /// Representative champion for a clustered swarm of identical tokens/permanents.
    SwarmChampion,
    /// Permanent currently hovered or targeted by a spell/ability.
    HoveredOrTargeted,
    /// Creature actively attacking or blocking in combat.
    ActiveCombatant,
    /// Mythic permanent or item currently on top of the stack.
    MythicOrTopStack,
    /// Designated Commander permanent.
    Commander,
}

impl ModelPriorityKind {
    /// Base priority band score separating distinct tiers cleanly.
    #[must_use]
    pub const fn band_score(self) -> u32 {
        match self {
            Self::Commander => 8_000,
            Self::MythicOrTopStack => 7_000,
            Self::ActiveCombatant => 6_000,
            Self::HoveredOrTargeted => 5_000,
            Self::SwarmChampion => 4_000,
            Self::StandardCreature => 3_000,
            Self::NonCreaturePermanent => 2_000,
            Self::Land => 1_000,
        }
    }
}

/// Input candidate evaluated by [`allocate_3d_model_budgets`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCandidate {
    /// Unique object ID of the card or token champion.
    pub object_id: ObjectId,
    /// Card definition identifier.
    pub card_def_id: CardDefId,
    /// Priority tier classification.
    pub priority_kind: ModelPriorityKind,
    /// Whether this entry is currently on top of the LIFO stack.
    pub is_top_of_stack: bool,
    /// Whether the player is hovering or targeting this object.
    pub is_hovered_or_targeted: bool,
    /// Whether this object represents a multi-permanent cluster.
    pub is_swarm_champion: bool,
    /// Desired animation clip.
    pub anim_clip: AnimClipState,
    /// Optional Path aura identifier used by VFX presentation layers.
    pub path_aura_id: Option<String>,
    /// Optional power hint used solely for deterministic intra-band tie-breaking.
    pub power_hint: i32,
}

impl ModelCandidate {
    /// Computes the deterministic priority score used to rank LOD allocation.
    #[must_use]
    pub fn compute_priority_score(&self) -> u32 {
        let mut effective_band = self.priority_kind;
        if self.is_top_of_stack && effective_band < ModelPriorityKind::MythicOrTopStack {
            effective_band = ModelPriorityKind::MythicOrTopStack;
        }
        if self.is_hovered_or_targeted && effective_band < ModelPriorityKind::HoveredOrTargeted {
            effective_band = ModelPriorityKind::HoveredOrTargeted;
        }
        if self.is_swarm_champion && effective_band < ModelPriorityKind::SwarmChampion {
            effective_band = ModelPriorityKind::SwarmChampion;
        }

        let intra_bonus = u32::from(self.is_top_of_stack) * 400
            + u32::from(self.is_hovered_or_targeted) * 200
            + u32::from(self.is_swarm_champion) * 100
            + u32::try_from(self.power_hint.clamp(0, 99)).unwrap_or(0);

        effective_band.band_score() + intra_bonus
    }
}

/// Allocated headless 3D model presentation state for one object or cluster champion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Card3dModelState {
    /// Unique object ID represented by this model.
    pub object_id: ObjectId,
    /// Card definition identifier.
    pub card_def_id: CardDefId,
    /// Assigned mesh LOD tier under the active density budget.
    pub lod_tier: ModelLodTier,
    /// Active animation clip.
    pub anim_clip: AnimClipState,
    /// Mesh opacity normalized to `0.0..=1.0`.
    pub mesh_opacity: f32,
    /// Vertical elevation multiplier (`0.0` when flattened in tactical overlay).
    pub elevation_scale: f32,
    /// Optional Path aura identifier inherited from the permanent.
    pub path_aura_id: Option<String>,
    /// Whether cloth/hair secondary simulation LOD should run for this model.
    pub cloth_hair_lod_active: bool,
    /// Deterministic allocation priority score.
    pub priority_score: u32,
}

/// Deterministically allocates 3D model LOD tiers while strictly respecting `budget`.
///
/// Guarantees:
/// - `hero_count <= budget.max_hero_3d_models`
/// - `hero_count + hologram_bust_count <= budget.max_total_3d_entities`
/// - In [`TacticalClarityMode::TacticalFlatOverlay`], every model drops to
///   [`ModelLodTier::GhostSilhouette`] with `mesh_opacity <= 0.25` and `elevation_scale == 0.0`.
#[must_use]
pub fn allocate_3d_model_budgets(
    candidates: &[ModelCandidate],
    budget: &Board3dBudget,
    clarity_mode: TacticalClarityMode,
) -> Vec<Card3dModelState> {
    let mut ranked: Vec<(u32, ObjectId, &ModelCandidate)> = candidates
        .iter()
        .map(|candidate| {
            (
                candidate.compute_priority_score(),
                candidate.object_id,
                candidate,
            )
        })
        .collect();

    ranked.sort_by_key(|(score, object_id, _)| (Reverse(*score), *object_id));

    let effective_total_cap = budget.max_total_3d_entities;
    let effective_hero_cap = budget.max_hero_3d_models.min(effective_total_cap);

    let mut hero_used = 0usize;
    let mut total_3d_used = 0usize;
    let mut out = Vec::with_capacity(ranked.len());

    for (priority_score, _object_id, candidate) in ranked {
        let (lod_tier, mesh_opacity, elevation_scale, cloth_hair_lod_active): (
            ModelLodTier,
            f32,
            f32,
            bool,
        ) = match clarity_mode {
            TacticalClarityMode::TacticalFlatOverlay => {
                (ModelLodTier::GhostSilhouette, 0.20, 0.0, false)
            }
            TacticalClarityMode::Cinematic3d => {
                let tier = choose_budgeted_tier(
                    candidate,
                    effective_hero_cap,
                    effective_total_cap,
                    &mut hero_used,
                    &mut total_3d_used,
                );
                let (opacity, elevation) = match tier {
                    ModelLodTier::Hero3dFull => (1.0, 1.0),
                    ModelLodTier::HologramBust3d => (0.92, 0.72),
                    ModelLodTier::TacticalCardSlab => (0.90, 0.18),
                    ModelLodTier::GhostSilhouette => (0.45, 0.0),
                };
                (tier, opacity, elevation, tier == ModelLodTier::Hero3dFull)
            }
            TacticalClarityMode::CombatFocus3d => {
                let is_focal = matches!(
                    candidate.priority_kind,
                    ModelPriorityKind::Commander
                        | ModelPriorityKind::MythicOrTopStack
                        | ModelPriorityKind::ActiveCombatant
                ) || candidate.is_top_of_stack
                    || candidate.is_hovered_or_targeted;
                let tier = choose_budgeted_tier(
                    candidate,
                    effective_hero_cap,
                    effective_total_cap,
                    &mut hero_used,
                    &mut total_3d_used,
                );
                let (opacity, elevation) = if is_focal {
                    match tier {
                        ModelLodTier::Hero3dFull => (1.0, 1.0),
                        ModelLodTier::HologramBust3d => (0.95, 0.75),
                        ModelLodTier::TacticalCardSlab => (0.95, 0.20),
                        ModelLodTier::GhostSilhouette => (0.50, 0.0),
                    }
                } else {
                    match tier {
                        ModelLodTier::Hero3dFull => (0.65, 0.55),
                        ModelLodTier::HologramBust3d => (0.58, 0.40),
                        ModelLodTier::TacticalCardSlab => (0.55, 0.10),
                        ModelLodTier::GhostSilhouette => (0.30, 0.0),
                    }
                };
                let cloth = is_focal && tier == ModelLodTier::Hero3dFull;
                (tier, opacity, elevation, cloth)
            }
        };

        out.push(Card3dModelState {
            object_id: candidate.object_id,
            card_def_id: candidate.card_def_id.clone(),
            lod_tier,
            anim_clip: candidate.anim_clip,
            mesh_opacity: mesh_opacity.clamp(0.0, 1.0),
            elevation_scale,
            path_aura_id: candidate.path_aura_id.clone(),
            cloth_hair_lod_active,
            priority_score,
        });
    }

    out
}

fn choose_budgeted_tier(
    candidate: &ModelCandidate,
    hero_cap: usize,
    total_3d_cap: usize,
    hero_used: &mut usize,
    total_3d_used: &mut usize,
) -> ModelLodTier {
    let eligible_for_hero = !matches!(candidate.priority_kind, ModelPriorityKind::Land)
        || candidate.is_hovered_or_targeted;
    let eligible_for_bust = !matches!(candidate.priority_kind, ModelPriorityKind::Land)
        || candidate.is_hovered_or_targeted;

    if eligible_for_hero && *hero_used < hero_cap && *total_3d_used < total_3d_cap {
        *hero_used += 1;
        *total_3d_used += 1;
        ModelLodTier::Hero3dFull
    } else if eligible_for_bust && *total_3d_used < total_3d_cap {
        *total_3d_used += 1;
        ModelLodTier::HologramBust3d
    } else if matches!(candidate.priority_kind, ModelPriorityKind::Land) {
        ModelLodTier::GhostSilhouette
    } else {
        ModelLodTier::TacticalCardSlab
    }
}
