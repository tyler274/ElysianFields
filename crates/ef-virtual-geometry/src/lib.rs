#![forbid(unsafe_code)]
//! Hierarchical meshlet DAG, screen-space error cut selection, skinned meshlet assemblies,
//! distance voxel / `TTB-DVSM` far-field fallback, and 64 KB demand-paged cluster residency pool.

pub mod cluster_lod_and_triangle_budget_bounds;
pub mod cut;
pub mod dag;
pub mod far_field;
#[cfg(feature = "meshlet-live")]
pub mod meshlet_live;
pub mod pool;
pub mod skinned;

pub use cluster_lod_and_triangle_budget_bounds::{
    CANONICAL_MAX_CLUSTER_TRIS, CANONICAL_MIN_CLUSTER_TRIS, DEFAULT_TRIANGLE_BUDGET,
    MAX_CLUSTERS_CAP, MAX_LOD_LEVEL, MAX_TRIANGLE_BUDGET, TriangleBudgetState,
    VIRTUAL_GEOM_BOUNDS_KANI_HARNESS_COUNT, VirtualGeomBoundsError,
    allocate_triangles_bounded_pure, checked_cluster_tris_pure, clamp_cluster_index_pure,
    clamp_lod_level_pure, is_lod_transition_monotonic_pure, validate_cluster_index,
    validate_cluster_index_pure,
};

#[cfg(feature = "meshlet-live")]
pub use meshlet_live::{
    BYTES_PER_CLUSTER_SLOT, DEFAULT_CLUSTER_BUFFER_SLOTS, EfMeshletLodTag,
    EfVirtualGeometryMeshletPlugin, MeshletCapabilityReport, MeshletLiveConfig,
    UPSTREAM_MAX_CLUSTER_BUFFER_SLOTS, cluster_buffer_slots_for_dag, inspect_meshlet_wgpu_support,
    meshlet_vram_estimate_bytes, required_meshlet_wgpu_features, spawn_meshlet_mesh_3d,
};

use ef_neural_render_frontier::{BakedFastWeightMlp, DvsmFastWeightConfig};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use cut::{
    CameraView, CutCullStats, DEFAULT_MAX_SSE_PX, FrustumPlane, LodCutResult, is_cone_backfacing,
    is_sphere_in_frustum, select_lod_cut,
};
pub use dag::{
    BoundingSphere, ClusterNode, MAX_CLUSTER_TRIS, MAX_DAG_LEVELS, MIN_CLUSTER_TRIS, MeshInput,
    MeshletDag, NormalCone,
};
pub use far_field::{
    DvsmFallbackDescriptor, FarFieldClusterAssignment, FarFieldMode, FarFieldPlan,
    FarFieldThreshold, VoxelProxyDescriptor, build_far_field_plan,
};
pub use pool::{
    CLUSTER_PAGE_BYTES, ClusterPageHandle, ClusterResidencyPool, PoolStats, ResidentPageEntry,
};
pub use skinned::{
    BoneEnvelope, ClusterBoneWeight, MAX_BONES_PER_CLUSTER, SkinnedClusterAssembly,
    SkinnedMeshletAssembly,
};

