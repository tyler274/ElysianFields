//! Wave G158.4 clean-room rules parity module covering:
//! - Face-down permanents (CR 708 / CR 116.2b): Morph, Megamorph, Disguise, Cloak, Manifest.
//! - Split, Fuse, Aftermath, Adventure, and Room cards (CR 709 / CR 715).
//! - Level-Up, Class enchantments (CR 716), and branching Undercity/Initiative helpers
//!   reusing [`crate::commander::RulesInitiativeState`] and [`crate::commander::RulesUndercityRoom`].
//! - Phasing (CR 702.26), Ward (CR 702.21), Protection DEBT (CR 702.16), and Hexproof-From
//!   (CR 702.11), paired with re-exports of [`crate::commander::RulesGoadTracker`] and
//!   [`crate::commander::RulesMonarchState`].

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::commander::RulesUndercityRoom;
use crate::ids::{CardDefId, ObjectId, PlayerId};
use crate::mana::{Color, ColorIdentity};
use crate::zones::ZoneKind;

// Re-export existing multiplayer/dungeon state trackers so callers have one Wave F surface.
pub use crate::commander::{
    RulesGoadTracker as WaveFGoadTracker, RulesInitiativeState as WaveFInitiativeState,
    RulesMonarchState as WaveFMonarchState, RulesUndercityRoom as WaveFUndercityRoom,
};

// ---------------------------------------------------------------------------
// 1. Face-Down Permanents (CR 708 / CR 116.2b)
// ---------------------------------------------------------------------------

/// Keyword or action that placed a permanent face down on the battlefield.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceDownMethod {
    /// Morph (CR 702.37): 2/2 colorless creature with no name/abilities.
    Morph,
    /// Megamorph (CR 702.37b): turns face up with an additional `+1/+1` counter.
    Megamorph,
    /// Disguise (CR 702.168): 2/2 with ward `{2}` while face down.
    Disguise,
    /// Cloak (CR 701.58): 2/2 with ward `{2}` while face down; only creatures turn face up.
    Cloak,
    /// Manifest (CR 701.34): 2/2; only creature cards can be turned face up directly.
    Manifest,
}

/// Underlying card kind hidden beneath a face-down permanent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceDownCardKind {
    /// Creature card with printed power and toughness.
    Creature {
        /// Printed power when face up.
        power: i32,
        /// Printed toughness when face up.
        toughness: i32,
    },
    /// Non-creature permanent (artifact, enchantment, land, planeswalker).
    NonCreaturePermanent,
    /// Instant or sorcery card (cannot turn face up as a permanent).
    InstantOrSorcery,
}

/// Authoritative runtime state for a face-down permanent (CR 708).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaceDownPermanentState {
    /// Permanent object ID (turning face up keeps the same object ID, CR 708.8).
    pub object_id: ObjectId,
    /// Printed card definition ID hidden while face down.
    pub card_def_id: CardDefId,
    /// Card owner.
    pub owner: PlayerId,
    /// Current controller.
    pub controller: PlayerId,
    /// Method used to place this permanent face down.
    pub method: FaceDownMethod,
    /// Hidden printed card category.
    pub card_kind: FaceDownCardKind,
    /// Whether the permanent is currently face down.
    pub is_face_down: bool,
    /// `+1/+1` counters on this permanent (preserved on turning face up).
    pub plus_one_counters: u32,
}

/// Result of turning a face-down permanent face up via special action (CR 116.2b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnFaceUpOutcome {
    /// Unchanged object ID (CR 708.8).
    pub object_id: ObjectId,
    /// Always `false` because turning face up is a special action (CR 116.2b).
    pub uses_stack: bool,
    /// Effective power immediately after turning face up.
    pub power: Option<i32>,
    /// Effective toughness immediately after turning face up.
    pub toughness: Option<i32>,
    /// Number of `+1/+1` counters added (`1` for Megamorph, `0` otherwise).
    pub plus_one_counters_added: u32,
    /// Whether the permanent had ward `{2}` while face down prior to flipping.
    pub had_ward_two_before_flip: bool,
}

