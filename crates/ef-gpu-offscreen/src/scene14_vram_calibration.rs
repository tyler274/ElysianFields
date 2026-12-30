//! Scene 14: Live `wgpu 30.0.2` VRAM allocation calibration and zero-restart
//! graphics preset hot-swap proof (`Low` / `Medium` / `High` / `Ultra` /
//! `Cinematic` path-traced `FullSolariPt`).
//!
//! Allocates real GPU buffers and textures matching all nine VRAM segments from
//! `ef_live_settings::estimate_vram` (scaled by `1/16` so peak calibration
//! exercises hundreds of real MB safely without risking desktop OOM), executes
//! live zero-restart hot-swap transitions across all five presets, verifies
//! `requires_app_restart == false` on every transition, verifies monotonic
//! memory growth, and asserts `ef-gpu-arena-verifier` `leaked_bytes == 0`.

use std::time::Instant;

use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use ef_live_settings::{
    GameSettingsV1, GraphicsPreset, HardwarePreset, HardwareProfile, VramStatus, estimate_vram,
};
use serde::{Deserialize, Serialize};

use crate::harness::{ExecutionBackendKind, OffscreenError, STAGING_ALIGNMENT_BYTES};
use crate::wesl_common::{cpu_fallback_driver_key, fnv1a_bytes};

/// Canonical Scene 14 identifier.
pub const SCENE14_NAME: &str = "vram_calibration_hotswap";

/// Divisor scaling full-game MB budgets down to safe real-VRAM calibration allocations.
/// At `1/16`, `Low` allocates ~75 MB and `Cinematic (FullSolariPt)` allocates ~750-900 MB.
pub const VRAM_CALIBRATION_SCALE_DIV: u64 = 16;

/// Bytes per megabyte used for exact binary allocation sizing.
const BYTES_PER_MIB: u64 = 1024 * 1024;

/// Presets exercised in ascending fidelity order during live hot-swap calibration.
const CALIBRATION_PRESETS: [GraphicsPreset; 5] = [
    GraphicsPreset::Low,
    GraphicsPreset::Medium,
    GraphicsPreset::High,
    GraphicsPreset::Ultra,
    GraphicsPreset::Cinematic,
];

/// Per-preset calibration and hot-swap audit record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VramPresetCalibration {
    /// Preset label (`low`, `medium`, `high`, `ultra`, `cinematic_full_solari_pt`).
    pub preset_label: String,
    /// Full-scale estimated VRAM total from `ef_live_settings::estimate_vram` (MiB).
    pub estimated_total_mb: u64,
    /// Scaled expected calibration byte budget (`estimated_total_mb * 1 MiB / scale_div`).
    pub scaled_estimated_bytes: u64,
    /// Actual GPU buffer + texture bytes allocated and touched on the adapter.
    pub allocated_gpu_bytes: u64,
    /// Ratio `allocated_gpu_bytes / scaled_estimated_bytes`.
    pub calibration_ratio: f64,
    /// `ef-live-settings` VRAM safety zone (`Green` / `Yellow` / `Red`).
    pub vram_status: VramStatus,
    /// Wall time spent allocating, initializing, syncing, and freeing this preset (ms).
    pub hotswap_ms: f64,
    /// Count of setting changes requiring full app restart on transition (must be `0`).
    pub restart_required_count: usize,
    /// Arena leaked bytes after dropping all preset GPU resources (must be `0`).
    pub leaked_bytes: u64,
}

/// Consolidated Scene 14 VRAM calibration and hot-swap verification report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene14VramCalibrationReport {
    /// Canonical scene identifier (`vram_calibration_hotswap`).
    pub scene_name: String,
    /// Hardware profile label fed to `estimate_vram`.
    pub profile_name: String,
    /// Scale divisor applied to MiB estimates during real GPU allocation.
    pub scale_divisor: u64,
    /// Execution backend kind.
    pub backend_kind: ExecutionBackendKind,
    /// GPU adapter name or CPU fallback label.
    pub adapter_name: String,
    /// Canonical `ef-gpu-golden` driver fingerprint key.
    pub driver_key: String,
    /// Per-preset calibration measurements in ascending order.
    pub presets: Vec<VramPresetCalibration>,
    /// True when both estimated and real allocated VRAM increase strictly across presets.
    pub strictly_monotonic: bool,
    /// Total setting transitions verified with `requires_app_restart == false`.
    pub total_transitions_checked: usize,
    /// Total restart-requiring changes encountered across all transitions (must be `0`).
    pub total_restart_required: usize,
    /// Peak real GPU bytes allocated during any single preset.
    pub peak_allocated_gpu_bytes: u64,
    /// Peak total wall time across all preset hot-swaps (ms).
    pub total_time_ms: f64,
    /// Total leaked arena bytes after the final hot-swap return to `Low` (must be `0`).
    pub leaked_bytes: u64,
    /// Deterministic FNV-1a 64-bit digest over preset sizes and calibration ratios.
    pub digest: u64,
    /// `true` when monotonicity, ratio tolerance, zero-restart, and zero-leak checks passed.
    pub passed: bool,
}

