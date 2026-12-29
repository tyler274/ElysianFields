use crate::{
    ClaimOutcome, FRAME_NARRATOR_ID, FRAME_NARRATOR_NAME, GameModeId, ManaColor, MechanicTag,
    OnboardingError, OnboardingProgress, OnboardingStatus, VoiceDistributionProfile,
    default_onboarding_catalog, showcase_arena_onboarding,
};

#[test]
fn catalog_has_five_color_challenges() {
    let catalog = default_onboarding_catalog();
    assert_eq!(catalog.challenges.len(), 5);
    let colors: Vec<ManaColor> = catalog.challenges.iter().map(|c| c.color).collect();
    assert_eq!(colors, ManaColor::ALL.to_vec());
}

#[test]
fn catalog_has_twenty_lessons_and_five_finales() {
    let catalog = default_onboarding_catalog();
    assert_eq!(catalog.lesson_count(), 20);
    assert_eq!(catalog.finale_count(), 5);
    assert_eq!(catalog.total_node_count(), 25);
    for ch in &catalog.challenges {
        assert_eq!(ch.lessons.len(), 5);
        assert_eq!(ch.lessons.iter().filter(|l| !l.is_finale).count(), 4);
        assert_eq!(ch.lessons.iter().filter(|l| l.is_finale).count(), 1);
        assert!(ch.lessons.last().is_some_and(|l| l.is_finale));
    }
}

#[test]
fn catalog_pairs_expected_hsr_mentors() {
    let catalog = default_onboarding_catalog();
    let mentors: Vec<(&str, &str, &str)> = catalog
        .challenges
        .iter()
        .map(|c| {
            (
                c.color.code(),
                c.mentor.name.as_str(),
                c.mentor.path_title.as_str(),
            )
        })
        .collect();
    assert_eq!(
        mentors,
        vec![
            ("W", "Gepard", "Preservation"),
            ("U", "Dan Heng", "The Hunt"),
            ("B", "Kafka", "Nihility"),
            ("R", "Himeko", "Erudition"),
            ("G", "March 7th", "Remembrance / Ramp"),
        ]
    );
}

#[test]
fn all_twenty_mechanic_tags_are_covered() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p.all_mechanics");
    for ch in &catalog.challenges {
        for lesson in &ch.lessons {
            assert!(
                progress
                    .record_lesson_completion(&catalog, &lesson.lesson_id)
                    .is_ok()
            );
        }
    }
    let tags = progress.unlocked_mechanics(&catalog);
    let expected = [
        MechanicTag::Vigilance,
        MechanicTag::Blockers,
        MechanicTag::LifeGain,
        MechanicTag::CombatMath,
        MechanicTag::Instants,
        MechanicTag::StackPriority,
        MechanicTag::CardDraw,
        MechanicTag::SmartAutoPass,
        MechanicTag::Removal,
        MechanicTag::GraveyardValue,
        MechanicTag::LifeAsResource,
        MechanicTag::WardHexproof,
        MechanicTag::Haste,
        MechanicTag::DirectDamage,
        MechanicTag::Tempo,
        MechanicTag::AutoTapperOrdering,
        MechanicTag::ManaRamp,
        MechanicTag::BigCreatures,
        MechanicTag::Trample,
        MechanicTag::LondonMulliganCoach,
    ];
    for tag in expected {
        assert!(tags.contains(&tag), "missing mechanic tag: {tag:?}");
    }
}

#[test]
fn every_lesson_has_hints_and_mistake_recovery() {
    let catalog = default_onboarding_catalog();
    for ch in &catalog.challenges {
        for lesson in &ch.lessons {
            assert!(lesson.coach_hints.len() >= 2);
            assert!(!lesson.mistake_recovery.trigger_code.is_empty());
            assert!(!lesson.mistake_recovery.diagnosis.is_empty());
            assert!(!lesson.mistake_recovery.recovery_step.is_empty());
            assert!(lesson.mistake_recovery.allow_undo);
            assert!(lesson.estimated_seconds > 0);
        }
    }
}