/// Errors returned when attempting to turn a face-down permanent face up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FaceDownError {
    /// Permanent is already face up.
    #[error("permanent {object_id} is already face up")]
    AlreadyFaceUp { object_id: ObjectId },
    /// Manifested/cloaked non-creature cards cannot be turned face up via the creature cost.
    #[error("face-down {method:?} card {object_id} is not a creature card and cannot turn face up")]
    NotCreatureCard {
        object_id: ObjectId,
        method: FaceDownMethod,
    },
}

impl FaceDownPermanentState {
    /// Creates a new face-down 2/2 permanent.
    #[must_use]
    pub fn new_face_down(
        object_id: ObjectId,
        card_def_id: CardDefId,
        owner: PlayerId,
        controller: PlayerId,
        method: FaceDownMethod,
        card_kind: FaceDownCardKind,
    ) -> Self {
        Self {
            object_id,
            card_def_id,
            owner,
            controller,
            method,
            card_kind,
            is_face_down: true,
            plus_one_counters: 0,
        }
    }

    /// Returns `true` when this permanent currently has ward `{2}` (Disguise/Cloak while face down).
    #[must_use]
    pub const fn has_ward_two(&self) -> bool {
        self.is_face_down
            && matches!(
                self.method,
                FaceDownMethod::Disguise | FaceDownMethod::Cloak
            )
    }

    /// Returns current effective `(power, toughness)` if the permanent is currently a creature.
    #[must_use]
    pub fn effective_pt(&self) -> Option<(i32, i32)> {
        let bonus = i32::try_from(self.plus_one_counters).unwrap_or(i32::MAX);
        if self.is_face_down {
            Some((2i32.saturating_add(bonus), 2i32.saturating_add(bonus)))
        } else {
            match self.card_kind {
                FaceDownCardKind::Creature { power, toughness } => {
                    Some((power.saturating_add(bonus), toughness.saturating_add(bonus)))
                }
                FaceDownCardKind::NonCreaturePermanent | FaceDownCardKind::InstantOrSorcery => None,
            }
        }
    }

    /// Turns this permanent face up as a special action that does not use the stack (CR 116.2b).
    pub fn turn_face_up(&mut self) -> Result<TurnFaceUpOutcome, FaceDownError> {
        if !self.is_face_down {
            return Err(FaceDownError::AlreadyFaceUp {
                object_id: self.object_id,
            });
        }
        if matches!(
            self.method,
            FaceDownMethod::Manifest | FaceDownMethod::Cloak
        ) && !matches!(self.card_kind, FaceDownCardKind::Creature { .. })
        {
            return Err(FaceDownError::NotCreatureCard {
                object_id: self.object_id,
                method: self.method,
            });
        }

        let had_ward_two_before_flip = self.has_ward_two();
        let added = if self.method == FaceDownMethod::Megamorph {
            self.plus_one_counters = self.plus_one_counters.saturating_add(1);
            1
        } else {
            0
        };
        self.is_face_down = false;
        let pt = self.effective_pt();

        Ok(TurnFaceUpOutcome {
            object_id: self.object_id,
            uses_stack: false,
            power: pt.map(|v| v.0),
            toughness: pt.map(|v| v.1),
            plus_one_counters_added: added,
            had_ward_two_before_flip,
        })
    }
}

// ---------------------------------------------------------------------------
// 2. Split / Fuse / Aftermath / Adventure / Rooms (CR 709 / CR 715)
// ---------------------------------------------------------------------------

/// Metadata for a single half/face of a split, Adventure, or Room card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitHalf {
    /// Printed name of this half.
    pub name: String,
    /// Mana value of this half alone.
    pub mana_value: u32,
}