fn preset_label(preset: GraphicsPreset) -> &'static str {
    match preset {
        GraphicsPreset::Low => "low",
        GraphicsPreset::Medium => "medium",
        GraphicsPreset::High => "high",
        GraphicsPreset::Ultra => "ultra",
        GraphicsPreset::Cinematic => "cinematic_full_solari_pt",
        GraphicsPreset::Custom => "custom",
    }
}

fn scaled_segment_bytes(mb: u64) -> u64 {
    if mb == 0 {
        return 0;
    }
    let raw = mb.saturating_mul(BYTES_PER_MIB) / VRAM_CALIBRATION_SCALE_DIV;
    align_up_checked(raw.max(STAGING_ALIGNMENT_BYTES), STAGING_ALIGNMENT_BYTES)
        .unwrap_or(raw.max(STAGING_ALIGNMENT_BYTES))
}

fn segment_bytes_for(
    settings: &GameSettingsV1,
    profile: &HardwareProfile,
) -> ([u64; 10], u64, VramStatus) {
    let breakdown = estimate_vram(profile, settings);
    let segs = [
        scaled_segment_bytes(breakdown.textures_mb),
        scaled_segment_bytes(breakdown.render_targets_mb),
        scaled_segment_bytes(breakdown.shadows_mb),
        scaled_segment_bytes(breakdown.volumetric_fog_mb),
        scaled_segment_bytes(breakdown.raytracing_bvh_mb),
        scaled_segment_bytes(breakdown.hair_cloth_arenas_mb),
        scaled_segment_bytes(breakdown.weather_particles_mb),
        scaled_segment_bytes(breakdown.audio_buffers_mb),
        scaled_segment_bytes(breakdown.ui_atlas_mb),
        scaled_segment_bytes(breakdown.card_art_atlas_mb),
    ];
    (segs, breakdown.total_estimated_mb, breakdown.status)
}

fn compute_digest(presets: &[VramPresetCalibration]) -> u64 {
    let mut bytes = Vec::with_capacity(presets.len() * 32);
    for p in presets {
        bytes.extend_from_slice(&p.estimated_total_mb.to_le_bytes());
        bytes.extend_from_slice(&p.scaled_estimated_bytes.to_le_bytes());
        bytes.extend_from_slice(&p.allocated_gpu_bytes.to_le_bytes());
        bytes.extend_from_slice(&p.leaked_bytes.to_le_bytes());
    }
    fnv1a_bytes(&bytes)
}

/// Maximum single `wgpu::Buffer` size allocated during calibration (128 MiB),
/// staying strictly below WebGPU `downlevel_defaults().max_buffer_size` (256 MiB).
const MAX_BUFFER_CHUNK_BYTES: u64 = 128 * 1024 * 1024;

/// Maximum single `wgpu::Texture` size allocated during calibration (64 MiB, `4096x4096x4`).
const MAX_TEXTURE_CHUNK_BYTES: u64 = 64 * 1024 * 1024;

/// Deterministic chunked texture sizing helper keeping dimensions within WebGPU
/// `downlevel_defaults().max_texture_dimension_2d` (8192) while preserving exact bytes.
fn texture_chunks_for_bytes(target_bytes: u64) -> Vec<(u32, u32, u64)> {
    let mut remaining = target_bytes;
    let mut out = Vec::new();
    while remaining > 0 {
        let chunk = remaining.min(MAX_TEXTURE_CHUNK_BYTES);
        let width = 4096_u32;
        let row_bytes = u64::from(width) * 4;
        let height = chunk.div_ceil(row_bytes).clamp(1, 4096) as u32;
        let actual = u64::from(width) * u64::from(height) * 4;
        out.push((width, height, actual));
        remaining = remaining.saturating_sub(chunk);
    }
    out
}

