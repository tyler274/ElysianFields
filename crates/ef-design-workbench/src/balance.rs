//! Deterministic integer-only balance analyzer for design packs and merged sets.

use std::collections::BTreeMap;

use ef_hsr_sets::CardRarity;
use ef_mtg_rules::Color;
use serde::{Deserialize, Serialize};

use crate::lint::LintSeverity;
use crate::schema::{CardBlueprint, DesignPack, DesignWorkbenchError};

/// Mana-curve distribution across non-land cards using integer arithmetic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaCurveStats {
    /// Card count grouped by mana value (`MV -> count`).
    pub curve_counts: BTreeMap<u32, u32>,
    /// Total non-land cards included in curve calculations.
    pub total_nonland_cards: u32,
    /// Average mana value scaled by 100 (`total_mv * 100 / total_nonland_cards`).
    pub avg_mana_value_x100: u32,
}

/// WUBRG color-pie balance summary using basis points (`0..=10_000`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorPieStats {
    /// Count of cards containing each color code (`W`, `U`, `B`, `R`, `G`).
    pub counts: BTreeMap<String, u32>,
    /// Share of each color across total color appearances, in basis points (`0..=10_000`).
    pub shares_bps: BTreeMap<String, u32>,
    /// Cards with empty (colorless) identity.
    pub colorless_count: u32,
    /// Cards with 2 or more colors in their identity.
    pub multicolor_count: u32,
    /// Deterministic color-pie imbalance warnings.
    pub imbalance_warnings: Vec<String>,
}

/// Rarity distribution summary using basis points (`0..=10_000`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RarityStats {
    /// Card count per rarity tier (`common`, `uncommon`, `rare`, `mythic`).
    pub counts: BTreeMap<String, u32>,
    /// Share per rarity tier in basis points (`0..=10_000`).
    pub shares_bps: BTreeMap<String, u32>,
}

/// Creature power/toughness budget anomaly detected by integer heuristics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerBudgetAnomaly {
    /// Offending card identifier.
    pub card_id: String,
    /// Offending card display name.
    pub card_name: String,
    /// Card mana value.
    pub mana_value: u32,
    /// Printed power.
    pub power: i32,
    /// Printed toughness.
    pub toughness: i32,
    /// Combined `power + toughness + keyword_bonus`.
    pub effective_stat_load: i32,
    /// Maximum expected stat load for this mana value and rarity.
    pub max_expected_stat_load: i32,
    /// Added load from high-impact keywords.
    pub keyword_bonus: i32,
    /// Finding severity (`Error` when grossly over-budget, `Warning` when pushed).
    pub severity: LintSeverity,
    /// Human-readable reason.
    pub reason: String,
}

/// Complete deterministic balance report emitted for one or more [`DesignPack`]s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignBalanceReport {
    /// Sorted list of analyzed pack IDs.
    pub pack_ids: Vec<String>,
    /// Total number of card blueprints analyzed.
    pub total_cards: usize,
    /// Total number of precon manifests analyzed.
    pub total_precons: usize,
    /// Total number of boss encounters analyzed.
    pub total_encounters: usize,
    /// Total number of Roguelike relics/equations analyzed.
    pub total_relics: usize,
    /// Non-land mana curve statistics.
    pub mana_curve: ManaCurveStats,
    /// Color-pie share and imbalance summary.
    pub color_pie: ColorPieStats,
    /// Rarity distribution summary.
    pub rarity_distribution: RarityStats,
    /// Detected creature stat-budget anomalies.
    pub power_budget_anomalies: Vec<PowerBudgetAnomaly>,
    /// Deterministic FNV-1a hash of the canonical report summary.
    pub determinism_hash: u64,
}

impl DesignBalanceReport {
    /// Serializes this report to deterministic pretty-printed JSON.
    pub fn to_json_pretty(&self) -> Result<String, DesignWorkbenchError> {
        serde_json::to_string_pretty(self).map_err(|e| DesignWorkbenchError::Json(e.to_string()))
    }

