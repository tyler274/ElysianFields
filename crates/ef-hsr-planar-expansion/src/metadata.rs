//! Deterministic mana-value, color-identity, Commander legality, archetype/synergy
//! metadata, and integer-only balance analytics for the 60-card HSR planar expansion
//! (`BLB`, `XZA`, `AMC`, `AEC`).
//!
//! Pure, deterministic, `serde`-serializable, and `wasm32`-clean.

use std::collections::{BTreeMap, BTreeSet};

use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};
use ef_hsr_sets::CardRarity;
use ef_mtg_cards::parse_mana_cost;
use serde::{Deserialize, Serialize};

use crate::sets::ExpansionCardRecord;

/// Canonical WUBRG display order.
const WUBRG: [char; 5] = ['W', 'U', 'B', 'R', 'G'];

/// Enriched deterministic metadata derived from an [`ExpansionCardRecord`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpansionCardMetadata {
    /// Card identifier (`<prefix>-001`..`<prefix>-015`).
    pub card_id: String,
    /// Uppercase 3-letter set code (`BLB`, `XZA`, `AMC`, `AEC`).
    pub set_code: String,
    /// Pure-ASCII display name.
    pub name: String,
    /// Total mana value derived from `mana_cost` (CR 202.3).
    pub mana_value: u32,
    /// Canonical WUBRG color-identity code (`"C"` for colorless; includes mana pips in rules text).
    pub color_identity: String,
    /// Whether this card is eligible to serve as a Commander (CR 903.3).
    pub commander_eligible: bool,
    /// Canonical HSR Path label.
    pub path_tag: String,
    /// Card print rarity.
    pub rarity: CardRarity,
    /// Minimum narrative book required under the Spoiler Firewall (`1..=4`).
    pub spoiler_book_gate: u8,
    /// Sorted, deduplicated archetype and synergy tags derived from card structure.
    pub archetype_tags: Vec<String>,
}

/// Deterministic integer-only balance summary across an expansion card slice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpansionBalanceSummary {
    /// Total cards analyzed.
    pub total_cards: usize,
    /// Per-set card counts keyed by uppercase set code.
    pub set_counts: BTreeMap<String, usize>,
    /// Mana-value histogram (`MV -> count`).
    pub mana_curve: BTreeMap<u32, u32>,
    /// Average mana value scaled by 100 (`sum(mv) * 100 / total_cards`).
    pub avg_mana_value_x100: u32,
    /// Color appearance counts keyed by `W`, `U`, `B`, `R`, `G`.
    pub color_counts: BTreeMap<String, u32>,
    /// Share of each color across total color appearances in basis points (`0..=10_000`).
    pub color_shares_bps: BTreeMap<String, u32>,
    /// Count of colorless cards (`color_identity == "C"`).
    pub colorless_count: usize,
    /// Count of multicolor cards (`>= 2` colors in identity).
    pub multicolor_count: usize,
    /// Count of cards tagged `ramp`.
    pub ramp_count: usize,
    /// Count of cards tagged `removal` or `burn`.
    pub removal_count: usize,
    /// Count of cards tagged `draw` or `scry`.
    pub draw_scry_count: usize,
    /// Count of Commander-eligible cards (CR 903.3).
    pub commander_eligible_count: usize,
    /// Aggregated archetype/synergy tag counts in deterministic key order.
    pub archetype_counts: BTreeMap<String, usize>,
    /// `true` iff every card display, type, path, and oracle field is strictly ASCII.
    pub all_ascii: bool,
    /// Deterministic FNV-1a 64-bit digest of the summary.
    pub determinism_hash: u64,
}

impl ExpansionCardRecord {
    /// Computes the total mana value of this card via `ef_mtg_cards::parse_mana_cost` (CR 202.3).
    #[must_use]
    pub fn mana_value(&self) -> u32 {
        parse_mana_cost(&self.name, &self.mana_cost)
            .map(|cost| cost.mana_value())
            .unwrap_or(0)
    }

    /// Computes canonical WUBRG color identity (CR 903.4) from `mana_cost` and rules text mana pips.
    #[must_use]
    pub fn color_identity_code(&self) -> String {
        let mut present = [false; 5];
        if let Ok(cost) = parse_mana_cost(&self.name, &self.mana_cost) {
            for color in cost.color_identity().colors() {
                mark_color_code(color.code(), &mut present);
            }
        }
        scan_braced_color_pips(&self.rules_text, &mut present);
        format_wubrg(&present)
    }

    /// Returns `true` iff this card can legally serve as a Commander under CR 903.3
    /// (Legendary Creature, or a Legendary permanent whose rules text explicitly grants
    /// `"can be your commander"`).
    #[must_use]
    pub fn is_commander_eligible(&self) -> bool {
        let type_lower = self.type_line.to_ascii_lowercase();
        if !type_lower.contains("legendary") {
            return false;
        }
        if type_lower.contains("creature") {
            return true;
        }
        self.rules_text
            .to_ascii_lowercase()
            .contains("can be your commander")
    }

