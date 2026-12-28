//! Deterministic greedy set-cover packer placing every MTG catalog card (28,000+)
//! into legal 4-player singleton, color-identity-aware Commander pods.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ef_mtg_catalog_scale::{
    CANONICAL_AUDIT_CARD_COUNT, CANONICAL_CHUNK_SIZE, generate_catalog_chunk, seed_archetype_cards,
};
use ef_mtg_corpus::{COMMANDER_TOTAL_DECK_SIZE, fnv1a_64};
use serde::{Deserialize, Serialize};

use crate::error::FullCorpusError;
use crate::ratchet::ratio_bps;

/// Standard 4-player Commander pod seat count.
pub const COMMANDER_POD_SEATS: usize = 4;

/// Hard upper bound on catalog card count materialized or packed by set cover.
pub const MAX_SET_COVER_CARD_COUNT: usize = 200_000;

/// Maximum deck slots per Commander deck (1 commander + 99 singleton library cards).
const DECK_SIZE: usize = COMMANDER_TOTAL_DECK_SIZE;

/// Maximum non-commander library cards per Commander deck.
const LIBRARY_SIZE: usize = DECK_SIZE - 1;

/// Maximum sample uncovered card diagnostics retained in summary output.
const MAX_UNCOVERED_DIAGNOSTICS: usize = 64;

/// Canonical ordered list of all 23 official MTG card layout identifiers.
pub const ALL_LAYOUT_KEYS: [&str; 23] = [
    "normal",
    "split",
    "fuse",
    "flip",
    "transform_dfc",
    "modal_dfc",
    "adventure",
    "meld",
    "leveler",
    "saga",
    "class",
    "case",
    "room",
    "prototype",
    "mutate",
    "planeswalker",
    "battle",
    "emblem",
    "scheme",
    "plane",
    "phenomenon",
    "conspiracy",
    "vanguard",
];

/// Canonical WUBRG color-identity bitmask (`W=1, U=2, B=4, R=8, G=16`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ColorMask(u8);

impl ColorMask {
    /// Colorless color identity (`0`).
    pub const COLORLESS: Self = Self(0);
    /// White bit (`W`).
    pub const WHITE: Self = Self(1 << 0);
    /// Blue bit (`U`).
    pub const BLUE: Self = Self(1 << 1);
    /// Black bit (`B`).
    pub const BLACK: Self = Self(1 << 2);
    /// Red bit (`R`).
    pub const RED: Self = Self(1 << 3);
    /// Green bit (`G`).
    pub const GREEN: Self = Self(1 << 4);
    /// Five-color identity (`WUBRG`).
    pub const WUBRG: Self = Self(0b1_1111);

    /// Constructs a color mask from the lower 5 bits (`0..32`).
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits & 0b1_1111)
    }

    /// Returns the raw 5-bit mask (`0..32`).
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Parses an iterator of WUBRG color code strings into a unified [`ColorMask`].
    #[must_use]
    pub fn from_codes<'a>(codes: impl IntoIterator<Item = &'a str>) -> Self {
        let mut mask = 0_u8;
        for code in codes {
            match code.trim().to_ascii_uppercase().as_str() {
                "W" => mask |= Self::WHITE.0,
                "U" => mask |= Self::BLUE.0,
                "B" => mask |= Self::BLACK.0,
                "R" => mask |= Self::RED.0,
                "G" => mask |= Self::GREEN.0,
                _ => {}
            }
        }
        Self(mask)
    }

    /// Returns `true` iff every color pip in `self` is allowed by `commander`.
    #[must_use]
    pub const fn is_subset_of(self, commander: Self) -> bool {
        (self.0 & !commander.0) == 0
    }

    /// Returns the bitwise union of two color identities.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Formats the identity as canonical WUBRG order (`"C"` when colorless).
    #[must_use]
    pub fn as_wubrg_string(self) -> String {
        if self.0 == 0 {
            return "C".to_owned();
        }
        let mut out = String::with_capacity(5);
        for (bit, ch) in [
            (Self::WHITE.0, 'W'),
            (Self::BLUE.0, 'U'),
            (Self::BLACK.0, 'B'),
            (Self::RED.0, 'R'),
            (Self::GREEN.0, 'G'),
        ] {
            if (self.0 & bit) != 0 {
                out.push(ch);
            }
        }
        out
    }
}

impl fmt::Display for ColorMask {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.as_wubrg_string())
    }
}

/// The 12 canonical mechanic binding families mirrored from `ef-mtg-card-factory`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MechanicFamily {
    /// Triggered or delayed triggered ability (CR 603).
    Trigger,
    /// Mana-producing activated ability (CR 605).
    ManaAbility,
    /// Non-mana `{T}` activated ability (CR 602).
    TapAbility,
    /// Planeswalker loyalty ability and zero-loyalty SBA (CR 306.5 / CR 704.5i).
    PlaneswalkerLoyalty,
    /// Saga lore counter chapter advancement (CR 714 / CR 704.5s).
    SagaChapter,
    /// Battle defense counters and defeat SBA (CR 310 / CR 704.5v).
    BattleSiege,
    /// Modal or transforming double-faced card rules (CR 712).
    MdfcOrTdfc,
    /// Aura, Equipment, or Fortification attachment rules (CR 301.5 / CR 303.4).
    AuraOrEquipment,
    /// Alternative or additional casting cost (CR 118.9).
    AltCost,
    /// Replacement or prevention effect (CR 614 / CR 616).
    ReplacementEffect,
    /// Continuous effect classified into CR 613 layers.
    ContinuousLayer,
    /// Recursive Magic subgame orchestration (CR 727).
    Subgame,
}

/// Canonical ordered array of all 12 [`MechanicFamily`] variants.
pub const ALL_MECHANIC_FAMILIES: [MechanicFamily; 12] = [
    MechanicFamily::Trigger,
    MechanicFamily::ManaAbility,
    MechanicFamily::TapAbility,
    MechanicFamily::PlaneswalkerLoyalty,
    MechanicFamily::SagaChapter,
    MechanicFamily::BattleSiege,
    MechanicFamily::MdfcOrTdfc,
    MechanicFamily::AuraOrEquipment,
    MechanicFamily::AltCost,
    MechanicFamily::ReplacementEffect,
    MechanicFamily::ContinuousLayer,
    MechanicFamily::Subgame,
];

