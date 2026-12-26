//! Deterministic end-to-end showcase report for G38.2 release packaging and SBOM auditing.

use crate::manifest::{
    ArtifactKind, BundleArtifactInput, BundleManifest, Platform, WASM_STATIC_MOUNT_PATH,
    validate_mount_path, validate_relative_bundle_path,
};
use crate::sbom::{SbomComponent, audit_sbom, render_cyclonedx_json};
use crate::sha256::{format_checksums_file, sha256_hex, verify_nist_vectors};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Schema version for [`ReleasePackagerReport`].
pub const REPORT_SCHEMA_VERSION: u32 = 1;

/// Default release version exercised by [`run_release_packager_showcase`].
pub const SHOWCASE_RELEASE_VERSION: &str = "0.1.0";

/// Concise per-platform summary inside [`ReleasePackagerReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformBundleSummary {
    pub platform: Platform,
    pub target_triple: String,
    pub archive_name: String,
    pub static_mount_path: Option<String>,
    pub entry_count: usize,
    pub total_size_bytes: u64,
    pub manifest_sha256: String,
    pub checksums_verified: bool,
}

/// Single invariant assertion recorded in [`ReleasePackagerReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleasePackagerCheck {
    pub id: String,
    pub passed: bool,
    pub detail: String,
}

/// Deterministic report produced by [`run_release_packager_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleasePackagerReport {
    pub schema_version: u32,
    pub release_version: String,
    pub platforms: Vec<PlatformBundleSummary>,
    pub manifests: Vec<BundleManifest>,
    pub sbom_component_count: usize,
    pub sbom_sha256: String,
    pub sbom_compliant: bool,
    pub wasm_mount_path: String,
    pub nist_sha256_vectors_ok: bool,
    pub checks: Vec<ReleasePackagerCheck>,
    pub all_checks_passed: bool,
    pub report_sha256: String,
}

fn default_sbom_components() -> Vec<SbomComponent> {
    vec![
        SbomComponent::cargo("ef-game-app", "0.1.0", Some("MIT"), None, true),
        SbomComponent::cargo("ef-engine-mcp", "0.1.0", Some("MIT"), None, true),
        SbomComponent::cargo("ef-release-packager", "0.1.0", Some("MIT"), None, true),
        SbomComponent::cargo("bevy", "0.20.1", Some("MIT OR Apache-2.0"), None, false),
        SbomComponent::cargo("avian3d", "0.8.0", Some("MIT OR Apache-2.0"), None, false),
        SbomComponent::cargo("clap", "4.6.0", Some("MIT OR Apache-2.0"), None, false),
        SbomComponent::cargo("serde", "1.0.228", Some("MIT OR Apache-2.0"), None, false),
        SbomComponent::cargo(
            "serde_json",
            "1.0.145",
            Some("MIT OR Apache-2.0"),
            None,
            false,
        ),
        SbomComponent::cargo(
            "thiserror",
            "2.0.17",
            Some("MIT OR Apache-2.0"),
            None,
            false,
        ),
        SbomComponent::cargo(
            "unicode-ident",
            "1.0.18",
            Some("(MIT OR Apache-2.0) AND Unicode-3.0"),
            None,
            false,
        ),
    ]
}

