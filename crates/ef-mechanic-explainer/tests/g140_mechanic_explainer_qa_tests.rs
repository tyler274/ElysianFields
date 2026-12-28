//! Integration QA tests for `ef-mechanic-explainer` covering lookup completeness,
//! alias normalization, unknown-keyword fallback, pure-ASCII glossary sanitization,
//! nested DAG bounds, and deterministic catalog digests.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mechanic_explainer::{
    CardExplainRequest, DEFAULT_MAX_TOOLTIPS, ExplainDepth, MAX_TOOLTIP_RECURSION_DEPTH,
    MechanicExplainer, NUM_COMMANDER_EXPLAINER_NODES, all_mechanics, all_rejection_codes,
    effective_tooltip_depth_cap_pure, explain_rejection_coach_ascii, is_dag_strictly_acyclic,
    is_pure_ascii, is_valid_cr_rule_pure, is_valid_tooltip_depth_pure, lookup_rule_card_by_index,
    lookup_rule_card_by_key, mechanic_count, showcase_mechanic_explainer,
    showcase_mechanic_explainer_json, to_ascii_tooltip_card, truncate_ascii_bounded,
};

#[test]
fn keyword_lookup_completeness_alias_normalization_and_unknown_fallback() {
    let explainer = MechanicExplainer::new();
    let entries = all_mechanics();
    assert_eq!(entries.len(), mechanic_count());
    assert_eq!(explainer.entries().len(), mechanic_count());

    let mut seen_ids = BTreeSet::new();
    for entry in &entries {
        assert!(!entry.id.trim().is_empty());
        assert!(!entry.name.trim().is_empty());
        assert!(seen_ids.insert(entry.id.as_str()));

        // Exact ID, display name, and trimmed uppercase lookup all resolve identically.
        let by_id = explainer.get(&entry.id).expect("resolve by id");
        let by_name = explainer.get(&entry.name).expect("resolve by name");
        let normalized = format!("  {}  ", entry.name.to_ascii_uppercase());
        let by_norm = explainer.get(&normalized).expect("resolve normalized");
        assert_eq!(by_id.id, by_name.id);
        assert_eq!(by_id.id, by_norm.id);

        for depth in ExplainDepth::ALL {
            let card = explainer.explain(&entry.id, depth).expect("explain entry");
            let ascii = to_ascii_tooltip_card(&card);
            assert!(ascii.is_pure_ascii());
        }
    }

    // Unknown keyword lookup returns None and empty card keyword stack without panicking.
    assert!(explainer.get("nonexistent_mechanic_xyz").is_none());
    assert!(
        explainer
            .explain("nonexistent_mechanic_xyz", ExplainDepth::Standard)
            .is_none()
    );
    assert!(
        explainer
            .search_mechanics("zzz_no_match_keyword_999")
            .is_empty()
    );

    let unknown_stack = explainer.explain_card(&CardExplainRequest {
        card_name: "Blank Token".to_owned(),
        keywords: vec!["TotallyFakeKeyword".to_owned()],
        oracle_text: String::new(),
        depth: ExplainDepth::Beginner,
        max_tooltips: Some(DEFAULT_MAX_TOOLTIPS),
    });
    assert!(unknown_stack.tooltips.is_empty());
}

#[test]
fn nested_explainer_dag_ascii_glossary_and_depth_bounds_hold() {
    assert!(is_dag_strictly_acyclic());
    for idx in 0..NUM_COMMANDER_EXPLAINER_NODES {
        let node = lookup_rule_card_by_index(idx).expect("rule card by index");
        let by_key = lookup_rule_card_by_key(node.id.key()).expect("rule card by key");
        assert_eq!(node.id, by_key.id);
        assert!(is_pure_ascii(node.title));
        assert!(is_pure_ascii(node.beginner));
        assert!(is_pure_ascii(node.standard));
    }
    assert!(lookup_rule_card_by_index(NUM_COMMANDER_EXPLAINER_NODES).is_none());
    assert!(lookup_rule_card_by_key("unknown_rule_key").is_none());

    assert!(is_valid_tooltip_depth_pure(0, MAX_TOOLTIP_RECURSION_DEPTH));
    assert!(is_valid_tooltip_depth_pure(
        MAX_TOOLTIP_RECURSION_DEPTH,
        MAX_TOOLTIP_RECURSION_DEPTH
    ));
    assert!(!is_valid_tooltip_depth_pure(
        MAX_TOOLTIP_RECURSION_DEPTH + 1,
        MAX_TOOLTIP_RECURSION_DEPTH
    ));
    assert_eq!(
        effective_tooltip_depth_cap_pure(u8::MAX),
        MAX_TOOLTIP_RECURSION_DEPTH
    );
    assert!(is_valid_cr_rule_pure(702, 21, true, b'a'));
    assert!(!is_valid_cr_rule_pure(50, 1, false, 0));

    // All rejection codes produce pure-ASCII coach text.
    for code in all_rejection_codes() {
        let snap = explain_rejection_coach_ascii(code, None);
        assert!(snap.is_pure_ascii());
    }

    let (truncated, did_truncate) =
        truncate_ascii_bounded("Long keyword explanation \u{2014} trimmed safely", 20);
    assert!(did_truncate);
    assert_eq!(truncated.len(), 20);
    assert!(truncated.is_ascii());
}

#[test]
fn showcase_catalog_digest_and_search_ranking_are_deterministic() {
    let first = showcase_mechanic_explainer();
    let second = showcase_mechanic_explainer();
    assert_eq!(first, second);
    assert_eq!(first.total_mechanics, mechanic_count());
    assert_ne!(first.catalog_digest, 0);

    let json = showcase_mechanic_explainer_json().expect("showcase json");
    let decoded: ef_mechanic_explainer::ExplainerShowcase =
        MechanicExplainer::from_json(&json).expect("roundtrip showcase");
    assert_eq!(decoded, first);

    let explainer = MechanicExplainer::new();
    let r1 = explainer.search_mechanics("flying");
    let r2 = explainer.search_mechanics("FLYING");
    assert!(!r1.is_empty());
    assert_eq!(r1, r2);
}
