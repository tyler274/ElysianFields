use ef_hoyo_import::{
    MAX_PMX_BONES, MAX_PMX_INDICES, MAX_PMX_MATERIALS, MAX_PMX_TEXTURES, MAX_PMX_VERTICES,
    PmxLimitBoundError, validate_bone_hierarchy_acyclic_pure, validate_bone_parent_index_pure,
    validate_material_texture_slot_pure, validate_material_texture_table_pure,
    validate_pmx_mesh_counts_pure, validate_triangle_index_pure,
};

#[test]
fn pmx_mesh_vertex_index_and_triangle_caps_fail_closed() {
    assert_eq!(validate_pmx_mesh_counts_pure(100, 300), Ok(100));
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
        validate_pmx_mesh_counts_pure(10, 4),
        Err(PmxLimitBoundError::InvalidIndexCount { index_count: 4 })
    );
    assert_eq!(
        validate_pmx_mesh_counts_pure(10, MAX_PMX_INDICES + 3),
        Err(PmxLimitBoundError::InvalidIndexCount {
            index_count: MAX_PMX_INDICES + 3,
        })
    );

    assert_eq!(validate_triangle_index_pure(9, 10), Ok(9));
    assert_eq!(
        validate_triangle_index_pure(10, 10),
        Err(PmxLimitBoundError::VertexIndexOutOfRange {
            index: 10,
            vertex_count: 10,
        })
    );
}

#[test]
fn bone_index_range_and_acyclic_parent_validation() {
    assert_eq!(validate_bone_parent_index_pure(1, Some(0), 4), Ok(()));
    assert_eq!(
        validate_bone_parent_index_pure(1, Some(1), 4),
        Err(PmxLimitBoundError::BoneSelfParent { bone_index: 1 })
    );
    assert_eq!(
        validate_bone_parent_index_pure(0, None, MAX_PMX_BONES + 1),
        Err(PmxLimitBoundError::BoneCapExceeded {
            bone_count: MAX_PMX_BONES + 1,
        })
    );

    let acyclic = [None, Some(0), Some(1), Some(0)];
    assert_eq!(validate_bone_hierarchy_acyclic_pure(&acyclic), Ok(4));

    let cyclic = [Some(2), Some(0), Some(1)];
    assert!(matches!(
        validate_bone_hierarchy_acyclic_pure(&cyclic),
        Err(PmxLimitBoundError::BoneParentCycle { .. })
    ));
}

#[test]
fn material_texture_slot_bounds_reject_overflow_and_invalid_slots() {
    assert_eq!(validate_material_texture_slot_pure(None, 4), Ok(()));
    assert_eq!(validate_material_texture_slot_pure(Some(3), 4), Ok(()));
    assert_eq!(
        validate_material_texture_slot_pure(Some(4), 4),
        Err(PmxLimitBoundError::TextureSlotOutOfRange {
            slot: 4,
            texture_count: 4,
        })
    );
    assert_eq!(
        validate_material_texture_slot_pure(None, MAX_PMX_TEXTURES + 1),
        Err(PmxLimitBoundError::TextureCapExceeded {
            texture_count: MAX_PMX_TEXTURES + 1,
        })
    );

    let table = [Some(0), None, Some(2)];
    assert_eq!(validate_material_texture_table_pure(&table, 3), Ok(3));

    let too_many_mats = vec![None; MAX_PMX_MATERIALS as usize + 1];
    assert_eq!(
        validate_material_texture_table_pure(&too_many_mats, 4),
        Err(PmxLimitBoundError::MaterialCapExceeded {
            material_count: MAX_PMX_MATERIALS + 1,
        })
    );
}
