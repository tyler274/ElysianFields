//! Deterministic fixed-point BPS optical-score-to-card-ascendancy mapping and
//! tournament-normalized vs forged-variant format projection.
//!
//! Zero floating-point arithmetic is used in the canonical scoring path so
//! native and `wasm32-unknown-unknown` builds always agree to the exact basis
//! point (`10_000` BPS = `100.00%`).

use serde::{Deserialize, Serialize};

use crate::model::{CardProvenance, LearnedDesignId, MineralSpecies};

/// Fixed-point basis-point scale (`10_000` BPS = `100.00%`).
pub const BPS_SCALE: u16 = 10_000;
const BPS_SCALE_U64: u64 = 10_000;

/// Crafting material tier derived from rough mineral quality grade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialTier {
    Common,
    Uncommon,
    Rare,
    Mythic,
    Relic,
}

impl MaterialTier {
    /// Returns the base fixed-point tier contribution in `0..=10_000` BPS.
    #[must_use]
    pub const fn tier_score_bps(self) -> u16 {
        match self {
            Self::Common => 2_000,
            Self::Uncommon => 4_000,
            Self::Rare => 6_000,
            Self::Mythic => 8_000,
            Self::Relic => 10_000,
        }
    }

    /// Maps a compact integer index (`0..=4`) to `MaterialTier`, saturating at
    /// `Relic` for out-of-range inputs.
    #[must_use]
    pub const fn from_clamped_index(idx: u8) -> Self {
        match idx {
            0 => Self::Common,
            1 => Self::Uncommon,
            2 => Self::Rare,
            3 => Self::Mythic,
            _ => Self::Relic,
        }
    }
}

/// Fixed-point optical metrics measured by spectral raytracing (each field in
/// `0..=10_000` BPS).
///
/// Higher `iso_bps`, `cos_bps`, `fire_bps`, and `scintillation_bps` increase
/// ascendancy score; higher `windowing_penalty_bps` decreases it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpticalMetricsBps {
    pub iso_bps: u16,
    pub cos_bps: u16,
    pub fire_bps: u16,
    pub scintillation_bps: u16,
    pub windowing_penalty_bps: u16,
}

impl OpticalMetricsBps {
    /// Constructs metrics clamped to `0..=10_000` BPS per field.
    #[must_use]
    pub const fn new(
        iso_bps: u16,
        cos_bps: u16,
        fire_bps: u16,
        scintillation_bps: u16,
        windowing_penalty_bps: u16,
    ) -> Self {
        Self {
            iso_bps: clamp_bps(iso_bps),
            cos_bps: clamp_bps(cos_bps),
            fire_bps: clamp_bps(fire_bps),
            scintillation_bps: clamp_bps(scintillation_bps),
            windowing_penalty_bps: clamp_bps(windowing_penalty_bps),
        }
    }

    /// Re-clamps all fields to `0..=10_000` BPS (defensive for untrusted input).
    #[must_use]
    pub const fn clamped(self) -> Self {
        Self::new(
            self.iso_bps,
            self.cos_bps,
            self.fire_bps,
            self.scintillation_bps,
            self.windowing_penalty_bps,
        )
    }

    /// Converts unit-interval `[0.0, 1.0]` floating-point optical metrics (such
    /// as those emitted by `bevy-gemcut-core`) into clamped fixed-point BPS.
    /// Non-finite inputs map safely to `0`.
    #[must_use]
    pub fn from_unit_f64(
        iso: f64,
        cos: f64,
        fire: f64,
        scintillation: f64,
        windowing_penalty: f64,
    ) -> Self {
        Self::new(
            unit_f64_to_bps(iso),
            unit_f64_to_bps(cos),
            unit_f64_to_bps(fire),
            unit_f64_to_bps(scintillation),
            unit_f64_to_bps(windowing_penalty),
        )
    }
}

