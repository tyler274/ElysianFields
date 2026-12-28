//! Primary [`MechanicExplainer`] engine for lookups, hover stacks, interactions,
//! rejection coaching, and ranked offline glossary search.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::catalog::all_mechanics;
use crate::interactions::match_interaction_tips;
use crate::rejections::explain_rejection_code;
use crate::types::{
    CardExplainRequest, CardTooltipStack, ExplainDepth, ExplainerError, HoverTooltipCard,
    MechanicCategory, MechanicEntry, RejectionCode, RejectionExplanation, SearchResult,
    TooltipSource, fnv1a_64,
};

/// Default UI readability cap for tooltips returned by [`MechanicExplainer::explain_card`].
pub const DEFAULT_MAX_TOOLTIPS: usize = 8;

/// Offline MTG + HSR mechanic explainer and contextual hover glossary engine.
#[derive(Debug, Clone)]
pub struct MechanicExplainer {
    entries: Vec<MechanicEntry>,
    id_index: BTreeMap<String, usize>,
    alias_index: BTreeMap<String, usize>,
}

impl Default for MechanicExplainer {
    fn default() -> Self {
        Self::new()
    }
}

impl MechanicExplainer {
    /// Builds a new explainer loaded with the complete offline catalog.
    #[must_use]
    pub fn new() -> Self {
        let entries = all_mechanics();
        let mut id_index = BTreeMap::new();
        let mut alias_index = BTreeMap::new();

        for (idx, item) in entries.iter().enumerate() {
            let norm_id = normalize_key(&item.id);
            id_index.insert(norm_id.clone(), idx);
            alias_index.entry(norm_id).or_insert(idx);

            let norm_name = normalize_key(&item.name);
            alias_index.entry(norm_name).or_insert(idx);

            let base_name = item.name.split('(').next().unwrap_or(&item.name).trim();
            if base_name != item.name {
                alias_index.entry(normalize_key(base_name)).or_insert(idx);
            }

            for alias in &item.aliases {
                alias_index.entry(normalize_key(alias)).or_insert(idx);
            }
        }

        Self {
            entries,
            id_index,
            alias_index,
        }
    }

    /// Returns all catalog entries in canonical order.
    #[must_use]
    pub fn entries(&self) -> &[MechanicEntry] {
        &self.entries
    }

    /// Looks up a mechanic by canonical ID, display name, or alias (case-insensitive).
    #[must_use]
    pub fn get(&self, id_or_name: &str) -> Option<&MechanicEntry> {
        let key = normalize_key(id_or_name);
        if let Some(&idx) = self.id_index.get(&key) {
            return self.entries.get(idx);
        }
        if let Some(&idx) = self.alias_index.get(&key) {
            return self.entries.get(idx);
        }
        // Handle parameterized keywords like "Ward {2}", "Crew 3", "Annihilator 4", "Toxic 2".
        let first_word = key.split_whitespace().next().unwrap_or("");
        if !first_word.is_empty()
            && let Some(&idx) = self.alias_index.get(first_word)
        {
            return self.entries.get(idx);
        }
        None
    }

    /// Returns all mechanics belonging to the specified [`MechanicCategory`].
    #[must_use]
    pub fn by_category(&self, category: MechanicCategory) -> Vec<&MechanicEntry> {
        self.entries
            .iter()
            .filter(|item| item.category == category)
            .collect()
    }

    /// Renders a single [`HoverTooltipCard`] for a mechanic at the requested verbosity depth.
    #[must_use]
    pub fn explain(&self, id_or_name: &str, depth: ExplainDepth) -> Option<HoverTooltipCard> {
        let entry = self.get(id_or_name)?;
        Some(HoverTooltipCard {
            mechanic_id: entry.id.clone(),
            title: entry.name.clone(),
            category: entry.category,
            depth,
            cr_citation: entry.cr_citation.clone(),
            body: entry.text_for(depth).to_owned(),
            source: TooltipSource::ExplicitKeyword,
        })
    }

