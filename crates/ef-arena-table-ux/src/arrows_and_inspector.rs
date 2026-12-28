//! Bundled hover-filtered arrows, Layer-modified hover inspector, and SFX cues.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{CardDefId, ObjectId, PlayerId};
use serde::{Deserialize, Serialize};

use crate::clustering::format_count_badge;
use crate::model_3d::Card3dModelState;

/// Default active arrow count above which [`ArrowFilterMode::AllActive`] auto-filters to
/// [`ArrowFilterMode::HoveredOrActiveOnly`] to prevent visual spaghetti.
pub const DEFAULT_ARROW_AUTO_FILTER_THRESHOLD: usize = 6;

/// Visual arrow category on the tabletop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArrowKind {
    /// Crimson attack declaration arrow.
    AttackRed,
    /// Cyan blocker assignment arrow.
    BlockCyan,
    /// Gold spell/activated target arrow.
    SpellTargetGold,
    /// Purple triggered ability source-to-target link arrow.
    TriggerLinkPurple,
}

/// Filtering strategy controlling how many arrows render simultaneously.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ArrowFilterMode {
    /// Show every active arrow (auto-switches when exceeding `auto_filter_threshold`).
    #[default]
    AllActive,
    /// Show only highlighted, hovered, or lethal arrows.
    HoveredOrActiveOnly,
    /// Show only attack and block arrows.
    CombatOnly,
}

/// Single (or cluster-bundled) relationship arrow rendered across the board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableArrow {
    /// Unique arrow identifier.
    pub arrow_id: u64,
    /// Semantic arrow color/kind.
    pub kind: ArrowKind,
    /// Optional source cluster ID when bundled across a swarm.
    pub source_cluster_id: Option<u64>,
    /// Representative source object ID.
    pub source_object_id: ObjectId,
    /// Target player seat, if targeting a player.
    pub target_player_id: Option<PlayerId>,
    /// Target object ID, if targeting a permanent or stack item.
    pub target_object_id: Option<ObjectId>,
    /// Number of bundled attackers/sources represented by this single arrow.
    pub count: u64,
    /// Total combined damage represented by this arrow bundle.
    pub total_damage: i32,
    /// Whether this arrow represents lethal damage against its target.
    pub is_lethal: bool,
    /// Compact bundled label (e.g. `"x12 -> Seat 2 | 36 dmg [LETHAL]"`).
    pub label: String,
    /// Whether this arrow is explicitly highlighted by focus or combat preview.
    pub is_highlighted: bool,
}

const fn is_control_or_invisible_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x00..=0x1F
            | 0x7F..=0x9F
            | 0x00AD
            | 0x061C
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2069
            | 0xFEFF
    )
}

/// Formats a crisp bundled arrow label matching tabletop clarity conventions.
#[must_use]
pub fn format_arrow_label(
    count: u64,
    target_label: &str,
    total_damage: i32,
    is_lethal: bool,
) -> String {
    let clean_target: String = target_label
        .chars()
        .filter(|&ch| !is_control_or_invisible_char(ch))
        .collect();
    let badge = format_count_badge(count);
    let lethal_tag = if is_lethal { " [LETHAL]" } else { "" };
    if total_damage > 0 {
        format!("{badge} -> {clean_target} | {total_damage} dmg{lethal_tag}")
    } else {
        format!("{badge} -> {clean_target}{lethal_tag}")
    }
}

/// Filtered set of tabletop arrows with auto-spaghetti protection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableArrowSet {
    /// Mode requested by the player or shell.
    pub requested_filter_mode: ArrowFilterMode,
    /// Mode actually enforced after checking `auto_filter_threshold`.
    pub effective_filter_mode: ArrowFilterMode,
    /// Threshold above which `AllActive` auto-filters to `HoveredOrActiveOnly`.
    pub auto_filter_threshold: usize,
    /// Total arrows supplied before filtering.
    pub total_unfiltered_count: usize,
    /// Visible arrows remaining after filtering.
    pub visible_arrows: Vec<TableArrow>,
    /// Number of suppressed arrows hidden for clarity.
    pub hidden_count: usize,
}

