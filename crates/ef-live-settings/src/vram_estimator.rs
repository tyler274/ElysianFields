//! Profiled VRAM budget breakdown, FPS impact & bottleneck predictor, and
//! `Recommended` auto-tuner.

use serde::{Deserialize, Serialize};

use crate::settings::{
    CardArtResolution, CardArtStylePreference, GameSettingsV1, GraphicsPreset, HairLod,
    KineticMenuStyle, MAX_RENDER_SCALE, MIN_RENDER_SCALE, MsaaMode, QualityTier, RayTracingTier,
    RaytracedAcousticsTier, Upscaler, VolumetricFogQuality, WeatherWetnessQuality, snap_target_fps,
};

/// Lower bound enforced on all estimated FPS values.
pub const MIN_ESTIMATED_FPS: f32 = 1.0;
/// Upper bound enforced on all estimated FPS values.
pub const MAX_ESTIMATED_FPS: f32 = 500.0;
/// Minimum green-zone VRAM headroom required on discrete GPUs (MB).
pub const DISCRETE_GREEN_HEADROOM_MB: u64 = 1024;
/// Minimum yellow-zone VRAM headroom before red warning on discrete GPUs (MB).
pub const DISCRETE_YELLOW_HEADROOM_MB: u64 = 256;

const BASE_1080P_PIXELS: u64 = 1920 * 1080;

/// Built-in hardware benchmark profiles covering desktop, laptop, WebGPU, and mobile.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HardwarePreset {
    /// Enthusiast 24 GB desktop GPU with hardware ray tracing.
    DesktopRtx4090_24Gb,
    /// Mainstream 8 GB desktop GPU with hardware ray tracing.
    MidRange_8Gb,
    /// Gaming laptop 6 GB GPU with modest thermal/CPU envelope.
    Laptop_6Gb,
    /// Integrated 2 GB shared-memory WebGPU adapter (no HW RT).
    IntegratedWebGpu_2Gb,
    /// Mobile 4 GB SoC unified memory adapter (no HW RT).
    MobileSoc_4Gb,
}

/// Hardware capability and baseline timing profile driving VRAM/FPS estimation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HardwareProfile {
    /// Human-readable adapter label.
    pub gpu_name: String,
    /// Total adapter VRAM or graphics-accessible unified memory (MB).
    pub total_vram_mb: u64,
    /// Memory reserved by the OS, compositor, and browser runtime (MB).
    pub os_reserved_mb: u64,
    /// Whether hardware ray-tracing cores (DXR/VK_KHR_ray_tracing) are present.
    pub has_hw_rt: bool,
    /// Whether this adapter has dedicated discrete VRAM (enforces 1024 MB Green headroom).
    pub is_discrete: bool,
    /// Logical CPU thread count available to simulation/audio jobs.
    pub cpu_threads: u32,
    /// Measured baseline FPS at `1920x1080`, `High` preset, `render_scale = 1.0`.
    pub measured_baseline_fps: f32,
    /// Measured CPU frame time at baseline (ms).
    pub measured_cpu_ms: f32,
    /// Measured GPU frame time at baseline (ms).
    pub measured_gpu_ms: f32,
}

impl HardwareProfile {
    /// Constructs a realistic built-in [`HardwareProfile`] preset.
    #[must_use]
    pub fn from_preset(preset: HardwarePreset) -> Self {
        match preset {
            HardwarePreset::DesktopRtx4090_24Gb => Self {
                gpu_name: "RTX 4090 24 GB".to_string(),
                total_vram_mb: 24_576,
                os_reserved_mb: 1_280,
                has_hw_rt: true,
                is_discrete: true,
                cpu_threads: 16,
                measured_baseline_fps: 240.0,
                measured_cpu_ms: 3.2,
                measured_gpu_ms: 4.1,
            },
            HardwarePreset::MidRange_8Gb => Self {
                gpu_name: "Mid-Range 8 GB".to_string(),
                total_vram_mb: 8_192,
                os_reserved_mb: 896,
                has_hw_rt: true,
                is_discrete: true,
                cpu_threads: 8,
                measured_baseline_fps: 96.0,
                measured_cpu_ms: 6.0,
                measured_gpu_ms: 10.4,
            },
            HardwarePreset::Laptop_6Gb => Self {
                gpu_name: "Laptop 6 GB".to_string(),
                total_vram_mb: 6_144,
                os_reserved_mb: 768,
                has_hw_rt: false,
                is_discrete: true,
                cpu_threads: 8,
                measured_baseline_fps: 68.0,
                measured_cpu_ms: 7.5,
                measured_gpu_ms: 14.6,
            },
            HardwarePreset::IntegratedWebGpu_2Gb => Self {
                gpu_name: "Integrated WebGPU 2 GB".to_string(),
                total_vram_mb: 2_048,
                os_reserved_mb: 384,
                has_hw_rt: false,
                is_discrete: false,
                cpu_threads: 4,
                measured_baseline_fps: 34.0,
                measured_cpu_ms: 11.5,
                measured_gpu_ms: 29.0,
            },
            HardwarePreset::MobileSoc_4Gb => Self {
                gpu_name: "Mobile SoC 4 GB".to_string(),
                total_vram_mb: 4_096,
                os_reserved_mb: 1_024,
                has_hw_rt: false,
                is_discrete: false,
                cpu_threads: 6,
                measured_baseline_fps: 42.0,
                measured_cpu_ms: 10.0,
                measured_gpu_ms: 23.5,
            },
        }
    }

