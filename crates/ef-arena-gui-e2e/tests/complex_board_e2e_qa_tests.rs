#![forbid(unsafe_code)]
//! Integration tests exercising real 4-player loopback TCP `LoopbackPodHarness`
//! and `apply_snapshot_to_gui_state` projections for redaction, banner parity,
//! smart auto-pass safety, and zero-desync reconnect recovery.

use ef_arena_gui_e2e::{COMPLEX_BOARD_E2E_SEED, run_complex_board_e2e_qa};

#[test]
fn four_player_loopback_complex_board_e2e_qa_passes_with_zero_desync() {
    let report = run_complex_board_e2e_qa().expect("complex board e2e qa must succeed");
    println!(
        "[complex-e2e] seed={:#x} seats={} snaps={} checks={}/{} failed={:?} land0={} turn={} active={} prio={} stack={} pre={:#018x} post={:#018x} pass={} digest={:#018x}",
        report.seed,
        report.human_seats,
        report.snapshots_audited,
        report.checks_passed,
        report.checks_total,
        report.failed_checks,
        report.land_dropped_seat0,
        report.turn_number,
        report.active_seat,
        report.priority_seat,
        report.stack_len,
        report.pre_reconnect_digest,
        report.post_reconnect_digest,
        report.passed,
        report.report_digest
    );

    assert_eq!(report.seed, COMPLEX_BOARD_E2E_SEED);
    assert_eq!(report.human_seats, 4);
    assert!(report.snapshots_audited > 0);
    assert_eq!(report.checks_passed, 7);
    assert_eq!(report.checks_total, 7);
    assert!(
        report.failed_checks.is_empty(),
        "failed={:?}",
        report.failed_checks
    );
    assert_eq!(report.pre_reconnect_digest, report.post_reconnect_digest);
    assert!(report.passed);
}
