//! Catalog of all 9 embedded WGSL shaders (4 existing repository shaders + 5 shader-lab shaders),
//! suite validation, and byte-for-byte `HosieryUniformBlock` ABI verification.

use ef_cloth_hair_sim::HOSIERY_WGSL_SHADER;
use ef_vfx_summon::{HOLOGRAM_AVATAR_WGSL, SUMMON_CIRCLE_WGSL, WEAKNESS_BREAK_FLASH_WGSL};
use ef_viewport_wgpu_bridge::{HOSIERY_UNIFORM_BLOCK_SIZE, HosieryUniformBlock};
use serde::{Deserialize, Serialize};

use crate::reflector::{
    ShaderLabError, ShaderValidationReport, reflect_struct_layout, validate_and_reflect_wgsl,
};

/// Embedded WGSL source for the ReSTIR DI/GI reservoir resampling compute shader.
pub const RESTIR_DI_GI_WGSL: &str = include_str!("../assets/shaders/restir_di_gi.wgsl");

/// Embedded WGSL source for the online Neural Radiance Cache query/update compute shader.
pub const NRC_ONLINE_CACHE_WGSL: &str = include_str!("../assets/shaders/nrc_online_cache.wgsl");

/// Embedded WGSL source for the portable inline BVH path-tracing compute shader.
pub const BVH_PATHTRACE_INLINE_WGSL: &str =
    include_str!("../assets/shaders/bvh_pathtrace_inline.wgsl");

/// Embedded WGSL source for the physically-based anisotropic hosiery & diamond fishnet shader.
pub const HOSIERY_FISHNET_PBR_WGSL: &str =
    include_str!("../assets/shaders/hosiery_fishnet_pbr.wgsl");

/// Embedded WGSL source for the iridescent holographic foil tabletop card shader.
pub const CARD_FOIL_TABLETOP_WGSL: &str = include_str!("../assets/shaders/card_foil_tabletop.wgsl");

/// Embedded WGSL source for the portable XPBD cloth constraint solver compute shader (Scene 7).
pub const XPBD_CLOTH_SOLVE_WGSL: &str = include_str!("../assets/shaders/xpbd_cloth_solve.wgsl");

/// Embedded WGSL source for the portable LSS hair strand dynamics compute shader (Scene 8).
pub const LSS_HAIR_STRAND_STEP_WGSL: &str =
    include_str!("../assets/shaders/lss_hair_strand_step.wgsl");

/// G40 Scene 7 & Scene 8 cloth/hair compute shaders registered separately from [`ShaderId::ALL`].
pub const CLOTH_HAIR_COMPUTE_SHADERS: [(&str, &str); 2] = [
    ("xpbd_cloth_solve.wgsl", XPBD_CLOTH_SOLVE_WGSL),
    ("lss_hair_strand_step.wgsl", LSS_HAIR_STRAND_STEP_WGSL),
];

/// Validate, reflect, and cross-compile all G40 cloth/hair compute shaders via `naga`.
pub fn validate_cloth_hair_compute_shaders() -> Result<Vec<ShaderValidationReport>, ShaderLabError>
{
    CLOTH_HAIR_COMPUTE_SHADERS
        .iter()
        .map(|(name, source)| validate_and_reflect_wgsl(name, source))
        .collect()
}
/// Embedded WGSL source for the path-traced tabletop card foil, bevel, and coat-bounce compute shader.
pub const TABLETOP_CARD_PATHTRACE_WGSL: &str =
    include_str!("../assets/shaders/tabletop_card_pathtrace.wgsl");

/// Embedded WGSL source for the anisotropic micro-mesh fishnet and sheer denier optics II compute shader.
pub const HOSIERY_FISHNET_OPTICS_II_WGSL: &str =
    include_str!("../assets/shaders/hosiery_fishnet_optics_ii.wgsl");

/// Additional G43 path-traced tabletop and hosiery optics II shaders (Option A: kept separate from [`ShaderId::ALL`]).
pub const PATHTRACE_TABLETOP_SHADERS: [(&str, &str); 2] = [
    ("tabletop_card_pathtrace.wgsl", TABLETOP_CARD_PATHTRACE_WGSL),
    (
        "hosiery_fishnet_optics_ii.wgsl",
        HOSIERY_FISHNET_OPTICS_II_WGSL,
    ),
];

/// Provenance distinguishing existing repository shaders from shader-lab additions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShaderOrigin {
    /// Shader exported by an existing workspace crate.
    ExistingRepo,
    /// Shader authored and embedded inside `ef-shader-lab`.
    ShaderLab,
}

