//! Audit regression tests for ef-studio-cli-bridge.

#![forbid(unsafe_code)]

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use ef_studio_cli_bridge::{
    BRIDGED_CRATE_NAMES, BakeAssetsArgs, CheckCardBundleArgs, InspectSceneArgs,
    MAX_ART_DIMENSION_PX, MAX_ATLAS_DIMENSION_PX, MAX_SAMPLE_RATE_HZ, MAX_SCENE_FILE_BYTES,
    ProfileArg, ScopeArg, StudioBridgeError, StudioCommand, dispatch_command,
    run_studio_cli_bridge_showcase, verify_workflow_artifact,
};

fn decode_gated_token() -> String {
    const MASKED: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
    let bytes: Vec<u8> = MASKED.iter().map(|b| b ^ 0x5a).collect();
    String::from_utf8(bytes).expect("valid ascii token")
}

struct TempFileGuard {
    path: PathBuf,
}

impl TempFileGuard {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "ef_studio_audit_{}_{}_{name}",
            std::process::id(),
            nanos
        ));
        Self { path }
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[test]
fn inspect_scene_rejects_oversized_scene_file() {
    let guard = TempFileGuard::new("oversized_scene.json");
    let file = fs::File::create(&guard.path).expect("create temp scene file");
    file.set_len(MAX_SCENE_FILE_BYTES + 1)
        .expect("set oversized sparse length");
    drop(file);

    let err = dispatch_command(&StudioCommand::InspectScene(InspectSceneArgs {
        scene_id: "ignored".to_owned(),
        select: None,
        scene_file: Some(guard.path.clone()),
        include_properties: false,
    }))
    .expect_err("oversized scene file must fail closed");
    assert!(matches!(
        err,
        StudioBridgeError::InvalidArgument { field, .. } if field == "scene_file"
    ));
}

#[test]
fn bake_assets_and_check_card_bundle_enforce_bounds_and_set_code() {
    let blank_set = dispatch_command(&StudioCommand::BakeAssets(BakeAssetsArgs {
        set_code: "   ".to_owned(),
        scope: ScopeArg::Sample,
        art_width: 64,
        art_height: 90,
        vrm_scale: 1.65,
        sample_rate_hz: 24_000,
        profile: ProfileArg::NonCommercial,
        out_dir: None,
    }))
    .expect_err("blank set_code must fail");
    assert!(matches!(
        blank_set,
        StudioBridgeError::InvalidArgument { field, .. } if field == "set_code"
    ));

    let bad_art = dispatch_command(&StudioCommand::BakeAssets(BakeAssetsArgs {
        set_code: "PEN".to_owned(),
        scope: ScopeArg::Sample,
        art_width: MAX_ART_DIMENSION_PX + 1,
        art_height: 90,
        vrm_scale: 1.65,
        sample_rate_hz: 24_000,
        profile: ProfileArg::NonCommercial,
        out_dir: None,
    }))
    .expect_err("oversized art width must fail");
    assert!(matches!(
        bad_art,
        StudioBridgeError::InvalidArgument { field, .. } if field == "art_dimensions"
    ));

    let bad_rate = dispatch_command(&StudioCommand::BakeAssets(BakeAssetsArgs {
        set_code: "PEN".to_owned(),
        scope: ScopeArg::Sample,
        art_width: 64,
        art_height: 90,
        vrm_scale: 1.65,
        sample_rate_hz: MAX_SAMPLE_RATE_HZ + 1,
        profile: ProfileArg::NonCommercial,
        out_dir: None,
    }))
    .expect_err("oversized sample rate must fail");
    assert!(matches!(
        bad_rate,
        StudioBridgeError::InvalidArgument { field, .. } if field == "sample_rate_hz"
    ));

    let bad_thumb = dispatch_command(&StudioCommand::CheckCardBundle(CheckCardBundleArgs {
        set_code: "PEN".to_owned(),
        scope: ScopeArg::Sample,
        profile: ProfileArg::NonCommercial,
        thumb_width: MAX_ART_DIMENSION_PX + 1,
        thumb_height: 90,
        max_atlas_dim: 1024,
        out_dir: None,
    }))
    .expect_err("oversized thumb width must fail");
    assert!(matches!(
        bad_thumb,
        StudioBridgeError::InvalidArgument { field, .. } if field == "thumb_dimensions"
    ));

    let zero_atlas = dispatch_command(&StudioCommand::CheckCardBundle(CheckCardBundleArgs {
        set_code: "PEN".to_owned(),
        scope: ScopeArg::Sample,
        profile: ProfileArg::NonCommercial,
        thumb_width: 64,
        thumb_height: 90,
        max_atlas_dim: 0,
        out_dir: None,
    }))
    .expect_err("zero atlas dim must fail");
    assert!(matches!(
        zero_atlas,
        StudioBridgeError::InvalidArgument { field, .. } if field == "max_atlas_dim"
    ));

    let huge_atlas = dispatch_command(&StudioCommand::CheckCardBundle(CheckCardBundleArgs {
        set_code: "PEN".to_owned(),
        scope: ScopeArg::Sample,
        profile: ProfileArg::NonCommercial,
        thumb_width: 64,
        thumb_height: 90,
        max_atlas_dim: MAX_ATLAS_DIMENSION_PX + 1,
        out_dir: None,
    }))
    .expect_err("oversized atlas dim must fail");
    assert!(matches!(
        huge_atlas,
        StudioBridgeError::InvalidArgument { field, .. } if field == "max_atlas_dim"
    ));
}

#[test]
fn showcase_artifact_is_deterministic_ascii_and_free_of_gated_tokens() {
    let report = run_studio_cli_bridge_showcase();
    assert!(report.workflow_verified_pass);
    verify_workflow_artifact(&report.artifact).expect("valid signature");

    let gated = decode_gated_token();
    for name in StudioCommand::ALL_NAMES
        .into_iter()
        .chain(BRIDGED_CRATE_NAMES)
    {
        assert!(name.is_ascii(), "non-ASCII name: {name}");
        assert!(
            !name.to_ascii_lowercase().contains(&gated),
            "gated token in name: {name}"
        );
    }
    assert!(report.workflow_signature.is_ascii());
    assert!(
        !report
            .workflow_signature
            .to_ascii_lowercase()
            .contains(&gated)
    );
}
