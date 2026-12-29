//! Typed, deterministic fixed-point PBR garment, hosiery, garter skindentation,
//! clear-vinyl strap, pleated skirt overlay, and metallic hardware presets
//! informed by Remielle (black and white/lavender variants), Reze, and Kafka
//! references.
//!
//! Keeps all character-specific garment IP strictly inside
//! `ef-hsr-character-materials` and out of generic shader/physics crates.
//! Pure integer / basis-point / milli-unit math; zero floats, zero `HashMap`,
//! zero `std::time`, zero `rand`, zero `unsafe`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Full-scale basis-point ceiling (`100.00%`).
pub const MAX_BPS: u16 = 10_000;
/// Minimum physical denier accepted for sheer hosiery calibration.
pub const MIN_DENIER: u16 = 5;
/// Maximum physical denier accepted for opaque matte hosiery calibration.
pub const MAX_DENIER: u16 = 200;
/// Maximum lace-top garter strap skindentation depth in micrometers (`4.5 mm`).
pub const MAX_SKINDENTATION_UM: u16 = 4_500;
/// Maximum edge tissue bulge around a tight garter band in micrometers (`2.5 mm`).
pub const MAX_EDGE_BULGE_UM: u16 = 2_500;
/// Minimum physical index of refraction in milli-units (`1.000` vacuum/air).
pub const MIN_IOR_MILLI: u16 = 1_000;
/// Maximum dielectric/coat index of refraction in milli-units (`2.500`).
pub const MAX_IOR_MILLI: u16 = 2_500;
/// Minimum optical IOR for clear-vinyl / PVC strap presets (`1.450`).
pub const MIN_CLEAR_VINYL_IOR_MILLI: u16 = 1_450;
/// Maximum pleat count modeled on translucent skirt overlays.
pub const MAX_PLEAT_COUNT: u16 = 64;
/// Number of unconditional `#[cfg(kani)]` harnesses in this module.
pub const REFERENCE_GARMENT_PBR_KANI_HARNESS_COUNT: usize = 2;

/// Clamps a basis-point value to `0..=10_000`.
#[inline]
#[must_use]
pub const fn clamp_bps(value: u16) -> u16 {
    if value > MAX_BPS { MAX_BPS } else { value }
}

/// Clamps a denier value to `MIN_DENIER..=MAX_DENIER`.
#[inline]
#[must_use]
pub const fn clamp_denier(value: u16) -> u16 {
    if value < MIN_DENIER {
        MIN_DENIER
    } else if value > MAX_DENIER {
        MAX_DENIER
    } else {
        value
    }
}

/// Clamps a skindentation depth in micrometers to `0..=MAX_SKINDENTATION_UM`.
#[inline]
#[must_use]
pub const fn clamp_skindentation_um(value: u16) -> u16 {
    if value > MAX_SKINDENTATION_UM {
        MAX_SKINDENTATION_UM
    } else {
        value
    }
}

/// Clamps an index of refraction in milli-units to `MIN_IOR_MILLI..=MAX_IOR_MILLI`.
#[inline]
#[must_use]
pub const fn clamp_ior_milli(value: u16) -> u16 {
    if value < MIN_IOR_MILLI {
        MIN_IOR_MILLI
    } else if value > MAX_IOR_MILLI {
        MAX_IOR_MILLI
    } else {
        value
    }
}

/// Deterministic linear/sRGB tint encoded in 8-bit channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rgb8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb8 {
    /// Creates an 8-bit RGB tint.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// Identifier for reference-derived garment and hosiery material variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceGarmentVariant {
    /// Remielle dark variant: charcoal sheer lace-top tights, velvet bodice, garter straps.
    RemielleBlackLaceTop,
    /// Remielle pale variant: white opaque + lavender sheer stockings, pleated lavender skirt.
    RemielleWhiteLavender,
    /// Reze variant: high-contrast matte black satin/velvet with clear-vinyl straps and choker hardware.
    RezeClearVinylChoker,
    /// Kafka variant: high-denier matte opaque black hosiery, velvet coat, metallic star/buckle accents.
    KafkaVelvetCoatTail,
}

impl ReferenceGarmentVariant {
    /// Exhaustive list of all reference garment variants.
    pub const ALL: [Self; 4] = [
        Self::RemielleBlackLaceTop,
        Self::RemielleWhiteLavender,
        Self::RezeClearVinylChoker,
        Self::KafkaVelvetCoatTail,
    ];

    /// Stable snake-case lookup slug.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::RemielleBlackLaceTop => "remielle_black_lace_top",
            Self::RemielleWhiteLavender => "remielle_white_lavender",
            Self::RezeClearVinylChoker => "reze_clear_vinyl_choker",
            Self::KafkaVelvetCoatTail => "kafka_velvet_coat_tail",
        }
    }
}

