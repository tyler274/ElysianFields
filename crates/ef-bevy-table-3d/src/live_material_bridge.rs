//! Unified live 3D tabletop summon/commander material descriptor bridge aligning
//! canonical hosiery, dynamic rain wetness, gemstone dispersion, and intaglio
//! relief ranges without adding external crate dependencies.

use serde::{Deserialize, Serialize};

use crate::gemcut_bridge::{
    GEM_STELLARON_MAX_HDR_EMISSIVE, StellaronGemVariant, clamp_emissive_preserving_hue,
};
use crate::weather_gem_bridge::{
    TABLETOP_DRY_ROUGHNESS_BASELINE, TABLETOP_REDUCED_MOTION_FLASH_CAP,
    TABLETOP_WET_ROUGHNESS_FLOOR, TabletopAtmosphereFxDescriptor,
};

/// Minimum allowed hosiery yarn denier.
pub const BRIDGE_MIN_DENIER: f32 = 3.0;
/// Maximum allowed hosiery yarn denier.
pub const BRIDGE_MAX_DENIER: f32 = 200.0;
/// Minimum allowed dielectric index of refraction.
pub const BRIDGE_MIN_IOR: f32 = 1.0;
/// Maximum allowed dielectric index of refraction.
pub const BRIDGE_MAX_IOR: f32 = 2.5;
/// Maximum allowed Abbe-scale spectral dispersion (`n(F) - n(C)`).
pub const BRIDGE_MAX_DISPERSION: f32 = 0.25;
/// Maximum allowed incised intaglio relief depth in micrometers (`2.500 mm`).
pub const BRIDGE_MAX_INTAGLIO_RELIEF_UM: u32 = 2_500;
/// Minimum allowed anisotropic PBR roughness.
pub const BRIDGE_MIN_ROUGHNESS: f32 = 0.04;
/// Maximum allowed anisotropic PBR roughness.
pub const BRIDGE_MAX_ROUGHNESS: f32 = 0.96;
/// Maximum allowed linear HDR emissive intensity before tone clamping.
pub const BRIDGE_MAX_HDR_EMISSIVE: f32 = GEM_STELLARON_MAX_HDR_EMISSIVE;
/// Maximum lightning flash multiplier permitted when `reduced_motion` is enabled.
pub const BRIDGE_REDUCED_MOTION_FLASH_CAP: f32 = TABLETOP_REDUCED_MOTION_FLASH_CAP;

/// Material archetype routed onto a live 3D tabletop card or summon actor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabletopMaterialProfileKind {
    /// Metallic / clearcoat tabletop card foil surface.
    CardFoil,
    /// Sheer / semi-opaque anisotropic hosiery weave surface.
    HosierySheer,
    /// Refractive faceted gemstone crystal surface.
    GemCrystal,
    /// Incised front or reverse-pavilion intaglio relief surface.
    IntaglioRelief,
}

impl TabletopMaterialProfileKind {
    /// Canonical discriminant for deterministic digest folding.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::CardFoil => 0,
            Self::HosierySheer => 1,
            Self::GemCrystal => 2,
            Self::IntaglioRelief => 3,
        }
    }
}

/// Raw input descriptor fed into the unified live 3D tabletop material bridge.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TabletopLiveMaterialInput {
    /// Target material profile family.
    pub profile_kind: TabletopMaterialProfileKind,
    /// Base linear RGB albedo (`0.0..=1.0`).
    pub base_albedo_rgb: [f32; 3],
    /// Raw linear HDR emissive RGB (`0.0..=BRIDGE_MAX_HDR_EMISSIVE`).
    pub emissive_hdr_rgb: [f32; 3],
    /// Hosiery yarn denier (`3.0..=200.0`).
    pub denier: f32,
    /// Sheer optical transmission factor (`0.0..=1.0`).
    pub sheer_transmission: f32,
    /// Accumulated rain/storm wetness (`0.0..=1.0`).
    pub wetness: f32,
    /// Dielectric index of refraction (`1.0..=2.5`).
    pub ior: f32,
    /// Spectral dispersion spread `n(F) - n(C)` (`0.0..=0.25`).
    pub dispersion: f32,
    /// Anisotropic tangent-U roughness (`0.04..=0.96`).
    pub roughness_u: f32,
    /// Anisotropic tangent-V roughness (`0.04..=0.96`).
    pub roughness_v: f32,
    /// Metallic reflectance factor (`0.0..=1.0`).
    pub metallic: f32,
    /// Incised intaglio carving depth in micrometers (`0..=2_500`).
    pub intaglio_relief_um: u32,
    /// `true` when reverse-pavilion intaglio relief parallax is active.
    pub is_reverse_intaglio: bool,
    /// Raw lightning flash intensity (`0.0..=1.0`).
    pub lightning_flash: f32,
    /// Enables WebGL2 hue-preserving LDR emissive clamping.
    pub ldr_safe: bool,
    /// Enforces reduced-motion caps (`0.0` ripple, capped flash).
    pub reduced_motion: bool,
}

