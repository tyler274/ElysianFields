//! Wave AB clean-room MTG/Commander mechanics kernel
//! (`g183_facedown_zcc_partners_views`).
//!
//! Covers 4 CR-cited mechanic pillars while reusing existing `ef-mtg-rules` types:
//! 1. **Casey Multi-Mode Cast Triggers, Psychatog Pump/Discard & Draw-Untap Combos
//!    (CR 601, 602, 701.8)**.
//! 2. **Face-Down Morph/Manifest Characteristics, Morph Image Numbers &
//!    Public-vs-Hidden View Projection (CR 708.2a, 701.34, 400.2)** reusing
//!    [`FaceDownCardKind`], [`FaceDownMethod`], [`FaceDownPermanentState`], and
//!    [`ImageNumberRecord`].
//! 3. **Zone Change Counter (ZCC), Original Card Data Preservation & Token/Card
//!    Image Lists (CR 400.7, 707.2, 111)** reusing [`ZoneTransitionRecord`],
//!    [`transition_object_cr400_7`], [`ImageNumberRecord`], and [`verify_image_number`].
//! 4. **Partner-With Boosts, Playable-Ability Enumeration, Tournament Simulation &
//!    Inequality Checks (CR 702.124, 601.2, 100.6)**.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::g158_morph_mutate_classes_split::{
    FaceDownCardKind, FaceDownMethod, FaceDownPermanentState,
};
use crate::g175_combat_artifacts_graveyard_zones::{
    ZoneTransitionRecord, transition_object_cr400_7,
};
use crate::g181_factories_combos_state_lifecycle::{ImageNumberRecord, verify_image_number};
use crate::ids::{ObjectId, PlayerId};
use crate::zones::ZoneKind;

// ============================================================================
// 1. Casey Multi-Mode Cast, Psychatog Pump/Discard & Draw-Untap (CR 601, 602, 701.8)
// ============================================================================

/// Cast mode for multi-mode trigger-copy and alternative-cost spells (`castCasey`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseyCastMode {
    /// Standard casting cost with 1 cast trigger.
    Standard,
    /// Cast with an extra triggered copy placed on the stack.
    WithTriggerCopy,
    /// Cast with a 2-mana alternative reduction floored at 0.
    ReducedAlternative,
    /// Cast at instant timing while maintaining standard cost and trigger.
    FlashTiming,
}

/// Specification for a multi-mode cast sequence (`castCasey`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaseyCastSpec {
    /// Name of the spell being cast.
    pub spell_name: String,
    /// Base mana value before mode adjustments.
    pub base_mv: u32,
    /// Casting mode selected.
    pub mode: CaseyCastMode,
    /// Number of declared targets.
    pub target_count: usize,
}

/// Outcome of executing a multi-mode cast (`castCasey`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaseyCastOutcome {
    /// Number of cast triggers queued on the stack.
    pub triggers_queued: usize,
    /// Effective mana value paid after mode adjustments.
    pub effective_mv: u32,
    /// True when the declared target count satisfies the spell (`>= 1` and `<= 2`).
    pub targets_valid: bool,
    /// Total stack entries produced (spell + triggers).
    pub stack_entries: usize,
}

/// Evaluates a multi-mode spell cast and its resulting stack triggers (CR 601.2).
#[must_use]
pub const fn cast_casey(spec: &CaseyCastSpec) -> CaseyCastOutcome {
    let targets_valid = spec.target_count >= 1 && spec.target_count <= 2;
    if !targets_valid {
        return CaseyCastOutcome {
            triggers_queued: 0,
            effective_mv: spec.base_mv,
            targets_valid: false,
            stack_entries: 0,
        };
    }
    let (triggers_queued, effective_mv) = match spec.mode {
        CaseyCastMode::Standard | CaseyCastMode::FlashTiming => (1, spec.base_mv),
        CaseyCastMode::WithTriggerCopy => (2, spec.base_mv),
        CaseyCastMode::ReducedAlternative => (1, spec.base_mv.saturating_sub(2)),
    };
    CaseyCastOutcome {
        triggers_queued,
        effective_mv,
        targets_valid: true,
        stack_entries: 1usize.saturating_add(triggers_queued),
    }
}

