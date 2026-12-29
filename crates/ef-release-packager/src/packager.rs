//! G74.3 cross-platform release packager, integrity table, licensing gate,
//! and Browser WASM delivery checklist.

use crate::error::PackagerError;
use crate::manifest::APP_NAME;
use crate::sha256::{sha256_hex, validate_sha256_hex};
pub use ef_stage3d_core::DistributionProfile;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Schema version for [`ReleaseBundleManifest`] and [`ReleaseReadinessReport`].
pub const RELEASE_PACKAGER_SCHEMA_VERSION: u32 = 1;

/// Canonical 64-bit FNV-1a digest helpers re-exported from `ef-core`.
pub use ef_core::digest::{fnv1a_64 as fnv1a64, fnv1a_64_hex as fnv1a64_hex};

/// Validates that `digest` is exactly 16 lowercase hexadecimal ASCII characters.
pub fn validate_fnv1a64_hex(digest: &str) -> Result<(), PackagerError> {
    let ok = digest.len() == 16
        && digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if ok {
        Ok(())
    } else {
        Err(PackagerError::Serialization(format!(
            "invalid FNV-1a 64-bit hex digest `{digest}`"
        )))
    }
}

/// Six supported cross-platform release bundle targets.
#[allow(clippy::upper_case_acronyms)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseTarget {
    DesktopLinux,
    DesktopMacOS,
    DesktopWindows,
    BrowserWasm,
    AndroidApk,
    IosIpa,
}

impl ReleaseTarget {
    /// All six release targets in canonical deterministic order.
    pub const ALL: [Self; 6] = [
        Self::DesktopLinux,
        Self::DesktopMacOS,
        Self::DesktopWindows,
        Self::BrowserWasm,
        Self::AndroidApk,
        Self::IosIpa,
    ];

    /// Target slug used in bundle filenames and reports.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::DesktopLinux => "desktop-linux-x86_64",
            Self::DesktopMacOS => "desktop-macos-arm64",
            Self::DesktopWindows => "desktop-windows-x86_64",
            Self::BrowserWasm => "browser-wasm32",
            Self::AndroidApk => "android-arm64-apk",
            Self::IosIpa => "ios-arm64-ipa",
        }
    }

    /// Rust / platform target triple.
    #[must_use]
    pub const fn target_triple(self) -> &'static str {
        match self {
            Self::DesktopLinux => "x86_64-unknown-linux-gnu",
            Self::DesktopMacOS => "aarch64-apple-darwin",
            Self::DesktopWindows => "x86_64-pc-windows-msvc",
            Self::BrowserWasm => "wasm32-unknown-unknown",
            Self::AndroidApk => "aarch64-linux-android",
            Self::IosIpa => "aarch64-apple-ios",
        }
    }

    /// Container file extension for the release bundle.
    #[must_use]
    pub const fn container_extension(self) -> &'static str {
        match self {
            Self::DesktopLinux | Self::DesktopMacOS | Self::BrowserWasm => "tar.gz",
            Self::DesktopWindows => "zip",
            Self::AndroidApk => "apk",
            Self::IosIpa => "ipa",
        }
    }

    /// Default maximum bundle size budget in bytes.
    #[must_use]
    pub const fn default_size_budget_bytes(self) -> u64 {
        match self {
            Self::DesktopLinux => 256 * 1024 * 1024,
            Self::DesktopMacOS => 256 * 1024 * 1024,
            Self::DesktopWindows => 256 * 1024 * 1024,
            Self::BrowserWasm => 64 * 1024 * 1024,
            Self::AndroidApk => 150 * 1024 * 1024,
            Self::IosIpa => 150 * 1024 * 1024,
        }
    }

    /// Required primary executable / package entry paths for a valid target bundle.
    #[must_use]
    pub const fn required_entry_paths(self) -> &'static [&'static str] {
        match self {
            Self::DesktopLinux => &["bin/elysian-fields"],
            Self::DesktopMacOS => &["ElysianFields.app/Contents/MacOS/elysian-fields"],
            Self::DesktopWindows => &["bin/elysian-fields.exe"],
            Self::BrowserWasm => &[
                "index.html",
                "boot-manifest.json",
                "pkg/elysian_fields.wasm",
            ],
            Self::AndroidApk => &["AndroidManifest.xml", "lib/arm64-v8a/libelysian_fields.so"],
            Self::IosIpa => &["Payload/ElysianFields.app/Info.plist"],
        }
    }

    /// Maps to the core [`crate::manifest::Platform`] enum gated by `Platform::ALL`.
    ///
    /// Returns `None` for mobile targets (`AndroidApk`, `IosIpa`) that require
    /// dedicated mobile release-gate verification outside `Platform::ALL`.
    #[must_use]
    pub const fn to_core_platform(self) -> Option<crate::manifest::Platform> {
        match self {
            Self::DesktopLinux => Some(crate::manifest::Platform::Linux),
            Self::DesktopMacOS => Some(crate::manifest::Platform::MacOs),
            Self::DesktopWindows => Some(crate::manifest::Platform::Windows),
            Self::BrowserWasm => Some(crate::manifest::Platform::Wasm),
            Self::AndroidApk | Self::IosIpa => None,
        }
    }

    /// Returns `true` when this target is outside the 4-platform core desktop/Wasm gate.
    #[must_use]
    pub const fn requires_separate_mobile_gate(self) -> bool {
        self.to_core_platform().is_none()
    }

    /// Canonical archive filename for `version`.
    #[must_use]
    pub fn archive_filename(self, version: &str) -> String {
        format!(
            "{APP_NAME}-{version}-{}.{}",
            self.slug(),
            self.container_extension()
        )
    }
}

