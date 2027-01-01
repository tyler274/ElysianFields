//! Wave G196.1 integration tests for:
//! 1. CR 601.2f static spell cost reduction (`spells you cast cost {N} less`)
//!    in both `CastSpell` mana payment and `checkPlayableAbility`.
//! 2. CR 601.2d `addTargetAmount` divided damage and `+1/+1` counter
//!    distribution (`exec_divided_amounts`).
//! 3. CR 702.29e typecycling (`basic landcycling`, `plainscycling`, etc.) and
//!    general `"when you cycle"` / `"whenever you cycle"` triggers.
//! 4. Abbreviated `ActivateAbility` oracle matcher extensions: mill, loot
//!    (draw + discard), tap/untap target, and EOT pump (`eot_pt_deltas`).
//! 5. Honest mismatch and unhydrated `heliod, sun-crowned` sentinel.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_xmage_log_oracle::build_oracle_hydration_map;
use ef_xmage_log_oracle::live_batch_executor::{
    LiveExecBucket, OracleHydration, execute_single_java_test,
    execute_single_java_test_with_hydration,
};

fn hydration_with(entries: &[(&str, &str)]) -> BTreeMap<String, OracleHydration> {
    let mut map = BTreeMap::new();
    for &(name, oracle) in entries {
        let _ = map.insert(
            name.to_ascii_lowercase(),
            OracleHydration {
                oracle_text: oracle.to_owned(),
                keywords: Vec::new(),
                subtypes: Vec::new(),
            },
        );
    }
    map
}

#[test]
fn static_spell_cost_reduction_applies_in_cast_and_check_playable() {
    let hydration = hydration_with(&[(
        "grizzly bears",
        "Instant and sorcery spells you cast cost {1} less to cast.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Island", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Divination");
        addCard(Zone.LIBRARY, playerA, "Plains", 2);
        skipInitShuffling();
        checkPlayableAbility("reduced divination", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Divination", true);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Divination");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertHandCount(playerA, 2);
        assertTappedCount(playerA, "Island", true, 2);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave196CostReductionTest.java",
        "testStaticSpellCostReduction",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn divided_damage_distributes_exact_amounts_across_targets() {
    let hydration = hydration_with(&[(
        "shock",
        "Shock deals 2 damage divided as you choose among one or two targets.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain");
        addCard(Zone.BATTLEFIELD, playerB, "Squire");
        addCard(Zone.HAND, playerA, "Shock");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Shock");
        addTargetAmount(playerA, playerB, 1);
        addTargetAmount(playerA, "Squire", 1);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 19);
        assertDamageReceived(playerB, "Squire", 1);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave196DividedDamageTest.java",
        "testDividedDamage",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn distribute_plus_one_counters_uses_add_target_amount() {
    let hydration = hydration_with(&[(
        "giant growth",
        "Distribute three +1/+1 counters among one or two target creatures.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Silvercoat Lion");
        addCard(Zone.HAND, playerA, "Giant Growth");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Giant Growth");
        addTargetAmount(playerA, "Grizzly Bears", 2);
        addTargetAmount(playerA, "Silvercoat Lion", 1);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, "Grizzly Bears", CounterType.P1P1, 2);
        assertCounterCount(playerA, "Silvercoat Lion", CounterType.P1P1, 1);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave196DistributeCountersTest.java",
        "testDistributeCounters",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn typecycling_fetches_matching_land_to_hand() {
    let hydration = hydration_with(&[("grizzly bears", "Plainscycling {2}.")]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        addCard(Zone.LIBRARY, playerA, "Plains");
        skipInitShuffling();
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Plainscycling {2}");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerA, "Grizzly Bears", 1);
        assertHandCount(playerA, "Plains", 1);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave196TypecyclingTest.java",
        "testPlainscycling",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn when_you_cycle_trigger_fires_via_shared_executor() {
    let hydration = hydration_with(&[(
        "grizzly bears",
        "Cycling {2}. When you cycle Grizzly Bears, each opponent loses 2 life.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        addCard(Zone.LIBRARY, playerA, "Plains");
        skipInitShuffling();
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cycling {2}");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerA, "Grizzly Bears", 1);
        assertHandCount(playerA, "Plains", 1);
        assertLife(playerB, 18);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave196CycleTriggerTest.java",
        "testWhenYouCycleTrigger",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn abbreviated_activate_ability_supports_mill_loot_and_eot_pump() {
    let hydration = hydration_with(&[
        ("grizzly bears", "{T}: Target player mills two cards."),
        ("silvercoat lion", "{T}: Draw a card, then discard a card."),
        (
            "squire",
            "{T}: Target creature gets +2/+2 until end of turn.",
        ),
    ]);
    let mill_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.LIBRARY, playerB, "Plains", 2);
        skipInitShuffling();
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerB, 2);
    "#;
    let mill_res = execute_single_java_test_with_hydration(
        "Wave196AbbrevActTest.java",
        "testAbbrevMill",
        "CardTestPlayerBase",
        mill_body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(mill_res.bucket, LiveExecBucket::Pass, "mill {mill_res:?}");

    let loot_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Silvercoat Lion");
        addCard(Zone.LIBRARY, playerA, "Forest");
        skipInitShuffling();
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Draw a card");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerA, 1);
        assertHandCount(playerA, 0);
    "#;
    let loot_res = execute_single_java_test_with_hydration(
        "Wave196AbbrevActTest.java",
        "testAbbrevLoot",
        "CardTestPlayerBase",
        loot_body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(loot_res.bucket, LiveExecBucket::Pass, "loot {loot_res:?}");

    let pump_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Squire");
        skipInitShuffling();
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Target creature gets +2/+2", "Squire");
        setStopAt(2, PhaseStep.END_TURN);
        execute();
        assertPowerToughness(playerA, "Squire", 1, 2);
    "#;
    let pump_res = execute_single_java_test_with_hydration(
        "Wave196AbbrevActTest.java",
        "testAbbrevEotPumpReverts",
        "CardTestPlayerBase",
        pump_body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(pump_res.bucket, LiveExecBucket::Pass, "pump {pump_res:?}");
}

#[test]
fn honest_mismatch_and_unhydrated_heliod_sentinel() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 19);
    "#;
    let res = execute_single_java_test(
        "Wave196MismatchTest.java",
        "testWrongLifeMismatches",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
    let empty = build_oracle_hydration_map(&[]);
    assert!(!empty.contains_key("heliod, sun-crowned"));
}
