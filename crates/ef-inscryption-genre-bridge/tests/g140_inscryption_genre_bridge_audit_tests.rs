//! Focused audit regression tests for `ef-inscryption-genre-bridge` covering
//! atomic snapshot restore + stale error clearing, dormant `ClinicMinigame`
//! isolation across all live nodes, cross-genre privacy/starter invariants,
//! and pure-ASCII source hygiene.
#![forbid(unsafe_code)]

use ef_inscryption_genre_bridge::{
    CrossGenreCarryoverState, GenreBridgeError, GenreNode, GenreRouter, HandoffMode,
    HandoffPrivacySetting, HandoffRequest,
};

#[test]
fn restore_snapshot_clears_stale_error_and_blocks_tampered_or_dormant_snapshots() {
    let mut router =
        GenreRouter::new("audit-player", 2026_1226, GenreNode::TutorialCoach).expect("router");
    let snap = router.capture_snapshot();
    assert!(snap.verify_digest());

    // Inject a faulted transition to populate last_error and verify atomic rollback.
    let err = router.transition_with_fault(GenreNode::TabletopMtgDuel, "fault_inject");
    assert!(matches!(
        err,
        Err(GenreBridgeError::TransitionInterrupted {
            rolled_back: true,
            ..
        })
    ));
    assert!(router.last_error().is_some());
    assert!(router.last_error().unwrap_or_default().is_ascii());

    // Restoring a valid snapshot clears the stale error and preserves state.
    router.restore_snapshot(&snap).expect("restore");
    assert!(router.last_error().is_none());
    assert_eq!(router.active_node(), GenreNode::TutorialCoach);

    // Tampered snapshot digest fails closed without mutating active_node.
    let mut tampered = snap.clone();
    tampered.active_node = GenreNode::TabletopMtgDuel;
    assert!(matches!(
        router.restore_snapshot(&tampered),
        Err(GenreBridgeError::SnapshotDigestMismatch { .. })
    ));
    assert_eq!(router.active_node(), GenreNode::TutorialCoach);

    // Re-signed dormant snapshot fails closed without mutating active_node.
    let mut dormant_snap = snap;
    dormant_snap.active_node = GenreNode::ClinicMinigame;
    dormant_snap.digest = ef_inscryption_genre_bridge::GenreSnapshot::compute_digest(
        dormant_snap.snapshot_id,
        dormant_snap.active_node,
        &dormant_snap.context,
        dormant_snap.history_len,
    );
    assert!(matches!(
        router.restore_snapshot(&dormant_snap),
        Err(GenreBridgeError::DormantEntrypointBlocked {
            target: GenreNode::ClinicMinigame,
            ..
        })
    ));
    assert_eq!(router.active_node(), GenreNode::TutorialCoach);
}

#[test]
fn handoff_preserves_starters_designs_and_privacy_on_failed_extraction() {
    let mut state = CrossGenreCarryoverState::new(HandoffMode::RoguelikeExtraction, 4, 0b1011, 250);
    state.pending_raid_shards = 90;
    let receipt = state.transition(HandoffRequest {
        target_mode: HandoffMode::LapidaryWorkshop,
        newly_learned_design_mask: 0b0100,
        raid_loot_delta: 40,
        extraction_failed: true,
        explicit_admin_privacy_change: None,
    });
    assert_eq!(receipt.starter_decks_intact, 4);
    assert_eq!(receipt.learned_design_count, 4);
    assert_eq!(receipt.banked_gem_shards, 250);
    assert_eq!(receipt.pending_raid_shards, 0);
    assert_eq!(receipt.privacy, HandoffPrivacySetting::HostValidationOnly);
    assert!(!receipt.privacy.decklists_visible());
}

#[test]
fn inscryption_genre_bridge_source_tree_is_pure_ascii() {
    let sources = [
        (
            "cross_genre_handoff_invariants.rs",
            include_str!("../src/cross_genre_handoff_invariants.rs"),
        ),
        ("error.rs", include_str!("../src/error.rs")),
        ("lib.rs", include_str!("../src/lib.rs")),
        ("report.rs", include_str!("../src/report.rs")),
        ("router.rs", include_str!("../src/router.rs")),
    ];
    for (name, src) in sources {
        assert!(src.is_ascii(), "non-ASCII byte in src/{name}");
    }
}
