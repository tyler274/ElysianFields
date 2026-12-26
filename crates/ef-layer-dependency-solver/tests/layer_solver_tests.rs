//! Integration test suite verifying CR 613.1–613.11 layers, CR 613.8 dependencies,
//! canonical judge stress fixtures, cycle breaking, CDA ordering, and determinism.

use std::collections::BTreeSet;

use ef_layer_dependency_solver::{
    BoardCondition, BoardState, Color, ColorSet, ContinuousEffect, CounterKind, DependencyReason,
    EffectOperation, GameObject, Layer, LayerDependencySolverReport, LayerSolverError,
    ObjectFilter, PlayerState, blood_moon_and_urborg, dress_down_and_magus_of_the_moon,
    dryad_and_blood_moon, fixtures::ids, humility_and_opalescence,
    multi_layer_three_way_cycle_stress, mycosynth_lattice_and_march_of_the_machines,
    objects_share_color, painters_servant_and_grindstone, run_layer_dependency_solver_showcase,
    run_layer_dependency_solver_showcase_json, solve_layers, three_way_layer4_cycle,
    yixlid_jailer_and_humility_auras,
};

#[test]
fn humility_then_opalescence_timestamps() {
    let f = humility_and_opalescence(10, 20);
    let r = solve_layers(&f.board, &f.effects).expect("solve should succeed");

    let hum = &r.board.objects[&ids::HUMILITY];
    let arena = &r.board.objects[&ids::ENCHANTMENT_3MV];
    let bears = &r.board.objects[&ids::GRIZZLY_BEARS];
    let opal = &r.board.objects[&ids::OPALESCENCE];

    assert!(hum.is_card_type("Creature"));
    assert!(
        hum.abilities.is_empty(),
        "Humility loses its own ability in L6"
    );
    assert_eq!((hum.power, hum.toughness), (4, 4));
    assert_eq!((arena.power, arena.toughness), (3, 3));
    assert!(arena.abilities.is_empty());
    assert_eq!((bears.power, bears.toughness), (1, 1));
    assert!(bears.abilities.is_empty());
    assert!(!opal.is_card_type("Creature"));
    assert!(opal.abilities.contains("static:opalescence"));
}

#[test]
fn opalescence_then_humility_timestamps() {
    let f = humility_and_opalescence(20, 10);
    let r = solve_layers(&f.board, &f.effects).expect("solve should succeed");

    let hum = &r.board.objects[&ids::HUMILITY];
    let arena = &r.board.objects[&ids::ENCHANTMENT_3MV];
    let bears = &r.board.objects[&ids::GRIZZLY_BEARS];

    assert!(hum.is_card_type("Creature"));
    assert!(hum.abilities.is_empty());
    // CR 613.6: Humility's L7b still overwrites everything to 1/1 despite losing its ability in L6.
    assert_eq!((hum.power, hum.toughness), (1, 1));
    assert_eq!((arena.power, arena.toughness), (1, 1));
    assert_eq!((bears.power, bears.toughness), (1, 1));
}

#[test]
fn blood_moon_then_urborg_dependency() {
    let f = blood_moon_and_urborg(10, 20);
    let r = solve_layers(&f.board, &f.effects).expect("solve should succeed");

    let urborg = &r.board.objects[&ids::URBORG];
    let nonbasic = &r.board.objects[&ids::NONBASIC_LAND];
    let basic = &r.board.objects[&ids::BASIC_LAND];

    assert_eq!(urborg.subtypes, BTreeSet::from(["Mountain".to_owned()]));
    assert!(!urborg.abilities.contains("static:urborg"));
    assert_eq!(nonbasic.subtypes, BTreeSet::from(["Mountain".to_owned()]));
    assert!(nonbasic.abilities.contains("tap_add_r"));
    assert_eq!(basic.subtypes, BTreeSet::from(["Plains".to_owned()]));
    assert_eq!(r.skipped_effects.len(), 1);
    assert_eq!(r.skipped_effects[0].effect_id, 2021);
    assert!(r.dependency_edges.iter().any(|e| {
        e.dependent_id == 2021
            && e.prerequisite_id == 2011
            && e.reasons.contains(&DependencyReason::ChangesExistence)
    }));
}

