//! Unified live 3D summon material descriptor bridge connecting Stage3D
//! hosiery/foil tables with wetness, gemstone IOR/dispersion, intaglio relief,
//! reduced-motion gating, and deterministic FNV-1a digest sealing.

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::material::{
    CardFoilMaterialEntry, HosieryMaterialEntry, MAX_ANISO_ROUGHNESS, MAX_DENIER, MAX_IOR,
    MIN_ANISO_ROUGHNESS, MIN_DENIER, MIN_IOR, RayRule, validate_card_foil_entry,
    validate_hosiery_entry,
};
use crate::timeline::{hash_bytes, hash_u64};

/// Maximum permitted spectral dispersion `n(F) - n(C)`.
pub const SUMMON_MAX_DISPERSION: f32 = 0.25;
/// Maximum permitted intaglio carving depth in micrometers (`2.500 mm`).
pub const SUMMON_MAX_INTAGLIO_RELIEF_UM: u32 = 2_500;
/// Maximum linear HDR emissive intensity prior to LDR tone clamping.
pub const SUMMON_MAX_HDR_EMISSIVE: f32 = 2.60;

/// Input payload for building a unified summon actor/card material descriptor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SummonLiveMaterialRequest {
    /// Stable material identifier key (sanitized to printable ASCII).
    pub material_id: String,
    /// Linear base albedo RGB (`0.0..=1.0`).
    pub base_albedo_rgb: [f32; 3],
    /// Linear HDR emissive RGB (`0.0..=SUMMON_MAX_HDR_EMISSIVE`).
    pub emissive_hdr_rgb: [f32; 3],
    /// Yarn denier (`MIN_DENIER..=MAX_DENIER`).
    pub denier: f32,
    /// Sheer Beer-Lambert optical transmission (`0.0..=1.0`).
    pub sheer_transmission: f32,
    /// Dynamic storm wetness weight (`0.0..=1.0`).
    pub wetness: f32,
    /// Dielectric IOR (`MIN_IOR..=MAX_IOR`).
    pub ior: f32,
    /// Spectral dispersion (`0.0..=SUMMON_MAX_DISPERSION`).
    pub dispersion: f32,
    /// Anisotropic tangent-U roughness (`MIN_ANISO_ROUGHNESS..=MAX_ANISO_ROUGHNESS`).
    pub roughness_u: f32,
    /// Anisotropic tangent-V roughness (`MIN_ANISO_ROUGHNESS..=MAX_ANISO_ROUGHNESS`).
    pub roughness_v: f32,
    /// Metallic reflectance factor (`0.0..=1.0`).
    pub metallic: f32,
    /// Incised intaglio carving relief depth in micrometers (`0..=2_500`).
    pub intaglio_relief_um: u32,
    /// Reverse-pavilion parallax carving flag.
    pub is_reverse_intaglio: bool,
    /// Enables WebGL2 hue-preserving LDR emissive clamping (`<= 1.0`).
    pub ldr_safe: bool,
    /// Enforces reduced-motion clamping.
    pub reduced_motion: bool,
}

/// Sanitized, bounded, digest-sealed live summon material descriptor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SummonLiveMaterialDescriptor {
    /// Pure-ASCII sanitized material identifier.
    pub material_id: String,
    /// Finite non-negative linear albedo RGB (`0.0..=1.0`).
    pub base_albedo_rgb: [f32; 3],
    /// Finite hue-preserving emissive RGB (`<= 1.0` when `ldr_safe`).
    pub emissive_rgb: [f32; 3],
    /// Clamped yarn denier (`3.0..=200.0`).
    pub denier: f32,
    /// Clamped sheer transmission (`0.0..=1.0`).
    pub sheer_transmission: f32,
    /// Derived sheer opacity (`1.0 - sheer_transmission`, clamped `0.0..=1.0`).
    pub effective_sheer_opacity: f32,
    /// Clamped wetness (`0.0..=1.0`).
    pub wetness: f32,
    /// Clamped dielectric IOR (`1.0..=2.5`).
    pub ior: f32,
    /// Clamped spectral dispersion (`0.0..=0.25`).
    pub dispersion: f32,
    /// Gem-to-air critical angle in radians (`0.0..=PI/2`).
    pub critical_angle_rad: f32,
    /// Clamped tangent-U roughness (`0.04..=0.96`).
    pub roughness_u: f32,
    /// Clamped tangent-V roughness (`0.04..=0.96`).
    pub roughness_v: f32,
    /// Clamped metallic weight (`0.0..=1.0`).
    pub metallic: f32,
    /// Clamped intaglio relief depth in micrometers (`0..=2_500`).
    pub intaglio_relief_um: u32,
    /// Reverse-pavilion parallax flag.
    pub is_reverse_intaglio: bool,
    /// Echoed `ldr_safe` flag.
    pub ldr_safe: bool,
    /// Echoed `reduced_motion` flag.
    pub reduced_motion: bool,
    /// Deterministic 64-bit FNV-1a digest reusing `crate::timeline::hash_bytes`.
    pub digest_u64: u64,
}

