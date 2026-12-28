//! Regression tests from the ef-hoyo-import deep audit.

#![forbid(unsafe_code)]

use std::path::PathBuf;

use ef_hoyo_import::{
    GroomHairRequest, ImportError, MAX_PMX_TEXTURES, PmxLimitBoundError, groom_hair, inspect_model,
    validate_material_texture_table_pure,
};

#[test]
fn inspect_model_rejects_nul_byte_in_target() {
    let err = inspect_model("bad\0target.pmx", &PathBuf::from("missing_mirror"))
        .expect_err("NUL byte target must fail closed");
    assert!(matches!(err, ImportError::ModelNotFound { .. }));
}

#[test]
fn groom_hair_rejects_identical_obj_and_json_paths() {
    let same = PathBuf::from("duplicate_output_path");
    let req = GroomHairRequest::new(same.clone(), same);
    let err = groom_hair(&req).expect_err("identical paths must be rejected");
    assert!(matches!(
        err,
        ImportError::InvalidGroomParam {
            field: "out_json",
            ..
        }
    ));
}

#[test]
fn empty_material_table_still_validates_texture_cap() {
    assert_eq!(
        validate_material_texture_table_pure(&[], MAX_PMX_TEXTURES + 1),
        Err(PmxLimitBoundError::TextureCapExceeded {
            texture_count: MAX_PMX_TEXTURES + 1,
        })
    );
    assert_eq!(validate_material_texture_table_pure(&[], 0), Ok(0));
}
