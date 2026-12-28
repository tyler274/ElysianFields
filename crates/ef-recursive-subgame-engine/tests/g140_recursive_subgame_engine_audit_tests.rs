//! G140 audit regression tests for `ef-recursive-subgame-engine`.
//!
//! Covers exact sideboard owner matching (closing JSON substring collision),
//! structural depth invariants on `from_snapshot_json`, and extreme life-loss
//! arithmetic safety.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_recursive_subgame_engine::{
    CardDefId, LossPenalty, ObjectId, PlayerId, RecursiveSubgameEngine, SideboardCard,
    SubgameConfig, SubgameEngineError, apply_life_penalty, compute_life_loss,
};

#[test]
fn register_sideboard_card_rejects_player_id_substring_prefix() {
    let p10 = PlayerId(10);
    let p20 = PlayerId(20);
    let mut libs = BTreeMap::new();
    libs.insert(p10, vec![ObjectId(100)]);
    libs.insert(p20, vec![ObjectId(200)]);

    let mut engine =
        RecursiveSubgameEngine::new_root("prefix-test", vec![p10, p20], 40, BTreeMap::new(), libs)
            .expect("root");
    let _ = engine
        .enter_subgame(SubgameConfig::shahrazad(40, "child"))
        .expect("enter child");
    // Eliminate p10 so p10 is absent from active? Wait - still in active map.
    // Test PlayerId(1) which is a prefix substring of `"player":10` in parent snapshot JSON.
    let err = engine
        .register_sideboard_card(SideboardCard {
            object_id: ObjectId(999),
            card_def: CardDefId::new("sb.spoof"),
            name: "Spoof Card".to_owned(),
            owner: PlayerId(1),
        })
        .expect_err("prefix player id must be rejected");
    assert!(matches!(
        err,
        SubgameEngineError::UnknownPlayer {
            player: PlayerId(1),
            depth: 1
        }
    ));
}

#[test]
fn from_snapshot_json_rejects_tampered_depth_mismatch() {
    let engine = RecursiveSubgameEngine::new_commander_pod_4p("snap-test").expect("root");
    let json = engine.to_snapshot_json().expect("serialize");
    let tampered = json.replacen("\"depth\":0", "\"depth\":99", 1);
    assert_ne!(tampered, json);
    let err = RecursiveSubgameEngine::from_snapshot_json(&tampered)
        .expect_err("depth mismatch must fail closed");
    assert!(matches!(err, SubgameEngineError::InvalidConfig { .. }));
}

#[test]
fn life_penalty_handles_extreme_i32_values_without_overflow() {
    assert_eq!(
        compute_life_loss(i32::MAX, LossPenalty::HalveLifeRoundedUp),
        1_073_741_824
    );
    assert_eq!(
        apply_life_penalty(i32::MAX, LossPenalty::HalveLifeRoundedUp),
        1_073_741_823
    );
    assert_eq!(
        compute_life_loss(i32::MIN, LossPenalty::HalveLifeRoundedUp),
        0
    );
    assert_eq!(
        apply_life_penalty(10, LossPenalty::FixedLifeLoss(i32::MAX)),
        -2_147_483_637
    );
    assert_eq!(
        compute_life_loss(10, LossPenalty::FixedLifeLoss(i32::MIN)),
        0
    );
}
