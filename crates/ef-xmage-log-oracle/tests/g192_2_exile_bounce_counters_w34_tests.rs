//! Wave G192.2 integration tests for:
//! 1. Shared `exec_sweepers_clause` (`exile all nonland permanents`,
//!    `return all nonland permanents to their owners' hands`, preserving lands).
//! 2. Scoped ETB handling for `exile target`, `destroy target`, bounce,
//!    token creation, and `"deals N damage to each opponent"`.
//! 3. Unified CR 122.1a `exec_put_counters` (`+1/+1` / `-1/-1`, word counts,
//!    team / other-team / target / `{this}`) across spells, ETBs, and
//!    activated abilities.
//! 4. CR 701.27 `exec_proliferate` across permanent and player counters
//!    (incrementing only nonzero entries).
//! 5. CR 122.1 `exec_double_counters` (`double the number of each kind of
//!    counter on ...`).
//! 6. `checkPlayableAbility` `{this}` -> card-name normalization.
//! 7. Honest mismatch and unhydrated `heliod, sun-crowned` sentinel.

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
fn exile_and_bounce_all_nonland_permanents_preserve_lands() {
    let hydration = hydration_with(&[
        ("unsummon", "Exile all nonland permanents."),
        (
            "giant growth",
            "Return all nonland permanents to their owners' hands.",
        ),
    ]);
    let exile_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Unsummon");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Unsummon");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Island", 1);
        assertPermanentCount(playerA, "Grizzly Bears", 0);
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertExileCount(playerA, "Grizzly Bears", 1);
        assertExileCount(playerB, "Grizzly Bears", 1);
    "#;
    let exile_res = execute_single_java_test_with_hydration(
        "Wave192SweepersTest.java",
        "testExileAllNonland",
        "CardTestPlayerBase",
        exile_body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(
        exile_res.bucket,
        LiveExecBucket::Pass,
        "exile {exile_res:?}"
    );

    let bounce_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Giant Growth");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Giant Growth");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Forest", 1);
        assertPermanentCount(playerA, "Grizzly Bears", 0);
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertHandCount(playerA, "Grizzly Bears", 1);
        assertHandCount(playerB, "Grizzly Bears", 1);
    "#;
    let bounce_res = execute_single_java_test_with_hydration(
        "Wave192SweepersTest.java",
        "testBounceAllNonland",
        "CardTestPlayerBase",
        bounce_body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(
        bounce_res.bucket,
        LiveExecBucket::Pass,
        "bounce {bounce_res:?}"
    );
}

#[test]
fn etb_burn_and_exile_are_scoped_to_etb_clause() {
    let hydration = hydration_with(&[(
        "grizzly bears",
        "When Grizzly Bears enters, it deals 2 damage to each opponent. {T}: Exile target creature.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 18);
        assertPermanentCount(playerB, "Grizzly Bears", 1);
        assertExileCount(playerB, "Grizzly Bears", 0);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave192EtbScopeTest.java",
        "testEtbScopeDoesNotFireActivatedExile",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn put_counters_handles_multi_plus_and_minus_counters() {
    let hydration = hydration_with(&[
        (
            "giant growth",
            "Put two +1/+1 counters on each creature you control.",
        ),
        ("shock", "Put a -1/-1 counter on target creature."),
    ]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest");
        addCard(Zone.BATTLEFIELD, playerA, "Mountain");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Giant Growth");
        addCard(Zone.HAND, playerA, "Shock");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Giant Growth");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Shock", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, "Grizzly Bears", CounterType.P1P1, 2);
        assertCounterCount(playerB, "Grizzly Bears", CounterType.M1M1, 1);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave192CountersTest.java",
        "testMultiPlusAndMinusCounters",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn proliferate_increments_only_existing_permanent_and_player_counters() {
    let hydration = hydration_with(&[
        ("giant growth", "Put a +1/+1 counter on target creature."),
        ("unsummon", "Proliferate."),
    ]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest");
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Silvercoat Lion");
        addCard(Zone.HAND, playerA, "Giant Growth");
        addCard(Zone.HAND, playerA, "Unsummon");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Giant Growth", "Grizzly Bears");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Unsummon");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, "Grizzly Bears", CounterType.P1P1, 2);
        assertCounterCount(playerB, "Silvercoat Lion", CounterType.P1P1, 0);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave192ProliferateTest.java",
        "testProliferateNonzeroOnly",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn double_counters_doubles_permanent_counters() {
    let hydration = hydration_with(&[
        ("giant growth", "Put two +1/+1 counters on target creature."),
        (
            "unsummon",
            "Double the number of each kind of counter on each permanent you control.",
        ),
    ]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest");
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Giant Growth");
        addCard(Zone.HAND, playerA, "Unsummon");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Giant Growth", "Grizzly Bears");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Unsummon");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, "Grizzly Bears", CounterType.P1P1, 4);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave192DoubleCountersTest.java",
        "testDoubleCounters",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn activated_ability_supports_self_counter_and_proliferate() {
    let hydration = hydration_with(&[
        ("grizzly bears", "{T}: Put a +1/+1 counter on {this}."),
        ("unsummon", "Proliferate."),
    ]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Unsummon");
        skipInitShuffling();
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Put a +1/+1 counter on {this}.");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Unsummon");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, "Grizzly Bears", CounterType.P1P1, 2);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave192ActivatedCounterTest.java",
        "testActivatedSelfCounterThenProliferate",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn check_playable_ability_normalizes_this_to_card_name() {
    let hydration = hydration_with(&[(
        "grizzly bears",
        "{T}: Put a +1/+1 counter on Grizzly Bears.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        skipInitShuffling();
        checkPlayableAbility("self counter", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Put a +1/+1 counter on {this}.", true);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave192PlayableThisTest.java",
        "testCheckPlayableThisNormalized",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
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
        "Wave192MismatchTest.java",
        "testWrongLifeMismatches",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
    let empty = build_oracle_hydration_map(&[]);
    assert!(!empty.contains_key("heliod, sun-crowned"));
}
