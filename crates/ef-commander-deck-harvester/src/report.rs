//! Deterministic showcase report aggregating all offline Commander deck harvesters.

use ef_mtg_cards::evergreen_staples;
use ef_mtg_catalog_scale::CANONICAL_AUDIT_CARD_COUNT;
use ef_mtg_importer::sha256_hex;
use serde::{Deserialize, Serialize};

use crate::archidekt::parse_archidekt_deck_json;
use crate::edhrec::parse_edhrec_average_deck_json;
use crate::error::HarvesterError;
use crate::fixtures::{
    ARCHIDEKT_DECK_FIXTURE, EDHREC_AVG_DECK_FIXTURE, MOXFIELD_V2_FIXTURE,
    MOXFIELD_V3_PARTNER_FIXTURE, SPELLBOOK_COMBOS_FIXTURE,
};
use crate::moxfield::parse_moxfield_deck_json;
use crate::schema::{HarvestSource, format_color_identity};
use crate::spellbook::{link_combos_to_deck, parse_spellbook_variants_json};

/// Per-deck summary emitted by [`run_deck_harvester_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarvestedDeckSummary {
    /// Upstream source site.
    pub source_site: HarvestSource,
    /// Upstream deck identifier or slug.
    pub source_id: String,
    /// Combined commander name(s).
    pub commander_names: Vec<String>,
    /// Partner commander name(s), if any.
    pub partner_names: Vec<String>,
    /// Compact WUBRG color identity string.
    pub color_identity: String,
    /// Total cards validated (always 100 for passing Commander decks).
    pub total_cards: usize,
    /// Unique card names present in the deck.
    pub unique_entries: usize,
    /// Overlap with `ef_mtg_cards::evergreen_staples()`.
    pub staple_overlap: usize,
    /// Number of Spellbook combos linked into this deck.
    pub linked_combo_count: usize,
    /// Combo tags attached after linking.
    pub combo_tags: Vec<String>,
    /// SHA-256 hex provenance digest of the raw upstream payload.
    pub provenance_sha: String,
}

/// Complete offline showcase report for `ef-commander-deck-harvester`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckHarvesterReport {
    /// Number of normalized decks harvested across Moxfield, Archidekt, and EDHREC.
    pub decks_harvested: usize,
    /// Distinct upstream sources successfully parsed.
    pub sources_covered: usize,
    /// Number of Spellbook combo variants loaded.
    pub spellbook_variants_loaded: usize,
    /// Total Spellbook combo matches linked across all harvested decks.
    pub total_combos_linked: usize,
    /// Canonical full-catalog scale target from `ef-mtg-catalog-scale`.
    pub catalog_scale_target_cards: usize,
    /// Evergreen staple count from `ef-mtg-cards`.
    pub evergreen_staple_count: usize,
    /// Total `DeckList` cards bridged cleanly into `ef-mtg-deckbuilder`.
    pub total_cards_bridged: usize,
    /// Per-deck detailed summaries.
    pub decks: Vec<HarvestedDeckSummary>,
    /// Deterministic SHA-256 digest spanning all fixture provenance hashes.
    pub report_provenance_sha: String,
}

/// Runs the 100% offline showcase across all 4 upstream formats and validates every deck.
///
/// # Errors
///
/// Returns [`HarvesterError`] if any bundled offline fixture fails parsing or validation.
pub fn run_deck_harvester_showcase() -> Result<DeckHarvesterReport, HarvesterError> {
    let staples = evergreen_staples();
    let variants = parse_spellbook_variants_json(SPELLBOOK_COMBOS_FIXTURE)?;

    let mut harvested = vec![
        parse_moxfield_deck_json(MOXFIELD_V2_FIXTURE)?,
        parse_moxfield_deck_json(MOXFIELD_V3_PARTNER_FIXTURE)?,
        parse_archidekt_deck_json(ARCHIDEKT_DECK_FIXTURE)?,
        parse_edhrec_average_deck_json(EDHREC_AVG_DECK_FIXTURE)?,
    ];

    let mut total_combos_linked = 0usize;
    let mut total_cards_bridged = 0usize;
    let mut digests = String::new();
    let mut summaries = Vec::with_capacity(harvested.len());

    for deck in &mut harvested {
        let linked = link_combos_to_deck(deck, &variants);
        total_combos_linked = total_combos_linked.saturating_add(linked.len());

        let bridged = deck.to_deck_list();
        total_cards_bridged = total_cards_bridged.saturating_add(
            bridged
                .commander_count()
                .saturating_add(bridged.mainboard_count()),
        );

        digests.push_str(&deck.provenance_sha);
        digests.push('\n');

        summaries.push(HarvestedDeckSummary {
            source_site: deck.source_site,
            source_id: deck.source_id.clone(),
            commander_names: deck.commander_names.clone(),
            partner_names: deck.partner_names.clone(),
            color_identity: format_color_identity(&deck.color_identity),
            total_cards: deck.total_cards(),
            unique_entries: deck.cards.len(),
            staple_overlap: deck.staple_overlap_count(&staples),
            linked_combo_count: linked.len(),
            combo_tags: deck.combo_tags.clone(),
            provenance_sha: deck.provenance_sha.clone(),
        });
    }

    if let Some(first_variant) = variants.first() {
        digests.push_str(&first_variant.provenance_sha);
    }
    let report_provenance_sha = sha256_hex(digests.as_bytes());

    Ok(DeckHarvesterReport {
        decks_harvested: summaries.len(),
        sources_covered: 4,
        spellbook_variants_loaded: variants.len(),
        total_combos_linked,
        catalog_scale_target_cards: CANONICAL_AUDIT_CARD_COUNT,
        evergreen_staple_count: staples.len(),
        total_cards_bridged,
        decks: summaries,
        report_provenance_sha,
    })
}

/// Runs [`run_deck_harvester_showcase`] and serializes the report as pretty JSON.
///
/// # Errors
///
/// Returns [`HarvesterError`] on fixture failure or JSON serialization error.
pub fn run_deck_harvester_showcase_json() -> Result<String, HarvesterError> {
    let report = run_deck_harvester_showcase()?;
    serde_json::to_string_pretty(&report).map_err(|source| HarvesterError::Json {
        source_site: "showcase_report",
        source,
    })
}
