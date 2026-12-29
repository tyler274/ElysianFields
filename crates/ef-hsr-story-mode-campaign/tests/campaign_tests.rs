use std::collections::BTreeSet;

use ef_design_workbench::{LintSeverity, SpoilerPolicy, fnv1a_64};
use ef_hsr_story_mode_campaign::{
    CAMPAIGN_SAVE_SCHEMA_V1, CampaignError, CampaignSaveState, DialogueSpeaker, DuelOutcome,
    PlanetaryChapterId, StoryCampaignSession, StoryNodeKind, all_planetary_packs,
    catalog::{NARRATOR_VOICE_PROFILE_ID, WILDFIRE_PHASE2_STEM_CUE},
    merge_all_planetary_packs, showcase_hsr_story_campaign, showcase_hsr_story_campaign_json,
    validate_all_planetary_packs,
};
use serde_json::Value;

fn clear_chapter_full(
    session: &mut StoryCampaignSession,
    chapter_id: PlanetaryChapterId,
) -> (Vec<u8>, Vec<String>) {
    let slug = chapter_id.slug();
    let brief_id = format!("node-{slug}-01-briefing");
    let skirmish_id = format!("node-{slug}-02-skirmish");
    let boss_id = format!("node-{slug}-03-boss");

    let brief_beats = session
        .start_node(&brief_id)
        .expect("briefing node should start");
    assert!(
        brief_beats
            .iter()
            .any(|b| b.speaker == DialogueSpeaker::NarratorAha)
    );
    assert!(
        brief_beats
            .iter()
            .any(|b| b.speaker == DialogueSpeaker::Stelle)
    );
    let brief_done = session
        .complete_current_non_boss_node()
        .expect("briefing should complete");
    assert_eq!(brief_done.kind, StoryNodeKind::Briefing);

    let _ = session
        .start_node(&skirmish_id)
        .expect("skirmish node should start");
    let skirmish_done = session
        .complete_current_non_boss_node()
        .expect("skirmish should complete");
    assert_eq!(skirmish_done.kind, StoryNodeKind::Skirmish);

    let _ = session
        .start_node(&boss_id)
        .expect("boss node should start");
    let max_hp = chapter_id.default_boss_max_hp();
    let step = (max_hp / 10).max(1);
    let mut phases_triggered = vec![1_u8];
    let mut stems = vec![session.active_music_stem_cue().to_owned()];

    while session.active_encounter_view().is_some_and(|v| !v.defeated) {
        if let Some(boss) = session.active_boss_mut() {
            boss.advance_turn();
        }
        let events = session
            .deal_boss_damage(step)
            .expect("boss damage should succeed");
        for evt in events {
            phases_triggered.push(evt.to_phase);
            stems.push(evt.new_music_stem_cue);
        }
    }

    let summary = session
        .resolve_boss_duel(DuelOutcome::Victory)
        .expect("boss victory should resolve cleanly");
    assert_eq!(summary.outcome, Some(DuelOutcome::Victory));
    assert!(summary.newly_cleared);
    assert!(summary.reward_granted.is_some());
    assert_eq!(summary.chapter_unlocked, chapter_id.next());

    (phases_triggered, stems)
}

#[test]
fn all_six_planetary_packs_validate_and_merge_cleanly() {
    let packs = all_planetary_packs();
    assert_eq!(packs.len(), 6);

    let merged = merge_all_planetary_packs(&SpoilerPolicy::default())
        .expect("all 6 G58 planetary packs must merge without collisions");
    assert_eq!(merged.pack_ids.len(), 6);
    assert_eq!(merged.cards.len(), 172);
    assert_eq!(merged.precons.len(), 6);
    assert_eq!(merged.encounters.len(), 6);
    assert_eq!(merged.relics.len(), 26);
    assert!(merged.report.is_valid);
}

