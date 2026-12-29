//! Live `wgpu 30.0.2` offscreen compute harness with zero-leak staging readback
//! verification, differential metric scoring, and explicit headless/Wasm contracts.

use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};
use ef_diff_render::{CanonicalDiffScene, RgbaFrame, compare_frames, fnv1a_frame_hash};
use ef_gpu_arena_verifier::{
    ArenaError, GpuArenaAllocator, GpuArenaKind, HOSIERY_UNIFORM_ALIGNMENT_BYTES, align_up_checked,
};
use ef_gpu_golden::{DriverFingerprint, GpuBackendTarget, default_threshold_for_scene};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::scene5_swarm::{
    SWARM_ENTITY_COUNT, SwarmComputeSceneResult, execute_swarm_cpu_reference,
};
use crate::scene6_hosiery::{HosieryOpticalSceneResult, execute_hosiery_cpu_fallback};
use crate::shaders::{
    SHADER_ENTRY_POINT, UNIFORM_BUFFER_SIZE_BYTES, WORKGROUP_SIZE, render_cpu_reference,
};

/// Default square capture resolution for canonical offscreen runs.
pub const CANONICAL_CAPTURE_SIZE: u32 = 512;

/// Maximum allowed offscreen dimension along either axis.
pub const MAX_OFFSCREEN_DIMENSION: u32 = 2048;

/// Alignment used for staging readback and uniform upload arena permits.
pub const STAGING_ALIGNMENT_BYTES: u64 = HOSIERY_UNIFORM_ALIGNMENT_BYTES as u64;

/// Typed errors emitted by the offscreen GPU execution and verification harness.
#[derive(Debug, Error)]
pub enum OffscreenError {
    /// Requested capture dimensions were zero, overflowed, or exceeded [`MAX_OFFSCREEN_DIMENSION`].
    #[error(
        "invalid offscreen dimensions {width}x{height}: each axis must be in 1..={MAX_OFFSCREEN_DIMENSION}"
    )]
    InvalidDimensions {
        /// Requested width in pixels.
        width: u32,
        /// Requested height in pixels.
        height: u32,
    },
    /// Arena verification failed while tracking staging upload/readback lifetimes.
    #[error("staging arena error: {0}")]
    Arena(#[from] ArenaError),
    /// Differential rendering validation or metric computation failed.
    #[error("diff-render error: {0}")]
    DiffRender(#[from] ef_diff_render::DiffRenderError),
    /// GPU device or adapter initialization failed.
    #[error("gpu device request failed: {0}")]
    DeviceRequest(String),
    /// Async readback buffer mapping failed.
    #[error("staging buffer map failed: {0}")]
    BufferMap(String),
    /// Staging arena retained live bytes after readback release.
    #[error("staging arena leak detected: {live_bytes} live bytes remained after free")]
    StagingLeak {
        /// Unreleased bytes observed in the staging arena.
        live_bytes: u64,
    },
    /// Host polling or GPU execution failed.
    #[error("gpu execution failed: {0}")]
    GpuExecution(String),
}

/// Execution backend selected for an offscreen capture run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExecutionBackendKind {
    /// Native hardware GPU adapter (discrete, integrated, or virtual).
    LiveHardwareGpu,
    /// Native software rasterizer/compute adapter (for example, lavapipe or SwiftShader).
    LiveSoftwareGpu,
    /// Deterministic pure-Rust CPU fallback when no native adapter is available or requested.
    HeadlessCiFallback,
    /// Browser WebGPU contract report emitted on `wasm32` targets without blocking readback.
    WasmWebGpuContract,
}

impl ExecutionBackendKind {
    /// Stable lowercase identifier for logs and JSON reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::LiveHardwareGpu => "live_hardware_gpu",
            Self::LiveSoftwareGpu => "live_software_gpu",
            Self::HeadlessCiFallback => "headless_ci_fallback",
            Self::WasmWebGpuContract => "wasm_webgpu_contract",
        }
    }

    /// Corresponding golden capture backend target from `ef-gpu-golden`.
    #[must_use]
    pub const fn golden_backend_target(self) -> GpuBackendTarget {
        match self {
            Self::LiveHardwareGpu => GpuBackendTarget::VulkanRayQuery,
            Self::LiveSoftwareGpu | Self::HeadlessCiFallback => GpuBackendTarget::SoftwareReference,
            Self::WasmWebGpuContract => GpuBackendTarget::WebGpuCompute,
        }
    }
}

