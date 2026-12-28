//! Workspace architecture boundary verifier (`EF-PLATFORM-0004` / `SCN-M3-0020`).
//!
//! Reads workspace `Cargo.toml` manifests and static client assets to enforce:
//! 1. Zero `bevy` dependencies in headless domain, harness, boundary, extension, public-site, or server crates.
//! 2. Zero cross-product imports between `ef-clinic-*` and `ef-mobile-*` crates.
//! 3. Zero product imports in shared crates (`ef-core`, `ef-harness`, `ef-connected-care`, `ef-clinical-lib`, `ef-encoder`) and zero DB/KV crates in `ef-harness`.
//! 4. Zero direct native health bridge calls inside mobile UI crates (`ef-mobile-client`).
//! 5. Zero provider or tool secrets bundled in client crates, `web/`, or `extension/`.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};

use thiserror::Error;

/// Maximum bytes read from any single manifest or source file during boundary audits (16 MiB).
pub const MAX_BOUNDARY_FILE_BYTES: u64 = 16 * 1024 * 1024;

pub mod boundary_clamp_and_zone_bounds;
pub use boundary_clamp_and_zone_bounds::{
    BOUNDARIES_KANI_HARNESS_COUNT, BoundaryBudgetState, BoundaryClampError, LayerZone,
    check_layer_access_pure, clamp_to_boundary_normalized_pure, clamp_to_boundary_pure,
    is_layer_dependency_allowed_pure, remaining_boundary_budget_pure, spend_boundary_budget_pure,
};

/// Violation detected by the workspace architecture boundary checker.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BoundaryViolation {
    #[error("headless crate '{crate_name}' must not depend on rendering engine 'bevy'")]
    HeadlessCrateDependsOnBevy { crate_name: String },
    #[error("cross-product import forbidden: '{crate_name}' depends on '{forbidden_dep}'")]
    CrossProductImport {
        crate_name: String,
        forbidden_dep: String,
    },
    #[error("shared crate '{crate_name}' must not depend on product crate '{forbidden_dep}'")]
    SharedCrateImportsProduct {
        crate_name: String,
        forbidden_dep: String,
    },
    #[error(
        "shared harness crate '{crate_name}' must not depend on persistence crate '{forbidden_dep}'"
    )]
    HarnessDependsOnPersistence {
        crate_name: String,
        forbidden_dep: String,
    },
    #[error(
        "mobile UI source '{path}' must not call native health bridge symbol '{symbol}' directly"
    )]
    MobileUiCallsNativeHealthBridge { path: String, symbol: &'static str },
    #[error("client asset '{path}' contains forbidden secret pattern '{pattern}'")]
    ClientSecretDetected { path: String, pattern: &'static str },
    #[error("I/O error reading '{path}': {message}")]
    Io { path: String, message: String },
}

/// Parsed summary of one workspace member's `Cargo.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrateManifestSummary {
    pub name: String,
    pub path: PathBuf,
    pub dependencies: Vec<String>,
}

fn read_bounded_utf8(path: &Path) -> Result<String, BoundaryViolation> {
    let meta = fs::symlink_metadata(path).map_err(|err| BoundaryViolation::Io {
        path: path.display().to_string(),
        message: err.to_string(),
    })?;
    if !meta.is_file() {
        return Err(BoundaryViolation::Io {
            path: path.display().to_string(),
            message: "refusing to read non-regular file or symlink".to_owned(),
        });
    }
    if meta.len() > MAX_BOUNDARY_FILE_BYTES {
        return Err(BoundaryViolation::Io {
            path: path.display().to_string(),
            message: format!(
                "file size {} exceeds maximum {} bytes",
                meta.len(),
                MAX_BOUNDARY_FILE_BYTES
            ),
        });
    }
    let file = fs::File::open(path).map_err(|err| BoundaryViolation::Io {
        path: path.display().to_string(),
        message: err.to_string(),
    })?;
    let mut buf = String::new();
    file.take(MAX_BOUNDARY_FILE_BYTES.saturating_add(1))
        .read_to_string(&mut buf)
        .map_err(|err| BoundaryViolation::Io {
            path: path.display().to_string(),
            message: err.to_string(),
        })?;
    if (buf.len() as u64) > MAX_BOUNDARY_FILE_BYTES {
        return Err(BoundaryViolation::Io {
            path: path.display().to_string(),
            message: format!(
                "file grew past maximum {} bytes while reading",
                MAX_BOUNDARY_FILE_BYTES
            ),
        });
    }
    Ok(buf)
}