#[test]
fn validate_merged_packs_reports_zero_blocking_errors() {
    let report = validate_all_planetary_packs(&SpoilerPolicy::default());
    let errors: Vec<_> = report
        .issues
        .iter()
        .filter(|i| i.severity == LintSeverity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "unexpected blocking validation errors: {errors:?}"
    );
    assert!(report.is_valid);
}

#[test]
fn campaign_has_six_chapters_and_eighteen_story_nodes() {
    let session = StoryCampaignSession::new("stelle-01").expect("session init");
    assert_eq!(session.chapters().len(), 6);
    let total_nodes: usize = session.chapters().iter().map(|c| c.nodes.len()).sum();
    assert_eq!(total_nodes, 18);

    let mut unique_ids = BTreeSet::new();
    for ch in session.chapters() {
        assert_eq!(ch.nodes.len(), 3);
        assert_eq!(ch.nodes[0].kind, StoryNodeKind::Briefing);
        assert_eq!(ch.nodes[1].kind, StoryNodeKind::Skirmish);
        assert_eq!(ch.nodes[2].kind, StoryNodeKind::BossEncounter);
        for node in &ch.nodes {
            assert!(
                unique_ids.insert(node.node_id.clone()),
                "duplicate node_id `{}`",
                node.node_id
            );
        }
    }
    assert_eq!(unique_ids.len(), 18);
}

#[test]
fn boss_phase_counts_match_design_spec() {
    let session = StoryCampaignSession::new("stelle-02").expect("session init");
    let expected = [
        (PlanetaryChapterId::HertaSpaceStation, 3usize),
        (PlanetaryChapterId::JariloBelobog, 2usize),
        (PlanetaryChapterId::XianzhouLuofu, 3usize),
        (PlanetaryChapterId::Penacony, 3usize),
        (PlanetaryChapterId::Amphoreus, 3usize),
        (PlanetaryChapterId::CosmicPaths, 3usize),
    ];

    let mut total_phases = 0usize;
    for (chapter_id, count) in expected {
        let ch = session
            .chapters()
            .iter()
            .find(|c| c.chapter_id == chapter_id)
            .expect("chapter present");
        assert_eq!(ch.boss_phases.len(), count);
        total_phases += count;
    }
    assert_eq!(total_phases, 17);
}

#[test]
fn all_six_precons_are_100_card_legal_commanders() {
    let session = StoryCampaignSession::new("stelle-03").expect("session init");
    let reports = &session.merged_design_set().report.precon_reports;
    assert_eq!(reports.len(), 6);
    for precon in reports {
        assert_eq!(precon.total_cards, 100, "{} != 100", precon.precon_id);
        assert!(
            precon.is_legal,
            "{} not legal: {:?} {:?}",
            precon.precon_id, precon.deck_issues, precon.card_issues
        );
    }
}

#[test]
fn initial_chapter_select_locks_chapters_two_through_six() {
    let session = StoryCampaignSession::new("stelle-04").expect("session init");
    let select = session.chapter_select();
    assert_eq!(select.len(), 6);
    assert!(session.is_chapter_unlocked(PlanetaryChapterId::HertaSpaceStation));
    for ch in &PlanetaryChapterId::ALL[1..] {
        assert!(!session.is_chapter_unlocked(*ch));
    }
}

#[test]
fn chapter_one_briefing_contains_stelle_and_aha_narrator_cues() {
    let mut session = StoryCampaignSession::new("stelle-05").expect("session init");
    let beats = session
        .start_node("node-hss-01-briefing")
        .expect("chapter 1 briefing unlocked");
    assert!(beats.len() >= 3);
    let narrator = beats
        .iter()
        .find(|b| b.speaker == DialogueSpeaker::NarratorAha)
        .expect("narrator cue required");
    assert!(
        narrator
            .voice_cue
            .contains("00613a3b-6460-4b4c-81df-13b06418310e")
    );
    let stelle = beats
        .iter()
        .find(|b| b.speaker == DialogueSpeaker::Stelle)
        .expect("Stelle cue required");
    assert_eq!(stelle.speaker_label, "Stelle");
    let late_spoiler = ["ni", "hi", "lux"].concat();
    for beat in &beats {
        assert!(!beat.line.to_ascii_lowercase().contains(&late_spoiler));
        assert!(
            !beat
                .speaker_label
                .to_ascii_lowercase()
                .contains(&late_spoiler)
        );
    }
}

