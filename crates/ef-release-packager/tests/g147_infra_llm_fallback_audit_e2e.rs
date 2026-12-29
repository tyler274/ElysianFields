//! G147.9 offline audit and E2E tests for `ef-release-packager` cloud download
//! manifest validation and `infra/opentofu` fail-closed IaC invariants.

#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;

use ef_release_packager::cloud_distribution_manifest::{
    CloudArtifactEntry, CloudTargetPlatform, build_cloud_distribution_manifest,
    validate_download_base_url,
};
use ef_release_packager::sha256::sha256_hex;

#[test]
fn download_base_url_rejects_bad_loopback_ports_and_unsafe_urls() {
    assert!(validate_download_base_url("https://downloads.example.invalid/v1").is_ok());
    assert!(validate_download_base_url("http://127.0.0.1:8080/rel").is_ok());
    assert!(validate_download_base_url("/releases/v1").is_ok());

    for bad in [
        "http://127.0.0.1:0/rel",
        "http://localhost:0080/rel",
        "http://127.0.0.1:notaport/rel",
        "http://localhost:99999/rel",
        "http://downloads.example.com/rel",
        "https://downloads.example.com/../secret",
        "https://user:pass@downloads.example.com/rel",
        "https://downloads.example.com/rel?token=1",
        "https://downloads.example.com/rel\u{202E}",
        "//evil.example.com/rel",
    ] {
        assert!(
            validate_download_base_url(bad).is_err(),
            "expected rejection for {bad:?}"
        );
    }
}

#[test]
fn cloud_distribution_manifest_digest_is_deterministic() {
    let entries: Vec<CloudArtifactEntry> = CloudTargetPlatform::ALL
        .iter()
        .map(|&platform| CloudArtifactEntry {
            platform,
            relative_path: format!("v1.0.0/{}.bin", platform.slug()),
            size_bytes: 1_024,
            sha256: sha256_hex(platform.slug().as_bytes()),
        })
        .collect();
    let mut reversed = entries.clone();
    reversed.reverse();
    let m1 = build_cloud_distribution_manifest(
        "1.0.0",
        "https://downloads.example.invalid/releases",
        &entries,
        true,
    )
    .expect("build manifest 1");
    let m2 = build_cloud_distribution_manifest(
        "1.0.0",
        "https://downloads.example.invalid/releases",
        &reversed,
        true,
    )
    .expect("build manifest 2");
    assert_eq!(m1.manifest_sha256, m2.manifest_sha256);
    assert_eq!(m1.total_size_bytes, 5_120);
}

#[test]
fn opentofu_fail_closed_defaults_and_module_refs_hold() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root");
    let root_vars = fs::read_to_string(repo_root.join("infra/opentofu/variables.tf"))
        .expect("read root variables.tf");
    let run_vars = fs::read_to_string(
        repo_root.join("infra/opentofu/modules/game_server_cloud_run/variables.tf"),
    )
    .expect("read cloud run variables.tf");
    let cdn_vars =
        fs::read_to_string(repo_root.join("infra/opentofu/modules/downloads_cdn/variables.tf"))
            .expect("read downloads cdn variables.tf");

    for (name, txt, var_name) in [
        ("root", root_vars.as_str(), "allow_unauthenticated"),
        ("cloud_run", run_vars.as_str(), "allow_unauthenticated"),
        ("root", root_vars.as_str(), "downloads_public_read"),
        ("downloads_cdn", cdn_vars.as_str(), "public_read"),
        ("root", root_vars.as_str(), "enable_gpu_llm"),
    ] {
        let needle = format!("variable \"{var_name}\"");
        let start = txt.find(&needle).expect("variable block missing");
        let rest = &txt[start..];
        let end = rest.find("\n}").expect("unclosed variable block");
        let block = &rest[..end];
        assert!(
            block.contains("default     = false"),
            "{name} variable {var_name} must default to false"
        );
    }

    let root_main =
        fs::read_to_string(repo_root.join("infra/opentofu/main.tf")).expect("read root main.tf");
    assert!(root_main.contains("check \"starter_tier_cost_guard\""));
    for mod_dir in [
        "artifact_registry",
        "downloads_cdn",
        "observability_iam",
        "ai_inference_gpu",
        "game_server_cloud_run",
    ] {
        let p = repo_root.join("infra/opentofu/modules").join(mod_dir);
        assert!(p.is_dir(), "missing OpenTofu module dir: {}", p.display());
    }
}
