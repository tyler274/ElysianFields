//! Consolidated deterministic showcase report bridging `ef-render-viewport-plan`,
//! `ef-neural-render-frontier`, `ef-virtual-geometry`, and `ef-asset-streaming`.

use ef_asset_streaming::{fnv1a_64, max_upload_bytes_for_target};
use ef_neural_render_frontier::{
    BakedFastWeightMlp, DvsmFastWeightConfig, MultiLayerReservoirSplatConfig,
    classify_reservoir_splat,
};
use ef_render_viewport_plan::{HosieryWeaveKind, PlatformRenderTarget, plan_viewport_render_graph};
use ef_virtual_geometry::{
    CLUSTER_PAGE_BYTES, CameraView, DEFAULT_MAX_SSE_PX, MeshInput, MeshletDag, select_lod_cut,
};
use serde::{Deserialize, Serialize};

use crate::backend::{
    BackendCapabilities, NegotiatedUpscaler, QualityPreset, UpscalerBackend,
    build_capability_matrix, negotiate_upscaler,
};
use crate::error::UpscalerError;
use crate::framegen::{
    FrameGenMode, FrameGenPlan, FrameGenRequest, default_latency_cap_ms, plan_frame_generation,
    validate_ui_bypass_strict,
};
use crate::jitter::{
    JitterSample, ReactiveMaskDirective, ReactiveMaskFlags, RestirUpscalerPolicy,
    build_reactive_mask_directive, generate_halton_jitter_sequence, resolve_restir_policy,
};

/// Consolidated deterministic showcase report emitted by [`run_upscaler_framegen_showcase`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpscalerFramegenReport {
    /// Desktop RTX negotiation (`DlssRayReconstruction`, `Quality`, 1920x1080).
    pub desktop_negotiation: NegotiatedUpscaler,
    /// Mobile hybrid negotiation (requests `Dlss`, fails closed to `Native`).
    pub mobile_negotiation: NegotiatedUpscaler,
    /// Browser WebGPU negotiation (requests `Fsr`, fails closed to `WasmTemporal`).
    pub webgpu_negotiation: NegotiatedUpscaler,
    /// Number of entries in the desktop capability negotiation matrix (all 7 backends).
    pub capability_matrix_count: usize,
    /// Phase cycle length for the desktop Halton `(2, 3)` jitter schedule.
    pub desktop_jitter_phases: u32,
    /// First Halton `(2, 3)` sample emitted for desktop frame 0.
    pub desktop_jitter_first: JitterSample,
    /// Showcase reactive mask directive for distant diamond fishnet hosiery.
    pub hosiery_reactive_mask: ReactiveMaskDirective,
    /// G32 Solari ReSTIR-off-by-default policy under DLSS-RR.
    pub dlss_rr_restir_policy: RestirUpscalerPolicy,
    /// Desktop RTX frame-generation pacing plan (`Interpolated2x`).
    pub desktop_framegen: FrameGenPlan,
    /// Mobile hybrid frame-generation pacing plan (fails closed to `Disabled`).
    pub mobile_framegen: FrameGenPlan,
    /// Browser WebGPU frame-generation pacing plan (fails closed to `Disabled`).
    pub webgpu_framegen: FrameGenPlan,
    /// Pass count from `ef-render-viewport-plan` desktop hardware RT render graph.
    pub viewport_pass_count_desktop: usize,
    /// Verified zero KV-cache footprint bridged from `ef-neural-render-frontier`.
    pub neural_dvsm_kv_cache_bytes: usize,
    /// Cluster page size bridged from `ef-virtual-geometry` (64 KiB).
    pub virtual_geometry_page_bytes: u64,
    /// Visible cluster count from deterministic virtual-geometry LOD cut.
    pub virtual_geometry_visible_clusters: usize,
    /// Per-frame streaming upload cap for desktop bridged from `ef-asset-streaming`.
    pub streaming_desktop_upload_bytes: u64,
    /// Per-frame streaming upload cap for mobile/WebGPU bridged from `ef-asset-streaming`.
    pub streaming_mobile_upload_bytes: u64,
    /// Whether all budget, UI-bypass, zero-KV-cache, and G32 Solari checks passed.
    pub all_budgets_ok: bool,
    /// Deterministic FNV-1a 64-bit digest summarizing the full report.
    pub report_digest: u64,
}