    /// Memory budget available to the game process after OS reservation (MB).
    #[must_use]
    pub const fn available_budget_mb(&self) -> u64 {
        self.total_vram_mb.saturating_sub(self.os_reserved_mb)
    }

    /// Minimum headroom required for [`VramStatus::Green`] (MB).
    #[must_use]
    pub const fn green_headroom_floor_mb(&self) -> u64 {
        green_headroom_floor(self.available_budget_mb(), self.is_discrete)
    }
}

/// VRAM safety zone indicator rendered by the settings budget bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum VramStatus {
    /// Comfortable headroom remaining (`>= 1024 MB` on discrete GPUs).
    Green,
    /// Tight fit approaching paging threshold.
    Yellow,
    /// Critical pressure or active budget overflow / thrashing.
    Red,
}

/// Segmented memory breakdown for the live VRAM budget meter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VramBudgetBreakdown {
    /// Streamed albedo/normal/material textures (MB).
    pub textures_mb: u64,
    /// Swapchain, G-buffer, HDR, MSAA, upscaler history, and post-FX targets (MB).
    pub render_targets_mb: u64,
    /// Directional and local shadow map atlases (MB).
    pub shadows_mb: u64,
    /// Volumetric fog froxel grids (MB).
    pub volumetric_fog_mb: u64,
    /// Ray-tracing BLAS/TLAS BVH structures and ReSTIR denoiser reservoirs (MB).
    pub raytracing_bvh_mb: u64,
    /// Character hair and cloth simulation GPU arenas (MB).
    pub hair_cloth_arenas_mb: u64,
    /// Weather particles, raindrop splash maps, and wetness render targets (MB).
    pub weather_particles_mb: u64,
    /// Spatial audio buffers, IRs, and ray-traced acoustics scene BVH (MB).
    pub audio_buffers_mb: u64,
    /// UI atlases, kinetic menu shapes, and font caches (MB).
    pub ui_atlas_mb: u64,
    /// Resident card-art texture atlas cache (MB).
    pub card_art_atlas_mb: u64,
    /// Exact checked sum of all 10 memory segments (MB).
    pub total_estimated_mb: u64,
    /// Usable adapter budget after OS reservation (MB).
    pub available_budget_mb: u64,
    /// Signed remaining headroom (`available - total`); negative means overflow (MB).
    pub headroom_mb: i64,
    /// Ratio `total_estimated_mb / max(available_budget_mb, 1)`.
    pub usage_ratio: f32,
    /// Exhaustive safety zone classification.
    pub status: VramStatus,
}

impl VramBudgetBreakdown {
    /// Returns the exact sum of all 10 segment buckets using saturating addition.
    #[must_use]
    pub const fn sum_segments(&self) -> u64 {
        self.textures_mb
            .saturating_add(self.render_targets_mb)
            .saturating_add(self.shadows_mb)
            .saturating_add(self.volumetric_fog_mb)
            .saturating_add(self.raytracing_bvh_mb)
            .saturating_add(self.hair_cloth_arenas_mb)
            .saturating_add(self.weather_particles_mb)
            .saturating_add(self.audio_buffers_mb)
            .saturating_add(self.ui_atlas_mb)
            .saturating_add(self.card_art_atlas_mb)
    }
}

/// Qualitative performance cost badge for tooltips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CostTier {
    /// Minor frame-time impact (`<= 2 ms` or `<= 5%` FPS delta).
    Low,
    /// Noticeable impact (`<= 5 ms` or `<= 15%` FPS delta).
    Medium,
    /// Heavy impact (`<= 12 ms` or `<= 30%` FPS delta).
    High,
    /// Very heavy impact (`> 12 ms` or `> 30%` FPS delta).
    Extreme,
}

/// Dominant frame-time bottleneck category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BottleneckKind {
    /// CPU and GPU frame times are well balanced.
    Balanced,
    /// Frame time is dominated by GPU shading, RT, or resolution.
    GpuBound,
    /// Frame time is dominated by CPU simulation, acoustics, or draw submission.
    CpuBound,
    /// Estimated VRAM exceeds usable budget, causing PCIe thrashing.
    VramThrash,
}

/// Per-setting tooltip delta comparing a candidate configuration against a baseline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingFpsDelta {
    /// Dotted setting identifier.
    pub key: String,
    /// FPS change (`candidate - baseline`).
    pub delta_fps: f32,
    /// Signed VRAM change in MB (`candidate - baseline`).
    pub delta_vram_mb: i64,
    /// Cost badge derived from magnitude of FPS/VRAM impact.
    pub cost_tier: CostTier,
    /// Short tooltip line suitable for hover UI.
    pub tooltip: String,
}

