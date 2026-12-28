#![forbid(unsafe_code)]
//! Audit QA tests for `ef-inscryption-genre-bridge` cross-genre carryover
//! invariants, starter/design protection, privacy lock, and snapshot integrity.

use ef_inscryption_genre_bridge::{
    CrossGenreCarryoverState, DEFAULT_BRIDGE_SEED, GenreBridgeError, GenreNode, GenreRouter,
    HandoffMode, HandoffPrivacySetting, HandoffRequest, apply_cross_genre_handoff,
    handoff_state_fnv1a,
};

#[test]
fn handoff_preserves_starters_designs_and_hidden_privacy_across_all_modes() {
    let initial = CrossGenreCarryoverState::new(HandoffMode::CommanderPod, 4, 0b1011, 500);
    assert_eq!(initial.privacy, HandoffPrivacySetting::HostValidationOnly);
    assert!(!initial.privacy.decklists_visible());

    let mut state = initial;
    for &target in &HandoffMode::ALL {
        let receipt = state.transition(HandoffRequest {
            target_mode: target,
            newly_learned_design_mask: 0b10000,
            raid_loot_delta: 25,
            extraction_failed: true,
            explicit_admin_privacy_change: None,
        });
        assert_eq!(receipt.starter_decks_intact, 4);
        assert!(receipt.learned_design_count >= 3);
        assert_eq!(receipt.privacy, HandoffPrivacySetting::HostValidationOnly);
        assert_eq!(receipt.digest_hex.len(), 16);
    }

    // Extraction failure forfeits only pending_raid_shards, never banked_gem_shards.
    let mut raid = CrossGenreCarryoverState::new(HandoffMode::RoguelikeExtraction, 2, 0b1, 200);
    raid.pending_raid_shards = 60;
    let failed = apply_cross_genre_handoff(
        raid,
        HandoffRequest {
            target_mode: HandoffMode::LapidaryWorkshop,
            newly_learned_design_mask: 0,
            raid_loot_delta: 15,
            extraction_failed: true,
            explicit_admin_privacy_change: None,
        },
    );
    assert_eq!(failed.banked_gem_shards, 200);
    assert_eq!(failed.pending_raid_shards, 0);
    assert_eq!(failed.starter_decks_intact, 2);
    assert_eq!(handoff_state_fnv1a(failed), handoff_state_fnv1a(failed));
}

#[test]
fn genre_router_blocks_dormant_entrypoints_and_tampered_snapshots() {
    let mut router = GenreRouter::new(
        "audit-player",
        DEFAULT_BRIDGE_SEED,
        GenreNode::TabletopMtgDuel,
    )
    .expect("router");
    let snap = router.capture_snapshot();

    // Tampered snapshot digest must fail closed.
    let mut bad_snap = snap.clone();
    bad_snap.digest ^= 1;
    assert!(matches!(
        router.restore_snapshot(&bad_snap),
        Err(GenreBridgeError::SnapshotDigestMismatch { .. })
    ));

    // Dormant Clinic cartridge remains blocked from direct transitions.
    assert!(matches!(
        router.transition_to(GenreNode::ClinicMinigame),
        Err(GenreBridgeError::DormantEntrypointBlocked { .. })
    ));
    assert!(router.restore_snapshot(&snap).is_ok());
}