/// Split-family card definition (CR 709 / CR 715).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitCardKind {
    /// Standard split card (`Fire // Ice`).
    StandardSplit { left: SplitHalf, right: SplitHalf },
    /// Fuse split card (`Wear // Tear`, both halves castable only from hand).
    Fuse { left: SplitHalf, right: SplitHalf },
    /// Aftermath split card (`Commit // Memory`, second half castable only from graveyard).
    Aftermath {
        front: SplitHalf,
        aftermath: SplitHalf,
    },
    /// Adventure card (`Bonecrusher Giant // Stomp`).
    Adventure {
        creature: SplitHalf,
        adventure: SplitHalf,
    },
    /// Room enchantment card (`Unlockable` left and right doors).
    Room { left: SplitHalf, right: SplitHalf },
}

/// Half selection when casting a split-family card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitCastChoice {
    /// Left / front / creature half.
    Left,
    /// Right / aftermath / adventure half.
    Right,
    /// Both halves fused together (Fuse only, from hand).
    BothFuse,
}

/// Result of casting a split-family card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitCastOutcome {
    /// Mana value of the spell while on the stack (CR 709.3b / CR 715.3b).
    pub stack_mana_value: u32,
    /// Destination zone after the spell resolves normally.
    pub zone_after_resolution: ZoneKind,
    /// `true` when an Adventure resolved into exile and the creature may be cast later.
    pub can_cast_creature_later: bool,
}

/// Typed validation errors for split-family casting rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SplitCastError {
    /// Fuse both-halves mode may only be cast from hand (CR 702.102a).
    #[error("fuse both-halves cast requires source zone Hand, got {actual_zone:?}")]
    FuseRequiresHand { actual_zone: ZoneKind },
    /// Aftermath second half may only be cast from graveyard (CR 702.127a).
    #[error("aftermath half requires source zone Graveyard, got {actual_zone:?}")]
    AftermathRequiresGraveyard { actual_zone: ZoneKind },
    /// Aftermath front half cannot be cast from graveyard via Aftermath.
    #[error("aftermath front half cannot be cast from Graveyard")]
    AftermathFrontFromGraveyard,
    /// Chosen half combination is invalid for this card kind.
    #[error("cast choice {choice:?} is invalid for this split card kind")]
    InvalidChoice { choice: SplitCastChoice },
}

/// Returns the card's mana value in all zones other than the stack/battlefield (CR 709.4 / 715.4).
#[must_use]
pub const fn split_mana_value_off_stack(kind: &SplitCardKind) -> u32 {
    match kind {
        SplitCardKind::StandardSplit { left, right }
        | SplitCardKind::Fuse { left, right }
        | SplitCardKind::Room { left, right } => left.mana_value.saturating_add(right.mana_value),
        SplitCardKind::Aftermath { front, aftermath } => {
            front.mana_value.saturating_add(aftermath.mana_value)
        }
        SplitCardKind::Adventure { creature, .. } => creature.mana_value,
    }
}

