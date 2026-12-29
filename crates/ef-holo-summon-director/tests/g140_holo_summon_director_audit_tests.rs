#![forbid(unsafe_code)]
//! Regression tests for ef-holo-summon-director audit fixes.

use ef_holo_summon_director::{
    BossPhase2Transition, CameraKeyframe, CameraRailSpline, CameraSafeZone, CardTransform,
    HoloSummonError, PaceMode, StageSlotHook, SummonPhase, SummonRequest, SummonTier,
    compile_holo_summon, validate_holo_summon,
};

#[test]
fn boss_phase2_validation_rejects_trimmed_duplicate_form_ids() {
    let p2 = BossPhase2Transition::canonical("boss_phase1", "  boss_phase1  ");
    assert!(matches!(
        p2.validate(SummonTier::BossPhase2),
        Err(HoloSummonError::InvalidBossPhase2(_))
    ));
}

#[test]
fn camera_rail_validate_rejects_catmull_rom_look_at_overflow() {
    let safe_zone = CameraSafeZone::tabletop_default();
    let rail = CameraRailSpline {
        keyframes: vec![
            CameraKeyframe {
                time_norm: 0.0,
                position: [0.0, 6.0, 6.0],
                look_at: [-f32::MAX / 2.0, 0.0, 0.0],
                fov_deg: 50.0,
                shake_intensity: 0.0,
                phase: SummonPhase::CardZoom,
                hologram_progress: 0.0,
                label: "start".to_owned(),
            },
            CameraKeyframe {
                time_norm: 0.5,
                position: [0.0, 6.0, 6.0],
                look_at: [f32::MAX / 2.0, 0.0, 0.0],
                fov_deg: 50.0,
                shake_intensity: 0.0,
                phase: SummonPhase::HologramRise,
                hologram_progress: 0.5,
                label: "mid".to_owned(),
            },
            CameraKeyframe {
                time_norm: 1.0,
                position: [0.0, 6.0, 6.0],
                look_at: [-f32::MAX / 2.0, 0.0, 0.0],
                fov_deg: 50.0,
                shake_intensity: 0.0,
                phase: SummonPhase::Completed,
                hologram_progress: 1.0,
                label: "end".to_owned(),
            },
        ],
    };

    assert!(matches!(
        rail.validate(&safe_zone),
        Err(HoloSummonError::NonFiniteParameter {
            field: "sampled_look_at.x",
            ..
        })
    ));
}

#[test]
fn compile_and_validate_reject_non_finite_board_card_positions() {
    let safe_zone = CameraSafeZone::tabletop_default();
    let mut req = SummonRequest::canonical(
        "nan-board-probe",
        "actor_probe",
        99,
        SummonTier::Standard,
        PaceMode::Cinematic,
        StageSlotHook::Center,
    );
    req.initial_board.card_positions.push(CardTransform {
        object_id: 100,
        owner_seat: 1,
        position: [f32::NAN, 0.0, 0.0],
        tapped: false,
        form_id: "base".to_owned(),
    });
    assert!(matches!(
        compile_holo_summon(&req, &safe_zone),
        Err(HoloSummonError::NonFiniteParameter {
            field: "card_position.x",
            ..
        })
    ));

    // Verify validate_holo_summon also rejects tampered compiled plans with non-finite coordinates.
    let valid_req = SummonRequest::canonical(
        "valid-board-probe",
        "actor_probe",
        99,
        SummonTier::Standard,
        PaceMode::InstantTacticalSkip,
        StageSlotHook::Center,
    );
    let mut compiled = compile_holo_summon(&valid_req, &safe_zone).expect("valid compile");
    compiled.final_board.card_positions[0].position[1] = f32::INFINITY;
    compiled.final_board_digest = compiled.final_board.digest();
    assert!(matches!(
        validate_holo_summon(&compiled),
        Err(HoloSummonError::NonFiniteParameter {
            field: "card_position.y",
            ..
        })
    ));
}
