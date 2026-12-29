//! Scene 10: Live `wgpu 30.0.2` WESL Reverse Intaglio / Essex Crystal tilt parallax proof
//! (`512x512` `Rgba16Float`).
//!
//! Compiles `bevy_wesl_gemstone::WESL_GEMSTONE_SPECTRAL_RT` (`essex_crystal_full` permutation:
//! reverse intaglio + dome magnification + concave mandrel + pleochroism) through
//! `ef_shader_lab::wesl_pipeline` (and `naga 30.0.2`) into WGSL. Renders `bevy-gemcut-core`'s
//! Round Brilliant crystal at `0 deg` tilt vs `12 deg` tilt into `Rgba16Float` HDR render targets,
//! asserting finite non-black pixels, measurable parallax shift across both the full frame and
//! center-table interior, and zero leaked GPU bytes via `ef-gpu-arena-verifier`.

use std::time::Instant;

use bevy_wesl_gemstone::cpu_ref::{CpuTraceParams, trace_spectral_intaglio_rgb};
use bevy_wesl_gemstone::{
    ConcaveMandrelDescriptor, GEMSTONE_UNIFORM_BYTES, GemstoneOpticalPreset, GemstonePermutation,
    GemstonePlaneUniforms, compile_gemstone_wesl,
};
use serde::{Deserialize, Serialize};

use crate::harness::{
    CANONICAL_CAPTURE_SIZE, ExecutionBackendKind, OffscreenError, STAGING_ALIGNMENT_BYTES,
    validate_dimensions,
};
use crate::scene9_gemstone::{
    GEMSTONE_VERTEX_STRIDE_BYTES, allocate_gemstone_arena, build_round_brilliant_geometry,
    decode_rgba16f, gem_view_proj,
};
use crate::wesl_common::{
    cpu_fallback_driver_key, finalize_arena_zero_leak, fnv1a_bytes, normalize3,
    padded_bytes_per_row, rec709_luma,
};

/// Canonical Scene 10 identifier.
pub const SCENE10_NAME: &str = "reverse_intaglio_parallax";

/// Camera tilt angle delta tested in degrees (`0 deg` vs `12 deg`).
pub const INTAGLIO_TILT_DEG: f32 = 12.0;

/// Orbit distance from the crystal table center.
const INTAGLIO_CAMERA_RADIUS: f32 = 2.65;
/// Look-at target near the crystal crown/table plane.
const INTAGLIO_CAMERA_TARGET: [f32; 3] = [0.0, 0.0, 0.0];
/// Vertical field of view in degrees.
const INTAGLIO_FOVY_DEG: f32 = 46.0;

fn camera_pos_for_tilt(tilt_deg: f32) -> [f32; 3] {
    let rad = tilt_deg.to_radians();
    [
        INTAGLIO_CAMERA_RADIUS * rad.sin(),
        INTAGLIO_CAMERA_RADIUS * rad.cos(),
        0.02,
    ]
}

fn essex_mandrel() -> ConcaveMandrelDescriptor {
    ConcaveMandrelDescriptor {
        axis: [0.0, 0.0, 1.0],
        radius: 0.22,
        origin: [0.68, -0.58, 0.0],
        half_length: 0.55,
    }
}

fn build_intaglio_uniforms(
    planes: &[[f32; 4]],
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 3],
) -> Result<GemstonePlaneUniforms, OffscreenError> {
    let mut u = GemstoneOpticalPreset::Quartz.to_uniforms(false);
    u.view_proj = view_proj;
    u.camera_pos_exposure[0] = camera_pos[0];
    u.camera_pos_exposure[1] = camera_pos[1];
    u.camera_pos_exposure[2] = camera_pos[2];
    u.set_planes(planes)
        .map_err(|err| OffscreenError::GpuExecution(format!("intaglio planes: {err}")))?;
    u.set_mandrels(&[essex_mandrel()])
        .map_err(|err| OffscreenError::GpuExecution(format!("intaglio mandrel: {err}")))?;
    u.validate()
        .map_err(|err| OffscreenError::GpuExecution(format!("intaglio uniforms: {err}")))?;
    Ok(u)
}

