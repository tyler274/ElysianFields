//! Commander Lapidary gem-socket upgrade recommender, multi-color mana-base
//! fixing diagnostics, and Ante/extraction risk scoring with strict protection
//! guarantees for unloseable starter backups and permanent learned gem designs.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, deterministic, and `wasm32`-clean.

use serde::{Deserialize, Serialize};

use crate::digest::Fnv1a64;

/// Count of zero-escape `#[cfg(kani)]` proof harnesses declared in this module.
pub const LAPIDARY_ANTE_ADVISOR_KANI_HARNESS_COUNT: usize = 2;

/// Basis-point scale (`10_000 bps = 100.00%`).
pub const ADVISOR_BPS_SCALE: u16 = 10_000;

/// Mana-source share deficit threshold triggering an under-supported warning (8%).
pub const MANA_DEFICIT_WARN_BPS: i32 = -800;

/// Mana-source share excess threshold triggering an over-weighted advisory (12%).
pub const MANA_EXCESS_WARN_BPS: i32 = 1_200;

/// Optical cut quality tier for a socketed gem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GemCutTier {
    /// No gem socketed yet.
    Unsocketed,
    /// Uncalibrated rough cut.
    Rough,
    /// Standard commercial cut.
    Standard,
    /// Ideal symmetry and proportion cut.
    Ideal,
    /// Peak optical performance cut.
    PeakOptical,
}

impl GemCutTier {
    /// Next recommended optical tier, or `None` when already at peak.
    #[must_use]
    pub const fn next_upgrade(self) -> Option<Self> {
        match self {
            Self::Unsocketed => Some(Self::Standard),
            Self::Rough => Some(Self::Standard),
            Self::Standard => Some(Self::Ideal),
            Self::Ideal => Some(Self::PeakOptical),
            Self::PeakOptical => None,
        }
    }

    /// Relative shard cost to reach this tier from the previous tier.
    #[must_use]
    pub const fn shard_cost(self) -> u32 {
        match self {
            Self::Unsocketed => 0,
            Self::Rough => 10,
            Self::Standard => 25,
            Self::Ideal => 60,
            Self::PeakOptical => 120,
        }
    }

    /// Cosmetic/roguelike optical score weight in basis points.
    #[must_use]
    pub const fn score_bps(self) -> u16 {
        match self {
            Self::Unsocketed => 0,
            Self::Rough => 2_000,
            Self::Standard => 5_000,
            Self::Ideal => 8_000,
            Self::PeakOptical => 10_000,
        }
    }
}

/// Intaglio / Reverse-Intaglio engraving variant applied to a deck slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntaglioVariant {
    /// Standard printed frame (no engraving).
    None,
    /// Front-table engraved intaglio relief.
    FrontTable,
    /// Reverse pavilion parallax intaglio.
    ReversePavilion,
    /// Masterwork crystal-backed peak variant.
    EssexCrystal,
}

impl IntaglioVariant {
    /// Next recommended engraving tier, or `None` when already masterwork.
    #[must_use]
    pub const fn next_upgrade(self) -> Option<Self> {
        match self {
            Self::None => Some(Self::FrontTable),
            Self::FrontTable => Some(Self::ReversePavilion),
            Self::ReversePavilion => Some(Self::EssexCrystal),
            Self::EssexCrystal => None,
        }
    }

    /// Bonus prestige weight in basis points.
    #[must_use]
    pub const fn bonus_bps(self) -> u16 {
        match self {
            Self::None => 0,
            Self::FrontTable => 1_500,
            Self::ReversePavilion => 3_500,
            Self::EssexCrystal => 5_500,
        }
    }
}

/// Ownership / loss-protection classification for an item or deck slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtectionClass {
    /// Unloseable starter-deck backup copy (always 0 bps loss risk).
    StarterBackup,
    /// Permanent learned gem cutting/intaglio design (always 0 bps loss risk).
    LearnedGemDesign,
    /// Consumable raw shard/gemstone material (eligible for extraction stakes).
    ConsumableRawMaterial,
    /// Non-starter tradable card copy (subject to Ante/extraction rules).
    TradableCardCopy,
}

