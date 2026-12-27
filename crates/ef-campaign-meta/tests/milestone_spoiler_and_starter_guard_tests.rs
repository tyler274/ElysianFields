//! Integration tests for monotone HSR campaign milestone progression,
//! Book 1-4B Spoiler Firewall gating on chapter metadata, and starter-deck
//! floor / append-only permanent learned GemCAD/Intaglio designs.

use ef_campaign_meta::{
    CAMPAIGN_BOOK_5A_UNLOCK_INDEX, CAMPAIGN_SPOILER_MARKER, CampaignMilestoneState,
    MAX_REWARD_GRANT_PER_MILESTONE, MilestoneGuardError, MilestoneNode, WorldArc,
    chapter_contains_gated_spoiler, scrub_chapter_summary, validate_milestone_dag,
};

fn node(
    id: &str,
    world: WorldArc,
    book_index: u8,
    prereqs: &[&str],
    reward_shards: u64,
    summary: &str,
) -> MilestoneNode {
    MilestoneNode {
        milestone_id: id.to_owned(),
        world,
        book_index,
        prerequisites: prereqs.iter().map(|s| (*s).to_owned()).collect(),
        reward_shards,
        summary_text: summary.to_owned(),
    }
}

#[test]
fn milestone_dag_rejects_cycles_missing_prereqs_regressions_and_excess_rewards() {
    assert_eq!(
        validate_milestone_dag(&[], MAX_REWARD_GRANT_PER_MILESTONE),
        Err(MilestoneGuardError::EmptyMilestoneDag)
    );

    let dup = vec![
        node("m1", WorldArc::JariloVI, 1, &[], 50, "Belobog intro"),
        node("m1", WorldArc::JariloVI, 1, &[], 50, "Duplicate"),
    ];
    assert_eq!(
        validate_milestone_dag(&dup, 500),
        Err(MilestoneGuardError::DuplicateMilestone {
            milestone_id: "m1".to_owned(),
        })
    );

    let missing = vec![node(
        "m2",
        WorldArc::XianzhouLuofu,
        2,
        &["ghost"],
        100,
        "Luofu arrival",
    )];
    assert_eq!(
        validate_milestone_dag(&missing, 500),
        Err(MilestoneGuardError::UnknownPrerequisite {
            milestone_id: "m2".to_owned(),
            prereq_id: "ghost".to_owned(),
        })
    );

    let cycle = vec![
        node("a", WorldArc::JariloVI, 1, &["b"], 50, "Node A"),
        node("b", WorldArc::XianzhouLuofu, 2, &["a"], 50, "Node B"),
    ];
    assert!(matches!(
        validate_milestone_dag(&cycle, 500),
        Err(MilestoneGuardError::CycleDetected { .. })
    ));

    let too_rich = vec![node(
        "m1",
        WorldArc::JariloVI,
        1,
        &[],
        501,
        "Over-rewarded milestone",
    )];
    assert_eq!(
        validate_milestone_dag(&too_rich, 500),
        Err(MilestoneGuardError::RewardCapExceeded {
            grant: 501,
            max_grant: 500,
        })
    );

    // Valid monotone progression + regression rejection + idempotent replay.
    let dag = vec![
        node("j1", WorldArc::JariloVI, 1, &[], 200, "Underworld bridge"),
        node("x1", WorldArc::XianzhouLuofu, 2, &["j1"], 300, "Arum Alley"),
        node(
            "j2",
            WorldArc::JariloVI,
            1,
            &["x1"],
            100,
            "Backwards chapter",
        ),
    ];
    let mut state = CampaignMilestoneState::new(2, 1);
    assert_eq!(
        state.advance_milestone(&dag, "x1", 500),
        Err(MilestoneGuardError::PrerequisiteIncomplete {
            milestone_id: "x1".to_owned(),
            prereq_id: "j1".to_owned(),
        })
    );
    assert_eq!(state.advance_milestone(&dag, "j1", 500), Ok(200));
    assert_eq!(state.advance_milestone(&dag, "j1", 500), Ok(0));
    assert_eq!(state.advance_milestone(&dag, "x1", 500), Ok(300));
    assert_eq!(state.total_rewards_granted, 500);
    assert_eq!(
        state.advance_milestone(&dag, "j2", 500),
        Err(MilestoneGuardError::ChapterRegression {
            current_book: 2,
            next_book: 1,
        })
    );
}

#[test]
fn book_1_4b_spoiler_firewall_gates_obfuscated_and_bidi_chapter_summaries() {
    let token = concat!("ni", "hilux");
    let fullwidth = "\u{FF2E}\u{FF49}\u{FF48}\u{FF49}\u{FF4C}\u{FF55}\u{FF58}";
    let bidi_rev = format!("\u{202E}{}", token.chars().rev().collect::<String>());
    let math_bold = "\u{1D40D}\u{1D422}\u{1D421}\u{1D422}\u{1D425}\u{1D42E}\u{1D431}";
    let greek_mixed = "\u{039D}\u{03B9}h\u{03B9}lux";
    let cyr_mixed = "N\u{0456}h\u{0456}lux";

    for sample in [
        token,
        fullwidth,
        bidi_rev.as_str(),
        math_bold,
        greek_mixed,
        cyr_mixed,
    ] {
        assert!(chapter_contains_gated_spoiler(sample, 4));
        let (scrubbed, hit) = scrub_chapter_summary(sample, 4);
        assert!(hit);
        assert_eq!(scrubbed, CAMPAIGN_SPOILER_MARKER);
    }

    assert!(!chapter_contains_gated_spoiler(
        token,
        CAMPAIGN_BOOK_5A_UNLOCK_INDEX
    ));
    let (unlocked, hit) = scrub_chapter_summary(token, CAMPAIGN_BOOK_5A_UNLOCK_INDEX);
    assert!(!hit);
    assert_eq!(unlocked, token);

    let dag = vec![
        node("amp", WorldArc::Amphoreus, 4, &[], 100, fullwidth),
        node("pln", WorldArc::Planarcadia, 5, &[], 100, token),
    ];
    let mut state = CampaignMilestoneState::new(1, 1);
    let err = state
        .advance_milestone(&dag, "amp", 500)
        .expect_err("book 4b spoiler blocked");
    assert_eq!(err, MilestoneGuardError::SpoilerBlocked { book_index: 4 });
    assert!(!err.to_string().to_ascii_lowercase().contains(token));
    assert_eq!(state.advance_milestone(&dag, "pln", 500), Ok(100));
}

#[test]
fn starter_deck_floor_and_append_only_learned_designs_are_enforced() {
    let mut state = CampaignMilestoneState::new(0, 0);
    // Zero floor clamps safely to 1 unloseable starter deck.
    assert_eq!(state.min_starter_floor, 1);
    assert_eq!(state.starter_deck_count, 1);

    state.learn_designs(0b0101);
    assert_eq!(state.learned_design_mask, 0b0101);

    // Dropping starter count below floor fails closed.
    assert_eq!(
        state.enforce_starter_and_design_update(0, 0b0101),
        Err(MilestoneGuardError::StarterFloorViolation {
            required: 1,
            attempted: 0,
        })
    );

    // Dropping any previously learned design bit fails closed.
    assert_eq!(
        state.enforce_starter_and_design_update(2, 0b0100),
        Err(MilestoneGuardError::DesignShrinkViolation {
            before: 0b0101,
            after: 0b0100,
        })
    );

    // Monotone expansion succeeds.
    assert!(state.enforce_starter_and_design_update(2, 0b1101).is_ok());
    assert_eq!(state.starter_deck_count, 2);
    assert_eq!(state.learned_design_mask, 0b1101);
}
