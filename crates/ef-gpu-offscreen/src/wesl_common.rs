//! Shared math, `wgpu` staging alignment, half-float decoding, and live adapter
//! initialization helpers used by Scene 7 (WESL hosiery/skindentation) and
//! Scene 8 (WESL abyssal starry-void parallax).

use ef_gpu_arena_verifier::GpuArenaAllocator;

use crate::harness::{ExecutionBackendKind, OffscreenError};
use crate::target_dim_and_readback_bounds::{
    COPY_BYTES_PER_ROW_ALIGNMENT, align_row_pitch_256_checked_pure, compute_readback_layout_pure,
};

const MAX_ALIGNED_ROW_BYTES_U32: u32 = !((COPY_BYTES_PER_ROW_ALIGNMENT as u32) - 1);

/// Align `size` up to a multiple of `wgpu::COPY_BYTES_PER_ROW_ALIGNMENT` (256 bytes).
#[must_use]
pub(crate) const fn padded_bytes_per_row(width: u32, bytes_per_pixel: u32) -> u32 {
    let Some(unpadded) = (width as u64).checked_mul(bytes_per_pixel as u64) else {
        return MAX_ALIGNED_ROW_BYTES_U32;
    };
    let Some(padded) = align_row_pitch_256_checked_pure(unpadded) else {
        return MAX_ALIGNED_ROW_BYTES_U32;
    };
    if padded > u32::MAX as u64 {
        MAX_ALIGNED_ROW_BYTES_U32
    } else {
        padded as u32
    }
}

/// Deterministic 64-bit FNV-1a hash over an arbitrary byte slice.
pub(crate) use ef_core::digest::fnv1a_64 as fnv1a_bytes;

/// Rec.709 linear luminance for RGB channels.
#[must_use]
pub(crate) fn rec709_luma(r: f32, g: f32, b: f32) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Normalize a 3D vector, returning `(0, 1, 0)` on degenerate zero or non-finite length.
#[must_use]
pub(crate) fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if !len_sq.is_finite() || len_sq <= 1.0e-12 {
        return [0.0, 1.0, 0.0];
    }
    let inv = 1.0 / len_sq.sqrt();
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

/// Cross product of two 3D vectors.
#[must_use]
pub(crate) fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Dot product of two 3D vectors.
#[must_use]
pub(crate) fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Column-major right-handed matrix multiply (`a * b`).
#[must_use]
pub(crate) fn mat4_mul(a: [[f32; 4]; 4], b: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0_f32; 4]; 4];
    for c in 0..4 {
        for r in 0..4 {
            out[c][r] =
                a[0][r] * b[c][0] + a[1][r] * b[c][1] + a[2][r] * b[c][2] + a[3][r] * b[c][3];
        }
    }
    out
}

/// Column-major right-handed perspective projection matching WebGPU clip Z `[0, 1]`.
#[must_use]
pub(crate) fn mat4_perspective_rh_zo(
    fovy_rad: f32,
    aspect: f32,
    z_near: f32,
    z_far: f32,
) -> [[f32; 4]; 4] {
    if !fovy_rad.is_finite()
        || !aspect.is_finite()
        || aspect <= 0.0
        || !z_near.is_finite()
        || !z_far.is_finite()
        || (z_near - z_far).abs() <= 1.0e-12
    {
        return mat4_identity();
    }
    let half_tan = (0.5 * fovy_rad).tan();
    if !half_tan.is_finite() || half_tan.abs() <= 1.0e-12 {
        return mat4_identity();
    }
    let f = 1.0 / half_tan;
    let nf = 1.0 / (z_near - z_far);
    [
        [f / aspect, 0.0, 0.0, 0.0],
        [0.0, f, 0.0, 0.0],
        [0.0, 0.0, z_far * nf, -1.0],
        [0.0, 0.0, z_far * z_near * nf, 0.0],
    ]
}

/// Column-major right-handed `look_at` view matrix.
#[must_use]
pub(crate) fn mat4_look_at_rh(eye: [f32; 3], target: [f32; 3], up: [f32; 3]) -> [[f32; 4]; 4] {
    let f = normalize3([target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]]);
    let s = normalize3(cross3(f, up));
    let u = cross3(s, f);
    [
        [s[0], u[0], -f[0], 0.0],
        [s[1], u[1], -f[1], 0.0],
        [s[2], u[2], -f[2], 0.0],
        [-dot3(s, eye), -dot3(u, eye), dot3(f, eye), 1.0],
    ]
}

