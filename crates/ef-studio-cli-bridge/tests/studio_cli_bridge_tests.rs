//! Integration tests for the declarative `clap 4.6` Asset Studio CLI bridge,
//! deterministic manifest signing, rollback safety, and showcase reporting.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::{CommandFactory, Parser};
use ef_asset_pipeline::DistributionProfile;
use ef_audio_director::MusicState;
use ef_studio_cli_bridge::{
    AlbumArg, PaceArg, ProfileArg, RunWorkflowArgs, ScopeArg, StageStatus, StudioBridgeError,
    StudioCli, StudioCliBridgeReport, StudioCommand, StudioCommandOutput, WorkflowStageId,
    build_default_studio_scene, dispatch_command, execute_workflow,
    execute_workflow_capturing_rollback, run_studio_cli_bridge_showcase,
    run_studio_cli_bridge_showcase_json, verify_workflow_artifact,
};

fn unique_temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "ef-studio-cli-bridge-{label}-{}-{nanos}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn clap_debug_assert_passes() {
    StudioCli::command().debug_assert();
}

#[test]
fn parse_inspect_scene_subcommand_with_global_json_before() {
    let cli = StudioCli::try_parse_from([
        "ef-studio",
        "--json",
        "inspect-scene",
        "--scene-id",
        "pen-stage",
        "--select",
        "cam_main",
        "--include-properties",
    ])
    .expect("parse inspect-scene");

    assert!(cli.json);
    assert_eq!(cli.command.name(), "inspect-scene");
    match cli.command {
        StudioCommand::InspectScene(args) => {
            assert_eq!(args.scene_id, "pen-stage");
            assert_eq!(args.select.as_deref(), Some("cam_main"));
            assert!(args.include_properties);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn parse_bake_assets_subcommand_with_global_json_after() {
    let cli = StudioCli::try_parse_from([
        "ef-studio",
        "bake-assets",
        "--set-code",
        "PEN",
        "--scope",
        "mythics",
        "--art-width",
        "96",
        "--art-height",
        "128",
        "--vrm-scale",
        "1.72",
        "--sample-rate-hz",
        "48000",
        "--profile",
        "commercial",
        "--json",
    ])
    .expect("parse bake-assets");

    assert!(cli.json);
    assert_eq!(cli.command.name(), "bake-assets");
    match cli.command {
        StudioCommand::BakeAssets(args) => {
            assert_eq!(args.scope, ScopeArg::Mythics);
            assert_eq!(args.art_width, 96);
            assert_eq!(args.art_height, 128);
            assert_eq!(args.sample_rate_hz, 48_000);
            assert_eq!(args.profile, ProfileArg::Commercial);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn parse_validate_rig_subcommand() {
    let cli = StudioCli::try_parse_from([
        "ef-studio",
        "validate-rig",
        "--scale",
        "1.65",
        "--gesture",
        "nod",
        "--sample-time-secs",
        "0.25",
        "--max-bones",
        "24",
        "--require-capsules",
    ])
    .expect("parse validate-rig");

    assert_eq!(cli.command.name(), "validate-rig");
    match cli.command {
        StudioCommand::ValidateRig(args) => {
            assert_eq!(args.gesture, "nod");
            assert_eq!(args.max_bones, 24);
            assert!(args.require_capsules);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn parse_preview_vfx_subcommand() {
    let cli = StudioCli::try_parse_from([
        "ef-studio",
        "preview-vfx",
        "--kind",
        "boss-phase-two-transition",
        "--pace",
        "instant-tactical-skip",
        "--object-id",
        "99",
        "--step-ms",
        "100",
    ])
    .expect("parse preview-vfx");

    assert_eq!(cli.command.name(), "preview-vfx");
    match cli.command {
        StudioCommand::PreviewVfx(args) => {
            assert_eq!(args.pace, PaceArg::InstantTacticalSkip);
            assert_eq!(args.object_id, 99);
            assert_eq!(args.step_ms, 100);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn parse_cue_audio_subcommand() {
    let cli = StudioCli::try_parse_from([
        "ef-studio",
        "cue-audio",
        "--album",
        "amp",
        "--profile",
        "commercial",
        "--voice-duration-ms",
        "750",
        "--include-unbacked-clone",
    ])
    .expect("parse cue-audio");

    assert_eq!(cli.command.name(), "cue-audio");
    match cli.command {
        StudioCommand::CueAudio(args) => {
            assert_eq!(args.album, AlbumArg::Amp);
            assert_eq!(args.profile, ProfileArg::Commercial);
            assert_eq!(args.voice_duration_ms, 750);
            assert!(args.include_unbacked_clone);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn parse_check_card_bundle_subcommand() {
    let cli = StudioCli::try_parse_from([
        "ef-studio",
        "check-card-bundle",
        "--set-code",
        "PEN",
        "--scope",
        "sample",
        "--profile",
        "non-commercial",
        "--thumb-width",
        "64",
        "--thumb-height",
        "90",
        "--max-atlas-dim",
        "512",
    ])
    .expect("parse check-card-bundle");

    assert_eq!(cli.command.name(), "check-card-bundle");
    match cli.command {
        StudioCommand::CheckCardBundle(args) => {
            assert_eq!(args.max_atlas_dim, 512);
            assert_eq!(args.profile, ProfileArg::NonCommercial);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn parse_run_workflow_subcommand() {
    let cli = StudioCli::try_parse_from([
        "ef-studio",
        "run-workflow",
        "--workflow-id",
        "wf-ci-001",
        "--set-code",
        "PEN",
        "--scope",
        "sample",
        "--profile",
        "commercial",
        "--pace",
        "fast-turbo",
        "--album",
        "xlu",
        "--strict-commercial",
    ])
    .expect("parse run-workflow");

    assert_eq!(cli.command.name(), "run-workflow");
    match cli.command {
        StudioCommand::RunWorkflow(args) => {
            assert_eq!(args.workflow_id, "wf-ci-001");
            assert_eq!(args.album, AlbumArg::Xlu);
            assert!(args.strict_commercial);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn reject_invalid_cli_subcommand_and_enum_values() {
    assert!(StudioCli::try_parse_from(["ef-studio", "does-not-exist"]).is_err());
    assert!(StudioCli::try_parse_from(["ef-studio", "cue-audio", "--album", "bogus"]).is_err());
    assert!(
        StudioCli::try_parse_from(["ef-studio", "preview-vfx", "--pace", "ludicrous"]).is_err()
    );
    assert!(StudioCli::try_parse_from(["ef-studio", "bake-assets", "--art-width", "abc"]).is_err());
    assert!(StudioCli::try_parse_from(["ef-studio", "run-workflow", "--unknown-flag"]).is_err());
}

#[test]
fn all_seven_subcommands_are_listed_and_dispatchable() {
    assert_eq!(StudioCommand::ALL_NAMES.len(), 7);

    let invocations = [
        vec!["ef-studio", "inspect-scene", "--include-properties"],
        vec![
            "ef-studio",
            "validate-rig",
            "--require-capsules",
            "--gesture",
            "wave",
        ],
        vec!["ef-studio", "check-card-bundle", "--scope", "sample"],
        vec!["ef-studio", "bake-assets", "--scope", "sample"],
        vec![
            "ef-studio",
            "preview-vfx",
            "--kind",
            "mythic-etb-cut-in",
            "--pace",
            "instant-tactical-skip",
        ],
        vec!["ef-studio", "cue-audio", "--profile", "commercial"],
        vec![
            "ef-studio",
            "run-workflow",
            "--workflow-id",
            "dispatch-all-test",
        ],
    ];

    for argv in invocations {
        let cli = StudioCli::try_parse_from(argv).expect("valid invocation");
        let output = dispatch_command(&cli.command).expect("dispatch succeeds");
        match (&cli.command, output) {
            (StudioCommand::InspectScene(_), StudioCommandOutput::InspectScene(o)) => {
                assert!(o.valid);
                assert_eq!(o.node_count, 6);
                assert!(o.selected_property_count > 0);
            }
            (StudioCommand::ValidateRig(_), StudioCommandOutput::ValidateRig(o)) => {
                assert!(o.valid);
                assert_eq!(o.bone_count, 19);
                assert!(o.collider_capsule_count >= 8);
            }
            (StudioCommand::CheckCardBundle(_), StudioCommandOutput::CheckCardBundle(o)) => {
                assert!(o.passed);
                assert!(o.card_count > 0);
                assert!(o.atlas_width.is_power_of_two());
                assert!(o.atlas_height.is_power_of_two());
            }
            (StudioCommand::BakeAssets(_), StudioCommandOutput::BakeAssets(o)) => {
                assert!(o.validation_passed);
                assert!(o.key_art_bundles > 0);
                assert!(o.total_bytes > 0);
            }
            (StudioCommand::PreviewVfx(_), StudioCommandOutput::PreviewVfx(o)) => {
                assert!(o.valid);
                assert_eq!(o.blocking_duration_ms, 0);
                assert!(o.keyframe_count > 0);
            }
            (StudioCommand::CueAudio(_), StudioCommandOutput::CueAudio(o)) => {
                assert!(o.gate_passed);
                assert_eq!(o.final_music_state, MusicState::VictoryFanfare);
                assert!(o.ducked_music_gain_db <= -5.5);
                assert!((o.recovered_music_gain_db - 0.0).abs() < 1e-3);
            }
            (StudioCommand::RunWorkflow(_), StudioCommandOutput::RunWorkflow(a)) => {
                assert!(a.passed);
                verify_workflow_artifact(&a).expect("signed artifact verifies");
            }
            _ => panic!("mismatched command output variant"),
        }
    }
}

#[test]
fn inspect_scene_loads_serialized_scene_file_and_rejects_empty_id() {
    let dir = unique_temp_dir("scene-file");
    fs::create_dir_all(&dir).expect("create temp dir");
    let path = dir.join("scene.json");
    let doc = build_default_studio_scene("custom-file-scene");
    fs::write(&path, serde_json::to_string(&doc).expect("serialize")).expect("write scene");

    let cli = StudioCli::try_parse_from([
        "ef-studio",
        "inspect-scene",
        "--scene-file",
        path.to_str().expect("utf8 path"),
        "--select",
        "light_key",
        "--include-properties",
    ])
    .expect("parse scene-file");

    let out = dispatch_command(&cli.command).expect("inspect file succeeds");
    match out {
        StudioCommandOutput::InspectScene(s) => {
            assert_eq!(s.scene_id, "custom-file-scene");
            assert_eq!(s.selected_node_id.as_deref(), Some("light_key"));
            assert_eq!(s.selected_property_count, 1);
        }
        other => panic!("unexpected output: {other:?}"),
    }

    let bad = StudioCli::try_parse_from(["ef-studio", "inspect-scene", "--scene-id", "   "])
        .expect("parse empty id");
    assert!(matches!(
        dispatch_command(&bad.command),
        Err(StudioBridgeError::InvalidArgument { field, .. }) if field == "scene_id"
    ));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn semantic_validation_rejects_zero_and_negative_numeric_args() {
    let bad_rig = StudioCli::try_parse_from(["ef-studio", "validate-rig", "--scale", "0"])
        .expect("parse bad rig");
    assert!(matches!(
        dispatch_command(&bad_rig.command),
        Err(StudioBridgeError::InvalidArgument { field, .. }) if field == "scale"
    ));

    let bad_bake = StudioCli::try_parse_from(["ef-studio", "bake-assets", "--art-width", "0"])
        .expect("parse bad bake");
    assert!(matches!(
        dispatch_command(&bad_bake.command),
        Err(StudioBridgeError::InvalidArgument { field, .. }) if field == "art_dimensions"
    ));

    let bad_vfx = StudioCli::try_parse_from(["ef-studio", "preview-vfx", "--step-ms", "0"])
        .expect("parse bad vfx");
    assert!(matches!(
        dispatch_command(&bad_vfx.command),
        Err(StudioBridgeError::InvalidArgument { field, .. }) if field == "step_ms"
    ));

    let bad_wf = StudioCli::try_parse_from(["ef-studio", "run-workflow", "--workflow-id", ""])
        .expect("parse bad wf");
    assert!(matches!(
        dispatch_command(&bad_wf.command),
        Err(StudioBridgeError::InvalidArgument { field, .. }) if field == "workflow_id"
    ));
}

#[test]
fn workflow_manifest_is_deterministic_across_repeated_runs() {
    let args = RunWorkflowArgs {
        workflow_id: "determinism-check".to_owned(),
        set_code: "PEN".to_owned(),
        scope: ScopeArg::Sample,
        profile: ProfileArg::NonCommercial,
        pace: PaceArg::FastTurbo,
        album: AlbumArg::Pnc,
        out_dir: None,
        manifest_out: None,
        strict_commercial: false,
    };

    let first = execute_workflow(&args).expect("first workflow run");
    let second = execute_workflow(&args).expect("second workflow run");

    assert_eq!(first.manifest_digest, second.manifest_digest);
    assert_eq!(first.signature, second.signature);
    assert_eq!(first.canonical_normalized(), second.canonical_normalized());
    verify_workflow_artifact(&first).expect("first verifies");
    verify_workflow_artifact(&second).expect("second verifies");
}

#[test]
fn tampered_manifest_fails_digest_and_signature_verification() {
    let args = RunWorkflowArgs {
        workflow_id: "tamper-test".to_owned(),
        set_code: "PEN".to_owned(),
        scope: ScopeArg::Sample,
        profile: ProfileArg::NonCommercial,
        pace: PaceArg::Cinematic,
        album: AlbumArg::Hss,
        out_dir: None,
        manifest_out: None,
        strict_commercial: false,
    };

    let mut tampered_body = execute_workflow(&args).expect("workflow ok");
    tampered_body.workflow_id = "tampered-id".to_owned();
    assert!(matches!(
        verify_workflow_artifact(&tampered_body),
        Err(StudioBridgeError::ManifestDigestMismatch { .. })
    ));

    let mut tampered_sig = execute_workflow(&args).expect("workflow ok");
    tampered_sig.signature = "ef-studio-sig-v1:0000000000000000".to_owned();
    assert!(matches!(
        verify_workflow_artifact(&tampered_sig),
        Err(StudioBridgeError::ManifestSignatureMismatch { .. })
    ));
}

#[test]
fn workflow_writes_signed_manifest_file_on_success() {
    let dir = unique_temp_dir("manifest-out");
    let manifest_path = dir.join("nested").join("workflow_manifest.json");

    let args = RunWorkflowArgs {
        workflow_id: "persist-manifest".to_owned(),
        set_code: "PEN".to_owned(),
        scope: ScopeArg::Sample,
        profile: ProfileArg::NonCommercial,
        pace: PaceArg::FastTurbo,
        album: AlbumArg::Pnc,
        out_dir: None,
        manifest_out: Some(manifest_path.clone()),
        strict_commercial: false,
    };

    let artifact = execute_workflow(&args).expect("workflow succeeds");
    assert!(manifest_path.exists());

    let raw = fs::read_to_string(&manifest_path).expect("read manifest");
    let restored: ef_studio_cli_bridge::StudioWorkflowArtifact =
        serde_json::from_str(&raw).expect("deserialize manifest");
    assert_eq!(restored, artifact);
    verify_workflow_artifact(&restored).expect("restored manifest verifies");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn workflow_rolls_back_prior_stages_and_cleans_staging_files_on_failure() {
    let dir = unique_temp_dir("rollback-disk");
    let manifest_path = dir.join("should_not_exist.json");

    let args = RunWorkflowArgs {
        workflow_id: "rollback-test".to_owned(),
        set_code: "PEN".to_owned(),
        scope: ScopeArg::Sample,
        profile: ProfileArg::NonCommercial,
        pace: PaceArg::FastTurbo,
        album: AlbumArg::Pnc,
        out_dir: Some(dir.clone()),
        manifest_out: Some(manifest_path.clone()),
        strict_commercial: false,
    };

    let artifact =
        execute_workflow_capturing_rollback(&args, Some(WorkflowStageId::PreviewVfx), false)
            .expect("capture rollback artifact");

    assert!(!artifact.passed);
    assert!(!artifact.validation_errors.is_empty());
    assert!(!artifact.rollback_actions.is_empty());
    assert!(
        !manifest_path.exists(),
        "manifest must not be written on failure"
    );
    assert!(
        !dir.join("bake_marker.txt").exists(),
        "staging marker file must be removed during rollback"
    );
    verify_workflow_artifact(&artifact).expect("failed rollback artifact is still signed");

    assert_eq!(
        artifact
            .stages
            .iter()
            .filter(|s| s.status == StageStatus::RolledBack)
            .count(),
        4
    );
    assert_eq!(
        artifact
            .stages
            .iter()
            .find(|s| s.stage == WorkflowStageId::PreviewVfx)
            .map(|s| s.status),
        Some(StageStatus::Failed)
    );
    assert_eq!(
        artifact
            .stages
            .iter()
            .find(|s| s.stage == WorkflowStageId::CueAudio)
            .map(|s| s.status),
        Some(StageStatus::Skipped)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn strict_commercial_workflow_fails_closed_on_unbacked_cloned_voice() {
    let args = RunWorkflowArgs {
        workflow_id: "commercial-gate-fail".to_owned(),
        set_code: "PEN".to_owned(),
        scope: ScopeArg::Sample,
        profile: ProfileArg::NonCommercial,
        pace: PaceArg::FastTurbo,
        album: AlbumArg::Pnc,
        out_dir: None,
        manifest_out: None,
        strict_commercial: true,
    };

    let artifact =
        execute_workflow_capturing_rollback(&args, None, true).expect("capture gate failure");
    assert!(!artifact.passed);
    assert_eq!(artifact.profile, DistributionProfile::Commercial);
    assert!(
        artifact
            .validation_errors
            .iter()
            .any(|e| e.contains("vo.studio.clone_unbacked"))
    );
    assert_eq!(
        artifact
            .stages
            .iter()
            .filter(|s| s.status == StageStatus::RolledBack)
            .count(),
        5
    );
    verify_workflow_artifact(&artifact).expect("gate failure manifest signed");
}

#[test]
fn cue_audio_blocks_unbacked_clone_in_commercial_but_allows_in_non_commercial() {
    let commercial = StudioCli::try_parse_from([
        "ef-studio",
        "cue-audio",
        "--profile",
        "commercial",
        "--include-unbacked-clone",
    ])
    .expect("parse commercial");
    assert!(matches!(
        dispatch_command(&commercial.command),
        Err(StudioBridgeError::CommercialVoiceGateBlocked {
            blocked_count: 1,
            ..
        })
    ));

    let non_commercial = StudioCli::try_parse_from([
        "ef-studio",
        "cue-audio",
        "--profile",
        "non-commercial",
        "--include-unbacked-clone",
    ])
    .expect("parse non-commercial");
    let out = dispatch_command(&non_commercial.command).expect("non-commercial passes");
    match out {
        StudioCommandOutput::CueAudio(audio) => {
            assert!(audio.gate_passed);
            assert_eq!(audio.blocked_asset_count, 0);
        }
        other => panic!("unexpected output: {other:?}"),
    }
}

#[test]
fn workflow_error_variant_reports_rolled_back_stage_names() {
    let args = RunWorkflowArgs {
        workflow_id: "err-report".to_owned(),
        set_code: "PEN".to_owned(),
        scope: ScopeArg::Sample,
        profile: ProfileArg::NonCommercial,
        pace: PaceArg::FastTurbo,
        album: AlbumArg::Jvi,
        out_dir: None,
        manifest_out: None,
        strict_commercial: false,
    };

    let cli = StudioCli::try_parse_from([
        "ef-studio",
        "run-workflow",
        "--workflow-id",
        &args.workflow_id,
    ])
    .expect("parse");
    assert!(dispatch_command(&cli.command).is_ok());

    let bad_args = RunWorkflowArgs {
        set_code: "   ".to_owned(),
        ..args
    };
    match execute_workflow(&bad_args) {
        Err(StudioBridgeError::WorkflowStageFailed {
            stage,
            rolled_back_count,
            rolled_back_stages,
            ..
        }) => {
            assert_eq!(stage, "check_card_bundle");
            assert_eq!(rolled_back_count, 2);
            assert_eq!(rolled_back_stages, vec!["inspect_scene", "validate_rig"]);
        }
        other => panic!("expected WorkflowStageFailed, got {other:?}"),
    }
}

#[test]
fn showcase_and_showcase_json_round_trip_with_verified_metrics() {
    let report = run_studio_cli_bridge_showcase();
    assert_eq!(report.subcommand_count, 7);
    assert_eq!(report.bridged_crate_count, 7);
    assert!(report.scene.valid);
    assert_eq!(report.scene.node_count, 6);
    assert!(report.rig.valid);
    assert_eq!(report.rig.bone_count, 19);
    assert!(report.rig.collider_capsule_count >= 8);
    assert!(report.cards_checked > 0);
    assert!(report.baked_artifact_count > 0);
    assert!(report.total_baked_bytes > 0);
    assert_eq!(report.vfx_timelines_compiled, 15);
    assert!(report.vfx_all_skip_non_blocking);
    assert!(report.audio.commercial_unbacked_blocked);
    assert!(report.audio.commercial_resolved_passed);
    assert!(report.workflow_verified_pass);
    assert_eq!(report.workflow_stages_completed, 6);

    let json = run_studio_cli_bridge_showcase_json().expect("serialize showcase");
    let decoded: StudioCliBridgeReport = serde_json::from_str(&json).expect("deserialize showcase");
    assert_eq!(
        decoded.workflow_manifest_digest,
        report.workflow_manifest_digest
    );
    assert_eq!(decoded.workflow_signature, report.workflow_signature);
    assert_eq!(decoded.bridged_crates, report.bridged_crates);
    verify_workflow_artifact(&decoded.artifact).expect("decoded artifact verifies");
}
