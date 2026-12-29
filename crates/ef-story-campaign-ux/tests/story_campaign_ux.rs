//! Integration tests for guided HSR story duels, adaptive `GuidanceLevel` coaching,
//! safe undo offers, single-fire Boss Phase 2 transitions, and real `ef-hsr-sets` decks.

use std::collections::BTreeSet;

use ef_campaign_meta::{WorldArc, find_chapter};
use ef_hsr_sets::{all_hsr_card_records, full_catalog};
use ef_match_controller::{LegalActionSnapshot, MatchPhase};
use ef_mtg_deckbuilder::{DeckFormat, validate_deck_legality};
use ef_mtg_rules::{GameAction, ObjectId, PlayerId};
use ef_story_campaign_ux::{
    BossPhaseState, GuidanceLevel, GuidanceState, SafeUndoReason, StoryCampaignError,
    StoryCampaignReport, StoryEncounterSession, canonical_story_encounters, encounter_for_world,
    find_story_card_by_name, run_story_campaign_showcase, story_campaign_catalog,
};

#[test]
fn canonical_encounters_cover_all_five_worlds_and_link_campaign_chapters() {
    let encounters = canonical_story_encounters();
    assert_eq!(encounters.len(), 5);

    let expected_worlds = [
        WorldArc::HertaSpaceStation,
        WorldArc::JariloVI,
        WorldArc::XianzhouLuofu,
        WorldArc::Penacony,
        WorldArc::Amphoreus,
    ];
    let mut seen_ids = BTreeSet::new();
    for (enc, world) in encounters.iter().zip(expected_worlds) {
        assert_eq!(enc.world, world);
        assert!(seen_ids.insert(enc.encounter_id.clone()));
        let chapter = find_chapter(&enc.chapter_id)
            .unwrap_or_else(|| panic!("missing campaign chapter `{}`", enc.chapter_id));
        assert_eq!(chapter.world, world);
        assert_eq!(
            encounter_for_world(world)
                .expect("world lookup")
                .encounter_id,
            enc.encounter_id
        );
    }
}

#[test]
fn all_encounter_decks_and_boss_cards_validate_against_real_hsr_catalog() {
    let catalog = story_campaign_catalog();
    let known_ids: BTreeSet<String> = all_hsr_card_records()
        .into_iter()
        .map(|rec| rec.spec.id.as_str().to_owned())
        .chain(
            full_catalog()
                .into_iter()
                .map(|spec| spec.id.as_str().to_owned()),
        )
        .collect();

    for enc in canonical_story_encounters() {
        assert!(
            known_ids.contains(&enc.boss_card_id),
            "unknown boss_card_id `{}` in {}",
            enc.boss_card_id,
            enc.encounter_id
        );
        for unlock_id in &enc.card_unlocks {
            assert!(
                known_ids.contains(unlock_id),
                "unknown unlock card `{unlock_id}` in {}",
                enc.encounter_id
            );
        }

        let player_report =
            validate_deck_legality(&enc.player_deck, DeckFormat::HsrStoryDuel, &catalog);
        assert!(
            player_report.is_legal,
            "player deck illegal in {}: {:?}",
            enc.encounter_id, player_report.issues
        );
        let boss_report =
            validate_deck_legality(&enc.boss_deck, DeckFormat::HsrStoryDuel, &catalog);
        assert!(
            boss_report.is_legal,
            "boss deck illegal in {}: {:?}",
            enc.encounter_id, boss_report.issues
        );
    }
}

#[test]
fn full_hand_holding_emits_tips_while_expert_off_suppresses_them() {
    let mut full = GuidanceState::new(GuidanceLevel::FullHandHolding);
    let mut expert = GuidanceState::new(GuidanceLevel::ExpertOff);

    assert!(
        full.emit_step_tip(
            "Main 1",
            "Play a land",
            "Drop a land first.",
            "CR 305.2",
            vec![ObjectId(1)]
        )
        .is_some()
    );
    assert!(
        full.emit_step_tip(
            "Combat",
            "Declare attackers",
            "Swing to pressure Phase 2.",
            "CR 508.1",
            vec![ObjectId(2)]
        )
        .is_some()
    );
    assert_eq!(full.tips_shown(), 2);

    assert!(
        expert
            .emit_step_tip(
                "Main 1",
                "Play a land",
                "Drop a land first.",
                "CR 305.2",
                vec![ObjectId(1)]
            )
            .is_none()
    );
    assert_eq!(expert.tips_shown(), 0);

    // Live switching syncs with underlying ef-mtg-tutorial GuidanceDirector.
    full.set_level(GuidanceLevel::ExpertOff);
    assert_eq!(
        full.director().guidance_level(),
        ef_mtg_tutorial::GuidanceLevel::Experienced
    );
    assert!(
        full.emit_step_tip("End", "Pass", "End turn.", "CR 513.1", Vec::new())
            .is_none()
    );
}