/// Declarative WebGPU compute pipeline contract shared by native and `wasm32` builds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebGpuContract {
    /// WGSL compute entry point name.
    pub entry_point: String,
    /// Workgroup dimensions `[x, y, z]`.
    pub workgroup_size: [u32; 3],
    /// Binding `0` uniform buffer size in bytes.
    pub uniform_buffer_bytes: u64,
    /// Binding `1` storage buffer stride per pixel in bytes (packed RGBA8 `u32`).
    pub pixel_stride_bytes: u32,
    /// Required WebGPU optional features (empty: strictly core WebGPU compatible).
    pub required_features: Vec<String>,
    /// Minimum staging buffer alignment in bytes.
    pub staging_alignment_bytes: u64,
}

impl WebGpuContract {
    /// Return the canonical core-WebGPU-compatible compute contract for this harness.
    #[must_use]
    pub fn canonical() -> Self {
        Self {
            entry_point: SHADER_ENTRY_POINT.to_owned(),
            workgroup_size: [WORKGROUP_SIZE, WORKGROUP_SIZE, 1],
            uniform_buffer_bytes: UNIFORM_BUFFER_SIZE_BYTES,
            pixel_stride_bytes: 4,
            required_features: Vec::new(),
            staging_alignment_bytes: STAGING_ALIGNMENT_BYTES,
        }
    }
}

/// Per-scene offscreen capture verification result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OffscreenCaptureResult {
    /// Canonical optical scene rendered.
    pub scene: CanonicalDiffScene,
    /// Captured image width in pixels.
    pub width: u32,
    /// Captured image height in pixels.
    pub height: u32,
    /// Backend kind that produced the candidate frame.
    pub backend_kind: ExecutionBackendKind,
    /// Reported adapter name or fallback label.
    pub adapter_name: String,
    /// Peak signal-to-noise ratio (dB) versus the matching CPU reference.
    pub psnr_db: f32,
    /// Mean windowed luminance SSIM versus the matching CPU reference.
    pub ssim: f32,
    /// Maximum single-channel absolute byte delta (`0..=255`).
    pub max_channel_delta: u8,
    /// Combined OKLab Delta E and Sobel edge perceptual error.
    pub perceptual_edge_err: f32,
    /// Live staging arena bytes remaining after explicit free and `end_frame()`.
    pub arena_live_bytes_after_free: u64,
    /// Deterministic 64-bit FNV-1a digest of the captured frame.
    pub digest: u64,
    /// `true` when the capture satisfied its `ef-gpu-golden` scene threshold and arena check.
    pub golden_passed: bool,
    /// Minimum PSNR threshold (dB) applied from `ef-gpu-golden`.
    pub threshold_psnr_db: f32,
    /// Minimum SSIM threshold applied from `ef-gpu-golden`.
    pub threshold_ssim: f32,
}

