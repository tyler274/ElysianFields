//! Core report, diff, pillar-audit, mana-balance, and recommendation types.

use std::borrow::Cow;
use std::fmt::{self, Write as _};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Normalizes typographic Unicode glyphs to clean ASCII so rendered Markdown
/// never emits tofu boxes under Bevy's default embedded font.
fn ascii_safe_text(text: &str) -> Cow<'_, str> {
    if text.is_ascii() {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            c if c.is_ascii() => out.push(c),
            '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' => out.push('\''),
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' => out.push('"'),
            '\u{2013}' | '\u{2014}' | '\u{2015}' | '\u{2212}' => out.push('-'),
            '\u{00B7}' | '\u{2022}' | '\u{2027}' => out.push('|'),
            '\u{00D7}' => out.push('x'),
            '\u{2192}' => out.push_str("->"),
            '\u{2190}' => out.push_str("<-"),
            '\u{2026}' => out.push_str("..."),
            '\u{00A0}' => out.push(' '),
            _ => out.push('?'),
        }
    }
    Cow::Owned(out)
}

/// Errors emitted by deck upgrade advisor helpers.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AdvisorError {
    /// Raw decklist import failed before diffing or auditing.
    #[error("decklist import failed: {0}")]
    Import(#[from] ef_decklist_import::ImportError),
    /// Serialization to JSON failed.
    #[error("json serialization failed: {0}")]
    Json(String),
}

/// Severity classification for deck ratio and mana-base findings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Optional tuning hint or mild excess/shortfall.
    Suggestion,
    /// Noticeable structural weakness worth fixing before tournament or pod play.
    Warning,
    /// Severe structural flaw (e.g., far too few lands, zero board wipes, missing color sources).
    Critical,
}

impl Severity {
    /// Lowercase machine label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Suggestion => "suggestion",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }

    /// Title-cased display label for Markdown reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Suggestion => "Suggestion",
            Self::Warning => "Warning",
            Self::Critical => "Critical",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Target range for a Commander deckbuilding pillar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PillarTargetBand {
    /// Inclusive lower bound of the recommended range.
    pub target_min: u32,
    /// Inclusive upper bound of the recommended range.
    pub target_max: u32,
}

/// Core Commander deckbuilding role pillar audited against proven templates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeckPillar {
    /// Mana-producing lands (including basics, duals, fetches, and utility lands).
    Lands,
    /// Mana rocks, mana dorks, rituals, and land-ramp spells.
    Ramp,
    /// Card draw and repeatable card-advantage engines.
    CardDraw,
    /// Targeted spot removal and single-permanent bounce/exile.
    SingleTargetRemoval,
    /// Mass removal, sweepers, and overloaded bounce resets.
    BoardWipes,
    /// Counterspells, redirects, shroud/hexproof gear, and mass-protection spells.
    ProtectionOrCounter,
    /// High-impact finishers, overrun/extra-turn/alternate-win cards, and heavy threats.
    WinconsOrFinishers,
}

impl DeckPillar {
    /// Canonical audit ordering across all 7 Commander pillars.
    pub const ALL: &'static [Self] = &[
        Self::Lands,
        Self::Ramp,
        Self::CardDraw,
        Self::SingleTargetRemoval,
        Self::BoardWipes,
        Self::ProtectionOrCounter,
        Self::WinconsOrFinishers,
    ];

    /// Stable snake_case identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lands => "lands",
            Self::Ramp => "ramp",
            Self::CardDraw => "card_draw",
            Self::SingleTargetRemoval => "single_target_removal",
            Self::BoardWipes => "board_wipes",
            Self::ProtectionOrCounter => "protection_or_counter",
            Self::WinconsOrFinishers => "wincons_or_finishers",
        }
    }

    /// Human-readable pillar title.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Lands => "Lands",
            Self::Ramp => "Ramp",
            Self::CardDraw => "Card Draw",
            Self::SingleTargetRemoval => "Single-Target Removal",
            Self::BoardWipes => "Board Wipes",
            Self::ProtectionOrCounter => "Protection / Counter",
            Self::WinconsOrFinishers => "Wincons / Finishers",
        }
    }

    /// Proven 100-card Commander template target band for this pillar.
    #[must_use]
    pub const fn target_band(self) -> PillarTargetBand {
        match self {
            Self::Lands => PillarTargetBand {
                target_min: 35,
                target_max: 39,
            },
            Self::Ramp => PillarTargetBand {
                target_min: 10,
                target_max: 14,
            },
            Self::CardDraw => PillarTargetBand {
                target_min: 10,
                target_max: 14,
            },
            Self::SingleTargetRemoval => PillarTargetBand {
                target_min: 8,
                target_max: 12,
            },
            Self::BoardWipes => PillarTargetBand {
                target_min: 2,
                target_max: 4,
            },
            Self::ProtectionOrCounter => PillarTargetBand {
                target_min: 3,
                target_max: 6,
            },
            Self::WinconsOrFinishers => PillarTargetBand {
                target_min: 2,
                target_max: 5,
            },
        }
    }
}