/// Weight profile for optical-to-ascendancy scoring in BPS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AscendancyWeightsBps {
    pub material_weight: u16,
    pub carat_weight: u16,
    pub iso_weight: u16,
    pub cos_weight: u16,
    pub fire_weight: u16,
    pub scintillation_weight: u16,
    pub windowing_penalty_weight: u16,
}

impl Default for AscendancyWeightsBps {
    /// Positive weights sum to exactly `10_000` BPS; windowing penalty is
    /// subtracted at `3_500` BPS weight and floored at `0`.
    fn default() -> Self {
        Self {
            material_weight: 1_500,
            carat_weight: 1_000,
            iso_weight: 2_500,
            cos_weight: 2_000,
            fire_weight: 1_500,
            scintillation_weight: 1_500,
            windowing_penalty_weight: 3_500,
        }
    }
}

/// Ascendancy tier assigned to a forged card from its final BPS score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AscendancyGrade {
    Raw,
    Cut,
    Faceted,
    Radiant,
    Prismatic,
    Flawless,
}

impl AscendancyGrade {
    /// Maps a clamped final score in `0..=10_000` BPS to its grade tier.
    #[must_use]
    pub const fn from_score_bps(score_bps: u16) -> Self {
        let s = clamp_bps(score_bps);
        if s < 2_000 {
            Self::Raw
        } else if s < 4_000 {
            Self::Cut
        } else if s < 6_000 {
            Self::Faceted
        } else if s < 7_800 {
            Self::Radiant
        } else if s < 9_200 {
            Self::Prismatic
        } else {
            Self::Flawless
        }
    }

    /// Returns the numeric tier rank (`0` = `Raw`, `5` = `Flawless`).
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Raw => 0,
            Self::Cut => 1,
            Self::Faceted => 2,
            Self::Radiant => 3,
            Self::Prismatic => 4,
            Self::Flawless => 5,
        }
    }

    /// Returns the gameplay and visual bonuses granted when forged variants are
    /// active in the current format.
    #[must_use]
    pub const fn stat_bonus(self) -> AscendancyStatBonus {
        match self {
            Self::Raw => AscendancyStatBonus {
                power_bonus: 0,
                toughness_bonus: 0,
                ability_slots: 0,
                shimmer_tier: 0,
            },
            Self::Cut => AscendancyStatBonus {
                power_bonus: 0,
                toughness_bonus: 1,
                ability_slots: 0,
                shimmer_tier: 1,
            },
            Self::Faceted => AscendancyStatBonus {
                power_bonus: 1,
                toughness_bonus: 1,
                ability_slots: 0,
                shimmer_tier: 2,
            },
            Self::Radiant => AscendancyStatBonus {
                power_bonus: 1,
                toughness_bonus: 1,
                ability_slots: 1,
                shimmer_tier: 3,
            },
            Self::Prismatic => AscendancyStatBonus {
                power_bonus: 2,
                toughness_bonus: 2,
                ability_slots: 1,
                shimmer_tier: 4,
            },
            Self::Flawless => AscendancyStatBonus {
                power_bonus: 2,
                toughness_bonus: 2,
                ability_slots: 2,
                shimmer_tier: 5,
            },
        }
    }
}

/// Stat, ability-slot, and shader-shimmer bonuses granted by an ascendancy grade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AscendancyStatBonus {
    pub power_bonus: i8,
    pub toughness_bonus: i8,
    pub ability_slots: u8,
    pub shimmer_tier: u8,
}

/// Peak gemstone carving tier mapped from [`AscendancyGrade`], master intaglio
/// schematic ownership, and measured fixed-point optics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntaglioTier {
    /// No incised intaglio carving (`Raw` through `Radiant`).
    None,
    /// Front-table incised signet emblem (`Prismatic`).
    FrontSignetIntaglio,
    /// Reverse-pavilion character bust or emblem viewed through the table (`Flawless`).
    ReverseCharacterIntaglio,
    /// Reverse-carved relief behind a magnifying convex cabochon dome
    /// (`Flawless` + permanently learned Master Intaglio Schematic + high optics).
    EssexCrystalMasterwork,
}

