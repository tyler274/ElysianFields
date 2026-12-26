//! Skinned meshlet assemblies with bounded bone palettes and conservative animation envelopes.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    VirtualGeometryError,
    cut::{FrustumPlane, is_cone_backfacing, is_sphere_in_frustum},
    dag::{BoundingSphere, MeshletDag, NormalCone},
};

/// Maximum number of bone influences allowed in a single cluster's skinning palette.
pub const MAX_BONES_PER_CLUSTER: usize = 32;

const FNV_OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01B3;

/// Conservative maximum displacement and scale bounds for a single skeletal bone.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoneEnvelope {
    /// Stable skeleton bone index.
    pub bone_index: u16,
    /// Upper bound on linear translation displacement across the clip (`>= 0`).
    pub max_displacement: f32,
    /// Upper bound on uniform bone scale factor (`>= 1.0`).
    pub max_scale: f32,
}

impl BoneEnvelope {
    /// Validate bone envelope bounds.
    pub fn validate(&self) -> Result<(), VirtualGeometryError> {
        if !self.max_displacement.is_finite() || !self.max_scale.is_finite() {
            return Err(VirtualGeometryError::NonFiniteValue("bone envelope"));
        }
        if self.max_displacement < 0.0 {
            return Err(VirtualGeometryError::InvalidInput(
                "bone max_displacement must be non-negative",
            ));
        }
        if self.max_scale < 1.0 {
            return Err(VirtualGeometryError::InvalidInput(
                "bone max_scale must be >= 1.0",
            ));
        }
        Ok(())
    }
}

/// Maximum weight contribution of one bone across a cluster's vertices.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClusterBoneWeight {
    /// Skeleton bone index.
    pub bone_index: u16,
    /// Conservative upper bound of this bone's vertex weight (`0.0..=1.0`).
    pub max_weight: f32,
}

/// Per-cluster skinning palette and expanded conservative culling envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkinnedClusterAssembly {
    /// Matching cluster ID inside the source [`MeshletDag`].
    pub cluster_id: u32,
    /// Deduplicated, sorted per-cluster bone-weight palette (`len <= MAX_BONES_PER_CLUSTER`).
    pub bone_palette: Vec<ClusterBoneWeight>,
    /// Bind-pose cluster bounding sphere.
    pub rest_bounds: BoundingSphere,
    /// Conservatively expanded animation-envelope bounding sphere.
    pub envelope_bounds: BoundingSphere,
    /// Normal cone widened by the maximum bone rotation angle.
    pub conservative_cone: NormalCone,
    /// Maximum rotation bound applied to `conservative_cone` in radians.
    pub max_rotation_rad: f32,
}

/// Collection of skinned cluster assemblies bound to a [`MeshletDag`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkinnedMeshletAssembly {
    /// Stable assembly asset name.
    pub name: String,
    /// Per-cluster assembly metadata ordered by `cluster_id`.
    pub clusters: Vec<SkinnedClusterAssembly>,
    /// Largest bone palette size observed across all clusters.
    pub max_bones_used: usize,
    /// Deterministic FNV-1a digest of palettes and expanded envelopes.
    pub digest: u64,
}

fn expand_normal_cone(cone: NormalCone, max_rotation_rad: f32) -> NormalCone {
    if !cone.is_cullable() {
        return NormalCone::uncullable();
    }
    let widened = cone.cutoff.clamp(0.0, 1.0).asin() + max_rotation_rad;
    if widened >= core::f32::consts::FRAC_PI_2 - 1.0e-3 {
        NormalCone {
            axis: cone.axis,
            cutoff: 1.0,
        }
    } else {
        NormalCone {
            axis: cone.axis,
            cutoff: widened.sin().clamp(0.0, 1.0),
        }
    }
}

fn compute_skinned_digest(clusters: &[SkinnedClusterAssembly]) -> u64 {
    let mut h = FNV_OFFSET_BASIS;
    for c in clusters {
        for b in c.cluster_id.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(FNV_PRIME);
        }
        for b in c.envelope_bounds.radius.to_bits().to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(FNV_PRIME);
        }
        for bw in &c.bone_palette {
            for b in bw.bone_index.to_le_bytes() {
                h ^= u64::from(b);
                h = h.wrapping_mul(FNV_PRIME);
            }
            for b in bw.max_weight.to_bits().to_le_bytes() {
                h ^= u64::from(b);
                h = h.wrapping_mul(FNV_PRIME);
            }
        }
    }
    h
}