/// Validates casting a split-family card from `source_zone` with `choice`.
pub fn cast_split_card(
    kind: &SplitCardKind,
    source_zone: ZoneKind,
    choice: SplitCastChoice,
) -> Result<SplitCastOutcome, SplitCastError> {
    match (kind, choice) {
        (SplitCardKind::StandardSplit { left, .. }, SplitCastChoice::Left) => {
            Ok(SplitCastOutcome {
                stack_mana_value: left.mana_value,
                zone_after_resolution: ZoneKind::Graveyard,
                can_cast_creature_later: false,
            })
        }
        (SplitCardKind::StandardSplit { right, .. }, SplitCastChoice::Right) => {
            Ok(SplitCastOutcome {
                stack_mana_value: right.mana_value,
                zone_after_resolution: ZoneKind::Graveyard,
                can_cast_creature_later: false,
            })
        }
        (SplitCardKind::Fuse { left, .. }, SplitCastChoice::Left) => Ok(SplitCastOutcome {
            stack_mana_value: left.mana_value,
            zone_after_resolution: ZoneKind::Graveyard,
            can_cast_creature_later: false,
        }),
        (SplitCardKind::Fuse { right, .. }, SplitCastChoice::Right) => Ok(SplitCastOutcome {
            stack_mana_value: right.mana_value,
            zone_after_resolution: ZoneKind::Graveyard,
            can_cast_creature_later: false,
        }),
        (SplitCardKind::Fuse { left, right }, SplitCastChoice::BothFuse) => {
            if source_zone != ZoneKind::Hand {
                return Err(SplitCastError::FuseRequiresHand {
                    actual_zone: source_zone,
                });
            }
            Ok(SplitCastOutcome {
                stack_mana_value: left.mana_value.saturating_add(right.mana_value),
                zone_after_resolution: ZoneKind::Graveyard,
                can_cast_creature_later: false,
            })
        }
        (SplitCardKind::Aftermath { front, .. }, SplitCastChoice::Left) => {
            if source_zone == ZoneKind::Graveyard {
                return Err(SplitCastError::AftermathFrontFromGraveyard);
            }
            Ok(SplitCastOutcome {
                stack_mana_value: front.mana_value,
                zone_after_resolution: ZoneKind::Graveyard,
                can_cast_creature_later: false,
            })
        }
        (SplitCardKind::Aftermath { aftermath, .. }, SplitCastChoice::Right) => {
            if source_zone != ZoneKind::Graveyard {
                return Err(SplitCastError::AftermathRequiresGraveyard {
                    actual_zone: source_zone,
                });
            }
            Ok(SplitCastOutcome {
                stack_mana_value: aftermath.mana_value,
                zone_after_resolution: ZoneKind::Exile,
                can_cast_creature_later: false,
            })
        }
        (SplitCardKind::Adventure { creature, .. }, SplitCastChoice::Left) => {
            Ok(SplitCastOutcome {
                stack_mana_value: creature.mana_value,
                zone_after_resolution: ZoneKind::Battlefield,
                can_cast_creature_later: false,
            })
        }
        (SplitCardKind::Adventure { adventure, .. }, SplitCastChoice::Right) => {
            Ok(SplitCastOutcome {
                stack_mana_value: adventure.mana_value,
                zone_after_resolution: ZoneKind::Exile,
                can_cast_creature_later: true,
            })
        }
        (SplitCardKind::Room { left, .. }, SplitCastChoice::Left) => Ok(SplitCastOutcome {
            stack_mana_value: left.mana_value,
            zone_after_resolution: ZoneKind::Battlefield,
            can_cast_creature_later: false,
        }),
        (SplitCardKind::Room { right, .. }, SplitCastChoice::Right) => Ok(SplitCastOutcome {
            stack_mana_value: right.mana_value,
            zone_after_resolution: ZoneKind::Battlefield,
            can_cast_creature_later: false,
        }),
        (_, other) => Err(SplitCastError::InvalidChoice { choice: other }),
    }
}

/// Battlefield unlock state for a two-door Room enchantment (CR 709.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomState {
    /// Mana value of the left door.
    pub left_mv: u32,
    /// Mana value of the right door.
    pub right_mv: u32,
    /// Whether the left door is currently unlocked.
    pub left_unlocked: bool,
    /// Whether the right door is currently unlocked.
    pub right_unlocked: bool,
}

impl RoomState {
    /// Creates a Room entering via casting its left door.
    #[must_use]
    pub const fn enter_left(left_mv: u32, right_mv: u32) -> Self {
        Self {
            left_mv,
            right_mv,
            left_unlocked: true,
            right_unlocked: false,
        }
    }

    /// Creates a Room entering via casting its right door.
    #[must_use]
    pub const fn enter_right(left_mv: u32, right_mv: u32) -> Self {
        Self {
            left_mv,
            right_mv,
            left_unlocked: false,
            right_unlocked: true,
        }
    }