fn clamp_finite(raw: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if raw.is_finite() {
        raw.clamp(lo, hi)
    } else {
        fallback
    }
}

fn sanitize_ascii_id(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|ch| ch.is_ascii() && !ch.is_ascii_control())
        .take(128)
        .collect()
}

fn clamp_emissive_hue_safe(hdr: [f32; 3], ldr_safe: bool) -> [f32; 3] {
    let c = [
        clamp_finite(hdr[0], 0.0, SUMMON_MAX_HDR_EMISSIVE, 0.0),
        clamp_finite(hdr[1], 0.0, SUMMON_MAX_HDR_EMISSIVE, 0.0),
        clamp_finite(hdr[2], 0.0, SUMMON_MAX_HDR_EMISSIVE, 0.0),
    ];
    if !ldr_safe {
        return c;
    }
    let peak = c[0].max(c[1]).max(c[2]);
    if peak <= 1.0 {
        return c;
    }
    let scale = 1.0 / peak;
    [c[0] * scale, c[1] * scale, c[2] * scale]
}

fn hash_f32_canon(state: &mut u64, v: f32) {
    let norm = if v == 0.0 { 0.0_f32 } else { v };
    hash_bytes(state, &norm.to_bits().to_le_bytes());
}

fn compute_summon_material_digest(desc: &SummonLiveMaterialDescriptor) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    hash_bytes(&mut h, desc.material_id.as_bytes());
    hash_u64(&mut h, desc.material_id.len() as u64);
    for c in desc.base_albedo_rgb {
        hash_f32_canon(&mut h, c);
    }
    for c in desc.emissive_rgb {
        hash_f32_canon(&mut h, c);
    }
    hash_f32_canon(&mut h, desc.denier);
    hash_f32_canon(&mut h, desc.sheer_transmission);
    hash_f32_canon(&mut h, desc.effective_sheer_opacity);
    hash_f32_canon(&mut h, desc.wetness);
    hash_f32_canon(&mut h, desc.ior);
    hash_f32_canon(&mut h, desc.dispersion);
    hash_f32_canon(&mut h, desc.critical_angle_rad);
    hash_f32_canon(&mut h, desc.roughness_u);
    hash_f32_canon(&mut h, desc.roughness_v);
    hash_f32_canon(&mut h, desc.metallic);
    hash_bytes(&mut h, &desc.intaglio_relief_um.to_le_bytes());
    hash_bytes(&mut h, &[u8::from(desc.is_reverse_intaglio)]);
    hash_bytes(&mut h, &[u8::from(desc.ldr_safe)]);
    hash_bytes(&mut h, &[u8::from(desc.reduced_motion)]);
    h
}

