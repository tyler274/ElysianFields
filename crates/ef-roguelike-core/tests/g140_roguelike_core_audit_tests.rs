//! Audit regression tests for ef-roguelike-core.

#![forbid(unsafe_code)]

use ef_mtg_rules::PlayerId;
use ef_roguelike_core::{
    BoundedRelicInventory, DayNightPhase, ExpeditionMode, HsrPath, MAX_THRESHOLD_PROTOCOL,
    MapVoteTally, NodeId, PlaneIndex, PlaneMap, RoguelikeError, RoguelikeRunState, RunHpState,
    ThresholdProtocol,
};

fn decode_gated_token() -> String {
    const MASKED: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
    let bytes: Vec<u8> = MASKED.iter().map(|b| b ^ 0x5a).collect();
    String::from_utf8(bytes).expect("valid ascii token")
}

fn sample_solo_state() -> RoguelikeRunState {
    RoguelikeRunState::new(
        0xA11D_0512,
        ExpeditionMode::solo(PlayerId(1)),
        ThresholdProtocol::new(2).expect("valid protocol"),
        100,
        Vec::new(),
    )
    .expect("valid state")
}

#[test]
fn plane_map_handles_tampered_planes_and_indices_without_panicking() {
    let empty_map: PlaneMap =
        serde_json::from_str(r#"{"seed":42,"planes":[]}"#).expect("deserialize empty map");
    let plane1 = PlaneIndex::new(1).expect("valid plane 1");
    assert!(empty_map.plane_nodes(plane1).is_empty());
    assert!(empty_map.entry_node(plane1).is_none());
    assert!(empty_map.boss_node(plane1).is_none());

    let zero_plane: PlaneIndex = serde_json::from_str("0").expect("deserialize tampered index 0");
    let high_plane: PlaneIndex = serde_json::from_str("4").expect("deserialize tampered index 4");
    assert_eq!(zero_plane.as_zero_based(), 0);
    assert!(empty_map.plane_nodes(zero_plane).is_empty());
    assert!(empty_map.entry_node(zero_plane).is_none());
    assert!(empty_map.boss_node(zero_plane).is_none());
    assert!(empty_map.plane_nodes(high_plane).is_empty());
    assert!(empty_map.entry_node(high_plane).is_none());
    assert!(empty_map.boss_node(high_plane).is_none());

    let state = sample_solo_state();
    assert!(state.map.plane_nodes(zero_plane).is_empty());
    assert!(state.map.entry_node(zero_plane).is_none());
    assert!(state.map.boss_node(zero_plane).is_none());
    assert!(state.map.plane_nodes(high_plane).is_empty());
    assert!(state.map.entry_node(high_plane).is_none());
    assert!(state.map.boss_node(high_plane).is_none());
}

#[test]
fn snapshot_validation_accepts_valid_and_rejects_tampered_states() {
    let valid_state = sample_solo_state();
    let valid_json = valid_state
        .to_snapshot_json()
        .expect("serialize valid state");
    let restored = RoguelikeRunState::from_snapshot_json(&valid_json).expect("restore valid state");
    assert_eq!(restored, valid_state);

    let base_value: serde_json::Value = serde_json::from_str(&valid_json).expect("parse json");

    let mut zero_max_hp = base_value.clone();
    zero_max_hp["squad_hp"]["max"] = serde_json::json!(0);
    zero_max_hp["squad_hp"]["current"] = serde_json::json!(0);
    assert_eq!(
        RoguelikeRunState::from_snapshot_json(&zero_max_hp.to_string()),
        Err(RoguelikeError::InvalidSquadHp(0))
    );

    let mut hp_exceeds_max = base_value.clone();
    hp_exceeds_max["squad_hp"]["current"] = serde_json::json!(150);
    assert!(matches!(
        RoguelikeRunState::from_snapshot_json(&hp_exceeds_max.to_string()),
        Err(RoguelikeError::Serialization(_))
    ));

    let mut bad_protocol = base_value.clone();
    bad_protocol["protocol"] = serde_json::json!(MAX_THRESHOLD_PROTOCOL + 1);
    assert_eq!(
        RoguelikeRunState::from_snapshot_json(&bad_protocol.to_string()),
        Err(RoguelikeError::InvalidThresholdProtocol(
            MAX_THRESHOLD_PROTOCOL + 1
        ))
    );

    let mut missing_plane = base_value.clone();
    missing_plane["map"]["planes"]
        .as_array_mut()
        .expect("planes array")
        .pop();
    assert!(matches!(
        RoguelikeRunState::from_snapshot_json(&missing_plane.to_string()),
        Err(RoguelikeError::Serialization(_))
    ));

    let mut empty_plane = base_value.clone();
    empty_plane["map"]["planes"][1] = serde_json::json!([]);
    assert!(matches!(
        RoguelikeRunState::from_snapshot_json(&empty_plane.to_string()),
        Err(RoguelikeError::Serialization(_))
    ));

    let mut bad_node_plane = base_value.clone();
    bad_node_plane["map"]["planes"][0][0]["plane"] = serde_json::json!(0);
    assert_eq!(
        RoguelikeRunState::from_snapshot_json(&bad_node_plane.to_string()),
        Err(RoguelikeError::InvalidPlaneIndex(0))
    );

    let mut unknown_current = base_value.clone();
    unknown_current["current_node"] = serde_json::json!(999_999);
    assert_eq!(
        RoguelikeRunState::from_snapshot_json(&unknown_current.to_string()),
        Err(RoguelikeError::UnknownNode(NodeId(999_999)))
    );

    let mut coop_too_few = base_value.clone();
    coop_too_few["mode"] = serde_json::json!({
        "CoOp": { "seats": [1], "leader": 1 }
    });
    assert_eq!(
        RoguelikeRunState::from_snapshot_json(&coop_too_few.to_string()),
        Err(RoguelikeError::InvalidCoOpSeats(1))
    );

    let mut coop_dup = base_value.clone();
    coop_dup["mode"] = serde_json::json!({
        "CoOp": { "seats": [1, 1], "leader": 1 }
    });
    assert_eq!(
        RoguelikeRunState::from_snapshot_json(&coop_dup.to_string()),
        Err(RoguelikeError::DuplicateSeat(PlayerId(1)))
    );

    let mut coop_unseated_leader = base_value;
    coop_unseated_leader["mode"] = serde_json::json!({
        "CoOp": { "seats": [1, 2], "leader": 3 }
    });
    assert_eq!(
        RoguelikeRunState::from_snapshot_json(&coop_unseated_leader.to_string()),
        Err(RoguelikeError::LeaderNotSeated(PlayerId(3)))
    );
}

#[test]
fn run_hp_state_respects_documented_i32_delta_clamp() {
    let mut hp = RunHpState::new(u32::MAX).expect("valid max hp");
    assert_eq!(hp.apply_damage(u32::MAX), u32::MAX - (i32::MAX as u32));
    assert!(hp.is_alive());
    assert_eq!(hp.apply_damage(u32::MAX), 1);
    assert_eq!(hp.apply_damage(1), 0);
    assert!(!hp.is_alive());

    assert_eq!(hp.apply_heal(u32::MAX), i32::MAX as u32);
    assert_eq!(hp.apply_heal(u32::MAX), (i32::MAX as u32) * 2);
    assert_eq!(hp.apply_heal(1), u32::MAX);
    assert!(hp.is_alive());
}

#[test]
fn vote_tally_and_relic_inventory_stay_bounded() {
    let mut tally = MapVoteTally::new();
    assert_eq!(tally.resolve(PlayerId(1)), None);
    tally.cast_vote(PlayerId(1), NodeId(20));
    tally.cast_vote(PlayerId(2), NodeId(10));
    tally.cast_vote(PlayerId(3), NodeId(10));
    assert_eq!(tally.resolve(PlayerId(1)), Some(NodeId(10)));

    let mut inv = BoundedRelicInventory::new();
    assert_eq!(inv.add_relic_stack(1, 2).expect("add stack"), 2);
    assert_eq!(inv.add_relic_stack(2, 3).expect("add stack"), 3);
    assert_eq!(inv.total_stacks(), 5);
}

#[test]
fn display_labels_are_ascii_and_free_of_gated_tokens() {
    let gated = decode_gated_token();
    for path in HsrPath::ALL {
        let label = path.to_string();
        assert!(label.is_ascii(), "non-ASCII path label: {label}");
        assert!(
            !label.to_ascii_lowercase().contains(&gated),
            "gated token leaked in path label: {label}"
        );
    }
    for phase in [DayNightPhase::Day, DayNightPhase::Night] {
        let label = phase.to_string();
        assert!(label.is_ascii(), "non-ASCII phase label: {label}");
        assert!(
            !label.to_ascii_lowercase().contains(&gated),
            "gated token leaked in phase label: {label}"
        );
    }
}