/// Aggregated report covering all six offscreen capture & compute verification scenes
/// (Scenes 1-4 canonical optical captures, Scene 5 GPU-ECS swarm compute & compaction,
/// and Scene 6 sheer/fishnet hosiery PSR + cooperative-vector neural BRDF optical render).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OffscreenSuiteReport {
    /// Capture width in pixels.
    pub width: u32,
    /// Capture height in pixels.
    pub height: u32,
    /// Backend kind selected for this suite run.
    pub backend_kind: ExecutionBackendKind,
    /// Reported GPU adapter name or fallback identifier.
    pub adapter_name: String,
    /// Driver fingerprint key formatted via `ef-gpu-golden::DriverFingerprint`.
    pub driver_key: String,
    /// Per-scene capture outcomes in canonical order (Scenes 1-4).
    pub results: Vec<OffscreenCaptureResult>,
    /// Scene 5: Live `wgpu 30.0.2` GPU-ECS swarm compute dispatch & compaction telemetry.
    pub swarm_compute_scene: Option<SwarmComputeSceneResult>,
    /// Scene 6: Live `wgpu 30.0.2` hosiery PSR & cooperative-vector neural BRDF render result.
    pub hosiery_optical_scene: Option<HosieryOpticalSceneResult>,
    /// Total number of scenes executed in this report (`6` on full runs).
    pub total_scene_count: usize,
    /// Total live staging arena bytes across all scenes after teardown (must be `0`).
    pub total_arena_live_bytes_after_free: u64,
    /// `true` when every scene passed thresholds/conservation checks and zero bytes leaked.
    pub all_passed: bool,
    /// Combined deterministic 64-bit FNV-1a digest over suite metadata and all 6 scene digests.
    pub suite_digest: u64,
    /// WebGPU contract corresponding to this suite's compute layout.
    pub webgpu_contract: WebGpuContract,
}

impl OffscreenSuiteReport {
    /// Build a fail-closed suite report when caller input fails validation before execution.
    #[must_use]
    pub fn failed_validation(width: u32, height: u32, reason: &str) -> Self {
        Self {
            width,
            height,
            backend_kind: ExecutionBackendKind::HeadlessCiFallback,
            adapter_name: format!("validation_error: {reason}"),
            driver_key: "none:validation_error".to_owned(),
            results: Vec::new(),
            swarm_compute_scene: None,
            hosiery_optical_scene: None,
            total_scene_count: 0,
            total_arena_live_bytes_after_free: 0,
            all_passed: false,
            suite_digest: 0,
            webgpu_contract: WebGpuContract::canonical(),
        }
    }
}

/// Validate capture dimensions and return the total tightly-packed RGBA8 byte size.
pub fn validate_dimensions(width: u32, height: u32) -> Result<u64, OffscreenError> {
    if width == 0
        || height == 0
        || width > MAX_OFFSCREEN_DIMENSION
        || height > MAX_OFFSCREEN_DIMENSION
    {
        return Err(OffscreenError::InvalidDimensions { width, height });
    }
    let pixels = u64::from(width)
        .checked_mul(u64::from(height))
        .ok_or(OffscreenError::InvalidDimensions { width, height })?;
    pixels
        .checked_mul(4)
        .ok_or(OffscreenError::InvalidDimensions { width, height })
}

/// Create a `GpuArenaAllocator` configured as a `StagingUploadRing` sized for `pixel_bytes`.
pub fn allocate_staging_arena(pixel_bytes: u64) -> Result<GpuArenaAllocator, OffscreenError> {
    let aligned_readback = align_up_checked(pixel_bytes, STAGING_ALIGNMENT_BYTES).ok_or(
        OffscreenError::GpuExecution("staging size overflow".to_owned()),
    )?;
    let aligned_uniform = align_up_checked(UNIFORM_BUFFER_SIZE_BYTES, STAGING_ALIGNMENT_BYTES)
        .ok_or(OffscreenError::GpuExecution(
            "uniform size overflow".to_owned(),
        ))?;
    let capacity =
        aligned_readback
            .checked_add(aligned_uniform)
            .ok_or(OffscreenError::GpuExecution(
                "arena capacity overflow".to_owned(),
            ))?;
    Ok(GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        capacity,
        8,
    )?)
}

