//! Six card style treatments with deterministic `reduced_motion` accessibility fallbacks
//! and procedural SVG overlay rendering.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::{ComplianceTag, CosmeticRarity, escape_xml};

/// The 6 supported card frame / finish style treatments.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum CardStyleTreatment {
    #[default]
    Standard,
    ParallaxFoil,
    Borderless,
    ShowcasePlanetary,
    EtchedBrass,
    HologramStellaron,
}

impl CardStyleTreatment {
    /// All 6 treatments in canonical order.
    pub const ALL: [Self; 6] = [
        Self::Standard,
        Self::ParallaxFoil,
        Self::Borderless,
        Self::ShowcasePlanetary,
        Self::EtchedBrass,
        Self::HologramStellaron,
    ];

    /// Stable string identifier for the treatment.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Standard => "style.standard",
            Self::ParallaxFoil => "style.parallax_foil",
            Self::Borderless => "style.borderless",
            Self::ShowcasePlanetary => "style.showcase_planetary",
            Self::EtchedBrass => "style.etched_brass",
            Self::HologramStellaron => "style.hologram_stellaron",
        }
    }

    /// Looks up a treatment by its stable catalog identifier.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.id() == id)
    }

    /// Human-readable name.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::ParallaxFoil => "Parallax Foil",
            Self::Borderless => "Borderless",
            Self::ShowcasePlanetary => "Showcase Planetary",
            Self::EtchedBrass => "Etched Brass",
            Self::HologramStellaron => "Hologram Stellaron",
        }
    }
}

/// Static accessibility configuration used when `reduced_motion` is enabled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReducedMotionStyle {
    pub overlay_tag: String,
    pub static_sheen_opacity_bps: u16,
    pub max_parallax_depth_bps: u16,
}

/// Catalog specification for one card style treatment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardStyleSpec {
    pub treatment: CardStyleTreatment,
    pub id: String,
    pub name: String,
    pub description: String,
    pub shader_tag: String,
    pub defs_prefix: String,
    pub parallax_depth_bps: u16,
    pub foil_intensity_bps: u16,
    pub frame_inset_bps: u16,
    pub animated: bool,
    pub reduced_motion_fallback: ReducedMotionStyle,
    pub rarity: CosmeticRarity,
    pub compliance: ComplianceTag,
    pub unlocked_by_default: bool,
}

/// Effective resolved parameters for rendering a card style after applying `reduced_motion`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectiveCardStyle {
    pub treatment: CardStyleTreatment,
    pub shader_tag: String,
    pub parallax_depth_bps: u16,
    pub foil_intensity_bps: u16,
    pub frame_inset_bps: u16,
    pub animation_enabled: bool,
    pub reduced_motion_applied: bool,
}