    /// Builds a layered, deduplicated, UI-capped hover tooltip stack plus automatic
    /// interaction tips for a card.
    #[must_use]
    pub fn explain_card(&self, request: &CardExplainRequest) -> CardTooltipStack {
        let max_tooltips = request.max_tooltips.unwrap_or(DEFAULT_MAX_TOOLTIPS);
        let mut seen = BTreeSet::new();
        let mut ordered: Vec<HoverTooltipCard> = Vec::new();

        // 1. Explicit card keywords come first in card order.
        for kw in &request.keywords {
            if let Some(entry) = self.get(kw)
                && seen.insert(entry.id.clone())
            {
                ordered.push(HoverTooltipCard {
                    mechanic_id: entry.id.clone(),
                    title: entry.name.clone(),
                    category: entry.category,
                    depth: request.depth,
                    cr_citation: entry.cr_citation.clone(),
                    body: entry.text_for(request.depth).to_owned(),
                    source: TooltipSource::ExplicitKeyword,
                });
            }
        }

        // 2. Scan oracle text for additional mechanics ordered by earliest mention.
        let oracle_hits = self.scan_oracle_text(&request.oracle_text);
        for entry in oracle_hits {
            if seen.insert(entry.id.clone()) {
                ordered.push(HoverTooltipCard {
                    mechanic_id: entry.id.clone(),
                    title: entry.name.clone(),
                    category: entry.category,
                    depth: request.depth,
                    cr_citation: entry.cr_citation.clone(),
                    body: entry.text_for(request.depth).to_owned(),
                    source: TooltipSource::OracleText,
                });
            }
        }

        // Compute interaction tips against *all* matched mechanics before UI capping.
        let interaction_tips = match_interaction_tips(&seen, &request.oracle_text);

        let total = ordered.len();
        let omitted_count = total.saturating_sub(max_tooltips);
        ordered.truncate(max_tooltips);

        let digest = compute_stack_digest(
            &request.card_name,
            request.depth,
            &ordered,
            omitted_count,
            &interaction_tips,
        );

        CardTooltipStack {
            card_name: request.card_name.clone(),
            depth: request.depth,
            tooltips: ordered,
            omitted_count,
            interaction_tips,
            digest,
        }
    }

    /// Convenience helper for explaining a card from borrowed slices.
    #[must_use]
    pub fn explain_card_keywords(
        &self,
        card_name: &str,
        keywords: &[&str],
        oracle_text: &str,
        depth: ExplainDepth,
    ) -> CardTooltipStack {
        self.explain_card(&CardExplainRequest {
            card_name: card_name.to_owned(),
            keywords: keywords.iter().map(|s| (*s).to_owned()).collect(),
            oracle_text: oracle_text.to_owned(),
            depth,
            max_tooltips: None,
        })
    }

    /// Translates a rules rejection into plain-English guidance, CR citation, and next action.
    #[must_use]
    pub fn explain_rejection(
        &self,
        code: RejectionCode,
        context: Option<&str>,
    ) -> RejectionExplanation {
        explain_rejection_code(code, context)
    }

    /// Builds a deterministic pure-ASCII tooltip stack snapshot for Bevy default-font UI.
    #[must_use]
    pub fn explain_card_ascii_snapshot(
        &self,
        request: &CardExplainRequest,
    ) -> crate::ascii_fallback::AsciiTooltipStackSnapshot {
        let stack = self.explain_card(request);
        crate::ascii_fallback::to_ascii_tooltip_stack(&stack)
    }

    /// Builds a deterministic pure-ASCII "Why Can't I Play This?" coach snapshot with
    /// hydrated related mechanic definitions at [`ExplainDepth::Standard`].
    #[must_use]
    pub fn explain_rejection_coach_snapshot(
        &self,
        code: RejectionCode,
        context: Option<&str>,
    ) -> crate::ascii_fallback::AsciiRejectionCoachSnapshot {
        crate::ascii_fallback::build_coach_snapshot_with_explainer(self, code, context)
    }