/// Predicted frame rate, frame times, bottleneck diagnosis, and per-knob tooltip deltas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FpsImpactEstimate {
    /// Clamped estimated FPS in `[1.0, 500.0]`.
    pub estimated_fps: f32,
    /// FPS delta relative to `reference` settings (`candidate - reference`).
    pub delta_fps: f32,
    /// Predicted CPU frame time (ms).
    pub estimated_cpu_ms: f32,
    /// Predicted GPU frame time (ms).
    pub estimated_gpu_ms: f32,
    /// Overall cost classification relative to reference.
    pub cost_tier: CostTier,
    /// Dominant performance bottleneck.
    pub bottleneck: BottleneckKind,
    /// Optional user-facing warning for CPU-bound or VRAM-thrash states.
    pub warning: Option<String>,
    /// Per-setting FPS/VRAM delta entries for every knob differing from `reference`.
    pub per_setting_deltas: Vec<SettingFpsDelta>,
}

/// Computes the green-zone headroom floor (MB) for an adapter.
#[must_use]
pub const fn green_headroom_floor(available_budget_mb: u64, is_discrete: bool) -> u64 {
    if is_discrete {
        DISCRETE_GREEN_HEADROOM_MB
    } else {
        let fifth = available_budget_mb / 5;
        if fifth < 128 {
            128
        } else if fifth > DISCRETE_GREEN_HEADROOM_MB {
            DISCRETE_GREEN_HEADROOM_MB
        } else {
            fifth
        }
    }
}

/// Computes the yellow-zone headroom floor (MB) for an adapter.
#[must_use]
pub const fn yellow_headroom_floor(available_budget_mb: u64, is_discrete: bool) -> u64 {
    if is_discrete {
        DISCRETE_YELLOW_HEADROOM_MB
    } else {
        let twelfth = available_budget_mb / 12;
        if twelfth < 64 {
            64
        } else if twelfth > DISCRETE_YELLOW_HEADROOM_MB {
            DISCRETE_YELLOW_HEADROOM_MB
        } else {
            twelfth
        }
    }
}

/// Classifies VRAM usage into [`VramStatus::Green`], [`VramStatus::Yellow`], or [`VramStatus::Red`].
///
/// Exhaustive and monotonically non-decreasing in severity as `total_estimated_mb` grows.
#[must_use]
pub const fn classify_vram_status(
    total_estimated_mb: u64,
    available_budget_mb: u64,
    is_discrete: bool,
) -> VramStatus {
    if total_estimated_mb > available_budget_mb {
        return VramStatus::Red;
    }
    let headroom = available_budget_mb - total_estimated_mb;
    let green_floor = green_headroom_floor(available_budget_mb, is_discrete);
    let yellow_floor = yellow_headroom_floor(available_budget_mb, is_discrete);
    if headroom >= green_floor {
        VramStatus::Green
    } else if headroom >= yellow_floor {
        VramStatus::Yellow
    } else {
        VramStatus::Red
    }
}

/// Clamps an FPS value into the strictly finite, positive `[1.0, 500.0]` range.
#[must_use]
pub fn clamp_estimated_fps(raw_fps: f32) -> f32 {
    if !raw_fps.is_finite() || raw_fps <= MIN_ESTIMATED_FPS {
        MIN_ESTIMATED_FPS
    } else if raw_fps >= MAX_ESTIMATED_FPS {
        MAX_ESTIMATED_FPS
    } else {
        raw_fps
    }
}

/// Quantizes `render_scale` into integer percentage points `50..=200`.
#[must_use]
pub fn render_scale_percent(render_scale: f32) -> u64 {
    let clamped = if render_scale.is_finite() {
        render_scale.clamp(MIN_RENDER_SCALE, MAX_RENDER_SCALE)
    } else {
        1.0
    };
    (clamped * 100.0).round().clamp(50.0, 200.0) as u64
}

fn effective_pixel_ratio_x100(settings: &GameSettingsV1) -> u64 {
    let pixels = u64::from(settings.display.width.max(1))
        .saturating_mul(u64::from(settings.display.height.max(1)));
    let scale_pct = render_scale_percent(settings.display.render_scale);
    let upscaler_pct = if settings.graphics.upscaler == Upscaler::Off {
        100
    } else {
        settings.graphics.upscaler_mode.scale_percent()
    };
    let eff_pct = scale_pct.saturating_mul(upscaler_pct) / 100;
    let eff_pct = eff_pct.max(25);
    // ratio_x100 = (pixels / BASE_1080P_PIXELS) * (eff_pct / 100)^2 * 100
    //            = pixels * eff_pct * eff_pct / (BASE_1080P_PIXELS * 100)
    let numer = pixels.saturating_mul(eff_pct).saturating_mul(eff_pct);
    let denom = BASE_1080P_PIXELS.saturating_mul(100);
    let ratio = numer / denom;
    ratio.max(10)
}