/// Asset licensing classification enforced by the distribution gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetLicenseClass {
    FirstParty,
    PermissiveSpdx,
    NonCommercialClonedVoice,
    NonCommercialFont,
    NonCommercialCosmetic,
}

impl AssetLicenseClass {
    /// Returns `true` when this asset class is forbidden in commercial distributions.
    #[must_use]
    pub const fn is_non_commercial_restricted(self) -> bool {
        matches!(
            self,
            Self::NonCommercialClonedVoice | Self::NonCommercialFont | Self::NonCommercialCosmetic
        )
    }
}

/// Licensing metadata attached to a release artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetLicenseMeta {
    pub class: AssetLicenseClass,
    pub license_id: String,
    pub non_commercial_only: bool,
    pub attribution_notice: Option<String>,
    pub commercial_fallback: Option<String>,
}

impl AssetLicenseMeta {
    /// Standard first-party MIT-licensed asset metadata.
    #[must_use]
    pub fn first_party(license_id: &str) -> Self {
        Self {
            class: AssetLicenseClass::FirstParty,
            license_id: license_id.to_owned(),
            non_commercial_only: false,
            attribution_notice: None,
            commercial_fallback: None,
        }
    }

    /// Non-commercial-only cloned voice metadata with required attribution and fallback.
    #[must_use]
    pub fn non_commercial_cloned_voice(
        license_id: &str,
        attribution_notice: &str,
        commercial_fallback: &str,
    ) -> Self {
        Self {
            class: AssetLicenseClass::NonCommercialClonedVoice,
            license_id: license_id.to_owned(),
            non_commercial_only: true,
            attribution_notice: Some(attribution_notice.to_owned()),
            commercial_fallback: Some(commercial_fallback.to_owned()),
        }
    }

    /// Non-commercial-only font metadata.
    #[must_use]
    pub fn non_commercial_font(license_id: &str, attribution_notice: &str) -> Self {
        Self {
            class: AssetLicenseClass::NonCommercialFont,
            license_id: license_id.to_owned(),
            non_commercial_only: true,
            attribution_notice: Some(attribution_notice.to_owned()),
            commercial_fallback: Some("builtin-open-sans-fallback".to_owned()),
        }
    }

    /// Non-commercial-only cosmetic metadata.
    #[must_use]
    pub fn non_commercial_cosmetic(license_id: &str, attribution_notice: &str) -> Self {
        Self {
            class: AssetLicenseClass::NonCommercialCosmetic,
            license_id: license_id.to_owned(),
            non_commercial_only: true,
            attribution_notice: Some(attribution_notice.to_owned()),
            commercial_fallback: None,
        }
    }
}

/// Raw artifact input supplied to [`ReleasePackager`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseArtifactSpec {
    pub path: String,
    pub bytes: Vec<u8>,
    pub license: AssetLicenseMeta,
    pub offline_self_contained: bool,
}