/// Named sheer-to-opaque knit denier falloff archetypes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DenierFalloffKind {
    /// Charcoal sheer lace-top thigh-highs (low facing denier, crisp Fresnel buildup).
    CharcoalSheerLaceTop,
    /// High-denier matte opaque black knit with subtle grazing sheen.
    HighDenierMatteOpaqueBlack,
    /// Lavender-tinted translucent sheer stocking catching cool specular highlights.
    LavenderTintedSheer,
    /// Opaque white fine-knit stocking with soft diffuse scatter.
    OpaqueWhite,
}

/// Fixed-point sheer-to-opaque denier falloff profile calibrated across view angles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DenierFalloffProfile {
    /// Archetype classification.
    pub kind: DenierFalloffKind,
    /// Effective facing-angle knit denier (`5..=200`).
    pub facing_denier: u16,
    /// Effective grazing-angle knit denier (`facing_denier..=200`).
    pub grazing_denier: u16,
    /// Base facing opacity at `NdotV = 1.0` (`0..=10_000` bps).
    pub facing_opacity_bps: u16,
    /// Grazing-angle opacity at `NdotV = 0.0` (`facing_opacity_bps..=10_000` bps).
    pub grazing_opacity_bps: u16,
    /// Lace-band opacity reinforcement near the top cuff (`0..=10_000` bps).
    pub lace_band_opacity_bps: u16,
    /// Base knit yarn tint.
    pub knit_tint: Rgb8,
    /// Subsurface skin/under-layer bleed tint visible through sheer weave.
    pub sheer_bleed_tint: Rgb8,
    /// Micro-fiber roughness (`0..=10_000` bps).
    pub roughness_bps: u16,
}

impl DenierFalloffProfile {
    /// Normalizes all denier and basis-point fields into valid monotonic bounds.
    #[must_use]
    pub const fn normalized(mut self) -> Self {
        self.facing_denier = clamp_denier(self.facing_denier);
        let raw_grazing = clamp_denier(self.grazing_denier);
        self.grazing_denier = if raw_grazing < self.facing_denier {
            self.facing_denier
        } else {
            raw_grazing
        };
        self.facing_opacity_bps = clamp_bps(self.facing_opacity_bps);
        let raw_grazing_op = clamp_bps(self.grazing_opacity_bps);
        self.grazing_opacity_bps = if raw_grazing_op < self.facing_opacity_bps {
            self.facing_opacity_bps
        } else {
            raw_grazing_op
        };
        self.lace_band_opacity_bps = clamp_bps(self.lace_band_opacity_bps);
        self.roughness_bps = clamp_bps(self.roughness_bps);
        self
    }

    /// Returns `true` when all denier and basis-point fields respect physical bounds.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.facing_denier >= MIN_DENIER
            && self.grazing_denier >= self.facing_denier
            && self.grazing_denier <= MAX_DENIER
            && self.facing_opacity_bps <= self.grazing_opacity_bps
            && self.grazing_opacity_bps <= MAX_BPS
            && self.lace_band_opacity_bps <= MAX_BPS
            && self.roughness_bps <= MAX_BPS
    }
}

/// Evaluates deterministic sheer-to-opaque knit opacity in basis points using a
/// quadratic Fresnel ramp over `ndotv_bps` (`10_000` facing camera, `0` grazing).
#[must_use]
pub const fn evaluate_denier_opacity_bps(profile: &DenierFalloffProfile, ndotv_bps: u16) -> u16 {
    let p = profile.normalized();
    let ndv = clamp_bps(ndotv_bps) as u32;
    let one_minus = (MAX_BPS as u32) - ndv;
    // Quadratic grazing ramp: (1 - ndotv)^2 scaled back to 0..=10_000 bps.
    let fresnel_bps = (one_minus * one_minus) / (MAX_BPS as u32);
    let span = (p.grazing_opacity_bps - p.facing_opacity_bps) as u32;
    let delta = (span * fresnel_bps) / (MAX_BPS as u32);
    clamp_bps((p.facing_opacity_bps as u32 + delta) as u16)
}

/// Lace-top garter belt strap tension and thigh skindentation bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GarterSkindentationSpec {
    /// True when the garment uses an active elastic lace-top band or garter clip.
    pub enabled: bool,
    /// Strap radial tension (`0..=10_000` bps).
    pub garter_tension_bps: u16,
    /// Peak inward thigh skindentation depth in micrometers (`0..=4_500`).
    pub skindentation_um: u16,
    /// Adjacent soft-tissue bulge height in micrometers (`0..=2_500`).
    pub edge_bulge_um: u16,
    /// Elastic lace cuff height in millimeters (`0..=120`).
    pub lace_band_height_mm: u16,
    /// Normal-map crease indentation strength (`0..=10_000` bps).
    pub normal_indent_bps: u16,
}

