//! Commander deckbuilder search facets for strict 5-bit WUBRG color-identity subsets (`id<=...`),
//! gem-socket/cut-tier/intaglio/reverse-intaglio predicates, custom Rule-0 banlist legality and
//! starter-deck protection filters, mechanic explainer tag chips, deterministic relevance sorting,
//! and FNV-1a result digests.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, and strictly ASCII.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::digest::fnv1a_64;
use crate::types::ColorSet;

/// Returns `true` iff every color bit in `card_ci` is permitted by `commander_ci` (`id<=...`).
#[must_use]
pub const fn color_identity_is_subset(card_ci: ColorSet, commander_ci: ColorSet) -> bool {
    (card_ci.bits() & !commander_ci.bits()) == 0
}

/// Optical cut tier filter facet for gem-slotted cards.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum FacetGemCutTier {
    /// No gemstone slotted.
    #[default]
    Unslotted,
    /// Uncut rough specimen.
    Raw,
    /// Baseline faceted cut.
    Standard,
    /// Balanced fine cut.
    Fine,
    /// High-brilliance radiant cut.
    Radiant,
    /// Prismatic cut eligible for Front Signet intaglio.
    Prismatic,
    /// Flawless peak cut eligible for Reverse Pavilion or Essex Crystal.
    Flawless,
}

/// Intaglio gemstone carving tier facet.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum FacetIntaglioTier {
    /// Uncarved or unslotted card badge.
    #[default]
    None,
    /// Front-table intaglio signet carving.
    FrontSignet,
    /// Reverse-pavilion character intaglio.
    ReversePavilion,
    /// Convex dome Essex Crystal masterwork carving.
    EssexCrystalMasterwork,
}

impl FacetIntaglioTier {
    /// Stable lowercase tag used for histogram keys.
    #[must_use]
    pub const fn as_tag(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::FrontSignet => "front_signet",
            Self::ReversePavilion => "reverse_pavilion",
            Self::EssexCrystalMasterwork => "essex_crystal_masterwork",
        }
    }

    /// Returns `true` for reverse-face carving tiers (`ReversePavilion` or `EssexCrystalMasterwork`).
    #[must_use]
    pub const fn is_reverse_intaglio(self) -> bool {
        matches!(self, Self::ReversePavilion | Self::EssexCrystalMasterwork)
    }

    /// Ordering rank used by relevance tie-breaking.
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::None => 0,
            Self::FrontSignet => 1,
            Self::ReversePavilion => 2,
            Self::EssexCrystalMasterwork => 3,
        }
    }
}

/// Gemstone socket, cut-tier, and intaglio search predicates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GemFacetFilter {
    /// Require a slotted gemstone (`has_gem_socket == true`).
    pub require_gem_socket: bool,
    /// Require at least this optical cut tier.
    pub min_cut_tier: Option<FacetGemCutTier>,
    /// Require an exact intaglio carving tier.
    pub required_intaglio: Option<FacetIntaglioTier>,
    /// Require any reverse-intaglio tier (`ReversePavilion` or `EssexCrystalMasterwork`).
    pub reverse_intaglio_only: bool,
}

/// Card legality classification under baseline format + custom Rule-0 overrides.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum FacetLegalityStatus {
    /// Legal under baseline format rules.
    #[default]
    Legal,
    /// Officially banned in this format.
    Banned,
    /// Explicitly house-banned by the Lobby Admin.
    HouseBanned,
    /// Normally banned but allowed via Lobby Admin Rule-0 override.
    Rule0Unbanned,
    /// Restricted to 1 copy under format or house rules.
    Restricted,
}

