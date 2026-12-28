//! Normalized Commander decklist schema, color-identity helpers, and legality validation.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_cards::CardRegistry;
use ef_mtg_catalog_scale::CANONICAL_AUDIT_CARD_COUNT;
use ef_mtg_deckbuilder::{
    COMMANDER_EXACT_TOTAL, DeckEntry, DeckList, ascii_safe_display_text, is_basic_land_name,
};
use serde::{Deserialize, Serialize};

use crate::error::HarvesterError;

/// Canonical WUBRG color ordering used across normalized color identities.
pub const WUBRG_ORDER: [char; 5] = ['W', 'U', 'B', 'R', 'G'];

/// Maximum offline JSON payload byte size accepted by harvester parsers (16 MiB).
pub const MAX_HARVESTER_PAYLOAD_BYTES: usize = 16 * 1024 * 1024;

pub(crate) fn check_payload_size(
    source_site: &'static str,
    raw_json: &str,
) -> Result<(), HarvesterError> {
    if raw_json.len() > MAX_HARVESTER_PAYLOAD_BYTES {
        return Err(HarvesterError::MalformedPayload {
            source_site,
            reason: format!(
                "payload byte length {} exceeds max cap of {MAX_HARVESTER_PAYLOAD_BYTES} bytes",
                raw_json.len()
            ),
        });
    }
    Ok(())
}

/// Upstream source site for a harvested Commander decklist or combo catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HarvestSource {
    /// Moxfield `api2.moxfield.com` v2/v3 deck JSON.
    Moxfield,
    /// Archidekt public read-only `/api/decks/<id>/` JSON.
    Archidekt,
    /// EDHREC `json.edhrec.com` average-deck JSON.
    Edhrec,
    /// Commander Spellbook combo-variant JSON.
    CommanderSpellbook,
}

impl HarvestSource {
    /// Stable lowercase identifier for this source site.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Moxfield => "moxfield",
            Self::Archidekt => "archidekt",
            Self::Edhrec => "edhrec",
            Self::CommanderSpellbook => "commander_spellbook",
        }
    }
}

/// Logical slot/role of a card entry inside a harvested Commander deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HarvestedCardRole {
    /// Primary commander in the command zone.
    Commander,
    /// Secondary partner/background/doctor's companion commander.
    Partner,
    /// Mainboard card in the 98/99.
    Mainboard,
}

/// Normalized single card entry inside a [`HarvestedCommanderDeck`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarvestedCardEntry {
    /// Printed card name.
    pub name: String,
    /// Copy count in the deck (must be >= 1).
    pub quantity: u32,
    /// Logical deck slot role.
    pub role: HarvestedCardRole,
    /// Normalized WUBRG color identity symbols (e.g., `["U", "G"]`).
    #[serde(default)]
    pub color_identity: Vec<String>,
    /// Optional expansion set code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_code: Option<String>,
    /// Optional collector number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collector_number: Option<String>,
    /// Optional oracle or external card identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oracle_id: Option<String>,
    /// Optional primary type line or category hint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_hint: Option<String>,
}

impl HarvestedCardEntry {
    /// Returns an ASCII-safe display card name while preserving canonical `name` for lookup.
    #[must_use]
    pub fn display_name(&self) -> Cow<'_, str> {
        ascii_safe_display_text(&self.name)
    }

    /// Returns an ASCII-safe display type line hint, if present.
    #[must_use]
    pub fn display_type_hint(&self) -> Option<Cow<'_, str>> {
        self.type_hint.as_deref().map(ascii_safe_display_text)
    }
}

/// Normalized, provenance-stamped Commander deck produced by all harvesters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarvestedCommanderDeck {
    /// Upstream source site identifier.
    pub source_site: HarvestSource,
    /// Upstream deck identifier or slug.
    pub source_id: String,
    /// Optional human-readable deck title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deck_name: Option<String>,
    /// Primary commander name(s).
    pub commander_names: Vec<String>,
    /// Partner / background / companion-commander name(s).
    #[serde(default)]
    pub partner_names: Vec<String>,
    /// Combined normalized WUBRG color identity of the command zone.
    pub color_identity: Vec<String>,
    /// Optional power level or bracket label (e.g., `"bracket_3"`, `"bracket_4"`, `"cedh"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bracket_or_power: Option<String>,
    /// All cards in the deck (commanders + partners + mainboard), summing to 100.
    pub cards: Vec<HarvestedCardEntry>,
    /// Linked combo identifiers and result tags (populated directly or via Spellbook linker).
    #[serde(default)]
    pub combo_tags: Vec<String>,
    /// SHA-256 hex digest of the raw upstream JSON payload.
    pub provenance_sha: String,
}

