//! Tests for full MTGJSON `OracleCardSpecOverlay` streaming loader,
//! CR 712.8a front-face isolation, corpus `--filter-path`, and expanded
//! general IR execution VM behaviors in `synth_ir_bridge`.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;
use std::sync::{Mutex, MutexGuard};

use ef_mtg_rules::combat::ExtendedCombatKeywords;
use ef_mtg_rules::{
    CardDefId, CounterKind, FormatRules, GameState, KeywordAbility, ObjectId, PermanentState,
    PlayerId, TapState, ZoneContents, ZoneId, ZoneKind,
};
use ef_oracle_ability_synthesizer::{AtomicEffect, TapAction, WipeAction};
use ef_xmage_log_oracle::live_batch_executor::{
    LiveExecBucket, OracleHydration, atomic_card_specs_count, clear_atomic_card_specs,
    execute_corpus_dir_with_filter_and_hydration, execute_single_java_test_with_hydration,
    install_atomic_card_specs, load_atomic_cards_specs_reader, normalize_oracle_ascii,
};
use ef_xmage_log_oracle::synth_ir_bridge::{
    SynthExecCtx, SynthTargetParams, execute_atomic_effect, execute_immediate_flicker_ir,
    inspect_replacement_effects_ir, is_immediate_flicker_text,
};

static ATOMIC_SPEC_TEST_LOCK: Mutex<()> = Mutex::new(());

struct AtomicSpecGuard<'a> {
    _lock: MutexGuard<'a, ()>,
}

impl<'a> AtomicSpecGuard<'a> {
    fn acquire() -> Self {
        let lock = ATOMIC_SPEC_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        clear_atomic_card_specs();
        Self { _lock: lock }
    }
}

impl Drop for AtomicSpecGuard<'_> {
    fn drop(&mut self) {
        clear_atomic_card_specs();
    }
}

fn make_test_state(players: &[PlayerId]) -> GameState {
    let mut state =
        GameState::new_game(FormatRules::Standard, players.to_vec()).expect("init game");
    for &p in players {
        let bf_id = ZoneId(((u64::from(p.0) + 1) << 8) | 3);
        let gy_id = ZoneId(((u64::from(p.0) + 1) << 8) | 4);
        let hand_id = ZoneId(((u64::from(p.0) + 1) << 8) | 2);
        let _ = state.zones.insert(
            bf_id,
            ZoneContents::new(bf_id, ZoneKind::Battlefield, Some(p)),
        );
        let _ = state.zones.insert(
            gy_id,
            ZoneContents::new(gy_id, ZoneKind::Graveyard, Some(p)),
        );
        let _ = state
            .zones
            .insert(hand_id, ZoneContents::new(hand_id, ZoneKind::Hand, Some(p)));
    }
    let exile_id = ZoneId(5);
    let _ = state
        .zones
        .insert(exile_id, ZoneContents::new(exile_id, ZoneKind::Exile, None));
    state
}

struct TestBoard {
    state: GameState,
    obj_names: BTreeMap<ObjectId, String>,
    obj_owners: BTreeMap<ObjectId, PlayerId>,
    obj_keywords: BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_keyword_names: BTreeMap<ObjectId, BTreeSet<String>>,
    obj_ext_keywords: BTreeMap<ObjectId, ExtendedCombatKeywords>,
    obj_is_token: BTreeSet<ObjectId>,
    next_oid: u64,
}

impl TestBoard {
    fn new(players: &[PlayerId], next_oid: u64) -> Self {
        Self {
            state: make_test_state(players),
            obj_names: BTreeMap::new(),
            obj_owners: BTreeMap::new(),
            obj_keywords: BTreeMap::new(),
            obj_keyword_names: BTreeMap::new(),
            obj_ext_keywords: BTreeMap::new(),
            obj_is_token: BTreeSet::new(),
            next_oid,
        }
    }

