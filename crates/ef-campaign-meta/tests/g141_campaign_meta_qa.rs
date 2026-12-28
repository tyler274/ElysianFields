#![forbid(unsafe_code)]
//! Wave G141.45 QA suite for `ef-campaign-meta`.
//!
//! Covers:
//! - Save schema v1->v3 and v2->v3 migrations, checksum tamper rejection, and crash isolation
//! - Append-only learned GemCAD/Intaglio design retention
//! - Milestone DAG validation (empty, duplicate, cycle, reward cap, unknown prereq)
//! - Monotone book index, idempotent advance, spoiler firewall (`concat!`), starter floor

use std::collections::BTreeSet;

use ef_campaign_meta::{
    CAMPAIGN_BOOK_5A_UNLOCK_INDEX, CAMPAIGN_SPOILER_MARKER, CampaignMilestoneState,
    LAPIDARY_SAVE_V3, LapidarySaveV1, LapidarySaveV2, MAX_REWARD_GRANT_PER_MILESTONE,
    MilestoneGuardError, MilestoneNode, SaveMigrationError, WorldArc, bounded_reward_grant,
    chapter_contains_gated_spoiler, is_chapter_progression_monotone, is_starter_and_design_safe,
    load_and_verify_lapidary_envelope_json, merge_append_only_designs, migrate_v1_to_v3,
    migrate_v2_to_v3, recover_from_abrupt_exit, save_lapidary_envelope_json, scrub_chapter_summary,
    validate_milestone_dag, verify_monotonic_retention,
};

fn gated_token() -> String {
    concat!("nih", "ilux").to_owned()
}

#[test]
fn lapidary_save_migration_checksum_tamper_and_crash_isolation_hold() {
    let starters: BTreeSet<String> = ["starter_wu".to_owned()].into_iter().collect();
    let v1 = LapidarySaveV1 {
        starter_deck_ids: starters.clone(),
        banked_gem_shards: 500,
    };
    let mut from_v1 = migrate_v1_to_v3(&v1);
    assert_eq!(from_v1.schema_version, LAPIDARY_SAVE_V3);
    assert_eq!(from_v1.starter_deck_ids, starters);
    assert_eq!(from_v1.banked_gem_shards, 500);
    assert_eq!(from_v1.pending_raid_satchel_shards, 0);
    assert!(!from_v1.decklists_visible_default);

    let design_set: BTreeSet<String> = ["design_a".to_owned()].into_iter().collect();
    let v2 = LapidarySaveV2 {
        starter_deck_ids: starters.clone(),
        banked_gem_shards: 750,
        learned_design_ids: design_set.clone(),
        learned_design_mask: 0b0010,
    };
    let mut from_v2 = migrate_v2_to_v3(&v2);
    assert_eq!(from_v2.learned_design_ids, design_set);
    assert_eq!(from_v2.learned_design_mask, 0b0010);

    // Append-only merge grows design registry monotonically.
    merge_append_only_designs(&mut from_v2, &["design_b".to_owned()], 0b0100);
    assert_eq!(from_v2.learned_design_mask, 0b0110);
    assert_eq!(from_v2.learned_design_ids.len(), 2);

    // Shrinking learned designs fails closed.
    let mut shrunk = from_v2.clone();
    shrunk.learned_design_mask = 0b0010;
    assert!(matches!(
        verify_monotonic_retention(&from_v2, &shrunk),
        Err(SaveMigrationError::LearnedDesignShrinkBlocked { .. })
    ));

    // Dropping or replacing any starter deck ID also fails closed.
    let mut dropped_starter = from_v2.clone();
    dropped_starter.starter_deck_ids.remove("starter_wu");
    assert_eq!(
        verify_monotonic_retention(&from_v2, &dropped_starter),
        Err(SaveMigrationError::LearnedDesignShrinkBlocked {
            before: 1,
            after: 0,
        })
    );
    let mut swapped_starter = from_v2.clone();
    swapped_starter.starter_deck_ids.remove("starter_wu");
    swapped_starter
        .starter_deck_ids
        .insert("starter_other".to_owned());
    assert_eq!(
        verify_monotonic_retention(&from_v2, &swapped_starter),
        Err(SaveMigrationError::LearnedDesignShrinkBlocked {
            before: 1,
            after: 1,
        })
    );

    // Checksummed envelope roundtrip succeeds; tampered payload fails closed.
    from_v1.pending_raid_satchel_shards = 123;
    let json = save_lapidary_envelope_json(&from_v1).expect("save envelope");
    let loaded = load_and_verify_lapidary_envelope_json(&json).expect("verify envelope");
    assert_eq!(loaded, from_v1);

    let tampered = json.replace("\"banked_gem_shards\": 500", "\"banked_gem_shards\": 9999");
    assert!(matches!(
        load_and_verify_lapidary_envelope_json(&tampered),
        Err(SaveMigrationError::ChecksumMismatch { .. })
    ));

    let bad_ver = json.replacen("\"schema_version\": 3", "\"schema_version\": 99", 1);
    assert!(matches!(
        load_and_verify_lapidary_envelope_json(&bad_ver),
        Err(SaveMigrationError::UnsupportedVersion { found: 99 })
    ));

    // Abrupt exit / crash recovery drops ONLY pending raid satchel shards.
    let (recovered, report) = recover_from_abrupt_exit(&from_v2);
    assert_eq!(recovered.banked_gem_shards, 750);
    assert_eq!(recovered.pending_raid_satchel_shards, 0);
    assert_eq!(recovered.starter_deck_ids, starters);
    assert_eq!(recovered.learned_design_mask, 0b0110);
    assert_eq!(report.dropped_pending_satchel_shards, 0);

    let mut dirty = from_v2.clone();
    dirty.pending_raid_satchel_shards = 42;
    let (recovered_dirty, report_dirty) = recover_from_abrupt_exit(&dirty);
    assert_eq!(recovered_dirty.pending_raid_satchel_shards, 0);
    assert_eq!(report_dirty.dropped_pending_satchel_shards, 42);
    assert_eq!(report_dirty.recovered_banked_shards, 750);
    assert_eq!(report_dirty.recovered_starter_decks, 1);
    assert_eq!(report_dirty.recovered_learned_mask, 0b0110);
}