impl MechanicFamily {
    /// Canonical snake_case identifier matching `ef-mtg-card-factory`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trigger => "trigger",
            Self::ManaAbility => "mana_ability",
            Self::TapAbility => "tap_ability",
            Self::PlaneswalkerLoyalty => "planeswalker_loyalty",
            Self::SagaChapter => "saga_chapter",
            Self::BattleSiege => "battle_siege",
            Self::MdfcOrTdfc => "mdfc_or_tdfc",
            Self::AuraOrEquipment => "aura_or_equipment",
            Self::AltCost => "alt_cost",
            Self::ReplacementEffect => "replacement_effect",
            Self::ContinuousLayer => "continuous_layer",
            Self::Subgame => "subgame",
        }
    }

    /// Zero-based index inside [`ALL_MECHANIC_FAMILIES`].
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Trigger => 0,
            Self::ManaAbility => 1,
            Self::TapAbility => 2,
            Self::PlaneswalkerLoyalty => 3,
            Self::SagaChapter => 4,
            Self::BattleSiege => 5,
            Self::MdfcOrTdfc => 6,
            Self::AuraOrEquipment => 7,
            Self::AltCost => 8,
            Self::ReplacementEffect => 9,
            Self::ContinuousLayer => 10,
            Self::Subgame => 11,
        }
    }
}

/// Ten canonical Commander archetype matchups exercised across 4-player pods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderArchetypePair {
    /// Fast combo versus stack-interaction control.
    ComboVsControl,
    /// Low-curve aggression versus value midrange.
    AggroVsMidrange,
    /// Resource-denial stax versus deterministic combo.
    StaxVsCombo,
    /// Tall aura/equipment voltron versus wide token swarms.
    VoltronVsTokens,
    /// Sacrifice aristocrats versus land/mana ramp.
    AristocratsVsRamp,
    /// Symmetric group-hug draw versus permission control.
    GroupHugVsControl,
    /// Wide tokens versus low-curve aggro.
    TokensVsAggro,
    /// Big-mana ramp versus asymmetric stax.
    RampVsStax,
    /// Grinding midrange versus aristocrats attrition.
    MidrangeVsAristocrats,
    /// Group-hug politics versus commander-damage voltron.
    GroupHugVsVoltron,
}

impl CommanderArchetypePair {
    /// Canonical ordered list of all 10 archetype pairings.
    pub const ALL: [Self; 10] = [
        Self::ComboVsControl,
        Self::AggroVsMidrange,
        Self::StaxVsCombo,
        Self::VoltronVsTokens,
        Self::AristocratsVsRamp,
        Self::GroupHugVsControl,
        Self::TokensVsAggro,
        Self::RampVsStax,
        Self::MidrangeVsAristocrats,
        Self::GroupHugVsVoltron,
    ];

    /// Canonical snake_case identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ComboVsControl => "combo_vs_control",
            Self::AggroVsMidrange => "aggro_vs_midrange",
            Self::StaxVsCombo => "stax_vs_combo",
            Self::VoltronVsTokens => "voltron_vs_tokens",
            Self::AristocratsVsRamp => "aristocrats_vs_ramp",
            Self::GroupHugVsControl => "group_hug_vs_control",
            Self::TokensVsAggro => "tokens_vs_aggro",
            Self::RampVsStax => "ramp_vs_stax",
            Self::MidrangeVsAristocrats => "midrange_vs_aristocrats",
            Self::GroupHugVsVoltron => "group_hug_vs_voltron",
        }
    }

    /// Zero-based index inside [`Self::ALL`].
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::ComboVsControl => 0,
            Self::AggroVsMidrange => 1,
            Self::StaxVsCombo => 2,
            Self::VoltronVsTokens => 3,
            Self::AristocratsVsRamp => 4,
            Self::GroupHugVsControl => 5,
            Self::TokensVsAggro => 6,
            Self::RampVsStax => 7,
            Self::MidrangeVsAristocrats => 8,
            Self::GroupHugVsVoltron => 9,
        }
    }
}

/// Canonical 4-player turn-order seat rotations per APNAP priority ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatOrder {
    /// Turn order `[0, 1, 2, 3]`.
    Clockwise0123,
    /// Turn order `[1, 2, 3, 0]`.
    Rotated1230,
    /// Turn order `[2, 3, 0, 1]`.
    Rotated2301,
    /// Turn order `[3, 0, 1, 2]`.
    Rotated3012,
}

impl SeatOrder {
    /// Canonical ordered list of all 4 seat rotations.
    pub const ALL: [Self; 4] = [
        Self::Clockwise0123,
        Self::Rotated1230,
        Self::Rotated2301,
        Self::Rotated3012,
    ];

    /// Canonical snake_case identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clockwise0123 => "clockwise_0123",
            Self::Rotated1230 => "rotated_1230",
            Self::Rotated2301 => "rotated_2301",
            Self::Rotated3012 => "rotated_3012",
        }
    }

    /// Concrete 4-player seat index permutation.
    #[must_use]
    pub const fn permutation(self) -> [u8; COMMANDER_POD_SEATS] {
        match self {
            Self::Clockwise0123 => [0, 1, 2, 3],
            Self::Rotated1230 => [1, 2, 3, 0],
            Self::Rotated2301 => [2, 3, 0, 1],
            Self::Rotated3012 => [3, 0, 1, 2],
        }
    }

    /// Zero-based index inside [`Self::ALL`].
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Clockwise0123 => 0,
            Self::Rotated1230 => 1,
            Self::Rotated2301 => 2,
            Self::Rotated3012 => 3,
        }
    }
}

/// Six multiplayer political and threat-assessment interaction modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PoliticalMode {
    /// Uncoordinated free-for-all table play.
    FreeForAllNeutral,
    /// Temporary non-aggression pact between two seats.
    TemporaryTruce,
    /// Endgame kingmaker decision between two remaining contenders.
    KingmakerEndgame,
    /// Forced combat and goaded attack redirection across opponents.
    GoadAndForcedCombat,
    /// Council voting and multiplayer choice resolution (will of the council).
    VotingAndCouncil,
    /// Three-vs-one table pivot against a runaway threat leader.
    ThreatAssessmentArchenemy,
}

