//! Domain model for Commander synergy graphs, combo detection, and Bracket 1-5 diagnostics.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// Basis-point scale representing 100.00%.
pub const BPS_SCALE: u32 = 10_000;

/// Minimum supported Commander Bracket.
pub const MIN_BRACKET: u8 = 1;

/// Maximum supported Commander Bracket.
pub const MAX_BRACKET: u8 = 5;

/// Color identity symbols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ManaColor {
    White,
    Blue,
    Black,
    Red,
    Green,
}

/// Functional role a card plays inside a Commander deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CardRole {
    Ramp,
    Draw,
    Removal,
    BoardWipe,
    Tutor,
    WinCon,
    Protection,
    Finisher,
    ComboPiece,
    GraveyardEnabler,
    TokenGen,
    Land,
}

impl CardRole {
    /// Returns `true` for foundational staple roles that justify inclusion even with zero tag edges.
    #[must_use]
    pub const fn is_staple_role(self) -> bool {
        matches!(
            self,
            Self::Ramp
                | Self::Draw
                | Self::Removal
                | Self::BoardWipe
                | Self::Tutor
                | Self::Protection
                | Self::Land
        )
    }
}

/// Bracket-relevant card classification trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BracketTrait {
    GameChanger,
    FastMana,
    MassLandDenial,
    ExtraTurn,
}

/// Synergy profile describing a single card in a Commander deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardSynergyProfile {
    pub card_id: String,
    pub name: String,
    pub mana_value: u8,
    pub colors: BTreeSet<ManaColor>,
    pub roles: BTreeSet<CardRole>,
    pub tags: BTreeSet<String>,
    pub bracket_traits: BTreeSet<BracketTrait>,
}

impl CardSynergyProfile {
    /// Creates a new card profile with empty sets.
    #[must_use]
    pub fn new(card_id: impl Into<String>, name: impl Into<String>, mana_value: u8) -> Self {
        Self {
            card_id: card_id.into(),
            name: name.into(),
            mana_value,
            colors: BTreeSet::new(),
            roles: BTreeSet::new(),
            tags: BTreeSet::new(),
            bracket_traits: BTreeSet::new(),
        }
    }

    /// Adds a mana color to this card profile.
    #[must_use]
    pub fn with_color(mut self, color: ManaColor) -> Self {
        let _ = self.colors.insert(color);
        self
    }

    /// Adds a functional role to this card profile.
    #[must_use]
    pub fn with_role(mut self, role: CardRole) -> Self {
        let _ = self.roles.insert(role);
        self
    }

    /// Adds multiple functional roles to this card profile.
    #[must_use]
    pub fn with_roles(mut self, roles: impl IntoIterator<Item = CardRole>) -> Self {
        for role in roles {
            let _ = self.roles.insert(role);
        }
        self
    }

    /// Adds a normalized lowercase synergy tag to this card profile.
    #[must_use]
    pub fn with_tag(mut self, tag: impl AsRef<str>) -> Self {
        let normalized = tag.as_ref().trim().to_ascii_lowercase();
        if !normalized.is_empty() {
            let _ = self.tags.insert(normalized);
        }
        self
    }

    /// Adds multiple normalized lowercase synergy tags to this card profile.
    #[must_use]
    pub fn with_tags<S: AsRef<str>>(mut self, tags: impl IntoIterator<Item = S>) -> Self {
        for tag in tags {
            let normalized = tag.as_ref().trim().to_ascii_lowercase();
            if !normalized.is_empty() {
                let _ = self.tags.insert(normalized);
            }
        }
        self
    }

    /// Adds a Bracket classification trait.
    #[must_use]
    pub fn with_bracket_trait(mut self, bracket_trait: BracketTrait) -> Self {
        let _ = self.bracket_traits.insert(bracket_trait);
        self
    }

    /// Marks the card as a Game Changer.
    #[must_use]
    pub fn with_game_changer(self) -> Self {
        self.with_bracket_trait(BracketTrait::GameChanger)
    }

    /// Marks the card as fast mana.
    #[must_use]
    pub fn with_fast_mana(self) -> Self {
        self.with_bracket_trait(BracketTrait::FastMana)
    }

    /// Marks the card as mass land denial.
    #[must_use]
    pub fn with_mass_land_denial(self) -> Self {
        self.with_bracket_trait(BracketTrait::MassLandDenial)
    }

    /// Marks the card as an extra-turn spell or repeatable extra-turn engine.
    #[must_use]
    pub fn with_extra_turn(self) -> Self {
        self.with_bracket_trait(BracketTrait::ExtraTurn)
    }

    /// Returns `true` if this card is flagged as a Game Changer.
    #[must_use]
    pub fn is_game_changer(&self) -> bool {
        self.bracket_traits.contains(&BracketTrait::GameChanger)
    }

    /// Returns `true` if this card is flagged as fast mana.
    #[must_use]
    pub fn is_fast_mana(&self) -> bool {
        self.bracket_traits.contains(&BracketTrait::FastMana)
    }