#[test]
fn cannot_skip_ahead_inside_uncleared_chapter() {
    let mut session = StoryCampaignSession::new("stelle-06").expect("session init");
    let err = session
        .start_node("node-hss-02-skirmish")
        .expect_err("must finish briefing first");
    assert!(matches!(err, CampaignError::NodeLocked { .. }));

    let err = session
        .start_node("node-hss-03-boss")
        .expect_err("must finish skirmish first");
    assert!(matches!(err, CampaignError::NodeLocked { .. }));
}

#[test]
fn cannot_enter_locked_chapter() {
    let mut session = StoryCampaignSession::new("stelle-07").expect("session init");
    let err = session
        .start_node("node-blb-01-briefing")
        .expect_err("chapter 2 must be locked before chapter 1 clear");
    assert_eq!(err, CampaignError::ChapterLocked { chapter_number: 2 });
}

#[test]
fn cannot_claim_boss_victory_while_boss_alive() {
    let mut session = StoryCampaignSession::new("stelle-08").expect("session init");
    let _ = session.start_node("node-hss-01-briefing").expect("ok");
    let _ = session.complete_current_non_boss_node().expect("ok");
    let _ = session.start_node("node-hss-02-skirmish").expect("ok");
    let _ = session.complete_current_non_boss_node().expect("ok");
    let _ = session.start_node("node-hss-03-boss").expect("ok");

    let err = session
        .resolve_boss_duel(DuelOutcome::Victory)
        .expect_err("boss still at full HP");
    assert_eq!(err, CampaignError::BossStillStanding { remaining_hp: 40 });
}

#[test]
fn cannot_complete_boss_node_as_non_boss() {
    let mut session = StoryCampaignSession::new("stelle-09").expect("session init");
    let _ = session.start_node("node-hss-01-briefing").expect("ok");
    let _ = session.complete_current_non_boss_node().expect("ok");
    let _ = session.start_node("node-hss-02-skirmish").expect("ok");
    let _ = session.complete_current_non_boss_node().expect("ok");
    let _ = session.start_node("node-hss-03-boss").expect("ok");

    let err = session
        .complete_current_non_boss_node()
        .expect_err("boss node must require duel resolution");
    assert!(matches!(
        err,
        CampaignError::BossNodeRequiresDuelResolution { .. }
    ));
}

#[test]
fn belobog_cocolia_phase2_triggers_wildfire_music_stem_and_dialogue() {
    let mut session = StoryCampaignSession::new("stelle-10").expect("session init");
    let _ = clear_chapter_full(&mut session, PlanetaryChapterId::HertaSpaceStation);

    let _ = session.start_node("node-blb-01-briefing").expect("ok");
    let _ = session.complete_current_non_boss_node().expect("ok");
    let _ = session.start_node("node-blb-02-skirmish").expect("ok");
    let _ = session.complete_current_non_boss_node().expect("ok");
    let _ = session.start_node("node-blb-03-boss").expect("ok");

    let initial_stem = session.active_music_stem_cue().to_owned();
    assert_ne!(initial_stem, WILDFIRE_PHASE2_STEM_CUE);

    // Drop Cocolia from 50 HP to 25 HP (5000 bps -> Wildfire Phase 2!).
    let events = session.deal_boss_damage(25).expect("damage succeeds");
    assert_eq!(events.len(), 1);
    let p2 = &events[0];
    assert_eq!(p2.from_phase, 1);
    assert_eq!(p2.to_phase, 2);
    assert_eq!(p2.new_music_stem_cue, WILDFIRE_PHASE2_STEM_CUE);
    assert_eq!(session.active_music_stem_cue(), WILDFIRE_PHASE2_STEM_CUE);
    assert_eq!(p2.dialogue_beat.speaker, DialogueSpeaker::Stelle);
    assert!(p2.dialogue_beat.line.contains("fate"));

    let boss = session.active_boss_mut().expect("boss active");
    assert!(boss.is_wildfire_cue_active());
    let cues = boss.drain_pending_spell_cues();
    assert_eq!(cues, vec!["spell.blb.boss.phase2".to_owned()]);
}