#[test]
fn safe_undo_offers_gate_by_guidance_level_and_mistake_reason() {
    let mut full = GuidanceState::new(GuidanceLevel::FullHandHolding);
    let offer = full
        .evaluate_safe_undo(
            SafeUndoReason::WrongManaColorTapped,
            "Tapped Island instead of Mountain.",
            2,
            "Tap Mountain",
        )
        .expect("FullHandHolding must emit SafeUndoOffer");
    assert_eq!(offer.reason, SafeUndoReason::WrongManaColorTapped);
    assert_eq!(offer.snapshot_turn, 2);
    assert_eq!(full.undo_offers_made(), 1);

    let mut minimal = GuidanceState::new(GuidanceLevel::MinimalReminders);
    assert!(
        minimal
            .evaluate_safe_undo(
                SafeUndoReason::WalkedIntoTrap,
                "Attacked into untapped blocker.",
                3,
                "Hold back",
            )
            .is_none()
    );
    // Second consecutive mistake triggers MinimalReminders recovery.
    assert!(
        minimal
            .evaluate_safe_undo(
                SafeUndoReason::WalkedIntoTrap,
                "Repeated unfavorable attack.",
                3,
                "Hold back",
            )
            .is_some()
    );

    // Missed lethal always surfaces under MinimalReminders.
    minimal.clear_step_mistakes();
    assert!(
        minimal
            .evaluate_safe_undo(
                SafeUndoReason::MissedLethalLine,
                "Passed with lethal power on board.",
                4,
                "Attack for lethal",
            )
            .is_some()
    );

    let mut expert = GuidanceState::new(GuidanceLevel::ExpertOff);
    assert!(
        expert
            .evaluate_safe_undo(
                SafeUndoReason::MissedLethalLine,
                "Passed with lethal power on board.",
                4,
                "Attack for lethal",
            )
            .is_none()
    );
    assert_eq!(expert.undo_offers_made(), 0);
}

#[test]
fn highlighted_legal_plays_rank_land_and_spell_above_pass_and_disable_in_expert() {
    let actions = vec![
        LegalActionSnapshot {
            action: GameAction::PassPriority,
            label: "Pass priority".to_owned(),
            cr_rule_ref: "CR 117.4".to_owned(),
        },
        LegalActionSnapshot {
            action: GameAction::PlayLand {
                object_id: ObjectId(10),
            },
            label: "Play Mountain".to_owned(),
            cr_rule_ref: "CR 305.2".to_owned(),
        },
        LegalActionSnapshot {
            action: GameAction::CastSpell {
                object_id: ObjectId(11),
                from_command_zone: false,
                targets: Vec::new(),
            },
            label: "Cast Asta".to_owned(),
            cr_rule_ref: "CR 601.2".to_owned(),
        },
    ];

    let full = GuidanceState::new(GuidanceLevel::FullHandHolding);
    let scored = full.score_legal_plays(&actions);
    assert_eq!(scored.len(), 3);
    assert_eq!(scored[0].action_label, "Play Mountain");
    assert!(scored[0].is_recommended);
    assert_eq!(scored[1].action_label, "Cast Asta");
    assert!(!scored[1].is_recommended);
    assert_eq!(scored[2].action_label, "Pass priority");

    let expert = GuidanceState::new(GuidanceLevel::ExpertOff);
    assert!(expert.score_legal_plays(&actions).is_empty());
}

#[test]
fn boss_phase2_fires_music_vfx_and_stat_shift_once_and_never_twice() {
    let mut session = StoryEncounterSession::start_by_id(
        "hss-act-00-doomsday-beast",
        0xDEAD_BEEF,
        GuidanceLevel::FullHandHolding,
    )
    .expect("HSS encounter should start");

    assert_eq!(session.boss_phase(), BossPhaseState::Phase1);
    assert_eq!(session.boss_effective_power_bonus(), 0);
    assert!(session.evaluate_boss_phase_transition(25, 1).is_none());

    let event = session
        .apply_boss_damage(12)
        .expect("dropping Doomsday Beast to 18 HP must trigger Phase 2");
    assert_eq!(event.music_track_id, "hoyo-dawn-of-disaster");
    assert_eq!(event.vfx_cutin_cue_id, "vfx_hss_doomsday_phase2_cutin");
    assert_eq!(event.power_bonus, 2);
    assert_eq!(event.toughness_bonus, 2);
    assert_eq!(event.trigger_reason, "hp_threshold");
    assert_eq!(session.boss_phase(), BossPhaseState::Phase2Triggered);
    assert_eq!(session.boss_effective_power_bonus(), 2);
    assert_eq!(session.boss_effective_toughness_bonus(), 2);

    // Subsequent damage and turn progression must NEVER fire Phase 2 again.
    assert!(session.apply_boss_damage(10).is_none());
    assert!(session.evaluate_boss_phase_transition(0, 10).is_none());
    assert_eq!(session.phase2_events().len(), 1);
}

