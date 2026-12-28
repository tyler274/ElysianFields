//! Integration QA tests for `ef-hsr-story-campaign-complete` covering the
//! 23-volume campaign DAG, 51-act progression and unlock bounds, 416-card
//! unique linkage, Stelle canon/voice manifest parity, spoiler firewall
//! enforcement, and deterministic showcase digests.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_hsr_story_campaign_complete::{
    ACTS_PER_MAIN_BOOK, ACTS_PER_NOVELLA, BASE_HSR_CARD_COUNT, CampaignCompleteError,
    CampaignProgressionState, EXPANSION_CARD_COUNT, MAIN_BOOK_COUNT, NOVELLA_COUNT,
    STAGE_ATMOSPHERE_KANI_HARNESS_COUNT, StoryCampaignCompleteReport, TOTAL_PLANAR_CARDS,
    TOTAL_STAGE_PLAY_ACTS, VolumeKind, build_campaign_catalog, check_volume_metadata_spoiler_safe,
    probe_unbacked_commercial_block, report_is_fail_closed_blocked,
    run_story_campaign_complete_showcase,
};
use ef_voice_cast_bridge::OfflineVoiceManifest;

#[test]
fn campaign_dag_volumes_acts_and_unique_card_linkage() {
    const {
        assert!(MAIN_BOOK_COUNT == 7);
        assert!(NOVELLA_COUNT == 16);
        assert!(ACTS_PER_MAIN_BOOK == 5);
        assert!(ACTS_PER_NOVELLA == 1);
        assert!(TOTAL_STAGE_PLAY_ACTS == 51);
        assert!(BASE_HSR_CARD_COUNT == 356);
        assert!(EXPANSION_CARD_COUNT == 60);
        assert!(TOTAL_PLANAR_CARDS == 416);
        assert!(STAGE_ATMOSPHERE_KANI_HARNESS_COUNT == 2);
    }

    let catalog = build_campaign_catalog().expect("campaign catalog");
    assert_eq!(catalog.volumes.len(), MAIN_BOOK_COUNT + NOVELLA_COUNT);
    assert_eq!(catalog.total_act_count, TOTAL_STAGE_PLAY_ACTS);
    assert_eq!(catalog.total_card_count, TOTAL_PLANAR_CARDS);

    let volume_ids: BTreeSet<&str> = catalog
        .volumes
        .iter()
        .map(|v| v.volume_id.as_str())
        .collect();
    assert_eq!(volume_ids.len(), catalog.volumes.len());

    let mut seen_acts = BTreeSet::new();
    for vol in &catalog.volumes {
        match vol.kind {
            VolumeKind::MainBook => assert_eq!(vol.acts.len(), ACTS_PER_MAIN_BOOK),
            VolumeKind::Novella => assert_eq!(vol.acts.len(), ACTS_PER_NOVELLA),
        }
        for prereq in &vol.prerequisite_volumes {
            assert_ne!(prereq, &vol.volume_id, "self-loop in DAG");
            assert!(
                volume_ids.contains(prereq.as_str()),
                "dangling prerequisite {prereq} in {}",
                vol.volume_id
            );
        }
        for act in &vol.acts {
            assert!(seen_acts.insert(act.act_id.as_str()), "duplicate act_id");
        }
    }
    assert_eq!(seen_acts.len(), TOTAL_STAGE_PLAY_ACTS);

    let card_ids: BTreeSet<&str> = catalog.cards.iter().map(|c| c.card_id.as_str()).collect();
    assert_eq!(card_ids.len(), TOTAL_PLANAR_CARDS);
}

#[test]
fn progression_unlock_bounds_stelle_canon_and_spoiler_firewall() {
    let manifest = OfflineVoiceManifest::canonical();
    assert!(
        manifest.get("stelle").is_some(),
        "canonical protagonist Stelle must exist in voice manifest"
    );

    let catalog = build_campaign_catalog().expect("campaign catalog");
    let mut state = CampaignProgressionState::new_book_one(&catalog).expect("init book 1");
    assert_eq!(state.max_unlocked_book, 1);

    assert!(matches!(
        state.inspect_volume(&catalog, "book-02"),
        Err(CampaignCompleteError::SpoilerVolumeLocked { .. })
    ));
    assert!(matches!(
        state.complete_act(&catalog, "book-01-act-05"),
        Err(CampaignCompleteError::BossGateLocked { .. })
    ));

    for act_num in 1..=5 {
        let _ = state
            .complete_act(&catalog, &format!("book-01-act-{act_num:02}"))
            .expect("clear book 1 act");
    }
    assert_eq!(state.max_unlocked_book, 2);
    let xp_once = state.total_xp_awarded;
    let _ = state
        .replay_act(&catalog, "book-01-act-05")
        .expect("replay finale");
    assert_eq!(state.total_xp_awarded, xp_once);

    let probe = concat!("ni", "hi", "lux");
    for vol in &catalog.volumes {
        if vol.book_ordinal <= 4 {
            assert!(check_volume_metadata_spoiler_safe(vol, &[]).is_ok());
            let mut tainted = vol.clone();
            tainted.synopsis = format!("Echo of {probe}");
            assert!(matches!(
                check_volume_metadata_spoiler_safe(&tainted, &[]),
                Err(CampaignCompleteError::SpoilerAliasLeak { .. })
            ));
        }
    }

    let blocked_probe = probe_unbacked_commercial_block();
    assert!(report_is_fail_closed_blocked(&blocked_probe));
}

#[test]
fn complete_campaign_showcase_determinism_and_json_roundtrip() {
    let a = run_story_campaign_complete_showcase();
    let b = run_story_campaign_complete_showcase();
    assert_eq!(a, b);
    assert_eq!(a.acts_completed, TOTAL_STAGE_PLAY_ACTS);
    assert_eq!(a.volumes_completed, MAIN_BOOK_COUNT + NOVELLA_COUNT);
    assert_eq!(a.bosses_defeated, MAIN_BOOK_COUNT + NOVELLA_COUNT);
    assert_eq!(a.total_card_count, TOTAL_PLANAR_CARDS);
    assert!(a.commercial_gate_passed);
    assert!(a.unbacked_clone_blocked_fail_closed);
    assert!(a.all_boss_skip_modes_zero_ms);
    assert!(a.theater_player_baseline_ok);
    assert!(a.all_boss_phase_two_music_wired);

    let json = serde_json::to_string_pretty(&a).expect("serialize report");
    assert!(json.is_ascii());
    let decoded: StoryCampaignCompleteReport =
        serde_json::from_str(&json).expect("deserialize report");
    assert_eq!(decoded.campaign_digest, a.campaign_digest);
    assert_eq!(decoded.total_xp_awarded, a.total_xp_awarded);
}
