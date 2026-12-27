#![forbid(unsafe_code)]

use std::path::Path;

use ef_swarm_worktree::{
    DEFAULT_FORBIDDEN_PREFIXES, DEFAULT_MAX_CONCURRENT_LEASES, LaneManifest, LaneSpec,
    MAX_CONCURRENT_LEASES, MAX_RELATIVE_PATH_BYTES, MIN_CONCURRENT_LEASES, WaveManifest, WaveSpec,
    WorktreeBoundsError, WorktreeError, WorktreeLeaseLedger, WorktreeOrchestratorShowcase,
    clamp_max_leases, clamp_u32, is_forbidden_path, normalize_repo_path, path_matches_pattern,
    patterns_overlap, showcase_worktree_orchestrator, validate_allowed_repo_path,
    validate_lease_accounting, validate_relative_path_bytes, validate_relative_repo_path,
    validate_wave_spec,
};

fn base_wave_spec() -> WaveSpec {
    WaveSpec {
        wave_id: "wave-qa".to_string(),
        base_ref: "HEAD".to_string(),
        worktree_root: Path::new("worktrees-root").to_path_buf(),
        target_dir_root: Path::new("targets-root").to_path_buf(),
        shared_additive_paths: vec!["Cargo.toml".to_string(), "Cargo.lock".to_string()],
        forbidden_paths: DEFAULT_FORBIDDEN_PREFIXES
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
        lanes: vec![
            LaneSpec {
                name: "lane-alpha".to_string(),
                branch: "feat/wave-alpha".to_string(),
                owned_paths: vec!["crates/ef-alpha/".to_string(), "Cargo.toml".to_string()],
                cargo_package: Some("ef-alpha".to_string()),
                description: "Alpha lane".to_string(),
            },
            LaneSpec {
                name: "lane-beta".to_string(),
                branch: "feat/wave-beta".to_string(),
                owned_paths: vec!["crates/ef-beta/".to_string(), "Cargo.toml".to_string()],
                cargo_package: Some("ef-beta".to_string()),
                description: "Beta lane".to_string(),
            },
        ],
    }
}

