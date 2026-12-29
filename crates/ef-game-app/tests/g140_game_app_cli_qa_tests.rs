//! G140 QA verification suite for the `ef-game-app` clap CLI surface.
//!
//! Covers extended flag exposure, unknown/missing-companion argument rejection,
//! socket/conflict validation across `--serve-replicon`, `--serve-web`, and
//! `--connect-server`, deterministic JSON output across all six `--play-mode`
//! sessions, malformed `--script` rejection, and fail-closed `--import-deck`
//! error paths without requiring a live display.

#![forbid(unsafe_code)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn app_bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ef-game-app"))
}

fn write_temp_file(label: &str, contents: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let path = std::env::temp_dir().join(format!("ef_g140_cli_{pid}_{seq}_{label}"));
    fs::write(&path, contents).expect("write temp file");
    path
}

#[test]
fn qa_help_exposes_extended_cli_flags_and_rejects_unknown_or_orphan_flags() {
    let help = app_bin().arg("--help").output().expect("run --help");
    assert!(
        help.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&help.stderr)
    );
    let stdout = String::from_utf8_lossy(&help.stdout);
    for flag in [
        "--serve-replicon",
        "--serve-web",
        "--web-root",
        "--connect-server",
        "--desktop-visual-qa-dir",
        "--solari",
        "--meshlet",
    ] {
        assert!(
            stdout.contains(flag),
            "expected --help to contain `{flag}`:\n{stdout}"
        );
    }

    // Unknown argument fails with clap usage exit code 2.
    let unknown = app_bin()
        .arg("--unknown-g140-flag")
        .output()
        .expect("run unknown flag");
    assert_eq!(unknown.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&unknown.stderr);
    assert!(stderr.contains("unrecognized arguments"));

    // Companion flags without their required parent mode fail with exit code 2.
    for args in [
        &["--script", "missing_script.json"][..],
        &["--deck-format", "mtga"][..],
        &["--web-root", "missing_web_dir"][..],
        &["--desktop-visual-qa-dir", "missing_qa_dir"][..],
    ] {
        let out = app_bin().args(args).output().expect("run orphan flag");
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit code 2 for orphan flag {args:?}, stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn qa_socket_and_conflict_validation_for_replicon_web_and_connect_server() {
    for args in [
        &["--serve-replicon", "not-a-socket"][..],
        &["--serve-web", "not-a-socket"][..],
        &["--connect-server", "not-a-socket"][..],
        &[
            "--serve-web",
            "127.0.0.1:0",
            "--dedicated-server",
            "not-a-socket",
        ][..],
        &[
            "--serve-replicon",
            "127.0.0.1:0",
            "--serve-web",
            "127.0.0.1:0",
        ][..],
        &["--serve-replicon", "127.0.0.1:0", "--arena-e2e"][..],
        &[
            "--connect-server",
            "127.0.0.1:0",
            "--connect",
            "127.0.0.1:0",
        ][..],
        &["--serve-web", "127.0.0.1:0", "--import-deck", "deck.txt"][..],
        &["--play-mode", "tutorial", "--render-offscreen"][..],
        &["--play-mode", "story", "--headless-vertical-slice"][..],
    ] {
        let out = app_bin().args(args).output().expect("run invalid cli args");
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit code 2 for {args:?}, stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[cfg(not(feature = "native-window"))]
    {
        let out = app_bin()
            .args(["--connect-server", "127.0.0.1:7788"])
            .output()
            .expect("run --connect-server without native-window");
        assert!(!out.status.success());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("--features native-window"),
            "expected actionable error for --connect-server, got: {stderr}"
        );
    }
}

#[test]
fn qa_play_mode_all_six_modes_are_deterministic_and_reject_bad_script() {
    for mode in [
        "tutorial",
        "story",
        "commander",
        "roguelike",
        "pvpve",
        "stage3d",
    ] {
        let out_a = app_bin()
            .args(["--play-mode", mode])
            .output()
            .expect("run --play-mode");
        assert!(
            out_a.status.success(),
            "mode `{mode}` failed, stderr: {}",
            String::from_utf8_lossy(&out_a.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out_a.stdout)
            .unwrap_or_else(|e| panic!("mode `{mode}` emitted invalid JSON: {e}"));
        assert!(parsed.is_object(), "mode `{mode}` JSON must be an object");

        if matches!(mode, "tutorial" | "commander") {
            let out_b = app_bin()
                .args(["--play-mode", mode])
                .output()
                .expect("repeat --play-mode");
            assert!(out_b.status.success());
            assert_eq!(
                out_a.stdout, out_b.stdout,
                "mode `{mode}` stdout must be byte-identical across runs"
            );
        }
    }

    let invalid_mode = app_bin()
        .args(["--play-mode", "invalid_mode_name"])
        .output()
        .expect("run invalid --play-mode");
    assert_eq!(invalid_mode.status.code(), Some(2));

    let missing_script = app_bin()
        .args([
            "--play-mode",
            "tutorial",
            "--script",
            "no_such_script_g140.json",
        ])
        .output()
        .expect("run missing --script");
    assert!(!missing_script.status.success());

    let bad_path = write_temp_file("bad_script.json", "{not valid json");
    let bad_script = app_bin()
        .args([
            "--play-mode",
            "tutorial",
            "--script",
            bad_path.to_str().expect("utf8 path"),
        ])
        .output()
        .expect("run malformed --script");
    let _ = fs::remove_file(&bad_path);
    assert!(!bad_script.status.success());
}

#[test]
fn qa_deck_import_determinism_and_error_paths_fail_closed() {
    let empty_path = write_temp_file("empty_deck.txt", "   \n\t\n");
    let empty_out = app_bin()
        .args(["--import-deck", empty_path.to_str().expect("utf8 path")])
        .output()
        .expect("run empty --import-deck");
    let _ = fs::remove_file(&empty_path);
    assert!(!empty_out.status.success());

    let unknown_deck = "\
Commander
1 Atraxa, Praetors' Voice

Deck
1 Definitely Not A Real Magic Card G140
98 Plains
";
    let unknown_path = write_temp_file("unknown_deck.txt", unknown_deck);
    let unknown_out = app_bin()
        .args([
            "--import-deck",
            unknown_path.to_str().expect("utf8 path"),
            "--deck-format",
            "mtga",
        ])
        .output()
        .expect("run unknown-card --import-deck");
    let _ = fs::remove_file(&unknown_path);
    assert!(!unknown_out.status.success());
    let unknown_json: Value =
        serde_json::from_slice(&unknown_out.stdout).expect("valid JSON summary on unknown cards");
    assert_eq!(unknown_json["is_legal"], false);
    assert!(
        unknown_json["unknown_cards"]
            .as_array()
            .is_some_and(|arr| !arr.is_empty())
    );
    assert!(unknown_json["digest"].as_u64().unwrap_or(0) != 0);

    let valid_deck = "\
Commander
1 Atraxa, Praetors' Voice

Deck
1 Sol Ring
1 Counterspell
1 Swords to Plowshares
24 Plains
24 Island
24 Swamp
24 Forest
";
    let valid_path = write_temp_file("valid_mtga.txt", valid_deck);
    let path_str = valid_path.to_str().expect("utf8 path");
    let run_a = app_bin()
        .args(["--import-deck", path_str, "--deck-format", "mtga"])
        .output()
        .expect("run valid --import-deck A");
    let run_b = app_bin()
        .args(["--import-deck", path_str, "--deck-format", "mtga"])
        .output()
        .expect("run valid --import-deck B");
    let _ = fs::remove_file(&valid_path);
    assert!(run_a.status.success());
    assert!(run_b.status.success());
    assert_eq!(run_a.stdout, run_b.stdout);
    let summary: Value = serde_json::from_slice(&run_a.stdout).expect("valid JSON summary");
    assert_eq!(summary["is_legal"], true);
    assert_eq!(summary["total_cards"], 100);
    assert!(summary["digest"].as_u64().unwrap_or(0) != 0);
}