impl FacetLegalityStatus {
    /// Total mapping from `u8` (used in tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(value: u8) -> Self {
        match value % 5 {
            0 => Self::Legal,
            1 => Self::Banned,
            2 => Self::HouseBanned,
            3 => Self::Rule0Unbanned,
            _ => Self::Restricted,
        }
    }

    /// Stable lowercase histogram key.
    #[must_use]
    pub const fn as_tag(self) -> &'static str {
        match self {
            Self::Legal => "legal",
            Self::Banned => "banned",
            Self::HouseBanned => "house_banned",
            Self::Rule0Unbanned => "rule0_unbanned",
            Self::Restricted => "restricted",
        }
    }
}

/// Legality filter mode across official banlists and Rule-0 overrides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule0LegalityFilter {
    /// Include cards regardless of legality status.
    #[default]
    Any,
    /// Include legal, restricted, and Rule-0 unbanned cards (never banned/house-banned).
    LegalOrRule0,
    /// Include only baseline-legal or restricted cards.
    BaselineLegalOnly,
    /// Include only officially banned or house-banned cards.
    BannedOrHouseBanned,
    /// Include only cards explicitly unbanned via Rule-0.
    Rule0UnbannedOnly,
}

impl Rule0LegalityFilter {
    /// Total mapping from `u8` (used in tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(value: u8) -> Self {
        match value % 5 {
            0 => Self::Any,
            1 => Self::LegalOrRule0,
            2 => Self::BaselineLegalOnly,
            3 => Self::BannedOrHouseBanned,
            _ => Self::Rule0UnbannedOnly,
        }
    }
}

/// Pure soundness predicate checking whether `status` passes `filter`.
#[must_use]
pub const fn matches_rule0_legality(
    status: FacetLegalityStatus,
    filter: Rule0LegalityFilter,
) -> bool {
    match filter {
        Rule0LegalityFilter::Any => true,
        Rule0LegalityFilter::LegalOrRule0 => matches!(
            status,
            FacetLegalityStatus::Legal
                | FacetLegalityStatus::Restricted
                | FacetLegalityStatus::Rule0Unbanned
        ),
        Rule0LegalityFilter::BaselineLegalOnly => matches!(
            status,
            FacetLegalityStatus::Legal | FacetLegalityStatus::Restricted
        ),
        Rule0LegalityFilter::BannedOrHouseBanned => matches!(
            status,
            FacetLegalityStatus::Banned | FacetLegalityStatus::HouseBanned
        ),
        Rule0LegalityFilter::Rule0UnbannedOnly => {
            matches!(status, FacetLegalityStatus::Rule0Unbanned)
        }
    }
}

/// Filter controlling soulbound starter-deck protection badges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StarterProtectionFilter {
    /// Show both starter-protected and standard cards.
    #[default]
    Any,
    /// Show only unlosable soulbound starter-floor cards.
    SoulboundStarterOnly,
    /// Exclude soulbound starter cards (useful for ante/salvage browsing).
    ExcludeSoulboundStarter,
}

/// Faceted card entry indexed for Commander deckbuilder search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FacetedCommanderCard {
    pub card_id: String,
    pub name: String,
    pub mana_value: u8,
    pub color_identity: ColorSet,
    pub has_gem_socket: bool,
    pub cut_tier: FacetGemCutTier,
    pub intaglio_tier: FacetIntaglioTier,
    pub legality: FacetLegalityStatus,
    pub is_soulbound_starter: bool,
    pub is_commander_eligible: bool,
    /// Normalized lowercase mechanic explainer tags (for example `"flying"`, `"ward"`, `"goad"`).
    pub mechanic_tags: Vec<String>,
}

/// Structured Commander + lapidary facet search query.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CommanderLapidaryFacetQuery {
    /// Strict 5-bit WUBRG color-identity ceiling (`id<=...`).
    pub commander_ci_limit: Option<ColorSet>,
    /// Case-insensitive name substring filter.
    pub name_substring: String,
    /// Gem socket, cut-tier, and intaglio predicates.
    pub gem_filter: GemFacetFilter,
    /// Official banlist + Rule-0 override filter.
    pub legality_filter: Rule0LegalityFilter,
    /// Soulbound starter-deck protection filter.
    pub starter_filter: StarterProtectionFilter,
    /// All required mechanic explainer tags (AND semantics, case-insensitive).
    pub required_mechanic_tags: Vec<String>,
    /// When `true`, restrict matches to commander-eligible cards.
    pub commander_eligible_only: bool,
}

