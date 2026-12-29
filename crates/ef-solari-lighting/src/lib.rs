#![forbid(unsafe_code)]
//! Upstream Bevy 0.20.1 Solari & `bevy_light` policy/contract layer with complementary
//! extensions for dual-TLAS lifecycle auditing, extended PSR routing, hierarchical
//! 2D environment-map CDF tables, and VRPT / MegaLights ray budgeting.

pub mod dlss5_neural_policy;
pub mod dual_tlas;
pub mod envmap_cdf;
#[cfg(feature = "solari-live")]
pub mod live;
pub mod planetary_presets;
pub mod policy;
pub mod psr_materials;
pub mod vrpt_clusters;

#[cfg(feature = "solari-live")]
pub use live::{
    ActivePlanetarySolariPreset, EfSolariLivePlugin, SolariCapabilityReport, SolariFallbackMode,
    SolariLiveConfig, SwitchPlanetarySolariPreset, apply_planetary_solari_preset_system,
    build_directional_light_from_preset, build_global_ambient_light_from_preset,
    build_solari_lighting_component, inspect_solari_wgpu_support, is_mesh_solari_raytracing_ready,
    prepare_solari_camera_components, required_solari_wgpu_features, spawn_raytracing_mesh_3d,
};

use ef_cloth_hair_sim::HosieryPreset;
use ef_render_viewport_plan::PlatformRenderTarget;
use ef_virtual_geometry::{
    BoneEnvelope, CameraView, ClusterBoneWeight, DEFAULT_MAX_SSE_PX, MeshInput, MeshletDag,
    SkinnedMeshletAssembly, select_lod_cut,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use dlss5_neural_policy::{
    MAX_EXPOSURE_EV_MILLI, MIN_EXPOSURE_EV_MILLI, SOLARI_DLSS5_KANI_HARNESS_COUNT,
    SOLARI_DLSS5_RESERVOIR_BYTES, SolariComputeCapability, SolariDlss5FallbackMode,
    SolariDlss5PolicyConfig, SolariDlss5PolicyError, resolve_solari_dlss5_mode,
    select_solari_fallback_mode_pure, validate_dlss5_policy_scalars_pure,
    validate_semantic_class_id, validate_solari_dlss5_policy,
};
pub use dual_tlas::{
    DualTlasArena, DualTlasBudgetAudit, TLAS_ALIGNMENT_BYTES, TlasFrameSlot,
    UPSTREAM_TLAS_INSTANCE_ENTRY_BYTES, UpstreamHookDescriptor, UpstreamSolariHookKind,
};
pub use envmap_cdf::{
    EnvMapCdf2D, EnvMapSample, PlanetaryArena, PlanetaryLightingPreset, planetary_lighting_preset,
};
pub use planetary_presets::{
    DestinationSolariPreset, ExposureContrastBounds, HosierySheenMode, PlanetaryDestination,
    SheenMaterialFlags, all_destination_solari_presets, apply_reduced_motion_calm_lock,
    destination_preset_to_bevy_lights, destination_solari_preset, destination_solari_preset_digest,
    route_destination_sheen_psr, validate_destination_solari_preset,
};
pub use policy::{
    DEFAULT_MANY_LIGHT_THRESHOLD, DEFAULT_PRIMARY_VERTEX_ROUGHNESS_MIN, DIELECTRIC_SPECULAR_FLOOR,
    SolariHookContract, SolariPolicyConfig, SolariRestirPolicy, SolariViewportMapping,
    UPSTREAM_UNIFIED_RESERVOIR_BYTES, map_viewport_plan_to_solari, policy_for_platform,
    primary_vertex_eligible_for_restir, specular_lobe_sampling_probability, validate_policy,
};
pub use psr_materials::{
    GuideBufferContract, PsrMaterialClass, PsrRoutingRule, RayRoutingAction, canonical_psr_catalog,
    route_dielectric_material, route_holographic_card_foil, route_hosiery_material,
    route_metal_material, validate_guide_buffer,
};
pub use vrpt_clusters::{
    VrptFrameBudget, VrptTileAllocation, VrptTileInput, allocate_vrpt_ray_budget,
    score_skinned_cluster_priorities,
};

/// Typed errors emitted by Solari policy checks, dual-TLAS audits, PSR routing,
/// CDF normalization, and VRPT ray budgeting.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SolariError {
    /// Spatial radius halving is forbidden to prevent denoiser correlation artifacts.
    #[error("allow_spatial_radius_halving is hard-banned in Solari 0.20 policy")]
    SpatialRadiusHalvingBanned,
    /// Lighting policy violated a tier or upstream contract invariant.
    #[error("invalid Solari policy: {0}")]
    InvalidPolicy(&'static str),
    /// A numeric parameter was non-finite or outside its valid physical range.
    #[error("parameter out of range or non-finite: {0}")]
    NonFiniteOrOutOfRange(&'static str),
    /// Requested TLAS instance count exceeded double-buffered arena capacity.
    #[error("TLAS capacity exceeded: requested {requested_instances} > max {max_instances}")]
    TlasCapacityExceeded {
        /// Requested instance count for the frame.
        requested_instances: u32,
        /// Configured per-frame maximum instance count.
        max_instances: u32,
    },
    /// Dual-TLAS shutdown observed unreleased bytes.
    #[error("dual-TLAS arena leaked {leaked_bytes} bytes on retire")]
    TlasLeakDetected {
        /// Unreleased byte total.
        leaked_bytes: u64,
    },
    /// Guide-buffer contract failed validation.
    #[error("invalid PSR guide buffer: {0}")]
    InvalidGuideBuffer(&'static str),
    /// Invalid input passed to the 2D environment-map CDF builder.
    #[error("invalid envmap CDF input: {0}")]
    InvalidCdfInput(&'static str),
    /// Built 2D CDF failed monotonicity or unit-sum normalization verification.
    #[error("envmap CDF normalization failed: {0}")]
    CdfNormalizationFailed(&'static str),
    /// Invalid VRPT ray-budget bounds or tile list.
    #[error("invalid VRPT ray budget: {0}")]
    InvalidVrptBudget(&'static str),
    /// Checked integer arithmetic prevented overflow.
    #[error("arithmetic overflow prevented: {0}")]
    ArithmeticOverflow(&'static str),
    /// Underlying bounded GPU arena error.
    #[error("gpu arena error: {0}")]
    Arena(#[from] ef_gpu_arena_verifier::ArenaError),
    /// Underlying virtual-geometry error.
    #[error("virtual geometry error: {0}")]
    VirtualGeometry(#[from] ef_virtual_geometry::VirtualGeometryError),
}

/// Consolidated deterministic summary emitted by [`run_solari_lighting_showcase`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolariLightingReport {
    /// Platform viewport-to-Solari policy mappings (Desktop, Mobile, WebGPU).
    pub viewport_mappings: Vec<SolariViewportMapping>,
    /// Final audit snapshot from the 60-frame dual-TLAS swap soak.
    pub dual_tlas_audit: DualTlasBudgetAudit,
    /// Total canonical PSR routing rules validated.
    pub psr_rule_count: usize,
    /// Subset of PSR rules derived directly from `ef_cloth_hair_sim::HosieryPreset`.
    pub hosiery_psr_rule_count: usize,
    /// Number of planetary arena 2D CDF tables verified.
    pub arena_cdfs_verified: usize,
    /// Exact normalized PDF sums observed for each planetary arena.
    pub arena_pdf_sums: Vec<(PlanetaryArena, f32)>,
    /// Conserved VRPT ray-budget allocation tied to visible skinned clusters.
    pub vrpt_budget: VrptFrameBudget,
    /// Whether every policy, TLAS, PSR, CDF, and VRPT invariant passed.
    pub all_invariants_ok: bool,
    /// Deterministic FNV-1a 64-bit digest over key report invariants.
    pub report_digest: u64,
}

fn compute_showcase_digest(
    mappings: &[SolariViewportMapping],
    dual_tlas: &DualTlasBudgetAudit,
    psr_rule_count: usize,
    arena_pdf_sums: &[(PlanetaryArena, f32)],
    vrpt: &VrptFrameBudget,
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3_u64);
        }
    };

    for m in mappings {
        mix(&mut hash, m.target.label().as_bytes());
        mix(&mut hash, m.policy.restir_policy.label().as_bytes());
        mix(&mut hash, &m.policy.unified_reservoir_bytes.to_le_bytes());
        mix(&mut hash, &[u8::from(m.policy.hooks.dual_tlas_enabled)]);
    }
    mix(&mut hash, &dual_tlas.arena_capacity_bytes.to_le_bytes());
    mix(&mut hash, &dual_tlas.total_live_bytes.to_le_bytes());
    mix(&mut hash, &(psr_rule_count as u64).to_le_bytes());
    for &(arena, sum) in arena_pdf_sums {
        mix(&mut hash, arena.label().as_bytes());
        mix(&mut hash, &sum.to_bits().to_le_bytes());
    }
    mix(&mut hash, &vrpt.total_allocated_rays.to_le_bytes());
    for alloc in &vrpt.allocations {
        mix(&mut hash, &alloc.tile_id.to_le_bytes());
        mix(&mut hash, &alloc.allocated_rays.to_le_bytes());
    }
    hash
}

/// Run a deterministic end-to-end showcase spanning all five Solari extension modules.
#[must_use]
pub fn run_solari_lighting_showcase() -> SolariLightingReport {
    let viewport_mappings = vec![
        map_viewport_plan_to_solari(
            PlatformRenderTarget::DesktopHardwareRt,
            1920,
            1080,
            2,
            true,
            24,
        )
        .expect("desktop solari mapping"),
        map_viewport_plan_to_solari(
            PlatformRenderTarget::MobileHybridRt,
            1280,
            720,
            2,
            false,
            20,
        )
        .expect("mobile solari mapping"),
        map_viewport_plan_to_solari(
            PlatformRenderTarget::BrowserWebGpuPbr,
            1280,
            720,
            1,
            false,
            8,
        )
        .expect("webgpu solari mapping"),
    ];

    let dual_tlas_audit = DualTlasArena::audit_soak(256, 60, 192).expect("dual-tlas soak");
    let psr_rules = canonical_psr_catalog().expect("canonical psr catalog");
    let psr_rule_count = psr_rules.len();
    let hosiery_psr_rule_count = psr_rules
        .iter()
        .filter(|rule| rule.source_hosiery_preset.is_some())
        .count();

    let mut arena_pdf_sums = Vec::with_capacity(PlanetaryArena::ALL.len());
    for arena in PlanetaryArena::ALL {
        let cdf = EnvMapCdf2D::build_for_arena(arena, 32, 16).expect("arena cdf");
        let sum = cdf.verify_normalization(1.0e-4).expect("cdf normalization");
        arena_pdf_sums.push((arena, sum));
    }
    let arena_cdfs_verified = arena_pdf_sums.len();

    let mesh = MeshInput::build_procedural_grid(16, 16, 0.75, 1.0).expect("mesh grid");
    let dag = MeshletDag::build("solari_hero_card", &mesh).expect("meshlet dag");
    let camera = CameraView::default();
    let cut = select_lod_cut(&dag, &camera, DEFAULT_MAX_SSE_PX).expect("lod cut");
    let envelopes = [BoneEnvelope {
        bone_index: 0,
        max_displacement: 0.2,
        max_scale: 1.05,
    }];
    let palettes: Vec<Vec<ClusterBoneWeight>> = dag
        .clusters
        .iter()
        .map(|_| {
            vec![ClusterBoneWeight {
                bone_index: 0,
                max_weight: 0.85,
            }]
        })
        .collect();
    let skinned =
        SkinnedMeshletAssembly::from_dag("solari_skinned", &dag, &palettes, &envelopes, 0.1)
            .expect("skinned assembly");
    let scores = score_skinned_cluster_priorities(&skinned, &camera).expect("cluster priorities");
    let max_priority = scores.iter().map(|&(_, s)| s).fold(0.0_f32, f32::max);

    let tiles = vec![
        VrptTileInput {
            tile_id: 0,
            variance: 0.02,
            silhouette_edge: false,
            material_class: PsrMaterialClass::Dielectric,
            cluster_light_count: 2,
            skinned_cluster_priority: 0.0,
        },
        VrptTileInput {
            tile_id: 1,
            variance: 0.45,
            silhouette_edge: true,
            material_class: PsrMaterialClass::HolographicCardFoil,
            cluster_light_count: 14,
            skinned_cluster_priority: max_priority,
        },
        VrptTileInput {
            tile_id: 2,
            variance: 0.62,
            silhouette_edge: true,
            material_class: PsrMaterialClass::RefractiveFishnetHosiery,
            cluster_light_count: 18,
            skinned_cluster_priority: max_priority * 0.9,
        },
        VrptTileInput {
            tile_id: 3,
            variance: 0.18,
            silhouette_edge: false,
            material_class: PsrMaterialClass::AlphaMaskedSheerHosiery,
            cluster_light_count: 8,
            skinned_cluster_priority: max_priority * 0.5,
        },
    ];
    let vrpt_budget =
        allocate_vrpt_ray_budget(&tiles, 1_024, 32, 512, cut.visible_cluster_ids.len())
            .expect("vrpt budget");

    let all_invariants_ok = viewport_mappings.iter().all(|m| m.viewport_budgets_ok)
        && dual_tlas_audit.swapped_cleanly
        && dual_tlas_audit.zero_leak_verified
        && dual_tlas_audit.conservation_verified
        && hosiery_psr_rule_count == HosieryPreset::ALL.len()
        && arena_cdfs_verified == PlanetaryArena::ALL.len()
        && vrpt_budget.exact_conservation_ok;

    let report_digest = compute_showcase_digest(
        &viewport_mappings,
        &dual_tlas_audit,
        psr_rule_count,
        &arena_pdf_sums,
        &vrpt_budget,
    );

    SolariLightingReport {
        viewport_mappings,
        dual_tlas_audit,
        psr_rule_count,
        hosiery_psr_rule_count,
        arena_cdfs_verified,
        arena_pdf_sums,
        vrpt_budget,
        all_invariants_ok,
        report_digest,
    }
}

#[cfg(test)]
mod tests {
    use bevy::light::light_consts;

    use super::*;

    #[test]
    fn desktop_policy_defaults_off_with_dlss_rr_45_and_opts_in_for_many_lights() {
        let default_desktop =
            policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, true, 16);
        assert_eq!(
            default_desktop.restir_policy,
            SolariRestirPolicy::OffWithDlssRr45
        );
        assert_eq!(default_desktop.unified_reservoir_bytes, 0);
        assert!(!default_desktop.allow_spatial_radius_halving);
        assert!(default_desktop.hooks.dual_tlas_enabled);
        assert!(default_desktop.hooks.gpu_setup_tlas_instances);
        assert!(default_desktop.hooks.atomic_sparse_buffer_vec);
        assert!(validate_policy(&default_desktop).is_ok());

        let many_lights = policy_for_platform(
            PlatformRenderTarget::DesktopHardwareRt,
            true,
            DEFAULT_MANY_LIGHT_THRESHOLD,
        );
        assert_eq!(many_lights.restir_policy, SolariRestirPolicy::UnifiedOptIn);
        assert_eq!(
            many_lights.unified_reservoir_bytes,
            UPSTREAM_UNIFIED_RESERVOIR_BYTES
        );
        assert!(validate_policy(&many_lights).is_ok());
    }

    #[test]
    fn non_dlss_desktop_and_webgpu_policy_selection_is_sound() {
        let fallback_desktop =
            policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, false, 4);
        assert_eq!(
            fallback_desktop.restir_policy,
            SolariRestirPolicy::UnifiedOptIn
        );
        assert!(validate_policy(&fallback_desktop).is_ok());

        let webgpu = policy_for_platform(PlatformRenderTarget::BrowserWebGpuPbr, false, 128);
        assert_eq!(
            webgpu.restir_policy,
            SolariRestirPolicy::DisabledMobileWebGpu
        );
        assert!(!webgpu.hooks.dual_tlas_enabled);
        assert!(validate_policy(&webgpu).is_ok());
    }

    #[test]
    fn policy_hard_bans_spatial_radius_halving_and_bad_reservoir_stride() {
        let mut halved = policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, false, 32);
        halved.allow_spatial_radius_halving = true;
        assert_eq!(
            validate_policy(&halved),
            Err(SolariError::SpatialRadiusHalvingBanned)
        );

        let mut bad_stride =
            policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, false, 32);
        bad_stride.unified_reservoir_bytes = 32;
        assert!(matches!(
            validate_policy(&bad_stride),
            Err(SolariError::InvalidPolicy(_))
        ));
    }

    #[test]
    fn policy_rejects_invalid_off_without_dlss_and_webgpu_dual_tlas() {
        let mut no_dlss = policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, true, 4);
        no_dlss.dlss_rr_45_active = false;
        assert!(matches!(
            validate_policy(&no_dlss),
            Err(SolariError::InvalidPolicy(_))
        ));

        let mut webgpu_tlas = policy_for_platform(PlatformRenderTarget::BrowserWebGpuPbr, false, 4);
        webgpu_tlas.hooks.dual_tlas_enabled = true;
        assert!(matches!(
            validate_policy(&webgpu_tlas),
            Err(SolariError::InvalidPolicy(_))
        ));
    }

    #[test]
    fn primary_vertex_roughness_gate_respects_policy_and_threshold() {
        let off = policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, true, 4);
        assert!(!primary_vertex_eligible_for_restir(0.5, &off).expect("eligible check"));

        let opt_in = policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, false, 4);
        assert!(!primary_vertex_eligible_for_restir(0.02, &opt_in).expect("too smooth"));
        assert!(primary_vertex_eligible_for_restir(0.15, &opt_in).expect("rough enough"));
        assert!(primary_vertex_eligible_for_restir(f32::NAN, &opt_in).is_err());
    }

    #[test]
    fn dielectric_specular_lobe_probability_matches_formula() {
        let smooth_weak = specular_lobe_sampling_probability(0.1, 0.9, 0.0).expect("smooth");
        assert!((smooth_weak - 0.5).abs() < 1.0e-6);

        let rough_weak = specular_lobe_sampling_probability(0.1, 0.9, 1.0).expect("rough");
        assert!((rough_weak - 0.1).abs() < 1.0e-6);

        let mid = specular_lobe_sampling_probability(0.2, 0.8, 0.5).expect("mid");
        let expected_mid = 0.5_f32.mul_add(0.5, 0.2 * 0.5);
        assert!((mid - expected_mid).abs() < 1.0e-6);

        let strong = specular_lobe_sampling_probability(0.8, 0.2, 0.0).expect("strong");
        assert!((strong - 0.8).abs() < 1.0e-6);

        let zero_zero = specular_lobe_sampling_probability(0.0, 0.0, 0.0).expect("zero");
        assert!((zero_zero - 0.5).abs() < 1.0e-6);
    }

    #[test]
    fn specular_lobe_probability_rejects_invalid_inputs() {
        assert!(specular_lobe_sampling_probability(-0.1, 0.5, 0.2).is_err());
        assert!(specular_lobe_sampling_probability(0.2, f32::INFINITY, 0.2).is_err());
        assert!(specular_lobe_sampling_probability(0.2, 0.5, 1.5).is_err());
        assert!(specular_lobe_sampling_probability(f32::NAN, 0.5, 0.2).is_err());
    }

    #[test]
    fn viewport_plan_mapping_wires_all_three_platforms() {
        let desktop = map_viewport_plan_to_solari(
            PlatformRenderTarget::DesktopHardwareRt,
            1920,
            1080,
            2,
            true,
            12,
        )
        .expect("desktop map");
        assert!(desktop.viewport_budgets_ok);
        assert!(desktop.has_path_trace_pass);
        assert!(desktop.has_reconstruction_pass);

        let mobile = map_viewport_plan_to_solari(
            PlatformRenderTarget::MobileHybridRt,
            1280,
            720,
            2,
            false,
            18,
        )
        .expect("mobile map");
        assert!(mobile.viewport_budgets_ok);
        assert_eq!(
            mobile.policy.restir_policy,
            SolariRestirPolicy::UnifiedOptIn
        );

        let webgpu = map_viewport_plan_to_solari(
            PlatformRenderTarget::BrowserWebGpuPbr,
            1280,
            720,
            1,
            false,
            4,
        )
        .expect("webgpu map");
        assert!(webgpu.viewport_budgets_ok);
        assert_eq!(
            webgpu.policy.restir_policy,
            SolariRestirPolicy::DisabledMobileWebGpu
        );
    }

    #[test]
    fn dual_tlas_arena_swaps_disjointly_and_retires_zero_leak() {
        let mut arena = DualTlasArena::new(64).expect("dual-tlas arena");
        assert_eq!(arena.capacity_bytes(), 64 * 64 * 2);

        let f0 = arena.swap_frame(32).expect("frame 0");
        assert_eq!(f0.current_bytes, 32 * 64);
        assert_eq!(f0.previous_bytes, 0);
        assert!(f0.swapped_cleanly && f0.zero_leak_verified && f0.conservation_verified);

        let f1 = arena.swap_frame(48).expect("frame 1");
        assert_eq!(f1.current_bytes, 48 * 64);
        assert_eq!(f1.previous_bytes, 32 * 64);
        assert!(f1.swapped_cleanly && f1.zero_leak_verified && f1.conservation_verified);
        assert_eq!(f1.hooks.len(), 3);
        assert_eq!(f1.hooks[0].pass_name, "setup_tlas_instances");

        let cur = arena.current_slot().expect("cur slot");
        let prev = arena.previous_slot().expect("prev slot");
        assert_ne!(cur.handle.byte_offset, prev.handle.byte_offset);

        arena.retire_all().expect("retire all");
        assert_eq!(arena.live_bytes(), 0);
    }

    #[test]
    fn dual_tlas_arena_handles_zero_instance_frames_and_rejects_overflow() {
        assert!(matches!(
            DualTlasArena::new(0),
            Err(SolariError::TlasCapacityExceeded { .. })
        ));

        let mut arena = DualTlasArena::new(32).expect("arena");
        let f0 = arena.swap_frame(16).expect("f0");
        assert_eq!(f0.current_bytes, 16 * 64);

        let f1 = arena.swap_frame(0).expect("f1 empty");
        assert_eq!(f1.current_bytes, 0);
        assert_eq!(f1.previous_bytes, 16 * 64);
        assert!(f1.conservation_verified && f1.zero_leak_verified);

        assert!(matches!(
            arena.swap_frame(33),
            Err(SolariError::TlasCapacityExceeded {
                requested_instances: 33,
                max_instances: 32,
            })
        ));
        arena.retire_all().expect("retire");
        assert_eq!(arena.live_bytes(), 0);
    }

    #[test]
    fn dual_tlas_soak_reports_zero_leak_and_high_water_within_cap() {
        let audit = DualTlasArena::audit_soak(128, 120, 96).expect("120-frame soak");
        assert!(audit.swapped_cleanly);
        assert!(audit.zero_leak_verified);
        assert!(audit.conservation_verified);
        assert!(audit.high_water_ratio_bps <= 10_000);
        assert_eq!(audit.frame_index, 119);
    }

    #[test]
    fn psr_routes_metal_dielectric_and_holographic_card_foil() {
        let metal_smooth = route_metal_material(0.12).expect("smooth metal");
        assert_eq!(metal_smooth.action, RayRoutingAction::PrimarySurfaceReplace);
        assert!(metal_smooth.allow_specular_psr);

        let metal_rough = route_metal_material(0.7).expect("rough metal");
        assert_eq!(metal_rough.action, RayRoutingAction::DirectShadeNoPsr);
        assert!(!metal_rough.allow_specular_psr);

        let dielectric = route_dielectric_material(0.18, 1.52).expect("dielectric");
        assert_eq!(dielectric.action, RayRoutingAction::DualLobeSplitPsr);
        assert!(dielectric.guide_buffer.regular_non_specular_motion_vectors);

        let foil = route_holographic_card_foil(0.1, 1.65, 420.0).expect("foil");
        assert_eq!(foil.material_class, PsrMaterialClass::HolographicCardFoil);
        assert!(foil.guide_buffer.thin_film_thickness_nm > 0.0);
        assert!(foil.vrpt_priority_weight > dielectric.vrpt_priority_weight);
    }

    #[test]
    fn psr_bridges_every_hosiery_preset_with_valid_guide_buffer() {
        let sheer =
            route_hosiery_material(HosieryPreset::Denier5UltraSheer, 0.85, 1.15).expect("sheer");
        assert_eq!(
            sheer.material_class,
            PsrMaterialClass::AlphaMaskedSheerHosiery
        );
        assert_eq!(sheer.action, RayRoutingAction::DualLobeSplitPsr);
        assert!(sheer.guide_buffer.transmission > 0.35);

        let opaque =
            route_hosiery_material(HosieryPreset::Denier80MatteTights, 0.6, 1.0).expect("opaque");
        assert_eq!(opaque.action, RayRoutingAction::AlphaCutoutAnyHit);

        let fishnet =
            route_hosiery_material(HosieryPreset::FishnetDiamondPresetFallback(), 0.7, 1.1)
                .expect("fishnet");
        assert_eq!(
            fishnet.material_class,
            PsrMaterialClass::RefractiveFishnetHosiery
        );
        assert_eq!(fishnet.action, RayRoutingAction::RefractiveContinue);
        assert!(fishnet.requires_any_hit_shader);
        assert!(fishnet.guide_buffer.normal_offset_strength > 0.0);

        let catalog = canonical_psr_catalog().expect("catalog");
        assert_eq!(catalog.len(), 3 + HosieryPreset::ALL.len());
    }

    trait FishnetPresetHelper {
        #[allow(non_snake_case)]
        fn FishnetDiamondPresetFallback() -> Self;
    }

    impl FishnetPresetHelper for HosieryPreset {
        fn FishnetDiamondPresetFallback() -> Self {
            Self::FishnetFine
        }
    }

    #[test]
    fn guide_buffer_validator_rejects_specular_motion_vectors_and_bad_ior() {
        let mut bad_mv = route_metal_material(0.2).expect("metal").guide_buffer;
        bad_mv.regular_non_specular_motion_vectors = false;
        assert!(matches!(
            validate_guide_buffer(&bad_mv),
            Err(SolariError::InvalidGuideBuffer(_))
        ));

        let mut bad_depth = route_metal_material(0.2).expect("metal").guide_buffer;
        bad_depth.has_depth = false;
        assert!(matches!(
            validate_guide_buffer(&bad_depth),
            Err(SolariError::InvalidGuideBuffer(_))
        ));

        let mut bad_ior = route_holographic_card_foil(0.1, 1.6, 320.0)
            .expect("foil")
            .guide_buffer;
        bad_ior.thin_film_ior = 0.8;
        assert!(matches!(
            validate_guide_buffer(&bad_ior),
            Err(SolariError::InvalidGuideBuffer(_))
        ));
    }

    #[test]
    fn planetary_presets_reuse_real_upstream_bevy_light_types() {
        for arena in PlanetaryArena::ALL {
            let preset = planetary_lighting_preset(arena);
            assert!(preset.atmosphere.outer_radius > preset.atmosphere.inner_radius);
            assert!(preset.environment_map.intensity > 0.0);
            assert!(preset.key_light.illuminance > 0.0);
            assert!(!preset.accent_points.is_empty());
            assert!(!preset.area_rects.is_empty());
            for rect in &preset.area_rects {
                assert!(rect.width > 0.0 && rect.height > 0.0);
            }
        }
        let jarilo = planetary_lighting_preset(PlanetaryArena::JariloVI);
        assert_eq!(
            jarilo.key_light.illuminance,
            light_consts::lux::FULL_DAYLIGHT
        );
    }

    #[test]
    fn envmap_cdf_normalizes_all_planetary_arenas_and_samples_deterministically() {
        for arena in PlanetaryArena::ALL {
            let cdf = EnvMapCdf2D::build_for_arena(arena, 32, 16).expect("build cdf");
            let sum = cdf.verify_normalization(1.0e-4).expect("verify norm");
            assert!((sum - 1.0).abs() < 1.0e-4);
            assert!(cdf.total_luminance.is_finite() && cdf.total_luminance > 0.0);

            let s1 = cdf.sample(0.37, 0.61).expect("sample 1");
            let s2 = cdf.sample(0.37, 0.61).expect("sample 2");
            assert_eq!(s1, s2);
            assert!(s1.pdf.is_finite() && s1.pdf > 0.0);
            let dir_len = (s1.direction[0] * s1.direction[0]
                + s1.direction[1] * s1.direction[1]
                + s1.direction[2] * s1.direction[2])
                .sqrt();
            assert!((dir_len - 1.0).abs() < 1.0e-4);
        }
    }

    #[test]
    fn envmap_cdf_rejects_bad_dimensions_nan_and_zero_energy() {
        let preset = planetary_lighting_preset(PlanetaryArena::HertaSpaceStation);
        assert!(matches!(
            EnvMapCdf2D::build_from_radiance(PlanetaryArena::HertaSpaceStation, 0, 4, &[], &preset),
            Err(SolariError::InvalidCdfInput(_))
        ));
        assert!(matches!(
            EnvMapCdf2D::build_from_radiance(
                PlanetaryArena::HertaSpaceStation,
                2,
                2,
                &[1.0, f32::NAN, 1.0, 1.0],
                &preset
            ),
            Err(SolariError::InvalidCdfInput(_))
        ));
        assert!(matches!(
            EnvMapCdf2D::build_from_radiance(
                PlanetaryArena::HertaSpaceStation,
                2,
                2,
                &[0.0, 0.0, 0.0, 0.0],
                &preset
            ),
            Err(SolariError::InvalidCdfInput(_))
        ));
    }

    #[test]
    fn envmap_cdf_handles_zero_luminance_rows_without_nan() {
        let preset = planetary_lighting_preset(PlanetaryArena::Penacony);
        let radiance = vec![0.0, 0.0, 0.0, 2.0, 4.0, 6.0, 0.0, 0.0, 0.0];
        let cdf =
            EnvMapCdf2D::build_from_radiance(PlanetaryArena::Penacony, 3, 3, &radiance, &preset)
                .expect("sparse radiance cdf");
        let sum = cdf.verify_normalization(1.0e-4).expect("norm");
        assert!((sum - 1.0).abs() < 1.0e-4);
        let s = cdf.sample(0.5, 0.5).expect("sample middle");
        assert_eq!(s.texel_y, 1);
        assert!(s.pdf > 0.0);
    }

    #[test]
    fn vrpt_conserves_exact_ray_budget_and_prioritizes_hero_tiles() {
        let tiles = vec![
            VrptTileInput {
                tile_id: 0,
                variance: 0.01,
                silhouette_edge: false,
                material_class: PsrMaterialClass::Dielectric,
                cluster_light_count: 1,
                skinned_cluster_priority: 0.0,
            },
            VrptTileInput {
                tile_id: 1,
                variance: 0.55,
                silhouette_edge: true,
                material_class: PsrMaterialClass::HolographicCardFoil,
                cluster_light_count: 20,
                skinned_cluster_priority: 1.5,
            },
            VrptTileInput {
                tile_id: 2,
                variance: 0.65,
                silhouette_edge: true,
                material_class: PsrMaterialClass::RefractiveFishnetHosiery,
                cluster_light_count: 40,
                skinned_cluster_priority: 1.2,
            },
        ];

        let budget = allocate_vrpt_ray_budget(&tiles, 777, 16, 512, 6).expect("vrpt");
        assert!(budget.exact_conservation_ok);
        assert_eq!(budget.total_allocated_rays, 777);
        assert!(budget.allocations[2].allocated_rays > budget.allocations[0].allocated_rays);
        assert!(budget.allocations[1].allocated_rays > budget.allocations[0].allocated_rays);
        assert_eq!(budget.allocations[2].mega_light_candidates, 32);
        assert!(budget.hero_to_smooth_ratio > 1.0);
    }

    #[test]
    fn vrpt_rejects_infeasible_budget_and_negative_variance() {
        let tiles = vec![VrptTileInput {
            tile_id: 0,
            variance: 0.2,
            silhouette_edge: false,
            material_class: PsrMaterialClass::Metal,
            cluster_light_count: 4,
            skinned_cluster_priority: 0.5,
        }];
        assert!(matches!(
            allocate_vrpt_ray_budget(&[], 100, 1, 100, 0),
            Err(SolariError::InvalidVrptBudget(_))
        ));
        assert!(matches!(
            allocate_vrpt_ray_budget(&tiles, 5, 10, 50, 0),
            Err(SolariError::InvalidVrptBudget(_))
        ));
        assert!(matches!(
            allocate_vrpt_ray_budget(&tiles, 100, 10, 50, 0),
            Err(SolariError::InvalidVrptBudget(_))
        ));

        let bad_tiles = vec![VrptTileInput {
            variance: -0.1,
            ..tiles[0].clone()
        }];
        assert!(allocate_vrpt_ray_budget(&bad_tiles, 20, 10, 50, 0).is_err());
    }

    #[test]
    fn vrpt_scores_visible_skinned_clusters_and_zeros_culled_ones() {
        let mesh = MeshInput::build_procedural_grid(12, 12, 0.5, 0.5).expect("grid");
        let dag = MeshletDag::build("vrpt_rig", &mesh).expect("dag");
        let envs = [BoneEnvelope {
            bone_index: 0,
            max_displacement: 0.1,
            max_scale: 1.0,
        }];
        let palettes: Vec<Vec<ClusterBoneWeight>> = dag
            .clusters
            .iter()
            .map(|_| {
                vec![ClusterBoneWeight {
                    bone_index: 0,
                    max_weight: 0.5,
                }]
            })
            .collect();
        let assembly = SkinnedMeshletAssembly::from_dag("vrpt_skin", &dag, &palettes, &envs, 0.1)
            .expect("assembly");

        let front_cam = CameraView {
            position: [0.0, 10.0, -18.0],
            forward: [0.0, -0.45, 0.893],
            ..CameraView::default()
        };
        let front_scores = score_skinned_cluster_priorities(&assembly, &front_cam).expect("front");
        assert!(front_scores.iter().any(|&(_, s)| s > 0.0));

        let away_cam = CameraView {
            position: [0.0, 10.0, -18.0],
            forward: [0.0, 0.0, -1.0],
            ..CameraView::default()
        };
        let away_scores = score_skinned_cluster_priorities(&assembly, &away_cam).expect("away");
        assert!(away_scores.iter().all(|&(_, s)| s == 0.0));
    }

    #[test]
    fn showcase_report_is_deterministic_all_green_and_serde_roundtrips() {
        let first = run_solari_lighting_showcase();
        let second = run_solari_lighting_showcase();
        assert_eq!(first, second);
        assert!(first.all_invariants_ok);
        assert_ne!(first.report_digest, 0);
        assert_eq!(first.viewport_mappings.len(), 3);
        assert_eq!(first.hosiery_psr_rule_count, 7);
        assert_eq!(first.arena_cdfs_verified, 4);
        assert!(first.vrpt_budget.exact_conservation_ok);

        let json = serde_json::to_string(&first).expect("serialize report");
        let decoded: SolariLightingReport =
            serde_json::from_str(&json).expect("deserialize report");
        assert_eq!(first, decoded);

        let cdf = EnvMapCdf2D::build_for_arena(PlanetaryArena::XianzhouLuofu, 16, 8).expect("cdf");
        let cdf_json = serde_json::to_string(&cdf).expect("serialize cdf");
        let cdf_decoded: EnvMapCdf2D = serde_json::from_str(&cdf_json).expect("deserialize cdf");
        assert_eq!(cdf, cdf_decoded);
    }

    #[test]
    fn diagnostics_labels_and_errors_are_ascii_safe() {
        for policy in [
            SolariRestirPolicy::OffWithDlssRr45,
            SolariRestirPolicy::UnifiedOptIn,
            SolariRestirPolicy::DisabledMobileWebGpu,
        ] {
            let label = policy.label();
            assert!(!label.is_empty() && label.is_ascii());
        }
        for arena in PlanetaryArena::ALL {
            let label = arena.label();
            assert!(!label.is_empty() && label.is_ascii());
        }
        for class in [
            PsrMaterialClass::Metal,
            PsrMaterialClass::Dielectric,
            PsrMaterialClass::HolographicCardFoil,
            PsrMaterialClass::AlphaMaskedSheerHosiery,
            PsrMaterialClass::RefractiveFishnetHosiery,
        ] {
            let label = class.label();
            assert!(!label.is_empty() && label.is_ascii());
        }
        for active in [false, true] {
            for hook in DualTlasArena::upstream_hooks(active) {
                assert!(!hook.pass_name.is_empty() && hook.pass_name.is_ascii());
            }
        }

        let errors = [
            SolariError::SpatialRadiusHalvingBanned,
            SolariError::InvalidPolicy("invalid policy"),
            SolariError::NonFiniteOrOutOfRange("roughness"),
            SolariError::TlasCapacityExceeded {
                requested_instances: 65,
                max_instances: 64,
            },
            SolariError::TlasLeakDetected { leaked_bytes: 128 },
            SolariError::InvalidGuideBuffer("missing depth"),
            SolariError::InvalidCdfInput("zero dims"),
            SolariError::CdfNormalizationFailed("sum mismatch"),
            SolariError::InvalidVrptBudget("empty tiles"),
            SolariError::ArithmeticOverflow("tlas bytes"),
        ];
        for err in errors {
            let msg = err.to_string();
            assert!(msg.is_ascii(), "non-ASCII SolariError message: {msg}");
        }
    }

    #[test]
    fn showcase_snapshot_preserves_dlss_rr_default_off_and_hosiery_psr_invariants() {
        let first = run_solari_lighting_showcase();
        let second = run_solari_lighting_showcase();
        let first_json = serde_json::to_string(&first).expect("serialize first showcase");
        let second_json = serde_json::to_string(&second).expect("serialize second showcase");
        assert_eq!(first_json, second_json);
        assert!(first_json.is_ascii());
        assert_eq!(first.report_digest, second.report_digest);

        let desktop = &first.viewport_mappings[0];
        assert_eq!(desktop.target, PlatformRenderTarget::DesktopHardwareRt);
        assert!(desktop.policy.dlss_rr_45_active);
        assert_eq!(
            desktop.policy.restir_policy,
            SolariRestirPolicy::OffWithDlssRr45
        );
        assert_eq!(desktop.policy.unified_reservoir_bytes, 0);
        assert!(!desktop.policy.allow_spatial_radius_halving);

        let catalog = canonical_psr_catalog().expect("canonical psr catalog");
        let catalog_json = serde_json::to_string(&catalog).expect("serialize psr catalog");
        assert!(catalog_json.is_ascii());
        for preset in HosieryPreset::ALL {
            let rule = catalog
                .iter()
                .find(|r| r.source_hosiery_preset == Some(preset))
                .expect("hosiery preset present in catalog");
            assert!(rule.requires_any_hit_shader);
            match preset {
                HosieryPreset::FishnetFine
                | HosieryPreset::FishnetWide
                | HosieryPreset::LaceGarterTrim => {
                    assert_eq!(
                        rule.material_class,
                        PsrMaterialClass::RefractiveFishnetHosiery
                    );
                    assert_eq!(rule.action, RayRoutingAction::RefractiveContinue);
                }
                _ => {
                    assert_eq!(
                        rule.material_class,
                        PsrMaterialClass::AlphaMaskedSheerHosiery
                    );
                }
            }
        }
    }
}
