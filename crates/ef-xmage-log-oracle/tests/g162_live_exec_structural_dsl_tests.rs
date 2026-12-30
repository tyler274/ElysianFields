//! Integration tests for Wave G162.2 live batch executor structural Java/DSL
//! support: `try/catch` expected-error checks, safe deterministic `runCode`,
//! `ManaOptions`, live JUnit queries, `addCustomCardWithAbility`, bounded `for`
//! loops with local `int` bounds, and 1,050+ hydrated pure-ASCII staples.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};
use ef_xmage_log_oracle::staple_card_specs::HYDRATED_CORPUS_CARDS;

#[test]
fn hydrated_catalog_exceeds_1050_unique_ascii_entries() {
    assert!(
        HYDRATED_CORPUS_CARDS.len() >= 1050,
        "expected >= 1050 hydrated staples, got {}",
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
}

#[test]
fn mana_options_junit_queries_and_bounded_int_for_loop() {
    let body = r#"
        int lands = 2;
        for (int i = 0; i < lands; i++) {
            addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        }
        ManaOptions manaOptions = playerA.getAvailableManaTest(currentGame);
        Assert.assertEquals(1, manaOptions.size());
        Assert.assertFalse(manaOptions.isEmpty());
        Assert.assertEquals(20, playerA.getLife());
        assertPermanentCount(playerA, "Mountain", 2);
    "#;
    let res = execute_single_java_test(
        "StructuralDslTest.java",
        "testManaOptionsAndLoop",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}

#[test]
fn safe_run_code_subset_executes_and_arbitrary_lambda_rejects_honestly() {
    let body_safe = r#"
        addCard(Zone.HAND, playerA, "Plains", 1);
        runCode("life check", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, player, game) -> {
            playerA.setLife(17);
            Assert.assertEquals(17, playerA.getLife());
            Assert.assertEquals(1, playerA.getHand().size());
        });
        assertLife(playerA, 17);
    "#;
    let res_safe = execute_single_java_test(
        "RunCodeTest.java",
        "testSafeRunCode",
        "CardTestPlayerBase",
        body_safe,
    );
    assert_eq!(res_safe.bucket, LiveExecBucket::Pass, "got: {res_safe:?}");

    let body_arb = r#"
        runCode("complex", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, player, game) -> {
            checkCustomInvariant(game);
        });
        assertLife(playerA, 20);
    "#;
    let res_arb = execute_single_java_test(
        "RunCodeTest.java",
        "testRejectArbitraryRunCode",
        "CardTestPlayerBase",
        body_arb,
    );
    assert_eq!(res_arb.bucket, LiveExecBucket::UnsupportedCall);
    assert_eq!(res_arb.primary_reason, "unsupported_run_code");
}

#[test]
fn try_catch_expected_error_and_add_custom_card_work_honestly() {
    let body_catch = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        try {
            execute();
            throw new AssertionError("expected mismatch");
        } catch (AssertionError e) {
            Assert.assertTrue(e.getMessage().contains("mismatch"));
        }
        assertPermanentCount(playerA, "Grizzly Bears", 2);
    "#;
    let res_catch = execute_single_java_test(
        "TryCatchTest.java",
        "testTryCatchExpectedError",
        "CardTestPlayerBase",
        body_catch,
    );
    assert_eq!(res_catch.bucket, LiveExecBucket::Pass, "got: {res_catch:?}");

    let body_custom = r#"
        addCustomCardWithAbility("Test Relic", playerA, ability, null, CardType.ARTIFACT, "{1}", Zone.BATTLEFIELD);
        assertPermanentCount(playerA, "Test Relic", 1);
    "#;
    let res_custom = execute_single_java_test(
        "CustomCardTest.java",
        "testAddCustomCard",
        "CardTestPlayerBase",
        body_custom,
    );
    assert_eq!(
        res_custom.bucket,
        LiveExecBucket::Pass,
        "got: {res_custom:?}"
    );

    let body_no_err = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        try {
            execute();
        } catch (AssertionError e) {
            Assert.assertTrue(e.getMessage().contains("err"));
        }
        assertPermanentCount(playerA, "Grizzly Bears", 1);
    "#;
    let res_no_err = execute_single_java_test(
        "TryCatchTest.java",
        "testTryCatchFailsIfNoError",
        "CardTestPlayerBase",
        body_no_err,
    );
    assert_eq!(
        res_no_err.bucket,
        LiveExecBucket::EngineMismatch,
        "got: {res_no_err:?}"
    );
    assert_eq!(res_no_err.primary_reason, "expected_error_not_thrown");
}
