//! G144.27 QA audit suite for `ef-campaign-meta`:
//! - Book 1-4B Spoiler Firewall invisible/bidi/homoglyph coverage (including ALM, RLM, MVS, U+2061..2065)
//! - Campaign milestone DAG validation, monotonic book progression, reward caps, starter/design floor
//! - Canonical 23-volume campaign firewall check and spoof rejection
//! - Lapidary save envelope payload-version mismatch and crash recovery isolation

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_campaign_meta::{
    CAMPAIGN_BOOK_5A_UNLOCK_INDEX, CAMPAIGN_SPOILER_MARKER, CampaignMetaError,
    CampaignMilestoneState, LAPIDARY_SAVE_V3, LapidarySaveEnvelope, LapidarySaveV3,
    MAX_REWARD_GRANT_PER_MILESTONE, MilestoneGuardError, MilestoneNode, SaveMigrationError,
    WorldArc, canonical_campaign_chapters, chapter_contains_gated_spoiler,
    load_and_verify_lapidary_envelope_json, recover_from_abrupt_exit, save_lapidary_envelope_json,
    scrub_chapter_summary, validate_milestone_dag, verify_campaign_spoiler_firewall,
};

fn node(
    id: &str,
    world: WorldArc,
    book_index: u8,
    prerequisites: Vec<&str>,
    reward_shards: u64,
    summary: &str,
) -> MilestoneNode {
    MilestoneNode {
        milestone_id: id.to_owned(),
        world,
        book_index,
        prerequisites: prerequisites.into_iter().map(str::to_owned).collect(),
        reward_shards,
        summary_text: summary.to_owned(),
    }
}

#[test]
fn milestone_spoiler_scanner_blocks_invisible_bidi_and_homoglyph_bypasses() {
    let plain = concat!("ni", "hi", "lux");
    let reversed = concat!("xu", "li", "hi", "n");
    let variants = [
        plain.to_owned(),
        "n\u{00AD}i\u{180E}h\u{2061}i\u{2063}l\u{2065}u\u{2060}x".to_owned(),
        format!("\u{061C}{reversed}\u{200F}"),
        format!("\u{202E}{reversed}\u{202C}"),
        format!("\u{2067}{reversed}\u{2069}"),
        "\u{FF4E}\u{FF49}\u{FF48}\u{FF49}\u{FF4C}\u{FF55}\u{FF58}".to_owned(),
        "n1h!lux".to_owned(),
    ];

    for variant in &variants {
        for book_idx in 0..CAMPAIGN_BOOK_5A_UNLOCK_INDEX {
            assert!(
                chapter_contains_gated_spoiler(variant, book_idx),
                "expected block at book_index={book_idx}"
            );
            let (scrubbed, changed) = scrub_chapter_summary(variant, book_idx);
            assert!(changed);
            assert_eq!(scrubbed, CAMPAIGN_SPOILER_MARKER);
        }
        assert!(!chapter_contains_gated_spoiler(
            variant,
            CAMPAIGN_BOOK_5A_UNLOCK_INDEX
        ));
        let (passed, changed) = scrub_chapter_summary(variant, CAMPAIGN_BOOK_5A_UNLOCK_INDEX);
        assert!(!changed);
        assert_eq!(passed, *variant);
    }
}

