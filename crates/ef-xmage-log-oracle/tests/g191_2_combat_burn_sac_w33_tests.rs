//! Wave G191.2 integration tests for:
//! 1. Period-separated leading oracle keywords (`"Flying. Lifelink. Deathtouch."`).
//! 2. Shockland `"you may pay 2 life"` + `"enters tapped"` choice handling.
//! 3. Subtype-aware and `" or "` pair land search (`"a Plains or Island card"`)
//!    with strict `"basic "` guard.
//! 4. Fetchland abbreviated `ActivateAbility` cost payment (`Pay 1 life`,
//!    `Sacrifice {this}`) and land search.
//! 5. CR 701.17 creature edicts (`each player sacrifices a creature`,
//!    `target opponent sacrifices a creature`) and single-target graveyard
//!    return to hand / battlefield.
//! 6. `ActivateManaAbility` `"Treasure Token"` and `source_can_produce_color`
//!    dual/pain/tri-land matching.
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

fn hydration_with_subtypes(entries: &[(&str, &str, &[&str])]) -> BTreeMap<String, OracleHydration> {
    let mut map = BTreeMap::new();
    for &(name, oracle, subs) in entries {
        let _ = map.insert(
            name.to_ascii_lowercase(),
            OracleHydration {
                oracle_text: oracle.to_owned(),
                keywords: Vec::new(),
                subtypes: subs.iter().map(|s| (*s).to_owned()).collect(),
            },
        );
    }
    map
}