/// Single entry recorded in the deterministic [`ArtifactIntegrityTable`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrityRecord {
    pub path: String,
    pub size_bytes: u64,
    pub sha256_hex: String,
    pub fnv1a64_hex: String,
    pub offline_self_contained: bool,
}

/// Sorted deterministic integrity table tracking SHA-256 and FNV-1a 64-bit digests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactIntegrityTable {
    pub records: BTreeMap<String, IntegrityRecord>,
}

impl ArtifactIntegrityTable {
    /// Verifies that every record has valid digest formats and matches `payloads`.
    pub fn verify_payloads(
        &self,
        payloads: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), PackagerError> {
        for (path, rec) in &self.records {
            if path != &rec.path {
                return Err(PackagerError::Serialization(format!(
                    "integrity table key `{path}` mismatches record path `{}`",
                    rec.path
                )));
            }
            validate_sha256_hex(&rec.sha256_hex)?;
            validate_fnv1a64_hex(&rec.fnv1a64_hex)?;

            let bytes = payloads
                .get(path)
                .ok_or_else(|| PackagerError::MissingArtifact(path.clone()))?;
            let actual_size = bytes.len() as u64;
            if actual_size != rec.size_bytes {
                return Err(PackagerError::SizeMismatch {
                    path: path.clone(),
                    expected: rec.size_bytes,
                    actual: actual_size,
                });
            }
            let actual_sha = sha256_hex(bytes);
            if actual_sha != rec.sha256_hex {
                return Err(PackagerError::ChecksumMismatch {
                    path: path.clone(),
                    expected: rec.sha256_hex.clone(),
                    actual: actual_sha,
                });
            }
            let actual_fnv = fnv1a64_hex(bytes);
            if actual_fnv != rec.fnv1a64_hex {
                return Err(PackagerError::ChecksumMismatch {
                    path: path.clone(),
                    expected: rec.fnv1a64_hex.clone(),
                    actual: actual_fnv,
                });
            }
        }
        Ok(())
    }

    /// Validates all stored digest hex formats without requiring raw payloads.
    pub fn validate_formats(&self) -> Result<(), PackagerError> {
        for rec in self.records.values() {
            validate_sha256_hex(&rec.sha256_hex)?;
            validate_fnv1a64_hex(&rec.fnv1a64_hex)?;
        }
        Ok(())
    }
}

/// One row in the NonCommercial attribution/notice ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttributionEntry {
    pub path: String,
    pub class: AssetLicenseClass,
    pub license_id: String,
    pub notice: String,
    pub commercial_fallback: Option<String>,
}

/// Violation emitted when a bundle fails the licensing gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseViolation {
    pub path: String,
    pub class: AssetLicenseClass,
    pub reason: String,
}

/// Result of evaluating a bundle's assets against a [`DistributionProfile`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseGateReport {
    pub profile: DistributionProfile,
    pub passed: bool,
    pub violations: Vec<LicenseViolation>,
    pub attribution_ledger: Vec<AttributionEntry>,
}

/// Deterministic HTTP header + offline manifest requirements for Browser WASM delivery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WasmDeliveryConfig {
    pub headers: BTreeMap<String, String>,
    pub wasm_mime_type: String,
    pub boot_manifest_path: Option<String>,
    pub referenced_urls: Vec<String>,
}

impl WasmDeliveryConfig {
    /// Returns a compliant offline Browser WASM delivery configuration.
    #[must_use]
    pub fn compliant_default() -> Self {
        let mut headers = BTreeMap::new();
        headers.insert(
            "Cross-Origin-Opener-Policy".to_owned(),
            "same-origin".to_owned(),
        );
        headers.insert(
            "Cross-Origin-Embedder-Policy".to_owned(),
            "require-corp".to_owned(),
        );
        headers.insert(
            "Cache-Control".to_owned(),
            "public, max-age=31536000, immutable".to_owned(),
        );
        Self {
            headers,
            wasm_mime_type: "application/wasm".to_owned(),
            boot_manifest_path: Some("boot-manifest.json".to_owned()),
            referenced_urls: vec![
                "./index.html".to_owned(),
                "./pkg/elysian_fields.wasm".to_owned(),
                "./boot-manifest.json".to_owned(),
            ],
        }
    }
}

