#![forbid(unsafe_code)]
//! Abstract cross-pillar style fusion engine.
//!
//! Blends normalized weights across five trademark-free aesthetic pillars so
//! generated visual, garment, lighting, and audio prompts share a cohesive
//! silhouette and material vocabulary without referencing external franchise or
//! character names.

use std::cmp::Ordering;
use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Five abstract aesthetic pillars combined by the prompt forge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StylePillar {
    /// Clean cel-PBR readability, astral geometric filigree, luminous trim.
    CosmicRailElegance,
    /// Sculpted tactical straps, articulated layers, acoustic frequency VFX.
    ResonantKineticCraft,
    /// Aristocratic scalloped floral lace, garter hardware, chiaroscuro lighting.
    VictorianNoirBaroque,
    /// Crisp silhouette readability, painterly horizons, starry-void parallax rifts.
    ElementalRiftOptics,
    /// Matte technical weaves contrasted against glossy vinyl and metal accents.
    UrbanTactileContrast,
}

impl StylePillar {
    /// Canonical ordered list of all five pillars.
    pub const ALL: [Self; 5] = [
        Self::CosmicRailElegance,
        Self::ResonantKineticCraft,
        Self::VictorianNoirBaroque,
        Self::ElementalRiftOptics,
        Self::UrbanTactileContrast,
    ];

    /// Display label describing the abstract craft pillar (trademark-free).
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::CosmicRailElegance => "Cosmic Sci-Fantasy Rail Elegance",
            Self::ResonantKineticCraft => "Resonant Kinetic Tactical Craft",
            Self::VictorianNoirBaroque => "Victorian-Noir Baroque Silver Tailoring",
            Self::ElementalRiftOptics => "Elemental Horizon & Abyssal Rift Optics",
            Self::UrbanTactileContrast => "Urban-Tactile Material Contrast",
        }
    }

    /// Abstract visual motif descriptor for 2D/3D prompt clauses.
    #[must_use]
    pub const fn visual_descriptor(self) -> &'static str {
        match self {
            Self::CosmicRailElegance => {
                "clean cel-PBR readability, astral geometric filigree, balanced astronomical symmetry"
            }
            Self::ResonantKineticCraft => {
                "sculpted tactical straps, articulated layered silhouettes, crisp acoustic frequency arcs"
            }
            Self::VictorianNoirBaroque => {
                "aristocratic scalloped floral lace, tailored corset seams, ornate garter hardware, delicate crests"
            }
            Self::ElementalRiftOptics => {
                "crisp heroic silhouette readability, painterly horizon separation, multi-layer starry-void parallax rifts"
            }
            Self::UrbanTactileContrast => {
                "bold graphic color-blocking, asymmetric streetwear draping, oversized utility clasps and buckles"
            }
        }
    }

    /// Abstract surface/material descriptor.
    #[must_use]
    pub const fn material_descriptor(self) -> &'static str {
        match self {
            Self::CosmicRailElegance => {
                "satin porcelain plates, brushed champagne brass trim, translucent star-glass inlays"
            }
            Self::ResonantKineticCraft => {
                "ribbed ballistic fabric, matte composite buckles, anodized gunmetal fasteners"
            }
            Self::VictorianNoirBaroque => {
                "matte velvet brocade, fine silver-thread embroidery, sheer organza cuffs, lacquered pewter clasps"
            }
            Self::ElementalRiftOptics => {
                "iridescent prism enamel, nebula-tinted translucent silk, opalescent crystal facets, deep-space matte core"
            }
            Self::UrbanTactileContrast => {
                "matte technical weaves contrasted against glossy vinyl trims, rubberized soles, brushed chrome zippers"
            }
        }
    }

    /// Abstract lighting descriptor.
    #[must_use]
    pub const fn lighting_descriptor(self) -> &'static str {
        match self {
            Self::CosmicRailElegance => {
                "clean cool key light paired with warm champagne rim highlights"
            }
            Self::ResonantKineticCraft => {
                "high-contrast directional rim separation with subtle harmonic edge luminescence"
            }
            Self::VictorianNoirBaroque => {
                "dramatic chiaroscuro lighting with crisp moonlight silver bounce"
            }
            Self::ElementalRiftOptics => {
                "luminous atmospheric horizon beam against deep indigo-violet rift backlighting"
            }
            Self::UrbanTactileContrast => {
                "crisp studio three-point lighting with controlled specular sheen on glossy accents"
            }
        }
    }

    /// Abstract audio/instrumentation descriptor.
    #[must_use]
    pub const fn audio_descriptor(self) -> &'static str {
        match self {
            Self::CosmicRailElegance => {
                "shimmering celestial harp harmonics, crystalline chime ostinatos, sweeping symphonic strings"
            }
            Self::ResonantKineticCraft => {
                "tight syncopated percussive transients, resonant sub-bass swells, bowed metallic overtones"
            }
            Self::VictorianNoirBaroque => {
                "chamber harpsichord counterpoint, brooding low cello pedal tones, subtle clockwork ticking"
            }
            Self::ElementalRiftOptics => {
                "airy woodwind horizon motifs, glass-harmonica swells, spacious cavern reverb tails"
            }
            Self::UrbanTactileContrast => {
                "crisp breakbeat drums, warm analog synth basslines, tactile filtered percussion"
            }
        }
    }
}

