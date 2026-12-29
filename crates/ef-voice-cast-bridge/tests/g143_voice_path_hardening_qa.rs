//! G143.15 negative security regression tests for `validate_offline_asset_path`
//! in `ef-voice-cast-bridge` and offline verification of OpenTofu `GEMINI_API_KEY`
//! gating under `offline_fallback` mode.

#![forbid(unsafe_code)]

use ef_asset_baker::VoiceboxLineCue;
use ef_stage3d_core::DistributionProfile;
use ef_voice_cast_bridge::{
    DEFAULT_FALLBACK_NARRATOR_ID, OfflineVoiceManifest, VoiceBridgeError,
    resolve_baked_voicebox_cue, resolve_voice_cue_for_profile,
};

const ROOT_MAIN_TF: &str = include_str!("../../../infra/opentofu/main.tf");
const CLOUD_RUN_MAIN_TF: &str =
    include_str!("../../../infra/opentofu/modules/game_server_cloud_run/main.tf");
const OBSERVABILITY_IAM_MAIN_TF: &str =
    include_str!("../../../infra/opentofu/modules/observability_iam/main.tf");
const OBSERVABILITY_IAM_VARS_TF: &str =
    include_str!("../../../infra/opentofu/modules/observability_iam/variables.tf");

fn cue_with_path(filename: &str) -> VoiceboxLineCue {
    VoiceboxLineCue {
        card_id: "stelle-01".to_owned(),
        collector_number: "001".to_owned(),
        cue_filename: filename.to_owned(),
        sample_rate_hz: 24_000,
        frame_count: 12_000,
        cloned_voice: true,
        fallback_voice_id: Some(DEFAULT_FALLBACK_NARRATOR_ID.to_owned()),
        bytes: 24_044,
    }
}

#[test]
fn offline_asset_path_blocks_percent_encoded_and_separator_traversals() {
    let manifest = OfflineVoiceManifest::canonical();
    let bad_paths = [
        "",
        "   ",
        "local_mirror/voices/../secret.zip",
        "local_mirror/voices/%2e%2e/secret.zip",
        "local_mirror/voices/%2E%2E/secret.zip",
        "local_mirror/voices/%252e%252e/secret.zip",
        "local_mirror/voices/%252e/secret.zip",
        "local_mirror/voices/%25252525252e/secret.zip",
        "local_mirror/voices/a%2fb.zip",
        "local_mirror/voices/a%5cb.zip",
        "local_mirror/voices/a%00b.zip",
        "local_mirror/voices/a\0b.zip",
        "local_mirror/voices/a\nb.zip",
        "local_mirror/voices/a%0ab.zip",
        "local_mirror/voices/a%250ab.zip",
        "C:voices/stelle.zip",
        "C:\\voices\\stelle.zip",
        "c%3a/voices/stelle.zip",
        "\\server\\share\\stelle.zip",
        "local_mirror\\voices\\stelle.zip",
        "local_mirror/voices\u{FF0F}stelle.zip",
        "local_mirror/voices\u{FF3C}stelle.zip",
        "local_mirror/voices\u{2215}stelle.zip",
        "/etc/passwd",
        "//etc/passwd",
        "http://example.invalid/stelle.zip",
        "https://example.invalid/stelle.zip",
        "file:///etc/passwd",
    ];

    for bad in bad_paths {
        let res = resolve_baked_voicebox_cue(
            &manifest,
            &cue_with_path(bad),
            "stelle",
            DistributionProfile::NonCommercial,
        );
        assert!(
            matches!(
                res,
                Err(VoiceBridgeError::InvalidAssetPath { .. }
                    | VoiceBridgeError::NetworkResolutionForbidden { .. }
                    | VoiceBridgeError::MissingAssetPath { .. })
            ),
            "expected rejection for path `{bad:?}`, got {res:?}"
        );
    }

    // Valid repo-relative POSIX path continues to pass and Commercial fallback preserves Aha UUID.
    let ok = resolve_baked_voicebox_cue(
        &manifest,
        &cue_with_path("local_mirror/voices/stelle.voicebox.zip"),
        "stelle",
        DistributionProfile::NonCommercial,
    )
    .expect("valid POSIX asset path");
    assert_eq!(
        ok.offline_asset_path.as_deref(),
        Some("local_mirror/voices/stelle.voicebox.zip")
    );

    let comm = resolve_voice_cue_for_profile(&manifest, "stelle", DistributionProfile::Commercial)
        .expect("commercial fallback");
    assert!(comm.fallback_applied);
    assert_eq!(comm.resolved_profile_id, DEFAULT_FALLBACK_NARRATOR_ID);
    assert_eq!(
        comm.resolved_profile_id,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
}

#[test]
fn opentofu_gates_gemini_secret_env_and_iam_outside_gemini_api_mode() {
    assert!(
        ROOT_MAIN_TF.contains("enable_gemini_secret_access = var.ai_backend == \"gemini_api\"")
    );
    assert!(OBSERVABILITY_IAM_VARS_TF.contains("variable \"enable_gemini_secret_access\""));
    assert!(OBSERVABILITY_IAM_VARS_TF.contains("default     = false"));
    assert!(OBSERVABILITY_IAM_MAIN_TF.contains(
        "count     = var.enable_gemini_secret_access && var.gemini_api_key_secret_id != \"\" ? 1 : 0"
    ));
    assert!(CLOUD_RUN_MAIN_TF.contains("dynamic \"env\""));
    assert!(CLOUD_RUN_MAIN_TF.contains(
        "for_each = var.ai_backend == \"gemini_api\" && var.gemini_api_key_secret_id != \"\" ? [1] : []"
    ));
    assert!(CLOUD_RUN_MAIN_TF.contains("secret_key_ref"));
}