/// Errors produced by Psychatog-style activated pump abilities (CR 602, 701.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PsychatogActivationError {
    /// Hand contains fewer cards than requested to discard.
    #[error("insufficient hand cards: requested {requested}, available {available}")]
    InsufficientHandCards {
        /// Cards requested to discard.
        requested: usize,
        /// Cards currently in hand.
        available: usize,
    },
    /// Graveyard contains fewer cards than requested to exile.
    #[error("insufficient graveyard cards: requested {requested}, available {available}")]
    InsufficientGraveyardCards {
        /// Cards requested to exile.
        requested: usize,
        /// Cards currently in graveyard.
        available: usize,
    },
    /// Graveyard exile activation requires an even card count (2 cards per +1/+1).
    #[error("graveyard exile count {count} must be a multiple of 2")]
    OddGraveyardExileCount {
        /// Unpaired exile count supplied.
        count: usize,
    },
}

/// Runtime state for a Psychatog-style discard/exile pump creature (CR 602, 701.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsychatogState {
    /// Current power (base 1).
    pub power: i32,
    /// Current toughness (base 2).
    pub toughness: i32,
    /// Cards currently in controller's hand.
    pub hand_size: usize,
    /// Cards currently in controller's graveyard.
    pub graveyard_size: usize,
    /// Total cards exiled from graveyard for pump activations.
    pub exiled_from_gy: usize,
}

impl PsychatogState {
    /// Initializes a 1/2 Psychatog with the given hand and graveyard sizes.
    #[must_use]
    pub const fn new(hand_size: usize, graveyard_size: usize) -> Self {
        Self {
            power: 1,
            toughness: 2,
            hand_size,
            graveyard_size,
            exiled_from_gy: 0,
        }
    }

    /// Discards `count` cards from hand to graveyard for `+1/+1` each (CR 701.8).
    pub fn activate_discard(
        &mut self,
        count: usize,
    ) -> Result<(i32, i32), PsychatogActivationError> {
        if count > self.hand_size {
            return Err(PsychatogActivationError::InsufficientHandCards {
                requested: count,
                available: self.hand_size,
            });
        }
        let delta = i32::try_from(count).unwrap_or(i32::MAX);
        self.hand_size -= count;
        self.graveyard_size = self.graveyard_size.saturating_add(count);
        self.power = self.power.saturating_add(delta);
        self.toughness = self.toughness.saturating_add(delta);
        Ok((self.power, self.toughness))
    }

    /// Exiles `count` cards from graveyard (multiple of 2) for `+1/+1` per 2 cards.
    pub fn activate_exile_graveyard(
        &mut self,
        count: usize,
    ) -> Result<(i32, i32), PsychatogActivationError> {
        if !count.is_multiple_of(2) {
            return Err(PsychatogActivationError::OddGraveyardExileCount { count });
        }
        if count > self.graveyard_size {
            return Err(PsychatogActivationError::InsufficientGraveyardCards {
                requested: count,
                available: self.graveyard_size,
            });
        }
        let boost = i32::try_from(count / 2).unwrap_or(i32::MAX);
        self.graveyard_size -= count;
        self.exiled_from_gy = self.exiled_from_gy.saturating_add(count);
        self.power = self.power.saturating_add(boost);
        self.toughness = self.toughness.saturating_add(boost);
        Ok((self.power, self.toughness))
    }
}

/// Validates exact power, toughness, hand size, and graveyard size (`assertPsychatogValid`).
#[must_use]
pub const fn assert_psychatog_valid(
    state: &PsychatogState,
    expected_power: i32,
    expected_toughness: i32,
    expected_hand: usize,
    expected_gy: usize,
) -> bool {
    state.power == expected_power
        && state.toughness == expected_toughness
        && state.hand_size == expected_hand
        && state.graveyard_size == expected_gy
}

