//! Deck legality, multiset conservation, and Game-1 revert verification.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::companion::{CompanionCheckResult, CompanionKind, CompanionViolation, check_companion};
use crate::types::{CardDelta, CardMeta, DeckDiffReport, DeckPool};

/// Configuration limits for Best-of-3 deck legality validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegalityConfig {
    /// Minimum mainboard size (default 60 for Constructed).
    pub min_mainboard_size: u32,
    /// Maximum sideboard size (default 15 for Constructed).
    pub max_sideboard_size: u32,
    /// Copy limit across combined mainboard + sideboard (default 4).
    pub max_copies_per_card: u32,
}

impl Default for LegalityConfig {
    fn default() -> Self {
        Self {
            min_mainboard_size: 60,
            max_sideboard_size: 15,
            max_copies_per_card: 4,
        }
    }
}

/// Specific legality failure discovered when validating a Bo3 deck configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "issue", rename_all = "snake_case")]
pub enum LegalityIssue {
    /// Mainboard contains fewer cards than the format minimum.
    MainboardTooSmall {
        /// Current mainboard card count.
        actual: u32,
        /// Minimum allowed card count.
        minimum: u32,
    },
    /// Sideboard contains more cards than the format maximum.
    SideboardTooLarge {
        /// Current sideboard card count.
        actual: u32,
        /// Maximum allowed card count.
        maximum: u32,
    },
    /// Combined mainboard + sideboard exceeds the copy limit for a non-exempt card.
    CopyLimitExceeded {
        /// Offending card name.
        card: String,
        /// Combined copies across mainboard + sideboard.
        actual: u32,
        /// Allowed copy limit.
        limit: u32,
    },
    /// Total copies of a card differ from the player's registered Game-1 multiset.
    MultisetMismatch {
        /// Card name whose combined total changed.
        card: String,
        /// Combined copies in the registered Game-1 list.
        registered: u32,
        /// Combined copies in the current list.
        current: u32,
    },
    /// Card metadata is absent from the catalog.
    UnknownCard {
        /// Missing card name.
        card: String,
    },
    /// Declared companion name is not a recognized Companion card.
    UnrecognizedCompanion {
        /// Declared card name.
        card: String,
    },
    /// Declared companion violated its sideboard presence or mainboard restriction.
    CompanionViolation {
        /// Companion checked.
        companion: CompanionKind,
        /// Underlying companion violation.
        violation: CompanionViolation,
    },
}

/// Complete legality report for a seat's current decklist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegalityReport {
    /// `true` when zero legality or companion issues were detected.
    pub is_legal: bool,
    /// Current mainboard count.
    pub mainboard_count: u32,
    /// Current sideboard count.
    pub sideboard_count: u32,
    /// Companion check result if a recognized companion is declared.
    pub companion_check: Option<CompanionCheckResult>,
    /// All detected issues (empty when legal).
    pub issues: Vec<LegalityIssue>,
}

/// Validates a seat's current deck against format limits, registered multiset conservation,
/// and any declared companion predicate.
#[must_use]
pub fn validate_deck(
    registered: &DeckPool,
    current: &DeckPool,
    catalog: &BTreeMap<String, CardMeta>,
    config: LegalityConfig,
) -> LegalityReport {
    let mut issues = Vec::new();
    let mainboard_count = current.mainboard_count();
    let sideboard_count = current.sideboard_count();

    if mainboard_count < config.min_mainboard_size {
        issues.push(LegalityIssue::MainboardTooSmall {
            actual: mainboard_count,
            minimum: config.min_mainboard_size,
        });
    }

    if sideboard_count > config.max_sideboard_size {
        issues.push(LegalityIssue::SideboardTooLarge {
            actual: sideboard_count,
            maximum: config.max_sideboard_size,
        });
    }

    let reg_pool = registered.combined_multiset();
    let cur_pool = current.combined_multiset();

    let all_cards: BTreeSet<&String> = reg_pool.keys().chain(cur_pool.keys()).collect();
    for card in all_cards {
        let reg_count = reg_pool.get(card).copied().unwrap_or(0);
        let cur_count = cur_pool.get(card).copied().unwrap_or(0);
        if reg_count != cur_count {
            issues.push(LegalityIssue::MultisetMismatch {
                card: card.clone(),
                registered: reg_count,
                current: cur_count,
            });
        }
        if cur_count > 0 {
            match catalog.get(card) {
                None => issues.push(LegalityIssue::UnknownCard { card: card.clone() }),
                Some(meta) => {
                    if !meta.is_copy_limit_exempt() && cur_count > config.max_copies_per_card {
                        issues.push(LegalityIssue::CopyLimitExceeded {
                            card: card.clone(),
                            actual: cur_count,
                            limit: config.max_copies_per_card,
                        });
                    }
                }
            }
        }
    }

    let companion_check = match current.companion.as_deref() {
        None => None,
        Some(name) => match CompanionKind::from_card_name(name) {
            None => {
                issues.push(LegalityIssue::UnrecognizedCompanion {
                    card: name.to_owned(),
                });
                None
            }
            Some(kind) => {
                let result = check_companion(kind, current, catalog, config.min_mainboard_size);
                for violation in &result.violations {
                    issues.push(LegalityIssue::CompanionViolation {
                        companion: kind,
                        violation: violation.clone(),
                    });
                }
                Some(result)
            }
        },
    };

    LegalityReport {
        is_legal: issues.is_empty(),
        mainboard_count,
        sideboard_count,
        companion_check,
        issues,
    }
}

/// Computes exact zone-by-zone diffs between a player's registered Game-1 decklist and current list.
#[must_use]
pub fn diff_against_registered(registered: &DeckPool, current: &DeckPool) -> DeckDiffReport {
    let mainboard_deltas = compute_map_deltas(&registered.mainboard, &current.mainboard);
    let sideboard_deltas = compute_map_deltas(&registered.sideboard, &current.sideboard);
    let companion_change = if registered.companion != current.companion {
        Some((registered.companion.clone(), current.companion.clone()))
    } else {
        None
    };

    let is_exact_match =
        mainboard_deltas.is_empty() && sideboard_deltas.is_empty() && companion_change.is_none();

    DeckDiffReport {
        is_exact_match,
        mainboard_deltas,
        sideboard_deltas,
        companion_change,
    }
}

fn compute_map_deltas(
    registered: &BTreeMap<String, u32>,
    current: &BTreeMap<String, u32>,
) -> Vec<CardDelta> {
    let mut keys = BTreeSet::new();
    keys.extend(registered.keys());
    keys.extend(current.keys());

    let mut deltas = Vec::new();
    for key in keys {
        let reg = registered.get(key).copied().unwrap_or(0);
        let cur = current.get(key).copied().unwrap_or(0);
        if reg != cur {
            deltas.push(CardDelta {
                card: key.clone(),
                registered: reg,
                current: cur,
            });
        }
    }
    deltas
}
