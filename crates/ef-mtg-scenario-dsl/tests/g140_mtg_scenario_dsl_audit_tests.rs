//! G140 audit regression tests for `ef-mtg-scenario-dsl`.
//!
//! Covers bounded `LoopDetector` window clamping (including tampered JSON),
//! fail-closed `AdvancePhase` and scenario step caps, collision-resistant
//! outcome digest framing, and pure-ASCII / spoiler-safe scenario metadata.

#![forbid(unsafe_code)]

use ef_mtg_rules::PlayerId;
use ef_mtg_scenario_dsl::{
    LoopDetector, LoopStateFingerprint, MAX_LOOP_WINDOW, MAX_SCENARIO_STEPS, ScenarioBuilder,
    ScenarioCategory, run_all_tournament_scenarios,
};

fn gated_token() -> String {
    const ENC: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
    ENC.iter().map(|b| char::from(b ^ 0x5a)).collect::<String>()
}

#[test]
fn loop_detector_clamps_excessive_and_tampered_max_window() {
    assert_eq!(LoopDetector::new(usize::MAX).max_window(), MAX_LOOP_WINDOW);

    // Deserialized detector with max_window=0 must not panic or retain >2 entries.
    let mut det: LoopDetector = serde_json::from_str(r#"{"max_window":0,"history":[]}"#)
        .expect("deserialize tampered detector");
    for step in 0..10u64 {
        let _ = det.observe(
            LoopStateFingerprint {
                phase_tag: "Main1".to_owned(),
                stack_hash: step,
                zone_hash: step,
                trigger_signature: step,
            },
            true,
            PlayerId(1),
        );
        assert!(det.history_len() <= 2);
    }
    assert_eq!(det.history_len(), 2);
}

#[test]
fn advance_phase_and_step_count_caps_fail_closed() {
    let huge_advance = ScenarioBuilder::new(
        "AUD-01",
        "Bounded advance phase",
        ScenarioCategory::StackPriority,
    )
    .advance_phase(usize::MAX)
    .execute()
    .expect("execute bounded advance");
    assert!(!huge_advance.passed);
    assert!(
        huge_advance
            .failures
            .iter()
            .any(|f| f.description == "advance phase step cap")
    );

    let mut builder = ScenarioBuilder::new(
        "AUD-02",
        "Bounded step list",
        ScenarioCategory::StackPriority,
    );
    for _ in 0..=MAX_SCENARIO_STEPS {
        builder = builder.set_life(PlayerId(1), 40);
    }
    let capped_out = builder.execute().expect("execute capped step list");
    assert!(!capped_out.passed);
    assert!(
        capped_out
            .failures
            .iter()
            .any(|f| f.description == "scenario step cap")
    );
}

#[test]
fn outcome_digest_avoids_delimiter_collision() {
    let a = ScenarioBuilder::new("a|b", "c", ScenarioCategory::StackPriority)
        .execute()
        .expect("execute a");
    let b = ScenarioBuilder::new("a", "b|c", ScenarioCategory::StackPriority)
        .execute()
        .expect("execute b");
    assert_ne!(a.digest, b.digest);
}

#[test]
fn scenario_metadata_is_ascii_and_spoiler_free() {
    let forbidden = gated_token();
    for cat in ScenarioCategory::ALL {
        assert!(cat.as_str().is_ascii());
        assert!(!cat.as_str().to_ascii_lowercase().contains(&forbidden));
    }
    let report = run_all_tournament_scenarios(None);
    assert!(report.passed);
    assert_eq!(report.total, 40);
    for out in &report.outcomes {
        assert!(out.id.is_ascii());
        assert!(out.name.is_ascii());
        assert!(!out.id.to_ascii_lowercase().contains(&forbidden));
        assert!(!out.name.to_ascii_lowercase().contains(&forbidden));
        for cr in &out.cr_refs {
            assert!(cr.is_ascii());
            assert!(!cr.to_ascii_lowercase().contains(&forbidden));
        }
    }
}