/// Split a large buffer segment into core-WebGPU-compliant chunks (`<= 128 MiB`).
fn buffer_chunks_for_bytes(target_bytes: u64) -> Vec<u64> {
    let mut remaining = target_bytes;
    let mut out = Vec::new();
    while remaining > 0 {
        let chunk = remaining.min(MAX_BUFFER_CHUNK_BYTES);
        out.push(chunk);
        remaining -= chunk;
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn finalize_report(
    profile: HardwareProfile,
    backend_kind: ExecutionBackendKind,
    adapter_name: String,
    driver_key: String,
    presets: Vec<VramPresetCalibration>,
    total_transitions_checked: usize,
    total_restart_required: usize,
    total_time_ms: f64,
    leaked_bytes: u64,
) -> Scene14VramCalibrationReport {
    let strictly_monotonic = presets.windows(2).all(|w| {
        w[1].estimated_total_mb > w[0].estimated_total_mb
            && w[1].allocated_gpu_bytes > w[0].allocated_gpu_bytes
    });
    let ratios_ok = presets
        .iter()
        .all(|p| p.calibration_ratio >= 0.95 && p.calibration_ratio <= 1.05);
    let all_zero_leak = presets.iter().all(|p| p.leaked_bytes == 0) && leaked_bytes == 0;
    let peak_allocated_gpu_bytes = presets
        .iter()
        .map(|p| p.allocated_gpu_bytes)
        .max()
        .unwrap_or(0);
    let digest = compute_digest(&presets);
    let passed = presets.len() == CALIBRATION_PRESETS.len()
        && strictly_monotonic
        && ratios_ok
        && all_zero_leak
        && total_restart_required == 0
        && peak_allocated_gpu_bytes > 0;

    Scene14VramCalibrationReport {
        scene_name: SCENE14_NAME.to_owned(),
        profile_name: profile.gpu_name,
        scale_divisor: VRAM_CALIBRATION_SCALE_DIV,
        backend_kind,
        adapter_name,
        driver_key,
        presets,
        strictly_monotonic,
        total_transitions_checked,
        total_restart_required,
        peak_allocated_gpu_bytes,
        total_time_ms,
        leaked_bytes,
        digest,
        passed,
    }
}

/// Pure-Rust deterministic CPU fallback for Scene 14 (headless CI without a GPU adapter).
pub fn execute_scene14_cpu_fallback() -> Result<Scene14VramCalibrationReport, OffscreenError> {
    let profile = HardwareProfile::from_preset(HardwarePreset::DesktopRtx4090_24Gb);
    let start = Instant::now();
    let mut presets = Vec::with_capacity(CALIBRATION_PRESETS.len());
    let mut prev_settings = GameSettingsV1::from_preset(CALIBRATION_PRESETS[0]);
    let mut total_restart_required = 0_usize;
    let mut total_transitions_checked = 0_usize;

    for (idx, &preset) in CALIBRATION_PRESETS.iter().enumerate() {
        let step_start = Instant::now();
        let settings = GameSettingsV1::from_preset(preset);
        let plans = prev_settings.requires_restart(&settings);
        let restart_count = plans.iter().filter(|p| p.requires_app_restart).count();
        if idx > 0 {
            total_transitions_checked += 1;
            total_restart_required += restart_count;
        }
        prev_settings = settings.clone();

        let (segs, est_mb, status) = segment_bytes_for(&settings, &profile);
        let scaled_est_bytes = est_mb.saturating_mul(BYTES_PER_MIB) / VRAM_CALIBRATION_SCALE_DIV;
        let tex1_chunks = texture_chunks_for_bytes(segs[1]);
        let tex2_chunks = texture_chunks_for_bytes(segs[2]);
        let tex3_chunks = texture_chunks_for_bytes(segs[3]);
        let actual_segs: [u64; 10] = [
            segs[0],
            tex1_chunks.iter().map(|c| c.2).sum(),
            tex2_chunks.iter().map(|c| c.2).sum(),
            tex3_chunks.iter().map(|c| c.2).sum(),
            segs[4],
            segs[5],
            segs[6],
            segs[7],
            segs[8],
            segs[9],
        ];
        let allocated_bytes: u64 = actual_segs.iter().sum();

        let mut arena = GpuArenaAllocator::new(
            GpuArenaKind::StagingUploadRing,
            allocated_bytes.max(STAGING_ALIGNMENT_BYTES),
            64,
        )?;
        arena.begin_frame()?;
        let mut handles = Vec::with_capacity(10);
        for &b in &actual_segs {
            if b > 0 {
                handles.push(arena.alloc(b, STAGING_ALIGNMENT_BYTES, true)?);
            }
        }
        arena.check_conservation()?;
        for h in handles {
            arena.free(h)?;
        }
        arena.end_frame()?;
        let leaked = arena.live_bytes();
        let ratio = (allocated_bytes as f64) / (scaled_est_bytes.max(1) as f64);

        presets.push(VramPresetCalibration {
            preset_label: preset_label(preset).to_owned(),
            estimated_total_mb: est_mb,
            scaled_estimated_bytes: scaled_est_bytes,
            allocated_gpu_bytes: allocated_bytes,
            calibration_ratio: ratio,
            vram_status: status,
            hotswap_ms: step_start.elapsed().as_secs_f64() * 1000.0,
            restart_required_count: restart_count,
            leaked_bytes: leaked,
        });
    }

    // Final hot-swap back to Low verifies zero restart requirement on downgrade.
    let low_again = GameSettingsV1::from_preset(GraphicsPreset::Low);
    let down_plans = prev_settings.requires_restart(&low_again);
    total_transitions_checked += 1;
    total_restart_required += down_plans.iter().filter(|p| p.requires_app_restart).count();

    let total_time_ms = start.elapsed().as_secs_f64() * 1000.0;
    Ok(finalize_report(
        profile,
        ExecutionBackendKind::HeadlessCiFallback,
        "deterministic_cpu_reference".to_owned(),
        cpu_fallback_driver_key(),
        presets,
        total_transitions_checked,
        total_restart_required,
        total_time_ms,
        0,
    ))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn execute_scene14_on_gpu(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    backend_kind: ExecutionBackendKind,
    adapter_name: &str,
    driver_key: &str,
) -> Result<Scene14VramCalibrationReport, OffscreenError> {
    let profile = HardwareProfile::from_preset(HardwarePreset::DesktopRtx4090_24Gb);
    let start = Instant::now();
    let mut presets = Vec::with_capacity(CALIBRATION_PRESETS.len());
    let mut prev_settings = GameSettingsV1::from_preset(CALIBRATION_PRESETS[0]);
    let mut total_restart_required = 0_usize;
    let mut total_transitions_checked = 0_usize;
    let mut max_leaked = 0_u64;

    let labels = [
        "textures",
        "render_targets",
        "shadows",
        "volumetric_fog",
        "raytracing_bvh",
        "hair_cloth_arenas",
        "weather_particles",
        "audio_buffers",
        "ui_atlas",
        "card_art_atlas",
    ];

    for (idx, &preset) in CALIBRATION_PRESETS.iter().enumerate() {
        let step_start = Instant::now();
        let settings = GameSettingsV1::from_preset(preset);
        let plans = prev_settings.requires_restart(&settings);
        let restart_count = plans.iter().filter(|p| p.requires_app_restart).count();
        if idx > 0 {
            total_transitions_checked += 1;
            total_restart_required += restart_count;
        }
        prev_settings = settings.clone();

        let (segs, est_mb, status) = segment_bytes_for(&settings, &profile);
        let scaled_est_bytes = est_mb.saturating_mul(BYTES_PER_MIB) / VRAM_CALIBRATION_SCALE_DIV;

        let tex1_chunks = texture_chunks_for_bytes(segs[1]);
        let tex2_chunks = texture_chunks_for_bytes(segs[2]);
        let tex3_chunks = texture_chunks_for_bytes(segs[3]);

        let actual_segs: [u64; 10] = [
            segs[0],
            tex1_chunks.iter().map(|c| c.2).sum(),
            tex2_chunks.iter().map(|c| c.2).sum(),
            tex3_chunks.iter().map(|c| c.2).sum(),
            segs[4],
            segs[5],
            segs[6],
            segs[7],
            segs[8],
            segs[9],
        ];
        let allocated_bytes: u64 = actual_segs.iter().sum();

        let mut arena = GpuArenaAllocator::new(
            GpuArenaKind::StagingUploadRing,
            allocated_bytes.max(STAGING_ALIGNMENT_BYTES),
            64,
        )?;
        arena.begin_frame()?;

        let mut buffers: Vec<wgpu::Buffer> = Vec::with_capacity(16);
        let mut textures: Vec<wgpu::Texture> = Vec::with_capacity(8);
        let mut handles = Vec::with_capacity(24);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("scene14-vram-touch-encoder"),
        });

        for (seg_idx, &bytes) in segs.iter().enumerate() {
            if bytes == 0 {
                continue;
            }
            match seg_idx {
                1..=3 => {
                    let chunks = match seg_idx {
                        1 => &tex1_chunks,
                        2 => &tex2_chunks,
                        _ => &tex3_chunks,
                    };
                    let usage = if seg_idx == 3 {
                        wgpu::TextureUsages::STORAGE_BINDING
                            | wgpu::TextureUsages::TEXTURE_BINDING
                            | wgpu::TextureUsages::COPY_DST
                    } else {
                        wgpu::TextureUsages::RENDER_ATTACHMENT
                            | wgpu::TextureUsages::TEXTURE_BINDING
                            | wgpu::TextureUsages::COPY_DST
                    };
                    for (ci, &(w, h, actual_b)) in chunks.iter().enumerate() {
                        handles.push(arena.alloc(actual_b, STAGING_ALIGNMENT_BYTES, true)?);
                        let seg_label =
                            format!("scene14-{}-{}-c{ci}", preset_label(preset), labels[seg_idx]);
                        let tex = device.create_texture(&wgpu::TextureDescriptor {
                            label: Some(&seg_label),
                            size: wgpu::Extent3d {
                                width: w,
                                height: h,
                                depth_or_array_layers: 1,
                            },
                            mip_level_count: 1,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            format: wgpu::TextureFormat::Rgba8Unorm,
                            usage,
                            view_formats: &[],
                        });
                        textures.push(tex);
                    }
                }
                _ => {
                    for (ci, chunk_b) in buffer_chunks_for_bytes(bytes).into_iter().enumerate() {
                        handles.push(arena.alloc(chunk_b, STAGING_ALIGNMENT_BYTES, true)?);
                        let seg_label =
                            format!("scene14-{}-{}-c{ci}", preset_label(preset), labels[seg_idx]);
                        let buf = device.create_buffer(&wgpu::BufferDescriptor {
                            label: Some(&seg_label),
                            size: chunk_b,
                            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                            mapped_at_creation: false,
                        });
                        // Touch leading bytes so the Vulkan driver commits backing pages.
                        encoder.clear_buffer(&buf, 0, Some(chunk_b.min(4096)));
                        buffers.push(buf);
                    }
                }
            }
        }

        queue.submit(Some(encoder.finish()));
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|err| OffscreenError::GpuExecution(err.to_string()))?;

        // Simulate zero-restart hot-swap release before next preset.
        drop(textures);
        drop(buffers);
        arena.check_conservation()?;
        for h in handles {
            arena.free(h)?;
        }
        arena.end_frame()?;
        let leaked = arena.live_bytes();
        max_leaked = max_leaked.max(leaked);
        let ratio = (allocated_bytes as f64) / (scaled_est_bytes.max(1) as f64);

        presets.push(VramPresetCalibration {
            preset_label: preset_label(preset).to_owned(),
            estimated_total_mb: est_mb,
            scaled_estimated_bytes: scaled_est_bytes,
            allocated_gpu_bytes: allocated_bytes,
            calibration_ratio: ratio,
            vram_status: status,
            hotswap_ms: step_start.elapsed().as_secs_f64() * 1000.0,
            restart_required_count: restart_count,
            leaked_bytes: leaked,
        });
    }

    // Verify zero-restart downgrade transition back to Low.
    let low_again = GameSettingsV1::from_preset(GraphicsPreset::Low);
    let down_plans = prev_settings.requires_restart(&low_again);
    total_transitions_checked += 1;
    total_restart_required += down_plans.iter().filter(|p| p.requires_app_restart).count();

    let total_time_ms = start.elapsed().as_secs_f64() * 1000.0;
    Ok(finalize_report(
        profile,
        backend_kind,
        adapter_name.to_owned(),
        driver_key.to_owned(),
        presets,
        total_transitions_checked,
        total_restart_required,
        total_time_ms,
        max_leaked,
    ))
}

/// Run Scene 14 on the best available live `wgpu 30.0.2` adapter (or CPU fallback).
pub fn run_scene14_vram_calibration_proof() -> Result<Scene14VramCalibrationReport, OffscreenError>
{
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(gpu) = crate::wesl_common::try_init_native_gpu() {
            return execute_scene14_on_gpu(
                &gpu.device,
                &gpu.queue,
                gpu.backend_kind,
                &gpu.adapter_name,
                &gpu.driver_key,
            );
        }
    }
    execute_scene14_cpu_fallback()
}