/// Verified Scene 10 reverse-intaglio / Essex crystal tilt parallax audit report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene10ReverseIntaglioReport {
    /// Logical scene identifier.
    pub scene_name: String,
    /// WESL module path compiled via `ef_shader_lab::wesl_pipeline`.
    pub module_path: String,
    /// Permutation label (`essex_crystal_full`).
    pub permutation_label: String,
    /// Tilt angle delta tested in degrees (`12.0`).
    pub tilt_deg: f32,
    /// Active convex half-space plane count.
    pub plane_count: u32,
    /// Emitted WGSL byte length.
    pub wgsl_bytes: usize,
    /// Validated `naga` SPIR-V output word count.
    pub spirv_words: usize,
    /// Validated `naga` MSL output byte length.
    pub msl_bytes: usize,
    /// Capture width in pixels.
    pub width: u32,
    /// Capture height in pixels.
    pub height: u32,
    /// Execution backend kind.
    pub backend_kind: ExecutionBackendKind,
    /// GPU adapter name or CPU fallback label.
    pub adapter_name: String,
    /// Canonical `ef-gpu-golden` driver fingerprint key.
    pub driver_key: String,
    /// WESL compile + `naga` validation wall time (ms).
    pub compile_time_ms: f64,
    /// Offscreen HDR render + readback + audit wall time (ms).
    pub render_time_ms: f64,
    /// Total frame pixels (`width * height`).
    pub total_pixels: u64,
    /// Non-black pixels rendered at `0 deg` tilt.
    pub non_black_pixels_tilt0: u64,
    /// Non-black pixels rendered at `12 deg` tilt.
    pub non_black_pixels_tilt12: u64,
    /// NaN pixel count across both passes (must be `0`).
    pub nan_pixel_count: u64,
    /// Inf pixel count across both passes (must be `0`).
    pub inf_pixel_count: u64,
    /// Mean Rec.709 HDR luminance at `0 deg` tilt.
    pub mean_luma_tilt0: f32,
    /// Mean Rec.709 HDR luminance at `12 deg` tilt.
    pub mean_luma_tilt12: f32,
    /// Peak HDR RGB channel across both passes.
    pub peak_hdr: f32,
    /// Mean absolute per-channel difference between `0 deg` and `12 deg` tilt.
    pub mean_abs_parallax_diff: f32,
    /// Maximum single-channel absolute difference between `0 deg` and `12 deg` tilt.
    pub max_abs_parallax_diff: f32,
    /// Count of pixels shifted by `> 0.005` in any RGB channel.
    pub shifted_pixel_count: u64,
    /// Percentage of total pixels shifted by `> 0.005`.
    pub shifted_pct: f32,
    /// Mean absolute RGB difference restricted to the center-table interior patch.
    pub center_table_parallax_diff: f32,
    /// Live GPU arena bytes remaining after free + `end_frame()` (must be `0`).
    pub leaked_bytes: u64,
    /// Deterministic FNV-1a 64-bit digest over both readback buffers.
    pub digest: u64,
    /// `true` when all finiteness, coverage, parallax shift, and zero-leak checks passed.
    pub passed: bool,
}