impl fmt::Display for DeckPillar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Finding emitted when a pillar falls outside its recommended Commander target band.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatioFinding {
    /// Pillar triggering this finding.
    pub pillar: DeckPillar,
    /// Finding severity.
    pub severity: Severity,
    /// Machine-readable diagnostic code.
    pub code: String,
    /// Actionable human-readable explanation.
    pub message: String,
}

/// Per-pillar count and comparison against its recommended band.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PillarAudit {
    /// Audited pillar.
    pub pillar: DeckPillar,
    /// Physical card copies counted across commanders and mainboard.
    pub count: u32,
    /// Inclusive lower bound of the target band.
    pub target_min: u32,
    /// Inclusive upper bound of the target band.
    pub target_max: u32,
    /// Offset from the band (`< 0` shortfall, `> 0` excess, `0` in band).
    pub delta_from_band: i32,
    /// Sorted list of card names contributing to this pillar.
    pub cards: Vec<String>,
    /// Optional shortfall or excess finding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finding: Option<RatioFinding>,
}

/// Color-identity-legal, banlist-safe upgrade card suggestion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpgradeRecommendation {
    /// Deficient pillar this card reinforces.
    pub pillar: DeckPillar,
    /// Canonical printed card name from the offline catalog.
    pub card_name: String,
    /// Card mana value.
    pub mana_value: u32,
    /// Card color identity code (e.g., `"C"`, `"W"`, `"WU"`).
    pub color_identity: String,
    /// Full printed type line.
    pub type_line: String,
    /// Priority inherited from the pillar's shortfall severity.
    pub priority: Severity,
    /// Short explanation of why this upgrade fits.
    pub reason: String,
}

/// Full Commander ratio audit report and legal staple upgrade recommendations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatioAuditReport {
    /// Deck title (or `"Unnamed Deck"` when absent).
    pub deck_name: String,
    /// Canonical commander names detected in the decklist.
    pub commander_names: Vec<String>,
    /// Combined commander color identity code (`"C"` for colorless).
    pub color_identity: String,
    /// Total playable cards (`commanders + mainboard`).
    pub total_cards: u32,
    /// Sorted names of decklist entries not found in the offline catalog.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unresolved_cards: Vec<String>,
    /// Audit rows for every Commander deckbuilding pillar.
    pub pillars: Vec<PillarAudit>,
    /// Flattened shortfall/excess findings sorted by severity (Critical first).
    pub findings: Vec<RatioFinding>,
    /// Color-identity-legal and banlist-safe upgrade suggestions for deficient pillars.
    pub recommendations: Vec<UpgradeRecommendation>,
    /// Deterministic 64-bit FNV-1a digest of this report.
    pub digest: u64,
}

