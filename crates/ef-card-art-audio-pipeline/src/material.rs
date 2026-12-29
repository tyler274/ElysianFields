//! Procedural WUBRG/Multicolor/Colorless/HSR-Path card frame, anisotropic foil sheen,
//! and translucent sheer/fishnet hosiery shader material recipes for 3D animated summons.

use serde::{Deserialize, Serialize};

/// Standard five-color mana palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaColor {
    /// White.
    White,
    /// Blue.
    Blue,
    /// Black.
    Black,
    /// Red.
    Red,
    /// Green.
    Green,
}

impl ManaColor {
    /// Primary frame hex color for this mana identity.
    #[must_use]
    pub const fn primary_hex(self) -> &'static str {
        match self {
            Self::White => "#e8e3d3",
            Self::Blue => "#2a6ea6",
            Self::Black => "#26232d",
            Self::Red => "#b43d32",
            Self::Green => "#2f744c",
        }
    }

    /// Accent trim hex color for this mana identity.
    #[must_use]
    pub const fn accent_hex(self) -> &'static str {
        match self {
            Self::White => "#c9b37c",
            Self::Blue => "#7cc4f0",
            Self::Black => "#8d74a8",
            Self::Red => "#f28e54",
            Self::Green => "#7ec699",
        }
    }
}

/// HSR Path frame motif options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HsrPath {
    /// Destruction.
    Destruction,
    /// The Hunt.
    Hunt,
    /// Erudition.
    Erudition,
    /// Harmony.
    Harmony,
    /// Nihility.
    Nihility,
    /// Preservation.
    Preservation,
    /// Abundance.
    Abundance,
    /// Remembrance.
    Remembrance,
}

impl HsrPath {
    /// Stable emblem asset suffix.
    #[must_use]
    pub const fn emblem_key(self) -> &'static str {
        match self {
            Self::Destruction => "path.destruction",
            Self::Hunt => "path.hunt",
            Self::Erudition => "path.erudition",
            Self::Harmony => "path.harmony",
            Self::Nihility => "path.nihility",
            Self::Preservation => "path.preservation",
            Self::Abundance => "path.abundance",
            Self::Remembrance => "path.remembrance",
        }
    }

    /// Primary and accent hex colors associated with this Path.
    #[must_use]
    pub const fn palette(self) -> (&'static str, &'static str) {
        match self {
            Self::Destruction => ("#4b232a", "#f06a4d"),
            Self::Hunt => ("#1e3b4f", "#56d6e8"),
            Self::Erudition => ("#273059", "#7ea8ff"),
            Self::Harmony => ("#594225", "#f6d178"),
            Self::Nihility => ("#2b1e3d", "#b57cf2"),
            Self::Preservation => ("#4c3d22", "#e8c468"),
            Self::Abundance => ("#1e4237", "#6ce3ad"),
            Self::Remembrance => ("#213250", "#a6d8ff"),
        }
    }
}

/// Top-level card frame architecture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum FrameKind {
    /// Mono-color WUBRG frame.
    Mono(ManaColor),
    /// Gold-trimmed multicolor frame combining two or more colors.
    Multicolor(Vec<ManaColor>),
    /// Eldrazi/colorless translucent frame.
    Colorless,
    /// Brushed-steel artifact frame.
    Artifact,
    /// Dedicated HSR Path frame motif.
    HsrPath(HsrPath),
}

/// Resolved visual colors and bevel dimensions for a card frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardFrameDescriptor {
    /// Frame classification.
    pub frame_kind: FrameKind,
    /// Primary background hex color.
    pub primary_hex: String,
    /// Secondary highlight hex color.
    pub accent_hex: String,
    /// Outer border hex color.
    pub border_hex: String,
    /// Inner rules text plate tint hex color.
    pub text_plate_hex: String,
    /// Optional emblem identifier for HSR Path frames.
    pub path_emblem_key: Option<String>,
    /// Outer frame bevel width in reference pixels.
    pub bevel_width_px: u16,
}

