#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn supports_ai_play_step_priority_and_bounded_for_loop() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        aiPlayStep(1, PhaseStep.PRECOMBAT_MAIN, playerA);
        aiPlayPriority(1, PhaseStep.PRECOMBAT_MAIN, playerA);
        assertPermanentCount(playerA, "Forest", 1);
        for (int i = 0; i < 3; i++) {
            addCard(Zone.BATTLEFIELD, playerB, "Plains");
        }
        assertPermanentCount(playerB, "Plains", 3);
    "#;
    let res = execute_single_java_test(
        "g158_ai.java",
        "G158::ai_step_and_for",
        "CardTestPlayerBaseAI",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");
    assert_eq!(res.assertions_checked, 2);
}

#[test]
fn supports_daytime_equip_attachment_color_mana_pool_and_ternary_card() {
    let body = r#"
        boolean useBear = true;
        currentGame.setDaytime(false);
        addCard(Zone.BATTLEFIELD, playerA, "Balduvian Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Lightning Greaves");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Equip", "Balduvian Bears");
        assertAttachedTo(playerA, "Lightning Greaves", "Balduvian Bears", true);
        assertPermanentCount(playerA, useBear ? "Balduvian Bears" : "Hill Giant", 1);
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Mountain");
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {R}.");
        assertManaPool(playerA, ManaType.RED, 1);
        assertColor(playerA, "Balduvian Bears", ObjectColor.GREEN, true);
        assertColor(playerA, "Balduvian Bears", ObjectColor.RED, false);
    "#;
    let res = execute_single_java_test(
        "g158_attach.java",
        "G158::equip_color_mana",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");
    assert_eq!(res.assertions_checked, 5);
}

#[test]
fn supports_pr249_emblem_coin_speed_blitz_library_plane_and_rollback() {
    let body = r#"
        addEmblem(playerA, "Elspeth Emblem");
        setFlipCoinResult(playerA, true);
        addPlane(playerA, Planes.PLANE_HEDRON_FIELDS_OF_AGADEEM);
        addCard(Zone.LIBRARY, playerA, "Plains");
        addCard(Zone.LIBRARY, playerA, "Island");
        initLibrary();
        assertLibrary(playerA, "Island", "Plains");
        assertSpeed(playerA, 0);
        assertBlitzed("Grizzly Bears", false);
        rollbackAfterActionsStart();
        setLife(playerA, 7);
        rollbackAfterActionsEnd();
        assertLife(playerA, 20);
        checkStackObject("empty stack", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Bolt", 0);
    "#;
    let res = execute_single_java_test(
        "g158_pr249.java",
        "G158::pr249_hooks",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");
    assert_eq!(res.assertions_checked, 5);
}

#[test]
fn junit_asserts_and_honest_rejections_behave_accurately() {
    let ok_body = r#"
        int x = 4;
        Assert.assertEquals("sum ok", 4, x);
        Assert.assertTrue(true);
        Assert.assertFalse(false);
        assertLife(playerA, 20);
    "#;
    let ok_res = execute_single_java_test(
        "g158_junit.java",
        "G158::junit_ok",
        "CardTestPlayerBase",
        ok_body,
    );
    assert_eq!(ok_res.bucket, LiveExecBucket::Pass, "{ok_res:?}");

    let fail_body = r#"
        Assert.fail("boom");
    "#;
    let fail_res = execute_single_java_test(
        "g158_junit.java",
        "G158::junit_fail",
        "CardTestPlayerBase",
        fail_body,
    );
    assert_eq!(
        fail_res.bucket,
        LiveExecBucket::EngineMismatch,
        "{fail_res:?}"
    );
    assert_eq!(
        fail_res.mismatch.expect("mismatch expected").kind,
        "Assert.fail"
    );

    // Arbitrary Java predicate in Assert.assertEquals stays honestly rejected.
    let rej_body = r#"
        Assert.assertEquals(0, sim.getSavedStateSize());
    "#;
    let rej_res = execute_single_java_test(
        "g158_junit.java",
        "G158::junit_reject",
        "CardTestPlayerBase",
        rej_body,
    );
    assert_eq!(
        rej_res.bucket,
        LiveExecBucket::UnsupportedCall,
        "{rej_res:?}"
    );
    assert_eq!(
        rej_res.primary_reason,
        "unsupported_junit_expr:Assert.assertEquals"
    );
}