    /// Renders a concise deterministic Markdown balance summary.
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut lines = Vec::new();
        lines.push("# Design Balance Report".to_owned());
        lines.push(String::new());
        lines.push(format!("- **Packs**: {}", self.pack_ids.join(", ")));
        lines.push(format!(
            "- **Totals**: {} cards, {} precons, {} encounters, {} relics",
            self.total_cards, self.total_precons, self.total_encounters, self.total_relics
        ));
        lines.push(format!(
            "- **Avg Non-Land MV**: {}.{:02} ({} non-land cards)",
            self.mana_curve.avg_mana_value_x100 / 100,
            self.mana_curve.avg_mana_value_x100 % 100,
            self.mana_curve.total_nonland_cards
        ));
        lines.push(format!(
            "- **Determinism Hash**: `{:016x}`",
            self.determinism_hash
        ));
        lines.push(String::new());
        lines.push("## Mana Curve".to_owned());
        lines.push(String::new());
        lines.push("| MV | Count |".to_owned());
        lines.push("| ---: | ---: |".to_owned());
        for (mv, count) in &self.mana_curve.curve_counts {
            lines.push(format!("| {mv} | {count} |"));
        }
        lines.push(String::new());
        lines.push("## Color Pie".to_owned());
        lines.push(String::new());
        lines.push("| Color | Count | Share (%) |".to_owned());
        lines.push("| --- | ---: | ---: |".to_owned());
        for code in ["W", "U", "B", "R", "G"] {
            let count = self.color_pie.counts.get(code).copied().unwrap_or(0);
            let bps = self.color_pie.shares_bps.get(code).copied().unwrap_or(0);
            lines.push(format!(
                "| {code} | {count} | {}.{:02}% |",
                bps / 100,
                bps % 100
            ));
        }
        lines.push(format!(
            "\nColorless: {} | Multicolor: {}",
            self.color_pie.colorless_count, self.color_pie.multicolor_count
        ));
        if !self.color_pie.imbalance_warnings.is_empty() {
            lines.push(String::new());
            for warn in &self.color_pie.imbalance_warnings {
                lines.push(format!("- Warning: {warn}"));
            }
        }
        lines.push(String::new());
        lines.push("## Rarity Distribution".to_owned());
        lines.push(String::new());
        lines.push("| Rarity | Count | Share (%) |".to_owned());
        lines.push("| --- | ---: | ---: |".to_owned());
        for key in ["common", "uncommon", "rare", "mythic"] {
            let count = self
                .rarity_distribution
                .counts
                .get(key)
                .copied()
                .unwrap_or(0);
            let bps = self
                .rarity_distribution
                .shares_bps
                .get(key)
                .copied()
                .unwrap_or(0);
            lines.push(format!(
                "| {key} | {count} | {}.{:02}% |",
                bps / 100,
                bps % 100
            ));
        }
        if !self.power_budget_anomalies.is_empty() {
            lines.push(String::new());
            lines.push("## Power-Budget Anomalies".to_owned());
            lines.push(String::new());
            for anomaly in &self.power_budget_anomalies {
                lines.push(format!(
                    "- [{:?}] `{}` ({}): {}/{} at MV {} (load {} > max {}) - {}",
                    anomaly.severity,
                    anomaly.card_name,
                    anomaly.card_id,
                    anomaly.power,
                    anomaly.toughness,
                    anomaly.mana_value,
                    anomaly.effective_stat_load,
                    anomaly.max_expected_stat_load,
                    anomaly.reason
                ));
            }
        }
        lines.join("\n")
    }
}

/// Canonical 64-bit FNV-1a digest re-exported from `ef-core`.
pub use ef_core::digest::fnv1a_64;

fn rarity_key(rarity: CardRarity) -> &'static str {
    match rarity {
        CardRarity::Common => "common",
        CardRarity::Uncommon => "uncommon",
        CardRarity::Rare => "rare",
        CardRarity::Mythic => "mythic",
    }
}

fn rarity_stat_allowance(rarity: CardRarity) -> i32 {
    match rarity {
        CardRarity::Common => 3,
        CardRarity::Uncommon => 4,
        CardRarity::Rare => 5,
        CardRarity::Mythic => 6,
    }
}

fn keyword_stat_bonus(keywords: &[String]) -> i32 {
    let mut bonus = 0i32;
    for kw in keywords {
        let lower = kw.trim().to_ascii_lowercase();
        let weight = match lower.as_str() {
            "flying" | "haste" | "deathtouch" | "lifelink" | "vigilance" | "trample"
            | "hexproof" => 1,
            "double strike" | "indestructible" => 2,
            _ => 0,
        };
        bonus = bonus.saturating_add(weight);
    }
    bonus
}

