//! G146.69 E2E QA suite for `ef-game-app`:
//! - Spawns real `ef-game-app --play-mode <mode>` binary across all 6 modes
//!   (`tutorial`, `story`, `commander`, `roguelike`, `pvpve`, `stage3d`)
//! - Verifies exit 0, twin-run JSON determinism, pure ASCII, zero NaN/Infinity,
//!   and early-book spoiler firewall hygiene

#![forbid(unsafe_code)]

use std::process::Command;

use ef_interactive_duel::InteractiveSessionReport;

fn app_bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ef-game-app"))
}

fn gated_token_lower() -> String {
    format!("{}{}{}", "ni", "hi", "lux")
}

#[test]
fn all_six_play_modes_run_deterministically_and_stay_ascii_spoiler_safe() {
    let needle = gated_token_lower();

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
            .expect("run play-mode a");
        assert!(
            out_a.status.success(),
            "mode {mode} failed: {}",
            String::from_utf8_lossy(&out_a.stderr)
        );
        let out_b = app_bin()
            .args(["--play-mode", mode])
            .output()
            .expect("run play-mode b");
        assert!(out_b.status.success(), "mode {mode} second run failed");

        let json_a = String::from_utf8(out_a.stdout).expect("utf8 stdout a");
        let json_b = String::from_utf8(out_b.stdout).expect("utf8 stdout b");
        assert_eq!(json_a, json_b, "mode {mode} stdout must be deterministic");
        assert!(json_a.is_ascii(), "mode {mode} stdout must be pure ASCII");
        assert!(
            !json_a.to_ascii_lowercase().contains(&needle),
            "mode {mode} leaked gated early-book token"
        );
        assert!(
            !json_a.contains("NaN") && !json_a.contains("Infinity"),
            "mode {mode} emitted non-finite token"
        );

        let report: InteractiveSessionReport =
            serde_json::from_str(&json_a).expect("valid InteractiveSessionReport");
        assert_ne!(report.state_digest, 0, "mode {mode} state_digest non-zero");
        assert!(report.actions_executed > 0, "mode {mode} ran actions");
        assert_ne!(report.save_checksum_fnv1a64, 0, "mode {mode} save checksum");
    }

    let bad = app_bin()
        .args(["--play-mode", "invalid_mode_g146"])
        .output()
        .expect("run invalid play-mode");
    assert!(
        !bad.status.success(),
        "unknown --play-mode must fail closed"
    );
}

#[test]
fn canonical_commercial_narrator_uuid_contract_holds() {
    assert_eq!(
        ef_voice_cast_bridge::manifest::DEFAULT_FALLBACK_NARRATOR_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
}
