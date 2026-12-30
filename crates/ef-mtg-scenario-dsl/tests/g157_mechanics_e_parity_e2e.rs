#![forbid(unsafe_code)]
//! Wave G157.2 clean-room parity suite covering 64 executed scenarios (16 per subsystem):
//! - Layers 1-7b timestamp & CR 613.8 dependency ordering (Humility/Opalescence,
//!   Blood Moon/Urborg, dependency cycle fallback, 7a -> 7b -> 7c -> counters -> 7d)
//! - Flashback / Escape / Disturb graveyard-cast exile replacement (CR 702.34/138/146)
//! - Saga chapters, Read Ahead, and CR 704.5s / CR 714.4 final-chapter sacrifice SBA
//! - Competing replacement-effect ordering (CR 614/616) and one-shot delayed triggers
//!
//! Includes repeat-run FNV-1a digest determinism checks (reusing `ef_core::digest`)
//! and explicit negative mismatch diagnostics (zero greenwashing).

use std::collections::{BTreeMap, BTreeSet};

use ef_core::digest::fnv1a_64_str;
use ef_mtg_rules::g157_layers_flashback_sagas::{
    DelayedTrigger, DelayedTriggerCondition, DelayedTriggerQueue, GraveyardCastError,
    GraveyardCastExitReason, GraveyardCastKind, LayerDependencyEdge, OrderedReplacement,
    ReplacementOrderError, ReplacementTransformKind, SagaLifecycle, apply_competing_replacements,
    cast_from_graveyard, evaluate_layers_with_dependencies, graveyard_cast_exit_destination,
    is_layer_7b_set_pt,
};
use ef_mtg_rules::layers::{
    BaseCharacteristics, ContinuousEffect, EffectModification, Layer, PtSublayer,
};
use ef_mtg_rules::saga::SagaError;
use ef_mtg_rules::{
    CardDefId, Color, ColorIdentity, CounterKind, KeywordAbility, ObjectId, Phase, PlayerId,
    ZoneKind,
};

struct ParityCase {
    id: &'static str,
    category: &'static str,
    run: fn() -> Result<String, String>,
}

struct ParitySummary {
    total: usize,
    passed: usize,
    failed: usize,
    failures: Vec<String>,
    digest: u64,
}

fn expect_eq<T: PartialEq + std::fmt::Debug>(
    label: &str,
    actual: T,
    expected: T,
) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "MISMATCH[{label}]: expected={expected:?} actual={actual:?}"
        ))
    }
}

fn expect_true(label: &str, condition: bool) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(format!("MISMATCH[{label}]: expected true, got false"))
    }
}

fn base_creature(id: u64, name: &str, p: i32, t: i32) -> BaseCharacteristics {
    BaseCharacteristics {
        object_id: ObjectId(id),
        name: name.to_owned(),
        controller: PlayerId(0),
        types: vec!["Creature".to_owned()],
        colors: ColorIdentity::EMPTY,
        keywords: BTreeSet::new(),
        power: p,
        toughness: t,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    }
}

fn eff(
    id: u64,
    ts: u64,
    layer: Layer,
    target: u64,
    mod_eff: EffectModification,
) -> ContinuousEffect {
    ContinuousEffect {
        id,
        source: ObjectId(1000 + id),
        timestamp: ts,
        layer,
        target: ObjectId(target),
        effect: mod_eff,
    }
}

// ---------------------------------------------------------------------------
// 1. Layers 1-7b Timestamp & Dependency Ordering (16 scenarios)
// ---------------------------------------------------------------------------

fn lay_01_humility_then_opalescence_4_4() -> Result<String, String> {
    let base = base_creature(1, "Humility", 0, 0);
    let effects = vec![
        eff(
            1,
            1,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            1,
            EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        ),
        eff(
            2,
            2,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            1,
            EffectModification::SetBasePt {
                power: 4,
                toughness: 4,
            },
        ),
    ];
    let out = evaluate_layers_with_dependencies(&base, &effects, &[]);
    expect_eq(
        "pt",
        (out.characteristics.power, out.characteristics.toughness),
        (4, 4),
    )?;
    expect_true("no_cycle", !out.cycle_detected_fallback_timestamp)?;
    Ok("hum_opal=4/4".to_owned())
}

fn lay_02_opalescence_then_humility_1_1() -> Result<String, String> {
    let base = base_creature(1, "Humility", 0, 0);
    let effects = vec![
        eff(
            1,
            1,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            1,
            EffectModification::SetBasePt {
                power: 4,
                toughness: 4,
            },
        ),
        eff(
            2,
            2,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            1,
            EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        ),
    ];
    let out = evaluate_layers_with_dependencies(&base, &effects, &[]);
    expect_eq(
        "pt",
        (out.characteristics.power, out.characteristics.toughness),
        (1, 1),
    )?;
    Ok("opal_hum=1/1".to_owned())
}

fn lay_03_blood_moon_urborg_dependency() -> Result<String, String> {
    let mut base = base_creature(1, "Ancient Tomb", 0, 0);
    base.types = vec!["Land".to_owned()];
    // Urborg has earlier timestamp (1), Blood Moon has later (2),
    // but Blood Moon removes Swamp via SetTypes; dependency orders Urborg before Blood Moon.
    let effects = vec![
        eff(
            1,
            1,
            Layer::Type,
            1,
            EffectModification::AddType("Swamp".to_owned()),
        ),
        eff(
            2,
            2,
            Layer::Type,
            1,
            EffectModification::SetTypes(vec!["Land".to_owned(), "Mountain".to_owned()]),
        ),
    ];
    let deps = vec![LayerDependencyEdge {
        prerequisite_id: 1,
        dependent_id: 2,
    }];
    let out = evaluate_layers_with_dependencies(&base, &effects, &deps);
    expect_eq(
        "types",
        out.characteristics.types,
        vec!["Land".to_owned(), "Mountain".to_owned()],
    )?;
    expect_eq("order", out.characteristics.applied_effect_ids, vec![1, 2])?;
    Ok("bm_urborg=mountain".to_owned())
}

fn lay_04_dependency_overrides_later_timestamp() -> Result<String, String> {
    let mut base = base_creature(1, "Land", 0, 0);
    base.types = vec!["Land".to_owned()];
    // Dependent effect 10 has earlier timestamp (1) than prerequisite effect 20 (5).
    let effects = vec![
        eff(
            10,
            1,
            Layer::Type,
            1,
            EffectModification::SetTypes(vec!["Land".to_owned(), "Mountain".to_owned()]),
        ),
        eff(
            20,
            5,
            Layer::Type,
            1,
            EffectModification::AddType("Swamp".to_owned()),
        ),
    ];
    let deps = vec![LayerDependencyEdge {
        prerequisite_id: 20,
        dependent_id: 10,
    }];
    let out = evaluate_layers_with_dependencies(&base, &effects, &deps);
    expect_eq(
        "order",
        out.characteristics.applied_effect_ids,
        vec![20, 10],
    )?;
    expect_eq(
        "types",
        out.characteristics.types,
        vec!["Land".to_owned(), "Mountain".to_owned()],
    )?;
    Ok("dep_override_ok".to_owned())
}