/// Foil lamination and optical finish tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FoilTreatment {
    /// Non-foil matte cardstock.
    Matte,
    /// Classic diagonal rainbow foil.
    TraditionalRainbow,
    /// Directional anisotropic holographic diffraction grating.
    AnisotropicHolographic,
    /// Raised metallic gold etched accents with subtle sheen.
    StellarGoldEtched,
    /// Full-bleed Path prismatic refraction shader.
    PathPrismatic,
}

/// Physically-motivated anisotropic holographic foil shader parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnisotropicFoilParams {
    /// Anisotropy strength in `[-1.0, 1.0]`.
    pub anisotropy: f32,
    /// Thin-film iridescence index of refraction (`1.0`..`2.5`).
    pub iridescence_ior: f32,
    /// Diffraction grating pitch in nanometers (`0.0` when non-foil).
    pub grating_pitch_nm: f32,
    /// Microfiber sheen intensity in `[0.0, 1.0]`.
    pub sheen_intensity: f32,
    /// Specular tint multiplier `[r, g, b]` in linear space.
    pub specular_tint_rgb: [f32; 3],
    /// Clearcoat lamination weight in `[0.0, 1.0]`.
    pub clearcoat: f32,
    /// Clearcoat surface roughness in `[0.02, 1.0]`.
    pub clearcoat_roughness: f32,
    /// Primary grating orientation angle in degrees.
    pub angle_deg: f32,
}

/// Hosiery fabric style presets for 3D animated character summon rigs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HosieryStyle {
    /// No hosiery shader layer attached.
    None,
    /// Fully opaque matte knit.
    OpaqueMatte,
    /// Ultra-sheer 20-denier black nylon with strong Fresnel rim darkening.
    SheerBlack20D,
    /// Semi-sheer 40-denier tinted knit with warm subsurface bleed.
    SheerTinted40D,
    /// Gradient ombre nylon transitioning from denser ankle to sheer thigh.
    GradientOmbreSheer,
    /// Fine micro-mesh fishnet pattern with procedural alpha mask.
    FishnetMicro,
    /// Wide diamond fishnet weave with high-contrast knit strands.
    FishnetDiamondWide,
    /// Sheer nylon crowned with lace trim band mask.
    LaceTrimSheer,
}

/// Shader material binding for translucent sheer and fishnet hosiery on 3D character summons.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HosieryShaderBinding {
    /// Selected fabric preset.
    pub style: HosieryStyle,
    /// Nylon denier rating (`0` when `HosieryStyle::None`).
    pub denier: u16,
    /// Straight-on base alpha opacity in `[0.0, 1.0]`.
    pub base_opacity: f32,
    /// Extra opacity gained at grazing view angles (denser silhouette look).
    pub fresnel_opacity_boost: f32,
    /// Schlick/Fresnel exponent controlling rim density transition.
    pub fresnel_power: f32,
    /// UV repeat scale `[u, v]` for weave or fishnet lattice geometry.
    pub weave_scale_uv: [f32; 2],
    /// Strand thickness fraction in `[0.0, 1.0]` for fishnet/lace weaves.
    pub grid_line_width: f32,
    /// Skin-tone subsurface bleed tint `[r, g, b]` in linear space.
    pub subsurface_tint_rgb: [f32; 3],
    /// Micro-facet sheen roughness in `[0.05, 1.0]`.
    pub micro_roughness: f32,
    /// Optional local mirror asset ID supplying the alpha/weave mask texture.
    pub alpha_mask_asset_id: Option<String>,
    /// Shader pipeline entry point binding name.
    pub shader_entry: String,
    /// Enable double-sided rendering for open lattice fishnet cutouts.
    pub two_sided: bool,
}

/// Input specification passed to [`build_card_material_recipe`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardMaterialInput {
    /// Stable card identifier.
    pub card_id: String,
    /// Display name.
    pub card_name: String,
    /// Frame type selection.
    pub frame_kind: FrameKind,
    /// Foil lamination finish.
    pub foil_treatment: FoilTreatment,
    /// Hosiery shader style for the card's 3D summon rig.
    pub hosiery_style: HosieryStyle,
    /// Local mirror asset ID for main card art CG.
    pub art_asset_id: String,
    /// Local mirror asset ID for character portrait.
    pub portrait_asset_id: String,
    /// Optional emissive accent pulse rate in Hz.
    pub emissive_pulse_hz: f32,
}

