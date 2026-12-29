//! Compact board-clarity grouping engine collapsing 1,000+ tokens and identical permanents
//! into readable stacks with tapped, summoning-sick, and counter sub-buckets while preserving
//! every individual [`ObjectId`].

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_table_ux::{
    Board3dBudget, CombatRole, DEFAULT_MAX_HERO_3D_MODELS, DEFAULT_MAX_TOTAL_3D_ENTITIES,
    PermanentCluster, PermanentVisualSnapshot, TacticalClarityMode, cluster_permanents,
    format_count_badge,
};
use ef_arena_telemetry_hud::recommended_clarity_mode;
use ef_mtg_rules::{CardDefId, ObjectId, PlayerId, SummoningSickness, TapState};
use serde::{Deserialize, Serialize};

use crate::error::TabletopHudError;
use crate::hash_digest;

/// Counter label and count inside a sub-bucket signature.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CounterBucketSummary {
    /// Counter label (for example `"+1/+1"` or `"shield"`).
    pub label: String,
    /// Number of counters of that type on every permanent in this sub-bucket.
    pub count: u32,
}

/// Distinguishing board state shared by every permanent in a [`BoardSubBucket`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubBucketState {
    /// Tap orientation (`Untapped` or `Tapped`).
    pub tapped_state: TapState,
    /// Summoning sickness state (`Ready` or `Sick`).
    pub summoning_sickness: SummoningSickness,
    /// Sorted list of active counters shared by all members.
    pub counters: Vec<CounterBucketSummary>,
    /// Active combat assignment.
    pub combat_role: CombatRole,
    /// Effective Layer-modified power, if applicable.
    pub effective_power: Option<i32>,
    /// Effective Layer-modified toughness, if applicable.
    pub effective_toughness: Option<i32>,
    /// Marked damage this turn.
    pub marked_damage: u32,
    /// Active keyword abilities.
    pub keywords: BTreeSet<String>,
    /// Sorted attachment identifiers.
    pub attachment_signature: Vec<String>,
}

/// Rules-identical sub-bucket inside a [`GroupedPermanentStack`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardSubBucket {
    /// Deterministic bucket identifier seeded from `representative_id.0`.
    pub bucket_id: u64,
    /// Shared rules-distinguishing state.
    pub state: SubBucketState,
    /// Exact permanent count represented by this sub-bucket.
    pub count: u64,
    /// Compact count badge (e.g. `"x512"`, `"x1k"`).
    pub badge_label: String,
    /// Compact human-readable state tag (e.g. `"untapped|ready|+1/+1(2)"`).
    pub compact_state_tag: String,
    /// Representative object ID anchoring HUD focus and inspection.
    pub representative_id: ObjectId,
    /// Complete sorted list of every permanent ID in this sub-bucket.
    pub member_ids: Vec<ObjectId>,
}

/// Top-level visual stack grouping all permanents that share `(controller, card_def_id, is_token, is_commander)`.
///
/// Differences in tap state, summoning sickness, counters, damage, P/T, keywords,
/// attachments, or combat role automatically partition into distinct [`BoardSubBucket`]s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupedPermanentStack {
    /// Stable stack key derived from controller, card definition, token, and commander flags.
    pub stack_key: String,
    /// Current controller of the stack.
    pub controller: PlayerId,
    /// Card definition identifier.
    pub card_def_id: CardDefId,
    /// Player-facing permanent name.
    pub display_name: String,
    /// Whether this stack represents tokens.
    pub is_token: bool,
    /// Whether this stack represents a designated commander.
    pub is_commander: bool,
    /// Exact sum of counts across all sub-buckets.
    pub total_count: u64,
    /// Compact badge summarizing the full stack count.
    pub total_badge: String,
    /// Deterministically ordered sub-buckets covering every state variant.
    pub sub_buckets: Vec<BoardSubBucket>,
}

/// Complete lossless result emitted by [`group_board_permanents`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardGroupingResult {
    /// Recommended clarity mode computed via `ef-arena-telemetry-hud`.
    pub clarity_mode: TacticalClarityMode,
    /// Total number of input permanents.
    pub input_permanent_count: usize,
    /// Number of top-level grouped stacks.
    pub grouped_stack_count: usize,
    /// Number of rules-distinguishable sub-buckets across all stacks.
    pub sub_bucket_count: usize,
    /// Compression ratio scaled by 100 (`input / max(sub_buckets, 1) * 100`).
    pub compression_ratio_x100: u32,
    /// Deterministically ordered grouped stacks.
    pub stacks: Vec<GroupedPermanentStack>,
    /// `true` iff every input [`ObjectId`] appears exactly once in the output sub-buckets.
    pub all_member_ids_preserved: bool,
    /// Deterministic FNV-1a 64-bit digest covering the grouped board output.
    pub digest: u64,
}