fn lay_05_dependency_cycle_falls_back_to_timestamp() -> Result<String, String> {
    let base = base_creature(1, "Bear", 2, 2);
    let effects = vec![
        eff(
            1,
            1,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            1,
            EffectModification::SetBasePt {
                power: 3,
                toughness: 3,
            },
        ),
        eff(
            2,
            2,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            1,
            EffectModification::SetBasePt {
                power: 5,
                toughness: 5,
            },
        ),
    ];
    let deps = vec![
        LayerDependencyEdge {
            prerequisite_id: 1,
            dependent_id: 2,
        },
        LayerDependencyEdge {
            prerequisite_id: 2,
            dependent_id: 1,
        },
    ];
    let out = evaluate_layers_with_dependencies(&base, &effects, &deps);
    expect_true("cycle", out.cycle_detected_fallback_timestamp)?;
    expect_eq(
        "pt",
        (out.characteristics.power, out.characteristics.toughness),
        (5, 5),
    )?;
    Ok("cycle_ts=5/5".to_owned())
}

fn lay_06_pt_sublayers_7a_7b_7c_counters_7d() -> Result<String, String> {
    let mut base = base_creature(1, "Goyf", 0, 0);
    let _ = base.counters.insert(CounterKind::PlusOnePlusOne, 2);
    let effects = vec![
        eff(
            1,
            1,
            Layer::PowerToughness(PtSublayer::CharacteristicDefining),
            1,
            EffectModification::SetCharacteristicDefiningPt {
                power: 4,
                toughness: 5,
            },
        ),
        eff(
            2,
            2,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            1,
            EffectModification::SetBasePt {
                power: 1,
                toughness: 3,
            },
        ),
        eff(
            3,
            3,
            Layer::PowerToughness(PtSublayer::ModifyPt),
            1,
            EffectModification::ModifyPt {
                power_delta: 2,
                toughness_delta: 0,
            },
        ),
        eff(
            4,
            4,
            Layer::PowerToughness(PtSublayer::SwitchPt),
            1,
            EffectModification::SwitchPt,
        ),
    ];
    // 7a: 4/5 -> 7b: 1/3 -> 7c: 3/3 -> counters(+2/+2): 5/5 -> wait let's distinguish p/t:
    // Use +1/+0 delta -> 7b: 1/3, +1/+0 => 2/3, +2/+2 counters => 4/5, switch => 5/4!
    let mut effects = effects;
    effects[2].effect = EffectModification::ModifyPt {
        power_delta: 1,
        toughness_delta: 0,
    };
    let out = evaluate_layers_with_dependencies(&base, &effects, &[]);
    expect_eq(
        "pt",
        (out.characteristics.power, out.characteristics.toughness),
        (5, 4),
    )?;
    Ok("7abcd=5/4".to_owned())
}

fn lay_07_layer6_remove_all_then_grant() -> Result<String, String> {
    let mut base = base_creature(1, "Angel", 4, 4);
    let _ = base.keywords.insert(KeywordAbility::Flying);
    let effects = vec![
        eff(
            1,
            1,
            Layer::Ability,
            1,
            EffectModification::RemoveAllKeywords,
        ),
        eff(
            2,
            2,
            Layer::Ability,
            1,
            EffectModification::GrantKeyword(KeywordAbility::Haste),
        ),
    ];
    let out = evaluate_layers_with_dependencies(&base, &effects, &[]);
    expect_true(
        "no_fly",
        !out.characteristics
            .keywords
            .contains(&KeywordAbility::Flying),
    )?;
    expect_true(
        "has_haste",
        out.characteristics
            .keywords
            .contains(&KeywordAbility::Haste),
    )?;
    Ok("l6_ok".to_owned())
}

fn lay_08_layer5_color_add_and_override() -> Result<String, String> {
    let base = base_creature(1, "Myr", 1, 1);
    let effects = vec![
        eff(
            1,
            1,
            Layer::Color,
            1,
            EffectModification::AddColor(Color::Red),
        ),
        eff(
            2,
            2,
            Layer::Color,
            1,
            EffectModification::SetColors(ColorIdentity::from_color(Color::Blue)),
        ),
    ];
    let out = evaluate_layers_with_dependencies(&base, &effects, &[]);
    expect_true("blue", out.characteristics.colors.contains(Color::Blue))?;
    expect_true("not_red", !out.characteristics.colors.contains(Color::Red))?;
    Ok("l5_blue".to_owned())
}

fn lay_09_layer2_control_timestamp_latest_wins() -> Result<String, String> {
    let base = base_creature(1, "Titan", 6, 6);
    let effects = vec![
        eff(
            1,
            1,
            Layer::Control,
            1,
            EffectModification::ChangeController(PlayerId(1)),
        ),
        eff(
            2,
            2,
            Layer::Control,
            1,
            EffectModification::ChangeController(PlayerId(2)),
        ),
    ];
    let out = evaluate_layers_with_dependencies(&base, &effects, &[]);
    expect_eq("ctrl", out.characteristics.controller, PlayerId(2))?;
    Ok("l2_p2".to_owned())
}

fn lay_10_layer1_copy_precedes_layer4_type() -> Result<String, String> {
    let base = base_creature(1, "Clone", 0, 0);
    let effects = vec![
        eff(
            1,
            1,
            Layer::Copy,
            1,
            EffectModification::CopyFrom {
                name: "Dragon".to_owned(),
                types: vec!["Creature".to_owned(), "Dragon".to_owned()],
                colors: ColorIdentity::from_color(Color::Red),
                keywords: BTreeSet::from([KeywordAbility::Flying]),
                power: 5,
                toughness: 5,
            },
        ),
        eff(
            2,
            2,
            Layer::Type,
            1,
            EffectModification::AddType("Artifact".to_owned()),
        ),
    ];
    let out = evaluate_layers_with_dependencies(&base, &effects, &[]);
    expect_eq("name", out.characteristics.name.as_str(), "Dragon")?;
    expect_true(
        "is_art",
        out.characteristics.types.contains(&"Artifact".to_owned()),
    )?;
    Ok("l1_l4_ok".to_owned())
}

fn lay_11_layer3_text_tag_applies() -> Result<String, String> {
    let base = base_creature(1, "Spell", 1, 1);
    let effects = vec![eff(
        1,
        1,
        Layer::Text,
        1,
        EffectModification::AddTextTag("color_hack:red".to_owned()),
    )];
    let out = evaluate_layers_with_dependencies(&base, &effects, &[]);
    expect_eq(
        "tags",
        out.characteristics.text_tags,
        vec!["color_hack:red".to_owned()],
    )?;
    Ok("l3_ok".to_owned())
}