fn is_safe_member_rel_path(rel: &str) -> bool {
    if rel.is_empty() || rel.contains('\0') {
        return false;
    }
    let path = Path::new(rel);
    if path.is_absolute() {
        return false;
    }
    path.components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// Parses workspace member paths from the root `Cargo.toml`.
pub fn load_workspace_manifests(
    workspace_root: &Path,
) -> Result<Vec<CrateManifestSummary>, BoundaryViolation> {
    let root_manifest_path = workspace_root.join("Cargo.toml");
    let raw = read_bounded_utf8(&root_manifest_path)?;

    let member_paths = parse_workspace_members(&raw);
    let mut manifests = Vec::with_capacity(member_paths.len());
    for rel in member_paths {
        if !is_safe_member_rel_path(&rel) {
            return Err(BoundaryViolation::Io {
                path: rel,
                message: "workspace member path must be a safe relative path".to_owned(),
            });
        }
        let cargo_toml = workspace_root.join(&rel).join("Cargo.toml");
        let content = read_bounded_utf8(&cargo_toml)?;
        let name = parse_package_name(&content).unwrap_or_else(|| rel.clone());
        let dependencies = parse_effective_dependencies(&content);
        manifests.push(CrateManifestSummary {
            name,
            path: cargo_toml,
            dependencies,
        });
    }
    Ok(manifests)
}

/// Audits parsed workspace crate manifests for dependency-level boundary violations.
#[must_use]
pub fn audit_manifest_dependencies(manifests: &[CrateManifestSummary]) -> Vec<BoundaryViolation> {
    let mut violations = Vec::new();

    for manifest in manifests {
        if is_headless_crate(&manifest.name)
            && manifest
                .dependencies
                .iter()
                .any(|dep| dep == "bevy" || dep.starts_with("bevy_"))
        {
            violations.push(BoundaryViolation::HeadlessCrateDependsOnBevy {
                crate_name: manifest.name.clone(),
            });
        }

        if manifest.name.starts_with("ef-clinic-") {
            for dep in &manifest.dependencies {
                if dep.starts_with("ef-mobile-") {
                    violations.push(BoundaryViolation::CrossProductImport {
                        crate_name: manifest.name.clone(),
                        forbidden_dep: dep.clone(),
                    });
                }
            }
        }

        if manifest.name.starts_with("ef-mobile-") {
            for dep in &manifest.dependencies {
                if dep.starts_with("ef-clinic-") {
                    violations.push(BoundaryViolation::CrossProductImport {
                        crate_name: manifest.name.clone(),
                        forbidden_dep: dep.clone(),
                    });
                }
            }
        }

        if is_shared_neutral_crate(&manifest.name) {
            for dep in &manifest.dependencies {
                if dep.starts_with("ef-clinic-") || dep.starts_with("ef-mobile-") {
                    violations.push(BoundaryViolation::SharedCrateImportsProduct {
                        crate_name: manifest.name.clone(),
                        forbidden_dep: dep.clone(),
                    });
                }
            }
        }

        if manifest.name == "ef-harness" {
            for dep in &manifest.dependencies {
                if is_forbidden_harness_persistence_crate(dep) {
                    violations.push(BoundaryViolation::HarnessDependsOnPersistence {
                        crate_name: manifest.name.clone(),
                        forbidden_dep: dep.clone(),
                    });
                }
            }
        }
    }

    violations
}

/// Verifies all architectural boundary rules across workspace manifests, client sources, `web/`, and `extension/`.
#[must_use]
pub fn audit_workspace_boundaries(workspace_root: &Path) -> Vec<BoundaryViolation> {
    let manifests = match load_workspace_manifests(workspace_root) {
        Ok(m) => m,
        Err(err) => return vec![err],
    };

    let mut violations = audit_manifest_dependencies(&manifests);

    for manifest in &manifests {
        let Some(crate_dir) = manifest.path.parent() else {
            continue;
        };
        if is_client_crate(&manifest.name) {
            scan_dir_for_secrets(crate_dir, workspace_root, &mut violations);
        }
        if manifest.name == "ef-mobile-client" || manifest.name == "ef-mobile-desktop" {
            scan_dir_for_mobile_ui_health_bridges(crate_dir, workspace_root, &mut violations);
        }
    }

    for static_dir_name in ["web", "extension"] {
        let static_dir = workspace_root.join(static_dir_name);
        if static_dir.is_dir() {
            scan_dir_for_secrets(&static_dir, workspace_root, &mut violations);
        }
    }

    violations
}

/// Identifies headless domain, harness, boundary, extension, public-site, and backend crates
/// that MUST NOT depend on `bevy`.
#[must_use]
pub fn is_headless_crate(name: &str) -> bool {
    matches!(
        name,
        "ef-core"
            | "ef-clinic-domain"
            | "ef-harness"
            | "ef-boundaries"
            | "elysian-smoke"
            | "ef-connected-care"
            | "ef-clinical-lib"
            | "ef-encoder"
            | "ef-patient-bank"
            | "ef-extension"
            | "ef-public-site"
            | "ef-migration-rehearsal"
            | "ef-pgwire"
    ) || name.ends_with("-domain")
        || name.ends_with("-server")
        || name.ends_with("-worker")
        || name.ends_with("-harness")
        || name.ends_with("-core")
        || name.ends_with("-workflows")
        || name.ends_with("-lib")
}

/// Identifies shared neutral crates that must never import product-specific crates.
#[must_use]
pub fn is_shared_neutral_crate(name: &str) -> bool {
    matches!(
        name,
        "ef-core"
            | "ef-harness"
            | "ef-connected-care"
            | "ef-clinical-lib"
            | "ef-encoder"
            | "ef-patient-bank"
            | "ef-extension"
            | "ef-public-site"
            | "ef-pgwire"
    )
}

/// Identifies database/KV persistence crates forbidden inside the shared execution harness.
#[must_use]
pub fn is_forbidden_harness_persistence_crate(dep: &str) -> bool {
    matches!(
        dep,
        "ef-pgwire"
            | "sqlx"
            | "postgres"
            | "tokio-postgres"
            | "deadpool-postgres"
            | "diesel"
            | "sea-orm"
            | "rusqlite"
            | "redis"
            | "fred"
            | "valkey"
    )
}

/// Identifies client/browser crates where provider and tool secrets must never be bundled.
#[must_use]
pub fn is_client_crate(name: &str) -> bool {
    name.starts_with("m1-")
        || name.starts_with("ef-ui-")
        || name == "ef-extension"
        || name.ends_with("-client")
        || name.ends_with("-desktop")
        || name.ends_with("-web")
}

const FORBIDDEN_CLIENT_SECRET_PATTERNS: &[&str] = &[
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "GEMINI_API_KEY",
    "DOPPLER_TOKEN",
    "DATABASE_URL",
    "BEGIN PRIVATE KEY",
    "BEGIN RSA PRIVATE KEY",
];

const FORBIDDEN_MOBILE_UI_HEALTH_SYMBOLS: &[&str] = &[
    "HKHealthStore",
    "HealthConnectClient",
    "androidx.health.connect",
    "HealthKitAdapter",
];

fn sorted_dir_paths(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    paths
}

fn scan_dir_for_secrets(dir: &Path, root: &Path, violations: &mut Vec<BoundaryViolation>) {
    for path in sorted_dir_paths(dir) {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            if path
                .file_name()
                .is_some_and(|n| n == "target" || n == "pkg")
            {
                continue;
            }
            scan_dir_for_secrets(&path, root, violations);
        } else if meta.is_file()
            && let Ok(content) = read_bounded_utf8(&path)
        {
            for pattern in FORBIDDEN_CLIENT_SECRET_PATTERNS {
                if content.contains(pattern) {
                    let rel = path
                        .strip_prefix(root)
                        .unwrap_or(&path)
                        .display()
                        .to_string();
                    violations.push(BoundaryViolation::ClientSecretDetected { path: rel, pattern });
                }
            }
        }
    }
}

