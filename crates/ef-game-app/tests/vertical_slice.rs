//! Integration tests verifying the library and CLI vertical-slice contract.

use std::process::Command;

use ef_game_app::{PillarStatus, VerticalSliceReport, run_headless_vertical_slice};
use ef_game_shell::GameModeState;
use ef_mtg_tutorial::GuidanceLevel;
use ef_roguelike_pvpve::BETRAYAL_STINGER_CUE;

#[test]
fn library_vertical_slice_passes_all_five_pillars() {
    let report = run_headless_vertical_slice().expect("vertical slice should succeed");
    assert!(report.all_pillars_passed);
    assert_eq!(report.catalog_card_count, 37);

    // Pillar 1: Act 0 guided tutorial
    assert_eq!(report.act0_tutorial.status, PillarStatus::Passed);
    assert_eq!(report.act0_tutorial.mode, GameModeState::GuidedTutorial);
    assert_eq!(report.act0_tutorial.guidance_level, GuidanceLevel::HandHeld);
    assert!(report.act0_tutorial.locked_source_preserved);
    assert!(report.act0_tutorial.card_slab_entity_spawned);
    assert!(report.act0_tutorial.phase2_stinger_cue_id.is_some());

    // Pillar 2: 4-player Commander skirmish & fog-of-war redaction
    assert_eq!(report.commander_skirmish.status, PillarStatus::Passed);
    assert_eq!(report.commander_skirmish.seat_count, 4);
    assert_ne!(
        report.commander_skirmish.initial_priority_seat,
        report.commander_skirmish.updated_priority_seat
    );
    assert!(report.commander_skirmish.unauthorized_cross_seat_rejected);
    assert_eq!(
        report
            .commander_skirmish
            .fog_of_war_redaction
            .leaked_opponent_hand_ids,
        0
    );
    assert_eq!(
        report
            .commander_skirmish
            .fog_of_war_redaction
            .leaked_library_ids,
        0
    );

    // Pillar 3: Divergent Universe + Currency Wars + Trashy Raccoon PvPvE
    assert_eq!(report.roguelike_pvpve.status, PillarStatus::Passed);
    assert_eq!(report.roguelike_pvpve.plane_count, 3);
    assert!(
        report
            .roguelike_pvpve
            .covert_allegiance_redacted_before_betrayal
    );
    assert!(report.roguelike_pvpve.betrayal_stinger_fired);
    assert_eq!(
        report.roguelike_pvpve.betrayal_stinger_cue_id,
        BETRAYAL_STINGER_CUE
    );
    assert!(report.roguelike_pvpve.overt_betrayal_public_after_reveal);

    // Pillar 4: Stage3D theater
    assert_eq!(report.stage3d_theater.status, PillarStatus::Passed);
    assert_eq!(report.stage3d_theater.beats_played, 2);
    assert!(report.stage3d_theater.playback_completed);
    assert_eq!(report.stage3d_theater.voicebox_endpoint_host, "127.0.0.1");

    // Pillar 5: Dormant clinic cartridge
    assert_eq!(report.dormant_clinic.status, PillarStatus::Passed);
    assert_eq!(
        report.dormant_clinic.mode,
        GameModeState::DormantClinicCartridge
    );
    assert_eq!(report.dormant_clinic.cartridge_state, "inactive_decoupled");
    assert_eq!(report.dormant_clinic.shell_error_count, 0);
}

#[test]
fn cli_headless_vertical_slice_emits_valid_json_report() {
    let output = Command::new(env!("CARGO_BIN_EXE_ef-game-app"))
        .arg("--headless-vertical-slice")
        .output()
        .expect("ef-game-app binary should execute");

    assert!(
        output.status.success(),
        "expected exit 0, got {:?}; stderr={}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8(output.stdout).expect("stdout must be UTF-8");
    let report: VerticalSliceReport =
        serde_json::from_str(&stdout).expect("stdout must deserialize into VerticalSliceReport");
    assert!(report.all_pillars_passed);
    assert_eq!(report.catalog_card_count, 37);
    assert!(report.roguelike_pvpve.betrayal_stinger_fired);
    assert_eq!(
        report
            .commander_skirmish
            .fog_of_war_redaction
            .leaked_opponent_hand_ids,
        0
    );
    assert_eq!(
        report
            .commander_skirmish
            .fog_of_war_redaction
            .leaked_library_ids,
        0
    );
    assert_eq!(report.dormant_clinic.cartridge_state, "inactive_decoupled");
}

#[test]
fn cli_rejects_unknown_flag() {
    let output = Command::new(env!("CARGO_BIN_EXE_ef-game-app"))
        .arg("--unknown-flag")
        .output()
        .expect("ef-game-app binary should execute");

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unrecognized arguments"));
}