#[test]
fn urborg_then_blood_moon_ignores_timestamp() {
    // Urborg has earlier timestamp (5 < 50), yet Blood Moon MUST still apply first!
    let f = blood_moon_and_urborg(50, 5);
    let r = solve_layers(&f.board, &f.effects).expect("solve should succeed");

    let urborg = &r.board.objects[&ids::URBORG];
    let nonbasic = &r.board.objects[&ids::NONBASIC_LAND];
    let basic = &r.board.objects[&ids::BASIC_LAND];

    assert_eq!(urborg.subtypes, BTreeSet::from(["Mountain".to_owned()]));
    assert_eq!(nonbasic.subtypes, BTreeSet::from(["Mountain".to_owned()]));
    assert!(!basic.has_subtype("Swamp"));
    assert_eq!(r.skipped_effects.len(), 1);
    assert_eq!(r.trace.len(), 1);
    assert_eq!(r.trace[0].effect_id, 2011);
}

#[test]
fn dress_down_and_magus_of_the_moon_persistence() {
    let f = dress_down_and_magus_of_the_moon();
    let r = solve_layers(&f.board, &f.effects).expect("solve should succeed");

    let nonbasic = &r.board.objects[&ids::NONBASIC_LAND];
    let basic = &r.board.objects[&ids::BASIC_LAND];
    let magus = &r.board.objects[&ids::MAGUS_OF_THE_MOON];

    assert_eq!(nonbasic.subtypes, BTreeSet::from(["Mountain".to_owned()]));
    assert!(nonbasic.abilities.contains("tap_add_r"));
    assert_eq!(basic.subtypes, BTreeSet::from(["Island".to_owned()]));
    assert!(
        magus.abilities.is_empty(),
        "Dress Down strips Magus in Layer 6"
    );
}

#[test]
fn mycosynth_lattice_then_march_of_the_machines() {
    let f = mycosynth_lattice_and_march_of_the_machines(10, 20);
    let r = solve_layers(&f.board, &f.effects).expect("solve should succeed");

    let land = &r.board.objects[&ids::BASIC_LAND];
    let signet = &r.board.objects[&ids::ARTIFACT_2MV];
    let lattice = &r.board.objects[&ids::MYCOSYNTH_LATTICE];

    assert!(land.is_card_type("Artifact") && land.is_card_type("Creature"));
    assert_eq!((land.power, land.toughness), (0, 0));
    assert!(r.zero_toughness_creatures.contains(&ids::BASIC_LAND));
    assert_eq!((signet.power, signet.toughness), (2, 2));
    assert_eq!((lattice.power, lattice.toughness), (6, 6));
    assert!(
        r.board
            .rules
            .active_rules
            .contains("mana_spend_as_any_color")
    );
    assert!(r.dependency_edges.iter().any(|e| {
        e.dependent_id == 4021
            && e.prerequisite_id == 4011
            && e.reasons.contains(&DependencyReason::ChangesAffectedSet)
    }));
}

#[test]
fn march_then_lattice_ignores_timestamp() {
    let f = mycosynth_lattice_and_march_of_the_machines(99, 1);
    let r = solve_layers(&f.board, &f.effects).expect("solve should succeed");

    let land = &r.board.objects[&ids::BASIC_LAND];
    let march = &r.board.objects[&ids::MARCH_OF_THE_MACHINES];

    assert!(land.is_card_type("Artifact") && land.is_card_type("Creature"));
    assert_eq!((land.power, land.toughness), (0, 0));
    assert!(r.zero_toughness_creatures.contains(&ids::BASIC_LAND));
    assert!(march.is_card_type("Artifact") && march.is_card_type("Creature"));
    assert_eq!((march.power, march.toughness), (4, 4));
}

