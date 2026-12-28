//! Deckbuilder lapidary gem slotting, intaglio upgrade preview, starter-deck lock badges,
//! learned-design vs consumable-material picker, and live legality/curve/banlist summary.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, and strictly ASCII.

use std::collections::BTreeSet;

use ef_mtg_rules::ColorIdentity;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::format::normalize_card_key;
use crate::state::DeckbuilderState;
use crate::view::{BadgeTone, CardLegalityBadge, ColorPipCounts, DeckbuilderView};

/// Basis-point denominator (`10_000` = `100.00%`).
pub const BPS_DENOMINATOR: u16 = 10_000;

/// Maximum roguelike card-variant power bonus in basis points (`1_500` = `+15.00%`).
pub const MAX_ROGUELIKE_BONUS_BPS: u16 = 1_500;

/// Minimum optical isolation score (BPS) required for an Essex Crystal Masterwork.
pub const ESSEX_MIN_ISO_BPS: u16 = 9_000;

/// Minimum optical cosine/brightness score (BPS) required for an Essex Crystal Masterwork.
pub const ESSEX_MIN_COS_BPS: u16 = 9_000;

/// Minimum spectral fire score (BPS) required for an Essex Crystal Masterwork.
pub const ESSEX_MIN_FIRE_BPS: u16 = 8_500;

/// Maximum windowing penalty (BPS) tolerated for an Essex Crystal Masterwork.
pub const ESSEX_MAX_WINDOWING_PENALTY_BPS: u16 = 500;

/// Optical cut quality grade for a gemstone slotted onto a deck card.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum GemCutQuality {
    /// Uncut or rough specimen (no bonus).
    #[default]
    Raw,
    /// Baseline faceted cut.
    Standard,
    /// Balanced symmetry and light return.
    Fine,
    /// High-contrast brilliance and dispersion.
    Radiant,
    /// Eligible for Front Signet intaglio carving.
    Prismatic,
    /// Peak optical clarity; eligible for Reverse Pavilion and Essex Crystal tiers.
    Flawless,
}

impl GemCutQuality {
    /// Total mapping from `u8` (used in tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(value: u8) -> Self {
        match value % 6 {
            0 => Self::Raw,
            1 => Self::Standard,
            2 => Self::Fine,
            3 => Self::Radiant,
            4 => Self::Prismatic,
            _ => Self::Flawless,
        }
    }

    /// Display label for the gem cut quality grade.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Raw => "Raw",
            Self::Standard => "Standard",
            Self::Fine => "Fine",
            Self::Radiant => "Radiant",
            Self::Prismatic => "Prismatic",
            Self::Flawless => "Flawless",
        }
    }

    /// Baseline roguelike bonus multiplier cap contributed by cut quality alone (BPS).
    #[must_use]
    pub const fn quality_bonus_cap_bps(self) -> u16 {
        match self {
            Self::Raw => 0,
            Self::Standard => 150,
            Self::Fine => 350,
            Self::Radiant => 600,
            Self::Prismatic => 950,
            Self::Flawless => 1_200,
        }
    }
}

/// Intaglio gemstone carving tier previewed inside a card's holofoil gem badge.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum IntaglioTier {
    /// Standard faceted uncarved gem stamp.
    #[default]
    None,
    /// Front-table intaglio signet carving.
    FrontSignet,
    /// Reverse-pavilion character intaglio viewed through Snell refraction.
    ReversePavilion,
    /// Reverse carving enclosed behind a magnifying convex Essex dome.
    EssexCrystalMasterwork,
}

impl IntaglioTier {
    /// Total mapping from `u8` (used in tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(value: u8) -> Self {
        match value % 4 {
            0 => Self::None,
            1 => Self::FrontSignet,
            2 => Self::ReversePavilion,
            _ => Self::EssexCrystalMasterwork,
        }
    }

    /// Display label matching the lapidary bench shader modes.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::None => "STANDARD FACETED",
            Self::FrontSignet => "FRONT SIGNET INTAGLIO",
            Self::ReversePavilion => "REVERSE PAVILION INTAGLIO",
            Self::EssexCrystalMasterwork => "ESSEX CRYSTAL MASTERWORK",
        }
    }

    /// Additive roguelike bonus (BPS) conferred by this carving tier.
    #[must_use]
    pub const fn tier_bonus_bps(self) -> u16 {
        match self {
            Self::None => 0,
            Self::FrontSignet => 100,
            Self::ReversePavilion => 200,
            Self::EssexCrystalMasterwork => 300,
        }
    }
}