/// State container for a draw-card-and-untap combo loop (CR 602).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawUntapComboState {
    /// Ordered library (last element is top of library).
    pub library: Vec<String>,
    /// Controller's hand.
    pub hand: Vec<String>,
    /// Whether the combo permanent is currently tapped.
    pub tapped: bool,
    /// Number of times the combo ability has resolved.
    pub activations: u32,
}

/// Outcome of a single draw-card-and-untap activation (`activateDrawCardAndUntap`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawUntapOutcome {
    /// Card drawn from top of library, if any.
    pub drew_card: Option<String>,
    /// True when the permanent ended untapped.
    pub untapped: bool,
    /// Cumulative activation count.
    pub activations: u32,
}

/// Executes one draw-a-card and untap activation (CR 602).
#[must_use]
pub fn activate_draw_card_and_untap(state: &mut DrawUntapComboState) -> DrawUntapOutcome {
    let drew_card = state.library.pop();
    if let Some(ref card) = drew_card {
        state.hand.push(card.clone());
    }
    state.tapped = false;
    state.activations = state.activations.saturating_add(1);
    DrawUntapOutcome {
        drew_card,
        untapped: !state.tapped,
        activations: state.activations,
    }
}

// ============================================================================
// 2. Face-Down Characteristics, Morph Images & View Projection (CR 708.2a, 701.34, 400.2)
// ============================================================================

/// Visible characteristics snapshot for a permanent (CR 708.2a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaceDownCharacteristicsSummary {
    /// True while the permanent is face down.
    pub is_face_down: bool,
    /// Effective power if creature.
    pub power: Option<i32>,
    /// Effective toughness if creature.
    pub toughness: Option<i32>,
    /// Visible printed card name (`None` while face down).
    pub visible_name: Option<String>,
    /// True when a mana cost is publicly visible (`false` while face down).
    pub mana_cost_visible: bool,
    /// True when the permanent currently has ward `{2}` (Disguise/Cloak face down).
    pub has_ward_two: bool,
    /// Number of visible colors (`0` while face down).
    pub color_count: usize,
}

/// Extracts public characteristics of a face-down or face-up permanent (CR 708.2a).
#[must_use]
pub fn inspect_face_down_characteristics(
    perm: &FaceDownPermanentState,
) -> FaceDownCharacteristicsSummary {
    let pt = perm.effective_pt();
    if perm.is_face_down {
        FaceDownCharacteristicsSummary {
            is_face_down: true,
            power: pt.map(|(p, _)| p),
            toughness: pt.map(|(_, t)| t),
            visible_name: None,
            mana_cost_visible: false,
            has_ward_two: perm.has_ward_two(),
            color_count: 0,
        }
    } else {
        FaceDownCharacteristicsSummary {
            is_face_down: false,
            power: pt.map(|(p, _)| p),
            toughness: pt.map(|(_, t)| t),
            visible_name: Some(perm.card_def_id.as_str().to_owned()),
            mana_cost_visible: true,
            has_ward_two: false,
            color_count: 1,
        }
    }
}

/// Verifies CR 708.2a characteristics (`assertFaceDownCharacteristics`).
#[must_use]
pub fn assert_face_down_characteristics(
    perm: &FaceDownPermanentState,
    expected_power: i32,
    expected_toughness: i32,
    expected_ward_two: bool,
) -> bool {
    let summary = inspect_face_down_characteristics(perm);
    summary.is_face_down
        && summary.power == Some(expected_power)
        && summary.toughness == Some(expected_toughness)
        && summary.visible_name.is_none()
        && !summary.mana_cost_visible
        && summary.has_ward_two == expected_ward_two
        && summary.color_count == 0
}

/// Summary of a manifested permanent's face-up eligibility (CR 701.34).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestStateSummary {
    /// True when placed via Manifest and currently face down.
    pub is_manifested: bool,
    /// True when the hidden card is a creature and can turn face up directly (CR 701.34b).
    pub can_turn_face_up_as_creature: bool,
    /// Effective power (`2` while face down).
    pub power: Option<i32>,
    /// Effective toughness (`2` while face down).
    pub toughness: Option<i32>,
}