/// Typed errors emitted by virtual-geometry builders, cut selectors, and residency pools.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum VirtualGeometryError {
    /// Caller supplied an invalid configuration or geometry parameter.
    #[error("invalid virtual geometry input: {0}")]
    InvalidInput(&'static str),
    /// Floating-point input contained `NaN` or infinity.
    #[error("non-finite virtual geometry value: {0}")]
    NonFiniteValue(&'static str),
    /// Hierarchical meshlet DAG violated a structural, error, or bounds invariant.
    #[error("meshlet DAG invariant violated: {0}")]
    DagInvariant(&'static str),
    /// A skinned cluster exceeded the maximum per-cluster bone palette size.
    #[error("cluster {cluster_id} exceeded bone palette limit ({bone_count} > {limit})")]
    BonePaletteExceeded {
        /// Offending cluster identifier.
        cluster_id: u32,
        /// Observed bone count.
        bone_count: usize,
        /// Maximum permitted bones per cluster.
        limit: usize,
    },
    /// Far-field `TTB-DVSM` bridge rejected a non-zero KV-cache footprint.
    #[error("far-field TTB-DVSM requires zero KV cache (observed {observed_bytes} bytes)")]
    KvCacheForbidden {
        /// Observed non-zero KV-cache bytes.
        observed_bytes: usize,
    },
    /// Checked page offset arithmetic exceeded the backing 64 KB residency pool.
    #[error("cluster residency pool offset overflow or out-of-bounds access")]
    PoolOffsetOverflow,
    /// Demand-paged cluster pool internal invariant violation.
    #[error("cluster residency pool invariant violated: {0}")]
    PoolInvariant(&'static str),
    /// Underlying arena verifier error.
    #[error("gpu arena error: {0}")]
    Arena(#[from] ef_gpu_arena_verifier::ArenaError),
    /// Underlying neural frontier error.
    #[error("neural frontier error: {0}")]
    Frontier(#[from] ef_neural_render_frontier::FrontierError),
}

/// Consolidated deterministic report emitted by [`run_virtual_geometry_showcase`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VirtualGeometryReport {
    /// Total clusters in the showcase DAG.
    pub dag_cluster_count: usize,
    /// Number of DAG LOD levels built.
    pub dag_level_count: u32,
    /// Total LOD 0 leaf triangles.
    pub leaf_triangle_count: u64,
    /// Deterministic FNV-1a digest of the showcase DAG.
    pub dag_digest: u64,
    /// Selected uncut cluster count across the monotonic LOD cut.
    pub uncut_cluster_count: usize,
    /// Visible cluster count after frustum and backface normal-cone culling.
    pub visible_cluster_count: usize,
    /// Maximum screen-space error observed among selected clusters.
    pub max_selected_sse_px: f32,
    /// Largest bone palette size across skinned cluster assemblies.
    pub skinned_max_bones_used: usize,
    /// Whether every skinned envelope encloses its bind-pose bounding sphere.
    pub skinned_envelopes_sound: bool,
    /// Far-field meshlet/voxel/`TTB-DVSM` assignment counts.
    pub far_field_meshlet_count: usize,
    /// Clusters routed to quantized voxel proxies.
    pub far_field_voxel_count: usize,
    /// Clusters routed to zero-KV-cache `TTB-DVSM` evaluations.
    pub far_field_dvsm_count: usize,
    /// Verified KV-cache footprint across far-field evaluations (must be `0`).
    pub far_field_kv_cache_bytes: usize,
    /// Residency pool statistics after streaming showcase clusters.
    pub pool_stats: PoolStats,
}

/// Execute a deterministic end-to-end showcase spanning DAG build, LOD cut, skinning,
/// far-field `TTB-DVSM` fallback, and 64 KB cluster residency pooling.
#[must_use]
pub fn run_virtual_geometry_showcase() -> VirtualGeometryReport {
    let mesh = MeshInput::build_procedural_grid(32, 32, 0.75, 1.5)
        .expect("showcase procedural grid must build");
    let dag = MeshletDag::build("showcase_terrain", &mesh).expect("showcase DAG must build");

    let camera = CameraView::default();
    let cut =
        select_lod_cut(&dag, &camera, DEFAULT_MAX_SSE_PX).expect("showcase LOD cut must succeed");

    let bone_envelopes = [
        BoneEnvelope {
            bone_index: 0,
            max_displacement: 0.25,
            max_scale: 1.05,
        },
        BoneEnvelope {
            bone_index: 1,
            max_displacement: 0.15,
            max_scale: 1.02,
        },
    ];
    let palettes: Vec<Vec<ClusterBoneWeight>> = dag
        .clusters
        .iter()
        .map(|c| {
            vec![
                ClusterBoneWeight {
                    bone_index: 0,
                    max_weight: 0.65,
                },
                ClusterBoneWeight {
                    bone_index: 1,
                    max_weight: if c.id.is_multiple_of(2) { 0.35 } else { 0.20 },
                },
            ]
        })
        .collect();
    let skinned = SkinnedMeshletAssembly::from_dag(
        "showcase_skinned_assembly",
        &dag,
        &palettes,
        &bone_envelopes,
        0.12,
    )
    .expect("showcase skinned assembly must validate");

    let dvsm_mlp = BakedFastWeightMlp::bake_deterministic(
        "showcase_far_field_backdrop",
        DvsmFastWeightConfig::default(),
        0x5EED_0031,
    )
    .expect("showcase DVSM MLP must bake cleanly");
    let far_threshold = FarFieldThreshold {
        voxel_distance: 20.0,
        dvsm_distance: 40.0,
        voxel_sse_px: 0.75,
        dvsm_sse_px: 0.35,
        voxel_cell_size: 2.0,
    };
    let far_plan = build_far_field_plan(
        &dag,
        &camera,
        &cut.visible_cluster_ids,
        &far_threshold,
        &dvsm_mlp,
    )
    .expect("showcase far-field plan must build");

    let mut pool = ClusterResidencyPool::new(8).expect("showcase residency pool must init");
    pool.begin_frame().expect("begin frame");
    for &cid in &cut.visible_cluster_ids {
        let payload = (dag.clusters[cid as usize].triangle_count as u64) * 192;
        pool.request_cluster(cid, payload.min(CLUSTER_PAGE_BYTES))
            .expect("cluster page request must succeed");
    }
    pool.end_frame().expect("end frame");

    VirtualGeometryReport {
        dag_cluster_count: dag.clusters.len(),
        dag_level_count: dag.level_count,
        leaf_triangle_count: dag.leaf_triangle_count(),
        dag_digest: dag.digest,
        uncut_cluster_count: cut.uncut_cluster_ids.len(),
        visible_cluster_count: cut.visible_cluster_ids.len(),
        max_selected_sse_px: cut.max_selected_sse_px,
        skinned_max_bones_used: skinned.max_bones_used,
        skinned_envelopes_sound: skinned.all_envelopes_enclose_rest(),
        far_field_meshlet_count: far_plan.meshlet_count,
        far_field_voxel_count: far_plan.voxel_count,
        far_field_dvsm_count: far_plan.dvsm_count,
        far_field_kv_cache_bytes: far_plan.kv_cache_bytes,
        pool_stats: pool.stats(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn small_dag(cols: usize, rows: usize) -> MeshletDag {
        let mesh =
            MeshInput::build_procedural_grid(cols, rows, 1.0, 1.0).expect("grid build succeeds");
        MeshletDag::build("test_grid", &mesh).expect("dag build succeeds")
    }

    #[test]
    fn dag_enforces_64_to_128_triangle_clusters_and_monotonic_error() {
        let dag = small_dag(24, 24);
        assert!(dag.level_count >= 2);
        assert_eq!(dag.leaf_triangle_count(), 24 * 24 * 2);
        for c in &dag.clusters {
            assert!(!c.is_tail_cluster);
            assert!(
                (MIN_CLUSTER_TRIS..=MAX_CLUSTER_TRIS).contains(&(c.triangle_count as usize)),
                "cluster {} tri count {} outside 64..=128",
                c.id,
                c.triangle_count
            );
            for &child_id in &c.child_ids {
                assert!(c.error >= dag.clusters[child_id as usize].error);
                assert!(
                    c.bounds
                        .contains_sphere(&dag.clusters[child_id as usize].bounds, 1.0e-3)
                );
            }
        }
        assert!(dag.validate_dag().is_ok());
    }

    #[test]
    fn dag_allows_explicit_tail_cluster_only_for_sub_64_leaf_mesh() {
        let mesh = MeshInput::build_procedural_grid(4, 4, 1.0, 0.2).expect("small grid");
        assert_eq!(mesh.indices.len(), 32);
        let dag = MeshletDag::build("tiny_mesh", &mesh).expect("tiny dag builds");
        assert_eq!(dag.clusters.len(), 1);
        assert!(dag.clusters[0].is_tail_cluster);
        assert_eq!(dag.clusters[0].triangle_count, 32);
        assert!(dag.validate_dag().is_ok());

        // Reject tail flag on a non-leaf cluster.
        let mut bad = small_dag(16, 16);
        let root_id = bad.root_ids[0] as usize;
        bad.clusters[root_id].is_tail_cluster = true;
        bad.clusters[root_id].triangle_count = 16;
        assert!(bad.validate_dag().is_err());
    }

    #[test]
    fn dag_validator_detects_non_monotonic_parent_error() {
        let mut dag = small_dag(16, 16);
        let root_id = dag.root_ids[0] as usize;
        let child_id = dag.clusters[root_id].child_ids[0] as usize;
        dag.clusters[child_id].error = dag.clusters[root_id].error + 1.0;
        assert!(matches!(
            dag.validate_dag(),
            Err(VirtualGeometryError::DagInvariant(_))
        ));
    }

    #[test]
    fn dag_build_rejects_empty_and_non_finite_meshes() {
        assert!(
            MeshletDag::build(
                "empty",
                &MeshInput {
                    vertices: Vec::new(),
                    indices: Vec::new(),
                },
            )
            .is_err()
        );
        let mut mesh = MeshInput::build_procedural_grid(6, 6, 1.0, 0.1).expect("grid");
        mesh.vertices[0][1] = f32::NAN;
        assert!(MeshletDag::build("nan_mesh", &mesh).is_err());
    }

    #[test]
    fn lod_cut_is_mutually_exclusive_gap_free_and_respects_sse() {
        let dag = small_dag(32, 32);
        let camera = CameraView {
            position: [0.0, 18.0, -36.0],
            forward: [0.0, -0.45, 0.893],
            ..CameraView::default()
        };
        let cut = select_lod_cut(&dag, &camera, DEFAULT_MAX_SSE_PX).expect("cut succeeds");
        assert!(!cut.uncut_cluster_ids.is_empty());
        assert!(cut.max_selected_sse_px <= DEFAULT_MAX_SSE_PX + 1.0e-5);

        let cut_set: BTreeSet<u32> = cut.uncut_cluster_ids.iter().copied().collect();
        assert_eq!(cut_set.len(), cut.uncut_cluster_ids.len());

        // Every leaf-to-root path must intersect the uncut cluster set in EXACTLY one node.
        for &leaf in &dag.leaf_ids {
            let mut hits = 0_usize;
            let mut cur = leaf;
            loop {
                if cut_set.contains(&cur) {
                    hits += 1;
                }
                if let Some(&p) = dag.clusters[cur as usize].parent_ids.first() {
                    cur = p;
                } else {
                    break;
                }
            }
            assert_eq!(hits, 1, "leaf {leaf} path hit cut {hits} times");
        }
    }

    #[test]
    fn lod_cut_is_deterministic_and_tighter_sse_refines_coarser_cut() {
        let dag = small_dag(32, 32);
        let cam = CameraView {
            position: [0.0, 25.0, -45.0],
            forward: [0.0, -0.48, 0.877],
            ..CameraView::default()
        };
        let a = select_lod_cut(&dag, &cam, 1.0).expect("cut a");
        let b = select_lod_cut(&dag, &cam, 1.0).expect("cut b");
        assert_eq!(a, b);

        let coarse = select_lod_cut(&dag, &cam, 1000.0).expect("coarse cut");
        let fine = select_lod_cut(&dag, &cam, 0.05).expect("fine cut");
        assert_eq!(coarse.uncut_cluster_ids.len(), dag.root_ids.len());
        assert!(fine.uncut_cluster_ids.len() >= coarse.uncut_cluster_ids.len());
    }

    #[test]
    fn lod_cut_frustum_culls_behind_camera_and_backface_cone_culls_facing_away() {
        let dag = small_dag(24, 24);
        let facing_away_cam = CameraView {
            position: [0.0, 12.0, -30.0],
            forward: [0.0, 0.0, -1.0],
            ..CameraView::default()
        };
        let behind = select_lod_cut(&dag, &facing_away_cam, 1.0).expect("behind cut");
        assert_eq!(behind.visible_cluster_ids.len(), 0);
        assert_eq!(behind.stats.culled_frustum, behind.uncut_cluster_ids.len());

        let sphere = BoundingSphere {
            center: [0.0, 0.0, 20.0],
            radius: 1.0,
        };
        let away_cone = NormalCone {
            axis: [0.0, 0.0, 1.0],
            cutoff: 0.1,
        };
        let toward_cone = NormalCone {
            axis: [0.0, 0.0, -1.0],
            cutoff: 0.1,
        };
        assert!(is_cone_backfacing([0.0, 0.0, 0.0], &sphere, &away_cone));
        assert!(!is_cone_backfacing([0.0, 0.0, 0.0], &sphere, &toward_cone));
        assert!(!is_cone_backfacing(
            [0.0, 0.0, 0.0],
            &sphere,
            &NormalCone::uncullable()
        ));
    }

    #[test]
    fn lod_cut_rejects_invalid_camera_and_sse() {
        let dag = small_dag(16, 16);
        let bad_cam = CameraView {
            fov_y_radians: 0.0,
            ..CameraView::default()
        };
        assert!(select_lod_cut(&dag, &bad_cam, 1.0).is_err());

        let ok_cam = CameraView::default();
        assert!(select_lod_cut(&dag, &ok_cam, 0.0).is_err());
        assert!(select_lod_cut(&dag, &ok_cam, f32::NAN).is_err());
    }

    #[test]
    fn skinned_assembly_expands_envelope_and_enforces_palette_limit() {
        let dag = small_dag(16, 16);
        let envs = vec![
            BoneEnvelope {
                bone_index: 0,
                max_displacement: 0.5,
                max_scale: 1.2,
            },
            BoneEnvelope {
                bone_index: 1,
                max_displacement: 0.3,
                max_scale: 1.0,
            },
        ];
        let palettes: Vec<Vec<ClusterBoneWeight>> = (0..dag.clusters.len())
            .map(|_| {
                vec![
                    ClusterBoneWeight {
                        bone_index: 1,
                        max_weight: 0.4,
                    },
                    ClusterBoneWeight {
                        bone_index: 0,
                        max_weight: 0.6,
                    },
                ]
            })
            .collect();
        let assembly = SkinnedMeshletAssembly::from_dag("hero_rig", &dag, &palettes, &envs, 0.25)
            .expect("skinned assembly builds");
        assert_eq!(assembly.max_bones_used, 2);
        assert!(assembly.all_envelopes_enclose_rest());
        assert!(
            assembly.clusters[0].envelope_bounds.radius > assembly.clusters[0].rest_bounds.radius
        );
        // Sorted deterministically by bone_index.
        assert_eq!(assembly.clusters[0].bone_palette[0].bone_index, 0);

        let cam = CameraView {
            position: [0.0, 20.0, -25.0],
            forward: [0.0, -0.5, 0.866],
            ..CameraView::default()
        };
        let planes = cam.frustum_planes().expect("planes");
        assert!(
            assembly
                .is_cluster_visible(0, cam.position, &planes)
                .expect("vis")
        );

        // Over MAX_BONES_PER_CLUSTER must fail.
        let many_envs: Vec<BoneEnvelope> = (0..=(MAX_BONES_PER_CLUSTER as u16))
            .map(|i| BoneEnvelope {
                bone_index: i,
                max_displacement: 0.1,
                max_scale: 1.0,
            })
            .collect();
        let mut over_palettes = palettes;
        over_palettes[0] = many_envs
            .iter()
            .map(|e| ClusterBoneWeight {
                bone_index: e.bone_index,
                max_weight: 0.01,
            })
            .collect();
        assert!(matches!(
            SkinnedMeshletAssembly::from_dag("over_rig", &dag, &over_palettes, &many_envs, 0.1),
            Err(VirtualGeometryError::BonePaletteExceeded { .. })
        ));
    }

    #[test]
    fn skinned_assembly_rejects_duplicate_and_unknown_bones() {
        let dag = small_dag(12, 12);
        let envs = [BoneEnvelope {
            bone_index: 7,
            max_displacement: 0.1,
            max_scale: 1.0,
        }];
        let dup_palettes = vec![
            vec![
                ClusterBoneWeight {
                    bone_index: 7,
                    max_weight: 0.5,
                },
                ClusterBoneWeight {
                    bone_index: 7,
                    max_weight: 0.5,
                },
            ];
            dag.clusters.len()
        ];
        assert!(SkinnedMeshletAssembly::from_dag("dup", &dag, &dup_palettes, &envs, 0.0).is_err());

        let unknown_palettes = vec![
            vec![ClusterBoneWeight {
                bone_index: 99,
                max_weight: 0.5,
            }];
            dag.clusters.len()
        ];
        assert!(
            SkinnedMeshletAssembly::from_dag("unk", &dag, &unknown_palettes, &envs, 0.0).is_err()
        );
    }

    #[test]
    fn far_field_switches_between_meshlet_voxel_and_zero_kv_dvsm() {
        let dag = small_dag(16, 16);
        let mlp = BakedFastWeightMlp::bake_deterministic(
            "distant_citadel",
            DvsmFastWeightConfig::default(),
            42,
        )
        .expect("bake dvsm");
        let threshold = FarFieldThreshold {
            voxel_distance: 20.0,
            dvsm_distance: 100.0,
            voxel_sse_px: 0.5,
            dvsm_sse_px: 0.2,
            voxel_cell_size: 2.0,
        };
        let ids = [dag.leaf_ids[0]];

        let near_cam = CameraView {
            position: [
                dag.clusters[ids[0] as usize].bounds.center[0],
                dag.clusters[ids[0] as usize].bounds.center[1] + 5.0,
                dag.clusters[ids[0] as usize].bounds.center[2],
            ],
            forward: [0.0, -1.0, 0.0],
            up: [0.0, 0.0, 1.0],
            ..CameraView::default()
        };
        let near_plan =
            build_far_field_plan(&dag, &near_cam, &ids, &threshold, &mlp).expect("near plan");
        assert_eq!(near_plan.meshlet_count, 1);
        assert_eq!(near_plan.assignments[0].mode, FarFieldMode::GeometryMeshlet);

        let mid_cam = CameraView {
            position: [0.0, 50.0, 0.0],
            forward: [0.0, -1.0, 0.0],
            up: [0.0, 0.0, 1.0],
            ..CameraView::default()
        };
        let mid_plan =
            build_far_field_plan(&dag, &mid_cam, &ids, &threshold, &mlp).expect("mid plan");
        assert_eq!(mid_plan.voxel_count, 1);
        assert_eq!(mid_plan.assignments[0].mode, FarFieldMode::VoxelProxy);
        assert!(mid_plan.assignments[0].voxel_proxy.is_some());

        let far_cam = CameraView {
            position: [0.0, 250.0, 0.0],
            forward: [0.0, -1.0, 0.0],
            up: [0.0, 0.0, 1.0],
            ..CameraView::default()
        };
        let far_plan =
            build_far_field_plan(&dag, &far_cam, &ids, &threshold, &mlp).expect("far plan");
        assert_eq!(far_plan.dvsm_count, 1);
        assert_eq!(far_plan.kv_cache_bytes, 0);
        let desc = far_plan.assignments[0]
            .dvsm_eval
            .as_ref()
            .expect("dvsm desc");
        assert_eq!(desc.kv_cache_bytes, 0);
        assert!(desc.flops_per_ray > 0);
    }

    #[test]
    fn far_field_rejects_invalid_thresholds_and_nonzero_kv_cache() {
        let dag = small_dag(12, 12);
        let cam = CameraView::default();
        let mlp =
            BakedFastWeightMlp::bake_deterministic("bad_kv", DvsmFastWeightConfig::default(), 7)
                .expect("bake dvsm");
        let bad_threshold = FarFieldThreshold {
            voxel_distance: 200.0,
            dvsm_distance: 100.0,
            ..FarFieldThreshold::default()
        };
        assert!(build_far_field_plan(&dag, &cam, &dag.root_ids, &bad_threshold, &mlp).is_err());

        let mut tampered = mlp;
        tampered.config.kv_cache_bytes = 64;
        assert!(matches!(
            build_far_field_plan(
                &dag,
                &cam,
                &dag.root_ids,
                &FarFieldThreshold::default(),
                &tampered
            ),
            Err(VirtualGeometryError::KvCacheForbidden { observed_bytes: 64 })
        ));
    }

    #[test]
    fn cluster_pool_pages_64kb_aligned_and_evicts_lru_deterministically() {
        let mut pool = ClusterResidencyPool::new(2).expect("pool of 2 pages");
        pool.begin_frame().expect("begin 0");
        let p10 = pool.request_cluster(10, 4096).expect("load 10");
        let p20 = pool.request_cluster(20, 8192).expect("load 20");
        assert_eq!(p10.byte_offset % CLUSTER_PAGE_BYTES, 0);
        assert_eq!(p20.byte_offset % CLUSTER_PAGE_BYTES, 0);
        assert_ne!(p10.byte_offset, p20.byte_offset);
        pool.end_frame().expect("end 0");

        // Touch cluster 10 in frame 1 so cluster 20 becomes LRU.
        pool.begin_frame().expect("begin 1");
        let hit10 = pool.request_cluster(10, 4096).expect("hit 10");
        assert_eq!(hit10.page_index, p10.page_index);
        let p30 = pool.request_cluster(30, 1024).expect("load 30 evicts 20");
        assert_eq!(p30.page_index, p20.page_index);
        pool.end_frame().expect("end 1");

        let stats = pool.stats();
        assert_eq!(stats.resident_pages, 2);
        assert_eq!(stats.hits, 1);
        assert_eq!(stats.misses, 3);
        assert_eq!(stats.evictions, 1);
        assert_eq!(stats.live_bytes, 2 * CLUSTER_PAGE_BYTES);
        assert_eq!(stats.total_bytes, 2 * CLUSTER_PAGE_BYTES);
        assert!(stats.conservation_ok);
    }

    #[test]
    fn cluster_pool_rejects_oversized_zero_and_oob_slice_ranges() {
        let mut pool = ClusterResidencyPool::new(2).expect("pool");
        assert!(ClusterResidencyPool::new(0).is_err());
        assert!(pool.request_cluster(1, 0).is_err());
        assert!(pool.request_cluster(1, CLUSTER_PAGE_BYTES + 1).is_err());

        let h = pool.request_cluster(1, 1024).expect("load 1");
        assert_eq!(
            pool.checked_slice_range(1, 128, 256).expect("in-bounds"),
            (h.byte_offset + 128, h.byte_offset + 384)
        );
        assert!(matches!(
            pool.checked_slice_range(1, 900, 256),
            Err(VirtualGeometryError::PoolOffsetOverflow)
        ));
        assert!(matches!(
            pool.checked_slice_range(1, u64::MAX, 4),
            Err(VirtualGeometryError::PoolOffsetOverflow)
        ));
        assert!(pool.evict_cluster(1).expect("evict 1"));
        assert!(!pool.evict_cluster(1).expect("evict missing"));
        assert_eq!(pool.stats().live_bytes, 0);
        assert!(pool.check_invariants().is_ok());
    }

    #[test]
    fn bounding_sphere_enclosing_helpers_preserve_containment() {
        let a = BoundingSphere {
            center: [0.0, 0.0, 0.0],
            radius: 2.0,
        };
        let b = BoundingSphere {
            center: [5.0, 0.0, 0.0],
            radius: 1.5,
        };
        let merged = BoundingSphere::enclosing_pair(a, b);
        assert!(merged.contains_sphere(&a, 1.0e-5));
        assert!(merged.contains_sphere(&b, 1.0e-5));
    }

    #[test]
    fn showcase_report_is_deterministic_and_serde_roundtrips() {
        let first = run_virtual_geometry_showcase();
        let second = run_virtual_geometry_showcase();
        assert_eq!(first, second);
        assert_ne!(first.dag_digest, 0);
        assert!(first.dag_cluster_count > 1);
        assert!(first.dag_level_count >= 2);
        assert_eq!(first.leaf_triangle_count, 32 * 32 * 2);
        assert!(first.skinned_envelopes_sound);
        assert_eq!(first.far_field_kv_cache_bytes, 0);
        assert_eq!(
            first.far_field_meshlet_count
                + first.far_field_voxel_count
                + first.far_field_dvsm_count,
            first.visible_cluster_count
        );
        assert!(first.pool_stats.conservation_ok);

        let json = serde_json::to_string(&first).expect("serialize showcase");
        let decoded: VirtualGeometryReport =
            serde_json::from_str(&json).expect("deserialize showcase");
        assert_eq!(first, decoded);
    }

    #[test]
    fn dag_and_pool_serde_roundtrip() {
        let dag = small_dag(16, 16);
        let dag_json = serde_json::to_string(&dag).expect("ser dag");
        let dag_rt: MeshletDag = serde_json::from_str(&dag_json).expect("de dag");
        assert_eq!(dag, dag_rt);
        assert!(dag_rt.validate_dag().is_ok());

        let mut pool = ClusterResidencyPool::new(4).expect("pool");
        pool.request_cluster(42, 2048).expect("load 42");
        let pool_json = serde_json::to_string(&pool).expect("ser pool");
        let pool_rt: ClusterResidencyPool = serde_json::from_str(&pool_json).expect("de pool");
        assert_eq!(pool, pool_rt);
        assert!(pool_rt.check_invariants().is_ok());
    }

    #[test]
    fn diagnostics_errors_and_report_json_are_ascii_safe() {
        let errors = [
            VirtualGeometryError::InvalidInput("grid dimensions must be non-zero"),
            VirtualGeometryError::NonFiniteValue("bounding sphere"),
            VirtualGeometryError::DagInvariant("level_count out of bounds"),
            VirtualGeometryError::BonePaletteExceeded {
                cluster_id: 3,
                bone_count: 40,
                limit: MAX_BONES_PER_CLUSTER,
            },
            VirtualGeometryError::KvCacheForbidden { observed_bytes: 64 },
            VirtualGeometryError::PoolOffsetOverflow,
            VirtualGeometryError::PoolInvariant("bijection violated"),
        ];
        for err in errors {
            let msg = err.to_string();
            assert!(
                msg.is_ascii(),
                "non-ASCII VirtualGeometryError message: {msg}"
            );
        }

        let dag = small_dag(16, 16);
        assert!(dag.name.is_ascii());
        let mlp = BakedFastWeightMlp::bake_deterministic(
            "ascii_backdrop",
            DvsmFastWeightConfig::default(),
            0xA5C1_1001,
        )
        .expect("bake dvsm");
        assert!(mlp.scene_id.is_ascii());
    }

    #[test]
    fn showcase_snapshot_json_and_digests_are_byte_deterministic() {
        let first = run_virtual_geometry_showcase();
        let second = run_virtual_geometry_showcase();
        let first_json = serde_json::to_string(&first).expect("serialize first report");
        let second_json = serde_json::to_string(&second).expect("serialize second report");
        assert_eq!(first_json, second_json);
        assert!(first_json.is_ascii());
        assert_eq!(first.dag_digest, second.dag_digest);
        assert_ne!(first.dag_digest, 0);
        assert_eq!(first.far_field_kv_cache_bytes, 0);
        assert!(first.skinned_envelopes_sound);
        assert!(first.pool_stats.conservation_ok);

        let dag = small_dag(24, 24);
        let cam = CameraView::default();
        let cut_a = select_lod_cut(&dag, &cam, DEFAULT_MAX_SSE_PX).expect("cut a");
        let cut_b = select_lod_cut(&dag, &cam, DEFAULT_MAX_SSE_PX).expect("cut b");
        assert_eq!(cut_a.cut_digest, cut_b.cut_digest);
        assert_eq!(
            serde_json::to_string(&cut_a).expect("ser cut a"),
            serde_json::to_string(&cut_b).expect("ser cut b")
        );
    }
}