impl HarvestedCommanderDeck {
    /// Total number of cards across commanders, partners, and mainboard.
    #[must_use]
    pub fn total_cards(&self) -> usize {
        self.cards.iter().fold(0usize, |acc, entry| {
            acc.saturating_add(entry.quantity as usize)
        })
    }

    /// Total number of cards in the command zone (`Commander` + `Partner`).
    #[must_use]
    pub fn commander_card_count(&self) -> usize {
        self.cards
            .iter()
            .filter(|entry| {
                matches!(
                    entry.role,
                    HarvestedCardRole::Commander | HarvestedCardRole::Partner
                )
            })
            .fold(0usize, |acc, entry| {
                acc.saturating_add(entry.quantity as usize)
            })
    }

    /// Returns an ASCII-safe display deck title while preserving canonical `deck_name`.
    #[must_use]
    pub fn display_deck_name(&self) -> Option<Cow<'_, str>> {
        self.deck_name.as_deref().map(ascii_safe_display_text)
    }

    /// Validates that this deck has 1-2 commanders, sums to 100, obeys singleton rules
    /// (except basic and unlimited-copy cards), and respects commander color identity.
    ///
    /// # Errors
    ///
    /// Returns the first failing [`HarvesterError`] when any Commander legality invariant fails.
    pub fn validate(&self) -> Result<(), HarvesterError> {
        let site = self.source_site.as_str();
        let command_zone_count = self
            .commander_names
            .len()
            .saturating_add(self.partner_names.len());
        if command_zone_count == 0 {
            return Err(HarvesterError::MissingCommander {
                source_site: site.to_owned(),
                source_id: self.source_id.clone(),
            });
        }
        if command_zone_count > 2 {
            return Err(HarvesterError::TooManyCommanders {
                source_site: site.to_owned(),
                source_id: self.source_id.clone(),
                actual: command_zone_count,
            });
        }

        let strip_invisible = |s: &str| -> String {
            s.chars()
                .filter(|&ch| {
                    !ch.is_control()
                        && !matches!(
                            ch as u32,
                            0x00AD
                                | 0x061C
                                | 0x180E
                                | 0x200B..=0x200F
                                | 0x202A..=0x202E
                                | 0x2060..=0x2069
                                | 0xFEFF
                        )
                })
                .collect()
        };

        let mut declared_commanders: BTreeSet<String> = BTreeSet::new();
        for name in self.commander_names.iter().chain(self.partner_names.iter()) {
            let cleaned = strip_invisible(name);
            let trimmed = cleaned.trim();
            if trimmed.is_empty() {
                return Err(HarvesterError::MalformedPayload {
                    source_site: self.source_site.as_str_static(),
                    reason: format!(
                        "deck `{}` contains an empty or whitespace-only commander name",
                        self.source_id
                    ),
                });
            }
            let key = trimmed.to_ascii_lowercase();
            if !declared_commanders.insert(key) {
                return Err(HarvesterError::SingletonViolation {
                    source_id: self.source_id.clone(),
                    card_name: trimmed.to_owned(),
                    actual_copies: 2,
                });
            }
        }

        let mut total = 0usize;
        let mut command_zone_card_count = 0usize;
        let mut card_commanders: BTreeSet<String> = BTreeSet::new();
        let mut counts: BTreeMap<String, (String, u32)> = BTreeMap::new();
        let commander_set: BTreeSet<String> = self
            .color_identity
            .iter()
            .map(|c| c.to_ascii_uppercase())
            .collect();

        for entry in &self.cards {
            if entry.quantity == 0 {
                return Err(HarvesterError::InvalidQuantity {
                    source_site: self.source_site.as_str_static(),
                    card_name: entry.name.clone(),
                    quantity: 0,
                });
            }
            let cleaned_name = strip_invisible(&entry.name);
            let trimmed_name = cleaned_name.trim();
            if trimmed_name.is_empty() {
                return Err(HarvesterError::MalformedPayload {
                    source_site: self.source_site.as_str_static(),
                    reason: format!(
                        "deck `{}` contains an empty or whitespace-only card name",
                        self.source_id
                    ),
                });
            }
            total = total.saturating_add(entry.quantity as usize);

            let key = trimmed_name.to_ascii_lowercase();
            if matches!(
                entry.role,
                HarvestedCardRole::Commander | HarvestedCardRole::Partner
            ) {
                command_zone_card_count =
                    command_zone_card_count.saturating_add(entry.quantity as usize);
                let _ = card_commanders.insert(key.clone());
            }

            let slot = counts
                .entry(key)
                .or_insert_with(|| (entry.name.clone(), 0u32));
            slot.1 = slot.1.saturating_add(entry.quantity);

            if !entry.color_identity.is_empty() {
                for color in &entry.color_identity {
                    let upper = color.to_ascii_uppercase();
                    if upper == "C" {
                        continue;
                    }
                    if !commander_set.contains(&upper) {
                        return Err(HarvesterError::ColorIdentityViolation {
                            source_id: self.source_id.clone(),
                            card_name: entry.name.clone(),
                            card_identity: format_color_identity(&entry.color_identity),
                            commander_identity: format_color_identity(&self.color_identity),
                        });
                    }
                }
            }
        }

        for (display_name, qty) in counts.values() {
            if *qty > 1 && !is_singleton_exempt(display_name) {
                return Err(HarvesterError::SingletonViolation {
                    source_id: self.source_id.clone(),
                    card_name: display_name.clone(),
                    actual_copies: *qty,
                });
            }
        }

        if total != COMMANDER_EXACT_TOTAL {
            return Err(HarvesterError::InvalidDeckSize {
                source_site: site.to_owned(),
                source_id: self.source_id.clone(),
                expected: COMMANDER_EXACT_TOTAL,
                actual: total,
            });
        }

        if command_zone_card_count != command_zone_count || card_commanders != declared_commanders {
            return Err(HarvesterError::MalformedPayload {
                source_site: self.source_site.as_str_static(),
                reason: format!(
                    "deck `{}` command-zone entries ({command_zone_card_count}) do not match declared commanders ({command_zone_count})",
                    self.source_id
                ),
            });
        }

        Ok(())
    }

    /// Converts this harvested deck into an `ef-mtg-deckbuilder` [`DeckList`].
    #[must_use]
    pub fn to_deck_list(&self) -> DeckList {
        let mut deck = DeckList::new();
        deck.name = self.deck_name.clone();
        for entry in &self.cards {
            let deck_entry = DeckEntry::with_printing(
                entry.quantity,
                entry.name.clone(),
                entry.set_code.clone(),
                entry.collector_number.clone(),
            );
            match entry.role {
                HarvestedCardRole::Commander | HarvestedCardRole::Partner => {
                    deck.commander.push(deck_entry);
                }
                HarvestedCardRole::Mainboard => deck.deck.push(deck_entry),
            }
        }
        deck
    }

    /// Counts how many unique cards in this deck match blueprints inside `registry`.
    #[must_use]
    pub fn staple_overlap_count(&self, registry: &CardRegistry) -> usize {
        let staple_names: BTreeSet<String> = registry
            .all()
            .map(|card| card.name.trim().to_ascii_lowercase())
            .collect();
        self.cards
            .iter()
            .filter(|entry| staple_names.contains(&entry.name.trim().to_ascii_lowercase()))
            .map(|entry| entry.name.trim().to_ascii_lowercase())
            .collect::<BTreeSet<_>>()
            .len()
    }

    /// Checks whether a normalized or ASCII-display card name is present in any slot of this deck.
    #[must_use]
    pub fn contains_card(&self, card_name: &str) -> bool {
        let needle = card_name.trim().to_ascii_lowercase();
        if self
            .cards
            .iter()
            .any(|entry| entry.name.trim().to_ascii_lowercase() == needle)
        {
            return true;
        }
        let normalized_needle = ascii_safe_display_text(card_name.trim());
        self.cards.iter().any(|entry| {
            ascii_safe_display_text(entry.name.trim()).eq_ignore_ascii_case(&normalized_needle)
        })
    }

    /// Canonical full-catalog scale target bridged from `ef-mtg-catalog-scale`.
    #[must_use]
    pub const fn catalog_scale_target() -> usize {
        CANONICAL_AUDIT_CARD_COUNT
    }
}