/// Evaluates manifested state and face-up creature eligibility (`assertFaceDownManifest`).
#[must_use]
pub fn assert_face_down_manifest(perm: &FaceDownPermanentState) -> ManifestStateSummary {
    let pt = perm.effective_pt();
    let is_manifested = perm.is_face_down && perm.method == FaceDownMethod::Manifest;
    let can_turn_face_up_as_creature =
        is_manifested && matches!(perm.card_kind, FaceDownCardKind::Creature { .. });
    ManifestStateSummary {
        is_manifested,
        can_turn_face_up_as_creature,
        power: pt.map(|(p, _)| p),
        toughness: pt.map(|(_, t)| t),
    }
}

/// Verifies morph/face-down image number policy (`assert_FaceDownMorphImageNumber`).
///
/// While face down, a morph/megamorph permanent must expose the generic face-down token
/// image record (`is_token == true`); once face up, it must match the printed card record.
#[must_use]
pub fn assert_face_down_morph_image_number(
    perm: &FaceDownPermanentState,
    record: &ImageNumberRecord,
    expected_set: &str,
    expected_number: u32,
) -> bool {
    if !verify_image_number(record, expected_set, expected_number) {
        return false;
    }
    if perm.is_face_down {
        record.is_token && perm.method != FaceDownMethod::Manifest
    } else {
        !record.is_token
            && record
                .card_name
                .eq_ignore_ascii_case(perm.card_def_id.as_str())
    }
}

/// Viewer perspective relative to an object (CR 400.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewerPerspective {
    /// Card owner.
    Owner,
    /// Permanent controller.
    Controller,
    /// Opponent / other viewer.
    Opponent,
    /// Neutral spectator.
    Spectator,
}

/// Projected view of a card/permanent for a specific viewer (CR 400.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardViewProjection {
    /// Object ID being viewed.
    pub object_id: ObjectId,
    /// Current zone of the object.
    pub zone: ZoneKind,
    /// Name visible to this viewer (`None` when hidden).
    pub visible_name: Option<String>,
    /// True if currently face down.
    pub is_face_down: bool,
    /// True when full identity is revealed to this viewer.
    pub revealed_to_viewer: bool,
}

/// Computes viewer-scoped visibility respecting hidden zones and face-down rules (CR 400.2).
#[must_use]
pub fn project_card_view(
    perm: &FaceDownPermanentState,
    zone: ZoneKind,
    viewer: PlayerId,
) -> CardViewProjection {
    let is_hidden_zone = matches!(zone, ZoneKind::Hand | ZoneKind::Library);
    let revealed_to_viewer = if is_hidden_zone {
        zone == ZoneKind::Hand && viewer == perm.owner
    } else if perm.is_face_down {
        matches!(zone, ZoneKind::Battlefield | ZoneKind::Stack) && viewer == perm.controller
    } else {
        true
    };
    CardViewProjection {
        object_id: perm.object_id,
        zone,
        visible_name: if revealed_to_viewer {
            Some(perm.card_def_id.as_str().to_owned())
        } else {
            None
        },
        is_face_down: perm.is_face_down,
        revealed_to_viewer,
    }
}

/// Returns `true` when another viewer sees ONLY public info (`assertPublicOnlyForOtherViewer`).
#[must_use]
pub fn assert_public_only_for_other_viewer(
    owner: PlayerId,
    other_viewer: PlayerId,
    zone: ZoneKind,
    perm: &FaceDownPermanentState,
) -> bool {
    if owner == other_viewer {
        return false;
    }
    let proj = project_card_view(perm, zone, other_viewer);
    let should_be_hidden = matches!(zone, ZoneKind::Hand | ZoneKind::Library) || perm.is_face_down;
    if should_be_hidden {
        proj.visible_name.is_none() && !proj.revealed_to_viewer
    } else {
        proj.visible_name.is_some() && proj.revealed_to_viewer
    }
}

