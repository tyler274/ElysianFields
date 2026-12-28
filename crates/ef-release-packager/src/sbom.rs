//! Offline SBOM and strict SPDX license allowlist compliance auditor.

use crate::error::PackagerError;
use crate::manifest::validate_version;
use crate::sha256::{sha256_hex, validate_sha256_hex};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Schema version for serialized SBOM audit reports.
pub const SBOM_SCHEMA_VERSION: u32 = 1;

/// Exact fail-closed SPDX license allowlist enforced for offline release bundles.
pub const ALLOWED_SPDX_LICENSES: &[&str] = &[
    "MIT",
    "Apache-2.0",
    "BSD-3-Clause",
    "BSD-2-Clause",
    "ISC",
    "MPL-2.0",
    "Zlib",
    "Unicode-3.0",
];

/// Single software component recorded in an offline release SBOM.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SbomComponent {
    pub name: String,
    pub version: String,
    pub spdx_license: Option<String>,
    pub sha256: Option<String>,
    pub purl: String,
    pub is_workspace_member: bool,
}

impl SbomComponent {
    /// Constructs a Cargo component entry with canonical `pkg:cargo/<name>@<version>` purl.
    #[must_use]
    pub fn cargo(
        name: &str,
        version: &str,
        spdx_license: Option<&str>,
        sha256: Option<&str>,
        is_workspace_member: bool,
    ) -> Self {
        Self {
            name: name.to_owned(),
            version: version.to_owned(),
            spdx_license: spdx_license.map(ToOwned::to_owned),
            sha256: sha256.map(ToOwned::to_owned),
            purl: format!("pkg:cargo/{name}@{version}"),
            is_workspace_member,
        }
    }
}

/// Verified, deterministically sorted offline SBOM audit report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SbomAuditReport {
    pub schema_version: u32,
    pub app_version: String,
    pub component_count: usize,
    pub allowed_licenses: Vec<String>,
    pub components: Vec<SbomComponent>,
    pub compliant: bool,
    pub sbom_sha256: String,
}

/// Validates a Cargo component name (`[A-Za-z0-9][A-Za-z0-9_-]*`).
pub fn validate_package_name(name: &str) -> Result<(), PackagerError> {
    let bytes = name.as_bytes();
    let ok = !bytes.is_empty()
        && bytes.len() <= 128
        && bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
    if ok {
        Ok(())
    } else {
        Err(PackagerError::InvalidPackageName(name.to_owned()))
    }
}

/// Returns `true` iff `version` is an exact pinned semver string (no ranges or wildcards).
#[must_use]
pub fn is_pinned_semver(version: &str) -> bool {
    if version.is_empty() || version.len() > 64 {
        return false;
    }
    if version.contains('*')
        || version.contains('^')
        || version.contains('~')
        || version.contains('=')
        || version.contains('<')
        || version.contains('>')
        || version.contains(',')
        || version.contains(':')
        || version.chars().any(char::is_whitespace)
    {
        return false;
    }

    let core = version.split('+').next().unwrap_or(version);
    let (numbers, pre) = match core.split_once('-') {
        Some((n, p)) => (n, Some(p)),
        None => (core, None),
    };
    let mut parts = numbers.split('.');
    let major = parts.next();
    let minor = parts.next();
    let patch = parts.next();
    if parts.next().is_some() {
        return false;
    }
    let valid_num = |seg: Option<&str>| {
        seg.is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
    };
    if !(valid_num(major) && valid_num(minor) && valid_num(patch)) {
        return false;
    }
    if let Some(pre_tag) = pre {
        let valid_pre = !pre_tag.is_empty()
            && pre_tag.split('.').all(|seg| {
                !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            });
        if !valid_pre {
            return false;
        }
    }
    true
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SpdxToken<'a> {
    LParen,
    RParen,
    And,
    Or,
    Ident(&'a str),
}

fn tokenize_spdx(expr: &str) -> Result<Vec<SpdxToken<'_>>, String> {
    let mut tokens = Vec::new();
    let bytes = expr.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'(' => {
                tokens.push(SpdxToken::LParen);
                i += 1;
            }
            b')' => {
                tokens.push(SpdxToken::RParen);
                i += 1;
            }
            _ => {
                let start = i;
                while i < bytes.len()
                    && !matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n' | b'(' | b')')
                {
                    i += 1;
                }
                let word = &expr[start..i];
                match word {
                    "AND" => tokens.push(SpdxToken::And),
                    "OR" => tokens.push(SpdxToken::Or),
                    "WITH" => {
                        return Err("SPDX `WITH` license exceptions are not allowlisted".to_owned());
                    }
                    _ => {
                        if !word
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'+'))
                        {
                            return Err(format!("invalid SPDX token `{word}`"));
                        }
                        tokens.push(SpdxToken::Ident(word));
                    }
                }
            }
        }
    }
    if tokens.is_empty() {
        return Err("empty SPDX expression".to_owned());
    }
    Ok(tokens)
}

