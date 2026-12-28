//! Integration tests for cross-genre handoff invariants connecting CommanderPod,
//! HsrStoryEncounter, RoguelikeExtraction, and LapidaryWorkshop.

use ef_inscryption_genre_bridge::{
    CrossGenreCarryoverState, HandoffMode, HandoffPrivacySetting, HandoffRequest,
};

#[test]
fn handoff_preserves_starters_designs_and_privacy_across_full_loop() {
    let mut state = CrossGenreCarryoverState::new(HandoffMode::CommanderPod, 2, 0b0011, 200);
    assert_eq!(state.privacy, HandoffPrivacySetting::HostValidationOnly);
    assert!(!state.privacy.decklists_visible());

    // CommanderPod -> HsrStoryEncounter
    let r1 = state.transition(HandoffRequest {
        target_mode: HandoffMode::HsrStoryEncounter,
        newly_learned_design_mask: 0b0100,
        ..HandoffRequest::default()
    });
    assert_eq!(r1.starter_decks_intact, 2);
    assert_eq!(r1.learned_design_count, 3);
    assert_eq!(r1.privacy, HandoffPrivacySetting::HostValidationOnly);
    assert_eq!(r1.digest_hex.len(), 16);

    // HsrStoryEncounter -> RoguelikeExtraction (collect pending loot)
    let r2 = state.transition(HandoffRequest {
        target_mode: HandoffMode::RoguelikeExtraction,
        newly_learned_design_mask: 0b1000,
        raid_loot_delta: 75,
        ..HandoffRequest::default()
    });
    assert_eq!(r2.pending_raid_shards, 75);
    assert_eq!(r2.banked_gem_shards, 200);
    assert_eq!(r2.learned_design_count, 4);

    // Failed extraction -> LapidaryWorkshop: forfeits pending loot ONLY.
    let r3 = state.transition(HandoffRequest {
        target_mode: HandoffMode::LapidaryWorkshop,
        extraction_failed: true,
        ..HandoffRequest::default()
    });
    assert_eq!(r3.pending_raid_shards, 0);
    assert_eq!(r3.banked_gem_shards, 200);
    assert_eq!(r3.starter_decks_intact, 2);
    assert_eq!(r3.learned_design_count, 4);
    assert!(!r3.privacy.decklists_visible());

    // Successful extraction banks shards cleanly.
    let _ = state.transition(HandoffRequest {
        target_mode: HandoffMode::RoguelikeExtraction,
        raid_loot_delta: 120,
        ..HandoffRequest::default()
    });
    let r4 = state.transition(HandoffRequest {
        target_mode: HandoffMode::CommanderPod,
        extraction_failed: false,
        ..HandoffRequest::default()
    });
    assert_eq!(r4.pending_raid_shards, 0);
    assert_eq!(r4.banked_gem_shards, 320);
    assert_eq!(r4.starter_decks_intact, 2);
    assert_eq!(r4.learned_design_count, 4);
    assert!(!r4.privacy.decklists_visible());
}

#[test]
fn privacy_changes_only_on_explicit_admin_override_and_digest_is_deterministic() {
    let mut a = CrossGenreCarryoverState::new(HandoffMode::CommanderPod, 1, 0b101, 50);
    let mut b = a;

    let ra = a.transition(HandoffRequest {
        target_mode: HandoffMode::LapidaryWorkshop,
        explicit_admin_privacy_change: Some(HandoffPrivacySetting::RevealCommandersOnly),
        ..HandoffRequest::default()
    });
    let rb = b.transition(HandoffRequest {
        target_mode: HandoffMode::LapidaryWorkshop,
        explicit_admin_privacy_change: Some(HandoffPrivacySetting::RevealCommandersOnly),
        ..HandoffRequest::default()
    });
    assert_eq!(ra.digest_hex, rb.digest_hex);
    assert_eq!(ra.privacy, HandoffPrivacySetting::RevealCommandersOnly);
    assert!(!ra.privacy.decklists_visible());
}
