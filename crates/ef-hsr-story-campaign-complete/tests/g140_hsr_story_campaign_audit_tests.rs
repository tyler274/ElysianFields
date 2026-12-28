//! Focused audit and regression tests for `ef-hsr-story-campaign-complete`.

#![forbid(unsafe_code)]

use ef_hsr_story_campaign_complete::{
    CampaignCompleteError, CampaignProgressionState, build_campaign_catalog,
};

#[test]
fn inspect_volume_replay_count_saturates_without_overflow() {
    let catalog = build_campaign_catalog().expect("campaign catalog");
    let mut state = CampaignProgressionState::new_book_one(&catalog).expect("init book 1");
    state
        .replay_counts
        .insert("book-01-act-01".to_owned(), u32::MAX - 2);
    state.replay_counts.insert("book-01-act-02".to_owned(), 10);

    let report = state
        .inspect_volume(&catalog, "book-01")
        .expect("book-01 visible");
    assert_eq!(report.replay_count, u32::MAX);
}

#[test]
fn complete_act_rejects_tainted_downstream_volume_atomically() {
    let mut catalog = build_campaign_catalog().expect("campaign catalog");
    let mut state = CampaignProgressionState::new_book_one(&catalog).expect("init book 1");

    for act_num in 1..=4 {
        let _ = state
            .complete_act(&catalog, &format!("book-01-act-{act_num:02}"))
            .expect("clear prior act");
    }

    // Taint downstream Book 2 synopsis with the restricted Book 1-4B alias.
    let probe = concat!("ni", "hilux");
    let book2 = catalog
        .volumes
        .iter_mut()
        .find(|v| v.volume_id == "book-02")
        .expect("book-02 present");
    book2.synopsis = format!("Leaked alias: {probe}");

    let err = state
        .complete_act(&catalog, "book-01-act-05")
        .expect_err("must fail closed before unlocking tainted book-02");
    assert!(matches!(
        err,
        CampaignCompleteError::SpoilerAliasLeak { ref volume_id, .. } if volume_id == "book-02"
    ));
    // Verify state remained completely untouched.
    assert!(!state.completed_acts.contains("book-01-act-05"));
    assert!(!state.defeated_bosses.contains("book-01-act-05"));
    assert!(!state.completed_volumes.contains("book-01"));
    assert!(!state.unlocked_volumes.contains("book-02"));
    assert_eq!(state.max_unlocked_book, 1);
    assert_eq!(state.total_xp_awarded, 0);
}

#[test]
fn reset_to_book_one_clears_progress_and_is_atomic_on_spoiler_error() {
    let mut catalog = build_campaign_catalog().expect("campaign catalog");
    let mut state =
        CampaignProgressionState::complete_all_acts_deterministically(&catalog).expect("full run");
    let _ = state
        .replay_act(&catalog, "book-01-act-05")
        .expect("replay");
    assert_eq!(state.max_unlocked_book, 5);
    assert!(state.total_xp_awarded > 0);
    assert_eq!(state.total_replays, 1);

    state
        .reset_to_book_one(&catalog)
        .expect("clean reset to book 1");
    assert_eq!(state.max_unlocked_book, 1);
    assert!(state.completed_acts.is_empty());
    assert!(state.defeated_bosses.is_empty());
    assert!(state.completed_volumes.is_empty());
    assert!(state.replay_counts.is_empty());
    assert_eq!(state.total_xp_awarded, 0);
    assert_eq!(state.total_replays, 0);
    assert_eq!(state.unlocked_volumes.len(), 1);
    assert!(state.unlocked_volumes.contains("book-01"));

    // Resetting against a tainted Book 1 leaves existing state unmodified.
    let mut advanced = CampaignProgressionState::new_book_one(&catalog).expect("init");
    let _ = advanced
        .complete_act(&catalog, "book-01-act-01")
        .expect("clear act 1");
    let probe = concat!("ni", "hilux");
    catalog.volumes[0].synopsis = format!("Bad {probe}");
    assert!(matches!(
        advanced.reset_to_book_one(&catalog),
        Err(CampaignCompleteError::SpoilerAliasLeak { .. })
    ));
    assert!(advanced.completed_acts.contains("book-01-act-01"));
}

#[test]
fn catalog_and_titles_remain_strictly_pure_ascii() {
    let catalog = build_campaign_catalog().expect("campaign catalog");
    for vol in &catalog.volumes {
        assert!(vol.volume_id.is_ascii());
        assert!(vol.title.is_ascii());
        assert!(vol.synopsis.is_ascii());
        assert!(vol.boss_name.is_ascii());
        for act in &vol.acts {
            assert!(act.act_id.is_ascii());
            assert!(act.title.is_ascii());
            if let Some(boss) = &act.boss_name {
                assert!(boss.is_ascii());
            }
        }
    }
}