    /// Derives sorted, deduplicated archetype and synergy tags from type, Path, and oracle text.
    #[must_use]
    pub fn archetype_tags(&self) -> Vec<&'static str> {
        let mut tags: BTreeSet<&'static str> = BTreeSet::new();
        let type_lower = self.type_line.to_ascii_lowercase();
        let rules_lower = self.rules_text.to_ascii_lowercase();

        if type_lower.contains("creature") {
            tags.insert("creature");
        }
        if type_lower.contains("artifact") {
            tags.insert("artifact");
        }
        if type_lower.contains("equipment") {
            tags.insert("equipment");
        }
        if type_lower.contains("saga") {
            tags.insert("saga");
        }
        if type_lower.contains("planeswalker") {
            tags.insert("planeswalker");
        }
        if type_lower.contains("aura") {
            tags.insert("aura");
        }
        if type_lower.contains("enchantment") {
            tags.insert("enchantment");
        }
        if type_lower.contains("instant") || type_lower.contains("sorcery") {
            tags.insert("spell");
        }

        if rules_lower.contains("add {") {
            tags.insert("ramp");
        }
        if rules_lower.contains("deals ") && rules_lower.contains("damage") {
            tags.insert("burn");
            tags.insert("removal");
        }
        if rules_lower.contains("draw ") {
            tags.insert("draw");
        }
        if rules_lower.contains("scry ") {
            tags.insert("scry");
        }
        if rules_lower.contains("gain ") && rules_lower.contains("life") {
            tags.insert("lifegain");
        }
        if rules_lower.contains("prevent ") && rules_lower.contains("damage") {
            tags.insert("prevention");
        }
        if rules_lower.contains("flashback") {
            tags.insert("flashback");
        }
        if rules_lower.contains("creatures you control get +") {
            tags.insert("go_wide");
        }
        if rules_lower.contains("loses ") && rules_lower.contains("life") {
            tags.insert("drain");
        }
        if rules_lower.contains("enters") {
            tags.insert("etb");
        }
        if rules_lower.contains("attacks") {
            tags.insert("aggro");
        }
        if rules_lower.contains("dies") || rules_lower.contains("leaves the battlefield") {
            tags.insert("aristocrats");
        }

        match self.path_tag.as_str() {
            "Destruction" => {
                tags.insert("path:destruction");
            }
            "Hunt" => {
                tags.insert("path:hunt");
            }
            "Erudition" => {
                tags.insert("path:erudition");
            }
            "Harmony" => {
                tags.insert("path:harmony");
            }
            "Nihility" => {
                tags.insert("path:nihility");
            }
            "Preservation" => {
                tags.insert("path:preservation");
            }
            "Abundance" => {
                tags.insert("path:abundance");
            }
            "Remembrance" => {
                tags.insert("path:remembrance");
            }
            "Elation" => {
                tags.insert("path:elation");
            }
            "Propagation" => {
                tags.insert("path:propagation");
            }
            _ => {}
        }

        tags.into_iter().collect()
    }
}

/// Derives [`ExpansionCardMetadata`] for a single [`ExpansionCardRecord`].
#[must_use]
pub fn card_metadata(card: &ExpansionCardRecord) -> ExpansionCardMetadata {
    ExpansionCardMetadata {
        card_id: card.card_id.clone(),
        set_code: card.set_code.as_code().to_owned(),
        name: card.name.clone(),
        mana_value: card.mana_value(),
        color_identity: card.color_identity_code(),
        commander_eligible: card.is_commander_eligible(),
        path_tag: card.path_tag.clone(),
        rarity: card.rarity,
        spoiler_book_gate: card.spoiler_book_gate,
        archetype_tags: card
            .archetype_tags()
            .into_iter()
            .map(str::to_owned)
            .collect(),
    }
}

/// Builds deterministic enriched metadata sorted by `card_id` for all provided cards.
#[must_use]
pub fn build_expansion_metadata(cards: &[ExpansionCardRecord]) -> Vec<ExpansionCardMetadata> {
    let mut out: Vec<ExpansionCardMetadata> = cards.iter().map(card_metadata).collect();
    out.sort_by(|a, b| a.card_id.cmp(&b.card_id));
    out
}