/// Complete identifier set covering all 9 tracked WGSL shaders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShaderId {
    /// Existing anisotropic hosiery shader from `ef-cloth-hair-sim`.
    HosieryAnisotropic,
    /// Existing summon hologram shader from `ef-vfx-summon`.
    HologramAvatar,
    /// Existing rotating summon ring shader from `ef-vfx-summon`.
    SummonCircle,
    /// Existing weakness break flash shader from `ef-vfx-summon`.
    WeaknessBreakFlash,
    /// New ReSTIR DI/GI reservoir resampling and pairwise MIS compute shader.
    RestirDiGi,
    /// New online NRC query and bounded tile-budget update compute shader.
    NrcOnlineCache,
    /// New portable inline BVH traversal and bounce ray-query compute shader.
    BvhPathtraceInline,
    /// New anisotropic hosiery and band-limited diamond fishnet PBR shader.
    HosieryFishnetPbr,
    /// New iridescent holographic foil tabletop card shader.
    CardFoilTabletop,
}

impl ShaderId {
    /// All 9 registered shaders in canonical validation order.
    pub const ALL: [Self; 9] = [
        Self::HosieryAnisotropic,
        Self::HologramAvatar,
        Self::SummonCircle,
        Self::WeaknessBreakFlash,
        Self::RestirDiGi,
        Self::NrcOnlineCache,
        Self::BvhPathtraceInline,
        Self::HosieryFishnetPbr,
        Self::CardFoilTabletop,
    ];

    /// Canonical filename-style identifier for this shader.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::HosieryAnisotropic => "hosiery_anisotropic.wgsl",
            Self::HologramAvatar => "hologram_avatar.wgsl",
            Self::SummonCircle => "summon_circle.wgsl",
            Self::WeaknessBreakFlash => "weakness_break_flash.wgsl",
            Self::RestirDiGi => "restir_di_gi.wgsl",
            Self::NrcOnlineCache => "nrc_online_cache.wgsl",
            Self::BvhPathtraceInline => "bvh_pathtrace_inline.wgsl",
            Self::HosieryFishnetPbr => "hosiery_fishnet_pbr.wgsl",
            Self::CardFoilTabletop => "card_foil_tabletop.wgsl",
        }
    }

    /// Return whether this shader originated in an existing crate or in `ef-shader-lab`.
    #[must_use]
    pub const fn origin(self) -> ShaderOrigin {
        match self {
            Self::HosieryAnisotropic
            | Self::HologramAvatar
            | Self::SummonCircle
            | Self::WeaknessBreakFlash => ShaderOrigin::ExistingRepo,
            Self::RestirDiGi
            | Self::NrcOnlineCache
            | Self::BvhPathtraceInline
            | Self::HosieryFishnetPbr
            | Self::CardFoilTabletop => ShaderOrigin::ShaderLab,
        }
    }

    /// Embedded WGSL source code string.
    #[must_use]
    pub const fn source(self) -> &'static str {
        match self {
            Self::HosieryAnisotropic => HOSIERY_WGSL_SHADER,
            Self::HologramAvatar => HOLOGRAM_AVATAR_WGSL,
            Self::SummonCircle => SUMMON_CIRCLE_WGSL,
            Self::WeaknessBreakFlash => WEAKNESS_BREAK_FLASH_WGSL,
            Self::RestirDiGi => RESTIR_DI_GI_WGSL,
            Self::NrcOnlineCache => NRC_ONLINE_CACHE_WGSL,
            Self::BvhPathtraceInline => BVH_PATHTRACE_INLINE_WGSL,
            Self::HosieryFishnetPbr => HOSIERY_FISHNET_PBR_WGSL,
            Self::CardFoilTabletop => CARD_FOIL_TABLETOP_WGSL,
        }
    }

    /// Validate, reflect, and cross-compile this shader via `naga`.
    pub fn validate(self) -> Result<ShaderValidationReport, ShaderLabError> {
        validate_and_reflect_wgsl(self.name(), self.source())
    }
}

/// Consolidated validation report across all 9 shaders plus ABI checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShaderSuiteReport {
    /// Individual validation reports in [`ShaderId::ALL`] order.
    pub reports: Vec<ShaderValidationReport>,
    /// Total number of shaders validated.
    pub total_shaders: usize,
    /// Number of existing repository shaders validated.
    pub existing_count: usize,
    /// Number of new shader-lab shaders validated.
    pub lab_count: usize,
    /// `true` when every shader passed strict validation and all three backends.
    pub all_valid: bool,
    /// Reflected byte size of `HosieryUniformBlock` in `hosiery_fishnet_pbr.wgsl`.
    pub hosiery_uniform_bytes: Option<u32>,
    /// `true` when `HosieryUniformBlock` matches `ef_viewport_wgpu_bridge::HosieryUniformBlock` byte-for-byte.
    pub hosiery_layout_matches_bridge: bool,
    /// Deterministic FNV-1a 64-bit suite digest combining all shader digests.
    pub suite_digest: u64,
}

