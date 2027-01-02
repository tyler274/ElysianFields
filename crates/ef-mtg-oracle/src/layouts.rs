//! Universal MTG card layouts (all 23 official layouts) and CR 708/702.26/730/729/707 states.

use std::fmt;

use ef_mtg_cards::{CardTypeLine, Supertype};
use ef_mtg_cr::RuleNumber;
use ef_mtg_rules::{CardDef, CardDefId, ColorIdentity, CommanderLegality, ManaCost};
use serde::{Deserialize, Serialize};

/// All 23 official Magic: The Gathering card layouts supported by the universal card model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardLayout {
    /// Standard single-face card layout.
    Normal,
    /// Split card with two halves on one face.
    Split,
    /// Split card carrying the Fuse ability (CR 702.102).
    Fuse,
    /// Flip card rotated 180 degrees when flipped (CR 710).
    Flip,
    /// Transforming double-faced card (CR 712).
    TransformDfc,
    /// Modal double-faced card where either face may be played (CR 712).
    ModalDfc,
    /// Card bearing an Adventure secondary spell face (CR 715).
    Adventure,
    /// Card that combines with another card to form a melded permanent (CR 712.4).
    Meld,
    /// Leveler card with level-up P/T and ability bands (CR 711).
    Leveler,
    /// Enchantment Saga with chapter abilities (CR 714).
    Saga,
    /// Enchantment Class with progressive level bands (CR 716).
    Class,
    /// Enchantment Case with to-solve condition and solved ability (CR 719).
    Case,
    /// Split enchantment Room with two lockable doors (CR 709.5).
    Room,
    /// Artifact creature with an alternative Prototype stat box (CR 718).
    Prototype,
    /// Creature layout supporting the Mutate stack ability (CR 729).
    Mutate,
    /// Planeswalker card with loyalty abilities (CR 306).
    Planeswalker,
    /// Battle card with defense counters and transforming back face (CR 310).
    Battle,
    /// Emblem object residing in the command zone (CR 114).
    Emblem,
    /// Archenemy scheme card (CR 904).
    Scheme,
    /// Planechase plane card (CR 901).
    Plane,
    /// Planechase phenomenon card (CR 901).
    Phenomenon,
    /// Conspiracy draft-and-command-zone card (CR 905).
    Conspiracy,
    /// Vanguard avatar modifier card (CR 902).
    Vanguard,
}

impl CardLayout {
    /// Complete ordered list of all 23 official layouts.
    pub const ALL: [Self; 23] = [
        Self::Normal,
        Self::Split,
        Self::Fuse,
        Self::Flip,
        Self::TransformDfc,
        Self::ModalDfc,
        Self::Adventure,
        Self::Meld,
        Self::Leveler,
        Self::Saga,
        Self::Class,
        Self::Case,
        Self::Room,
        Self::Prototype,
        Self::Mutate,
        Self::Planeswalker,
        Self::Battle,
        Self::Emblem,
        Self::Scheme,
        Self::Plane,
        Self::Phenomenon,
        Self::Conspiracy,
        Self::Vanguard,
    ];

    /// Canonical snake_case identifier for this layout.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Split => "split",
            Self::Fuse => "fuse",
            Self::Flip => "flip",
            Self::TransformDfc => "transform_dfc",
            Self::ModalDfc => "modal_dfc",
            Self::Adventure => "adventure",
            Self::Meld => "meld",
            Self::Leveler => "leveler",
            Self::Saga => "saga",
            Self::Class => "class",
            Self::Case => "case",
            Self::Room => "room",
            Self::Prototype => "prototype",
            Self::Mutate => "mutate",
            Self::Planeswalker => "planeswalker",
            Self::Battle => "battle",
            Self::Emblem => "emblem",
            Self::Scheme => "scheme",
            Self::Plane => "plane",
            Self::Phenomenon => "phenomenon",
            Self::Conspiracy => "conspiracy",
            Self::Vanguard => "vanguard",
        }
    }

    /// Parses an offline MTGJSON layout string into a [`CardLayout`].
    #[must_use]
    pub fn from_mtgjson_layout(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "normal" => Some(Self::Normal),
            "split" | "aftermath" => Some(Self::Split),
            "fuse" => Some(Self::Fuse),
            "flip" => Some(Self::Flip),
            "transform" | "transform_dfc" => Some(Self::TransformDfc),
            "modal_dfc" | "modaldfc" => Some(Self::ModalDfc),
            "adventure" => Some(Self::Adventure),
            "meld" => Some(Self::Meld),
            "leveler" => Some(Self::Leveler),
            "saga" => Some(Self::Saga),
            "class" => Some(Self::Class),
            "case" => Some(Self::Case),
            "room" => Some(Self::Room),
            "prototype" => Some(Self::Prototype),
            "mutate" => Some(Self::Mutate),
            "planeswalker" => Some(Self::Planeswalker),
            "battle" => Some(Self::Battle),
            "emblem" => Some(Self::Emblem),
            "scheme" => Some(Self::Scheme),
            "plane" | "planar" => Some(Self::Plane),
            "phenomenon" => Some(Self::Phenomenon),
            "conspiracy" => Some(Self::Conspiracy),
            "vanguard" => Some(Self::Vanguard),
            _ => None,
        }
    }

    /// Returns `true` for layouts that commonly carry two or more distinct faces.
    #[must_use]
    pub const fn is_multi_face(self) -> bool {
        matches!(
            self,
            Self::Split
                | Self::Fuse
                | Self::Flip
                | Self::TransformDfc
                | Self::ModalDfc
                | Self::Adventure
                | Self::Meld
                | Self::Room
                | Self::Battle
        )
    }

    /// Returns `true` for non-deck/auxiliary game objects (emblems, schemes, planes, etc.).
    #[must_use]
    pub const fn is_auxiliary_object(self) -> bool {
        matches!(
            self,
            Self::Emblem
                | Self::Scheme
                | Self::Plane
                | Self::Phenomenon
                | Self::Conspiracy
                | Self::Vanguard
        )
    }
}