/// Run the deterministic end-to-end upscaler and frame-generation showcase.
#[must_use]
pub fn run_upscaler_framegen_showcase() -> UpscalerFramegenReport {
    let desktop_caps = BackendCapabilities::desktop_rtx();
    let mobile_caps = BackendCapabilities::mobile_hybrid();
    let webgpu_caps = BackendCapabilities::webgpu_wasm();

    let desktop_plan =
        plan_viewport_render_graph(PlatformRenderTarget::DesktopHardwareRt, 1920, 1080, 2);
    let mobile_plan =
        plan_viewport_render_graph(PlatformRenderTarget::MobileHybridRt, 1280, 720, 2);
    let webgpu_plan =
        plan_viewport_render_graph(PlatformRenderTarget::BrowserWebGpuPbr, 1280, 720, 1);

    let matrix =
        build_capability_matrix(&desktop_caps, 1920, 1080).expect("desktop matrix must succeed");

    let desktop_negotiation = negotiate_upscaler(
        UpscalerBackend::DlssRayReconstruction,
        QualityPreset::Quality,
        1920,
        1080,
        &desktop_caps,
    )
    .expect("desktop negotiation must succeed");
    let mobile_negotiation = negotiate_upscaler(
        UpscalerBackend::Dlss,
        QualityPreset::Balanced,
        1280,
        720,
        &mobile_caps,
    )
    .expect("mobile negotiation must fall back cleanly");
    let webgpu_negotiation = negotiate_upscaler(
        UpscalerBackend::Fsr,
        QualityPreset::Performance,
        1280,
        720,
        &webgpu_caps,
    )
    .expect("webgpu negotiation must fall back cleanly");

    let jitter_seq = generate_halton_jitter_sequence(
        desktop_negotiation.preset,
        desktop_negotiation.display_width,
        desktop_negotiation.display_height,
        desktop_negotiation.jitter_phase_count,
    )
    .expect("desktop jitter sequence must succeed");
    let desktop_jitter_first = jitter_seq.sample_for_frame(0);

    // Bridge ef-neural-render-frontier: reservoir layer classification + DVSM zero-KV check.
    let splat_cfg = MultiLayerReservoirSplatConfig::default();
    let splat_decision =
        classify_reservoir_splat(&splat_cfg, 2.0, 2.04, [0.0, 0.0, 1.0], [0.02, 0.0, 0.999])
            .expect("showcase reservoir classification must succeed");
    let dvsm = BakedFastWeightMlp::bake_deterministic(
        "upscaler_showcase_backdrop",
        DvsmFastWeightConfig::default(),
        0x5EED_0043,
    )
    .expect("showcase DVSM bake must succeed");
    let neural_dvsm_kv_cache_bytes = dvsm.kv_cache_bytes();

    // Bridge ef-virtual-geometry: deterministic LOD cut.
    let grid =
        MeshInput::build_procedural_grid(16, 16, 0.75, 1.0).expect("showcase grid must build");
    let dag = MeshletDag::build("upscaler_showcase_dag", &grid).expect("showcase DAG must build");
    let cut = select_lod_cut(&dag, &CameraView::default(), DEFAULT_MAX_SSE_PX)
        .expect("showcase LOD cut must succeed");
    let virtual_geometry_visible_clusters = cut.visible_cluster_ids.len();

    let hosiery_reactive_mask = build_reactive_mask_directive(
        Some(HosieryWeaveKind::DiamondFishnet),
        3.2,
        2,
        splat_decision.layer,
        splat_decision.disoccluded,
        ReactiveMaskFlags::CARD_FOIL_SPECULAR,
    )
    .expect("hosiery reactive mask must build");

    let dlss_rr_restir_policy = resolve_restir_policy(desktop_negotiation.selected, 12, false);

    let desktop_framegen = plan_frame_generation(
        &FrameGenRequest {
            requested_mode: FrameGenMode::Interpolated2x,
            upscaler: desktop_negotiation.selected,
            display_width: 1920,
            display_height: 1080,
            base_render_ms: desktop_plan.total_estimated_ms,
            upscale_ms: desktop_negotiation.estimated_overhead_ms,
            base_vram_mb: desktop_plan.total_vram_mb,
            upscaler_vram_mb: desktop_negotiation.vram_mb,
            max_latency_cap_ms: default_latency_cap_ms(PlatformRenderTarget::DesktopHardwareRt),
            queue_depth: 2,
        },
        &desktop_caps,
    )
    .expect("desktop framegen plan must succeed");

    let mobile_framegen = plan_frame_generation(
        &FrameGenRequest {
            requested_mode: FrameGenMode::Interpolated2x,
            upscaler: mobile_negotiation.selected,
            display_width: 1280,
            display_height: 720,
            base_render_ms: mobile_plan.total_estimated_ms,
            upscale_ms: mobile_negotiation.estimated_overhead_ms,
            base_vram_mb: mobile_plan.total_vram_mb,
            upscaler_vram_mb: mobile_negotiation.vram_mb,
            max_latency_cap_ms: default_latency_cap_ms(PlatformRenderTarget::MobileHybridRt),
            queue_depth: 2,
        },
        &mobile_caps,
    )
    .expect("mobile framegen plan must succeed");

    let webgpu_framegen = plan_frame_generation(
        &FrameGenRequest {
            requested_mode: FrameGenMode::Interpolated2x,
            upscaler: webgpu_negotiation.selected,
            display_width: 1280,
            display_height: 720,
            base_render_ms: webgpu_plan.total_estimated_ms,
            upscale_ms: webgpu_negotiation.estimated_overhead_ms,
            base_vram_mb: webgpu_plan.total_vram_mb,
            upscaler_vram_mb: webgpu_negotiation.vram_mb,
            max_latency_cap_ms: default_latency_cap_ms(PlatformRenderTarget::BrowserWebGpuPbr),
            queue_depth: 2,
        },
        &webgpu_caps,
    )
    .expect("webgpu framegen plan must succeed");

    let streaming_desktop_upload_bytes =
        max_upload_bytes_for_target(PlatformRenderTarget::DesktopHardwareRt);
    let streaming_mobile_upload_bytes =
        max_upload_bytes_for_target(PlatformRenderTarget::BrowserWebGpuPbr);

    let all_budgets_ok = desktop_framegen.vram_within_budget
        && desktop_framegen.latency_within_cap
        && mobile_framegen.vram_within_budget
        && mobile_framegen.latency_within_cap
        && webgpu_framegen.vram_within_budget
        && webgpu_framegen.latency_within_cap
        && validate_ui_bypass_strict(&desktop_framegen).is_ok()
        && validate_ui_bypass_strict(&mobile_framegen).is_ok()
        && validate_ui_bypass_strict(&webgpu_framegen).is_ok()
        && neural_dvsm_kv_cache_bytes == 0
        && !dlss_rr_restir_policy.restir_enabled;

    let report_digest = compute_digest(
        &desktop_negotiation,
        &mobile_negotiation,
        &webgpu_negotiation,
        &desktop_jitter_first,
        &hosiery_reactive_mask,
        &dlss_rr_restir_policy,
        &desktop_framegen,
        &mobile_framegen,
        &webgpu_framegen,
        virtual_geometry_visible_clusters,
        streaming_desktop_upload_bytes,
    );

    UpscalerFramegenReport {
        desktop_negotiation,
        mobile_negotiation,
        webgpu_negotiation,
        capability_matrix_count: matrix.len(),
        desktop_jitter_phases: jitter_seq.phase_count,
        desktop_jitter_first,
        hosiery_reactive_mask,
        dlss_rr_restir_policy,
        desktop_framegen,
        mobile_framegen,
        webgpu_framegen,
        viewport_pass_count_desktop: desktop_plan.passes.len(),
        neural_dvsm_kv_cache_bytes,
        virtual_geometry_page_bytes: CLUSTER_PAGE_BYTES,
        virtual_geometry_visible_clusters,
        streaming_desktop_upload_bytes,
        streaming_mobile_upload_bytes,
        all_budgets_ok,
        report_digest,
    }
}