/// Filters `all_arrows`, automatically switching to [`ArrowFilterMode::HoveredOrActiveOnly`]
/// when `requested_mode == ArrowFilterMode::AllActive` and arrow count exceeds `auto_filter_threshold`.
#[must_use]
pub fn build_arrow_set(
    all_arrows: &[TableArrow],
    requested_mode: ArrowFilterMode,
    auto_filter_threshold: usize,
    hovered_id: Option<u64>,
) -> TableArrowSet {
    let effective_filter_mode = if requested_mode == ArrowFilterMode::AllActive
        && all_arrows.len() > auto_filter_threshold
    {
        ArrowFilterMode::HoveredOrActiveOnly
    } else {
        requested_mode
    };

    let visible_arrows: Vec<TableArrow> = match effective_filter_mode {
        ArrowFilterMode::AllActive => all_arrows.to_vec(),
        ArrowFilterMode::CombatOnly => all_arrows
            .iter()
            .filter(|arrow| matches!(arrow.kind, ArrowKind::AttackRed | ArrowKind::BlockCyan))
            .cloned()
            .collect(),
        ArrowFilterMode::HoveredOrActiveOnly => all_arrows
            .iter()
            .filter(|arrow| {
                let matches_hover = hovered_id.is_some_and(|id| {
                    arrow.source_cluster_id == Some(id)
                        || arrow.source_object_id.0 == id
                        || arrow.target_object_id.is_some_and(|obj| obj.0 == id)
                        || arrow.target_player_id.is_some_and(|p| u64::from(p.0) == id)
                });
                // Always keep lethal threats visible even while hovering another object.
                arrow.is_highlighted || arrow.is_lethal || matches_hover
            })
            .cloned()
            .collect(),
    };

    let hidden_count = all_arrows.len().saturating_sub(visible_arrows.len());
    TableArrowSet {
        requested_filter_mode: requested_mode,
        effective_filter_mode,
        auto_filter_threshold,
        total_unfiltered_count: all_arrows.len(),
        visible_arrows,
        hidden_count,
    }
}

/// Discrete audio SFX cue emitted alongside UI transitions and combat events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SfxCue {
    /// Crisp crystalline tap sound for mana sources.
    ManaClink,
    /// Grounded thud when a heavy creature enters or strikes.
    CreatureHeavyThud,
    /// Dramatic cut-in stinger for mythic ETB moments.
    MythicEtbCutIn,
    /// Light harmonic chime when a trigger queues onto the stack.
    TriggerChime,
    /// Subtle sweep when advancing steps or phases.
    PhaseShift,
    /// Voiced commander entrance or combat bark.
    CommanderVoiceLine,
    /// Tactile click when splitting a token cluster.
    SwarmSplitClick,
    /// Airy filter whoosh when toggling 3D/Tactical clarity mode.
    ClarityToggleWhoosh,
}

/// Hover inspection card comparing printed base stats against live Layer-modified values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardHoverInspector {
    /// Inspected object ID.
    pub object_id: ObjectId,
    /// Card definition identifier.
    pub card_def_id: CardDefId,
    /// Display name.
    pub name: String,
    /// Printed base power, if applicable.
    pub base_power: Option<i32>,
    /// Printed base toughness, if applicable.
    pub base_toughness: Option<i32>,
    /// Live Layer-modified effective power, if applicable.
    pub effective_power: Option<i32>,
    /// Live Layer-modified effective toughness, if applicable.
    pub effective_toughness: Option<i32>,
    /// Keywords gained through continuous effects, counters, or equipment.
    pub added_keywords: BTreeSet<String>,
    /// Printed keywords stripped by continuous effects.
    pub removed_keywords: BTreeSet<String>,
    /// Active counters on this object.
    pub counters: BTreeMap<String, u32>,
    /// Accumulated commander tax for re-casting this commander.
    pub commander_tax: u32,
    /// Optional SFX cue triggered by inspecting or surfacing this card.
    pub active_sfx_cue: Option<SfxCue>,
    /// Current 3D model presentation state for this object.
    pub active_model_state: Card3dModelState,
}

/// Input parameters for [`build_hover_inspector`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HoverInspectorInput {
    /// Inspected object ID.
    pub object_id: ObjectId,
    /// Card definition identifier.
    pub card_def_id: CardDefId,
    /// Display name.
    pub name: String,
    /// Printed base power.
    pub base_power: Option<i32>,
    /// Printed base toughness.
    pub base_toughness: Option<i32>,
    /// Layer-modified effective power.
    pub effective_power: Option<i32>,
    /// Layer-modified effective toughness.
    pub effective_toughness: Option<i32>,
    /// Printed base keyword set.
    pub base_keywords: BTreeSet<String>,
    /// Live Layer-modified keyword set.
    pub effective_keywords: BTreeSet<String>,
    /// Active counters.
    pub counters: BTreeMap<String, u32>,
    /// Commander tax amount.
    pub commander_tax: u32,
    /// Optional SFX cue to emit.
    pub active_sfx_cue: Option<SfxCue>,
    /// Active 3D model state.
    pub active_model_state: Card3dModelState,
}

/// Builds a [`CardHoverInspector`] computing exact added and removed keyword diffs.
#[must_use]
pub fn build_hover_inspector(input: HoverInspectorInput) -> CardHoverInspector {
    let added_keywords = input
        .effective_keywords
        .difference(&input.base_keywords)
        .cloned()
        .collect();
    let removed_keywords = input
        .base_keywords
        .difference(&input.effective_keywords)
        .cloned()
        .collect();

    CardHoverInspector {
        object_id: input.object_id,
        card_def_id: input.card_def_id,
        name: input.name,
        base_power: input.base_power,
        base_toughness: input.base_toughness,
        effective_power: input.effective_power,
        effective_toughness: input.effective_toughness,
        added_keywords,
        removed_keywords,
        counters: input.counters,
        commander_tax: input.commander_tax,
        active_sfx_cue: input.active_sfx_cue,
        active_model_state: input.active_model_state,
    }
}