#[allow(clippy::too_many_arguments)]
fn audit_scene10_frames(
    tilt0: &[[f32; 4]],
    tilt12: &[[f32; 4]],
    width: u32,
    height: u32,
    plane_count: u32,
    backend_kind: ExecutionBackendKind,
    adapter_name: String,
    driver_key: String,
    module_path: String,
    permutation_label: String,
    wgsl_bytes: usize,
    spirv_words: usize,
    msl_bytes: usize,
    compile_time_ms: f64,
    render_time_ms: f64,
    leaked_bytes: u64,
    digest: u64,
) -> Scene10ReverseIntaglioReport {
    let total_pixels = u64::from(width) * u64::from(height);
    let mut nb0 = 0_u64;
    let mut nb12 = 0_u64;
    let mut nan_count = 0_u64;
    let mut inf_count = 0_u64;
    let mut luma0_sum = 0.0_f64;
    let mut luma12_sum = 0.0_f64;
    let mut peak_hdr = 0.0_f32;
    let mut diff_sum = 0.0_f64;
    let mut max_diff = 0.0_f32;
    let mut shifted_count = 0_u64;

    let x_min = width / 3;
    let x_max = (width * 2) / 3;
    let y_min = height / 3;
    let y_max = (height * 2) / 3;
    let mut center_diff_sum = 0.0_f64;
    let mut center_count = 0_u64;

    for y in 0..height {
        for x in 0..width {
            let idx = (y * width + x) as usize;
            let p0 = tilt0[idx];
            let p1 = tilt12[idx];
            let ok0 =
                p0[0].is_finite() && p0[1].is_finite() && p0[2].is_finite() && p0[3].is_finite();
            let ok1 =
                p1[0].is_finite() && p1[1].is_finite() && p1[2].is_finite() && p1[3].is_finite();
            if !ok0 || !ok1 {
                if p0.iter().chain(&p1).any(|c| c.is_nan()) {
                    nan_count += 1;
                }
                if p0.iter().chain(&p1).any(|c| c.is_infinite()) {
                    inf_count += 1;
                }
                continue;
            }
            let m0 = p0[0].max(p0[1]).max(p0[2]);
            let m1 = p1[0].max(p1[1]).max(p1[2]);
            peak_hdr = peak_hdr.max(m0).max(m1);
            if m0 > 0.005 {
                nb0 += 1;
                luma0_sum += f64::from(rec709_luma(p0[0], p0[1], p0[2]));
            }
            if m1 > 0.005 {
                nb12 += 1;
                luma12_sum += f64::from(rec709_luma(p1[0], p1[1], p1[2]));
            }
            let dr = (p0[0] - p1[0]).abs();
            let dg = (p0[1] - p1[1]).abs();
            let db = (p0[2] - p1[2]).abs();
            let px_mean = f64::from((dr + dg + db) / 3.0);
            let px_max = dr.max(dg).max(db);
            diff_sum += px_mean;
            if px_max > max_diff {
                max_diff = px_max;
            }
            if px_max > 0.005 {
                shifted_count += 1;
            }
            if x >= x_min && x < x_max && y >= y_min && y < y_max {
                center_diff_sum += px_mean;
                center_count += 1;
            }
        }
    }

    let mean_luma_tilt0 = (luma0_sum / (nb0.max(1) as f64)) as f32;
    let mean_luma_tilt12 = (luma12_sum / (nb12.max(1) as f64)) as f32;
    let mean_abs_parallax_diff = (diff_sum / (total_pixels.max(1) as f64)) as f32;
    let shifted_pct = (shifted_count as f32) * 100.0 / (total_pixels.max(1) as f32);
    let center_table_parallax_diff = (center_diff_sum / (center_count.max(1) as f64)) as f32;

    let min_coverage = (total_pixels / 20).max(1);
    let passed = leaked_bytes == 0
        && nan_count == 0
        && inf_count == 0
        && nb0 >= min_coverage
        && nb12 >= min_coverage
        && mean_abs_parallax_diff > 0.005
        && center_table_parallax_diff > 0.005
        && shifted_count > 0;

    Scene10ReverseIntaglioReport {
        scene_name: SCENE10_NAME.to_owned(),
        module_path,
        permutation_label,
        tilt_deg: INTAGLIO_TILT_DEG,
        plane_count,
        wgsl_bytes,
        spirv_words,
        msl_bytes,
        width,
        height,
        backend_kind,
        adapter_name,
        driver_key,
        compile_time_ms,
        render_time_ms,
        total_pixels,
        non_black_pixels_tilt0: nb0,
        non_black_pixels_tilt12: nb12,
        nan_pixel_count: nan_count,
        inf_pixel_count: inf_count,
        mean_luma_tilt0,
        mean_luma_tilt12,
        peak_hdr,
        mean_abs_parallax_diff,
        max_abs_parallax_diff: max_diff,
        shifted_pixel_count: shifted_count,
        shifted_pct,
        center_table_parallax_diff,
        leaked_bytes,
        digest,
        passed,
    }
}