/// Scans a mobile client source directory to ensure UI code never calls native health bridges directly.
pub fn scan_dir_for_mobile_ui_health_bridges(
    dir: &Path,
    root: &Path,
    violations: &mut Vec<BoundaryViolation>,
) {
    for path in sorted_dir_paths(dir) {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            if path
                .file_name()
                .is_some_and(|n| n == "target" || n == "pkg" || n == "tests")
            {
                continue;
            }
            scan_dir_for_mobile_ui_health_bridges(&path, root, violations);
        } else if meta.is_file()
            && path.extension().is_some_and(|ext| ext == "rs")
            && let Ok(content) = read_bounded_utf8(&path)
        {
            for symbol in FORBIDDEN_MOBILE_UI_HEALTH_SYMBOLS {
                if content.contains(symbol) {
                    let rel = path
                        .strip_prefix(root)
                        .unwrap_or(&path)
                        .display()
                        .to_string();
                    violations.push(BoundaryViolation::MobileUiCallsNativeHealthBridge {
                        path: rel,
                        symbol,
                    });
                }
            }
        }
    }
}

fn parse_workspace_members(cargo_toml: &str) -> Vec<String> {
    let mut in_members = false;
    let mut members = Vec::new();
    for line in cargo_toml.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("members") && trimmed.contains('[') {
            in_members = true;
            if trimmed.contains(']') {
                extract_quoted_strings(trimmed, &mut members);
                in_members = false;
            }
            continue;
        }
        if in_members {
            if trimmed.starts_with(']') {
                in_members = false;
                continue;
            }
            extract_quoted_strings(trimmed, &mut members);
        }
    }
    members
}