    /// Unlocks the left door; returns `true` if it transitioned from locked to unlocked.
    pub const fn unlock_left(&mut self) -> bool {
        if self.left_unlocked {
            false
        } else {
            self.left_unlocked = true;
            true
        }
    }

    /// Unlocks the right door; returns `true` if it transitioned from locked to unlocked.
    pub const fn unlock_right(&mut self) -> bool {
        if self.right_unlocked {
            false
        } else {
            self.right_unlocked = true;
            true
        }
    }

    /// Mana value while on the battlefield (sum of unlocked doors only, CR 709.5d).
    #[must_use]
    pub const fn battlefield_mana_value(&self) -> u32 {
        let l = if self.left_unlocked { self.left_mv } else { 0 };
        let r = if self.right_unlocked {
            self.right_mv
        } else {
            0
        };
        l.saturating_add(r)
    }

    /// Mana value in zones other than the battlefield or stack (sum of both doors).
    #[must_use]
    pub const fn off_battlefield_mana_value(&self) -> u32 {
        self.left_mv.saturating_add(self.right_mv)
    }
}

// ---------------------------------------------------------------------------
// 3. Level-Up / Class Enchantments & Dungeon Branching (CR 716 / CR 309)
// ---------------------------------------------------------------------------

/// Tiered P/T and ability band for a Level-Up creature (CR 711).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelBand {
    /// Minimum inclusive level counters for this band.
    pub min_level: u32,
    /// Optional maximum inclusive level counters (`None` means `min_level+`).
    pub max_level: Option<u32>,
    /// Power in this band.
    pub power: i32,
    /// Toughness in this band.
    pub toughness: i32,
    /// Ability label granted in this band.
    pub ability_tag: String,
}

/// Errors returned by Level-Up or Class progression actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LevelError {
    /// Level-Up / Class advancement may only be activated at sorcery speed.
    #[error("level progression may only be activated at sorcery speed by the active player")]
    NotSorcerySpeed,
    /// Class is already at its maximum level.
    #[error("class enchantment is already at max level {max_level}")]
    AlreadyMaxLevel { max_level: u32 },
}

/// Authoritative runtime state for a Level-Up permanent (CR 711).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelUpPermanent {
    /// Current number of level counters.
    pub level_counters: u32,
    /// Ordered tier bands.
    pub bands: Vec<LevelBand>,
}

impl LevelUpPermanent {
    /// Creates a new Level-Up permanent starting with `0` level counters.
    #[must_use]
    pub fn new(bands: Vec<LevelBand>) -> Self {
        Self {
            level_counters: 0,
            bands,
        }
    }

    /// Adds one level counter at sorcery speed (CR 702.87a).
    pub fn activate_level_up(
        &mut self,
        sorcery_speed: bool,
        active_is_controller: bool,
    ) -> Result<u32, LevelError> {
        if !sorcery_speed || !active_is_controller {
            return Err(LevelError::NotSorcerySpeed);
        }
        self.level_counters = self.level_counters.saturating_add(1);
        Ok(self.level_counters)
    }

    /// Returns the currently active level band for `self.level_counters`.
    #[must_use]
    pub fn current_band(&self) -> Option<&LevelBand> {
        self.bands.iter().find(|b| {
            self.level_counters >= b.min_level
                && b.max_level.is_none_or(|hi| self.level_counters <= hi)
        })
    }
}

/// Authoritative runtime state for a Class enchantment (CR 716).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassEnchantment {
    /// Current unlocked Class level (starts at `1`).
    pub current_level: u32,
    /// Maximum Class level (typically `3`).
    pub max_level: u32,
    /// Cumulative ability labels for levels `1..=max_level`.
    pub abilities: Vec<String>,
}

