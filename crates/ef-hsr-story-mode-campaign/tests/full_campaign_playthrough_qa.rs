//! End-to-end scripted playthrough QA gauntlet for `ef-hsr-story-mode-campaign`.
//!
//! Covers:
//! - Full 6-chapter progression (Herta Space Station -> Jarilo-VI Belobog ->
//!   Xianzhou Luofu -> Penacony -> Amphoreus -> Cosmic Paths), 18/18 nodes.
//! - Chapter and sequential-node lock enforcement (zero skip-ahead exploits).
//! - Multi-phase boss transitions (including Belobog Wildfire phase-2 stem cue),
//!   heal non-retrigger invariant, and victory gating while boss stands.
//! - Defeat and retry recovery without leaking rewards or advancing progress.
//! - First-clear rewards vs replay rewards, `clear_count`, and `best_turns`.
//! - Mid-campaign and full-clear JSON checkpoint/resume, tamper rejection,
//!   and `SaveProfileV1` merge/import round-trips.
//! - Spoiler firewall and clean-room lint across all chapters, nodes, and beats.

use ef_design_workbench::SpoilerPolicy;
use ef_hsr_story_mode_campaign::{
    CAMPAIGN_CLEAR_VALID_MASK, CampaignError, CampaignSaveState, DuelOutcome, PlanetaryChapterId,
    StoryCampaignSession, StoryNodeKind,
};

fn node_id(chapter: PlanetaryChapterId, index: usize) -> String {
    let session = StoryCampaignSession::new("qa-lookup").expect("lookup session");
    session
        .chapters()
        .iter()
        .find(|c| c.chapter_id == chapter)
        .expect("chapter exists")
        .nodes[index]
        .node_id
        .clone()
}

fn play_chapter_to_victory(
    session: &mut StoryCampaignSession,
    chapter: PlanetaryChapterId,
    turns_to_spend: u32,
) -> (u32, usize) {
    let n0 = node_id(chapter, 0);
    let n1 = node_id(chapter, 1);
    let n2 = node_id(chapter, 2);

    // Briefing node
    let beats0 = session.start_node(&n0).expect("start briefing node");
    assert!(!beats0.is_empty(), "briefing node must emit stage beats");
    let sum0 = session
        .complete_current_non_boss_node()
        .expect("complete briefing node");
    assert_eq!(sum0.kind, StoryNodeKind::Briefing);
    assert!(sum0.newly_cleared);

    // Skirmish node
    let beats1 = session.start_node(&n1).expect("start skirmish node");
    assert!(!beats1.is_empty(), "skirmish node must emit stage beats");
    let sum1 = session
        .complete_current_non_boss_node()
        .expect("complete skirmish node");
    assert_eq!(sum1.kind, StoryNodeKind::Skirmish);
    assert!(sum1.newly_cleared);

    // Boss node
    let beats2 = session.start_node(&n2).expect("start boss node");
    assert!(!beats2.is_empty(), "boss node must emit stage beats");

    // Completing a boss node via non-boss API must fail cleanly.
    let err = session
        .complete_current_non_boss_node()
        .expect_err("boss node must reject non-boss completion");
    assert!(matches!(
        err,
        CampaignError::BossNodeRequiresDuelResolution { .. }
    ));

    // Advance requested turns to verify best_turns tracking.
    for _ in 1..turns_to_spend {
        session
            .active_boss_mut()
            .expect("active boss")
            .advance_turn();
    }

    // Cannot claim victory while boss still has HP.
    let standing_err = session
        .resolve_boss_duel(DuelOutcome::Victory)
        .expect_err("victory must fail while boss is standing");
    assert!(matches!(
        standing_err,
        CampaignError::BossStillStanding { .. }
    ));

    // Deal damage in chunks to exercise multi-phase transitions cleanly.
    let max_hp = session
        .active_encounter_view()
        .expect("active boss view")
        .max_hp;
    let chunk = (max_hp / 4).max(1);
    let mut transition_count = 0usize;
    let mut remaining_guard = 0u32;
    while !session.active_encounter_view().expect("boss view").defeated {
        let evts = session.deal_boss_damage(chunk).expect("deal boss damage");
        transition_count += evts.len();
        remaining_guard += 1;
        assert!(remaining_guard < 32, "boss fight must terminate cleanly");
    }

    let summary = session
        .resolve_boss_duel(DuelOutcome::Victory)
        .expect("resolve boss victory");
    assert_eq!(summary.outcome, Some(DuelOutcome::Victory));
    assert_eq!(summary.kind, StoryNodeKind::BossEncounter);
    assert!(summary.newly_cleared);
    assert!(summary.reward_granted.is_some());
    assert_eq!(summary.chapter_unlocked, chapter.next());

    let fragments = summary
        .reward_granted
        .expect("first-clear reward")
        .cosmic_fragments;
    (fragments, transition_count)
}