/// Individual pass/fail check entry in [`WasmDeliveryChecklist`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChecklistItem {
    pub id: String,
    pub passed: bool,
    pub detail: String,
}

/// Evaluation result for the Browser WASM delivery checklist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WasmDeliveryChecklist {
    pub items: Vec<ChecklistItem>,
    pub external_cdn_urls: Vec<String>,
    pub all_passed: bool,
}

fn is_external_url(url: &str) -> bool {
    if url
        .chars()
        .any(ef_core::spoiler_norm::is_control_or_invisible_char)
    {
        return true;
    }
    let trimmed = url.trim().to_ascii_lowercase();
    trimmed.contains("://")
        || trimmed.starts_with("//")
        || trimmed.starts_with("data:")
        || trimmed.starts_with("blob:")
        || trimmed.starts_with("file:")
        || trimmed.starts_with("javascript:")
}

/// Evaluates Browser WASM headers, MIME type, CDN prohibition, and offline boot manifest.
#[must_use]
pub fn evaluate_wasm_delivery(config: &WasmDeliveryConfig) -> WasmDeliveryChecklist {
    let coop = config
        .headers
        .get("Cross-Origin-Opener-Policy")
        .map(String::as_str);
    let coep = config
        .headers
        .get("Cross-Origin-Embedder-Policy")
        .map(String::as_str);
    let cache_control = config.headers.get("Cache-Control").map(String::as_str);

    let external_cdn_urls: Vec<String> = config
        .referenced_urls
        .iter()
        .filter(|u| is_external_url(u))
        .cloned()
        .collect();

    let boot_manifest_ok = config
        .boot_manifest_path
        .as_deref()
        .is_some_and(|p| !p.trim().is_empty() && !is_external_url(p));

    let items = vec![
        ChecklistItem {
            id: "wasm.coop".to_owned(),
            passed: coop == Some("same-origin"),
            detail: format!("Cross-Origin-Opener-Policy={}", coop.unwrap_or("<missing>")),
        },
        ChecklistItem {
            id: "wasm.coep".to_owned(),
            passed: coep == Some("require-corp"),
            detail: format!(
                "Cross-Origin-Embedder-Policy={}",
                coep.unwrap_or("<missing>")
            ),
        },
        ChecklistItem {
            id: "wasm.mime_type".to_owned(),
            passed: config.wasm_mime_type == "application/wasm",
            detail: format!("wasm_mime_type={}", config.wasm_mime_type),
        },
        ChecklistItem {
            id: "wasm.cache_control".to_owned(),
            passed: cache_control.is_some_and(|v| !v.trim().is_empty()),
            detail: format!("Cache-Control={}", cache_control.unwrap_or("<missing>")),
        },
        ChecklistItem {
            id: "wasm.no_external_cdn".to_owned(),
            passed: external_cdn_urls.is_empty(),
            detail: format!("external_urls={}", external_cdn_urls.len()),
        },
        ChecklistItem {
            id: "wasm.offline_boot_manifest".to_owned(),
            passed: boot_manifest_ok,
            detail: format!(
                "boot_manifest={}",
                config.boot_manifest_path.as_deref().unwrap_or("<missing>")
            ),
        },
    ];

    let all_passed = items.iter().all(|item| item.passed);
    WasmDeliveryChecklist {
        items,
        external_cdn_urls,
        all_passed,
    }
}

/// Complete deterministic release bundle manifest produced by [`ReleasePackager`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseBundleManifest {
    pub schema_version: u32,
    pub version: String,
    pub target: ReleaseTarget,
    pub target_triple: String,
    pub archive_filename: String,
    pub profile: DistributionProfile,
    pub size_budget_bytes: u64,
    pub total_size_bytes: u64,
    pub within_size_budget: bool,
    pub offline_self_contained: bool,
    pub integrity_table: ArtifactIntegrityTable,
    pub license_report: LicenseGateReport,
    pub wasm_checklist: Option<WasmDeliveryChecklist>,
    pub bundle_sha256: String,
}