/// Mechanic explainer tag chip with facet count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MechanicTagChip {
    pub tag: String,
    pub count: usize,
}

/// Deterministic facet query result with sorted matches, chip histograms, and FNV-1a digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderFacetResult {
    pub matches: Vec<FacetedCommanderCard>,
    pub total_matches: usize,
    pub mechanic_chips: Vec<MechanicTagChip>,
    pub intaglio_counts: BTreeMap<String, usize>,
    pub legality_counts: BTreeMap<String, usize>,
    pub digest_fnv1a: u64,
}

/// Executes `query` over `catalog`, returning deterministically sorted matches,
/// mechanic explainer tag chips, intaglio/legality histograms, and an FNV-1a digest.
#[must_use]
pub fn search_commander_lapidary_facets(
    catalog: &[FacetedCommanderCard],
    query: &CommanderLapidaryFacetQuery,
) -> CommanderFacetResult {
    let needle = ef_core::spoiler_norm::strip_control_and_invisible(&query.name_substring)
        .trim()
        .to_ascii_lowercase();
    let req_tags: Vec<String> = query
        .required_mechanic_tags
        .iter()
        .map(|t| {
            ef_core::spoiler_norm::strip_control_and_invisible(t)
                .trim()
                .to_ascii_lowercase()
        })
        .filter(|t| !t.is_empty())
        .collect();

    let mut matched: Vec<(u32, FacetedCommanderCard)> = Vec::new();
    let mut tag_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut intaglio_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut legality_counts: BTreeMap<String, usize> = BTreeMap::new();

    for card in catalog {
        if let Some(ci_limit) = query.commander_ci_limit
            && !color_identity_is_subset(card.color_identity, ci_limit)
        {
            continue;
        }
        if query.commander_eligible_only && !card.is_commander_eligible {
            continue;
        }
        if !matches_rule0_legality(card.legality, query.legality_filter) {
            continue;
        }
        match query.starter_filter {
            StarterProtectionFilter::Any => {}
            StarterProtectionFilter::SoulboundStarterOnly if !card.is_soulbound_starter => {
                continue;
            }
            StarterProtectionFilter::ExcludeSoulboundStarter if card.is_soulbound_starter => {
                continue;
            }
            _ => {}
        }
        if !matches_gem_filter(card, query.gem_filter) {
            continue;
        }

        let name_lower = card.name.to_ascii_lowercase();
        if !needle.is_empty() && !name_lower.contains(&needle) {
            continue;
        }

        if !req_tags.is_empty() {
            let all_present = req_tags.iter().all(|req| {
                card.mechanic_tags
                    .iter()
                    .any(|tag| tag.eq_ignore_ascii_case(req))
            });
            if !all_present {
                continue;
            }
        }

        for tag in &card.mechanic_tags {
            let norm = tag.trim().to_ascii_lowercase();
            if !norm.is_empty() {
                let entry = tag_counts.entry(norm).or_insert(0);
                *entry = entry.saturating_add(1);
            }
        }
        let int_entry = intaglio_counts
            .entry(card.intaglio_tier.as_tag().to_owned())
            .or_insert(0);
        *int_entry = int_entry.saturating_add(1);
        let leg_entry = legality_counts
            .entry(card.legality.as_tag().to_owned())
            .or_insert(0);
        *leg_entry = leg_entry.saturating_add(1);

        let relevance = relevance_score(card, &name_lower, &needle);
        matched.push((relevance, card.clone()));
    }

    matched.sort_by(|(score_a, a), (score_b, b)| {
        score_b
            .cmp(score_a)
            .then_with(|| b.intaglio_tier.rank().cmp(&a.intaglio_tier.rank()))
            .then_with(|| a.mana_value.cmp(&b.mana_value))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.card_id.cmp(&b.card_id))
    });

    let matches: Vec<FacetedCommanderCard> = matched.into_iter().map(|(_, c)| c).collect();
    let total_matches = matches.len();

    let mut mechanic_chips: Vec<MechanicTagChip> = tag_counts
        .into_iter()
        .map(|(tag, count)| MechanicTagChip { tag, count })
        .collect();
    mechanic_chips.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.tag.cmp(&b.tag)));

    let mut result = CommanderFacetResult {
        matches,
        total_matches,
        mechanic_chips,
        intaglio_counts,
        legality_counts,
        digest_fnv1a: 0,
    };
    result.digest_fnv1a = serde_json::to_vec(&result)
        .map(|bytes| fnv1a_64(&bytes))
        .unwrap_or(0);
    result
}