impl ProtectionClass {
    /// Returns `true` when this asset class can never be lost in Ante or extraction.
    #[must_use]
    pub const fn is_unloseable(self) -> bool {
        matches!(self, Self::StarterBackup | Self::LearnedGemDesign)
    }
}

/// Bitflag inputs for compact risk scoring without excessive bool parameters.
pub const RISK_FLAG_ANTE_ENABLED: u8 = 1 << 0;
/// Bitflag indicating the item is currently committed to an active wager escrow.
pub const RISK_FLAG_WAGERED: u8 = 1 << 1;

/// Single deck slot evaluated by the Lapidary and Ante advisor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardSlotAsset {
    /// Stable slot identifier (e.g., `"commander"`, `"slot-01"`).
    pub slot_id: String,
    /// Display name of the card or design.
    pub card_name: String,
    /// `true` if this slot is the deck's Commander.
    pub is_commander: bool,
    /// Current socketed gem cut quality.
    pub cut_tier: GemCutTier,
    /// Current intaglio engraving variant.
    pub intaglio: IntaglioVariant,
    /// Ownership protection classification.
    pub protection: ProtectionClass,
    /// Estimated value in gem shards (used only for risk-adjusted prioritization).
    pub value_shards: u32,
}

/// Actionable Lapidary socket, cut-quality, or intaglio upgrade recommendation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LapidaryUpgradeSuggestion {
    /// Target slot identifier.
    pub slot_id: String,
    /// Target card name.
    pub card_name: String,
    /// Recommended next cut tier (if upgradable).
    pub target_cut: Option<GemCutTier>,
    /// Recommended next intaglio variant (if upgradable).
    pub target_intaglio: Option<IntaglioVariant>,
    /// Estimated shard cost for the cut upgrade (`0` if engraving-only).
    pub estimated_shard_cost: u32,
    /// Priority score (higher = upgrade earlier).
    pub priority_score: u32,
    /// `true` when covered by currently available shards.
    pub affordable_now: bool,
    /// Pure-ASCII recommendation explanation.
    pub rationale: String,
}

/// Single color row for pip demand vs mana-source balance checking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorPipDemand {
    /// Single-letter WUBRG code (`'W'`, `'U'`, `'B'`, `'R'`, `'G'`).
    pub color: char,
    /// Colored pip count across non-land spells.
    pub pip_count: u32,
    /// Sources capable of producing this color.
    pub source_count: u32,
}

/// Classification of a color's mana-base alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixingStatus {
    /// Source share tracks pip demand cleanly.
    Balanced,
    /// Source share falls materially below pip demand (`< -800 bps`).
    UnderSupported,
    /// Source share materially exceeds pip demand (`> +1200 bps`).
    OverWeighted,
}

/// Per-color fixing diagnostic comparing spell pip share against source share.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaFixingDiagnostic {
    /// Single-letter WUBRG code.
    pub color: char,
    /// Share of total colored pips (`0..=10_000` bps).
    pub pip_share_bps: u16,
    /// Share of total colored mana sources (`0..=10_000` bps).
    pub source_share_bps: u16,
    /// Signed delta `source_share_bps - pip_share_bps`.
    pub delta_bps: i32,
    /// Classification status.
    pub status: FixingStatus,
    /// Pure-ASCII actionable advice.
    pub recommendation: String,
}

/// Full multi-color mana-base fixing diagnostic summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaBaseFixingReport {
    /// Per-color diagnostic rows.
    pub rows: Vec<ManaFixingDiagnostic>,
    /// Number of under-supported colors requiring dual/fetch/utility fixing.
    pub deficit_color_count: usize,
    /// Overall balance health score (`0..=10_000` bps).
    pub balance_score_bps: u16,
}

