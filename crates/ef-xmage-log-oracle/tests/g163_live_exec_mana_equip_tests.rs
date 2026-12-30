//! Integration tests for Wave G163.3 live batch executor upgrades:
//! exact `assertManaOptions` pip matching, Equipment P/T & keyword grants,
//! re-equip bonus swapping, broader bounded `for` loops, battlefield stat
//! JUnit query, and 1,450+ unique pure-ASCII hydrated staples.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};
use ef_xmage_log_oracle::staple_card_specs::HYDRATED_CORPUS_CARDS;

#[test]
fn hydrated_catalog_exceeds_1450_unique_ascii_entries() {
    assert!(
        HYDRATED_CORPUS_CARDS.len() >= 1450,
        "expected >= 1450 hydrated staples, got {}",
        HYDRATED_CORPUS_CARDS.len()
    );
    let mut seen = BTreeSet::new();
    for spec in HYDRATED_CORPUS_CARDS {
        assert!(spec.name.is_ascii(), "non-ASCII name: {}", spec.name);
        assert_eq!(
            spec.name,
            spec.name.to_ascii_lowercase(),
            "name must be lowercase: {}",
            spec.name
        );
        assert!(
            seen.insert(spec.name),
            "duplicate hydrated card name: {}",
            spec.name
        );
        assert!(
            spec.oracle_text.is_ascii(),
            "non-ASCII oracle text on {}",
            spec.name
        );
    }
    assert!(
        !seen.contains("heliod, sun-crowned"),
        "heliod, sun-crowned must remain unhydrated for g151 sentinel test"
    );
}

#[test]
fn assert_mana_options_matches_exact_pips_and_rejects_wrong_colors() {
    let body_ok = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Taiga", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring", 1);
        ManaOptions manaOptions = playerA.getAvailableManaTest(currentGame);
        assertManaOptions("{C}{C}{R}{G}{G}", manaOptions);
        Assert.assertEquals(4, playerA.getBattlefield().size());
    "#;
    let res_ok = execute_single_java_test(
        "ManaOptionsTest.java",
        "testExactMultiColorAndSolRing",
        "CardTestPlayerBase",
        body_ok,
    );
    assert_eq!(res_ok.bucket, LiveExecBucket::Pass, "got: {res_ok:?}");

    let body_fail = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 3);
        ManaOptions manaOptions = playerA.getAvailableManaTest(currentGame);
        assertManaOptions("{W}{W}{W}", manaOptions);
    "#;
    let res_fail = execute_single_java_test(
        "ManaOptionsTest.java",
        "testRejectWrongColorMana",
        "CardTestPlayerBase",
        body_fail,
    );
    assert_eq!(res_fail.bucket, LiveExecBucket::EngineMismatch);
    assert_eq!(
        res_fail.mismatch.as_ref().map(|m| m.kind.as_str()),
        Some("assertManaOptions")
    );
}

#[test]
fn equip_grants_pt_and_keywords_and_moves_bonus_on_reequip() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Silvercoat Lion", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Behemoth Sledge", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Equip {3}", "Grizzly Bears");
        assertPowerToughness(playerA, "Grizzly Bears", 4, 4);
        assertAbility(playerA, "Grizzly Bears", TrampleAbility.getInstance(), true);
        activateAbility(1, PhaseStep.POSTCOMBAT_MAIN, playerA, "Equip {3}", "Silvercoat Lion");
        assertPowerToughness(playerA, "Grizzly Bears", 2, 2);
        assertPowerToughness(playerA, "Silvercoat Lion", 4, 4);
        assertAttachedTo(playerA, "Behemoth Sledge", "Silvercoat Lion", true);
    "#;
    let res = execute_single_java_test(
        "EquipBonusTest.java",
        "testEquipGrantAndMove",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}

#[test]
fn for_loop_with_assignment_increment_expands_cleanly() {
    let body = r#"
        for (int i = 0; i < 3; i = i + 1) {
            addCard(Zone.BATTLEFIELD, playerA, "Plains", 1);
        }
        assertPermanentCount(playerA, "Plains", 3);
    "#;
    let res = execute_single_java_test(
        "ForLoopTest.java",
        "testAssignmentIncrementForLoop",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}
