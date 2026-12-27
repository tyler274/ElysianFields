#![forbid(unsafe_code)]
//! Integration tests for bounded nested tooltip depth (`<= 3`, cycle-proof),
//! `ExplainDepth` verbosity tiers, CR citation formatting, and ASCII truncation.

use ef_mechanic_explainer::{
    CrRuleNumber, EXPLAINER_DEPTH_KANI_HARNESS_COUNT, ExplainDepth, MAX_TOOLTIP_RECURSION_DEPTH,
    TooltipBoundsError, TooltipGraphNode, expand_tooltip_stack_bounded, format_cr_citation,
    truncate_ascii_bounded,
};

fn sample_nodes() -> Vec<TooltipGraphNode> {
    vec![
        TooltipGraphNode {
            node_id: 1,
            title: "Ward".to_owned(),
            beginner_text: "Opponents pay extra to target this.".to_owned(),
            standard_text: "Counters opponent spells targeting this unless cost paid.".to_owned(),
            cr_text: "Triggered ability countering opponent spells unless cost paid.".to_owned(),
            cr_ref: Some(CrRuleNumber {
                major: 702,
                minor: 21,
                sub_letter: Some('a'),
            }),
            child_ids: vec![2],
        },
        TooltipGraphNode {
            node_id: 2,
            title: "Triggered Ability".to_owned(),
            beginner_text: "Triggers automatically on an event.".to_owned(),
            standard_text: "Uses the stack when its trigger condition occurs.".to_owned(),
            cr_text: "Abilities starting with when, whenever, or at.".to_owned(),
            cr_ref: Some(CrRuleNumber {
                major: 603,
                minor: 1,
                sub_letter: None,
            }),
            child_ids: vec![3],
        },
        TooltipGraphNode {
            node_id: 3,
            title: "The Stack".to_owned(),
            beginner_text: "Last spell cast resolves first.".to_owned(),
            standard_text: "LIFO zone holding spells and abilities.".to_owned(),
            cr_text: "Shared game zone ordered last-in, first-out.".to_owned(),
            cr_ref: Some(CrRuleNumber {
                major: 405,
                minor: 0,
                sub_letter: None,
            }),
            child_ids: vec![],
        },
    ]
}

#[test]
fn bounded_tooltip_expansion_selects_verbosity_rejects_depth_overflow_and_cycles() {
    assert_eq!(EXPLAINER_DEPTH_KANI_HARNESS_COUNT, 2);
    let nodes = sample_nodes();

    let beg = expand_tooltip_stack_bounded(&nodes, 1, 2, ExplainDepth::Beginner, 120)
        .expect("depth 2 passes");
    assert_eq!(beg.items.len(), 3);
    assert_eq!(beg.max_depth_reached, 2);
    assert_eq!(beg.items[0].cr_citation.as_deref(), Some("CR 702.21a"));
    assert_eq!(beg.items[2].cr_citation.as_deref(), Some("CR 405"));
    assert_eq!(beg.items[0].body, "Opponents pay extra to target this.");
    assert_eq!(beg.digest_hex.len(), 16);

    let cr = expand_tooltip_stack_bounded(&nodes, 1, 1, ExplainDepth::ComprehensiveRules, 120)
        .expect("depth 1 stops cleanly");
    assert_eq!(cr.items.len(), 2);
    assert_eq!(cr.max_depth_reached, 1);
    assert!(cr.items[0].body.contains("Triggered ability"));

    assert_eq!(
        expand_tooltip_stack_bounded(
            &nodes,
            1,
            MAX_TOOLTIP_RECURSION_DEPTH + 1,
            ExplainDepth::Standard,
            120
        ),
        Err(TooltipBoundsError::DepthLimitExceeded {
            requested: 4,
            max: MAX_TOOLTIP_RECURSION_DEPTH,
        })
    );

    let mut cyclic = nodes;
    cyclic[2].child_ids.push(1);
    assert_eq!(
        expand_tooltip_stack_bounded(&cyclic, 1, 3, ExplainDepth::Standard, 120),
        Err(TooltipBoundsError::CycleDetected { node_id: 1 })
    );
}

#[test]
fn cr_citation_formatter_and_ascii_truncation_enforce_bounds() {
    assert_eq!(
        format_cr_citation(CrRuleNumber {
            major: 702,
            minor: 9,
            sub_letter: Some('b'),
        }),
        Ok("CR 702.9b".to_owned())
    );
    assert_eq!(
        format_cr_citation(CrRuleNumber {
            major: 99,
            minor: 1,
            sub_letter: None,
        }),
        Err(TooltipBoundsError::InvalidCrNumber {
            major: 99,
            minor: 1,
        })
    );
    assert_eq!(
        format_cr_citation(CrRuleNumber {
            major: 702,
            minor: 9,
            sub_letter: Some('A'),
        }),
        Err(TooltipBoundsError::InvalidCrNumber {
            major: 702,
            minor: 9,
        })
    );

    let (trunc, did_trunc) = truncate_ascii_bounded("Alpha \u{2014} Beta Gamma Delta", 16);
    assert!(did_trunc);
    assert_eq!(trunc.len(), 16);
    assert!(trunc.ends_with("..."));
    assert!(trunc.is_ascii());
}