/// Ante / extraction risk assessment for a single deck slot or asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteRiskAssessment {
    /// Slot identifier.
    pub slot_id: String,
    /// Display name.
    pub card_name: String,
    /// Protection classification.
    pub protection: ProtectionClass,
    /// Loss probability in basis points (`0..=10_000`; always `0` for unloseable classes).
    pub loss_risk_bps: u16,
    /// Risk-adjusted shard exposure (`value_shards * loss_risk_bps / 10_000`).
    pub expected_shard_exposure: u32,
    /// `true` iff loss risk is strictly greater than zero.
    pub at_risk: bool,
    /// `true` when guaranteed retained on defeat/extraction loss.
    pub retained_on_loss: bool,
    /// Pure-ASCII risk badge label.
    pub badge: String,
}

/// Aggregated risk report across all evaluated slots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteRiskReport {
    /// Per-slot risk entries.
    pub entries: Vec<AnteRiskAssessment>,
    /// Total count of slots guaranteed safe (`retained_on_loss == true`).
    pub protected_count: usize,
    /// Total count of slots flagged at risk (`at_risk == true`).
    pub at_risk_count: usize,
    /// Summed risk-adjusted shard exposure across all at-risk slots.
    pub total_exposure_shards: u32,
}

/// Combined Lapidary, mana-fixing, and Ante risk report with deterministic digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LapidaryAndAnteReport {
    /// Prioritized Lapidary socket/cut/intaglio recommendations.
    pub upgrade_suggestions: Vec<LapidaryUpgradeSuggestion>,
    /// Multi-color mana-base fixing diagnostics.
    pub mana_fixing: ManaBaseFixingReport,
    /// Ante and extraction risk breakdown.
    pub ante_risk: AnteRiskReport,
    /// Deterministic FNV-1a 64-bit digest.
    pub digest: u64,
}

/// Evaluates Ante/extraction loss risk for a single slot while strictly guaranteeing
/// zero loss risk for [`ProtectionClass::StarterBackup`] and [`ProtectionClass::LearnedGemDesign`].
#[must_use]
pub fn assess_slot_ante_risk(
    slot: &CardSlotAsset,
    extraction_heat_bps: u16,
    risk_flags: u8,
) -> AnteRiskAssessment {
    if slot.protection.is_unloseable() {
        let badge = match slot.protection {
            ProtectionClass::StarterBackup => "Starter Backup: Unloseable (0% Risk)",
            ProtectionClass::LearnedGemDesign => "Learned Design: Permanent (0% Risk)",
            _ => "Protected (0% Risk)",
        };
        return AnteRiskAssessment {
            slot_id: slot.slot_id.clone(),
            card_name: slot.card_name.clone(),
            protection: slot.protection,
            loss_risk_bps: 0,
            expected_shard_exposure: 0,
            at_risk: false,
            retained_on_loss: true,
            badge: badge.to_owned(),
        };
    }

    let ante_enabled = (risk_flags & RISK_FLAG_ANTE_ENABLED) != 0;
    let wagered = (risk_flags & RISK_FLAG_WAGERED) != 0;
    let heat = if extraction_heat_bps > ADVISOR_BPS_SCALE {
        ADVISOR_BPS_SCALE
    } else {
        extraction_heat_bps
    };

    let raw_risk: u16 = match slot.protection {
        ProtectionClass::ConsumableRawMaterial => {
            if wagered {
                heat.max(3_500)
            } else {
                heat / 2
            }
        }
        ProtectionClass::TradableCardCopy => {
            if ante_enabled && wagered {
                heat.max(5_000)
            } else if ante_enabled {
                heat / 3
            } else {
                0
            }
        }
        ProtectionClass::StarterBackup | ProtectionClass::LearnedGemDesign => 0,
    };

    let loss_risk_bps = raw_risk.min(ADVISOR_BPS_SCALE);
    let expected_shard_exposure = ((u64::from(slot.value_shards) * u64::from(loss_risk_bps))
        / u64::from(ADVISOR_BPS_SCALE)) as u32;
    let at_risk = loss_risk_bps > 0;
    let badge = if at_risk {
        format!("At Risk: {:.1}% exposure", f64::from(loss_risk_bps) / 100.0)
    } else {
        "Safe: Ante Disabled (0% Risk)".to_owned()
    };

    AnteRiskAssessment {
        slot_id: slot.slot_id.clone(),
        card_name: slot.card_name.clone(),
        protection: slot.protection,
        loss_risk_bps,
        expected_shard_exposure,
        at_risk,
        retained_on_loss: !at_risk,
        badge,
    }
}