fn lay_12_cross_layer_dependency_edge_ignored() -> Result<String, String> {
    let base = base_creature(1, "Bear", 2, 2);
    let effects = vec![
        eff(
            1,
            1,
            Layer::Type,
            1,
            EffectModification::AddType("Artifact".to_owned()),
        ),
        eff(
            2,
            2,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            1,
            EffectModification::SetBasePt {
                power: 3,
                toughness: 3,
            },
        ),
    ];
    // Cross-layer edge from layer 7b -> layer 4 must NOT create a cycle or reorder layers.
    let deps = vec![LayerDependencyEdge {
        prerequisite_id: 2,
        dependent_id: 1,
    }];
    let out = evaluate_layers_with_dependencies(&base, &effects, &deps);
    expect_true("no_cycle", !out.cycle_detected_fallback_timestamp)?;
    expect_eq("order", out.characteristics.applied_effect_ids, vec![1, 2])?;
    Ok("cross_ignored".to_owned())
}

fn lay_13_self_dependency_edge_ignored() -> Result<String, String> {
    let base = base_creature(1, "Elf", 1, 1);
    let effects = vec![eff(
        1,
        1,
        Layer::PowerToughness(PtSublayer::ModifyPt),
        1,
        EffectModification::ModifyPt {
            power_delta: 2,
            toughness_delta: 2,
        },
    )];
    let deps = vec![LayerDependencyEdge {
        prerequisite_id: 1,
        dependent_id: 1,
    }];
    let out = evaluate_layers_with_dependencies(&base, &effects, &deps);
    expect_true("no_cycle", !out.cycle_detected_fallback_timestamp)?;
    expect_eq(
        "pt",
        (out.characteristics.power, out.characteristics.toughness),
        (3, 3),
    )?;
    Ok("self_edge_ok".to_owned())
}

fn lay_14_minus_counters_applied_after_set_pt() -> Result<String, String> {
    let mut base = base_creature(1, "Wurm", 6, 6);
    let _ = base.counters.insert(CounterKind::MinusOneMinusOne, 2);
    let effects = vec![eff(
        1,
        1,
        Layer::PowerToughness(PtSublayer::SetBasePt),
        1,
        EffectModification::SetBasePt {
            power: 4,
            toughness: 4,
        },
    )];
    let out = evaluate_layers_with_dependencies(&base, &effects, &[]);
    expect_eq(
        "pt",
        (out.characteristics.power, out.characteristics.toughness),
        (2, 2),
    )?;
    Ok("minus_ctr=2/2".to_owned())
}

fn lay_15_double_switch_returns_original() -> Result<String, String> {
    let base = base_creature(1, "Crab", 0, 5);
    let effects = vec![
        eff(
            1,
            1,
            Layer::PowerToughness(PtSublayer::SwitchPt),
            1,
            EffectModification::SwitchPt,
        ),
        eff(
            2,
            2,
            Layer::PowerToughness(PtSublayer::SwitchPt),
            1,
            EffectModification::SwitchPt,
        ),
    ];
    let out = evaluate_layers_with_dependencies(&base, &effects, &[]);
    expect_eq(
        "pt",
        (out.characteristics.power, out.characteristics.toughness),
        (0, 5),
    )?;
    Ok("dbl_switch=0/5".to_owned())
}

fn lay_16_is_layer_7b_helper() -> Result<String, String> {
    expect_true(
        "7b",
        is_layer_7b_set_pt(Layer::PowerToughness(PtSublayer::SetBasePt)),
    )?;
    expect_true(
        "not_7c",
        !is_layer_7b_set_pt(Layer::PowerToughness(PtSublayer::ModifyPt)),
    )?;
    Ok("7b_helper".to_owned())
}

// ---------------------------------------------------------------------------
// 2. Flashback / Escape / Disturb Graveyard-Cast (16 scenarios)
// ---------------------------------------------------------------------------

fn gy_01_flashback_cast_from_graveyard() -> Result<String, String> {
    let rec = cast_from_graveyard(
        ObjectId(1),
        PlayerId(0),
        CardDefId::new("faithless_looting"),
        ZoneKind::Graveyard,
        0,
        GraveyardCastKind::Flashback,
    )
    .map_err(|e| e.to_string())?;
    expect_true("not_tx", !rec.transformed_back_face)?;
    Ok("fb_ok".to_owned())
}

fn gy_02_flashback_resolved_exiles() -> Result<String, String> {
    let rec = cast_from_graveyard(
        ObjectId(1),
        PlayerId(0),
        CardDefId::new("looting"),
        ZoneKind::Graveyard,
        0,
        GraveyardCastKind::Flashback,
    )
    .map_err(|e| e.to_string())?;
    expect_eq(
        "dst",
        graveyard_cast_exit_destination(&rec, GraveyardCastExitReason::Resolved, false),
        ZoneKind::Exile,
    )?;
    Ok("fb_res_exile".to_owned())
}

fn gy_03_flashback_countered_still_exiles() -> Result<String, String> {
    let rec = cast_from_graveyard(
        ObjectId(1),
        PlayerId(0),
        CardDefId::new("looting"),
        ZoneKind::Graveyard,
        0,
        GraveyardCastKind::Flashback,
    )
    .map_err(|e| e.to_string())?;
    expect_eq(
        "dst",
        graveyard_cast_exit_destination(&rec, GraveyardCastExitReason::Countered, false),
        ZoneKind::Exile,
    )?;
    Ok("fb_ctr_exile".to_owned())
}

fn gy_04_flashback_bounced_still_exiles() -> Result<String, String> {
    let rec = cast_from_graveyard(
        ObjectId(1),
        PlayerId(0),
        CardDefId::new("looting"),
        ZoneKind::Graveyard,
        0,
        GraveyardCastKind::Flashback,
    )
    .map_err(|e| e.to_string())?;
    expect_eq(
        "dst",
        graveyard_cast_exit_destination(&rec, GraveyardCastExitReason::BouncedToHand, false),
        ZoneKind::Exile,
    )?;
    Ok("fb_bnc_exile".to_owned())
}

fn gy_05_flashback_library_still_exiles() -> Result<String, String> {
    let rec = cast_from_graveyard(
        ObjectId(1),
        PlayerId(0),
        CardDefId::new("looting"),
        ZoneKind::Graveyard,
        0,
        GraveyardCastKind::Flashback,
    )
    .map_err(|e| e.to_string())?;
    expect_eq(
        "dst",
        graveyard_cast_exit_destination(&rec, GraveyardCastExitReason::ReturnedToLibrary, false),
        ZoneKind::Exile,
    )?;
    Ok("fb_lib_exile".to_owned())
}

fn gy_06_rejects_cast_not_in_graveyard() -> Result<String, String> {
    let err = cast_from_graveyard(
        ObjectId(2),
        PlayerId(0),
        CardDefId::new("looting"),
        ZoneKind::Hand,
        0,
        GraveyardCastKind::Flashback,
    )
    .unwrap_err();
    expect_eq(
        "err",
        err,
        GraveyardCastError::NotInGraveyard {
            object_id: ObjectId(2),
            actual_zone: ZoneKind::Hand,
        },
    )?;
    Ok("not_gy_err".to_owned())
}

