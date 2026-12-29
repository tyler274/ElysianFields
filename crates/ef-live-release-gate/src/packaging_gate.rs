//! 4-platform release packaging, FIPS 180-4 SHA-256, and CycloneDX 1.5 SPDX SBOM gate.
//!
//! Directly reuses [`ef_release_packager`] primitives to verify Linux, macOS, Windows,
//! and Wasm (`/elysianfields`) manifests, SHA-256 checksums, NIST test vectors, and
//! strict SPDX allowlisted CycloneDX 1.5 SBOM completeness.

use std::collections::{BTreeMap, BTreeSet};

use ef_release_packager::{
    ArtifactKind, BundleManifest, Platform, SbomComponent, WASM_STATIC_MOUNT_PATH, audit_sbom,
    render_cyclonedx_json, run_release_packager_showcase, sha256_hex, validate_mount_path,
    verify_nist_vectors,
};
use serde::{Deserialize, Serialize};

/// Canonical SBOM path inside every platform release bundle.
pub const CANONICAL_SBOM_BUNDLE_PATH: &str = "sbom/elysian-fields.cdx.json";

/// Canonical checksum file path inside every platform release bundle.
pub const CANONICAL_CHECKSUMS_BUNDLE_PATH: &str = "SHA256SUMS";

/// Packaging and SBOM inputs audited by [`evaluate_packaging_gate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackagingGateInput {
    /// Release semantic version token.
    pub release_version: String,
    /// Multi-platform bundle manifests (expected: Linux, macOS, Windows, Wasm).
    pub manifests: Vec<BundleManifest>,
    /// Optional raw artifact payloads keyed by `(platform, path)` for deep hash replay.
    #[serde(default)]
    pub platform_payloads: BTreeMap<Platform, BTreeMap<String, Vec<u8>>>,
    /// Software Bill of Materials component list audited against strict SPDX allowlist.
    pub sbom_components: Vec<SbomComponent>,
    /// Expected SBOM SHA-256 digest declared externally (optional cross-check).
    pub expected_sbom_sha256: Option<String>,
    /// Whether the NIST FIPS 180-4 SHA-256 self-test passed (checked live as well).
    pub nist_sha256_vectors_ok: bool,
}

/// Per-platform verification status emitted in [`PackagingGateReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformGateStatus {
    /// Target release platform.
    pub platform: Platform,
    /// Target triple from manifest.
    pub target_triple: String,
    /// Archive filename.
    pub archive_name: String,
    /// Static URL mount path (required `/elysianfields` for Wasm).
    pub static_mount_path: Option<String>,
    /// Whether manifest integrity and SHA-256 checks passed.
    pub integrity_ok: bool,
    /// Whether the bundle contains a CycloneDX SBOM matching the audited digest.
    pub sbom_present_and_matched: bool,
    /// Whether the bundle contains a `SHA256SUMS` checksum entry.
    pub checksums_present: bool,
}

/// Typed category for packaging/SBOM findings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackagingFindingKind {
    /// One or more of the 4 required platforms is missing or duplicated.
    PlatformMissing,
    /// Wasm mount path violated `/elysianfields` (or desktop specified a mount path).
    WasmMountInvalid,
    /// FIPS 180-4 SHA-256 vector verification failed.
    Sha256Invalid,
    /// Bundle manifest structural integrity or payload hash verification failed.
    ManifestInvalid,
    /// Bundle missing required SBOM or `SHA256SUMS` entry.
    ArtifactMissing,
    /// SBOM failed SPDX allowlist, pinning, uniqueness, or CycloneDX 1.5 rendering.
    SbomAuditFailed,
    /// SBOM digest inside a bundle or override did not match the audited CycloneDX document.
    SbomDigestMismatch,
    /// SBOM component count fell below the configured minimum completeness floor.
    SbomIncomplete,
}

/// Single deterministic packaging or SBOM finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackagingFinding {
    /// Finding category.
    pub kind: PackagingFindingKind,
    /// Target platform or `"sbom"` / `"sha256"`.
    pub scope: String,
    /// Human-readable diagnostic.
    pub detail: String,
}

/// Consolidated verification report emitted by [`evaluate_packaging_gate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackagingGateReport {
    /// Verified platforms in deterministic order.
    pub platforms: Vec<PlatformGateStatus>,
    /// Number of unique verified platforms present (4 required).
    pub verified_platform_count: usize,
    /// Number of pinned SPDX-allowlisted SBOM components.
    pub sbom_component_count: usize,
    /// CycloneDX specification version verified (`"1.5"`).
    pub sbom_spec_version: String,
    /// SHA-256 digest of the canonical CycloneDX 1.5 JSON payload.
    pub sbom_json_sha256: String,
    /// SHA-256 digest of the canonical sorted component list.
    pub sbom_report_sha256: String,
    /// `true` iff FIPS 180-4 NIST SHA-256 self-test vectors verified.
    pub nist_sha256_vectors_ok: bool,
    /// `true` iff zero findings were raised.
    pub passed: bool,
    /// Deterministic ordered findings.
    pub findings: Vec<PackagingFinding>,
}