impl PoliticalMode {
    /// Canonical ordered list of all 6 political interaction modes.
    pub const ALL: [Self; 6] = [
        Self::FreeForAllNeutral,
        Self::TemporaryTruce,
        Self::KingmakerEndgame,
        Self::GoadAndForcedCombat,
        Self::VotingAndCouncil,
        Self::ThreatAssessmentArchenemy,
    ];

    /// Canonical snake_case identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FreeForAllNeutral => "free_for_all_neutral",
            Self::TemporaryTruce => "temporary_truce",
            Self::KingmakerEndgame => "kingmaker_endgame",
            Self::GoadAndForcedCombat => "goad_and_forced_combat",
            Self::VotingAndCouncil => "voting_and_council",
            Self::ThreatAssessmentArchenemy => "threat_assessment_archenemy",
        }
    }

    /// Zero-based index inside [`Self::ALL`].
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::FreeForAllNeutral => 0,
            Self::TemporaryTruce => 1,
            Self::KingmakerEndgame => 2,
            Self::GoadAndForcedCombat => 3,
            Self::VotingAndCouncil => 4,
            Self::ThreatAssessmentArchenemy => 5,
        }
    }
}

/// Compact normalized card entry extracted from `ef-mtg-catalog-scale` chunks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogCardEntry {
    /// Deterministic catalog ordinal (`0..total_cards`).
    pub ordinal: usize,
    /// Canonical card display name (singleton identity key within a deck).
    pub name: String,
    /// Canonical snake_case layout identifier (one of [`ALL_LAYOUT_KEYS`]).
    pub layout: String,
    /// WUBRG color identity bitmask.
    pub color_identity: ColorMask,
    /// Primary front-face type line.
    pub primary_type_line: String,
    /// `true` when the card qualifies as a legendary creature commander candidate.
    pub is_commander_candidate: bool,
    /// `true` for command-zone / planar / scheme / conspiracy / vanguard companion layouts.
    pub is_variant_companion: bool,
    /// Mechanic binding families detected on this card.
    pub mechanic_families: Vec<MechanicFamily>,
}

/// Configuration controlling greedy set-cover Commander pod generation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetCoverConfig {
    /// Total catalog cards to materialize from `ef-mtg-catalog-scale`.
    pub target_card_count: usize,
    /// Batch size used when streaming chunks from `ef-mtg-catalog-scale`.
    pub chunk_size: usize,
    /// Whether synthetic WUBRG anchor commanders are allowed when catalog lacks one.
    pub allow_anchor_commanders: bool,
}

impl Default for SetCoverConfig {
    fn default() -> Self {
        Self {
            target_card_count: CANONICAL_AUDIT_CARD_COUNT,
            chunk_size: CANONICAL_CHUNK_SIZE,
            allow_anchor_commanders: true,
        }
    }
}

/// One seat's singleton, color-identity-legal Commander deck inside a pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDeckSlot {
    /// Zero-based seat index inside the pod (`0..4`).
    pub seat: u8,
    /// Commander card name assigned to this seat.
    pub commander_name: String,
    /// Optional catalog ordinal of the commander card (`None` for synthetic anchor).
    pub commander_ordinal: Option<usize>,
    /// Allowed WUBRG color identity mask for all 100 cards in this deck.
    pub color_identity: ColorMask,
    /// Ordered catalog ordinals belonging to this deck (commander + library).
    pub card_ordinals: Vec<usize>,
    /// Count of cards in this deck that were newly covered for the first time.
    pub newly_covered_count: usize,
    /// Count of cards in this deck reused to satisfy the 100-card singleton deck size.
    pub overlap_count: usize,
}

/// Full legal 4-player Commander pod emitted by greedy set cover.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetCoverPod {
    /// Zero-based sequential pod index.
    pub pod_index: usize,
    /// Four singleton, color-identity-legal Commander decks seated at this pod.
    pub seats: Vec<CommanderDeckSlot>,
    /// Variant/companion-layout card ordinals (`emblem`, `scheme`, `plane`, `phenomenon`, `conspiracy`, `vanguard`) exercised alongside this pod.
    pub companion_ordinals: Vec<usize>,
    /// Archetype matchup label assigned deterministically to this pod.
    pub archetype_pair: CommanderArchetypePair,
    /// Turn-order seat rotation assigned deterministically to this pod.
    pub seat_order: SeatOrder,
    /// Political interaction mode assigned deterministically to this pod.
    pub political_mode: PoliticalMode,
    /// Distinct mechanic families observed across all cards in this pod.
    pub mechanic_families_hit: Vec<MechanicFamily>,
    /// Deterministic FNV-1a digest of this pod's cards and seating.
    pub pod_digest_hex: String,
}

/// Compact serializable summary of a generated pod suitable for showcase JSON reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodSummary {
    /// Zero-based sequential pod index.
    pub pod_index: usize,
    /// Commander display names across the four seats.
    pub commanders: [String; COMMANDER_POD_SEATS],
    /// Color identity strings across the four seats.
    pub color_identities: [String; COMMANDER_POD_SEATS],
    /// Deck sizes across the four seats.
    pub deck_sizes: [usize; COMMANDER_POD_SEATS],
    /// Total newly covered maindeck cards across the four seats.
    pub new_maindeck_cards: usize,
    /// Total overlapped filler cards across the four seats.
    pub overlap_maindeck_cards: usize,
    /// Variant companion cards exercised in this pod.
    pub companion_cards: usize,
    /// Assigned archetype pair.
    pub archetype_pair: CommanderArchetypePair,
    /// Assigned seat rotation.
    pub seat_order: SeatOrder,
    /// Assigned political interaction mode.
    pub political_mode: PoliticalMode,
    /// Deterministic FNV-1a digest hex string.
    pub pod_digest_hex: String,
}

/// Diagnostic describing a card that could not be placed in any legal Commander pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UncoveredCardDiagnostic {
    /// Catalog ordinal of the uncovered card.
    pub ordinal: usize,
    /// Card display name.
    pub name: String,
    /// Card layout identifier.
    pub layout: String,
    /// WUBRG color identity string.
    pub color_identity: String,
    /// Root cause explaining why no legal pod slot accepted this card.
    pub reason: String,
}

