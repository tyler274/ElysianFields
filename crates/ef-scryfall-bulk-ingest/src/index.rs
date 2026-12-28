//! Compact JSONL persistence and sub-millisecond indexed lookup (`CardDbIndex`).

use std::collections::{BTreeSet, HashMap, HashSet};

use ef_format_ruleset_engine::FormatId;
use ef_mtg_deckbuilder::{CardCatalogSnapshot, CatalogCardEntry};
use ef_mtg_rules::ColorIdentity;

use crate::normalize::{fold_card_name, levenshtein_distance};
use crate::parser::{
    MAX_BULK_JSON_BYTES, ingest_mtgjson_atomic, ingest_mtgjson_atomic_with_options,
    ingest_scryfall_json, ingest_scryfall_json_with_options,
};

const MAX_FUZZY_QUERY_CHARS: usize = 256;
use crate::types::{BulkCardRecord, BulkIngestError, IngestOptions, LegalityStatus};

/// Indexed offline card database supporting exact, folded, face-alias, prefix,
/// filtered, and fuzzy Levenshtein lookups plus compact JSONL serialization.
#[derive(Debug, Clone, Default)]
pub struct CardDbIndex {
    records: Vec<BulkCardRecord>,
    exact_map: HashMap<String, usize>,
    id_map: HashMap<String, usize>,
    folded_map: HashMap<String, usize>,
    alias_map: HashMap<String, usize>,
    prefix_keys: Vec<(String, usize)>,
}

impl CardDbIndex {
    /// Builds an indexed card database from canonical [`BulkCardRecord`] entries.
    #[must_use]
    pub fn from_records(records: Vec<BulkCardRecord>) -> Self {
        let count = records.len();
        let mut exact_map = HashMap::with_capacity(count);
        let mut id_map = HashMap::with_capacity(count);
        let mut folded_map = HashMap::with_capacity(count);
        let mut alias_map = HashMap::with_capacity(count);
        let mut prefix_keys = Vec::with_capacity(count.saturating_mul(2));

        for (idx, rec) in records.iter().enumerate() {
            exact_map.entry(rec.name.clone()).or_insert(idx);
            id_map.entry(rec.id.clone()).or_insert(idx);

            let folded = fold_card_name(&rec.name);
            folded_map.entry(folded.clone()).or_insert(idx);
            prefix_keys.push((folded, idx));
        }

        for (idx, rec) in records.iter().enumerate() {
            for alias in collect_aliases(rec) {
                let folded_alias = fold_card_name(&alias);
                if folded_alias.is_empty() || folded_map.contains_key(&folded_alias) {
                    continue;
                }
                if alias_map.insert(folded_alias.clone(), idx).is_none() {
                    prefix_keys.push((folded_alias, idx));
                }
            }
        }

        prefix_keys.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        Self {
            records,
            exact_map,
            id_map,
            folded_map,
            alias_map,
            prefix_keys,
        }
    }

    /// Parses a Scryfall bulk JSON array and indexes all retained cards.
    pub fn from_scryfall_json(json_str: &str) -> Result<Self, BulkIngestError> {
        Ok(Self::from_records(ingest_scryfall_json(json_str)?.records))
    }

    /// Parses a Scryfall bulk JSON array with options and indexes all retained cards.
    pub fn from_scryfall_json_with_options(
        json_str: &str,
        options: &IngestOptions,
    ) -> Result<Self, BulkIngestError> {
        Ok(Self::from_records(
            ingest_scryfall_json_with_options(json_str, options)?.records,
        ))
    }

    /// Parses an MTGJSON `AtomicCards.json` payload and indexes all retained cards.
    pub fn from_mtgjson_atomic(json_str: &str) -> Result<Self, BulkIngestError> {
        Ok(Self::from_records(ingest_mtgjson_atomic(json_str)?.records))
    }

    /// Parses an MTGJSON `AtomicCards.json` payload with options and indexes all retained cards.
    pub fn from_mtgjson_atomic_with_options(
        json_str: &str,
        options: &IngestOptions,
    ) -> Result<Self, BulkIngestError> {
        Ok(Self::from_records(
            ingest_mtgjson_atomic_with_options(json_str, options)?.records,
        ))
    }

