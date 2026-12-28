//! G148.27 E2E tests verifying offline mechanic explainer coverage across all
//! G148 keywords, Commander rules, CR citations, and interaction tips.

#![forbid(unsafe_code)]

use ef_mechanic_explainer::{
    CardExplainRequest, ExplainDepth, MechanicExplainer, mechanic_count,
    sanitize_explainer_text_ascii,
};

#[test]
fn g148_mechanics_and_cr_citations_are_all_present() {
    let explainer = MechanicExplainer::new();
    assert_eq!(mechanic_count(), 104);

    let required = [
        ("monarch", "CR 724"),
        ("initiative", "CR 725"),
        ("goad", "CR 701.15"),
        ("read_ahead", "CR 702.155"),
        ("deathtouch", "CR 702.2"),
        ("trample", "CR 702.19"),
        ("first_strike", "CR 702.7"),
        ("double_strike", "CR 702.4"),
        ("indestructible", "CR 702.12"),
        ("protection", "CR 702.16"),
        ("menace", "CR 702.111"),
        ("ward", "CR 702.21"),
        ("kicker", "CR 702.33"),
        ("convoke", "CR 702.51"),
        ("delve", "CR 702.66"),
        ("phyrexian_mana", "CR 107.4f"),
        ("partner", "CR 702.124"),
        ("choose_a_background", "CR 702.124"),
        ("companion", "CR 702.139"),
        ("morph_disguise", "CR 702.37"),
        ("manifest", "CR 701.40"),
        ("cloak", "CR 701.58"),
        ("battle_siege", "CR 310.12"),
    ];

    for (id, expected_cr) in required {
        let entry = explainer
            .get(id)
            .unwrap_or_else(|| panic!("missing G148 mechanic `{id}`"));
        assert!(
            entry.cr_citation.contains(expected_cr),
            "mechanic `{id}` cited `{}` instead of `{expected_cr}`",
            entry.cr_citation
        );
        for depth in [
            ExplainDepth::Beginner,
            ExplainDepth::Standard,
            ExplainDepth::ComprehensiveRules,
        ] {
            let text = entry.text_for(depth);
            assert!(
                !text.trim().is_empty(),
                "empty {depth:?} text for mechanic `{id}`"
            );
            assert!(sanitize_explainer_text_ascii(text).is_ascii());
        }
    }
}

#[test]
fn g148_interaction_tips_fire_for_deathtouch_trample_read_ahead_and_siege() {
    let explainer = MechanicExplainer::new();

    let combat = explainer.explain_card(&CardExplainRequest {
        card_name: "Apex Deathtoucher".to_owned(),
        keywords: vec!["Deathtouch".to_owned(), "Trample".to_owned()],
        oracle_text: "Deathtouch, trample".to_owned(),
        depth: ExplainDepth::Standard,
        max_tooltips: Some(8),
    });
    let dt_tip = combat
        .interaction_tips
        .iter()
        .find(|t| t.id == "deathtouch_trample")
        .expect("deathtouch_trample tip must fire");
    assert!(dt_tip.cr_citation.contains("CR 702.19b"));
    assert!(dt_tip.cr_citation.contains("CR 702.2c"));

    let saga = explainer.explain_card(&CardExplainRequest {
        card_name: "Chronicle of Dawn".to_owned(),
        keywords: vec!["Read Ahead".to_owned(), "Saga".to_owned()],
        oracle_text: "Read ahead. Saga chapters trigger on lore counters.".to_owned(),
        depth: ExplainDepth::Standard,
        max_tooltips: Some(8),
    });
    assert!(
        saga.interaction_tips
            .iter()
            .any(|t| t.id == "read_ahead_saga")
    );

    let siege = explainer.explain_card(&CardExplainRequest {
        card_name: "Invasion Test".to_owned(),
        keywords: vec!["Battle - Siege".to_owned(), "Double-Faced Card".to_owned()],
        oracle_text: "Battle - Siege. Transform when the last defense counter is removed."
            .to_owned(),
        depth: ExplainDepth::Standard,
        max_tooltips: Some(8),
    });
    assert!(
        siege
            .interaction_tips
            .iter()
            .any(|t| t.id == "battle_siege_transform")
    );

    // Determinism check
    let siege_again = explainer.explain_card(&CardExplainRequest {
        card_name: "Invasion Test".to_owned(),
        keywords: vec!["Battle - Siege".to_owned(), "Double-Faced Card".to_owned()],
        oracle_text: "Battle - Siege. Transform when the last defense counter is removed."
            .to_owned(),
        depth: ExplainDepth::Standard,
        max_tooltips: Some(8),
    });
    assert_eq!(siege.digest, siege_again.digest);
}