impl fmt::Display for StylePillar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Raw non-negative style weights across the five pillars.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StyleWeights {
    pub cosmic_rail: f32,
    pub resonant_kinetic: f32,
    pub victorian_noir: f32,
    pub elemental_rift: f32,
    pub urban_tactile: f32,
}

impl StyleWeights {
    /// Constructs a validated raw weight vector.
    pub fn new(
        cosmic_rail: f32,
        resonant_kinetic: f32,
        victorian_noir: f32,
        elemental_rift: f32,
        urban_tactile: f32,
    ) -> Result<Self, StyleFusionError> {
        let weights = Self {
            cosmic_rail,
            resonant_kinetic,
            victorian_noir,
            elemental_rift,
            urban_tactile,
        };
        let _normalized = weights.normalized()?;
        Ok(weights)
    }

    /// Returns the weight associated with `pillar`.
    #[must_use]
    pub const fn weight_of(&self, pillar: StylePillar) -> f32 {
        match pillar {
            StylePillar::CosmicRailElegance => self.cosmic_rail,
            StylePillar::ResonantKineticCraft => self.resonant_kinetic,
            StylePillar::VictorianNoirBaroque => self.victorian_noir,
            StylePillar::ElementalRiftOptics => self.elemental_rift,
            StylePillar::UrbanTactileContrast => self.urban_tactile,
        }
    }

    /// Validates and normalizes weights so they sum to `1.0`.
    pub fn normalized(&self) -> Result<NormalizedStyleWeights, StyleFusionError> {
        let pairs = [
            (StylePillar::CosmicRailElegance, self.cosmic_rail),
            (StylePillar::ResonantKineticCraft, self.resonant_kinetic),
            (StylePillar::VictorianNoirBaroque, self.victorian_noir),
            (StylePillar::ElementalRiftOptics, self.elemental_rift),
            (StylePillar::UrbanTactileContrast, self.urban_tactile),
        ];

        let mut sum = 0.0f64;
        for (pillar, value) in pairs {
            if !value.is_finite() {
                return Err(StyleFusionError::NonFiniteWeight { pillar });
            }
            if value < 0.0 {
                return Err(StyleFusionError::NegativeWeight { pillar, value });
            }
            sum += f64::from(value);
        }

        if sum <= 0.0 {
            return Err(StyleFusionError::ZeroTotalWeight);
        }

        let norm = |v: f32| (f64::from(v) / sum) as f32;
        Ok(NormalizedStyleWeights {
            cosmic_rail: norm(self.cosmic_rail),
            resonant_kinetic: norm(self.resonant_kinetic),
            victorian_noir: norm(self.victorian_noir),
            elemental_rift: norm(self.elemental_rift),
            urban_tactile: norm(self.urban_tactile),
        })
    }