/// Computes a deterministic integer-only [`ExpansionBalanceSummary`] for `cards`.
#[must_use]
pub fn analyze_expansion_balance(cards: &[ExpansionCardRecord]) -> ExpansionBalanceSummary {
    let mut set_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut mana_curve: BTreeMap<u32, u32> = BTreeMap::new();
    let mut total_mv = 0u64;
    let mut color_counts: BTreeMap<String, u32> =
        WUBRG.iter().map(|&ch| (ch.to_string(), 0u32)).collect();
    let mut total_color_hits = 0u64;
    let mut colorless_count = 0usize;
    let mut multicolor_count = 0usize;
    let mut ramp_count = 0usize;
    let mut removal_count = 0usize;
    let mut draw_scry_count = 0usize;
    let mut commander_eligible_count = 0usize;
    let mut archetype_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut all_ascii = true;

    for card in cards {
        if !(card.card_id.is_ascii()
            && card.name.is_ascii()
            && card.mana_cost.is_ascii()
            && card.type_line.is_ascii()
            && card.path_tag.is_ascii()
            && card.rules_text.is_ascii())
        {
            all_ascii = false;
        }

        *set_counts
            .entry(card.set_code.as_code().to_owned())
            .or_insert(0) += 1;

        let meta = card_metadata(card);
        *mana_curve.entry(meta.mana_value).or_insert(0) += 1;
        total_mv = total_mv.saturating_add(u64::from(meta.mana_value));

        if meta.color_identity == "C" {
            colorless_count += 1;
        } else {
            let color_len = meta.color_identity.len();
            if color_len >= 2 {
                multicolor_count += 1;
            }
            for ch in meta.color_identity.chars() {
                if let Some(entry) = color_counts.get_mut(&ch.to_string()) {
                    *entry = entry.saturating_add(1);
                    total_color_hits = total_color_hits.saturating_add(1);
                }
            }
        }

        if meta.commander_eligible {
            commander_eligible_count += 1;
        }

        let has_ramp = meta.archetype_tags.iter().any(|t| t == "ramp");
        let has_removal = meta
            .archetype_tags
            .iter()
            .any(|t| t == "removal" || t == "burn");
        let has_draw_scry = meta
            .archetype_tags
            .iter()
            .any(|t| t == "draw" || t == "scry");
        if has_ramp {
            ramp_count += 1;
        }
        if has_removal {
            removal_count += 1;
        }
        if has_draw_scry {
            draw_scry_count += 1;
        }

        for tag in meta.archetype_tags {
            *archetype_counts.entry(tag).or_insert(0) += 1;
        }
    }

    let avg_mana_value_x100 = if cards.is_empty() {
        0
    } else {
        u32::try_from(
            total_mv
                .saturating_mul(100)
                .checked_div(u64::try_from(cards.len()).unwrap_or(1))
                .unwrap_or(0),
        )
        .unwrap_or(u32::MAX)
    };

    let color_shares_bps: BTreeMap<String, u32> = WUBRG
        .iter()
        .map(|&ch| {
            let key = ch.to_string();
            let count = color_counts.get(&key).copied().unwrap_or(0);
            let bps = if total_color_hits == 0 {
                0
            } else {
                u32::try_from(
                    u64::from(count)
                        .saturating_mul(10_000)
                        .checked_div(total_color_hits)
                        .unwrap_or(0),
                )
                .unwrap_or(10_000)
            };
            (key, bps)
        })
        .collect();

    let mut hash = FNV1A_OFFSET_BASIS_64;
    hash = fnv1a_64_update(hash, &cards.len().to_le_bytes());
    hash = fnv1a_64_update(hash, &avg_mana_value_x100.to_le_bytes());
    for (k, v) in &set_counts {
        hash = fnv1a_64_update(hash, k.as_bytes());
        hash = fnv1a_64_update(hash, &v.to_le_bytes());
    }
    for (mv, count) in &mana_curve {
        hash = fnv1a_64_update(hash, &mv.to_le_bytes());
        hash = fnv1a_64_update(hash, &count.to_le_bytes());
    }
    for (k, v) in &color_shares_bps {
        hash = fnv1a_64_update(hash, k.as_bytes());
        hash = fnv1a_64_update(hash, &v.to_le_bytes());
    }
    for (k, v) in &archetype_counts {
        hash = fnv1a_64_update(hash, k.as_bytes());
        hash = fnv1a_64_update(hash, &v.to_le_bytes());
    }
    hash = fnv1a_64_update(hash, &[u8::from(all_ascii)]);

    ExpansionBalanceSummary {
        total_cards: cards.len(),
        set_counts,
        mana_curve,
        avg_mana_value_x100,
        color_counts,
        color_shares_bps,
        colorless_count,
        multicolor_count,
        ramp_count,
        removal_count,
        draw_scry_count,
        commander_eligible_count,
        archetype_counts,
        all_ascii,
        determinism_hash: hash,
    }
}

fn mark_color_code(code: char, present: &mut [bool; 5]) {
    match code {
        'W' => present[0] = true,
        'U' => present[1] = true,
        'B' => present[2] = true,
        'R' => present[3] = true,
        'G' => present[4] = true,
        _ => {}
    }
}

fn scan_braced_color_pips(text: &str, present: &mut [bool; 5]) {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end] != b'}' {
                end += 1;
            }
            if end < bytes.len() {
                let token = &text[start..end];
                for part in token.split('/') {
                    match part {
                        "W" => present[0] = true,
                        "U" => present[1] = true,
                        "B" => present[2] = true,
                        "R" => present[3] = true,
                        "G" => present[4] = true,
                        _ => {}
                    }
                }
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
}

fn format_wubrg(present: &[bool; 5]) -> String {
    let mut out = String::new();
    for (idx, &flag) in present.iter().enumerate() {
        if flag {
            out.push(WUBRG[idx]);
        }
    }
    if out.is_empty() { "C".to_owned() } else { out }
}