impl RatioAuditReport {
    /// Renders a concise Markdown summary of pillar counts, findings, and recommendations.
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "## Commander Ratio Audit: {}",
            ascii_safe_text(&self.deck_name)
        );
        let _ = writeln!(
            out,
            "- Color Identity: `{}` | Total Cards: `{}` | Findings: `{}`",
            ascii_safe_text(&self.color_identity),
            self.total_cards,
            self.findings.len()
        );
        if !self.commander_names.is_empty() {
            let commanders = self
                .commander_names
                .iter()
                .map(|name| ascii_safe_text(name).into_owned())
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(out, "- Commander(s): {commanders}");
        }
        out.push_str("\n| Pillar | Count | Target | Delta | Status |\n");
        out.push_str("| --- | ---: | :---: | ---: | --- |\n");
        for row in &self.pillars {
            let status = row.finding.as_ref().map_or("OK", |f| f.severity.label());
            let _ = writeln!(
                out,
                "| {} | {} | {}-{} | {:+} | {} |",
                row.pillar.label(),
                row.count,
                row.target_min,
                row.target_max,
                row.delta_from_band,
                status
            );
        }
        if !self.recommendations.is_empty() {
            out.push_str("\n### Legal Upgrade Recommendations\n");
            for rec in &self.recommendations {
                let _ = writeln!(
                    out,
                    "- **[{} / {}]** {} (MV {}, ID `{}`) - {}",
                    rec.priority.label(),
                    rec.pillar.label(),
                    ascii_safe_text(&rec.card_name),
                    rec.mana_value,
                    ascii_safe_text(&rec.color_identity),
                    ascii_safe_text(&rec.reason)
                );
            }
        }
        out
    }

    /// Serializes this report as pretty-printed JSON.
    ///
    /// # Errors
    ///
    /// Returns [`AdvisorError::Json`] if serialization fails.
    pub fn to_json_pretty(&self) -> Result<String, AdvisorError> {
        serde_json::to_string_pretty(self).map_err(|e| AdvisorError::Json(e.to_string()))
    }
}

/// Per-color mana pip demand vs. mana source supply in basis points (`0..=10_000`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorBalanceEntry {
    /// Single-letter WUBRG color code (`"W"`, `"U"`, `"B"`, `"R"`, `"G"`).
    pub color: String,
    /// Whether this color belongs to the deck's commander color identity.
    pub in_color_identity: bool,
    /// Total colored mana pips across non-land spells.
    pub spell_pips: u32,
    /// Spell pip share in basis points (`10_000` = 100%).
    pub pip_share_bps: u32,
    /// Total mana sources producing this color (lands + rocks + dorks).
    pub mana_sources: u32,
    /// Land sources producing this color.
    pub land_sources: u32,
    /// Non-land mana sources (rocks/dorks) producing this color.
    pub nonland_sources: u32,
    /// Mana source share in basis points (`10_000` = 100%).
    pub source_share_bps: u32,
    /// Signed skew: `source_share_bps - pip_share_bps` (`< 0` means under-supported).
    pub delta_bps: i32,
    /// Finding severity when this color is skewed, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub severity: Option<Severity>,
}

/// Finding emitted for skewed mana-base color balance or missing color sources.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaBaseFinding {
    /// Affected color code (`"W"`, `"U"`, `"B"`, `"R"`, `"G"`, or `"C"` for utility ratio).
    pub color: String,
    /// Finding severity.
    pub severity: Severity,
    /// Machine-readable diagnostic code.
    pub code: String,
    /// Signed basis-point skew (`source_share_bps - pip_share_bps`).
    pub delta_bps: i32,
    /// Human-readable explanation.
    pub message: String,
}

/// Full mana-base color balance audit comparing spell pip demand against land/rock supply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaBaseAuditReport {
    /// Deck title.
    pub deck_name: String,
    /// Combined commander color identity code.
    pub color_identity: String,
    /// Sum of colored pips across all non-land spells.
    pub total_colored_pips: u32,
    /// Sum of colored mana-source slots across lands, rocks, and dorks.
    pub total_colored_source_slots: u32,
    /// Total land cards in `commanders + mainboard`.
    pub land_count: u32,
    /// Total non-land mana rocks / mana dorks producing mana.
    pub mana_rock_and_dork_count: u32,
    /// Lands that produce only colorless mana (no WUBRG color).
    pub colorless_only_lands: u32,
    /// W/U/B/R/G balance breakdown in canonical order.
    pub balances: Vec<ColorBalanceEntry>,
    /// Skew findings sorted by severity (Critical first).
    pub findings: Vec<ManaBaseFinding>,
    /// Deterministic 64-bit FNV-1a digest of this report.
    pub digest: u64,
}