impl GarterSkindentationSpec {
    /// Clamps tension, indentation, bulge, band height, and normal strength.
    #[must_use]
    pub const fn normalized(mut self) -> Self {
        self.garter_tension_bps = clamp_bps(self.garter_tension_bps);
        self.skindentation_um = clamp_skindentation_um(self.skindentation_um);
        self.edge_bulge_um = if self.edge_bulge_um > MAX_EDGE_BULGE_UM {
            MAX_EDGE_BULGE_UM
        } else {
            self.edge_bulge_um
        };
        self.lace_band_height_mm = if self.lace_band_height_mm > 120 {
            120
        } else {
            self.lace_band_height_mm
        };
        self.normal_indent_bps = clamp_bps(self.normal_indent_bps);
        if !self.enabled {
            self.garter_tension_bps = 0;
            self.skindentation_um = 0;
            self.edge_bulge_um = 0;
            self.normal_indent_bps = 0;
        }
        self
    }

    /// Returns `true` when tension and skindentation remain within safe physical caps.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.garter_tension_bps <= MAX_BPS
            && self.skindentation_um <= MAX_SKINDENTATION_UM
            && self.edge_bulge_um <= MAX_EDGE_BULGE_UM
            && self.lace_band_height_mm <= 120
            && self.normal_indent_bps <= MAX_BPS
            && (self.enabled
                || (self.garter_tension_bps == 0
                    && self.skindentation_um == 0
                    && self.edge_bulge_um == 0))
    }
}

/// Multi-material bodice, sleeve, and strap optical surface classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GarmentSurfaceKind {
    /// Matte micro-nap velvet with strong grazing sheen and low specular glint.
    Velvet,
    /// Smooth directional satin with crisp mid-low roughness.
    Satin,
    /// Translucent open-weave mesh overlay.
    SheerMesh,
    /// Clear flexible PVC / vinyl strap with dielectric refraction and glossy coat.
    ClearVinylStrap,
}

impl GarmentSurfaceKind {
    /// Total mapping from `u8` (used by tests and formal verification harnesses).
    #[must_use]
    pub const fn from_u8_mod(raw: u8) -> Self {
        match raw % 4 {
            0 => Self::Velvet,
            1 => Self::Satin,
            2 => Self::SheerMesh,
            _ => Self::ClearVinylStrap,
        }
    }
}

/// Fixed-point PBR contrast layer descriptor for bodice, sleeve, and strap zones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GarmentSurfaceDescriptor {
    /// Material class.
    pub kind: GarmentSurfaceKind,
    /// Short zone identifier (`"bodice_velvet"`, `"clear_vinyl_strap"`, etc.).
    pub zone_label: &'static str,
    /// Base albedo tint.
    pub base_color: Rgb8,
    /// Physical index of refraction in milli-units (`1_000..=2_500`).
    pub ior_milli: u16,
    /// Surface microfacet roughness (`0..=10_000` bps).
    pub roughness_bps: u16,
    /// Optical transmission (`0..=10_000` bps).
    pub transmission_bps: u16,
    /// Metallic factor (`0..=10_000` bps).
    pub metallic_bps: u16,
    /// Grazing velvet/fabric sheen weight (`0..=10_000` bps).
    pub sheen_bps: u16,
    /// Dielectric clearcoat strength (`0..=10_000` bps).
    pub clearcoat_bps: u16,
}

/// Normalizes raw surface optical parameters into strictly bounded ranges.
/// Guarantees clear-vinyl straps stay refractive (`ior_milli >= 1_450`) and non-metallic.
#[must_use]
pub const fn normalize_surface_descriptor(
    mut desc: GarmentSurfaceDescriptor,
) -> GarmentSurfaceDescriptor {
    let mut ior = clamp_ior_milli(desc.ior_milli);
    let mut transmission = clamp_bps(desc.transmission_bps);
    let mut metallic = clamp_bps(desc.metallic_bps);
    if matches!(desc.kind, GarmentSurfaceKind::ClearVinylStrap) {
        if ior < MIN_CLEAR_VINYL_IOR_MILLI {
            ior = MIN_CLEAR_VINYL_IOR_MILLI;
        }
        if transmission < 5_000 {
            transmission = 5_000;
        }
        metallic = 0;
    }
    desc.ior_milli = ior;
    desc.roughness_bps = clamp_bps(desc.roughness_bps);
    desc.transmission_bps = transmission;
    desc.metallic_bps = metallic;
    desc.sheen_bps = clamp_bps(desc.sheen_bps);
    desc.clearcoat_bps = clamp_bps(desc.clearcoat_bps);
    desc
}