    /// Serializes all indexed records into compact newline-delimited JSON (JSONL).
    pub fn to_jsonl(&self) -> Result<String, BulkIngestError> {
        let mut out = String::new();
        for (i, rec) in self.records.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            let line = serde_json::to_string(rec)?;
            out.push_str(&line);
        }
        Ok(out)
    }

    /// Deserializes a compact JSONL index and rebuilds all lookup tables.
    pub fn from_jsonl(jsonl: &str) -> Result<Self, BulkIngestError> {
        if jsonl.len() > MAX_BULK_JSON_BYTES {
            return Err(BulkIngestError::InvalidRoot {
                reason: format!(
                    "jsonl payload size {} exceeds maximum {MAX_BULK_JSON_BYTES} bytes",
                    jsonl.len()
                ),
            });
        }
        let mut records = Vec::new();
        for (idx, raw_line) in jsonl.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            let rec: BulkCardRecord =
                serde_json::from_str(line).map_err(|source| BulkIngestError::JsonlLine {
                    line_number: idx.saturating_add(1),
                    source,
                })?;
            records.push(rec);
        }
        Ok(Self::from_records(records))
    }

    /// Number of canonical cards stored in the index.
    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// Returns `true` if the index contains no cards.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Borrowed slice of all indexed canonical records.
    #[must_use]
    pub fn records(&self) -> &[BulkCardRecord] {
        &self.records
    }

    /// Exact case-sensitive lookup by canonical full card name.
    #[must_use]
    pub fn get_exact(&self, name: &str) -> Option<&BulkCardRecord> {
        self.exact_map.get(name).map(|&idx| &self.records[idx])
    }

    /// Lookup by canonical card identifier (oracle ID or deterministic slug).
    #[must_use]
    pub fn get_by_id(&self, id: &str) -> Option<&BulkCardRecord> {
        self.id_map.get(id).map(|&idx| &self.records[idx])
    }

    /// Resolves a query by exact name, folded ASCII/accent/quote name, or multi-face/split alias.
    #[must_use]
    pub fn lookup(&self, query: &str) -> Option<&BulkCardRecord> {
        if let Some(hit) = self.get_exact(query) {
            return Some(hit);
        }
        let folded = fold_card_name(query);
        if folded.is_empty() {
            return None;
        }
        if let Some(&idx) = self.folded_map.get(&folded) {
            return Some(&self.records[idx]);
        }
        self.alias_map.get(&folded).map(|&idx| &self.records[idx])
    }

    /// Returns up to `limit` unique cards whose folded name or face alias starts with `prefix`.
    #[must_use]
    pub fn search_prefix(&self, prefix: &str, limit: usize) -> Vec<&BulkCardRecord> {
        if limit == 0 {
            return Vec::new();
        }
        let folded_prefix = fold_card_name(prefix);
        if folded_prefix.is_empty() {
            return Vec::new();
        }

        let start = self
            .prefix_keys
            .partition_point(|(key, _)| key.as_str() < folded_prefix.as_str());

        let mut results = Vec::with_capacity(limit.min(16));
        let mut seen = HashSet::new();
        for (key, idx) in &self.prefix_keys[start..] {
            if !key.starts_with(&folded_prefix) {
                break;
            }
            if seen.insert(*idx) {
                results.push(&self.records[*idx]);
                if results.len() >= limit {
                    break;
                }
            }
        }
        results
    }

    /// Returns cards whose color identity is a subset of `max_identity` (CR 903.4).
    #[must_use]
    pub fn query_by_color_identity(&self, max_identity: ColorIdentity) -> Vec<&BulkCardRecord> {
        self.records
            .iter()
            .filter(|rec| rec.color_identity.is_subset_of(max_identity))
            .collect()
    }

    /// Returns cards matching `identity` exactly.
    #[must_use]
    pub fn query_by_exact_color_identity(&self, identity: ColorIdentity) -> Vec<&BulkCardRecord> {
        self.records
            .iter()
            .filter(|rec| rec.color_identity == identity)
            .collect()
    }

    /// Returns cards holding the given legality status in `format`.
    #[must_use]
    pub fn query_by_format_legality(
        &self,
        format: FormatId,
        status: LegalityStatus,
    ) -> Vec<&BulkCardRecord> {
        self.records
            .iter()
            .filter(|rec| rec.legalities.get(format) == Some(status))
            .collect()
    }

    /// Returns cards that are `Legal` in `format`.
    #[must_use]
    pub fn query_legal_in(&self, format: FormatId) -> Vec<&BulkCardRecord> {
        self.query_by_format_legality(format, LegalityStatus::Legal)
    }

    /// Returns the sorted set of card names banned in `format`.
    #[must_use]
    pub fn banned_in(&self, format: FormatId) -> BTreeSet<String> {
        self.query_by_format_legality(format, LegalityStatus::Banned)
            .into_iter()
            .map(|r| r.name.clone())
            .collect()
    }

    /// Returns the sorted set of card names restricted in `format`.
    #[must_use]
    pub fn restricted_in(&self, format: FormatId) -> BTreeSet<String> {
        self.query_by_format_legality(format, LegalityStatus::Restricted)
            .into_iter()
            .map(|r| r.name.clone())
            .collect()
    }

    /// Returns commander-eligible cards, optionally bounded by `max_identity`,
    /// sorted by ascending EDHREC rank (unranked last) then card name.
    #[must_use]
    pub fn query_commanders(&self, max_identity: Option<ColorIdentity>) -> Vec<&BulkCardRecord> {
        let mut hits: Vec<&BulkCardRecord> = self
            .records
            .iter()
            .filter(|rec| rec.can_be_commander())
            .filter(|rec| {
                max_identity.is_none_or(|allowed| rec.color_identity.is_subset_of(allowed))
            })
            .collect();
        hits.sort_by(|a, b| {
            let ra = a.edhrec_rank.unwrap_or(u32::MAX);
            let rb = b.edhrec_rank.unwrap_or(u32::MAX);
            ra.cmp(&rb).then_with(|| a.name.cmp(&b.name))
        });
        hits
    }

    /// Returns up to `limit` fuzzy typo-recovery suggestions within `max_distance` edits,
    /// sorted by ascending edit distance then canonical card name.
    #[must_use]
    pub fn did_you_mean(
        &self,
        query: &str,
        max_distance: usize,
        limit: usize,
    ) -> Vec<(&BulkCardRecord, usize)> {
        if limit == 0 {
            return Vec::new();
        }
        let folded_query = fold_card_name(query);
        if folded_query.is_empty() {
            return Vec::new();
        }
        let q_len = folded_query.chars().count();
        if q_len > MAX_FUZZY_QUERY_CHARS {
            return Vec::new();
        }
        let mut best_by_idx: HashMap<usize, usize> = HashMap::new();

        for (key, idx) in &self.prefix_keys {
            let k_len = key.chars().count();
            if q_len.abs_diff(k_len) > max_distance {
                continue;
            }
            let dist = levenshtein_distance(&folded_query, key);
            if dist <= max_distance {
                best_by_idx
                    .entry(*idx)
                    .and_modify(|prev| *prev = (*prev).min(dist))
                    .or_insert(dist);
            }
        }

        let mut ranked: Vec<(&BulkCardRecord, usize)> = best_by_idx
            .into_iter()
            .map(|(idx, dist)| (&self.records[idx], dist))
            .collect();
        ranked.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.name.cmp(&b.0.name)));
        ranked.truncate(limit);
        ranked
    }

    /// Converts all indexed records into `ef-mtg-deckbuilder` [`CatalogCardEntry`] items
    /// consumable directly by `ef-format-ruleset-engine`.
    #[must_use]
    pub fn to_ruleset_catalog_entries(&self) -> Vec<CatalogCardEntry> {
        self.records
            .iter()
            .map(BulkCardRecord::to_catalog_card_entry)
            .collect()
    }

    /// Builds an `ef-mtg-deckbuilder` [`CardCatalogSnapshot`] ready for format validation.
    #[must_use]
    pub fn to_card_catalog_snapshot(&self) -> CardCatalogSnapshot {
        CardCatalogSnapshot::new(self.to_ruleset_catalog_entries())
    }
}

fn collect_aliases(rec: &BulkCardRecord) -> Vec<String> {
    let mut aliases = Vec::new();
    for face in &rec.faces {
        if !face.name.trim().is_empty() && face.name.trim() != rec.name.trim() {
            aliases.push(face.name.trim().to_owned());
        }
    }
    if rec.name.contains(" // ") {
        for part in rec.name.split(" // ") {
            let trimmed = part.trim();
            if !trimmed.is_empty() && trimmed != rec.name.trim() {
                aliases.push(trimmed.to_owned());
            }
        }
    }
    aliases
}