#[test]
fn all_voice_refs_carry_commercial_safe_aha_fallback() {
    let catalog = default_onboarding_catalog();
    for ch in &catalog.challenges {
        assert_eq!(
            ch.mentor.intro_voice.fallback_narrator_name,
            FRAME_NARRATOR_NAME
        );
        assert_eq!(
            ch.mentor.intro_voice.fallback_narrator_id,
            FRAME_NARRATOR_ID
        );
        assert_eq!(
            ch.mentor
                .intro_voice
                .resolved_voice_id(VoiceDistributionProfile::Commercial),
            FRAME_NARRATOR_ID
        );
        assert_eq!(
            ch.mentor
                .intro_voice
                .resolved_voice_name(VoiceDistributionProfile::Commercial),
            FRAME_NARRATOR_NAME
        );
        assert_eq!(
            ch.mentor
                .intro_voice
                .resolved_voice_id(VoiceDistributionProfile::NonCommercial),
            ch.mentor.mentor_id
        );
        for lesson in &ch.lessons {
            assert_eq!(
                lesson.narrator_cue.fallback_narrator_name,
                FRAME_NARRATOR_NAME
            );
            assert_eq!(lesson.narrator_cue.fallback_narrator_id, FRAME_NARRATOR_ID);
            assert!(
                !lesson
                    .narrator_cue
                    .primary_allowed_for(VoiceDistributionProfile::Commercial)
            );
            assert!(
                lesson
                    .narrator_cue
                    .primary_allowed_for(VoiceDistributionProfile::NonCommercial)
            );
        }
    }
}

#[test]
fn spoiler_firewall_blocks_forbidden_v4_name() {
    let catalog = default_onboarding_catalog();
    let json = serde_json::to_string(&catalog)
        .unwrap_or_default()
        .to_lowercase();
    let forbidden = ["ni", "hi", "lux"].concat();
    assert!(
        !json.contains(&forbidden),
        "spoiler firewall violated in catalog"
    );
}

#[test]
fn mana_color_codes_and_labels_match_wubrg() {
    assert_eq!(ManaColor::White.code(), "W");
    assert_eq!(ManaColor::Blue.code(), "U");
    assert_eq!(ManaColor::Black.code(), "B");
    assert_eq!(ManaColor::Red.code(), "R");
    assert_eq!(ManaColor::Green.code(), "G");
    assert_eq!(ManaColor::White.label(), "White");
    assert_eq!(ManaColor::Green.label(), "Green");
}

#[test]
fn fresh_progress_starts_not_started_with_zero_modes() {
    let catalog = default_onboarding_catalog();
    let progress = OnboardingProgress::new("trailblazer.new");
    assert_eq!(progress.status, OnboardingStatus::NotStarted);
    assert_eq!(progress.completion_bps(&catalog), 0);
    assert!(progress.unlocked_modes(&catalog).is_empty());
    assert!(progress.next_recommended_lesson(&catalog).is_some());
}

#[test]
fn completing_single_lesson_transitions_to_in_progress() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p1");
    let first = &catalog.challenges[0].lessons[0].lesson_id;
    let outcome = progress.record_lesson_completion(&catalog, first).unwrap();
    assert!(outcome.newly_completed);
    assert!(!outcome.challenge_completed);
    assert!(outcome.newly_unlocked_modes.is_empty());
    assert_eq!(progress.status, OnboardingStatus::InProgress);
    assert_eq!(progress.completion_bps(&catalog), 400);
}

#[test]
fn repeating_lesson_completion_is_idempotent() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p1");
    let first = &catalog.challenges[0].lessons[0].lesson_id;
    let first_call = progress.record_lesson_completion(&catalog, first).unwrap();
    let second_call = progress.record_lesson_completion(&catalog, first).unwrap();
    assert!(first_call.newly_completed);
    assert!(!second_call.newly_completed);
    assert_eq!(progress.completed_lessons.len(), 1);
}