/// Fixed-point optical performance metrics measured at the lapidary bench (all in BPS).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct OpticalMetricsBps {
    /// Internal light isolation score (`0..=10_000`).
    pub iso_bps: u16,
    /// Cosine / brilliance score (`0..=10_000`).
    pub cos_bps: u16,
    /// Spectral dispersion fire score (`0..=10_000`).
    pub fire_bps: u16,
    /// Scintillation sparkle score (`0..=10_000`).
    pub scintillation_bps: u16,
    /// Windowing leakage penalty (`0..=10_000`; lower is better).
    pub windowing_penalty_bps: u16,
}

impl OpticalMetricsBps {
    /// Computes a clamped composite optical rating in `0..=10_000` BPS.
    #[must_use]
    pub const fn composite_score_bps(self) -> u16 {
        let iso = min_u16(self.iso_bps, BPS_DENOMINATOR);
        let cos = min_u16(self.cos_bps, BPS_DENOMINATOR);
        let fire = min_u16(self.fire_bps, BPS_DENOMINATOR);
        let scint = min_u16(self.scintillation_bps, BPS_DENOMINATOR);
        let penalty = min_u16(self.windowing_penalty_bps, BPS_DENOMINATOR);

        // Weighted sum: ISO 30%, COS 30%, Fire 25%, Scintillation 15% minus half windowing penalty.
        let weighted_num = (iso as u32)
            .saturating_mul(30)
            .saturating_add((cos as u32).saturating_mul(30))
            .saturating_add((fire as u32).saturating_mul(25))
            .saturating_add((scint as u32).saturating_mul(15));
        let gross = weighted_num / 100;
        let net = gross.saturating_sub((penalty as u32) / 2);
        if net > (BPS_DENOMINATOR as u32) {
            BPS_DENOMINATOR
        } else {
            net as u16
        }
    }

    /// Returns `true` when optical measurements satisfy Essex Crystal Masterwork tolerances.
    #[must_use]
    pub const fn meets_essex_optics(self) -> bool {
        self.iso_bps >= ESSEX_MIN_ISO_BPS
            && self.cos_bps >= ESSEX_MIN_COS_BPS
            && self.fire_bps >= ESSEX_MIN_FIRE_BPS
            && self.windowing_penalty_bps <= ESSEX_MAX_WINDOWING_PENALTY_BPS
    }
}

const fn min_u16(a: u16, b: u16) -> u16 {
    if a < b { a } else { b }
}

/// Resolves the highest legal [`IntaglioTier`] for a cut grade, optics profile, and schematic flag.
#[must_use]
pub const fn resolve_intaglio_tier(
    quality: GemCutQuality,
    optics: OpticalMetricsBps,
    has_master_intaglio_schematic: bool,
) -> IntaglioTier {
    match quality {
        GemCutQuality::Raw
        | GemCutQuality::Standard
        | GemCutQuality::Fine
        | GemCutQuality::Radiant => IntaglioTier::None,
        GemCutQuality::Prismatic => IntaglioTier::FrontSignet,
        GemCutQuality::Flawless => {
            if has_master_intaglio_schematic && optics.meets_essex_optics() {
                IntaglioTier::EssexCrystalMasterwork
            } else {
                IntaglioTier::ReversePavilion
            }
        }
    }
}

/// Active mode governing whether slotted lapidary gems grant mechanical bonuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatLegalityMode {
    /// Strict competitive Commander / sanctioned parity: all gem bonuses are cosmetic-only (`0` BPS).
    #[default]
    CompetitiveStrict,
    /// Opt-in roguelike extraction campaign: optical rating maps to bounded card-variant bonus BPS.
    RoguelikeExtraction,
}