fn synthetic_platform_artifacts(
    platform: Platform,
    version: &str,
    sbom_json: &str,
) -> Vec<BundleArtifactInput> {
    let mut items = match platform {
        Platform::Linux => vec![
            BundleArtifactInput {
                path: "bin/ef-game-app".to_owned(),
                kind: ArtifactKind::Binary,
                contents: format!("elf64:ef-game-app:{version}:x86_64").into_bytes(),
                executable: true,
            },
            BundleArtifactInput {
                path: "bin/ef-cli".to_owned(),
                kind: ArtifactKind::Binary,
                contents: format!("elf64:ef-cli:{version}:x86_64").into_bytes(),
                executable: true,
            },
            BundleArtifactInput {
                path: "share/applications/elysian-fields.desktop".to_owned(),
                kind: ArtifactKind::DesktopEntry,
                contents: b"[Desktop Entry]\nName=Elysian Fields\nExec=ef-game-app\n".to_vec(),
                executable: false,
            },
            BundleArtifactInput {
                path: "install.sh".to_owned(),
                kind: ArtifactKind::Installer,
                contents: b"#!/usr/bin/env bash\nset -euo pipefail\necho install\n".to_vec(),
                executable: true,
            },
        ],
        Platform::MacOs => vec![
            BundleArtifactInput {
                path: "Elysian Fields.app/Contents/MacOS/ef-game-app".to_owned(),
                kind: ArtifactKind::Binary,
                contents: format!("macho:ef-game-app:{version}:arm64").into_bytes(),
                executable: true,
            },
            BundleArtifactInput {
                path: "Elysian Fields.app/Contents/MacOS/ef-cli".to_owned(),
                kind: ArtifactKind::Binary,
                contents: format!("macho:ef-cli:{version}:arm64").into_bytes(),
                executable: true,
            },
            BundleArtifactInput {
                path: "Elysian Fields.app/Contents/Info.plist".to_owned(),
                kind: ArtifactKind::AppMetadata,
                contents: b"<plist><dict><key>CFBundleName</key><string>Elysian Fields</string></dict></plist>".to_vec(),
                executable: false,
            },
        ],
        Platform::Windows => vec![
            BundleArtifactInput {
                path: "ef-game-app.exe".to_owned(),
                kind: ArtifactKind::Binary,
                contents: format!("pe64:ef-game-app:{version}:x86_64").into_bytes(),
                executable: true,
            },
            BundleArtifactInput {
                path: "ef-cli.exe".to_owned(),
                kind: ArtifactKind::Binary,
                contents: format!("pe64:ef-cli:{version}:x86_64").into_bytes(),
                executable: true,
            },
            BundleArtifactInput {
                path: "launch-elysian-fields.cmd".to_owned(),
                kind: ArtifactKind::Installer,
                contents: b"@echo off\r\n\"%~dp0ef-game-app.exe\" %*\r\n".to_vec(),
                executable: false,
            },
            BundleArtifactInput {
                path: "README-Windows.txt".to_owned(),
                kind: ArtifactKind::Documentation,
                contents: format!("Elysian Fields {version} Windows x86_64\r\n").into_bytes(),
                executable: false,
            },
        ],
        Platform::Wasm => vec![
            BundleArtifactInput {
                path: "elysianfields/index.html".to_owned(),
                kind: ArtifactKind::WebAsset,
                contents: b"<!doctype html><script type=\"module\" src=\"/elysianfields/app.js\"></script>".to_vec(),
                executable: false,
            },
            BundleArtifactInput {
                path: "elysianfields/app.js".to_owned(),
                kind: ArtifactKind::WebAsset,
                contents: b"export const mount = '/elysianfields';\n".to_vec(),
                executable: false,
            },
            BundleArtifactInput {
                path: "elysianfields/ef_game_app_bg.wasm".to_owned(),
                kind: ArtifactKind::WasmModule,
                contents: format!("\0asm\x01\x00\x00\x00ef-game-app:{version}").into_bytes(),
                executable: false,
            },
        ],
    };

    items.push(BundleArtifactInput {
        path: "sbom/elysian-fields.cdx.json".to_owned(),
        kind: ArtifactKind::Sbom,
        contents: sbom_json.as_bytes().to_vec(),
        executable: false,
    });

    let pairs: Vec<(String, String)> = items
        .iter()
        .map(|entry| (entry.path.clone(), sha256_hex(&entry.contents)))
        .collect();
    let checksums = format_checksums_file(&pairs).unwrap_or_default();
    items.push(BundleArtifactInput {
        path: "SHA256SUMS".to_owned(),
        kind: ArtifactKind::Checksum,
        contents: checksums.into_bytes(),
        executable: false,
    });

    items
}

fn payloads_map(items: &[BundleArtifactInput]) -> BTreeMap<String, Vec<u8>> {
    items
        .iter()
        .map(|item| (item.path.clone(), item.contents.clone()))
        .collect()
}