impl ManaBaseAuditReport {
    /// Renders a Markdown table summarizing pip share vs. source share for W/U/B/R/G.
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "## Mana-Base Balance Audit: {}",
            ascii_safe_text(&self.deck_name)
        );
        let _ = writeln!(
            out,
            "- Color Identity: `{}` | Lands: `{}` | Rocks/Dorks: `{}` | Colorless-Only Lands: `{}`",
            ascii_safe_text(&self.color_identity),
            self.land_count,
            self.mana_rock_and_dork_count,
            self.colorless_only_lands
        );
        out.push_str(
            "\n| Color | Pips | Pip Share | Sources | Source Share | Delta (bps) | Status |\n",
        );
        out.push_str("| :---: | ---: | ---: | ---: | ---: | ---: | --- |\n");
        for row in &self.balances {
            if !row.in_color_identity && row.spell_pips == 0 && row.mana_sources == 0 {
                continue;
            }
            let status = row.severity.map_or("OK", Severity::label);
            let _ = writeln!(
                out,
                "| {} | {} | {}.{:02}% | {} | {}.{:02}% | {:+} | {} |",
                ascii_safe_text(&row.color),
                row.spell_pips,
                row.pip_share_bps / 100,
                row.pip_share_bps % 100,
                row.mana_sources,
                row.source_share_bps / 100,
                row.source_share_bps % 100,
                row.delta_bps,
                status
            );
        }
        if !self.findings.is_empty() {
            out.push_str("\n### Mana-Base Findings\n");
            for f in &self.findings {
                let _ = writeln!(
                    out,
                    "- **[{}]** `{}` - {}",
                    f.severity.label(),
                    ascii_safe_text(&f.color),
                    ascii_safe_text(&f.message)
                );
            }
        }
        out
    }

    /// Serializes this report as pretty-printed JSON.
    ///
    /// # Errors
    ///
    /// Returns [`AdvisorError::Json`] if serialization fails.
    pub fn to_json_pretty(&self) -> Result<String, AdvisorError> {
        serde_json::to_string_pretty(self).map_err(|e| AdvisorError::Json(e.to_string()))
    }
}

/// Added or removed card entry in a [`DeckDiff`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardDiffEntry {
    /// Display name of the card.
    pub name: String,
    /// Deck section (`"commander"`, `"companion"`, `"mainboard"`, `"sideboard"`, `"maybeboard"`).
    pub section: String,
    /// Copies added or removed.
    pub quantity: u32,
    /// Known mana value from the offline catalog, when resolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana_value: Option<u32>,
}

/// Quantity adjustment for a card present in both revisions of the same section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuantityChangeEntry {
    /// Display name of the card.
    pub name: String,
    /// Deck section name.
    pub section: String,
    /// Previous copy count.
    pub old_quantity: u32,
    /// Updated copy count.
    pub new_quantity: u32,
    /// Signed copy delta (`new_quantity - old_quantity`).
    pub delta: i32,
}

/// Color identity shift between two deck revisions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorIdentityDelta {
    /// Previous color identity code (`"C"` for colorless).
    pub old_identity: String,
    /// Updated color identity code.
    pub new_identity: String,
    /// Newly added WUBRG color codes in canonical order.
    pub added_colors: Vec<String>,
    /// Removed WUBRG color codes in canonical order.
    pub removed_colors: Vec<String>,
}

/// Deterministic revision diff comparing an old decklist against a new decklist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckDiff {
    /// Previous deck name.
    pub old_deck_name: String,
    /// Updated deck name.
    pub new_deck_name: String,
    /// Newly added cards sorted by `(section, name)`.
    pub added: Vec<CardDiffEntry>,
    /// Removed cards sorted by `(section, name)`.
    pub removed: Vec<CardDiffEntry>,
    /// Cards whose copy count changed within the same section.
    pub quantity_changed: Vec<QuantityChangeEntry>,
    /// Whether the commander slot(s) changed.
    pub commander_changed: bool,
    /// Previous sorted commander display names.
    pub old_commanders: Vec<String>,
    /// Updated sorted commander display names.
    pub new_commanders: Vec<String>,
    /// Previous total playable cards (`commanders + mainboard`).
    pub old_total_cards: u32,
    /// Updated total playable cards (`commanders + mainboard`).
    pub new_total_cards: u32,
    /// Previous land count (`commanders + mainboard`).
    pub old_land_count: u32,
    /// Updated land count (`commanders + mainboard`).
    pub new_land_count: u32,
    /// Signed land count delta (`new_land_count - old_land_count`).
    pub land_count_delta: i32,
    /// Previous average non-land mana value scaled by 100 (e.g., `275` = `2.75`).
    pub old_avg_mv_x100: u32,
    /// Updated average non-land mana value scaled by 100.
    pub new_avg_mv_x100: u32,
    /// Signed average non-land mana value delta scaled by 100.
    pub avg_mv_delta_x100: i32,
    /// Commander color identity transition.
    pub color_identity_delta: ColorIdentityDelta,
    /// Deterministic 64-bit FNV-1a digest over the canonical diff payload.
    pub digest: u64,
}

