#![forbid(unsafe_code)]

//! Targeted CLI audit regression tests for file-size caps, script action caps,
//! and BiDi/control-character rejection on `--name` and `--deck`.

use std::fs;
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ef-game-app"))
}

#[test]
fn cli_rejects_bidi_and_empty_player_name_or_deck_id() {
    let bidi = bin()
        .args(["--gui", "--name", "alice\u{202E}bob"])
        .output()
        .expect("run ef-game-app");
    assert_eq!(bidi.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&bidi.stderr);
    assert!(stderr.contains("--name"), "unexpected stderr: {stderr}");

    let blank_deck = bin()
        .args(["--gui", "--deck", "   "])
        .output()
        .expect("run ef-game-app");
    assert_eq!(blank_deck.status.code(), Some(2));
    let stderr2 = String::from_utf8_lossy(&blank_deck.stderr);
    assert!(stderr2.contains("--deck"), "unexpected stderr: {stderr2}");
}

#[test]
fn cli_rejects_oversized_decklist_file() {
    let path = std::env::temp_dir().join(format!("ef_g140_big_deck_{}.txt", std::process::id()));
    let content = vec![b'a'; 4 * 1024 * 1024 + 16];
    fs::write(&path, &content).expect("write oversized decklist");

    let output = bin()
        .args(["--import-deck", path.to_str().expect("utf8 path")])
        .output()
        .expect("run ef-game-app");
    let _ = fs::remove_file(&path);

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("exceeds max cap"),
        "unexpected stderr: {stderr}"
    );
}

#[test]
fn cli_rejects_oversized_script_file_and_excess_actions() {
    let big_path =
        std::env::temp_dir().join(format!("ef_g140_big_script_{}.json", std::process::id()));
    let big_content = vec![b' '; 1024 * 1024 + 16];
    fs::write(&big_path, &big_content).expect("write oversized script");

    let big_out = bin()
        .args([
            "--play-mode",
            "tutorial",
            "--script",
            big_path.to_str().expect("utf8 path"),
        ])
        .output()
        .expect("run ef-game-app");
    let _ = fs::remove_file(&big_path);

    assert!(!big_out.status.success());
    let stderr = String::from_utf8_lossy(&big_out.stderr);
    assert!(
        stderr.contains("exceeds max cap"),
        "unexpected stderr: {stderr}"
    );

    let many_path =
        std::env::temp_dir().join(format!("ef_g140_many_actions_{}.json", std::process::id()));
    let item = r#"{"action_id":"pass"}"#;
    let payload = format!("[{}]", vec![item; 257].join(","));
    fs::write(&many_path, payload).expect("write many-action script");

    let many_out = bin()
        .args([
            "--play-mode",
            "tutorial",
            "--script",
            many_path.to_str().expect("utf8 path"),
        ])
        .output()
        .expect("run ef-game-app");
    let _ = fs::remove_file(&many_path);

    assert!(!many_out.status.success());
    let stderr2 = String::from_utf8_lossy(&many_out.stderr);
    assert!(
        stderr2.contains("exceeding max cap"),
        "unexpected stderr: {stderr2}"
    );
}
