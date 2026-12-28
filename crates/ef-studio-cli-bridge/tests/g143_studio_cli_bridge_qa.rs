//! Targeted QA regression tests for Studio CLI bridge IPC frame/timeout bounds,
//! argument/flag validation, workflow artifact verification, and pure-ASCII diagnostics.
#![forbid(unsafe_code)]

use ef_studio_cli_bridge::{
    DEFAULT_TIMEOUT_MS, IPC_FRAME_HEADER_BYTES, IpcBoundsError, MAX_IPC_FRAME_BYTES,
    MAX_TIMEOUT_MS, MIN_TIMEOUT_MS, StudioBridgeError, StudioCli, clamp_ipc_frame_len_pure,
    clamp_timeout_ms_pure, execute_workflow, is_request_timed_out_pure,
    run_studio_cli_bridge_showcase, run_studio_cli_bridge_showcase_json,
    validate_ipc_header_and_payload_pure, validate_timeout_ms_pure, verify_workflow_artifact,
};

#[test]
fn ipc_frame_and_timeout_bounds_fail_closed() {
    assert_eq!(clamp_ipc_frame_len_pure(0), 1);
    assert_eq!(
        clamp_ipc_frame_len_pure(MAX_IPC_FRAME_BYTES + 100),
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
        validate_ipc_header_and_payload_pure(usize::MAX, 1, usize::MAX),
        Err(IpcBoundsError::LengthOverflow)
    );
    assert!(matches!(
        validate_ipc_header_and_payload_pure(IPC_FRAME_HEADER_BYTES, MAX_IPC_FRAME_BYTES, 16),
        Err(IpcBoundsError::FrameTooLarge { .. })
    ));
    assert!(matches!(
        validate_ipc_header_and_payload_pure(IPC_FRAME_HEADER_BYTES, 32, 39),
        Err(IpcBoundsError::FrameLengthMismatch {
            expected: 40,
            actual: 39,
        })
    ));
    assert_eq!(
        validate_ipc_header_and_payload_pure(IPC_FRAME_HEADER_BYTES, 32, 40),
        Ok(32)
    );

    assert_eq!(clamp_timeout_ms_pure(0), MIN_TIMEOUT_MS);
    assert_eq!(clamp_timeout_ms_pure(MAX_TIMEOUT_MS + 1), MAX_TIMEOUT_MS);
    assert_eq!(
        validate_timeout_ms_pure(DEFAULT_TIMEOUT_MS),
        Ok(DEFAULT_TIMEOUT_MS)
    );
    assert!(matches!(
        validate_timeout_ms_pure(MIN_TIMEOUT_MS - 1),
        Err(IpcBoundsError::TimeoutTooShort { .. })
    ));
    assert!(matches!(
        validate_timeout_ms_pure(MAX_TIMEOUT_MS + 1),
        Err(IpcBoundsError::TimeoutTooLong { .. })
    ));
    assert!(!is_request_timed_out_pure(MIN_TIMEOUT_MS - 1, 0));
    assert!(is_request_timed_out_pure(MIN_TIMEOUT_MS, 0));
}

#[test]
fn cli_bridge_workflow_artifact_tamper_rejection_and_ascii_diagnostics() {
    // Showcase deterministic digests and JSON are identical across runs (wall_elapsed_us varies).
    let rep_a = run_studio_cli_bridge_showcase();
    let rep_b = run_studio_cli_bridge_showcase();
    assert_eq!(
        rep_a.workflow_manifest_digest,
        rep_b.workflow_manifest_digest
    );
    assert_eq!(rep_a.workflow_signature, rep_b.workflow_signature);
    assert_eq!(rep_a.total_baked_bytes, rep_b.total_baked_bytes);
    assert_eq!(rep_a.scene.scene_digest, rep_b.scene.scene_digest);
    assert_eq!(
        rep_a
            .artifact
            .stages
            .iter()
            .map(|s| (s.stage, s.status, s.stage_digest))
            .collect::<Vec<_>>(),
        rep_b
            .artifact
            .stages
            .iter()
            .map(|s| (s.stage, s.status, s.stage_digest))
            .collect::<Vec<_>>()
    );
    let json = run_studio_cli_bridge_showcase_json().expect("showcase json");
    assert!(json.is_ascii());

    // Direct StudioCli command construction and workflow verification.
    let _ = std::any::type_name::<StudioCli>();
    let artifact = execute_workflow(&ef_studio_cli_bridge::RunWorkflowArgs {
        workflow_id: "g143-qa-workflow".to_owned(),
        set_code: "PEN".to_owned(),
        scope: ef_studio_cli_bridge::ScopeArg::Sample,
        profile: ef_studio_cli_bridge::ProfileArg::Commercial,
        pace: ef_studio_cli_bridge::PaceArg::FastTurbo,
        album: ef_studio_cli_bridge::AlbumArg::Pnc,
        out_dir: None,
        manifest_out: None,
        strict_commercial: true,
    })
    .expect("workflow succeeds");
    assert!(verify_workflow_artifact(&artifact).is_ok());

    let mut tampered = artifact;
    tampered.signature = "EFSTUDIO:0000000000000000".to_owned();
    let err = verify_workflow_artifact(&tampered).expect_err("tampered signature must fail");
    assert!(matches!(
        err,
        StudioBridgeError::ManifestSignatureMismatch { .. }
            | StudioBridgeError::ManifestDigestMismatch { .. }
    ));
    assert!(err.to_string().is_ascii());
}
