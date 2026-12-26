//! Companion deckbuilding restriction predicates (CR 702.139).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::types::{CardMeta, CardType, DeckPool};

/// Recognized companion cards whose starting-mainboard constraints are checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionKind {
    /// Every permanent card in starting mainboard has mana value 2 or less.
    Lurrus,
    /// Every nonland card in starting mainboard has mana value 3 or greater.
    Keruga,
    /// No card in starting mainboard has more than one of the same mana symbol in its mana cost.
    Jegantha,
    /// Starting mainboard contains at least 20 more cards than the minimum deck size.
    Yorion,
    /// Every permanent card in starting mainboard has an activated ability.
    Zirda,
    /// Every creature card in starting mainboard is a Cat, Elemental, Nightmare, Dinosaur, or Beast.
    Kaheera,
    /// Every nonland card in starting mainboard has an odd mana value.
    Obosh,
    /// Every nonland card in starting mainboard has an even mana value.
    Gyruda,
    /// Each nonland card in starting mainboard has a different name (singleton).
    Lutri,
    /// Each nonland card in starting mainboard shares at least one card type with all others.
    Umori,
}

impl CompanionKind {
    /// Matches a canonical companion card name to its [`CompanionKind`].
    #[must_use]
    pub fn from_card_name(name: &str) -> Option<Self> {
        match name.trim() {
            "Lurrus of the Dream-Den" => Some(Self::Lurrus),
            "Keruga, the Macrosage" => Some(Self::Keruga),
            "Jegantha, the Wellspring" => Some(Self::Jegantha),
            "Yorion, Sky Nomad" => Some(Self::Yorion),
            "Zirda, the Dawnwaker" => Some(Self::Zirda),
            "Kaheera, the Orphanguard" => Some(Self::Kaheera),
            "Obosh, the Preypiercer" => Some(Self::Obosh),
            "Gyruda, Doom of Depths" => Some(Self::Gyruda),
            "Lutri, the Spellchaser" => Some(Self::Lutri),
            "Umori, the Collector" => Some(Self::Umori),
            _ => None,
        }
    }

    /// Canonical full card name.
    #[must_use]
    pub const fn card_name(self) -> &'static str {
        match self {
            Self::Lurrus => "Lurrus of the Dream-Den",
            Self::Keruga => "Keruga, the Macrosage",
            Self::Jegantha => "Jegantha, the Wellspring",
            Self::Yorion => "Yorion, Sky Nomad",
            Self::Zirda => "Zirda, the Dawnwaker",
            Self::Kaheera => "Kaheera, the Orphanguard",
            Self::Obosh => "Obosh, the Preypiercer",
            Self::Gyruda => "Gyruda, Doom of Depths",
            Self::Lutri => "Lutri, the Spellchaser",
            Self::Umori => "Umori, the Collector",
        }
    }

    /// Short human-readable rule summary.
    #[must_use]
    pub const fn restriction_summary(self) -> &'static str {
        match self {
            Self::Lurrus => "Each permanent card has mana value 2 or less.",
            Self::Keruga => "Each nonland card has mana value 3 or greater.",
            Self::Jegantha => "No card has more than one of the same mana symbol in its mana cost.",
            Self::Yorion => "Starting mainboard has at least 20 cards above the minimum deck size.",
            Self::Zirda => "Each permanent card has an activated ability.",
            Self::Kaheera => {
                "Each creature card is a Cat, Elemental, Nightmare, Dinosaur, or Beast."
            }
            Self::Obosh => "Each nonland card has an odd mana value.",
            Self::Gyruda => "Each nonland card has an even mana value.",
            Self::Lutri => "Each nonland card has a different name.",
            Self::Umori => "All nonland cards share a card type.",
        }
    }
}

/// Specific companion rule violation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompanionViolation {
    /// Declared companion card is not currently in the sideboard.
    NotInSideboard {
        /// Companion card name.
        card: String,
    },
    /// Card metadata was missing from the catalog during companion checking.
    MissingMetadata {
        /// Card name.
        card: String,
    },
    /// Starting mainboard violated a card-level companion rule.
    CardDisallowed {
        /// Offending card name.
        card: String,
        /// Explanation of why the card violated the rule.
        reason: String,
    },
    /// Starting mainboard failed Yorion's minimum deck size rule.
    DeckTooSmall {
        /// Actual mainboard size.
        actual: u32,
        /// Required mainboard size (`min_mainboard_size + 20`).
        required: u32,
    },
    /// No common card type was shared by all nonland cards for Umori.
    NoSharedCardType,
}

/// Result of checking a single companion against a deck pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionCheckResult {
    /// Companion evaluated.
    pub companion: CompanionKind,
    /// `true` when zero violations were found.
    pub is_legal: bool,
    /// All violations found (empty when legal).
    pub violations: Vec<CompanionViolation>,
}

const KAHEERA_TYPES: &[&str] = &["Cat", "Elemental", "Nightmare", "Dinosaur", "Beast"];

/// Parses bracketed mana symbols from a mana cost string (e.g. `"{1}{R}{R}"` -> `["1", "R", "R"]`).
#[must_use]
pub fn parse_mana_symbols(mana_cost: &str) -> Vec<String> {
    let mut symbols = Vec::new();
    let mut chars = mana_cost.chars();
    while let Some(ch) = chars.next() {
        if ch == '{' {
            let mut token = String::new();
            for inner in chars.by_ref() {
                if inner == '}' {
                    break;
                }
                token.push(inner);
            }
            if !token.is_empty() {
                symbols.push(token);
            }
        }
    }
    symbols
}

