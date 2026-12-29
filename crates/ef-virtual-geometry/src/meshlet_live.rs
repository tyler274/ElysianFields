//! Opt-in live Bevy `0.20.1` `MeshletPlugin` integration (`--features meshlet-live`).
//!
//! Bridges [`MeshletDag`], screen-space error budgets, and residency pool limits onto
//! upstream [`bevy::pbr::experimental::meshlet::MeshletPlugin`] and [`MeshletMesh3d`].

use bevy::asset::Handle;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::system::Commands;
use bevy::pbr::experimental::meshlet::{MeshletMesh, MeshletMesh3d, MeshletPlugin};
use bevy::prelude::{App, Plugin, Resource, Transform};
use bevy::render::RenderApp;
use bevy::render::renderer::RenderDevice;
use bevy::render::settings::WgpuFeatures;
use serde::{Deserialize, Serialize};

use crate::cut::DEFAULT_MAX_SSE_PX;
use crate::dag::MeshletDag;
use crate::pool::CLUSTER_PAGE_BYTES;
use crate::skinned::MAX_BONES_PER_CLUSTER;

/// Hard upper bound enforced by upstream `bevy_pbr::experimental::meshlet::MeshletPlugin`.
pub const UPSTREAM_MAX_CLUSTER_BUFFER_SLOTS: u32 = 1 << 25;

/// Default cluster slot reservation sized for tabletop + summon arena scenes (256 Ki slots = 1 MiB VRAM).
pub const DEFAULT_CLUSTER_BUFFER_SLOTS: u32 = 1 << 18;

/// VRAM cost per cluster buffer slot documented by upstream `MeshletPlugin` (4 bytes/slot).
pub const BYTES_PER_CLUSTER_SLOT: u64 = 4;

/// Configuration resource bridging `ef-virtual-geometry` budgets into [`MeshletPlugin`].
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshletLiveConfig {
    /// Pre-allocated GPU cluster buffer slots (clamped to `1..=2^25`).
    pub cluster_buffer_slots: u32,
    /// Target screen-space error threshold in pixels inherited from `ef_virtual_geometry`.
    pub max_sse_px: f32,
    /// Demand-paged cluster residency page size in bytes (`CLUSTER_PAGE_BYTES`).
    pub residency_page_bytes: u64,
    /// Maximum bones allowed per skinned cluster palette (`MAX_BONES_PER_CLUSTER`).
    pub max_bones_per_cluster: usize,
    /// Skip registering upstream `MeshletPlugin` and fall back to standard `Mesh3d` paths.
    pub force_standard_mesh_fallback: bool,
}

impl Default for MeshletLiveConfig {
    fn default() -> Self {
        Self {
            cluster_buffer_slots: DEFAULT_CLUSTER_BUFFER_SLOTS,
            max_sse_px: DEFAULT_MAX_SSE_PX,
            residency_page_bytes: CLUSTER_PAGE_BYTES,
            max_bones_per_cluster: MAX_BONES_PER_CLUSTER,
            force_standard_mesh_fallback: false,
        }
    }
}

/// GPU capability snapshot for upstream [`MeshletPlugin`].
#[derive(Resource, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeshletCapabilityReport {
    /// Whether the active `RenderDevice` supports every feature required by `MeshletPlugin`.
    pub meshlet_supported: bool,
    /// Whether upstream `MeshletPlugin` was registered into the Bevy `App`.
    pub meshlet_plugin_registered: bool,
    /// Missing `WgpuFeatures` preventing meshlet visibility-buffer rasterization.
    pub missing_wgpu_features: Vec<String>,
    /// Effective clamped cluster buffer slot count.
    pub cluster_buffer_slots: u32,
    /// Estimated VRAM footprint for the cluster buffer (`slots * 4` bytes).
    pub estimated_cluster_vram_bytes: u64,
    /// Whether callers should spawn standard `Mesh3d` fallback meshes instead.
    pub fallback_to_standard_mesh3d: bool,
}