fn render_intaglio_cpu_frame(
    width: u32,
    height: u32,
    planes: &[[f32; 4]],
    tilt_deg: f32,
) -> Vec<[f32; 4]> {
    let cam = camera_pos_for_tilt(tilt_deg);
    let spec = GemstoneOpticalPreset::Quartz.spec();
    let mandrels = [essex_mandrel()];
    let exposure = spec.recommended_exposure;
    let mut out = Vec::with_capacity((width as usize) * (height as usize));
    for y in 0..height {
        let v = (y as f32 + 0.5) / (height as f32);
        for x in 0..width {
            let u_c = (x as f32 + 0.5) / (width as f32);
            let px = (u_c - 0.5) * 1.5;
            let py = (0.5 - v) * 1.5;
            if px * px + py * py > 0.50 {
                out.push([0.0, 0.0, 0.0, 0.0]);
                continue;
            }
            let entry_pos = [px, 0.30, py];
            let view_dir = normalize3([
                entry_pos[0] - cam[0],
                entry_pos[1] - cam[1],
                entry_pos[2] - cam[2],
            ]);
            let entry_normal = normalize3([px * 0.28, 1.0, py * 0.28]);
            let entry_uv = [
                (px * 0.5 + 0.5).clamp(0.0, 1.0),
                (py * 0.5 + 0.5).clamp(0.0, 1.0),
            ];
            let params = CpuTraceParams {
                entry_pos,
                view_dir,
                entry_normal,
                planes,
                mandrels: &mandrels,
                b0: spec.cauchy_b0,
                b1: spec.cauchy_b1,
                ambient_ior: 1.0,
                absorption_rgb: spec.absorption_rgb,
                pleochroic_rgb: spec.pleochroic_rgb,
                pleochroic_strength: spec.pleochroic_strength,
                c_axis: spec.c_axis,
                path_scale: 1.0,
                sun_dir: [0.35, 0.85, 0.39],
                sun_intensity: 3.6,
                roughness: 0.12,
                max_bounces: 12,
                band_count: 6,
                use_schlick: false,
                enable_pleochroism: true,
                ldr_clamp: None,
            };
            let (rgb, _parallax_uv) = trace_spectral_intaglio_rgb(&params, entry_uv, true, true);
            out.push([rgb[0] * exposure, rgb[1] * exposure, rgb[2] * exposure, 1.0]);
        }
    }
    out
}

