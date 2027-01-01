//! Wave G193.1 integration tests for:
//! 1. Shared CR 303.4 / 301.5 Aura & Equipment P/T + keyword attachment grants
//!    (including re-equip P/T reversion and CR 704.5m Aura cleanup).
//! 2. CR 613.4c team pump & keyword anthem (`creatures you control get +X/+Y`,
//!    `other creatures you control get +X/+Y`, `have`/`gain`) with clean EOT
//!    reversion on turn advance while static anthems persist.
//! 3. CR 613.1b control-change (`gain control of target ...` + optional untap).
//! 4. Flicker/blink bugfix (`exile target creature, then return it to the
//!    battlefield` does not permanently exile the creature).
//! 5. Clone/copy ETB (`enters as a copy of ...`) copying P/T and keywords.
//! 6. Honest mismatch and unhydrated `heliod, sun-crowned` sentinel.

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
fn aura_grants_pt_and_keywords_and_falls_off_on_host_removal() {
    let hydration = hydration_with_subtypes(&[(
        "pacifism",
        "Enchant creature. Enchanted creature gets +2/+2 and has flying.",
        &["AURA"],
    )]);
    let grant_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Pacifism");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Pacifism", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPowerToughness(playerA, "Grizzly Bears", 4, 4);
        assertAbility(playerA, "Grizzly Bears", FlyingAbility.getInstance(), true);
    "#;
    let grant_res = execute_single_java_test_with_hydration(
        "Wave193AuraTest.java",
        "testAuraGrantsPtAndFlying",
        "CardTestPlayerBase",
        grant_body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(
        grant_res.bucket,
        LiveExecBucket::Pass,
        "grant {grant_res:?}"
    );

    let cleanup_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 3);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Pacifism");
        addCard(Zone.HAND, playerA, "Murder");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Pacifism", "Grizzly Bears");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Murder", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Grizzly Bears", 0);
        assertPermanentCount(playerA, "Pacifism", 0);
        assertGraveyardCount(playerA, "Pacifism", 1);
    "#;
    let cleanup_res = execute_single_java_test_with_hydration(
        "Wave193AuraTest.java",
        "testAuraCleanupOnHostRemoval",
        "CardTestPlayerBase",
        cleanup_body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(
        cleanup_res.bucket,
        LiveExecBucket::Pass,
        "cleanup {cleanup_res:?}"
    );
}

#[test]
fn equipment_reverts_pt_on_reequip_via_shared_helper() {
    let hydration = hydration_with_subtypes(&[(
        "bonesplitter",
        "Equipped creature gets +2/+0 and has vigilance. Equip {1}.",
        &["EQUIPMENT"],
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Bonesplitter");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Silvercoat Lion");
        skipInitShuffling();
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Equip {1}", "Grizzly Bears");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Equip {1}", "Silvercoat Lion");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPowerToughness(playerA, "Grizzly Bears", 2, 2);
        assertPowerToughness(playerA, "Silvercoat Lion", 4, 2);
        assertAbility(playerA, "Silvercoat Lion", VigilanceAbility.getInstance(), true);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave193EquipTest.java",
        "testEquipmentRevertsPtOnReequip",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn team_pump_reverts_at_eot_while_static_anthem_persists() {
    let hydration = hydration_with(&[
        (
            "giant growth",
            "Creatures you control get +2/+2 and gain flying until end of turn.",
        ),
        ("silvercoat lion", "Other creatures you control get +1/+1."),
    ]);
    let eot_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Giant Growth");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Giant Growth");
        setStopAt(2, PhaseStep.END_TURN);
        execute();
        assertPowerToughness(playerA, "Grizzly Bears", 2, 2);
    "#;
    let eot_res = execute_single_java_test_with_hydration(
        "Wave193PumpTest.java",
        "testTeamPumpRevertsNextTurn",
        "CardTestPlayerBase",
        eot_body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(eot_res.bucket, LiveExecBucket::Pass, "eot {eot_res:?}");

    let anthem_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Silvercoat Lion");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Silvercoat Lion");
        setStopAt(2, PhaseStep.END_TURN);
        execute();
        assertPowerToughness(playerA, "Grizzly Bears", 3, 3);
        assertPowerToughness(playerA, "Silvercoat Lion", 2, 2);
    "#;
    let anthem_res = execute_single_java_test_with_hydration(
        "Wave193PumpTest.java",
        "testStaticAnthemPersistsNextTurn",
        "CardTestPlayerBase",
        anthem_body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(
        anthem_res.bucket,
        LiveExecBucket::Pass,
        "anthem {anthem_res:?}"
    );
}

#[test]
fn gain_control_moves_creature_between_controllers() {
    let hydration = hydration_with(&[("unsummon", "Gain control of target creature. Untap it.")]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Unsummon");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Unsummon", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Grizzly Bears", 1);
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertTapped(playerA, "Grizzly Bears", false);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave193ControlTest.java",
        "testGainControl",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn flicker_does_not_permanently_exile_target_creature() {
    let hydration = hydration_with(&[(
        "unsummon",
        "Exile target creature you control, then return it to the battlefield under its owner's control.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Unsummon");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Unsummon", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Grizzly Bears", 1);
        assertExileCount(playerA, "Grizzly Bears", 0);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave193FlickerTest.java",
        "testFlickerKeepsCreatureOnBattlefield",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn clone_etb_copies_stats_and_keywords() {
    let hydration = hydration_with(&[
        (
            "grizzly bears",
            "You may have Grizzly Bears enter as a copy of any creature on the battlefield.",
        ),
        ("serra angel", "Flying, vigilance."),
    ]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.BATTLEFIELD, playerB, "Serra Angel");
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears");
        setChoice(playerA, "Serra Angel");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPowerToughness(playerA, "Grizzly Bears", 4, 4);
        assertAbility(playerA, "Grizzly Bears", FlyingAbility.getInstance(), true);
        assertAbility(playerA, "Grizzly Bears", VigilanceAbility.getInstance(), true);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave193CloneTest.java",
        "testCloneCopiesSerraAngel",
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
        "Wave193MismatchTest.java",
        "testWrongLifeMismatches",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
    let empty = build_oracle_hydration_map(&[]);
    assert!(!empty.contains_key("heliod, sun-crowned"));
}