#[test]
fn painters_servant_and_grindstone_blue_and_hosing() {
    let f = painters_servant_and_grindstone(false);
    let r = solve_layers(&f.board, &f.effects).expect("solve should succeed");

    assert!(objects_share_color(
        &r.board,
        ids::GRINDSTONE_CARD_A,
        ids::GRINDSTONE_CARD_B
    ));
    assert!(
        r.board.objects[&ids::GRINDSTONE_CARD_A]
            .colors
            .contains(Color::Blue)
    );
    let hosed = &r.board.objects[&ids::COLOR_HOSED_CREATURE];
    assert!(
        !hosed.abilities.contains("flying"),
        "Blue hoser strips flying"
    );
    assert_eq!((hosed.power, hosed.toughness), (2, 2));
}

#[test]
fn painters_servant_layer3_sleight_of_mind_to_red() {
    let f = painters_servant_and_grindstone(true);
    let r = solve_layers(&f.board, &f.effects).expect("solve should succeed");

    assert!(objects_share_color(
        &r.board,
        ids::GRINDSTONE_CARD_A,
        ids::GRINDSTONE_CARD_B
    ));
    assert!(
        r.board.objects[&ids::GRINDSTONE_CARD_A]
            .colors
            .contains(Color::Red)
    );
    assert!(
        !r.board.objects[&ids::GRINDSTONE_CARD_A]
            .colors
            .contains(Color::Blue)
    );
    let hosed = &r.board.objects[&ids::COLOR_HOSED_CREATURE];
    assert!(
        hosed.abilities.contains("flying"),
        "Blue hoser should not apply to red creature"
    );
    assert_eq!((hosed.power, hosed.toughness), (3, 2));
}

#[test]
fn dryad_then_blood_moon_timestamp() {
    let f = dryad_and_blood_moon(10, 20);
    let r = solve_layers(&f.board, &f.effects).expect("solve should succeed");

    let land = &r.board.objects[&ids::NONBASIC_LAND];
    assert!(r.dependency_edges.is_empty());
    assert_eq!(land.subtypes, BTreeSet::from(["Mountain".to_owned()]));
}

#[test]
fn blood_moon_then_dryad_timestamp() {
    let f = dryad_and_blood_moon(20, 10);
    let r = solve_layers(&f.board, &f.effects).expect("solve should succeed");

    let land = &r.board.objects[&ids::NONBASIC_LAND];
    assert!(r.dependency_edges.is_empty());
    assert_eq!(land.subtypes.len(), 5);
    for basic in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        assert!(land.has_subtype(basic));
    }
}

#[test]
fn yixlid_jailer_and_humility_aura_earlier() {
    let f = yixlid_jailer_and_humility_auras(20, 10);
    let r = solve_layers(&f.board, &f.effects).expect("solve should succeed");

    let wonder = &r.board.objects[&ids::GRAVEYARD_WONDER];
    let bears = &r.board.objects[&ids::GRIZZLY_BEARS];
    let jailer = &r.board.objects[&ids::YIXLID_JAILER];

    // Real Magic CR 613.8a ruling: Yixlid Jailer depends on Humility (ChangesExistence),
    // so Humility strips Yixlid Jailer first and Wonder keeps its graveyard abilities!
    assert!(jailer.abilities.is_empty());
    assert!(wonder.abilities.contains("flying"));
    assert!(r.skipped_effects.iter().any(|s| s.effect_id == 7011));
    assert!(r.dependency_edges.iter().any(|e| {
        e.dependent_id == 7011
            && e.prerequisite_id == 7021
            && e.reasons.contains(&DependencyReason::ChangesExistence)
    }));
    // Humility vs Flight Aura has NO dependency -> timestamp order (Aura earlier => no flying).
    assert!(!bears.abilities.contains("flying"));
    assert!(!bears.abilities.contains("trample"));
    assert!(
        !bears.abilities.contains("menace"),
        "keyword counter must not resurrect after Humility"
    );
    assert_eq!((bears.power, bears.toughness), (1, 1));
}