/// Evaluates a single creature card for power/toughness budget anomalies.
#[must_use]
pub fn check_power_budget(card: &CardBlueprint) -> Option<PowerBudgetAnomaly> {
    if !card.is_creature() {
        return None;
    }
    let power = card.power?;
    let toughness = card.toughness?;
    let mv = card.mana_value();

    if power < 0 || toughness <= 0 {
        return Some(PowerBudgetAnomaly {
            card_id: card.card_id.as_str().to_owned(),
            card_name: card.name.clone(),
            mana_value: mv,
            power,
            toughness,
            effective_stat_load: power.saturating_add(toughness),
            max_expected_stat_load: 0,
            keyword_bonus: 0,
            severity: LintSeverity::Error,
            reason: "creature has negative power or non-positive printed toughness".to_owned(),
        });
    }

    let kw_bonus = keyword_stat_bonus(&card.keywords);
    let effective_load = power.saturating_add(toughness).saturating_add(kw_bonus);
    let mv_i32 = i32::try_from(mv).unwrap_or(i32::MAX / 4);
    let max_expected = mv_i32
        .saturating_mul(2)
        .saturating_add(rarity_stat_allowance(card.rarity));

    if effective_load > max_expected.saturating_add(2) {
        Some(PowerBudgetAnomaly {
            card_id: card.card_id.as_str().to_owned(),
            card_name: card.name.clone(),
            mana_value: mv,
            power,
            toughness,
            effective_stat_load: effective_load,
            max_expected_stat_load: max_expected,
            keyword_bonus: kw_bonus,
            severity: LintSeverity::Error,
            reason: format!(
                "severely over-budget stats ({power}/{toughness} + {kw_bonus} keyword load at MV {mv})"
            ),
        })
    } else if effective_load > max_expected {
        Some(PowerBudgetAnomaly {
            card_id: card.card_id.as_str().to_owned(),
            card_name: card.name.clone(),
            mana_value: mv,
            power,
            toughness,
            effective_stat_load: effective_load,
            max_expected_stat_load: max_expected,
            keyword_bonus: kw_bonus,
            severity: LintSeverity::Warning,
            reason: format!(
                "pushed above curve stats ({power}/{toughness} + {kw_bonus} keyword load at MV {mv})"
            ),
        })
    } else {
        None
    }
}

