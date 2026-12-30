//! Wave G167.3 tests: mana color preference & multi-pip parsing, hydrated
//! CheckPlayableAbility & @tag matching, Equip cost disambiguation, and
//! CastSpell detached Aura cleanup on destroy-all-creatures.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn mana_ability_prefers_matching_color_and_respects_multi_pips() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring", 1);
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {R}");
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {C}{C}");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertTappedCount("Mountain", true, 1);
        assertTappedCount("Forest", false, 1);
        assertTappedCount("Sol Ring", true, 1);
    "#;
    let res = execute_single_java_test(
        "ManaTest.java",
        "testColorPreferenceAndMultiPip",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}

#[test]
fn check_playable_ability_and_cast_spell_handle_card_tags() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        addCard(Zone.HAND, playerA, "Lightning Bolt@a", 1);
        checkPlayableAbility("bolt", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Lightning Bolt", true);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertHandCount(playerA, "Lightning Bolt", 0);
        assertGraveyardCount(playerA, "Lightning Bolt", 1);
        assertLife(playerB, 17);
    "#;
    let res = execute_single_java_test(
        "TagTest.java",
        "testTaggedHandAndCast",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}

#[test]
fn equip_disambiguates_multiple_equipment_by_cost() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 6);
        addCard(Zone.BATTLEFIELD, playerA, "Swiftfoot Boots", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Sword of Feast and Famine", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Equip {2}", "Grizzly Bears^alt");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertPowerToughness(playerA, "Grizzly Bears", 4, 4);
    "#;
    let res = execute_single_java_test(
        "EquipDisambigTest.java",
        "testEquipByCost",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}

#[test]
fn cast_spell_cleans_up_detached_aura_on_destroy_all_creatures() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 4);
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears", 1);
        addCard(Zone.HAND, playerB, "Rancor", 1);
        addCard(Zone.HAND, playerA, "Wrath of God", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerB, "Rancor", "Grizzly Bears");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Wrath of God");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertPermanentCount(playerB, "Rancor", 0);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
        assertGraveyardCount(playerB, "Rancor", 1);
    "#;
    let res = execute_single_java_test(
        "WrathAuraTest.java",
        "testWrathDetachesAura",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}