/// Pure integer helper computing the 10 VRAM segments for a given `(settings)` configuration.
#[must_use]
pub fn compute_vram_segments_mb(settings: &GameSettingsV1) -> [u64; 10] {
    let ratio_x100 = effective_pixel_ratio_x100(settings);

    let textures_mb = match settings.graphics.texture_quality {
        QualityTier::Low => 512,
        QualityTier::Medium => 1_024,
        QualityTier::High => 2_048,
        QualityTier::Ultra => 4_096,
        QualityTier::Cinematic => 7_168,
    };

    let msaa_mul_x100: u64 = match settings.graphics.msaa {
        MsaaMode::Off => 100,
        MsaaMode::Sample2 => 145,
        MsaaMode::Sample4 => 210,
        MsaaMode::Sample8 => 320,
    };
    let upscaler_hist_mb: u64 = match settings.graphics.upscaler {
        Upscaler::Off => 0,
        Upscaler::Dlss => 96,
        Upscaler::Fsr => 80,
        Upscaler::Xess => 88,
        Upscaler::Svgf => 112,
    };
    let postfx_mb = u64::from(settings.graphics.bloom) * 24
        + u64::from(settings.graphics.depth_of_field) * 32
        + u64::from(settings.graphics.motion_blur) * 16;
    let base_rt_mb = 192u64
        .saturating_mul(ratio_x100)
        .saturating_mul(msaa_mul_x100)
        / 10_000;
    let render_targets_mb = base_rt_mb
        .max(64)
        .saturating_add(upscaler_hist_mb)
        .saturating_add(postfx_mb);

    let shadows_mb = match settings.graphics.shadow_quality {
        QualityTier::Low => 128,
        QualityTier::Medium => 256,
        QualityTier::High => 512,
        QualityTier::Ultra => 1_024,
        QualityTier::Cinematic => 2_048,
    };

    let volumetric_fog_mb = match settings.graphics.volumetric_fog {
        VolumetricFogQuality::Off => 0,
        VolumetricFogQuality::HalfRes => (64u64.saturating_mul(ratio_x100) / 100).max(32),
        VolumetricFogQuality::FullRes => (256u64.saturating_mul(ratio_x100) / 100).max(128),
    };

    let raytracing_bvh_mb = match settings.graphics.ray_tracing_tier {
        RayTracingTier::Off => 0,
        RayTracingTier::Hybrid => 512u64.saturating_add(128u64.saturating_mul(ratio_x100) / 100),
        RayTracingTier::FullSolariPt => {
            1_536u64.saturating_add(512u64.saturating_mul(ratio_x100) / 100)
        }
    };

    let hair_cloth_arenas_mb = match settings.graphics.hair_lod {
        HairLod::CardsLow => 32,
        HairLod::CardsHigh => 96,
        HairLod::VolumetricStrands => 384,
    };

    let weather_particles_mb = match settings.graphics.weather_wetness_quality {
        WeatherWetnessQuality::Off => 0,
        WeatherWetnessQuality::Simple => 48,
        WeatherWetnessQuality::RivuletsFull => 160,
    };

    let audio_buffers_mb = 64u64.saturating_add(match settings.audio.raytraced_acoustics {
        RaytracedAcousticsTier::Off => 0,
        RaytracedAcousticsTier::Low => 16,
        RaytracedAcousticsTier::Medium => 48,
        RaytracedAcousticsTier::Ultra => 128,
    });

    let ui_atlas_mb = 48u64.saturating_add(match settings.ux.kinetic_menu_style {
        KineticMenuStyle::PainterlySerif => 16,
        KineticMenuStyle::PunkCutout => 24,
        KineticMenuStyle::StickerOrbit => 32,
    });

    let card_art_atlas_mb =
        if settings.card_art.art_style == CardArtStylePreference::ProceduralOffline {
            8
        } else {
            let res_mb: u64 = match settings.card_art.preferred_resolution {
                CardArtResolution::Small => 16,
                CardArtResolution::Normal => 32,
                CardArtResolution::ArtCrop => 48,
                CardArtResolution::Large => 64,
            };
            let cache_slice_mb = (u64::from(settings.card_art.cache_max_mib) / 8).clamp(4, 512);
            res_mb.saturating_add(cache_slice_mb)
        };

    [
        textures_mb,
        render_targets_mb,
        shadows_mb,
        volumetric_fog_mb,
        raytracing_bvh_mb,
        hair_cloth_arenas_mb,
        weather_particles_mb,
        audio_buffers_mb,
        ui_atlas_mb,
        card_art_atlas_mb,
    ]
}