    fn insert_perm(
        &mut self,
        oid: ObjectId,
        name: &str,
        controller: PlayerId,
        stats: Option<(i32, i32)>,
    ) {
        let (is_creature, power, toughness) = stats.map_or((false, 0, 0), |(p, t)| (true, p, t));
        let bf_id = ZoneId(((u64::from(controller.0) + 1) << 8) | 3);
        self.state
            .zones
            .entry(bf_id)
            .or_insert_with(|| ZoneContents::new(bf_id, ZoneKind::Battlefield, Some(controller)))
            .push_top(oid);
        let _ = self.state.permanents.insert(
            oid,
            PermanentState {
                object_id: oid,
                card_def_id: CardDefId::new(name),
                controller,
                owner: controller,
                tapped_state: TapState::Untapped,
                counters: BTreeMap::new(),
                power,
                toughness,
                marked_damage: 0,
                is_creature,
            },
        );
        let _ = self.obj_names.insert(oid, name.to_owned());
        let _ = self.obj_owners.insert(oid, controller);
    }

    fn as_ctx(&mut self) -> SynthExecCtx<'_> {
        SynthExecCtx {
            state: &mut self.state,
            next_oid: &mut self.next_oid,
            obj_names: &mut self.obj_names,
            obj_owners: &mut self.obj_owners,
            obj_keywords: &mut self.obj_keywords,
            obj_keyword_names: &mut self.obj_keyword_names,
            obj_ext_keywords: &mut self.obj_ext_keywords,
            obj_is_token: &mut self.obj_is_token,
            eot_pt_deltas: None,
        }
    }
}

#[test]
fn streaming_loader_handles_multiface_cr712_8a_unicode_and_wildcard_pt() {
    let fixture = r#"{
        "meta": {"date": "2027-01-01", "version": "5.3.0"},
        "data": {
            "Synthetic Vanguard": [{
                "name": "Synthetic Vanguard",
                "manaCost": "{2}{W}",
                "manaValue": 3.0,
                "supertypes": ["Legendary"],
                "types": ["Creature"],
                "subtypes": ["Soldier"],
                "type": "Legendary Creature \u2014 Soldier",
                "power": "*",
                "toughness": "4",
                "colors": ["W"],
                "colorIdentity": ["W"],
                "keywords": ["Vigilance"],
                "text": "Vigilance\nChoose one \u2014\n\u2022 Gain 2 life.\n\u2022 Draw a card.",
                "foreignData": [{"language": "Japanese", "name": "ignored"}],
                "identifiers": {"scryfallId": "ignored"},
                "legalities": {"standard": "Legal"}
            }],
            "Alpha Aspect // Omega Form": [
                {
                    "name": "Alpha Aspect // Omega Form",
                    "faceName": "Alpha Aspect",
                    "side": "a",
                    "manaCost": "{1}{U}",
                    "manaValue": 2.0,
                    "types": ["Creature"],
                    "subtypes": ["Wizard"],
                    "power": "1",
                    "toughness": "3",
                    "colors": ["U"],
                    "colorIdentity": ["U", "R"],
                    "keywords": ["Flying"],
                    "text": "Flying\nAlpha front ability."
                },
                {
                    "name": "Alpha Aspect // Omega Form",
                    "faceName": "Omega Form",
                    "side": "b",
                    "manaCost": "{2}{R}",
                    "manaValue": 3.0,
                    "types": ["Enchantment"],
                    "subtypes": [],
                    "colors": ["R"],
                    "colorIdentity": ["U", "R"],
                    "keywords": ["Haste"],
                    "text": "Omega back secret text."
                }
            ]
        }
    }"#;

    let (map, count) = load_atomic_cards_specs_reader(Cursor::new(fixture)).expect("valid json");
    assert_eq!(count, 2);

    let vanguard = map.get("synthetic vanguard").expect("vanguard indexed");
    assert_eq!(vanguard.mana_cost.as_deref(), Some("{2}{W}"));
    assert_eq!(vanguard.mana_value, Some(3));
    assert_eq!(vanguard.supertypes, vec!["Legendary"]);
    assert_eq!(vanguard.card_types, vec!["Creature"]);
    assert_eq!(vanguard.subtypes, vec!["SOLDIER"]);
    assert_eq!(vanguard.power, None, "wildcard '*' must parse as None");
    assert_eq!(vanguard.toughness, Some(4));
    assert_eq!(vanguard.keywords, vec!["Vigilance"]);
    assert!(vanguard.oracle_text.is_ascii());
    assert!(vanguard.oracle_text.contains("Choose one -"));
    assert!(vanguard.oracle_text.contains("* Gain 2 life."));

    let full = map
        .get("alpha aspect // omega form")
        .expect("full multiface key indexed");
    assert!(full.is_double_faced);
    assert_eq!(full.alt_faces.len(), 1);
    assert!(full.oracle_text.contains("Alpha front ability."));
    assert!(
        !full.oracle_text.contains("Omega back secret text."),
        "CR 712.8a: front face oracle text must stay isolated from back face"
    );
    assert_eq!(full.alt_faces[0].name, "Omega Form");
    assert_eq!(full.alt_faces[0].card_types, vec!["Enchantment"]);
    assert!(
        full.alt_faces[0]
            .oracle_text
            .contains("Omega back secret text.")
    );

    let front = map.get("alpha aspect").expect("front face indexed");
    assert_eq!(front.power, Some(1));
    assert_eq!(front.toughness, Some(3));
    let back = map.get("omega form").expect("back face indexed");
    assert_eq!(back.card_types, vec!["Enchantment"]);
    assert!(back.oracle_text.contains("Omega back secret text."));
}