fn extract_quoted_strings(line: &str, out: &mut Vec<String>) {
    let mut rest = line;
    while let Some(start) = rest.find('"') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('"') else {
            break;
        };
        let value = &after[..end];
        if !value.is_empty() {
            out.push(value.to_owned());
        }
        rest = &after[end + 1..];
    }
}

fn parse_package_name(cargo_toml: &str) -> Option<String> {
    let mut in_package = false;
    for line in cargo_toml.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_package = trimmed == "[package]";
            continue;
        }
        if in_package
            && let Some(rest) = trimmed.strip_prefix("name")
            && let Some(val) = rest.trim_start().strip_prefix('=')
        {
            let name = val.trim().trim_matches('"');
            if !name.is_empty() {
                return Some(name.to_owned());
            }
        }
    }
    None
}

/// Parses effective crate dependencies from a `Cargo.toml` manifest.
///
/// Always retains non-Bevy dependencies (including optional ones) so cross-product
/// and persistence boundaries stay strict. Excludes `bevy` and `bevy_*` entries
/// ONLY when they are declared `optional = true` AND are not activated directly or
/// transitively by `[features].default`.
#[must_use]
pub fn parse_effective_dependencies(cargo_toml: &str) -> Vec<String> {
    let default_enabled = parse_default_enabled_deps(cargo_toml);
    let mut section = String::new();
    let mut deps = Vec::new();
    let mut pending_dep: Option<(String, Option<String>, bool, i32)> = None;
    let mut table_dep: Option<(String, Option<String>, bool)> = None;

    let flush_table_dep = |slot: &mut Option<(String, Option<String>, bool)>,
                           out: &mut Vec<String>,
                           defaults: &BTreeSet<String>| {
        if let Some((key, pkg_alias, is_optional)) = slot.take() {
            let effective = pkg_alias.as_deref().unwrap_or(&key);
            if should_include_dep(&key, effective, is_optional, defaults) {
                out.push(effective.to_owned());
            }
        }
    };

    for raw_line in cargo_toml.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }

        if let Some((ref key, ref mut pkg_alias, ref mut is_opt, ref mut brace_depth)) = pending_dep
        {
            if line_sets_optional_true(line) {
                *is_opt = true;
            }
            if let Some(pkg) = extract_package_field(line) {
                *pkg_alias = Some(pkg);
            }
            *brace_depth = brace_depth
                .saturating_add(count_char(line, '{'))
                .saturating_sub(count_char(line, '}'));
            if *brace_depth <= 0 {
                let final_key = key.clone();
                let final_pkg = pkg_alias.clone();
                let final_opt = *is_opt;
                pending_dep = None;
                let effective = final_pkg.as_deref().unwrap_or(&final_key);
                if should_include_dep(&final_key, effective, final_opt, &default_enabled) {
                    deps.push(effective.to_owned());
                }
            }
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            flush_table_dep(&mut table_dep, &mut deps, &default_enabled);
            section = line[1..line.len() - 1].trim().to_owned();
            if let Some(dep_name) = section
                .strip_prefix("dependencies.")
                .or_else(|| section.strip_prefix("build-dependencies."))
                .or_else(|| section.split_once(".dependencies.").map(|(_, name)| name))
            {
                let clean = dep_name.trim().trim_matches('"');
                if !clean.is_empty() && !clean.contains('.') {
                    table_dep = Some((clean.to_owned(), None, false));
                }
            }
            continue;
        }

        if let Some((_, ref mut pkg_alias, ref mut is_opt)) = table_dep {
            if line_sets_optional_true(line) {
                *is_opt = true;
            }
            if let Some(pkg) = extract_package_field(line) {
                *pkg_alias = Some(pkg);
            }
            continue;
        }

        let in_dep_section = section == "dependencies"
            || section == "build-dependencies"
            || section.ends_with(".dependencies");
        if in_dep_section && let Some((raw_key, rhs)) = line.split_once('=') {
            let trimmed_key = raw_key.trim().trim_matches('"');
            if trimmed_key.is_empty() {
                continue;
            }
            let key = trimmed_key
                .strip_suffix(".workspace")
                .unwrap_or(trimmed_key)
                .trim();
            if key.is_empty() {
                continue;
            }
            let rhs_trim = rhs.trim();
            let is_opt = line_sets_optional_true(rhs_trim);
            let pkg_alias = extract_package_field(rhs_trim);
            let depth = count_char(rhs_trim, '{').saturating_sub(count_char(rhs_trim, '}'));
            if rhs_trim.starts_with('{') && depth > 0 {
                pending_dep = Some((key.to_owned(), pkg_alias, is_opt, depth));
            } else {
                let effective = pkg_alias.as_deref().unwrap_or(key);
                if should_include_dep(key, effective, is_opt, &default_enabled) {
                    deps.push(effective.to_owned());
                }
            }
        }
    }

    flush_table_dep(&mut table_dep, &mut deps, &default_enabled);
    deps
}

