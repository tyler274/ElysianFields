//! G146 E2E coverage for `ef-set-ingest-cli`: control/invisible/BiDi and
//! forbidden percent-encoding rejection in set checkpoints and ingest plans.

#![forbid(unsafe_code)]

use ef_set_ingest_cli::{MultiSetIngestPlan, SetIngestCheckpoint};

#[test]
fn set_ingest_rejects_control_bidi_and_percent_encoded_ids() {
    for bad_code in [
        "SET\u{200B}1",
        "SET\u{202E}1",
        "SET\x07",
        "SET%2e%2e",
        "SET%2fX",
        "SET%3aX",
        "SET%40X",
    ] {
        let cp = SetIngestCheckpoint::pending(bad_code, 10);
        assert!(
            cp.validate().is_err(),
            "expected rejection for {bad_code:?}"
        );
    }

    let bad_plan = MultiSetIngestPlan::new(
        "plan\u{200B}bad",
        0.0,
        vec![SetIngestCheckpoint::pending("HSR", 10)],
    );
    assert!(bad_plan.is_err());

    let ok_plan = MultiSetIngestPlan::new(
        "clean-plan",
        0.0,
        vec![SetIngestCheckpoint::pending("HSR", 10)],
    );
    assert!(ok_plan.is_ok());
}