/// Maximum parenthesis nesting depth accepted by the SPDX expression parser.
const MAX_SPDX_DEPTH: usize = 32;

struct SpdxParser<'a> {
    tokens: &'a [SpdxToken<'a>],
    pos: usize,
    allowlist: &'a [&'a str],
    depth: usize,
}

impl<'a> SpdxParser<'a> {
    fn parse_or(&mut self) -> Result<bool, String> {
        let mut acc = self.parse_and()?;
        while self.pos < self.tokens.len() && self.tokens[self.pos] == SpdxToken::Or {
            self.pos += 1;
            let rhs = self.parse_and()?;
            acc = acc || rhs;
        }
        Ok(acc)
    }

    fn parse_and(&mut self) -> Result<bool, String> {
        let mut acc = self.parse_primary()?;
        while self.pos < self.tokens.len() && self.tokens[self.pos] == SpdxToken::And {
            self.pos += 1;
            let rhs = self.parse_primary()?;
            acc = acc && rhs;
        }
        Ok(acc)
    }

    fn parse_primary(&mut self) -> Result<bool, String> {
        let token = self
            .tokens
            .get(self.pos)
            .ok_or_else(|| "unexpected end of SPDX expression".to_owned())?;
        self.pos += 1;
        match *token {
            SpdxToken::LParen => {
                if self.depth >= MAX_SPDX_DEPTH {
                    return Err("SPDX expression nesting depth exceeds maximum".to_owned());
                }
                self.depth += 1;
                let inner = self.parse_or()?;
                self.depth -= 1;
                match self.tokens.get(self.pos) {
                    Some(SpdxToken::RParen) => {
                        self.pos += 1;
                        Ok(inner)
                    }
                    _ => Err("unclosed parenthesis in SPDX expression".to_owned()),
                }
            }
            SpdxToken::Ident(id) => Ok(self.allowlist.contains(&id)),
            SpdxToken::RParen | SpdxToken::And | SpdxToken::Or => {
                Err("unexpected operator or closing parenthesis in SPDX expression".to_owned())
            }
        }
    }
}

/// Evaluates an SPDX license expression against `allowlist` (fail-closed).
///
/// - `OR` succeeds if at least one alternative is in `allowlist`.
/// - `AND` succeeds only if every conjunct is in `allowlist`.
/// - Unknown syntax, `WITH` exceptions, empty input, or copyleft/unknown identifiers fail closed.
pub fn evaluate_spdx_expression(expr: &str, allowlist: &[&str]) -> Result<bool, String> {
    let tokens = tokenize_spdx(expr)?;
    let mut parser = SpdxParser {
        tokens: &tokens,
        pos: 0,
        allowlist,
        depth: 0,
    };
    let result = parser.parse_or()?;
    if parser.pos != parser.tokens.len() {
        return Err("trailing tokens in SPDX expression".to_owned());
    }
    Ok(result)
}

