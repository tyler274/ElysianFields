#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_campaign_meta::{
    CAMPAIGN_BOOK_5A_UNLOCK_INDEX, CAMPAIGN_SPOILER_MARKER, CampaignMilestoneState, CampaignState,
    CrashRecoveryReport, LAPIDARY_SAVE_V2, LAPIDARY_SAVE_V3, LapidarySaveEnvelope, LapidarySaveV1,
    LapidarySaveV2, MAX_REWARD_GRANT_PER_MILESTONE, MilestoneGuardError, MilestoneNode,
    SaveMigrationError, WorldArc, advance_chapter, bounded_reward_grant,
    canonical_campaign_chapters, chapter_contains_gated_spoiler, compute_lapidary_save_checksum64,
    fnv1a_state_checksum, is_chapter_progression_monotone, is_starter_and_design_safe,
    load_and_verify_campaign_json, load_and_verify_lapidary_envelope_json,
    merge_append_only_designs, merge_learned_design_mask, migrate_v1_to_v3, migrate_v2_to_v3,
    recover_from_abrupt_exit, recover_stash_on_crash, save_campaign_json,
    save_lapidary_envelope_json, scrub_chapter_summary, validate_milestone_dag,
    verify_campaign_spoiler_firewall, verify_monotonic_retention,
};

fn str_set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn milestone(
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

fn gated_probe_token() -> String {
    String::from_utf8(vec![110, 105, 104, 105, 108, 117, 120]).expect("valid ascii")
}

#[test]
fn monotone_milestone_dag_self_cycle_diamond_and_reward_saturation() {
    // Self-loop and 3-node indirect cycle fail closed.
    let self_cycle = vec![milestone(
        "self",
        WorldArc::JariloVI,
        1,
        &["self"],
        10,
        "ok",
    )];
    assert!(matches!(
        validate_milestone_dag(&self_cycle, MAX_REWARD_GRANT_PER_MILESTONE),
        Err(MilestoneGuardError::CycleDetected { .. })
    ));

    let tri_cycle = vec![
        milestone("a", WorldArc::HertaSpaceStation, 0, &["c"], 10, "ok"),
        milestone("b", WorldArc::JariloVI, 1, &["a"], 10, "ok"),
        milestone("c", WorldArc::XianzhouLuofu, 2, &["b"], 10, "ok"),
    ];
    assert!(matches!(
        validate_milestone_dag(&tri_cycle, MAX_REWARD_GRANT_PER_MILESTONE),
        Err(MilestoneGuardError::CycleDetected { .. })
    ));

    // Exact reward cap boundary predicate.
    assert_eq!(bounded_reward_grant(500, 500), Some(500));
    assert_eq!(bounded_reward_grant(501, 500), None);
    assert!(is_chapter_progression_monotone(2, 2));
    assert!(is_chapter_progression_monotone(2, 5));
    assert!(!is_chapter_progression_monotone(3, 2));

    // Diamond DAG with same-book steps and saturating cumulative reward accounting.
    let diamond = vec![
        milestone(
            "root",
            WorldArc::HertaSpaceStation,
            0,
            &[],
            u64::MAX,
            "Station launch",
        ),
        milestone(
            "left",
            WorldArc::JariloVI,
            1,
            &["root"],
            50,
            "Overworld gate",
        ),
        milestone(
            "right",
            WorldArc::JariloVI,
            1,
            &["root"],
            75,
            "Underworld clinic",
        ),
        milestone(
            "join",
            WorldArc::XianzhouLuofu,
            2,
            &["left", "right"],
            100,
            "Starskiff pier",
        ),
    ];
    assert_eq!(validate_milestone_dag(&diamond, u64::MAX), Ok(()));

    let mut state = CampaignMilestoneState::new(1, 1);
    assert_eq!(
        state.advance_milestone(&diamond, "missing", u64::MAX),
        Err(MilestoneGuardError::UnknownMilestone {
            milestone_id: "missing".to_owned(),
        })
    );
    assert_eq!(
        state.advance_milestone(&diamond, "root", u64::MAX),
        Ok(u64::MAX)
    );
    assert_eq!(state.advance_milestone(&diamond, "left", u64::MAX), Ok(50));
    assert_eq!(state.total_rewards_granted, u64::MAX);
    assert_eq!(
        state.advance_milestone(&diamond, "join", u64::MAX),
        Err(MilestoneGuardError::PrerequisiteIncomplete {
            milestone_id: "join".to_owned(),
            prereq_id: "right".to_owned(),
        })
    );
    assert_eq!(state.advance_milestone(&diamond, "right", u64::MAX), Ok(75));
    assert_eq!(state.advance_milestone(&diamond, "join", u64::MAX), Ok(100));
    assert_eq!(state.highest_book_index, 2);
    assert_eq!(state.completed_ids.len(), 4);

    // JSON round-trip preserves exact validated state.
    let encoded = serde_json::to_string(&state).unwrap();
    let decoded: CampaignMilestoneState = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, state);
    assert!(encoded.is_ascii());
}

