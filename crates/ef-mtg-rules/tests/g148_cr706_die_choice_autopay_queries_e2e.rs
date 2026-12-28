#![forbid(unsafe_code)]
//! E2E tests for CR 706 die rolls, CR 705 coin flips, numeric choice-amount queues,
//! manual/auto mana payment policy, and explicit read-only `GameState` queries.

use ef_mtg_rules::commander::RulesUndercityRoom;
use ef_mtg_rules::mana::{ManaSpendFilter, ManaSymbol};
use ef_mtg_rules::{
    ChoiceAmountQueue, Color, DayNightState, DieRollQueue, EmblemDescriptor, FormatRules,
    GameState, MAX_QUEUED_OVERRIDES, ManaAutoPaymentPolicy, ManaCost, ManaError, ManaPool,
    ManaUnit, ObjectId, PlayerId,
};

#[test]
fn die_roll_queue_honors_fifo_overrides_clamps_bounds_and_uses_seeded_fallback() {
    let mut q = DieRollQueue::new(0x1234_5678_9abc_def0);
    assert!(q.set_die_roll_result(6));
    assert!(q.set_die_roll_result(99)); // clamped to 20 for d20
    assert!(q.set_die_roll_result(0)); // tails for coin flip
    assert!(q.set_die_roll_result(1)); // heads for coin flip
    assert_eq!(q.queued_len(), 4);

    assert_eq!(q.roll_d6(), 6);
    assert_eq!(q.roll_d20(), 20);
    assert!(!q.flip_coin());
    assert!(q.flip_coin());
    assert_eq!(q.queued_len(), 0);
    assert_eq!(q.rolls_made(), 4);

    // Seeded fallback is strictly deterministic across identical seeds.
    let mut a = DieRollQueue::new(42);
    let mut b = DieRollQueue::new(42);
    for _ in 0..20 {
        let d6_a = a.roll_d6();
        let d6_b = b.roll_d6();
        assert_eq!(d6_a, d6_b);
        assert!((1..=6).contains(&d6_a));
        let d20_a = a.roll_d20();
        let d20_b = b.roll_d20();
        assert_eq!(d20_a, d20_b);
        assert!((1..=20).contains(&d20_a));
        assert_eq!(a.flip_coin(), b.flip_coin());
    }
    assert_eq!(a.roll_die(0), 1);

    // Bounded override capacity prevents unbounded growth.
    let mut capped = DieRollQueue::new(7);
    let accepted = capped.set_die_roll_results(0..(MAX_QUEUED_OVERRIDES as u32 + 25));
    assert_eq!(accepted, MAX_QUEUED_OVERRIDES);
    assert!(!capped.set_die_roll_result(3));
    capped.clear_overrides();
    assert_eq!(capped.queued_len(), 0);
}

#[test]
fn choice_amount_queue_supports_fifo_fallback_and_clamping() {
    let mut q = ChoiceAmountQueue::new();
    assert_eq!(q.take_choice_amount(), None);
    assert_eq!(q.take_choice_amount_or(3), 3);

    assert_eq!(q.set_choice_amounts([5, 0, 12]), 3);
    assert_eq!(q.peek(), Some(5));
    assert_eq!(q.take_choice_amount(), Some(5));
    assert_eq!(q.take_choice_amount_clamped(1, 10, 4), 1);
    assert_eq!(q.take_choice_amount_clamped(1, 10, 4), 10);
    assert_eq!(q.take_choice_amount_clamped(1, 10, 4), 4);
    assert_eq!(q.choices_consumed(), 3);
}