impl Default for TabletopLiveMaterialInput {
    fn default() -> Self {
        Self {
            profile_kind: TabletopMaterialProfileKind::CardFoil,
            base_albedo_rgb: [0.85, 0.85, 0.90],
            emissive_hdr_rgb: [0.0, 0.0, 0.0],
            denier: 15.0,
            sheer_transmission: 0.65,
            wetness: 0.0,
            ior: 1.54,
            dispersion: 0.018,
            roughness_u: 0.24,
            roughness_v: 0.42,
            metallic: 0.50,
            intaglio_relief_um: 0,
            is_reverse_intaglio: false,
            lightning_flash: 0.0,
            ldr_safe: false,
            reduced_motion: false,
        }
    }
}

/// Sanitized, bounded, digest-sealed descriptor emitted to Bevy 3D tabletop shaders.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TabletopLiveMaterialDescriptor {
    /// Material profile family.
    pub profile_kind: TabletopMaterialProfileKind,
    /// Finite non-negative linear RGB albedo clamped to `0.0..=1.0`.
    pub base_albedo_rgb: [f32; 3],
    /// Hue-preserving clamped emissive RGB (`<= 1.0` when `ldr_safe`).
    pub emissive_rgb: [f32; 3],
    /// Clamped hosiery denier (`3.0..=200.0`).
    pub denier: f32,
    /// Clamped sheer transmission (`0.0..=1.0`).
    pub sheer_transmission: f32,
    /// Clamped rain wetness (`0.0..=1.0`).
    pub wetness: f32,
    /// Clamped dielectric IOR (`1.0..=2.5`).
    pub ior: f32,
    /// Clamped spectral dispersion (`0.0..=0.25`).
    pub dispersion: f32,
    /// Dielectric gem-to-air critical angle in radians (`0.0..=PI/2`).
    pub critical_angle_rad: f32,
    /// Clamped tangent-U roughness (`0.04..=0.96`).
    pub roughness_u: f32,
    /// Clamped tangent-V roughness (`0.04..=0.96`).
    pub roughness_v: f32,
    /// Wet clearcoat roughness floor (`0.04..=0.65`).
    pub wet_roughness_floor: f32,
    /// Clamped metallic weight (`0.0..=1.0`).
    pub metallic: f32,
    /// Clamped intaglio relief depth in micrometers (`0..=2_500`).
    pub intaglio_relief_um: u32,
    /// Normalized intaglio relief depth (`0.0..=1.0`).
    pub normalized_relief_depth: f32,
    /// Reverse-pavilion parallax flag.
    pub is_reverse_intaglio: bool,
    /// Effective lightning flash after reduced-motion gating (`0.0..=1.0`).
    pub effective_flash: f32,
    /// Puddle ripple amplitude (`0.0` under `reduced_motion`).
    pub ripple_amp: f32,
    /// Echoed `ldr_safe` flag.
    pub ldr_safe: bool,
    /// Echoed `reduced_motion` flag.
    pub reduced_motion: bool,
    /// Deterministic 64-bit FNV-1a digest sealing all canonical quantized fields.
    pub digest_u64: u64,
}

fn clamp_finite_range(raw: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if raw.is_finite() {
        raw.clamp(lo, hi)
    } else {
        fallback
    }
}

