//! G143.5 offline IaC and multi-platform distribution validation tests for
//! `ef-release-packager` cross-checked against `infra/opentofu/**` configs.

#![forbid(unsafe_code)]

use ef_release_packager::{
    CloudArtifactEntry, CloudManifestError, CloudTargetPlatform, Platform, WASM_STATIC_MOUNT_PATH,
    build_cloud_distribution_manifest, run_release_packager_showcase,
    run_release_packager_showcase_json, validate_download_base_url, validate_mount_path,
    verify_cloud_distribution_manifest, verify_nist_vectors,
};

const ROOT_MAIN_TF: &str = include_str!("../../../infra/opentofu/main.tf");
const ROOT_VARS_TF: &str = include_str!("../../../infra/opentofu/variables.tf");
const STARTER_TFVARS: &str =
    include_str!("../../../infra/opentofu/envs/starter-free.tfvars.example");
const PROD_TFVARS: &str = include_str!("../../../infra/opentofu/envs/prod.tfvars.example");
const CLOUD_RUN_MAIN_TF: &str =
    include_str!("../../../infra/opentofu/modules/game_server_cloud_run/main.tf");
const DOWNLOADS_CDN_MAIN_TF: &str =
    include_str!("../../../infra/opentofu/modules/downloads_cdn/main.tf");
const OBSERVABILITY_IAM_MAIN_TF: &str =
    include_str!("../../../infra/opentofu/modules/observability_iam/main.tf");
const GPU_LLM_MAIN_TF: &str =
    include_str!("../../../infra/opentofu/modules/ai_inference_gpu/main.tf");
const ARTIFACT_REG_MAIN_TF: &str =
    include_str!("../../../infra/opentofu/modules/artifact_registry/main.tf");
const IAC_UNIT_TEST_HCL: &str = include_str!("../../../infra/opentofu/tests/iac_unit.tftest.hcl");

fn extract_tfvar_quoted<'a>(content: &'a str, key: &str) -> Option<&'a str> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            continue;
        }
        if let Some((lhs, rhs)) = trimmed.split_once('=')
            && lhs.trim() == key
        {
            return rhs.trim().strip_prefix('"')?.strip_suffix('"');
        }
    }
    None
}

fn sample_five_platform_entries() -> Vec<CloudArtifactEntry> {
    let digest = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    CloudTargetPlatform::ALL
        .into_iter()
        .map(|platform| CloudArtifactEntry {
            platform,
            relative_path: format!("releases/1.0.0/elysian-fields-{}.bin", platform.slug()),
            size_bytes: 1_024,
            sha256: digest.to_owned(),
        })
        .collect()
}

#[test]
fn starter_tier_iac_enforces_max_one_zero_gpu_and_offline_fallback() {
    assert!(STARTER_TFVARS.contains("starter_tier_mode         = true"));
    assert!(STARTER_TFVARS.contains("min_instance_count        = 0"));
    assert!(STARTER_TFVARS.contains("max_instance_count        = 1"));
    assert!(STARTER_TFVARS.contains("enable_gpu_llm            = false"));
    assert!(STARTER_TFVARS.contains("ai_backend                = \"offline_fallback\""));
    assert!(STARTER_TFVARS.contains("downloads_public_read     = false"));
    assert!(STARTER_TFVARS.contains("enable_cloud_cdn          = false"));

    assert!(ROOT_MAIN_TF.contains("check \"starter_tier_cost_guard\""));
    assert!(ROOT_MAIN_TF.contains("var.starter_tier_mode ? 1 : var.max_instance_count"));
    assert!(CLOUD_RUN_MAIN_TF.contains("var.starter_tier_mode ? 1 : var.max_instance_count"));
    assert!(CLOUD_RUN_MAIN_TF.contains("timeout                          = \"3600s\""));
    assert!(CLOUD_RUN_MAIN_TF.contains("min_instance_count <= local.effective_max_instances"));

    // GPU LLM remains opt-in and internal-only even in prod.
    assert!(PROD_TFVARS.contains("enable_gpu_llm            = false"));
    assert!(ROOT_MAIN_TF.contains("count = var.enable_gpu_llm ? 1 : 0"));
    assert!(GPU_LLM_MAIN_TF.contains("INGRESS_TRAFFIC_INTERNAL_ONLY"));
    assert!(GPU_LLM_MAIN_TF.contains("min_instance_count = 0"));

    // Unit test HCL exercises both starter clamp and prod GPU opt-in.
    assert!(IAC_UNIT_TEST_HCL.contains("starter_tier_clamps_instances_and_disables_gpu"));
    assert!(IAC_UNIT_TEST_HCL.contains("prod_with_gpu_llm_provisions_single_l4_service"));
}

