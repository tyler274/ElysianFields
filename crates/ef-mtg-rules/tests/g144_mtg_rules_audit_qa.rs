#![forbid(unsafe_code)]
//! Audit QA tests for `ef-mtg-rules` counter overflow, SBA evaluation,
//! token stack conservation, and auto-pass priority guards.

use std::collections::BTreeMap;

use ef_mtg_rules::{
    AutoPassVerdict, CardDefId, CounterKind, DestroyReason, FormatRules, GameState,
    LETHAL_COMMANDER_DAMAGE, LETHAL_POISON_COUNTERS, LossReason, MAX_DISTINCT_TOKEN_BUCKETS,
    MAX_TOKENS_PER_BUCKET, ObjectId, PermanentState, PlayerId, SbaAction, TapState,
    TokenScaleError, TokenStackLedger, decide_autopass_priority, destroy_token_count_pure,
    split_token_count_pure,
};

#[test]
fn counter_delta_exact_across_full_u32_range_and_sba_checks() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut state = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("new game");

    let oid_exact = ObjectId(10);
    let mut counters = BTreeMap::new();
    counters.insert(CounterKind::PlusOnePlusOne, (i32::MAX as u32) + 5);
    counters.insert(CounterKind::MinusOneMinusOne, i32::MAX as u32);
    let perm = PermanentState {
        object_id: oid_exact,
        card_def_id: CardDefId::new("test-cancel"),
        controller: p1,
        owner: p1,
        tapped_state: TapState::Untapped,
        counters,
        power: 2,
        toughness: 3,
        marked_damage: 0,
        is_creature: true,
    };
    assert_eq!(perm.effective_power(), 7);
    assert_eq!(perm.effective_toughness(), 8);
    state.permanents.insert(oid_exact, perm);

    let oid_neg = ObjectId(11);
    let mut neg_counters = BTreeMap::new();
    neg_counters.insert(CounterKind::MinusOneMinusOne, u32::MAX);
    let neg_perm = PermanentState {
        object_id: oid_neg,
        card_def_id: CardDefId::new("test-neg"),
        controller: p1,
        owner: p1,
        tapped_state: TapState::Untapped,
        counters: neg_counters,
        power: 1,
        toughness: 1,
        marked_damage: 0,
        is_creature: true,
    };
    assert_eq!(neg_perm.effective_toughness(), i32::MIN + 1);
    state.permanents.insert(oid_neg, neg_perm);

    // Non-creature with 0 toughness must NOT trigger CR 704.5f destruction.
    let oid_noncreature = ObjectId(12);
    state.permanents.insert(
        oid_noncreature,
        PermanentState {
            object_id: oid_noncreature,
            card_def_id: CardDefId::new("test-artifact"),
            controller: p1,
            owner: p1,
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: 0,
            toughness: 0,
            marked_damage: 99,
            is_creature: false,
        },
    );

    let sbas = state.check_state_based_actions();
    assert_eq!(
        sbas,
        vec![SbaAction::DestroyPermanent {
            object_id: oid_neg,
            reason: DestroyReason::ZeroOrLessToughness,
        }]
    );
}

#[test]
fn simultaneous_loss_sbas_token_conservation_and_autopass_guards() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let cmd = ObjectId(99);
    let mut state = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("new game");

    if let Some(player) = state.players.get_mut(&p2) {
        player.life = 0;
        player.poison_counters = LETHAL_POISON_COUNTERS;
    }
    state
        .commander_tracker
        .record_commander_combat_damage(p2, cmd, LETHAL_COMMANDER_DAMAGE);

    let single = state.check_state_based_actions();
    assert_eq!(single.len(), 1);
    assert_eq!(
        single[0],
        SbaAction::PlayerLoses {
            player: p2,
            reason: LossReason::ZeroOrLessLife,
        }
    );

    let all = state.check_all_player_loss_sbas();
    assert_eq!(all.len(), 3);
    assert!(all.contains(&SbaAction::PlayerLoses {
        player: p2,
        reason: LossReason::ZeroOrLessLife,
    }));
    assert!(all.contains(&SbaAction::PlayerLoses {
        player: p2,
        reason: LossReason::LethalPoison,
    }));
    assert!(all.contains(&SbaAction::PlayerLoses {
        player: p2,
        reason: LossReason::LethalCommanderDamage(cmd),
    }));

    // Auto-pass guard fails closed for disabled, wrong seat, or legal actions present.
    assert_eq!(
        decide_autopass_priority(1, 1, true, 0),
        AutoPassVerdict::AutoPass
    );
    assert_eq!(
        decide_autopass_priority(1, 1, false, 0),
        AutoPassVerdict::HoldDisabled
    );
    assert_eq!(
        decide_autopass_priority(1, 2, true, 0),
        AutoPassVerdict::HoldNotPriorityHolder
    );
    assert_eq!(
        decide_autopass_priority(1, 1, true, 1),
        AutoPassVerdict::HoldHasLegalActions
    );

    // Token stack conservation and hard caps.
    let mut ledger = TokenStackLedger::new();
    ledger.spawn_tokens(1, 50_000).expect("spawn 1");
    ledger.split_bucket(1, 2, 20_000).expect("split");
    assert_eq!(ledger.total_tokens(), 50_000);
    assert_eq!(ledger.bucket_tokens(1), 30_000);
    assert_eq!(ledger.bucket_tokens(2), 20_000);

    let err = ledger.spawn_tokens(1, MAX_TOKENS_PER_BUCKET);
    assert!(matches!(
        err,
        Err(TokenScaleError::BucketTokenCapExceeded { .. })
    ));

    let destroyed = ledger.destroy_tokens(2, 99_999).expect("destroy clamped");
    assert_eq!(destroyed, 20_000);
    assert_eq!(ledger.total_tokens(), 30_000);

    assert_eq!(
        split_token_count_pure(10, 95, 6, 100),
        None,
        "overflow past bucket cap fails closed"
    );
    assert_eq!(destroy_token_count_pure(10, 25), (0, 10));

    // Distinct bucket ceiling fails closed at MAX_DISTINCT_TOKEN_BUCKETS + 1.
    let mut full = TokenStackLedger::new();
    for id in 0..MAX_DISTINCT_TOKEN_BUCKETS {
        full.spawn_tokens(id as u64, 1).expect("bucket slot");
    }
    let cap_err = full.spawn_tokens(9_999, 1);
    assert!(matches!(
        cap_err,
        Err(TokenScaleError::DistinctBucketCapExceeded { .. })
    ));
}