/// Output of independent post-generation legality verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetCoverLegalityAudit {
    /// Count of duplicate card-name violations inside any single deck.
    pub singleton_violations: usize,
    /// Count of cards whose color identity fell outside their seat commander's mask.
    pub color_identity_violations: usize,
    /// Count of decks that did not hit exactly 100 cards.
    pub deck_size_violations: usize,
    /// Count of pods that did not contain exactly 4 seats.
    pub pod_seat_violations: usize,
    /// Verified unique catalog ordinals covered across all decks and companion slots.
    pub verified_unique_cards: usize,
}

/// Complete output of the greedy set-cover Commander pod generator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetCoverReport {
    /// Total catalog cards ingested.
    pub total_catalog_cards: usize,
    /// Unique catalog cards covered inside generated pods.
    pub total_unique_cards_covered: usize,
    /// Unique coverage ratio in basis points (`10_000` = `100.00%`).
    pub unique_coverage_bps: u32,
    /// Total legal 4-player Commander pods generated.
    pub pods_generated: usize,
    /// Total maindeck card slots assigned across all pods (`pods * 400` in full runs).
    pub total_deck_slots_assigned: usize,
    /// Total maindeck overlap slots reused to maintain full 100-card singleton decks.
    pub overlap_deck_slots: usize,
    /// Total variant/companion slots assigned across all pods.
    pub total_companion_slots_assigned: usize,
    /// Maindeck overlap ratio in basis points (`overlap_deck_slots / total_deck_slots_assigned`).
    pub overlap_ratio_bps: u32,
    /// Distinct official layouts represented across covered cards.
    pub layouts_covered: usize,
    /// Per-layout covered card counts keyed by canonical layout slug.
    pub layout_coverage: BTreeMap<String, usize>,
    /// Distinct mechanic families represented across covered cards.
    pub families_covered: usize,
    /// Per-family covered card counts keyed by canonical family slug.
    pub family_coverage: BTreeMap<String, usize>,
    /// Independent legality audit counters.
    pub legality: SetCoverLegalityAudit,
    /// Bounded uncovered outlier diagnostics (empty when coverage is 100%).
    pub uncovered_outliers: Vec<UncoveredCardDiagnostic>,
    /// Compact summaries for the generated pods.
    pub pod_summaries: Vec<PodSummary>,
    /// Full pod payloads for deterministic downstream execution and auditing.
    pub pods: Vec<SetCoverPod>,
    /// Deterministic FNV-1a 64-bit digest of the entire set-cover assignment.
    pub set_cover_digest_hex: String,
}

/// Classifies a normalized card's mechanic binding families without requiring direct
/// dependency on `ef-mtg-card-factory` internals.
#[must_use]
pub fn classify_mechanic_families(
    layout: &str,
    type_line: &str,
    oracle_text: &str,
    keywords: &[String],
    has_loyalty: bool,
    has_defense: bool,
) -> Vec<MechanicFamily> {
    let type_lc = type_line.to_ascii_lowercase();
    let text_lc = oracle_text.to_ascii_lowercase();
    let kw_joined = keywords.join(" ").to_ascii_lowercase();
    let mut families = BTreeSet::new();

    if has_loyalty || layout == "planeswalker" || type_lc.contains("planeswalker") {
        let _ = families.insert(MechanicFamily::PlaneswalkerLoyalty);
    }
    if layout == "saga" || type_lc.contains("saga") {
        let _ = families.insert(MechanicFamily::SagaChapter);
    }
    if has_defense || layout == "battle" || type_lc.contains("battle") {
        let _ = families.insert(MechanicFamily::BattleSiege);
    }
    if matches!(layout, "transform_dfc" | "modal_dfc" | "meld") || text_lc.contains("transform") {
        let _ = families.insert(MechanicFamily::MdfcOrTdfc);
    }
    if type_lc.contains("aura")
        || type_lc.contains("equipment")
        || type_lc.contains("fortification")
        || kw_joined.contains("equip")
        || kw_joined.contains("enchant")
    {
        let _ = families.insert(MechanicFamily::AuraOrEquipment);
    }
    if kw_joined.contains("flashback")
        || kw_joined.contains("foretell")
        || kw_joined.contains("escape")
        || kw_joined.contains("kicker")
        || kw_joined.contains("prototype")
        || kw_joined.contains("mutate")
        || kw_joined.contains("fuse")
        || layout == "adventure"
        || text_lc.contains("flashback")
        || text_lc.contains("prototype")
        || text_lc.contains("mutate")
    {
        let _ = families.insert(MechanicFamily::AltCost);
    }
    if text_lc.contains("subgame") {
        let _ = families.insert(MechanicFamily::Subgame);
    }
    if text_lc.contains("instead") || text_lc.contains("prevent that damage") {
        let _ = families.insert(MechanicFamily::ReplacementEffect);
    }
    if text_lc.contains("gets +")
        || text_lc.contains("get +")
        || text_lc.contains("get -")
        || text_lc.contains("has haste")
        || text_lc.contains("have haste")
    {
        let _ = families.insert(MechanicFamily::ContinuousLayer);
    }
    if text_lc.contains("{t}: add") || text_lc.contains("add {") {
        let _ = families.insert(MechanicFamily::ManaAbility);
    }
    if text_lc.contains("{t}:") && !text_lc.contains("{t}: add") {
        let _ = families.insert(MechanicFamily::TapAbility);
    }
    if text_lc.contains("when ")
        || text_lc.contains("whenever ")
        || text_lc.contains("at the beginning of")
    {
        let _ = families.insert(MechanicFamily::Trigger);
    }

    if families.is_empty() {
        let _ = families.insert(MechanicFamily::Trigger);
    }
    families.into_iter().collect()
}

/// Returns `true` for non-maindeck Commander/variant companion layouts.
#[must_use]
pub fn is_variant_companion_layout(layout: &str) -> bool {
    matches!(
        layout,
        "emblem" | "scheme" | "plane" | "phenomenon" | "conspiracy" | "vanguard"
    )
}

