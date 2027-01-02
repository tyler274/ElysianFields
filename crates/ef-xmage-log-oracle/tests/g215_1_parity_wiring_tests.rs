//! Wave G215.1 integration tests for parity wiring:
//! 1. Pathway `{W}`/`{G}` accuracy, exact `stampede surfer` Oracle text, and
//!    split/aftermath combined off-stack mana values (CR 709.4b).
//! 2. `HYDRATED_EXT_CARDS` wired into `live_batch_executor`.
//! 3. `inline_private_helpers`, `lower_assert_true_expr`,
//!    `lower_safe_run_code_lambda`, and `parse_xmage_java_test` integer
//!    expression argument lowering.
//! 4. `G208.1` `LeavesBattlefield` trigger and `DiesExileInstead` replacement
//!    wiring in `synth_ir_bridge` and `live_batch_executor`.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::combat::ExtendedCombatKeywords;
use ef_mtg_rules::{FormatRules, GameState, ObjectId, PlayerId};
use ef_xmage_log_oracle::live_batch_executor::{
    LiveExecBucket, execute_java_sources, execute_single_java_test,
};
use ef_xmage_log_oracle::staple_card_specs::lookup_hydrated_card_spec;
use ef_xmage_log_oracle::staple_card_specs::staple_card_specs_ext::HYDRATED_EXT_CARDS;
use ef_xmage_log_oracle::synth_ir_bridge::{
    SynthExecCtx, SynthTargetParams, execute_ltb_triggers_ir, has_broad_dies_exile_replacement_ir,
    has_self_dies_exile_replacement_ir,
};
use ef_xmage_log_oracle::xmage_dsl::parse_xmage_java_test;

#[test]
fn ext_specs_pathway_colors_stampede_surfer_and_split_mvs() {
    let branchloft = lookup_hydrated_card_spec("branchloft pathway").expect("branchloft");
    assert_eq!(branchloft.oracle_text, "{T}: Add {W}.");
    let boulderloft = lookup_hydrated_card_spec("boulderloft pathway").expect("boulderloft");
    assert_eq!(boulderloft.oracle_text, "{T}: Add {G}.");

    let surfer = lookup_hydrated_card_spec("stampede surfer").expect("stampede surfer");
    assert!(surfer.oracle_text.contains("2/2 green Boar creature token"));
    assert!(
        surfer
            .oracle_text
            .contains("tapped and attacking that opponent")
    );

    let expected_mvs = [
        ("boom // bust", 8),
        ("rags // riches", 11),
        ("life // death", 3),
        ("expansion // explosion", 6),
        ("discovery // dispersal", 6),
        ("order // chaos", 7),
        ("wax // wane", 2),
        ("failure // comply", 3),
        ("farm // market", 6),
        ("pain // suffering", 5),
        ("odds // ends", 7),
        ("bound // determined", 7),
        ("catch // release", 9),
        ("carnival // carnage", 5),
        ("driven // despair", 4),
        ("push // pull", 8),
        ("flotsam // jetsam", 8),
    ];
    for (name, mv) in expected_mvs {
        let spec = HYDRATED_EXT_CARDS
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("missing split card: {name}"));
        assert_eq!(spec.mana_value, mv, "wrong combined MV for {name}");
    }
}

#[test]
fn hydrated_ext_cards_wired_into_live_executor() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Branchloft Pathway", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Boulderloft Pathway", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Knight of Malice", 1);
        execute();
        assertPermanentCount(playerA, "Knight of Malice", 1);
        assertPowerToughness(playerA, "Knight of Malice", 2, 2);
        checkPlayableAbility("can tap white", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {W}", true);
        checkPlayableAbility("can tap green", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {G}", true);
    "#;
    let res = execute_single_java_test(
        "Wave215ExtCardsTest.java",
        "testExtCardsHydrated",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn dsl_helpers_assert_true_run_code_and_int_expr_lowering() {
    let src = r#"
        public class Wave215HelperTest extends CardTestPlayerBase {
            private void checkLife(int lost) {
                assertLife(playerB, 20 - lost);
            }
            @Test
            public void testInlinedHelperAndSafeRunCode() {
                addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
                addCard(Zone.HAND, playerA, "Lightning Bolt");
                castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
                setStopAt(1, PhaseStep.END_TURN);
                runCode("verify", 1, PhaseStep.END_TURN, playerA, (info, p, g) -> {
                    Assert.assertTrue(playerB.getLife() == 17);
                });
                execute();
                checkLife(3);
            }
        }
    "#;
    let report = execute_java_sources(
        &[("Wave215HelperTest.java".to_owned(), src.to_owned())],
        None,
    );
    assert_eq!(
        report.bucket_counts.get("PASS").copied().unwrap_or(0),
        1,
        "report={report:?}"
    );

    let expr_src = r#"
        public class Wave215ExprTest extends CardTestPlayerBase {
            @Test
            public void testDirectIntExprArg() {
                int x = 2;
                addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
                castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
                assertLife(playerB, 20 - (x + 1));
            }
        }
    "#;
    let trace = parse_xmage_java_test(expr_src).expect("parse expr");
    let life_assert = format!("{:?}", trace.assertions);
    assert!(
        life_assert.contains("17"),
        "expected evaluated 17 in {life_assert}"
    );
}

#[test]
fn g208_ltb_triggers_and_dies_exile_replacements_execute() {
    let players = [PlayerId(0), PlayerId(1)];
    let mut state = GameState::new_game(FormatRules::Commander, players.to_vec()).expect("game");
    let mut next_oid = 10u64;
    let mut obj_names = BTreeMap::new();
    let mut obj_owners = BTreeMap::new();
    let mut obj_is_token = BTreeSet::new();
    let mut obj_keywords = BTreeMap::new();
    let mut obj_keyword_names = BTreeMap::new();
    let mut obj_ext_keywords: BTreeMap<ObjectId, ExtendedCombatKeywords> = BTreeMap::new();
    let params = SynthTargetParams {
        controller: PlayerId(0),
        opp: PlayerId(1),
        players: &players,
        source_oid: Some(ObjectId(1)),
        target_player: None,
        target_perm: None,
        target_card: None,
    };
    let mut ctx = SynthExecCtx {
        next_oid: &mut next_oid,
        state: &mut state,
        obj_names: &mut obj_names,
        obj_owners: &mut obj_owners,
        obj_is_token: &mut obj_is_token,
        obj_keywords: &mut obj_keywords,
        obj_keyword_names: &mut obj_keyword_names,
        obj_ext_keywords: &mut obj_ext_keywords,
        eot_pt_deltas: None,
    };

    let applied = execute_ltb_triggers_ir(
        "Departure Herald",
        "Creature",
        "When this creature leaves the battlefield, you gain 3 life.",
        &params,
        &mut ctx,
    );
    assert!(applied >= 1);
    assert_eq!(state.players[&PlayerId(0)].life, 43);

    assert!(has_self_dies_exile_replacement_ir(
        "Ember Vessel",
        "Creature",
        "If this creature would die, exile it instead."
    ));
    assert!(!has_self_dies_exile_replacement_ir(
        "Other Clause",
        "Enchantment",
        "If a creature an opponent controls would die, exile it instead."
    ));
    assert!(has_broad_dies_exile_replacement_ir(
        "Void Seal",
        "Enchantment",
        "If a card or token would be put into a graveyard from anywhere, exile it instead."
    ));
    assert!(!has_broad_dies_exile_replacement_ir(
        "Conditional Void",
        "Enchantment",
        "If a creature with flying would die, exile it instead."
    ));
}