#[test]
fn yixlid_jailer_and_humility_aura_later() {
    let f = yixlid_jailer_and_humility_auras(10, 20);
    let r = solve_layers(&f.board, &f.effects).expect("solve should succeed");

    let wonder = &r.board.objects[&ids::GRAVEYARD_WONDER];
    let bears = &r.board.objects[&ids::GRIZZLY_BEARS];

    assert!(wonder.abilities.contains("flying"));
    assert!(r.skipped_effects.iter().any(|s| s.effect_id == 7011));
    assert!(
        bears.abilities.contains("flying"),
        "Aura later than Humility grants flying"
    );
    assert!(!bears.abilities.contains("trample"));
    assert_eq!((bears.power, bears.toughness), (1, 1));
}

#[test]
fn yixlid_jailer_alone_strips_graveyard_abilities() {
    let mut board = BoardState::default();
    board.insert_player(PlayerState::new(1));
    let mut jailer = GameObject::permanent(ids::YIXLID_JAILER, "Yixlid Jailer", 1, 2);
    let _ = jailer.card_types.insert("Creature".to_owned());
    let _ = jailer.abilities.insert("static:yixlid".to_owned());
    board.insert_object(jailer);

    let mut wonder = GameObject::permanent(ids::GRAVEYARD_WONDER, "Wonder", 1, 4);
    wonder.zone = ef_layer_dependency_solver::Zone::Graveyard;
    let _ = wonder.card_types.insert("Creature".to_owned());
    let _ = wonder.abilities.insert("flying".to_owned());
    board.insert_object(wonder);

    let effects = vec![
        ContinuousEffect::new(
            7011,
            "Yixlid Jailer L6: cards in graveyards lose all abilities",
            ids::YIXLID_JAILER,
            Layer::Layer6,
            5,
            ObjectFilter::InZone(ef_layer_dependency_solver::Zone::Graveyard),
            EffectOperation::RemoveAllAbilities,
        )
        .requiring_ability("static:yixlid"),
    ];

    let r = solve_layers(&board, &effects).expect("solve should succeed");
    assert!(r.board.objects[&ids::GRAVEYARD_WONDER].abilities.is_empty());
    assert!(
        r.board.objects[&ids::YIXLID_JAILER]
            .abilities
            .contains("static:yixlid")
    );
}

#[test]
fn three_way_layer4_cycle_breaks_by_timestamp_and_honors_sink_scc() {
    // Cycle members: A=8011 (ts=30), B=8021 (ts=10), C=8031 (ts=20).
    // Outer D=8041 (ts=1) depends on A -> must NOT run before the sink SCC {A, B, C}!
    let f = three_way_layer4_cycle(30, 10, 20);
    let r = solve_layers(&f.board, &f.effects).expect("solve should succeed");

    assert_eq!(r.cycle_breaks.len(), 1);
    let cb = &r.cycle_breaks[0];
    assert_eq!(cb.layer, Layer::Layer4);
    assert_eq!(cb.cycle_member_ids, vec![8011, 8021, 8031]);
    assert_eq!(cb.chosen_effect_id, 8021);
    assert_eq!(cb.chosen_timestamp, 10);
    assert_eq!(cb.cr_citation, "CR 613.8b");

    // Verify exact CR 613.8b/c resolution order:
    // 1. Sink SCC {A, B, C} breaks first by timestamp -> B (8021, ts=10) runs FIRST (NOT D despite ts=1!).
    // 2. CR 613.8c re-evaluation sees obj2 lost Beta -> A becomes a no-op -> D is now independent and runs next (ts=1).
    let order: Vec<u64> = r.trace.iter().map(|s| s.effect_id).collect();
    assert_eq!(order, vec![8021, 8041, 8031, 8011]);

    // After B removes Beta from obj2, A becomes a no-op, so obj1 keeps Alpha!
    assert!(r.board.objects[&ids::CYCLE_OBJ_1].has_subtype("Alpha"));
    assert!(!r.board.objects[&ids::CYCLE_OBJ_2].has_subtype("Beta"));
    assert!(!r.board.objects[&ids::CYCLE_OBJ_3].has_subtype("Gamma"));
    assert!(r.board.objects[&ids::CYCLE_OUTER_OBJ].has_subtype("Elder"));
}