#[test]
fn normalize_oracle_ascii_strips_unicode_punctuation() {
    let raw = "Urza\u{2019}s charm \u{2014} \u{201c}choose\u{201d} \u{2022} \u{2212}1\u{00a0}hp";
    let norm = normalize_oracle_ascii(raw);
    assert!(norm.is_ascii());
    assert_eq!(norm, "Urza's charm - \"choose\" * -1 hp");
}

#[test]
fn installed_overlay_materializes_unknown_card_in_live_executor() {
    let _guard = AtomicSpecGuard::acquire();
    let fixture = r#"{
        "data": {
            "Unlisted Test Sentinel": [{
                "name": "Unlisted Test Sentinel",
                "manaCost": "{1}{G}",
                "manaValue": 2.0,
                "types": ["Creature"],
                "subtypes": ["Elf"],
                "power": "3",
                "toughness": "4",
                "colors": ["G"],
                "colorIdentity": ["G"],
                "keywords": ["Reach"],
                "text": "Reach"
            }]
        }
    }"#;
    let (specs, n) = load_atomic_cards_specs_reader(Cursor::new(fixture)).expect("valid fixture");
    assert_eq!(n, 1);
    install_atomic_card_specs(specs);
    assert_eq!(atomic_card_specs_count(), 1);

    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Unlisted Test Sentinel");
        setStopAt(1, PhaseStep.PRECOMBAT_MAIN);
        execute();
        assertPermanentCount(playerA, "Unlisted Test Sentinel", 1);
        assertPowerToughness(playerA, "Unlisted Test Sentinel", 3, 4);
        assertAbility(playerA, "Unlisted Test Sentinel", ReachAbility.getInstance(), true);
    "#;
    let legacy_hydration: BTreeMap<String, OracleHydration> = BTreeMap::new();
    let res = execute_single_java_test_with_hydration(
        "synthetic/OverlayTest.java",
        "OverlayTest::materializesUnknownCard",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &legacy_hydration,
    );
    assert_eq!(
        res.bucket,
        LiveExecBucket::Pass,
        "expected PASS via AtomicCards overlay, got {:?} ({})",
        res.bucket,
        res.primary_reason
    );
}

