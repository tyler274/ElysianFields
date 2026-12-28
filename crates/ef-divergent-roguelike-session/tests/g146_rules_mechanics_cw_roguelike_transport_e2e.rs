#![forbid(unsafe_code)]
//! G146.37 end-to-end QA suite for `ef-divergent-roguelike-session`:
//! - Rejects control/invisible/bidi curio IDs to prevent duplicate bypass
//! - Verifies floor progression, HP conservation, and granted+rejected curio conservation

use std::collections::BTreeSet;

use ef_divergent_roguelike_session::{
    RoguelikeBoundError, apply_hp_delta_pure, grant_curios_bounded_pure, try_insert_unique_curio,
    validate_floor_step_pure,
};

#[test]
fn curio_ids_reject_control_bidi_and_run_bounds_conserve() {
    let mut inv = BTreeSet::new();
    for bad in [
        "curio\x07",
        "curio\u{200B}a",
        "curio\u{202E}b",
        "curio\u{FEFF}",
    ] {
        assert_eq!(
            try_insert_unique_curio(&mut inv, 4, bad),
            Err(RoguelikeBoundError::InvalidCurioId)
        );
    }
    assert_eq!(try_insert_unique_curio(&mut inv, 4, "curio_a"), Ok(1));

    let hp = apply_hp_delta_pure(20, 100, i32::MIN).expect("valid max hp");
    assert_eq!(hp.hp, 0);
    assert!(hp.is_defeated());

    assert!(validate_floor_step_pure(1, 2, 10).is_ok());
    assert!(validate_floor_step_pure(2, 1, 10).is_err());

    let grant = grant_curios_bounded_pure(5, 0, 7);
    assert_eq!(grant.granted + grant.rejected, 7);
}