impl fmt::Display for CardLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Characteristics of a face-down permanent or spell per CR 708.2a.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaceDownCharacteristics {
    /// Face-down permanents have no name (CR 708.2a).
    pub name: Option<String>,
    /// Card types; always `["Creature"]` (CR 708.2a).
    pub types: Vec<String>,
    /// Subtypes; always empty (CR 708.2a).
    pub subtypes: Vec<String>,
    /// Color identity; always colorless (CR 708.2a).
    pub color_identity: ColorIdentity,
    /// Power; always `2` (CR 708.2a).
    pub power: i32,
    /// Toughness; always `2` (CR 708.2a).
    pub toughness: i32,
    /// Rules text; always empty (CR 708.2a).
    pub rules_text: String,
    /// Mana value; always `0` (CR 708.2a, CR 202.3a).
    pub mana_value: u32,
    /// Face-down provenance state that created this permanent.
    pub source_state: FaceDownState,
}

/// Face-down status tracking for permanents and spells (CR 708).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FaceDownState {
    /// Object is face up and uses its printed/copied characteristics.
    #[default]
    FaceUp,
    /// Object was cast face down using Morph (CR 702.37).
    Morph,
    /// Object was put onto the battlefield face down via Manifest (CR 701.34).
    Manifest,
    /// Object was put onto the battlefield face down via Cloak (CR 701.58).
    Cloak,
    /// Object was cast face down using Disguise (CR 702.168).
    Disguise,
}

impl FaceDownState {
    /// Returns `true` if the object is currently face down.
    #[must_use]
    pub const fn is_face_down(self) -> bool {
        !matches!(self, Self::FaceUp)
    }

    /// Returns `true` if the face-down status inherently grants Ward `{2}` (Cloak/Disguise).
    #[must_use]
    pub const fn grants_ward_two(self) -> bool {
        matches!(self, Self::Cloak | Self::Disguise)
    }

    /// Associated Comprehensive Rules reference for this face-down status.
    #[must_use]
    pub const fn cr_rule(self) -> RuleNumber {
        match self {
            Self::FaceUp => RuleNumber::sub(708, 1),
            Self::Morph => RuleNumber::sub(702, 37),
            Self::Manifest => RuleNumber::sub(701, 34),
            Self::Cloak => RuleNumber::sub(701, 58),
            Self::Disguise => RuleNumber::sub(702, 168),
        }
    }

    /// Returns the CR 708.2a effective face-down characteristics when face down:
    /// a 2/2 colorless nameless creature with no text, no subtypes, and mana value 0.
    ///
    /// Returns `None` when [`Self::FaceUp`].
    #[must_use]
    pub fn effective_characteristics_when_face_down(self) -> Option<FaceDownCharacteristics> {
        if !self.is_face_down() {
            return None;
        }
        Some(FaceDownCharacteristics {
            name: None,
            types: vec!["Creature".to_owned()],
            subtypes: Vec::new(),
            color_identity: ColorIdentity::EMPTY,
            power: 2,
            toughness: 2,
            rules_text: String::new(),
            mana_value: 0,
            source_state: self,
        })
    }
}

