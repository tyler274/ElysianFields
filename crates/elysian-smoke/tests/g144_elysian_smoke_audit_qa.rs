#![forbid(unsafe_code)]
//! G144 audit QA tests for `elysian-smoke` covering double-encoded traversal,
//! NUL/invisible/bidi route rejection, probe caps, and outcome conservation.

use elysian_smoke::{
    MAX_SMOKE_PROBES, SmokeBoundsError, SmokeOutcomeAccounting, SmokeProbeOutcome, SubpathError,
    check_probe_latency_ms_pure, clamp_smoke_probe_cap_pure, strip_web_subpath,
    validate_smoke_probe_count_pure,
};

#[test]
fn strip_web_subpath_rejects_double_encoding_nul_and_bidi_chars() {
    assert_eq!(
        strip_web_subpath("/elysianfields/assets/app.wasm"),
        Ok("/assets/app.wasm")
    );
    assert_eq!(
        strip_web_subpath("/elysianfields/%252e%252e/secret"),
        Err(SubpathError::ParentTraversal)
    );
    assert_eq!(
        strip_web_subpath("/elysianfields/a%00b"),
        Err(SubpathError::ParentTraversal)
    );
    assert_eq!(
        strip_web_subpath("/elysianfields/\u{202E}app.wasm"),
        Err(SubpathError::OutsideMountPrefix)
    );
    assert_eq!(
        strip_web_subpath("/elysianfields/\u{180E}app.wasm"),
        Err(SubpathError::OutsideMountPrefix)
    );
}

#[test]
fn smoke_probe_caps_latency_and_outcome_conservation_hold() {
    assert_eq!(clamp_smoke_probe_cap_pure(0), 1);
    assert_eq!(clamp_smoke_probe_cap_pure(u32::MAX), MAX_SMOKE_PROBES);
    assert_eq!(
        validate_smoke_probe_count_pure(0, 16),
        Err(SmokeBoundsError::ZeroProbes)
    );
    assert!(check_probe_latency_ms_pure(2_000, 2_000).is_ok());
    assert!(check_probe_latency_ms_pure(2_001, 2_000).is_err());

    let acct = SmokeOutcomeAccounting::default()
        .record_pure(SmokeProbeOutcome::Passed)
        .expect("pass")
        .record_pure(SmokeProbeOutcome::Failed)
        .expect("fail")
        .record_pure(SmokeProbeOutcome::Skipped)
        .expect("skip");
    assert!(acct.is_conserved());
    assert_eq!(acct.total, 3);
}