#[test]
fn multi_phase_burst_damage_fires_all_crossed_phases_in_order() {
    let mut session = StoryCampaignSession::new("stelle-11").expect("session init");
    let _ = session.start_node("node-hss-01-briefing").expect("ok");
    let _ = session.complete_current_non_boss_node().expect("ok");
    let _ = session.start_node("node-hss-02-skirmish").expect("ok");
    let _ = session.complete_current_non_boss_node().expect("ok");
    let _ = session.start_node("node-hss-03-boss").expect("ok");

    let events = session.deal_boss_damage(35).expect("burst damage");
    let phases: Vec<u8> = events.iter().map(|e| e.to_phase).collect();
    assert_eq!(phases, vec![2, 3]);
    assert_eq!(events[0].from_phase, 1);
    assert_eq!(events[1].from_phase, 2);
    assert_eq!(
        session
            .active_encounter_view()
            .expect("view")
            .active_phase_number,
        3
    );
}

#[test]
fn healing_boss_never_untriggers_crossed_phases() {
    let mut session = StoryCampaignSession::new("stelle-12").expect("session init");
    let _ = session.start_node("node-hss-01-briefing").expect("ok");
    let _ = session.complete_current_non_boss_node().expect("ok");
    let _ = session.start_node("node-hss-02-skirmish").expect("ok");
    let _ = session.complete_current_non_boss_node().expect("ok");
    let _ = session.start_node("node-hss-03-boss").expect("ok");

    let first = session.deal_boss_damage(20).expect("enter phase 2");
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].to_phase, 2);

    session.active_boss_mut().expect("boss").heal(15);
    let second = session.deal_boss_damage(15).expect("cross 6000 bps again");
    assert!(
        second.is_empty(),
        "phase 2 must not fire twice after healing"
    );
}

#[test]
fn defeat_does_not_clear_chapter_or_grant_rewards() {
    let mut session = StoryCampaignSession::new("stelle-13").expect("session init");
    let _ = session.start_node("node-hss-01-briefing").expect("ok");
    let _ = session.complete_current_non_boss_node().expect("ok");
    let _ = session.start_node("node-hss-02-skirmish").expect("ok");
    let _ = session.complete_current_non_boss_node().expect("ok");
    let _ = session.start_node("node-hss-03-boss").expect("ok");

    let outcome = session
        .resolve_boss_duel(DuelOutcome::Defeat)
        .expect("defeat resolves cleanly");
    assert_eq!(outcome.outcome, Some(DuelOutcome::Defeat));
    assert!(!outcome.newly_cleared);
    assert!(outcome.reward_granted.is_none());
    assert!(
        !session
            .save_state()
            .is_chapter_cleared(PlanetaryChapterId::HertaSpaceStation)
    );
    assert_eq!(session.save_state().cosmic_fragments, 0);
    assert!(!session.is_chapter_unlocked(PlanetaryChapterId::JariloBelobog));
}