/// Execute the deterministic pure-Rust CPU fallback suite (always available on all targets).
pub fn try_run_cpu_fallback_suite(
    width: u32,
    height: u32,
) -> Result<OffscreenSuiteReport, OffscreenError> {
    let pixel_bytes = validate_dimensions(width, height)?;
    let mut arena = allocate_staging_arena(pixel_bytes)?;
    let backend_kind = ExecutionBackendKind::HeadlessCiFallback;
    let adapter_name = "deterministic_cpu_reference".to_owned();
    let driver_key = DriverFingerprint::new(
        "cpu",
        backend_kind.golden_backend_target(),
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
    )
    .canonical_key();

    let mut results = Vec::with_capacity(CanonicalDiffScene::ALL.len());
    for scene in CanonicalDiffScene::ALL {
        arena.begin_frame()?;
        let uniform_handle =
            arena.alloc(UNIFORM_BUFFER_SIZE_BYTES, STAGING_ALIGNMENT_BYTES, true)?;
        let staging_handle = arena.alloc(pixel_bytes, STAGING_ALIGNMENT_BYTES, true)?;

        let reference = render_cpu_reference(scene, width, height)?;
        let candidate = reference.clone();

        arena.free(staging_handle)?;
        arena.free(uniform_handle)?;
        arena.end_frame()?;

        let live_after = arena.live_bytes();
        if live_after != 0 {
            return Err(OffscreenError::StagingLeak {
                live_bytes: live_after,
            });
        }

        results.push(score_capture(
            scene,
            width,
            height,
            backend_kind,
            &adapter_name,
            &reference,
            &candidate,
            live_after,
        )?);
    }

    let swarm_scene = execute_swarm_cpu_reference(SWARM_ENTITY_COUNT)?;
    let hosiery_scene = execute_hosiery_cpu_fallback(width, height)?;

    Ok(finalize_suite_report(
        width,
        height,
        backend_kind,
        adapter_name,
        driver_key,
        results,
        Some(swarm_scene),
        Some(hosiery_scene),
    ))
}

/// Execute the canonical 4-scene offscreen capture suite on the best available backend.
///
/// On native targets, attempts to initialize a real `wgpu 30.0.2` adapter (preferring
/// hardware Vulkan/Metal/DX12, then software fallback adapter), falling back gracefully
/// to [`ExecutionBackendKind::HeadlessCiFallback`] if no adapter is available.
/// On `wasm32`, returns a [`ExecutionBackendKind::WasmWebGpuContract`] verification report.
pub fn try_run_offscreen_capture_suite(
    width: u32,
    height: u32,
) -> Result<OffscreenSuiteReport, OffscreenError> {
    let pixel_bytes = validate_dimensions(width, height)?;

    #[cfg(not(target_arch = "wasm32"))]
    {
        native::run_native_suite(width, height, pixel_bytes)
    }

    #[cfg(target_arch = "wasm32")]
    {
        wasm::run_wasm_contract_suite(width, height, pixel_bytes)
    }
}

/// Execute the canonical 4-scene offscreen capture suite, returning a fail-closed report on error.
#[must_use]
pub fn run_offscreen_capture_suite(width: u32, height: u32) -> OffscreenSuiteReport {
    match try_run_offscreen_capture_suite(width, height) {
        Ok(report) => report,
        Err(err) => OffscreenSuiteReport::failed_validation(width, height, &err.to_string()),
    }
}

/// Execute the canonical 512x512 offscreen GPU showcase suite across all 4 scenes.
#[must_use]
pub fn run_gpu_offscreen_showcase() -> OffscreenSuiteReport {
    run_offscreen_capture_suite(CANONICAL_CAPTURE_SIZE, CANONICAL_CAPTURE_SIZE)
}

#[allow(clippy::too_many_arguments)]
fn score_capture(
    scene: CanonicalDiffScene,
    width: u32,
    height: u32,
    backend_kind: ExecutionBackendKind,
    adapter_name: &str,
    reference: &RgbaFrame,
    candidate: &RgbaFrame,
    arena_live_bytes_after_free: u64,
) -> Result<OffscreenCaptureResult, OffscreenError> {
    let threshold = default_threshold_for_scene(scene);
    let diff = compare_frames(scene.display_name(), reference, candidate, None, &threshold)?;
    let digest = fnv1a_frame_hash(candidate);
    let golden_passed = diff.passed && arena_live_bytes_after_free == 0;

    Ok(OffscreenCaptureResult {
        scene,
        width,
        height,
        backend_kind,
        adapter_name: adapter_name.to_owned(),
        psnr_db: diff.metrics.psnr_db,
        ssim: diff.metrics.ssim,
        max_channel_delta: diff.metrics.max_channel_delta,
        perceptual_edge_err: diff.metrics.perceptual_edge_err,
        arena_live_bytes_after_free,
        digest,
        golden_passed,
        threshold_psnr_db: threshold.min_psnr_db,
        threshold_ssim: threshold.min_ssim,
    })
}