impl IntaglioTier {
    /// Minimum ISO basis-point threshold for `EssexCrystalMasterwork`.
    pub const ESSEX_MIN_ISO_BPS: u16 = 9_000;
    /// Minimum COS basis-point threshold for `EssexCrystalMasterwork`.
    pub const ESSEX_MIN_COS_BPS: u16 = 9_000;
    /// Minimum Fire basis-point threshold for `EssexCrystalMasterwork`.
    pub const ESSEX_MIN_FIRE_BPS: u16 = 8_500;
    /// Maximum tolerated windowing penalty BPS for `EssexCrystalMasterwork`.
    pub const ESSEX_MAX_WINDOWING_BPS: u16 = 500;

    /// Maps an [`AscendancyGrade`], master-schematic flag, and optical metrics
    /// to its deterministic Peak [`IntaglioTier`].
    #[must_use]
    pub const fn from_ascendancy(
        grade: AscendancyGrade,
        has_master_schematic: bool,
        optics: OpticalMetricsBps,
    ) -> Self {
        let m = optics.clamped();
        match grade {
            AscendancyGrade::Raw
            | AscendancyGrade::Cut
            | AscendancyGrade::Faceted
            | AscendancyGrade::Radiant => Self::None,
            AscendancyGrade::Prismatic => Self::FrontSignetIntaglio,
            AscendancyGrade::Flawless => {
                if has_master_schematic
                    && m.iso_bps >= Self::ESSEX_MIN_ISO_BPS
                    && m.cos_bps >= Self::ESSEX_MIN_COS_BPS
                    && m.fire_bps >= Self::ESSEX_MIN_FIRE_BPS
                    && m.windowing_penalty_bps <= Self::ESSEX_MAX_WINDOWING_BPS
                {
                    Self::EssexCrystalMasterwork
                } else {
                    Self::ReverseCharacterIntaglio
                }
            }
        }
    }

    /// Numeric tier rank (`0` = `None`, `3` = `EssexCrystalMasterwork`).
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::None => 0,
            Self::FrontSignetIntaglio => 1,
            Self::ReverseCharacterIntaglio => 2,
            Self::EssexCrystalMasterwork => 3,
        }
    }

    /// Canonical lowercase identifier slug.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::FrontSignetIntaglio => "front_signet_intaglio",
            Self::ReverseCharacterIntaglio => "reverse_character_intaglio",
            Self::EssexCrystalMasterwork => "essex_crystal_masterwork",
        }
    }

    /// Returns `true` when the carving is placed on the reverse pavilion face.
    #[must_use]
    pub const fn is_reverse_carved(self) -> bool {
        matches!(
            self,
            Self::ReverseCharacterIntaglio | Self::EssexCrystalMasterwork
        )
    }

    /// Returns `true` when unlocking this tier requires a permanent Master
    /// Intaglio Schematic in [`crate::model::LapidaryGrimoire`].
    #[must_use]
    pub const fn requires_master_schematic(self) -> bool {
        matches!(self, Self::EssexCrystalMasterwork)
    }
}

/// Complete deterministic output of the optical ascendancy formula.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AscendancyScore {
    pub raw_positive_bps: u16,
    pub windowing_deduction_bps: u16,
    pub final_bps: u16,
    pub grade: AscendancyGrade,
    pub bonuses: AscendancyStatBonus,
}

/// Clamps any `u16` value to `0..=BPS_SCALE`.
#[must_use]
pub const fn clamp_bps(val: u16) -> u16 {
    if val > BPS_SCALE { BPS_SCALE } else { val }
}

