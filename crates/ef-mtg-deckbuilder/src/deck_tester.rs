//! Clean-room `DeckTester` assertion and validation harness supporting
//! mainboard/commander/sideboard/companion construction, Rule-0 overrides,
//! and deterministic pure-ASCII diagnostics.

use std::collections::BTreeMap;

use ef_mtg_rules::CommanderLegality;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::decklist::{
    CardCatalogSnapshot, DeckEntry, DeckFormat, DeckList, DeckSection, is_basic_land_name,
};
use crate::rule0::{
    BanlistPolicy, Rule0DiagnosticConfig, Rule0DiagnosticReport, Rule0DiagnosticSeverity,
    validate_deck_with_rule0,
};

/// Typed errors emitted by [`DeckTester`] construction and assertion helpers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
pub enum DeckTesterError {
    /// Supplied card name was empty or whitespace-only.
    #[error("card name must not be blank")]
    BlankCardName,
    /// Supplied quantity was zero.
    #[error("card quantity for '{card_name}' must be greater than zero")]
    ZeroQuantity {
        /// Offending card name.
        card_name: String,
    },
    /// Deck failed validity assertion when expected to be legal.
    #[error("expected deck to be valid for {format:?}, but got diagnostics: {diagnostics:?}")]
    ExpectedValid {
        /// Target format evaluated.
        format: DeckFormat,
        /// Sorted pure-ASCII failure diagnostics.
        diagnostics: Vec<String>,
    },
    /// Deck passed validation when explicitly asserted invalid.
    #[error("expected deck to be invalid for {format:?}, but validation passed")]
    ExpectedInvalid {
        /// Target format evaluated.
        format: DeckFormat,
    },
    /// Expected diagnostic substring did not match any emitted failure diagnostic.
    #[error("expected invalid diagnostic containing '{expected_substring}', got: {diagnostics:?}")]
    ExpectedDiagnosticMissing {
        /// Required diagnostic substring.
        expected_substring: String,
        /// Actual emitted diagnostics.
        diagnostics: Vec<String>,
    },
    /// One or more commander legality checks failed.
    #[error("commander legality failed for '{card_name}': {detail}")]
    InvalidCommander {
        /// Offending commander name.
        card_name: String,
        /// Human-readable reason.
        detail: String,
    },
    /// One or more companion deckbuilding restrictions failed.
    #[error("companion legality failed for '{companion_name}': {detail}")]
    InvalidCompanion {
        /// Offending companion name.
        companion_name: String,
        /// Human-readable reason.
        detail: String,
    },
    /// Deck section card count differed from expected total.
    #[error("section '{section}' expected {expected} card(s), found {actual}")]
    CardCountMismatch {
        /// Section label.
        section: String,
        /// Expected card count.
        expected: usize,
        /// Actual card count.
        actual: usize,
    },
}

/// Companion deckbuilding constraint evaluated by [`DeckTester::assert_companion_legality`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionRequirement {
    /// Companion card name.
    pub card_name: String,
    /// Optional maximum mana value allowed across mainboard non-land cards.
    pub max_nonland_mana_value: Option<u32>,
    /// When `true`, every non-basic-land card in mainboard + sideboard must be singleton.
    pub require_singleton: bool,
    /// When `true`, every non-land card mana value must be even.
    pub require_even_mv: bool,
    /// When `true`, every non-land card mana value must be odd.
    pub require_odd_mv: bool,
}

/// Deterministic summary returned by [`DeckTester::evaluate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckTesterAssertionResult {
    /// `true` when zero error-level legality or Rule-0 diagnostics were emitted.
    pub is_legal: bool,
    /// Total mainboard cards counted.
    pub mainboard_count: usize,
    /// Total commander cards counted.
    pub commander_count: usize,
    /// Total sideboard cards counted.
    pub sideboard_count: usize,
    /// Total companion cards counted.
    pub companion_count: usize,
    /// Sorted pure-ASCII diagnostic messages (errors and warnings).
    pub diagnostics: Vec<String>,
    /// Underlying full Rule-0 diagnostic report.
    pub report: Rule0DiagnosticReport,
}