impl HarvestSource {
    const fn as_str_static(self) -> &'static str {
        self.as_str()
    }
}

/// Returns `true` if `name` is a basic land or a rule-text unlimited-copy card.
#[must_use]
pub fn is_singleton_exempt(name: &str) -> bool {
    if is_basic_land_name(name) {
        return true;
    }
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "relentless rats"
            | "shadowborn apostle"
            | "persistent petitioners"
            | "rat colony"
            | "dragon's approach"
            | "slime against humanity"
            | "hare apparent"
            | "tempest hawk"
            | "cid, timeless artificer"
    )
}

/// Normalizes a collection of WUBRG symbols into deduplicated canonical WUBRG order.
///
/// # Errors
///
/// Returns [`HarvesterError::InvalidColorSymbol`] on unrecognized non-colorless symbols.
pub fn normalize_color_identity(
    source_site: &'static str,
    raw: &[String],
) -> Result<Vec<String>, HarvesterError> {
    let mut present = [false; 5];
    for item in raw {
        for ch in item.chars() {
            match ch.to_ascii_uppercase() {
                'W' => present[0] = true,
                'U' => present[1] = true,
                'B' => present[2] = true,
                'R' => present[3] = true,
                'G' => present[4] = true,
                'C' | '{' | '}' | ' ' | ',' | '/' => {}
                other => {
                    return Err(HarvesterError::InvalidColorSymbol {
                        source_site,
                        symbol: other.to_string(),
                    });
                }
            }
        }
    }
    Ok(WUBRG_ORDER
        .iter()
        .zip(present)
        .filter(|&(_, flag)| flag)
        .map(|(ch, _)| ch.to_string())
        .collect())
}

