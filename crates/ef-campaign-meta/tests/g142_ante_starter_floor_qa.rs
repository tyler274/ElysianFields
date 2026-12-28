#![forbid(unsafe_code)]
//! G142.17 regression tests for `ef-campaign-meta` starter-deck floor,
//! extraction crash recovery, save migration retention, and spoiler firewall.

use std::collections::BTreeSet;

use ef_campaign_meta::{
    CAMPAIGN_BOOK_5A_UNLOCK_INDEX, CAMPAIGN_SPOILER_MARKER, CampaignMilestoneState,
    LAPIDARY_SAVE_V3, LapidarySaveV1, LapidarySaveV2, MilestoneGuardError, SaveMigrationError,
    chapter_contains_gated_spoiler, is_starter_and_design_safe,
    load_and_verify_lapidary_envelope_json, merge_append_only_designs, migrate_v1_to_v3,
    migrate_v2_to_v3, recover_from_abrupt_exit, save_lapidary_envelope_json, scrub_chapter_summary,
    verify_monotonic_retention,
};

#[test]
fn starter_floor_and_design_mask_enforce_monotone_invariants() {
    let mut state = CampaignMilestoneState::new(0, 0);
    assert_eq!(state.min_starter_floor, 1);
    assert_eq!(state.starter_deck_count, 1);

    state.learn_designs(0b0101);
    assert_eq!(state.learned_design_mask, 0b0101);

    // Dropping below min_starter_floor fails closed without mutating state.
    let err_floor = state
        .enforce_starter_and_design_update(0, 0b0101)
        .expect_err("starter floor drop must fail closed");
    assert_eq!(
        err_floor,
        MilestoneGuardError::StarterFloorViolation {
            required: 1,
            attempted: 0,
        }
    );
    assert_eq!(state.starter_deck_count, 1);
    assert_eq!(state.learned_design_mask, 0b0101);

    // Clearing a learned design bit fails closed without mutating state.
    let err_shrink = state
        .enforce_starter_and_design_update(2, 0b0001)
        .expect_err("design shrink must fail closed");
    assert_eq!(
        err_shrink,
        MilestoneGuardError::DesignShrinkViolation {
            before: 0b0101,
            after: 0b0001,
        }
    );
    assert_eq!(state.starter_deck_count, 1);
    assert_eq!(state.learned_design_mask, 0b0101);

    // Monotone superset update succeeds cleanly.
    state
        .enforce_starter_and_design_update(2, 0b1101)
        .expect("superset update allowed");
    assert_eq!(state.starter_deck_count, 2);
    assert_eq!(state.learned_design_mask, 0b1101);
    assert!(is_starter_and_design_safe(2, 1, 0b0101, 0b1101));
    assert!(!is_starter_and_design_safe(0, 1, 0b0101, 0b1101));
    assert!(!is_starter_and_design_safe(2, 1, 0b0101, 0b0100));
}

#[test]
fn crash_recovery_and_migrations_preserve_starters_and_banked_shards() {
    let starters: BTreeSet<String> = ["starter_wu", "starter_br"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let v1 = LapidarySaveV1 {
        starter_deck_ids: starters.clone(),
        banked_gem_shards: 450,
    };
    let migrated_v1 = migrate_v1_to_v3(&v1);
    assert_eq!(migrated_v1.schema_version, LAPIDARY_SAVE_V3);
    assert_eq!(migrated_v1.starter_deck_ids, starters);
    assert_eq!(migrated_v1.banked_gem_shards, 450);
    assert_eq!(migrated_v1.pending_raid_satchel_shards, 0);
    assert!(!migrated_v1.decklists_visible_default);

    let designs: BTreeSet<String> = ["cut_brilliant"].into_iter().map(str::to_owned).collect();
    let v2 = LapidarySaveV2 {
        starter_deck_ids: starters.clone(),
        banked_gem_shards: 900,
        learned_design_ids: designs.clone(),
        learned_design_mask: 0b0011,
    };
    let mut state = migrate_v2_to_v3(&v2);
    state.pending_raid_satchel_shards = 1_234;
    merge_append_only_designs(&mut state, &["cut_intaglio".to_owned()], 0b0100);

    let (recovered, report) = recover_from_abrupt_exit(&state);
    assert_eq!(recovered.starter_deck_ids, starters);
    assert_eq!(recovered.banked_gem_shards, 900);
    assert_eq!(recovered.pending_raid_satchel_shards, 0);
    assert_eq!(recovered.learned_design_ids.len(), 2);
    assert_eq!(recovered.learned_design_mask, 0b0111);
    assert_eq!(report.recovered_starter_decks, 2);
    assert_eq!(report.recovered_banked_shards, 900);
    assert_eq!(report.dropped_pending_satchel_shards, 1_234);
    assert_eq!(report.recovered_learned_design_count, 2);
    assert_eq!(report.recovered_learned_mask, 0b0111);

    // verify_monotonic_retention blocks starter drop and design drop.
    let mut dropped_starter = recovered.clone();
    dropped_starter.starter_deck_ids.remove("starter_br");
    assert!(matches!(
        verify_monotonic_retention(&recovered, &dropped_starter),
        Err(SaveMigrationError::LearnedDesignShrinkBlocked {
            before: 2,
            after: 1
        })
    ));
    let mut dropped_design = recovered.clone();
    dropped_design.learned_design_mask &= !0b0001;
    assert!(matches!(
        verify_monotonic_retention(&recovered, &dropped_design),
        Err(SaveMigrationError::LearnedDesignShrinkBlocked { .. })
    ));

    // Checksummed JSON envelope round-trips and fails closed on tampering.
    let encoded = save_lapidary_envelope_json(&recovered).expect("encode envelope");
    let decoded = load_and_verify_lapidary_envelope_json(&encoded).expect("decode envelope");
    assert_eq!(decoded, recovered);

    let tampered = encoded.replace("900", "901");
    assert!(matches!(
        load_and_verify_lapidary_envelope_json(&tampered),
        Err(SaveMigrationError::ChecksumMismatch { .. })
    ));
    let wrong_version = encoded.replacen("\"schema_version\": 3", "\"schema_version\": 2", 1);
    assert!(matches!(
        load_and_verify_lapidary_envelope_json(&wrong_version),
        Err(SaveMigrationError::UnsupportedVersion { found: 2 })
    ));
}

#[test]
fn milestone_spoiler_firewall_gates_books_1_4b_and_unlocks_5a() {
    let gated_alias = concat!("Ni", "hilux");
    let bidi_reversed = format!("\u{202E}{}", gated_alias.chars().rev().collect::<String>());
    let repeated = concat!("niii", "hii", "luux");

    for book_index in 0..CAMPAIGN_BOOK_5A_UNLOCK_INDEX {
        for sample in [gated_alias, bidi_reversed.as_str(), repeated] {
            assert!(
                chapter_contains_gated_spoiler(sample, book_index),
                "expected spoiler block at book_index={book_index}"
            );
            let (scrubbed, did_scrub) = scrub_chapter_summary(sample, book_index);
            assert!(did_scrub);
            assert_eq!(scrubbed, CAMPAIGN_SPOILER_MARKER);
        }
        assert!(!chapter_contains_gated_spoiler(
            "Astral Express",
            book_index
        ));
    }

    assert!(!chapter_contains_gated_spoiler(
        gated_alias,
        CAMPAIGN_BOOK_5A_UNLOCK_INDEX
    ));
    let (plain, did_scrub) = scrub_chapter_summary(gated_alias, CAMPAIGN_BOOK_5A_UNLOCK_INDEX);
    assert!(!did_scrub);
    assert_eq!(plain, gated_alias);
}
