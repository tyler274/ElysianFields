//! Integration tests for G77 & G78 mounted crates in `ef-wasm-web-client`.

#![forbid(unsafe_code)]

use ef_wasm_web_client::{WasmArenaController, WasmCommand};

#[test]
fn g77_g78_initial_snapshot_mounts_all_six_crates() {
    let ctrl = WasmArenaController::new();
    let snap = ctrl.snapshot();

    assert!(snap.synergy.edge_count > 0);
    assert!(!snap.synergy.present_combo_names.is_empty());
    assert!(snap.profile.total_matches >= 3);
    assert_eq!(snap.shortcuts_a11y.conflict_count, 0);
    assert_eq!(snap.shortcuts_a11y.radial_wedge_count, 8);
    assert!(snap.share_diff.before_share_code.starts_with("EFDECK1:"));
    assert!(snap.share_diff.crc_verified);
    assert!(snap.table_chat.leak_audit_passed);
    assert_eq!(snap.stem_mixer.channels.len(), 7);
    assert!(snap.stem_mixer.compliant);
}

#[test]
fn g77_g78_commands_and_chat_redaction_work_end_to_end() {
    let mut ctrl = WasmArenaController::new();

    let s0 = ctrl.handle_command(WasmCommand::SetChatViewer { seat: Some(0) });
    assert!(s0.table_chat.leak_audit_passed);
    assert!(
        s0.table_chat
            .entries
            .iter()
            .any(|e| e.text.contains("Secret whisper"))
    );
    assert!(
        !s0.table_chat
            .entries
            .iter()
            .any(|e| e.text.contains("Secret alliance"))
    );

    let spec = ctrl.handle_command(WasmCommand::SetChatViewer { seat: None });
    assert!(spec.table_chat.leak_audit_passed);
    assert!(
        !spec
            .table_chat
            .entries
            .iter()
            .any(|e| e.text.contains("Secret whisper") || e.text.contains("Secret alliance"))
    );

    let stub = ctrl.handle_command(WasmCommand::ToggleChatPrivacy);
    assert!(stub.table_chat.leak_audit_passed);
    assert!(stub.table_chat.entries.iter().any(|e| e.redacted));

    let callout = ctrl.handle_command(WasmCommand::SendChatCallout {
        callout: "truce".to_owned(),
    });
    assert!(callout.table_chat.leak_audit_passed);

    let prof = ctrl.handle_command(WasmCommand::CycleProfileMode);
    assert_ne!(prof.profile.mode_filter, "all");

    let a11y = ctrl.handle_command(WasmCommand::CycleColorblindMode);
    assert_ne!(a11y.shortcuts_a11y.colorblind_mode, "HighContrast");

    let sd = ctrl.handle_command(WasmCommand::VerifyShareCodes);
    assert!(sd.share_diff.crc_verified);

    let preset = ctrl.handle_command(WasmCommand::SetMixerPreset {
        preset: "late_night".to_owned(),
    });
    assert_eq!(preset.stem_mixer.active_preset, "late_night");
    assert!(preset.stem_mixer.compliant);

    let muted = ctrl.handle_command(WasmCommand::ToggleStemMute {
        channel: "music".to_owned(),
    });
    assert!(
        muted
            .stem_mixer
            .channels
            .iter()
            .any(|c| c.channel_id == "music" && c.muted)
    );

    let skip = ctrl.handle_command(WasmCommand::ToggleMixerInstantSkip);
    assert!(!skip.stem_mixer.instant_skip_a11y);

    let nc = ctrl.handle_command(WasmCommand::ToggleMixerProfile);
    assert_eq!(nc.stem_mixer.profile, "non_commercial");
    let com = ctrl.handle_command(WasmCommand::ToggleMixerProfile);
    assert_eq!(com.stem_mixer.profile, "commercial");
    assert!(com.stem_mixer.compliant);
}

#[test]
fn g77_g78_json_snapshot_contains_no_spoiler_token() {
    let ctrl = WasmArenaController::new();
    let json = ctrl.snapshot_json().to_ascii_lowercase();
    let spoiler = ["nihi", "lux"].concat();
    assert!(!json.contains(&spoiler));
}