/// Clean-room fluent deck-testing and assertion harness with Rule-0 override support.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckTester {
    format: DeckFormat,
    deck: DeckList,
    rule0: Rule0DiagnosticConfig,
    companion_requirements: Vec<CompanionRequirement>,
}

impl DeckTester {
    /// Creates a new empty [`DeckTester`] targeting `format`.
    #[must_use]
    pub fn new(format: DeckFormat) -> Self {
        Self {
            format,
            deck: DeckList::new(),
            rule0: Rule0DiagnosticConfig::default(),
            companion_requirements: Vec::new(),
        }
    }

    /// Assigns a human-readable title to the deck under test.
    pub fn with_name(&mut self, name: impl Into<String>) -> &mut Self {
        self.deck.name = Some(name.into());
        self
    }

    /// Replaces the active [`Rule0DiagnosticConfig`] overrides.
    pub fn with_rule0(&mut self, rule0: Rule0DiagnosticConfig) -> &mut Self {
        self.rule0 = rule0;
        self
    }

    /// Replaces the active [`BanlistPolicy`] overrides inside the Rule-0 config.
    pub fn with_banlist(&mut self, banlist: BanlistPolicy) -> &mut Self {
        self.rule0.banlist = banlist;
        self
    }

    /// Registers a companion deckbuilding constraint to verify during companion assertions.
    pub fn with_companion_requirement(&mut self, req: CompanionRequirement) -> &mut Self {
        self.companion_requirements.push(req);
        self
    }

    /// Adds `quantity` copies of `card_name` to `section`, rejecting blank names or zero quantity.
    pub fn add_cards(
        &mut self,
        section: DeckSection,
        card_name: &str,
        quantity: u32,
    ) -> Result<&mut Self, DeckTesterError> {
        let trimmed = card_name.trim();
        if trimmed.is_empty() {
            return Err(DeckTesterError::BlankCardName);
        }
        if quantity == 0 {
            return Err(DeckTesterError::ZeroQuantity {
                card_name: trimmed.to_owned(),
            });
        }
        let target = match section {
            DeckSection::Commander => &mut self.deck.commander,
            DeckSection::Companion => &mut self.deck.companion,
            DeckSection::Deck => &mut self.deck.deck,
            DeckSection::Sideboard => &mut self.deck.sideboard,
            DeckSection::Maybeboard => &mut self.deck.maybeboard,
        };
        target.push(DeckEntry::new(quantity, trimmed));
        Ok(self)
    }

    /// Adds a single commander card entry.
    pub fn add_commander(&mut self, card_name: &str) -> Result<&mut Self, DeckTesterError> {
        self.add_cards(DeckSection::Commander, card_name, 1)
    }

    /// Adds `quantity` copies of `card_name` to the sideboard.
    pub fn add_sideboard(
        &mut self,
        card_name: &str,
        quantity: u32,
    ) -> Result<&mut Self, DeckTesterError> {
        self.add_cards(DeckSection::Sideboard, card_name, quantity)
    }

    /// Adds a single companion card entry.
    pub fn add_companion(&mut self, card_name: &str) -> Result<&mut Self, DeckTesterError> {
        self.add_cards(DeckSection::Companion, card_name, 1)
    }

    /// Returns a read-only view of the assembled [`DeckList`].
    #[must_use]
    pub const fn deck(&self) -> &DeckList {
        &self.deck
    }

    /// Returns a read-only view of the active [`Rule0DiagnosticConfig`].
    #[must_use]
    pub const fn rule0_config(&self) -> &Rule0DiagnosticConfig {
        &self.rule0
    }