/// Computes a deterministic integer-only [`DesignBalanceReport`] across `packs`.
#[must_use]
pub fn analyze_balance(packs: &[DesignPack]) -> DesignBalanceReport {
    let mut pack_ids: Vec<String> = packs.iter().map(|p| p.header.pack_id.clone()).collect();
    pack_ids.sort();

    let mut curve_counts: BTreeMap<u32, u32> = BTreeMap::new();
    let mut total_nonland_cards = 0u32;
    let mut total_mv = 0u64;

    let mut color_counts: BTreeMap<String, u32> = BTreeMap::new();
    for c in Color::ALL {
        color_counts.insert(c.code().to_string(), 0);
    }
    let mut total_color_hits = 0u64;
    let mut colorless_count = 0u32;
    let mut multicolor_count = 0u32;

    let mut rarity_counts: BTreeMap<String, u32> = BTreeMap::new();
    for key in ["common", "uncommon", "rare", "mythic"] {
        rarity_counts.insert(key.to_owned(), 0);
    }

    let mut total_cards = 0usize;
    let mut total_precons = 0usize;
    let mut total_encounters = 0usize;
    let mut total_relics = 0usize;
    let mut power_budget_anomalies = Vec::new();

    for pack in packs {
        total_cards = total_cards.saturating_add(pack.cards.len());
        total_precons = total_precons.saturating_add(pack.precons.len());
        total_encounters = total_encounters.saturating_add(pack.encounters.len());
        total_relics = total_relics.saturating_add(pack.relics.len());

        for card in &pack.cards {
            if !card.is_land() {
                let mv = card.mana_value();
                let bucket = curve_counts.entry(mv).or_insert(0);
                *bucket = bucket.saturating_add(1);
                total_nonland_cards = total_nonland_cards.saturating_add(1);
                total_mv = total_mv.saturating_add(u64::from(mv));
            }

            let cid = card.color_identity;
            if cid.is_empty() {
                colorless_count = colorless_count.saturating_add(1);
            } else {
                let mut colors_in_card = 0u32;
                for c in cid.colors() {
                    let count = color_counts.entry(c.code().to_string()).or_insert(0);
                    *count = count.saturating_add(1);
                    total_color_hits = total_color_hits.saturating_add(1);
                    colors_in_card = colors_in_card.saturating_add(1);
                }
                if colors_in_card >= 2 {
                    multicolor_count = multicolor_count.saturating_add(1);
                }
            }

            let rarity_count = rarity_counts
                .entry(rarity_key(card.rarity).to_owned())
                .or_insert(0);
            *rarity_count = rarity_count.saturating_add(1);

            if let Some(anomaly) = check_power_budget(card) {
                power_budget_anomalies.push(anomaly);
            }
        }
    }

    // Keep anomalies deterministically ordered by card_id.
    power_budget_anomalies.sort_by(|a, b| a.card_id.cmp(&b.card_id));

    let avg_mana_value_x100 = if total_nonland_cards == 0 {
        0
    } else {
        u32::try_from(
            total_mv
                .saturating_mul(100)
                .checked_div(u64::from(total_nonland_cards))
                .unwrap_or(0),
        )
        .unwrap_or(u32::MAX)
    };

    let mut color_shares_bps = BTreeMap::new();
    let mut imbalance_warnings = Vec::new();
    for c in Color::ALL {
        let code = c.code().to_string();
        let count = color_counts.get(&code).copied().unwrap_or(0);
        let share_bps = if total_color_hits == 0 {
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
        if total_color_hits >= 10 && share_bps > 4_500 {
            imbalance_warnings.push(format!(
                "color {code} exceeds 45% share ({}.{:02}%)",
                share_bps / 100,
                share_bps % 100
            ));
        }
        if total_color_hits >= 15 && count == 0 {
            imbalance_warnings.push(format!("color {code} is missing from color pie"));
        }
        color_shares_bps.insert(code, share_bps);
    }

    let mut rarity_shares_bps = BTreeMap::new();
    let total_cards_u64 = u64::try_from(total_cards).unwrap_or(0);
    for key in ["common", "uncommon", "rare", "mythic"] {
        let count = rarity_counts.get(key).copied().unwrap_or(0);
        let share_bps = if total_cards_u64 == 0 {
            0
        } else {
            u32::try_from(
                u64::from(count)
                    .saturating_mul(10_000)
                    .checked_div(total_cards_u64)
                    .unwrap_or(0),
            )
            .unwrap_or(10_000)
        };
        rarity_shares_bps.insert(key.to_owned(), share_bps);
    }

    let mut hash_buf = String::new();
    hash_buf.push_str(&pack_ids.join(","));
    hash_buf.push('|');
    hash_buf.push_str(&format!(
        "{total_cards}:{total_precons}:{total_encounters}:{total_relics}:{avg_mana_value_x100}"
    ));
    for (mv, count) in &curve_counts {
        hash_buf.push_str(&format!("|{mv}={count}"));
    }
    for (code, bps) in &color_shares_bps {
        hash_buf.push_str(&format!("|{code}:{bps}"));
    }
    for (key, bps) in &rarity_shares_bps {
        hash_buf.push_str(&format!("|{key}:{bps}"));
    }
    for anomaly in &power_budget_anomalies {
        hash_buf.push_str(&format!(
            "|!{}:{}",
            anomaly.card_id, anomaly.effective_stat_load
        ));
    }

    DesignBalanceReport {
        pack_ids,
        total_cards,
        total_precons,
        total_encounters,
        total_relics,
        mana_curve: ManaCurveStats {
            curve_counts,
            total_nonland_cards,
            avg_mana_value_x100,
        },
        color_pie: ColorPieStats {
            counts: color_counts,
            shares_bps: color_shares_bps,
            colorless_count,
            multicolor_count,
            imbalance_warnings,
        },
        rarity_distribution: RarityStats {
            counts: rarity_counts,
            shares_bps: rarity_shares_bps,
        },
        power_budget_anomalies,
        determinism_hash: fnv1a_64(hash_buf.as_bytes()),
    }
}
