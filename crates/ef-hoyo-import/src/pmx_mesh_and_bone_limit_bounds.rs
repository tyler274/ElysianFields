#![forbid(unsafe_code)]
//! Deterministic PMX vertex/index/triangle cap validation, bone-index range and
//! acyclic parent checking, and material texture-slot bounds.
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use serde::{Deserialize, Serialize};

/// Maximum permitted vertex count in a validated PMX mesh.
pub const MAX_PMX_VERTICES: u32 = 1_000_000;

/// Maximum permitted index count in a validated PMX mesh.
pub const MAX_PMX_INDICES: u32 = 3_000_000;

/// Maximum permitted triangle count in a validated PMX mesh.
pub const MAX_PMX_TRIANGLES: u32 = 1_000_000;

/// Maximum permitted bone count in a validated PMX skeleton.
pub const MAX_PMX_BONES: u32 = 4_096;

/// Maximum permitted texture table size in a validated PMX model.
pub const MAX_PMX_TEXTURES: u32 = 512;

/// Maximum permitted material table size in a validated PMX model.
pub const MAX_PMX_MATERIALS: u32 = 512;

/// Deterministic error returned when PMX mesh, bone, or texture bounds are violated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PmxLimitBoundError {
    /// Vertex count was zero or exceeded [`MAX_PMX_VERTICES`].
    InvalidVertexCount { vertex_count: u32 },
    /// Index count was zero, not a multiple of 3, or exceeded [`MAX_PMX_INDICES`].
    InvalidIndexCount { index_count: u32 },
    /// Triangle count exceeded [`MAX_PMX_TRIANGLES`].
    TriangleCapExceeded { triangle_count: u32 },
    /// Vertex index fell outside `0..vertex_count`.
    VertexIndexOutOfRange { index: u32, vertex_count: u32 },
    /// Bone count exceeded [`MAX_PMX_BONES`].
    BoneCapExceeded { bone_count: u32 },
    /// Bone index or parent index fell outside `0..bone_count`.
    BoneIndexOutOfRange { index: u32, bone_count: u32 },
    /// Bone declared itself as its own parent.
    BoneSelfParent { bone_index: u32 },
    /// Bone parent chain contained a cycle.
    BoneParentCycle { bone_index: u32 },
    /// Texture table size exceeded [`MAX_PMX_TEXTURES`].
    TextureCapExceeded { texture_count: u32 },
    /// Material table size exceeded [`MAX_PMX_MATERIALS`].
    MaterialCapExceeded { material_count: u32 },
    /// Material referenced a texture slot outside `0..texture_count`.
    TextureSlotOutOfRange { slot: u32, texture_count: u32 },
}

/// Validates PMX vertex, index, and triangle counts, returning the exact triangle count.
pub const fn validate_pmx_mesh_counts_pure(
    vertex_count: u32,
    index_count: u32,
) -> Result<u32, PmxLimitBoundError> {
    if vertex_count == 0 || vertex_count > MAX_PMX_VERTICES {
        return Err(PmxLimitBoundError::InvalidVertexCount { vertex_count });
    }
    if index_count == 0 || index_count > MAX_PMX_INDICES || !index_count.is_multiple_of(3) {
        return Err(PmxLimitBoundError::InvalidIndexCount { index_count });
    }
    let triangle_count = index_count / 3;
    if triangle_count > MAX_PMX_TRIANGLES {
        return Err(PmxLimitBoundError::TriangleCapExceeded { triangle_count });
    }
    Ok(triangle_count)
}

/// Validates that a single triangle vertex index falls within `0..vertex_count`.
pub const fn validate_triangle_index_pure(
    index: u32,
    vertex_count: u32,
) -> Result<u32, PmxLimitBoundError> {
    if vertex_count == 0 || vertex_count > MAX_PMX_VERTICES {
        return Err(PmxLimitBoundError::InvalidVertexCount { vertex_count });
    }
    if index >= vertex_count {
        return Err(PmxLimitBoundError::VertexIndexOutOfRange {
            index,
            vertex_count,
        });
    }
    Ok(index)
}

/// Validates that `bone_index` and optional `parent_index` fall inside `0..bone_count`
/// and that a bone never references itself as its parent.
pub const fn validate_bone_parent_index_pure(
    bone_index: u32,
    parent_index: Option<u32>,
    bone_count: u32,
) -> Result<(), PmxLimitBoundError> {
    if bone_count > MAX_PMX_BONES {
        return Err(PmxLimitBoundError::BoneCapExceeded { bone_count });
    }
    if bone_index >= bone_count {
        return Err(PmxLimitBoundError::BoneIndexOutOfRange {
            index: bone_index,
            bone_count,
        });
    }
    if let Some(parent) = parent_index {
        if parent >= bone_count {
            return Err(PmxLimitBoundError::BoneIndexOutOfRange {
                index: parent,
                bone_count,
            });
        }
        if parent == bone_index {
            return Err(PmxLimitBoundError::BoneSelfParent { bone_index });
        }
    }
    Ok(())
}