/// Runs the deterministic G38.2 multi-platform release packaging and SBOM showcase.
#[must_use]
pub fn run_release_packager_showcase() -> ReleasePackagerReport {
    let nist_ok = verify_nist_vectors();
    let sbom_report = audit_sbom(SHOWCASE_RELEASE_VERSION, &default_sbom_components());
    let (sbom_component_count, sbom_sha256, sbom_compliant, sbom_json) = match sbom_report {
        Ok(report) => {
            let json = render_cyclonedx_json(&report).unwrap_or_default();
            (
                report.component_count,
                report.sbom_sha256,
                report.compliant,
                json,
            )
        }
        Err(_) => (0, String::new(), false, String::new()),
    };

    let mut manifests = Vec::with_capacity(Platform::ALL.len());
    let mut platforms = Vec::with_capacity(Platform::ALL.len());
    let mut all_bundles_ok = true;

    for platform in Platform::ALL {
        let mount = platform.required_mount_path();
        let artifacts =
            synthetic_platform_artifacts(platform, SHOWCASE_RELEASE_VERSION, &sbom_json);
        let payloads = payloads_map(&artifacts);
        match BundleManifest::build(SHOWCASE_RELEASE_VERSION, platform, mount, &artifacts) {
            Ok(manifest) => {
                let verified = manifest.verify_payloads(&payloads).is_ok();
                if !verified {
                    all_bundles_ok = false;
                }
                platforms.push(PlatformBundleSummary {
                    platform,
                    target_triple: manifest.target_triple.clone(),
                    archive_name: manifest.archive_name.clone(),
                    static_mount_path: manifest.static_mount_path.clone(),
                    entry_count: manifest.entries.len(),
                    total_size_bytes: manifest.total_size_bytes,
                    manifest_sha256: manifest.manifest_sha256.clone(),
                    checksums_verified: verified,
                });
                manifests.push(manifest);
            }
            Err(_) => {
                all_bundles_ok = false;
            }
        }
    }

    let traversal_rejected = validate_relative_bundle_path("../etc/passwd").is_err()
        && validate_relative_bundle_path("/abs/path").is_err()
        && validate_relative_bundle_path("sub/../../escape").is_err();
    let copyleft_rejected = audit_sbom(
        SHOWCASE_RELEASE_VERSION,
        &[SbomComponent::cargo(
            "bad-dep",
            "1.0.0",
            Some("GPL-3.0-only"),
            None,
            false,
        )],
    )
    .is_err();
    let unpinned_rejected = audit_sbom(
        SHOWCASE_RELEASE_VERSION,
        &[SbomComponent::cargo(
            "wild-dep",
            "*",
            Some("MIT"),
            None,
            false,
        )],
    )
    .is_err();
    let wasm_mount_contract_ok = validate_mount_path(Platform::Wasm, Some(WASM_STATIC_MOUNT_PATH))
        .is_ok()
        && validate_mount_path(Platform::Wasm, Some("/")).is_err();

    let checks = vec![
        ReleasePackagerCheck {
            id: "nist_fips_180_4_sha256_vectors".to_owned(),
            passed: nist_ok,
            detail: "verified empty string and \"abc\" SHA-256 test vectors".to_owned(),
        },
        ReleasePackagerCheck {
            id: "four_platform_bundles_verified".to_owned(),
            passed: all_bundles_ok && manifests.len() == 4,
            detail: "built and verified Linux, macOS, Windows, and Wasm manifests".to_owned(),
        },
        ReleasePackagerCheck {
            id: "wasm_elysianfields_mount_contract".to_owned(),
            passed: wasm_mount_contract_ok,
            detail: format!("enforced static mount path {WASM_STATIC_MOUNT_PATH}"),
        },
        ReleasePackagerCheck {
            id: "path_traversal_fail_closed".to_owned(),
            passed: traversal_rejected,
            detail: "rejected absolute and parent-traversal archive paths".to_owned(),
        },
        ReleasePackagerCheck {
            id: "sbom_spdx_allowlist_compliant".to_owned(),
            passed: sbom_compliant && sbom_component_count > 0,
            detail: format!("{sbom_component_count} pinned components verified against 8 SPDX IDs"),
        },
        ReleasePackagerCheck {
            id: "sbom_copyleft_and_unpinned_fail_closed".to_owned(),
            passed: copyleft_rejected && unpinned_rejected,
            detail: "rejected GPL-3.0-only license and wildcard `*` version".to_owned(),
        },
    ];
    let all_checks_passed = checks.iter().all(|c| c.passed);

    let mut report = ReleasePackagerReport {
        schema_version: REPORT_SCHEMA_VERSION,
        release_version: SHOWCASE_RELEASE_VERSION.to_owned(),
        platforms,
        manifests,
        sbom_component_count,
        sbom_sha256,
        sbom_compliant,
        wasm_mount_path: WASM_STATIC_MOUNT_PATH.to_owned(),
        nist_sha256_vectors_ok: nist_ok,
        checks,
        all_checks_passed,
        report_sha256: String::new(),
    };
    let digest_input = serde_json::to_vec(&report).unwrap_or_default();
    report.report_sha256 = sha256_hex(&digest_input);
    report
}

/// Runs [`run_release_packager_showcase`] and returns canonical pretty-printed JSON.
#[must_use]
pub fn run_release_packager_showcase_json() -> String {
    let report = run_release_packager_showcase();
    serde_json::to_string_pretty(&report).unwrap_or_else(|err| {
        format!("{{\"error\":\"serialization failed: {err}\",\"all_checks_passed\":false}}")
    })
}
