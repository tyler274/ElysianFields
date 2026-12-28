//! Live `wgpu 30.0.2` adapter initialization with graceful `skipped_no_adapter` CPU fallback
//! and zero-`unsafe` synchronous future polling.

use serde::{Deserialize, Serialize};

use crate::error::{HoloSummonRenderError, MAX_HOLO_DIMENSION};

/// Alignment used for uniform and staging arena tracking permits.
pub const ARENA_ALIGNMENT_BYTES: u64 = 16;

/// Adapter selection strategy for Scene 11 execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GpuInitMode {
    /// Attempt to acquire a real `wgpu 30.0.2` hardware (or fallback) adapter,
    /// falling back gracefully to pure-Rust CPU execution when no adapter exists.
    Auto,
    /// Skip adapter acquisition and exercise the `skipped_no_adapter` CPU fallback path.
    ForceCpuFallback,
}

/// High-level execution mode selected for a Scene 11 run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HoloRenderBackendKind {
    /// Hardware Vulkan/Metal/DX12 GPU adapter (e.g. NVIDIA GeForce RTX 4090).
    LiveHardwareGpu,
    /// Software Vulkan/CPU adapter exposed by `wgpu` (e.g. lavapipe / SwiftShader).
    LiveSoftwareGpu,
    /// Deterministic pure-Rust CPU fallback when no adapter is available.
    SkippedNoAdapterCpuFallback,
}

impl HoloRenderBackendKind {
    /// Stable lowercase identifier for logs and JSON reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::LiveHardwareGpu => "live_hardware_gpu",
            Self::LiveSoftwareGpu => "live_software_gpu",
            Self::SkippedNoAdapterCpuFallback => "skipped_no_adapter",
        }
    }

    /// Whether a live `wgpu` GPU adapter was acquired.
    #[must_use]
    pub const fn is_live_gpu(self) -> bool {
        matches!(self, Self::LiveHardwareGpu | Self::LiveSoftwareGpu)
    }
}

/// Serializable adapter discovery summary emitted inside reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuAdapterSummary {
    /// Selected execution backend classification.
    pub backend_kind: HoloRenderBackendKind,
    /// Reported adapter name (or `"skipped_no_adapter_cpu_fallback"` on fallback).
    pub adapter_name: String,
    /// Reported graphics API backend label (e.g. `"Vulkan"`, `"Metal"`, `"none"`).
    pub api_backend: String,
    /// Reported driver summary string.
    pub driver_info: String,
    /// `true` when adapter acquisition was absent or skipped and CPU fallback ran.
    pub skipped_no_adapter: bool,
}

impl GpuAdapterSummary {
    /// Summary representing the graceful `skipped_no_adapter` CPU fallback.
    #[must_use]
    pub fn skipped_no_adapter() -> Self {
        Self {
            backend_kind: HoloRenderBackendKind::SkippedNoAdapterCpuFallback,
            adapter_name: "skipped_no_adapter_cpu_fallback".to_owned(),
            api_backend: "none".to_owned(),
            driver_info: "deterministic_cpu_reference".to_owned(),
            skipped_no_adapter: true,
        }
    }
}

/// Active live `wgpu 30.0.2` device context paired with adapter metadata.
pub struct LiveGpuContext {
    /// Initialized `wgpu` logical device.
    pub device: wgpu::Device,
    /// Initialized `wgpu` command queue.
    pub queue: wgpu::Queue,
    /// Serializable summary describing the acquired adapter.
    pub summary: GpuAdapterSummary,
}

/// Outcome of attempting to initialize a `wgpu` context under [`GpuInitMode`].
pub enum GpuContextHandle {
    /// A real `wgpu 30.0.2` device and queue are ready for compute dispatch.
    Live(LiveGpuContext),
    /// No adapter was available (or CPU fallback was explicitly requested).
    Fallback(GpuAdapterSummary),
}

impl GpuContextHandle {
    /// Borrow the serializable adapter summary regardless of live vs fallback path.
    #[must_use]
    pub fn summary(&self) -> &GpuAdapterSummary {
        match self {
            Self::Live(ctx) => &ctx.summary,
            Self::Fallback(summary) => summary,
        }
    }
}

/// Validate capture dimensions and return the total pixel count.
pub fn validate_capture_dims(width: u32, height: u32) -> Result<usize, HoloSummonRenderError> {
    if width == 0 || height == 0 || width > MAX_HOLO_DIMENSION || height > MAX_HOLO_DIMENSION {
        return Err(HoloSummonRenderError::InvalidDimensions { width, height });
    }
    let pixels = u64::from(width)
        .checked_mul(u64::from(height))
        .ok_or(HoloSummonRenderError::InvalidDimensions { width, height })?;
    usize::try_from(pixels)
        .map_err(|_overflow| HoloSummonRenderError::InvalidDimensions { width, height })
}