#[test]
fn unknown_lesson_completion_is_rejected() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p1");
    let err = progress
        .record_lesson_completion(&catalog, "ch.w.does_not_exist")
        .unwrap_err();
    assert_eq!(
        err,
        OnboardingError::UnknownLesson("ch.w.does_not_exist".to_owned())
    );
}

#[test]
fn completing_white_challenge_unlocks_standard_and_starter_deck() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p1");
    let white = catalog.find_challenge("ch.w").unwrap();
    for lesson in &white.lessons {
        let _ = progress
            .record_lesson_completion(&catalog, &lesson.lesson_id)
            .unwrap();
    }
    assert!(progress.completed_challenges.contains("ch.w"));
    assert!(
        progress
            .granted_starter_decks
            .contains(&white.starter_deck_id)
    );
    assert!(progress.is_mode_unlocked(&catalog, GameModeId::StandardQueue));
    assert!(!progress.is_mode_unlocked(&catalog, GameModeId::DeckbuilderAdvanced));
    assert!(!progress.is_mode_unlocked(&catalog, GameModeId::CommanderFourPlayerPod));
}

#[test]
fn completing_two_three_and_five_challenges_unlocks_progressive_modes() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p1");
    let ids = ["ch.w", "ch.u", "ch.b", "ch.r", "ch.g"];
    for (idx, id) in ids.iter().enumerate() {
        let ch = catalog.find_challenge(id).unwrap();
        for lesson in &ch.lessons {
            let _ = progress
                .record_lesson_completion(&catalog, &lesson.lesson_id)
                .unwrap();
        }
        match idx + 1 {
            1 => {
                assert!(progress.is_mode_unlocked(&catalog, GameModeId::StandardQueue));
                assert!(!progress.is_mode_unlocked(&catalog, GameModeId::DeckbuilderAdvanced));
            }
            2 => {
                assert!(progress.is_mode_unlocked(&catalog, GameModeId::DeckbuilderAdvanced));
                assert!(
                    !progress.is_mode_unlocked(&catalog, GameModeId::RoguelikeDivergentUniverse)
                );
            }
            3 => {
                assert!(
                    progress.is_mode_unlocked(&catalog, GameModeId::RoguelikeDivergentUniverse)
                );
                assert!(!progress.is_mode_unlocked(&catalog, GameModeId::CommanderFourPlayerPod));
            }
            5 => {
                assert!(progress.is_mode_unlocked(&catalog, GameModeId::CommanderFourPlayerPod));
                assert_eq!(progress.status, OnboardingStatus::Completed);
                assert_eq!(progress.completion_bps(&catalog), 10_000);
                assert!(progress.next_recommended_lesson(&catalog).is_none());
            }
            _ => {}
        }
    }
}

#[test]
fn veteran_skip_is_zero_ms_grants_all_starters_and_unlocks_modes() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p.vet");
    let granted = progress.skip_tutorial(&catalog);
    assert_eq!(granted, 5);
    assert_eq!(progress.skip_latency_ms, 0);
    assert_eq!(progress.status, OnboardingStatus::SkippedVeteran);
    assert!(progress.is_mode_unlocked(&catalog, GameModeId::StandardQueue));
    assert!(progress.is_mode_unlocked(&catalog, GameModeId::DeckbuilderAdvanced));
    assert!(progress.is_mode_unlocked(&catalog, GameModeId::RoguelikeDivergentUniverse));
    assert!(progress.is_mode_unlocked(&catalog, GameModeId::CommanderFourPlayerPod));
    assert!(progress.next_recommended_lesson(&catalog).is_none());
    assert!(progress.validate(&catalog).is_ok());
}