#[test]
fn worktree_lease_and_path_bounds_at_extremes() {
    assert_eq!(clamp_u32(0, 5, 10), 5);
    assert_eq!(clamp_u32(7, 5, 10), 7);
    assert_eq!(clamp_u32(99, 5, 10), 10);
    assert_eq!(clamp_max_leases(0), MIN_CONCURRENT_LEASES);
    assert_eq!(
        clamp_max_leases(MIN_CONCURRENT_LEASES),
        MIN_CONCURRENT_LEASES
    );
    assert_eq!(
        clamp_max_leases(DEFAULT_MAX_CONCURRENT_LEASES),
        DEFAULT_MAX_CONCURRENT_LEASES
    );
    assert_eq!(
        clamp_max_leases(MAX_CONCURRENT_LEASES),
        MAX_CONCURRENT_LEASES
    );
    assert_eq!(clamp_max_leases(u32::MAX), MAX_CONCURRENT_LEASES);

    let default_ledger = WorktreeLeaseLedger::default();
    assert_eq!(default_ledger.max_leases, DEFAULT_MAX_CONCURRENT_LEASES);
    assert!(default_ledger.is_conserved());

    // Exact cap fill and overflow/underflow checks.
    let mut max_cap_ledger = WorktreeLeaseLedger::new(MAX_CONCURRENT_LEASES.saturating_add(10));
    assert_eq!(max_cap_ledger.max_leases, MAX_CONCURRENT_LEASES);
    for _ in 0..MAX_CONCURRENT_LEASES {
        max_cap_ledger = max_cap_ledger.acquire().expect("acquire within cap");
    }
    assert_eq!(max_cap_ledger.active, u64::from(MAX_CONCURRENT_LEASES));
    assert_eq!(max_cap_ledger.total, u64::from(MAX_CONCURRENT_LEASES));
    assert_eq!(
        max_cap_ledger.acquire(),
        Err(WorktreeBoundsError::LeaseCapExceeded {
            active: u64::from(MAX_CONCURRENT_LEASES) + 1,
            max_leases: MAX_CONCURRENT_LEASES,
        })
    );

    let overflow_acquire = WorktreeLeaseLedger {
        active: 0,
        released: u64::MAX,
        total: u64::MAX,
        max_leases: 4,
    };
    assert!(overflow_acquire.is_conserved());
    assert_eq!(
        overflow_acquire.acquire(),
        Err(WorktreeBoundsError::LeaseCounterOverflow)
    );

    let overflow_release = WorktreeLeaseLedger {
        active: 1,
        released: u64::MAX - 1,
        total: u64::MAX,
        max_leases: 4,
    };
    assert!(overflow_release.is_conserved());
    let released_max = overflow_release.release().expect("release hits u64::MAX");
    assert_eq!(released_max.active, 0);
    assert_eq!(released_max.released, u64::MAX);
    assert_eq!(released_max.total, u64::MAX);
    assert!(released_max.is_conserved());

    let corrupted_cap = WorktreeLeaseLedger {
        active: u64::from(MAX_CONCURRENT_LEASES) + 1,
        released: 0,
        total: u64::from(MAX_CONCURRENT_LEASES) + 1,
        max_leases: MAX_CONCURRENT_LEASES,
    };
    assert!(!corrupted_cap.is_conserved());
    assert_eq!(
        corrupted_cap.acquire(),
        Err(WorktreeBoundsError::LeaseCapExceeded {
            active: u64::from(MAX_CONCURRENT_LEASES) + 1,
            max_leases: MAX_CONCURRENT_LEASES,
        })
    );

    let corrupted_sum = WorktreeLeaseLedger {
        active: 2,
        released: 3,
        total: 6,
        max_leases: 4,
    };
    assert!(!corrupted_sum.is_conserved());
    assert_eq!(
        validate_lease_accounting(2, 3, 6, 4),
        Err(WorktreeBoundsError::LeaseConservationMismatch {
            active: 2,
            released: 3,
            total: 6,
        })
    );
    assert_eq!(
        validate_lease_accounting(2, u64::MAX - 1, u64::MAX, 4),
        Err(WorktreeBoundsError::LeaseCounterOverflow)
    );

    // Exact path byte boundary: 512 ok, 513 rejected.
    let exact_limit = "a".repeat(MAX_RELATIVE_PATH_BYTES);
    assert_eq!(
        validate_relative_repo_path(&exact_limit),
        Ok(exact_limit.as_str())
    );
    let over_limit = "a".repeat(MAX_RELATIVE_PATH_BYTES + 1);
    assert_eq!(
        validate_relative_path_bytes(over_limit.as_bytes()),
        Err(WorktreeBoundsError::PathTooLong {
            len: MAX_RELATIVE_PATH_BYTES + 1,
            max_len: MAX_RELATIVE_PATH_BYTES,
        })
    );

    // Drive letters (lowercase and uppercase), NUL, backslash, absolute, traversal.
    for abs in ["/abs", "c:/win", "Z:/win"] {
        assert_eq!(
            validate_relative_repo_path(abs),
            Err(WorktreeBoundsError::AbsolutePathForbidden)
        );
    }
    assert_eq!(
        validate_relative_repo_path("a\\b"),
        Err(WorktreeBoundsError::BackslashForbidden)
    );
    assert_eq!(
        validate_relative_repo_path("a\0b"),
        Err(WorktreeBoundsError::NulByteForbidden)
    );
    for trav in ["..", "../a", "a/..", "a/../b"] {
        assert_eq!(
            validate_relative_repo_path(trav),
            Err(WorktreeBoundsError::ParentTraversalForbidden)
        );
    }
    // Non-traversal double-dot inside a filename segment is permitted.
    for ok_seg in ["a..b", "..a", "a..", "crates/ef-swarm-worktree/src/lib.rs"] {
        assert_eq!(validate_relative_repo_path(ok_seg), Ok(ok_seg));
    }

    assert_eq!(
        validate_allowed_repo_path("assets/rules"),
        Err(WorktreeBoundsError::ForbiddenPrefixMatched)
    );
    assert_eq!(
        validate_allowed_repo_path("assets/rules/sample.txt"),
        Err(WorktreeBoundsError::ForbiddenPrefixMatched)
    );
    assert_eq!(
        validate_allowed_repo_path("assets/art/crest.svg"),
        Ok("assets/art/crest.svg")
    );
}