#[test]
fn three_way_layer4_cycle_all_timestamp_permutations() {
    for (ts_a, ts_b, ts_c, expected_winner) in
        [(10, 20, 30, 8011), (30, 10, 20, 8021), (20, 30, 10, 8031)]
    {
        let f = three_way_layer4_cycle(ts_a, ts_b, ts_c);
        let r = solve_layers(&f.board, &f.effects).expect("solve should succeed");
        assert_eq!(r.cycle_breaks.len(), 1);
        assert_eq!(r.cycle_breaks[0].chosen_effect_id, expected_winner);
    }
}

#[test]
fn multi_layer_three_way_cycle_stress_end_to_end() {
    let f = multi_layer_three_way_cycle_stress();
    let r = solve_layers(&f.board, &f.effects).expect("solve should succeed");

    assert!(
        r.cycle_breaks.len() >= 2,
        "expected L4 3-way + L5 2-way cycles"
    );
    let obj1 = &r.board.objects[&ids::CYCLE_OBJ_1];
    assert!(obj1.abilities.contains("vigilance"));
    assert!(!obj1.abilities.contains("flying"), "cant_have blocks grant");
    // 1/4 (7b) -> +2/+0 (7c) = 3/4 -> +1/+1 counter (7d) = 4/5 -> switch (7e) = 5/4
    assert_eq!((obj1.power, obj1.toughness), (5, 4));
    assert!(r.board.players[&1].traits.contains("hexproof"));
    assert!(r.board.rules.active_rules.contains("no_max_hand_size"));
    assert_eq!(r.board.players[&1].max_hand_size, None);
    assert_eq!(
        r.board.rules.cost_modifiers,
        vec!["spells_cost_1_less".to_owned()]
    );
}

#[test]
fn cda_applies_before_non_cda_even_with_later_timestamp() {
    let mut board = BoardState::default();
    board.insert_player(PlayerState::new(1));
    let mut obj = GameObject::permanent(1, "Shapeshifter", 1, 2);
    let _ = obj.card_types.insert("Creature".to_owned());
    board.insert_object(obj);

    let effects = vec![
        // Non-CDA with earlier timestamp sets color to Red.
        ContinuousEffect::new(
            10,
            "Paint Red (non-CDA)",
            1,
            Layer::Layer5,
            1,
            ObjectFilter::ExactId(1),
            EffectOperation::SetColors(ColorSet::single(Color::Red)),
        ),
        // CDA with much later timestamp sets color to Green (must run FIRST per CR 613.3!).
        ContinuousEffect::new(
            20,
            "Devoid/Color CDA",
            1,
            Layer::Layer5,
            999,
            ObjectFilter::ExactId(1),
            EffectOperation::SetColors(ColorSet::single(Color::Green)),
        )
        .as_cda(),
        // Layer 7b sets base P/T to 2/2 (earlier ts).
        ContinuousEffect::new(
            30,
            "SetBasePt 2/2",
            1,
            Layer::Layer7b,
            1,
            ObjectFilter::ExactId(1),
            EffectOperation::SetBasePt {
                power: 2,
                toughness: 2,
            },
        ),
        // Layer 7a CDA sets P/T to 7/7 (later ts, must run BEFORE 7b!).
        ContinuousEffect::new(
            40,
            "CDA 7/7",
            1,
            Layer::Layer7a,
            999,
            ObjectFilter::ExactId(1),
            EffectOperation::SetCdaPt {
                power: 7,
                toughness: 7,
            },
        )
        .as_cda(),
    ];

    let r = solve_layers(&board, &effects).expect("solve should succeed");
    let final_obj = &r.board.objects[&1];

    // CDA ran first -> Green overwritten by Red; 7a ran first -> 7/7 overwritten by 2/2.
    assert_eq!(final_obj.colors, ColorSet::single(Color::Red));
    assert_eq!((final_obj.power, final_obj.toughness), (2, 2));
    assert_eq!(r.trace[0].effect_id, 20);
    assert_eq!(r.trace[1].effect_id, 10);
    assert_eq!(r.trace[2].effect_id, 40);
    assert_eq!(r.trace[3].effect_id, 30);
}