fn clamp_unit_rgb(rgb: [f32; 3]) -> [f32; 3] {
    [
        clamp_finite_range(rgb[0], 0.0, 1.0, 0.0),
        clamp_finite_range(rgb[1], 0.0, 1.0, 0.0),
        clamp_finite_range(rgb[2], 0.0, 1.0, 0.0),
    ]
}

fn clamp_hdr_rgb(rgb: [f32; 3]) -> [f32; 3] {
    [
        clamp_finite_range(rgb[0], 0.0, BRIDGE_MAX_HDR_EMISSIVE, 0.0),
        clamp_finite_range(rgb[1], 0.0, BRIDGE_MAX_HDR_EMISSIVE, 0.0),
        clamp_finite_range(rgb[2], 0.0, BRIDGE_MAX_HDR_EMISSIVE, 0.0),
    ]
}

fn mix_bytes_64(state: &mut u64, bytes: &[u8]) {
    const PRIME: u64 = 0x0100_0000_01b3;
    for &b in bytes {
        *state ^= u64::from(b);
        *state = state.wrapping_mul(PRIME);
    }
}

fn mix_f32_canon(state: &mut u64, value: f32) {
    let norm = if value == 0.0 { 0.0_f32 } else { value };
    mix_bytes_64(state, &norm.to_bits().to_le_bytes());
}

fn compute_descriptor_digest(desc: &TabletopLiveMaterialDescriptor) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    mix_bytes_64(&mut h, &[desc.profile_kind.code()]);
    for c in desc.base_albedo_rgb {
        mix_f32_canon(&mut h, c);
    }
    for c in desc.emissive_rgb {
        mix_f32_canon(&mut h, c);
    }
    mix_f32_canon(&mut h, desc.denier);
    mix_f32_canon(&mut h, desc.sheer_transmission);
    mix_f32_canon(&mut h, desc.wetness);
    mix_f32_canon(&mut h, desc.ior);
    mix_f32_canon(&mut h, desc.dispersion);
    mix_f32_canon(&mut h, desc.critical_angle_rad);
    mix_f32_canon(&mut h, desc.roughness_u);
    mix_f32_canon(&mut h, desc.roughness_v);
    mix_f32_canon(&mut h, desc.wet_roughness_floor);
    mix_f32_canon(&mut h, desc.metallic);
    mix_bytes_64(&mut h, &desc.intaglio_relief_um.to_le_bytes());
    mix_f32_canon(&mut h, desc.normalized_relief_depth);
    mix_bytes_64(&mut h, &[u8::from(desc.is_reverse_intaglio)]);
    mix_f32_canon(&mut h, desc.effective_flash);
    mix_f32_canon(&mut h, desc.ripple_amp);
    mix_bytes_64(&mut h, &[u8::from(desc.ldr_safe)]);
    mix_bytes_64(&mut h, &[u8::from(desc.reduced_motion)]);
    h
}

