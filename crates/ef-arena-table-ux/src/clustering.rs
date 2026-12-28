//! Extreme combo and token clustering with exact rules-distinguishable signatures and split-on-interact.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{CardDefId, ObjectId, PlayerId, SummoningSickness, TapState};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::model_3d::{
    AnimClipState, Board3dBudget, Card3dModelState, ModelCandidate, ModelPriorityKind,
    TacticalClarityMode, allocate_3d_model_budgets,
};

/// Active combat assignment distinguishing otherwise identical permanents.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CombatRole {
    /// Not currently participating in combat.
    #[default]
    Idle,
    /// Attacking the specified opponent seat.
    AttackingPlayer(PlayerId),
    /// Attacking the specified planeswalker or battle object.
    AttackingPlaneswalker(ObjectId),
    /// Blocking the specified attacker object.
    Blocking(ObjectId),
    /// Being blocked by the specified ordered blockers.
    BlockedBy(Vec<ObjectId>),
}

impl CombatRole {
    /// Returns `true` when this role participates actively in combat.
    #[must_use]
    pub const fn is_active_combatant(&self) -> bool {
        !matches!(self, Self::Idle)
    }

    /// Maps a combat role to the most appropriate 3D animation clip.
    #[must_use]
    pub const fn default_anim_clip(&self) -> AnimClipState {
        match self {
            Self::Idle => AnimClipState::Idle,
            Self::AttackingPlayer(_) | Self::AttackingPlaneswalker(_) | Self::BlockedBy(_) => {
                AnimClipState::AttackStrike
            }
            Self::Blocking(_) => AnimClipState::BlockBrace,
        }
    }
}

/// Complete visual and rules-distinguishable snapshot for one battlefield permanent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Card classification flags can co-occur (e.g., token creature land commander) and mirror the public snapshot contract."
)]
pub struct PermanentVisualSnapshot {
    /// Unique object ID of this permanent.
    pub object_id: ObjectId,
    /// Original owner of the permanent.
    pub owner: PlayerId,
    /// Current controller of the permanent.
    pub controller: PlayerId,
    /// Card definition identifier.
    pub card_def_id: CardDefId,
    /// Display name shown on badges and inspectors.
    pub name: String,
    /// Whether this permanent is a token.
    pub is_token: bool,
    /// Whether this permanent is a designated commander.
    pub is_commander: bool,
    /// Whether this permanent is mythic rarity for hero priority.
    pub is_mythic: bool,
    /// Whether this permanent is a land.
    pub is_land: bool,
    /// Whether this permanent is a creature.
    pub is_creature: bool,
    /// Current tap orientation.
    pub tapped_state: TapState,
    /// Summoning sickness state.
    pub summoning_sickness: SummoningSickness,
    /// Printed base power, if applicable.
    pub base_power: Option<i32>,
    /// Printed base toughness, if applicable.
    pub base_toughness: Option<i32>,
    /// Layer-modified effective power, if applicable.
    pub effective_power: Option<i32>,
    /// Layer-modified effective toughness, if applicable.
    pub effective_toughness: Option<i32>,
    /// Marked combat or spell damage this turn.
    pub marked_damage: u32,
    /// Active counters mapped by counter label to quantity.
    pub counters: BTreeMap<String, u32>,
    /// Active effective keyword abilities.
    pub keywords: BTreeSet<String>,
    /// Canonical list of attached equipment/aura identifiers.
    pub attachment_signature: Vec<String>,
    /// Current combat role.
    pub combat_role: CombatRole,
    /// Optional Path aura identifier for 3D VFX presentation.
    pub path_aura_id: Option<String>,
}

/// Exact rules-distinguishable key for permanent clustering.
///
/// Any difference in owner, controller, commander status, token status, tap state,
/// summoning sickness, effective P/T, marked damage, counters, keywords, attachments,
/// or combat role produces a distinct signature and automatically un-clusters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ClusterSignature {
    /// Owner of the permanents.
    pub owner: PlayerId,
    /// Current controller of the permanents.
    pub controller: PlayerId,
    /// Card definition identifier.
    pub card_def_id: CardDefId,
    /// Token vs printed card flag.
    pub is_token: bool,
    /// Commander flag preventing accidental merging with non-commander clones.
    pub is_commander: bool,
    /// Current tap orientation.
    pub tapped_state: TapState,
    /// Summoning sickness status.
    pub summoning_sickness: SummoningSickness,
    /// Effective Layer-modified power.
    pub effective_power: Option<i32>,
    /// Effective Layer-modified toughness.
    pub effective_toughness: Option<i32>,
    /// Marked damage this turn.
    pub marked_damage: u32,
    /// Exact counter map.
    pub counters: BTreeMap<String, u32>,
    /// Exact active keyword set.
    pub keywords: BTreeSet<String>,
    /// Sorted attachment signature so identical attachment multisets stay deterministic.
    pub attachment_signature: Vec<String>,
    /// Current combat assignment.
    pub combat_role: CombatRole,
}