/// Snapshot of a viewer-scoped game view (`checkGameView`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameViewSnapshot {
    /// Current turn number.
    pub turn: u32,
    /// Active player seat.
    pub active_player: PlayerId,
    /// Viewer receiving this projection.
    pub viewer: PlayerId,
    /// Projected visible card views.
    pub visible_cards: Vec<CardViewProjection>,
}

/// Verifies turn number and count of named cards visible to the viewer (`checkGameView`).
#[must_use]
pub fn check_game_view(
    snapshot: &GameViewSnapshot,
    expected_turn: u32,
    expected_visible_named: usize,
) -> bool {
    let named_count = snapshot
        .visible_cards
        .iter()
        .filter(|c| c.visible_name.is_some())
        .count();
    snapshot.turn == expected_turn && named_count == expected_visible_named
}

// ============================================================================
// 3. Zone Change Counter (ZCC), Original Data & Image Lists (CR 400.7, 707.2, 111)
// ============================================================================

/// Printed/original card characteristics independent of temporary layer edits (CR 707.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OriginalCardData {
    /// Printed card name.
    pub name: String,
    /// Printed mana value.
    pub mana_value: u32,
    /// Printed power.
    pub power: i32,
    /// Printed toughness.
    pub toughness: i32,
    /// Printed card type tokens (normalized lowercase).
    pub card_types: BTreeSet<String>,
}

impl OriginalCardData {
    /// Creates a new original card data snapshot.
    #[must_use]
    pub fn new(
        name: &str,
        mana_value: u32,
        power: i32,
        toughness: i32,
        card_types: &[&str],
    ) -> Self {
        Self {
            name: name.to_owned(),
            mana_value,
            power,
            toughness,
            card_types: card_types.iter().map(|t| t.to_ascii_lowercase()).collect(),
        }
    }
}

/// Verifies printed/original card data equality (`assertOriginalData`, CR 707.2).
#[must_use]
pub fn assert_original_data(original: &OriginalCardData, current: &OriginalCardData) -> bool {
    original == current
}

/// Tracks an object's Zone Change Counter (ZCC) across CR 400.7 transitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZccObjectRecord {
    /// Current object ID (`None` if a token ceased to exist).
    pub current_id: Option<ObjectId>,
    /// Incremented once on each zone change (CR 400.7).
    pub zcc: u32,
    /// Current zone.
    pub zone: ZoneKind,
    /// Original printed card data preserved across transitions.
    pub original: OriginalCardData,
    /// True when the tracked object is a token.
    pub is_token: bool,
    /// Ordered history of CR 400.7 zone transitions.
    pub history: Vec<ZoneTransitionRecord>,
}

impl ZccObjectRecord {
    /// Advances the object into `to`, incrementing ZCC and recording the transition.
    ///
    /// Per CR 111.8, a token that has already ceased to exist after leaving the
    /// battlefield cannot change zones or return to the battlefield.
    pub fn transition(&mut self, next_id: ObjectId, to: ZoneKind) -> ZoneTransitionRecord {
        if self.is_token && self.current_id.is_none() {
            let old_id = self.history.last().map_or(next_id, |h| h.old_id);
            return ZoneTransitionRecord {
                old_id,
                new_id: None,
                from: self.zone,
                to: self.zone,
                is_token: true,
                ceases_to_exist: true,
            };
        }
        let old_id = self.current_id.unwrap_or(next_id);
        if self.zone == to {
            return ZoneTransitionRecord {
                old_id,
                new_id: Some(old_id),
                from: self.zone,
                to,
                is_token: self.is_token,
                ceases_to_exist: false,
            };
        }
        let rec = transition_object_cr400_7(old_id, next_id, self.zone, to, self.is_token);
        self.current_id = rec.new_id;
        self.zone = to;
        self.zcc = self.zcc.saturating_add(1);
        self.history.push(rec);
        rec
    }
}

/// Initializes a ZCC tracker and executes its initial transition (`prepareZoneAndZCC`).
#[must_use]
pub fn prepare_zone_and_zcc(
    old_id: ObjectId,
    next_id: ObjectId,
    original: OriginalCardData,
    from: ZoneKind,
    to: ZoneKind,
    is_token: bool,
) -> ZccObjectRecord {
    let rec = transition_object_cr400_7(old_id, next_id, from, to, is_token);
    ZccObjectRecord {
        current_id: rec.new_id,
        zcc: 1,
        zone: to,
        original,
        is_token,
        history: vec![rec],
    }
}