#[test]
fn full_six_chapter_playthrough_triggers_every_boss_phase_and_unlocks_all_rewards() {
    let mut session = StoryCampaignSession::new("stelle-champion").expect("session init");
    let mut all_stems = Vec::new();
    let mut expected_fragments = 0_u32;

    for chapter_id in PlanetaryChapterId::ALL {
        let (phases, stems) = clear_chapter_full(&mut session, chapter_id);
        let expected_phase_count = match chapter_id {
            PlanetaryChapterId::JariloBelobog => 2usize,
            _ => 3usize,
        };
        assert_eq!(
            phases.len(),
            expected_phase_count,
            "chapter {:?} missed a boss phase",
            chapter_id
        );
        expected_fragments += chapter_id.cosmic_fragments_reward();
        all_stems.extend(stems);
    }

    assert!(all_stems.iter().any(|s| s == WILDFIRE_PHASE2_STEM_CUE));
    let save = session.save_state();
    assert_eq!(save.cleared_chapter_count(), 6);
    assert_eq!(save.cleared_node_ids.len(), 18);
    assert_eq!(save.cosmic_fragments, expected_fragments);
    assert_eq!(save.unlocked_card_ids.len(), 18);
    assert_eq!(save.unlocked_relic_ids.len(), 6);
    assert_eq!(save.unlocked_cosmetics.len(), 6);
    // Starter deck + 6 planetary precons.
    assert_eq!(save.unlocked_decks.len(), 7);
    for ch in PlanetaryChapterId::ALL {
        assert!(save.unlocked_decks.contains(ch.precon_id()));
    }
}

#[test]
fn replay_cleared_chapter_updates_clear_count_and_best_turns_without_double_grant() {
    let mut session = StoryCampaignSession::new("stelle-replay").expect("session init");
    let _ = clear_chapter_full(&mut session, PlanetaryChapterId::HertaSpaceStation);
    let fragments_after_first = session.save_state().cosmic_fragments;
    let first_best = session
        .save_state()
        .chapter_best_turns
        .get("hss")
        .copied()
        .expect("best turns recorded");
    assert!(first_best > 1);

    let _ = session
        .replay_chapter(PlanetaryChapterId::HertaSpaceStation)
        .expect("replay boss directly");
    let _ = session.deal_boss_damage(40).expect("one-turn clear");
    let summary = session
        .resolve_boss_duel(DuelOutcome::Victory)
        .expect("replay win");

    assert!(!summary.newly_cleared);
    assert!(summary.reward_granted.is_none());
    assert!(summary.chapter_unlocked.is_none());
    assert_eq!(session.save_state().cosmic_fragments, fragments_after_first);
    assert_eq!(
        session
            .save_state()
            .chapter_clear_counts
            .get("hss")
            .copied(),
        Some(2)
    );
    assert_eq!(
        session.save_state().chapter_best_turns.get("hss").copied(),
        Some(1)
    );
}

#[test]
fn replay_allows_direct_boss_reentry_on_cleared_chapter() {
    let mut session = StoryCampaignSession::new("stelle-direct").expect("session init");
    let _ = clear_chapter_full(&mut session, PlanetaryChapterId::HertaSpaceStation);
    let beats = session
        .replay_chapter(PlanetaryChapterId::HertaSpaceStation)
        .expect("boss reentry works on cleared chapter");
    assert!(!beats.is_empty());
    let view = session.active_encounter_view().expect("boss active");
    assert_eq!(view.current_hp, view.max_hp);
    assert_eq!(view.active_phase_number, 1);
}

#[test]
fn campaign_save_state_json_round_trip_and_checksum_verification() {
    let mut session = StoryCampaignSession::new("stelle-save").expect("session init");
    let _ = clear_chapter_full(&mut session, PlanetaryChapterId::HertaSpaceStation);

    let json = session
        .save_state()
        .to_json_pretty()
        .expect("save serializes");
    let loaded = CampaignSaveState::from_json_verified(&json).expect("save reloads");
    assert_eq!(&loaded, session.save_state());

    let restored = StoryCampaignSession::with_save_state(loaded).expect("session hydrates");
    assert!(restored.is_chapter_unlocked(PlanetaryChapterId::JariloBelobog));
    assert_eq!(restored.save_state().cleared_chapter_count(), 1);
}

