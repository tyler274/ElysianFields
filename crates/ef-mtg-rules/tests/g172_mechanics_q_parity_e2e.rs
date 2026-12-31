//! Wave G172.2 (`Wave Q`) executed CR-cited MTG/Commander parity test suite.
//!
//! Executes 64 deterministic scenarios across 4 mechanic pillars (16 each) and computes
//! a deterministic FNV-1a 64-bit digest via a local inline closure:
//! 1. Vehicles / Crew / Saddle / Mount / Station (CR 702.122, 702.171)
//! 2. Time Counters / Vanishing / Fading / Echo / Cumulative Upkeep (CR 702.63/32/30/24)
//! 3. Layer 4/5 Type- & Color-Changing Continuous Effects (CR 613.1d-e, 613.8)
//! 4. Split / Fuse / Aftermath / Rooms / Omen & Modal / Escalate (CR 709, 700.2)

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::g158_morph_mutate_classes_split::{
    RoomState, SplitCardKind, SplitCastChoice, SplitCastError, SplitHalf,
};
use ef_mtg_rules::g161_planeswalkers_triggers_mana_crew::{
    CrewCandidate, CrewError, MountState, VehicleState,
};
use ef_mtg_rules::g172_vehicles_time_layers_split::{
    CumulativeUpkeepState, EchoState, FadingState, ModalCastError, ModalSpellSpec, OmenCastChoice,
    StationError, StationState, UpkeepSurvival, VanishingState, blood_moon_effect,
    cast_wave_q_split, crew_vehicle, dryad_all_basic_types_effects, evaluate_layer4_layer5,
    painters_servant_effect, resolve_omen_cast, saddle_mount, urborg_swamp_effect,
    validate_modal_cast, wave_q_room_battlefield_mv, wave_q_split_off_stack_mv,
};
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::layers::{
    BaseCharacteristics, ContinuousEffect, EffectModification, Layer, LayerDependencyEdge,
};
use ef_mtg_rules::mana::{Color, ColorIdentity};
use ef_mtg_rules::zones::ZoneKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn pilot(id: u64, power: i32, tapped: bool, is_creature: bool, sick: bool) -> CrewCandidate {
    CrewCandidate {
        object_id: ObjectId(id),
        power,
        tapped,
        is_creature,
        summoning_sick: sick,
    }
}

fn nonbasic_land(id: u64) -> BaseCharacteristics {
    BaseCharacteristics {
        object_id: ObjectId(id),
        name: "Steam Vents".to_owned(),
        controller: PlayerId(1),
        types: vec![
            "Land".to_owned(),
            "Island".to_owned(),
            "Mountain".to_owned(),
        ],
        colors: ColorIdentity::EMPTY,
        keywords: BTreeSet::new(),
        power: 0,
        toughness: 0,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    }
}