fn should_include_dep(
    key: &str,
    effective_pkg: &str,
    is_optional: bool,
    default_enabled: &BTreeSet<String>,
) -> bool {
    let is_bevy = effective_pkg == "bevy"
        || effective_pkg.starts_with("bevy_")
        || key == "bevy"
        || key.starts_with("bevy_");
    if is_bevy
        && is_optional
        && !default_enabled.contains(key)
        && !default_enabled.contains(effective_pkg)
    {
        return false;
    }
    true
}

fn parse_default_enabled_deps(cargo_toml: &str) -> BTreeSet<String> {
    let mut features: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut in_features = false;
    let mut pending_feature: Option<(String, Vec<String>)> = None;

    for raw_line in cargo_toml.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }

        if let Some((ref name, ref mut items)) = pending_feature {
            extract_quoted_strings(line, items);
            if line.contains(']') {
                let done_name = name.clone();
                let done_items = std::mem::take(items);
                pending_feature = None;
                let _ = features.insert(done_name, done_items);
            }
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            in_features = line[1..line.len() - 1].trim() == "features";
            continue;
        }

        if in_features && let Some((raw_key, rhs)) = line.split_once('=') {
            let feat_name = raw_key.trim().trim_matches('"').to_owned();
            let rhs_trim = rhs.trim();
            let mut items = Vec::new();
            extract_quoted_strings(rhs_trim, &mut items);
            if rhs_trim.contains('[') && !rhs_trim.contains(']') {
                pending_feature = Some((feat_name, items));
            } else {
                let _ = features.insert(feat_name, items);
            }
        }
    }

    let mut enabled_deps = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut queue = Vec::new();
    if let Some(defaults) = features.get("default") {
        queue.extend(defaults.iter().cloned());
    }
    while let Some(item) = queue.pop() {
        if !visited.insert(item.clone()) {
            continue;
        }
        if let Some(dep_name) = item.strip_prefix("dep:") {
            let _ = enabled_deps.insert(dep_name.to_owned());
        } else if let Some(nested) = features.get(&item) {
            queue.extend(nested.iter().cloned());
        } else if let Some((prefix, _)) = item.split_once('/') {
            if !prefix.ends_with('?') {
                let dep_name = prefix.strip_prefix("dep:").unwrap_or(prefix);
                if !dep_name.is_empty() {
                    let _ = enabled_deps.insert(dep_name.to_owned());
                }
            }
        } else {
            let _ = enabled_deps.insert(item);
        }
    }
    enabled_deps
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_double => escaped = true,
            '"' if !in_single => in_double = !in_double,
            '\'' if !in_double => in_single = !in_single,
            '#' if !in_double && !in_single => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn count_char(s: &str, target: char) -> i32 {
    i32::try_from(s.chars().filter(|&c| c == target).count()).unwrap_or(i32::MAX)
}