/// Streams `target_card_count` deterministic cards from `ef-mtg-catalog-scale` in
/// bounded chunks and converts them into compact [`CatalogCardEntry`] records.
#[must_use]
pub fn build_catalog_entries_from_scale(
    target_card_count: usize,
    chunk_size: usize,
) -> Vec<CatalogCardEntry> {
    let seed = seed_archetype_cards();
    let target = target_card_count.min(MAX_SET_COVER_CARD_COUNT);
    let effective_chunk = chunk_size.clamp(1, MAX_SET_COVER_CARD_COUNT);
    let mut entries = Vec::with_capacity(target);
    let mut processed = 0_usize;

    while processed < target {
        let batch_len = effective_chunk.min(target - processed);
        let chunk = generate_catalog_chunk(&seed, processed, batch_len);
        for (offset, card) in chunk.cards.iter().enumerate() {
            let ordinal = processed + offset;
            let layout = card.layout.as_str().to_owned();
            let front_type = card
                .faces
                .first()
                .map(|face| face.type_line.clone())
                .unwrap_or_default();
            let type_lc = front_type.to_ascii_lowercase();
            let oracle_text = card.combined_oracle_text();
            let has_loyalty = card.faces.iter().any(|face| face.loyalty.is_some());
            let has_defense = card.faces.iter().any(|face| face.defense.is_some());
            let mut color_codes: Vec<&str> =
                card.color_identity.iter().map(String::as_str).collect();
            for face in &card.faces {
                for code in &face.color_identity {
                    color_codes.push(code.as_str());
                }
            }
            let color_identity = ColorMask::from_codes(color_codes);
            let is_variant_companion = is_variant_companion_layout(&layout);
            let is_commander_candidate = !is_variant_companion
                && type_lc.contains("legendary")
                && type_lc.contains("creature");
            let mechanic_families = classify_mechanic_families(
                &layout,
                &front_type,
                &oracle_text,
                &card.keywords,
                has_loyalty,
                has_defense,
            );

            entries.push(CatalogCardEntry {
                ordinal,
                name: card.name.clone(),
                layout,
                color_identity,
                primary_type_line: front_type,
                is_commander_candidate,
                is_variant_companion,
                mechanic_families,
            });
        }
        processed += batch_len;
    }

    entries
}

