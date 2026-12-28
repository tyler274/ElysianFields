#![forbid(unsafe_code)]

use ef_draft_sealed_engine::{
    CardPool, DraftColor, DraftEngineError, DraftSealedReport, run_draft_sealed_showcase,
    run_draft_sealed_showcase_json,
};
use ef_hsr_planar_expansion::ExpansionSetCode;

fn assert_ascii(label: &str, value: &str) {
    assert!(
        value.is_ascii(),
        "{label} must be strictly ASCII to avoid Bevy default-font tofu glyphs: {value:?}"
    );
}

#[test]
fn draft_pools_errors_and_card_templates_are_ascii_safe() {
    for color in DraftColor::ALL {
        let tpl = ef_draft_sealed_engine::DraftCardTemplate::basic_land(color);
        assert_eq!(
            tpl.type_line,
            format!("Basic Land - {}", color.basic_land_name())
        );
        assert_ascii("basic_land.name", &tpl.name);
        assert_ascii("basic_land.type_line", &tpl.type_line);
        assert_ascii("basic_land.oracle_text", &tpl.oracle_text);
    }

    for set in ExpansionSetCode::ALL {
        let pool = CardPool::from_hsr_expansion_set(set);
        assert_ascii("expansion pool.label", &pool.label);
        for tpl in &pool.templates {
            assert_ascii("expansion tpl.name", &tpl.name);
            assert_ascii("expansion tpl.type_line", &tpl.type_line);
            assert_ascii("expansion tpl.oracle_text", &tpl.oracle_text);
            if let Some(tag) = &tpl.path_tag {
                assert_ascii("expansion tpl.path_tag", tag);
            }
        }
    }

    let combined = CardPool::from_hsr_combined();
    assert_ascii("combined pool.label", &combined.label);
    for tpl in &combined.templates {
        assert_ascii("combined tpl.name", &tpl.name);
        assert_ascii("combined tpl.type_line", &tpl.type_line);
        assert_ascii("combined tpl.oracle_text", &tpl.oracle_text);
        if let Some(tag) = &tpl.path_tag {
            assert_ascii("combined tpl.path_tag", tag);
        }
    }

    let err = DraftEngineError::EmptyPool;
    assert_ascii("DraftEngineError::EmptyPool", &err.to_string());
}

#[test]
fn draft_sealed_showcase_snapshot_is_ascii_safe_and_deterministic() {
    let report_a: DraftSealedReport = run_draft_sealed_showcase();
    let report_b: DraftSealedReport = run_draft_sealed_showcase();
    assert_eq!(
        report_a, report_b,
        "draft/sealed report must be deterministic"
    );
    assert_eq!(report_a.total_pod_cards, 360);
    assert_eq!(report_a.duplicate_uid_count, 0);
    assert!(report_a.draft_all_seats_legal);
    assert!(report_a.sealed_deck_legal);
    assert!(report_a.hsr_planar_all_legal);
    assert_ascii("hsr_planar_pool_label", &report_a.hsr_planar_pool_label);

    let json_a = run_draft_sealed_showcase_json();
    let json_b = run_draft_sealed_showcase_json();
    assert_eq!(
        json_a, json_b,
        "draft/sealed showcase JSON must be byte-deterministic"
    );
    assert_ascii("draft/sealed showcase JSON", &json_a);
}
