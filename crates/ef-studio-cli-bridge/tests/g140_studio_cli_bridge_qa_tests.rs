#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use clap::{CommandFactory, Parser};
use ef_studio_cli_bridge::{
    BRIDGED_CRATE_NAMES, DEFAULT_TIMEOUT_MS, IPC_FRAME_HEADER_BYTES, InspectSceneArgs,
    IpcBoundsError, MAX_IPC_FRAME_BYTES, MAX_IPC_PAYLOAD_BYTES, MAX_TIMEOUT_MS, MIN_TIMEOUT_MS,
    STUDIO_IPC_BOUNDS_KANI_HARNESS_COUNT, ScopeArg, StudioBridgeError, StudioCli,
    StudioCliBridgeReport, StudioCommand, StudioCommandOutput, WORKFLOW_SIGNATURE_PREFIX,
    all_album_args, all_pace_args, build_default_studio_scene, clamp_ipc_frame_len_pure,
    clamp_timeout_ms_pure, dispatch_command, format_signature, is_request_timed_out_pure,
    run_studio_cli_bridge_showcase, run_studio_cli_bridge_showcase_json, select_card_inputs,
    validate_ipc_header_and_payload_pure, validate_timeout_ms_pure, verify_workflow_artifact,
};

#[test]
fn cli_dto_validation_subcommand_coverage_and_error_propagation() {
    StudioCli::command().debug_assert();

    assert_eq!(StudioCommand::ALL_NAMES.len(), 7);
    let unique_names: BTreeSet<&str> = StudioCommand::ALL_NAMES.iter().copied().collect();
    assert_eq!(unique_names.len(), 7);
    for name in StudioCommand::ALL_NAMES {
        assert!(name.is_ascii());
    }

    assert_eq!(all_album_args().len(), 5);
    assert_eq!(all_pace_args().len(), 3);

    let parsed = StudioCli::try_parse_from([
        "ef-studio",
        "--json",
        "inspect-scene",
        "--scene-id",
        "qa-stage",
    ])
    .expect("valid CLI parse");
    assert!(parsed.json);
    assert_eq!(parsed.command.name(), "inspect-scene");
    assert!(StudioCli::try_parse_from(["ef-studio", "nonexistent-cmd"]).is_err());

    assert_eq!(STUDIO_IPC_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_ipc_frame_len_pure(0), 1);
    assert_eq!(
        clamp_ipc_frame_len_pure(MAX_IPC_FRAME_BYTES + 1),
        MAX_IPC_FRAME_BYTES
    );
    assert_eq!(
        validate_ipc_header_and_payload_pure(0, 16, 16),
        Err(IpcBoundsError::ZeroHeader)
    );
    assert_eq!(
        validate_ipc_header_and_payload_pure(IPC_FRAME_HEADER_BYTES, 0, IPC_FRAME_HEADER_BYTES),
        Err(IpcBoundsError::EmptyPayload)
    );
    assert_eq!(
        validate_ipc_header_and_payload_pure(IPC_FRAME_HEADER_BYTES, usize::MAX, 1),
        Err(IpcBoundsError::LengthOverflow)
    );
    assert_eq!(
        validate_ipc_header_and_payload_pure(
            IPC_FRAME_HEADER_BYTES,
            MAX_IPC_PAYLOAD_BYTES + 1,
            MAX_IPC_FRAME_BYTES + 1,
        ),
        Err(IpcBoundsError::FrameTooLarge {
            len: MAX_IPC_FRAME_BYTES + 1,
            max: MAX_IPC_FRAME_BYTES,
        })
    );
    assert_eq!(
        validate_ipc_header_and_payload_pure(IPC_FRAME_HEADER_BYTES, 32, 39),
        Err(IpcBoundsError::FrameLengthMismatch {
            expected: 40,
            actual: 39,
        })
    );
    assert_eq!(
        validate_ipc_header_and_payload_pure(IPC_FRAME_HEADER_BYTES, 32, 40),
        Ok(32)
    );

    assert_eq!(clamp_timeout_ms_pure(0), MIN_TIMEOUT_MS);
    assert_eq!(
        clamp_timeout_ms_pure(DEFAULT_TIMEOUT_MS),
        DEFAULT_TIMEOUT_MS
    );
    assert_eq!(clamp_timeout_ms_pure(MAX_TIMEOUT_MS + 1), MAX_TIMEOUT_MS);
    assert!(validate_timeout_ms_pure(MIN_TIMEOUT_MS - 1).is_err());
    assert!(validate_timeout_ms_pure(MAX_TIMEOUT_MS + 1).is_err());
    assert_eq!(
        validate_timeout_ms_pure(DEFAULT_TIMEOUT_MS),
        Ok(DEFAULT_TIMEOUT_MS)
    );
    assert!(!is_request_timed_out_pure(
        DEFAULT_TIMEOUT_MS - 1,
        DEFAULT_TIMEOUT_MS
    ));
    assert!(is_request_timed_out_pure(
        DEFAULT_TIMEOUT_MS,
        DEFAULT_TIMEOUT_MS
    ));
}