/// Builds the canonical commercial-ready 4-platform packaging input directly from
/// [`ef_release_packager::run_release_packager_showcase`].
#[must_use]
pub fn canonical_packaging_input() -> PackagingGateInput {
    let showcase = run_release_packager_showcase();
    let components = canonical_sbom_components();
    let expected_sbom_sha256 = audit_sbom(&showcase.release_version, &components)
        .ok()
        .and_then(|report| render_cyclonedx_json(&report).ok())
        .map(|json| sha256_hex(json.as_bytes()));

    PackagingGateInput {
        release_version: showcase.release_version,
        manifests: showcase.manifests,
        platform_payloads: BTreeMap::new(),
        sbom_components: components,
        expected_sbom_sha256,
        nist_sha256_vectors_ok: showcase.nist_sha256_vectors_ok,
    }
}

/// Canonical pinned SPDX-allowlisted component set matching `ef-release-packager`.
#[must_use]
pub fn canonical_sbom_components() -> Vec<SbomComponent> {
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

fn verify_cyclonedx_structure(cdx_json: &str) -> Result<String, String> {
    let value: serde_json::Value =
        serde_json::from_str(cdx_json).map_err(|err| format!("invalid CycloneDX JSON: {err}"))?;
    let bom_format = value
        .get("bomFormat")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    let spec_version = value
        .get("specVersion")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    if bom_format != "CycloneDX" {
        return Err(format!(
            "expected bomFormat `CycloneDX`, got `{bom_format}`"
        ));
    }
    if spec_version != "1.5" {
        return Err(format!(
            "expected CycloneDX specVersion `1.5`, got `{spec_version}`"
        ));
    }
    Ok(spec_version.to_owned())
}

/// Evaluates 4-platform manifests, SHA-256 vectors, and CycloneDX 1.5 SPDX SBOM completeness.
#[must_use]
pub fn evaluate_packaging_gate(
    input: &PackagingGateInput,
    min_sbom_components: usize,
) -> PackagingGateReport {
    let mut findings = Vec::new();
    let live_nist_ok = verify_nist_vectors();
    let nist_ok = live_nist_ok && input.nist_sha256_vectors_ok;
    if !nist_ok {
        findings.push(PackagingFinding {
            kind: PackagingFindingKind::Sha256Invalid,
            scope: "sha256".to_owned(),
            detail: "FIPS 180-4 SHA-256 NIST test vector verification failed".to_owned(),
        });
    }

    let mut sbom_component_count = 0usize;
    let mut sbom_spec_version = String::new();
    let mut sbom_report_sha256 = String::new();
    let mut sbom_json_sha256 = String::new();

    match audit_sbom(&input.release_version, &input.sbom_components) {
        Err(err) => {
            findings.push(PackagingFinding {
                kind: PackagingFindingKind::SbomAuditFailed,
                scope: "sbom".to_owned(),
                detail: err.to_string(),
            });
        }
        Ok(report) => {
            sbom_component_count = report.component_count;
            sbom_report_sha256 = report.sbom_sha256.clone();
            if report.component_count < min_sbom_components {
                findings.push(PackagingFinding {
                    kind: PackagingFindingKind::SbomIncomplete,
                    scope: "sbom".to_owned(),
                    detail: format!(
                        "SBOM component_count {} below floor {min_sbom_components}",
                        report.component_count
                    ),
                });
            }
            match render_cyclonedx_json(&report) {
                Err(err) => findings.push(PackagingFinding {
                    kind: PackagingFindingKind::SbomAuditFailed,
                    scope: "sbom".to_owned(),
                    detail: format!("failed to render CycloneDX 1.5 JSON: {err}"),
                }),
                Ok(cdx_json) => match verify_cyclonedx_structure(&cdx_json) {
                    Err(reason) => findings.push(PackagingFinding {
                        kind: PackagingFindingKind::SbomAuditFailed,
                        scope: "sbom".to_owned(),
                        detail: reason,
                    }),
                    Ok(spec) => {
                        sbom_spec_version = spec;
                        sbom_json_sha256 = sha256_hex(cdx_json.as_bytes());
                        if let Some(expected) = input.expected_sbom_sha256.as_deref()
                            && expected != sbom_json_sha256
                        {
                            findings.push(PackagingFinding {
                                kind: PackagingFindingKind::SbomDigestMismatch,
                                scope: "sbom".to_owned(),
                                detail: format!(
                                    "CycloneDX SBOM SHA-256 mismatch: expected {expected}, computed {sbom_json_sha256}"
                                ),
                            });
                        }
                    }
                },
            }
        }
    }

    let mut seen_platforms = BTreeSet::new();
    let mut platforms = Vec::with_capacity(input.manifests.len());
    let mut verified_platform_count = 0usize;

    for manifest in &input.manifests {
        let scope = format!("{:?}", manifest.platform).to_ascii_lowercase();
        if !seen_platforms.insert(manifest.platform) {
            findings.push(PackagingFinding {
                kind: PackagingFindingKind::PlatformMissing,
                scope: scope.clone(),
                detail: format!(
                    "duplicate manifest supplied for platform {:?}",
                    manifest.platform
                ),
            });
            continue;
        }

        if let Err(err) =
            validate_mount_path(manifest.platform, manifest.static_mount_path.as_deref())
        {
            findings.push(PackagingFinding {
                kind: PackagingFindingKind::WasmMountInvalid,
                scope: scope.clone(),
                detail: format!(
                    "invalid mount path (expected `{}` for wasm): {err}",
                    WASM_STATIC_MOUNT_PATH
                ),
            });
        }

        let version_ok = manifest.version == input.release_version;
        if !version_ok {
            findings.push(PackagingFinding {
                kind: PackagingFindingKind::ManifestInvalid,
                scope: scope.clone(),
                detail: format!(
                    "manifest version `{}` does not match gate release_version `{}`",
                    manifest.version, input.release_version
                ),
            });
        }

        let integrity_ok = if let Some(payloads) = input.platform_payloads.get(&manifest.platform) {
            match manifest.verify_payloads(payloads) {
                Ok(()) => version_ok,
                Err(err) => {
                    findings.push(PackagingFinding {
                        kind: PackagingFindingKind::ManifestInvalid,
                        scope: scope.clone(),
                        detail: err.to_string(),
                    });
                    false
                }
            }
        } else {
            match manifest.verify_integrity() {
                Ok(()) => version_ok,
                Err(err) => {
                    findings.push(PackagingFinding {
                        kind: PackagingFindingKind::ManifestInvalid,
                        scope: scope.clone(),
                        detail: err.to_string(),
                    });
                    false
                }
            }
        };

        let sbom_entries: Vec<_> = manifest
            .entries
            .iter()
            .filter(|entry| entry.kind == ArtifactKind::Sbom)
            .collect();
        let sbom_present_and_matched = if sbom_entries.is_empty() {
            findings.push(PackagingFinding {
                kind: PackagingFindingKind::ArtifactMissing,
                scope: scope.clone(),
                detail: format!(
                    "bundle missing required SBOM artifact `{CANONICAL_SBOM_BUNDLE_PATH}`"
                ),
            });
            false
        } else {
            let mut all_matched = !sbom_json_sha256.is_empty();
            for entry in sbom_entries {
                if !sbom_json_sha256.is_empty() && entry.sha256 != sbom_json_sha256 {
                    findings.push(PackagingFinding {
                        kind: PackagingFindingKind::SbomDigestMismatch,
                        scope: scope.clone(),
                        detail: format!(
                            "bundle SBOM `{}` digest {} does not match audited CycloneDX 1.5 digest {sbom_json_sha256}",
                            entry.path, entry.sha256
                        ),
                    });
                    all_matched = false;
                }
            }
            all_matched
        };

        let checksums_present = manifest
            .entries
            .iter()
            .any(|entry| entry.kind == ArtifactKind::Checksum);
        if !checksums_present {
            findings.push(PackagingFinding {
                kind: PackagingFindingKind::ArtifactMissing,
                scope: scope.clone(),
                detail: format!(
                    "bundle missing required checksum file `{CANONICAL_CHECKSUMS_BUNDLE_PATH}`"
                ),
            });
        }

        if integrity_ok && sbom_present_and_matched && checksums_present {
            verified_platform_count += 1;
        }

        platforms.push(PlatformGateStatus {
            platform: manifest.platform,
            target_triple: manifest.target_triple.clone(),
            archive_name: manifest.archive_name.clone(),
            static_mount_path: manifest.static_mount_path.clone(),
            integrity_ok,
            sbom_present_and_matched,
            checksums_present,
        });
    }

    for required in Platform::ALL {
        if !seen_platforms.contains(&required) {
            findings.push(PackagingFinding {
                kind: PackagingFindingKind::PlatformMissing,
                scope: format!("{required:?}").to_ascii_lowercase(),
                detail: format!("missing required release platform bundle `{required:?}`"),
            });
        }
    }

    platforms.sort_by_key(|p| p.platform);
    findings.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then_with(|| a.scope.cmp(&b.scope))
            .then_with(|| a.detail.cmp(&b.detail))
    });

    PackagingGateReport {
        platforms,
        verified_platform_count,
        sbom_component_count,
        sbom_spec_version,
        sbom_json_sha256,
        sbom_report_sha256,
        nist_sha256_vectors_ok: nist_ok,
        passed: findings.is_empty(),
        findings,
    }
}