impl DeckDiff {
    /// Returns `true` when there are zero card, quantity, or commander changes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.added.is_empty()
            && self.removed.is_empty()
            && self.quantity_changed.is_empty()
            && !self.commander_changed
    }

    /// Formats a human-readable Markdown changelog for patch notes, PRs, or UI panes.
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "# Deck Changelog: {} -> {}",
            ascii_safe_text(&self.old_deck_name),
            ascii_safe_text(&self.new_deck_name)
        );
        let _ = writeln!(
            out,
            "- **Total Cards**: {} -> {} ({:+})",
            self.old_total_cards,
            self.new_total_cards,
            i64::from(self.new_total_cards) - i64::from(self.old_total_cards)
        );
        let _ = writeln!(
            out,
            "- **Lands**: {} -> {} ({:+})",
            self.old_land_count, self.new_land_count, self.land_count_delta
        );
        let _ = writeln!(
            out,
            "- **Avg MV (non-land)**: {}.{:02} -> {}.{:02} ({:+}x100)",
            self.old_avg_mv_x100 / 100,
            self.old_avg_mv_x100 % 100,
            self.new_avg_mv_x100 / 100,
            self.new_avg_mv_x100 % 100,
            self.avg_mv_delta_x100
        );
        let _ = writeln!(
            out,
            "- **Color Identity**: `{}` -> `{}` (added: [{}], removed: [{}])",
            ascii_safe_text(&self.color_identity_delta.old_identity),
            ascii_safe_text(&self.color_identity_delta.new_identity),
            self.color_identity_delta.added_colors.join(", "),
            self.color_identity_delta.removed_colors.join(", ")
        );
        let _ = writeln!(
            out,
            "- **Commander Changed**: {}",
            if self.commander_changed { "yes" } else { "no" }
        );
        if self.commander_changed {
            let _ = writeln!(
                out,
                "  - Old: {}",
                if self.old_commanders.is_empty() {
                    "(none)".to_owned()
                } else {
                    self.old_commanders
                        .iter()
                        .map(|name| ascii_safe_text(name).into_owned())
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            );
            let _ = writeln!(
                out,
                "  - New: {}",
                if self.new_commanders.is_empty() {
                    "(none)".to_owned()
                } else {
                    self.new_commanders
                        .iter()
                        .map(|name| ascii_safe_text(name).into_owned())
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            );
        }

        if self.is_empty() {
            out.push_str("\nNo card changes detected.\n");
            return out;
        }

        if !self.added.is_empty() {
            let _ = writeln!(out, "\n## Added ({})", self.added.len());
            for entry in &self.added {
                let mv_label = entry
                    .mana_value
                    .map_or_else(String::new, |mv| format!(" [MV {mv}]"));
                let _ = writeln!(
                    out,
                    "- `+{} {}` ({}){}",
                    entry.quantity,
                    ascii_safe_text(&entry.name),
                    ascii_safe_text(&entry.section),
                    mv_label
                );
            }
        }
        if !self.removed.is_empty() {
            let _ = writeln!(out, "\n## Removed ({})", self.removed.len());
            for entry in &self.removed {
                let mv_label = entry
                    .mana_value
                    .map_or_else(String::new, |mv| format!(" [MV {mv}]"));
                let _ = writeln!(
                    out,
                    "- `-{} {}` ({}){}",
                    entry.quantity,
                    ascii_safe_text(&entry.name),
                    ascii_safe_text(&entry.section),
                    mv_label
                );
            }
        }
        if !self.quantity_changed.is_empty() {
            let _ = writeln!(
                out,
                "\n## Quantity Changed ({})",
                self.quantity_changed.len()
            );
            for entry in &self.quantity_changed {
                let _ = writeln!(
                    out,
                    "- `{:+} {}` ({}: {} -> {})",
                    entry.delta,
                    ascii_safe_text(&entry.name),
                    ascii_safe_text(&entry.section),
                    entry.old_quantity,
                    entry.new_quantity
                );
            }
        }
        out
    }

    /// Serializes this diff as pretty-printed JSON.
    ///
    /// # Errors
    ///
    /// Returns [`AdvisorError::Json`] if serialization fails.
    pub fn to_json_pretty(&self) -> Result<String, AdvisorError> {
        serde_json::to_string_pretty(self).map_err(|e| AdvisorError::Json(e.to_string()))
    }
}