/// Metadata tag attached alongside upstream [`MeshletMesh3d`] entities to bridge
/// `ef-virtual-geometry` LOD and far-field fallback budgets.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EfMeshletLodTag {
    /// Screen-space error threshold governing cut selection.
    pub max_sse_px: f32,
    /// Estimated cluster slot budget attributed to this mesh instance.
    pub budget_slot_hint: u32,
    /// Whether this entity falls back to voxel/`TTB-DVSM` proxies at far range.
    pub far_field_fallback: bool,
}

/// Returns the exact upstream [`WgpuFeatures`] required by [`MeshletPlugin`].
#[must_use]
pub fn required_meshlet_wgpu_features() -> WgpuFeatures {
    MeshletPlugin::required_wgpu_features()
}

/// Estimates cluster buffer VRAM consumption in bytes (`slots * 4`).
#[must_use]
pub const fn meshlet_vram_estimate_bytes(cluster_buffer_slots: u32) -> u64 {
    (cluster_buffer_slots as u64) * BYTES_PER_CLUSTER_SLOT
}

/// Computes a safe, clamped `cluster_buffer_slots` reservation for a [`MeshletDag`].
#[must_use]
pub fn cluster_buffer_slots_for_dag(dag: &MeshletDag, safety_multiplier: u32) -> u32 {
    let base =
        u32::try_from(dag.clusters.len().max(1)).unwrap_or(UPSTREAM_MAX_CLUSTER_BUFFER_SLOTS);
    base.saturating_mul(safety_multiplier.max(1))
        .clamp(1, UPSTREAM_MAX_CLUSTER_BUFFER_SLOTS)
}

/// Evaluates whether a [`WgpuFeatures`] bitset satisfies upstream [`MeshletPlugin`].
#[must_use]
pub fn inspect_meshlet_wgpu_support(
    available: WgpuFeatures,
    cluster_buffer_slots: u32,
    force_standard_mesh_fallback: bool,
) -> MeshletCapabilityReport {
    let clamped_slots = cluster_buffer_slots.clamp(1, UPSTREAM_MAX_CLUSTER_BUFFER_SLOTS);
    let required = required_meshlet_wgpu_features();
    let missing = required.difference(available);
    let meshlet_supported = missing.is_empty();
    let use_meshlet = meshlet_supported && !force_standard_mesh_fallback;
    let missing_wgpu_features = if missing.is_empty() {
        Vec::new()
    } else {
        missing
            .iter_names()
            .map(|(name, _)| name.to_owned())
            .collect()
    };

    MeshletCapabilityReport {
        meshlet_supported,
        meshlet_plugin_registered: use_meshlet,
        missing_wgpu_features,
        cluster_buffer_slots: clamped_slots,
        estimated_cluster_vram_bytes: meshlet_vram_estimate_bytes(clamped_slots),
        fallback_to_standard_mesh3d: !use_meshlet,
    }
}

/// Real Bevy `0.20.1` plugin registering upstream
/// [`bevy::pbr::experimental::meshlet::MeshletPlugin`] with clamped slot budgets and
/// capability reporting.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct EfVirtualGeometryMeshletPlugin {
    /// Bridged virtual-geometry and streaming budget configuration.
    pub config: MeshletLiveConfig,
}

impl EfVirtualGeometryMeshletPlugin {
    /// Construct a plugin sized directly for the given [`MeshletDag`] and multiplier.
    #[must_use]
    pub fn for_dag(dag: &MeshletDag, safety_multiplier: u32) -> Self {
        Self {
            config: MeshletLiveConfig {
                cluster_buffer_slots: cluster_buffer_slots_for_dag(dag, safety_multiplier),
                ..MeshletLiveConfig::default()
            },
        }
    }
}