/// Verify via `naga` reflection that `HosieryUniformBlock` in `hosiery_fishnet_pbr.wgsl`
/// matches the host `#[repr(C)]` 48-byte layout byte-for-byte and offset-for-offset.
pub fn verify_hosiery_uniform_layout() -> Result<u32, ShaderLabError> {
    let shader = ShaderId::HosieryFishnetPbr;
    let layout = reflect_struct_layout(shader.name(), shader.source(), "HosieryUniformBlock")?;
    let expected_size = HOSIERY_UNIFORM_BLOCK_SIZE as u32;

    if std::mem::size_of::<HosieryUniformBlock>() != HOSIERY_UNIFORM_BLOCK_SIZE {
        return Err(ShaderLabError::LayoutMismatch {
            shader: shader.name().to_string(),
            struct_name: "HosieryUniformBlock".to_string(),
            message: format!(
                "host size {} != expected constant {expected_size}",
                std::mem::size_of::<HosieryUniformBlock>()
            ),
        });
    }

    if layout.byte_size != expected_size {
        return Err(ShaderLabError::LayoutMismatch {
            shader: shader.name().to_string(),
            struct_name: "HosieryUniformBlock".to_string(),
            message: format!(
                "WGSL struct size {} != host size {expected_size}",
                layout.byte_size
            ),
        });
    }

    if !layout.byte_size.is_multiple_of(16) {
        return Err(ShaderLabError::LayoutMismatch {
            shader: shader.name().to_string(),
            struct_name: "HosieryUniformBlock".to_string(),
            message: format!(
                "WGSL struct size {} is not 16-byte aligned",
                layout.byte_size
            ),
        });
    }

    let expected_members: [(&str, u32); 12] = [
        ("denier", 0),
        ("anisotropic_ratio", 4),
        ("moire_filter_strength", 8),
        ("mip_bias_ev", 12),
        ("fresnel_f0", 16),
        ("weave_mode_u32", 20),
        ("transmission_r", 24),
        ("transmission_g", 28),
        ("transmission_b", 32),
        ("pad", 36),
        ("pad_align_0", 40),
        ("pad_align_1", 44),
    ];

    if layout.members.len() != expected_members.len() {
        return Err(ShaderLabError::LayoutMismatch {
            shader: shader.name().to_string(),
            struct_name: "HosieryUniformBlock".to_string(),
            message: format!(
                "expected {} fields, observed {}",
                expected_members.len(),
                layout.members.len()
            ),
        });
    }

    for (actual, (expected_name, expected_offset)) in layout.members.iter().zip(expected_members) {
        if actual.name != expected_name || actual.offset != expected_offset {
            return Err(ShaderLabError::LayoutMismatch {
                shader: shader.name().to_string(),
                struct_name: "HosieryUniformBlock".to_string(),
                message: format!(
                    "expected field '{expected_name}' at offset {expected_offset}, observed '{}' at offset {}",
                    actual.name, actual.offset
                ),
            });
        }
    }

    Ok(layout.byte_size)
}

/// Exact byte size of `UnifiedPathReservoir` in `restir_di_gi.wgsl` (4 × 16-byte vectors).
pub const UNIFIED_PATH_RESERVOIR_BYTES: u32 = 64;

/// Verify via `naga` reflection that `UnifiedPathReservoir` in `restir_di_gi.wgsl`
/// is exactly 64 bytes (16-byte aligned) with deterministic scalar field offsets.
pub fn verify_unified_path_reservoir_layout() -> Result<u32, ShaderLabError> {
    let shader = ShaderId::RestirDiGi;
    let layout = reflect_struct_layout(shader.name(), shader.source(), "UnifiedPathReservoir")?;
    if layout.byte_size != UNIFIED_PATH_RESERVOIR_BYTES {
        return Err(ShaderLabError::LayoutMismatch {
            shader: shader.name().to_string(),
            struct_name: "UnifiedPathReservoir".to_string(),
            message: format!(
                "WGSL struct size {} != expected {UNIFIED_PATH_RESERVOIR_BYTES}",
                layout.byte_size
            ),
        });
    }
    if !layout.byte_size.is_multiple_of(16) {
        return Err(ShaderLabError::LayoutMismatch {
            shader: shader.name().to_string(),
            struct_name: "UnifiedPathReservoir".to_string(),
            message: format!(
                "WGSL struct size {} is not 16-byte aligned",
                layout.byte_size
            ),
        });
    }
    let expected_members: [(&str, u32); 16] = [
        ("selected_r", 0),
        ("selected_g", 4),
        ("selected_b", 8),
        ("target_pdf", 12),
        ("weight_sum", 16),
        ("final_weight", 20),
        ("sample_count", 24),
        ("path_flags", 28),
        ("rc_pos_x", 32),
        ("rc_pos_y", 36),
        ("rc_pos_z", 40),
        ("rc_roughness", 44),
        ("pss_seed", 48),
        ("jacobian_abs", 52),
        ("reciprocal_idx", 56),
        ("sample_id", 60),
    ];
    if layout.members.len() != expected_members.len() {
        return Err(ShaderLabError::LayoutMismatch {
            shader: shader.name().to_string(),
            struct_name: "UnifiedPathReservoir".to_string(),
            message: format!(
                "expected {} fields, observed {}",
                expected_members.len(),
                layout.members.len()
            ),
        });
    }
    for (actual, (expected_name, expected_offset)) in layout.members.iter().zip(expected_members) {
        if actual.name != expected_name || actual.offset != expected_offset {
            return Err(ShaderLabError::LayoutMismatch {
                shader: shader.name().to_string(),
                struct_name: "UnifiedPathReservoir".to_string(),
                message: format!(
                    "expected field '{expected_name}' at offset {expected_offset}, observed '{}' at offset {}",
                    actual.name, actual.offset
                ),
            });
        }
    }
    Ok(layout.byte_size)
}