#[test]
fn full_six_chapter_campaign_playthrough_end_to_end() {
    let mut session = StoryCampaignSession::new("stelle-qa-full").expect("create campaign");
    let expected_order = [
        PlanetaryChapterId::HertaSpaceStation,
        PlanetaryChapterId::JariloBelobog,
        PlanetaryChapterId::XianzhouLuofu,
        PlanetaryChapterId::Penacony,
        PlanetaryChapterId::Amphoreus,
        PlanetaryChapterId::CosmicPaths,
    ];
    assert_eq!(session.chapters().len(), 6);
    assert_eq!(session.save_state().cleared_chapter_count(), 0);
    assert_eq!(session.save_state().cosmic_fragments, 0);

    // Chapter 1 unlocked; Chapters 2..=6 strictly locked.
    assert!(session.is_chapter_unlocked(PlanetaryChapterId::HertaSpaceStation));
    for locked in &expected_order[1..] {
        assert!(!session.is_chapter_unlocked(*locked));
        let target_node = node_id(*locked, 0);
        let err = session
            .start_node(&target_node)
            .expect_err("future chapter must be locked");
        assert!(matches!(err, CampaignError::ChapterLocked { .. }));
    }

    // Cannot skip ahead from briefing directly to boss inside Chapter 1.
    let hss_boss = node_id(PlanetaryChapterId::HertaSpaceStation, 2);
    let err = session
        .start_node(&hss_boss)
        .expect_err("skip-ahead node must be locked");
    assert!(matches!(err, CampaignError::NodeLocked { .. }));

    // Play all 6 chapters sequentially to 100% completion.
    let mut total_fragments = 0u32;
    let mut wildfire_triggered = false;
    for (idx, &chapter) in expected_order.iter().enumerate() {
        let turns = (idx as u32) + 4;
        let (frags, transitions) = play_chapter_to_victory(&mut session, chapter, turns);
        total_fragments = total_fragments.saturating_add(frags);
        assert!(
            transitions >= 1,
            "chapter {chapter:?} must fire at least one boss phase transition"
        );
        if chapter == PlanetaryChapterId::JariloBelobog {
            wildfire_triggered = session.active_music_stem_cue().contains("wildfire");
        }
        assert!(session.save_state().is_chapter_cleared(chapter));
        assert_eq!(
            session.save_state().cleared_chapter_count(),
            (idx + 1) as u32
        );
        assert_eq!(session.save_state().cosmic_fragments, total_fragments);
        assert!(
            session
                .save_state()
                .unlocked_decks
                .contains(chapter.precon_id()),
            "reward precon must unlock for {chapter:?}"
        );

        // Next chapter unlocks immediately after victory.
        if let Some(next_ch) = chapter.next() {
            assert!(session.is_chapter_unlocked(next_ch));
        }

        // Checkpoint & resume mid-campaign after every chapter.
        let json = session
            .save_state()
            .to_json_pretty()
            .expect("serialize save state");
        let parsed = CampaignSaveState::from_json_verified(&json).expect("verify save state");
        let resumed = StoryCampaignSession::with_save_state(parsed).expect("resume session");
        assert_eq!(
            resumed.save_state().campaign_clear_bitset,
            session.save_state().campaign_clear_bitset
        );
        assert_eq!(
            resumed.save_state().cosmic_fragments,
            session.save_state().cosmic_fragments
        );
        assert_eq!(
            resumed.save_state().cleared_node_ids,
            session.save_state().cleared_node_ids
        );
    }

    assert!(
        wildfire_triggered,
        "Belobog chapter boss victory must retain Wildfire phase-2 cue"
    );
    assert_eq!(
        session.save_state().campaign_clear_bitset,
        CAMPAIGN_CLEAR_VALID_MASK
    );
    assert_eq!(session.save_state().cleared_node_ids.len(), 18);
    assert!(session.save_state().unlocked_decks.len() >= 7);
    assert!(session.save_state().unlocked_cosmetics.len() == 6);
    assert!(session.save_state().unlocked_relic_ids.len() >= 6);
}

