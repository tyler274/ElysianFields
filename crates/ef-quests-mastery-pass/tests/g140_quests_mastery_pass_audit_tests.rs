#![forbid(unsafe_code)]
//! Regression tests for zero-target quest claim rejection, out-of-range Intaglio
//! tier guards, zero-target milestone guards, and save JSON size caps.

use ef_quests_mastery_pass::store::MAX_PROGRESSION_SAVE_BYTES;
use ef_quests_mastery_pass::{
    ActiveQuest, ColorIdentity, IntaglioMasteryTier, IntaglioRewardKind,
    LapidaryDraftProgressionState, LapidaryQuest, LapidaryQuestCadence, LapidaryQuestKind,
    LapidaryTrackError, LapidaryTrackEvent, MAX_INTAGLIO_MASTERY_LEVEL, PROFILE_SCHEMA_VERSION,
    ProgressionStore, QuestCadence, QuestKind, QuestState, QuestsMasteryError, RewardBundle,
    SaveEnvelope,
};

#[test]
fn zero_target_quests_are_never_complete_or_claimable() {
    let active = ActiveQuest {
        id: "zero_daily".to_owned(),
        title: "Zero".to_owned(),
        cadence: QuestCadence::Daily,
        kind: QuestKind::CastSpellsOfColor {
            color: ColorIdentity::White,
        },
        progress: 0,
        target: 0,
        reward: RewardBundle::new(500, 500, 5),
        claimed: false,
        assigned_period: 1,
    };
    assert!(!active.is_complete());

    let mut qstate = QuestState::new(1, 1);
    qstate.dailies.push(active);
    let err = qstate
        .claim("zero_daily")
        .expect_err("zero-target quest must fail closed");
    assert!(matches!(err, QuestsMasteryError::QuestIncomplete { .. }));

    let mut lap = LapidaryDraftProgressionState::default();
    lap.quests.push(LapidaryQuest {
        quest_id: "lap-zero".to_owned(),
        cadence: LapidaryQuestCadence::Daily,
        kind: LapidaryQuestKind::FacetGemstones,
        title: "Zero".to_owned(),
        progress: 0,
        target: 0,
        xp_reward: 500,
        cosmetic_tokens: 50,
        claimed: false,
    });
    assert!(!lap.quests.last().expect("pushed quest").is_complete());
    let lap_err = lap
        .claim_quest_reward("lap-zero")
        .expect_err("zero-target lapidary quest must fail closed");
    assert!(matches!(
        lap_err,
        LapidaryTrackError::QuestIncomplete { .. }
    ));
}

#[test]
fn lapidary_rejects_out_of_range_mastery_tiers_and_zero_target_milestones() {
    let mut lap = LapidaryDraftProgressionState::default();
    lap.mastery_tiers.push(IntaglioMasteryTier {
        level: 0,
        reward_label: "Tampered 0".to_owned(),
        reward_kind: IntaglioRewardKind::CosmeticTitle,
        learned_design_id: None,
        requires_cosmetic_pass: false,
        competitive_power_bonus_bps: 0,
        gates_starter_deck: false,
        claimed: false,
    });
    lap.mastery_tiers.push(IntaglioMasteryTier {
        level: MAX_INTAGLIO_MASTERY_LEVEL + 1,
        reward_label: "Tampered 21".to_owned(),
        reward_kind: IntaglioRewardKind::CosmeticTitle,
        learned_design_id: None,
        requires_cosmetic_pass: false,
        competitive_power_bonus_bps: 0,
        gates_starter_deck: false,
        claimed: false,
    });

    assert_eq!(
        lap.claim_mastery_tier(0),
        Err(LapidaryTrackError::InvalidMasteryLevel {
            level: 0,
            max: MAX_INTAGLIO_MASTERY_LEVEL,
        })
    );
    assert_eq!(
        lap.claim_mastery_tier(MAX_INTAGLIO_MASTERY_LEVEL + 1),
        Err(LapidaryTrackError::InvalidMasteryLevel {
            level: MAX_INTAGLIO_MASTERY_LEVEL + 1,
            max: MAX_INTAGLIO_MASTERY_LEVEL,
        })
    );

    lap.milestones[0].target = 0;
    lap.milestones[0].unlocked = false;
    lap.apply_event(&LapidaryTrackEvent::CompletedCommanderDraft);
    assert!(!lap.milestones[0].unlocked);
}

#[test]
fn progression_store_rejects_oversized_save_json_and_envelope() {
    let huge = " ".repeat(MAX_PROGRESSION_SAVE_BYTES + 1);
    assert!(matches!(
        ProgressionStore::from_json(&huge),
        Err(QuestsMasteryError::Serialization(_))
    ));

    let envelope = SaveEnvelope {
        schema_version: PROFILE_SCHEMA_VERSION,
        payload_json: huge,
        digest: 0,
    };
    assert!(matches!(
        ProgressionStore::decode_and_verify_envelope(&envelope),
        Err(QuestsMasteryError::Serialization(_))
    ));
}