#[test]
fn tampered_save_state_fails_checksum_verification() {
    let save = CampaignSaveState::new_default("stelle-tamper").expect("new save");
    let mut raw: Value =
        serde_json::from_str(&save.to_json_pretty().expect("json")).expect("parse");
    raw["cosmic_fragments"] = Value::from(99_999_u32);
    let tampered = serde_json::to_string(&raw).expect("encode");

    let err = CampaignSaveState::from_json_verified(&tampered).expect_err("must reject tamper");
    assert!(matches!(err, CampaignError::ChecksumMismatch { .. }));
}

#[test]
fn save_state_rejects_bad_schema_and_high_clear_bits() {
    let mut bad_schema = CampaignSaveState::new_default("stelle-schema").expect("ok");
    bad_schema.schema_version = CAMPAIGN_SAVE_SCHEMA_V1 + 9;
    let _ = bad_schema.reseal().expect("reseal");
    assert!(matches!(
        bad_schema.verify(),
        Err(CampaignError::InvalidSave(_))
    ));

    let mut bad_bits = CampaignSaveState::new_default("stelle-bits").expect("ok");
    bad_bits.campaign_clear_bitset = 1_u32 << 20;
    let _ = bad_bits.reseal().expect("reseal");
    assert!(matches!(
        bad_bits.verify(),
        Err(CampaignError::InvalidSave(_))
    ));
}

#[test]
fn save_profile_v1_json_merge_and_import_round_trip() {
    let mut session = StoryCampaignSession::new("stelle-profile").expect("session init");
    let _ = clear_chapter_full(&mut session, PlanetaryChapterId::HertaSpaceStation);
    let _ = clear_chapter_full(&mut session, PlanetaryChapterId::JariloBelobog);

    let profile_json = serde_json::json!({
        "schema_version": 1,
        "player_id": "stelle-profile",
        "campaign_clear_bitset": 0,
        "unlocked_decks": ["starter-astral-express"],
        "unlocked_cosmetics": ["cosmetic.express.badge"],
        "revision": 1,
        "checksum_fnv1a64": 0
    })
    .to_string();

    let merged_json = session
        .save_state()
        .merge_into_save_profile_json(&profile_json)
        .expect("merge into SaveProfileV1");
    let mut merged_val: Value = serde_json::from_str(&merged_json).expect("parse merged");
    assert_eq!(merged_val["campaign_clear_bitset"].as_u64(), Some(0b11));
    let saved_sum = merged_val["checksum_fnv1a64"].as_u64().expect("checksum");
    merged_val["checksum_fnv1a64"] = Value::from(0_u64);
    let recomputed = fnv1a_64(&serde_json::to_vec(&merged_val).expect("canonical bytes"));
    assert_eq!(saved_sum, recomputed);

    let imported =
        CampaignSaveState::import_from_save_profile_json(&merged_json).expect("import ok");
    assert!(imported.is_chapter_cleared(PlanetaryChapterId::HertaSpaceStation));
    assert!(imported.is_chapter_cleared(PlanetaryChapterId::JariloBelobog));
    assert!(imported.unlocked_decks.contains("precon-hss-curio-vault"));
    assert!(imported.unlocked_decks.contains("precon-blb-architects"));
    assert!(
        imported
            .unlocked_cosmetics
            .contains("cosmetic.express.badge")
    );
}

#[test]
fn spoiler_firewall_and_clean_room_lint_passes_zero_findings() {
    let session = StoryCampaignSession::new("stelle-lint").expect("session init");
    let findings = session.lint_campaign_text(&SpoilerPolicy::default());
    assert!(
        findings.is_empty(),
        "campaign text must be 100% spoiler-safe and clean-room clean: {findings:?}"
    );
}

