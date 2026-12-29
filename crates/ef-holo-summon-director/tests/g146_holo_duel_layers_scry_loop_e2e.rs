//! G146.62 E2E QA suite for `ef-holo-summon-director`:
//! - Invisible/bidi/control identifier rejection on summon compilation
//! - Finite camera and instant skip invariants

#![forbid(unsafe_code)]

use ef_holo_summon_director::{
    CameraSafeZone, HoloSummonError, PaceMode, StageSlotHook, SummonRequest, SummonTier,
    compile_holo_summon,
};

#[test]
fn holo_summon_rejects_invisible_bidi_and_control_identifiers() {
    let safe_zone = CameraSafeZone::tabletop_default();
    for bad in [
        "",
        "   ",
        "\u{200b}\u{202e}",
        "\u{00ad}\u{feff}",
        "\x07\u{0085}",
    ] {
        let req = SummonRequest::canonical(
            bad,
            "actor_ok",
            1,
            SummonTier::Standard,
            PaceMode::Cinematic,
            StageSlotHook::Center,
        );
        assert!(matches!(
            compile_holo_summon(&req, &safe_zone),
            Err(HoloSummonError::EmptyIdentifier { field: "summon_id" })
        ));
    }

    let ok_req = SummonRequest::canonical(
        "summon_ok",
        "actor_ok",
        1,
        SummonTier::Standard,
        PaceMode::InstantTacticalSkip,
        StageSlotHook::Center,
    );
    let a = compile_holo_summon(&ok_req, &safe_zone).expect("compile a");
    let b = compile_holo_summon(&ok_req, &safe_zone).expect("compile b");
    assert_eq!(a, b);
}