/// Phasing status of a permanent (CR 702.26).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PhasingState {
    /// Permanent is phased in and behaves normally.
    #[default]
    PhasedIn,
    /// Permanent is phased out and treated as though it does not exist (CR 702.26b).
    PhasedOut,
}

impl PhasingState {
    /// Associated Comprehensive Rules reference (`702.26`).
    #[must_use]
    pub const fn cr_rule() -> RuleNumber {
        RuleNumber::sub(702, 26)
    }

    /// Returns `true` if the permanent is currently phased in.
    #[must_use]
    pub const fn is_phased_in(self) -> bool {
        matches!(self, Self::PhasedIn)
    }

    /// Returns the next phasing state when toggling during the untap step (CR 702.26a).
    #[must_use]
    pub const fn next_on_untap(self) -> Self {
        match self {
            Self::PhasedIn => Self::PhasedOut,
            Self::PhasedOut => Self::PhasedIn,
        }
    }

    /// Toggles phasing state in place during the untap step and returns the updated state.
    pub fn toggle_phase_on_untap(&mut self) -> Self {
        *self = self.next_on_untap();
        *self
    }
}

/// Global Day/Night designation state (CR 730).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DayNightGlobal {
    /// Neither day nor night has been set in the game yet.
    #[default]
    Unset,
    /// It is currently day (CR 730.2a).
    Day,
    /// It is currently night (CR 730.2b).
    Night,
}

impl DayNightGlobal {
    /// Associated Comprehensive Rules reference (`730`).
    #[must_use]
    pub const fn cr_rule() -> RuleNumber {
        RuleNumber::major(730)
    }

    /// Advances Day/Night status based on the number of spells cast during the previous turn.
    ///
    /// Per CR 730.2:
    /// - If it is `Day` and `prev_turn_spells == 0`, it becomes `Night`.
    /// - If it is `Night` and `prev_turn_spells >= 2`, it becomes `Day`.
    /// - If it is `Unset`, it remains `Unset` until an effect explicitly sets day or night.
    pub fn advance_for_spells_cast(&mut self, prev_turn_spells: u32) -> Self {
        *self = match *self {
            Self::Day if prev_turn_spells == 0 => Self::Night,
            Self::Night if prev_turn_spells >= 2 => Self::Day,
            current => current,
        };
        *self
    }

    /// Explicitly sets the game to Day (e.g., when a Daybound permanent enters).
    pub fn set_day(&mut self) -> Self {
        *self = Self::Day;
        *self
    }

    /// Explicitly sets the game to Night (e.g., via an effect that makes it night).
    pub fn set_night(&mut self) -> Self {
        *self = Self::Night;
        *self
    }
}

/// Merged permanent stack created by Mutate (CR 729).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutateStack {
    /// Topmost card whose printed characteristics define the merged permanent.
    pub top_card: CardDefId,
    /// Cards placed underneath the top card, ordered top-to-bottom.
    #[serde(default)]
    pub under_cards: Vec<CardDefId>,
}

impl MutateStack {
    /// Creates a single-card stack with `top_card` on top.
    #[must_use]
    pub fn new(top_card: CardDefId) -> Self {
        Self {
            top_card,
            under_cards: Vec::new(),
        }
    }

    /// Associated Comprehensive Rules reference (`729`).
    #[must_use]
    pub const fn cr_rule() -> RuleNumber {
        RuleNumber::major(729)
    }

    /// Mutates `new_top` onto the top of the merged permanent stack.
    pub fn mutate_on_top(&mut self, new_top: CardDefId) {
        let previous_top = std::mem::replace(&mut self.top_card, new_top);
        self.under_cards.insert(0, previous_top);
    }

    /// Mutates `new_under` underneath the merged permanent stack (at the bottom).
    pub fn mutate_under(&mut self, new_under: CardDefId) {
        self.under_cards.push(new_under);
    }

    /// Returns all card identifiers in top-to-bottom stack order.
    #[must_use]
    pub fn stack_order(&self) -> Vec<&CardDefId> {
        let mut order = Vec::with_capacity(1 + self.under_cards.len());
        order.push(&self.top_card);
        order.extend(self.under_cards.iter());
        order
    }

    /// Total number of merged components in the stack.
    #[must_use]
    pub fn len(&self) -> usize {
        1 + self.under_cards.len()
    }

    /// Always returns `false` because a `MutateStack` always retains a `top_card`.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        false
    }
}

/// Overlay tracking Layer 1 copy modifications and exceptions (CR 707).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopyOverlay {
    /// Name of the original object being copied.
    pub source_name: String,
    /// Copiable characteristic names overridden by copy exceptions.
    #[serde(default)]
    pub copiable_values_overridden: Vec<String>,
}