#[test]
fn cda_and_non_cda_never_form_dependency() {
    let mut board = BoardState::default();
    board.insert_player(PlayerState::new(1));
    let mut obj = GameObject::permanent(1, "Relic", 1, 2);
    let _ = obj.card_types.insert("Creature".to_owned());
    let _ = obj.subtypes.insert("Alpha".to_owned());
    board.insert_object(obj);

    let effects = vec![
        ContinuousEffect::new(
            1,
            "CDA adds Beta",
            1,
            Layer::Layer4,
            100,
            ObjectFilter::ExactId(1),
            EffectOperation::AddSubtype("Beta".to_owned()),
        )
        .as_cda(),
        ContinuousEffect::new(
            2,
            "Non-CDA checks Beta",
            1,
            Layer::Layer4,
            1,
            ObjectFilter::ExactId(1),
            EffectOperation::Conditional {
                condition: BoardCondition::ObjectMatches {
                    object_id: 1,
                    filter: ObjectFilter::HasSubtype("Beta".to_owned()),
                },
                inner: Box::new(EffectOperation::AddSubtype("Gamma".to_owned())),
            },
        ),
    ];

    let r = solve_layers(&board, &effects).expect("solve should succeed");
    assert!(
        r.dependency_edges.is_empty(),
        "CR 613.8a(c): CDA and non-CDA must never depend on each other"
    );
    assert!(r.board.objects[&1].has_subtype("Gamma"));
}

#[test]
fn layer1_copy_and_face_down_snapshot_cr613_2c() {
    let mut board = BoardState::default();
    board.insert_player(PlayerState::new(1));
    let mut target = GameObject::permanent(1, "Original", 1, 3);
    let _ = target.card_types.insert("Creature".to_owned());
    target.colors = ColorSet::single(Color::Green);
    target.power = 3;
    target.toughness = 3;
    board.insert_object(target);

    let mut clone_obj = GameObject::permanent(2, "Clone", 1, 4);
    let _ = clone_obj.card_types.insert("Creature".to_owned());
    board.insert_object(clone_obj);

    let mut morph_obj = GameObject::permanent(3, "Hidden Giant", 1, 7);
    let _ = morph_obj.card_types.insert("Creature".to_owned());
    morph_obj.colors = ColorSet::single(Color::Red);
    morph_obj.power = 7;
    morph_obj.toughness = 7;
    board.insert_object(morph_obj);

    let effects = vec![
        ContinuousEffect::new(
            10,
            "Clone copies Original",
            2,
            Layer::Layer1a,
            1,
            ObjectFilter::ExactId(2),
            EffectOperation::CopyFromObject {
                source_object_id: 1,
            },
        ),
        ContinuousEffect::new(
            20,
            "Morph face down 2/2",
            3,
            Layer::Layer1b,
            2,
            ObjectFilter::ExactId(3),
            EffectOperation::FaceDown2x2,
        ),
        // Layer 5 mutation after Layer 1 MUST NOT alter copiable_snapshots!
        ContinuousEffect::new(
            30,
            "Paint Clone Blue in L5",
            2,
            Layer::Layer5,
            3,
            ObjectFilter::ExactId(2),
            EffectOperation::SetColors(ColorSet::single(Color::Blue)),
        ),
    ];

    let r = solve_layers(&board, &effects).expect("solve should succeed");
    assert_eq!(r.copiable_snapshots[&2].name, "Original");
    assert_eq!(
        r.copiable_snapshots[&2].colors,
        ColorSet::single(Color::Green)
    );
    assert_eq!(r.board.objects[&2].colors, ColorSet::single(Color::Blue));
    assert_eq!(r.copiable_snapshots[&3].name, "");
    assert_eq!(
        (
            r.copiable_snapshots[&3].power,
            r.copiable_snapshots[&3].toughness
        ),
        (2, 2)
    );
    assert!(r.copiable_snapshots[&3].colors.is_colorless());
    assert!(r.copiable_snapshots[&3].status_tags.contains("face_down"));
}