#[test]
fn legacy_three_field_oracle_hydration_remains_compatible() {
    let h = OracleHydration {
        oracle_text: "Flying".to_owned(),
        keywords: vec!["Flying".to_owned()],
        subtypes: vec!["ANGEL".to_owned()],
    };
    assert_eq!(h.oracle_text, "Flying");
    assert_eq!(h.keywords, vec!["Flying"]);
    assert_eq!(h.subtypes, vec!["ANGEL"]);
}

#[test]
fn filter_path_keeps_only_matching_relative_java_files() {
    let base = std::env::temp_dir().join(format!("ef_g230_1_filter_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("AI")).expect("mkdir AI");
    std::fs::create_dir_all(base.join("Other")).expect("mkdir Other");

    let sample = r#"
        public class SampleTest extends CardTestPlayerBase {
            @Test
            public void testLife() {
                setStrictChooseMode(true);
                setStopAt(1, PhaseStep.PRECOMBAT_MAIN);
                execute();
                assertLife(playerA, 20);
            }
        }
    "#;
    std::fs::write(base.join("AI/SampleTest.java"), sample).expect("write AI");
    std::fs::write(base.join("Other/SkipTest.java"), sample).expect("write Other");

    let report =
        execute_corpus_dir_with_filter_and_hydration(&base, None, Some("AI/"), &BTreeMap::new())
            .expect("corpus run");
    let _ = std::fs::remove_dir_all(&base);

    assert_eq!(report.files_scanned, 1);
    assert_eq!(report.tests_executed, 1);
}

#[test]
fn synth_vm_multi_target_tap_respects_target_player_and_exclusions() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let players = [p1, p2, p3];
    let mut board = TestBoard::new(&players, 100);
    board.insert_perm(ObjectId(1), "OwnBear", p1, Some((2, 2)));
    board.insert_perm(ObjectId(2), "P2Bear", p2, Some((2, 2)));
    board.insert_perm(ObjectId(3), "P3Bear", p3, Some((2, 2)));

    let params = SynthTargetParams {
        controller: p1,
        opp: p2,
        players: &players,
        source_oid: Some(ObjectId(1)),
        target_perm: None,
        target_player: Some(p2),
        target_card: None,
    };
    let mut ctx = board.as_ctx();

    // Fail-closed on excluded modifier.
    let excluded = AtomicEffect::TapOrUntap {
        action: TapAction::Tap,
        target: "all untapped creatures your opponents control".to_owned(),
    };
    assert!(!execute_atomic_effect(&excluded, &params, &mut ctx));

    // Only player 2's creature should tap when targeting `target opponent`.
    let tap_target_opp = AtomicEffect::TapOrUntap {
        action: TapAction::Tap,
        target: "all creatures target opponent controls".to_owned(),
    };
    assert!(execute_atomic_effect(&tap_target_opp, &params, &mut ctx));
    assert_eq!(
        ctx.state.permanents[&ObjectId(1)].tapped_state,
        TapState::Untapped
    );
    assert_eq!(
        ctx.state.permanents[&ObjectId(2)].tapped_state,
        TapState::Tapped
    );
    assert_eq!(
        ctx.state.permanents[&ObjectId(3)].tapped_state,
        TapState::Untapped
    );
}

#[test]
fn synth_vm_board_wipe_bounce_grant_self_exile_flicker_and_replacements() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let players = [p1, p2];
    let mut board = TestBoard::new(&players, 200);
    board.insert_perm(ObjectId(10), "OwnCreature", p1, Some((2, 2)));
    board.insert_perm(ObjectId(11), "OppCreature", p2, Some((3, 3)));
    board.insert_perm(ObjectId(12), "IndestructibleRelic", p1, None);
    let _ = board
        .obj_ext_keywords
        .insert(ObjectId(12), ExtendedCombatKeywords::INDESTRUCTIBLE);

    // Give OwnCreature damage, tap it, and add a +1/+1 counter to test flicker reset.
    if let Some(p) = board.state.permanents.get_mut(&ObjectId(10)) {
        p.tapped_state = TapState::Tapped;
        p.marked_damage = 1;
        let _ = p.counters.insert(CounterKind::PlusOnePlusOne, 2);
    }

    let params = SynthTargetParams {
        controller: p1,
        opp: p2,
        players: &players,
        source_oid: Some(ObjectId(10)),
        target_perm: None,
        target_player: None,
        target_card: None,
    };
    let mut ctx = board.as_ctx();

    assert!(is_immediate_flicker_text(
        "exile target creature, then return it to the battlefield under its owner's control."
    ));
    assert!(!is_immediate_flicker_text(
        "exile target creature. return it to the battlefield at the beginning of the next end step."
    ));
    assert!(execute_immediate_flicker_ir(ObjectId(10), &mut ctx));
    assert_eq!(
        ctx.state.permanents[&ObjectId(10)].tapped_state,
        TapState::Untapped
    );
    assert_eq!(ctx.state.permanents[&ObjectId(10)].marked_damage, 0);
    assert!(ctx.state.permanents[&ObjectId(10)].counters.is_empty());

    // Team keyword grant.
    let grant = AtomicEffect::GrantAbility {
        target: "creatures you control".to_owned(),
        ability: "flying".to_owned(),
    };
    assert!(execute_atomic_effect(&grant, &params, &mut ctx));
    assert!(ctx.obj_keyword_names[&ObjectId(10)].contains("flying"));
    assert!(!ctx.obj_keyword_names.contains_key(&ObjectId(11)));

    // Destroy all permanents respects indestructible.
    let wipe_all = AtomicEffect::BoardWipe {
        filter: "all permanents".to_owned(),
        action: WipeAction::Destroy,
        cant_regenerate: false,
    };
    assert!(execute_atomic_effect(&wipe_all, &params, &mut ctx));
    assert!(!ctx.state.permanents.contains_key(&ObjectId(10)));
    assert!(!ctx.state.permanents.contains_key(&ObjectId(11)));
    assert!(ctx.state.permanents.contains_key(&ObjectId(12)));

    // Self-exile via `ExileTarget`.
    let self_params = SynthTargetParams {
        controller: p1,
        opp: p2,
        players: &players,
        source_oid: Some(ObjectId(12)),
        target_perm: None,
        target_player: None,
        target_card: None,
    };
    let exile_self = AtomicEffect::ExileTarget {
        target: "this permanent".to_owned(),
    };
    assert!(execute_atomic_effect(&exile_self, &self_params, &mut ctx));
    assert!(!ctx.state.permanents.contains_key(&ObjectId(12)));

    // Replacement summary inspection.
    let rep = inspect_replacement_effects_ir(
        "Test Shrine",
        "Land",
        "Test Shrine enters tapped.\nTest Shrine enters with two +1/+1 counters on it.",
    );
    assert!(rep.enters_tapped);
}

