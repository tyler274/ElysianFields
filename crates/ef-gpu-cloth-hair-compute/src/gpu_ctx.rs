//! Shared zero-dependency `wgpu 30.0.2` adapter/device initialization and staging readback.

use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, mpsc};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};

use ef_gpu_offscreen::ExecutionBackendKind;

use crate::error::GpuClothHairError;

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

/// Live `wgpu 30.0.2` device, queue, and adapter metadata.
pub(crate) struct LiveGpuContext {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) backend_kind: ExecutionBackendKind,
    pub(crate) adapter_name: String,
    pub(crate) driver_info: String,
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

/// Attempt to initialize a high-performance native GPU adapter, falling back to software GPU.
pub(crate) fn try_init_live_gpu() -> Option<LiveGpuContext> {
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
    let mut required_limits =
        wgpu::Limits::downlevel_defaults().using_resolution(adapter_limits.clone());
    required_limits.max_storage_buffers_per_shader_stage = required_limits
        .max_storage_buffers_per_shader_stage
        .max(4.min(adapter_limits.max_storage_buffers_per_shader_stage));

    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("ef-gpu-cloth-hair-compute-device"),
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
        driver_info,
    })
}

/// Synchronously map and read back an entire `MAP_READ` staging buffer.
pub(crate) fn map_read_all(
    device: &wgpu::Device,
    buffer: &wgpu::Buffer,
) -> Result<Vec<u8>, GpuClothHairError> {
    let slice = buffer.slice(..);
    let (tx, rx) = mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|err| GpuClothHairError::GpuExecution(err.to_string()))?;
    match rx.recv() {
        Ok(Ok(())) => {}
        Ok(Err(err)) => return Err(GpuClothHairError::BufferMap(err.to_string())),
        Err(err) => return Err(GpuClothHairError::BufferMap(err.to_string())),
    }
    let view = slice
        .get_mapped_range()
        .map_err(|err| GpuClothHairError::BufferMap(err.to_string()))?;
    let data = view.to_vec();
    drop(view);
    buffer.unmap();
    Ok(data)
}

/// FNV-1a 64-bit hash helper for deterministic scene digests.
pub(crate) fn fnv1a_mix(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

pub(crate) const FNV1A_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
