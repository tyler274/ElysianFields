#![forbid(unsafe_code)]

use ef_mtg_rules::{FormatRules, GameState, ManaPool, PlayerId};
use ef_mtg_subgames::{
    BoundedSubgameReturnStack, CastRollbackError, OwnedCardSlot, PaymentOption, SubgameLossPenalty,
    SubgameStackBoundsError, attempt_cast_with_rollback,
};

#[test]
fn phyrexian_life_above_i32_max_rolls_back_without_overpayment() {
    let mut state = GameState::new_game(FormatRules::Standard, vec![PlayerId(1), PlayerId(2)])
        .expect("valid game state");
    let before_json = state.to_snapshot_json().expect("snapshot json");
    let mut pool = ManaPool::new();
    let mut life = i32::MAX;
    let excessive_even_life = (i32::MAX as u32) + 1;

    let err = attempt_cast_with_rollback(
        &mut state,
        10,
        &mut pool,
        &[PaymentOption::PhyrexianLife {
            life_cost: excessive_even_life,
        }],
        &mut life,
    )
    .expect_err("life cost above i32::MAX must fail closed");

    assert_eq!(
        err,
        CastRollbackError::InsufficientLife {
            life_cost: excessive_even_life,
            available: i32::MAX,
        }
    );
    assert_eq!(life, i32::MAX);
    assert_eq!(pool.total(), 0);
    assert_eq!(
        state.to_snapshot_json().expect("snapshot after rollback"),
        before_json
    );
}

#[test]
fn bounded_subgame_pop_rejects_u16_wrapping_card_count() {
    let mut stack = BoundedSubgameReturnStack::new(2).expect("valid cap");
    let _ = stack
        .push_subgame(0x1234, 0, SubgameLossPenalty::None)
        .expect("push succeeds");

    let oversized_len = usize::from(u16::MAX) + 1;
    let cards: Vec<OwnedCardSlot> = (0..oversized_len)
        .map(|i| OwnedCardSlot {
            card_id: i as u64,
            owner_seat: 0,
        })
        .collect();

    let err = stack
        .pop_and_restore(0x1234, &cards, &cards, false)
        .expect_err("u16-wrapping card count must be rejected");
    assert_eq!(
        err,
        SubgameStackBoundsError::CardCountMismatch {
            expected: 0,
            actual: oversized_len,
        }
    );
    assert_eq!(stack.depth(), 1);
}

#[test]
fn bounded_subgame_depth_saturates_on_tampered_deserialized_stack() {
    let frames_json: Vec<String> = (1..=256)
        .map(|i| {
            format!(
                "{{\"depth\":1,\"parent_state_checksum\":{i},\"parent_card_count\":0,\"penalty\":\"none\",\"ended_by_concession\":false}}"
            )
        })
        .collect();
    let json = format!("{{\"max_depth\":4,\"frames\":[{}]}}", frames_json.join(","));
    let mut stack: BoundedSubgameReturnStack =
        serde_json::from_str(&json).expect("deserializes tampered stack");
    assert_eq!(stack.depth(), u8::MAX);
    assert!(matches!(
        stack.push_subgame(0, 0, SubgameLossPenalty::None),
        Err(SubgameStackBoundsError::DepthLimitReached {
            current: u8::MAX,
            cap: 4,
        })
    ));
}