#[test]
fn m1_planeswalker_overlay_seeds_starting_loyalty_counters() {
    let _guard = AtomicSpecGuard::acquire();
    let fixture = r#"{
        "data": {
            "Unlisted Test Walker": [{
                "name": "Unlisted Test Walker",
                "manaCost": "{2}{U}{U}",
                "manaValue": 4.0,
                "supertypes": ["Legendary"],
                "types": ["Planeswalker"],
                "subtypes": ["Testwalker"],
                "loyalty": "5",
                "colors": ["U"],
                "colorIdentity": ["U"],
                "text": "[+1]: Draw a card."
            }]
        }
    }"#;
    let (specs, n) = load_atomic_cards_specs_reader(Cursor::new(fixture)).expect("valid fixture");
    assert_eq!(n, 1);
    install_atomic_card_specs(specs);

    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Unlisted Test Walker");
        setStopAt(1, PhaseStep.PRECOMBAT_MAIN);
        execute();
        assertPermanentCount(playerA, "Unlisted Test Walker", 1);
        assertCounterCount(playerA, "Unlisted Test Walker", CounterType.LOYALTY, 5);
    "#;
    let res = execute_single_java_test_with_hydration(
        "synthetic/WalkerLoyaltyTest.java",
        "WalkerLoyaltyTest::seedsOverlayLoyalty",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &BTreeMap::new(),
    );
    assert_eq!(
        res.bucket,
        LiveExecBucket::Pass,
        "expected PASS for planeswalker starting loyalty, got {:?} ({})",
        res.bucket,
        res.primary_reason
    );
}