#[test]
fn reward_claim_is_idempotent_with_zero_double_claim() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p.rewards");
    let lesson = &catalog.challenges[0].lessons[0];
    let _ = progress
        .record_lesson_completion(&catalog, &lesson.lesson_id)
        .unwrap();

    let first = progress.claim_reward(&catalog, &lesson.reward_id).unwrap();
    let xp_after_first = progress.total_mastery_xp_claimed;
    let commons_after_first = progress.total_wildcards_common;

    let second = progress.claim_reward(&catalog, &lesson.reward_id).unwrap();
    assert!(matches!(first, ClaimOutcome::Claimed(_)));
    assert_eq!(second, ClaimOutcome::AlreadyClaimed);
    assert_eq!(progress.total_mastery_xp_claimed, xp_after_first);
    assert_eq!(progress.total_wildcards_common, commons_after_first);
    assert!(xp_after_first > 0);
}

#[test]
fn reward_claim_rejects_unearned_and_unknown_rewards() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p.unearned");
    let first_reward = &catalog.challenges[0].lessons[0].reward_id;
    let err_unearned = progress.claim_reward(&catalog, first_reward).unwrap_err();
    assert_eq!(
        err_unearned,
        OnboardingError::RewardNotEarned(first_reward.clone())
    );

    let err_unknown = progress.claim_reward(&catalog, "rwd.bogus").unwrap_err();
    assert_eq!(
        err_unknown,
        OnboardingError::UnknownReward("rwd.bogus".to_owned())
    );
}

#[test]
fn challenge_completion_reward_grants_mythic_wildcard_on_green() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p.green");
    let green = catalog.find_challenge("ch.g").unwrap();
    for lesson in &green.lessons {
        let _ = progress
            .record_lesson_completion(&catalog, &lesson.lesson_id)
            .unwrap();
        let _ = progress.claim_reward(&catalog, &lesson.reward_id).unwrap();
    }
    let claim = progress
        .claim_reward(&catalog, &green.challenge_reward_id)
        .unwrap();
    assert!(matches!(claim, ClaimOutcome::Claimed(_)));
    assert_eq!(progress.total_wildcards_mythic, 1);
    assert_eq!(progress.total_wildcards_rare, 2);
}

#[test]
fn json_roundtrip_preserves_state_and_digest() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p.roundtrip");
    let white = catalog.find_challenge("ch.w").unwrap();
    for lesson in &white.lessons {
        let _ = progress
            .record_lesson_completion(&catalog, &lesson.lesson_id)
            .unwrap();
        let _ = progress.claim_reward(&catalog, &lesson.reward_id).unwrap();
    }
    let json = progress.to_json().unwrap();
    let restored = OnboardingProgress::from_json(&json, &catalog).unwrap();
    assert_eq!(restored, progress);
    assert_eq!(restored.fnv1a64_digest(), progress.fnv1a64_digest());
    assert_eq!(restored.digest_hex(), progress.digest_hex());
}

#[test]
fn validate_rejects_tampered_unknown_lesson_id() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p.tamper");
    progress.completed_lessons.insert("ch.x.fake".to_owned());
    let err = progress.validate(&catalog).unwrap_err();
    assert_eq!(err, OnboardingError::UnknownLesson("ch.x.fake".to_owned()));
}

#[test]
fn validate_rejects_tampered_unknown_challenge_id() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p.tamper");
    progress.completed_challenges.insert("ch.purple".to_owned());
    let err = progress.validate(&catalog).unwrap_err();
    assert_eq!(
        err,
        OnboardingError::UnknownChallenge("ch.purple".to_owned())
    );
}

#[test]
fn validate_rejects_tampered_unknown_reward_id() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p.tamper");
    progress
        .claimed_rewards
        .insert("rwd.infinite_mythics".to_owned());
    let err = progress.validate(&catalog).unwrap_err();
    assert_eq!(
        err,
        OnboardingError::UnknownReward("rwd.infinite_mythics".to_owned())
    );
}

#[test]
fn validate_rejects_tampered_unknown_starter_deck_id() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p.tamper");
    progress
        .granted_starter_decks
        .insert("deck.cheat".to_owned());
    let err = progress.validate(&catalog).unwrap_err();
    assert_eq!(
        err,
        OnboardingError::UnknownStarterDeck("deck.cheat".to_owned())
    );
}