#[test]
fn lapidary_save_migration_mask_retention_and_crash_isolation() {
    // Pure bitset monotonicity invariants.
    assert_eq!(merge_learned_design_mask(0, 0b1010), 0b1010);
    assert_eq!(merge_learned_design_mask(0b1010, 0b1010), 0b1010);
    let combined = merge_learned_design_mask(0b0101_0011, 0b1100_0100);
    assert_eq!(combined & 0b0101_0011, 0b0101_0011);
    assert_eq!(merge_learned_design_mask(u64::MAX, 0), u64::MAX);

    // Pure crash-recovery kernel preserves extreme bounds without loss or overflow.
    assert_eq!(
        recover_stash_on_crash(u32::MAX, u64::MAX, u64::MAX),
        (u32::MAX, u64::MAX, 0)
    );

    let v1 = LapidarySaveV1 {
        starter_deck_ids: str_set(&["starter.astral", "starter.belobog"]),
        banked_gem_shards: u64::MAX,
    };
    let mut from_v1 = migrate_v1_to_v3(&v1);
    assert_eq!(from_v1.schema_version, LAPIDARY_SAVE_V3);
    assert!(!from_v1.decklists_visible_default);
    assert_eq!(from_v1.pending_raid_satchel_shards, 0);
    from_v1.pending_raid_satchel_shards = 4_096;
    merge_append_only_designs(&mut from_v1, &["cut.asscher".to_owned()], 0b0011);

    let (recovered_once, report_once) = recover_from_abrupt_exit(&from_v1);
    assert_eq!(recovered_once.starter_deck_ids, v1.starter_deck_ids);
    assert_eq!(recovered_once.banked_gem_shards, u64::MAX);
    assert_eq!(recovered_once.pending_raid_satchel_shards, 0);
    assert_eq!(report_once.dropped_pending_satchel_shards, 4_096);
    assert_eq!(report_once.recovered_learned_design_count, 1);

    // Re-running crash recovery on recovered state is idempotent.
    let (recovered_twice, report_twice) = recover_from_abrupt_exit(&recovered_once);
    assert_eq!(recovered_twice, recovered_once);
    assert_eq!(report_twice.dropped_pending_satchel_shards, 0);
    assert_eq!(report_twice.digest_u64, report_once.digest_u64);
    assert_eq!(
        compute_lapidary_save_checksum64(&recovered_once),
        report_once.digest_u64
    );

    // Verify monotonic retention rejects shrinking IDs even if mask is preserved,
    // and rejects losing a mask bit even if IDs grow.
    let mut shrunk_ids = recovered_once.clone();
    shrunk_ids.learned_design_ids.clear();
    assert!(matches!(
        verify_monotonic_retention(&recovered_once, &shrunk_ids),
        Err(SaveMigrationError::LearnedDesignShrinkBlocked {
            before: 1,
            after: 0
        })
    ));
    let mut shrunk_mask = recovered_once.clone();
    shrunk_mask
        .learned_design_ids
        .insert("cut.marquise".to_owned());
    shrunk_mask.learned_design_mask = 0b0010;
    assert!(matches!(
        verify_monotonic_retention(&recovered_once, &shrunk_mask),
        Err(SaveMigrationError::LearnedDesignShrinkBlocked { .. })
    ));

    // V2 migration carries forward designs and defaults privacy to hidden.
    let v2 = LapidarySaveV2 {
        starter_deck_ids: str_set(&["starter.penacony"]),
        banked_gem_shards: 777,
        learned_design_ids: str_set(&["cut.emerald", "cut.princess"]),
        learned_design_mask: 0b1100,
    };
    let from_v2 = migrate_v2_to_v3(&v2);
    assert_eq!(from_v2.schema_version, LAPIDARY_SAVE_V3);
    assert_eq!(from_v2.learned_design_ids, v2.learned_design_ids);
    assert_eq!(from_v2.learned_design_mask, 0b1100);
    assert!(!from_v2.decklists_visible_default);

    // Envelope verification rejects inner schema mismatch, privacy flag flip, and bad JSON.
    let json = save_lapidary_envelope_json(&from_v2).unwrap();
    let ok = load_and_verify_lapidary_envelope_json(&json).unwrap();
    assert_eq!(ok, from_v2);

    let mut inner_bad: LapidarySaveEnvelope = serde_json::from_str(&json).unwrap();
    inner_bad.payload.schema_version = LAPIDARY_SAVE_V2;
    let inner_bad_json = serde_json::to_string(&inner_bad).unwrap();
    assert!(matches!(
        load_and_verify_lapidary_envelope_json(&inner_bad_json),
        Err(SaveMigrationError::UnsupportedVersion { .. })
    ));

    let mut privacy_flip: LapidarySaveEnvelope = serde_json::from_str(&json).unwrap();
    privacy_flip.payload.decklists_visible_default = true;
    let privacy_flip_json = serde_json::to_string(&privacy_flip).unwrap();
    assert!(matches!(
        load_and_verify_lapidary_envelope_json(&privacy_flip_json),
        Err(SaveMigrationError::ChecksumMismatch { .. })
    ));

    assert!(matches!(
        load_and_verify_lapidary_envelope_json("{invalid"),
        Err(SaveMigrationError::Serialization(_))
    ));

    let report_json = serde_json::to_string(&report_once).unwrap();
    let report_rt: CrashRecoveryReport = serde_json::from_str(&report_json).unwrap();
    assert_eq!(report_rt, report_once);
    assert!(report_json.is_ascii());
}