/// Validates bone count, parent index ranges, and acyclicity iteratively in `O(n)` time.
pub fn validate_bone_hierarchy_acyclic_pure(
    parents: &[Option<u32>],
) -> Result<u32, PmxLimitBoundError> {
    let Ok(bone_count) = u32::try_from(parents.len()) else {
        return Err(PmxLimitBoundError::BoneCapExceeded {
            bone_count: u32::MAX,
        });
    };
    if bone_count > MAX_PMX_BONES {
        return Err(PmxLimitBoundError::BoneCapExceeded { bone_count });
    }

    for (idx, &parent) in parents.iter().enumerate() {
        let bone_index = idx as u32;
        validate_bone_parent_index_pure(bone_index, parent, bone_count)?;
    }

    // 0 = unvisited, 1 = active chain, 2 = verified acyclic.
    let mut state = vec![0_u8; parents.len()];
    let mut chain = Vec::new();

    for start in 0..parents.len() {
        if state[start] == 2 {
            continue;
        }
        chain.clear();
        let mut cursor = Some(start);
        while let Some(idx) = cursor {
            match state[idx] {
                2 => break,
                1 => {
                    return Err(PmxLimitBoundError::BoneParentCycle {
                        bone_index: idx as u32,
                    });
                }
                _ => {
                    state[idx] = 1;
                    chain.push(idx);
                    cursor = parents[idx].map(|p| p as usize);
                }
            }
        }
        for &visited in &chain {
            state[visited] = 2;
        }
    }

    Ok(bone_count)
}

/// Validates an optional material texture slot against a bounded texture table size.
pub const fn validate_material_texture_slot_pure(
    texture_slot: Option<u32>,
    texture_count: u32,
) -> Result<(), PmxLimitBoundError> {
    if texture_count > MAX_PMX_TEXTURES {
        return Err(PmxLimitBoundError::TextureCapExceeded { texture_count });
    }
    if let Some(slot) = texture_slot
        && slot >= texture_count
    {
        return Err(PmxLimitBoundError::TextureSlotOutOfRange {
            slot,
            texture_count,
        });
    }
    Ok(())
}

/// Validates a full material texture-slot table against `MAX_PMX_MATERIALS` and `texture_count`.
pub fn validate_material_texture_table_pure(
    material_slots: &[Option<u32>],
    texture_count: u32,
) -> Result<u32, PmxLimitBoundError> {
    let Ok(material_count) = u32::try_from(material_slots.len()) else {
        return Err(PmxLimitBoundError::MaterialCapExceeded {
            material_count: u32::MAX,
        });
    };
    if material_count > MAX_PMX_MATERIALS {
        return Err(PmxLimitBoundError::MaterialCapExceeded { material_count });
    }
    if texture_count > MAX_PMX_TEXTURES {
        return Err(PmxLimitBoundError::TextureCapExceeded { texture_count });
    }
    for &slot in material_slots {
        validate_material_texture_slot_pure(slot, texture_count)?;
    }
    Ok(material_count)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_pmx_mesh_and_triangle_caps_exact() {
        let vertex_count: u32 = kani::any();
        let index_count: u32 = kani::any();

        match validate_pmx_mesh_counts_pure(vertex_count, index_count) {
            Ok(triangles) => {
                assert!(vertex_count >= 1 && vertex_count <= MAX_PMX_VERTICES);
                assert!(index_count >= 3 && index_count <= MAX_PMX_INDICES);
                assert!(index_count % 3 == 0);
                assert!(triangles == index_count / 3);
                assert!(triangles <= MAX_PMX_TRIANGLES);
            }
            Err(_) => {
                let invalid = vertex_count == 0
                    || vertex_count > MAX_PMX_VERTICES
                    || index_count == 0
                    || index_count > MAX_PMX_INDICES
                    || !index_count.is_multiple_of(3)
                    || (index_count / 3) > MAX_PMX_TRIANGLES;
                assert!(invalid);
            }
        }
    }

    #[kani::proof]
    fn kani_bone_parent_and_texture_slot_bounds_exact() {
        let bone_index: u32 = kani::any();
        let has_parent: bool = kani::any();
        let parent_raw: u32 = kani::any();
        let parent_index = if has_parent { Some(parent_raw) } else { None };
        let bone_count: u32 = kani::any();

        match validate_bone_parent_index_pure(bone_index, parent_index, bone_count) {
            Ok(()) => {
                assert!(bone_count <= MAX_PMX_BONES);
                assert!(bone_index < bone_count);
                if let Some(p) = parent_index {
                    assert!(p < bone_count);
                    assert!(p != bone_index);
                }
            }
            Err(_) => {
                let invalid = bone_count > MAX_PMX_BONES
                    || bone_index >= bone_count
                    || matches!(parent_index, Some(p) if p >= bone_count || p == bone_index);
                assert!(invalid);
            }
        }

        let has_slot: bool = kani::any();
        let slot_raw: u32 = kani::any();
        let slot = if has_slot { Some(slot_raw) } else { None };
        let texture_count: u32 = kani::any();
        match validate_material_texture_slot_pure(slot, texture_count) {
            Ok(()) => {
                assert!(texture_count <= MAX_PMX_TEXTURES);
                if let Some(s) = slot {
                    assert!(s < texture_count);
                }
            }
            Err(_) => {
                let invalid = texture_count > MAX_PMX_TEXTURES
                    || matches!(slot, Some(s) if s >= texture_count);
                assert!(invalid);
            }
        }
    }
}