impl Plugin for EfVirtualGeometryMeshletPlugin {
    fn build(&self, app: &mut App) {
        let clamped_slots = self
            .config
            .cluster_buffer_slots
            .clamp(1, UPSTREAM_MAX_CLUSTER_BUFFER_SLOTS);
        let mut config = self.config.clone();
        config.cluster_buffer_slots = clamped_slots;

        let register_upstream =
            !config.force_standard_mesh_fallback && app.get_sub_app(RenderApp).is_some();

        app.insert_resource(config)
            .insert_resource(MeshletCapabilityReport {
                meshlet_supported: false,
                meshlet_plugin_registered: register_upstream,
                missing_wgpu_features: Vec::new(),
                cluster_buffer_slots: clamped_slots,
                estimated_cluster_vram_bytes: meshlet_vram_estimate_bytes(clamped_slots),
                fallback_to_standard_mesh3d: !register_upstream,
            });

        if register_upstream {
            app.add_plugins(MeshletPlugin {
                cluster_buffer_slots: clamped_slots,
            });
        }
    }

    fn finish(&self, app: &mut App) {
        let clamped_slots = self
            .config
            .cluster_buffer_slots
            .clamp(1, UPSTREAM_MAX_CLUSTER_BUFFER_SLOTS);
        let report = match app
            .get_sub_app(RenderApp)
            .and_then(|sub| sub.world().get_resource::<RenderDevice>())
        {
            Some(render_device) => inspect_meshlet_wgpu_support(
                render_device.features(),
                clamped_slots,
                self.config.force_standard_mesh_fallback,
            ),
            None => MeshletCapabilityReport {
                meshlet_supported: false,
                meshlet_plugin_registered: false,
                missing_wgpu_features: vec!["RenderDeviceUnavailable".to_owned()],
                cluster_buffer_slots: clamped_slots,
                estimated_cluster_vram_bytes: meshlet_vram_estimate_bytes(clamped_slots),
                fallback_to_standard_mesh3d: true,
            },
        };
        app.insert_resource(report);
    }
}

/// Spawns an entity backed by upstream [`MeshletMesh3d`] along with an [`EfMeshletLodTag`]
/// carrying LOD SSE and far-field fallback budgets.
pub fn spawn_meshlet_mesh_3d(
    commands: &mut Commands,
    mesh: Handle<MeshletMesh>,
    transform: Transform,
    lod_tag: EfMeshletLodTag,
) -> Entity {
    commands
        .spawn((MeshletMesh3d(mesh), transform, lod_tag))
        .id()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dag::MeshInput;

    #[test]
    fn dag_slot_calculation_clamps_to_upstream_limit() {
        let mesh = MeshInput::build_procedural_grid(8, 8, 1.0, 0.5).expect("grid must build");
        let dag = MeshletDag::build("test_grid", &mesh).expect("dag must build");
        let slots = cluster_buffer_slots_for_dag(&dag, 4);
        assert!(slots >= 1);
        assert!(slots <= UPSTREAM_MAX_CLUSTER_BUFFER_SLOTS);
        assert_eq!(meshlet_vram_estimate_bytes(slots), u64::from(slots) * 4);
    }

    #[test]
    fn capability_check_reports_missing_features_and_fallback() {
        let missing = inspect_meshlet_wgpu_support(WgpuFeatures::empty(), 0, false);
        assert!(!missing.meshlet_supported);
        assert!(missing.fallback_to_standard_mesh3d);
        assert_eq!(missing.cluster_buffer_slots, 1);

        let ok = inspect_meshlet_wgpu_support(
            required_meshlet_wgpu_features(),
            UPSTREAM_MAX_CLUSTER_BUFFER_SLOTS.saturating_add(99),
            false,
        );
        assert!(ok.meshlet_supported);
        assert!(ok.meshlet_plugin_registered);
        assert!(!ok.fallback_to_standard_mesh3d);
        assert_eq!(ok.cluster_buffer_slots, UPSTREAM_MAX_CLUSTER_BUFFER_SLOTS);
    }

    #[test]
    fn headless_app_without_render_app_registers_fallback_cleanly() {
        let mut app = App::new();
        app.add_plugins(EfVirtualGeometryMeshletPlugin::default());
        app.finish();
        let report = app.world().resource::<MeshletCapabilityReport>();
        assert!(!report.meshlet_plugin_registered);
        assert!(report.fallback_to_standard_mesh3d);
    }
}