    /// Returns `true` if this card is flagged as mass land denial.
    #[must_use]
    pub fn is_mass_land_denial(&self) -> bool {
        self.bracket_traits.contains(&BracketTrait::MassLandDenial)
    }

    /// Returns `true` if this card is flagged as an extra-turn card.
    #[must_use]
    pub fn is_extra_turn(&self) -> bool {
        self.bracket_traits.contains(&BracketTrait::ExtraTurn)
    }

    /// Returns `true` if this card carries at least one staple role.
    #[must_use]
    pub fn has_staple_role(&self) -> bool {
        self.roles.iter().copied().any(CardRole::is_staple_role)
    }
}

/// Outcome category for a known combo line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ComboKind {
    InfiniteMana,
    InfiniteDamage,
    InfiniteTurns,
    InfiniteTokens,
    Lock,
    InstantWin,
}

/// Catalog entry defining a 2-card or 3-card combo line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComboLine {
    pub id: String,
    pub name: String,
    pub pieces: Vec<String>,
    pub kind: ComboKind,
    pub bracket_impact: u8,
    pub description: String,
}

impl ComboLine {
    /// Creates a new combo line definition.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        pieces: impl IntoIterator<Item = impl Into<String>>,
        kind: ComboKind,
        bracket_impact: u8,
        description: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            pieces: pieces.into_iter().map(Into::into).collect(),
            kind,
            bracket_impact,
            description: description.into(),
        }
    }
}

/// A combo line fully assembled in the analyzed deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedCombo {
    pub combo_id: String,
    pub name: String,
    pub kind: ComboKind,
    pub piece_count: u8,
    pub present_pieces: Vec<String>,
    pub bracket_impact: u8,
    pub description: String,
}

/// A combo line missing exactly one piece in the analyzed deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NearMissCombo {
    pub combo_id: String,
    pub name: String,
    pub kind: ComboKind,
    pub present_pieces: Vec<String>,
    pub missing_piece: String,
    pub bracket_impact: u8,
    pub hint: String,
}

/// Aggregated role counts across all unique cards in the deck (including commander).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckRoleCounts {
    pub total_cards: u32,
    pub lands: u32,
    pub ramp: u32,
    pub draw: u32,
    pub removal: u32,
    pub board_wipes: u32,
    pub tutors: u32,
    pub win_cons: u32,
    pub protection: u32,
    pub finishers: u32,
    pub combo_pieces: u32,
    pub graveyard_enablers: u32,
    pub token_gens: u32,
}

/// Comparison outcome for a deck role ratio check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RoleRatioStatus {
    Deficient,
    Healthy,
    Excess,
}

/// Integer basis-point check for a core Commander role target range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleRatioCheck {
    pub role: CardRole,
    pub count: u32,
    pub target_min_bps: u32,
    pub target_max_bps: u32,
    pub actual_bps: u32,
    pub status: RoleRatioStatus,
    pub guidance: String,
}

/// Weighted undirected synergy edge between two cards (canonical `from < to`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynergyEdge {
    pub from: String,
    pub to: String,
    pub shared_tags: Vec<String>,
    pub weight_bps: u32,
}

/// Diagnostic note for a non-commander card lacking both synergy edges and staple roles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeadCardNote {
    pub card_id: String,
    pub name: String,
    pub reason: String,
}

/// Category of Bracket 1-5 rule flag triggered by a deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BracketFlagKind {
    GameChangers,
    FastMana,
    MassLandDenial,
    ExtraTurns,
    TwoCardCombos,
    ThreeCardCombos,
    Tutors,
}

/// Individual Bracket 1-5 flag emitted by the analyzer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BracketFlag {
    pub kind: BracketFlagKind,
    pub count: u32,
    pub min_bracket: u8,
    pub summary: String,
}

/// Complete Bracket 1-5 assessment with human-readable rationale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BracketAssessment {
    pub recommended_bracket: u8,
    pub game_changer_count: u32,
    pub fast_mana_count: u32,
    pub mass_land_denial_count: u32,
    pub extra_turn_count: u32,
    pub two_card_combo_count: u32,
    pub three_card_combo_count: u32,
    pub tutor_count: u32,
    pub flags: Vec<BracketFlag>,
    pub reason: String,
}

/// Complete deterministic report emitted by `analyze_commander_synergy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynergyDiagnosticReport {
    pub deck_name: String,
    pub commander_id: String,
    pub commander_name: String,
    pub card_count: u32,
    pub role_counts: DeckRoleCounts,
    pub role_checks: Vec<RoleRatioCheck>,
    pub edges: Vec<SynergyEdge>,
    pub dead_cards: Vec<DeadCardNote>,
    pub average_edge_weight_bps: u32,
    pub synergy_density_bps: u32,
    pub present_combos: Vec<DetectedCombo>,
    pub near_miss_combos: Vec<NearMissCombo>,
    pub bracket: BracketAssessment,
    pub digest_fnv1a64: u64,
}
