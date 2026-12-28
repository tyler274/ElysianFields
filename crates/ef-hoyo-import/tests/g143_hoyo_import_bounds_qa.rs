#![forbid(unsafe_code)]

//! G143 QA verifying Hoyoverse PMX mesh/triangle/bone/material bounds,
//! iterative cycle rejection, and offline path/traversal fail-closed behavior.

use std::path::PathBuf;

use ef_hoyo_import::{
    ImportError, MAX_PMX_BONES, MAX_PMX_FILE_BYTES, MAX_PMX_INDICES, MAX_PMX_MATERIALS,
    MAX_PMX_TEXTURES, MAX_PMX_VERTICES, PmxLimitBoundError, inspect_model,
    validate_bone_hierarchy_acyclic_pure, validate_bone_parent_index_pure,
    validate_material_texture_slot_pure, validate_material_texture_table_pure,
    validate_pmx_mesh_counts_pure, validate_triangle_index_pure,
};

#[test]
fn pmx_mesh_triangle_and_material_caps_fail_closed() {
    const {
        assert!(MAX_PMX_FILE_BYTES > 0);
        assert!(MAX_PMX_VERTICES > 0);
        assert!(MAX_PMX_INDICES == MAX_PMX_VERTICES * 3);
    }

    assert_eq!(validate_pmx_mesh_counts_pure(3, 3), Ok(1));
    assert_eq!(
        validate_pmx_mesh_counts_pure(0, 3),
        Err(PmxLimitBoundError::InvalidVertexCount { vertex_count: 0 })
    );
    assert_eq!(
        validate_pmx_mesh_counts_pure(MAX_PMX_VERTICES + 1, 3),
        Err(PmxLimitBoundError::InvalidVertexCount {
            vertex_count: MAX_PMX_VERTICES + 1,
        })
    );
    assert_eq!(
        validate_pmx_mesh_counts_pure(3, 4),
        Err(PmxLimitBoundError::InvalidIndexCount { index_count: 4 })
    );
    assert_eq!(
        validate_pmx_mesh_counts_pure(3, MAX_PMX_INDICES + 3),
        Err(PmxLimitBoundError::InvalidIndexCount {
            index_count: MAX_PMX_INDICES + 3,
        })
    );

    assert_eq!(validate_triangle_index_pure(2, 3), Ok(2));
    assert_eq!(
        validate_triangle_index_pure(3, 3),
        Err(PmxLimitBoundError::VertexIndexOutOfRange {
            index: 3,
            vertex_count: 3,
        })
    );

    assert_eq!(validate_material_texture_slot_pure(None, 0), Ok(()));
    assert_eq!(
        validate_material_texture_slot_pure(Some(2), 2),
        Err(PmxLimitBoundError::TextureSlotOutOfRange {
            slot: 2,
            texture_count: 2,
        })
    );
    let too_many_mats = vec![None; (MAX_PMX_MATERIALS + 1) as usize];
    assert_eq!(
        validate_material_texture_table_pure(&too_many_mats, MAX_PMX_TEXTURES),
        Err(PmxLimitBoundError::MaterialCapExceeded {
            material_count: MAX_PMX_MATERIALS + 1,
        })
    );
}

#[test]
fn bone_hierarchy_rejects_cycles_self_parents_and_missing_targets() {
    assert_eq!(
        validate_bone_hierarchy_acyclic_pure(&[None, Some(0), Some(1)]),
        Ok(3)
    );
    assert!(matches!(
        validate_bone_parent_index_pure(0, Some(0), 2),
        Err(PmxLimitBoundError::BoneSelfParent { bone_index: 0 })
    ));
    assert!(matches!(
        validate_bone_hierarchy_acyclic_pure(&[Some(1), Some(2), Some(0)]),
        Err(PmxLimitBoundError::BoneParentCycle { .. })
    ));
    let too_many_bones = vec![None; (MAX_PMX_BONES + 1) as usize];
    assert_eq!(
        validate_bone_hierarchy_acyclic_pure(&too_many_bones),
        Err(PmxLimitBoundError::BoneCapExceeded {
            bone_count: MAX_PMX_BONES + 1,
        })
    );

    let err = inspect_model("../../etc/passwd", &PathBuf::from("nonexistent_mirror_dir"))
        .expect_err("traversal target against missing mirror must fail closed");
    assert!(matches!(
        err,
        ImportError::MissingMirrorRoot(_) | ImportError::ModelNotFound { .. }
    ));
    assert!(err.to_string().is_ascii());
}