/// Parses a compact color-identity string (such as `"WUG"` or `"UB"`) into canonical WUBRG vec.
///
/// # Errors
///
/// Returns [`HarvesterError::InvalidColorSymbol`] on unrecognized symbols.
pub fn parse_color_identity_str(
    source_site: &'static str,
    raw: &str,
) -> Result<Vec<String>, HarvesterError> {
    normalize_color_identity(source_site, &[raw.to_owned()])
}

/// Computes the union of multiple normalized color-identity slices in canonical WUBRG order.
#[must_use]
pub fn union_color_identities<'a>(
    identities: impl IntoIterator<Item = &'a [String]>,
) -> Vec<String> {
    let mut present = [false; 5];
    for identity in identities {
        for sym in identity {
            match sym.to_ascii_uppercase().as_str() {
                "W" => present[0] = true,
                "U" => present[1] = true,
                "B" => present[2] = true,
                "R" => present[3] = true,
                "G" => present[4] = true,
                _ => {}
            }
        }
    }
    WUBRG_ORDER
        .iter()
        .zip(present)
        .filter(|&(_, flag)| flag)
        .map(|(ch, _)| ch.to_string())
        .collect()
}

/// Returns `true` when `card_identity` is a subset of `commander_identity`.
#[must_use]
pub fn is_color_identity_subset(card_identity: &[String], commander_identity: &[String]) -> bool {
    let allowed: BTreeSet<String> = commander_identity
        .iter()
        .map(|s| s.to_ascii_uppercase())
        .collect();
    card_identity
        .iter()
        .all(|s| allowed.contains(&s.to_ascii_uppercase()))
}

/// Formats a WUBRG color-identity slice as a compact string (`"C"` when colorless).
#[must_use]
pub fn format_color_identity(identity: &[String]) -> String {
    if identity.is_empty() {
        return "C".to_owned();
    }
    identity.join("")
}
