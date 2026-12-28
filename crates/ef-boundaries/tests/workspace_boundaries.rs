//! Automated workspace boundary tests proving SCN-M3-0020 (`EF-PLATFORM-0004`)
//! and AGENTS.md architecture rules.

use std::fs;
use std::path::PathBuf;

use ef_boundaries::{
    BoundaryViolation, CrateManifestSummary, audit_manifest_dependencies,
    audit_workspace_boundaries, is_headless_crate, load_workspace_manifests,
    parse_effective_dependencies, scan_dir_for_mobile_ui_health_bridges,
};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|crates_dir| crates_dir.parent())
        .expect("ef-boundaries must reside under <workspace>/crates/ef-boundaries")
        .to_path_buf()
}

#[test]
fn scn_m3_0020_workspace_manifests_satisfy_all_architecture_boundaries() {
    let root = workspace_root();
    let manifests = load_workspace_manifests(&root).expect("load workspace manifests");
    for required in [
        "ef-core",
        "ef-clinic-domain",
        "ef-harness",
        "ef-extension",
        "ef-public-site",
        "ef-mobile-desktop",
    ] {
        assert!(
            manifests.iter().any(|m| m.name == required),
            "{required} must be registered in workspace Cargo.toml"
        );
    }

    let violations = audit_workspace_boundaries(&root);
    assert!(
        violations.is_empty(),
        "workspace architecture boundary violations detected: {violations:#?}"
    );
}

#[test]
fn scn_m3_0020_headless_classification_covers_all_m2_and_m3_headless_crates() {
    for name in [
        "ef-core",
        "ef-clinic-domain",
        "ef-clinic-workflows",
        "ef-harness",
        "ef-boundaries",
        "ef-clinic-server",
        "ef-mobile-domain",
        "ef-mobile-server",
        "ef-connected-care",
        "ef-clinical-lib",
        "ef-encoder",
        "ef-patient-bank",
        "ef-extension",
        "ef-public-site",
        "ef-pgwire",
        "ef-clinic-worker",
    ] {
        assert!(
            is_headless_crate(name),
            "{name} must be classified headless"
        );
    }
    assert!(!is_headless_crate("ef-ui-catalog"));
    assert!(!is_headless_crate("ef-clinic-client"));
    assert!(!is_headless_crate("ef-mobile-client"));
    assert!(!is_headless_crate("ef-mobile-desktop"));
    assert!(!is_headless_crate("m1-streaming-perf"));
}

#[test]
fn scn_m3_0020_negative_injections_fail_closed_with_explicit_diagnostics() {
    let synthetic_manifests = vec![
        CrateManifestSummary {
            name: "ef-clinic-server".to_owned(),
            path: PathBuf::from("crates/ef-clinic-server/Cargo.toml"),
            dependencies: vec!["bevy".to_owned()],
        },
        CrateManifestSummary {
            name: "ef-mobile-domain".to_owned(),
            path: PathBuf::from("crates/ef-mobile-domain/Cargo.toml"),
            dependencies: vec!["ef-clinic-domain".to_owned()],
        },
        CrateManifestSummary {
            name: "ef-harness".to_owned(),
            path: PathBuf::from("crates/ef-harness/Cargo.toml"),
            dependencies: vec![
                "ef-clinic-domain".to_owned(),
                "ef-mobile-domain".to_owned(),
                "ef-pgwire".to_owned(),
                "sqlx".to_owned(),
                "bevy".to_owned(),
            ],
        },
        CrateManifestSummary {
            name: "ef-clinical-lib".to_owned(),
            path: PathBuf::from("crates/ef-clinical-lib/Cargo.toml"),
            dependencies: vec!["ef-mobile-domain".to_owned()],
        },
        CrateManifestSummary {
            name: "ef-public-site".to_owned(),
            path: PathBuf::from("crates/ef-public-site/Cargo.toml"),
            dependencies: vec!["ef-clinic-domain".to_owned()],
        },
        CrateManifestSummary {
            name: "ef-mobile-desktop".to_owned(),
            path: PathBuf::from("crates/ef-mobile-desktop/Cargo.toml"),
            dependencies: vec!["ef-clinic-client".to_owned()],
        },
    ];

    let violations = audit_manifest_dependencies(&synthetic_manifests);
    assert!(
        violations.contains(&BoundaryViolation::HeadlessCrateDependsOnBevy {
            crate_name: "ef-clinic-server".to_owned(),
        })
    );
    assert!(violations.contains(&BoundaryViolation::CrossProductImport {
        crate_name: "ef-mobile-domain".to_owned(),
        forbidden_dep: "ef-clinic-domain".to_owned(),
    }));
    assert!(
        violations.contains(&BoundaryViolation::SharedCrateImportsProduct {
            crate_name: "ef-harness".to_owned(),
            forbidden_dep: "ef-clinic-domain".to_owned(),
        })
    );
    assert!(
        violations.contains(&BoundaryViolation::SharedCrateImportsProduct {
            crate_name: "ef-harness".to_owned(),
            forbidden_dep: "ef-mobile-domain".to_owned(),
        })
    );
    assert!(
        violations.contains(&BoundaryViolation::HeadlessCrateDependsOnBevy {
            crate_name: "ef-harness".to_owned(),
        })
    );
    assert!(
        violations.contains(&BoundaryViolation::HarnessDependsOnPersistence {
            crate_name: "ef-harness".to_owned(),
            forbidden_dep: "ef-pgwire".to_owned(),
        })
    );
    assert!(
        violations.contains(&BoundaryViolation::HarnessDependsOnPersistence {
            crate_name: "ef-harness".to_owned(),
            forbidden_dep: "sqlx".to_owned(),
        })
    );
    assert!(
        violations.contains(&BoundaryViolation::SharedCrateImportsProduct {
            crate_name: "ef-clinical-lib".to_owned(),
            forbidden_dep: "ef-mobile-domain".to_owned(),
        })
    );
    assert!(
        violations.contains(&BoundaryViolation::SharedCrateImportsProduct {
            crate_name: "ef-public-site".to_owned(),
            forbidden_dep: "ef-clinic-domain".to_owned(),
        })
    );

    assert!(violations.contains(&BoundaryViolation::CrossProductImport {
        crate_name: "ef-mobile-desktop".to_owned(),
        forbidden_dep: "ef-clinic-client".to_owned(),
    }));

    // Negative injection: mobile UI calling native health bridge directly fails closed.
    let temp_dir = std::env::temp_dir().join("ef-boundaries-mobile-ui-neg-test");
    let src_dir = temp_dir.join("src");
    fs::create_dir_all(&src_dir).expect("create temp src dir");
    let bad_file = src_dir.join("health_view.rs");
    fs::write(&bad_file, "fn read() { let _ = HKHealthStore::new(); }").expect("write bad source");

    let mut ui_violations = Vec::new();
    scan_dir_for_mobile_ui_health_bridges(&temp_dir, &temp_dir, &mut ui_violations);
    let _ = fs::remove_dir_all(&temp_dir);

    assert!(ui_violations.iter().any(|v| matches!(
        v,
        BoundaryViolation::MobileUiCallsNativeHealthBridge {
            symbol: "HKHealthStore",
            ..
        }
    )));

    // Missing workspace root fails closed with BoundaryViolation::Io.
    let missing = audit_workspace_boundaries(&PathBuf::from("/nonexistent/elysian-workspace-path"));
    assert!(matches!(missing.as_slice(), [BoundaryViolation::Io { .. }]));
}

