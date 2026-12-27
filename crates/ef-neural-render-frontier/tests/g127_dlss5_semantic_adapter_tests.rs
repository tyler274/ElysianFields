#![forbid(unsafe_code)]
//! Integration tests for DLSS 5 semantic material weights (`0..=7`) and
//! `TTB-DVSM` zero-KV-cache `8DNA` cooperative-vector tile packing.

use ef_neural_render_frontier::{
    COOP_VEC_TILE_WIDTH, DLSS5_ADAPTER_KANI_HARNESS_COUNT, DVSM_FAST_WEIGHT_SLOT_BYTES,
    Dlss5AdapterError, Dlss5SemanticClass, SEMANTIC_CLASS_WEIGHT_TABLE,
    pack_dvsm_fast_weight_tiles, semantic_class_profile, validate_dlss5_adapter_dispatch,
};
use ef_shader_lab::dlss5_neural_pt::{
    DLSS5_MAX_STYLE_LOCK_BPS, DLSS5_SEMANTIC_CLASS_COUNT, Dlss5NeuralRadianceUniforms,
    Dlss5RayReconUniforms,
};

#[test]
fn semantic_class_table_matches_ef_shader_lab_ids_and_bounds() {
    assert_eq!(DLSS5_ADAPTER_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        SEMANTIC_CLASS_WEIGHT_TABLE.len(),
        DLSS5_SEMANTIC_CLASS_COUNT as usize
    );
    for (idx, class) in Dlss5SemanticClass::ALL.iter().enumerate() {
        assert_eq!(class.id(), idx as u32);
        assert_eq!(Dlss5SemanticClass::from_id(idx as u32), Some(*class));
        let profile = semantic_class_profile(class.id()).expect("valid profile");
        assert_eq!(profile.class_id, idx as u32);
        assert!(profile.multi_bounce_gain_bps <= DLSS5_MAX_STYLE_LOCK_BPS);
        assert!(profile.specular_preserve_bps <= DLSS5_MAX_STYLE_LOCK_BPS);
        assert!(profile.transparency_mask_bps <= DLSS5_MAX_STYLE_LOCK_BPS);
    }
    assert_eq!(Dlss5SemanticClass::from_id(8), None);
    assert_eq!(semantic_class_profile(8), None);
}

#[test]
fn dvsm_fast_weight_packer_enforces_zero_kv_tile_width_and_finiteness() {
    let tiles = vec![[0.25_f32, -0.5, 0.75, 1.0]; COOP_VEC_TILE_WIDTH];
    let packed = pack_dvsm_fast_weight_tiles(&tiles, 0).expect("valid pack");
    assert_eq!(packed.tile_width, 8);
    assert_eq!(packed.tile_count, 8);
    assert_eq!(packed.kv_cache_bytes, 0);
    assert_eq!(packed.byte_len, 8 * DVSM_FAST_WEIGHT_SLOT_BYTES);
    assert_eq!(packed.byte_len % 16, 0);

    // Reject non-zero KV cache.
    assert_eq!(
        pack_dvsm_fast_weight_tiles(&tiles, 64),
        Err(Dlss5AdapterError::KvCacheForbidden { observed_bytes: 64 })
    );
    // Reject non-multiple of 8 tile width.
    assert!(matches!(
        pack_dvsm_fast_weight_tiles(&tiles[..7], 0),
        Err(Dlss5AdapterError::InvalidTileCount { .. })
    ));
    // Reject NaN / out-of-range coefficients.
    let mut bad_nan = tiles.clone();
    bad_nan[3][1] = f32::NAN;
    assert_eq!(
        pack_dvsm_fast_weight_tiles(&bad_nan, 0),
        Err(Dlss5AdapterError::InvalidCoefficient {
            slot: 3,
            component: 1,
        })
    );
    let mut bad_mag = tiles;
    bad_mag[0][2] = 2.5;
    assert_eq!(
        pack_dvsm_fast_weight_tiles(&bad_mag, 0),
        Err(Dlss5AdapterError::InvalidCoefficient {
            slot: 0,
            component: 2,
        })
    );
}

#[test]
fn dispatch_validation_checks_uniforms_tile_count_and_bans_radius_halving() {
    let tiles = vec![[0.1_f32, 0.2, 0.3, 0.4]; 8];
    let packed = pack_dvsm_fast_weight_tiles(&tiles, 0).expect("valid pack");
    let rad = Dlss5NeuralRadianceUniforms {
        num_fast_weight_tiles: 8,
        ..Dlss5NeuralRadianceUniforms::default()
    };
    let recon = Dlss5RayReconUniforms::default();

    let profile =
        validate_dlss5_adapter_dispatch(&rad, &recon, Dlss5SemanticClass::Gemstone.id(), &packed)
            .expect("valid dispatch");
    assert_eq!(profile.label, "gemstone");

    let bad_halving = Dlss5RayReconUniforms {
        forbid_spatial_radius_halving: 0,
        ..recon
    };
    assert!(validate_dlss5_adapter_dispatch(&rad, &bad_halving, 6, &packed).is_err());

    let bad_tiles = Dlss5NeuralRadianceUniforms {
        num_fast_weight_tiles: 16,
        ..rad
    };
    assert!(validate_dlss5_adapter_dispatch(&bad_tiles, &recon, 6, &packed).is_err());

    assert_eq!(
        validate_dlss5_adapter_dispatch(&rad, &recon, 99, &packed),
        Err(Dlss5AdapterError::UnknownSemanticClass { class_id: 99 })
    );

    // Tampered deserialized coefficients and byte_len must fail closed.
    let mut bad_coeff = packed.clone();
    bad_coeff.coefficients[0][0] = f32::INFINITY;
    assert!(matches!(
        validate_dlss5_adapter_dispatch(&rad, &recon, 6, &bad_coeff),
        Err(Dlss5AdapterError::InvalidCoefficient {
            slot: 0,
            component: 0
        })
    ));

    let mut bad_byte_len = packed;
    bad_byte_len.byte_len += 16;
    assert!(validate_dlss5_adapter_dispatch(&rad, &recon, 6, &bad_byte_len).is_err());
}
