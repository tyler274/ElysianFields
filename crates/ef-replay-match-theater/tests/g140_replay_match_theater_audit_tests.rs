#![forbid(unsafe_code)]

use ef_replay_match_theater::schema::{MAX_REPLAY_COMMANDS, MAX_REPLAY_JSONL_BYTES};
use ef_replay_match_theater::{
    PlaybackCursor, ReplayTheaterError, parse_efreplay_jsonl, run_and_verify_commander_gauntlet,
    verify_commander_gauntlet_archive,
};

#[test]
fn parse_efreplay_jsonl_rejects_oversized_payload_and_excess_commands() {
    let oversized = " ".repeat(MAX_REPLAY_JSONL_BYTES + 1);
    let err = parse_efreplay_jsonl(&oversized).expect_err("oversized payload must fail closed");
    assert!(matches!(err, ReplayTheaterError::Structure(_)));

    // Build a header followed by MAX_REPLAY_COMMANDS + 1 minimal command lines.
    let replay = run_and_verify_commander_gauntlet(0xA11CE, "cap-test", 4, &[], 2)
        .expect("gauntlet succeeds");
    let mut lines = replay.jsonl.lines();
    let header_line = lines.next().expect("header line");
    let cmd_line = lines.next().expect("command line");
    let mut flood = String::with_capacity(
        (header_line.len() + 1) + (cmd_line.len() + 1) * (MAX_REPLAY_COMMANDS + 1),
    );
    flood.push_str(header_line);
    flood.push('\n');
    for _ in 0..=MAX_REPLAY_COMMANDS {
        flood.push_str(cmd_line);
        flood.push('\n');
    }
    let err = parse_efreplay_jsonl(&flood).expect_err("command flood must fail closed");
    assert!(matches!(err, ReplayTheaterError::Structure(_)));
}

#[test]
fn playback_cursor_accessors_do_not_panic_on_tampered_deserialized_state() {
    let empty_cursor: PlaybackCursor =
        serde_json::from_str(r#"{"ticks":[],"seqs":[],"current_idx":99}"#)
            .expect("deserializes tampered cursor");
    assert_eq!(empty_cursor.current_tick(), 0);
    assert_eq!(empty_cursor.current_seq(), 0);

    let oob_cursor: PlaybackCursor =
        serde_json::from_str(r#"{"ticks":[10,20],"seqs":[1,2],"current_idx":5}"#)
            .expect("deserializes oob cursor");
    assert_eq!(oob_cursor.current_tick(), 0);
    assert_eq!(oob_cursor.current_seq(), 0);
}

#[test]
fn verify_gauntlet_archive_rejects_mismatched_expected_digest() {
    let replay = run_and_verify_commander_gauntlet(0xBEEF, "digest-test", 6, &[], 2)
        .expect("gauntlet succeeds");
    let (proof, audit) =
        verify_commander_gauntlet_archive(&replay.jsonl, replay.integrity.recorded_final_digest, 2)
            .expect("valid archive verifies");
    assert!(proof.matches_bit_identically);
    assert!(audit.is_clean());

    let bad = verify_commander_gauntlet_archive(
        &replay.jsonl,
        replay.integrity.recorded_final_digest ^ 1,
        2,
    );
    assert!(matches!(
        bad,
        Err(ReplayTheaterError::DigestMismatch { .. })
    ));
}
