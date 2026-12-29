//! CLI smoke tests for multiplayer MTG Arena Commander flags and pod server validation.

use std::process::Command;

use ef_arena_gui_e2e::ArenaGuiE2eShowcaseReport;
use ef_arena_gui_state::ArenaScreen;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ef-game-app"))
}

#[test]
fn help_documents_all_multiplayer_and_existing_flags() {
    let output = bin()
        .arg("--help")
        .output()
        .expect("ef-game-app --help should execute");
    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    for flag in [
        "--headless-vertical-slice",
        "--render-offscreen",
        "--play-mode",
        "--script",
        "--gui",
        "--host-pod",
        "--connect",
        "--serve-pod",
        "--dedicated-server",
        "--import-deck",
        "--deck-format",
        "--seats",
        "--bots",
        "--name",
        "--deck",
        "--arena-e2e",
    ] {
        assert!(
            stdout.contains(flag),
            "expected --help output to contain `{flag}`:\n{stdout}"
        );
    }
}

#[test]
fn arena_e2e_flag_exits_zero_with_valid_json_report() {
    let output = bin()
        .arg("--arena-e2e")
        .output()
        .expect("ef-game-app --arena-e2e should execute");
    assert!(
        output.status.success(),
        "expected success, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let report: ArenaGuiE2eShowcaseReport =
        serde_json::from_str(&stdout).expect("stdout should be valid ArenaGuiE2eShowcaseReport");
    assert_eq!(report.human_seats, 4);
    assert!(report.redaction_verified);
    assert!(report.reconnect_verified);
    assert!(report.adversarial_frames_rejected);
    assert_eq!(report.final_screen, ArenaScreen::MatchSummary);
    assert_ne!(report.outcome_digest, 0);
}

#[cfg(not(feature = "native-window"))]
#[test]
fn gui_flags_without_native_window_fail_with_actionable_error() {
    for args in [
        &["--gui"][..],
        &["--host-pod", "127.0.0.1:7788"][..],
        &["--connect", "127.0.0.1:7788"][..],
    ] {
        let output = bin()
            .args(args)
            .output()
            .expect("ef-game-app GUI flag should execute");
        assert!(
            !output.status.success(),
            "expected failure without native-window for {args:?}"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("--features native-window"),
            "expected actionable error mentioning `--features native-window` for {args:?}, got: {stderr}"
        );
    }
}

#[test]
fn invalid_seats_and_bots_fail_closed() {
    for args in [
        &["--seats", "5"][..],
        &["--seats", "1"][..],
        &["--bots", "4"][..],
        &["--seats", "2", "--bots", "2"][..],
        &[
            "--serve-pod",
            "127.0.0.1:7788",
            "--seats",
            "3",
            "--bots",
            "3",
        ][..],
        &[
            "--host-pod",
            "127.0.0.1:7788",
            "--seats",
            "2",
            "--bots",
            "3",
        ][..],
    ] {
        let output = bin()
            .args(args)
            .output()
            .expect("ef-game-app should execute for invalid args");
        assert!(
            !output.status.success(),
            "expected non-zero exit for invalid args {args:?}, stdout: {}, stderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn invalid_socket_address_fails_closed() {
    for args in [
        &["--serve-pod", "not-an-addr"][..],
        &["--host-pod", "not-an-addr"][..],
        &["--connect", "not-an-addr"][..],
    ] {
        let output = bin()
            .args(args)
            .output()
            .expect("ef-game-app should execute for invalid socket address");
        assert!(
            !output.status.success(),
            "expected non-zero exit for {args:?}"
        );
    }
}

#[test]
fn mutually_exclusive_mode_flags_fail_closed() {
    for args in [
        &["--gui", "--arena-e2e"][..],
        &["--gui", "--headless-vertical-slice"][..],
        &[
            "--host-pod",
            "127.0.0.1:7788",
            "--connect",
            "127.0.0.1:7788",
        ][..],
        &["--serve-pod", "127.0.0.1:7788", "--arena-e2e"][..],
    ] {
        let output = bin()
            .args(args)
            .output()
            .expect("ef-game-app should execute for conflicting flags");
        assert!(
            !output.status.success(),
            "expected non-zero exit for conflicting flags {args:?}"
        );
    }
}