/// Batch of prepared cards staged into named zones (`prepareCards`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparedCardBatch {
    /// Ordered `(name, zone, mana_value)` entries.
    pub cards: Vec<(String, ZoneKind, u32)>,
    /// Total count of staged cards.
    pub count: usize,
}

/// Prepares a deterministic batch of cards across zones (`prepareCards`).
#[must_use]
pub fn prepare_cards(entries: &[(&str, ZoneKind, u32)]) -> PreparedCardBatch {
    let cards: Vec<(String, ZoneKind, u32)> = entries
        .iter()
        .map(|(name, zone, mv)| ((*name).to_owned(), *zone, *mv))
        .collect();
    let count = cards.len();
    PreparedCardBatch { cards, count }
}

/// Verifies a matching token or card image entry inside `records`
/// (`assert_TokenOrCardImageNumberFromList`).
#[must_use]
pub fn assert_token_or_card_image_number_from_list(
    records: &[ImageNumberRecord],
    name: &str,
    expected_set: &str,
    expected_number: u32,
    expect_token: bool,
) -> bool {
    records.iter().any(|rec| {
        rec.card_name.eq_ignore_ascii_case(name)
            && rec.is_token == expect_token
            && verify_image_number(rec, expected_set, expected_number)
    })
}

// ============================================================================
// 4. Partner-With Boosts, Playable Abilities, Tournament & Inequality (CR 702.124, 601.2, 100.6)
// ============================================================================

/// Specification for a Partner-With bonus effect (`checkOnePartnerBoost`, CR 702.124).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartnerPairSpec {
    /// Primary creature name.
    pub primary_name: String,
    /// Required partner creature name on the battlefield.
    pub partner_name: String,
    /// Primary base `(power, toughness)`.
    pub primary_base_pt: (i32, i32),
    /// Bonus `(power, toughness)` applied when partner is present.
    pub bonus_pt: (i32, i32),
}

/// Outcome of evaluating a Partner-With bonus (`checkOnePartnerBoost`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartnerBoostOutcome {
    /// True when the named partner was found on the battlefield.
    pub partner_present: bool,
    /// Effective `(power, toughness)` of the primary creature.
    pub effective_pt: (i32, i32),
    /// True when the partner boost was applied.
    pub bonus_applied: bool,
}

/// Evaluates whether a primary creature receives its Partner-With boost (CR 702.124).
#[must_use]
pub fn check_one_partner_boost(
    spec: &PartnerPairSpec,
    battlefield_names: &BTreeSet<String>,
) -> PartnerBoostOutcome {
    let target = spec.partner_name.to_ascii_lowercase();
    let partner_present = battlefield_names
        .iter()
        .any(|n| n.to_ascii_lowercase() == target);
    if partner_present {
        PartnerBoostOutcome {
            partner_present: true,
            effective_pt: (
                spec.primary_base_pt.0.saturating_add(spec.bonus_pt.0),
                spec.primary_base_pt.1.saturating_add(spec.bonus_pt.1),
            ),
            bonus_applied: true,
        }
    } else {
        PartnerBoostOutcome {
            partner_present: false,
            effective_pt: spec.primary_base_pt,
            bonus_applied: false,
        }
    }
}

/// Candidate activated ability descriptor (`assertPlayableAbilities`, CR 601.2 / 602).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayableAbilityEntry {
    /// Stable ability identifier.
    pub ability_id: String,
    /// True if restricted to sorcery timing.
    pub sorcery_speed: bool,
    /// Generic mana cost required.
    pub mana_cost_generic: u32,
    /// True if activation includes the tap symbol `{T}`.
    pub requires_tap: bool,
}