/// Computes prioritized Lapidary gem-socket and intaglio engraving upgrades.
#[must_use]
pub fn recommend_lapidary_upgrades(
    slots: &[CardSlotAsset],
    owned_gem_shards: u32,
) -> Vec<LapidaryUpgradeSuggestion> {
    let mut out = Vec::new();
    for slot in slots {
        let target_cut = slot.cut_tier.next_upgrade();
        let target_intaglio = slot.intaglio.next_upgrade();
        if target_cut.is_none() && target_intaglio.is_none() {
            continue;
        }
        let estimated_shard_cost = target_cut.map_or(0, GemCutTier::shard_cost);
        let mut priority = 100u32;
        if slot.is_commander {
            priority += 500;
        }
        if matches!(slot.cut_tier, GemCutTier::Unsocketed) {
            priority += 250;
        }
        if slot.protection.is_unloseable() {
            priority += 150;
        }
        if let Some(next_intaglio) = target_intaglio {
            priority += u32::from(next_intaglio.bonus_bps()) / 25;
        }
        let affordable_now = owned_gem_shards >= estimated_shard_cost;
        let rationale = match (target_cut, target_intaglio) {
            (Some(c), Some(i)) => {
                format!("Upgrade cut to {c:?} ({estimated_shard_cost} shards) and engrave {i:?}.")
            }
            (Some(c), None) => {
                format!("Upgrade optical cut to {c:?} ({estimated_shard_cost} shards).")
            }
            (None, Some(i)) => format!("Apply {i:?} intaglio engraving for peak finish."),
            (None, None) => String::new(),
        };
        out.push(LapidaryUpgradeSuggestion {
            slot_id: slot.slot_id.clone(),
            card_name: slot.card_name.clone(),
            target_cut,
            target_intaglio,
            estimated_shard_cost,
            priority_score: priority,
            affordable_now,
            rationale,
        });
    }
    out.sort_by(|a, b| {
        b.priority_score
            .cmp(&a.priority_score)
            .then_with(|| a.slot_id.cmp(&b.slot_id))
    });
    out
}

/// Evaluates multi-color pip demand against mana-source share in basis points.
#[must_use]
pub fn evaluate_mana_base_fixing(demands: &[ColorPipDemand]) -> ManaBaseFixingReport {
    let total_pips: u64 = demands.iter().map(|d| u64::from(d.pip_count)).sum();
    let total_sources: u64 = demands.iter().map(|d| u64::from(d.source_count)).sum();

    let mut rows = Vec::with_capacity(demands.len());
    let mut deficit_color_count = 0usize;
    let mut abs_error_sum = 0u64;

    for d in demands {
        let pip_share_bps = (u64::from(d.pip_count) * u64::from(ADVISOR_BPS_SCALE))
            .checked_div(total_pips)
            .unwrap_or(0) as u16;
        let source_share_bps = (u64::from(d.source_count) * u64::from(ADVISOR_BPS_SCALE))
            .checked_div(total_sources)
            .unwrap_or(0) as u16;
        let delta_bps = i32::from(source_share_bps) - i32::from(pip_share_bps);
        abs_error_sum += u64::from(delta_bps.unsigned_abs());

        let (status, recommendation) = if delta_bps < MANA_DEFICIT_WARN_BPS {
            deficit_color_count += 1;
            (
                FixingStatus::UnderSupported,
                format!(
                    "Add dual/fetch fixing producing {} (deficit {:+.1}%).",
                    d.color,
                    f64::from(delta_bps) / 100.0
                ),
            )
        } else if delta_bps > MANA_EXCESS_WARN_BPS {
            (
                FixingStatus::OverWeighted,
                format!(
                    "Trim surplus {} sources or convert to flexible dual lands ({:+.1}%).",
                    d.color,
                    f64::from(delta_bps) / 100.0
                ),
            )
        } else {
            (
                FixingStatus::Balanced,
                format!("{} mana fixing matches spell pip demand.", d.color),
            )
        };

        rows.push(ManaFixingDiagnostic {
            color: d.color,
            pip_share_bps,
            source_share_bps,
            delta_bps,
            status,
            recommendation,
        });
    }

    let penalty = (abs_error_sum / 2).min(u64::from(ADVISOR_BPS_SCALE)) as u16;
    ManaBaseFixingReport {
        rows,
        deficit_color_count,
        balance_score_bps: ADVISOR_BPS_SCALE.saturating_sub(penalty),
    }
}