#[test]
fn wave_spec_naming_overlap_and_forbidden_path_validation() {
    let primary = Path::new("repo-root");
    let valid = base_wave_spec();
    validate_wave_spec(&valid, primary).expect("baseline wave spec must pass");

    // Empty wave_id, base_ref, and lanes.
    let mut bad = base_wave_spec();
    bad.wave_id = "   ".to_string();
    assert!(matches!(
        validate_wave_spec(&bad, primary),
        Err(WorktreeError::Validation(_))
    ));

    let mut bad = base_wave_spec();
    bad.base_ref = "".to_string();
    assert!(matches!(
        validate_wave_spec(&bad, primary),
        Err(WorktreeError::Validation(_))
    ));

    let mut bad = base_wave_spec();
    bad.lanes.clear();
    assert!(matches!(
        validate_wave_spec(&bad, primary),
        Err(WorktreeError::Validation(_))
    ));

    // Primary checkout conflicts for both worktree_root and target_dir_root.
    for conflict in [Path::new("repo-root"), Path::new("repo-root/nested")] {
        let mut bad = base_wave_spec();
        bad.worktree_root = conflict.to_path_buf();
        assert!(matches!(
            validate_wave_spec(&bad, primary),
            Err(WorktreeError::Validation(_))
        ));

        let mut bad = base_wave_spec();
        bad.target_dir_root = conflict.to_path_buf();
        assert!(matches!(
            validate_wave_spec(&bad, primary),
            Err(WorktreeError::Validation(_))
        ));
    }

    // Unsafe lane names and duplicate lane names.
    for name in ["", "bad/name", "bad\\name", "a..b", "has space", "name!"] {
        let mut bad = base_wave_spec();
        bad.lanes[0].name = name.to_string();
        assert!(
            matches!(
                validate_wave_spec(&bad, primary),
                Err(WorktreeError::Validation(_))
            ),
            "expected invalid lane name rejection for {name:?}"
        );
    }
    let mut dup_name = base_wave_spec();
    dup_name.lanes[1].name = dup_name.lanes[0].name.clone();
    assert!(matches!(
        validate_wave_spec(&dup_name, primary),
        Err(WorktreeError::Validation(_))
    ));

    // Invalid and duplicate branches (including git option injection and trailing slash refs).
    for branch in [
        "",
        "   ",
        "feat/has space",
        "feat/a..b",
        "-evil",
        "--upload-pack=sh",
        " -evil",
        "feat/trailing/",
        "feat/trailing/ ",
    ] {
        let mut bad = base_wave_spec();
        bad.lanes[0].branch = branch.to_string();
        assert!(
            matches!(
                validate_wave_spec(&bad, primary),
                Err(WorktreeError::Validation(_))
            ),
            "expected invalid branch rejection for {branch:?}"
        );
    }
    let mut dup_branch = base_wave_spec();
    dup_branch.lanes[1].branch = dup_branch.lanes[0].branch.clone();
    assert!(matches!(
        validate_wave_spec(&dup_branch, primary),
        Err(WorktreeError::Validation(_))
    ));

    // Empty owned_paths, traversal, empty normalized path, and forbidden path overlap.
    let mut bad = base_wave_spec();
    bad.lanes[0].owned_paths.clear();
    assert!(matches!(
        validate_wave_spec(&bad, primary),
        Err(WorktreeError::Validation(_))
    ));

    let mut bad = base_wave_spec();
    bad.lanes[0].owned_paths = vec!["crates/../outside".to_string()];
    assert!(matches!(
        validate_wave_spec(&bad, primary),
        Err(WorktreeError::Validation(_))
    ));

    let mut bad = base_wave_spec();
    bad.lanes[0].owned_paths = vec!["./".to_string()];
    assert!(matches!(
        validate_wave_spec(&bad, primary),
        Err(WorktreeError::Validation(_))
    ));

    for forbidden in ["assets/rules/sample.txt", "assets/"] {
        let mut bad = base_wave_spec();
        bad.lanes[0].owned_paths = vec![forbidden.to_string()];
        assert!(
            matches!(
                validate_wave_spec(&bad, primary),
                Err(WorktreeError::ForbiddenPath { .. })
            ),
            "expected forbidden path rejection for {forbidden:?}"
        );
    }

    // Ownership overlap detection: nested dir, exact match, wildcard sharing prefix.
    let mut overlap = base_wave_spec();
    overlap.lanes[1].owned_paths = vec!["crates/ef-alpha/src/".to_string()];
    assert!(matches!(
        validate_wave_spec(&overlap, primary),
        Err(WorktreeError::OwnershipOverlap { .. })
    ));

    let mut wildcard_overlap = base_wave_spec();
    wildcard_overlap.lanes[0].owned_paths = vec!["crates/ef-shared/*.rs".to_string()];
    wildcard_overlap.lanes[1].owned_paths = vec!["crates/ef-shared/sub/*.rs".to_string()];
    assert!(matches!(
        validate_wave_spec(&wildcard_overlap, primary),
        Err(WorktreeError::OwnershipOverlap { .. })
    ));

    // Disjoint wildcards pass.
    let mut disjoint_wildcards = base_wave_spec();
    disjoint_wildcards.lanes[0].owned_paths = vec!["crates/ef-alpha/*.rs".to_string()];
    disjoint_wildcards.lanes[1].owned_paths = vec!["crates/ef-beta/*.rs".to_string()];
    validate_wave_spec(&disjoint_wildcards, primary).expect("disjoint wildcards pass");

    // Path normalization and matching edge cases.
    assert_eq!(normalize_repo_path(" .\\a//./b/ "), "a/b/");
    assert_eq!(normalize_repo_path("./"), "");
    assert!(!path_matches_pattern("", "crates/"));
    assert!(!path_matches_pattern("crates/a.rs", ""));
    assert!(path_matches_pattern(
        "crates/ef-a/src/lib.rs",
        "crates/ef-a/"
    ));
    assert!(path_matches_pattern("crates/ef-a", "crates/ef-a/"));
    assert!(path_matches_pattern(
        "crates/ef-a/src/lib.rs",
        "crates/*/lib.rs"
    ));
    assert!(patterns_overlap("crates/ef-a/", "crates/ef-a/src/"));
    assert!(!patterns_overlap("crates/ef-a/", "crates/ef-ab/"));
    assert!(!patterns_overlap("", "crates/ef-a/"));

    let forbidden: Vec<String> = DEFAULT_FORBIDDEN_PREFIXES
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    assert!(is_forbidden_path("assets/rules/sample.txt", &forbidden));
    assert!(!is_forbidden_path("assets/icons/crest.svg", &forbidden));
}

