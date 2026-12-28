#![forbid(unsafe_code)]

use ef_mtg_corpus_verifier::{
    CoverageGatePolicy, evaluate_coverage_gate, fnv1a_64, run_cr_corner_case_corpus,
    run_verification, sha256_hex, tally_rule_family_coverage,
};

#[test]
fn corpus_verifier_digests_delegate_to_core_and_match_nist_vectors() {
    let empty = b"";
    assert_eq!(sha256_hex(empty), ef_core::digest::sha256_hex(empty));
    assert_eq!(
        sha256_hex(empty),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    let abc = b"abc";
    assert_eq!(sha256_hex(abc), ef_core::digest::sha256_hex(abc));
    assert_eq!(
        sha256_hex(abc),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(fnv1a_64(abc), ef_core::digest::fnv1a_64(abc));
    assert_eq!(fnv1a_64(empty), ef_core::digest::fnv1a_64(empty));
}

#[test]
fn corpus_verification_and_corner_case_reports_are_deterministic_and_pass_gate() {
    let cr_a = run_cr_corner_case_corpus().expect("cr a");
    let cr_b = run_cr_corner_case_corpus().expect("cr b");
    assert_eq!(cr_a.fnv1a_digest, cr_b.fnv1a_digest);
    assert_eq!(cr_a.sha256_digest, cr_b.sha256_digest);
    assert_eq!(cr_a.sha256_digest.len(), 64);

    let cov = tally_rule_family_coverage(&cr_a, 1, 0);
    assert!(evaluate_coverage_gate(&cov, CoverageGatePolicy::default()).is_ok());

    let full_a = run_verification(None);
    let full_b = run_verification(None);
    assert_eq!(full_a.coverage.fnv1a_digest, full_b.coverage.fnv1a_digest);
    assert_eq!(full_a.coverage.sha256_digest, full_b.coverage.sha256_digest);
    assert!(full_a.all_passed);
    assert_eq!(full_a.failed_fixtures, 0);
    assert!(full_a.passed_fixtures > 0);
}