impl Ord for ClusterSignature {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let tap_ord = |t: TapState| match t {
            TapState::Untapped => 0u8,
            TapState::Tapped => 1u8,
        };
        let sick_ord = |s: SummoningSickness| match s {
            SummoningSickness::Ready => 0u8,
            SummoningSickness::Sick => 1u8,
        };
        self.owner
            .cmp(&other.owner)
            .then_with(|| self.controller.cmp(&other.controller))
            .then_with(|| self.card_def_id.cmp(&other.card_def_id))
            .then_with(|| self.is_token.cmp(&other.is_token))
            .then_with(|| self.is_commander.cmp(&other.is_commander))
            .then_with(|| tap_ord(self.tapped_state).cmp(&tap_ord(other.tapped_state)))
            .then_with(|| {
                sick_ord(self.summoning_sickness).cmp(&sick_ord(other.summoning_sickness))
            })
            .then_with(|| self.effective_power.cmp(&other.effective_power))
            .then_with(|| self.effective_toughness.cmp(&other.effective_toughness))
            .then_with(|| self.marked_damage.cmp(&other.marked_damage))
            .then_with(|| self.counters.cmp(&other.counters))
            .then_with(|| self.keywords.cmp(&other.keywords))
            .then_with(|| self.attachment_signature.cmp(&other.attachment_signature))
            .then_with(|| self.combat_role.cmp(&other.combat_role))
    }
}

impl PartialOrd for ClusterSignature {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl ClusterSignature {
    /// Builds a normalized [`ClusterSignature`] from a [`PermanentVisualSnapshot`].
    #[must_use]
    pub fn from_snapshot(snapshot: &PermanentVisualSnapshot) -> Self {
        let mut normalized_attachments = snapshot.attachment_signature.clone();
        normalized_attachments.sort();

        let normalized_counters: BTreeMap<String, u32> = snapshot
            .counters
            .iter()
            .filter(|(_, count)| **count > 0)
            .map(|(k, v)| (k.clone(), *v))
            .collect();

        let mut combat_role = snapshot.combat_role.clone();
        if let CombatRole::BlockedBy(ref mut blockers) = combat_role {
            blockers.sort();
        }

        Self {
            owner: snapshot.owner,
            controller: snapshot.controller,
            card_def_id: snapshot.card_def_id.clone(),
            is_token: snapshot.is_token,
            is_commander: snapshot.is_commander,
            tapped_state: snapshot.tapped_state,
            summoning_sickness: snapshot.summoning_sickness,
            effective_power: snapshot.effective_power,
            effective_toughness: snapshot.effective_toughness,
            marked_damage: snapshot.marked_damage,
            counters: normalized_counters,
            keywords: snapshot.keywords.clone(),
            attachment_signature: normalized_attachments,
            combat_role,
        }
    }
}

/// Clustered stack of rules-identical permanents rendered with a single champion 3D model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Carries independent expansion and permanent classification flags used by layout and LOD refresh."
)]
pub struct PermanentCluster {
    /// Stable cluster identifier (seeded from `representative_id.0`).
    pub cluster_id: u64,
    /// Exact signature shared by every member of this cluster.
    pub signature: ClusterSignature,
    /// Representative object ID anchoring the cluster badge and 3D model.
    pub representative_id: ObjectId,
    /// All individual object IDs grouped in this cluster (sorted ascending).
    pub member_ids: Vec<ObjectId>,
    /// Total count of permanents represented (exact even for massive token swarms).
    pub count: u64,
    /// Compact display badge (e.g., `x12`, `x1.5k`, `x1M`).
    pub badge_label: String,
    /// Allocated 3D model state for the champion representing this cluster.
    pub champion_3d_model: Card3dModelState,
    /// Whether the player has expanded this cluster in the UI.
    pub is_expanded: bool,
    /// Human-readable display name.
    pub display_name: String,
    /// Whether members are commanders.
    pub is_commander: bool,
    /// Whether members are mythic rarity.
    pub is_mythic: bool,
    /// Whether members are lands.
    pub is_land: bool,
    /// Whether members are creatures.
    pub is_creature: bool,
}