#[test]
fn deterministic_plan_serialization_and_showcase() {
    let first = showcase_worktree_orchestrator();
    let second = showcase_worktree_orchestrator();
    assert_eq!(first, second);
    assert_eq!(first.crate_name, "ef-swarm-worktree");
    assert_eq!(first.binary_name, "ef-worktree");
    assert!(!first.subcommands.is_empty());
    assert!(!first.invariants.is_empty());
    validate_wave_spec(&first.sample_wave, Path::new("repo-root"))
        .expect("sample wave must pass validation");

    let showcase_json_a = serde_json::to_string_pretty(&first).expect("serialize showcase");
    let showcase_roundtrip: WorktreeOrchestratorShowcase =
        serde_json::from_str(&showcase_json_a).expect("deserialize showcase");
    let showcase_json_b =
        serde_json::to_string_pretty(&showcase_roundtrip).expect("re-serialize showcase");
    assert_eq!(showcase_json_a, showcase_json_b);
    assert!(showcase_json_a.is_ascii());

    let spec = base_wave_spec();
    let spec_json_a = serde_json::to_string_pretty(&spec).expect("serialize wave spec");
    let spec_roundtrip: WaveSpec = serde_json::from_str(&spec_json_a).expect("deserialize spec");
    let spec_json_b =
        serde_json::to_string_pretty(&spec_roundtrip).expect("re-serialize wave spec");
    assert_eq!(spec_json_a, spec_json_b);
    assert!(spec_json_a.is_ascii());

    // Omitting forbidden_paths defaults to DEFAULT_FORBIDDEN_PREFIXES.
    let minimal_json = r#"{
        "wave_id": "wave-min",
        "base_ref": "HEAD",
        "worktree_root": "worktrees-min",
        "target_dir_root": "targets-min",
        "lanes": [
            {
                "name": "lane-one",
                "branch": "feat/lane-one",
                "owned_paths": ["crates/ef-one/"]
            }
        ]
    }"#;
    let parsed_min: WaveSpec = serde_json::from_str(minimal_json).expect("parse minimal spec");
    assert_eq!(
        parsed_min.forbidden_paths,
        DEFAULT_FORBIDDEN_PREFIXES
            .iter()
            .map(|s| (*s).to_string())
            .collect::<Vec<_>>()
    );
    assert!(parsed_min.shared_additive_paths.is_empty());

    let manifest = WaveManifest {
        wave_id: spec.wave_id.clone(),
        base_ref: spec.base_ref.clone(),
        base_commit: "0123456789abcdef0123456789abcdef01234567".to_string(),
        primary_checkout: Path::new("repo-root").to_path_buf(),
        worktree_root: spec.worktree_root.clone(),
        target_dir_root: spec.target_dir_root.clone(),
        shared_additive_paths: spec.shared_additive_paths.clone(),
        forbidden_paths: spec.forbidden_paths.clone(),
        lanes: spec
            .lanes
            .iter()
            .map(|lane| LaneManifest {
                name: lane.name.clone(),
                branch: lane.branch.clone(),
                worktree_path: spec.worktree_root.join(&lane.name),
                cargo_target_dir: spec.target_dir_root.join(&lane.name),
                owned_paths: lane.owned_paths.clone(),
                cargo_package: lane.cargo_package.clone(),
                description: lane.description.clone(),
            })
            .collect(),
    };
    let manifest_json_a = serde_json::to_string_pretty(&manifest).expect("serialize manifest");
    let manifest_roundtrip: WaveManifest =
        serde_json::from_str(&manifest_json_a).expect("deserialize manifest");
    let manifest_json_b =
        serde_json::to_string_pretty(&manifest_roundtrip).expect("re-serialize manifest");
    assert_eq!(manifest_json_a, manifest_json_b);
    assert!(manifest_json_a.is_ascii());
    assert_eq!(manifest_roundtrip, manifest);

    // Ensure no gated v4.x name leaks in serialized showcase/manifest JSON.
    let gated = std::str::from_utf8(&[0x6e, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78]).expect("utf8");
    for payload in [&showcase_json_a, &spec_json_a, &manifest_json_a] {
        assert!(!payload.to_ascii_lowercase().contains(gated));
    }
}