fn extract_package_field(line: &str) -> Option<String> {
    let mut rest = line;
    while let Some(idx) = rest.find("package") {
        let before_ok = idx == 0
            || !rest[..idx]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        let after = &rest[idx + "package".len()..];
        let trimmed = after.trim_start();
        if before_ok && let Some(val_part) = trimmed.strip_prefix('=') {
            let val_trim = val_part.trim_start();
            let quote = val_trim.chars().next()?;
            if quote == '"' || quote == '\'' {
                let inner = &val_trim[1..];
                let end = inner.find(quote)?;
                let name = inner[..end].trim();
                if !name.is_empty() {
                    return Some(name.to_owned());
                }
            }
        }
        rest = after;
    }
    None
}

fn line_sets_optional_true(line: &str) -> bool {
    let mut rest = line;
    while let Some(idx) = rest.find("optional") {
        let before_ok = idx == 0
            || !rest[..idx]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        let after = &rest[idx + "optional".len()..];
        let trimmed = after.trim_start();
        if before_ok
            && let Some(val_part) = trimmed.strip_prefix('=')
            && val_part
                .trim_start()
                .strip_prefix("true")
                .is_some_and(|tail| {
                    tail.is_empty()
                        || !tail
                            .chars()
                            .next()
                            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                })
        {
            return true;
        }
        rest = after;
    }
    false
}