/// Packs every card in `entries` into legal 4-player singleton, color-identity-aware
/// Commander pods using a deterministic greedy set-cover algorithm.
pub fn build_commander_set_cover(
    entries: &[CatalogCardEntry],
    config: &SetCoverConfig,
) -> Result<SetCoverReport, FullCorpusError> {
    if entries.is_empty() {
        return Err(FullCorpusError::EmptyCatalog);
    }
    if entries.len() > MAX_SET_COVER_CARD_COUNT {
        return Err(FullCorpusError::InvalidPodConfig {
            reason: format!(
                "catalog entry count {} exceeds cap {MAX_SET_COVER_CARD_COUNT}",
                entries.len()
            ),
        });
    }
    if config.chunk_size == 0 {
        return Err(FullCorpusError::InvalidPodConfig {
            reason: "chunk_size must be >= 1".to_owned(),
        });
    }

    let total_cards = entries.len();
    let mut covered = vec![false; total_cards];

    // Partition cards into maindeck color-identity buckets (0..32) and variant companion cards.
    let mut maindeck_by_mask: Vec<Vec<usize>> = (0..32).map(|_| Vec::new()).collect();
    let mut commanders_by_mask: Vec<Vec<usize>> = (0..32).map(|_| Vec::new()).collect();
    let mut variant_indices: Vec<usize> = Vec::new();
    let mut remaining_maindeck = 0_usize;

    for (idx, entry) in entries.iter().enumerate() {
        if entry.is_variant_companion {
            variant_indices.push(idx);
        } else {
            let mask_idx = usize::from(entry.color_identity.bits());
            maindeck_by_mask[mask_idx].push(idx);
            if entry.is_commander_candidate {
                commanders_by_mask[mask_idx].push(idx);
            }
            remaining_maindeck += 1;
        }
    }

    let available_commander_masks: Vec<ColorMask> = (0..32_u8)
        .filter(|&m| !commanders_by_mask[usize::from(m)].is_empty())
        .map(ColorMask::from_bits)
        .collect();

    // Per-mask scan cursors keep uncovered sweeps near O(N) total across 28,000+ cards.
    let mut mask_cursors = [0_usize; 32];
    let mut cmd_cursors = [0_usize; 32];
    let mut deferred_by_mask: Vec<Vec<usize>> = (0..32).map(|_| Vec::new()).collect();

    let mut pods: Vec<SetCoverPod> = Vec::new();
    let mut pod_index = 0_usize;
    let mut total_deck_slots_assigned = 0_usize;
    let mut overlap_deck_slots = 0_usize;

    // Track whether any legal commander can actually cover each remaining card.
    let can_cover_any_remaining = |covered_flags: &[bool]| -> bool {
        if config.allow_anchor_commanders {
            return true;
        }
        entries.iter().enumerate().any(|(idx, entry)| {
            !entry.is_variant_companion
                && !covered_flags[idx]
                && available_commander_masks
                    .iter()
                    .any(|&cmd_ci| entry.color_identity.is_subset_of(cmd_ci))
        })
    };

    // Guard against infinite loops on degenerate tiny or commander-less catalogs.
    let max_pods = total_cards.div_ceil(LIBRARY_SIZE).saturating_add(8);

    while remaining_maindeck > 0 && pod_index < max_pods && can_cover_any_remaining(&covered) {
        let mut made_progress = false;
        let mut seats = Vec::with_capacity(COMMANDER_POD_SEATS);
        let mut pod_families = BTreeSet::new();

        for seat_idx in 0..COMMANDER_POD_SEATS {
            let preferred_ci = choose_seat_color_identity(
                seat_idx,
                pod_index,
                &covered,
                &maindeck_by_mask,
                &mask_cursors,
                &deferred_by_mask,
                &available_commander_masks,
                config.allow_anchor_commanders,
            );

            let (commander_name, commander_ordinal, commander_ci) = select_commander_for_seat(
                seat_idx,
                preferred_ci,
                entries,
                &mut covered,
                &commanders_by_mask,
                &mut cmd_cursors,
                config.allow_anchor_commanders,
                &mut remaining_maindeck,
            );

            let mut deck_ordinals = Vec::with_capacity(DECK_SIZE);
            let mut seen_names = BTreeSet::new();
            let mut newly_covered_count = 0_usize;
            let mut overlap_count = 0_usize;

            if let Some(cmd_ord) = commander_ordinal {
                let cmd_entry = &entries[cmd_ord];
                deck_ordinals.push(cmd_ord);
                let _ = seen_names.insert(cmd_entry.name.as_str());
                for &fam in &cmd_entry.mechanic_families {
                    let _ = pod_families.insert(fam);
                }
                newly_covered_count += 1;
                made_progress = true;
            } else {
                // Synthetic anchor commander occupies the commander slot without counting as a new catalog card.
                let _ = seen_names.insert(commander_name.as_str());
                overlap_count += 1;
            }

            // Pass 1: pull newly uncovered legal cards (singleton, color-identity subset).
            let legal_masks: Vec<usize> = ordered_legal_masks(commander_ci, seat_idx + pod_index);

            for &mask_idx in &legal_masks {
                if deck_ordinals.len() >= DECK_SIZE {
                    break;
                }
                // Check deferred duplicate-name queue for this mask first.
                let mut still_deferred = Vec::new();
                let deferred_batch = std::mem::take(&mut deferred_by_mask[mask_idx]);
                for card_idx in deferred_batch {
                    if deck_ordinals.len() >= DECK_SIZE || covered[card_idx] {
                        if !covered[card_idx] {
                            still_deferred.push(card_idx);
                        }
                        continue;
                    }
                    let entry = &entries[card_idx];
                    if seen_names.insert(entry.name.as_str()) {
                        covered[card_idx] = true;
                        remaining_maindeck = remaining_maindeck.saturating_sub(1);
                        deck_ordinals.push(card_idx);
                        newly_covered_count += 1;
                        made_progress = true;
                        for &fam in &entry.mechanic_families {
                            let _ = pod_families.insert(fam);
                        }
                    } else {
                        still_deferred.push(card_idx);
                    }
                }
                deferred_by_mask[mask_idx] = still_deferred;

                // Sweep the sorted bucket from its cursor.
                let bucket = &maindeck_by_mask[mask_idx];
                while deck_ordinals.len() < DECK_SIZE && mask_cursors[mask_idx] < bucket.len() {
                    let card_idx = bucket[mask_cursors[mask_idx]];
                    mask_cursors[mask_idx] += 1;
                    if covered[card_idx] {
                        continue;
                    }
                    let entry = &entries[card_idx];
                    if seen_names.insert(entry.name.as_str()) {
                        covered[card_idx] = true;
                        remaining_maindeck = remaining_maindeck.saturating_sub(1);
                        deck_ordinals.push(card_idx);
                        newly_covered_count += 1;
                        made_progress = true;
                        for &fam in &entry.mechanic_families {
                            let _ = pod_families.insert(fam);
                        }
                    } else {
                        deferred_by_mask[mask_idx].push(card_idx);
                    }
                }
            }

            // Pass 2: if fewer than 100 uncovered legal cards remained, pad with distinct-name
            // already-covered legal staples so every Commander deck hits exactly 100 cards.
            if deck_ordinals.len() < DECK_SIZE {
                for &mask_idx in &legal_masks {
                    if deck_ordinals.len() >= DECK_SIZE {
                        break;
                    }
                    for &card_idx in &maindeck_by_mask[mask_idx] {
                        if deck_ordinals.len() >= DECK_SIZE {
                            break;
                        }
                        let entry = &entries[card_idx];
                        if seen_names.insert(entry.name.as_str()) {
                            deck_ordinals.push(card_idx);
                            overlap_count += 1;
                            for &fam in &entry.mechanic_families {
                                let _ = pod_families.insert(fam);
                            }
                        }
                    }
                }
            }

            total_deck_slots_assigned =
                total_deck_slots_assigned.saturating_add(deck_ordinals.len());
            overlap_deck_slots = overlap_deck_slots.saturating_add(overlap_count);

            seats.push(CommanderDeckSlot {
                seat: seat_idx as u8,
                commander_name,
                commander_ordinal,
                color_identity: commander_ci,
                card_ordinals: deck_ordinals,
                newly_covered_count,
                overlap_count,
            });
        }

        if !made_progress {
            break;
        }

        let archetype_pair =
            CommanderArchetypePair::ALL[pod_index % CommanderArchetypePair::ALL.len()];
        let seat_order = SeatOrder::ALL[pod_index % SeatOrder::ALL.len()];
        let political_mode = PoliticalMode::ALL[pod_index % PoliticalMode::ALL.len()];
        let families_vec: Vec<MechanicFamily> = pod_families.into_iter().collect();
        let pod_digest_hex = compute_pod_digest(
            pod_index,
            &seats,
            &[],
            archetype_pair,
            seat_order,
            political_mode,
        );

        pods.push(SetCoverPod {
            pod_index,
            seats,
            companion_ordinals: Vec::new(),
            archetype_pair,
            seat_order,
            political_mode,
            mechanic_families_hit: families_vec,
            pod_digest_hex,
        });
        pod_index += 1;
    }

    // Distribute all variant/companion cards evenly across generated pods so every single
    // non-maindeck layout (`emblem`, `scheme`, `plane`, `phenomenon`, `conspiracy`, `vanguard`)
    // is covered deterministically.
    let mut total_companion_slots_assigned = 0_usize;
    if !variant_indices.is_empty() && !pods.is_empty() {
        let pod_count = pods.len();
        for (idx, &card_idx) in variant_indices.iter().enumerate() {
            let target_pod = &mut pods[idx % pod_count];
            target_pod.companion_ordinals.push(card_idx);
            covered[card_idx] = true;
            total_companion_slots_assigned += 1;
        }
        for pod in &mut pods {
            let mut fam_set: BTreeSet<MechanicFamily> =
                pod.mechanic_families_hit.iter().copied().collect();
            for &card_idx in &pod.companion_ordinals {
                for &fam in &entries[card_idx].mechanic_families {
                    let _ = fam_set.insert(fam);
                }
            }
            pod.mechanic_families_hit = fam_set.into_iter().collect();
            pod.pod_digest_hex = compute_pod_digest(
                pod.pod_index,
                &pod.seats,
                &pod.companion_ordinals,
                pod.archetype_pair,
                pod.seat_order,
                pod.political_mode,
            );
        }
    }

    // Collect uncovered outlier diagnostics.
    let mut uncovered_outliers = Vec::new();
    for (idx, &is_cov) in covered.iter().enumerate() {
        if !is_cov && uncovered_outliers.len() < MAX_UNCOVERED_DIAGNOSTICS {
            let entry = &entries[idx];
            let reason = if entry.is_variant_companion && pods.is_empty() {
                "variant_companion_with_zero_maindeck_pods".to_owned()
            } else if !config.allow_anchor_commanders
                && !available_commander_masks
                    .iter()
                    .any(|&cmd_ci| entry.color_identity.is_subset_of(cmd_ci))
            {
                format!(
                    "no_catalog_commander_covers_color_identity_{}",
                    entry.color_identity
                )
            } else {
                "unplaced_after_greedy_pass".to_owned()
            };
            uncovered_outliers.push(UncoveredCardDiagnostic {
                ordinal: entry.ordinal,
                name: entry.name.clone(),
                layout: entry.layout.clone(),
                color_identity: entry.color_identity.as_wubrg_string(),
                reason,
            });
        }
    }

    // Build layout and mechanic-family coverage tables over covered cards.
    let mut layout_coverage: BTreeMap<String, usize> = BTreeMap::new();
    let mut family_coverage: BTreeMap<String, usize> = BTreeMap::new();
    let mut total_unique_cards_covered = 0_usize;

    for (idx, &is_cov) in covered.iter().enumerate() {
        if !is_cov {
            continue;
        }
        total_unique_cards_covered += 1;
        let entry = &entries[idx];
        *layout_coverage.entry(entry.layout.clone()).or_insert(0) += 1;
        for &fam in &entry.mechanic_families {
            *family_coverage.entry(fam.as_str().to_owned()).or_insert(0) += 1;
        }
    }

    let legality = verify_set_cover_legality(entries, &pods);
    let pod_summaries: Vec<PodSummary> = pods
        .iter()
        .map(|pod| {
            let commanders = [
                pod.seats[0].commander_name.clone(),
                pod.seats[1].commander_name.clone(),
                pod.seats[2].commander_name.clone(),
                pod.seats[3].commander_name.clone(),
            ];
            let color_identities = [
                pod.seats[0].color_identity.as_wubrg_string(),
                pod.seats[1].color_identity.as_wubrg_string(),
                pod.seats[2].color_identity.as_wubrg_string(),
                pod.seats[3].color_identity.as_wubrg_string(),
            ];
            let deck_sizes = [
                pod.seats[0].card_ordinals.len(),
                pod.seats[1].card_ordinals.len(),
                pod.seats[2].card_ordinals.len(),
                pod.seats[3].card_ordinals.len(),
            ];
            let new_maindeck_cards = pod
                .seats
                .iter()
                .map(|s| s.newly_covered_count)
                .fold(0_usize, usize::saturating_add);
            let overlap_maindeck_cards = pod
                .seats
                .iter()
                .map(|s| s.overlap_count)
                .fold(0_usize, usize::saturating_add);
            PodSummary {
                pod_index: pod.pod_index,
                commanders,
                color_identities,
                deck_sizes,
                new_maindeck_cards,
                overlap_maindeck_cards,
                companion_cards: pod.companion_ordinals.len(),
                archetype_pair: pod.archetype_pair,
                seat_order: pod.seat_order,
                political_mode: pod.political_mode,
                pod_digest_hex: pod.pod_digest_hex.clone(),
            }
        })
        .collect();

    let mut digest_buf = String::with_capacity(pods.len().saturating_mul(20).saturating_add(64));
    digest_buf.push_str(&format!(
        "T:{total_cards}|U:{total_unique_cards_covered}|P:{}|O:{overlap_deck_slots}|C:{total_companion_slots_assigned}|",
        pods.len()
    ));
    for pod in &pods {
        digest_buf.push_str(&pod.pod_digest_hex);
        digest_buf.push('|');
    }
    let set_cover_digest_hex = format!("{:016x}", fnv1a_64(digest_buf.as_bytes()));

    let unique_coverage_bps = ratio_bps(total_unique_cards_covered, total_cards);
    let overlap_ratio_bps = ratio_bps(overlap_deck_slots, total_deck_slots_assigned);
    let layouts_covered = layout_coverage.len();
    let families_covered = family_coverage.len();

    Ok(SetCoverReport {
        total_catalog_cards: total_cards,
        total_unique_cards_covered,
        unique_coverage_bps,
        pods_generated: pods.len(),
        total_deck_slots_assigned,
        overlap_deck_slots,
        total_companion_slots_assigned,
        overlap_ratio_bps,
        layouts_covered,
        layout_coverage,
        families_covered,
        family_coverage,
        legality,
        uncovered_outliers,
        pod_summaries,
        pods,
        set_cover_digest_hex,
    })
}