/// Complete material recipe binding 2D frame colors, anisotropic foil sheen,
/// and 3D translucent sheer/fishnet hosiery shader parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardMaterialRecipe {
    /// Stable card identifier.
    pub card_id: String,
    /// Display name.
    pub card_name: String,
    /// Resolved frame visual colors and emblem reference.
    pub frame: CardFrameDescriptor,
    /// Selected foil lamination finish.
    pub foil_treatment: FoilTreatment,
    /// Physically-motivated foil grating parameters.
    pub foil_params: AnisotropicFoilParams,
    /// Translucent sheer/fishnet hosiery shader binding for 3D summon rendering.
    pub hosiery_binding: HosieryShaderBinding,
    /// Asset ID for the main card art CG.
    pub art_asset_id: String,
    /// Asset ID for the character portrait.
    pub portrait_asset_id: String,
    /// Optional emissive accent pulse frequency in Hz.
    pub emissive_pulse_hz: f32,
    /// Minimum PBR roughness clamp preventing aliasing shimmer.
    pub roughness_floor: f32,
}

/// Resolves a [`CardFrameDescriptor`] from a [`FrameKind`].
#[must_use]
pub fn resolve_frame_descriptor(frame_kind: &FrameKind) -> CardFrameDescriptor {
    match frame_kind {
        FrameKind::Mono(color) => CardFrameDescriptor {
            frame_kind: frame_kind.clone(),
            primary_hex: color.primary_hex().to_owned(),
            accent_hex: color.accent_hex().to_owned(),
            border_hex: "#16171a".to_owned(),
            text_plate_hex: "#f3f1ec".to_owned(),
            path_emblem_key: None,
            bevel_width_px: 12,
        },
        FrameKind::Multicolor(colors) => {
            let accent = colors
                .first()
                .map_or("#d4af37", |c| c.accent_hex())
                .to_owned();
            CardFrameDescriptor {
                frame_kind: frame_kind.clone(),
                primary_hex: "#b99346".to_owned(),
                accent_hex: accent,
                border_hex: "#211b10".to_owned(),
                text_plate_hex: "#f5efe2".to_owned(),
                path_emblem_key: None,
                bevel_width_px: 14,
            }
        }
        FrameKind::Colorless => CardFrameDescriptor {
            frame_kind: FrameKind::Colorless,
            primary_hex: "#9ba4ae".to_owned(),
            accent_hex: "#d8dee6".to_owned(),
            border_hex: "#24282e".to_owned(),
            text_plate_hex: "#eceff3".to_owned(),
            path_emblem_key: None,
            bevel_width_px: 11,
        },
        FrameKind::Artifact => CardFrameDescriptor {
            frame_kind: FrameKind::Artifact,
            primary_hex: "#7f8c9a".to_owned(),
            accent_hex: "#c4d0dc".to_owned(),
            border_hex: "#20262d".to_owned(),
            text_plate_hex: "#e9edf1".to_owned(),
            path_emblem_key: None,
            bevel_width_px: 13,
        },
        FrameKind::HsrPath(path) => {
            let (primary, accent) = path.palette();
            CardFrameDescriptor {
                frame_kind: FrameKind::HsrPath(*path),
                primary_hex: primary.to_owned(),
                accent_hex: accent.to_owned(),
                border_hex: "#11131a".to_owned(),
                text_plate_hex: "#eef1f6".to_owned(),
                path_emblem_key: Some(path.emblem_key().to_owned()),
                bevel_width_px: 16,
            }
        }
    }
}