#[test]
fn layer2_control_and_layer6_cant_have_precedence() {
    let mut board = BoardState::default();
    board.insert_player(PlayerState::new(1));
    board.insert_player(PlayerState::new(2));
    let mut obj = GameObject::permanent(1, "Bird", 1, 2);
    let _ = obj.card_types.insert("Creature".to_owned());
    let _ = obj.abilities.insert("flying".to_owned());
    let _ = obj
        .counters
        .insert(CounterKind::Keyword("flying".to_owned()), 1);
    board.insert_object(obj);

    let effects = vec![
        ContinuousEffect::new(
            1,
            "Mind Control",
            1,
            Layer::Layer2,
            10,
            ObjectFilter::ExactId(1),
            EffectOperation::ChangeController(2),
        ),
        ContinuousEffect::new(
            2,
            "Lose Flying",
            1,
            Layer::Layer6,
            10,
            ObjectFilter::ExactId(1),
            EffectOperation::CantHaveAbility("flying".to_owned()),
        ),
        ContinuousEffect::new(
            3,
            "Grant Flying (blocked)",
            1,
            Layer::Layer6,
            20,
            ObjectFilter::ExactId(1),
            EffectOperation::GrantAbility("flying".to_owned()),
        ),
    ];

    let r = solve_layers(&board, &effects).expect("solve should succeed");
    assert_eq!(r.board.objects[&1].controller, 2);
    assert!(!r.board.objects[&1].abilities.contains("flying"));
}

#[test]
fn layer7c_modify_layer7d_counters_layer7e_switch_order() {
    let mut board = BoardState::default();
    board.insert_player(PlayerState::new(1));
    let mut obj = GameObject::permanent(1, "Turtle", 1, 3);
    let _ = obj.card_types.insert("Creature".to_owned());
    obj.power = 1;
    obj.toughness = 4;
    let _ = obj.counters.insert(CounterKind::PlusOnePlusOne, 3);
    let _ = obj.counters.insert(CounterKind::MinusOneMinusOne, 1);
    board.insert_object(obj);

    // Base 1/4 -> +0/+2 (7c) = 1/6 -> +2/+2 net counters (7d) = 3/8 -> switch (7e) = 8/3.
    let effects = vec![
        ContinuousEffect::new(
            1,
            "Fortify +0/+2",
            1,
            Layer::Layer7c,
            10,
            ObjectFilter::ExactId(1),
            EffectOperation::ModifyPt {
                power_delta: 0,
                toughness_delta: 2,
            },
        ),
        ContinuousEffect::new(
            2,
            "Switch P/T",
            1,
            Layer::Layer7e,
            10,
            ObjectFilter::ExactId(1),
            EffectOperation::SwitchPt,
        ),
    ];

    let r = solve_layers(&board, &effects).expect("solve should succeed");
    assert_eq!(
        (r.board.objects[&1].power, r.board.objects[&1].toughness),
        (8, 3)
    );
}