impl CopyOverlay {
    /// Constructs a new copy overlay referencing `source_name`.
    #[must_use]
    pub fn new(source_name: impl Into<String>, copiable_values_overridden: Vec<String>) -> Self {
        Self {
            source_name: source_name.into(),
            copiable_values_overridden,
        }
    }

    /// Associated Comprehensive Rules reference (`707`).
    #[must_use]
    pub const fn cr_rule() -> RuleNumber {
        RuleNumber::major(707)
    }

    /// Records an overridden copiable characteristic if not already present.
    pub fn record_override(&mut self, field_name: impl Into<String>) {
        let name = field_name.into();
        if !self.copiable_values_overridden.contains(&name) {
            self.copiable_values_overridden.push(name);
        }
    }
}

/// Single printed face of a universal card definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardFace {
    /// Printed face name.
    pub name: String,
    /// Optional raw mana cost string (for example, `"{2}{U}{U}"`).
    #[serde(default)]
    pub mana_cost: Option<String>,
    /// Optional parsed typed mana cost derived from `mana_cost`.
    #[serde(default)]
    pub parsed_mana_cost: Option<ManaCost>,
    /// Printed type line text (for example, `"Legendary Creature - Human Wizard"`).
    pub type_line: String,
    /// Optional structured type line parsed from `type_line`.
    #[serde(default)]
    pub structured_type_line: Option<CardTypeLine>,
    /// Printed oracle rules text for this face.
    #[serde(default)]
    pub oracle_text: String,
    /// Optional printed `(power, toughness)` for creature faces.
    #[serde(default)]
    pub power_toughness: Option<(i32, i32)>,
    /// Optional starting loyalty value for planeswalker faces.
    #[serde(default)]
    pub loyalty: Option<String>,
    /// Optional starting defense value for battle faces.
    #[serde(default)]
    pub defense: Option<String>,
    /// Extracted keyword ability names for this face.
    #[serde(default)]
    pub keywords: Vec<String>,
}

/// Universal multi-face card definition supporting all 23 official layouts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UniversalCardDef {
    /// Stable card definition identifier.
    pub id: CardDefId,
    /// Canonical display name (joined with `" // "` for multi-face cards).
    pub name: String,
    /// Official card layout variant.
    pub layout: CardLayout,
    /// Ordered faces (front/primary face first).
    pub faces: Vec<CardFace>,
    /// Combined CR 903.4 color identity across all faces.
    pub color_identity: ColorIdentity,
    /// Commander slot eligibility per CR 903.3.
    pub is_commander_eligible: CommanderLegality,
}

impl UniversalCardDef {
    /// Returns the front/primary face of the card, if present.
    #[must_use]
    pub fn primary_face(&self) -> Option<&CardFace> {
        self.faces.first()
    }

    /// Concatenates non-empty oracle text across all faces separated by blank lines.
    #[must_use]
    pub fn combined_oracle_text(&self) -> String {
        self.faces
            .iter()
            .map(|face| face.oracle_text.trim())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Converts this universal definition into the minimal [`CardDef`] consumed by `ef-mtg-rules`.
    #[must_use]
    pub fn to_card_def(&self) -> CardDef {
        let primary = self.primary_face();
        let (is_legendary, is_basic_land) = match primary {
            Some(face) => {
                if let Some(structured) = &face.structured_type_line {
                    (structured.is_legendary(), structured.is_basic_land())
                } else {
                    let lower = face.type_line.to_ascii_lowercase();
                    let legendary = lower.split_whitespace().any(|tok| tok == "legendary");
                    let basic = lower.split_whitespace().any(|tok| tok == "basic");
                    let land = lower.split_whitespace().any(|tok| tok == "land");
                    (legendary, basic && land)
                }
            }
            None => (false, false),
        };
        let can_be_commander = self.is_commander_eligible != CommanderLegality::NotEligible;
        let power_toughness = primary.and_then(|face| face.power_toughness);

        // Ensure structured supertype check agrees if present.
        let is_legendary = is_legendary
            || primary
                .and_then(|face| face.structured_type_line.as_ref())
                .is_some_and(|line| line.supertypes.contains(&Supertype::Legendary));

        CardDef {
            id: self.id.clone(),
            name: self.name.clone(),
            color_identity: self.color_identity,
            is_legendary,
            is_basic_land,
            can_be_commander,
            commander_legality: self.is_commander_eligible,
            power_toughness,
        }
    }
}