#[test]
fn mana_auto_payment_policy_blocks_auto_drain_and_hybrid_selection_in_manual_mode() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut state = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("game init");
    assert_eq!(
        state.mana_auto_payment_policy(),
        ManaAutoPaymentPolicy::Auto
    );

    if let Some(player) = state.players.get_mut(&p1) {
        player.mana_pool.add(ManaUnit::Colored(Color::Blue), 2);
    }
    let generic_cost = ManaCost::new(vec![ManaSymbol::Generic(1)]);
    let hybrid_cost = ManaCost::new(vec![ManaSymbol::Hybrid(Color::White, Color::Blue)]);

    // Under Manual mode, colored mana cannot be auto-drained for generic costs,
    // and hybrid symbols require explicit selection.
    state.disable_mana_auto_payment();
    assert_eq!(
        state.mana_auto_payment_policy(),
        ManaAutoPaymentPolicy::Manual
    );
    assert_eq!(
        state.spend_player_mana(p1, &generic_cost, ManaSpendFilter::Strict),
        Err(ManaError::ManualPaymentRequired)
    );
    assert_eq!(
        state.spend_player_mana(p1, &hybrid_cost, ManaSpendFilter::Strict),
        Err(ManaError::ManualPaymentRequired)
    );
    assert_eq!(state.players[&p1].mana_pool.blue, 2);

    // Exact colored and explicit colorless payments still succeed under Manual mode.
    if let Some(player) = state.players.get_mut(&p1) {
        player.mana_pool.add(ManaUnit::Colorless, 1);
    }
    let exact_cost = ManaCost::new(vec![
        ManaSymbol::Colored(Color::Blue),
        ManaSymbol::Generic(1),
    ]);
    state
        .spend_player_mana(p1, &exact_cost, ManaSpendFilter::Strict)
        .expect("exact blue + colorless succeeds manually");
    assert_eq!(state.players[&p1].mana_pool.blue, 1);
    assert_eq!(state.players[&p1].mana_pool.colorless, 0);

    // Re-enabling Auto restores automatic hybrid resolution and generic drain.
    state.enable_mana_auto_payment();
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Blue), 1);
    assert!(pool.can_pay_with_policy(
        &hybrid_cost,
        ManaAutoPaymentPolicy::Auto,
        ManaSpendFilter::Strict
    ));
    state
        .spend_player_mana(p1, &hybrid_cost, ManaSpendFilter::Strict)
        .expect("auto mode resolves hybrid seamlessly");
    assert_eq!(state.players[&p1].mana_pool.total(), 0);
}

#[test]
fn game_state_read_only_queries_report_attacking_win_emblems_day_night_and_dungeon() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let attacker = ObjectId(42);
    let mut state = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("game init");

    // Defaults prior to any game events.
    assert!(!state.is_attacking(attacker));
    assert!(!state.has_won_game(p1));
    assert_eq!(state.emblem_count(p1), 0);
    assert_eq!(state.day_night_state(), DayNightState::Neither);
    assert_eq!(state.current_dungeon_room(p1), None);

    // Attacking query.
    state.mark_attacking(attacker);
    assert!(state.is_attacking(attacker));
    state.clear_attacking();
    assert!(!state.is_attacking(attacker));

    // Win query.
    state.record_player_win(p2);
    assert!(!state.has_won_game(p1));
    assert!(state.has_won_game(p2));

    // Emblem count query (CR 114).
    assert!(state.emblems.push(EmblemDescriptor::new_command_zone(
        ObjectId(100),
        p1,
        "Teferi Emblem",
        "Draw an extra card each turn",
    )));
    assert!(state.emblems.push(EmblemDescriptor::new_command_zone(
        ObjectId(101),
        p1,
        "Gideon Emblem",
        "Creatures get +1/+1",
    )));
    assert_eq!(state.emblem_count(p1), 2);
    assert_eq!(state.emblem_count(p2), 0);

    // Day/Night query (CR 730).
    state.set_day_night_state(DayNightState::Day);
    assert_eq!(state.day_night_state(), DayNightState::Day);
    assert_eq!(state.day_night_state().flip(), DayNightState::Night);
    state.set_day_night_state(state.day_night_state().flip());
    assert_eq!(state.day_night_state(), DayNightState::Night);

    // Dungeon room query (CR 725 Undercity).
    let room = state.initiative.take_initiative(p1);
    assert_eq!(room, Some(RulesUndercityRoom::SecretEntrance));
    assert_eq!(
        state.current_dungeon_room(p1),
        Some(RulesUndercityRoom::SecretEntrance)
    );
    assert_eq!(state.current_dungeon_room(p2), None);

    // Full GameState JSON round-trip preserves every new field cleanly.
    let json = serde_json::to_string(&state).expect("serialize");
    let decoded: GameState = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded.emblem_count(p1), 2);
    assert_eq!(decoded.day_night_state(), DayNightState::Night);
    assert_eq!(
        decoded.current_dungeon_room(p1),
        Some(RulesUndercityRoom::SecretEntrance)
    );
    assert!(decoded.has_won_game(p2));
}