/// Combined ratio audit and mana-base color balance report for a single decklist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckUpgradeReport {
    /// Pillar-ratio audit and color-identity-safe staple suggestions.
    pub ratio_audit: RatioAuditReport,
    /// W/U/B/R/G pip share vs. mana-source share analysis.
    pub mana_base_audit: ManaBaseAuditReport,
    /// Deterministic 64-bit FNV-1a digest combining both reports.
    pub digest: u64,
}

impl DeckUpgradeReport {
    /// Renders both audits as a single Markdown report.
    #[must_use]
    pub fn to_markdown(&self) -> String {
        format!(
            "{}\n{}",
            self.ratio_audit.to_markdown(),
            self.mana_base_audit.to_markdown()
        )
    }

    /// Serializes this report as pretty-printed JSON.
    ///
    /// # Errors
    ///
    /// Returns [`AdvisorError::Json`] if serialization fails.
    pub fn to_json_pretty(&self) -> Result<String, AdvisorError> {
        serde_json::to_string_pretty(self).map_err(|e| AdvisorError::Json(e.to_string()))
    }
}

/// Combined revision diff plus before/after Commander advice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionAdviceReport {
    /// Diff from old revision to new revision.
    pub diff: DeckDiff,
    /// Full upgrade report for the updated revision.
    pub new_deck_advice: DeckUpgradeReport,
    /// Ratio finding count in the old revision.
    pub old_ratio_findings: usize,
    /// Ratio finding count in the updated revision.
    pub new_ratio_findings: usize,
    /// Mana-base finding count in the old revision.
    pub old_mana_findings: usize,
    /// Mana-base finding count in the updated revision.
    pub new_mana_findings: usize,
    /// Deterministic 64-bit FNV-1a digest over the combined report.
    pub digest: u64,
}

/// Compact summary returned by [`crate::showcase_deck_upgrade_advisor`] for CLI/MCP use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpgradeAdvisorShowcase {
    /// Number of cards in the offline catalog resolver.
    pub catalog_size: usize,
    /// Source v1 deck title.
    pub old_deck_name: String,
    /// Target v2 deck title.
    pub new_deck_name: String,
    /// Count of added card entries.
    pub added_count: usize,
    /// Count of removed card entries.
    pub removed_count: usize,
    /// Count of quantity-changed card entries.
    pub quantity_changed_count: usize,
    /// Whether the commander changed between v1 and v2.
    pub commander_changed: bool,
    /// Signed land count delta between v1 and v2.
    pub land_count_delta: i32,
    /// Signed average MV delta scaled by 100.
    pub avg_mv_delta_x100: i32,
    /// Newly added commander colors.
    pub color_identity_added: Vec<String>,
    /// Number of ratio shortfall/excess findings on the v2 deck.
    pub ratio_findings_count: usize,
    /// Number of legal upgrade recommendations emitted.
    pub recommendation_count: usize,
    /// Sample recommended card names.
    pub sample_recommendations: Vec<String>,
    /// Number of mana-base balance findings on the v2 deck.
    pub mana_findings_count: usize,
    /// Short Markdown changelog preview.
    pub markdown_preview: String,
    /// Deterministic 64-bit FNV-1a showcase digest.
    pub digest: u64,
}