#[test]
fn validate_rejects_unsupported_schema_and_nonzero_skip_latency() {
    let catalog = default_onboarding_catalog();
    let mut bad_schema = OnboardingProgress::new("p.schema");
    bad_schema.schema_version = 99;
    assert_eq!(
        bad_schema.validate(&catalog).unwrap_err(),
        OnboardingError::UnsupportedSchemaVersion(99)
    );

    let mut bad_skip = OnboardingProgress::new("p.skip");
    let _ = bad_skip.skip_tutorial(&catalog);
    bad_skip.skip_latency_ms = 250;
    assert_eq!(
        bad_skip.validate(&catalog).unwrap_err(),
        OnboardingError::InvalidSkipLatency(250)
    );
}

#[test]
fn from_json_rejects_tampered_payload() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p.json");
    let json = progress.to_json().unwrap();
    let tampered = json.replace(
        "\"completed_lessons\": []",
        "\"completed_lessons\": [\"ch.w.evil\"]",
    );
    assert!(OnboardingProgress::from_json(&tampered, &catalog).is_err());
    progress.player_id = "changed".to_owned();
    assert!(progress.validate(&catalog).is_ok());
}

#[test]
fn fnv1a64_digest_is_deterministic_and_sensitive_to_changes() {
    let catalog = default_onboarding_catalog();
    let mut a = OnboardingProgress::new("p.digest");
    let mut b = OnboardingProgress::new("p.digest");
    assert_eq!(a.fnv1a64_digest(), b.fnv1a64_digest());
    assert_eq!(a.digest_hex().len(), 16);

    let lesson_id = &catalog.challenges[0].lessons[0].lesson_id;
    let _ = a.record_lesson_completion(&catalog, lesson_id).unwrap();
    assert_ne!(a.fnv1a64_digest(), b.fnv1a64_digest());

    let _ = b.record_lesson_completion(&catalog, lesson_id).unwrap();
    assert_eq!(a.fnv1a64_digest(), b.fnv1a64_digest());
}

#[test]
fn next_recommended_lesson_advances_in_wubrg_order() {
    let catalog = default_onboarding_catalog();
    let mut progress = OnboardingProgress::new("p.next");
    let first = progress
        .next_recommended_lesson(&catalog)
        .unwrap()
        .lesson_id
        .clone();
    assert_eq!(first, "ch.w.l1_vigilance");
    let _ = progress.record_lesson_completion(&catalog, &first).unwrap();
    let second = progress
        .next_recommended_lesson(&catalog)
        .unwrap()
        .lesson_id
        .clone();
    assert_eq!(second, "ch.w.l2_blockers");
}

#[test]
fn showcase_arena_onboarding_reports_consistent_metrics() {
    let summary = showcase_arena_onboarding();
    assert_eq!(summary.challenge_count, 5);
    assert_eq!(summary.lesson_count, 20);
    assert_eq!(summary.finale_count, 5);
    assert_eq!(summary.white_blue_completion_bps, 4_000);
    assert_eq!(summary.veteran_starter_decks, 5);
    assert_eq!(summary.veteran_skip_latency_ms, 0);
    assert_eq!(summary.commercial_fallback_voice_id, FRAME_NARRATOR_ID);
    assert_eq!(summary.guided_digest_hex.len(), 16);
    assert_eq!(summary.veteran_digest_hex.len(), 16);
    assert_ne!(summary.guided_digest_hex, summary.veteran_digest_hex);
    assert!(
        summary
            .unlocked_after_two_colors
            .contains(&GameModeId::StandardQueue)
    );
    assert!(
        summary
            .unlocked_after_two_colors
            .contains(&GameModeId::DeckbuilderAdvanced)
    );
    assert!(
        summary
            .veteran_unlocked_modes
            .contains(&GameModeId::CommanderFourPlayerPod)
    );
    assert!(
        summary
            .veteran_unlocked_modes
            .contains(&GameModeId::RoguelikeDivergentUniverse)
    );
}