#[test]
fn iac_security_hygiene_blocks_hardcoded_secrets_and_enforces_oidc() {
    let all_iac = [
        ROOT_MAIN_TF,
        ROOT_VARS_TF,
        STARTER_TFVARS,
        PROD_TFVARS,
        CLOUD_RUN_MAIN_TF,
        DOWNLOADS_CDN_MAIN_TF,
        OBSERVABILITY_IAM_MAIN_TF,
        GPU_LLM_MAIN_TF,
        ARTIFACT_REG_MAIN_TF,
        IAC_UNIT_TEST_HCL,
    ];

    let secret_prefixes = [
        concat!("AI", "za"),
        concat!("gh", "p_"),
        concat!("AK", "IA"),
        concat!("-----", "BEGIN"),
        concat!("sk-", "ant"),
    ];
    for text in all_iac {
        assert!(text.is_ascii(), "IaC file must remain pure ASCII");
        for prefix in secret_prefixes {
            assert!(
                !text.contains(prefix),
                "unexpected secret prefix found in IaC"
            );
        }
    }

    // Secret Manager pinned numeric version, keyless OIDC WIF, unauthenticated default false.
    assert!(CLOUD_RUN_MAIN_TF.contains("secret_key_ref"));
    assert!(ROOT_VARS_TF.contains("^[1-9][0-9]*$"));
    assert!(ROOT_VARS_TF.contains("default     = false"));
    assert!(OBSERVABILITY_IAM_MAIN_TF.contains("https://token.actions.githubusercontent.com"));
    assert!(!OBSERVABILITY_IAM_MAIN_TF.contains("roles/owner"));
    assert!(!OBSERVABILITY_IAM_MAIN_TF.contains("roles/editor"));
    assert!(!OBSERVABILITY_IAM_MAIN_TF.contains("google_service_account_key"));

    // Bucket safety: uniform access, versioning, no force_destroy, CORP CORS header.
    assert!(DOWNLOADS_CDN_MAIN_TF.contains("uniform_bucket_level_access = true"));
    assert!(DOWNLOADS_CDN_MAIN_TF.contains("force_destroy               = false"));
    assert!(DOWNLOADS_CDN_MAIN_TF.contains("Cross-Origin-Resource-Policy"));
    assert!(DOWNLOADS_CDN_MAIN_TF.contains("with_state         = \"ARCHIVED\""));
    assert!(ARTIFACT_REG_MAIN_TF.contains("keep_count = 10"));
}

#[test]
fn cloud_manifest_matches_iac_routes_and_rejects_unsafe_urls_or_tampering() {
    let starter_url = extract_tfvar_quoted(STARTER_TFVARS, "downloads_base_url")
        .expect("starter downloads_base_url present");
    let prod_url = extract_tfvar_quoted(PROD_TFVARS, "downloads_base_url")
        .expect("prod downloads_base_url present");

    assert!(validate_download_base_url(starter_url).is_ok());
    assert!(validate_download_base_url(prod_url).is_ok());
    assert!(validate_download_base_url("http://insecure.example.invalid").is_err());
    assert!(validate_download_base_url("https://example.invalid/../escape").is_err());
    assert!(validate_download_base_url("https://example.invalid/path?token=1").is_err());

    let entries = sample_five_platform_entries();
    let m1 = build_cloud_distribution_manifest("1.0.0", starter_url, &entries, true)
        .expect("valid 5-platform manifest");
    let m2 = build_cloud_distribution_manifest("1.0.0", starter_url, &entries, true)
        .expect("deterministic repeat");
    assert_eq!(m1, m2);
    assert_eq!(m1.manifest_sha256, m2.manifest_sha256);
    assert!(verify_cloud_distribution_manifest(&m1, true).is_ok());

    // Tampering a single artifact digest must fail verification.
    let mut tampered = m1;
    tampered.artifacts[0].size_bytes += 1;
    assert!(matches!(
        verify_cloud_distribution_manifest(&tampered, true),
        Err(CloudManifestError::ManifestDigestMismatch { .. })
    ));

    // Incomplete platform set (missing Android APK) fails when require_all_platforms == true.
    let four_only: Vec<_> = entries.iter().take(4).cloned().collect();
    assert!(matches!(
        build_cloud_distribution_manifest("1.0.0", starter_url, &four_only, true),
        Err(CloudManifestError::IncompletePlatforms { .. })
    ));

    // Duplicate platform fails closed.
    let mut dup = entries;
    dup.push(dup[0].clone());
    assert!(matches!(
        build_cloud_distribution_manifest("1.0.0", starter_url, &dup, false),
        Err(CloudManifestError::DuplicatePlatform { .. })
    ));
}

#[test]
fn wasm_mount_path_and_packager_showcase_pass_nist_vectors_deterministically() {
    assert!(verify_nist_vectors());
    assert!(validate_mount_path(Platform::Wasm, Some(WASM_STATIC_MOUNT_PATH)).is_ok());
    assert!(validate_mount_path(Platform::Wasm, Some("/wrong-mount")).is_err());
    assert!(validate_mount_path(Platform::Wasm, Some("/elysianfields/../evil")).is_err());
    assert!(validate_mount_path(Platform::Linux, Some(WASM_STATIC_MOUNT_PATH)).is_err());

    let s1 = run_release_packager_showcase();
    let s2 = run_release_packager_showcase();
    assert_eq!(s1, s2);
    assert!(s1.all_checks_passed);
    assert_eq!(s1.manifests.len(), 4);

    let j1 = run_release_packager_showcase_json();
    let j2 = run_release_packager_showcase_json();
    assert_eq!(j1, j2);
}