#[test]
fn milestone_dag_enforces_acyclicity_monotonicity_rewards_spoilers_and_floors() {
    assert!(matches!(
        validate_milestone_dag(&[], MAX_REWARD_GRANT_PER_MILESTONE),
        Err(MilestoneGuardError::EmptyMilestoneDag)
    ));

    let dup = vec![
        node("m1", WorldArc::JariloVI, 1, vec![], 100, "Safe."),
        node("m1", WorldArc::JariloVI, 1, vec![], 100, "Safe."),
    ];
    assert!(matches!(
        validate_milestone_dag(&dup, MAX_REWARD_GRANT_PER_MILESTONE),
        Err(MilestoneGuardError::DuplicateMilestone { .. })
    ));

    let unknown_prereq = vec![node(
        "m1",
        WorldArc::JariloVI,
        1,
        vec!["missing"],
        100,
        "Safe.",
    )];
    assert!(matches!(
        validate_milestone_dag(&unknown_prereq, MAX_REWARD_GRANT_PER_MILESTONE),
        Err(MilestoneGuardError::UnknownPrerequisite { .. })
    ));

    let cyclic = vec![
        node("a", WorldArc::JariloVI, 1, vec!["b"], 50, "A."),
        node("b", WorldArc::JariloVI, 1, vec!["a"], 50, "B."),
    ];
    assert!(matches!(
        validate_milestone_dag(&cyclic, MAX_REWARD_GRANT_PER_MILESTONE),
        Err(MilestoneGuardError::CycleDetected { .. })
    ));

    let spoiler_token = concat!("ni", "hi", "lux");
    let dag = vec![
        node("m0", WorldArc::HertaSpaceStation, 0, vec![], 250, "Awake."),
        node(
            "m1",
            WorldArc::JariloVI,
            1,
            vec!["m0"],
            500,
            "Belobog clear.",
        ),
        node(
            "m2-bad",
            WorldArc::Penacony,
            3,
            vec!["m1"],
            100,
            &format!("Hidden \u{2062}{spoiler_token}"),
        ),
        node(
            "m3-ok",
            WorldArc::Planarcadia,
            5,
            vec!["m1"],
            300,
            &format!("Unlocked {spoiler_token}"),
        ),
    ];

    let mut state = CampaignMilestoneState::new(0, 0);
    assert_eq!(state.min_starter_floor, 1);
    assert_eq!(state.starter_deck_count, 1);

    assert!(matches!(
        state.advance_milestone(&dag, "m1", MAX_REWARD_GRANT_PER_MILESTONE),
        Err(MilestoneGuardError::PrerequisiteIncomplete { .. })
    ));
    assert_eq!(
        state
            .advance_milestone(&dag, "m0", MAX_REWARD_GRANT_PER_MILESTONE)
            .expect("m0 ok"),
        250
    );
    assert_eq!(
        state
            .advance_milestone(&dag, "m0", MAX_REWARD_GRANT_PER_MILESTONE)
            .expect("idempotent replay"),
        0
    );
    assert_eq!(
        state
            .advance_milestone(&dag, "m1", MAX_REWARD_GRANT_PER_MILESTONE)
            .expect("m1 ok"),
        500
    );
    assert!(matches!(
        state.advance_milestone(&dag, "m2-bad", MAX_REWARD_GRANT_PER_MILESTONE),
        Err(MilestoneGuardError::SpoilerBlocked { book_index: 3 })
    ));
    assert_eq!(
        state
            .advance_milestone(&dag, "m3-ok", MAX_REWARD_GRANT_PER_MILESTONE)
            .expect("book 5A unlocked"),
        300
    );
    assert_eq!(state.total_rewards_granted, 1_050);

    // Regressive book index fails closed.
    let regressive_dag = vec![
        node("r1", WorldArc::JariloVI, 1, vec![], 10, "Safe."),
        node("r2", WorldArc::Planarcadia, 5, vec![], 10, "Safe."),
    ];
    assert!(matches!(
        state.advance_milestone(&regressive_dag, "r1", MAX_REWARD_GRANT_PER_MILESTONE),
        Err(MilestoneGuardError::ChapterRegression {
            current_book: 5,
            next_book: 1
        })
    ));

    // Starter floor and append-only learned designs fail closed on shrink.
    state.learn_designs(0b0101);
    assert!(matches!(
        state.enforce_starter_and_design_update(0, 0b0101),
        Err(MilestoneGuardError::StarterFloorViolation {
            required: 1,
            attempted: 0
        })
    ));
    assert!(matches!(
        state.enforce_starter_and_design_update(1, 0b0001),
        Err(MilestoneGuardError::DesignShrinkViolation {
            before: 0b0101,
            after: 0b0001
        })
    ));
    assert!(state.enforce_starter_and_design_update(2, 0b1101).is_ok());
}

#[test]
fn canonical_firewall_and_envelope_payload_version_guard_hold() {
    let mut chapters = canonical_campaign_chapters();
    assert_eq!(verify_campaign_spoiler_firewall(&chapters), Ok(()));

    // Injecting the gated alias into an early chapter summary must fail closed.
    let early = chapters
        .iter_mut()
        .find(|ch| ch.book_number == 1)
        .expect("book 1 chapter");
    early.summary = format!("Leak {}", concat!("ni", "hi", "lux"));
    assert!(matches!(
        verify_campaign_spoiler_firewall(&chapters),
        Err(CampaignMetaError::SpoilerFirewallViolation { .. })
    ));

    // Outer envelope v3 wrapping mismatched inner payload schema_version must fail closed.
    let payload = LapidarySaveV3 {
        schema_version: LAPIDARY_SAVE_V3,
        starter_deck_ids: BTreeSet::from(["starter-astral".to_owned()]),
        banked_gem_shards: 750,
        pending_raid_satchel_shards: 900,
        learned_design_ids: BTreeSet::from(["cut-emerald".to_owned()]),
        learned_design_mask: 0b1010,
        decklists_visible_default: false,
    };
    let json = save_lapidary_envelope_json(&payload).expect("encode envelope");
    let mut env: LapidarySaveEnvelope = serde_json::from_str(&json).expect("decode envelope");
    env.payload.schema_version = 2;
    let mismatched = serde_json::to_string(&env).expect("re-encode");
    assert!(matches!(
        load_and_verify_lapidary_envelope_json(&mismatched),
        Err(SaveMigrationError::UnsupportedVersion {
            found: LAPIDARY_SAVE_V3
        })
    ));

    let (recovered, report) = recover_from_abrupt_exit(&payload);
    assert_eq!(recovered.banked_gem_shards, 750);
    assert_eq!(recovered.pending_raid_satchel_shards, 0);
    assert_eq!(report.dropped_pending_satchel_shards, 900);
    assert_eq!(report.recovered_starter_decks, 1);
    assert_eq!(report.recovered_learned_mask, 0b1010);
}