    /// Preset favoring astral-rail elegance and luminous optics.
    #[must_use]
    pub const fn astral_opera() -> Self {
        Self {
            cosmic_rail: 0.45,
            resonant_kinetic: 0.15,
            victorian_noir: 0.15,
            elemental_rift: 0.20,
            urban_tactile: 0.05,
        }
    }

    /// Preset favoring baroque velvet, lace filigree, and dramatic chiaroscuro.
    #[must_use]
    pub const fn noir_baroque() -> Self {
        Self {
            cosmic_rail: 0.15,
            resonant_kinetic: 0.10,
            victorian_noir: 0.50,
            elemental_rift: 0.15,
            urban_tactile: 0.10,
        }
    }

    /// Preset favoring articulated tactical craft and kinetic silhouette clarity.
    #[must_use]
    pub const fn kinetic_vanguard() -> Self {
        Self {
            cosmic_rail: 0.20,
            resonant_kinetic: 0.45,
            victorian_noir: 0.05,
            elemental_rift: 0.15,
            urban_tactile: 0.15,
        }
    }

    /// Preset favoring deep-space starry-void parallax and horizon lighting.
    #[must_use]
    pub const fn abyssal_elegy() -> Self {
        Self {
            cosmic_rail: 0.20,
            resonant_kinetic: 0.15,
            victorian_noir: 0.15,
            elemental_rift: 0.45,
            urban_tactile: 0.05,
        }
    }

    /// Preset favoring matte-vs-gloss streetwear contrast and graphic hardware.
    #[must_use]
    pub const fn urban_oracle() -> Self {
        Self {
            cosmic_rail: 0.15,
            resonant_kinetic: 0.25,
            victorian_noir: 0.05,
            elemental_rift: 0.10,
            urban_tactile: 0.45,
        }
    }

    /// Equal five-pillar reference blend.
    #[must_use]
    pub const fn balanced_pentad() -> Self {
        Self {
            cosmic_rail: 0.20,
            resonant_kinetic: 0.20,
            victorian_noir: 0.20,
            elemental_rift: 0.20,
            urban_tactile: 0.20,
        }
    }
}

/// Validated style weights normalized to sum to `1.0`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormalizedStyleWeights {
    pub cosmic_rail: f32,
    pub resonant_kinetic: f32,
    pub victorian_noir: f32,
    pub elemental_rift: f32,
    pub urban_tactile: f32,
}

impl NormalizedStyleWeights {
    /// Returns the normalized weight associated with `pillar`.
    #[must_use]
    pub const fn weight_of(&self, pillar: StylePillar) -> f32 {
        match pillar {
            StylePillar::CosmicRailElegance => self.cosmic_rail,
            StylePillar::ResonantKineticCraft => self.resonant_kinetic,
            StylePillar::VictorianNoirBaroque => self.victorian_noir,
            StylePillar::ElementalRiftOptics => self.elemental_rift,
            StylePillar::UrbanTactileContrast => self.urban_tactile,
        }
    }

    /// Sum of normalized components (approximately `1.0`).
    #[must_use]
    pub fn sum(&self) -> f32 {
        self.cosmic_rail
            + self.resonant_kinetic
            + self.victorian_noir
            + self.elemental_rift
            + self.urban_tactile
    }
}

/// Single ranked pillar contribution inside a blended profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PillarContribution {
    pub pillar: StylePillar,
    /// Rounded percentage share (`0.0..=100.0`) quantized to 2 decimals for stability.
    pub percentage: f32,
    /// Normalized share (`0.0..=1.0`).
    pub weight: f32,
}

/// Synthesized trademark-free aesthetic guidance derived from [`StyleWeights`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlendedStyleProfile {
    pub normalized: NormalizedStyleWeights,
    pub ranked_pillars: Vec<PillarContribution>,
    pub visual_clause: String,
    pub material_clause: String,
    pub lighting_clause: String,
    pub audio_clause: String,
    pub negative_guardrails: Vec<String>,
}