fn compute_suite_digest(
    reports: &[ShaderValidationReport],
    hosiery_uniform_bytes: Option<u32>,
    hosiery_layout_matches_bridge: bool,
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &byte in bytes {
            *h ^= u64::from(byte);
            *h = h.wrapping_mul(0x0100_0000_01b3_u64);
        }
    };

    for report in reports {
        mix(&mut hash, report.shader_name.as_bytes());
        mix(&mut hash, &report.digest.to_le_bytes());
    }
    mix(&mut hash, &hosiery_uniform_bytes.unwrap_or(0).to_le_bytes());
    mix(&mut hash, &[u8::from(hosiery_layout_matches_bridge)]);
    hash
}

/// Validate, reflect, and cross-compile all 9 shaders plus verify the `HosieryUniformBlock` ABI.
pub fn validate_all_shaders() -> Result<ShaderSuiteReport, ShaderLabError> {
    let mut reports = Vec::with_capacity(ShaderId::ALL.len());
    let mut existing_count = 0usize;
    let mut lab_count = 0usize;

    for id in ShaderId::ALL {
        match id.origin() {
            ShaderOrigin::ExistingRepo => existing_count += 1,
            ShaderOrigin::ShaderLab => lab_count += 1,
        }
        reports.push(id.validate()?);
    }

    let hosiery_uniform_bytes = verify_hosiery_uniform_layout()?;
    let all_valid = reports.iter().all(|r| r.validation_ok);
    let suite_digest = compute_suite_digest(&reports, Some(hosiery_uniform_bytes), true);

    Ok(ShaderSuiteReport {
        total_shaders: reports.len(),
        existing_count,
        lab_count,
        all_valid,
        hosiery_uniform_bytes: Some(hosiery_uniform_bytes),
        hosiery_layout_matches_bridge: true,
        suite_digest,
        reports,
    })
}

/// Run the full shader-lab validation suite without aborting on individual shader errors.
#[must_use]
pub fn run_shader_lab_showcase() -> ShaderSuiteReport {
    let mut reports = Vec::with_capacity(ShaderId::ALL.len());
    let mut existing_count = 0usize;
    let mut lab_count = 0usize;
    let mut all_valid = true;

    for id in ShaderId::ALL {
        match id.origin() {
            ShaderOrigin::ExistingRepo => existing_count += 1,
            ShaderOrigin::ShaderLab => lab_count += 1,
        }
        match id.validate() {
            Ok(report) => {
                if !report.validation_ok {
                    all_valid = false;
                }
                reports.push(report);
            }
            Err(_) => {
                all_valid = false;
                reports.push(ShaderValidationReport {
                    shader_name: id.name().to_string(),
                    entry_points: Vec::new(),
                    bindings: Vec::new(),
                    wgsl_out_bytes: 0,
                    spirv_words: 0,
                    msl_out_bytes: 0,
                    validation_ok: false,
                    digest: 0,
                });
            }
        }
    }

    let (hosiery_uniform_bytes, hosiery_layout_matches_bridge) =
        match verify_hosiery_uniform_layout() {
            Ok(bytes) => (Some(bytes), true),
            Err(_) => {
                all_valid = false;
                (None, false)
            }
        };

    let suite_digest = compute_suite_digest(
        &reports,
        hosiery_uniform_bytes,
        hosiery_layout_matches_bridge,
    );

    ShaderSuiteReport {
        total_shaders: reports.len(),
        existing_count,
        lab_count,
        all_valid,
        hosiery_uniform_bytes,
        hosiery_layout_matches_bridge,
        suite_digest,
        reports,
    }
}