#[test]
fn m2_multiface_uses_face_mana_value_and_combines_split_characteristics() {
    let fixture = r#"{
        "data": {
            "Spark // Chill": [
                {
                    "name": "Spark // Chill",
                    "faceName": "Spark",
                    "side": "a",
                    "layout": "split",
                    "manaCost": "{1}{R}",
                    "manaValue": 4.0,
                    "faceManaValue": 2.0,
                    "types": ["Instant"],
                    "colors": ["R"],
                    "colorIdentity": ["R", "U"],
                    "text": "Spark deals 2 damage."
                },
                {
                    "name": "Spark // Chill",
                    "faceName": "Chill",
                    "side": "b",
                    "layout": "split",
                    "manaCost": "{1}{U}",
                    "manaValue": 4.0,
                    "faceManaValue": 2.0,
                    "types": ["Sorcery"],
                    "colors": ["U"],
                    "colorIdentity": ["R", "U"],
                    "text": "Draw a card."
                }
            ],
            "Roam // Burn": [
                {
                    "name": "Roam // Burn",
                    "faceName": "Roam",
                    "side": "a",
                    "layout": "adventure",
                    "manaCost": "{2}{R}",
                    "manaValue": 3.0,
                    "faceManaValue": 3.0,
                    "types": ["Creature"],
                    "subtypes": ["Giant"],
                    "power": "4",
                    "toughness": "3",
                    "colors": ["R"],
                    "colorIdentity": ["R"],
                    "text": "Creature front."
                },
                {
                    "name": "Roam // Burn",
                    "faceName": "Burn",
                    "side": "b",
                    "layout": "adventure",
                    "manaCost": "{1}{R}",
                    "manaValue": 3.0,
                    "faceManaValue": 2.0,
                    "types": ["Instant"],
                    "subtypes": ["Adventure"],
                    "colors": ["R"],
                    "colorIdentity": ["R"],
                    "text": "Adventure back."
                }
            ],
            "Seeker // Flyer": [
                {
                    "name": "Seeker // Flyer",
                    "faceName": "Seeker",
                    "side": "a",
                    "layout": "transform",
                    "manaCost": "{U}",
                    "manaValue": 1.0,
                    "faceManaValue": 1.0,
                    "types": ["Creature"],
                    "power": "1",
                    "toughness": "1",
                    "colors": ["U"],
                    "colorIdentity": ["U"],
                    "text": "Front face."
                },
                {
                    "name": "Seeker // Flyer",
                    "faceName": "Flyer",
                    "side": "b",
                    "layout": "transform",
                    "manaValue": 1.0,
                    "faceManaValue": 0.0,
                    "types": ["Creature"],
                    "power": "3",
                    "toughness": "2",
                    "colors": ["U"],
                    "colorIdentity": ["U"],
                    "keywords": ["Flying"],
                    "text": "Flying"
                }
            ]
        }
    }"#;

    let (map, count) = load_atomic_cards_specs_reader(Cursor::new(fixture)).expect("valid json");
    assert_eq!(count, 3);

    // Split combined full key per CR 709.4 / 709.4b.
    let split_full = map.get("spark // chill").expect("split full key");
    assert_eq!(split_full.mana_value, Some(4));
    assert_eq!(split_full.card_types, vec!["Instant", "Sorcery"]);
    assert_eq!(split_full.colors, vec!["R", "U"]);
    assert!(split_full.oracle_text.contains("Spark deals 2 damage."));
    assert!(split_full.oracle_text.contains("Draw a card."));

    // Split individual halves use faceManaValue per CR 709.3b.
    assert_eq!(map["spark"].mana_value, Some(2));
    assert_eq!(map["chill"].mana_value, Some(2));
    assert_eq!(map["spark"].card_types, vec!["Instant"]);
    assert_eq!(map["chill"].card_types, vec!["Sorcery"]);

    // Adventure keeps full key front-only (CR 715.3c) and back half uses faceManaValue (CR 715.3b).
    let adv_full = map.get("roam // burn").expect("adventure full key");
    assert_eq!(adv_full.mana_value, Some(3));
    assert_eq!(adv_full.card_types, vec!["Creature"]);
    assert!(!adv_full.oracle_text.contains("Adventure back."));
    assert_eq!(map["burn"].mana_value, Some(2));

    // Transform back face with no manaCost uses front-face manaValue (CR 712.8e).
    assert_eq!(map["flyer"].mana_value, Some(1));
}