/// Pure-Rust deterministic CPU fallback for Scene 10 (headless CI without a GPU adapter).
pub fn execute_scene10_cpu_fallback(
    width: u32,
    height: u32,
) -> Result<Scene10ReverseIntaglioReport, OffscreenError> {
    let _ = validate_dimensions(width, height)?;
    let compile_start = Instant::now();
    let compiled = compile_gemstone_wesl(GemstonePermutation::EssexCrystalFull)
        .map_err(|err| OffscreenError::GpuExecution(format!("scene10 WESL compile: {err}")))?;
    let compile_time_ms = compile_start.elapsed().as_secs_f64() * 1000.0;

    let render_start = Instant::now();
    let geom = build_round_brilliant_geometry()?;
    let tex_bytes = u64::from(padded_bytes_per_row(width, 8)) * u64::from(height);
    let mut arena = allocate_gemstone_arena(
        width,
        height,
        geom.vertex_bytes.len() as u64,
        geom.index_bytes.len() as u64,
    )?;
    arena.begin_frame()?;
    let h_u0 = arena.alloc(GEMSTONE_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u1 = arena.alloc(GEMSTONE_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_vb = arena.alloc(
        geom.vertex_bytes.len() as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_ib = arena.alloc(geom.index_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_col = arena.alloc(tex_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r0 = arena.alloc(tex_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r1 = arena.alloc(tex_bytes, STAGING_ALIGNMENT_BYTES, true)?;

    let tilt0 = render_intaglio_cpu_frame(width, height, &geom.planes, 0.0);
    let tilt12 = render_intaglio_cpu_frame(width, height, &geom.planes, INTAGLIO_TILT_DEG);

    let mut digest_bytes = Vec::with_capacity(tilt0.len() * 32);
    for px in tilt0.iter().chain(&tilt12) {
        for c in px {
            digest_bytes.extend_from_slice(&c.to_bits().to_le_bytes());
        }
    }
    let digest = fnv1a_bytes(&digest_bytes);
    let leaked_bytes =
        finalize_arena_zero_leak(&mut arena, [h_r1, h_r0, h_col, h_ib, h_vb, h_u1, h_u0])?;
    let render_time_ms = render_start.elapsed().as_secs_f64() * 1000.0;

    Ok(audit_scene10_frames(
        &tilt0,
        &tilt12,
        width,
        height,
        geom.planes.len() as u32,
        ExecutionBackendKind::HeadlessCiFallback,
        "deterministic_cpu_reference".to_owned(),
        cpu_fallback_driver_key(),
        compiled.module_path,
        compiled.permutation.label().to_owned(),
        compiled.wgsl_source.len(),
        compiled.report.spirv_words,
        compiled.report.msl_out_bytes,
        compile_time_ms,
        render_time_ms,
        leaked_bytes,
        digest,
    ))
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_lines)]
pub(crate) fn execute_scene10_on_gpu(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    backend_kind: ExecutionBackendKind,
    adapter_name: &str,
    driver_key: &str,
    width: u32,
    height: u32,
) -> Result<Scene10ReverseIntaglioReport, OffscreenError> {
    use wgpu::util::DeviceExt;

    use crate::wesl_common::readback_unpadded_texture;

    let _ = validate_dimensions(width, height)?;
    let compile_start = Instant::now();
    let compiled = compile_gemstone_wesl(GemstonePermutation::EssexCrystalFull)
        .map_err(|err| OffscreenError::GpuExecution(format!("scene10 WESL compile: {err}")))?;
    let compile_time_ms = compile_start.elapsed().as_secs_f64() * 1000.0;

    let render_start = Instant::now();
    let geom = build_round_brilliant_geometry()?;
    let padded_row = padded_bytes_per_row(width, 8);
    let readback_bytes = u64::from(padded_row) * u64::from(height);
    let depth_bytes = u64::from(padded_bytes_per_row(width, 4)) * u64::from(height);

    let mut arena = allocate_gemstone_arena(
        width,
        height,
        geom.vertex_bytes.len() as u64,
        geom.index_bytes.len() as u64,
    )?;
    arena.begin_frame()?;
    let h_u0 = arena.alloc(GEMSTONE_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u1 = arena.alloc(GEMSTONE_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_vb = arena.alloc(
        geom.vertex_bytes.len() as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_ib = arena.alloc(geom.index_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_col = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_dep = arena.alloc(depth_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r0 = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r1 = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;

    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("scene10-bgl"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("scene10-pl"),
        bind_group_layouts: &[Some(&bgl)],
        immediate_size: 0,
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("scene10-essex-crystal-full"),
        source: wgpu::ShaderSource::Wgsl(compiled.wgsl_source.clone().into()),
    });
    let vertex_attributes = [
        wgpu::VertexAttribute {
            offset: 0,
            shader_location: 0,
            format: wgpu::VertexFormat::Float32x3,
        },
        wgpu::VertexAttribute {
            offset: 12,
            shader_location: 1,
            format: wgpu::VertexFormat::Float32x3,
        },
    ];
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("scene10-pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: GEMSTONE_VERTEX_STRIDE_BYTES as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &vertex_attributes,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba16Float,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });

    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene10-vb"),
        contents: &geom.vertex_bytes,
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene10-ib"),
        contents: &geom.index_bytes,
        usage: wgpu::BufferUsages::INDEX,
    });

    let cam0 = camera_pos_for_tilt(0.0);
    let cam12 = camera_pos_for_tilt(INTAGLIO_TILT_DEG);
    let vp0 = gem_view_proj(
        cam0,
        INTAGLIO_CAMERA_TARGET,
        [0.0, 0.0, -1.0],
        INTAGLIO_FOVY_DEG,
        width,
        height,
    );
    let vp12 = gem_view_proj(
        cam12,
        INTAGLIO_CAMERA_TARGET,
        [0.0, 0.0, -1.0],
        INTAGLIO_FOVY_DEG,
        width,
        height,
    );
    let u0 = build_intaglio_uniforms(&geom.planes, vp0, cam0)?;
    let u12 = build_intaglio_uniforms(&geom.planes, vp12, cam12)?;

    let ub0 = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene10-u-tilt0"),
        contents: &u0.to_le_bytes(),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let ub1 = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene10-u-tilt12"),
        contents: &u12.to_le_bytes(),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let bg0 = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene10-bg-tilt0"),
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: ub0.as_entire_binding(),
        }],
    });
    let bg1 = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene10-bg-tilt12"),
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: ub1.as_entire_binding(),
        }],
    });

    let color_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene10-hdr-rgba16f"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene10-depth-f32"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let rb0 = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene10-rb-tilt0"),
        size: readback_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let rb1 = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene10-rb-tilt12"),
        size: readback_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("scene10-encoder"),
    });
    for (bg, rb, label) in [
        (&bg0, &rb0, "scene10-pass-tilt0"),
        (&bg1, &rb1, "scene10-pass-tilt12"),
    ] {
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_vertex_buffer(0, vb.slice(..));
            pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_bind_group(0, bg, &[]);
            pass.draw_indexed(0..geom.index_count, 0, 0..1);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &color_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: rb,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }
    queue.submit(Some(encoder.finish()));

    let raw0 = readback_unpadded_texture(device, &rb0, width, height, 8)?;
    let raw1 = readback_unpadded_texture(device, &rb1, width, height, 8)?;

    let mut digest_bytes = Vec::with_capacity(raw0.len() * 2);
    digest_bytes.extend_from_slice(&raw0);
    digest_bytes.extend_from_slice(&raw1);
    let digest = fnv1a_bytes(&digest_bytes);

    let tilt0 = decode_rgba16f(&raw0);
    let tilt12 = decode_rgba16f(&raw1);

    drop(ub0);
    drop(ub1);
    drop(bg0);
    drop(bg1);
    drop(color_view);
    drop(depth_view);
    drop(color_tex);
    drop(depth_tex);
    drop(rb0);
    drop(rb1);

    let leaked_bytes = finalize_arena_zero_leak(
        &mut arena,
        [h_r1, h_r0, h_dep, h_col, h_ib, h_vb, h_u1, h_u0],
    )?;
    let render_time_ms = render_start.elapsed().as_secs_f64() * 1000.0;

    Ok(audit_scene10_frames(
        &tilt0,
        &tilt12,
        width,
        height,
        geom.planes.len() as u32,
        backend_kind,
        adapter_name.to_owned(),
        driver_key.to_owned(),
        compiled.module_path,
        compiled.permutation.label().to_owned(),
        compiled.wgsl_source.len(),
        compiled.report.spirv_words,
        compiled.report.msl_out_bytes,
        compile_time_ms,
        render_time_ms,
        leaked_bytes,
        digest,
    ))
}

/// Run Scene 10 on the best available live `wgpu 30.0.2` adapter (or headless CPU fallback).
pub fn run_scene10_reverse_intaglio_proof() -> Result<Scene10ReverseIntaglioReport, OffscreenError>
{
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(gpu) = crate::wesl_common::try_init_native_gpu() {
            return execute_scene10_on_gpu(
                &gpu.device,
                &gpu.queue,
                gpu.backend_kind,
                &gpu.adapter_name,
                &gpu.driver_key,
                CANONICAL_CAPTURE_SIZE,
                CANONICAL_CAPTURE_SIZE,
            );
        }
    }
    execute_scene10_cpu_fallback(CANONICAL_CAPTURE_SIZE, CANONICAL_CAPTURE_SIZE)
}