/// Provenance tracking for lock badges and ante/salvage protection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardProvenance {
    /// Standard unlocked collection copy.
    #[default]
    Standard,
    /// Unlosable starter floor card protected against ante, raid drop, or salvage.
    SoulboundStarter,
    /// Forged at the lapidary bench from secured vault materials.
    Crafted,
    /// Extracted from an adventure/raid run.
    Extracted,
}

impl CardProvenance {
    /// Total mapping from `u8` (used in tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(value: u8) -> Self {
        match value % 4 {
            0 => Self::Standard,
            1 => Self::SoulboundStarter,
            2 => Self::Crafted,
            _ => Self::Extracted,
        }
    }
}

/// Destructive or high-risk operations checked against [`StarterDeckLockBadge`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DestructiveCardAction {
    /// Wagering the card in an opt-in Ante match.
    AnteWager,
    /// Salvaging/disenchanting the card for raw materials.
    Salvage,
    /// Exposing the card to loss on raid wipe or betrayal.
    RaidDrop,
    /// Replacing a starter card with an unsecured extraction copy.
    ReplaceWithUnsecured,
}

impl DestructiveCardAction {
    /// Total mapping from `u8` (used in tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(value: u8) -> Self {
        match value % 4 {
            0 => Self::AnteWager,
            1 => Self::Salvage,
            2 => Self::RaidDrop,
            _ => Self::ReplaceWithUnsecured,
        }
    }
}

/// Starter-deck floor protection badge displayed on card rows and deck headers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarterDeckLockBadge {
    /// `true` when the card/deck is soulbound and protected from loss.
    pub is_locked: bool,
    /// Provenance classification backing this badge.
    pub provenance: CardProvenance,
    /// Short badge text for UI chips (empty when unlocked).
    pub badge_label: String,
    /// Plain-English explanation shown on hover/tooltip.
    pub lock_reason: String,
    /// `true` when at least one legal starter deck remains intact.
    pub legal_starter_floor_ok: bool,
}

impl StarterDeckLockBadge {
    /// Builds the lock badge for a card provenance and current starter-deck floor count.
    #[must_use]
    pub fn for_card(provenance: CardProvenance, legal_starter_deck_count: usize) -> Self {
        let floor_ok = legal_starter_deck_count >= 1;
        match provenance {
            CardProvenance::SoulboundStarter => Self {
                is_locked: true,
                provenance,
                badge_label: "SOULBOUND STARTER".to_owned(),
                lock_reason: "Protected starter floor card. Cannot be wagered for ante, dropped in a raid, or salvaged.".to_owned(),
                legal_starter_floor_ok: floor_ok,
            },
            _ => Self {
                is_locked: false,
                provenance,
                badge_label: String::new(),
                lock_reason: String::new(),
                legal_starter_floor_ok: floor_ok,
            },
        }
    }

    /// Returns `true` when `action` is permitted on this card.
    #[must_use]
    pub const fn allows_action(&self, _action: DestructiveCardAction) -> bool {
        !self.is_locked
    }
}

/// Deterministic decision helper proving soulbound starters fail closed on every destructive action.
#[must_use]
pub const fn check_destructive_action_allowed(
    provenance: CardProvenance,
    _action: DestructiveCardAction,
) -> bool {
    !matches!(provenance, CardProvenance::SoulboundStarter)
}

/// Computes the bounded roguelike card-variant bonus in basis points.
///
/// Under [`FormatLegalityMode::CompetitiveStrict`], this ALWAYS returns `0` so competitive
/// Commander and sanctioned legality remain strictly unaffected by slotted gems.
/// Under [`FormatLegalityMode::RoguelikeExtraction`], the bonus scales monotonically with
/// `optical_score_bps`, `quality`, and `tier`, and is strictly clamped to
/// `0..=MAX_ROGUELIKE_BONUS_BPS`.
#[must_use]
pub const fn compute_card_variant_bonus_bps(
    legality_mode: FormatLegalityMode,
    quality: GemCutQuality,
    tier: IntaglioTier,
    optical_score_bps: u16,
) -> u16 {
    if matches!(legality_mode, FormatLegalityMode::CompetitiveStrict) {
        return 0;
    }

    let clamped_score = min_u16(optical_score_bps, BPS_DENOMINATOR);
    let cap = quality.quality_bonus_cap_bps();
    let scaled_quality =
        ((cap as u32).saturating_mul(clamped_score as u32)) / (BPS_DENOMINATOR as u32);
    let total = scaled_quality.saturating_add(tier.tier_bonus_bps() as u32);
    if total > (MAX_ROGUELIKE_BONUS_BPS as u32) {
        MAX_ROGUELIKE_BONUS_BPS
    } else {
        total as u16
    }
}

