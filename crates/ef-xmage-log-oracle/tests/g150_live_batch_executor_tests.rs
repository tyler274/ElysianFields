#![forbid(unsafe_code)]
//! Deterministic offline test suite for the Wave G150.1 Java-Test-to-IR Live Batch
//! Executor. Executes 220 clean-room synthetic parsed fixtures (zero hardcoded
//! local filesystem paths, zero greenwashing).

use ef_xmage_log_oracle::{
    LiveExecBucket, execute_java_sources, execute_single_java_test, render_live_exec_markdown,
};

fn wrap_class(class_name: &str, methods: &[String]) -> String {
    let mut s = format!("public class {class_name} extends CardTestPlayerBase {{\n");
    for m in methods {
        s.push_str(m);
        s.push('\n');
    }
    s.push_str("}\n");
    s
}

#[test]
fn executes_220_clean_room_synthetic_java_fixtures_with_zero_greenwashing() {
    let mut methods = Vec::with_capacity(220);

    // 1..=30: Lightning Bolt & Shock direct damage to playerB/playerA.
    for i in 1..=30usize {
        let (spell, dmg, target) = if i % 3 == 0 {
            ("Shock", 2, "playerB")
        } else if i % 3 == 1 {
            ("Lightning Bolt", 3, "playerB")
        } else {
            ("Lightning Bolt", 3, "playerA")
        };
        let expected_a = if target == "playerA" { 20 - dmg } else { 20 };
        let expected_b = if target == "playerB" { 20 - dmg } else { 20 };
        methods.push(format!(
            "@Test\npublic void testBurn{i}() {{\n\
             addCard(Zone.HAND, playerA, \"{spell}\", 1);\n\
             addCard(Zone.BATTLEFIELD, playerA, \"Mountain\", 1);\n\
             castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, \"{spell}\", {target});\n\
             setStopAt(1, PhaseStep.END_TURN);\n\
             execute();\n\
             assertLife(playerA, {expected_a});\n\
             assertLife(playerB, {expected_b});\n\
             assertGraveyardCount(playerA, \"{spell}\", 1);\n\
             assertHandCount(playerA, 0);\n\
             }}"
        ));
    }

    // 31..=55: Healing Salve lifegain & setLife combinations.
    for i in 1..=25i32 {
        let start = 5 + i;
        let expected = start + 3;
        methods.push(format!(
            "@Test\npublic void testLifegain{i}() {{\n\
             setLife(playerA, {start});\n\
             addCard(Zone.HAND, playerA, \"Healing Salve\", 1);\n\
             addCard(Zone.BATTLEFIELD, playerA, \"Plains\", 1);\n\
             castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, \"Healing Salve\");\n\
             setStopAt(1, PhaseStep.END_TURN);\n\
             execute();\n\
             assertLife(playerA, {expected});\n\
             assertGraveyardCount(playerA, \"Healing Salve\", 1);\n\
             }}"
        ));
    }

    // 56..=80: Giant Growth buffs & assertPowerToughness.
    let buff_creatures = [
        ("Grizzly Bears", 2, 2),
        ("Hill Giant", 3, 3),
        ("Savannah Lions", 2, 1),
        ("Squire", 1, 2),
        ("Memnite", 1, 1),
    ];
    for i in 0..25usize {
        let (cname, p, t) = buff_creatures[i % buff_creatures.len()];
        methods.push(format!(
            "@Test\npublic void testBuff{i}() {{\n\
             addCard(Zone.BATTLEFIELD, playerA, \"{cname}\", 1);\n\
             addCard(Zone.HAND, playerA, \"Giant Growth\", 1);\n\
             castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, \"Giant Growth\", \"{cname}\");\n\
             setStopAt(1, PhaseStep.END_TURN);\n\
             execute();\n\
             assertPowerToughness(playerA, \"{cname}\", {}, {});\n\
             assertPermanentCount(playerA, \"{cname}\", 1);\n\
             }}",
            p + 3,
            t + 3
        ));
    }

    // 81..=105: Targeted removal (Murder / Doom Blade / Flame Slash).
    for i in 0..25usize {
        let (spell, victim) = match i % 3 {
            0 => ("Murder", "Hill Giant"),
            1 => ("Doom Blade", "Grizzly Bears"),
            _ => ("Flame Slash", "Centaur Courser"),
        };
        methods.push(format!(
            "@Test\npublic void testRemoval{i}() {{\n\
             addCard(Zone.BATTLEFIELD, playerB, \"{victim}\", 1);\n\
             addCard(Zone.HAND, playerA, \"{spell}\", 1);\n\
             castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, \"{spell}\", \"{victim}\");\n\
             setStopAt(1, PhaseStep.END_TURN);\n\
             execute();\n\
             assertPermanentCount(playerB, \"{victim}\", 0);\n\
             assertGraveyardCount(playerB, \"{victim}\", 1);\n\
             assertGraveyardCount(playerA, \"{spell}\", 1);\n\
             }}"
        ));
    }

    // 106..=125: Board wipes (Wrath of God / Day of Judgment / Damnation).
    for i in 0..20usize {
        let wipe = match i % 3 {
            0 => "Wrath of God",
            1 => "Day of Judgment",
            _ => "Damnation",
        };
        methods.push(format!(
            "@Test\npublic void testWipe{i}() {{\n\
             addCard(Zone.BATTLEFIELD, playerA, \"Grizzly Bears\", 1);\n\
             addCard(Zone.BATTLEFIELD, playerB, \"Hill Giant\", 1);\n\
             addCard(Zone.HAND, playerA, \"{wipe}\", 1);\n\
             castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, \"{wipe}\");\n\
             setStopAt(1, PhaseStep.END_TURN);\n\
             execute();\n\
             assertPermanentCount(playerA, \"Grizzly Bears\", 0);\n\
             assertPermanentCount(playerB, \"Hill Giant\", 0);\n\
             assertGraveyardCount(playerA, 2);\n\
             assertGraveyardCount(playerB, 1);\n\
             }}"
        ));
    }

    // 126..=145: Card draw (Divination / Ancestral Recall).
    for i in 0..20usize {
        let (spell, draw) = if i % 2 == 0 {
            ("Divination", 2)
        } else {
            ("Ancestral Recall", 3)
        };
        methods.push(format!(
            "@Test\npublic void testDraw{i}() {{\n\
             addCard(Zone.LIBRARY, playerA, \"Island\", {draw});\n\
             addCard(Zone.HAND, playerA, \"{spell}\", 1);\n\
             castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, \"{spell}\");\n\
             setStopAt(1, PhaseStep.END_TURN);\n\
             execute();\n\
             assertHandCount(playerA, {draw});\n\
             assertGraveyardCount(playerA, \"{spell}\", 1);\n\
             }}"
        ));
    }

    // 146..=170: Unblocked combat (incl. Vigilance tap check on Serra Angel & Lifelink).
    let attackers = [
        ("Grizzly Bears", 2, true, 20),
        ("Hill Giant", 3, true, 20),
        ("Air Elemental", 4, true, 20),
        ("Serra Angel", 4, false, 20),
        ("Vampire Nighthawk", 2, true, 22),
    ];
    for i in 0..25usize {
        let (name, dmg, taps, life_a) = attackers[i % attackers.len()];
        methods.push(format!(
            "@Test\npublic void testCombatUnblocked{i}() {{\n\
             addCard(Zone.BATTLEFIELD, playerA, \"{name}\", 1);\n\
             attack(1, playerA, \"{name}\", playerB);\n\
             setStopAt(1, PhaseStep.END_TURN);\n\
             execute();\n\
             assertLife(playerA, {life_a});\n\
             assertLife(playerB, {});\n\
             assertTapped(playerA, \"{name}\", {taps});\n\
             }}",
            20 - dmg
        ));
    }

    // 171..=185: Blocked combat trades & land tapped checks.
    for i in 0..15usize {
        let land = ["Plains", "Island", "Swamp", "Mountain", "Forest"][i % 5];
        let tapped = i % 2 == 0;
        methods.push(format!(
            "@Test\npublic void testBlockedAndLand{i}() {{\n\
             addCard(Zone.BATTLEFIELD, playerA, \"{land}\", 1, {tapped});\n\
             addCard(Zone.BATTLEFIELD, playerA, \"Grizzly Bears\", 1);\n\
             addCard(Zone.BATTLEFIELD, playerB, \"Runeclaw Bear\", 1);\n\
             attack(1, playerA, \"Grizzly Bears\", playerB);\n\
             block(1, playerB, \"Runeclaw Bear\", \"Grizzly Bears\");\n\
             setStopAt(1, PhaseStep.END_TURN);\n\
             execute();\n\
             assertTapped(\"{land}\", {tapped});\n\
             assertGraveyardCount(playerA, \"Grizzly Bears\", 1);\n\
             assertGraveyardCount(playerB, \"Runeclaw Bear\", 1);\n\
             assertLife(playerB, 20);\n\
             }}"
        ));
    }

    // 186..=200: Deliberate ENGINE_MISMATCH fixtures (proves zero greenwashing).
    for i in 0..15usize {
        methods.push(format!(
            "@Test\npublic void testIntentionalMismatch{i}() {{\n\
             addCard(Zone.HAND, playerA, \"Lightning Bolt\", 1);\n\
             castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, \"Lightning Bolt\", playerB);\n\
             setStopAt(1, PhaseStep.END_TURN);\n\
             execute();\n\
             assertLife(playerB, 99);\n\
             }}"
        ));
    }

    // 201..=220: Deliberate UNSUPPORTED_CALL fixtures (unknown card / call / ability / no asserts).
    for i in 0..20usize {
        let body = match i % 4 {
            0 => format!(
                "@Test\npublic void testUnsupportedCard{i}() {{\n\
                 addCard(Zone.HAND, playerA, \"Mystery Relic {i}\", 1);\n\
                 castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, \"Mystery Relic {i}\");\n\
                 assertLife(playerB, 20);\n\
                 }}"
            ),
            1 => format!(
                "@Test\npublic void testUnsupportedCall{i}() {{\n\
                 addPlane(\"Unknown Plane\");\n\
                 assertLife(playerA, 20);\n\
                 }}"
            ),
            2 => format!(
                "@Test\npublic void testUnsupportedAbility{i}() {{\n\
                 addCard(Zone.BATTLEFIELD, playerA, \"Mountain\", 1);\n\
                 activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, \"{{T}}: Flip coins\");\n\
                 assertLife(playerA, 20);\n\
                 }}"
            ),
            _ => format!(
                "@Test\npublic void testNoAssertions{i}() {{\n\
                 addCard(Zone.BATTLEFIELD, playerA, \"Forest\", 1);\n\
                 setStopAt(1, PhaseStep.END_TURN);\n\
                 execute();\n\
                 }}"
            ),
        };
        methods.push(body);
    }

    assert_eq!(methods.len(), 220);
    let src = wrap_class("SyntheticParityBatchTest", &methods);
    let sources = vec![("synthetic/SyntheticParityBatchTest.java".to_owned(), src)];

    let r1 = execute_java_sources(&sources, None);
    let r2 = execute_java_sources(&sources, None);
    assert_eq!(r1.digest_hex, r2.digest_hex);
    assert_eq!(r1.tests_executed, 220);
    assert_eq!(r1.bucket_counts.get("PASS").copied(), Some(185));
    assert_eq!(r1.bucket_counts.get("ENGINE_MISMATCH").copied(), Some(15));
    assert_eq!(r1.bucket_counts.get("UNSUPPORTED_CALL").copied(), Some(20));
    assert!(!r1.top_mismatch_signatures.is_empty());
    assert!(!r1.top_unsupported_calls.is_empty());

    let md = render_live_exec_markdown(&r1);
    assert!(md.contains("# Live Batch Execution Report"));
    assert!(md.contains("ENGINE_MISMATCH"));
    assert!(md.contains("UNSUPPORTED_CALL"));
}

#[test]
fn single_test_handles_string_aliases_exile_counts_and_unknown_stats() {
    let body = r#"
        String exiledCard = "Grizzly Bears";
        addCard(Zone.EXILED, playerA, exiledCard, 2);
        assertExileCount(playerA, exiledCard, 2);
    "#;
    let res = execute_single_java_test("inline.java", "T::exile", "CardTestPlayerBase", body);
    assert_eq!(res.bucket, LiveExecBucket::Pass);
    assert_eq!(res.assertions_checked, 1);

    let unknown_pt = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Custom Unknown Creature", 1);
        assertPowerToughness(playerA, "Custom Unknown Creature", 3, 3);
    "#;
    let res_unknown =
        execute_single_java_test("inline.java", "T::pt", "CardTestPlayerBase", unknown_pt);
    assert_eq!(res_unknown.bucket, LiveExecBucket::UnsupportedCall);
    assert!(
        res_unknown
            .primary_reason
            .starts_with("unknown_card_stats:")
    );
}