fn gy_07_escape_succeeds_with_enough_fuel() -> Result<String, String> {
    let rec = cast_from_graveyard(
        ObjectId(3),
        PlayerId(0),
        CardDefId::new("uro"),
        ZoneKind::Graveyard,
        5,
        GraveyardCastKind::Escape { exile_count: 5 },
    )
    .map_err(|e| e.to_string())?;
    expect_eq(
        "dst",
        graveyard_cast_exit_destination(&rec, GraveyardCastExitReason::Resolved, true),
        ZoneKind::Battlefield,
    )?;
    Ok("esc_ok".to_owned())
}

fn gy_08_escape_fails_insufficient_fuel() -> Result<String, String> {
    let err = cast_from_graveyard(
        ObjectId(3),
        PlayerId(0),
        CardDefId::new("uro"),
        ZoneKind::Graveyard,
        4,
        GraveyardCastKind::Escape { exile_count: 5 },
    )
    .unwrap_err();
    expect_eq(
        "err",
        err,
        GraveyardCastError::InsufficientEscapeFuel {
            required: 5,
            available: 4,
        },
    )?;
    Ok("esc_low_fuel".to_owned())
}

fn gy_09_escape_dies_returns_to_graveyard() -> Result<String, String> {
    let rec = cast_from_graveyard(
        ObjectId(3),
        PlayerId(0),
        CardDefId::new("uro"),
        ZoneKind::Graveyard,
        5,
        GraveyardCastKind::Escape { exile_count: 5 },
    )
    .map_err(|e| e.to_string())?;
    expect_eq(
        "dst",
        graveyard_cast_exit_destination(&rec, GraveyardCastExitReason::PutIntoGraveyard, true),
        ZoneKind::Graveyard,
    )?;
    Ok("esc_gy".to_owned())
}

fn gy_10_escape_bounce_returns_to_hand() -> Result<String, String> {
    let rec = cast_from_graveyard(
        ObjectId(3),
        PlayerId(0),
        CardDefId::new("uro"),
        ZoneKind::Graveyard,
        5,
        GraveyardCastKind::Escape { exile_count: 5 },
    )
    .map_err(|e| e.to_string())?;
    expect_eq(
        "dst",
        graveyard_cast_exit_destination(&rec, GraveyardCastExitReason::BouncedToHand, true),
        ZoneKind::Hand,
    )?;
    Ok("esc_hand".to_owned())
}

fn gy_11_escape_direct_exile_exiles() -> Result<String, String> {
    let rec = cast_from_graveyard(
        ObjectId(3),
        PlayerId(0),
        CardDefId::new("uro"),
        ZoneKind::Graveyard,
        5,
        GraveyardCastKind::Escape { exile_count: 5 },
    )
    .map_err(|e| e.to_string())?;
    expect_eq(
        "dst",
        graveyard_cast_exit_destination(&rec, GraveyardCastExitReason::ExiledDirectly, true),
        ZoneKind::Exile,
    )?;
    Ok("esc_exile".to_owned())
}

fn gy_12_disturb_casts_back_face() -> Result<String, String> {
    let rec = cast_from_graveyard(
        ObjectId(4),
        PlayerId(0),
        CardDefId::new("lunarch_veteran"),
        ZoneKind::Graveyard,
        0,
        GraveyardCastKind::Disturb {
            back_face_def: CardDefId::new("luminous_phantom"),
        },
    )
    .map_err(|e| e.to_string())?;
    expect_true("tx", rec.transformed_back_face)?;
    expect_eq("def", rec.active_card_def.as_str(), "luminous_phantom")?;
    Ok("dist_tx".to_owned())
}

fn gy_13_disturb_permanent_enters_battlefield() -> Result<String, String> {
    let rec = cast_from_graveyard(
        ObjectId(4),
        PlayerId(0),
        CardDefId::new("lunarch_veteran"),
        ZoneKind::Graveyard,
        0,
        GraveyardCastKind::Disturb {
            back_face_def: CardDefId::new("luminous_phantom"),
        },
    )
    .map_err(|e| e.to_string())?;
    expect_eq(
        "dst",
        graveyard_cast_exit_destination(&rec, GraveyardCastExitReason::Resolved, true),
        ZoneKind::Battlefield,
    )?;
    Ok("dist_bf".to_owned())
}

fn gy_14_disturb_dies_exiles() -> Result<String, String> {
    let rec = cast_from_graveyard(
        ObjectId(4),
        PlayerId(0),
        CardDefId::new("lunarch_veteran"),
        ZoneKind::Graveyard,
        0,
        GraveyardCastKind::Disturb {
            back_face_def: CardDefId::new("luminous_phantom"),
        },
    )
    .map_err(|e| e.to_string())?;
    expect_eq(
        "dst",
        graveyard_cast_exit_destination(&rec, GraveyardCastExitReason::PutIntoGraveyard, true),
        ZoneKind::Exile,
    )?;
    Ok("dist_die_exile".to_owned())
}

fn gy_15_disturb_countered_exiles() -> Result<String, String> {
    let rec = cast_from_graveyard(
        ObjectId(4),
        PlayerId(0),
        CardDefId::new("lunarch_veteran"),
        ZoneKind::Graveyard,
        0,
        GraveyardCastKind::Disturb {
            back_face_def: CardDefId::new("luminous_phantom"),
        },
    )
    .map_err(|e| e.to_string())?;
    expect_eq(
        "dst",
        graveyard_cast_exit_destination(&rec, GraveyardCastExitReason::Countered, true),
        ZoneKind::Exile,
    )?;
    Ok("dist_ctr_exile".to_owned())
}

fn gy_16_disturb_bounced_returns_to_hand() -> Result<String, String> {
    let rec = cast_from_graveyard(
        ObjectId(4),
        PlayerId(0),
        CardDefId::new("lunarch_veteran"),
        ZoneKind::Graveyard,
        0,
        GraveyardCastKind::Disturb {
            back_face_def: CardDefId::new("luminous_phantom"),
        },
    )
    .map_err(|e| e.to_string())?;
    expect_eq(
        "dst",
        graveyard_cast_exit_destination(&rec, GraveyardCastExitReason::BouncedToHand, true),
        ZoneKind::Hand,
    )?;
    Ok("dist_hand".to_owned())
}

// ---------------------------------------------------------------------------
// 3. Saga Chapters, Read Ahead & Final-Chapter SBA (16 scenarios)
// ---------------------------------------------------------------------------

fn saga_01_normal_etb_triggers_chapter_one() -> Result<String, String> {
    let mut s = SagaLifecycle::new(ObjectId(1), PlayerId(0), 3);
    let trigs = s.enter_normal();
    expect_eq("len", trigs.len(), 1)?;
    expect_eq("ch", trigs[0].chapter, 1)?;
    expect_eq("lore", s.state.lore_counters, 1)?;
    Ok("ch1".to_owned())
}

fn saga_02_precombat_main_advances_to_chapter_two() -> Result<String, String> {
    let mut s = SagaLifecycle::new(ObjectId(1), PlayerId(0), 3);
    let _ = s.enter_normal();
    let trigs = s.advance_precombat_main(Phase::PrecombatMain);
    expect_eq("ch", trigs[0].chapter, 2)?;
    expect_eq("lore", s.state.lore_counters, 2)?;
    Ok("ch2".to_owned())
}