fn unit_f64_to_bps(value: f64) -> u16 {
    if !value.is_finite() {
        return 0;
    }
    let clamped = value.clamp(0.0, 1.0);
    let scaled = (clamped * f64::from(BPS_SCALE)).round();
    if scaled <= 0.0 {
        0
    } else if scaled >= f64::from(BPS_SCALE) {
        BPS_SCALE
    } else {
        scaled as u16
    }
}

/// Saturating, monotonic piecewise-linear carat contribution in `0..=10_000` BPS.
///
/// `carat_centi` represents hundredths of a carat (`100` = `1.00 ct`).
#[must_use]
pub const fn carat_bonus_bps(carat_centi: u32) -> u16 {
    if carat_centi <= 100 {
        (carat_centi * 30) as u16
    } else if carat_centi <= 300 {
        (3_000 + (carat_centi - 100) * 20) as u16
    } else if carat_centi <= 600 {
        (7_000 + (carat_centi - 300) * 10) as u16
    } else {
        BPS_SCALE
    }
}

/// Evaluates the optical ascendancy score using the default BPS weight profile.
#[must_use]
pub const fn compute_ascendancy_score(
    material_tier: MaterialTier,
    carat_centi: u32,
    metrics: OpticalMetricsBps,
) -> AscendancyScore {
    compute_ascendancy_score_with_weights(
        material_tier,
        carat_centi,
        metrics,
        AscendancyWeightsBps {
            material_weight: 1_500,
            carat_weight: 1_000,
            iso_weight: 2_500,
            cos_weight: 2_000,
            fire_weight: 1_500,
            scintillation_weight: 1_500,
            windowing_penalty_weight: 3_500,
        },
    )
}

/// Evaluates the optical ascendancy score using an explicit BPS weight profile.
///
/// Uses widened `u64` integer arithmetic with clamping so output `final_bps` is
/// always in `0..=10_000` and strictly monotone with respect to inputs.
#[must_use]
pub const fn compute_ascendancy_score_with_weights(
    material_tier: MaterialTier,
    carat_centi: u32,
    metrics: OpticalMetricsBps,
    weights: AscendancyWeightsBps,
) -> AscendancyScore {
    let m = metrics.clamped();
    let mat_bps = material_tier.tier_score_bps() as u64;
    let car_bps = carat_bonus_bps(carat_centi) as u64;

    let pos_num = mat_bps * (weights.material_weight as u64)
        + car_bps * (weights.carat_weight as u64)
        + (m.iso_bps as u64) * (weights.iso_weight as u64)
        + (m.cos_bps as u64) * (weights.cos_weight as u64)
        + (m.fire_bps as u64) * (weights.fire_weight as u64)
        + (m.scintillation_bps as u64) * (weights.scintillation_weight as u64);
    let raw_pos_u64 = pos_num / BPS_SCALE_U64;
    let raw_positive_bps = if raw_pos_u64 > BPS_SCALE_U64 {
        BPS_SCALE
    } else {
        raw_pos_u64 as u16
    };

    let pen_num = (m.windowing_penalty_bps as u64) * (weights.windowing_penalty_weight as u64);
    let pen_u64 = pen_num / BPS_SCALE_U64;
    let windowing_deduction_bps = if pen_u64 > BPS_SCALE_U64 {
        BPS_SCALE
    } else {
        pen_u64 as u16
    };

    let final_bps = raw_positive_bps.saturating_sub(windowing_deduction_bps);
    let grade = AscendancyGrade::from_score_bps(final_bps);
    let bonuses = grade.stat_bonus();

    AscendancyScore {
        raw_positive_bps,
        windowing_deduction_bps,
        final_bps,
        grade,
        bonuses,
    }
}

/// Format legality split separating competitive parity formats from forged play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatLegalityMode {
    /// Competitive parity format: forged stat/ability bonuses are zeroed while
    /// cosmetic shimmer tier and grade display remain preserved.
    TournamentNormalized,
    /// Roguelike, PvPvE, or Rule-0 forged format: full ascendancy bonuses apply.
    ForgedVariantAllowed,
}