/// Active player timing and resource filter for playable ability enumeration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayableAbilityFilter {
    /// Generic mana available in pool.
    pub available_mana: u32,
    /// True when active player is in a main phase with an empty stack.
    pub is_main_phase_empty_stack: bool,
    /// True when the source permanent has summoning sickness.
    pub summoning_sick: bool,
}

/// Checks exact set match between enumerated playable abilities and `expected_ids`.
#[must_use]
pub fn assert_playable_abilities(
    candidates: &[PlayableAbilityEntry],
    filter: &PlayableAbilityFilter,
    expected_ids: &[&str],
) -> bool {
    let actual: BTreeSet<&str> = candidates
        .iter()
        .filter(|a| {
            (!a.sorcery_speed || filter.is_main_phase_empty_stack)
                && a.mana_cost_generic <= filter.available_mana
                && (!a.requires_tap || !filter.summoning_sick)
        })
        .map(|a| a.ability_id.as_str())
        .collect();
    let expected: BTreeSet<&str> = expected_ids.iter().copied().collect();
    actual == expected
}

/// Single match outcome in a round-robin or Swiss tournament (`SimulateTournament`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TournamentMatchResult {
    /// Seat of Player A.
    pub player_a: PlayerId,
    /// Seat of Player B.
    pub player_b: PlayerId,
    /// Winning player seat, or `None` for a draw.
    pub winner: Option<PlayerId>,
}

/// Aggregated standings entry for one tournament participant (CR 100.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TournamentStanding {
    /// Player seat.
    pub player: PlayerId,
    /// Match points (3 per win, 1 per draw, 0 per loss).
    pub match_points: u32,
    /// Match wins.
    pub wins: u32,
    /// Match draws.
    pub draws: u32,
    /// Match losses.
    pub losses: u32,
}

/// Computes deterministic tournament standings (`SimulateTournament`, CR 100.6).
#[must_use]
pub fn simulate_tournament(matches: &[TournamentMatchResult]) -> Vec<TournamentStanding> {
    let mut table: BTreeMap<u32, TournamentStanding> = BTreeMap::new();
    for m in matches {
        table.entry(m.player_a.0).or_insert(TournamentStanding {
            player: m.player_a,
            match_points: 0,
            wins: 0,
            draws: 0,
            losses: 0,
        });
        table.entry(m.player_b.0).or_insert(TournamentStanding {
            player: m.player_b,
            match_points: 0,
            wins: 0,
            draws: 0,
            losses: 0,
        });
        match m.winner {
            Some(w) if w == m.player_a => {
                if let Some(a) = table.get_mut(&m.player_a.0) {
                    a.wins = a.wins.saturating_add(1);
                    a.match_points = a.match_points.saturating_add(3);
                }
                if let Some(b) = table.get_mut(&m.player_b.0) {
                    b.losses = b.losses.saturating_add(1);
                }
            }
            Some(w) if w == m.player_b => {
                if let Some(b) = table.get_mut(&m.player_b.0) {
                    b.wins = b.wins.saturating_add(1);
                    b.match_points = b.match_points.saturating_add(3);
                }
                if let Some(a) = table.get_mut(&m.player_a.0) {
                    a.losses = a.losses.saturating_add(1);
                }
            }
            _ => {
                if let Some(a) = table.get_mut(&m.player_a.0) {
                    a.draws = a.draws.saturating_add(1);
                    a.match_points = a.match_points.saturating_add(1);
                }
                if let Some(b) = table.get_mut(&m.player_b.0) {
                    b.draws = b.draws.saturating_add(1);
                    b.match_points = b.match_points.saturating_add(1);
                }
            }
        }
    }
    let mut standings: Vec<TournamentStanding> = table.into_values().collect();
    standings.sort_by(|l, r| {
        r.match_points
            .cmp(&l.match_points)
            .then_with(|| r.wins.cmp(&l.wins))
            .then_with(|| l.player.0.cmp(&r.player.0))
    });
    standings
}

/// Returns `true` when `left` and `right` are strictly unequal (`assertNotEquals`).
#[must_use]
pub fn assert_not_equals<T: PartialEq>(left: &T, right: &T) -> bool {
    left != right
}
