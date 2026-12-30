#![forbid(unsafe_code)]
//! Wave G153.1 regression suite covering the next Top 7 live-executor blockers
//! and combat tap/damage write-back fixes:
//! - `checkPermanentCount` (5-arg and 6-arg)
//! - `assertLibraryCount` (2-arg and 3-arg)
//! - `assertDamageReceived` (with real post-combat `marked_damage` write-back)
//! - `runCode` clean honest rejection (`unsupported_run_code`)
//! - `assertSubtype` (2-arg and 3-arg) + honest rejection of unknown card subtypes
//! - `addCustomEffect_TargetDestroy` wired to `activateAbility` target destroy
//! - `checkExileCount` (5-arg and 6-arg)
//! - `assertTappedCount` resolving pending combat before counting tapped attackers

use ef_xmage_log_oracle::{LiveExecBucket, execute_java_sources, execute_single_java_test};

#[test]
fn supports_check_permanent_and_exile_counts_and_library_count() {
    let body = r#"
        addCard(Zone.LIBRARY, playerA, "Island", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        addCard(Zone.HAND, playerA, "Swords to Plowshares", 1);
        checkPermanentCount("bear present", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears", 1);
        assertLibraryCount(playerA, "Island", 2);
        assertLibraryCount(playerA, 2);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Swords to Plowshares", "Grizzly Bears");
        checkPermanentCount("bear gone", 1, PhaseStep.POSTCOMBAT_MAIN, playerA, "Grizzly Bears", 0);
        checkExileCount("bear exiled", 1, PhaseStep.POSTCOMBAT_MAIN, playerA, "Grizzly Bears", 1);
        checkExileCount("total exiled", 1, PhaseStep.POSTCOMBAT_MAIN, playerA, 1);
    "#;
    let res = execute_single_java_test("g153.java", "G153::checks", "CardTestPlayerBase", body);
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");
    assert_eq!(res.assertions_checked, 6);

    let bad_lib = r#"
        addCard(Zone.LIBRARY, playerA, "Island", 1);
        assertLibraryCount(playerA, 3);
    "#;
    let r_bad =
        execute_single_java_test("g153.java", "G153::badLib", "CardTestPlayerBase", bad_lib);
    assert_eq!(r_bad.bucket, LiveExecBucket::EngineMismatch);
    assert_eq!(r_bad.mismatch.as_ref().unwrap().kind, "assertLibraryCount");
}

#[test]
fn combat_writes_back_marked_damage_and_taps_before_assert_tapped_count() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Squire", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Centaur Courser", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Pillarfield Ox", 1);
        attack(1, playerA, "Hill Giant", playerB);
        block(1, playerB, "Squire", "Hill Giant");
        attack(1, playerA, "Centaur Courser", playerB);
        block(1, playerB, "Pillarfield Ox", "Centaur Courser");
        assertTappedCount(playerA, "Hill Giant", true, 1);
        assertDamageReceived(playerA, "Hill Giant", 1);
        assertDamageReceived(playerB, "Pillarfield Ox", 3);
        assertGraveyardCount(playerB, "Squire", 1);
    "#;
    let res = execute_single_java_test("g153.java", "G153::combat", "CardTestPlayerBase", body);
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");

    let wrong_dmg = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Squire", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant", 1);
        attack(1, playerA, "Squire", playerB);
        block(1, playerB, "Hill Giant", "Squire");
        assertDamageReceived(playerB, "Hill Giant", 5);
    "#;
    let r_bad =
        execute_single_java_test("g153.java", "G153::badDmg", "CardTestPlayerBase", wrong_dmg);
    assert_eq!(r_bad.bucket, LiveExecBucket::EngineMismatch);
    assert_eq!(
        r_bad.mismatch.as_ref().unwrap().kind,
        "assertDamageReceived"
    );
}

#[test]
fn supports_assert_subtype_custom_destroy_and_honest_run_code_rejection() {
    let sub_ok = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Serra Angel", 1);
        assertSubtype("Grizzly Bears", SubType.BEAR);
        assertSubtype(playerA, "Serra Angel", SubType.ANGEL);
        assertSubtype("Grizzly Bears", SubType.GOBLIN, false);
    "#;
    let r_sub = execute_single_java_test("s.java", "G153::subOk", "CardTestPlayerBase", sub_ok);
    assert_eq!(r_sub.bucket, LiveExecBucket::Pass, "{r_sub:?}");

    let sub_bad = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        assertSubtype("Grizzly Bears", SubType.ANGEL);
    "#;
    let r_sbad = execute_single_java_test("s.java", "G153::subBad", "CardTestPlayerBase", sub_bad);
    assert_eq!(r_sbad.bucket, LiveExecBucket::EngineMismatch);
    assert_eq!(r_sbad.mismatch.as_ref().unwrap().kind, "assertSubtype");

    let custom_destroy = r#"
        addCustomEffect_TargetDestroy(playerA);
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "target destroy", "Hill Giant");
        assertPermanentCount(playerB, "Hill Giant", 0);
        assertGraveyardCount(playerB, "Hill Giant", 1);
    "#;
    let r_cd = execute_single_java_test(
        "cd.java",
        "G153::destroy",
        "CardTestPlayerBase",
        custom_destroy,
    );
    assert_eq!(r_cd.bucket, LiveExecBucket::Pass, "{r_cd:?}");

    let run_code_java = r#"
    public class RunCodeRejectTest extends CardTestPlayerBase {
        @Test
        public void testLambda() {
            runCode("check", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, player, game) -> {
            });
            assertLife(playerA, 20);
        }
    }"#;
    let rep1 = execute_java_sources(&[("rc.java".to_owned(), run_code_java.to_owned())], None);
    let rep2 = execute_java_sources(&[("rc.java".to_owned(), run_code_java.to_owned())], None);
    assert_eq!(rep1.digest_hex, rep2.digest_hex);
    assert_eq!(rep1.bucket_counts.get("UNSUPPORTED_CALL").copied(), Some(1));
    assert_eq!(rep1.top_unsupported_calls[0].key, "unsupported_run_code");
}
