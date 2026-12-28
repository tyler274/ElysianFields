#![forbid(unsafe_code)]
//! G144 audit QA tests for `ef-recursive-subgame-engine` covering nesting depth
//! cap enforcement, partition conservation, parent digest restoration, life-loss
//! overflow safety, and snapshot depth validation.

use ef_recursive_subgame_engine::{
    LossPenalty, MAX_SUBGAME_DEPTH, PlayerId, RecursiveSubgameEngine, SubgameBoundsError,
    SubgameConfig, SubgameDepthState, SubgameEngineError, SubgameOutcome, compute_life_loss,
    partition_cards_pure, restore_parent_cards_pure,
};

#[test]
fn subgame_depth_bounds_partition_conservation_and_life_loss_overflow_safety() {
    let mut state = SubgameDepthState::new(usize::MAX);
    assert_eq!(state.depth_cap, MAX_SUBGAME_DEPTH);
    assert_eq!(
        state.pop_subgame_pure(),
        Err(SubgameBoundsError::EmptySubgameStack)
    );
    for _ in 0..MAX_SUBGAME_DEPTH {
        state = state.push_subgame_pure().expect("push within cap");
    }
    assert_eq!(
        state.push_subgame_pure(),
        Err(SubgameBoundsError::MaxDepthReached {
            depth: MAX_SUBGAME_DEPTH,
            cap: MAX_SUBGAME_DEPTH,
        })
    );
    let part = partition_cards_pure(99, 40).expect("partition");
    assert!(part.is_conserved());
    assert_eq!(restore_parent_cards_pure(part), Ok(99));
    assert_eq!(
        partition_cards_pure(10, 11),
        Err(SubgameBoundsError::SubgameCardCountExceedsTotal {
            subgame_cards: 11,
            total_cards: 10,
        })
    );
    assert_eq!(
        compute_life_loss(i32::MAX, LossPenalty::HalveLifeRoundedUp),
        1_073_741_824
    );
    assert_eq!(compute_life_loss(0, LossPenalty::HalveLifeRoundedUp), 0);
}

#[test]
fn engine_enforces_depth_cap_restores_parent_digest_and_rejects_bad_snapshot() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("root").expect("root");
    let root_digest_before = engine.active_digest();

    for i in 0..MAX_SUBGAME_DEPTH {
        let cfg = SubgameConfig::shahrazad(20, format!("Shahrazad-{i}"));
        let _ = engine.enter_subgame(cfg).expect("enter subgame");
    }
    assert_eq!(engine.current_depth(), MAX_SUBGAME_DEPTH);
    assert!(matches!(
        engine.enter_subgame(SubgameConfig::shahrazad(20, "Overflow")),
        Err(SubgameEngineError::DepthCapExceeded { .. })
    ));

    for _ in 0..MAX_SUBGAME_DEPTH {
        let report = engine
            .resolve_current_subgame(SubgameOutcome::Winner {
                winner: PlayerId(1),
                losers: vec![PlayerId(2), PlayerId(3), PlayerId(4)],
            })
            .expect("unwind");
        assert!(report.parent_digest_parity_ok);
        assert!(report.parent_tax_isolated);
        assert!(report.parent_damage_isolated);
        assert!(report.parent_stack_isolated);
    }
    assert_eq!(engine.current_depth(), 0);
    assert_ne!(engine.active_digest(), root_digest_before);

    let json = engine.to_snapshot_json().expect("snapshot");
    let mut tampered: serde_json::Value = serde_json::from_str(&json).expect("json");
    tampered["active"]["depth"] = serde_json::json!(2);
    assert!(matches!(
        RecursiveSubgameEngine::from_snapshot_json(&tampered.to_string()),
        Err(SubgameEngineError::InvalidConfig { .. })
    ));
}
