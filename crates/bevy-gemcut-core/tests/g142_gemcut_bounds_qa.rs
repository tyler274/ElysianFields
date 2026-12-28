#![forbid(unsafe_code)]
//! G142.17 regression tests verifying `bevy-gemcut-core` relief and optics bounds
//! that pair with `ef-gemology-catalog` metadata validators.

use bevy_gemcut_core::gemcad_optics_and_intaglio_relief_bounds::{
    ALLOWED_INDEX_GEARS, MAX_RELIEF_DEPTH_UM, MAX_RI_MILLI, MIN_RI_MILLI, MIN_STRUCTURAL_WALL_UM,
    OPTICS_SCORE_MAX_BPS, is_valid_index_gear_pure, is_valid_symmetry_fold_pure,
};
use bevy_gemcut_core::{MAX_RELIEF_DIM, ReliefError, ReliefHeightfield};

#[test]
fn relief_heightfield_enforces_256_dim_cap_and_sanitizes_non_finite() {
    assert_eq!(MAX_RELIEF_DIM, 256);

    let max_flat = ReliefHeightfield::flat(MAX_RELIEF_DIM, MAX_RELIEF_DIM, 2.5)
        .expect("exact MAX_RELIEF_DIM grid must succeed");
    assert_eq!(max_flat.width(), MAX_RELIEF_DIM);
    assert_eq!(max_flat.height(), MAX_RELIEF_DIM);

    assert!(matches!(
        ReliefHeightfield::flat(MAX_RELIEF_DIM + 1, 16, 2.5),
        Err(ReliefError::DimensionTooLarge {
            width: 257,
            height: 16,
            max: MAX_RELIEF_DIM,
        })
    ));
    assert!(matches!(
        ReliefHeightfield::flat(16, MAX_RELIEF_DIM + 1, 2.5),
        Err(ReliefError::DimensionTooLarge {
            width: 16,
            height: 257,
            max: MAX_RELIEF_DIM,
        })
    ));
    assert!(ReliefHeightfield::flat(0, 16, 1.0).is_err());
    assert!(matches!(
        ReliefHeightfield::new(2, 2, vec![0.0; 3], 1.0),
        Err(ReliefError::LengthMismatch {
            width: 2,
            height: 2,
            expected: 4,
            actual: 3,
        })
    ));

    let sanitized = ReliefHeightfield::new(
        2,
        2,
        vec![f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 2.0],
        f32::NAN,
    )
    .expect("non-finite depth samples must sanitize cleanly");
    assert_eq!(sanitized.width(), 2);
    assert_eq!(sanitized.height(), 2);
}

#[test]
fn optics_and_relief_depth_constants_match_catalog_contracts() {
    assert_eq!(ALLOWED_INDEX_GEARS, [64, 96, 120]);
    assert_eq!(MIN_RI_MILLI, 1_000);
    assert_eq!(MAX_RI_MILLI, 3_500);
    assert_eq!(MAX_RELIEF_DEPTH_UM, 2_500);
    assert_eq!(MIN_STRUCTURAL_WALL_UM, 200);
    assert_eq!(OPTICS_SCORE_MAX_BPS, 10_000);

    for gear in ALLOWED_INDEX_GEARS {
        assert!(is_valid_index_gear_pure(gear));
        assert!(is_valid_symmetry_fold_pure(gear, 8));
        assert!(!is_valid_symmetry_fold_pure(gear, 0));
    }
    assert!(!is_valid_index_gear_pure(72));
}