#[test]
fn defeat_retry_recovery_and_replay_best_turns() {
    let mut session = StoryCampaignSession::new("stelle-qa-retry").expect("create campaign");
    let ch1 = PlanetaryChapterId::HertaSpaceStation;
    let n0 = node_id(ch1, 0);
    let n1 = node_id(ch1, 1);
    let n2 = node_id(ch1, 2);

    // Clear briefing + skirmish.
    session.start_node(&n0).expect("start n0");
    session
        .complete_current_non_boss_node()
        .expect("complete n0");
    session.start_node(&n1).expect("start n1");
    session
        .complete_current_non_boss_node()
        .expect("complete n1");

    // Enter boss, deal partial damage, then suffer Defeat.
    session.start_node(&n2).expect("start boss");
    let _ = session.deal_boss_damage(15).expect("partial damage");
    let defeat = session
        .resolve_boss_duel(DuelOutcome::Defeat)
        .expect("resolve defeat");
    assert_eq!(defeat.outcome, Some(DuelOutcome::Defeat));
    assert!(!defeat.newly_cleared);
    assert!(defeat.reward_granted.is_none());
    assert!(defeat.chapter_unlocked.is_none());
    assert!(!session.save_state().is_chapter_cleared(ch1));
    assert!(!session.is_chapter_unlocked(PlanetaryChapterId::JariloBelobog));
    assert_eq!(session.save_state().cosmic_fragments, 0);

    // Retry boss from full HP and win in 6 turns.
    session.start_node(&n2).expect("retry boss");
    let view = session.active_encounter_view().expect("active boss");
    assert_eq!(view.current_hp, view.max_hp, "retry must reset boss HP");
    for _ in 1..6 {
        session.active_boss_mut().expect("boss").advance_turn();
    }
    let _ = session.deal_boss_damage(view.max_hp).expect("defeat boss");
    let win1 = session
        .resolve_boss_duel(DuelOutcome::Victory)
        .expect("resolve victory");
    assert!(win1.newly_cleared);
    assert!(win1.reward_granted.is_some());
    let frags_after_first = session.save_state().cosmic_fragments;
    assert!(frags_after_first > 0);
    assert_eq!(session.save_state().chapter_best_turns.get("hss"), Some(&6));
    assert_eq!(
        session.save_state().chapter_clear_counts.get("hss"),
        Some(&1)
    );

    // Replay boss and win faster (3 turns): no duplicate fragments, best_turns improves.
    session.replay_chapter(ch1).expect("replay chapter 1");
    for _ in 1..3 {
        session.active_boss_mut().expect("boss").advance_turn();
    }
    let max_hp = session.active_encounter_view().expect("boss").max_hp;
    let _ = session
        .deal_boss_damage(max_hp)
        .expect("defeat replay boss");
    let win2 = session
        .resolve_boss_duel(DuelOutcome::Victory)
        .expect("resolve replay victory");
    assert!(!win2.newly_cleared);
    assert!(win2.reward_granted.is_none());
    assert!(win2.chapter_unlocked.is_none());
    assert_eq!(session.save_state().cosmic_fragments, frags_after_first);
    assert_eq!(session.save_state().chapter_best_turns.get("hss"), Some(&3));
    assert_eq!(
        session.save_state().chapter_clear_counts.get("hss"),
        Some(&2)
    );
}