impl ReleaseBundleManifest {
    /// Serializes this manifest to canonical pretty JSON.
    pub fn to_json(&self) -> Result<String, PackagerError> {
        serde_json::to_string_pretty(self)
            .map_err(|err| PackagerError::Serialization(err.to_string()))
    }

    /// Deserializes a manifest from JSON.
    pub fn from_json(raw: &str) -> Result<Self, PackagerError> {
        serde_json::from_str(raw).map_err(|err| PackagerError::Serialization(err.to_string()))
    }
}

/// Deterministic release readiness report spanning one or more target bundles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseReadinessReport {
    pub schema_version: u32,
    pub version: String,
    pub profile: DistributionProfile,
    pub bundles: Vec<ReleaseBundleManifest>,
    pub all_ready: bool,
    pub report_sha256: String,
}

impl ReleaseReadinessReport {
    /// Renders the readiness report as deterministic JSON.
    pub fn to_json(&self) -> Result<String, PackagerError> {
        serde_json::to_string_pretty(self)
            .map_err(|err| PackagerError::Serialization(err.to_string()))
    }

    /// Renders the readiness report as concise Markdown suitable for release gates.
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("# Release Readiness Report v{}\n\n", self.version));
        out.push_str(&format!("- Profile: `{:?}`\n", self.profile));
        out.push_str(&format!("- All Ready: `{}`\n", self.all_ready));
        out.push_str(&format!("- Report SHA-256: `{}`\n\n", self.report_sha256));
        out.push_str("| Target | Archive | Size / Budget | Offline | License | WASM |\n");
        out.push_str("| --- | --- | --- | --- | --- | --- |\n");
        for bundle in &self.bundles {
            let wasm = match &bundle.wasm_checklist {
                Some(c) => {
                    if c.all_passed {
                        "PASS"
                    } else {
                        "FAIL"
                    }
                }
                None => "N/A",
            };
            let offline = if bundle.offline_self_contained {
                "PASS"
            } else {
                "FAIL"
            };
            let license = if bundle.license_report.passed {
                "PASS"
            } else {
                "FAIL"
            };
            out.push_str(&format!(
                "| {:?} | `{}` | {} / {} | {} | {} | {} |\n",
                bundle.target,
                bundle.archive_filename,
                bundle.total_size_bytes,
                bundle.size_budget_bytes,
                offline,
                license,
                wasm
            ));
        }
        out
    }
}

/// Deterministic cross-platform release packager with integrity, licensing, and WASM gates.
#[derive(Debug, Clone)]
pub struct ReleasePackager {
    pub version: String,
    pub profile: DistributionProfile,
    size_budgets: BTreeMap<ReleaseTarget, u64>,
}

impl ReleasePackager {
    /// Creates a new packager for `version` and `profile` using default target size budgets.
    #[must_use]
    pub fn new(version: impl Into<String>, profile: DistributionProfile) -> Self {
        let mut size_budgets = BTreeMap::new();
        for target in ReleaseTarget::ALL {
            size_budgets.insert(target, target.default_size_budget_bytes());
        }
        Self {
            version: version.into(),
            profile,
            size_budgets,
        }
    }

    /// Overrides the byte size budget for `target`.
    #[must_use]
    pub fn with_size_budget(mut self, target: ReleaseTarget, budget_bytes: u64) -> Self {
        self.size_budgets.insert(target, budget_bytes);
        self
    }

    /// Returns the configured byte budget for `target`.
    #[must_use]
    pub fn size_budget(&self, target: ReleaseTarget) -> u64 {
        self.size_budgets
            .get(&target)
            .copied()
            .unwrap_or_else(|| target.default_size_budget_bytes())
    }