impl GarmentSurfaceDescriptor {
    /// Returns `true` when every optical parameter lies within its physical bound.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        let base_ok = self.ior_milli >= MIN_IOR_MILLI
            && self.ior_milli <= MAX_IOR_MILLI
            && self.roughness_bps <= MAX_BPS
            && self.transmission_bps <= MAX_BPS
            && self.metallic_bps <= MAX_BPS
            && self.sheen_bps <= MAX_BPS
            && self.clearcoat_bps <= MAX_BPS;
        let vinyl_ok = !matches!(self.kind, GarmentSurfaceKind::ClearVinylStrap)
            || (self.ior_milli >= MIN_CLEAR_VINYL_IOR_MILLI
                && self.transmission_bps >= 5_000
                && self.metallic_bps == 0);
        base_ok && vinyl_ok
    }
}

/// Translucent pleated lavender skirt overlay specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PleatedSkirtOverlaySpec {
    /// True when the outfit includes a translucent pleated outer skirt layer.
    pub enabled: bool,
    /// Number of crisp box/knife pleats (`0..=64`).
    pub pleat_count: u16,
    /// Base skirt tint (lavender-tinted on pale Remielle variant).
    pub overlay_tint: Rgb8,
    /// Optical transmission through the outer organza/tulle layer (`0..=10_000` bps).
    pub transmission_bps: u16,
    /// Facing opacity of overlapping pleat crests (`0..=10_000` bps).
    pub opacity_bps: u16,
    /// Surface roughness (`0..=10_000` bps).
    pub roughness_bps: u16,
    /// Subsurface pastel scatter tint weight (`0..=10_000` bps).
    pub subsurface_bps: u16,
}

impl PleatedSkirtOverlaySpec {
    /// Returns `true` when all overlay fields stay within valid physical bounds.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.pleat_count <= MAX_PLEAT_COUNT
            && self.transmission_bps <= MAX_BPS
            && self.opacity_bps <= MAX_BPS
            && self.roughness_bps <= MAX_BPS
            && self.subsurface_bps <= MAX_BPS
    }
}

/// Hardware accent category for metallic star charms, garter buckles, and chains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HardwareAccentRole {
    /// Faceted star-shaped pendant charm.
    StarCharm,
    /// Low-profile garter clip or belt buckle.
    GarterBuckle,
    /// Choker ring or detachable clasp.
    ChokerRing,
    /// Fine draped waist or lapel chain link.
    ChainLink,
}

/// Fixed-point PBR metallic hardware parameters for charms and buckles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MetallicHardwareSpec {
    pub role: HardwareAccentRole,
    pub label: &'static str,
    pub tint: Rgb8,
    /// Metallic factor (`0..=10_000` bps).
    pub metallic_bps: u16,
    /// Microfacet roughness (`0..=10_000` bps).
    pub roughness_bps: u16,
    /// Directional brushed-metal anisotropy (`0..=10_000` bps).
    pub anisotropy_bps: u16,
    /// Clearcoat polish strength (`0..=10_000` bps).
    pub clearcoat_bps: u16,
}

impl MetallicHardwareSpec {
    /// Returns `true` when all hardware basis-point fields stay within `0..=10_000`.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.metallic_bps <= MAX_BPS
            && self.roughness_bps <= MAX_BPS
            && self.anisotropy_bps <= MAX_BPS
            && self.clearcoat_bps <= MAX_BPS
    }
}