/// Returns the first duplicated mana symbol in `mana_cost`, if any (ignoring empty costs).
#[must_use]
pub fn find_duplicate_mana_symbol(mana_cost: &str) -> Option<String> {
    let mut seen = BTreeSet::new();
    parse_mana_symbols(mana_cost)
        .into_iter()
        .find(|symbol| !seen.insert(symbol.clone()))
}

/// Validates a companion's starting-mainboard and sideboard-presence rules.
#[must_use]
pub fn check_companion(
    companion: CompanionKind,
    deck: &DeckPool,
    catalog: &BTreeMap<String, CardMeta>,
    min_mainboard_size: u32,
) -> CompanionCheckResult {
    let mut violations = Vec::new();
    let companion_name = companion.card_name();
    if deck.sideboard.get(companion_name).copied().unwrap_or(0) == 0 {
        violations.push(CompanionViolation::NotInSideboard {
            card: companion_name.to_owned(),
        });
    }

    if companion == CompanionKind::Yorion {
        let required = min_mainboard_size.saturating_add(20);
        let actual = deck.mainboard_count();
        if actual < required {
            violations.push(CompanionViolation::DeckTooSmall { actual, required });
        }
        return CompanionCheckResult {
            companion,
            is_legal: violations.is_empty(),
            violations,
        };
    }

    let mut umori_common: Option<BTreeSet<CardType>> = None;

    for (card_name, count) in &deck.mainboard {
        if *count == 0 {
            continue;
        }
        let Some(meta) = catalog.get(card_name) else {
            violations.push(CompanionViolation::MissingMetadata {
                card: card_name.clone(),
            });
            continue;
        };

        check_card_for_companion(companion, meta, *count, &mut umori_common, &mut violations);
    }

    if companion == CompanionKind::Umori
        && let Some(common) = umori_common
        && common.is_empty()
    {
        violations.push(CompanionViolation::NoSharedCardType);
    }

    CompanionCheckResult {
        companion,
        is_legal: violations.is_empty(),
        violations,
    }
}

fn check_card_for_companion(
    companion: CompanionKind,
    meta: &CardMeta,
    count: u32,
    umori_common: &mut Option<BTreeSet<CardType>>,
    violations: &mut Vec<CompanionViolation>,
) {
    match companion {
        CompanionKind::Lurrus => {
            if meta.is_permanent() && meta.mana_value > 2 {
                violations.push(CompanionViolation::CardDisallowed {
                    card: meta.name.clone(),
                    reason: format!("permanent has mana value {} (> 2)", meta.mana_value),
                });
            }
        }
        CompanionKind::Keruga => {
            if !meta.is_land() && meta.mana_value < 3 {
                violations.push(CompanionViolation::CardDisallowed {
                    card: meta.name.clone(),
                    reason: format!("nonland card has mana value {} (< 3)", meta.mana_value),
                });
            }
        }
        CompanionKind::Jegantha => {
            if let Some(dup) = find_duplicate_mana_symbol(&meta.mana_cost) {
                violations.push(CompanionViolation::CardDisallowed {
                    card: meta.name.clone(),
                    reason: format!("mana cost '{}' repeats symbol {{{dup}}}", meta.mana_cost),
                });
            }
        }
        CompanionKind::Zirda => {
            if meta.is_permanent() && !meta.has_activated_ability {
                violations.push(CompanionViolation::CardDisallowed {
                    card: meta.name.clone(),
                    reason: "permanent lacks an activated ability".to_owned(),
                });
            }
        }
        CompanionKind::Kaheera => {
            if meta.is_creature()
                && !meta
                    .subtypes
                    .iter()
                    .any(|st| KAHEERA_TYPES.iter().any(|ok| ok.eq_ignore_ascii_case(st)))
            {
                violations.push(CompanionViolation::CardDisallowed {
                    card: meta.name.clone(),
                    reason: format!(
                        "creature subtypes {:?} do not include Cat/Elemental/Nightmare/Dinosaur/Beast",
                        meta.subtypes
                    ),
                });
            }
        }
        CompanionKind::Obosh => {
            if !meta.is_land() && meta.mana_value.is_multiple_of(2) {
                violations.push(CompanionViolation::CardDisallowed {
                    card: meta.name.clone(),
                    reason: format!("nonland card has even mana value {}", meta.mana_value),
                });
            }
        }
        CompanionKind::Gyruda => {
            if !meta.is_land() && !meta.mana_value.is_multiple_of(2) {
                violations.push(CompanionViolation::CardDisallowed {
                    card: meta.name.clone(),
                    reason: format!("nonland card has odd mana value {}", meta.mana_value),
                });
            }
        }
        CompanionKind::Lutri => {
            if !meta.is_land() && count > 1 {
                violations.push(CompanionViolation::CardDisallowed {
                    card: meta.name.clone(),
                    reason: format!("nonland card has {count} copies (must be singleton)"),
                });
            }
        }
        CompanionKind::Umori => {
            if !meta.is_land() {
                let types: BTreeSet<CardType> = meta.card_types.iter().copied().collect();
                match umori_common {
                    None => *umori_common = Some(types),
                    Some(common) => {
                        common.retain(|t| types.contains(t));
                    }
                }
            }
        }
        CompanionKind::Yorion => {}
    }
}