#[test]
fn cr613_10_player_and_cr613_11_rule_effects_after_object_layers() {
    let mut board = BoardState::default();
    board.insert_player(PlayerState::new(1));
    let mut obj = GameObject::permanent(1, "Angel", 1, 4);
    let _ = obj.card_types.insert("Creature".to_owned());
    board.insert_object(obj);

    let effects = vec![
        ContinuousEffect::new(
            1,
            "Player protection from red",
            1,
            Layer::Layer10Player,
            1,
            ObjectFilter::All,
            EffectOperation::AddPlayerTrait {
                player_id: 1,
                trait_name: "protection_from_red".to_owned(),
            },
        ),
        ContinuousEffect::new(
            2,
            "Object pump +1/+1",
            1,
            Layer::Layer7c,
            999,
            ObjectFilter::ExactId(1),
            EffectOperation::ModifyPt {
                power_delta: 1,
                toughness_delta: 1,
            },
        ),
        ContinuousEffect::new(
            3,
            "Must attack rule",
            1,
            Layer::Layer11Rule,
            1,
            ObjectFilter::All,
            EffectOperation::AddGameRule {
                rule_name: "creatures_attack_each_combat".to_owned(),
                cost_modifier: Some("noncreature_spells_cost_1_more".to_owned()),
                parameter: None,
                max_hand_size_override: Some((1, Some(5))),
            },
        ),
    ];

    let r = solve_layers(&board, &effects).expect("solve should succeed");
    let order: Vec<u64> = r.trace.iter().map(|s| s.effect_id).collect();
    assert_eq!(order, vec![2, 1, 3]);
    assert!(r.board.players[&1].traits.contains("protection_from_red"));
    assert_eq!(r.board.players[&1].max_hand_size, Some(5));
}

#[test]
fn duplicate_effect_id_rejected_with_typed_error() {
    let mut board = BoardState::default();
    board.insert_player(PlayerState::new(1));
    board.insert_object(GameObject::permanent(1, "Relic", 1, 1));

    let e1 = ContinuousEffect::new(
        42,
        "First",
        1,
        Layer::Layer4,
        1,
        ObjectFilter::All,
        EffectOperation::AddCardType("Artifact".to_owned()),
    );
    let e2 = ContinuousEffect::new(
        42,
        "Duplicate",
        1,
        Layer::Layer4,
        2,
        ObjectFilter::All,
        EffectOperation::AddCardType("Enchantment".to_owned()),
    );

    let err = solve_layers(&board, &[e1, e2]).expect_err("duplicate effect_id must error");
    assert!(matches!(
        err,
        LayerSolverError::DuplicateEffectId { effect_id: 42 }
    ));
}

#[test]
fn trace_and_digest_determinism_across_input_permutations() {
    let f = multi_layer_three_way_cycle_stress();
    let baseline = solve_layers(&f.board, &f.effects).expect("baseline solve");

    let mut reversed = f.effects.clone();
    reversed.reverse();
    let rev_result = solve_layers(&f.board, &reversed).expect("reversed solve");

    let mut rotated = f.effects.clone();
    rotated.rotate_left(5);
    let rot_result = solve_layers(&f.board, &rotated).expect("rotated solve");

    assert_eq!(baseline.digest_hex, rev_result.digest_hex);
    assert_eq!(baseline.digest_hex, rot_result.digest_hex);
    assert_eq!(baseline.trace, rev_result.trace);
    assert_eq!(baseline.cycle_breaks, rot_result.cycle_breaks);
}

#[test]
fn showcase_report_and_json_roundtrip() {
    let report = run_layer_dependency_solver_showcase();
    assert_eq!(report.schema_version, 1);
    assert_eq!(report.fixtures_run, 15);
    assert!(
        report.all_invariants_passed,
        "all canonical judge fixtures must pass: {:?}",
        report.fixtures
    );
    assert!(report.total_dependency_edges >= 4);
    assert!(report.total_cycles_broken >= 3);
    assert_eq!(report.digest_hex.len(), 16);

    let json = run_layer_dependency_solver_showcase_json().expect("JSON serialization");
    let decoded: LayerDependencySolverReport =
        serde_json::from_str(&json).expect("JSON deserialization");
    assert_eq!(report, decoded);
}