impl ClassEnchantment {
    /// Creates a new Class enchantment starting at level `1`.
    #[must_use]
    pub fn new(abilities: Vec<String>) -> Self {
        let max_level = u32::try_from(abilities.len()).unwrap_or(u32::MAX);
        Self {
            current_level: u32::from(max_level > 0),
            max_level,
            abilities,
        }
    }

    /// Advances sequentially from `current_level` to `current_level + 1` at sorcery speed.
    pub fn advance_level(
        &mut self,
        sorcery_speed: bool,
        active_is_controller: bool,
    ) -> Result<u32, LevelError> {
        if !sorcery_speed || !active_is_controller {
            return Err(LevelError::NotSorcerySpeed);
        }
        if self.current_level >= self.max_level {
            return Err(LevelError::AlreadyMaxLevel {
                max_level: self.max_level,
            });
        }
        self.current_level += 1;
        Ok(self.current_level)
    }

    /// Returns all cumulative active abilities (`1..=current_level`, CR 716.2a).
    #[must_use]
    pub fn active_abilities(&self) -> &[String] {
        let end = (self.current_level as usize).min(self.abilities.len());
        &self.abilities[..end]
    }
}

/// Branch choice when advancing through Undercity dungeon rooms (CR 309 / CR 725).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UndercityBranch {
    /// Leftmost outgoing doorway.
    Left,
    /// Center doorway (when three paths exist) or right fallback.
    Middle,
    /// Rightmost outgoing doorway.
    Right,
}

/// Returns the chosen next room inside the Undercity (`None` when completing the dungeon).
#[must_use]
pub const fn undercity_next_room(
    current: RulesUndercityRoom,
    branch: UndercityBranch,
) -> Option<RulesUndercityRoom> {
    match (current, branch) {
        (RulesUndercityRoom::SecretEntrance, UndercityBranch::Left) => {
            Some(RulesUndercityRoom::Forge)
        }
        (RulesUndercityRoom::SecretEntrance, _) => Some(RulesUndercityRoom::LostWell),
        (RulesUndercityRoom::Forge, UndercityBranch::Left) => Some(RulesUndercityRoom::Trap),
        (RulesUndercityRoom::Forge, _) => Some(RulesUndercityRoom::Arena),
        (RulesUndercityRoom::LostWell, UndercityBranch::Left) => Some(RulesUndercityRoom::Arena),
        (RulesUndercityRoom::LostWell, _) => Some(RulesUndercityRoom::Stash),
        (RulesUndercityRoom::Trap, _) => Some(RulesUndercityRoom::Archives),
        (RulesUndercityRoom::Arena, UndercityBranch::Left) => Some(RulesUndercityRoom::Archives),
        (RulesUndercityRoom::Arena, _) => Some(RulesUndercityRoom::Catacombs),
        (RulesUndercityRoom::Stash, _) => Some(RulesUndercityRoom::Catacombs),
        (RulesUndercityRoom::Archives | RulesUndercityRoom::Catacombs, _) => {
            Some(RulesUndercityRoom::ThroneOfTheDeadThree)
        }
        (RulesUndercityRoom::ThroneOfTheDeadThree, _) => None,
    }
}

// ---------------------------------------------------------------------------
// 4. Phasing, Ward, Protection (DEBT), and Hexproof-From
// ---------------------------------------------------------------------------

/// Phasing state for a permanent (CR 702.26).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PhasingState {
    /// Whether the permanent is currently phased out.
    pub phased_out: bool,
}

/// Outcome of phasing in or out (CR 702.26d: never triggers LTB or ETB).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhasingTransitionOutcome {
    /// New phased-out flag.
    pub phased_out: bool,
    /// Always `false`: phasing out does not trigger leaves-the-battlefield abilities.
    pub triggers_ltb: bool,
    /// Always `false`: phasing in does not trigger enters-the-battlefield abilities.
    pub triggers_etb: bool,
}

impl PhasingState {
    /// Creates a phased-in state.
    #[must_use]
    pub const fn new() -> Self {
        Self { phased_out: false }
    }