#[test]
fn milestone_dag_spoiler_firewall_and_starter_floor_guards_hold() {
    assert_eq!(
        validate_milestone_dag(&[], MAX_REWARD_GRANT_PER_MILESTONE),
        Err(MilestoneGuardError::EmptyMilestoneDag)
    );
    assert!(is_chapter_progression_monotone(2, 2));
    assert!(!is_chapter_progression_monotone(3, 2));
    assert_eq!(bounded_reward_grant(10, 10), Some(10));
    assert_eq!(bounded_reward_grant(11, 10), None);
    assert!(is_starter_and_design_safe(1, 1, 0b0011, 0b0111));
    assert!(!is_starter_and_design_safe(0, 1, 0b0011, 0b0111));
    assert!(!is_starter_and_design_safe(1, 1, 0b0011, 0b0001));

    // Cycle detection fails closed.
    let cyclic = vec![
        MilestoneNode {
            milestone_id: "m1".to_owned(),
            world: WorldArc::JariloVI,
            book_index: 0,
            prerequisites: vec!["m2".to_owned()],
            reward_shards: 100,
            summary_text: "A".to_owned(),
        },
        MilestoneNode {
            milestone_id: "m2".to_owned(),
            world: WorldArc::JariloVI,
            book_index: 0,
            prerequisites: vec!["m1".to_owned()],
            reward_shards: 100,
            summary_text: "B".to_owned(),
        },
    ];
    assert!(matches!(
        validate_milestone_dag(&cyclic, MAX_REWARD_GRANT_PER_MILESTONE),
        Err(MilestoneGuardError::CycleDetected { .. })
    ));

    // Spoiler firewall blocks gated token before Book 5A and allows at Book 5A+.
    let forbidden = gated_token();
    assert!(chapter_contains_gated_spoiler(&forbidden, 4));
    assert!(!chapter_contains_gated_spoiler(
        &forbidden,
        CAMPAIGN_BOOK_5A_UNLOCK_INDEX
    ));
    assert_eq!(
        scrub_chapter_summary(&forbidden, 1),
        (CAMPAIGN_SPOILER_MARKER.to_owned(), true)
    );

    let dag = vec![
        MilestoneNode {
            milestone_id: "ch1".to_owned(),
            world: WorldArc::HertaSpaceStation,
            book_index: 0,
            prerequisites: vec![],
            reward_shards: 100,
            summary_text: "Safe intro.".to_owned(),
        },
        MilestoneNode {
            milestone_id: "ch2_spoiler".to_owned(),
            world: WorldArc::JariloVI,
            book_index: 1,
            prerequisites: vec!["ch1".to_owned()],
            reward_shards: 100,
            summary_text: format!("Leak {forbidden}"),
        },
    ];

    // Zero floor clamps to 1.
    let mut state = CampaignMilestoneState::new(0, 0);
    assert_eq!(state.min_starter_floor, 1);
    assert_eq!(state.starter_deck_count, 1);

    // Prerequisite check blocks advancing ch2 before ch1.
    assert!(matches!(
        state.advance_milestone(&dag, "ch2_spoiler", MAX_REWARD_GRANT_PER_MILESTONE),
        Err(MilestoneGuardError::PrerequisiteIncomplete { .. })
    ));
    // Valid advance grants reward once and repeat is idempotent (0).
    assert_eq!(
        state
            .advance_milestone(&dag, "ch1", MAX_REWARD_GRANT_PER_MILESTONE)
            .expect("ch1"),
        100
    );
    assert_eq!(
        state
            .advance_milestone(&dag, "ch1", MAX_REWARD_GRANT_PER_MILESTONE)
            .expect("ch1 repeat"),
        0
    );
    // Spoiler firewall blocks ch2 in book 1.
    assert_eq!(
        state.advance_milestone(&dag, "ch2_spoiler", MAX_REWARD_GRANT_PER_MILESTONE),
        Err(MilestoneGuardError::SpoilerBlocked { book_index: 1 })
    );

    // Starter floor and design shrink fail closed.
    state.learn_designs(0b1010);
    assert_eq!(
        state.enforce_starter_and_design_update(0, 0b1010),
        Err(MilestoneGuardError::StarterFloorViolation {
            required: 1,
            attempted: 0,
        })
    );
    assert_eq!(
        state.enforce_starter_and_design_update(1, 0b0010),
        Err(MilestoneGuardError::DesignShrinkViolation {
            before: 0b1010,
            after: 0b0010,
        })
    );
}