/// Audits a component slice against pinning, uniqueness, and strict SPDX allowlist policies.
pub fn audit_sbom(
    app_version: &str,
    components: &[SbomComponent],
) -> Result<SbomAuditReport, PackagerError> {
    validate_version(app_version)?;
    if components.is_empty() {
        return Err(PackagerError::EmptySbom);
    }

    let mut seen = BTreeSet::new();
    let mut sorted = Vec::with_capacity(components.len());

    for comp in components {
        validate_package_name(&comp.name)?;
        if !is_pinned_semver(&comp.version) {
            return Err(PackagerError::UnpinnedDependency {
                name: comp.name.clone(),
                version: comp.version.clone(),
            });
        }
        if !seen.insert((comp.name.as_str(), comp.version.as_str())) {
            return Err(PackagerError::DuplicateComponent {
                name: comp.name.clone(),
                version: comp.version.clone(),
            });
        }
        if let Some(digest) = comp.sha256.as_deref() {
            validate_sha256_hex(digest)?;
        }
        let license = comp
            .spdx_license
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| PackagerError::MissingLicense(comp.name.clone()))?;

        match evaluate_spdx_expression(license, ALLOWED_SPDX_LICENSES) {
            Ok(true) => {}
            Ok(false) => {
                return Err(PackagerError::DisallowedLicense {
                    name: comp.name.clone(),
                    license: license.to_owned(),
                    reason: "license is not in the approved SPDX allowlist".to_owned(),
                });
            }
            Err(reason) => {
                return Err(PackagerError::DisallowedLicense {
                    name: comp.name.clone(),
                    license: license.to_owned(),
                    reason,
                });
            }
        }

        sorted.push(SbomComponent {
            name: comp.name.clone(),
            version: comp.version.clone(),
            spdx_license: Some(license.to_owned()),
            sha256: comp.sha256.clone(),
            purl: format!("pkg:cargo/{}@{}", comp.name, comp.version),
            is_workspace_member: comp.is_workspace_member,
        });
    }

    sorted.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.version.cmp(&b.version)));
    let canonical =
        serde_json::to_vec(&sorted).map_err(|err| PackagerError::Serialization(err.to_string()))?;
    let sbom_sha256 = sha256_hex(&canonical);

    Ok(SbomAuditReport {
        schema_version: SBOM_SCHEMA_VERSION,
        app_version: app_version.to_owned(),
        component_count: sorted.len(),
        allowed_licenses: ALLOWED_SPDX_LICENSES
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
        components: sorted,
        compliant: true,
        sbom_sha256,
    })
}

/// Renders a canonical CycloneDX 1.5-compatible JSON document from a verified SBOM report.
pub fn render_cyclonedx_json(report: &SbomAuditReport) -> Result<String, PackagerError> {
    #[derive(Serialize)]
    struct CdxLicense<'a> {
        id: &'a str,
    }
    #[derive(Serialize)]
    struct CdxLicenseEntry<'a> {
        expression: &'a str,
    }
    #[derive(Serialize)]
    struct CdxHash<'a> {
        alg: &'static str,
        content: &'a str,
    }
    #[derive(Serialize)]
    struct CdxComponent<'a> {
        #[serde(rename = "type")]
        kind: &'static str,
        name: &'a str,
        version: &'a str,
        purl: &'a str,
        licenses: Vec<CdxLicenseEntry<'a>>,
        hashes: Vec<CdxHash<'a>>,
    }
    #[derive(Serialize)]
    struct CdxDocument<'a> {
        #[serde(rename = "bomFormat")]
        bom_format: &'static str,
        #[serde(rename = "specVersion")]
        spec_version: &'static str,
        version: u32,
        metadata_sha256: &'a str,
        components: Vec<CdxComponent<'a>>,
        allowed_spdx: Vec<CdxLicense<'a>>,
    }

    let doc = CdxDocument {
        bom_format: "CycloneDX",
        spec_version: "1.5",
        version: report.schema_version,
        metadata_sha256: &report.sbom_sha256,
        components: report
            .components
            .iter()
            .map(|c| CdxComponent {
                kind: if c.is_workspace_member {
                    "application"
                } else {
                    "library"
                },
                name: &c.name,
                version: &c.version,
                purl: &c.purl,
                licenses: c
                    .spdx_license
                    .as_deref()
                    .map(|expr| vec![CdxLicenseEntry { expression: expr }])
                    .unwrap_or_default(),
                hashes: c
                    .sha256
                    .as_deref()
                    .map(|h| {
                        vec![CdxHash {
                            alg: "SHA-256",
                            content: h,
                        }]
                    })
                    .unwrap_or_default(),
            })
            .collect(),
        allowed_spdx: report
            .allowed_licenses
            .iter()
            .map(|id| CdxLicense { id })
            .collect(),
    };

    serde_json::to_string_pretty(&doc).map_err(|err| PackagerError::Serialization(err.to_string()))
}