#[test]
fn boss_heal_never_retriggers_crossed_phase_transitions() {
    let mut session = StoryCampaignSession::new("stelle-qa-heal").expect("create campaign");
    let ch1 = PlanetaryChapterId::HertaSpaceStation;
    session.start_node(&node_id(ch1, 0)).expect("start n0");
    session.complete_current_non_boss_node().expect("done n0");
    session.start_node(&node_id(ch1, 1)).expect("start n1");
    session.complete_current_non_boss_node().expect("done n1");
    session.start_node(&node_id(ch1, 2)).expect("start boss");

    let max_hp = session.active_encounter_view().expect("boss").max_hp;
    let half = max_hp / 2;
    let first_transitions = session.deal_boss_damage(half).expect("cross phase 2");
    assert!(!first_transitions.is_empty());
    let phase_after_hit = session
        .active_encounter_view()
        .expect("boss")
        .active_phase_number;

    // Heal back to full and re-cross the same threshold -> zero duplicate phase triggers.
    session.active_boss_mut().expect("boss").heal(max_hp);
    assert_eq!(
        session.active_encounter_view().expect("boss").current_hp,
        max_hp
    );
    let repeat_transitions = session.deal_boss_damage(half).expect("re-cross threshold");
    assert!(
        repeat_transitions.is_empty(),
        "already-triggered phase transitions must never re-fire after boss heal"
    );
    assert_eq!(
        session
            .active_encounter_view()
            .expect("boss")
            .active_phase_number,
        phase_after_hit
    );
}

#[test]
fn save_tamper_rejection_profile_merge_and_spoiler_hygiene() {
    let mut session = StoryCampaignSession::new("stelle-qa-save").expect("create campaign");
    let (frags, _) =
        play_chapter_to_victory(&mut session, PlanetaryChapterId::HertaSpaceStation, 5);
    assert!(frags > 0);

    let json = session
        .save_state()
        .to_json_pretty()
        .expect("serialize verified save");

    // Tampering with payload must fail checksum verification.
    let tampered = json.replace(
        &format!("\"cosmic_fragments\": {frags}"),
        &format!("\"cosmic_fragments\": {}", frags + 9999),
    );
    assert_ne!(tampered, json);
    let err = CampaignSaveState::from_json_verified(&tampered)
        .expect_err("tampered save must fail checksum");
    assert!(matches!(err, CampaignError::ChecksumMismatch { .. }));

    // Merge into SaveProfileV1 JSON and import back cleanly.
    let baseline_profile = r#"{
        "player_id": "stelle-qa-save",
        "campaign_clear_bitset": 0,
        "unlocked_decks": ["custom-deck"],
        "unlocked_cosmetics": ["badge-founder"],
        "revision": 1,
        "checksum_fnv1a64": 0
    }"#;
    let merged = session
        .save_state()
        .merge_into_save_profile_json(baseline_profile)
        .expect("merge into SaveProfileV1");
    let imported =
        CampaignSaveState::import_from_save_profile_json(&merged).expect("import from profile");
    assert!(imported.is_chapter_cleared(PlanetaryChapterId::HertaSpaceStation));
    assert!(imported.unlocked_decks.contains("custom-deck"));
    assert!(
        imported
            .unlocked_decks
            .contains(PlanetaryChapterId::HertaSpaceStation.precon_id())
    );
    assert!(imported.unlocked_cosmetics.contains("badge-founder"));

    // Strict spoiler firewall and clean-room lint across all 6 chapters.
    let policy = SpoilerPolicy {
        max_allowed_book: 4,
        enforce_clean_room: true,
        custom_blocked_terms: Vec::new(),
    };
    let findings = session.lint_campaign_text(&policy);
    assert!(
        findings.is_empty(),
        "expected zero spoiler/clean-room findings, got: {findings:?}"
    );

    // Determinism digest matches across freshly resumed copy.
    let resumed = StoryCampaignSession::with_save_state(
        CampaignSaveState::from_json_verified(&json).expect("verified save"),
    )
    .expect("resumed");
    assert_eq!(
        session.save_state().checksum_fnv1a64,
        resumed.save_state().checksum_fnv1a64
    );
}