/// Estimates segmented VRAM usage and safety status for `settings` on `profile`.
#[must_use]
pub fn estimate_vram(profile: &HardwareProfile, settings: &GameSettingsV1) -> VramBudgetBreakdown {
    let segs = compute_vram_segments_mb(settings);
    let total_estimated_mb = segs.iter().copied().fold(0u64, u64::saturating_add);
    let available_budget_mb = profile.available_budget_mb();
    let headroom_mb = if available_budget_mb >= total_estimated_mb {
        let diff = available_budget_mb - total_estimated_mb;
        i64::try_from(diff).unwrap_or(i64::MAX)
    } else {
        let diff = total_estimated_mb - available_budget_mb;
        -i64::try_from(diff).unwrap_or(i64::MAX)
    };
    let denom = (available_budget_mb.max(1)) as f32;
    let usage_ratio = (total_estimated_mb as f32 / denom).max(0.0);
    let status = classify_vram_status(total_estimated_mb, available_budget_mb, profile.is_discrete);

    VramBudgetBreakdown {
        textures_mb: segs[0],
        render_targets_mb: segs[1],
        shadows_mb: segs[2],
        volumetric_fog_mb: segs[3],
        raytracing_bvh_mb: segs[4],
        hair_cloth_arenas_mb: segs[5],
        weather_particles_mb: segs[6],
        audio_buffers_mb: segs[7],
        ui_atlas_mb: segs[8],
        card_art_atlas_mb: segs[9],
        total_estimated_mb,
        available_budget_mb,
        headroom_mb,
        usage_ratio: if usage_ratio.is_finite() {
            usage_ratio
        } else {
            1.0
        },
        status,
    }
}

/// Estimates CPU/GPU frame times for `settings` on `profile` before VRAM thrash penalty.
#[must_use]
pub fn estimate_frame_times_ms(profile: &HardwareProfile, settings: &GameSettingsV1) -> (f32, f32) {
    let base_gpu = if profile.measured_gpu_ms.is_finite() && profile.measured_gpu_ms > 0.1 {
        profile.measured_gpu_ms
    } else {
        10.0
    };
    let base_cpu = if profile.measured_cpu_ms.is_finite() && profile.measured_cpu_ms > 0.1 {
        profile.measured_cpu_ms
    } else {
        6.0
    };

    let ratio = (effective_pixel_ratio_x100(settings) as f32) / 100.0;
    let pixel_scale = (0.35 + 0.65 * ratio.powf(0.85)).max(0.30);

    let tex_mul = match settings.graphics.texture_quality {
        QualityTier::Low => 0.88,
        QualityTier::Medium => 0.94,
        QualityTier::High => 1.0,
        QualityTier::Ultra => 1.08,
        QualityTier::Cinematic => 1.18,
    };
    let shadow_gpu_mul = match settings.graphics.shadow_quality {
        QualityTier::Low => 0.72,
        QualityTier::Medium => 0.86,
        QualityTier::High => 1.0,
        QualityTier::Ultra => 1.24,
        QualityTier::Cinematic => 1.55,
    };
    let msaa_mul = match settings.graphics.msaa {
        MsaaMode::Off => 0.90,
        MsaaMode::Sample2 => 1.0,
        MsaaMode::Sample4 => 1.18,
        MsaaMode::Sample8 => 1.48,
    };
    let fog_add_ms = match settings.graphics.volumetric_fog {
        VolumetricFogQuality::Off => -0.6,
        VolumetricFogQuality::HalfRes => 0.0,
        VolumetricFogQuality::FullRes => 1.6,
    };
    let rt_gpu_mul = match (settings.graphics.ray_tracing_tier, profile.has_hw_rt) {
        (RayTracingTier::Off, _) => 1.0,
        (RayTracingTier::Hybrid, true) => 1.28,
        (RayTracingTier::Hybrid, false) => 2.15,
        (RayTracingTier::FullSolariPt, true) => 1.75,
        (RayTracingTier::FullSolariPt, false) => 3.80,
    };
    let hair_gpu_add_ms = match settings.graphics.hair_lod {
        HairLod::CardsLow => -0.35,
        HairLod::CardsHigh => 0.0,
        HairLod::VolumetricStrands => 1.45,
    };
    let weather_gpu_add_ms = match settings.graphics.weather_wetness_quality {
        WeatherWetnessQuality::Off => -0.25,
        WeatherWetnessQuality::Simple => 0.0,
        WeatherWetnessQuality::RivuletsFull => 0.90,
    };
    let postfx_add_ms = (if settings.graphics.bloom { 0.2 } else { 0.0 })
        + (if settings.graphics.depth_of_field {
            0.55
        } else {
            0.0
        })
        + (if settings.graphics.motion_blur {
            0.30
        } else {
            0.0
        })
        - 0.75; // baseline High has bloom + dof

    let upscaler_overhead_ms = match settings.graphics.upscaler {
        Upscaler::Off => 0.0,
        Upscaler::Dlss => 0.45,
        Upscaler::Fsr => 0.50,
        Upscaler::Xess => 0.55,
        Upscaler::Svgf => 0.80,
    };

    let scale_factor_gpu = (base_gpu / 10.0).clamp(0.35, 3.0);
    let raw_gpu = base_gpu * pixel_scale * tex_mul * shadow_gpu_mul * msaa_mul * rt_gpu_mul
        + (fog_add_ms
            + hair_gpu_add_ms
            + weather_gpu_add_ms
            + postfx_add_ms
            + upscaler_overhead_ms)
            * scale_factor_gpu;

    let thread_factor = if profile.cpu_threads >= 12 {
        0.92
    } else if profile.cpu_threads >= 8 {
        1.0
    } else if profile.cpu_threads >= 4 {
        1.14
    } else {
        1.35
    };
    let shadow_cpu_mul = match settings.graphics.shadow_quality {
        QualityTier::Low => 0.82,
        QualityTier::Medium => 0.91,
        QualityTier::High => 1.0,
        QualityTier::Ultra => 1.15,
        QualityTier::Cinematic => 1.32,
    };
    let rt_cpu_add_ms = match settings.graphics.ray_tracing_tier {
        RayTracingTier::Off => 0.0,
        RayTracingTier::Hybrid => 1.3,
        RayTracingTier::FullSolariPt => 2.4,
    };
    let hair_cpu_add_ms = match settings.graphics.hair_lod {
        HairLod::CardsLow => -0.4,
        HairLod::CardsHigh => 0.0,
        HairLod::VolumetricStrands => 1.8,
    };
    let weather_cpu_add_ms = match settings.graphics.weather_wetness_quality {
        WeatherWetnessQuality::Off => -0.2,
        WeatherWetnessQuality::Simple => 0.0,
        WeatherWetnessQuality::RivuletsFull => 0.65,
    };
    let audio_cpu_add_ms = match settings.audio.raytraced_acoustics {
        RaytracedAcousticsTier::Off => -0.6,
        RaytracedAcousticsTier::Low => -0.3,
        RaytracedAcousticsTier::Medium => 0.0,
        RaytracedAcousticsTier::Ultra => 1.5,
    };
    let raw_cpu = (base_cpu * shadow_cpu_mul
        + rt_cpu_add_ms
        + hair_cpu_add_ms
        + weather_cpu_add_ms
        + audio_cpu_add_ms)
        * thread_factor;

    let clamp_ms = |v: f32| {
        if v.is_finite() {
            v.clamp(0.5, 1_000.0)
        } else {
            1_000.0
        }
    };
    (clamp_ms(raw_cpu), clamp_ms(raw_gpu))
}

