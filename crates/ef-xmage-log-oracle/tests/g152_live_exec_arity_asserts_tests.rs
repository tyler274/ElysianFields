#![forbid(unsafe_code)]
//! Wave G152.1 regression suite covering the Top 7 unblocked live-executor items:
//! 1. 6-arg `checkPlayableAbility(desc, turn, phase, player, abilityText, expected)`
//! 2. 5-arg `activateManaAbility(turn, phase, player, abilityText, count)`
//! 3. `assertTappedCount` (3-arg and 4-arg)
//! 4. Multi-term arithmetic & local `int` constants in `assertLife`
//! 5. `assertAbility` for singleton keyword abilities + honest rejection of custom abilities
//! 6. `assertType` (3-arg and 4-arg) + honest rejection of unknown card types
//! 7. 2-arg `assertExileCount(player, expected)` alongside `(cardName, expected)` and 3-arg

use ef_xmage_log_oracle::{LiveExecBucket, execute_java_sources, execute_single_java_test};

#[test]
fn supports_check_playable_six_arg_and_activate_mana_five_arg() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 3);
        addCard(Zone.HAND, playerA, "Lightning Bolt", 1);
        checkPlayableAbility("bolt castable", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Lightning Bolt", true);
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {R}", 2);
        assertTappedCount(playerA, "Mountain", true, 2);
        assertTappedCount("Mountain", false, 1);
    "#;
    let res = execute_single_java_test("g152.java", "G152::sixFive", "CardTestPlayerBase", body);
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");
    assert_eq!(res.assertions_checked, 3);

    let bad_tap_count = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {W}", 1);
        assertTappedCount("Plains", true, 2);
    "#;
    let res_bad = execute_single_java_test(
        "g152.java",
        "G152::badTap",
        "CardTestPlayerBase",
        bad_tap_count,
    );
    assert_eq!(res_bad.bucket, LiveExecBucket::EngineMismatch);
    assert_eq!(res_bad.mismatch.as_ref().unwrap().kind, "assertTappedCount");
}

#[test]
fn evaluates_multi_term_arithmetic_and_int_vars_in_assert_life() {
    let body = r#"
        int startLife = 20;
        addCard(Zone.HAND, playerA, "Shock", 2);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Shock", playerB);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Shock", playerB);
        assertLife(playerB, 20 - 2 - 2);
        assertLife(playerA, startLife);
    "#;
    let res = execute_single_java_test("math.java", "G152::math", "CardTestPlayerBase", body);
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");

    let wrong = r#"
        assertLife(playerA, 20 - 2 - 3);
    "#;
    let r_wrong = execute_single_java_test("math.java", "G152::wrong", "CardTestPlayerBase", wrong);
    assert_eq!(r_wrong.bucket, LiveExecBucket::EngineMismatch);
    assert_eq!(r_wrong.mismatch.as_ref().unwrap().expected, "15");
    assert_eq!(r_wrong.mismatch.as_ref().unwrap().actual, "20");
}

#[test]
fn asserts_real_keywords_and_types_with_honest_unknown_rejection() {
    let ok = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Serra Angel", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        assertAbility(playerA, "Serra Angel", FlyingAbility.getInstance(), true);
        assertAbility(playerA, "Serra Angel", HasteAbility.getInstance(), false);
        assertType("Serra Angel", CardType.CREATURE, true);
        assertType(playerA, "Mountain", CardType.LAND, true);
        assertType("Mountain", CardType.CREATURE, false);
    "#;
    let r_ok = execute_single_java_test("kw.java", "G152::kwOk", "CardTestPlayerBase", ok);
    assert_eq!(r_ok.bucket, LiveExecBucket::Pass, "{r_ok:?}");

    let mismatch = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        assertAbility(playerA, "Grizzly Bears", FlyingAbility.getInstance(), true);
    "#;
    let r_mm = execute_single_java_test("kw.java", "G152::kwMm", "CardTestPlayerBase", mismatch);
    assert_eq!(r_mm.bucket, LiveExecBucket::EngineMismatch);
    assert_eq!(r_mm.mismatch.as_ref().unwrap().kind, "assertAbility");

    let type_mm = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        assertType("Grizzly Bears", CardType.LAND, true);
    "#;
    let r_tmm = execute_single_java_test("kw.java", "G152::tMm", "CardTestPlayerBase", type_mm);
    assert_eq!(r_tmm.bucket, LiveExecBucket::EngineMismatch);
    assert_eq!(r_tmm.mismatch.as_ref().unwrap().kind, "assertType");

    let custom_ab = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        assertAbility(playerA, "Grizzly Bears", new CustomSpecialAbility(), false);
    "#;
    let r_cust = execute_single_java_test("kw.java", "G152::cust", "CardTestPlayerBase", custom_ab);
    assert_eq!(r_cust.bucket, LiveExecBucket::UnsupportedCall);
    assert!(
        r_cust
            .primary_reason
            .starts_with("unmodeled_ability_assert:")
    );

    let unknown_ty = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mystery Card", 1);
        assertType("Mystery Card", CardType.CREATURE, true);
    "#;
    let r_uty = execute_single_java_test("kw.java", "G152::uty", "CardTestPlayerBase", unknown_ty);
    assert_eq!(r_uty.bucket, LiveExecBucket::UnsupportedCall);
    assert!(r_uty.primary_reason.starts_with("unknown_card_type:"));
}

#[test]
fn supports_two_arg_player_assert_exile_count_and_determinism() {
    let java = r#"
    public class ExileSeatTest extends CardTestPlayerBase {
        private static final String bear = "Grizzly Bears";
        @Test
        public void testExileByPlayer() {
            addCard(Zone.BATTLEFIELD, playerB, bear, 1);
            addCard(Zone.HAND, playerA, "Swords to Plowshares", 1);
            castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Swords to Plowshares", bear);
            assertExileCount(playerB, 1);
            assertExileCount(playerA, 0);
            assertExileCount(playerB, bear, 1);
        }
    }"#;
    let sources = vec![("exile/ExileSeatTest.java".to_owned(), java.to_owned())];
    let r1 = execute_java_sources(&sources, None);
    let r2 = execute_java_sources(&sources, None);
    assert_eq!(r1.digest_hex, r2.digest_hex);
    assert_eq!(r1.bucket_counts.get("PASS").copied(), Some(1));
}
