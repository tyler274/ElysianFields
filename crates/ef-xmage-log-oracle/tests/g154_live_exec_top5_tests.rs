#![forbid(unsafe_code)]
//! Wave G154.1 regression suite covering the next Top 5 live-executor blockers:
//! 1. `assertAttachedTo` (real presence check + honest mismatch when unattached)
//! 2. `checkStackSize` (live stack zone count + honest non-zero mismatch)
//! 3. `checkPT` (7-arg reusing `AssertPowerToughness`)
//! 4. `addCounters` (6-arg mutating real `PermanentState::counters`)
//! 5. Dynamic `String` aliases with modifier reordering & `ident + "@tag"` in
//!    `assertPermanentCount` / `assertGraveyardCount` / `assertHandCount`

use ef_xmage_log_oracle::{LiveExecBucket, execute_java_sources, execute_single_java_test};

#[test]
fn supports_add_counters_check_pt_and_check_stack_size() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        addCounters(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears", CounterType.P1P1, 2);
        assertCounterCount(playerA, "Grizzly Bears", CounterType.P1P1, 2);
        checkPT("buffed bear", 1, PhaseStep.END_TURN, playerA, "Grizzly Bears", 4, 4);
        checkStackSize("stack empty", 1, PhaseStep.END_TURN, playerA, 0);
    "#;
    let res = execute_single_java_test("g154.java", "G154::core", "CardTestPlayerBase", body);
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");
    assert_eq!(res.assertions_checked, 3);

    let bad_pt = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        addCounters(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears", CounterType.P1P1, 1);
        checkPT("wrong pt", 1, PhaseStep.END_TURN, playerA, "Grizzly Bears", 9, 9);
    "#;
    let r_pt = execute_single_java_test("g154.java", "G154::badPt", "CardTestPlayerBase", bad_pt);
    assert_eq!(r_pt.bucket, LiveExecBucket::EngineMismatch);
    assert_eq!(r_pt.mismatch.as_ref().unwrap().kind, "assertPowerToughness");

    let bad_stack = r#"
        checkStackSize("expects item", 1, PhaseStep.PRECOMBAT_MAIN, playerA, 1);
    "#;
    let r_st = execute_single_java_test(
        "g154.java",
        "G154::badStack",
        "CardTestPlayerBase",
        bad_stack,
    );
    assert_eq!(r_st.bucket, LiveExecBucket::EngineMismatch);
    assert_eq!(r_st.mismatch.as_ref().unwrap().kind, "checkStackSize");
}

#[test]
fn assert_attached_to_checks_presence_and_reports_honest_mismatch() {
    let ok_unattached = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        assertAttachedTo(playerA, "Sol Ring", "Grizzly Bears", false);
    "#;
    let r_ok = execute_single_java_test(
        "a.java",
        "G154::unattached",
        "CardTestPlayerBase",
        ok_unattached,
    );
    assert_eq!(r_ok.bucket, LiveExecBucket::Pass, "{r_ok:?}");

    let mismatch_attached = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        assertAttachedTo(playerA, "Sol Ring", "Grizzly Bears", true);
    "#;
    let r_mm = execute_single_java_test(
        "a.java",
        "G154::mmAttached",
        "CardTestPlayerBase",
        mismatch_attached,
    );
    assert_eq!(r_mm.bucket, LiveExecBucket::EngineMismatch);
    assert_eq!(r_mm.mismatch.as_ref().unwrap().kind, "assertAttachedTo");

    let missing_host = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring", 1);
        assertAttachedTo(playerA, "Sol Ring", "Absent Host", false);
    "#;
    let r_miss = execute_single_java_test(
        "a.java",
        "G154::missingHost",
        "CardTestPlayerBase",
        missing_host,
    );
    assert_eq!(r_miss.bucket, LiveExecBucket::UnsupportedCall);
    assert!(r_miss.primary_reason.starts_with("missing_permanent:"));
}

#[test]
fn resolves_reordered_class_consts_and_local_concat_in_zone_assertions() {
    let java = r#"
    public class AliasOrderTest extends CardTestPlayerBase {
        final static String TAGGED = BEAR + "@one";
        static private final String BEAR = "Grizzly Bears";

        @Test
        public void testOrderIndependentAliases() {
            String localTag = BEAR + "@two";
            addCard(Zone.BATTLEFIELD, playerA, TAGGED, 1);
            addCard(Zone.HAND, playerA, localTag, 1);
            assertPermanentCount(playerA, TAGGED, 1);
            assertHandCount(playerA, localTag, 1);
            assertGraveyardCount(playerA, TAGGED, 0);
        }
    }"#;
    let sources = vec![("alias/AliasOrderTest.java".to_owned(), java.to_owned())];
    let r1 = execute_java_sources(&sources, None);
    let r2 = execute_java_sources(&sources, None);
    assert_eq!(r1.digest_hex, r2.digest_hex);
    assert_eq!(r1.bucket_counts.get("PASS").copied(), Some(1));
}