/// Computes bounded FPS directly from `(cpu_ms, gpu_ms, thrash_multiplier)`.
#[must_use]
pub fn compute_bounded_fps(cpu_ms: f32, gpu_ms: f32, thrash_multiplier: f32) -> f32 {
    let safe_cpu = if cpu_ms.is_finite() && cpu_ms > 0.0 {
        cpu_ms
    } else {
        1.0
    };
    let safe_gpu = if gpu_ms.is_finite() && gpu_ms > 0.0 {
        gpu_ms
    } else {
        1.0
    };
    let safe_mul = if thrash_multiplier.is_finite() && thrash_multiplier >= 1.0 {
        thrash_multiplier
    } else {
        1.0
    };
    let frame_ms = safe_cpu.max(safe_gpu) * safe_mul;
    if !frame_ms.is_finite() || frame_ms <= 0.0 {
        return MIN_ESTIMATED_FPS;
    }
    clamp_estimated_fps(1000.0 / frame_ms)
}

fn eval_fps_core(
    profile: &HardwareProfile,
    settings: &GameSettingsV1,
) -> (f32, f32, f32, VramBudgetBreakdown) {
    let vram = estimate_vram(profile, settings);
    let (cpu_ms, gpu_ms) = estimate_frame_times_ms(profile, settings);
    let thrash_multiplier = if vram.total_estimated_mb > vram.available_budget_mb {
        let overflow = (vram.total_estimated_mb - vram.available_budget_mb) as f32;
        let denom = vram.available_budget_mb.max(1) as f32;
        (1.0 + (overflow / denom) * 2.5).min(10.0)
    } else if vram.status == VramStatus::Red {
        1.18
    } else {
        1.0
    };
    let fps = compute_bounded_fps(cpu_ms, gpu_ms, thrash_multiplier);
    (fps, cpu_ms, gpu_ms, vram)
}

fn classify_cost_tier(delta_fps: f32, reference_fps: f32) -> CostTier {
    let loss_ratio = if reference_fps > 1.0 {
        (-delta_fps).max(0.0) / reference_fps
    } else {
        0.0
    };
    let abs_pct = (delta_fps.abs() / reference_fps.max(1.0)).max(loss_ratio);
    if abs_pct <= 0.05 {
        CostTier::Low
    } else if abs_pct <= 0.15 {
        CostTier::Medium
    } else if abs_pct <= 0.30 {
        CostTier::High
    } else {
        CostTier::Extreme
    }
}

