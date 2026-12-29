//! G144 audit QA suite for `ef-holo-summon-director` verifying invisible/bidi
//! identifier rejection, Boss Phase 2 validation, budget enforcement, and
//! deterministic zero-blocking instant tactical skip settlement.

#![forbid(unsafe_code)]

use ef_holo_summon_director::{
    BossPhase2Transition, CameraSafeZone, CueKeyframe, CueTrack, HoloSummonError, HoloSummonPlayer,
    PaceMode, StageSlotHook, SummonPhase, SummonRequest, SummonTier, TierBudgetSpec, audit_budgets,
    compile_holo_summon, validate_holo_summon,
};

#[test]
fn compile_and_boss_phase2_reject_invisible_and_control_only_ids() {
    let safe_zone = CameraSafeZone::tabletop_default();
    for blank in [
        "",
        "   ",
        "\u{200B}\u{200D}",
        "\u{00AD}\u{FEFF}",
        "\x07\x1B",
    ] {
        let req_summon = SummonRequest::canonical(
            blank,
            "actor_ok",
            1,
            SummonTier::Standard,
            PaceMode::Cinematic,
            StageSlotHook::Center,
        );
        assert!(matches!(
            compile_holo_summon(&req_summon, &safe_zone),
            Err(HoloSummonError::EmptyIdentifier { field: "summon_id" })
        ));

        let req_actor = SummonRequest::canonical(
            "summon_ok",
            blank,
            1,
            SummonTier::Standard,
            PaceMode::Cinematic,
            StageSlotHook::Center,
        );
        assert!(matches!(
            compile_holo_summon(&req_actor, &safe_zone),
            Err(HoloSummonError::EmptyIdentifier { field: "actor_id" })
        ));

        let mut bad_p2 = BossPhase2Transition::canonical(blank, "form_b");
        assert!(matches!(
            bad_p2.validate(SummonTier::BossPhase2),
            Err(HoloSummonError::InvalidBossPhase2(_))
        ));

        bad_p2 = BossPhase2Transition::canonical("form_a", "form_b");
        bad_p2.stinger_id = blank.to_owned();
        assert!(matches!(
            bad_p2.validate(SummonTier::BossPhase2),
            Err(HoloSummonError::InvalidBossPhase2(_))
        ));
    }
}

#[test]
fn validate_holo_summon_rejects_invisible_only_tampered_ids() {
    let safe_zone = CameraSafeZone::tabletop_default();
    let req = SummonRequest::canonical(
        "clean_summon",
        "clean_actor",
        42,
        SummonTier::Signature,
        PaceMode::Cinematic,
        StageSlotHook::Center,
    );
    let mut compiled = compile_holo_summon(&req, &safe_zone).expect("valid compile");
    compiled.actor_id = "\u{200B}\u{202E}".to_owned();
    assert!(matches!(
        validate_holo_summon(&compiled),
        Err(HoloSummonError::EmptyIdentifier { field: "actor_id" })
    ));
}

#[test]
fn budget_audit_saturates_without_overflow_and_skip_matches_cinematic_digest() {
    let spec = TierBudgetSpec::for_tier(SummonTier::Standard);
    let kfs = vec![CueKeyframe {
        time_ms: 0,
        track: CueTrack::ParticleBurst {
            phase: SummonPhase::BossRoar,
            count: u32::MAX,
            emitter_id: "overflow_probe".to_owned(),
        },
        label: "burst_a".to_owned(),
    }];
    assert!(matches!(
        audit_budgets(&kfs, &spec),
        Err(HoloSummonError::ParticleBudgetExceeded { .. })
    ));

    let safe_zone = CameraSafeZone::tabletop_default();
    let cin_req = SummonRequest::canonical(
        "parity_check",
        "actor_parity",
        7,
        SummonTier::BossPhase2,
        PaceMode::Cinematic,
        StageSlotHook::Center,
    );
    let skip_req = SummonRequest::canonical(
        "parity_check",
        "actor_parity",
        7,
        SummonTier::BossPhase2,
        PaceMode::InstantTacticalSkip,
        StageSlotHook::Center,
    );
    let cin = compile_holo_summon(&cin_req, &safe_zone).expect("cinematic compiles");
    let skip = compile_holo_summon(&skip_req, &safe_zone).expect("skip compiles");
    assert_eq!(cin.final_board_digest, skip.final_board_digest);
    assert_eq!(skip.total_duration_ms, 0);
    assert_eq!(skip.blocking_duration_ms, 0);

    let mut player = HoloSummonPlayer::new(cin);
    let _ = player.step_ms(50);
    let settlement = player.trigger_instant_skip();
    assert_eq!(settlement.blocking_after_skip_ms, 0);
    assert_eq!(settlement.final_board_digest, skip.final_board_digest);
}