    /// Phases the permanent out without triggering LTB (CR 702.26d).
    pub const fn phase_out(&mut self) -> PhasingTransitionOutcome {
        self.phased_out = true;
        PhasingTransitionOutcome {
            phased_out: true,
            triggers_ltb: false,
            triggers_etb: false,
        }
    }

    /// Phases the permanent back in during untap step without triggering ETB (CR 702.26a/d).
    pub const fn phase_in_before_untap(&mut self) -> PhasingTransitionOutcome {
        self.phased_out = false;
        PhasingTransitionOutcome {
            phased_out: false,
            triggers_ltb: false,
            triggers_etb: false,
        }
    }
}

/// Resolution result for a Ward trigger (CR 702.21a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WardOutcome {
    /// Opponent paid the ward cost; spell or ability remains on the stack.
    ResolvedPaid,
    /// Opponent declined or could not pay; spell or ability is countered.
    CounteredUnpaid,
    /// Spell or ability cannot be countered, so Ward resolves with no effect.
    BypassedUncounterable,
}

/// Evaluates a Ward trigger (CR 702.21a).
#[must_use]
pub const fn resolve_ward(ward_paid: bool, spell_uncounterable: bool) -> WardOutcome {
    if ward_paid {
        WardOutcome::ResolvedPaid
    } else if spell_uncounterable {
        WardOutcome::BypassedUncounterable
    } else {
        WardOutcome::CounteredUnpaid
    }
}

/// One of the four DEBT pillars enforced by Protection (CR 702.16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtectionDomain {
    /// D: Damage prevented.
    Damage,
    /// E: Enchantments/Equipment/Fortifications detached.
    EnchantOrEquip,
    /// B: Blocking is illegal.
    Block,
    /// T: Targeting is illegal.
    Target,
}

/// Outcome of evaluating a Protection DEBT rule check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DebtVerdict {
    /// No matching protection applies; interaction proceeds.
    Allowed,
    /// Damage from the protected quality is prevented (CR 702.16e).
    DamagePrevented,
    /// Attachment from the protected quality detaches as an SBA (CR 702.16c/d).
    AttachmentDetached,
    /// Blocking by the protected quality is illegal (CR 702.16f).
    IllegalBlock,
    /// Targeting by the protected quality is illegal (CR 702.16b).
    IllegalTarget,
}

/// Evaluates Protection (DEBT) against a single interaction domain.
#[must_use]
pub const fn evaluate_protection_debt(
    protected_from_source: bool,
    domain: ProtectionDomain,
) -> DebtVerdict {
    if !protected_from_source {
        return DebtVerdict::Allowed;
    }
    match domain {
        ProtectionDomain::Damage => DebtVerdict::DamagePrevented,
        ProtectionDomain::EnchantOrEquip => DebtVerdict::AttachmentDetached,
        ProtectionDomain::Block => DebtVerdict::IllegalBlock,
        ProtectionDomain::Target => DebtVerdict::IllegalTarget,
    }
}

/// Qualifier for Hexproof and Hexproof-From (CR 702.11).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HexproofFilter {
    /// Unconditional hexproof against all opponent spells and abilities.
    All,
    /// Hexproof from a specific color (e.g. hexproof from black).
    Color(Color),
    /// Hexproof from a specific card type (e.g. hexproof from instants).
    CardType(String),
}

/// Returns `true` when `filter` prevents an opponent source from targeting the protected object.
#[must_use]
pub fn hexproof_blocks_targeting(
    filter: &HexproofFilter,
    is_opponent: bool,
    source_colors: ColorIdentity,
    source_types: &[&str],
) -> bool {
    if !is_opponent {
        return false;
    }
    match filter {
        HexproofFilter::All => true,
        HexproofFilter::Color(color) => source_colors.contains(*color),
        HexproofFilter::CardType(req_type) => source_types
            .iter()
            .any(|t| t.eq_ignore_ascii_case(req_type)),
    }
}