    /// Evaluates full format + Rule-0 legality and returns deterministically sorted diagnostics.
    #[must_use]
    pub fn evaluate(&self, catalog: &CardCatalogSnapshot) -> DeckTesterAssertionResult {
        let report = validate_deck_with_rule0(&self.deck, self.format, catalog, &self.rule0);
        let mut diagnostics: Vec<String> = report
            .diagnostics
            .iter()
            .filter(|d| d.severity == Rule0DiagnosticSeverity::Error)
            .map(|d| format!("[error:{:?}] {}", d.code, d.message))
            .collect();
        for issue in &report.base_legality.issues {
            diagnostics.push(format!("[legality] {issue:?}"));
        }
        diagnostics.sort();
        diagnostics.dedup();

        DeckTesterAssertionResult {
            is_legal: report.is_legal && report.base_legality.is_legal,
            mainboard_count: self.deck.mainboard_count(),
            commander_count: self.deck.commander_count(),
            sideboard_count: self.deck.sideboard_count(),
            companion_count: self.deck.total_in_section(DeckSection::Companion),
            diagnostics,
            report,
        }
    }

    /// Asserts that the deck is valid under the configured format and Rule-0 overrides.
    pub fn assert_deck_valid(
        &self,
        catalog: &CardCatalogSnapshot,
    ) -> Result<DeckTesterAssertionResult, DeckTesterError> {
        let res = self.evaluate(catalog);
        if res.is_legal {
            Ok(res)
        } else {
            Err(DeckTesterError::ExpectedValid {
                format: self.format,
                diagnostics: res.diagnostics,
            })
        }
    }

    /// Asserts that the deck is invalid under the configured format and Rule-0 overrides.
    pub fn assert_deck_invalid(
        &self,
        catalog: &CardCatalogSnapshot,
    ) -> Result<DeckTesterAssertionResult, DeckTesterError> {
        let res = self.evaluate(catalog);
        if !res.is_legal {
            Ok(res)
        } else {
            Err(DeckTesterError::ExpectedInvalid {
                format: self.format,
            })
        }
    }

    /// Asserts that the deck is invalid AND at least one diagnostic contains `expected_substring`.
    pub fn assert_deck_invalid_containing(
        &self,
        catalog: &CardCatalogSnapshot,
        expected_substring: &str,
    ) -> Result<DeckTesterAssertionResult, DeckTesterError> {
        let res = self.assert_deck_invalid(catalog)?;
        let needle = expected_substring.to_ascii_lowercase();
        let matched = res
            .diagnostics
            .iter()
            .any(|msg| msg.to_ascii_lowercase().contains(&needle));
        if matched {
            Ok(res)
        } else {
            Err(DeckTesterError::ExpectedDiagnosticMissing {
                expected_substring: expected_substring.to_owned(),
                diagnostics: res.diagnostics,
            })
        }
    }

    /// Asserts exact card count in `section`.
    pub fn assert_section_count(
        &self,
        section: DeckSection,
        expected: usize,
    ) -> Result<(), DeckTesterError> {
        let actual = self.deck.total_in_section(section);
        if actual == expected {
            Ok(())
        } else {
            Err(DeckTesterError::CardCountMismatch {
                section: format!("{section:?}"),
                expected,
                actual,
            })
        }
    }