impl SkinnedMeshletAssembly {
    /// Construct and validate a skinned meshlet assembly from a [`MeshletDag`].
    pub fn from_dag(
        name: impl Into<String>,
        dag: &MeshletDag,
        palettes: &[Vec<ClusterBoneWeight>],
        envelopes: &[BoneEnvelope],
        max_rotation_rad: f32,
    ) -> Result<Self, VirtualGeometryError> {
        let name = name.into();
        if name.is_empty() {
            return Err(VirtualGeometryError::InvalidInput(
                "skinned assembly name must be non-empty",
            ));
        }
        dag.validate_dag()?;
        if palettes.len() != dag.clusters.len() {
            return Err(VirtualGeometryError::InvalidInput(
                "palette count must equal dag cluster count",
            ));
        }
        if !max_rotation_rad.is_finite() || max_rotation_rad < 0.0 {
            return Err(VirtualGeometryError::InvalidInput(
                "max_rotation_rad must be finite and non-negative",
            ));
        }

        let mut env_map = std::collections::BTreeMap::new();
        for env in envelopes {
            env.validate()?;
            if env_map.insert(env.bone_index, *env).is_some() {
                return Err(VirtualGeometryError::InvalidInput(
                    "duplicate bone_index in bone envelopes",
                ));
            }
        }

        let mut clusters = Vec::with_capacity(dag.clusters.len());
        let mut max_bones_used = 0_usize;

        for (node, raw_palette) in dag.clusters.iter().zip(palettes.iter()) {
            if raw_palette.len() > MAX_BONES_PER_CLUSTER {
                return Err(VirtualGeometryError::BonePaletteExceeded {
                    cluster_id: node.id,
                    bone_count: raw_palette.len(),
                    limit: MAX_BONES_PER_CLUSTER,
                });
            }
            let mut seen = BTreeSet::new();
            let mut sorted_palette = raw_palette.clone();
            sorted_palette.sort_by_key(|bw| bw.bone_index);

            let mut disp_pad = 0.0_f32;
            let mut max_scale = 1.0_f32;
            for bw in &sorted_palette {
                if !bw.max_weight.is_finite() || !(0.0..=1.0).contains(&bw.max_weight) {
                    return Err(VirtualGeometryError::InvalidInput(
                        "cluster bone max_weight must be within 0.0..=1.0",
                    ));
                }
                if !seen.insert(bw.bone_index) {
                    return Err(VirtualGeometryError::InvalidInput(
                        "duplicate bone_index in cluster bone palette",
                    ));
                }
                let env = env_map
                    .get(&bw.bone_index)
                    .ok_or(VirtualGeometryError::InvalidInput(
                        "cluster references unknown bone_index",
                    ))?;
                disp_pad += bw.max_weight * env.max_displacement;
                max_scale = max_scale.max(env.max_scale);
            }

            max_bones_used = max_bones_used.max(sorted_palette.len());
            let scale_pad = node.bounds.radius * (max_scale - 1.0);
            let envelope_bounds = BoundingSphere {
                center: node.bounds.center,
                radius: node.bounds.radius + scale_pad + disp_pad,
            };
            envelope_bounds.validate()?;

            clusters.push(SkinnedClusterAssembly {
                cluster_id: node.id,
                bone_palette: sorted_palette,
                rest_bounds: node.bounds,
                envelope_bounds,
                conservative_cone: expand_normal_cone(node.normal_cone, max_rotation_rad),
                max_rotation_rad,
            });
        }

        let digest = compute_skinned_digest(&clusters);
        let assembly = Self {
            name,
            clusters,
            max_bones_used,
            digest,
        };
        assembly.validate()?;
        Ok(assembly)
    }

    /// Validate bone palette bounds and conservative sphere containment.
    pub fn validate(&self) -> Result<(), VirtualGeometryError> {
        for (idx, c) in self.clusters.iter().enumerate() {
            if c.cluster_id as usize != idx {
                return Err(VirtualGeometryError::InvalidInput(
                    "skinned cluster_id must match dense index",
                ));
            }
            if c.bone_palette.len() > MAX_BONES_PER_CLUSTER {
                return Err(VirtualGeometryError::BonePaletteExceeded {
                    cluster_id: c.cluster_id,
                    bone_count: c.bone_palette.len(),
                    limit: MAX_BONES_PER_CLUSTER,
                });
            }
            c.rest_bounds.validate()?;
            c.envelope_bounds.validate()?;
            c.conservative_cone.validate()?;
            if !c.envelope_bounds.contains_sphere(&c.rest_bounds, 1.0e-5) {
                return Err(VirtualGeometryError::InvalidInput(
                    "skinned envelope_bounds must enclose rest_bounds",
                ));
            }
        }
        Ok(())
    }

    /// Check whether every cluster's expanded animation envelope encloses its bind-pose sphere.
    #[must_use]
    pub fn all_envelopes_enclose_rest(&self) -> bool {
        self.clusters
            .iter()
            .all(|c| c.envelope_bounds.contains_sphere(&c.rest_bounds, 1.0e-5))
    }

    /// Conservative visibility test using the expanded animation envelope and widened normal cone.
    pub fn is_cluster_visible(
        &self,
        cluster_id: u32,
        cam_pos: [f32; 3],
        planes: &[FrustumPlane; 6],
    ) -> Result<bool, VirtualGeometryError> {
        let cluster =
            self.clusters
                .get(cluster_id as usize)
                .ok_or(VirtualGeometryError::InvalidInput(
                    "cluster_id out of bounds",
                ))?;
        if !is_sphere_in_frustum(planes, &cluster.envelope_bounds) {
            return Ok(false);
        }
        Ok(!is_cone_backfacing(
            cam_pos,
            &cluster.envelope_bounds,
            &cluster.conservative_cone,
        ))
    }
}