fn saga_03_postcombat_main_does_not_add_lore() -> Result<String, String> {
    let mut s = SagaLifecycle::new(ObjectId(1), PlayerId(0), 3);
    let _ = s.enter_normal();
    let trigs = s.advance_precombat_main(Phase::PostcombatMain);
    expect_true("empty", trigs.is_empty())?;
    expect_eq("lore", s.state.lore_counters, 1)?;
    Ok("post_noop".to_owned())
}

fn saga_04_final_chapter_on_stack_blocks_sba() -> Result<String, String> {
    let mut s = SagaLifecycle::new(ObjectId(1), PlayerId(0), 3);
    let _ = s.enter_normal();
    let _ = s.advance_precombat_main(Phase::PrecombatMain);
    let _ = s.advance_precombat_main(Phase::PrecombatMain);
    expect_eq("lore", s.state.lore_counters, 3)?;
    expect_true("blocked", s.check_sacrifice_sba().is_none())?;
    Ok("sba_blocked".to_owned())
}

fn saga_05_after_final_chapter_resolves_sba_fires() -> Result<String, String> {
    let mut s = SagaLifecycle::new(ObjectId(1), PlayerId(0), 3);
    let _ = s.enter_normal();
    let _ = s.advance_precombat_main(Phase::PrecombatMain);
    let _ = s.advance_precombat_main(Phase::PrecombatMain);
    s.resolve_final_chapter();
    let sba = s.check_sacrifice_sba().expect("sba ready");
    expect_eq("oid", sba.object_id, ObjectId(1))?;
    Ok("sba_ready".to_owned())
}

fn saga_06_read_ahead_chapter_two_skips_one() -> Result<String, String> {
    let mut s = SagaLifecycle::new(ObjectId(2), PlayerId(0), 3);
    let out = s.enter_read_ahead(2).map_err(|e| e.to_string())?;
    expect_eq("ch", out.triggered.chapter, 2)?;
    expect_eq("skipped", out.skipped_chapters, vec![1])?;
    expect_true("no_sba", s.check_sacrifice_sba().is_none())?;
    Ok("ra_2".to_owned())
}

fn saga_07_read_ahead_final_chapter_blocks_sba_until_resolved() -> Result<String, String> {
    let mut s = SagaLifecycle::new(ObjectId(2), PlayerId(0), 3);
    let out = s.enter_read_ahead(3).map_err(|e| e.to_string())?;
    expect_eq("skipped", out.skipped_chapters, vec![1, 2])?;
    expect_true("blocked", s.check_sacrifice_sba().is_none())?;
    s.resolve_final_chapter();
    expect_true("ready", s.check_sacrifice_sba().is_some())?;
    Ok("ra_3_sba".to_owned())
}

fn saga_08_read_ahead_rejects_zero() -> Result<String, String> {
    let mut s = SagaLifecycle::new(ObjectId(2), PlayerId(0), 3);
    let err = s.enter_read_ahead(0).unwrap_err();
    expect_eq(
        "err",
        err,
        SagaError::InvalidReadAheadChapter {
            chosen: 0,
            chapter_count: 3,
        },
    )?;
    Ok("ra_0_err".to_owned())
}

fn saga_09_read_ahead_rejects_above_max() -> Result<String, String> {
    let mut s = SagaLifecycle::new(ObjectId(2), PlayerId(0), 3);
    let err = s.enter_read_ahead(4).unwrap_err();
    expect_eq(
        "err",
        err,
        SagaError::InvalidReadAheadChapter {
            chosen: 4,
            chapter_count: 3,
        },
    )?;
    Ok("ra_4_err".to_owned())
}

fn saga_10_read_ahead_rejects_already_entered() -> Result<String, String> {
    let mut s = SagaLifecycle::new(ObjectId(2), PlayerId(0), 3);
    let _ = s.enter_normal();
    let err = s.enter_read_ahead(2).unwrap_err();
    expect_eq("err", err, SagaError::AlreadyEntered { current_lore: 1 })?;
    Ok("ra_entered_err".to_owned())
}

fn saga_11_read_ahead_empty_saga_rejected() -> Result<String, String> {
    let mut s = SagaLifecycle::new(ObjectId(2), PlayerId(0), 0);
    let err = s.enter_read_ahead(1).unwrap_err();
    expect_eq("err", err, SagaError::EmptySagaChapters)?;
    Ok("ra_empty_err".to_owned())
}

fn saga_12_proliferate_multi_chapter_triggers_all_crossed() -> Result<String, String> {
    let mut s = SagaLifecycle::new(ObjectId(3), PlayerId(0), 4);
    let trigs = s.state.advance_lore(ObjectId(3), PlayerId(0), 3);
    let nums: Vec<u32> = trigs.iter().map(|t| t.chapter).collect();
    expect_eq("nums", nums, vec![1, 2, 3])?;
    Ok("crossed_123".to_owned())
}

fn saga_13_zero_lore_delta_triggers_nothing() -> Result<String, String> {
    let mut s = SagaLifecycle::new(ObjectId(3), PlayerId(0), 3);
    let trigs = s.state.advance_lore(ObjectId(3), PlayerId(0), 0);
    expect_true("empty", trigs.is_empty())?;
    Ok("zero_noop".to_owned())
}

fn saga_14_single_chapter_saga_lifecycle() -> Result<String, String> {
    let mut s = SagaLifecycle::new(ObjectId(4), PlayerId(0), 1);
    let _ = s.enter_normal();
    expect_true("blocked", s.check_sacrifice_sba().is_none())?;
    s.resolve_final_chapter();
    expect_true("ready", s.check_sacrifice_sba().is_some())?;
    Ok("one_ch_ok".to_owned())
}

fn saga_15_drain_triggers_preserves_order() -> Result<String, String> {
    let mut s = SagaLifecycle::new(ObjectId(5), PlayerId(0), 3);
    let _ = s.enter_normal();
    let _ = s.advance_precombat_main(Phase::PrecombatMain);
    let drained = s.state.drain_triggered_chapters();
    let nums: Vec<u32> = drained.iter().map(|t| t.chapter).collect();
    expect_eq("nums", nums, vec![1, 2])?;
    expect_true("empty_after", s.state.drain_triggered_chapters().is_empty())?;
    Ok("drain_ok".to_owned())
}

fn saga_16_serde_roundtrip() -> Result<String, String> {
    let mut s = SagaLifecycle::new(ObjectId(6), PlayerId(0), 3);
    let _ = s.enter_read_ahead(2).map_err(|e| e.to_string())?;
    let json = serde_json::to_string(&s).map_err(|e| e.to_string())?;
    let rt: SagaLifecycle = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    expect_eq("rt", rt, s)?;
    Ok("serde_ok".to_owned())
}

// ---------------------------------------------------------------------------
// 4. Competing Replacement Ordering & Delayed Triggers (16 scenarios)
// ---------------------------------------------------------------------------