    /// Validates commander slot presence, catalog existence, and eligibility.
    pub fn assert_commander_legality(
        &self,
        catalog: &CardCatalogSnapshot,
    ) -> Result<(), DeckTesterError> {
        let cmd_count = self.deck.commander_count();
        if self.format == DeckFormat::Commander100 && cmd_count == 0 {
            return Err(DeckTesterError::InvalidCommander {
                card_name: "<none>".to_owned(),
                detail: "commander format requires at least one commander".to_owned(),
            });
        }
        if cmd_count > 2 {
            return Err(DeckTesterError::InvalidCommander {
                card_name: "<multiple>".to_owned(),
                detail: format!("too many commanders: {cmd_count} (max 2)"),
            });
        }
        for entry in &self.deck.commander {
            let Some(card) = catalog.find_by_name(&entry.name) else {
                return Err(DeckTesterError::InvalidCommander {
                    card_name: entry.name.clone(),
                    detail: "commander not found in catalog".to_owned(),
                });
            };
            if card.commander_legality == CommanderLegality::NotEligible {
                return Err(DeckTesterError::InvalidCommander {
                    card_name: entry.name.clone(),
                    detail: "card is not eligible to be a commander".to_owned(),
                });
            }
        }
        let report = validate_deck_with_rule0(&self.deck, self.format, catalog, &self.rule0);
        if let Some(err) = report.diagnostics.iter().find(|d| {
            d.severity == Rule0DiagnosticSeverity::Error
                && d.message.to_ascii_lowercase().contains("commander")
        }) {
            return Err(DeckTesterError::InvalidCommander {
                card_name: "<commander>".to_owned(),
                detail: err.message.clone(),
            });
        }
        Ok(())
    }