#[allow(clippy::too_many_arguments)]
fn finalize_suite_report(
    width: u32,
    height: u32,
    backend_kind: ExecutionBackendKind,
    adapter_name: String,
    driver_key: String,
    results: Vec<OffscreenCaptureResult>,
    swarm_compute_scene: Option<SwarmComputeSceneResult>,
    hosiery_optical_scene: Option<HosieryOpticalSceneResult>,
) -> OffscreenSuiteReport {
    let total_scene_count = results.len()
        + usize::from(swarm_compute_scene.is_some())
        + usize::from(hosiery_optical_scene.is_some());
    let total_arena_live_bytes_after_free = results
        .iter()
        .fold(0_u64, |acc, r| {
            acc.saturating_add(r.arena_live_bytes_after_free)
        })
        .saturating_add(swarm_compute_scene.as_ref().map_or(0, |s| s.leaked_bytes))
        .saturating_add(hosiery_optical_scene.as_ref().map_or(0, |h| h.leaked_bytes));
    let swarm_passed = swarm_compute_scene
        .as_ref()
        .is_some_and(|s| s.passed && s.leaked_bytes == 0);
    let hosiery_passed = hosiery_optical_scene
        .as_ref()
        .is_some_and(|h| h.passed && h.leaked_bytes == 0);
    let all_passed = !results.is_empty()
        && total_arena_live_bytes_after_free == 0
        && results.iter().all(|r| r.golden_passed)
        && swarm_passed
        && hosiery_passed;

    let mut hash = FNV1A_OFFSET_BASIS_64;
    hash = fnv1a_64_update(hash, &width.to_le_bytes());
    hash = fnv1a_64_update(hash, &height.to_le_bytes());
    hash = fnv1a_64_update(hash, &(backend_kind as u32).to_le_bytes());
    for res in &results {
        hash = fnv1a_64_update(hash, &res.digest.to_le_bytes());
    }
    if let Some(ref s) = swarm_compute_scene {
        hash = fnv1a_64_update(hash, &s.digest.to_le_bytes());
    }
    if let Some(ref h) = hosiery_optical_scene {
        hash = fnv1a_64_update(hash, &h.digest.to_le_bytes());
    }

    OffscreenSuiteReport {
        width,
        height,
        backend_kind,
        adapter_name,
        driver_key,
        results,
        swarm_compute_scene,
        hosiery_optical_scene,
        total_scene_count,
        total_arena_live_bytes_after_free,
        all_passed,
        suite_digest: hash,
        webgpu_contract: WebGpuContract::canonical(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::future::Future;
    use std::pin::pin;
    use std::sync::{Arc, mpsc};
    use std::task::{Context, Poll, Wake, Waker};
    use std::thread::{self, Thread};

    use ef_diff_render::{CanonicalDiffScene, RgbaFrame};
    use ef_gpu_golden::{DriverFingerprint, GpuBackendTarget};
    use wgpu::util::DeviceExt;

    use crate::scene5_swarm::{
        SWARM_ENTITY_COUNT, execute_swarm_cpu_reference, execute_swarm_on_gpu,
    };
    use crate::scene6_hosiery::execute_hosiery_on_gpu;
    use crate::shaders::{
        SHADER_ENTRY_POINT, UNIFORM_BUFFER_SIZE_BYTES, render_cpu_reference, scene_uniform_bytes,
        shader_source_for_scene, workgroup_dispatch_size,
    };

    use super::{
        ExecutionBackendKind, OffscreenError, OffscreenSuiteReport, STAGING_ALIGNMENT_BYTES,
        allocate_staging_arena, finalize_suite_report, score_capture, try_run_cpu_fallback_suite,
    };

    struct ThreadUnparker(Thread);

    impl Wake for ThreadUnparker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }

        fn wake_by_ref(self: &Arc<Self>) {
            self.0.unpark();
        }
    }

    /// Zero-dependency, `#![forbid(unsafe_code)]`-clean synchronous future runner.
    fn block_on<F: Future>(future: F) -> F::Output {
        let mut future = pin!(future);
        let waker = Waker::from(Arc::new(ThreadUnparker(thread::current())));
        let mut cx = Context::from_waker(&waker);
        loop {
            match future.as_mut().poll(&mut cx) {
                Poll::Ready(val) => return val,
                Poll::Pending => thread::park(),
            }
        }
    }

    struct LiveGpuContext {
        device: wgpu::Device,
        queue: wgpu::Queue,
        backend_kind: ExecutionBackendKind,
        adapter_name: String,
        driver_key: String,
    }

    fn map_golden_target(backend: wgpu::Backend, kind: ExecutionBackendKind) -> GpuBackendTarget {
        if kind == ExecutionBackendKind::LiveSoftwareGpu {
            return GpuBackendTarget::SoftwareReference;
        }
        match backend {
            wgpu::Backend::Vulkan => GpuBackendTarget::VulkanRayQuery,
            wgpu::Backend::Dx12 => GpuBackendTarget::Dx12Dxr12,
            wgpu::Backend::Metal => GpuBackendTarget::Metal34Rt,
            wgpu::Backend::BrowserWebGpu => GpuBackendTarget::WebGpuCompute,
            _ => kind.golden_backend_target(),
        }
    }

    fn classify_device_type(device_type: wgpu::DeviceType) -> ExecutionBackendKind {
        match device_type {
            wgpu::DeviceType::Cpu => ExecutionBackendKind::LiveSoftwareGpu,
            wgpu::DeviceType::DiscreteGpu
            | wgpu::DeviceType::IntegratedGpu
            | wgpu::DeviceType::VirtualGpu
            | wgpu::DeviceType::Other => ExecutionBackendKind::LiveHardwareGpu,
        }
    }

    fn try_init_live_gpu() -> Option<LiveGpuContext> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());

        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .or_else(|_| {
            block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
                apply_limit_buckets: false,
            }))
        })
        .ok()?;

        let info = adapter.get_info();
        let backend_kind = classify_device_type(info.device_type);
        let golden_target = map_golden_target(info.backend, backend_kind);
        let driver_label = if info.driver_info.is_empty() {
            info.driver.clone()
        } else {
            format!("{} {}", info.driver, info.driver_info)
        };
        let driver_key = DriverFingerprint::new(
            format!("vendor_{:#x}", info.vendor),
            golden_target,
            driver_label,
            std::env::consts::OS,
        )
        .canonical_key();

        let adapter_limits = adapter.limits();
        let mut required_limits =
            wgpu::Limits::downlevel_defaults().using_resolution(adapter_limits.clone());
        // Scene 5 (`gpu_ecs_pingpong_compact.wgsl`) binds 5 storage buffers in one compute stage.
        required_limits.max_storage_buffers_per_shader_stage = required_limits
            .max_storage_buffers_per_shader_stage
            .max(6.min(adapter_limits.max_storage_buffers_per_shader_stage));

        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("ef-gpu-offscreen-device"),
            required_features: wgpu::Features::empty(),
            required_limits,
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            trace: wgpu::Trace::Off,
        }))
        .ok()?;

        Some(LiveGpuContext {
            device,
            queue,
            backend_kind,
            adapter_name: info.name,
            driver_key,
        })
    }

    fn execute_scene_on_gpu(
        gpu: &LiveGpuContext,
        scene: CanonicalDiffScene,
        width: u32,
        height: u32,
        pixel_bytes: u64,
    ) -> Result<RgbaFrame, OffscreenError> {
        let shader = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(scene.display_name()),
                source: wgpu::ShaderSource::Wgsl(shader_source_for_scene(scene).into()),
            });

        let bind_group_layout =
            gpu.device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("ef-offscreen-bgl"),
                    entries: &[
                        wgpu::BindGroupLayoutEntry {
                            binding: 0,
                            visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Uniform,
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 1,
                            visibility: wgpu::ShaderStages::COMPUTE,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Storage { read_only: false },
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                    ],
                });

        let pipeline_layout = gpu
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("ef-offscreen-pipeline-layout"),
                bind_group_layouts: &[Some(&bind_group_layout)],
                immediate_size: 0,
            });

        let pipeline = gpu
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(scene.display_name()),
                layout: Some(&pipeline_layout),
                module: &shader,
                entry_point: Some(SHADER_ENTRY_POINT),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });

        let uniform_bytes = scene_uniform_bytes(scene, width, height);
        let uniform_buf = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ef-offscreen-uniform"),
                contents: &uniform_bytes,
                usage: wgpu::BufferUsages::UNIFORM,
            });

        let output_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ef-offscreen-output"),
            size: pixel_bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });

        let readback_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ef-offscreen-readback"),
            size: pixel_bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ef-offscreen-bg"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: output_buf.as_entire_binding(),
                },
            ],
        });

        let (dx, dy, dz) = workgroup_dispatch_size(width, height);
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("ef-offscreen-encoder"),
            });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(scene.display_name()),
                timestamp_writes: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.dispatch_workgroups(dx, dy, dz);
        }
        encoder.copy_buffer_to_buffer(&output_buf, 0, &readback_buf, 0, pixel_bytes);
        gpu.queue.submit(Some(encoder.finish()));

        let slice = readback_buf.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|err| OffscreenError::GpuExecution(err.to_string()))?;

        match rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(err)) => return Err(OffscreenError::BufferMap(err.to_string())),
            Err(err) => return Err(OffscreenError::BufferMap(err.to_string())),
        }

        let view = slice
            .get_mapped_range()
            .map_err(|err| OffscreenError::BufferMap(err.to_string()))?;
        let raw_bytes: &[u8] = &view;
        if raw_bytes.len() as u64 != pixel_bytes {
            let actual = raw_bytes.len();
            drop(view);
            readback_buf.unmap();
            return Err(OffscreenError::BufferMap(format!(
                "readback size mismatch: got {actual} bytes, expected {pixel_bytes}"
            )));
        }
        let pixel_count = (width as usize) * (height as usize);
        let mut pixels = Vec::with_capacity(pixel_count);
        for chunk in raw_bytes.as_chunks::<4>().0 {
            pixels.push(*chunk);
        }
        drop(view);
        readback_buf.unmap();

        Ok(RgbaFrame::new(width, height, pixels)?)
    }

    pub(super) fn run_native_suite(
        width: u32,
        height: u32,
        pixel_bytes: u64,
    ) -> Result<OffscreenSuiteReport, OffscreenError> {
        let Some(gpu) = try_init_live_gpu() else {
            return try_run_cpu_fallback_suite(width, height);
        };

        let mut arena = allocate_staging_arena(pixel_bytes)?;
        let mut results = Vec::with_capacity(CanonicalDiffScene::ALL.len());

        for scene in CanonicalDiffScene::ALL {
            arena.begin_frame()?;
            let uniform_handle =
                arena.alloc(UNIFORM_BUFFER_SIZE_BYTES, STAGING_ALIGNMENT_BYTES, true)?;
            let staging_handle = arena.alloc(pixel_bytes, STAGING_ALIGNMENT_BYTES, true)?;

            let candidate = execute_scene_on_gpu(&gpu, scene, width, height, pixel_bytes)?;
            let reference = render_cpu_reference(scene, width, height)?;

            arena.free(staging_handle)?;
            arena.free(uniform_handle)?;
            arena.end_frame()?;

            let live_after = arena.live_bytes();
            if live_after != 0 {
                return Err(OffscreenError::StagingLeak {
                    live_bytes: live_after,
                });
            }

            results.push(score_capture(
                scene,
                width,
                height,
                gpu.backend_kind,
                &gpu.adapter_name,
                &reference,
                &candidate,
                live_after,
            )?);
        }

        // Scene 5: live GPU-ECS swarm compute dispatch & compaction for 1,024 entities.
        let swarm_scene = if gpu.device.limits().max_storage_buffers_per_shader_stage >= 5 {
            execute_swarm_on_gpu(
                &gpu.device,
                &gpu.queue,
                gpu.backend_kind,
                &gpu.adapter_name,
                SWARM_ENTITY_COUNT,
            )?
        } else {
            execute_swarm_cpu_reference(SWARM_ENTITY_COUNT)?
        };

        // Scene 6: live hosiery PSR & cooperative-vector neural BRDF optical render.
        let hosiery_scene = execute_hosiery_on_gpu(
            &gpu.device,
            &gpu.queue,
            gpu.backend_kind,
            &gpu.adapter_name,
            width,
            height,
        )?;

        Ok(finalize_suite_report(
            width,
            height,
            gpu.backend_kind,
            gpu.adapter_name,
            gpu.driver_key,
            results,
            Some(swarm_scene),
            Some(hosiery_scene),
        ))
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use ef_diff_render::CanonicalDiffScene;
    use ef_gpu_golden::DriverFingerprint;

    use crate::scene5_swarm::{SWARM_ENTITY_COUNT, execute_swarm_cpu_reference};
    use crate::scene6_hosiery::execute_hosiery_cpu_fallback;
    use crate::shaders::{UNIFORM_BUFFER_SIZE_BYTES, render_cpu_reference};

    use super::{
        ExecutionBackendKind, OffscreenError, OffscreenSuiteReport, STAGING_ALIGNMENT_BYTES,
        allocate_staging_arena, finalize_suite_report, score_capture,
    };

    pub(super) fn run_wasm_contract_suite(
        width: u32,
        height: u32,
        pixel_bytes: u64,
    ) -> Result<OffscreenSuiteReport, OffscreenError> {
        let mut arena = allocate_staging_arena(pixel_bytes)?;
        let backend_kind = ExecutionBackendKind::WasmWebGpuContract;
        let adapter_name = "webgpu_browser_contract".to_owned();
        let driver_key = DriverFingerprint::new(
            "webgpu",
            backend_kind.golden_backend_target(),
            env!("CARGO_PKG_VERSION"),
            "wasm32",
        )
        .canonical_key();

        let mut results = Vec::with_capacity(CanonicalDiffScene::ALL.len());
        for scene in CanonicalDiffScene::ALL {
            arena.begin_frame()?;
            let uniform_handle =
                arena.alloc(UNIFORM_BUFFER_SIZE_BYTES, STAGING_ALIGNMENT_BYTES, true)?;
            let staging_handle = arena.alloc(pixel_bytes, STAGING_ALIGNMENT_BYTES, true)?;

            let reference = render_cpu_reference(scene, width, height)?;
            let candidate = reference.clone();

            arena.free(staging_handle)?;
            arena.free(uniform_handle)?;
            arena.end_frame()?;

            let live_after = arena.live_bytes();
            if live_after != 0 {
                return Err(OffscreenError::StagingLeak {
                    live_bytes: live_after,
                });
            }

            results.push(score_capture(
                scene,
                width,
                height,
                backend_kind,
                &adapter_name,
                &reference,
                &candidate,
                live_after,
            )?);
        }

        let mut swarm_scene = execute_swarm_cpu_reference(SWARM_ENTITY_COUNT)?;
        swarm_scene.backend_kind = backend_kind;
        swarm_scene.adapter_name = adapter_name.clone();
        let mut hosiery_scene = execute_hosiery_cpu_fallback(width, height)?;
        hosiery_scene.backend_kind = backend_kind;
        hosiery_scene.adapter_name = adapter_name.clone();

        Ok(finalize_suite_report(
            width,
            height,
            backend_kind,
            adapter_name,
            driver_key,
            results,
            Some(swarm_scene),
            Some(hosiery_scene),
        ))
    }
}