fn rep(id: u64, is_self: bool, transform: ReplacementTransformKind) -> OrderedReplacement {
    OrderedReplacement {
        id,
        label: format!("rep_{id}"),
        is_self_replacement: is_self,
        transform,
    }
}

fn rep_01_add_then_multiply() -> Result<String, String> {
    let effs = vec![
        rep(1, false, ReplacementTransformKind::Add(2)),
        rep(2, false, ReplacementTransformKind::Multiply(2)),
    ];
    let out = apply_competing_replacements(3, &effs, Some(&[1, 2])).map_err(|e| e.to_string())?;
    expect_eq("val", out.final_value, 10)?;
    Ok("add_mul=10".to_owned())
}

fn rep_02_multiply_then_add() -> Result<String, String> {
    let effs = vec![
        rep(1, false, ReplacementTransformKind::Add(2)),
        rep(2, false, ReplacementTransformKind::Multiply(2)),
    ];
    let out = apply_competing_replacements(3, &effs, Some(&[2, 1])).map_err(|e| e.to_string())?;
    expect_eq("val", out.final_value, 8)?;
    Ok("mul_add=8".to_owned())
}

fn rep_03_self_replacement_applies_first_default() -> Result<String, String> {
    let effs = vec![
        rep(1, false, ReplacementTransformKind::Multiply(2)),
        rep(2, true, ReplacementTransformKind::Add(1)),
    ];
    let out = apply_competing_replacements(2, &effs, None).map_err(|e| e.to_string())?;
    expect_eq("order", out.applied_order, vec![2, 1])?;
    expect_eq("val", out.final_value, 6)?;
    Ok("self_first=6".to_owned())
}

fn rep_04_self_replacement_violation_rejected() -> Result<String, String> {
    let effs = vec![
        rep(1, false, ReplacementTransformKind::Multiply(2)),
        rep(2, true, ReplacementTransformKind::Add(1)),
    ];
    let err = apply_competing_replacements(2, &effs, Some(&[1, 2])).unwrap_err();
    expect_eq(
        "err",
        err,
        ReplacementOrderError::SelfReplacementOrderViolation {
            self_id: 2,
            other_id: 1,
        },
    )?;
    Ok("self_viol".to_owned())
}

fn rep_05_duplicate_replacement_rejected() -> Result<String, String> {
    let effs = vec![rep(1, false, ReplacementTransformKind::Add(1))];
    let err = apply_competing_replacements(2, &effs, Some(&[1, 1])).unwrap_err();
    expect_eq(
        "err",
        err,
        ReplacementOrderError::DuplicateReplacementId { id: 1 },
    )?;
    Ok("dup_viol".to_owned())
}

fn rep_06_unknown_replacement_rejected() -> Result<String, String> {
    let effs = vec![rep(1, false, ReplacementTransformKind::Add(1))];
    let err = apply_competing_replacements(2, &effs, Some(&[99])).unwrap_err();
    expect_eq(
        "err",
        err,
        ReplacementOrderError::UnknownReplacementId { id: 99 },
    )?;
    Ok("unk_viol".to_owned())
}

fn rep_07_set_replacement_overrides_prior() -> Result<String, String> {
    let effs = vec![
        rep(1, false, ReplacementTransformKind::Add(5)),
        rep(2, false, ReplacementTransformKind::Set(0)),
    ];
    let out = apply_competing_replacements(3, &effs, Some(&[1, 2])).map_err(|e| e.to_string())?;
    expect_eq("val", out.final_value, 0)?;
    Ok("set_0".to_owned())
}

fn rep_08_empty_replacements_unchanged() -> Result<String, String> {
    let out = apply_competing_replacements(7, &[], None).map_err(|e| e.to_string())?;
    expect_eq("val", out.final_value, 7)?;
    expect_true("empty_ord", out.applied_order.is_empty())?;
    Ok("unchanged".to_owned())
}

fn rep_09_multiple_self_replacements_sorted_by_id() -> Result<String, String> {
    let effs = vec![
        rep(10, true, ReplacementTransformKind::Add(1)),
        rep(5, true, ReplacementTransformKind::Multiply(2)),
        rep(20, false, ReplacementTransformKind::Add(3)),
    ];
    let out = apply_competing_replacements(2, &effs, None).map_err(|e| e.to_string())?;
    expect_eq("order", out.applied_order, vec![5, 10, 20])?;
    expect_eq("val", out.final_value, 8)?;
    Ok("multi_self=8".to_owned())
}

fn rep_10_delayed_trigger_fires_once_and_disarms() -> Result<String, String> {
    let mut q = DelayedTriggerQueue::new();
    q.register(DelayedTrigger {
        id: 1,
        controller: PlayerId(0),
        condition: DelayedTriggerCondition::NextEndStepOf(PlayerId(0)),
        label: "return_exiled".to_owned(),
        armed: false,
    });
    expect_eq("armed", q.armed_len(), 1)?;
    let f1 = q.fire_matching(&DelayedTriggerCondition::NextEndStepOf(PlayerId(0)));
    let f2 = q.fire_matching(&DelayedTriggerCondition::NextEndStepOf(PlayerId(0)));
    expect_eq("f1", f1.len(), 1)?;
    expect_true("f2_empty", f2.is_empty())?;
    expect_eq("armed_after", q.armed_len(), 0)?;
    Ok("one_shot".to_owned())
}

fn rep_11_delayed_trigger_ignores_wrong_player() -> Result<String, String> {
    let mut q = DelayedTriggerQueue::new();
    q.register(DelayedTrigger {
        id: 2,
        controller: PlayerId(0),
        condition: DelayedTriggerCondition::NextUpkeepOf(PlayerId(0)),
        label: "p0_upkeep".to_owned(),
        armed: true,
    });
    let wrong = q.fire_matching(&DelayedTriggerCondition::NextUpkeepOf(PlayerId(1)));
    expect_true("wrong_empty", wrong.is_empty())?;
    expect_eq("still_armed", q.armed_len(), 1)?;
    Ok("wrong_player".to_owned())
}

fn rep_12_delayed_trigger_leaves_battlefield_condition() -> Result<String, String> {
    let mut q = DelayedTriggerQueue::new();
    q.register(DelayedTrigger {
        id: 3,
        controller: PlayerId(0),
        condition: DelayedTriggerCondition::LeavesBattlefield(ObjectId(42)),
        label: "banisher_return".to_owned(),
        armed: true,
    });
    let fired = q.fire_matching(&DelayedTriggerCondition::LeavesBattlefield(ObjectId(42)));
    expect_eq("label", fired[0].label.as_str(), "banisher_return")?;
    Ok("ltb_fired".to_owned())
}