const fn matches_gem_filter(card: &FacetedCommanderCard, filter: GemFacetFilter) -> bool {
    if filter.require_gem_socket && !card.has_gem_socket {
        return false;
    }
    if let Some(min_cut) = filter.min_cut_tier
        && (card.cut_tier as u8) < (min_cut as u8)
    {
        return false;
    }
    if let Some(req_intaglio) = filter.required_intaglio
        && (card.intaglio_tier as u8) != (req_intaglio as u8)
    {
        return false;
    }
    if filter.reverse_intaglio_only && !card.intaglio_tier.is_reverse_intaglio() {
        return false;
    }
    true
}

fn relevance_score(card: &FacetedCommanderCard, name_lower: &str, needle: &str) -> u32 {
    let mut score = 0u32;
    if !needle.is_empty() {
        if name_lower == needle {
            score += 100;
        } else if name_lower.starts_with(needle) {
            score += 60;
        } else {
            score += 30;
        }
    }
    if card.is_commander_eligible {
        score += 10;
    }
    if card.has_gem_socket {
        score += 5;
    }
    score + u32::from(card.intaglio_tier.rank()) * 3
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn verify_wubrg_subset_reflexive_and_transitive() {
        let a = ColorSet::from_bits(kani::any::<u8>());
        let b = ColorSet::from_bits(kani::any::<u8>());
        let c = ColorSet::from_bits(kani::any::<u8>());

        assert!(color_identity_is_subset(a, a));
        assert!(color_identity_is_subset(ColorSet::EMPTY, a));
        assert!(color_identity_is_subset(a, ColorSet::ALL));

        if color_identity_is_subset(a, b) && color_identity_is_subset(b, c) {
            assert!(color_identity_is_subset(a, c));
        }
    }

    #[kani::proof]
    fn verify_legality_filter_soundness() {
        let status = FacetLegalityStatus::from_u8_mod(kani::any::<u8>());
        let filter = Rule0LegalityFilter::from_u8_mod(kani::any::<u8>());
        let matched = matches_rule0_legality(status, filter);

        match filter {
            Rule0LegalityFilter::Any => assert!(matched),
            Rule0LegalityFilter::LegalOrRule0 => {
                if matches!(
                    status,
                    FacetLegalityStatus::Banned | FacetLegalityStatus::HouseBanned
                ) {
                    assert!(!matched);
                }
            }
            Rule0LegalityFilter::BaselineLegalOnly => {
                if matched {
                    assert!(matches!(
                        status,
                        FacetLegalityStatus::Legal | FacetLegalityStatus::Restricted
                    ));
                }
            }
            Rule0LegalityFilter::BannedOrHouseBanned => {
                if matched {
                    assert!(matches!(
                        status,
                        FacetLegalityStatus::Banned | FacetLegalityStatus::HouseBanned
                    ));
                }
            }
            Rule0LegalityFilter::Rule0UnbannedOnly => {
                assert_eq!(
                    matched,
                    matches!(status, FacetLegalityStatus::Rule0Unbanned)
                );
            }
        }
    }
}