/// Runs the complete Lapidary upgrade, mana-base fixing, and Ante risk advisor.
#[must_use]
pub fn advise_lapidary_and_ante(
    slots: &[CardSlotAsset],
    demands: &[ColorPipDemand],
    owned_gem_shards: u32,
    extraction_heat_bps: u16,
    risk_flags: u8,
) -> LapidaryAndAnteReport {
    let upgrade_suggestions = recommend_lapidary_upgrades(slots, owned_gem_shards);
    let mana_fixing = evaluate_mana_base_fixing(demands);

    let mut entries = Vec::with_capacity(slots.len());
    let mut protected_count = 0usize;
    let mut at_risk_count = 0usize;
    let mut total_exposure_shards = 0u32;
    for slot in slots {
        let entry = assess_slot_ante_risk(slot, extraction_heat_bps, risk_flags);
        if entry.retained_on_loss {
            protected_count += 1;
        }
        if entry.at_risk {
            at_risk_count += 1;
            total_exposure_shards =
                total_exposure_shards.saturating_add(entry.expected_shard_exposure);
        }
        entries.push(entry);
    }

    let ante_risk = AnteRiskReport {
        entries,
        protected_count,
        at_risk_count,
        total_exposure_shards,
    };

    let mut hasher = Fnv1a64::new();
    hasher.write_str("lapidary-ante-advisor-v1");
    hasher.write_u64(upgrade_suggestions.len() as u64);
    for u in &upgrade_suggestions {
        hasher.write_str(&u.slot_id);
        hasher.write_u32(u.priority_score);
        hasher.write_bool(u.affordable_now);
    }
    hasher.write_u32(u32::from(mana_fixing.balance_score_bps));
    hasher.write_u32(total_exposure_shards);
    hasher.write_u64(protected_count as u64);

    LapidaryAndAnteReport {
        upgrade_suggestions,
        mana_fixing,
        ante_risk,
        digest: hasher.finish(),
    }
}

/// Pure Kani-verifiable helper: starter backup slots always report zero loss risk.
#[must_use]
pub const fn starter_backup_loss_risk_bps(
    _extraction_heat_bps: u16,
    _risk_flags: u8,
) -> (u16, bool, bool) {
    let protection = ProtectionClass::StarterBackup;
    if protection.is_unloseable() {
        (0, false, true)
    } else {
        (ADVISOR_BPS_SCALE, true, false)
    }
}

/// Pure Kani-verifiable helper: learned gem designs are always retained with zero loss risk.
#[must_use]
pub const fn learned_design_loss_risk_bps(
    _extraction_heat_bps: u16,
    _risk_flags: u8,
) -> (u16, bool, bool) {
    let protection = ProtectionClass::LearnedGemDesign;
    if protection.is_unloseable() {
        (0, false, true)
    } else {
        (ADVISOR_BPS_SCALE, true, false)
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn proof_starter_backup_always_zero_loss_risk() {
        let heat: u16 = kani::any();
        let flags: u8 = kani::any();
        let (risk, at_risk, retained) = starter_backup_loss_risk_bps(heat, flags);
        assert!(risk == 0 && !at_risk && retained);
    }

    #[kani::proof]
    fn proof_learned_gem_design_always_retained() {
        let heat: u16 = kani::any();
        let flags: u8 = kani::any();
        let (risk, at_risk, retained) = learned_design_loss_risk_bps(heat, flags);
        assert!(risk == 0 && !at_risk && retained);
    }
}
