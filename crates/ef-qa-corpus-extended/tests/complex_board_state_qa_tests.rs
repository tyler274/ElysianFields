use ef_qa_corpus_extended::{
    SCENARIO_A_MIN_TOKENS, SCENARIO_B_STACK_DEPTH, check_token_wipe_conservation_pure,
    run_complex_board_state_qa_suite, run_scenario_a_token_swarm_wipe,
    run_scenario_b_deep_12_item_lifo_stack, run_scenario_c_contested_stack_autopass,
    run_scenario_d_simultaneous_legend_saga_dfc, run_scenario_e_monarch_goad_ante_immunity,
};

#[test]
fn complex_board_state_qa_suite_passes_all_five_scenarios() {
    let report = run_complex_board_state_qa_suite();
    assert!(report.all_passed, "report failed: {report:?}");
    assert_eq!(report.total_scenarios, 5);
    assert_eq!(report.passed_scenarios, 5);
    let json = serde_json::to_string(&report).expect("serialize report");
    assert!(json.contains("\"all_passed\":true"));
}

#[test]
fn individual_complex_scenarios_enforce_exact_invariants() {
    let a = run_scenario_a_token_swarm_wipe();
    assert!(a.passed);
    assert!(a.spawned_total >= SCENARIO_A_MIN_TOKENS);
    assert_eq!(a.surviving_total, 0);
    assert_eq!(a.dangling_token_ids, 0);
    assert_eq!(
        check_token_wipe_conservation_pure(160, 80, 100, 90),
        (60, 180, true)
    );

    let b = run_scenario_b_deep_12_item_lifo_stack();
    assert!(b.passed);
    assert_eq!(b.initial_depth, SCENARIO_B_STACK_DEPTH);
    assert_eq!(b.countered_ids, vec![9, 3]);
    assert_eq!(b.resolved_order_ids, vec![12, 11, 10, 8, 7, 6, 5, 4, 2, 1]);

    let c = run_scenario_c_contested_stack_autopass();
    assert!(c.passed);
    assert_eq!(c.checks_passed, c.checks_total);
    assert_eq!(c.checks_total, 4);

    let d = run_scenario_d_simultaneous_legend_saga_dfc();
    assert!(d.passed);
    assert_eq!(d.legend_survivor_count, 1);
    assert!(d.saga_held_while_on_stack);
    assert!(d.saga_sacrificed_after_clear);
    assert_eq!(d.dfc_object_id_before, d.dfc_object_id_after);

    let e = run_scenario_e_monarch_goad_ante_immunity();
    assert!(e.passed);
    assert_eq!(e.monarch_after_hit_holder, 2);
    assert!(e.goad.blocks_attack_on_goader);
    assert!(e.goad.allows_attack_on_other);
    assert!(e.ante_immunity.non_unanimous_blocked);
    assert!(e.preserved_assets.starter_cards_preserved);
    assert!(e.preserved_assets.learned_designs_preserved);
}