#[test]
fn spoiler_firewall_custom_blocked_term_flags_findings() {
    let session = StoryCampaignSession::new("stelle-custom-lint").expect("session init");
    let policy = SpoilerPolicy {
        max_allowed_book: 4,
        custom_blocked_terms: vec!["everwinter".to_owned()],
        enforce_clean_room: true,
    };
    let findings = session.lint_campaign_text(&policy);
    assert!(!findings.is_empty());
    assert!(findings.iter().any(|f| f.code == "custom_spoiler_blocked"));
}

#[test]
fn showcase_and_determinism_digest_are_stable_and_json_serializable() {
    let s1 = showcase_hsr_story_campaign();
    let s2 = showcase_hsr_story_campaign();
    assert_eq!(s1, s2);
    assert_eq!(s1.total_cards, 172);
    assert_eq!(s1.total_precons, 6);
    assert_eq!(s1.total_encounters, 6);
    assert_eq!(s1.total_relics, 26);
    assert_eq!(s1.chapter_count, 6);
    assert_eq!(s1.story_node_count, 18);
    assert_eq!(s1.total_boss_phases, 17);
    assert!(s1.validation_passed);
    assert_eq!(s1.spoiler_findings_count, 0);
    assert_eq!(s1.wildfire_phase2_cue, WILDFIRE_PHASE2_STEM_CUE);

    let json = showcase_hsr_story_campaign_json();
    let parsed: Value = serde_json::from_str(&json).expect("showcase JSON parses");
    assert_eq!(parsed["total_cards"].as_u64(), Some(172));
    assert_eq!(parsed["story_node_count"].as_u64(), Some(18));
}