    /// Evaluates licensing compliance for a set of artifacts under `self.profile`.
    #[must_use]
    pub fn evaluate_licenses(&self, artifacts: &[ReleaseArtifactSpec]) -> LicenseGateReport {
        let mut violations = Vec::new();
        let mut attribution_ledger = Vec::new();

        let mut sorted: Vec<&ReleaseArtifactSpec> = artifacts.iter().collect();
        sorted.sort_by(|a, b| a.path.cmp(&b.path));

        for art in sorted {
            if art.license.license_id.trim().is_empty() {
                violations.push(LicenseViolation {
                    path: art.path.clone(),
                    class: art.license.class,
                    reason: "missing SPDX/license identifier".to_owned(),
                });
                continue;
            }
            let restricted =
                art.license.non_commercial_only || art.license.class.is_non_commercial_restricted();
            match self.profile {
                DistributionProfile::Commercial if restricted => {
                    violations.push(LicenseViolation {
                        path: art.path.clone(),
                        class: art.license.class,
                        reason: format!(
                            "asset class {:?} / license `{}` is forbidden under Commercial distribution",
                            art.license.class, art.license.license_id
                        ),
                    });
                }
                DistributionProfile::NonCommercial if restricted => {
                    let notice = art.license.attribution_notice.clone().unwrap_or_else(|| {
                        format!("Non-commercial asset: {}", art.license.license_id)
                    });
                    attribution_ledger.push(AttributionEntry {
                        path: art.path.clone(),
                        class: art.license.class,
                        license_id: art.license.license_id.clone(),
                        notice,
                        commercial_fallback: art.license.commercial_fallback.clone(),
                    });
                }
                _ => {}
            }
        }

        let passed = violations.is_empty();
        LicenseGateReport {
            profile: self.profile,
            passed,
            violations,
            attribution_ledger,
        }
    }

    /// Packages and validates a single target bundle, failing closed on missing required
    /// entries, non-offline artifacts, over-budget sizes, licensing violations, or failed
    /// Browser WASM delivery checklists.
    pub fn package_target(
        &self,
        target: ReleaseTarget,
        artifacts: &[ReleaseArtifactSpec],
        wasm_config: Option<&WasmDeliveryConfig>,
    ) -> Result<ReleaseBundleManifest, PackagerError> {
        crate::manifest::validate_version(&self.version)?;
        if artifacts.is_empty() {
            return Err(PackagerError::Serialization(format!(
                "target {target:?} bundle cannot be empty"
            )));
        }

        let mut records = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let mut total_size_bytes = 0u64;
        let mut offline_self_contained = true;

        for art in artifacts {
            crate::manifest::validate_relative_bundle_path(&art.path)?;
            if !seen.insert(art.path.as_str()) {
                return Err(PackagerError::Serialization(format!(
                    "duplicate artifact path `{}` for target {target:?}",
                    art.path
                )));
            }
            if !art.offline_self_contained {
                offline_self_contained = false;
            }
            let size_bytes = art.bytes.len() as u64;
            total_size_bytes = total_size_bytes.saturating_add(size_bytes);
            records.insert(
                art.path.clone(),
                IntegrityRecord {
                    path: art.path.clone(),
                    size_bytes,
                    sha256_hex: sha256_hex(&art.bytes),
                    fnv1a64_hex: fnv1a64_hex(&art.bytes),
                    offline_self_contained: art.offline_self_contained,
                },
            );
        }

        // Enforce required platform entry paths.
        for req in target.required_entry_paths() {
            if !records.contains_key(*req) {
                return Err(PackagerError::MissingArtifact((*req).to_owned()));
            }
        }

        // Enforce offline self-contained rule.
        if !offline_self_contained {
            return Err(PackagerError::Serialization(format!(
                "target {target:?} bundle contains non-offline external artifact"
            )));
        }

        // Enforce size budget.
        let size_budget_bytes = self.size_budget(target);
        let within_size_budget = total_size_bytes <= size_budget_bytes;
        if !within_size_budget {
            return Err(PackagerError::SizeMismatch {
                path: target.archive_filename(&self.version),
                expected: size_budget_bytes,
                actual: total_size_bytes,
            });
        }

        // Enforce licensing gate (fail closed under Commercial).
        let license_report = self.evaluate_licenses(artifacts);
        if !license_report.passed {
            let first = &license_report.violations[0];
            return Err(PackagerError::DisallowedLicense {
                name: first.path.clone(),
                license: format!("{:?}", first.class),
                reason: first.reason.clone(),
            });
        }

        // Enforce Browser WASM delivery checklist when targeting BrowserWasm.
        let wasm_checklist = if target == ReleaseTarget::BrowserWasm {
            let cfg = wasm_config.ok_or_else(|| {
                PackagerError::Serialization(
                    "BrowserWasm target requires a WasmDeliveryConfig".to_owned(),
                )
            })?;
            let checklist = evaluate_wasm_delivery(cfg);
            if !checklist.all_passed {
                return Err(PackagerError::Serialization(format!(
                    "BrowserWasm delivery checklist failed: {:?}",
                    checklist
                        .items
                        .iter()
                        .filter(|i| !i.passed)
                        .map(|i| i.id.as_str())
                        .collect::<Vec<_>>()
                )));
            }
            Some(checklist)
        } else {
            None
        };

        let archive_filename = target.archive_filename(&self.version);
        let integrity_table = ArtifactIntegrityTable { records };
        let digest_input = serde_json::to_vec(&(
            RELEASE_PACKAGER_SCHEMA_VERSION,
            &self.version,
            target,
            &archive_filename,
            self.profile,
            total_size_bytes,
            &integrity_table,
            &license_report,
            &wasm_checklist,
        ))
        .map_err(|err| PackagerError::Serialization(err.to_string()))?;
        let bundle_sha256 = sha256_hex(&digest_input);

        Ok(ReleaseBundleManifest {
            schema_version: RELEASE_PACKAGER_SCHEMA_VERSION,
            version: self.version.clone(),
            target,
            target_triple: target.target_triple().to_owned(),
            archive_filename,
            profile: self.profile,
            size_budget_bytes,
            total_size_bytes,
            within_size_budget,
            offline_self_contained,
            integrity_table,
            license_report,
            wasm_checklist,
            bundle_sha256,
        })
    }