/// Independently audits every generated pod for seat count, deck size, singleton
/// uniqueness, color-identity legality, and unique card coverage.
#[must_use]
pub fn verify_set_cover_legality(
    entries: &[CatalogCardEntry],
    pods: &[SetCoverPod],
) -> SetCoverLegalityAudit {
    let mut singleton_violations = 0_usize;
    let mut color_identity_violations = 0_usize;
    let mut deck_size_violations = 0_usize;
    let mut pod_seat_violations = 0_usize;
    let mut unique_covered = vec![false; entries.len()];

    for pod in pods {
        if pod.seats.len() != COMMANDER_POD_SEATS {
            pod_seat_violations += 1;
        }
        for seat in &pod.seats {
            if seat.card_ordinals.len() != DECK_SIZE {
                deck_size_violations += 1;
            }
            let mut seen_names = BTreeSet::new();
            for &ord in &seat.card_ordinals {
                if let Some(entry) = entries.get(ord) {
                    if !seen_names.insert(entry.name.as_str()) {
                        singleton_violations += 1;
                    }
                    if !entry.color_identity.is_subset_of(seat.color_identity) {
                        color_identity_violations += 1;
                    }
                    unique_covered[ord] = true;
                }
            }
        }
        for &ord in &pod.companion_ordinals {
            if ord < unique_covered.len() {
                unique_covered[ord] = true;
            }
        }
    }

    let verified_unique_cards = unique_covered.into_iter().filter(|&v| v).count();
    SetCoverLegalityAudit {
        singleton_violations,
        color_identity_violations,
        deck_size_violations,
        pod_seat_violations,
        verified_unique_cards,
    }
}