/// Storage zone for raw lapidary materials.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialStorageZone {
    /// Safely extracted vault inventory eligible for bench slotting/minting.
    SecuredVault,
    /// Unsecured in-raid satchel lot (blocked from bench slotting until extracted).
    RaidSatchel,
    /// Protected safe-pocket slot (blocked from bench slotting until extracted).
    SafePocket,
}

/// Permanent, append-only grimoire design entry shown in the learned-design picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnedDesignEntry {
    /// Stable design slug identifier.
    pub design_id: String,
    /// Display name of the cut or carving pattern.
    pub name: String,
    /// Whether this design grants Essex Crystal Masterwork capability.
    pub is_master_intaglio_schematic: bool,
    /// Always `true`: learned designs never vanish on raid wipe, betrayal, or ante loss.
    pub is_permanent: bool,
}

impl LearnedDesignEntry {
    /// Constructs a permanent learned design entry.
    #[must_use]
    pub fn permanent(
        design_id: impl Into<String>,
        name: impl Into<String>,
        is_master_intaglio: bool,
    ) -> Self {
        Self {
            design_id: design_id.into(),
            name: name.into(),
            is_master_intaglio_schematic: is_master_intaglio,
            is_permanent: true,
        }
    }
}

/// Consumable raw gemstone material lot shown separately from permanent learned designs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawMaterialLot {
    /// Stable material lot identifier.
    pub lot_id: String,
    /// Mineral display name (for example `"Sapphire"` or `"Tourmaline"`).
    pub mineral_name: String,
    /// Available consumable quantity.
    pub quantity: u32,
    /// Storage zone governing whether this lot can be slotted/forged right now.
    pub storage_zone: MaterialStorageZone,
}

impl RawMaterialLot {
    /// Returns `true` when this consumable lot is secured and has nonzero quantity.
    #[must_use]
    pub const fn is_usable_at_bench(&self) -> bool {
        self.quantity > 0 && matches!(self.storage_zone, MaterialStorageZone::SecuredVault)
    }
}

/// Combined picker view separating permanent learned designs from consumable raw material lots.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LapidaryPickerView {
    /// Append-only learned designs surviving raid wipe or ante loss.
    pub permanent_designs: Vec<LearnedDesignEntry>,
    /// Consumable raw gemstone lots usable at the bench (`SecuredVault`, `quantity > 0`).
    pub usable_materials: Vec<RawMaterialLot>,
    /// Unsecured or empty material lots shown dimmed as locked/unavailable.
    pub locked_materials: Vec<RawMaterialLot>,
}

impl LapidaryPickerView {
    /// Builds a clean picker split from raw design and material lists.
    #[must_use]
    pub fn from_inventory(designs: &[LearnedDesignEntry], materials: &[RawMaterialLot]) -> Self {
        let mut permanent_designs: Vec<LearnedDesignEntry> = designs
            .iter()
            .cloned()
            .map(|mut d| {
                // Invariant: grimoire designs are strictly permanent.
                d.is_permanent = true;
                d
            })
            .collect();
        permanent_designs.sort_by(|a, b| a.design_id.cmp(&b.design_id));

        let mut usable_materials = Vec::new();
        let mut locked_materials = Vec::new();
        for lot in materials {
            if lot.is_usable_at_bench() {
                usable_materials.push(lot.clone());
            } else {
                locked_materials.push(lot.clone());
            }
        }
        usable_materials.sort_by(|a, b| a.lot_id.cmp(&b.lot_id));
        locked_materials.sort_by(|a, b| a.lot_id.cmp(&b.lot_id));

        Self {
            permanent_designs,
            usable_materials,
            locked_materials,
        }
    }