/// Estimates FPS impact, bottleneck classification, warning text, and per-setting
/// tooltip deltas comparing `settings` against `reference`.
#[must_use]
pub fn estimate_fps(
    profile: &HardwareProfile,
    settings: &GameSettingsV1,
    reference: &GameSettingsV1,
) -> FpsImpactEstimate {
    let (fps, cpu_ms, gpu_ms, vram) = eval_fps_core(profile, settings);
    let (ref_fps, _, _, _) = eval_fps_core(profile, reference);
    let delta_fps = fps - ref_fps;
    let cost_tier = classify_cost_tier(delta_fps, ref_fps);

    let (bottleneck, warning) = if vram.total_estimated_mb > vram.available_budget_mb {
        let over = vram.total_estimated_mb - vram.available_budget_mb;
        (
            BottleneckKind::VramThrash,
            Some(format!(
                "VRAM budget exceeded by {over} MB; lower texture quality, shadow quality, or ray tracing to avoid paging stutter."
            )),
        )
    } else if cpu_ms > gpu_ms * 1.2 {
        (
            BottleneckKind::CpuBound,
            Some(
                "CPU-bound: lowering resolution or textures will yield minimal FPS gain; reduce ray-traced acoustics, BVH tier, or volumetric hair simulation.".to_string(),
            ),
        )
    } else if gpu_ms > cpu_ms * 1.2 {
        (BottleneckKind::GpuBound, None)
    } else {
        (BottleneckKind::Balanced, None)
    };

    let per_setting_deltas = build_per_setting_deltas(profile, reference, settings, ref_fps);

    FpsImpactEstimate {
        estimated_fps: fps,
        delta_fps,
        estimated_cpu_ms: cpu_ms,
        estimated_gpu_ms: gpu_ms,
        cost_tier,
        bottleneck,
        warning,
        per_setting_deltas,
    }
}

fn build_per_setting_deltas(
    profile: &HardwareProfile,
    reference: &GameSettingsV1,
    candidate: &GameSettingsV1,
    ref_fps: f32,
) -> Vec<SettingFpsDelta> {
    let ref_vram = estimate_vram(profile, reference).total_estimated_mb;
    let plans = reference.requires_restart(candidate);
    let mut deltas = Vec::with_capacity(plans.len());

    for plan in plans {
        let mut isolated = reference.clone();
        apply_single_field(&mut isolated, candidate, &plan.key);
        let (iso_fps, _, _, iso_vram) = eval_fps_core(profile, &isolated);
        let d_fps = iso_fps - ref_fps;
        let d_vram = if iso_vram.total_estimated_mb >= ref_vram {
            i64::try_from(iso_vram.total_estimated_mb - ref_vram).unwrap_or(i64::MAX)
        } else {
            -i64::try_from(ref_vram - iso_vram.total_estimated_mb).unwrap_or(i64::MAX)
        };
        let tier = classify_cost_tier(d_fps, ref_fps);
        let sign_fps = if d_fps >= 0.0 { "+" } else { "" };
        let sign_vram = if d_vram >= 0 { "+" } else { "" };
        let tooltip = format!(
            "{}: {sign_fps}{d_fps:.1} FPS, {sign_vram}{d_vram} MB VRAM ({tier:?})",
            plan.key
        );
        deltas.push(SettingFpsDelta {
            key: plan.key,
            delta_fps: d_fps,
            delta_vram_mb: d_vram,
            cost_tier: tier,
            tooltip,
        });
    }
    deltas
}