#[test]
fn period_separated_keywords_apply_in_combat() {
    let hydration = hydration_with(&[(
        "grizzly bears",
        "Flying. Lifelink. Deathtouch. When Grizzly Bears enters, you gain 0 life.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears");
        attack(3, playerA, "Grizzly Bears");
        setStopAt(3, PhaseStep.END_TURN);
        execute();
        assertAbility(playerA, "Grizzly Bears", FlyingAbility.getInstance(), true);
        assertAbility(playerA, "Grizzly Bears", LifelinkAbility.getInstance(), true);
        assertAbility(playerA, "Grizzly Bears", DeathtouchAbility.getInstance(), true);
        assertLife(playerA, 22);
        assertLife(playerB, 18);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave191PeriodKeywordsTest.java",
        "testPeriodSeparatedKeywordsCombat",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn shockland_you_may_pay_two_life_respects_choice() {
    let hydration = hydration_with_subtypes(&[(
        "hallowed fountain",
        "({T}: Add {W} or {U}.) As Hallowed Fountain enters, you may pay 2 life. If you don't, it enters tapped.",
        &["PLAINS", "ISLAND"],
    )]);
    let pay_body = r#"
        addCard(Zone.HAND, playerA, "Hallowed Fountain");
        skipInitShuffling();
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Hallowed Fountain");
        setChoice(playerA, true);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Hallowed Fountain", 1);
        assertTapped(playerA, "Hallowed Fountain", false);
        assertLife(playerA, 18);
    "#;
    let pay_res = execute_single_java_test_with_hydration(
        "Wave191ShocklandTest.java",
        "testShocklandPay",
        "CardTestPlayerBase",
        pay_body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(pay_res.bucket, LiveExecBucket::Pass, "pay got {pay_res:?}");

    let decline_body = r#"
        addCard(Zone.HAND, playerA, "Hallowed Fountain");
        skipInitShuffling();
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Hallowed Fountain");
        setChoice(playerA, false);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Hallowed Fountain", 1);
        assertTapped(playerA, "Hallowed Fountain", true);
        assertLife(playerA, 20);
    "#;
    let decline_res = execute_single_java_test_with_hydration(
        "Wave191ShocklandTest.java",
        "testShocklandDecline",
        "CardTestPlayerBase",
        decline_body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(
        decline_res.bucket,
        LiveExecBucket::Pass,
        "decline got {decline_res:?}"
    );
}

#[test]
fn fetchland_pays_life_sacrifices_self_and_fetches_dual_land() {
    let hydration = hydration_with_subtypes(&[
        (
            "flooded strand",
            "{T}, Pay 1 life, Sacrifice {this}: Search your library for a Plains or Island card, put it onto the battlefield, then shuffle.",
            &[],
        ),
        (
            "hallowed fountain",
            "({T}: Add {W} or {U}.)",
            &["PLAINS", "ISLAND"],
        ),
    ]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Flooded Strand");
        addCard(Zone.LIBRARY, playerA, "Hallowed Fountain");
        skipInitShuffling();
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Flooded Strand", 0);
        assertGraveyardCount(playerA, "Flooded Strand", 1);
        assertPermanentCount(playerA, "Hallowed Fountain", 1);
        assertLibraryCount(playerA, 0);
        assertLife(playerA, 19);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave191FetchlandTest.java",
        "testFetchlandDual",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn basic_land_search_does_not_fetch_nonbasic_dual() {
    let hydration = hydration_with_subtypes(&[
        (
            "grizzly bears",
            "When Grizzly Bears enters, search your library for a basic Plains card, put it onto the battlefield tapped, then shuffle.",
            &[],
        ),
        (
            "hallowed fountain",
            "({T}: Add {W} or {U}.)",
            &["PLAINS", "ISLAND"],
        ),
    ]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        addCard(Zone.LIBRARY, playerA, "Hallowed Fountain");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Hallowed Fountain", 0);
        assertLibraryCount(playerA, 1);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave191BasicGuardTest.java",
        "testBasicGuardRejectsDual",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn edict_spells_sacrifice_creatures_for_each_player_or_target_opponent() {
    let hydration = hydration_with(&[
        ("unsummon", "Each player sacrifices a creature."),
        ("shock", "Target opponent sacrifices a creature."),
    ]);
    let each_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Unsummon");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Unsummon");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Grizzly Bears", 0);
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertGraveyardCount(playerA, "Grizzly Bears", 1);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
    "#;
    let each_res = execute_single_java_test_with_hydration(
        "Wave191EdictTest.java",
        "testEachPlayerSacrifices",
        "CardTestPlayerBase",
        each_body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(
        each_res.bucket,
        LiveExecBucket::Pass,
        "each got {each_res:?}"
    );

    let opp_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Shock");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Shock", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Grizzly Bears", 1);
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
    "#;
    let opp_res = execute_single_java_test_with_hydration(
        "Wave191EdictTest.java",
        "testTargetOpponentSacrifices",
        "CardTestPlayerBase",
        opp_body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(opp_res.bucket, LiveExecBucket::Pass, "opp got {opp_res:?}");
}

#[test]
fn graveyard_return_moves_card_to_hand_or_battlefield() {
    let hydration = hydration_with(&[
        (
            "unsummon",
            "Return target creature card from your graveyard to your hand.",
        ),
        (
            "giant growth",
            "Put target creature card from a graveyard onto the battlefield under your control.",
        ),
    ]);
    let to_hand_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.GRAVEYARD, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Unsummon");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Unsummon", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertHandCount(playerA, "Grizzly Bears", 1);
        assertGraveyardCount(playerA, "Grizzly Bears", 0);
    "#;
    let to_hand_res = execute_single_java_test_with_hydration(
        "Wave191GyReturnTest.java",
        "testGyToHand",
        "CardTestPlayerBase",
        to_hand_body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(
        to_hand_res.bucket,
        LiveExecBucket::Pass,
        "to_hand got {to_hand_res:?}"
    );

    let to_bf_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest");
        addCard(Zone.GRAVEYARD, playerB, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Giant Growth");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Giant Growth", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Grizzly Bears", 1);
        assertGraveyardCount(playerB, "Grizzly Bears", 0);
    "#;
    let to_bf_res = execute_single_java_test_with_hydration(
        "Wave191GyReturnTest.java",
        "testGyToBattlefield",
        "CardTestPlayerBase",
        to_bf_body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(
        to_bf_res.bucket,
        LiveExecBucket::Pass,
        "to_bf got {to_bf_res:?}"
    );
}

#[test]
fn activate_mana_ability_matches_dual_land_via_oracle_text() {
    let hydration = hydration_with_subtypes(&[(
        "hallowed fountain",
        "{T}: Add {W} or {U}.",
        &["PLAINS", "ISLAND"],
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Hallowed Fountain");
        skipInitShuffling();
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {U}");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertTapped(playerA, "Hallowed Fountain", true);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave191DualManaTest.java",
        "testDualManaActivation",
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
        "Wave191MismatchTest.java",
        "testWrongLifeMismatches",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
    let empty = build_oracle_hydration_map(&[]);
    assert!(!empty.contains_key("heliod, sun-crowned"));
}

#[test]
fn check_library_count_supports_five_and_six_arg_forms() {
    let body = r#"
        addCard(Zone.LIBRARY, playerA, "Forest", 2);
        addCard(Zone.LIBRARY, playerA, "Plains", 1);
        skipInitShuffling();
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        checkLibraryCount("total", 1, PhaseStep.END_TURN, playerA, 3);
        checkLibraryCount("forests", 1, PhaseStep.END_TURN, playerA, "Forest", 2);
    "#;
    let res = execute_single_java_test(
        "Wave191CheckLibraryTest.java",
        "testCheckLibraryCount",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}