    /// Returns `true` when the player owns at least one permanent Master Intaglio Schematic.
    #[must_use]
    pub fn has_master_intaglio_schematic(&self) -> bool {
        self.permanent_designs
            .iter()
            .any(|d| d.is_master_intaglio_schematic)
    }

    /// Checks whether `design_id` is permanently learned.
    #[must_use]
    pub fn is_design_learned(&self, design_id: &str) -> bool {
        self.permanent_designs
            .iter()
            .any(|d| d.design_id == design_id)
    }
}

/// Typed validation errors returned when slotting or previewing a lapidary upgrade.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LapidaryUpgradeError {
    /// Requested cut or carving design has not been learned yet.
    #[error("lapidary design `{design_id}` is not learned in the permanent grimoire")]
    UnlearnedDesign {
        /// Missing design slug.
        design_id: String,
    },
    /// Selected raw material lot is still in an unsecured raid zone.
    #[error("material lot `{lot_id}` is unsecured in {zone:?} and cannot be slotted")]
    UnsecuredMaterial {
        /// Offending material lot ID.
        lot_id: String,
        /// Storage zone preventing use.
        zone: MaterialStorageZone,
    },
    /// Selected raw material lot has zero remaining stock.
    #[error("material lot `{lot_id}` has zero remaining quantity")]
    DepletedMaterial {
        /// Empty material lot ID.
        lot_id: String,
    },
    /// Essex Crystal Masterwork requested without owning a Master Intaglio Schematic.
    #[error("essex crystal masterwork requires a permanently learned master intaglio schematic")]
    MissingMasterSchematic,
    /// Essex Crystal Masterwork requested with optics below tolerance.
    #[error("optical metrics do not satisfy essex crystal masterwork thresholds")]
    InsufficientOpticsForEssex,
    /// Destructive action blocked on a soulbound starter card.
    #[error("soulbound starter card `{card_name}` is locked against {action:?}")]
    SoulboundStarterLocked {
        /// Protected card name.
        card_name: String,
        /// Attempted destructive action.
        action: DestructiveCardAction,
    },
}

/// Per-card lapidary upgrade slot attached to a deck card row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckCardUpgradeSlot {
    /// Canonical lowercase card key matching `normalize_card_key`.
    pub card_key: String,
    /// Display card name.
    pub card_name: String,
    /// Provenance driving starter-deck lock badges.
    pub provenance: CardProvenance,
    /// Slotted gemstone mineral label (empty when unslotted).
    pub mineral_name: String,
    /// Optical cut grade of the slotted gem.
    pub cut_quality: GemCutQuality,
    /// Measured optical performance metrics in BPS.
    pub optics: OpticalMetricsBps,
    /// Composite optical rating derived from `optics` (`0..=10_000` BPS).
    pub optical_score_bps: u16,
    /// Resolved intaglio carving tier.
    pub intaglio_tier: IntaglioTier,
    /// Whether this upgrade is cosmetic-only under the active legality mode.
    pub cosmetic_only: bool,
    /// Active roguelike card-variant bonus (`0` under `CompetitiveStrict`, `<= 1_500` BPS otherwise).
    pub roguelike_power_bonus_bps: u16,
    /// Starter-deck lock badge protecting soulbound cards.
    pub lock_badge: StarterDeckLockBadge,
    /// Deterministic shader shimmer label for UI preview.
    pub preview_shimmer_label: String,
}

/// Request payload for validating and previewing a [`DeckCardUpgradeSlot`].
#[derive(Debug, Clone, Copy)]
pub struct UpgradeSlotRequest<'a> {
    /// Display card name.
    pub card_name: &'a str,
    /// Card provenance backing starter-deck lock badges.
    pub provenance: CardProvenance,
    /// Count of intact legal starter decks owned by the player.
    pub legal_starter_deck_count: usize,
    /// Learned cut or carving design ID.
    pub design_id: &'a str,
    /// Raw gemstone material lot selected from inventory.
    pub material: &'a RawMaterialLot,
    /// Cut quality grade achieved at the lapidary bench.
    pub cut_quality: GemCutQuality,
    /// Fixed-point optical metrics measured for the gem.
    pub optics: OpticalMetricsBps,
    /// Whether the caller explicitly requests an Essex Crystal Masterwork upgrade.
    pub requested_essex: bool,
    /// Active legality mode governing competitive vs roguelike bonuses.
    pub legality_mode: FormatLegalityMode,
}

