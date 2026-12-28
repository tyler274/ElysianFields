#![forbid(unsafe_code)]
//! G146.37 end-to-end QA suite for `ef-mtg-rules`:
//! - Deterministic CR 704.5 SBA evaluation across simultaneous lethal conditions
//! - 1,024+ token coalesced swarm conservation and bucket/distinct cap enforcement
//! - Fail-closed auto-pass priority gating

use ef_mtg_rules::{
    AutoPassVerdict, FormatRules, GameState, LETHAL_COMMANDER_DAMAGE, LETHAL_POISON_COUNTERS,
    LossReason, MAX_DISTINCT_TOKEN_BUCKETS, MAX_TOKENS_PER_BUCKET, ObjectId, PlayerId, SbaAction,
    TokenScaleError, TokenStackLedger, decide_autopass_priority,
};

#[test]
fn rules_sba_swarm_conservation_and_autopass_hold() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let cmd = ObjectId(77);
    let mut state = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("new game");
    if let Some(p) = state.players.get_mut(&p2) {
        p.life = 0;
        p.poison_counters = LETHAL_POISON_COUNTERS;
    }
    state
        .commander_tracker
        .record_commander_combat_damage(p2, cmd, LETHAL_COMMANDER_DAMAGE);
    let all = state.check_all_player_loss_sbas();
    assert_eq!(all.len(), 3);
    assert!(all.contains(&SbaAction::PlayerLoses {
        player: p2,
        reason: LossReason::ZeroOrLessLife,
    }));

    let mut ledger = TokenStackLedger::new();
    ledger.spawn_tokens(1, 1_024).expect("spawn 1024 swarm");
    ledger.split_bucket(1, 2, 256).expect("split swarm");
    assert_eq!(ledger.total_tokens(), 1_024);
    assert_eq!(ledger.bucket_tokens(1), 768);
    assert_eq!(ledger.bucket_tokens(2), 256);
    assert!(matches!(
        ledger.spawn_tokens(1, MAX_TOKENS_PER_BUCKET),
        Err(TokenScaleError::BucketTokenCapExceeded { .. })
    ));

    let mut full = TokenStackLedger::new();
    for id in 0..MAX_DISTINCT_TOKEN_BUCKETS {
        full.spawn_tokens(id as u64, 1).expect("slot");
    }
    assert!(matches!(
        full.spawn_tokens(999_999, 1),
        Err(TokenScaleError::DistinctBucketCapExceeded { .. })
    ));

    assert_eq!(
        decide_autopass_priority(1, 1, true, 0),
        AutoPassVerdict::AutoPass
    );
    assert_eq!(
        decide_autopass_priority(1, 1, true, 1),
        AutoPassVerdict::HoldHasLegalActions
    );
}