/// Request to split `split_count` members out of an existing cluster into a new [`CombatRole`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClusterSplitRequest {
    /// Cluster identifier to split.
    pub cluster_id: u64,
    /// Number of permanents to peel off into the new role.
    pub split_count: u64,
    /// New combat role assigned to the split-off subset.
    pub new_role: CombatRole,
}

/// Errors produced when attempting to split a [`PermanentCluster`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ClusterError {
    /// No cluster with the requested identifier exists.
    #[error("cluster {cluster_id} not found")]
    ClusterNotFound {
        /// Missing cluster identifier.
        cluster_id: u64,
    },
    /// Split count was zero or exceeded the available permanents in the cluster.
    #[error("invalid split count {requested} for cluster {cluster_id} (available: {available})")]
    InvalidSplitCount {
        /// Target cluster identifier.
        cluster_id: u64,
        /// Requested count to split.
        requested: u64,
        /// Permanents currently inside the cluster.
        available: u64,
    },
}

/// Formats a compact count badge (`x12`, `x1.5k`, `x1M`, `x1.2B`).
#[must_use]
pub fn format_count_badge(count: u64) -> String {
    if count < 1_000 {
        format!("x{count}")
    } else if count < 1_000_000 {
        format_scaled_badge(count, 1_000, 'k')
    } else if count < 1_000_000_000 {
        format_scaled_badge(count, 1_000_000, 'M')
    } else {
        format_scaled_badge(count, 1_000_000_000, 'B')
    }
}

fn format_scaled_badge(count: u64, divisor: u64, suffix: char) -> String {
    let whole = count / divisor;
    let tenths = ((count % divisor) * 10) / divisor;
    if tenths == 0 {
        format!("x{whole}{suffix}")
    } else {
        format!("x{whole}.{tenths}{suffix}")
    }
}

/// Groups rules-identical permanents into deterministic [`PermanentCluster`]s and allocates
/// 3D model budgets across cluster champions.
#[must_use]
pub fn cluster_permanents(
    snapshots: &[PermanentVisualSnapshot],
    budget: &Board3dBudget,
    clarity_mode: TacticalClarityMode,
) -> Vec<PermanentCluster> {
    let mut grouped: BTreeMap<ClusterSignature, Vec<&PermanentVisualSnapshot>> = BTreeMap::new();
    for snapshot in snapshots {
        let sig = ClusterSignature::from_snapshot(snapshot);
        grouped.entry(sig).or_default().push(snapshot);
    }

    let mut raw_groups: Vec<(ClusterSignature, Vec<&PermanentVisualSnapshot>)> =
        grouped.into_iter().collect();
    for (_, members) in &mut raw_groups {
        members.sort_by_key(|snap| snap.object_id);
    }

    let candidates: Vec<ModelCandidate> = raw_groups
        .iter()
        .map(|(sig, members)| {
            let rep = members[0];
            let count = members.len() as u64;
            let priority_kind = if rep.is_commander {
                ModelPriorityKind::Commander
            } else if rep.is_mythic {
                ModelPriorityKind::MythicOrTopStack
            } else if sig.combat_role.is_active_combatant() {
                ModelPriorityKind::ActiveCombatant
            } else if count > 1 && rep.is_creature {
                ModelPriorityKind::SwarmChampion
            } else if rep.is_creature {
                ModelPriorityKind::StandardCreature
            } else if rep.is_land {
                ModelPriorityKind::Land
            } else {
                ModelPriorityKind::NonCreaturePermanent
            };

            ModelCandidate {
                object_id: rep.object_id,
                card_def_id: rep.card_def_id.clone(),
                priority_kind,
                is_top_of_stack: false,
                is_hovered_or_targeted: false,
                is_swarm_champion: count > 1,
                anim_clip: sig.combat_role.default_anim_clip(),
                path_aura_id: rep.path_aura_id.clone(),
                power_hint: sig.effective_power.unwrap_or(0),
            }
        })
        .collect();

    let allocated_models = allocate_3d_model_budgets(&candidates, budget, clarity_mode);
    let model_by_id: BTreeMap<ObjectId, Card3dModelState> = allocated_models
        .into_iter()
        .map(|state| (state.object_id, state))
        .collect();

    let mut clusters: Vec<PermanentCluster> = raw_groups
        .into_iter()
        .filter_map(|(signature, members)| {
            let rep = members[0];
            let representative_id = rep.object_id;
            let count = members.len() as u64;
            let member_ids = members.iter().map(|snap| snap.object_id).collect();
            let champion_3d_model = model_by_id.get(&representative_id)?.clone();

            Some(PermanentCluster {
                cluster_id: representative_id.0,
                signature,
                representative_id,
                member_ids,
                count,
                badge_label: format_count_badge(count),
                champion_3d_model,
                is_expanded: false,
                display_name: rep.name.clone(),
                is_commander: rep.is_commander,
                is_mythic: rep.is_mythic,
                is_land: rep.is_land,
                is_creature: rep.is_creature,
            })
        })
        .collect();

    clusters.sort_by(|a, b| {
        (
            a.signature.controller,
            !a.is_commander,
            !a.is_creature,
            a.is_land,
            &a.signature.card_def_id,
            a.representative_id,
        )
            .cmp(&(
                b.signature.controller,
                !b.is_commander,
                !b.is_creature,
                b.is_land,
                &b.signature.card_def_id,
                b.representative_id,
            ))
    });

    clusters
}