impl DeckCardUpgradeSlot {
    /// Builds a validated [`DeckCardUpgradeSlot`] preview from picker stock and legality mode.
    pub fn build_validated(
        req: UpgradeSlotRequest<'_>,
        picker: &LapidaryPickerView,
    ) -> Result<Self, LapidaryUpgradeError> {
        if !picker.is_design_learned(req.design_id) {
            return Err(LapidaryUpgradeError::UnlearnedDesign {
                design_id: req.design_id.to_owned(),
            });
        }
        if !matches!(req.material.storage_zone, MaterialStorageZone::SecuredVault) {
            return Err(LapidaryUpgradeError::UnsecuredMaterial {
                lot_id: req.material.lot_id.clone(),
                zone: req.material.storage_zone,
            });
        }
        if req.material.quantity == 0 {
            return Err(LapidaryUpgradeError::DepletedMaterial {
                lot_id: req.material.lot_id.clone(),
            });
        }

        let has_master = picker.has_master_intaglio_schematic();
        if req.requested_essex {
            if !has_master {
                return Err(LapidaryUpgradeError::MissingMasterSchematic);
            }
            if !req.optics.meets_essex_optics() || req.cut_quality != GemCutQuality::Flawless {
                return Err(LapidaryUpgradeError::InsufficientOpticsForEssex);
            }
        }

        let optical_score_bps = req.optics.composite_score_bps();
        let intaglio_tier = resolve_intaglio_tier(req.cut_quality, req.optics, has_master);
        let roguelike_power_bonus_bps = compute_card_variant_bonus_bps(
            req.legality_mode,
            req.cut_quality,
            intaglio_tier,
            optical_score_bps,
        );
        let cosmetic_only = matches!(req.legality_mode, FormatLegalityMode::CompetitiveStrict);
        let lock_badge =
            StarterDeckLockBadge::for_card(req.provenance, req.legal_starter_deck_count);
        let preview_shimmer_label = format!(
            "{} | {} | {} BPS",
            req.cut_quality.display_name(),
            intaglio_tier.display_name(),
            optical_score_bps
        );

        Ok(Self {
            card_key: normalize_card_key(req.card_name),
            card_name: req.card_name.to_owned(),
            provenance: req.provenance,
            mineral_name: req.material.mineral_name.clone(),
            cut_quality: req.cut_quality,
            optics: req.optics,
            optical_score_bps,
            intaglio_tier,
            cosmetic_only,
            roguelike_power_bonus_bps,
            lock_badge,
            preview_shimmer_label,
        })
    }

    /// Checks whether a destructive action is allowed on this card slot, failing closed for starters.
    pub fn check_action(&self, action: DestructiveCardAction) -> Result<(), LapidaryUpgradeError> {
        if self.lock_badge.allows_action(action) {
            Ok(())
        } else {
            Err(LapidaryUpgradeError::SoulboundStarterLocked {
                card_name: self.card_name.clone(),
                action,
            })
        }
    }
}

/// Summary of custom banlist and Rule-0 legality badges across the active deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BanlistBadgeSummary {
    /// `true` when zero blocking legality errors remain.
    pub is_legal: bool,
    /// Number of cards flagged as officially banned.
    pub banned_count: usize,
    /// Number of cards flagged as house-banned by the Lobby Admin.
    pub house_banned_count: usize,
    /// Number of cards flagged as restricted violations.
    pub restricted_count: usize,
    /// Number of cards rescued / allowed via Rule-0 override.
    pub rule0_allowed_count: usize,
    /// Number of color-identity violations.
    pub color_identity_violations: usize,
    /// Overall badge tone derived from the legality breakdown.
    pub overall_tone: BadgeTone,
}