/// Resolves anisotropic foil shader parameters for the selected [`FoilTreatment`].
#[must_use]
pub fn resolve_foil_params(treatment: FoilTreatment) -> AnisotropicFoilParams {
    match treatment {
        FoilTreatment::Matte => AnisotropicFoilParams {
            anisotropy: 0.0,
            iridescence_ior: 1.0,
            grating_pitch_nm: 0.0,
            sheen_intensity: 0.05,
            specular_tint_rgb: [1.0, 1.0, 1.0],
            clearcoat: 0.0,
            clearcoat_roughness: 0.65,
            angle_deg: 0.0,
        },
        FoilTreatment::TraditionalRainbow => AnisotropicFoilParams {
            anisotropy: 0.25,
            iridescence_ior: 1.48,
            grating_pitch_nm: 820.0,
            sheen_intensity: 0.45,
            specular_tint_rgb: [0.96, 0.98, 1.0],
            clearcoat: 0.65,
            clearcoat_roughness: 0.14,
            angle_deg: 45.0,
        },
        FoilTreatment::AnisotropicHolographic => AnisotropicFoilParams {
            anisotropy: 0.78,
            iridescence_ior: 1.72,
            grating_pitch_nm: 620.0,
            sheen_intensity: 0.72,
            specular_tint_rgb: [0.92, 0.97, 1.0],
            clearcoat: 0.85,
            clearcoat_roughness: 0.08,
            angle_deg: 30.0,
        },
        FoilTreatment::StellarGoldEtched => AnisotropicFoilParams {
            anisotropy: 0.55,
            iridescence_ior: 1.56,
            grating_pitch_nm: 940.0,
            sheen_intensity: 0.58,
            specular_tint_rgb: [1.0, 0.86, 0.52],
            clearcoat: 0.70,
            clearcoat_roughness: 0.12,
            angle_deg: 15.0,
        },
        FoilTreatment::PathPrismatic => AnisotropicFoilParams {
            anisotropy: 0.88,
            iridescence_ior: 1.88,
            grating_pitch_nm: 540.0,
            sheen_intensity: 0.82,
            specular_tint_rgb: [0.88, 0.93, 1.0],
            clearcoat: 0.95,
            clearcoat_roughness: 0.05,
            angle_deg: 60.0,
        },
    }
}