#[test]
fn offline_by_default_scene_and_card_dispatch_are_deterministic() {
    assert_eq!(BRIDGED_CRATE_NAMES.len(), 7);
    for crate_name in BRIDGED_CRATE_NAMES {
        assert!(crate_name.is_ascii());
    }

    let scene_a = build_default_studio_scene("qa-scene");
    let scene_b = build_default_studio_scene("qa-scene");
    assert_eq!(scene_a, scene_b);

    let sample_a = select_card_inputs(ScopeArg::Sample);
    let sample_b = select_card_inputs(ScopeArg::Sample);
    assert_eq!(sample_a, sample_b);
    assert!(!sample_a.is_empty());

    let cmd = StudioCommand::InspectScene(InspectSceneArgs {
        scene_id: "qa-scene".to_owned(),
        scene_file: None,
        select: None,
        include_properties: false,
    });
    let out_a = dispatch_command(&cmd).expect("offline inspect-scene a");
    let out_b = dispatch_command(&cmd).expect("offline inspect-scene b");
    assert!(matches!(out_a, StudioCommandOutput::InspectScene(_)));
    assert_eq!(out_a, out_b);
}

#[test]
fn showcase_artifact_signature_verification_and_determinism() {
    let report_a = run_studio_cli_bridge_showcase();
    let report_b = run_studio_cli_bridge_showcase();
    assert_eq!(report_a.workflow_id, report_b.workflow_id);
    assert_eq!(
        report_a.workflow_manifest_digest,
        report_b.workflow_manifest_digest
    );
    assert_eq!(report_a.workflow_signature, report_b.workflow_signature);
    assert_eq!(
        report_a.artifact.canonical_normalized(),
        report_b.artifact.canonical_normalized()
    );
    assert_eq!(report_a.bridged_crate_count, 7);
    assert_eq!(report_a.subcommand_count, 7);
    assert!(report_a.workflow_verified_pass);
    assert!(report_a.vfx_all_skip_non_blocking);
    assert_ne!(report_a.workflow_manifest_digest, 0);

    let expected_sig = format_signature(report_a.workflow_manifest_digest);
    assert!(expected_sig.starts_with(WORKFLOW_SIGNATURE_PREFIX));
    assert_eq!(report_a.workflow_signature, expected_sig);

    assert!(verify_workflow_artifact(&report_a.artifact).is_ok());

    let mut tampered = report_a.artifact.clone();
    tampered.manifest_digest ^= 1;
    assert!(matches!(
        verify_workflow_artifact(&tampered),
        Err(StudioBridgeError::ManifestDigestMismatch { .. })
    ));

    let json_a = run_studio_cli_bridge_showcase_json().expect("showcase json a");
    assert!(json_a.is_ascii());

    let restored: StudioCliBridgeReport =
        serde_json::from_str(&json_a).expect("deserialize report");
    assert_eq!(
        restored.artifact.canonical_normalized(),
        report_a.artifact.canonical_normalized()
    );
    assert_eq!(
        restored.workflow_manifest_digest,
        report_a.workflow_manifest_digest
    );
    assert_eq!(restored.workflow_signature, report_a.workflow_signature);
}
