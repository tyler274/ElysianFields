//! Strict MV3 manifest, CSP, connector-neutrality, and Decision D2 bundle-size auditor.

use std::fs;
use std::path::Path;

use serde_json::Value;
use thiserror::Error;

/// Decision D2 hard upper bound (1.0 MiB) on extension popup asset bundle size.
pub const MV3_POPUP_MAX_BYTES: usize = 1_048_576;
const MAX_MANIFEST_JSON_BYTES: u64 = 1_048_576;

/// Strict semantic popup uncompressed ceiling (20 KiB, < 2% of 1.0 MiB MV3 cap).
pub const MV3_POPUP_STRICT_UNCOMPRESSED_BYTES: usize = 20_480;

/// All 12 shipped UI locales required in the MV3 extension popup.
pub const POPUP_REQUIRED_LOCALES: [&str; 12] = [
    "en", "es", "fr", "pt", "de", "zh-Hans", "ja", "ko", "ar", "he", "vi", "hi",
];

/// RTL locales that must mirror layout (`dir="rtl"`) in the MV3 extension popup.
pub const POPUP_RTL_LOCALES: [&str; 2] = ["ar", "he"];

/// Forbidden vendor, host, and chart-part names that must never appear in core extension files.
const FORBIDDEN_NEUTRALITY_TOKENS: &[&str] = &[
    "epic",
    "cerner",
    "athenahealth",
    "eclinicalworks",
    "nextgen",
    "allscripts",
    "drchrono",
    "kipu",
    "elation",
    "practicefusion",
    "meditech",
    "problem_list",
    "medication_reconciliation",
    "progress_note",
    "chrome.storage.local",
    "chrome.storage.sync",
];