#[allow(clippy::too_many_arguments)]
fn choose_seat_color_identity(
    seat_idx: usize,
    pod_index: usize,
    covered: &[bool],
    maindeck_by_mask: &[Vec<usize>],
    mask_cursors: &[usize; 32],
    deferred_by_mask: &[Vec<usize>],
    available_commander_masks: &[ColorMask],
    allow_anchor_commanders: bool,
) -> ColorMask {
    // Rotate over the five mono colors first to minimize overlap; pick WUBRG whenever
    // any remaining uncovered card is multi-color (popcount > 1).
    let has_uncovered_multicolor = (0..32_usize).any(|m| {
        m.count_ones() > 1
            && (!deferred_by_mask[m].is_empty()
                || maindeck_by_mask[m][mask_cursors[m]..]
                    .iter()
                    .any(|&idx| !covered[idx]))
    });

    if !allow_anchor_commanders {
        return available_commander_masks
            .get(
                (pod_index * COMMANDER_POD_SEATS + seat_idx)
                    % available_commander_masks.len().max(1),
            )
            .copied()
            .unwrap_or(ColorMask::COLORLESS);
    }

    let mono_cycle = [
        ColorMask::WHITE,
        ColorMask::BLUE,
        ColorMask::BLACK,
        ColorMask::RED,
        ColorMask::GREEN,
    ];
    let preferred_mono =
        mono_cycle[(pod_index * COMMANDER_POD_SEATS + seat_idx) % mono_cycle.len()];

    // Check if the preferred mono-color bucket still has enough uncovered cards to fill a seat.
    let mono_idx = usize::from(preferred_mono.bits());
    let mono_has_work = !deferred_by_mask[mono_idx].is_empty()
        || maindeck_by_mask[mono_idx][mask_cursors[mono_idx]..]
            .iter()
            .any(|&idx| !covered[idx]);

    if mono_has_work && !(seat_idx == 3 && has_uncovered_multicolor) {
        preferred_mono
    } else if has_uncovered_multicolor {
        ColorMask::WUBRG
    } else {
        // Fallback to any mono color with remaining uncovered cards, or WUBRG for final sweep.
        for &mono in &mono_cycle {
            let idx = usize::from(mono.bits());
            if !deferred_by_mask[idx].is_empty()
                || maindeck_by_mask[idx][mask_cursors[idx]..]
                    .iter()
                    .any(|&c| !covered[c])
            {
                return ColorMask::WUBRG;
            }
        }
        ColorMask::WUBRG
    }
}

#[allow(clippy::too_many_arguments)]
fn select_commander_for_seat(
    seat_idx: usize,
    preferred_ci: ColorMask,
    entries: &[CatalogCardEntry],
    covered: &mut [bool],
    commanders_by_mask: &[Vec<usize>],
    cmd_cursors: &mut [usize; 32],
    allow_anchor_commanders: bool,
    remaining_maindeck: &mut usize,
) -> (String, Option<usize>, ColorMask) {
    let target_idx = usize::from(preferred_ci.bits());
    while cmd_cursors[target_idx] < commanders_by_mask[target_idx].len() {
        let ord = commanders_by_mask[target_idx][cmd_cursors[target_idx]];
        cmd_cursors[target_idx] += 1;
        if !covered[ord] {
            covered[ord] = true;
            *remaining_maindeck = remaining_maindeck.saturating_sub(1);
            return (entries[ord].name.clone(), Some(ord), preferred_ci);
        }
    }

    if !allow_anchor_commanders && let Some(&ord) = commanders_by_mask[target_idx].first() {
        return (entries[ord].name.clone(), None, preferred_ci);
    }

    let anchor_name = format!(
        "Astral Anchor Commander ({} Seat {})",
        preferred_ci.as_wubrg_string(),
        seat_idx + 1
    );
    (anchor_name, None, preferred_ci)
}

fn ordered_legal_masks(commander_ci: ColorMask, rotation: usize) -> Vec<usize> {
    let mut masks = Vec::with_capacity(32);
    // Start with the commander's exact color identity, then single-color/colorless subsets.
    for offset in 0..32_usize {
        let m = (offset + rotation) & 0b1_1111;
        if ColorMask::from_bits(m as u8).is_subset_of(commander_ci) {
            masks.push(m);
        }
    }
    // Prefer exact-match and mono-color buckets before colorless so colorless cards spread evenly.
    masks.sort_by_key(|&m| {
        let pop = m.count_ones();
        if m == usize::from(commander_ci.bits()) {
            (0_u32, m)
        } else if pop > 0 {
            (1_u32, m)
        } else {
            (2_u32, m)
        }
    });
    masks
}

fn compute_pod_digest(
    pod_index: usize,
    seats: &[CommanderDeckSlot],
    companion_ordinals: &[usize],
    archetype_pair: CommanderArchetypePair,
    seat_order: SeatOrder,
    political_mode: PoliticalMode,
) -> String {
    let mut payload = format!(
        "POD:{pod_index}|A:{}|S:{}|P:{}|C:{}|",
        archetype_pair.as_str(),
        seat_order.as_str(),
        political_mode.as_str(),
        companion_ordinals.len()
    );
    for seat in seats {
        payload.push_str(&format!(
            "SEAT:{}:{}:{}:{}:",
            seat.seat,
            seat.color_identity.as_wubrg_string(),
            seat.card_ordinals.len(),
            seat.newly_covered_count
        ));
        for &ord in &seat.card_ordinals {
            payload.push_str(&ord.to_string());
            payload.push(',');
        }
        payload.push(';');
    }
    for &ord in companion_ordinals {
        payload.push_str(&ord.to_string());
        payload.push('.');
    }
    format!("{:016x}", fnv1a_64(payload.as_bytes()))
}
