#![forbid(unsafe_code)]

use std::process::Command;

fn app_bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ef-game-app"))
}

#[test]
fn cli_rejects_soft_hyphen_alm_mvs_and_invisible_math_labels() {
    for bad in [
        "Alice\u{00AD}Test",
        "Alice\u{061C}Test",
        "Alice\u{180E}Test",
        "Alice\u{2060}Test",
        "Alice\u{2063}Test",
        "Alice\u{202E}Test",
    ] {
        let out = app_bin()
            .args(["--name", bad, "--play-mode", "story"])
            .output()
            .expect("run ef-game-app");
        assert!(
            !out.status.success(),
            "expected rejection for --name containing invisible/bidi control"
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("forbidden control, zero-width, or BiDi"),
            "unexpected stderr: {stderr}"
        );
    }
}

#[test]
fn cli_help_and_unknown_flag_fail_closed() {
    let help = app_bin().arg("--help").output().expect("run --help");
    assert!(help.status.success());
    let stdout = String::from_utf8_lossy(&help.stdout);
    assert!(stdout.contains("--play-mode"));
    assert!(stdout.contains("--desktop-visual-qa-dir"));

    let bad = app_bin()
        .arg("--g144-unknown-flag")
        .output()
        .expect("run unknown");
    assert!(!bad.status.success());
}