/// Extracts [`BanlistBadgeSummary`] directly from a [`DeckbuilderView`].
#[must_use]
pub fn summarize_banlist_badges(view: &DeckbuilderView) -> BanlistBadgeSummary {
    let mut banned_count = 0usize;
    let mut house_banned_count = 0usize;
    let mut restricted_count = 0usize;
    let mut rule0_allowed_count = 0usize;
    let mut color_identity_violations = 0usize;

    for badge in view.legality.card_badges.values() {
        match badge {
            CardLegalityBadge::Banned => banned_count += 1,
            CardLegalityBadge::HouseBanned => house_banned_count += 1,
            CardLegalityBadge::Restricted => restricted_count += 1,
            CardLegalityBadge::Rule0Allowed => rule0_allowed_count += 1,
            CardLegalityBadge::ColorIdentityViolation => color_identity_violations += 1,
            _ => {}
        }
    }

    let overall_tone = if !view.legality.is_legal {
        if banned_count > 0 || house_banned_count > 0 || color_identity_violations > 0 {
            BadgeTone::Red
        } else {
            BadgeTone::Amber
        }
    } else if rule0_allowed_count > 0 {
        BadgeTone::Teal
    } else {
        BadgeTone::Green
    };

    BanlistBadgeSummary {
        is_legal: view.legality.is_legal,
        banned_count,
        house_banned_count,
        restricted_count,
        rule0_allowed_count,
        color_identity_violations,
        overall_tone,
    }
}

/// Combined deckbuilder + lapidary upgrade preview summary consumed by desktop and web UIs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckLapidarySummary {
    /// Active legality mode (`CompetitiveStrict` forces `0` bonus BPS across all slots).
    pub legality_mode: FormatLegalityMode,
    /// `true` when competitive legality is untouched (`CompetitiveStrict` or all bonuses == 0).
    pub competitive_legality_preserved: bool,
    /// Live mana curve histogram (`0, 1, 2, 3, 4, 5, 6, 7+`) from deck analytics.
    pub mana_curve: [u32; 8],
    /// Fixed-point average nonland mana value (`340` = `3.40`).
    pub avg_mv_x100: u32,
    /// WUBRG colored pip counts across the active deck.
    pub color_pips: ColorPipCounts,
    /// Combined commander color identity.
    pub commander_identity: ColorIdentity,
    /// Live banlist, house-ban, and Rule-0 badge counts.
    pub banlist_badges: BanlistBadgeSummary,
    /// Slotted card upgrade previews (sorted by canonical `card_key`).
    pub slots: Vec<DeckCardUpgradeSlot>,
    /// Total count of slotted upgrade cards.
    pub slotted_card_count: usize,
    /// Count of slotted Essex Crystal Masterwork carvings.
    pub essex_masterwork_count: usize,
    /// Count of locked soulbound starter cards in `slots`.
    pub locked_starter_count: usize,
    /// Whether at least one legal starter deck remains intact.
    pub legal_starter_floor_ok: bool,
    /// Aggregate roguelike bonus BPS (strictly `0` under `CompetitiveStrict`).
    pub total_roguelike_bonus_bps: u32,
    /// Highest single-card bonus BPS (strictly `<= MAX_ROGUELIKE_BONUS_BPS`).
    pub peak_card_bonus_bps: u16,
}