#[test]
fn optional_non_default_bevy_deps_allowed_but_default_or_unconditional_fail_closed() {
    // Positive: multiline optional bevy dep with empty default features is excluded.
    let opt_server_toml = r#"
[package]
name = "ef-sample-server"

[features]
default = []
bevy-plugin = ["dep:bevy"]

[dependencies]
bevy = { workspace = true, optional = true, features = [
    "std",
    "bevy_state",
] }
ef-core.workspace = true
"#;
    let opt_deps = parse_effective_dependencies(opt_server_toml);
    assert!(!opt_deps.iter().any(|d| d == "bevy"));
    assert!(opt_deps.iter().any(|d| d == "ef-core"));
    assert!(
        audit_manifest_dependencies(&[CrateManifestSummary {
            name: "ef-sample-server".to_owned(),
            path: PathBuf::from("crates/ef-sample-server/Cargo.toml"),
            dependencies: opt_deps,
        }])
        .is_empty()
    );

    // Negative A: unconditional bevy dependency fails closed.
    let req_toml = r#"
[package]
name = "ef-sample-core"

[dependencies]
bevy = { workspace = true }
"#;
    assert!(
        audit_manifest_dependencies(&[CrateManifestSummary {
            name: "ef-sample-core".to_owned(),
            path: PathBuf::from("crates/ef-sample-core/Cargo.toml"),
            dependencies: parse_effective_dependencies(req_toml),
        }])
        .contains(&BoundaryViolation::HeadlessCrateDependsOnBevy {
            crate_name: "ef-sample-core".to_owned(),
        })
    );

    // Negative B: optional bevy enabled transitively by default features fails closed.
    let default_bevy_toml = r#"
[package]
name = "ef-sample-domain"

[features]
default = ["ui"]
ui = ["bevy-plugin"]
bevy-plugin = ["dep:bevy"]

[dependencies]
bevy = { workspace = true, optional = true }
"#;
    assert!(
        audit_manifest_dependencies(&[CrateManifestSummary {
            name: "ef-sample-domain".to_owned(),
            path: PathBuf::from("crates/ef-sample-domain/Cargo.toml"),
            dependencies: parse_effective_dependencies(default_bevy_toml),
        }])
        .contains(&BoundaryViolation::HeadlessCrateDependsOnBevy {
            crate_name: "ef-sample-domain".to_owned(),
        })
    );

    // Negative C: [dependencies.bevy] table with optional = false fails closed.
    let table_req_toml = r#"
[package]
name = "ef-sample-server"

[dependencies.bevy]
workspace = true
optional = false
"#;
    assert!(
        audit_manifest_dependencies(&[CrateManifestSummary {
            name: "ef-sample-server".to_owned(),
            path: PathBuf::from("crates/ef-sample-server/Cargo.toml"),
            dependencies: parse_effective_dependencies(table_req_toml),
        }])
        .contains(&BoundaryViolation::HeadlessCrateDependsOnBevy {
            crate_name: "ef-sample-server".to_owned(),
        })
    );
}