fn apply_single_field(dst: &mut GameSettingsV1, src: &GameSettingsV1, key: &str) {
    match key {
        "display.width" => dst.display.width = src.display.width,
        "display.height" => dst.display.height = src.display.height,
        "display.present_mode" => dst.display.present_mode = src.display.present_mode,
        "display.window_mode" => dst.display.window_mode = src.display.window_mode,
        "display.render_scale" => dst.display.render_scale = src.display.render_scale,
        "display.target_fps" => dst.display.target_fps = src.display.target_fps,
        "graphics.preset" => dst.graphics.preset = src.graphics.preset,
        "graphics.texture_quality" => dst.graphics.texture_quality = src.graphics.texture_quality,
        "graphics.shadow_quality" => dst.graphics.shadow_quality = src.graphics.shadow_quality,
        "graphics.msaa" => dst.graphics.msaa = src.graphics.msaa,
        "graphics.upscaler" => dst.graphics.upscaler = src.graphics.upscaler,
        "graphics.upscaler_mode" => dst.graphics.upscaler_mode = src.graphics.upscaler_mode,
        "graphics.ray_tracing_tier" => {
            dst.graphics.ray_tracing_tier = src.graphics.ray_tracing_tier
        }
        "graphics.volumetric_fog" => dst.graphics.volumetric_fog = src.graphics.volumetric_fog,
        "graphics.weather_wetness_quality" => {
            dst.graphics.weather_wetness_quality = src.graphics.weather_wetness_quality;
        }
        "graphics.hair_lod" => dst.graphics.hair_lod = src.graphics.hair_lod,
        "graphics.bloom" => dst.graphics.bloom = src.graphics.bloom,
        "graphics.depth_of_field" => dst.graphics.depth_of_field = src.graphics.depth_of_field,
        "graphics.motion_blur" => dst.graphics.motion_blur = src.graphics.motion_blur,
        "audio.listening_mode" => dst.audio.listening_mode = src.audio.listening_mode,
        "audio.raytraced_acoustics" => {
            dst.audio.raytraced_acoustics = src.audio.raytraced_acoustics
        }
        "audio.master_db" => dst.audio.master_db = src.audio.master_db,
        "audio.music_db" => dst.audio.music_db = src.audio.music_db,
        "audio.sfx_db" => dst.audio.sfx_db = src.audio.sfx_db,
        "audio.voice_db" => dst.audio.voice_db = src.audio.voice_db,
        "audio.weather_db" => dst.audio.weather_db = src.audio.weather_db,
        "ux.kinetic_menu_style" => dst.ux.kinetic_menu_style = src.ux.kinetic_menu_style,
        "ux.reduced_motion" => dst.ux.reduced_motion = src.ux.reduced_motion,
        "ux.deaf_hoh_audio_visualizer" => {
            dst.ux.deaf_hoh_audio_visualizer = src.ux.deaf_hoh_audio_visualizer;
        }
        "ux.auto_pass_no_legal_moves" => {
            dst.ux.auto_pass_no_legal_moves = src.ux.auto_pass_no_legal_moves;
        }
        "ux.decklist_visibility_default" => {
            dst.ux.decklist_visibility_default = src.ux.decklist_visibility_default;
        }
        "ux.font_scale" => dst.ux.font_scale = src.ux.font_scale,
        "card_art.art_style" => dst.card_art.art_style = src.card_art.art_style,
        "card_art.preferred_resolution" => {
            dst.card_art.preferred_resolution = src.card_art.preferred_resolution;
        }
        "card_art.prefer_alternate_printings" => {
            dst.card_art.prefer_alternate_printings = src.card_art.prefer_alternate_printings;
        }
        "card_art.cache_max_mib" => dst.card_art.cache_max_mib = src.card_art.cache_max_mib,
        "card_art.auto_fallback_procedural" => {
            dst.card_art.auto_fallback_procedural = src.card_art.auto_fallback_procedural;
        }
        _ => {}
    }
}

/// Auto-tunes and returns the highest visual preset that fits safely in
/// [`VramStatus::Green`] and meets `target_fps` on `profile`.
#[must_use]
pub fn recommend_settings(profile: &HardwareProfile, target_fps: u32) -> GameSettingsV1 {
    let snapped_fps = snap_target_fps(target_fps);
    let ordered = [
        GraphicsPreset::Cinematic,
        GraphicsPreset::Ultra,
        GraphicsPreset::High,
        GraphicsPreset::Medium,
        GraphicsPreset::Low,
    ];
    let upscaler_choices = if profile.has_hw_rt {
        [
            (Upscaler::Off, crate::settings::UpscalerMode::NativeAA),
            (Upscaler::Dlss, crate::settings::UpscalerMode::Quality),
            (Upscaler::Dlss, crate::settings::UpscalerMode::Balanced),
            (Upscaler::Dlss, crate::settings::UpscalerMode::Performance),
        ]
    } else {
        [
            (Upscaler::Off, crate::settings::UpscalerMode::NativeAA),
            (Upscaler::Fsr, crate::settings::UpscalerMode::Quality),
            (Upscaler::Fsr, crate::settings::UpscalerMode::Balanced),
            (Upscaler::Fsr, crate::settings::UpscalerMode::Performance),
        ]
    };

    for preset in ordered {
        for (upscaler, mode) in upscaler_choices {
            let mut candidate = GameSettingsV1::from_preset(preset);
            candidate.display.target_fps = snapped_fps;
            if !profile.has_hw_rt && candidate.graphics.ray_tracing_tier != RayTracingTier::Off {
                candidate.graphics.ray_tracing_tier = RayTracingTier::Off;
                candidate.graphics.preset = GraphicsPreset::Custom;
            }
            if upscaler != Upscaler::Off {
                candidate.graphics.upscaler = upscaler;
                candidate.graphics.upscaler_mode = mode;
                candidate.graphics.preset = GraphicsPreset::Custom;
            }
            let vram = estimate_vram(profile, &candidate);
            let (fps, _, _, _) = eval_fps_core(profile, &candidate);
            if vram.status == VramStatus::Green && fps >= snapped_fps as f32 {
                return candidate;
            }
        }
    }

    // Fallback: lowest preset tuned with performance upscaler to preserve Green VRAM if possible.
    let mut fallback = GameSettingsV1::from_preset(GraphicsPreset::Low);
    fallback.display.target_fps = snapped_fps;
    if !profile.is_discrete {
        fallback.display.width = 1280;
        fallback.display.height = 720;
    }
    if estimate_vram(profile, &fallback).status != VramStatus::Green {
        fallback.graphics.upscaler = Upscaler::Fsr;
        fallback.graphics.upscaler_mode = crate::settings::UpscalerMode::Performance;
        fallback.graphics.preset = GraphicsPreset::Custom;
    }
    fallback
}