/// Splits `request.split_count` permanents out of `request.cluster_id` into `request.new_role`,
/// conserving the exact total count (`k + (N - k) == N`).
pub fn split_cluster(
    clusters: &[PermanentCluster],
    request: &ClusterSplitRequest,
) -> Result<Vec<PermanentCluster>, ClusterError> {
    let Some(target_idx) = clusters
        .iter()
        .position(|cluster| cluster.cluster_id == request.cluster_id)
    else {
        return Err(ClusterError::ClusterNotFound {
            cluster_id: request.cluster_id,
        });
    };

    let target = &clusters[target_idx];
    if request.split_count == 0 || request.split_count > target.count {
        return Err(ClusterError::InvalidSplitCount {
            cluster_id: request.cluster_id,
            requested: request.split_count,
            available: target.count,
        });
    }

    let mut result = clusters.to_vec();
    let mut normalized_role = request.new_role.clone();
    if let CombatRole::BlockedBy(ref mut blockers) = normalized_role {
        blockers.sort();
    }

    if request.split_count == target.count {
        let moving = &mut result[target_idx];
        moving.signature.combat_role = normalized_role.clone();
        moving.champion_3d_model.anim_clip = normalized_role.default_anim_clip();
        return Ok(result);
    }

    let remaining_count = target.count - request.split_count;
    let take_ids = usize::try_from(request.split_count)
        .unwrap_or(usize::MAX)
        .min(target.member_ids.len());
    let split_start = target.member_ids.len().saturating_sub(take_ids);

    let mut split_member_ids = target.member_ids[split_start..].to_vec();
    split_member_ids.sort();
    let remaining_member_ids = target.member_ids[..split_start].to_vec();

    let new_rep_id = split_member_ids
        .first()
        .copied()
        .unwrap_or_else(|| next_synthetic_object_id(clusters));
    let new_cluster_id = next_unique_cluster_id(clusters, new_rep_id.0);

    let mut split_signature = target.signature.clone();
    split_signature.combat_role = normalized_role.clone();

    let mut split_model = target.champion_3d_model.clone();
    split_model.object_id = new_rep_id;
    split_model.anim_clip = normalized_role.default_anim_clip();

    let split_cluster_entry = PermanentCluster {
        cluster_id: new_cluster_id,
        signature: split_signature,
        representative_id: new_rep_id,
        member_ids: split_member_ids,
        count: request.split_count,
        badge_label: format_count_badge(request.split_count),
        champion_3d_model: split_model,
        is_expanded: false,
        display_name: target.display_name.clone(),
        is_commander: target.is_commander,
        is_mythic: target.is_mythic,
        is_land: target.is_land,
        is_creature: target.is_creature,
    };

    let remaining = &mut result[target_idx];
    remaining.member_ids = remaining_member_ids;
    remaining.count = remaining_count;
    remaining.badge_label = format_count_badge(remaining_count);

    result.insert(target_idx + 1, split_cluster_entry);
    Ok(result)
}

fn next_synthetic_object_id(clusters: &[PermanentCluster]) -> ObjectId {
    let max_id = clusters
        .iter()
        .flat_map(|c| c.member_ids.iter().copied().chain([c.representative_id]))
        .map(|id| id.0)
        .max()
        .unwrap_or(0);
    ObjectId(max_id.saturating_add(1))
}

fn next_unique_cluster_id(clusters: &[PermanentCluster], preferred: u64) -> u64 {
    if !clusters.iter().any(|c| c.cluster_id == preferred) {
        return preferred;
    }
    let max_id = clusters.iter().map(|c| c.cluster_id).max().unwrap_or(0);
    if max_id < u64::MAX {
        return max_id + 1;
    }
    let used: BTreeSet<u64> = clusters.iter().map(|c| c.cluster_id).collect();
    (0..u64::MAX)
        .find(|candidate| !used.contains(candidate))
        .unwrap_or(0)
}
