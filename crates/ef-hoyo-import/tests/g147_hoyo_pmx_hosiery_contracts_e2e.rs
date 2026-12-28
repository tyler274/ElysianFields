//! G147.18 E2E QA suite for `ef-hoyo-import`:
//! - PMX mesh count, triangle index, bone acyclicity, and texture slot guards
//! - Rejects cyclic bone hierarchies and out-of-bounds texture references offline

#![forbid(unsafe_code)]

use ef_hoyo_import::{
    MAX_PMX_VERTICES, PmxLimitBoundError, validate_bone_hierarchy_acyclic_pure,
    validate_material_texture_table_pure, validate_pmx_mesh_counts_pure,
    validate_triangle_index_pure,
};

#[test]
fn pmx_mesh_bone_cycle_and_texture_slot_bounds_fail_closed() {
    assert_eq!(validate_pmx_mesh_counts_pure(100, 300), Ok(100));
    assert!(matches!(
        validate_pmx_mesh_counts_pure(MAX_PMX_VERTICES + 1, 3),
        Err(PmxLimitBoundError::InvalidVertexCount { .. })
    ));
    assert!(matches!(
        validate_pmx_mesh_counts_pure(3, 4),
        Err(PmxLimitBoundError::InvalidIndexCount { .. })
    ));
    assert!(validate_triangle_index_pure(2, 3).is_ok());
    assert!(validate_triangle_index_pure(3, 3).is_err());

    assert!(validate_bone_hierarchy_acyclic_pure(&[None, Some(0), Some(1)]).is_ok());
    assert!(validate_bone_hierarchy_acyclic_pure(&[Some(1), Some(0)]).is_err());

    assert!(validate_material_texture_table_pure(&[Some(0), None], 1).is_ok());
    assert!(validate_material_texture_table_pure(&[Some(1)], 1).is_err());
}