    /// Builds a full readiness report across a slice of already-packaged bundles.
    pub fn build_readiness_report(
        &self,
        mut bundles: Vec<ReleaseBundleManifest>,
    ) -> Result<ReleaseReadinessReport, PackagerError> {
        bundles.sort_by_key(|b| b.target);
        let all_ready = !bundles.is_empty()
            && bundles.iter().all(|b| {
                b.within_size_budget
                    && b.offline_self_contained
                    && b.license_report.passed
                    && b.wasm_checklist.as_ref().is_none_or(|c| c.all_passed)
            });
        let raw = serde_json::to_vec(&(
            RELEASE_PACKAGER_SCHEMA_VERSION,
            &self.version,
            self.profile,
            all_ready,
            &bundles,
        ))
        .map_err(|err| PackagerError::Serialization(err.to_string()))?;
        Ok(ReleaseReadinessReport {
            schema_version: RELEASE_PACKAGER_SCHEMA_VERSION,
            version: self.version.clone(),
            profile: self.profile,
            bundles,
            all_ready,
            report_sha256: sha256_hex(&raw),
        })
    }
}

/// Builds a synthetic compliant artifact set for `target`.
#[must_use]
pub fn synthetic_target_artifacts(
    target: ReleaseTarget,
    version: &str,
) -> Vec<ReleaseArtifactSpec> {
    let mut out = Vec::new();
    for path in target.required_entry_paths() {
        out.push(ReleaseArtifactSpec {
            path: (*path).to_owned(),
            bytes: format!("{}:{version}:{path}", target.slug()).into_bytes(),
            license: AssetLicenseMeta::first_party("MIT"),
            offline_self_contained: true,
        });
    }
    out.push(ReleaseArtifactSpec {
        path: "licenses/NOTICE.txt".to_owned(),
        bytes: format!("Elysian Fields v{version} offline notices\n").into_bytes(),
        license: AssetLicenseMeta::first_party("MIT"),
        offline_self_contained: true,
    });
    out
}

/// Runs the deterministic G74.3 showcase packaging all 6 cross-platform targets
/// under `DistributionProfile::Commercial`.
pub fn showcase_release_packager() -> Result<ReleaseReadinessReport, PackagerError> {
    let version = "0.2.0";
    let packager = ReleasePackager::new(version, DistributionProfile::Commercial);
    let wasm_cfg = WasmDeliveryConfig::compliant_default();
    let mut bundles = Vec::with_capacity(ReleaseTarget::ALL.len());
    for target in ReleaseTarget::ALL {
        let artifacts = synthetic_target_artifacts(target, version);
        let cfg = if target == ReleaseTarget::BrowserWasm {
            Some(&wasm_cfg)
        } else {
            None
        };
        bundles.push(packager.package_target(target, &artifacts, cfg)?);
    }
    packager.build_readiness_report(bundles)
}
