#![forbid(unsafe_code)]

use ef_mechanic_explainer::{
    AsciiRejectionCoachSnapshot, AsciiTooltipStackSnapshot, CardExplainRequest, ExplainDepth,
    MechanicExplainer, RejectionCode, all_interaction_tips, all_rejection_codes,
    explain_rejection_coach_ascii, is_pure_ascii, sanitize_explainer_text_ascii,
    to_ascii_interaction_tip, to_ascii_tooltip_card, to_ascii_tooltip_stack,
};

#[test]
fn all_catalog_entries_across_all_depths_sanitize_to_pure_ascii() {
    let explainer = MechanicExplainer::new();
    for entry in explainer.entries() {
        for depth in ExplainDepth::ALL {
            let card = explainer
                .explain(&entry.id, depth)
                .expect("catalog entry should resolve");
            let ascii_card = to_ascii_tooltip_card(&card);
            assert!(
                ascii_card.is_pure_ascii(),
                "non-ASCII leaked for {} ({depth:?}): {:?}",
                entry.id,
                ascii_card
            );
        }
    }
}

#[test]
fn all_interaction_tips_sanitize_to_pure_ascii() {
    for tip in all_interaction_tips() {
        let ascii_tip = to_ascii_interaction_tip(&tip);
        assert!(
            ascii_tip.is_pure_ascii(),
            "non-ASCII leaked in interaction tip {}: {:?}",
            tip.id,
            ascii_tip
        );
    }
}

#[test]
fn all_14_rejection_coach_snapshots_are_pure_ascii_deterministic_and_hydrated() {
    let explainer = MechanicExplainer::new();
    for code in all_rejection_codes() {
        let ctx = "Need {W}{U}{B}{R}{G} \u{2014} EF-HSR \u{00a7}2.1 \u{2022} Turn 1";
        let snap_a = explainer.explain_rejection_coach_snapshot(code, Some(ctx));
        let snap_b = explain_rejection_coach_ascii(code, Some(ctx));

        assert_eq!(snap_a, snap_b);
        assert!(
            snap_a.is_pure_ascii(),
            "non-ASCII leaked in coach snapshot for {code:?}: {:?}",
            snap_a
        );
        assert!(snap_a.summary.contains("[W][U][B][R][G]"));
        assert!(snap_a.summary.contains("Sec. 2.1"));
        assert!(!snap_a.related_mechanics.is_empty());

        let plain = snap_a.render_plain_text();
        assert!(
            is_pure_ascii(&plain),
            "non-ASCII leaked in plain coach output for {code:?}: {plain:?}"
        );
        assert!(plain.contains("Why can't I play this?"));

        let json = snap_a.to_json_pretty().expect("serialize coach snapshot");
        assert!(json.is_ascii());
        let decoded: AsciiRejectionCoachSnapshot =
            serde_json::from_str(&json).expect("deserialize coach snapshot");
        assert_eq!(snap_a, decoded);
    }

    let summoning =
        explainer.explain_rejection_coach_snapshot(RejectionCode::SummoningSickness, None);
    assert!(summoning.summary.contains("[T]/[Q]"));

    let betrayal =
        explainer.explain_rejection_coach_snapshot(RejectionCode::Turn1BetrayalBlocked, None);
    assert_eq!(betrayal.cr_citation, "EF-HSR Sec. 2.1");
}

#[test]
fn tooltip_stack_ascii_snapshot_sanitizes_card_and_preserves_interaction_tips() {
    let explainer = MechanicExplainer::new();
    let req = CardExplainRequest {
        card_name: "Astral Vanguard \u{2014} {W}{U}".to_string(),
        keywords: vec![
            "First Strike".to_string(),
            "Deathtouch".to_string(),
            "Trample".to_string(),
            "Indestructible".to_string(),
        ],
        oracle_text:
            "Pay {G} \u{2014} creatures get \u{2212}5/\u{2212}5 or sacrifice (\u{00a7}1.2)."
                .to_string(),
        depth: ExplainDepth::ComprehensiveRules,
        max_tooltips: None,
    };

    let raw_stack = explainer.explain_card(&req);
    let from_raw = to_ascii_tooltip_stack(&raw_stack);
    let direct = explainer.explain_card_ascii_snapshot(&req);
    assert_eq!(from_raw, direct);
    assert!(direct.is_pure_ascii());
    assert_eq!(direct.card_name, "Astral Vanguard -- [W][U]");
    assert!(!direct.interaction_tips.is_empty());

    let plain = direct.render_plain_text();
    assert!(plain.is_ascii());
    assert!(plain.contains("TIP "));

    let json = direct.to_json_pretty().expect("serialize stack snapshot");
    assert!(json.is_ascii());
    let decoded: AsciiTooltipStackSnapshot =
        serde_json::from_str(&json).expect("deserialize stack snapshot");
    assert_eq!(direct, decoded);
}

#[test]
fn sanitize_explainer_text_converts_mana_tokens_and_typography() {
    let out = sanitize_explainer_text_ascii(
        "Pay {W}{U}{B}{R}{G} or {t} \u{2014} EF-HSR \u{00a7}3.1 \u{2022} \u{2212}2",
    );
    assert_eq!(out, "Pay [W][U][B][R][G] or [T] -- EF-HSR Sec. 3.1 * -2");
    assert!(is_pure_ascii(&out));
}
