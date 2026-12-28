//! Integration tests for Lapidary Extraction quests, Draft/Sealed/4p milestones,
//! weather/thunder spectacle achievements, and cosmetic-only Intaglio mastery tracks.

use ef_quests_mastery_pass::{
    LapidaryDraftProgressionState, LapidaryTrackError, LapidaryTrackEvent,
    MAX_INTAGLIO_MASTERY_LEVEL, apply_xp_monotonic, mastery_level_for_xp,
};

#[test]
fn lapidary_quests_advance_claim_and_fail_closed_on_incomplete_or_duplicate() {
    let mut state = LapidaryDraftProgressionState::default();
    assert_eq!(state.quests.len(), 5);

    // Cannot claim before completing.
    assert!(matches!(
        state.claim_quest_reward("lap-daily-extract-3"),
        Err(LapidaryTrackError::QuestIncomplete { .. })
    ));

    state.apply_event(&LapidaryTrackEvent::ExtractedSecuredLots { count: 2 });
    assert!(matches!(
        state.claim_quest_reward("lap-daily-extract-3"),
        Err(LapidaryTrackError::QuestIncomplete {
            progress: 2,
            target: 3,
            ..
        })
    ));

    state.apply_event(&LapidaryTrackEvent::ExtractedSecuredLots { count: 5 });
    let (xp, tokens) = state
        .claim_quest_reward("lap-daily-extract-3")
        .expect("claim succeeds");
    assert_eq!(xp, 250);
    assert_eq!(tokens, 10);
    assert_eq!(state.mastery_xp_total, 250);
    assert_eq!(state.cosmetic_tokens, 10);

    // Duplicate claim fails closed.
    assert!(matches!(
        state.claim_quest_reward("lap-daily-extract-3"),
        Err(LapidaryTrackError::QuestAlreadyClaimed { .. })
    ));
}

#[test]
fn draft_milestones_and_spectacle_achievements_grant_xp_and_permanent_designs() {
    let mut state = LapidaryDraftProgressionState::default();
    state.apply_event(&LapidaryTrackEvent::CompletedCommanderDraft);
    state.apply_event(&LapidaryTrackEvent::CompletedHsrPlanarCube);
    state.apply_event(&LapidaryTrackEvent::WonFourPlayerPod);
    state.apply_event(&LapidaryTrackEvent::TriggeredLethalThunderFinisher);
    state.apply_event(&LapidaryTrackEvent::WonInSevereRain {
        rain_intensity_bps: 5_000,
    });
    assert!(!state.unlocked_titles.contains("Rainborne"));

    state.apply_event(&LapidaryTrackEvent::WonInSevereRain {
        rain_intensity_bps: 8_200,
    });
    assert!(state.unlocked_titles.contains("Stormbreaker"));
    assert!(state.unlocked_titles.contains("Rainborne"));
    assert!(state.learned_designs.contains("design-signet-draft"));
    assert!(state.learned_designs.contains("design-astral-rosette"));

    let xp_before_dup = state.mastery_xp_total;
    state.apply_event(&LapidaryTrackEvent::TriggeredLethalThunderFinisher);
    state.apply_event(&LapidaryTrackEvent::CompletedCommanderDraft);
    assert_eq!(state.mastery_xp_total, xp_before_dup);
}

#[test]
fn mastery_track_is_strictly_cosmetic_non_p2w_and_digest_is_deterministic() {
    let mut state = LapidaryDraftProgressionState::default();
    assert_eq!(
        state.mastery_tiers.len(),
        usize::from(MAX_INTAGLIO_MASTERY_LEVEL)
    );
    for tier in &state.mastery_tiers {
        assert_eq!(tier.competitive_power_bonus_bps, 0);
        assert!(!tier.gates_starter_deck);
    }

    // Level 5 is locked at 0 XP.
    assert!(matches!(
        state.claim_mastery_tier(5),
        Err(LapidaryTrackError::MasteryLevelLocked { .. })
    ));

    // Unlock level 5+ and verify cosmetic pass gating + permanent design reward.
    state.mastery_xp_total = apply_xp_monotonic(state.mastery_xp_total, 2_500);
    assert!(state.current_mastery_level() >= 5);
    assert!(matches!(
        state.claim_mastery_tier(5),
        Err(LapidaryTrackError::CosmeticPassRequired { level: 5 })
    ));

    state.cosmetic_pass_owned = true;
    let reward = state
        .claim_mastery_tier(5)
        .expect("claim level 5 succeeds")
        .expect("level 5 grants permanent schematic");
    assert!(reward.is_permanent);
    assert!(state.learned_designs.contains("design-front-signet-crest"));

    // Level 20 unlocks the Master Essex Crystal Schematic without requiring paid pass.
    state.mastery_xp_total = 100_000;
    assert_eq!(
        mastery_level_for_xp(state.mastery_xp_total),
        MAX_INTAGLIO_MASTERY_LEVEL
    );
    state.cosmetic_pass_owned = false;
    let master_reward = state
        .claim_mastery_tier(20)
        .expect("free capstone claim succeeds")
        .expect("grants master schematic");
    assert!(master_reward.is_permanent);
    assert!(
        state
            .learned_designs
            .contains("design-essex-crystal-master")
    );

    // Deterministic FNV-1a digest and serde round-trip.
    let d1 = state.deterministic_digest();
    let json = serde_json::to_string(&state).expect("serialize state");
    let decoded: LapidaryDraftProgressionState =
        serde_json::from_str(&json).expect("deserialize state");
    assert_eq!(state, decoded);
    assert_eq!(d1, decoded.deterministic_digest());
    assert_ne!(d1, 0);
}
