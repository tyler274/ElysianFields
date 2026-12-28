#![forbid(unsafe_code)]

//! Deep audit regression tests verifying aliased dependency resolution,
//! non-weak feature forwarding detection, safe workspace member paths, and
//! deterministic/symlink-safe secret scanning.

use std::fs;

use ef_boundaries::{
    BoundaryViolation, CrateManifestSummary, audit_manifest_dependencies, load_workspace_manifests,
    parse_effective_dependencies,
};

#[test]
fn package_alias_dependencies_are_resolved_for_boundary_checks() {
    let inline_alias = r#"
[package]
name = "ef-sample-server"

[dependencies]
engine = { package = "bevy", workspace = true }
store = { package = "sqlx", version = "0.8" }
"#;
    let deps = parse_effective_dependencies(inline_alias);
    assert!(deps.iter().any(|d| d == "bevy"));
    assert!(deps.iter().any(|d| d == "sqlx"));

    let violations = audit_manifest_dependencies(&[CrateManifestSummary {
        name: "ef-sample-server".to_owned(),
        path: "crates/ef-sample-server/Cargo.toml".into(),
        dependencies: deps,
    }]);
    assert!(
        violations.contains(&BoundaryViolation::HeadlessCrateDependsOnBevy {
            crate_name: "ef-sample-server".to_owned(),
        })
    );

    let table_alias = r#"
[package]
name = "ef-sample-domain"

[dependencies.engine]
package = "bevy"
workspace = true
"#;
    let table_deps = parse_effective_dependencies(table_alias);
    assert!(table_deps.iter().any(|d| d == "bevy"));
}

#[test]
fn non_weak_default_feature_forwarding_activates_optional_bevy() {
    let non_weak = r#"
[package]
name = "ef-sample-core"

[features]
default = ["bevy/std"]

[dependencies]
bevy = { workspace = true, optional = true }
"#;
    assert!(
        parse_effective_dependencies(non_weak)
            .iter()
            .any(|d| d == "bevy")
    );

    let weak = r#"
[package]
name = "ef-sample-core"

[features]
default = ["bevy?/std"]

[dependencies]
bevy = { workspace = true, optional = true }
"#;
    assert!(
        !parse_effective_dependencies(weak)
            .iter()
            .any(|d| d == "bevy")
    );
}

#[test]
fn load_workspace_manifests_rejects_traversal_member_paths() {
    let temp = std::env::temp_dir().join("ef-boundaries-audit-traversal");
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp).expect("create temp dir");
    fs::write(
        temp.join("Cargo.toml"),
        "[workspace]\nmembers = [\"../outside\"]\n",
    )
    .expect("write Cargo.toml");

    let res = load_workspace_manifests(&temp);
    let _ = fs::remove_dir_all(&temp);
    assert!(matches!(res, Err(BoundaryViolation::Io { .. })));
}