#[test]
fn book_1_4b_spoiler_gate_blocks_all_obfuscations_and_unlocks_at_book_5a() {
    let token = gated_probe_token();
    let upper = token.to_ascii_uppercase();
    let leetspeak = "n1h!lux";
    let leetspeak_pipe = "n|h1lux";
    let zwsp = "n\u{200B}i\u{200C}h\u{FEFF}i\u{00AD}l\u{2060}u\u{0301}x";
    let repeated = "nnniiiihhhiilluuuxxx";
    let bidi_isolate = format!("\u{2067}{}", token.chars().rev().collect::<String>());
    let bidi_override = format!("\u{202E}{}", token.chars().rev().collect::<String>());

    for book_index in 0..CAMPAIGN_BOOK_5A_UNLOCK_INDEX {
        for sample in [
            token.as_str(),
            upper.as_str(),
            leetspeak,
            leetspeak_pipe,
            zwsp,
            repeated,
            bidi_isolate.as_str(),
            bidi_override.as_str(),
        ] {
            assert!(
                chapter_contains_gated_spoiler(sample, book_index),
                "expected gated spoiler detection at book_index={book_index}"
            );
            let (scrubbed, hit) = scrub_chapter_summary(sample, book_index);
            assert!(hit);
            assert_eq!(scrubbed, CAMPAIGN_SPOILER_MARKER);
            assert!(scrubbed.is_ascii());
        }
        assert!(!chapter_contains_gated_spoiler(
            "Astral Express departs Belobog",
            book_index
        ));
    }

    for unlocked in [CAMPAIGN_BOOK_5A_UNLOCK_INDEX, 6, u8::MAX] {
        assert!(!chapter_contains_gated_spoiler(&token, unlocked));
        let (passed, hit) = scrub_chapter_summary(&token, unlocked);
        assert!(!hit);
        assert_eq!(passed, token);
    }

    let err_msg = MilestoneGuardError::SpoilerBlocked { book_index: 3 }.to_string();
    assert!(err_msg.is_ascii());
    assert!(!err_msg.to_ascii_lowercase().contains(&token));
}

#[test]
fn starter_deck_immunity_floor_and_canonical_save_determinism() {
    // Clamping rules on initialization.
    let clamped_both = CampaignMilestoneState::new(0, 0);
    assert_eq!(clamped_both.min_starter_floor, 1);
    assert_eq!(clamped_both.starter_deck_count, 1);

    let clamped_starters = CampaignMilestoneState::new(1, 3);
    assert_eq!(clamped_starters.min_starter_floor, 3);
    assert_eq!(clamped_starters.starter_deck_count, 3);

    // Pure safety predicate boundary checks.
    assert!(is_starter_and_design_safe(3, 3, 0b0110, 0b1110));
    assert!(!is_starter_and_design_safe(2, 3, 0b0110, 0b1110));
    assert!(!is_starter_and_design_safe(3, 3, 0b0110, 0b0100));

    // Failed updates must leave state untouched (fail-closed atomicity).
    let mut state = CampaignMilestoneState::new(3, 2);
    state.learn_designs(0b0101);
    let snapshot = state.clone();
    assert_eq!(
        state.enforce_starter_and_design_update(1, 0b1111),
        Err(MilestoneGuardError::StarterFloorViolation {
            required: 2,
            attempted: 1,
        })
    );
    assert_eq!(state, snapshot);
    assert_eq!(
        state.enforce_starter_and_design_update(4, 0b0001),
        Err(MilestoneGuardError::DesignShrinkViolation {
            before: 0b0101,
            after: 0b0001,
        })
    );
    assert_eq!(state, snapshot);

    assert!(state.enforce_starter_and_design_update(4, u64::MAX).is_ok());
    assert_eq!(state.starter_deck_count, 4);
    assert_eq!(state.learned_design_mask, u64::MAX);

    // Canonical chapters are firewall-clean and produce deterministic checksummed saves.
    let chapters = canonical_campaign_chapters();
    assert!(verify_campaign_spoiler_firewall(&chapters).is_ok());

    let mut run_a = CampaignState::default();
    let mut run_b = CampaignState::default();
    for id in [
        "hss-n0-1-awakening",
        "nc1-curio-vault",
        "book-01-everwinter",
    ] {
        advance_chapter(&mut run_a, id).unwrap();
        advance_chapter(&mut run_b, id).unwrap();
    }
    assert_eq!(fnv1a_state_checksum(&run_a), fnv1a_state_checksum(&run_b));
    let json_a = save_campaign_json(&run_a).unwrap();
    let json_b = save_campaign_json(&run_b).unwrap();
    assert_eq!(json_a, json_b);
    assert!(json_a.is_ascii());
    assert_eq!(load_and_verify_campaign_json(&json_a).unwrap(), run_a);
}
