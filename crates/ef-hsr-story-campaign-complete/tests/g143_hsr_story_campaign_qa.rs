#![forbid(unsafe_code)]

use ef_hsr_story_campaign_complete::{
    CampaignCompleteError, CampaignProgressionState, LATE_V4_FORBIDDEN_ALIAS_HASH,
    build_campaign_catalog, check_volume_metadata_spoiler_safe, contains_forbidden_token_hash,
    fnv1a_lower_str,
};

#[test]
fn g143_campaign_catalog_spoiler_firewall_and_hash_parity() {
    let gated = concat!("Nihi", "lux");
    assert_eq!(fnv1a_lower_str(gated), LATE_V4_FORBIDDEN_ALIAS_HASH);
    assert!(contains_forbidden_token_hash(
        gated,
        &[LATE_V4_FORBIDDEN_ALIAS_HASH]
    ));
    assert!(!contains_forbidden_token_hash(
        "Belobog Archive",
        &[LATE_V4_FORBIDDEN_ALIAS_HASH]
    ));

    let catalog = build_campaign_catalog().expect("catalog builds");
    let early_vols: Vec<_> = catalog
        .volumes
        .iter()
        .filter(|v| v.is_early_spoiler_firewalled())
        .collect();
    assert!(!early_vols.is_empty());
    for vol in early_vols {
        assert!(check_volume_metadata_spoiler_safe(vol, &[]).is_ok());
        assert!(vol.title.is_ascii());
        assert!(vol.boss_name.is_ascii());
    }

    // Mutating an early volume synopsis to leak the gated alias must fail closed.
    let mut poisoned = catalog.volumes[0].clone();
    assert!(poisoned.is_early_spoiler_firewalled());
    poisoned.synopsis = format!("Hidden echo of {gated}");
    assert!(matches!(
        check_volume_metadata_spoiler_safe(&poisoned, &[]),
        Err(CampaignCompleteError::SpoilerAliasLeak { .. })
    ));
}

#[test]
fn g143_campaign_progression_book_one_locks_future_and_resets() {
    let catalog = build_campaign_catalog().expect("catalog builds");
    let mut state = CampaignProgressionState::new_book_one(&catalog).expect("book 1 state");
    assert_eq!(state.max_unlocked_book, 1);
    assert!(state.inspect_volume(&catalog, "book-01").is_ok());
    assert!(matches!(
        state.inspect_volume(&catalog, "book-02"),
        Err(CampaignCompleteError::SpoilerVolumeLocked { .. })
    ));
    assert!(matches!(
        state.inspect_volume(&catalog, "book-05a"),
        Err(CampaignCompleteError::SpoilerVolumeLocked { .. })
    ));
    assert!(matches!(
        state.inspect_volume(&catalog, "not-a-volume"),
        Err(CampaignCompleteError::UnknownVolume { .. })
    ));

    state.reset_to_book_one(&catalog).expect("reset ok");
    assert_eq!(state.max_unlocked_book, 1);
    assert_eq!(state.total_xp_awarded, 0);
}