#[test]
fn campaign_hud_labels_dialogue_and_showcase_are_ascii_safe_with_narrator_fallback() {
    assert_eq!(
        NARRATOR_VOICE_PROFILE_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let session = StoryCampaignSession::new("stelle-ascii-audit").expect("session init");
    let assert_ascii = |label: &str, value: &str| {
        assert!(
            value.is_ascii(),
            "non-ASCII HUD/display glyph found in {label}: {value:?}"
        );
    };

    for entry in session.chapter_select() {
        assert_ascii("chapter_select.title", &entry.title);
        assert_ascii("chapter_select.boss_name", &entry.boss_name);
        assert_ascii("chapter_select.set_code", &entry.set_code);
        assert_ascii("chapter_select.reward_precon_id", &entry.reward_precon_id);
    }

    let mut narrator_beats = 0usize;
    for chapter in session.chapters() {
        assert_ascii("chapter.title", &chapter.title);
        assert_ascii("chapter.boss_name", &chapter.boss_name);
        assert_ascii("chapter.arena_cue_id", &chapter.arena_cue_id);
        for emblem in &chapter.starting_emblems {
            assert_ascii("chapter.starting_emblem", emblem);
        }
        for node in &chapter.nodes {
            assert_ascii("node.title", &node.title);
            assert_ascii("node.objective", &node.objective);
            assert_ascii("node.music_stem_cue", &node.music_stem_cue);
            for beat in &node.briefing_beats {
                assert_ascii("briefing.speaker_label", &beat.speaker_label);
                assert_ascii("briefing.line", &beat.line);
                assert_ascii("briefing.voice_cue", &beat.voice_cue);
                assert!(
                    !beat
                        .speaker_label
                        .to_ascii_lowercase()
                        .contains(concat!("nihi", "lux"))
                        && !beat
                            .line
                            .to_ascii_lowercase()
                            .contains(concat!("nihi", "lux")),
                    "spoiler leak in briefing beat {}",
                    beat.beat_id
                );
                if beat.speaker == DialogueSpeaker::NarratorAha {
                    narrator_beats += 1;
                    assert!(
                        beat.voice_cue
                            .contains("00613a3b-6460-4b4c-81df-13b06418310e")
                    );
                }
            }
        }
        for phase in &chapter.boss_phases {
            assert_ascii("phase.title", &phase.title);
            assert_ascii("phase.active_emblem", &phase.active_emblem);
            assert_ascii("phase.modifier_summary", &phase.modifier_summary);
            assert_ascii(
                "phase.dialogue.speaker_label",
                &phase.dialogue_beat.speaker_label,
            );
            assert_ascii("phase.dialogue.line", &phase.dialogue_beat.line);
            assert_ascii("phase.dialogue.voice_cue", &phase.dialogue_beat.voice_cue);
            assert!(
                !phase
                    .dialogue_beat
                    .speaker_label
                    .to_ascii_lowercase()
                    .contains(concat!("nihi", "lux"))
                    && !phase
                        .dialogue_beat
                        .line
                        .to_ascii_lowercase()
                        .contains(concat!("nihi", "lux")),
                "spoiler leak in boss phase beat {}",
                phase.dialogue_beat.beat_id
            );
            if phase.dialogue_beat.speaker == DialogueSpeaker::NarratorAha {
                narrator_beats += 1;
                assert!(
                    phase
                        .dialogue_beat
                        .voice_cue
                        .contains("00613a3b-6460-4b4c-81df-13b06418310e")
                );
            }
        }
    }
    assert!(narrator_beats > 0, "expected canonical narrator beats");

    // Verify boss fallback emblem (empty boss_phases) is also ASCII-safe.
    let mut fallback_chapter = session.chapters()[0].clone();
    fallback_chapter.boss_phases.clear();
    let fallback_boss = ef_hsr_story_mode_campaign::BossEncounterState::new(&fallback_chapter);
    assert_ascii("boss.fallback_emblem", &fallback_boss.active_emblem);

    let showcase = showcase_hsr_story_campaign();
    assert_ascii("showcase.balance_markdown", &showcase.balance_markdown);
    assert_ascii(
        "showcase.wildfire_phase2_cue",
        &showcase.wildfire_phase2_cue,
    );
    for ch in &showcase.chapter_summaries {
        assert_ascii("showcase.chapter.title", &ch.title);
        assert_ascii("showcase.chapter.boss_name", &ch.boss_name);
    }
    assert_ascii("showcase.json", &showcase_hsr_story_campaign_json());
}

#[test]
fn deterministic_planetary_arc_progression_and_save_replay_matches() {
    let run_arc = |player_id: &str| {
        let mut session = StoryCampaignSession::new(player_id).expect("session init");
        let mut phase_traces = Vec::new();
        for chapter in PlanetaryChapterId::ALL {
            let (phases, stems) = clear_chapter_full(&mut session, chapter);
            phase_traces.push((chapter, phases, stems));
        }
        // Deterministic defeat/retry on Chapter 2 boss must not regress clear state.
        let ch2_boss = "node-blb-03-boss";
        let _ = session.start_node(ch2_boss).expect("replay ch2 boss");
        let _ = session.deal_boss_damage(10).expect("chip damage");
        let defeat = session
            .resolve_boss_duel(DuelOutcome::Defeat)
            .expect("defeat resolves");
        assert_eq!(defeat.outcome, Some(DuelOutcome::Defeat));

        let saved_json = session
            .save_state()
            .to_json_pretty()
            .expect("export save json");
        let loaded = CampaignSaveState::from_json_verified(&saved_json).expect("verify save");
        let restored = StoryCampaignSession::with_save_state(loaded).expect("restore save");
        assert_eq!(restored.save_state(), session.save_state());
        assert_eq!(restored.chapter_select(), session.chapter_select());
        (
            session.determinism_digest(),
            phase_traces,
            restored.chapter_select(),
        )
    };

    let (digest_a, traces_a, select_a) = run_arc("stelle-replay-check");
    let (digest_b, traces_b, select_b) = run_arc("stelle-replay-check");
    assert_eq!(digest_a, digest_b);
    assert_eq!(traces_a, traces_b);
    assert_eq!(select_a, select_b);
}