#[test]
fn boss_phase2_can_also_trigger_by_turn_threshold() {
    let mut session = StoryEncounterSession::start_by_id(
        "jarilo-act-01-cocolia",
        0x1234_5678,
        GuidanceLevel::ContextualTips,
    )
    .expect("Jarilo encounter should start");

    let event = session
        .evaluate_boss_phase_transition(30, 5)
        .expect("reaching turn 5 must trigger Cocolia Phase 2");
    assert_eq!(event.trigger_reason, "turn_threshold");
    assert_eq!(event.music_track_id, "hoyo-wildfire");
    assert!(session.evaluate_boss_phase_transition(10, 6).is_none());
}

#[test]
fn encounter_enters_active_match_controller_and_rejects_unknown_id() {
    let mut session = StoryEncounterSession::start_by_id(
        "xlu-act-02-phantylia",
        0x4242,
        GuidanceLevel::FullHandHolding,
    )
    .expect("XLU encounter should start");

    session
        .enter_active_game()
        .expect("should enter ActiveGame");
    assert_eq!(session.controller().phase(), MatchPhase::ActiveGame);
    assert!(session.guidance().tips_shown() >= 1);
    let _ = session.highlighted_plays();

    let err = StoryEncounterSession::start_by_id("no-such-boss", 1, GuidanceLevel::ExpertOff)
        .expect_err("unknown encounter id must fail");
    assert_eq!(
        err,
        StoryCampaignError::UnknownEncounter {
            encounter_id: "no-such-boss".to_owned(),
        }
    );
}

#[test]
fn story_campaign_showcase_is_deterministic_spoiler_safe_and_serde_clean() {
    let first = run_story_campaign_showcase();
    let second = run_story_campaign_showcase();
    assert_eq!(first, second);

    assert_eq!(first.encounters_completed, 5);
    assert_eq!(first.boss_phase2_triggers, 5);
    assert!(first.total_xp_awarded >= 2000);
    assert_eq!(first.total_cards_unlocked, 15);
    assert!(first.total_tips_shown > 0);
    assert!(first.total_undo_offers_made > 0);
    for outcome in &first.outcomes {
        assert!(outcome.player_won);
        assert_eq!(outcome.winner, PlayerId(1));
        assert!(outcome.boss_phase2_triggered);
        assert_eq!(outcome.phase2_events.len(), 1);
    }

    let json = serde_json::to_string(&first).expect("serialize campaign report");
    let decoded: StoryCampaignReport =
        serde_json::from_str(&json).expect("deserialize campaign report");
    assert_eq!(decoded, first);

    const FORBIDDEN_TOKEN: &str = concat!("nihi", "lux");
    assert!(
        !json.to_ascii_lowercase().contains(FORBIDDEN_TOKEN),
        "spoiler firewall violation in StoryCampaignReport"
    );
}

#[test]
fn encounters_catalog_and_showcase_are_ascii_only_and_xlu002_lookup_compatible() {
    let catalog = story_campaign_catalog();
    for card in catalog.cards() {
        assert!(card.name.is_ascii(), "card name not ASCII: {:?}", card.name);
        assert!(
            card.type_line.is_ascii(),
            "type_line not ASCII for {}: {:?}",
            card.name,
            card.type_line
        );
        assert!(
            card.oracle_text.is_ascii(),
            "oracle_text not ASCII for {}: {:?}",
            card.name,
            card.oracle_text
        );
    }

    // Both ASCII display name and canonical ef-hsr-sets name must resolve to xlu-002.
    let by_ascii = find_story_card_by_name(&catalog, "Dan Heng | Imbibitor Lunae")
        .expect("ASCII lookup for xlu-002 must succeed");
    let by_canonical = find_story_card_by_name(&catalog, "Dan Heng \u{00B7} Imbibitor Lunae")
        .expect("canonical lookup for xlu-002 must succeed");
    assert_eq!(by_ascii.id.as_str(), "xlu-002");
    assert_eq!(by_canonical.id.as_str(), "xlu-002");

    // Also verify helper works directly against unnormalized raw HSR catalog.
    let raw_catalog = ef_mtg_deckbuilder::CardCatalogSnapshot::from_hsr_catalog();
    let raw_by_ascii = find_story_card_by_name(&raw_catalog, "Dan Heng | Imbibitor Lunae")
        .expect("ASCII lookup against raw HSR catalog must succeed");
    assert_eq!(raw_by_ascii.id.as_str(), "xlu-002");

    let encounters = canonical_story_encounters();
    let encounters_json = serde_json::to_string_pretty(&encounters).expect("serialize encounters");
    assert!(
        encounters_json.is_ascii(),
        "canonical encounters JSON must be ASCII-only"
    );

    let first_json =
        serde_json::to_string_pretty(&run_story_campaign_showcase()).expect("serialize showcase");
    let second_json =
        serde_json::to_string_pretty(&run_story_campaign_showcase()).expect("serialize showcase");
    assert_eq!(first_json, second_json);
    assert!(
        first_json.is_ascii(),
        "StoryCampaignReport JSON must be ASCII-only"
    );
}
