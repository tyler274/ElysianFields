//! High-level search execution, deterministic sorting, and lossless JSON snapshots.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::digest::json_digest;
use crate::error::{QuerySyntaxError, SearchEngineError};
use crate::eval::matches_ast;
use crate::facets::FacetCounts;
use crate::parser::parse_query;
use crate::types::{QueryAst, SearchCard, SortOrder};

/// Deterministic search result containing matched cards and single-pass facet histograms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    pub query: String,
    pub ast: QueryAst,
    pub sort: SortOrder,
    pub total_scanned: usize,
    pub matched_ids: Vec<String>,
    pub matches: Vec<SearchCard>,
    pub facets: FacetCounts,
}

impl SearchResult {
    /// Computes the deterministic FNV-1a 64-bit hex digest of this result.
    #[must_use]
    pub fn digest(&self) -> String {
        json_digest(self)
    }

    /// Converts this result into a lossless serializable [`SearchSnapshot`].
    #[must_use]
    pub fn to_snapshot(&self) -> SearchSnapshot {
        SearchSnapshot {
            digest: self.digest(),
            result: self.clone(),
        }
    }
}

/// Lossless JSON-serializable snapshot pairing a [`SearchResult`] with its FNV-1a digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchSnapshot {
    pub result: SearchResult,
    pub digest: String,
}

impl SearchSnapshot {
    /// Serializes the snapshot to canonical pretty JSON.
    pub fn to_json(&self) -> Result<String, SearchEngineError> {
        serde_json::to_string_pretty(self).map_err(|err| SearchEngineError::Json(err.to_string()))
    }

    /// Deserializes a snapshot from JSON and verifies its embedded FNV-1a digest.
    pub fn from_json(json: &str) -> Result<Self, SearchEngineError> {
        let snapshot: Self =
            serde_json::from_str(json).map_err(|err| SearchEngineError::Json(err.to_string()))?;
        let recomputed = snapshot.result.digest();
        if snapshot.digest != recomputed {
            return Err(SearchEngineError::Json(format!(
                "digest mismatch: expected {}, got {}",
                snapshot.digest, recomputed
            )));
        }
        Ok(snapshot)
    }
}

/// Runs a Scryfall-syntax query over `cards`, computes facet histograms in one pass, and sorts.
pub fn search_cards(
    cards: &[SearchCard],
    query: &str,
    sort: SortOrder,
) -> Result<SearchResult, QuerySyntaxError> {
    let ast = parse_query(query)?;
    Ok(search_with_ast(cards, query, &ast, sort))
}

/// Runs a pre-parsed [`QueryAst`] over `cards`, computes facet histograms in one pass, and sorts.
#[must_use]
pub fn search_with_ast(
    cards: &[SearchCard],
    raw_query: &str,
    ast: &QueryAst,
    sort: SortOrder,
) -> SearchResult {
    let mut matches = Vec::new();
    let mut facets = FacetCounts::new();

    for card in cards {
        if matches_ast(card, ast) {
            facets.observe(card);
            matches.push(card.clone());
        }
    }

    matches.sort_by(|a, b| compare_cards(a, b, sort));
    let matched_ids = matches.iter().map(|c| c.card_id.clone()).collect();

    SearchResult {
        query: raw_query.to_owned(),
        ast: ast.clone(),
        sort,
        total_scanned: cards.len(),
        matched_ids,
        matches,
        facets,
    }
}

/// Deterministic comparator with stable tie-breakers (`name`, then `card_id`).
#[must_use]
pub fn compare_cards(a: &SearchCard, b: &SearchCard, sort: SortOrder) -> Ordering {
    let primary = match sort {
        SortOrder::Name => Ordering::Equal,
        SortOrder::ManaValueAsc => a.mana_value.cmp(&b.mana_value),
        SortOrder::ManaValueDesc => b.mana_value.cmp(&a.mana_value),
        SortOrder::Color => a.colors.sort_key().cmp(&b.colors.sort_key()),
        SortOrder::Rarity => a.rarity.cmp(&b.rarity),
        SortOrder::Set => a.set_code.cmp(&b.set_code),
    };

    primary
        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        .then_with(|| a.name.cmp(&b.name))
        .then_with(|| a.card_id.cmp(&b.card_id))
}