/// Builds a strictly bounded, finite, digest-sealed [`TabletopLiveMaterialDescriptor`].
#[must_use]
pub fn build_tabletop_live_material_descriptor(
    input: &TabletopLiveMaterialInput,
) -> TabletopLiveMaterialDescriptor {
    let base_albedo_rgb = clamp_unit_rgb(input.base_albedo_rgb);
    let emissive_hdr = clamp_hdr_rgb(input.emissive_hdr_rgb);
    let emissive_rgb = clamp_emissive_preserving_hue(emissive_hdr, input.ldr_safe);

    let denier = clamp_finite_range(input.denier, BRIDGE_MIN_DENIER, BRIDGE_MAX_DENIER, 15.0);
    let sheer_transmission = clamp_finite_range(input.sheer_transmission, 0.0, 1.0, 0.0);
    let wetness = clamp_finite_range(input.wetness, 0.0, 1.0, 0.0);
    let ior = clamp_finite_range(input.ior, BRIDGE_MIN_IOR, BRIDGE_MAX_IOR, 1.54);
    let dispersion = clamp_finite_range(input.dispersion, 0.0, BRIDGE_MAX_DISPERSION, 0.0);
    let critical_angle_rad = (1.0 / ior).clamp(0.0, 1.0).asin();

    let roughness_u = clamp_finite_range(
        input.roughness_u,
        BRIDGE_MIN_ROUGHNESS,
        BRIDGE_MAX_ROUGHNESS,
        0.35,
    );
    let roughness_v = clamp_finite_range(
        input.roughness_v,
        BRIDGE_MIN_ROUGHNESS,
        BRIDGE_MAX_ROUGHNESS,
        0.35,
    );
    let wet_roughness_floor = (TABLETOP_DRY_ROUGHNESS_BASELINE * (1.0 - wetness)
        + TABLETOP_WET_ROUGHNESS_FLOOR * wetness)
        .clamp(
            TABLETOP_WET_ROUGHNESS_FLOOR,
            TABLETOP_DRY_ROUGHNESS_BASELINE,
        );
    let metallic = clamp_finite_range(input.metallic, 0.0, 1.0, 0.0);

    let intaglio_relief_um = input.intaglio_relief_um.min(BRIDGE_MAX_INTAGLIO_RELIEF_UM);
    let normalized_relief_depth =
        (intaglio_relief_um as f32 / BRIDGE_MAX_INTAGLIO_RELIEF_UM as f32).clamp(0.0, 1.0);

    let raw_flash = clamp_finite_range(input.lightning_flash, 0.0, 1.0, 0.0);
    let effective_flash = if input.reduced_motion {
        raw_flash.min(BRIDGE_REDUCED_MOTION_FLASH_CAP)
    } else {
        raw_flash
    };
    let ripple_amp = if input.reduced_motion {
        0.0
    } else {
        (wetness * 0.85 + effective_flash * 0.15).clamp(0.0, 1.0)
    };

    let mut desc = TabletopLiveMaterialDescriptor {
        profile_kind: input.profile_kind,
        base_albedo_rgb,
        emissive_rgb,
        denier,
        sheer_transmission,
        wetness,
        ior,
        dispersion,
        critical_angle_rad,
        roughness_u,
        roughness_v,
        wet_roughness_floor,
        metallic,
        intaglio_relief_um,
        normalized_relief_depth,
        is_reverse_intaglio: input.is_reverse_intaglio,
        effective_flash,
        ripple_amp,
        ldr_safe: input.ldr_safe,
        reduced_motion: input.reduced_motion,
        digest_u64: 0,
    };
    desc.digest_u64 = compute_descriptor_digest(&desc);
    desc
}

/// Bridges an existing [`TabletopAtmosphereFxDescriptor`] and crystal variant
/// directly into a unified [`TabletopLiveMaterialDescriptor`].
#[must_use]
pub fn build_tabletop_live_material_from_atmosphere(
    atmo: &TabletopAtmosphereFxDescriptor,
    variant: StellaronGemVariant,
    denier: f32,
    ior: f32,
    dispersion: f32,
    intaglio_relief_um: u32,
) -> TabletopLiveMaterialDescriptor {
    let base_rgba = variant.base_rgba();
    let profile_kind = if intaglio_relief_um > 0 {
        TabletopMaterialProfileKind::IntaglioRelief
    } else {
        TabletopMaterialProfileKind::GemCrystal
    };
    build_tabletop_live_material_descriptor(&TabletopLiveMaterialInput {
        profile_kind,
        base_albedo_rgb: [base_rgba[0], base_rgba[1], base_rgba[2]],
        emissive_hdr_rgb: atmo.arena_flash_emissive_rgb,
        denier,
        sheer_transmission: base_rgba[3],
        wetness: atmo.card_wet_coat_weight,
        ior,
        dispersion,
        roughness_u: variant.perceptual_roughness(),
        roughness_v: variant.perceptual_roughness(),
        metallic: variant.metallic(),
        intaglio_relief_um,
        is_reverse_intaglio: atmo.intaglio_depth_offset > 0.5,
        lightning_flash: atmo.thunder_camera_shake_amp,
        ldr_safe: atmo.ldr_safe,
        reduced_motion: atmo.reduced_motion,
    })
}