/// Validation errors returned by [`ReferenceGarmentPbrPreset::validate`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ReferencePbrError {
    #[error("invalid denier falloff bounds in preset `{0}`")]
    InvalidDenierProfile(&'static str),
    #[error("invalid garter skindentation bounds in preset `{0}`")]
    InvalidGarterSpec(&'static str),
    #[error("invalid surface descriptor `{zone}` in preset `{preset}`")]
    InvalidSurface {
        preset: &'static str,
        zone: &'static str,
    },
    #[error("invalid pleated skirt overlay bounds in preset `{0}`")]
    InvalidSkirtOverlay(&'static str),
    #[error("invalid metallic hardware `{label}` in preset `{preset}`")]
    InvalidHardware {
        preset: &'static str,
        label: &'static str,
    },
}

/// Complete deterministic reference PBR garment and hosiery bundle for one variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceGarmentPbrPreset {
    pub variant: ReferenceGarmentVariant,
    pub slug: &'static str,
    pub display_name: &'static str,
    pub denier_falloff: DenierFalloffProfile,
    pub garter_skindentation: GarterSkindentationSpec,
    pub surface_layers: Vec<GarmentSurfaceDescriptor>,
    pub pleated_skirt_overlay: PleatedSkirtOverlaySpec,
    pub hardware_accents: Vec<MetallicHardwareSpec>,
}

impl ReferenceGarmentPbrPreset {
    /// Verifies every fixed-point bound across denier, garter, bodice surfaces,
    /// pleated skirt overlay, and metallic hardware.
    pub fn validate(&self) -> Result<(), ReferencePbrError> {
        if !self.denier_falloff.is_valid() {
            return Err(ReferencePbrError::InvalidDenierProfile(self.slug));
        }
        if !self.garter_skindentation.is_valid() {
            return Err(ReferencePbrError::InvalidGarterSpec(self.slug));
        }
        for surface in &self.surface_layers {
            if !surface.is_valid() {
                return Err(ReferencePbrError::InvalidSurface {
                    preset: self.slug,
                    zone: surface.zone_label,
                });
            }
        }
        if !self.pleated_skirt_overlay.is_valid() {
            return Err(ReferencePbrError::InvalidSkirtOverlay(self.slug));
        }
        for hw in &self.hardware_accents {
            if !hw.is_valid() {
                return Err(ReferencePbrError::InvalidHardware {
                    preset: self.slug,
                    label: hw.label,
                });
            }
        }
        Ok(())
    }
}

/// Returns the deterministic PBR preset for `variant`.
#[must_use]
pub fn reference_garment_preset(variant: ReferenceGarmentVariant) -> ReferenceGarmentPbrPreset {
    match variant {
        ReferenceGarmentVariant::RemielleBlackLaceTop => ReferenceGarmentPbrPreset {
            variant,
            slug: variant.slug(),
            display_name: "Remielle Black Lace-Top",
            denier_falloff: DenierFalloffProfile {
                kind: DenierFalloffKind::CharcoalSheerLaceTop,
                facing_denier: 20,
                grazing_denier: 65,
                facing_opacity_bps: 3_600,
                grazing_opacity_bps: 8_800,
                lace_band_opacity_bps: 9_100,
                knit_tint: Rgb8::new(28, 26, 34),
                sheer_bleed_tint: Rgb8::new(230, 206, 198),
                roughness_bps: 6_200,
            },
            garter_skindentation: GarterSkindentationSpec {
                enabled: true,
                garter_tension_bps: 7_400,
                skindentation_um: 2_600,
                edge_bulge_um: 1_100,
                lace_band_height_mm: 52,
                normal_indent_bps: 6_800,
            },
            surface_layers: vec![
                normalize_surface_descriptor(GarmentSurfaceDescriptor {
                    kind: GarmentSurfaceKind::Velvet,
                    zone_label: "bodice_velvet",
                    base_color: Rgb8::new(24, 21, 30),
                    ior_milli: 1_480,
                    roughness_bps: 7_800,
                    transmission_bps: 0,
                    metallic_bps: 0,
                    sheen_bps: 8_500,
                    clearcoat_bps: 0,
                }),
                normalize_surface_descriptor(GarmentSurfaceDescriptor {
                    kind: GarmentSurfaceKind::Satin,
                    zone_label: "sleeve_satin_trim",
                    base_color: Rgb8::new(40, 34, 52),
                    ior_milli: 1_510,
                    roughness_bps: 3_100,
                    transmission_bps: 0,
                    metallic_bps: 0,
                    sheen_bps: 4_200,
                    clearcoat_bps: 1_800,
                }),
                normalize_surface_descriptor(GarmentSurfaceDescriptor {
                    kind: GarmentSurfaceKind::SheerMesh,
                    zone_label: "upper_sleeve_mesh",
                    base_color: Rgb8::new(34, 30, 42),
                    ior_milli: 1_460,
                    roughness_bps: 5_400,
                    transmission_bps: 6_400,
                    metallic_bps: 0,
                    sheen_bps: 3_600,
                    clearcoat_bps: 0,
                }),
            ],
            pleated_skirt_overlay: PleatedSkirtOverlaySpec {
                enabled: false,
                pleat_count: 0,
                overlay_tint: Rgb8::new(34, 30, 46),
                transmission_bps: 0,
                opacity_bps: 10_000,
                roughness_bps: 6_800,
                subsurface_bps: 0,
            },
            hardware_accents: vec![
                MetallicHardwareSpec {
                    role: HardwareAccentRole::GarterBuckle,
                    label: "garter_clasp_silver",
                    tint: Rgb8::new(212, 214, 224),
                    metallic_bps: 9_600,
                    roughness_bps: 2_100,
                    anisotropy_bps: 3_500,
                    clearcoat_bps: 2_400,
                },
                MetallicHardwareSpec {
                    role: HardwareAccentRole::StarCharm,
                    label: "hip_star_charm",
                    tint: Rgb8::new(232, 212, 168),
                    metallic_bps: 9_800,
                    roughness_bps: 1_600,
                    anisotropy_bps: 2_000,
                    clearcoat_bps: 3_200,
                },
            ],
        },
        ReferenceGarmentVariant::RemielleWhiteLavender => ReferenceGarmentPbrPreset {
            variant,
            slug: variant.slug(),
            display_name: "Remielle White and Lavender",
            denier_falloff: DenierFalloffProfile {
                kind: DenierFalloffKind::LavenderTintedSheer,
                facing_denier: 25,
                grazing_denier: 75,
                facing_opacity_bps: 4_400,
                grazing_opacity_bps: 9_200,
                lace_band_opacity_bps: 9_400,
                knit_tint: Rgb8::new(214, 200, 240),
                sheer_bleed_tint: Rgb8::new(242, 224, 220),
                roughness_bps: 5_800,
            },
            garter_skindentation: GarterSkindentationSpec {
                enabled: true,
                garter_tension_bps: 6_200,
                skindentation_um: 1_900,
                edge_bulge_um: 850,
                lace_band_height_mm: 46,
                normal_indent_bps: 5_600,
            },
            surface_layers: vec![
                normalize_surface_descriptor(GarmentSurfaceDescriptor {
                    kind: GarmentSurfaceKind::Satin,
                    zone_label: "bodice_pearl_satin",
                    base_color: Rgb8::new(240, 238, 246),
                    ior_milli: 1_520,
                    roughness_bps: 2_900,
                    transmission_bps: 0,
                    metallic_bps: 0,
                    sheen_bps: 4_800,
                    clearcoat_bps: 2_200,
                }),
                normalize_surface_descriptor(GarmentSurfaceDescriptor {
                    kind: GarmentSurfaceKind::SheerMesh,
                    zone_label: "lavender_sleeve_tulle",
                    base_color: Rgb8::new(204, 186, 238),
                    ior_milli: 1_470,
                    roughness_bps: 5_200,
                    transmission_bps: 6_900,
                    metallic_bps: 0,
                    sheen_bps: 4_200,
                    clearcoat_bps: 0,
                }),
                normalize_surface_descriptor(GarmentSurfaceDescriptor {
                    kind: GarmentSurfaceKind::Velvet,
                    zone_label: "ribbon_accent_velvet",
                    base_color: Rgb8::new(146, 122, 198),
                    ior_milli: 1_490,
                    roughness_bps: 7_400,
                    transmission_bps: 0,
                    metallic_bps: 0,
                    sheen_bps: 8_000,
                    clearcoat_bps: 0,
                }),
            ],
            pleated_skirt_overlay: PleatedSkirtOverlaySpec {
                enabled: true,
                pleat_count: 28,
                overlay_tint: Rgb8::new(196, 174, 236),
                transmission_bps: 5_800,
                opacity_bps: 6_200,
                roughness_bps: 4_400,
                subsurface_bps: 6_400,
            },
            hardware_accents: vec![
                MetallicHardwareSpec {
                    role: HardwareAccentRole::StarCharm,
                    label: "lavender_skirt_star_charm",
                    tint: Rgb8::new(224, 214, 244),
                    metallic_bps: 9_700,
                    roughness_bps: 1_450,
                    anisotropy_bps: 2_400,
                    clearcoat_bps: 3_600,
                },
                MetallicHardwareSpec {
                    role: HardwareAccentRole::GarterBuckle,
                    label: "pearl_garter_buckle",
                    tint: Rgb8::new(236, 232, 242),
                    metallic_bps: 9_200,
                    roughness_bps: 2_000,
                    anisotropy_bps: 2_800,
                    clearcoat_bps: 2_800,
                },
            ],
        },
        ReferenceGarmentVariant::RezeClearVinylChoker => ReferenceGarmentPbrPreset {
            variant,
            slug: variant.slug(),
            display_name: "Reze Clear-Vinyl and Choker",
            denier_falloff: DenierFalloffProfile {
                kind: DenierFalloffKind::OpaqueWhite,
                facing_denier: 80,
                grazing_denier: 110,
                facing_opacity_bps: 9_200,
                grazing_opacity_bps: 9_800,
                lace_band_opacity_bps: 9_800,
                knit_tint: Rgb8::new(238, 238, 242),
                sheer_bleed_tint: Rgb8::new(236, 224, 218),
                roughness_bps: 6_600,
            },
            garter_skindentation: GarterSkindentationSpec {
                enabled: true,
                garter_tension_bps: 5_400,
                skindentation_um: 1_400,
                edge_bulge_um: 650,
                lace_band_height_mm: 24,
                normal_indent_bps: 4_800,
            },
            surface_layers: vec![
                normalize_surface_descriptor(GarmentSurfaceDescriptor {
                    kind: GarmentSurfaceKind::ClearVinylStrap,
                    zone_label: "clear_vinyl_strap",
                    base_color: Rgb8::new(236, 240, 246),
                    ior_milli: 1_530,
                    roughness_bps: 900,
                    transmission_bps: 8_400,
                    metallic_bps: 0,
                    sheen_bps: 0,
                    clearcoat_bps: 8_800,
                }),
                normalize_surface_descriptor(GarmentSurfaceDescriptor {
                    kind: GarmentSurfaceKind::Satin,
                    zone_label: "choker_satin_band",
                    base_color: Rgb8::new(28, 26, 30),
                    ior_milli: 1_510,
                    roughness_bps: 2_800,
                    transmission_bps: 0,
                    metallic_bps: 0,
                    sheen_bps: 3_200,
                    clearcoat_bps: 2_600,
                }),
                normalize_surface_descriptor(GarmentSurfaceDescriptor {
                    kind: GarmentSurfaceKind::Velvet,
                    zone_label: "short_bodice_matte",
                    base_color: Rgb8::new(32, 30, 36),
                    ior_milli: 1_480,
                    roughness_bps: 7_200,
                    transmission_bps: 0,
                    metallic_bps: 0,
                    sheen_bps: 6_800,
                    clearcoat_bps: 0,
                }),
            ],
            pleated_skirt_overlay: PleatedSkirtOverlaySpec {
                enabled: false,
                pleat_count: 0,
                overlay_tint: Rgb8::new(232, 232, 238),
                transmission_bps: 0,
                opacity_bps: 10_000,
                roughness_bps: 6_000,
                subsurface_bps: 0,
            },
            hardware_accents: vec![
                MetallicHardwareSpec {
                    role: HardwareAccentRole::ChokerRing,
                    label: "choker_pull_ring",
                    tint: Rgb8::new(198, 202, 210),
                    metallic_bps: 9_800,
                    roughness_bps: 1_900,
                    anisotropy_bps: 4_000,
                    clearcoat_bps: 2_500,
                },
                MetallicHardwareSpec {
                    role: HardwareAccentRole::GarterBuckle,
                    label: "vinyl_strap_buckle",
                    tint: Rgb8::new(210, 212, 220),
                    metallic_bps: 9_500,
                    roughness_bps: 2_200,
                    anisotropy_bps: 3_000,
                    clearcoat_bps: 2_200,
                },
            ],
        },
        ReferenceGarmentVariant::KafkaVelvetCoatTail => ReferenceGarmentPbrPreset {
            variant,
            slug: variant.slug(),
            display_name: "Kafka High-Denier Matte Black",
            denier_falloff: DenierFalloffProfile {
                kind: DenierFalloffKind::HighDenierMatteOpaqueBlack,
                facing_denier: 110,
                grazing_denier: 150,
                facing_opacity_bps: 9_400,
                grazing_opacity_bps: 9_950,
                lace_band_opacity_bps: 9_900,
                knit_tint: Rgb8::new(18, 16, 22),
                sheer_bleed_tint: Rgb8::new(62, 46, 56),
                roughness_bps: 7_400,
            },
            garter_skindentation: GarterSkindentationSpec {
                enabled: true,
                garter_tension_bps: 6_800,
                skindentation_um: 2_200,
                edge_bulge_um: 950,
                lace_band_height_mm: 36,
                normal_indent_bps: 6_200,
            },
            surface_layers: vec![
                normalize_surface_descriptor(GarmentSurfaceDescriptor {
                    kind: GarmentSurfaceKind::Velvet,
                    zone_label: "coat_plum_velvet",
                    base_color: Rgb8::new(58, 28, 52),
                    ior_milli: 1_490,
                    roughness_bps: 8_100,
                    transmission_bps: 0,
                    metallic_bps: 0,
                    sheen_bps: 8_800,
                    clearcoat_bps: 0,
                }),
                normalize_surface_descriptor(GarmentSurfaceDescriptor {
                    kind: GarmentSurfaceKind::Satin,
                    zone_label: "coat_lapel_satin",
                    base_color: Rgb8::new(34, 24, 38),
                    ior_milli: 1_515,
                    roughness_bps: 2_700,
                    transmission_bps: 0,
                    metallic_bps: 0,
                    sheen_bps: 3_800,
                    clearcoat_bps: 2_900,
                }),
                normalize_surface_descriptor(GarmentSurfaceDescriptor {
                    kind: GarmentSurfaceKind::SheerMesh,
                    zone_label: "cuff_mesh_inset",
                    base_color: Rgb8::new(26, 20, 32),
                    ior_milli: 1_465,
                    roughness_bps: 5_600,
                    transmission_bps: 5_500,
                    metallic_bps: 0,
                    sheen_bps: 3_400,
                    clearcoat_bps: 0,
                }),
            ],
            pleated_skirt_overlay: PleatedSkirtOverlaySpec {
                enabled: false,
                pleat_count: 0,
                overlay_tint: Rgb8::new(32, 22, 36),
                transmission_bps: 0,
                opacity_bps: 10_000,
                roughness_bps: 7_200,
                subsurface_bps: 0,
            },
            hardware_accents: vec![
                MetallicHardwareSpec {
                    role: HardwareAccentRole::ChainLink,
                    label: "lapel_gold_chain",
                    tint: Rgb8::new(224, 192, 128),
                    metallic_bps: 9_800,
                    roughness_bps: 1_750,
                    anisotropy_bps: 3_200,
                    clearcoat_bps: 2_800,
                },
                MetallicHardwareSpec {
                    role: HardwareAccentRole::StarCharm,
                    label: "coat_star_clasp",
                    tint: Rgb8::new(218, 188, 134),
                    metallic_bps: 9_700,
                    roughness_bps: 1_900,
                    anisotropy_bps: 2_500,
                    clearcoat_bps: 2_600,
                },
            ],
        },
    }
}

/// Returns all four reference garment PBR presets in canonical order.
#[must_use]
pub fn all_reference_garment_presets() -> Vec<ReferenceGarmentPbrPreset> {
    ReferenceGarmentVariant::ALL
        .into_iter()
        .map(reference_garment_preset)
        .collect()
}

/// Looks up a reference garment PBR preset by its snake-case slug.
#[must_use]
pub fn find_reference_garment_by_slug(slug: &str) -> Option<ReferenceGarmentPbrPreset> {
    let key = slug.trim().to_ascii_lowercase();
    ReferenceGarmentVariant::ALL
        .into_iter()
        .find(|v| v.slug() == key)
        .map(reference_garment_preset)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves that normalized denier falloff, Fresnel opacity evaluation, and
    /// garter tension/skindentation remain strictly bounded with zero overflow.
    /// Zero assumption-escape primitives.
    #[kani::proof]
    fn prove_denier_falloff_and_garter_bounds() {
        let facing_denier: u16 = kani::any();
        let grazing_denier: u16 = kani::any();
        let facing_opacity_bps: u16 = kani::any();
        let grazing_opacity_bps: u16 = kani::any();
        let lace_band_opacity_bps: u16 = kani::any();
        let roughness_bps: u16 = kani::any();
        let ndotv_bps: u16 = kani::any();
        let tension_bps: u16 = kani::any();
        let skindentation_um: u16 = kani::any();
        let edge_bulge_um: u16 = kani::any();
        let enabled: bool = kani::any();

        let profile = DenierFalloffProfile {
            kind: DenierFalloffKind::CharcoalSheerLaceTop,
            facing_denier,
            grazing_denier,
            facing_opacity_bps,
            grazing_opacity_bps,
            lace_band_opacity_bps,
            knit_tint: Rgb8::new(28, 26, 34),
            sheer_bleed_tint: Rgb8::new(230, 206, 198),
            roughness_bps,
        }
        .normalized();

        assert!(profile.is_valid());
        let evaluated = evaluate_denier_opacity_bps(&profile, ndotv_bps);
        assert!(evaluated >= profile.facing_opacity_bps);
        assert!(evaluated <= profile.grazing_opacity_bps);
        assert!(evaluated <= MAX_BPS);

        let garter = GarterSkindentationSpec {
            enabled,
            garter_tension_bps: tension_bps,
            skindentation_um,
            edge_bulge_um,
            lace_band_height_mm: 200,
            normal_indent_bps: tension_bps,
        }
        .normalized();
        assert!(garter.is_valid());
    }

    /// Proves that normalized bodice/sleeve/strap surface descriptors stay within
    /// physical IOR, roughness, transmission, and metallic bounds, and that clear
    /// vinyl straps remain refractive and non-metallic.
    /// Zero assumption-escape primitives.
    #[kani::proof]
    fn prove_garment_surface_and_clear_vinyl_bounds() {
        let kind_tag: u8 = kani::any();
        let ior_milli: u16 = kani::any();
        let roughness_bps: u16 = kani::any();
        let transmission_bps: u16 = kani::any();
        let metallic_bps: u16 = kani::any();
        let sheen_bps: u16 = kani::any();
        let clearcoat_bps: u16 = kani::any();

        let surface = normalize_surface_descriptor(GarmentSurfaceDescriptor {
            kind: GarmentSurfaceKind::from_u8_mod(kind_tag),
            zone_label: "symbolic_zone",
            base_color: Rgb8::new(128, 128, 128),
            ior_milli,
            roughness_bps,
            transmission_bps,
            metallic_bps,
            sheen_bps,
            clearcoat_bps,
        });

        assert!(surface.is_valid());
        if matches!(surface.kind, GarmentSurfaceKind::ClearVinylStrap) {
            assert!(surface.ior_milli >= MIN_CLEAR_VINYL_IOR_MILLI);
            assert!(surface.transmission_bps >= 5_000);
            assert!(surface.metallic_bps == 0);
        }
    }
}
