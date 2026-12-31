//! Wave G178.1 integration tests for Equip/Flashback/Mana/Foretell/Manlands/Station,
//! inline `getPermanent(...)` & JUnit `Assert.assertEquals/True/False` live queries,
//! `runCode` player-parameter checks, `CardUtil.distributeValues`, and honest mismatches.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn equip_quality_restriction_and_ring_of_evos_isle_hexproof() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Ring of Evos Isle");
        addCard(Zone.BATTLEFIELD, playerA, "Elite Vanguard");
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 3);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Equip", "Elite Vanguard");
        activateAbility(1, PhaseStep.BEGIN_COMBAT, playerA, "{2}");
        setStopAt(1, PhaseStep.POSTCOMBAT_MAIN);
        execute();
        Permanent vanguard = getPermanent("Elite Vanguard", playerA);
        Assert.assertNotNull(vanguard);
        Assert.assertEquals(1, vanguard.getAttachments().size());
        Assert.assertFalse(vanguard.getAttachments().isEmpty());
        Assert.assertTrue(vanguard.getAbilities().contains(HexproofAbility.getInstance()));
        Assert.assertEquals(playerA.getId(), getPermanent("Ring of Evos Isle").getControllerId());
        Assert.assertEquals("Elite Vanguard", vanguard.getName());
    "#;
    let res = execute_single_java_test(
        "Wave178EquipRingTest.java",
        "testEquipAndRingHexproof",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn snapcaster_mage_grants_flashback_and_exiles_after_cast() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Island", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        addCard(Zone.HAND, playerA, "Snapcaster Mage");
        addCard(Zone.GRAVEYARD, playerA, "Lightning Bolt");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Snapcaster Mage", "Lightning Bolt");
        activateAbility(1, PhaseStep.POSTCOMBAT_MAIN, playerA, "Flashback", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertExileCount(playerA, "Lightning Bolt", 1);
        assertLife(playerB, 17);
    "#;
    let res = execute_single_java_test(
        "Wave178FlashbackTest.java",
        "testSnapcasterFlashback",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn junit_queries_inline_perm_negation_mana_str_and_distribute_values() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Silvercoat Lion");
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.LIBRARY, playerA, "Plains");
        addCard(Zone.LIBRARY, playerA, "Island");
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {G}");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        Assert.assertEquals(1, playerA.getManaPool().getGreen());
        Assert.assertEquals("{G}", playerA.getManaPool().getMana().toString());
        Assert.assertEquals("[{G}]", playerA.getManaAvailable(currentGame).toString());
        Assert.assertTrue(getPermanent("Silvercoat Lion").hasSubtype(SubType.CAT, currentGame));
        Assert.assertTrue(getPermanent("Silvercoat Lion").getCounters(currentGame).isEmpty());
        Assert.assertFalse(!getPermanent("Silvercoat Lion").isCreature(currentGame));
        Assert.assertEquals("Island", playerA.getLibrary().getFromTop(currentGame).getName());
        Assert.assertEquals("Plains", playerA.getLibrary().getFromBottom(currentGame).getName());
        Assert.assertEquals(1, getHandCards(playerA).size());
        Assert.assertEquals(1, currentGame.getBattlefield().getAllActivePermanents(CardType.CREATURE, currentGame).size());
        Assert.assertEquals(1, currentGame.getTurnNum());
        Assert.assertTrue(currentGame.getActivePlayerId().equals(playerA.getId()));
        Assert.assertEquals(Arrays.asList(0, 2, 4), CardUtil.distributeValues(3, 0, 4));
    "#;
    let res = execute_single_java_test(
        "Wave178JUnitQueriesTest.java",
        "testInlineQueriesAndHelpers",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn run_code_player_param_manland_and_urzas_saga_execute() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mutavault");
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{1}: Mutavault");
        runCode("gy zero", 1, PhaseStep.POSTCOMBAT_MAIN, playerA, (info, player, game) -> checkGraveyardSize(info, player, 0));
        runCode("ended false", 1, PhaseStep.POSTCOMBAT_MAIN, playerA, (info, player, game) -> Assert.assertFalse(currentGame.hasEnded()));
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        Assert.assertEquals(0, playerA.getCountersCount(CounterType.POISON));
        Permanent mv = getPermanent("Mutavault", playerA);
        Assert.assertTrue(mv.isCreature(currentGame));
        Assert.assertEquals(2, mv.getPower().getValue());
        Assert.assertEquals(2, mv.getToughness().getValue());
    "#;
    let res = execute_single_java_test(
        "Wave178ManlandRunCodeTest.java",
        "testManlandAndRunCodePlayerParam",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn new_assertions_catch_real_mismatches_honestly() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Silvercoat Lion");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        Assert.assertEquals(1, getPermanent("Silvercoat Lion").getAttachments().size());
    "#;
    let res = execute_single_java_test(
        "Wave178MismatchTest.java",
        "testAttachmentSizeMismatchHonest",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
}