fn rep_13_multiple_delayed_triggers_fire_in_order() -> Result<String, String> {
    let mut q = DelayedTriggerQueue::new();
    let cond = DelayedTriggerCondition::NextEndStepOf(PlayerId(0));
    q.register(DelayedTrigger {
        id: 1,
        controller: PlayerId(0),
        condition: cond.clone(),
        label: "a".to_owned(),
        armed: true,
    });
    q.register(DelayedTrigger {
        id: 2,
        controller: PlayerId(0),
        condition: cond.clone(),
        label: "b".to_owned(),
        armed: true,
    });
    let fired = q.fire_matching(&cond);
    let ids: Vec<u64> = fired.iter().map(|t| t.id).collect();
    expect_eq("ids", ids, vec![1, 2])?;
    Ok("multi_fired".to_owned())
}

fn rep_14_mixed_conditions_selective_fire() -> Result<String, String> {
    let mut q = DelayedTriggerQueue::new();
    q.register(DelayedTrigger {
        id: 1,
        controller: PlayerId(0),
        condition: DelayedTriggerCondition::NextEndStepOf(PlayerId(0)),
        label: "end".to_owned(),
        armed: true,
    });
    q.register(DelayedTrigger {
        id: 2,
        controller: PlayerId(0),
        condition: DelayedTriggerCondition::NextUpkeepOf(PlayerId(0)),
        label: "upk".to_owned(),
        armed: true,
    });
    let fired = q.fire_matching(&DelayedTriggerCondition::NextEndStepOf(PlayerId(0)));
    expect_eq("fired", fired.len(), 1)?;
    expect_eq("still_armed", q.armed_len(), 1)?;
    Ok("selective".to_owned())
}

fn rep_15_replacement_saturating_math() -> Result<String, String> {
    let effs = vec![
        rep(1, false, ReplacementTransformKind::Set(i32::MAX)),
        rep(2, false, ReplacementTransformKind::Add(10)),
    ];
    let out = apply_competing_replacements(1, &effs, Some(&[1, 2])).map_err(|e| e.to_string())?;
    expect_eq("sat", out.final_value, i32::MAX)?;
    Ok("sat_ok".to_owned())
}

fn rep_16_delayed_queue_serde_roundtrip() -> Result<String, String> {
    let mut q = DelayedTriggerQueue::new();
    q.register(DelayedTrigger {
        id: 7,
        controller: PlayerId(1),
        condition: DelayedTriggerCondition::NextEndStepOf(PlayerId(1)),
        label: "ser".to_owned(),
        armed: true,
    });
    let json = serde_json::to_string(&q).map_err(|e| e.to_string())?;
    let rt: DelayedTriggerQueue = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    expect_eq("rt", rt, q)?;
    Ok("serde_ok".to_owned())
}

fn all_parity_cases() -> Vec<ParityCase> {
    vec![
        // Layers (16)
        ParityCase {
            id: "lay-01",
            category: "layers",
            run: lay_01_humility_then_opalescence_4_4,
        },
        ParityCase {
            id: "lay-02",
            category: "layers",
            run: lay_02_opalescence_then_humility_1_1,
        },
        ParityCase {
            id: "lay-03",
            category: "layers",
            run: lay_03_blood_moon_urborg_dependency,
        },
        ParityCase {
            id: "lay-04",
            category: "layers",
            run: lay_04_dependency_overrides_later_timestamp,
        },
        ParityCase {
            id: "lay-05",
            category: "layers",
            run: lay_05_dependency_cycle_falls_back_to_timestamp,
        },
        ParityCase {
            id: "lay-06",
            category: "layers",
            run: lay_06_pt_sublayers_7a_7b_7c_counters_7d,
        },
        ParityCase {
            id: "lay-07",
            category: "layers",
            run: lay_07_layer6_remove_all_then_grant,
        },
        ParityCase {
            id: "lay-08",
            category: "layers",
            run: lay_08_layer5_color_add_and_override,
        },
        ParityCase {
            id: "lay-09",
            category: "layers",
            run: lay_09_layer2_control_timestamp_latest_wins,
        },
        ParityCase {
            id: "lay-10",
            category: "layers",
            run: lay_10_layer1_copy_precedes_layer4_type,
        },
        ParityCase {
            id: "lay-11",
            category: "layers",
            run: lay_11_layer3_text_tag_applies,
        },
        ParityCase {
            id: "lay-12",
            category: "layers",
            run: lay_12_cross_layer_dependency_edge_ignored,
        },
        ParityCase {
            id: "lay-13",
            category: "layers",
            run: lay_13_self_dependency_edge_ignored,
        },
        ParityCase {
            id: "lay-14",
            category: "layers",
            run: lay_14_minus_counters_applied_after_set_pt,
        },
        ParityCase {
            id: "lay-15",
            category: "layers",
            run: lay_15_double_switch_returns_original,
        },
        ParityCase {
            id: "lay-16",
            category: "layers",
            run: lay_16_is_layer_7b_helper,
        },
        // Graveyard cast (16)
        ParityCase {
            id: "gy-01",
            category: "graveyard_cast",
            run: gy_01_flashback_cast_from_graveyard,
        },
        ParityCase {
            id: "gy-02",
            category: "graveyard_cast",
            run: gy_02_flashback_resolved_exiles,
        },
        ParityCase {
            id: "gy-03",
            category: "graveyard_cast",
            run: gy_03_flashback_countered_still_exiles,
        },
        ParityCase {
            id: "gy-04",
            category: "graveyard_cast",
            run: gy_04_flashback_bounced_still_exiles,
        },
        ParityCase {
            id: "gy-05",
            category: "graveyard_cast",
            run: gy_05_flashback_library_still_exiles,
        },
        ParityCase {
            id: "gy-06",
            category: "graveyard_cast",
            run: gy_06_rejects_cast_not_in_graveyard,
        },
        ParityCase {
            id: "gy-07",
            category: "graveyard_cast",
            run: gy_07_escape_succeeds_with_enough_fuel,
        },
        ParityCase {
            id: "gy-08",
            category: "graveyard_cast",
            run: gy_08_escape_fails_insufficient_fuel,
        },
        ParityCase {
            id: "gy-09",
            category: "graveyard_cast",
            run: gy_09_escape_dies_returns_to_graveyard,
        },
        ParityCase {
            id: "gy-10",
            category: "graveyard_cast",
            run: gy_10_escape_bounce_returns_to_hand,
        },
        ParityCase {
            id: "gy-11",
            category: "graveyard_cast",
            run: gy_11_escape_direct_exile_exiles,
        },
        ParityCase {
            id: "gy-12",
            category: "graveyard_cast",
            run: gy_12_disturb_casts_back_face,
        },
        ParityCase {
            id: "gy-13",
            category: "graveyard_cast",
            run: gy_13_disturb_permanent_enters_battlefield,
        },
        ParityCase {
            id: "gy-14",
            category: "graveyard_cast",
            run: gy_14_disturb_dies_exiles,
        },
        ParityCase {
            id: "gy-15",
            category: "graveyard_cast",
            run: gy_15_disturb_countered_exiles,
        },
        ParityCase {
            id: "gy-16",
            category: "graveyard_cast",
            run: gy_16_disturb_bounced_returns_to_hand,
        },
        // Sagas (16)
        ParityCase {
            id: "saga-01",
            category: "sagas",
            run: saga_01_normal_etb_triggers_chapter_one,
        },
        ParityCase {
            id: "saga-02",
            category: "sagas",
            run: saga_02_precombat_main_advances_to_chapter_two,
        },
        ParityCase {
            id: "saga-03",
            category: "sagas",
            run: saga_03_postcombat_main_does_not_add_lore,
        },
        ParityCase {
            id: "saga-04",
            category: "sagas",
            run: saga_04_final_chapter_on_stack_blocks_sba,
        },
        ParityCase {
            id: "saga-05",
            category: "sagas",
            run: saga_05_after_final_chapter_resolves_sba_fires,
        },
        ParityCase {
            id: "saga-06",
            category: "sagas",
            run: saga_06_read_ahead_chapter_two_skips_one,
        },
        ParityCase {
            id: "saga-07",
            category: "sagas",
            run: saga_07_read_ahead_final_chapter_blocks_sba_until_resolved,
        },
        ParityCase {
            id: "saga-08",
            category: "sagas",
            run: saga_08_read_ahead_rejects_zero,
        },
        ParityCase {
            id: "saga-09",
            category: "sagas",
            run: saga_09_read_ahead_rejects_above_max,
        },
        ParityCase {
            id: "saga-10",
            category: "sagas",
            run: saga_10_read_ahead_rejects_already_entered,
        },
        ParityCase {
            id: "saga-11",
            category: "sagas",
            run: saga_11_read_ahead_empty_saga_rejected,
        },
        ParityCase {
            id: "saga-12",
            category: "sagas",
            run: saga_12_proliferate_multi_chapter_triggers_all_crossed,
        },
        ParityCase {
            id: "saga-13",
            category: "sagas",
            run: saga_13_zero_lore_delta_triggers_nothing,
        },
        ParityCase {
            id: "saga-14",
            category: "sagas",
            run: saga_14_single_chapter_saga_lifecycle,
        },
        ParityCase {
            id: "saga-15",
            category: "sagas",
            run: saga_15_drain_triggers_preserves_order,
        },
        ParityCase {
            id: "saga-16",
            category: "sagas",
            run: saga_16_serde_roundtrip,
        },
        // Replacements & delayed triggers (16)
        ParityCase {
            id: "rep-01",
            category: "replacements",
            run: rep_01_add_then_multiply,
        },
        ParityCase {
            id: "rep-02",
            category: "replacements",
            run: rep_02_multiply_then_add,
        },
        ParityCase {
            id: "rep-03",
            category: "replacements",
            run: rep_03_self_replacement_applies_first_default,
        },
        ParityCase {
            id: "rep-04",
            category: "replacements",
            run: rep_04_self_replacement_violation_rejected,
        },
        ParityCase {
            id: "rep-05",
            category: "replacements",
            run: rep_05_duplicate_replacement_rejected,
        },
        ParityCase {
            id: "rep-06",
            category: "replacements",
            run: rep_06_unknown_replacement_rejected,
        },
        ParityCase {
            id: "rep-07",
            category: "replacements",
            run: rep_07_set_replacement_overrides_prior,
        },
        ParityCase {
            id: "rep-08",
            category: "replacements",
            run: rep_08_empty_replacements_unchanged,
        },
        ParityCase {
            id: "rep-09",
            category: "replacements",
            run: rep_09_multiple_self_replacements_sorted_by_id,
        },
        ParityCase {
            id: "rep-10",
            category: "replacements",
            run: rep_10_delayed_trigger_fires_once_and_disarms,
        },
        ParityCase {
            id: "rep-11",
            category: "replacements",
            run: rep_11_delayed_trigger_ignores_wrong_player,
        },
        ParityCase {
            id: "rep-12",
            category: "replacements",
            run: rep_12_delayed_trigger_leaves_battlefield_condition,
        },
        ParityCase {
            id: "rep-13",
            category: "replacements",
            run: rep_13_multiple_delayed_triggers_fire_in_order,
        },
        ParityCase {
            id: "rep-14",
            category: "replacements",
            run: rep_14_mixed_conditions_selective_fire,
        },
        ParityCase {
            id: "rep-15",
            category: "replacements",
            run: rep_15_replacement_saturating_math,
        },
        ParityCase {
            id: "rep-16",
            category: "replacements",
            run: rep_16_delayed_queue_serde_roundtrip,
        },
    ]
}