/// Identity 4x4 column-major matrix.
#[must_use]
pub(crate) const fn mat4_identity() -> [[f32; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// Pure-Rust IEEE-754 binary16 (`f16`) to `f32` decoder (`#![forbid(unsafe_code)]`).
#[must_use]
pub(crate) fn f16_to_f32(bits: u16) -> f32 {
    let sign = u32::from(bits >> 15) << 31;
    let exp = (bits >> 10) & 0x1f;
    let mant = u32::from(bits & 0x03ff);

    let out_bits = if exp == 0 {
        if mant == 0 {
            sign
        } else {
            // Subnormal binary16 value: normalize mantissa into f32.
            let mut m = mant;
            let mut e = 113_u32;
            while (m & 0x0400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x03ff;
            sign | (e << 23) | (m << 13)
        }
    } else if exp == 0x1f {
        // Infinity or NaN.
        sign | 0x7f80_0000 | (mant << 13)
    } else {
        let e = u32::from(exp) + 112;
        sign | (e << 23) | (mant << 13)
    };
    f32::from_bits(out_bits)
}

/// Encode `f32` into IEEE-754 binary16 bits (used for deterministic CPU fallback parity).
#[cfg(test)]
#[must_use]
pub(crate) fn f32_to_f16(val: f32) -> u16 {
    let bits = val.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let mant = bits & 0x007f_ffff;
    if exp == 255 {
        return sign | 0x7c00 | if mant != 0 { 0x0200 } else { 0 };
    }
    let half_exp = exp - 127 + 15;
    if half_exp >= 31 {
        return sign | 0x7c00;
    }
    if half_exp <= 0 {
        if half_exp < -10 {
            return sign;
        }
        let m = (mant | 0x0080_0000) >> (1 - half_exp + 13);
        return sign | (m as u16);
    }
    sign | ((half_exp as u16) << 10) | ((mant >> 13) as u16)
}

/// Helper to check arena conservation, free all handles, end frame, and assert zero leaks.
pub(crate) fn finalize_arena_zero_leak<const N: usize>(
    arena: &mut GpuArenaAllocator,
    handles: [ef_gpu_arena_verifier::GpuResourceHandle; N],
) -> Result<u64, OffscreenError> {
    arena.check_conservation()?;
    for handle in handles {
        arena.free(handle)?;
    }
    arena.end_frame()?;
    let live = arena.live_bytes();
    if live != 0 {
        return Err(OffscreenError::StagingLeak { live_bytes: live });
    }
    Ok(live)
}

/// Combined live adapter context returned on native targets when Vulkan/Metal/DX12 is available.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct NativeGpuHandle {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) backend_kind: ExecutionBackendKind,
    pub(crate) adapter_name: String,
    pub(crate) driver_key: String,
}

#[cfg(not(target_arch = "wasm32"))]
mod native_init {
    use std::future::Future;
    use std::pin::pin;
    use std::sync::{Arc, mpsc};
    use std::task::{Context, Poll, Wake, Waker};
    use std::thread::{self, Thread};

    use ef_gpu_golden::{DriverFingerprint, GpuBackendTarget};

    use super::{NativeGpuHandle, compute_readback_layout_pure};
    use crate::harness::{ExecutionBackendKind, OffscreenError};

    struct ThreadUnparker(Thread);

    impl Wake for ThreadUnparker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }

        fn wake_by_ref(self: &Arc<Self>) {
            self.0.unpark();
        }
    }

    pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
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

    fn classify_device_type(device_type: wgpu::DeviceType) -> ExecutionBackendKind {
        match device_type {
            wgpu::DeviceType::Cpu => ExecutionBackendKind::LiveSoftwareGpu,
            wgpu::DeviceType::DiscreteGpu
            | wgpu::DeviceType::IntegratedGpu
            | wgpu::DeviceType::VirtualGpu
            | wgpu::DeviceType::Other => ExecutionBackendKind::LiveHardwareGpu,
        }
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

    /// Initialize a core-WebGPU-compatible native `wgpu 30.0.2` adapter/device if available.
    pub(crate) fn try_init_native_gpu() -> Option<NativeGpuHandle> {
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
        let required_limits =
            wgpu::Limits::downlevel_defaults().using_resolution(adapter_limits.clone());

        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("ef-gpu-offscreen-wesl-device"),
            required_features: wgpu::Features::empty(),
            required_limits,
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            trace: wgpu::Trace::Off,
        }))
        .ok()?;

        Some(NativeGpuHandle {
            device,
            queue,
            backend_kind,
            adapter_name: info.name,
            driver_key,
        })
    }

    /// Map a `COPY_DST | MAP_READ` texture readback buffer and strip row padding.
    pub(crate) fn readback_unpadded_texture(
        device: &wgpu::Device,
        readback_buf: &wgpu::Buffer,
        width: u32,
        height: u32,
        bytes_per_pixel: u32,
    ) -> Result<Vec<u8>, OffscreenError> {
        let layout =
            compute_readback_layout_pure(width, height, bytes_per_pixel).map_err(|err| {
                OffscreenError::BufferMap(format!("invalid readback layout: {err:?}"))
            })?;
        let unpadded_row = usize::try_from(layout.unpadded_row_bytes)
            .map_err(|err| OffscreenError::BufferMap(format!("row width overflow: {err}")))?;
        let padded_row = usize::try_from(layout.padded_row_bytes)
            .map_err(|err| OffscreenError::BufferMap(format!("row pitch overflow: {err}")))?;
        let required_bytes = usize::try_from(layout.total_readback_bytes)
            .map_err(|err| OffscreenError::BufferMap(format!("readback size overflow: {err}")))?;
        let out_bytes = unpadded_row
            .checked_mul(height as usize)
            .ok_or(OffscreenError::InvalidDimensions { width, height })?;

        let slice = readback_buf.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        device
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
        let raw: &[u8] = &view;
        if raw.len() < required_bytes {
            let actual = raw.len();
            drop(view);
            readback_buf.unmap();
            return Err(OffscreenError::BufferMap(format!(
                "short texture readback: got {actual} bytes, expected at least {required_bytes}"
            )));
        }
        let mut out = Vec::with_capacity(out_bytes);
        for row in 0..(height as usize) {
            let start = row * padded_row;
            out.extend_from_slice(&raw[start..start + unpadded_row]);
        }
        drop(view);
        readback_buf.unmap();
        Ok(out)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native_init::{readback_unpadded_texture, try_init_native_gpu};

/// Pure-Rust CPU fallback driver key for Scenes 7 and 8.
#[must_use]
pub(crate) fn cpu_fallback_driver_key() -> String {
    ef_gpu_golden::DriverFingerprint::new(
        "cpu",
        ExecutionBackendKind::HeadlessCiFallback.golden_backend_target(),
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
    )
    .canonical_key()
}

#[cfg(test)]
mod audit_tests {
    use super::*;

    #[test]
    fn padded_bytes_per_row_does_not_overflow_and_stays_aligned() {
        let huge = padded_bytes_per_row(u32::MAX, 16);
        assert!(huge.is_multiple_of(256));
        assert_eq!(padded_bytes_per_row(64, 4), 256);
        assert_eq!(padded_bytes_per_row(65, 4), 512);
    }

    #[test]
    fn normalize3_handles_nan_and_infinity() {
        assert_eq!(normalize3([f32::NAN, 0.0, 0.0]), [0.0, 1.0, 0.0]);
        assert_eq!(normalize3([f32::INFINITY, 1.0, 0.0]), [0.0, 1.0, 0.0]);
        assert_eq!(normalize3([0.0, 0.0, 0.0]), [0.0, 1.0, 0.0]);
    }

    #[test]
    fn perspective_handles_degenerate_inputs() {
        assert_eq!(
            mat4_perspective_rh_zo(1.0, 0.0, 0.1, 100.0),
            mat4_identity()
        );
        assert_eq!(mat4_perspective_rh_zo(1.0, 1.6, 5.0, 5.0), mat4_identity());
        assert_eq!(
            mat4_perspective_rh_zo(f32::NAN, 1.6, 0.1, 100.0),
            mat4_identity()
        );
    }
}