/// Errors returned by [`StyleWeights`] and [`StyleFusionEngine`].
#[derive(Debug, Error, PartialEq)]
pub enum StyleFusionError {
    #[error("style weight for pillar '{pillar}' must be finite")]
    NonFiniteWeight { pillar: StylePillar },
    #[error("style weight for pillar '{pillar}' must be non-negative, got {value}")]
    NegativeWeight { pillar: StylePillar, value: f32 },
    #[error("style weights must not sum to zero")]
    ZeroTotalWeight,
    #[error("active pillar threshold must be within [0.0, 1.0], got {0}")]
    InvalidThreshold(f32),
}

/// Stateless deterministic style fusion engine.
#[derive(Debug, Clone, Copy)]
pub struct StyleFusionEngine {
    min_active_weight: f32,
}

impl Default for StyleFusionEngine {
    fn default() -> Self {
        Self {
            min_active_weight: 0.05,
        }
    }
}

impl StyleFusionEngine {
    /// Creates a fusion engine that includes pillars whose normalized weight is
    /// at least `min_active_weight`.
    pub fn with_min_active_weight(min_active_weight: f32) -> Result<Self, StyleFusionError> {
        if !min_active_weight.is_finite() || !(0.0..=1.0).contains(&min_active_weight) {
            return Err(StyleFusionError::InvalidThreshold(min_active_weight));
        }
        Ok(Self { min_active_weight })
    }

    /// Blends normalized pillar weights into deterministic visual, material,
    /// lighting, and audio prompt clauses.
    pub fn blend(&self, weights: &StyleWeights) -> Result<BlendedStyleProfile, StyleFusionError> {
        let normalized = weights.normalized()?;

        let mut ranked: Vec<PillarContribution> = StylePillar::ALL
            .into_iter()
            .map(|pillar| {
                let weight = normalized.weight_of(pillar);
                let percentage = (weight * 10_000.0).round() / 100.0;
                PillarContribution {
                    pillar,
                    percentage,
                    weight,
                }
            })
            .filter(|item| item.weight >= self.min_active_weight)
            .collect();

        if ranked.is_empty() {
            // Fall back to the single dominant pillar deterministically.
            let mut all: Vec<PillarContribution> = StylePillar::ALL
                .into_iter()
                .map(|pillar| {
                    let weight = normalized.weight_of(pillar);
                    let percentage = (weight * 10_000.0).round() / 100.0;
                    PillarContribution {
                        pillar,
                        percentage,
                        weight,
                    }
                })
                .collect();
            all.sort_by(compare_contribution_desc);
            if let Some(top) = all.into_iter().next() {
                ranked.push(top);
            }
        } else {
            ranked.sort_by(compare_contribution_desc);
        }

        let visual_clause = ranked
            .iter()
            .map(|item| {
                format!(
                    "{} ({:.0}%)",
                    item.pillar.visual_descriptor(),
                    item.percentage
                )
            })
            .collect::<Vec<_>>()
            .join("; ");

        let material_clause = ranked
            .iter()
            .map(|item| item.pillar.material_descriptor())
            .collect::<Vec<_>>()
            .join("; ");

        let lighting_clause = ranked
            .iter()
            .take(3)
            .map(|item| item.pillar.lighting_descriptor())
            .collect::<Vec<_>>()
            .join("; ");

        let audio_clause = ranked
            .iter()
            .take(3)
            .map(|item| item.pillar.audio_descriptor())
            .collect::<Vec<_>>()
            .join("; ");

        let negative_guardrails = vec![
            "copied franchise silhouettes".to_owned(),
            "recognizable third-party logos or watermarks".to_owned(),
            "muddy noisy micro-detail obscuring silhouette readability".to_owned(),
            "unplanned text glyphs or fake typography".to_owned(),
            "blown-out clipping highlights or crushed flat shadows".to_owned(),
        ];

        Ok(BlendedStyleProfile {
            normalized,
            ranked_pillars: ranked,
            visual_clause,
            material_clause,
            lighting_clause,
            audio_clause,
            negative_guardrails,
        })
    }
}

fn compare_contribution_desc(a: &PillarContribution, b: &PillarContribution) -> Ordering {
    b.weight
        .total_cmp(&a.weight)
        .then_with(|| a.pillar.cmp(&b.pillar))
}