/// Emit [`run_upscaler_framegen_showcase`] as deterministic pretty-printed JSON.
pub fn run_upscaler_framegen_showcase_json() -> Result<String, UpscalerError> {
    let report = run_upscaler_framegen_showcase();
    serde_json::to_string_pretty(&report)
        .map_err(|err| UpscalerError::Serialization(err.to_string()))
}

#[allow(clippy::too_many_arguments)]
fn compute_digest(
    desktop_neg: &NegotiatedUpscaler,
    mobile_neg: &NegotiatedUpscaler,
    webgpu_neg: &NegotiatedUpscaler,
    jitter: &JitterSample,
    reactive: &ReactiveMaskDirective,
    restir: &RestirUpscalerPolicy,
    desktop_fg: &FrameGenPlan,
    mobile_fg: &FrameGenPlan,
    webgpu_fg: &FrameGenPlan,
    visible_clusters: usize,
    upload_bytes: u64,
) -> u64 {
    let mut bytes = Vec::with_capacity(256);
    for neg in [desktop_neg, mobile_neg, webgpu_neg] {
        bytes.extend_from_slice(neg.selected.label().as_bytes());
        bytes.extend_from_slice(neg.preset.label().as_bytes());
        bytes.extend_from_slice(&neg.render_width.to_le_bytes());
        bytes.extend_from_slice(&neg.render_height.to_le_bytes());
        bytes.extend_from_slice(&neg.vram_mb.to_le_bytes());
    }
    bytes.extend_from_slice(&jitter.scaled_offset_px[0].to_bits().to_le_bytes());
    bytes.extend_from_slice(&jitter.scaled_offset_px[1].to_bits().to_le_bytes());
    bytes.extend_from_slice(&reactive.flags.bits().to_le_bytes());
    bytes.extend_from_slice(&reactive.reactive_weight.to_bits().to_le_bytes());
    bytes.extend_from_slice(&[u8::from(restir.restir_enabled)]);
    for fg in [desktop_fg, mobile_fg, webgpu_fg] {
        bytes.extend_from_slice(fg.active_mode.label().as_bytes());
        bytes.extend_from_slice(&fg.vram_used_mb.to_le_bytes());
        bytes.extend_from_slice(&fg.effective_output_fps.to_le_bytes());
    }
    bytes.extend_from_slice(&(visible_clusters as u64).to_le_bytes());
    bytes.extend_from_slice(&upload_bytes.to_le_bytes());
    fnv1a_64(&bytes)
}