fn execute_suite() -> ParitySummary {
    let cases = all_parity_cases();
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut failures = Vec::new();
    let mut transcript = String::new();

    for case in &cases {
        match (case.run)() {
            Ok(detail) => {
                passed += 1;
                transcript.push_str(case.id);
                transcript.push(':');
                transcript.push_str(case.category);
                transcript.push(':');
                transcript.push_str(&detail);
                transcript.push('\n');
            }
            Err(err) => {
                failed += 1;
                failures.push(format!("{} ({}): {err}", case.id, case.category));
            }
        }
    }

    ParitySummary {
        total: cases.len(),
        passed,
        failed,
        failures,
        digest: fnv1a_64_str(&transcript),
    }
}

#[test]
fn g157_mechanics_e_64_parity_scenarios_pass_deterministically() {
    let run1 = execute_suite();
    let run2 = execute_suite();
    assert!(
        run1.total >= 60,
        "expected >= 60 scenarios, got {}",
        run1.total
    );
    assert_eq!(run1.failed, 0, "failures: {:?}", run1.failures);
    assert_eq!(run1.total, 64);
    assert_eq!(run1.passed, 64);
    assert_eq!(run2.failed, 0, "failures: {:?}", run2.failures);
    assert_eq!(
        run1.digest, run2.digest,
        "parity digest must repeat cleanly"
    );
    println!(
        "G157_2_STATS total={} passed={} failed={} digest={:016x}",
        run1.total, run1.passed, run1.failed, run1.digest
    );
}

#[test]
fn g157_mechanics_e_negative_mismatch_diagnostics_fail_loudly() {
    let e1 = expect_eq("layer_pt", (4, 4), (1, 1)).unwrap_err();
    assert!(e1.contains("MISMATCH[layer_pt]"));

    let rec = cast_from_graveyard(
        ObjectId(1),
        PlayerId(0),
        CardDefId::new("looting"),
        ZoneKind::Graveyard,
        0,
        GraveyardCastKind::Flashback,
    )
    .expect("fb");
    let e2 = expect_eq(
        "fb_dst",
        graveyard_cast_exit_destination(&rec, GraveyardCastExitReason::Countered, false),
        ZoneKind::Graveyard,
    )
    .unwrap_err();
    assert!(e2.contains("MISMATCH[fb_dst]"));

    let effs = vec![
        rep(1, false, ReplacementTransformKind::Multiply(2)),
        rep(2, true, ReplacementTransformKind::Add(1)),
    ];
    let bad = apply_competing_replacements(2, &effs, Some(&[1, 2]));
    let e3 = expect_true("bad_order_should_fail", bad.is_ok()).unwrap_err();
    assert!(e3.contains("MISMATCH[bad_order_should_fail]"));
}