/// Compute 2D compute dispatch counts for `@workgroup_size(8, 8, 1)`.
#[must_use]
pub const fn workgroup_dispatch_2d(width: u32, height: u32) -> (u32, u32, u32) {
    (width.div_ceil(8), height.div_ceil(8), 1)
}

/// Attempt to initialize a live `wgpu 30.0.2` GPU context according to `mode`.
///
/// On GPU-less CI runners (or when `mode` is [`GpuInitMode::ForceCpuFallback`]),
/// returns [`GpuContextHandle::Fallback`] with `skipped_no_adapter == true`.
#[must_use]
pub fn init_gpu_context(mode: GpuInitMode) -> GpuContextHandle {
    if mode == GpuInitMode::ForceCpuFallback {
        return GpuContextHandle::Fallback(GpuAdapterSummary::skipped_no_adapter());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        match native::try_init_live_gpu() {
            Some(ctx) => GpuContextHandle::Live(ctx),
            None => GpuContextHandle::Fallback(GpuAdapterSummary::skipped_no_adapter()),
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        GpuContextHandle::Fallback(GpuAdapterSummary::skipped_no_adapter())
    }
}

/// Synchronously map and read back an entire `MAP_READ` buffer into a `Vec<u8>`.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn map_read_buffer(
    device: &wgpu::Device,
    buffer: &wgpu::Buffer,
    expected_bytes: usize,
) -> Result<Vec<u8>, HoloSummonRenderError> {
    use std::sync::mpsc;

    let slice = buffer.slice(..);
    let (tx, rx) = mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|err| HoloSummonRenderError::GpuExecution(err.to_string()))?;
    match rx.recv() {
        Ok(Ok(())) => {}
        Ok(Err(err)) => return Err(HoloSummonRenderError::BufferMap(err.to_string())),
        Err(err) => return Err(HoloSummonRenderError::BufferMap(err.to_string())),
    }
    let view = slice
        .get_mapped_range()
        .map_err(|err| HoloSummonRenderError::BufferMap(err.to_string()))?;
    let actual_len = view.len();
    if actual_len != expected_bytes {
        drop(view);
        buffer.unmap();
        return Err(HoloSummonRenderError::ReadbackSizeMismatch {
            expected: expected_bytes,
            actual: actual_len,
        });
    }
    let data = view.to_vec();
    drop(view);
    buffer.unmap();
    Ok(data)
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::future::Future;
    use std::pin::pin;
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};
    use std::thread::{self, Thread};

    use super::{GpuAdapterSummary, HoloRenderBackendKind, LiveGpuContext};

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

    fn classify_device_type(device_type: wgpu::DeviceType) -> HoloRenderBackendKind {
        match device_type {
            wgpu::DeviceType::Cpu => HoloRenderBackendKind::LiveSoftwareGpu,
            wgpu::DeviceType::DiscreteGpu
            | wgpu::DeviceType::IntegratedGpu
            | wgpu::DeviceType::VirtualGpu
            | wgpu::DeviceType::Other => HoloRenderBackendKind::LiveHardwareGpu,
        }
    }

    fn backend_label(backend: wgpu::Backend) -> &'static str {
        match backend {
            wgpu::Backend::Vulkan => "Vulkan",
            wgpu::Backend::Metal => "Metal",
            wgpu::Backend::Dx12 => "DX12",
            wgpu::Backend::Gl => "GL",
            wgpu::Backend::BrowserWebGpu => "WebGPU",
            wgpu::Backend::Noop => "Noop",
        }
    }

    pub(super) fn try_init_live_gpu() -> Option<LiveGpuContext> {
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
        let driver_info = if info.driver_info.is_empty() {
            info.driver.clone()
        } else {
            format!("{} {}", info.driver, info.driver_info)
        };

        let adapter_limits = adapter.limits();
        let required_limits = wgpu::Limits::downlevel_defaults().using_resolution(adapter_limits);

        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("ef-gpu-holo-summon-render-device"),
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
            summary: GpuAdapterSummary {
                backend_kind,
                adapter_name: info.name,
                api_backend: backend_label(info.backend).to_owned(),
                driver_info,
                skipped_no_adapter: false,
            },
        })
    }
}