/// Returns specifications for all 6 card style treatments.
#[must_use]
pub fn default_card_styles() -> Vec<CardStyleSpec> {
    vec![
        CardStyleSpec {
            treatment: CardStyleTreatment::Standard,
            id: CardStyleTreatment::Standard.id().to_string(),
            name: "Standard".to_string(),
            description: "Crisp matte card frame with zero motion overhead.".to_string(),
            shader_tag: "card_standard_matte".to_string(),
            defs_prefix: "sty-std".to_string(),
            parallax_depth_bps: 0,
            foil_intensity_bps: 0,
            frame_inset_bps: 360,
            animated: false,
            reduced_motion_fallback: ReducedMotionStyle {
                overlay_tag: "card_standard_matte".to_string(),
                static_sheen_opacity_bps: 0,
                max_parallax_depth_bps: 0,
            },
            rarity: CosmeticRarity::Common,
            compliance: ComplianceTag::commercial("style.standard"),
            unlocked_by_default: true,
        },
        CardStyleSpec {
            treatment: CardStyleTreatment::ParallaxFoil,
            id: CardStyleTreatment::ParallaxFoil.id().to_string(),
            name: "Parallax Foil".to_string(),
            description: "Layered depth shift with diagonal iridescent foil sweep.".to_string(),
            shader_tag: "card_parallax_foil".to_string(),
            defs_prefix: "sty-pfoil".to_string(),
            parallax_depth_bps: 420,
            foil_intensity_bps: 6500,
            frame_inset_bps: 320,
            animated: true,
            reduced_motion_fallback: ReducedMotionStyle {
                overlay_tag: "card_parallax_foil_static".to_string(),
                static_sheen_opacity_bps: 2200,
                max_parallax_depth_bps: 0,
            },
            rarity: CosmeticRarity::Uncommon,
            compliance: ComplianceTag::commercial("style.standard"),
            unlocked_by_default: true,
        },
        CardStyleSpec {
            treatment: CardStyleTreatment::Borderless,
            id: CardStyleTreatment::Borderless.id().to_string(),
            name: "Borderless".to_string(),
            description: "Full-bleed artwork extending cleanly to rounded card edges.".to_string(),
            shader_tag: "card_borderless_clean".to_string(),
            defs_prefix: "sty-borderless".to_string(),
            parallax_depth_bps: 120,
            foil_intensity_bps: 1800,
            frame_inset_bps: 0,
            animated: false,
            reduced_motion_fallback: ReducedMotionStyle {
                overlay_tag: "card_borderless_clean".to_string(),
                static_sheen_opacity_bps: 1200,
                max_parallax_depth_bps: 0,
            },
            rarity: CosmeticRarity::Rare,
            compliance: ComplianceTag::commercial("style.standard"),
            unlocked_by_default: false,
        },
        CardStyleSpec {
            treatment: CardStyleTreatment::ShowcasePlanetary,
            id: CardStyleTreatment::ShowcasePlanetary.id().to_string(),
            name: "Showcase Planetary".to_string(),
            description: "Filigree orbital bezel and horizon vignette tuned per world.".to_string(),
            shader_tag: "card_showcase_planetary".to_string(),
            defs_prefix: "sty-planetary".to_string(),
            parallax_depth_bps: 300,
            foil_intensity_bps: 4200,
            frame_inset_bps: 180,
            animated: true,
            reduced_motion_fallback: ReducedMotionStyle {
                overlay_tag: "card_showcase_planetary_static".to_string(),
                static_sheen_opacity_bps: 2000,
                max_parallax_depth_bps: 0,
            },
            rarity: CosmeticRarity::Rare,
            compliance: ComplianceTag::commercial("style.standard"),
            unlocked_by_default: false,
        },
        CardStyleSpec {
            treatment: CardStyleTreatment::EtchedBrass,
            id: CardStyleTreatment::EtchedBrass.id().to_string(),
            name: "Etched Brass".to_string(),
            description: "Brushed antique gold metallic bevels with low-glare specular grooves."
                .to_string(),
            shader_tag: "card_etched_brass".to_string(),
            defs_prefix: "sty-brass".to_string(),
            parallax_depth_bps: 180,
            foil_intensity_bps: 5400,
            frame_inset_bps: 260,
            animated: true,
            reduced_motion_fallback: ReducedMotionStyle {
                overlay_tag: "card_etched_brass_static".to_string(),
                static_sheen_opacity_bps: 2400,
                max_parallax_depth_bps: 0,
            },
            rarity: CosmeticRarity::Mythic,
            compliance: ComplianceTag::commercial("style.standard"),
            unlocked_by_default: false,
        },
        CardStyleSpec {
            treatment: CardStyleTreatment::HologramStellaron,
            id: CardStyleTreatment::HologramStellaron.id().to_string(),
            name: "Hologram Stellaron".to_string(),
            description: "Prismatic holographic scanlines and pulsing stellar core shimmer."
                .to_string(),
            shader_tag: "card_hologram_stellaron".to_string(),
            defs_prefix: "sty-holo".to_string(),
            parallax_depth_bps: 650,
            foil_intensity_bps: 8800,
            frame_inset_bps: 120,
            animated: true,
            reduced_motion_fallback: ReducedMotionStyle {
                overlay_tag: "card_hologram_stellaron_static".to_string(),
                static_sheen_opacity_bps: 2500,
                max_parallax_depth_bps: 0,
            },
            rarity: CosmeticRarity::Signature,
            compliance: ComplianceTag::commercial("style.standard"),
            unlocked_by_default: false,
        },
    ]
}

/// Resolves effective rendering parameters for `treatment` given the user's `reduced_motion` setting.
#[must_use]
pub fn resolve_effective_style(
    treatment: CardStyleTreatment,
    reduced_motion: bool,
) -> EffectiveCardStyle {
    let spec = default_card_styles()
        .into_iter()
        .find(|s| s.treatment == treatment)
        .unwrap_or_else(|| default_card_styles().remove(0));

    if reduced_motion {
        EffectiveCardStyle {
            treatment,
            shader_tag: spec.reduced_motion_fallback.overlay_tag,
            parallax_depth_bps: spec
                .parallax_depth_bps
                .min(spec.reduced_motion_fallback.max_parallax_depth_bps),
            foil_intensity_bps: spec
                .foil_intensity_bps
                .min(spec.reduced_motion_fallback.static_sheen_opacity_bps),
            frame_inset_bps: spec.frame_inset_bps,
            animation_enabled: false,
            reduced_motion_applied: true,
        }
    } else {
        EffectiveCardStyle {
            treatment,
            shader_tag: spec.shader_tag,
            parallax_depth_bps: spec.parallax_depth_bps,
            foil_intensity_bps: spec.foil_intensity_bps,
            frame_inset_bps: spec.frame_inset_bps,
            animation_enabled: spec.animated,
            reduced_motion_applied: false,
        }
    }
}