impl FormatLegalityMode {
    /// Returns `true` when forged gameplay bonuses are enabled.
    #[must_use]
    pub const fn allows_forged(self) -> bool {
        matches!(self, Self::ForgedVariantAllowed)
    }
}

/// A gem-forged variant card produced at the Lapidary Bench.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForgedVariantCard {
    pub instance_id: u64,
    pub base_card_id: String,
    pub design_id: LearnedDesignId,
    pub species: MineralSpecies,
    pub material_tier: MaterialTier,
    pub carat_centi: u32,
    pub optics: OpticalMetricsBps,
    pub score: AscendancyScore,
    pub provenance: CardProvenance,
}

impl ForgedVariantCard {
    /// Constructs a new forged variant card from a cut mineral and design.
    #[must_use]
    pub fn new(
        instance_id: u64,
        base_card_id: impl Into<String>,
        design_id: LearnedDesignId,
        species: MineralSpecies,
        material_tier: MaterialTier,
        carat_centi: u32,
        optics: OpticalMetricsBps,
    ) -> Self {
        let clamped_optics = optics.clamped();
        let score = compute_ascendancy_score(material_tier, carat_centi, clamped_optics);
        Self {
            instance_id,
            base_card_id: base_card_id.into(),
            design_id,
            species,
            material_tier,
            carat_centi,
            optics: clamped_optics,
            score,
            provenance: CardProvenance::ForgedVariant,
        }
    }

    /// Projects this card's effective gameplay stats for a format toggle.
    #[must_use]
    pub fn normalize_for_format(&self, format_allows_forged: bool) -> EffectiveCardStats {
        normalize_for_format(self, format_allows_forged)
    }

    /// Resolves this forged card's Peak [`IntaglioTier`] based on its
    /// ascendancy grade, measured optics, and whether the owner holds an
    /// Essex-capable Master Intaglio Schematic in their grimoire.
    #[must_use]
    pub const fn intaglio_tier(&self, has_master_schematic: bool) -> IntaglioTier {
        IntaglioTier::from_ascendancy(self.score.grade, has_master_schematic, self.optics)
    }
}

/// Effective stats visible to a match rules engine after applying format
/// normalization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectiveCardStats {
    pub base_card_id: String,
    pub power_bonus: i8,
    pub toughness_bonus: i8,
    pub ability_slots: u8,
    pub shimmer_tier: u8,
    pub forged_active: bool,
    pub grade: AscendancyGrade,
    pub cosmetic_grade_preserved: bool,
}

/// Projects a [`ForgedVariantCard`] into format-legal effective stats.
///
/// When `format_allows_forged` is `false` (tournament-normalized mode), all
/// stat and ability-slot bonuses are strictly zeroed while visual shimmer tier
/// and ascendancy badge remain intact.
#[must_use]
pub fn normalize_for_format(
    card: &ForgedVariantCard,
    format_allows_forged: bool,
) -> EffectiveCardStats {
    if format_allows_forged {
        EffectiveCardStats {
            base_card_id: card.base_card_id.clone(),
            power_bonus: card.score.bonuses.power_bonus,
            toughness_bonus: card.score.bonuses.toughness_bonus,
            ability_slots: card.score.bonuses.ability_slots,
            shimmer_tier: card.score.bonuses.shimmer_tier,
            forged_active: true,
            grade: card.score.grade,
            cosmetic_grade_preserved: true,
        }
    } else {
        EffectiveCardStats {
            base_card_id: card.base_card_id.clone(),
            power_bonus: 0,
            toughness_bonus: 0,
            ability_slots: 0,
            shimmer_tier: card.score.bonuses.shimmer_tier,
            forged_active: false,
            grade: card.score.grade,
            cosmetic_grade_preserved: true,
        }
    }
}