#[test]
fn m3_flicker_exiles_tokens_and_resets_controller_and_eot_deltas() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let players = [p1, p2];
    let mut board = TestBoard::new(&players, 300);

    // Stolen non-token permanent controlled by p2, owned by p1.
    board.insert_perm(ObjectId(20), "BorrowedBear", p2, Some((2, 2)));
    if let Some(p) = board.state.permanents.get_mut(&ObjectId(20)) {
        p.owner = p1;
        p.tapped_state = TapState::Tapped;
        p.marked_damage = 1;
        let _ = p.counters.insert(CounterKind::PlusOnePlusOne, 2);
    }

    // Token creature controlled by p1.
    board.insert_perm(ObjectId(21), "SoldierToken", p1, Some((1, 1)));
    let _ = board.obj_is_token.insert(ObjectId(21));

    let mut deltas = vec![(ObjectId(20), 3, 3), (ObjectId(21), 1, 1)];
    let mut ctx = SynthExecCtx {
        state: &mut board.state,
        next_oid: &mut board.next_oid,
        obj_names: &mut board.obj_names,
        obj_owners: &mut board.obj_owners,
        obj_keywords: &mut board.obj_keywords,
        obj_keyword_names: &mut board.obj_keyword_names,
        obj_ext_keywords: &mut board.obj_ext_keywords,
        obj_is_token: &mut board.obj_is_token,
        eot_pt_deltas: Some(&mut deltas),
    };

    assert!(!is_immediate_flicker_text(
        "exile target creature, then return it to the battlefield tapped."
    ));

    // Non-token flicker resets tapped, damage, counters, EOT deltas, and controller -> owner.
    assert!(execute_immediate_flicker_ir(ObjectId(20), &mut ctx));
    let perm = &ctx.state.permanents[&ObjectId(20)];
    assert_eq!(perm.controller, p1);
    assert_eq!(perm.owner, p1);
    assert_eq!(perm.tapped_state, TapState::Untapped);
    assert_eq!(perm.marked_damage, 0);
    assert!(perm.counters.is_empty());
    let p1_bf = ZoneId(((u64::from(p1.0) + 1) << 8) | 3);
    let p2_bf = ZoneId(((u64::from(p2.0) + 1) << 8) | 3);
    assert!(ctx.state.zones[&p1_bf].objects().contains(&ObjectId(20)));
    assert!(!ctx.state.zones[&p2_bf].objects().contains(&ObjectId(20)));

    // Token flicker removes the token and its metadata (CR 111.7 / 111.8).
    assert!(execute_immediate_flicker_ir(ObjectId(21), &mut ctx));
    assert!(!ctx.state.permanents.contains_key(&ObjectId(21)));
    assert!(!ctx.obj_is_token.contains(&ObjectId(21)));
    assert!(!ctx.obj_names.contains_key(&ObjectId(21)));
    assert!(!ctx.state.zones[&p1_bf].objects().contains(&ObjectId(21)));
    assert!(deltas.is_empty());
}
