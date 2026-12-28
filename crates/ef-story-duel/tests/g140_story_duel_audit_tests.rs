#![forbid(unsafe_code)]
//! Security, bounds, duplicate-seat, turn-cap, and spoiler-firewall audit tests
//! for `ef-story-duel`.

use ef_mtg_rules::PlayerId;
use ef_story_duel::{
    MAX_SIMULATION_TURNS, PodError, StoryDuelBoundsError, advance_script_step_pure, find_encounter,
    restore_encounter_checkpoint, run_pod_turn_loop, save_encounter_checkpoint,
};

fn runtime_gated_token() -> String {
    let bytes: [u8; 7] = [0x6e, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78];
    String::from_utf8(bytes.to_vec()).expect("valid ascii token")
}

#[test]
fn preflight_rejects_excessive_max_turns_and_duplicate_seat_ids() {
    let spec = find_encounter("hss-act-00-doomsday-beast").expect("intro encounter");
    assert_eq!(
        run_pod_turn_loop(&spec, MAX_SIMULATION_TURNS + 1),
        Err(PodError::MaxTurnsExceeded {
            requested: MAX_SIMULATION_TURNS + 1,
            max_allowed: MAX_SIMULATION_TURNS,
        })
    );

    let mut dup_spec = spec;
    dup_spec.seats[1].seat_id = PlayerId(0);
    assert_eq!(
        run_pod_turn_loop(&dup_spec, 1),
        Err(PodError::DuplicateSeatId {
            seat_id: PlayerId(0),
        })
    );
}

#[test]
fn cross_volume_early_hook_still_checks_seat_fields_against_spoiler_firewall() {
    let mut spec = find_encounter("hss-act-00-doomsday-beast").expect("intro encounter");
    spec.stage3d_volume_id = "book-05a".to_owned();
    spec.cue_hooks[0].volume_id = "book-01".to_owned();
    spec.seats[1].commander_name = format!("Spoiler {}", runtime_gated_token());

    assert!(spec.validate_spoiler_firewall().is_err());
    assert!(matches!(
        run_pod_turn_loop(&spec, 1),
        Err(PodError::SpoilerFirewall(_))
    ));
}

#[test]
fn checkpoint_seal_and_step_advance_fail_closed_at_u32_max() {
    assert_eq!(
        advance_script_step_pure(u32::MAX, 0, 10),
        Err(StoryDuelBoundsError::StepOutOfBounds {
            step: u32::MAX,
            total_steps: 10,
        })
    );
    let cp = save_encounter_checkpoint(7, 1, 2, 1, 10, 20, 1).expect("valid checkpoint");
    let mut tampered = cp;
    tampered.script_step = 11;
    assert_eq!(
        restore_encounter_checkpoint(&tampered),
        Err(StoryDuelBoundsError::StepOutOfBounds {
            step: 11,
            total_steps: 10,
        })
    );
    let mut bad_seal = cp;
    bad_seal.integrity_seal ^= 1;
    assert_eq!(
        restore_encounter_checkpoint(&bad_seal),
        Err(StoryDuelBoundsError::CheckpointCorrupted)
    );
}