/// Security or neutrality defect detected in the MV3 extension package.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ExtensionAuditViolation {
    #[error("I/O error reading '{path}': {message}")]
    Io { path: String, message: String },
    #[error("manifest.json is invalid JSON: {message}")]
    InvalidJson { message: String },
    #[error("manifest_version must be 3")]
    InvalidManifestVersion,
    #[error("pre-granted host_permissions are forbidden; use optional_host_permissions only")]
    PreGrantedHostPermissionsForbidden,
    #[error("optional_host_permissions must declare least-privilege optional patterns")]
    MissingOptionalHostPermissions,
    #[error("strict MV3 CSP missing or invalid: {reason}")]
    InvalidCsp { reason: String },
    #[error(
        "core file '{file}' violated connector neutrality / storage policy with token '{token}'"
    )]
    NeutralityOrStorageViolation { file: String, token: &'static str },
    #[error("HTML file '{file}' contains forbidden inline script or inline handler")]
    InlineScriptDetected { file: String },
    #[error("MV3 popup bundle size {actual_bytes} B exceeds 1.0 MiB Decision D2 budget")]
    PopupBudgetExceeded { actual_bytes: usize },
    #[error("MV3 popup uncompressed size {actual_bytes} B exceeds strict {limit_bytes} B cap")]
    PopupStrictBudgetExceeded {
        actual_bytes: usize,
        limit_bytes: usize,
    },
    #[error("popup missing required locale '{locale}' in '{file}'")]
    MissingPopupLocale { file: String, locale: &'static str },
    #[error("popup missing RTL or logical CSS support: {detail}")]
    MissingRtlSupport { detail: &'static str },
    #[error("popup missing Light/Dark theme token or toggle: {detail}")]
    MissingThemeSupport { detail: &'static str },
    #[error("popup quick-capture triage violated zero-PHI / local-hash rule: {detail}")]
    TriagePrivacyViolation { detail: &'static str },
}

/// Summary produced when an MV3 extension package passes every security and budget audit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionAuditReport {
    pub manifest_version: u64,
    pub popup_total_bytes: usize,
    pub audited_files: Vec<String>,
}

/// Summary produced when the MV3 popup passes 12-locale RTL, theme, triage, and < 20 KiB checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PopupParityReport {
    pub base: ExtensionAuditReport,
    pub locale_count: usize,
    pub rtl_locale_count: usize,
}

/// Audits an MV3 extension directory (`manifest.json`, `worker.js`, `connector.js`, `popup.html`, `popup.css`, `popup.js`).
pub fn audit_extension_package(
    extension_dir: &Path,
) -> Result<ExtensionAuditReport, Vec<ExtensionAuditViolation>> {
    let mut violations = Vec::new();
    let manifest_path = extension_dir.join("manifest.json");
    let meta = match fs::metadata(&manifest_path) {
        Ok(m) => m,
        Err(err) => {
            return Err(vec![ExtensionAuditViolation::Io {
                path: manifest_path.display().to_string(),
                message: err.to_string(),
            }]);
        }
    };
    if meta.len() > MAX_MANIFEST_JSON_BYTES {
        return Err(vec![ExtensionAuditViolation::InvalidJson {
            message: format!(
                "manifest.json size {} B exceeds max cap {MAX_MANIFEST_JSON_BYTES} B",
                meta.len()
            ),
        }]);
    }
    let manifest_raw = match fs::read_to_string(&manifest_path) {
        Ok(content) => content,
        Err(err) => {
            return Err(vec![ExtensionAuditViolation::Io {
                path: manifest_path.display().to_string(),
                message: err.to_string(),
            }]);
        }
    };

    let manifest: Value = match serde_json::from_str(&manifest_raw) {
        Ok(v) => v,
        Err(err) => {
            return Err(vec![ExtensionAuditViolation::InvalidJson {
                message: err.to_string(),
            }]);
        }
    };

    let manifest_version = manifest
        .get("manifest_version")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if manifest_version != 3 {
        violations.push(ExtensionAuditViolation::InvalidManifestVersion);
    }

    if manifest.get("host_permissions").is_some() {
        violations.push(ExtensionAuditViolation::PreGrantedHostPermissionsForbidden);
    }

    let has_optional_hosts = manifest
        .get("optional_host_permissions")
        .and_then(Value::as_array)
        .is_some_and(|arr| !arr.is_empty());
    if !has_optional_hosts {
        violations.push(ExtensionAuditViolation::MissingOptionalHostPermissions);
    }

    validate_mv3_csp(&manifest, &mut violations);

    let core_files = [
        "manifest.json",
        "worker.js",
        "connector.js",
        "popup.html",
        "popup.css",
        "popup.js",
    ];
    let mut audited_files = Vec::new();
    let mut popup_total_bytes = 0usize;

    for rel in core_files {
        let full_path = extension_dir.join(rel);
        let content = match fs::read_to_string(&full_path) {
            Ok(c) => c,
            Err(err) => {
                violations.push(ExtensionAuditViolation::Io {
                    path: full_path.display().to_string(),
                    message: err.to_string(),
                });
                continue;
            }
        };
        audited_files.push(rel.to_owned());

        if rel.starts_with("popup.") {
            popup_total_bytes = popup_total_bytes.saturating_add(content.len());
        }

        let lower = content.to_ascii_lowercase();
        for token in FORBIDDEN_NEUTRALITY_TOKENS {
            if lower.contains(token) {
                violations.push(ExtensionAuditViolation::NeutralityOrStorageViolation {
                    file: rel.to_owned(),
                    token,
                });
            }
        }

        if rel.ends_with(".html") && has_inline_script_or_handler(&lower) {
            violations.push(ExtensionAuditViolation::InlineScriptDetected {
                file: rel.to_owned(),
            });
        }
    }

    if popup_total_bytes > MV3_POPUP_MAX_BYTES {
        violations.push(ExtensionAuditViolation::PopupBudgetExceeded {
            actual_bytes: popup_total_bytes,
        });
    }

    if !violations.is_empty() {
        return Err(violations);
    }

    Ok(ExtensionAuditReport {
        manifest_version,
        popup_total_bytes,
        audited_files,
    })
}

/// Audits the MV3 popup for 12-locale RTL parity, WCAG Light/Dark theme tokens,
/// local-hash Quick-Capture Triage with zero raw PHI persistence, and `< 20 KiB` size.
pub fn audit_popup_parity(
    extension_dir: &Path,
) -> Result<PopupParityReport, Vec<ExtensionAuditViolation>> {
    let base = audit_extension_package(extension_dir)?;
    let mut violations = Vec::new();

    if base.popup_total_bytes >= MV3_POPUP_STRICT_UNCOMPRESSED_BYTES {
        violations.push(ExtensionAuditViolation::PopupStrictBudgetExceeded {
            actual_bytes: base.popup_total_bytes,
            limit_bytes: MV3_POPUP_STRICT_UNCOMPRESSED_BYTES,
        });
    }

    let read_file = |name: &str| -> Result<String, ExtensionAuditViolation> {
        let p = extension_dir.join(name);
        fs::read_to_string(&p).map_err(|err| ExtensionAuditViolation::Io {
            path: p.display().to_string(),
            message: err.to_string(),
        })
    };

    let popup_html = match read_file("popup.html") {
        Ok(c) => c,
        Err(err) => return Err(vec![err]),
    };
    let popup_css = match read_file("popup.css") {
        Ok(c) => c,
        Err(err) => return Err(vec![err]),
    };
    let popup_js = match read_file("popup.js") {
        Ok(c) => c,
        Err(err) => return Err(vec![err]),
    };

    for locale in POPUP_REQUIRED_LOCALES {
        let html_option = format!("value=\"{locale}\"");
        if !popup_html.contains(&html_option) {
            violations.push(ExtensionAuditViolation::MissingPopupLocale {
                file: "popup.html".to_owned(),
                locale,
            });
        }
        let js_unquoted = format!("{locale}:");
        let js_quoted = format!("\"{locale}\":");
        if !popup_js.contains(&js_unquoted) && !popup_js.contains(&js_quoted) {
            violations.push(ExtensionAuditViolation::MissingPopupLocale {
                file: "popup.js".to_owned(),
                locale,
            });
        }
    }

    for rtl in POPUP_RTL_LOCALES {
        let quoted = format!("\"{rtl}\"");
        if !popup_js.contains(&quoted) {
            violations.push(ExtensionAuditViolation::MissingRtlSupport {
                detail: "popup.js must register both 'ar' and 'he' as RTL locales",
            });
            break;
        }
    }
    if !popup_js.contains("document.documentElement.dir")
        || !popup_js.contains("document.documentElement.lang")
    {
        violations.push(ExtensionAuditViolation::MissingRtlSupport {
            detail: "popup.js must set document.documentElement.lang and .dir",
        });
    }
    for css_prop in [
        "inset-inline-",
        "margin-inline-",
        "padding-inline:",
        "text-align: start",
    ] {
        if !popup_css.contains(css_prop) {
            violations.push(ExtensionAuditViolation::MissingRtlSupport {
                detail: "popup.css must use logical RTL properties (inset-inline-*, margin-inline-*, padding-inline, text-align: start)",
            });
            break;
        }
    }

    if !popup_css.contains(":root[data-theme=\"light\"]")
        || !popup_css.contains(":root[data-theme=\"dark\"]")
    {
        violations.push(ExtensionAuditViolation::MissingThemeSupport {
            detail: "popup.css must define both [data-theme=\"light\"] and [data-theme=\"dark\"]",
        });
    }
    if !popup_html.contains("id=\"btn-theme\"") || !popup_js.contains("dataset.theme") {
        violations.push(ExtensionAuditViolation::MissingThemeSupport {
            detail: "popup must wire interactive #btn-theme toggle updating dataset.theme",
        });
    }

    if !popup_html.contains("id=\"triage-form\"")
        || !popup_html.contains("id=\"triage-input\"")
        || !popup_html.contains("id=\"triage-status\"")
    {
        violations.push(ExtensionAuditViolation::TriagePrivacyViolation {
            detail: "popup.html missing Quick-Capture Triage controls",
        });
    }
    if !popup_js.contains("SHA-256") || !popup_js.contains("sha256FallbackHex") {
        violations.push(ExtensionAuditViolation::TriagePrivacyViolation {
            detail: "popup.js must hash triage metadata via Web Crypto SHA-256 with fallback",
        });
    }
    if !popup_js.contains("triageInputEl.value = \"\"") {
        violations.push(ExtensionAuditViolation::TriagePrivacyViolation {
            detail: "popup.js must immediately clear triage input after local hashing",
        });
    }
    for forbidden in [
        "localStorage",
        "sessionStorage",
        "innerHTML",
        "chrome.storage.session.set",
        "eval(",
    ] {
        if popup_js.contains(forbidden) {
            violations.push(ExtensionAuditViolation::TriagePrivacyViolation {
                detail: "popup.js must never persist raw triage input or use unsafe DOM/eval APIs",
            });
            break;
        }
    }

    if !violations.is_empty() {
        return Err(violations);
    }

    Ok(PopupParityReport {
        base,
        locale_count: POPUP_REQUIRED_LOCALES.len(),
        rtl_locale_count: POPUP_RTL_LOCALES.len(),
    })
}

fn validate_mv3_csp(manifest: &Value, violations: &mut Vec<ExtensionAuditViolation>) {
    let Some(csp) = manifest
        .get("content_security_policy")
        .and_then(|v| v.get("extension_pages"))
        .and_then(Value::as_str)
    else {
        violations.push(ExtensionAuditViolation::InvalidCsp {
            reason: "missing content_security_policy.extension_pages".to_owned(),
        });
        return;
    };

    let lower = csp.to_ascii_lowercase();
    for forbidden in [
        "'unsafe-inline'",
        "'unsafe-eval'",
        "*",
        "http:",
        "https:",
        "ws:",
        "wss:",
        "data:",
        "blob:",
    ] {
        if lower.contains(forbidden) {
            violations.push(ExtensionAuditViolation::InvalidCsp {
                reason: format!("contains forbidden CSP token {forbidden}"),
            });
        }
    }
    if !lower.contains("script-src 'self' 'wasm-unsafe-eval'") {
        violations.push(ExtensionAuditViolation::InvalidCsp {
            reason: "script-src must require 'self' 'wasm-unsafe-eval'".to_owned(),
        });
    }
    if !lower.contains("object-src 'self'") {
        violations.push(ExtensionAuditViolation::InvalidCsp {
            reason: "object-src must be 'self'".to_owned(),
        });
    }
}

fn has_inline_script_or_handler(lower_html: &str) -> bool {
    for forbidden in ["onclick=", "onload=", "onerror=", "style=", "javascript:"] {
        if lower_html.contains(forbidden) {
            return true;
        }
    }
    let mut rest = lower_html;
    while let Some(start) = rest.find("<script") {
        let after = &rest[start..];
        let Some(tag_end) = after.find('>') else {
            return true;
        };
        let open_tag = &after[..=tag_end];
        if !open_tag.contains("src=") {
            return true;
        }
        let body_start = &after[tag_end + 1..];
        let Some(close_idx) = body_start.find("</script>") else {
            return true;
        };
        if !body_start[..close_idx].trim().is_empty() {
            return true;
        }
        rest = &body_start[close_idx + "</script>".len()..];
    }
    false
}
