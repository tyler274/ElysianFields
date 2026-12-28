#![forbid(unsafe_code)]
//! Security, digest-framing, traversal, and bounded-history audit tests for
//! `ef-clinical-lib`.

use std::collections::BTreeMap;

use ef_clinical_lib::pubmed::MAX_GRANTED_START_HISTORY;
use ef_clinical_lib::{
    CandidateVersionId, FrozenSkillPackage, NightlyError, SharedPubMedRateLimiter, SkillViewError,
};

#[test]
fn frozen_skill_package_digest_is_collision_resistant_across_delimiters() {
    let mut res_a = BTreeMap::new();
    res_a.insert("r1".to_owned(), "1\nr2=2".to_owned());
    let mut map_a = BTreeMap::new();
    map_a.insert("skill".to_owned(), ("desc".to_owned(), res_a));
    let pkg_a = FrozenSkillPackage::freeze(map_a);

    let mut res_b = BTreeMap::new();
    res_b.insert("r1".to_owned(), "1".to_owned());
    res_b.insert("r2".to_owned(), "2".to_owned());
    let mut map_b = BTreeMap::new();
    map_b.insert("skill".to_owned(), ("desc".to_owned(), res_b));
    let pkg_b = FrozenSkillPackage::freeze(map_b);

    assert_ne!(pkg_a.package_sha256(), pkg_b.package_sha256());
}

#[test]
fn skill_view_and_candidate_version_reject_encoded_and_dot_traversals() {
    let mut res = BTreeMap::new();
    res.insert("refs/guide.md".to_owned(), "ok".to_owned());
    let mut map = BTreeMap::new();
    map.insert("cardio".to_owned(), ("desc".to_owned(), res));
    let pkg = FrozenSkillPackage::freeze(map);

    assert_eq!(pkg.skill_view("cardio", "refs/guide.md"), Ok("ok"));
    for bad in [
        ".",
        "refs/./guide.md",
        "refs/%2e%2e/secret",
        "refs%2fguide.md",
        "refs%5cguide.md",
        "C:refs/guide.md",
        "refs//guide.md",
    ] {
        assert!(matches!(
            pkg.skill_view("cardio", bad),
            Err(SkillViewError::PathTraversalRejected { .. })
        ));
    }

    for bad_seg in [".", "cardio%2fetc", "cardio\n", "cardio "] {
        assert!(matches!(
            pkg.skill_view(bad_seg, "refs/guide.md"),
            Err(SkillViewError::PathTraversalRejected { .. })
        ));
    }

    for bad_ver in [".", "v1%2e%2e", "v1%2fbad", "v1\0bad", "v1 bad"] {
        assert_eq!(
            CandidateVersionId::new(bad_ver),
            Err(NightlyError::InvalidIdentifier {
                field: "candidate_version_id",
            })
        );
    }
}

#[test]
fn pubmed_rate_limiter_caps_granted_start_history() {
    let limiter = SharedPubMedRateLimiter::default();
    let total = MAX_GRANTED_START_HISTORY + 10;
    for i in 0..total {
        let _ = limiter.acquire_start_ms(i as u64 * 100).expect("acquire");
    }
    let starts = limiter.granted_starts_ms();
    assert_eq!(starts.len(), MAX_GRANTED_START_HISTORY);
    assert_eq!(starts[0], 1_000);
    assert_eq!(*starts.last().expect("non-empty"), (total as u64 - 1) * 100);
}