/// Renders a self-contained procedural SVG overlay matching a card style treatment.
///
/// When `reduced_motion` is `true`, no `<animate>` or `<animateTransform>` nodes are emitted.
#[must_use]
pub fn render_style_overlay_svg(
    treatment: CardStyleTreatment,
    card_id_suffix: &str,
    width: u32,
    height: u32,
    reduced_motion: bool,
) -> String {
    let w = width.clamp(100, crate::MAX_SVG_DIM);
    let h = height.clamp(140, crate::MAX_SVG_DIM);
    let spec = default_card_styles()
        .into_iter()
        .find(|s| s.treatment == treatment)
        .unwrap_or_else(|| default_card_styles().remove(0));
    let effective = resolve_effective_style(treatment, reduced_motion);
    let prefix = format!(
        "{}-{}",
        escape_xml(&spec.defs_prefix),
        escape_xml(card_id_suffix)
    );
    let shader = escape_xml(&effective.shader_tag);
    let opacity = f64::from(effective.foil_intensity_bps) / 10_000.0;

    let mut svg = String::with_capacity(1024);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" data-style=\"{shader}\" data-defs-prefix=\"{prefix}\" data-reduced-motion=\"{reduced_motion}\">"
    );
    let _ = writeln!(svg, "  <defs>");
    let (c1, c2) = match treatment {
        CardStyleTreatment::Standard => ("#ffffff", "#d0d0d0"),
        CardStyleTreatment::ParallaxFoil => ("#7ee8fa", "#ff8fd4"),
        CardStyleTreatment::Borderless => ("#ffffff", "#88c9ff"),
        CardStyleTreatment::ShowcasePlanetary => ("#f5d79b", "#5897d4"),
        CardStyleTreatment::EtchedBrass => ("#f0c879", "#8d6334"),
        CardStyleTreatment::HologramStellaron => ("#7ef0ff", "#c47aff"),
    };
    let _ = writeln!(
        svg,
        "    <linearGradient id=\"{prefix}-sheen\" x1=\"0%\" y1=\"0%\" x2=\"100%\" y2=\"100%\">"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"0%\" stop-color=\"{c1}\" stop-opacity=\"0\"/>"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"50%\" stop-color=\"{c1}\" stop-opacity=\"{opacity:.3}\"/>"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"100%\" stop-color=\"{c2}\" stop-opacity=\"0\"/>"
    );
    let _ = writeln!(svg, "    </linearGradient>");
    let _ = writeln!(svg, "  </defs>");

    if effective.foil_intensity_bps > 0 {
        let _ = writeln!(
            svg,
            "  <rect x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\" rx=\"12\" fill=\"url(#{prefix}-sheen)\"/>"
        );
    }
    if treatment == CardStyleTreatment::EtchedBrass
        || treatment == CardStyleTreatment::ShowcasePlanetary
    {
        let _ = writeln!(
            svg,
            "  <rect x=\"6\" y=\"6\" width=\"{}\" height=\"{}\" rx=\"10\" fill=\"none\" stroke=\"{c1}\" stroke-width=\"2\" stroke-opacity=\"0.75\"/>",
            w - 12,
            h - 12
        );
    }
    if treatment == CardStyleTreatment::HologramStellaron {
        let _ = writeln!(
            svg,
            "  <line x1=\"0\" y1=\"{}\" x2=\"{w}\" y2=\"{}\" stroke=\"{c1}\" stroke-opacity=\"0.4\" stroke-width=\"2\">",
            h / 3,
            h / 3
        );
        if effective.animation_enabled {
            let _ = writeln!(
                svg,
                "    <animate attributeName=\"y1\" values=\"0;{h};0\" dur=\"6s\" repeatCount=\"indefinite\"/>"
            );
            let _ = writeln!(
                svg,
                "    <animate attributeName=\"y2\" values=\"0;{h};0\" dur=\"6s\" repeatCount=\"indefinite\"/>"
            );
        }
        let _ = writeln!(svg, "  </line>");
    } else if effective.animation_enabled {
        let _ = writeln!(
            svg,
            "  <rect x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\" rx=\"12\" fill=\"none\" stroke=\"{c2}\" stroke-opacity=\"0.3\" stroke-width=\"1.5\"><animate attributeName=\"stroke-opacity\" values=\"0.15;0.55;0.15\" dur=\"4s\" repeatCount=\"indefinite\"/></rect>"
        );
    }
    let _ = writeln!(svg, "</svg>");
    svg
}