    /// Validates companion slot cardinality, catalog presence, color-identity subset
    /// (in Commander), and all registered [`CompanionRequirement`] constraints.
    pub fn assert_companion_legality(
        &self,
        catalog: &CardCatalogSnapshot,
    ) -> Result<(), DeckTesterError> {
        let comp_count = self.deck.total_in_section(DeckSection::Companion);
        if comp_count > 1 {
            return Err(DeckTesterError::InvalidCompanion {
                companion_name: "<multiple>".to_owned(),
                detail: format!("at most one companion allowed, found {comp_count}"),
            });
        }
        if comp_count == 0 {
            return Ok(());
        }
        let comp_entry = &self.deck.companion[0];
        let Some(comp_card) = catalog.find_by_name(&comp_entry.name) else {
            return Err(DeckTesterError::InvalidCompanion {
                companion_name: comp_entry.name.clone(),
                detail: "companion not found in catalog".to_owned(),
            });
        };

        if self.format == DeckFormat::Commander100 {
            let report = validate_deck_with_rule0(&self.deck, self.format, catalog, &self.rule0);
            if !comp_card
                .color_identity
                .is_subset_of(report.effective_commander_identity)
            {
                return Err(DeckTesterError::InvalidCompanion {
                    companion_name: comp_entry.name.clone(),
                    detail: "companion color identity falls outside commander identity".to_owned(),
                });
            }
        }

        let mut copies_by_name: BTreeMap<String, u32> = BTreeMap::new();
        for entry in self.deck.deck.iter().chain(self.deck.sideboard.iter()) {
            let key = entry.name.to_ascii_lowercase();
            let slot = copies_by_name.entry(key).or_insert(0);
            *slot = slot.saturating_add(entry.quantity);
        }

        for req in &self.companion_requirements {
            if !req.card_name.eq_ignore_ascii_case(&comp_entry.name) {
                continue;
            }
            for entry in &self.deck.deck {
                if is_basic_land_name(&entry.name) {
                    continue;
                }
                let Some(card) = catalog.find_by_name(&entry.name) else {
                    continue;
                };
                if card.type_line.to_ascii_lowercase().contains("land") {
                    continue;
                }
                if let Some(max_mv) = req.max_nonland_mana_value
                    && card.mana_value > max_mv
                {
                    return Err(DeckTesterError::InvalidCompanion {
                        companion_name: comp_entry.name.clone(),
                        detail: format!(
                            "card '{}' mana value {} exceeds companion cap {max_mv}",
                            card.name, card.mana_value
                        ),
                    });
                }
                if req.require_even_mv && !card.mana_value.is_multiple_of(2) {
                    return Err(DeckTesterError::InvalidCompanion {
                        companion_name: comp_entry.name.clone(),
                        detail: format!(
                            "card '{}' mana value {} is not even",
                            card.name, card.mana_value
                        ),
                    });
                }
                if req.require_odd_mv && card.mana_value.is_multiple_of(2) {
                    return Err(DeckTesterError::InvalidCompanion {
                        companion_name: comp_entry.name.clone(),
                        detail: format!(
                            "card '{}' mana value {} is not odd",
                            card.name, card.mana_value
                        ),
                    });
                }
            }
            if req.require_singleton {
                for (name_lower, count) in &copies_by_name {
                    if !is_basic_land_name(name_lower) && *count > 1 {
                        return Err(DeckTesterError::InvalidCompanion {
                            companion_name: comp_entry.name.clone(),
                            detail: format!(
                                "singleton violation for '{name_lower}': found {count} copies"
                            ),
                        });
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decklist::{CatalogCardEntry, LandKind};
    use crate::wildcards::Rarity;
    use ef_mtg_rules::{CardDefId, Color, ColorIdentity};

    fn ci(colors: &[Color]) -> ColorIdentity {
        colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
            acc.union(ColorIdentity::from_color(c))
        })
    }

    fn card(
        id: &str,
        name: &str,
        colors: &[Color],
        mv: u32,
        type_line: &str,
        land_kind: LandKind,
        legality: CommanderLegality,
    ) -> CatalogCardEntry {
        CatalogCardEntry {
            id: CardDefId::new(id),
            name: name.to_owned(),
            set_code: "TST".to_owned(),
            collector_number: Some("1".to_owned()),
            color_identity: ci(colors),
            colors: ci(colors),
            mana_value: mv,
            color_pips: BTreeMap::new(),
            rarity: Rarity::Rare,
            type_line: type_line.to_owned(),
            oracle_text: String::new(),
            path_tag: None,
            land_kind,
            is_legendary: legality != CommanderLegality::NotEligible,
            commander_legality: legality,
        }
    }

    fn catalog() -> CardCatalogSnapshot {
        CardCatalogSnapshot::new(vec![
            card(
                "cmd",
                "Warden of Light",
                &[Color::White],
                3,
                "Legendary Creature - Angel",
                LandKind::NonLand,
                CommanderLegality::Single,
            ),
            card(
                "comp",
                "Small Familiar",
                &[Color::White],
                2,
                "Creature - Cat",
                LandKind::NonLand,
                CommanderLegality::NotEligible,
            ),
            card(
                "plains",
                "Plains",
                &[],
                0,
                "Basic Land - Plains",
                LandKind::BasicLand,
                CommanderLegality::NotEligible,
            ),
            card(
                "cheap",
                "Sun Scout",
                &[Color::White],
                2,
                "Creature - Scout",
                LandKind::NonLand,
                CommanderLegality::NotEligible,
            ),
            card(
                "big",
                "Sun Titan",
                &[Color::White],
                6,
                "Creature - Giant",
                LandKind::NonLand,
                CommanderLegality::NotEligible,
            ),
        ])
    }

    #[test]
    fn deck_tester_unit_rejects_blank_and_zero() {
        let mut tester = DeckTester::new(DeckFormat::Commander100);
        assert_eq!(
            tester.add_commander("   "),
            Err(DeckTesterError::BlankCardName)
        );
        assert!(matches!(
            tester.add_sideboard("Plains", 0),
            Err(DeckTesterError::ZeroQuantity { .. })
        ));
    }

    #[test]
    fn deck_tester_unit_validates_valid_and_invalid_decks() {
        let cat = catalog();
        let mut tester = DeckTester::new(DeckFormat::Commander100);
        let _ = tester.add_commander("Warden of Light").expect("cmd");
        let _ = tester
            .add_cards(DeckSection::Deck, "Sun Scout", 1)
            .expect("cheap");
        let _ = tester
            .add_cards(DeckSection::Deck, "Plains", 98)
            .expect("plains");
        assert!(tester.assert_commander_legality(&cat).is_ok());
        assert!(tester.assert_deck_valid(&cat).is_ok());
        assert!(tester.assert_deck_invalid(&cat).is_err());
        assert!(tester.assert_section_count(DeckSection::Deck, 99).is_ok());
    }
}