impl BoardGroupingResult {
    /// Returns every preserved [`ObjectId`] in ascending order.
    #[must_use]
    pub fn all_member_ids(&self) -> Vec<ObjectId> {
        let mut ids = Vec::with_capacity(self.input_permanent_count);
        for stack in &self.stacks {
            for bucket in &stack.sub_buckets {
                ids.extend_from_slice(&bucket.member_ids);
            }
        }
        ids.sort();
        ids
    }

    /// Locates the stack and sub-bucket containing `object_id`, if present.
    #[must_use]
    pub fn find_permanent(
        &self,
        object_id: ObjectId,
    ) -> Option<(&GroupedPermanentStack, &BoardSubBucket)> {
        for stack in &self.stacks {
            for bucket in &stack.sub_buckets {
                if bucket.member_ids.binary_search(&object_id).is_ok() {
                    return Some((stack, bucket));
                }
            }
        }
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct StackGroupKey {
    controller: PlayerId,
    card_def_id: CardDefId,
    is_token: bool,
    is_commander: bool,
}

/// Groups battlefield permanents via `ef_arena_table_ux::cluster_permanents` into compact
/// stacks with tapped, summoning-sick, and counter sub-buckets, guaranteeing zero lost IDs.
pub fn group_board_permanents(
    snapshots: &[PermanentVisualSnapshot],
) -> Result<BoardGroupingResult, TabletopHudError> {
    let mut input_ids = BTreeSet::new();
    for snap in snapshots {
        if !input_ids.insert(snap.object_id) {
            return Err(TabletopHudError::DuplicatePermanentId {
                object_id: snap.object_id.0,
            });
        }
    }

    let token_hint = u32::try_from(snapshots.len()).unwrap_or(u32::MAX);
    let clarity_mode = recommended_clarity_mode(token_hint);
    let budget = Board3dBudget {
        max_hero_3d_models: DEFAULT_MAX_HERO_3D_MODELS,
        max_total_3d_entities: DEFAULT_MAX_TOTAL_3D_ENTITIES,
    };

    let clusters = cluster_permanents(snapshots, &budget, clarity_mode);
    let mut grouped: BTreeMap<StackGroupKey, (String, Vec<PermanentCluster>)> = BTreeMap::new();

    for cluster in clusters {
        let key = StackGroupKey {
            controller: cluster.signature.controller,
            card_def_id: cluster.signature.card_def_id.clone(),
            is_token: cluster.signature.is_token,
            is_commander: cluster.signature.is_commander,
        };
        let entry = grouped
            .entry(key)
            .or_insert_with(|| (cluster.display_name.clone(), Vec::new()));
        entry.1.push(cluster);
    }

    let mut stacks = Vec::with_capacity(grouped.len());
    let mut sub_bucket_count = 0usize;
    let mut output_ids = BTreeSet::new();

    for (key, (display_name, mut cluster_list)) in grouped {
        cluster_list.sort_by(|a, b| {
            tap_order(a.signature.tapped_state)
                .cmp(&tap_order(b.signature.tapped_state))
                .then_with(|| {
                    sick_order(a.signature.summoning_sickness)
                        .cmp(&sick_order(b.signature.summoning_sickness))
                })
                .then_with(|| a.signature.counters.cmp(&b.signature.counters))
                .then_with(|| a.signature.combat_role.cmp(&b.signature.combat_role))
                .then_with(|| a.representative_id.cmp(&b.representative_id))
        });

        let mut total_count = 0u64;
        let mut sub_buckets = Vec::with_capacity(cluster_list.len());

        for cluster in cluster_list {
            let counters: Vec<CounterBucketSummary> = cluster
                .signature
                .counters
                .iter()
                .map(|(label, &count)| CounterBucketSummary {
                    label: label.clone(),
                    count,
                })
                .collect();

            let compact_state_tag = format_compact_state_tag(
                cluster.signature.tapped_state,
                cluster.signature.summoning_sickness,
                &counters,
                &cluster.signature.combat_role,
            );

            for &id in &cluster.member_ids {
                let _ = output_ids.insert(id);
            }
            total_count = total_count.saturating_add(cluster.count);
            sub_bucket_count = sub_bucket_count.saturating_add(1);

            sub_buckets.push(BoardSubBucket {
                bucket_id: cluster.cluster_id,
                state: SubBucketState {
                    tapped_state: cluster.signature.tapped_state,
                    summoning_sickness: cluster.signature.summoning_sickness,
                    counters,
                    combat_role: cluster.signature.combat_role,
                    effective_power: cluster.signature.effective_power,
                    effective_toughness: cluster.signature.effective_toughness,
                    marked_damage: cluster.signature.marked_damage,
                    keywords: cluster.signature.keywords,
                    attachment_signature: cluster.signature.attachment_signature,
                },
                count: cluster.count,
                badge_label: cluster.badge_label,
                compact_state_tag,
                representative_id: cluster.representative_id,
                member_ids: cluster.member_ids,
            });
        }

        let stack_key = format!(
            "p{}:{}:tok={}:cmd={}",
            key.controller.0,
            key.card_def_id.0,
            u8::from(key.is_token),
            u8::from(key.is_commander)
        );

        stacks.push(GroupedPermanentStack {
            stack_key,
            controller: key.controller,
            card_def_id: key.card_def_id,
            display_name,
            is_token: key.is_token,
            is_commander: key.is_commander,
            total_count,
            total_badge: format_count_badge(total_count),
            sub_buckets,
        });
    }

    if input_ids != output_ids {
        return Err(TabletopHudError::LosslessGroupingViolation {
            expected: input_ids.len(),
            actual: output_ids.len(),
        });
    }

    let input_permanent_count = snapshots.len();
    let grouped_stack_count = stacks.len();
    let compression_ratio_x100 = if input_permanent_count == 0 {
        100
    } else {
        let denom = u64::try_from(sub_bucket_count.max(1)).unwrap_or(1);
        let scaled = u64::try_from(input_permanent_count)
            .unwrap_or(u64::MAX)
            .saturating_mul(100)
            / denom;
        u32::try_from(scaled).unwrap_or(u32::MAX)
    };

    let mut digest_parts = vec![
        format!("mode={clarity_mode:?}"),
        format!("in={input_permanent_count}"),
        format!("stacks={grouped_stack_count}"),
        format!("buckets={sub_bucket_count}"),
    ];
    for stack in &stacks {
        digest_parts.push(format!("S:{}={}", stack.stack_key, stack.total_count));
        for bucket in &stack.sub_buckets {
            digest_parts.push(format!(
                "B:{}:{}:{}:{}",
                bucket.bucket_id,
                bucket.count,
                bucket.compact_state_tag,
                bucket.representative_id.0
            ));
        }
    }

    Ok(BoardGroupingResult {
        clarity_mode,
        input_permanent_count,
        grouped_stack_count,
        sub_bucket_count,
        compression_ratio_x100,
        stacks,
        all_member_ids_preserved: true,
        digest: hash_digest(&digest_parts),
    })
}

const fn tap_order(state: TapState) -> u8 {
    match state {
        TapState::Untapped => 0,
        TapState::Tapped => 1,
    }
}

const fn sick_order(state: SummoningSickness) -> u8 {
    match state {
        SummoningSickness::Ready => 0,
        SummoningSickness::Sick => 1,
    }
}

fn format_compact_state_tag(
    tapped: TapState,
    sick: SummoningSickness,
    counters: &[CounterBucketSummary],
    combat_role: &CombatRole,
) -> String {
    let mut parts = Vec::with_capacity(3 + counters.len());
    parts.push(match tapped {
        TapState::Untapped => "untapped".to_owned(),
        TapState::Tapped => "tapped".to_owned(),
    });
    parts.push(match sick {
        SummoningSickness::Ready => "ready".to_owned(),
        SummoningSickness::Sick => "sick".to_owned(),
    });
    for counter in counters {
        parts.push(format!("{}({})", counter.label, counter.count));
    }
    if combat_role.is_active_combatant() {
        parts.push(match combat_role {
            CombatRole::AttackingPlayer(p) => format!("atk_p{}", p.0),
            CombatRole::AttackingPlaneswalker(id) => format!("atk_pw{}", id.0),
            CombatRole::Blocking(id) => format!("blk_{}", id.0),
            CombatRole::BlockedBy(ids) => format!("blkd_{}", ids.len()),
            CombatRole::Idle => "idle".to_owned(),
        });
    }
    parts.join("|")
}