/// Builds a live [`DeckLapidarySummary`] directly from [`DeckbuilderState`] and card upgrade slots.
#[must_use]
pub fn build_deck_lapidary_summary(
    state: &DeckbuilderState,
    raw_slots: &[DeckCardUpgradeSlot],
    legality_mode: FormatLegalityMode,
    legal_starter_deck_count: usize,
) -> DeckLapidarySummary {
    let view = state.view();
    let banlist_badges = summarize_banlist_badges(&view);

    let mut seen_keys = BTreeSet::new();
    let mut slots: Vec<DeckCardUpgradeSlot> = Vec::with_capacity(raw_slots.len());
    let mut essex_masterwork_count = 0usize;
    let mut locked_starter_count = 0usize;
    let mut total_roguelike_bonus_bps = 0u32;
    let mut peak_card_bonus_bps = 0u16;

    for raw in raw_slots {
        let mut slot = raw.clone();
        if !seen_keys.insert(slot.card_key.clone()) {
            continue;
        }
        // Re-enforce mode invariant so callers cannot inject nonzero competitive bonuses.
        slot.roguelike_power_bonus_bps = compute_card_variant_bonus_bps(
            legality_mode,
            slot.cut_quality,
            slot.intaglio_tier,
            slot.optical_score_bps,
        );
        slot.cosmetic_only = matches!(legality_mode, FormatLegalityMode::CompetitiveStrict);
        slot.lock_badge = StarterDeckLockBadge::for_card(slot.provenance, legal_starter_deck_count);

        if slot.intaglio_tier == IntaglioTier::EssexCrystalMasterwork {
            essex_masterwork_count += 1;
        }
        if slot.lock_badge.is_locked {
            locked_starter_count += 1;
        }
        total_roguelike_bonus_bps =
            total_roguelike_bonus_bps.saturating_add(u32::from(slot.roguelike_power_bonus_bps));
        if slot.roguelike_power_bonus_bps > peak_card_bonus_bps {
            peak_card_bonus_bps = slot.roguelike_power_bonus_bps;
        }
        slots.push(slot);
    }
    slots.sort_by(|a, b| a.card_key.cmp(&b.card_key));

    let competitive_legality_preserved =
        matches!(legality_mode, FormatLegalityMode::CompetitiveStrict)
            && total_roguelike_bonus_bps == 0;

    DeckLapidarySummary {
        legality_mode,
        competitive_legality_preserved,
        mana_curve: view.analytics.mana_curve,
        avg_mv_x100: view.analytics.avg_mv_x100,
        color_pips: view.analytics.color_pips,
        commander_identity: view.legality.commander_identity,
        banlist_badges,
        slotted_card_count: slots.len(),
        slots,
        essex_masterwork_count,
        locked_starter_count,
        legal_starter_floor_ok: legal_starter_deck_count >= 1,
        total_roguelike_bonus_bps,
        peak_card_bonus_bps,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn verify_roguelike_bonus_bounded_and_competitive_zero() {
        let quality = GemCutQuality::from_u8_mod(kani::any::<u8>());
        let tier = IntaglioTier::from_u8_mod(kani::any::<u8>());
        let score_a = kani::any::<u16>();
        let score_b = kani::any::<u16>();
        let score_lo = min_u16(score_a, score_b);
        let score_hi = if score_a > score_b { score_a } else { score_b };

        let comp_bonus = compute_card_variant_bonus_bps(
            FormatLegalityMode::CompetitiveStrict,
            quality,
            tier,
            score_hi,
        );
        assert_eq!(comp_bonus, 0);

        let rogue_lo = compute_card_variant_bonus_bps(
            FormatLegalityMode::RoguelikeExtraction,
            quality,
            tier,
            score_lo,
        );
        let rogue_hi = compute_card_variant_bonus_bps(
            FormatLegalityMode::RoguelikeExtraction,
            quality,
            tier,
            score_hi,
        );
        assert!(rogue_lo <= MAX_ROGUELIKE_BONUS_BPS);
        assert!(rogue_hi <= MAX_ROGUELIKE_BONUS_BPS);
        assert!(rogue_lo <= rogue_hi);
    }

    #[kani::proof]
    fn verify_soulbound_starter_lock_fail_closed() {
        let provenance = CardProvenance::from_u8_mod(kani::any::<u8>());
        let action = DestructiveCardAction::from_u8_mod(kani::any::<u8>());
        let allowed = check_destructive_action_allowed(provenance, action);
        if matches!(provenance, CardProvenance::SoulboundStarter) {
            assert!(!allowed);
        } else {
            assert!(allowed);
        }

        let badge = StarterDeckLockBadge::for_card(provenance, usize::from(kani::any::<u8>()));
        if matches!(provenance, CardProvenance::SoulboundStarter) {
            assert!(badge.is_locked);
            assert!(!badge.allows_action(action));
        }
    }
}