    /// Performs ranked, case-insensitive offline search across all mechanics.
    ///
    /// An empty or whitespace-only query returns all mechanics sorted by category then name.
    #[must_use]
    pub fn search_mechanics(&self, query: &str) -> Vec<SearchResult> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            let mut all: Vec<SearchResult> = self
                .entries
                .iter()
                .map(|item| SearchResult {
                    mechanic_id: item.id.clone(),
                    name: item.name.clone(),
                    category: item.category,
                    cr_citation: item.cr_citation.clone(),
                    score: 1,
                    matched_field: "catalog".to_owned(),
                    snippet: item.standard.clone(),
                })
                .collect();
            all.sort_by(|a, b| {
                a.category
                    .cmp(&b.category)
                    .then_with(|| a.name.cmp(&b.name))
            });
            return all;
        }

        let mut results = Vec::new();
        for item in &self.entries {
            if let Some((score, field, snippet)) = score_entry(item, &needle) {
                results.push(SearchResult {
                    mechanic_id: item.id.clone(),
                    name: item.name.clone(),
                    category: item.category,
                    cr_citation: item.cr_citation.clone(),
                    score,
                    matched_field: field.to_owned(),
                    snippet: snippet.to_owned(),
                });
            }
        }

        results.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.name.cmp(&b.name)));
        results
    }

    /// Returns a deterministic 64-bit FNV-1a digest over the entire offline catalog.
    #[must_use]
    pub fn catalog_digest(&self) -> u64 {
        let mut buf = String::new();
        for item in &self.entries {
            buf.push_str(&item.id);
            buf.push('|');
            buf.push_str(&item.name);
            buf.push('|');
            buf.push_str(&item.cr_citation);
            buf.push('|');
            buf.push_str(&item.beginner);
            buf.push('|');
            buf.push_str(&item.standard);
            buf.push('|');
            buf.push_str(&item.comprehensive_rules);
            buf.push('\n');
        }
        fnv1a_64(buf.as_bytes())
    }

    /// Serializes any explainer payload to pretty JSON.
    pub fn to_json_pretty<T: Serialize>(value: &T) -> Result<String, ExplainerError> {
        Ok(serde_json::to_string_pretty(value)?)
    }

    /// Deserializes any explainer payload from JSON.
    pub fn from_json<T: DeserializeOwned>(json: &str) -> Result<T, ExplainerError> {
        Ok(serde_json::from_str(json)?)
    }

    fn scan_oracle_text(&self, oracle_text: &str) -> Vec<&MechanicEntry> {
        if oracle_text.trim().is_empty() {
            return Vec::new();
        }
        let lower = oracle_text.to_ascii_lowercase();
        let mut hits: Vec<(usize, &MechanicEntry)> = Vec::new();

        for item in &self.entries {
            let mut earliest: Option<usize> = None;

            for candidate in oracle_terms(item) {
                if let Some(pos) = find_word_boundary(&lower, candidate) {
                    earliest = Some(earliest.map_or(pos, |curr| curr.min(pos)));
                }
            }

            if let Some(pos) = earliest {
                hits.push((pos, item));
            }
        }

        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
        hits.into_iter().map(|(_, entry)| entry).collect()
    }
}

fn oracle_terms(item: &MechanicEntry) -> Vec<&str> {
    let mut terms = Vec::new();
    // Use canonical display name (strip trailing parentheticals like "(CR 903.9a)" or "(+2)").
    let base_name = item.name.split('(').next().unwrap_or(&item.name).trim();
    if is_safe_oracle_term(base_name) {
        terms.push(base_name);
    }
    for alias in &item.aliases {
        if is_safe_oracle_term(alias) {
            terms.push(alias.as_str());
        }
    }
    terms
}