/// Resolves accurate translucent sheer or fishnet hosiery shader bindings.
#[must_use]
pub fn resolve_hosiery_binding(style: HosieryStyle) -> HosieryShaderBinding {
    match style {
        HosieryStyle::None => HosieryShaderBinding {
            style,
            denier: 0,
            base_opacity: 0.0,
            fresnel_opacity_boost: 0.0,
            fresnel_power: 1.0,
            weave_scale_uv: [1.0, 1.0],
            grid_line_width: 0.0,
            subsurface_tint_rgb: [1.0, 0.86, 0.78],
            micro_roughness: 0.5,
            alpha_mask_asset_id: None,
            shader_entry: "none".to_owned(),
            two_sided: false,
        },
        HosieryStyle::OpaqueMatte => HosieryShaderBinding {
            style,
            denier: 120,
            base_opacity: 0.98,
            fresnel_opacity_boost: 0.02,
            fresnel_power: 2.0,
            weave_scale_uv: [64.0, 64.0],
            grid_line_width: 0.0,
            subsurface_tint_rgb: [0.18, 0.16, 0.20],
            micro_roughness: 0.72,
            alpha_mask_asset_id: None,
            shader_entry: "hosiery_opaque_knit_fs".to_owned(),
            two_sided: false,
        },
        HosieryStyle::SheerBlack20D => HosieryShaderBinding {
            style,
            denier: 20,
            base_opacity: 0.34,
            fresnel_opacity_boost: 0.58,
            fresnel_power: 2.6,
            weave_scale_uv: [128.0, 128.0],
            grid_line_width: 0.0,
            subsurface_tint_rgb: [0.95, 0.77, 0.66],
            micro_roughness: 0.34,
            alpha_mask_asset_id: Some("mat.hosiery.sheer_20d_alpha".to_owned()),
            shader_entry: "hosiery_sheer_fresnel_fs".to_owned(),
            two_sided: false,
        },
        HosieryStyle::SheerTinted40D => HosieryShaderBinding {
            style,
            denier: 40,
            base_opacity: 0.56,
            fresnel_opacity_boost: 0.36,
            fresnel_power: 2.2,
            weave_scale_uv: [96.0, 96.0],
            grid_line_width: 0.0,
            subsurface_tint_rgb: [0.88, 0.68, 0.62],
            micro_roughness: 0.42,
            alpha_mask_asset_id: Some("mat.hosiery.sheer_20d_alpha".to_owned()),
            shader_entry: "hosiery_sheer_fresnel_fs".to_owned(),
            two_sided: false,
        },
        HosieryStyle::GradientOmbreSheer => HosieryShaderBinding {
            style,
            denier: 30,
            base_opacity: 0.48,
            fresnel_opacity_boost: 0.44,
            fresnel_power: 2.4,
            weave_scale_uv: [112.0, 112.0],
            grid_line_width: 0.0,
            subsurface_tint_rgb: [0.92, 0.75, 0.68],
            micro_roughness: 0.36,
            alpha_mask_asset_id: Some("mat.hosiery.sheer_20d_alpha".to_owned()),
            shader_entry: "hosiery_ombre_gradient_fs".to_owned(),
            two_sided: false,
        },
        HosieryStyle::FishnetMicro => HosieryShaderBinding {
            style,
            denier: 15,
            base_opacity: 0.88,
            fresnel_opacity_boost: 0.12,
            fresnel_power: 1.8,
            weave_scale_uv: [42.0, 42.0],
            grid_line_width: 0.22,
            subsurface_tint_rgb: [0.96, 0.79, 0.68],
            micro_roughness: 0.28,
            alpha_mask_asset_id: Some("mat.hosiery.fishnet_micro_alpha".to_owned()),
            shader_entry: "hosiery_fishnet_lattice_fs".to_owned(),
            two_sided: true,
        },
        HosieryStyle::FishnetDiamondWide => HosieryShaderBinding {
            style,
            denier: 25,
            base_opacity: 0.92,
            fresnel_opacity_boost: 0.08,
            fresnel_power: 1.5,
            weave_scale_uv: [18.0, 24.0],
            grid_line_width: 0.14,
            subsurface_tint_rgb: [0.96, 0.79, 0.68],
            micro_roughness: 0.26,
            alpha_mask_asset_id: Some("mat.hosiery.fishnet_micro_alpha".to_owned()),
            shader_entry: "hosiery_fishnet_lattice_fs".to_owned(),
            two_sided: true,
        },
        HosieryStyle::LaceTrimSheer => HosieryShaderBinding {
            style,
            denier: 20,
            base_opacity: 0.38,
            fresnel_opacity_boost: 0.52,
            fresnel_power: 2.5,
            weave_scale_uv: [120.0, 120.0],
            grid_line_width: 0.18,
            subsurface_tint_rgb: [0.95, 0.77, 0.66],
            micro_roughness: 0.32,
            alpha_mask_asset_id: Some("mat.hosiery.sheer_20d_alpha".to_owned()),
            shader_entry: "hosiery_lace_trim_sheer_fs".to_owned(),
            two_sided: true,
        },
    }
}

/// Builds a complete [`CardMaterialRecipe`] from [`CardMaterialInput`].
#[must_use]
pub fn build_card_material_recipe(input: CardMaterialInput) -> CardMaterialRecipe {
    let frame = resolve_frame_descriptor(&input.frame_kind);
    let foil_params = resolve_foil_params(input.foil_treatment);
    let hosiery_binding = resolve_hosiery_binding(input.hosiery_style);
    CardMaterialRecipe {
        card_id: input.card_id,
        card_name: input.card_name,
        frame,
        foil_treatment: input.foil_treatment,
        foil_params,
        hosiery_binding,
        art_asset_id: input.art_asset_id,
        portrait_asset_id: input.portrait_asset_id,
        emissive_pulse_hz: if input.emissive_pulse_hz.is_finite() {
            input.emissive_pulse_hz.max(0.0)
        } else {
            0.0
        },
        roughness_floor: 0.04,
    }
}