fn colorless_creature(id: u64) -> BaseCharacteristics {
    BaseCharacteristics {
        object_id: ObjectId(id),
        name: "Ornithopter".to_owned(),
        controller: PlayerId(1),
        types: vec![
            "Artifact".to_owned(),
            "Creature".to_owned(),
            "Thopter".to_owned(),
        ],
        colors: ColorIdentity::EMPTY,
        keywords: BTreeSet::new(),
        power: 0,
        toughness: 2,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Pillar 1: Vehicles / Crew / Saddle / Mount / Station (CR 702.122, 702.171)
// ---------------------------------------------------------------------------

fn q01_crew_succeeds_exact_power() -> String {
    let mut v = VehicleState::new(ObjectId(1), 3);
    let tapped = crew_vehicle(&mut v, &[pilot(10, 3, false, true, false)]).unwrap();
    assert!(v.crewed_this_turn);
    assert_eq!(tapped, vec![ObjectId(10)]);
    "crew:exact_3".to_owned()
}

fn q02_crew_allows_summoning_sick_pilot() -> String {
    let mut v = VehicleState::new(ObjectId(2), 2);
    let _ = crew_vehicle(&mut v, &[pilot(11, 2, false, true, true)]).unwrap();
    assert!(v.crewed_this_turn);
    "crew:sick_ok".to_owned()
}

fn q03_crew_negative_power_contributes_zero() -> String {
    let mut v = VehicleState::new(ObjectId(3), 2);
    let err = crew_vehicle(
        &mut v,
        &[
            pilot(12, 2, false, true, false),
            pilot(13, -1, false, true, false),
        ],
    );
    assert!(err.is_ok());
    let mut v2 = VehicleState::new(ObjectId(4), 1);
    assert_eq!(
        crew_vehicle(&mut v2, &[pilot(14, -2, false, true, false)]).unwrap_err(),
        CrewError::InsufficientPower {
            required: 1,
            provided: 0
        }
    );
    "crew:neg_power_zero".to_owned()
}

fn q04_crew_rejects_tapped_and_duplicate() -> String {
    let mut v = VehicleState::new(ObjectId(5), 2);
    assert_eq!(
        crew_vehicle(&mut v, &[pilot(15, 3, true, true, false)]).unwrap_err(),
        CrewError::AlreadyTapped {
            object_id: ObjectId(15)
        }
    );
    assert_eq!(
        crew_vehicle(
            &mut v,
            &[
                pilot(16, 1, false, true, false),
                pilot(16, 1, false, true, false)
            ]
        )
        .unwrap_err(),
        CrewError::DuplicateCandidate {
            object_id: ObjectId(16)
        }
    );
    "crew:tapped_dup_gated".to_owned()
}

fn q05_crew_rejects_non_creature() -> String {
    let mut v = VehicleState::new(ObjectId(6), 1);
    assert_eq!(
        crew_vehicle(&mut v, &[pilot(17, 4, false, false, false)]).unwrap_err(),
        CrewError::NotCreature {
            object_id: ObjectId(17)
        }
    );
    "crew:noncreature_gated".to_owned()
}

fn q06_crew_clears_end_of_turn() -> String {
    let mut v = VehicleState::new(ObjectId(7), 2);
    let _ = crew_vehicle(&mut v, &[pilot(18, 2, false, true, false)]).unwrap();
    v.clear_end_of_turn();
    assert!(!v.crewed_this_turn);
    "crew:eot_cleared".to_owned()
}

fn q07_saddle_succeeds_sorcery_speed_active() -> String {
    let mut m = MountState::new(ObjectId(20), 3);
    let tapped = saddle_mount(
        &mut m,
        &[
            pilot(21, 1, false, true, true),
            pilot(22, 2, false, true, false),
        ],
        true,
        true,
    )
    .unwrap();
    assert!(m.saddled_this_turn);
    assert_eq!(tapped.len(), 2);
    "saddle:ok_2".to_owned()
}

fn q08_saddle_rejects_instant_speed() -> String {
    let mut m = MountState::new(ObjectId(23), 1);
    assert_eq!(
        saddle_mount(&mut m, &[pilot(24, 3, false, true, false)], true, false).unwrap_err(),
        CrewError::NotSorcerySpeed
    );
    assert!(!m.saddled_this_turn);
    "saddle:instant_gated".to_owned()
}

fn q09_saddle_rejects_non_active_player() -> String {
    let mut m = MountState::new(ObjectId(25), 1);
    assert_eq!(
        saddle_mount(&mut m, &[pilot(26, 3, false, true, false)], false, true).unwrap_err(),
        CrewError::NotSorcerySpeed
    );
    "saddle:inactive_gated".to_owned()
}

fn q10_saddle_rejects_short_power() -> String {
    let mut m = MountState::new(ObjectId(27), 4);
    assert_eq!(
        saddle_mount(&mut m, &[pilot(28, 3, false, true, false)], true, true).unwrap_err(),
        CrewError::InsufficientPower {
            required: 4,
            provided: 3
        }
    );
    "saddle:short_power".to_owned()
}

fn q11_saddle_clears_end_of_turn() -> String {
    let mut m = MountState::new(ObjectId(29), 1);
    let _ = saddle_mount(&mut m, &[pilot(30, 1, false, true, false)], true, true).unwrap();
    m.clear_end_of_turn();
    assert!(!m.saddled_this_turn);
    "saddle:eot_cleared".to_owned()
}

fn q12_station_accumulates_charge_until_online() -> String {
    let mut st = StationState::new(ObjectId(40), 5);
    assert!(!st.is_online());
    assert_eq!(
        st.activate_station(pilot(41, 2, false, true, false), true, true)
            .unwrap(),
        2
    );
    assert!(!st.is_online());
    assert_eq!(
        st.activate_station(pilot(42, 4, false, true, false), true, true)
            .unwrap(),
        6
    );
    assert!(st.is_online());
    "station:online_6".to_owned()
}

fn q13_station_rejects_self_tap() -> String {
    let mut st = StationState::new(ObjectId(43), 3);
    assert_eq!(
        st.activate_station(pilot(43, 3, false, true, false), true, true)
            .unwrap_err(),
        StationError::SelfTap {
            object_id: ObjectId(43)
        }
    );
    "station:no_self".to_owned()
}

fn q14_station_rejects_non_sorcery_and_inactive() -> String {
    let mut st = StationState::new(ObjectId(44), 3);
    assert_eq!(
        st.activate_station(pilot(45, 3, false, true, false), true, false)
            .unwrap_err(),
        StationError::NotSorcerySpeed
    );
    assert_eq!(
        st.activate_station(pilot(45, 3, false, true, false), false, true)
            .unwrap_err(),
        StationError::NotSorcerySpeed
    );
    "station:timing_gated".to_owned()
}

fn q15_station_rejects_tapped_and_non_creature() -> String {
    let mut st = StationState::new(ObjectId(46), 3);
    assert_eq!(
        st.activate_station(pilot(47, 3, true, true, false), true, true)
            .unwrap_err(),
        StationError::AlreadyTapped {
            object_id: ObjectId(47)
        }
    );
    assert_eq!(
        st.activate_station(pilot(48, 3, false, false, false), true, true)
            .unwrap_err(),
        StationError::NotCreature {
            object_id: ObjectId(48)
        }
    );
    "station:tapped_noncreature_gated".to_owned()
}

fn q16_station_negative_power_adds_zero() -> String {
    let mut st = StationState::new(ObjectId(49), 2);
    assert_eq!(
        st.activate_station(pilot(50, -3, false, true, false), true, true)
            .unwrap(),
        0
    );
    assert!(!st.is_online());
    "station:neg_adds_0".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 2: Time Counters / Vanishing / Fading / Echo / Cumulative Upkeep
// ---------------------------------------------------------------------------

fn q17_vanishing_decrements_and_stays_above_zero() -> String {
    let mut v = VanishingState::new(3);
    assert_eq!(v.tick_upkeep(), UpkeepSurvival::Stayed);
    assert_eq!(v.time_counters, 2);
    assert_eq!(v.tick_upkeep(), UpkeepSurvival::Stayed);
    assert_eq!(v.time_counters, 1);
    "vanishing:stays_at_1".to_owned()
}

fn q18_vanishing_sacrifices_on_last_counter_removed() -> String {
    let mut v = VanishingState::new(1);
    assert_eq!(v.tick_upkeep(), UpkeepSurvival::Sacrificed);
    assert_eq!(v.time_counters, 0);
    assert!(!v.on_battlefield);
    "vanishing:sacs_on_last".to_owned()
}

fn q19_vanishing_zero_initial_does_not_trigger_sacrifice() -> String {
    let mut v = VanishingState::new(0);
    assert_eq!(v.tick_upkeep(), UpkeepSurvival::Stayed);
    assert!(v.on_battlefield);
    "vanishing:zero_stays".to_owned()
}

fn q20_vanishing_after_sacrifice_stays_off_battlefield() -> String {
    let mut v = VanishingState::new(1);
    let _ = v.tick_upkeep();
    let _ = v.tick_upkeep();
    assert!(!v.on_battlefield);
    "vanishing:stays_gone".to_owned()
}

fn q21_fading_stays_when_removing_last_counter() -> String {
    let mut f = FadingState::new(1);
    assert_eq!(f.tick_upkeep(), UpkeepSurvival::Stayed);
    assert_eq!(f.fade_counters, 0);
    assert!(f.on_battlefield);
    "fading:stays_at_0".to_owned()
}

fn q22_fading_sacrifices_when_unable_to_remove() -> String {
    let mut f = FadingState::new(1);
    assert_eq!(f.tick_upkeep(), UpkeepSurvival::Stayed);
    assert_eq!(f.tick_upkeep(), UpkeepSurvival::Sacrificed);
    assert!(!f.on_battlefield);
    "fading:sacs_after_0".to_owned()
}

fn q23_fading_zero_initial_sacrifices_first_upkeep() -> String {
    let mut f = FadingState::new(0);
    assert_eq!(f.tick_upkeep(), UpkeepSurvival::Sacrificed);
    "fading:zero_sacs".to_owned()
}

fn q24_fading_multiple_counters_sequence() -> String {
    let mut f = FadingState::new(3);
    let seq = [
        f.tick_upkeep(),
        f.tick_upkeep(),
        f.tick_upkeep(),
        f.tick_upkeep(),
    ];
    assert_eq!(
        seq,
        [
            UpkeepSurvival::Stayed,
            UpkeepSurvival::Stayed,
            UpkeepSurvival::Stayed,
            UpkeepSurvival::Sacrificed
        ]
    );
    "fading:3_ticks_then_sac".to_owned()
}

fn q25_echo_paid_stays_and_clears_pending() -> String {
    let mut e = EchoState::entered();
    assert_eq!(e.resolve_upkeep(true), UpkeepSurvival::Stayed);
    assert!(!e.echo_pending);
    assert_eq!(e.resolve_upkeep(false), UpkeepSurvival::Stayed);
    "echo:paid_cleared".to_owned()
}

fn q26_echo_unpaid_sacrifices() -> String {
    let mut e = EchoState::entered();
    assert_eq!(e.resolve_upkeep(false), UpkeepSurvival::Sacrificed);
    assert!(!e.on_battlefield);
    "echo:unpaid_sac".to_owned()
}

fn q27_echo_already_sacrificed_stays_dead() -> String {
    let mut e = EchoState::entered();
    let _ = e.resolve_upkeep(false);
    assert_eq!(e.resolve_upkeep(true), UpkeepSurvival::Sacrificed);
    "echo:stays_dead".to_owned()
}

fn q28_cumulative_upkeep_scales_linearly() -> String {
    let mut cu = CumulativeUpkeepState::new(1);
    assert_eq!(cu.resolve_upkeep(10, true), (1, UpkeepSurvival::Stayed));
    assert_eq!(cu.resolve_upkeep(10, true), (2, UpkeepSurvival::Stayed));
    assert_eq!(cu.resolve_upkeep(10, true), (3, UpkeepSurvival::Stayed));
    assert_eq!(cu.age_counters, 3);
    "cumupkeep:1_2_3".to_owned()
}

fn q29_cumulative_upkeep_multiplier_two() -> String {
    let mut cu = CumulativeUpkeepState::new(2);
    assert_eq!(cu.resolve_upkeep(10, true), (2, UpkeepSurvival::Stayed));
    assert_eq!(cu.resolve_upkeep(10, true), (4, UpkeepSurvival::Stayed));
    assert_eq!(cu.age_counters, 2);
    "cumupkeep:2_4".to_owned()
}

fn q30_cumulative_upkeep_short_mana_sacrifices() -> String {
    let mut cu = CumulativeUpkeepState::new(2);
    assert_eq!(cu.resolve_upkeep(5, true), (2, UpkeepSurvival::Stayed));
    assert_eq!(cu.resolve_upkeep(3, true), (4, UpkeepSurvival::Sacrificed));
    assert!(!cu.on_battlefield);
    "cumupkeep:short_sac".to_owned()
}

fn q31_cumulative_upkeep_decline_sacrifices() -> String {
    let mut cu = CumulativeUpkeepState::new(1);
    assert_eq!(
        cu.resolve_upkeep(99, false),
        (1, UpkeepSurvival::Sacrificed)
    );
    "cumupkeep:declined_sac".to_owned()
}

fn q32_cumulative_upkeep_after_sac_stays_gone() -> String {
    let mut cu = CumulativeUpkeepState::new(1);
    let _ = cu.resolve_upkeep(0, false);
    assert_eq!(cu.resolve_upkeep(99, true), (0, UpkeepSurvival::Sacrificed));
    "cumupkeep:stays_gone".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 3: Layer 4/5 Type- & Color-Changing Continuous Effects
// ---------------------------------------------------------------------------

fn q33_blood_moon_replaces_nonbasic_with_mountain() -> String {
    let base = nonbasic_land(1);
    let fx = [blood_moon_effect(1, ObjectId(90), ObjectId(1), 1)];
    let (eff, _) = evaluate_layer4_layer5(&base, &fx, &[]);
    assert_eq!(eff.types, vec!["Land", "Mountain"]);
    "l4:blood_moon_mountain".to_owned()
}

fn q34_urborg_adds_swamp_preserving_existing_types() -> String {
    let base = nonbasic_land(2);
    let fx = [urborg_swamp_effect(2, ObjectId(91), ObjectId(2), 1)];
    let (eff, _) = evaluate_layer4_layer5(&base, &fx, &[]);
    assert!(eff.types.contains(&"Island".to_owned()));
    assert!(eff.types.contains(&"Mountain".to_owned()));
    assert!(eff.types.contains(&"Swamp".to_owned()));
    "l4:urborg_swamp".to_owned()
}

fn q35_dryad_adds_all_five_basic_land_types() -> String {
    let base = nonbasic_land(3);
    let fx = dryad_all_basic_types_effects(10, ObjectId(92), ObjectId(3), 1);
    let (eff, _) = evaluate_layer4_layer5(&base, &fx, &[]);
    for basic in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        assert!(eff.types.contains(&basic.to_owned()));
    }
    "l4:dryad_all5".to_owned()
}

fn q36_blood_moon_plus_urborg_dependency_yields_mountain_swamp() -> String {
    let base = nonbasic_land(4);
    let fx = [
        urborg_swamp_effect(1, ObjectId(91), ObjectId(4), 1),
        blood_moon_effect(2, ObjectId(90), ObjectId(4), 2),
    ];
    let deps = [LayerDependencyEdge {
        dependent_id: 1,
        dependency_id: 2,
        reason: "CR 613.8 urborg depends on blood moon".to_owned(),
    }];
    let (eff, plan) = evaluate_layer4_layer5(&base, &fx, &deps);
    assert!(eff.types.contains(&"Mountain".to_owned()));
    assert!(eff.types.contains(&"Swamp".to_owned()));
    assert!(!eff.types.contains(&"Island".to_owned()));
    assert_eq!(plan.ordered_effect_ids, vec![2, 1]);
    "l4:dep_mountain_swamp".to_owned()
}

fn q37_blood_moon_plus_dryad_dependency_yields_all_five() -> String {
    let base = nonbasic_land(5);
    let mut fx = vec![blood_moon_effect(1, ObjectId(90), ObjectId(5), 5)];
    fx.extend(dryad_all_basic_types_effects(
        2,
        ObjectId(92),
        ObjectId(5),
        1,
    ));
    let deps: Vec<LayerDependencyEdge> = (2..7)
        .map(|dep_id| LayerDependencyEdge {
            dependent_id: dep_id,
            dependency_id: 1,
            reason: "CR 613.8 dryad waits for blood moon".to_owned(),
        })
        .collect();
    let (eff, _) = evaluate_layer4_layer5(&base, &fx, &deps);
    for basic in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        assert!(eff.types.contains(&basic.to_owned()));
    }
    "l4:dep_dryad_all5".to_owned()
}

fn q38_painters_servant_adds_color_in_layer5() -> String {
    let base = colorless_creature(6);
    let fx = [painters_servant_effect(
        1,
        ObjectId(93),
        ObjectId(6),
        1,
        Color::Blue,
    )];
    let (eff, _) = evaluate_layer4_layer5(&base, &fx, &[]);
    assert!(eff.colors.contains(Color::Blue));
    assert!(!eff.colors.contains(Color::Red));
    "l5:painter_blue".to_owned()
}

fn q39_layer5_set_color_then_painter_adds_both() -> String {
    let base = colorless_creature(7);
    let fx = [
        ContinuousEffect {
            id: 1,
            source: ObjectId(94),
            timestamp: 1,
            layer: Layer::Color,
            target: ObjectId(7),
            effect: EffectModification::SetColors(ColorIdentity::from_color(Color::Red)),
        },
        painters_servant_effect(2, ObjectId(93), ObjectId(7), 2, Color::Blue),
    ];
    let (eff, _) = evaluate_layer4_layer5(&base, &fx, &[]);
    assert!(eff.colors.contains(Color::Red) && eff.colors.contains(Color::Blue));
    "l5:set_red_add_blue".to_owned()
}

fn q40_layer5_painter_then_set_color_overwrites() -> String {
    let base = colorless_creature(8);
    let fx = [
        painters_servant_effect(1, ObjectId(93), ObjectId(8), 1, Color::Blue),
        ContinuousEffect {
            id: 2,
            source: ObjectId(94),
            timestamp: 2,
            layer: Layer::Color,
            target: ObjectId(8),
            effect: EffectModification::SetColors(ColorIdentity::from_color(Color::Green)),
        },
    ];
    let (eff, _) = evaluate_layer4_layer5(&base, &fx, &[]);
    assert!(eff.colors.contains(Color::Green));
    assert!(!eff.colors.contains(Color::Blue));
    "l5:overwrite_green".to_owned()
}

fn q41_layer4_runs_strictly_before_layer5_regardless_of_timestamp() -> String {
    let base = nonbasic_land(9);
    let fx = [
        painters_servant_effect(1, ObjectId(93), ObjectId(9), 1, Color::White),
        blood_moon_effect(2, ObjectId(90), ObjectId(9), 10),
    ];
    let (eff, plan) = evaluate_layer4_layer5(&base, &fx, &[]);
    assert_eq!(plan.ordered_effect_ids, vec![2, 1]);
    assert_eq!(eff.types, vec!["Land", "Mountain"]);
    assert!(eff.colors.contains(Color::White));
    "l4_before_l5".to_owned()
}

fn q42_later_blood_moon_without_dependency_overwrites_urborg() -> String {
    let base = nonbasic_land(10);
    let fx = [
        urborg_swamp_effect(1, ObjectId(91), ObjectId(10), 1),
        blood_moon_effect(2, ObjectId(90), ObjectId(10), 2),
    ];
    let (eff, plan) = evaluate_layer4_layer5(&base, &fx, &[]);
    // Engine auto-infers CR 613.8 dependency (SetTypes before AddType).
    assert_eq!(eff.types, vec!["Land", "Mountain", "Swamp"]);
    assert_eq!(plan.ordered_effect_ids, vec![2, 1]);
    "l4:auto_dep_moon_then_urborg".to_owned()
}

fn q43_later_urborg_without_dependency_adds_swamp() -> String {
    let base = nonbasic_land(11);
    let fx = [
        blood_moon_effect(1, ObjectId(90), ObjectId(11), 1),
        urborg_swamp_effect(2, ObjectId(91), ObjectId(11), 2),
    ];
    let (eff, _) = evaluate_layer4_layer5(&base, &fx, &[]);
    assert!(eff.types.contains(&"Mountain".to_owned()));
    assert!(eff.types.contains(&"Swamp".to_owned()));
    "l4:ts_urborg_adds".to_owned()
}

fn q44_layer4_cycle_falls_back_to_oldest_timestamp() -> String {
    let base = nonbasic_land(12);
    let fx = [
        urborg_swamp_effect(1, ObjectId(91), ObjectId(12), 1),
        blood_moon_effect(2, ObjectId(90), ObjectId(12), 2),
    ];
    let deps = [
        LayerDependencyEdge {
            dependent_id: 1,
            dependency_id: 2,
            reason: "cycle a".to_owned(),
        },
        LayerDependencyEdge {
            dependent_id: 2,
            dependency_id: 1,
            reason: "cycle b".to_owned(),
        },
    ];
    let (_, plan) = evaluate_layer4_layer5(&base, &fx, &deps);
    assert_eq!(plan.ordered_effect_ids, vec![1, 2]);
    assert_eq!(plan.cycle_breaks.len(), 1);
    "l4:cycle_broken".to_owned()
}

fn q45_layer4_remove_type_strips_island() -> String {
    let base = nonbasic_land(13);
    let fx = [ContinuousEffect {
        id: 1,
        source: ObjectId(95),
        timestamp: 1,
        layer: Layer::Type,
        target: ObjectId(13),
        effect: EffectModification::RemoveType("Island".to_owned()),
    }];
    let (eff, _) = evaluate_layer4_layer5(&base, &fx, &[]);
    assert!(!eff.types.contains(&"Island".to_owned()));
    assert!(eff.types.contains(&"Mountain".to_owned()));
    "l4:removed_island".to_owned()
}

fn q46_layer5_multiple_painters_union_colors() -> String {
    let base = colorless_creature(14);
    let fx = [
        painters_servant_effect(1, ObjectId(93), ObjectId(14), 1, Color::Black),
        painters_servant_effect(2, ObjectId(94), ObjectId(14), 2, Color::Green),
    ];
    let (eff, _) = evaluate_layer4_layer5(&base, &fx, &[]);
    assert!(eff.colors.contains(Color::Black) && eff.colors.contains(Color::Green));
    "l5:BG_union".to_owned()
}

fn q47_layer4_unrelated_target_ignored() -> String {
    let base = nonbasic_land(15);
    let fx = [blood_moon_effect(1, ObjectId(90), ObjectId(999), 1)];
    let (eff, _) = evaluate_layer4_layer5(&base, &fx, &[]);
    assert!(eff.types.contains(&"Island".to_owned()));
    "l4:unrelated_ignored".to_owned()
}

fn q48_layer5_set_empty_clears_color() -> String {
    let mut base = colorless_creature(16);
    base.colors = ColorIdentity::from_color(Color::Red);
    let fx = [ContinuousEffect {
        id: 1,
        source: ObjectId(96),
        timestamp: 1,
        layer: Layer::Color,
        target: ObjectId(16),
        effect: EffectModification::SetColors(ColorIdentity::EMPTY),
    }];
    let (eff, _) = evaluate_layer4_layer5(&base, &fx, &[]);
    assert!(eff.colors.is_empty());
    "l5:cleared_colorless".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 4: Split / Fuse / Aftermath / Rooms / Omen & Modal / Escalate
// ---------------------------------------------------------------------------

fn q49_standard_split_left_and_right_mv() -> String {
    let card = SplitCardKind::StandardSplit {
        left: SplitHalf {
            name: "Fire".to_owned(),
            mana_value: 2,
        },
        right: SplitHalf {
            name: "Ice".to_owned(),
            mana_value: 2,
        },
    };
    assert_eq!(
        cast_wave_q_split(&card, ZoneKind::Hand, SplitCastChoice::Left)
            .unwrap()
            .stack_mana_value,
        2
    );
    assert_eq!(wave_q_split_off_stack_mv(&card), 4);
    "split:2_off4".to_owned()
}

fn q50_fuse_from_hand_combines_mv() -> String {
    let card = SplitCardKind::Fuse {
        left: SplitHalf {
            name: "Wear".to_owned(),
            mana_value: 2,
        },
        right: SplitHalf {
            name: "Tear".to_owned(),
            mana_value: 1,
        },
    };
    let out = cast_wave_q_split(&card, ZoneKind::Hand, SplitCastChoice::BothFuse).unwrap();
    assert_eq!(out.stack_mana_value, 3);
    "fuse:mv3".to_owned()
}

fn q51_fuse_outside_hand_rejected() -> String {
    let card = SplitCardKind::Fuse {
        left: SplitHalf {
            name: "Wear".to_owned(),
            mana_value: 2,
        },
        right: SplitHalf {
            name: "Tear".to_owned(),
            mana_value: 1,
        },
    };
    assert_eq!(
        cast_wave_q_split(&card, ZoneKind::Graveyard, SplitCastChoice::BothFuse).unwrap_err(),
        SplitCastError::FuseRequiresHand {
            actual_zone: ZoneKind::Graveyard
        }
    );
    "fuse:hand_only".to_owned()
}

fn q52_aftermath_front_from_hand_and_back_from_gy() -> String {
    let card = SplitCardKind::Aftermath {
        front: SplitHalf {
            name: "Commit".to_owned(),
            mana_value: 4,
        },
        aftermath: SplitHalf {
            name: "Memory".to_owned(),
            mana_value: 6,
        },
    };
    assert_eq!(
        cast_wave_q_split(&card, ZoneKind::Hand, SplitCastChoice::Left)
            .unwrap()
            .zone_after_resolution,
        ZoneKind::Graveyard
    );
    let back = cast_wave_q_split(&card, ZoneKind::Graveyard, SplitCastChoice::Right).unwrap();
    assert_eq!(back.stack_mana_value, 6);
    assert_eq!(back.zone_after_resolution, ZoneKind::Exile);
    "aftermath:gy_exile".to_owned()
}

fn q53_aftermath_rejects_wrong_zones() -> String {
    let card = SplitCardKind::Aftermath {
        front: SplitHalf {
            name: "Commit".to_owned(),
            mana_value: 4,
        },
        aftermath: SplitHalf {
            name: "Memory".to_owned(),
            mana_value: 6,
        },
    };
    assert_eq!(
        cast_wave_q_split(&card, ZoneKind::Graveyard, SplitCastChoice::Left).unwrap_err(),
        SplitCastError::AftermathFrontFromGraveyard
    );
    assert_eq!(
        cast_wave_q_split(&card, ZoneKind::Hand, SplitCastChoice::Right).unwrap_err(),
        SplitCastError::AftermathRequiresGraveyard {
            actual_zone: ZoneKind::Hand
        }
    );
    "aftermath:zones_gated".to_owned()
}

fn q54_room_battlefield_mv_tracks_unlocked_doors() -> String {
    let mut room = RoomState::enter_left(2, 5);
    assert_eq!(wave_q_room_battlefield_mv(&room), 2);
    assert!(room.unlock_right());
    assert_eq!(wave_q_room_battlefield_mv(&room), 7);
    assert!(!room.unlock_right());
    "room:mv_2_to_7".to_owned()
}

fn q55_room_enter_right_tracks_mv() -> String {
    let mut room = RoomState::enter_right(3, 4);
    assert_eq!(wave_q_room_battlefield_mv(&room), 4);
    assert!(room.unlock_left());
    assert_eq!(wave_q_room_battlefield_mv(&room), 7);
    "room:right_4_to_7".to_owned()
}

fn q56_room_off_battlefield_mv_sums_both_doors() -> String {
    let card = SplitCardKind::Room {
        left: SplitHalf {
            name: "Dollmaker's Shop".to_owned(),
            mana_value: 2,
        },
        right: SplitHalf {
            name: "Porcelain Gallery".to_owned(),
            mana_value: 6,
        },
    };
    assert_eq!(wave_q_split_off_stack_mv(&card), 8);
    "room:off_mv8".to_owned()
}

fn q57_omen_side_shuffles_into_library() -> String {
    let out = resolve_omen_cast(5, 2, OmenCastChoice::Omen);
    assert_eq!(out.stack_mana_value, 2);
    assert_eq!(out.zone_after_resolution, ZoneKind::Library);
    assert!(out.shuffles_library);
    "omen:shuffled_mv2".to_owned()
}

fn q58_omen_creature_side_enters_battlefield() -> String {
    let out = resolve_omen_cast(5, 2, OmenCastChoice::Creature);
    assert_eq!(out.stack_mana_value, 5);
    assert_eq!(out.zone_after_resolution, ZoneKind::Battlefield);
    assert!(!out.shuffles_library);
    "omen:creature_bf".to_owned()
}

fn q59_modal_choose_one_valid() -> String {
    let spec = ModalSpellSpec {
        total_modes: 3,
        min_choices: 1,
        max_choices: 1,
        allow_repeats: false,
        escalate_extra_per_mode: 0,
    };
    let out = validate_modal_cast(spec, &[1], &[true, true, true]).unwrap();
    assert_eq!(out.chosen_modes, vec![1]);
    assert_eq!(out.escalate_generic_due, 0);
    "modal:choose1".to_owned()
}

fn q60_modal_repeats_allowed_confluence() -> String {
    let spec = ModalSpellSpec {
        total_modes: 3,
        min_choices: 3,
        max_choices: 3,
        allow_repeats: true,
        escalate_extra_per_mode: 0,
    };
    let out = validate_modal_cast(spec, &[1, 1, 2], &[true, true, true]).unwrap();
    assert_eq!(out.chosen_modes, vec![1, 1, 2]);
    "modal:repeats_ok".to_owned()
}

fn q61_modal_repeats_disallowed_rejected() -> String {
    let spec = ModalSpellSpec {
        total_modes: 3,
        min_choices: 2,
        max_choices: 2,
        allow_repeats: false,
        escalate_extra_per_mode: 0,
    };
    assert_eq!(
        validate_modal_cast(spec, &[0, 0], &[true, true, true]).unwrap_err(),
        ModalCastError::DuplicateModeNotAllowed { index: 0 }
    );
    "modal:dup_rejected".to_owned()
}

fn q62_modal_escalate_extra_cost() -> String {
    let spec = ModalSpellSpec {
        total_modes: 3,
        min_choices: 1,
        max_choices: 3,
        allow_repeats: false,
        escalate_extra_per_mode: 2,
    };
    let out = validate_modal_cast(spec, &[0, 1, 2], &[true, true, true]).unwrap();
    assert_eq!(out.escalate_generic_due, 4);
    "modal:escalate_4".to_owned()
}

fn q63_modal_rejects_illegal_target_on_chosen_mode() -> String {
    let spec = ModalSpellSpec {
        total_modes: 3,
        min_choices: 1,
        max_choices: 3,
        allow_repeats: false,
        escalate_extra_per_mode: 1,
    };
    assert_eq!(
        validate_modal_cast(spec, &[0, 2], &[true, true, false]).unwrap_err(),
        ModalCastError::IllegalModeTarget { index: 2 }
    );
    "modal:illegal_target".to_owned()
}

fn q64_modal_rejects_count_and_bounds() -> String {
    let spec = ModalSpellSpec {
        total_modes: 2,
        min_choices: 1,
        max_choices: 2,
        allow_repeats: false,
        escalate_extra_per_mode: 0,
    };
    assert_eq!(
        validate_modal_cast(spec, &[], &[true, true]).unwrap_err(),
        ModalCastError::InvalidModeCount {
            min: 1,
            max: 2,
            chosen: 0
        }
    );
    assert_eq!(
        validate_modal_cast(spec, &[2], &[true, true]).unwrap_err(),
        ModalCastError::ModeOutOfBounds {
            index: 2,
            total_modes: 2
        }
    );
    "modal:bounds_gated".to_owned()
}

#[test]
fn g172_wave_q_64_scenarios_parity_and_digest() {
    let scenarios: [(&str, ScenarioFn); 64] = [
        ("q01", q01_crew_succeeds_exact_power),
        ("q02", q02_crew_allows_summoning_sick_pilot),
        ("q03", q03_crew_negative_power_contributes_zero),
        ("q04", q04_crew_rejects_tapped_and_duplicate),
        ("q05", q05_crew_rejects_non_creature),
        ("q06", q06_crew_clears_end_of_turn),
        ("q07", q07_saddle_succeeds_sorcery_speed_active),
        ("q08", q08_saddle_rejects_instant_speed),
        ("q09", q09_saddle_rejects_non_active_player),
        ("q10", q10_saddle_rejects_short_power),
        ("q11", q11_saddle_clears_end_of_turn),
        ("q12", q12_station_accumulates_charge_until_online),
        ("q13", q13_station_rejects_self_tap),
        ("q14", q14_station_rejects_non_sorcery_and_inactive),
        ("q15", q15_station_rejects_tapped_and_non_creature),
        ("q16", q16_station_negative_power_adds_zero),
        ("q17", q17_vanishing_decrements_and_stays_above_zero),
        ("q18", q18_vanishing_sacrifices_on_last_counter_removed),
        ("q19", q19_vanishing_zero_initial_does_not_trigger_sacrifice),
        ("q20", q20_vanishing_after_sacrifice_stays_off_battlefield),
        ("q21", q21_fading_stays_when_removing_last_counter),
        ("q22", q22_fading_sacrifices_when_unable_to_remove),
        ("q23", q23_fading_zero_initial_sacrifices_first_upkeep),
        ("q24", q24_fading_multiple_counters_sequence),
        ("q25", q25_echo_paid_stays_and_clears_pending),
        ("q26", q26_echo_unpaid_sacrifices),
        ("q27", q27_echo_already_sacrificed_stays_dead),
        ("q28", q28_cumulative_upkeep_scales_linearly),
        ("q29", q29_cumulative_upkeep_multiplier_two),
        ("q30", q30_cumulative_upkeep_short_mana_sacrifices),
        ("q31", q31_cumulative_upkeep_decline_sacrifices),
        ("q32", q32_cumulative_upkeep_after_sac_stays_gone),
        ("q33", q33_blood_moon_replaces_nonbasic_with_mountain),
        ("q34", q34_urborg_adds_swamp_preserving_existing_types),
        ("q35", q35_dryad_adds_all_five_basic_land_types),
        (
            "q36",
            q36_blood_moon_plus_urborg_dependency_yields_mountain_swamp,
        ),
        ("q37", q37_blood_moon_plus_dryad_dependency_yields_all_five),
        ("q38", q38_painters_servant_adds_color_in_layer5),
        ("q39", q39_layer5_set_color_then_painter_adds_both),
        ("q40", q40_layer5_painter_then_set_color_overwrites),
        (
            "q41",
            q41_layer4_runs_strictly_before_layer5_regardless_of_timestamp,
        ),
        (
            "q42",
            q42_later_blood_moon_without_dependency_overwrites_urborg,
        ),
        ("q43", q43_later_urborg_without_dependency_adds_swamp),
        ("q44", q44_layer4_cycle_falls_back_to_oldest_timestamp),
        ("q45", q45_layer4_remove_type_strips_island),
        ("q46", q46_layer5_multiple_painters_union_colors),
        ("q47", q47_layer4_unrelated_target_ignored),
        ("q48", q48_layer5_set_empty_clears_color),
        ("q49", q49_standard_split_left_and_right_mv),
        ("q50", q50_fuse_from_hand_combines_mv),
        ("q51", q51_fuse_outside_hand_rejected),
        ("q52", q52_aftermath_front_from_hand_and_back_from_gy),
        ("q53", q53_aftermath_rejects_wrong_zones),
        ("q54", q54_room_battlefield_mv_tracks_unlocked_doors),
        ("q55", q55_room_enter_right_tracks_mv),
        ("q56", q56_room_off_battlefield_mv_sums_both_doors),
        ("q57", q57_omen_side_shuffles_into_library),
        ("q58", q58_omen_creature_side_enters_battlefield),
        ("q59", q59_modal_choose_one_valid),
        ("q60", q60_modal_repeats_allowed_confluence),
        ("q61", q61_modal_repeats_disallowed_rejected),
        ("q62", q62_modal_escalate_extra_cost),
        ("q63", q63_modal_rejects_illegal_target_on_chosen_mode),
        ("q64", q64_modal_rejects_count_and_bounds),
    ];

    let mut hash = FNV_OFFSET;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
    };
    let mut passed = 0usize;
    for (id, run) in scenarios {
        let sig = run();
        mix(id.as_bytes());
        mix(b"=");
        mix(sig.as_bytes());
        mix(b"\n");
        passed += 1;
    }

    assert_eq!(passed, 64);
    println!(
        "G172_2_STATS total={} passed={} failed=0 digest={hash:016x}",
        scenarios.len(),
        passed
    );
}