fn is_safe_oracle_term(term: &str) -> bool {
    let lower = term.trim().to_ascii_lowercase();
    if lower.len() < 4 {
        return false;
    }
    // Skip overly generic prose words or shorthand codes that would create noisy false positives.
    !matches!(
        lower.as_str(),
        "when"
            | "whenever"
            | "at the beginning"
            | "counter"
            | "counters"
            | "replace"
            | "instead"
            | "wall"
            | "sick"
            | "crown"
            | "rally"
            | "activate"
            | "cycle"
            | "aura"
            | "enchant"
            | "general"
            | "trigger"
            | "stack"
            | "target"
            | "bounty"
            | "curio"
            | "relic"
            | "equation"
            | "resonance"
            | "fragments"
            | "loyalty"
            | "transform"
            | "phase"
            | "pilot"
            | "free spell"
    )
}

fn find_word_boundary(haystack: &str, needle_raw: &str) -> Option<usize> {
    let needle = needle_raw.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    let hay_bytes = haystack.as_bytes();
    let needle_bytes = needle.as_bytes();
    let mut start = 0;

    while let Some(rel) = haystack[start..].find(&needle) {
        let pos = start + rel;
        let end = pos + needle_bytes.len();

        let left_ok = pos == 0 || !is_word_byte(hay_bytes[pos - 1]);
        let right_ok = end == hay_bytes.len() || !is_word_byte(hay_bytes[end]);
        if left_ok && right_ok {
            return Some(pos);
        }
        let step = haystack[pos..].chars().next().map_or(1, char::len_utf8);
        start = pos + step;
    }
    None
}

const fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn normalize_key(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    let mut out = String::with_capacity(lower.len());
    let mut last_space = false;
    for ch in lower.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
            last_space = false;
        } else if !last_space && !out.is_empty() {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_owned()
}

fn score_entry<'a>(item: &'a MechanicEntry, needle: &str) -> Option<(u32, &'static str, &'a str)> {
    let id_lower = item.id.to_ascii_lowercase();
    let name_lower = item.name.to_ascii_lowercase();
    let cr_lower = item.cr_citation.to_ascii_lowercase();
    let cat_lower = item.category.label().to_ascii_lowercase();

    if name_lower == needle || id_lower == needle {
        return Some((100, "name", &item.standard));
    }
    if name_lower.starts_with(needle) || id_lower.starts_with(needle) {
        return Some((90, "name", &item.standard));
    }
    if name_lower.contains(needle) || id_lower.contains(needle) {
        return Some((80, "name", &item.standard));
    }
    if item
        .aliases
        .iter()
        .any(|a| a.to_ascii_lowercase() == needle)
    {
        return Some((75, "alias", &item.standard));
    }
    if item
        .aliases
        .iter()
        .any(|a| a.to_ascii_lowercase().contains(needle))
    {
        return Some((65, "alias", &item.standard));
    }
    if cr_lower.contains(needle) {
        return Some((60, "cr_citation", &item.comprehensive_rules));
    }
    if cat_lower.contains(needle) {
        return Some((45, "category", &item.standard));
    }
    if item.standard.to_ascii_lowercase().contains(needle) {
        return Some((35, "standard", &item.standard));
    }
    if item.beginner.to_ascii_lowercase().contains(needle) {
        return Some((30, "beginner", &item.beginner));
    }
    if item
        .comprehensive_rules
        .to_ascii_lowercase()
        .contains(needle)
    {
        return Some((25, "comprehensive_rules", &item.comprehensive_rules));
    }
    None
}

fn compute_stack_digest(
    card_name: &str,
    depth: ExplainDepth,
    tooltips: &[HoverTooltipCard],
    omitted_count: usize,
    interaction_tips: &[crate::types::InteractionTip],
) -> u64 {
    let mut buf = format!("{card_name}|{}|{omitted_count}\n", depth.label());
    for tt in tooltips {
        buf.push_str(&tt.mechanic_id);
        buf.push(':');
        buf.push_str(&tt.body);
        buf.push('\n');
    }
    for tip in interaction_tips {
        buf.push_str("TIP:");
        buf.push_str(&tip.id);
        buf.push('\n');
    }
    fnv1a_64(buf.as_bytes())
}