/// Builds a strictly bounded, sanitized, digest-sealed [`SummonLiveMaterialDescriptor`].
#[must_use]
pub fn build_summon_live_material_descriptor(
    req: &SummonLiveMaterialRequest,
) -> SummonLiveMaterialDescriptor {
    let material_id = sanitize_ascii_id(&req.material_id);
    let base_albedo_rgb = [
        clamp_finite(req.base_albedo_rgb[0], 0.0, 1.0, 0.0),
        clamp_finite(req.base_albedo_rgb[1], 0.0, 1.0, 0.0),
        clamp_finite(req.base_albedo_rgb[2], 0.0, 1.0, 0.0),
    ];
    let emissive_rgb = clamp_emissive_hue_safe(req.emissive_hdr_rgb, req.ldr_safe);
    let denier = clamp_finite(req.denier, MIN_DENIER, MAX_DENIER, 15.0);
    let sheer_transmission = clamp_finite(req.sheer_transmission, 0.0, 1.0, 0.0);
    let effective_sheer_opacity = (1.0 - sheer_transmission).clamp(0.0, 1.0);
    let wetness = clamp_finite(req.wetness, 0.0, 1.0, 0.0);
    let ior = clamp_finite(req.ior, MIN_IOR, MAX_IOR, 1.50);
    let dispersion = clamp_finite(req.dispersion, 0.0, SUMMON_MAX_DISPERSION, 0.0);
    let critical_angle_rad = (1.0 / ior).clamp(0.0, 1.0).asin();
    let roughness_u = clamp_finite(
        req.roughness_u,
        MIN_ANISO_ROUGHNESS,
        MAX_ANISO_ROUGHNESS,
        0.35,
    );
    let roughness_v = clamp_finite(
        req.roughness_v,
        MIN_ANISO_ROUGHNESS,
        MAX_ANISO_ROUGHNESS,
        0.35,
    );
    let metallic = clamp_finite(req.metallic, 0.0, 1.0, 0.0);
    let intaglio_relief_um = req.intaglio_relief_um.min(SUMMON_MAX_INTAGLIO_RELIEF_UM);

    let mut desc = SummonLiveMaterialDescriptor {
        material_id,
        base_albedo_rgb,
        emissive_rgb,
        denier,
        sheer_transmission,
        effective_sheer_opacity,
        wetness,
        ior,
        dispersion,
        critical_angle_rad,
        roughness_u,
        roughness_v,
        metallic,
        intaglio_relief_um,
        is_reverse_intaglio: req.is_reverse_intaglio,
        ldr_safe: req.ldr_safe,
        reduced_motion: req.reduced_motion,
        digest_u64: 0,
    };
    desc.digest_u64 = compute_summon_material_digest(&desc);
    desc
}

/// Converts a validated [`HosieryMaterialEntry`] into a live summon material descriptor.
pub fn build_summon_live_material_from_hosiery(
    entry: &HosieryMaterialEntry,
    wetness: f32,
    reduced_motion: bool,
    ldr_safe: bool,
) -> Result<SummonLiveMaterialDescriptor> {
    validate_hosiery_entry(entry)?;
    let ior = match entry.ray_rule {
        RayRule::Transmissive { ior, .. } => ior,
        RayRule::Opaque | RayRule::AlphaMasked { .. } => 1.50,
    };
    let approx_trans = (-0.018 * entry.optics.denier.max(0.0))
        .exp()
        .clamp(0.0, 1.0);
    Ok(build_summon_live_material_descriptor(
        &SummonLiveMaterialRequest {
            material_id: entry.material_id.clone(),
            base_albedo_rgb: [0.18, 0.16, 0.24],
            emissive_hdr_rgb: [0.0, 0.0, 0.0],
            denier: entry.optics.denier,
            sheer_transmission: approx_trans,
            wetness,
            ior,
            dispersion: 0.012,
            roughness_u: entry.roughness_u,
            roughness_v: entry.roughness_v,
            metallic: 0.0,
            intaglio_relief_um: 0,
            is_reverse_intaglio: false,
            ldr_safe,
            reduced_motion,
        },
    ))
}

/// Converts a validated [`CardFoilMaterialEntry`] into a live summon material descriptor.
pub fn build_summon_live_material_from_foil(
    entry: &CardFoilMaterialEntry,
    wetness: f32,
    intaglio_relief_um: u32,
    is_reverse_intaglio: bool,
    reduced_motion: bool,
    ldr_safe: bool,
) -> Result<SummonLiveMaterialDescriptor> {
    validate_card_foil_entry(entry)?;
    let ior = match entry.ray_rule {
        RayRule::Transmissive { ior, .. } => ior,
        RayRule::Opaque | RayRule::AlphaMasked { .. } => 1.52,
    };
    let emissive = if reduced_motion {
        [entry.iridescence * 0.15; 3]
    } else {
        [
            entry.iridescence * 0.8,
            entry.iridescence * 1.1,
            entry.iridescence * 1.4,
        ]
    };
    Ok(build_summon_live_material_descriptor(
        &SummonLiveMaterialRequest {
            material_id: entry.material_id.clone(),
            base_albedo_rgb: [0.85, 0.80, 0.72],
            emissive_hdr_rgb: emissive,
            denier: MIN_DENIER,
            sheer_transmission: 0.0,
            wetness,
            ior,
            dispersion: 0.044 * entry.iridescence,
            roughness_u: entry.roughness_u,
            roughness_v: entry.roughness_v,
            metallic: entry.metallic,
            intaglio_relief_um,
            is_reverse_intaglio,
            ldr_safe,
            reduced_motion,
        },
    ))
}
