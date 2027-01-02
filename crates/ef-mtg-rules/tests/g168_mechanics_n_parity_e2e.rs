//! Wave G168.2 (`Wave N`) executed CR-cited MTG/Commander parity test suite.
//!
//! Executes 64 deterministic scenarios across 4 mechanic clusters (16 each) and computes
//! a deterministic FNV-1a 64-bit digest over all scenario outcomes:
//! 1. Mutate / Bestow / Reconfigure / Living Weapon / For Mirrodin!
//!    (CR 702.140, 702.103, 702.151, 702.92, 702.163)
//! 2. Daybound / Nightbound / Disturb / Craft / Transforming DFCs
//!    (CR 702.145, 702.146, 702.167, 712)
//! 3. Dungeons & Venture / The Ring Tempts You / Class & Case Enchantments
//!    (CR 309, 701.46, 701.52, 716, 719)
//! 4. Split Second / Phyrexian Mana / Improvise / Emerge / Undaunted / Assist
//!    (CR 702.61, 107.4f, 702.126, 702.119, 702.125, 702.132)

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_mtg_rules::commander::{RulesInitiativeState, RulesUndercityRoom};
use ef_mtg_rules::g155_attachments_daynight_xspells::DayNightController;
use ef_mtg_rules::g158_morph_mutate_classes_split::{
    ClassEnchantment, LevelError, UndercityBranch,
};
use ef_mtg_rules::g159_mutate_copy_mana_combat::{
    MergedPermanent, MutateComponent, MutateError, MutatePlacement, MutateResolution,
};
use ef_mtg_rules::g160_suspect_dfc_tokens_evasion::{TdfcTransformError, try_transform_tdfc};
use ef_mtg_rules::g168_mutate_daynight_dungeons_costs::{
    AssistError, BestowState, CaseEnchantment, CaseError, ClassicDungeon, CraftError,
    CraftMaterial, DisturbError, DisturbPermanent, DungeonBranch, DungeonProgressState,
    ImproviseError, LivingEquipmentKind, PhyrexianChoice, PhyrexianPaymentError,
    ReconfigureContext, ReconfigureError, ReconfigureState, RingTemptsState, SplitSecondActionKind,
    SplitSecondError, advance_class_safely, check_action_under_split_second, claim_initiative_room,
    compute_emerge_cost, compute_improvise_cost, compute_undaunted_cost,
    enter_daybound_or_nightbound, living_equipment_token_survives_detach, pay_cost_with_phyrexian,
    resolve_assist_cost, resolve_craft_ability, resolve_living_equipment_etb, resolve_mutate_merge,
    single_color_pool, venture_undercity_branch,
};
use ef_mtg_rules::ids::{CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::mana::{Color, ManaCost, ManaSymbol, ManaUnit};
use ef_mtg_rules::state::{CounterKind, PermanentState, TapState};
use ef_mtg_rules::zones::{AttachmentRegistry, ZoneKind};
use ef_mtg_rules::{DayNightState, DfcFace, DfcFaceSpec, DfcState};
use ef_mtg_rules::{ManaPool, transform_permanent};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

fn component(
    id: u64,
    name: &str,
    p: i32,
    t: i32,
    subtypes: &[&str],
    abilities: &[&str],
) -> MutateComponent {
    MutateComponent {
        object_id: ObjectId(id),
        name: name.to_owned(),
        power: p,
        toughness: t,
        subtypes: subtypes.iter().map(|s| (*s).to_owned()).collect(),
        abilities: abilities.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn sample_dfc() -> DfcState {
    let front = DfcFaceSpec::creature("Front Relic", CardDefId::new("relic_front"), 2, 1, 3)
        .with_card_type("Artifact")
        .with_subtype("Construct");
    let back = DfcFaceSpec::creature("Awakened Colossus", CardDefId::new("relic_back"), 0, 5, 5)
        .with_card_type("Artifact")
        .with_subtype("Golem")
        .with_ability("trample");
    DfcState::new(front, back)
}

fn make_perm(id: u64, owner: u32) -> PermanentState {
    PermanentState {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new("relic_front"),
        controller: PlayerId(owner),
        owner: PlayerId(owner),
        tapped_state: TapState::Tapped,
        counters: BTreeMap::from([(CounterKind::PlusOnePlusOne, 2)]),
        power: 1,
        toughness: 3,
        marked_damage: 0,
        is_creature: true,
    }
}

type ScenarioFn = fn() -> String;

// ---------------------------------------------------------------------------
// Cluster 1: Mutate / Bestow / Reconfigure / Living Weapon / For Mirrodin!
// ---------------------------------------------------------------------------

fn n01_mutate_over_replaces_top_characteristics_merges_abilities() -> String {
    let mut stack =
        MergedPermanent::new(component(1, "Gilded Goose", 0, 2, &["Bird"], &["flying"]));
    let out = resolve_mutate_merge(
        &mut stack,
        component(2, "Gemrazer", 4, 4, &["Beast"], &["reach", "trample"]),
        MutatePlacement::Over,
        true,
    )
    .unwrap();
    assert_eq!(out.resolution, MutateResolution::Merged);
    assert_eq!(out.top_name, "Gemrazer");
    assert_eq!(out.top_pt, (4, 4));
    assert_eq!(out.stack_depth, 2);
    assert_eq!(out.abilities, vec!["reach", "trample", "flying"]);
    format!(
        "{}:{}x{}:{}",
        out.top_name,
        out.top_pt.0,
        out.top_pt.1,
        out.abilities.len()
    )
}

fn n02_mutate_under_retains_top_pt_adds_bottom_abilities() -> String {
    let mut stack = MergedPermanent::new(component(
        3,
        "Paradise Druid",
        2,
        1,
        &["Elf", "Druid"],
        &["hexproof_untapped"],
    ));
    let out = resolve_mutate_merge(
        &mut stack,
        component(
            4,
            "Migratory Greathorn",
            3,
            4,
            &["Beast"],
            &["ramp_on_mutate"],
        ),
        MutatePlacement::Under,
        true,
    )
    .unwrap();
    assert_eq!(out.top_name, "Paradise Druid");
    assert_eq!(out.top_pt, (2, 1));
    assert_eq!(out.abilities, vec!["hexproof_untapped", "ramp_on_mutate"]);
    format!(
        "{}:{}x{}:{}",
        out.top_name, out.top_pt.0, out.top_pt.1, out.stack_depth
    )
}

fn n03_mutate_rejects_human_target() -> String {
    let mut stack = MergedPermanent::new(component(
        5,
        "Village Recruit",
        1,
        1,
        &["Human", "Soldier"],
        &[],
    ));
    let err = resolve_mutate_merge(
        &mut stack,
        component(6, "Sea-Dasher Octopus", 2, 2, &["Octopus"], &["flash"]),
        MutatePlacement::Over,
        true,
    )
    .unwrap_err();
    assert_eq!(
        err,
        MutateError::TargetIsHuman {
            object_id: ObjectId(5)
        }
    );
    "err:human_rejected".to_owned()
}

fn n04_mutate_missing_target_resolves_as_separate_creature() -> String {
    let mut stack = MergedPermanent::new(component(7, "Original Target", 1, 1, &["Beast"], &[]));
    let out = resolve_mutate_merge(
        &mut stack,
        component(
            8,
            "Auspicious Starrix",
            6,
            6,
            &["Elk", "Beast"],
            &["exile_permanents"],
        ),
        MutatePlacement::Over,
        false,
    )
    .unwrap();
    assert!(matches!(
        out.resolution,
        MutateResolution::ResolvedSeparatelyAsCreature(_)
    ));
    assert_eq!(out.stack_depth, 1);
    assert_eq!(out.top_name, "Auspicious Starrix");
    format!("separate:{}:{}", out.top_name, out.stack_depth)
}

fn n05_mutate_leave_battlefield_splits_all_components() -> String {
    let mut stack = MergedPermanent::new(component(10, "Base", 1, 1, &["Cat"], &[]));
    let _ = resolve_mutate_merge(
        &mut stack,
        component(11, "Top", 3, 3, &["Elemental"], &["haste"]),
        MutatePlacement::Over,
        true,
    )
    .unwrap();
    let _ = resolve_mutate_merge(
        &mut stack,
        component(12, "Bottom", 2, 4, &["Beast"], &["vigilance"]),
        MutatePlacement::Under,
        true,
    )
    .unwrap();
    let split = stack.leave_battlefield(ZoneKind::Hand);
    assert_eq!(
        split,
        vec![
            (ObjectId(11), ZoneKind::Hand),
            (ObjectId(10), ZoneKind::Hand),
            (ObjectId(12), ZoneKind::Hand)
        ]
    );
    format!("split:{}", split.len())
}

fn n06_bestow_attaches_as_aura_not_creature() -> String {
    let mut reg = AttachmentRegistry::new();
    let state = BestowState::resolve_bestow(ObjectId(20), ObjectId(21), true, &mut reg);
    assert!(state.is_aura());
    assert!(!state.is_creature());
    assert!(reg.is_attached_to(ObjectId(20), ObjectId(21)));
    "bestow:aura".to_owned()
}

fn n07_bestow_missing_host_enters_as_enchantment_creature() -> String {
    let mut reg = AttachmentRegistry::new();
    let state = BestowState::resolve_bestow(ObjectId(22), ObjectId(23), false, &mut reg);
    assert!(!state.is_aura());
    assert!(state.is_creature());
    assert!(reg.is_empty());
    "bestow:creature_fallback".to_owned()
}

fn n08_bestow_host_leaves_reverts_to_creature() -> String {
    let mut reg = AttachmentRegistry::new();
    let mut state = BestowState::resolve_bestow(ObjectId(24), ObjectId(25), true, &mut reg);
    assert!(state.on_host_left_battlefield(&mut reg));
    assert!(state.is_creature());
    assert!(reg.is_empty());
    assert!(!state.on_host_left_battlefield(&mut reg));
    "bestow:reverted".to_owned()
}

fn n09_reconfigure_attach_ceases_creature() -> String {
    let mut reg = AttachmentRegistry::new();
    let mut rec = ReconfigureState::new(ObjectId(30));
    let ctx = ReconfigureContext {
        actor: PlayerId(1),
        controller: PlayerId(1),
        sorcery_speed: true,
    };
    assert!(rec.is_creature());
    rec.attach(ctx, ObjectId(31), true, &mut reg).unwrap();
    assert!(!rec.is_creature());
    assert_eq!(rec.attached_to, Some(ObjectId(31)));
    assert!(reg.is_attached_to(ObjectId(30), ObjectId(31)));
    "reconfigure:attached_noncreature".to_owned()
}

fn n10_reconfigure_unattach_restores_creature() -> String {
    let mut reg = AttachmentRegistry::new();
    let mut rec = ReconfigureState::new(ObjectId(32));
    let ctx = ReconfigureContext {
        actor: PlayerId(1),
        controller: PlayerId(1),
        sorcery_speed: true,
    };
    rec.attach(ctx, ObjectId(33), true, &mut reg).unwrap();
    let former = rec.unattach(ctx, &mut reg).unwrap();
    assert_eq!(former, ObjectId(33));
    assert!(rec.is_creature());
    assert!(reg.is_empty());
    assert_eq!(
        rec.unattach(ctx, &mut reg).unwrap_err(),
        ReconfigureError::NotAttached {
            equipment_id: ObjectId(32)
        }
    );
    "reconfigure:unattached_creature".to_owned()
}

fn n11_reconfigure_rejects_non_sorcery_and_non_controller() -> String {
    let mut reg = AttachmentRegistry::new();
    let mut rec = ReconfigureState::new(ObjectId(34));
    let instant_ctx = ReconfigureContext {
        actor: PlayerId(1),
        controller: PlayerId(1),
        sorcery_speed: false,
    };
    assert_eq!(
        rec.attach(instant_ctx, ObjectId(35), true, &mut reg)
            .unwrap_err(),
        ReconfigureError::NotSorcerySpeed {
            equipment_id: ObjectId(34)
        }
    );
    let opp_ctx = ReconfigureContext {
        actor: PlayerId(2),
        controller: PlayerId(1),
        sorcery_speed: true,
    };
    assert_eq!(
        rec.attach(opp_ctx, ObjectId(35), true, &mut reg)
            .unwrap_err(),
        ReconfigureError::NotController {
            equipment_id: ObjectId(34),
            actor: PlayerId(2)
        }
    );
    "reconfigure:timing_and_control_gated".to_owned()
}

fn n12_reconfigure_rejects_self_and_invalid_host() -> String {
    let mut reg = AttachmentRegistry::new();
    let mut rec = ReconfigureState::new(ObjectId(36));
    let ctx = ReconfigureContext {
        actor: PlayerId(1),
        controller: PlayerId(1),
        sorcery_speed: true,
    };
    assert_eq!(
        rec.attach(ctx, ObjectId(36), true, &mut reg).unwrap_err(),
        ReconfigureError::SelfAttachment {
            equipment_id: ObjectId(36)
        }
    );
    assert_eq!(
        rec.attach(ctx, ObjectId(37), false, &mut reg).unwrap_err(),
        ReconfigureError::InvalidHost {
            host_id: ObjectId(37)
        }
    );
    "reconfigure:self_and_invalid_host_gated".to_owned()
}

fn n13_reconfigure_host_leaves_auto_detaches_creature() -> String {
    let mut reg = AttachmentRegistry::new();
    let mut rec = ReconfigureState::new(ObjectId(38));
    let ctx = ReconfigureContext {
        actor: PlayerId(1),
        controller: PlayerId(1),
        sorcery_speed: true,
    };
    rec.attach(ctx, ObjectId(39), true, &mut reg).unwrap();
    assert!(rec.on_host_left_battlefield(&mut reg));
    assert!(rec.is_creature());
    assert!(reg.is_empty());
    "reconfigure:auto_detach".to_owned()
}

fn n14_living_weapon_germ_survives_with_bonus_dies_on_detach() -> String {
    let mut reg = AttachmentRegistry::new();
    let out = resolve_living_equipment_etb(
        LivingEquipmentKind::LivingWeapon,
        ObjectId(40),
        ObjectId(41),
        (4, 4),
        &mut reg,
    );
    assert_eq!(out.token_base_pt, (0, 0));
    assert_eq!(out.token_effective_pt, (4, 4));
    assert!(out.token_survives_sba);
    assert!(!living_equipment_token_survives_detach(
        LivingEquipmentKind::LivingWeapon,
        0
    ));
    assert!(living_equipment_token_survives_detach(
        LivingEquipmentKind::LivingWeapon,
        1
    ));
    format!(
        "living_weapon:{}:dies_on_detach",
        LivingEquipmentKind::LivingWeapon.token_subtype()
    )
}

fn n15_for_mirrodin_rebel_survives_both_attached_and_detached() -> String {
    let mut reg = AttachmentRegistry::new();
    let out = resolve_living_equipment_etb(
        LivingEquipmentKind::ForMirrodin,
        ObjectId(42),
        ObjectId(43),
        (2, 1),
        &mut reg,
    );
    assert_eq!(out.token_base_pt, (2, 2));
    assert_eq!(out.token_effective_pt, (4, 3));
    assert!(out.token_survives_sba);
    assert!(living_equipment_token_survives_detach(
        LivingEquipmentKind::ForMirrodin,
        0
    ));
    format!(
        "for_mirrodin:{}:survives_detach",
        LivingEquipmentKind::ForMirrodin.token_subtype()
    )
}

fn n16_living_weapon_zero_bonus_germ_dies_immediately() -> String {
    let mut reg = AttachmentRegistry::new();
    let out = resolve_living_equipment_etb(
        LivingEquipmentKind::LivingWeapon,
        ObjectId(44),
        ObjectId(45),
        (0, 0),
        &mut reg,
    );
    assert!(!out.token_survives_sba);
    "living_weapon:zero_bonus_sba".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 2: Daybound / Nightbound / Disturb / Craft / Transforming DFCs
// ---------------------------------------------------------------------------

fn n17_daybound_initializes_neither_to_day() -> String {
    let mut ctrl = DayNightController::new();
    let next = enter_daybound_or_nightbound(&mut ctrl, ObjectId(50), false);
    assert_eq!(next, DayNightState::Day);
    assert_eq!(ctrl.is_night_face(ObjectId(50)), Some(false));
    "daybound:init_day".to_owned()
}

fn n18_nightbound_initializes_neither_to_night() -> String {
    let mut ctrl = DayNightController::new();
    let next = enter_daybound_or_nightbound(&mut ctrl, ObjectId(51), true);
    assert_eq!(next, DayNightState::Night);
    assert_eq!(ctrl.is_night_face(ObjectId(51)), Some(true));
    "nightbound:init_night".to_owned()
}

fn n19_day_zero_spells_flips_to_night_and_syncs_permanents() -> String {
    let mut ctrl = DayNightController::new();
    let _ = enter_daybound_or_nightbound(&mut ctrl, ObjectId(52), false);
    let _ = enter_daybound_or_nightbound(&mut ctrl, ObjectId(53), false);
    let outcome = ctrl.advance_turn_check();
    assert_eq!(outcome.next, DayNightState::Night);
    assert!(outcome.changed);
    assert_eq!(
        outcome.transformed_objects,
        vec![ObjectId(52), ObjectId(53)]
    );
    format!("day_to_night:{}", outcome.transformed_objects.len())
}

fn n20_night_two_spells_flips_to_day_and_syncs_permanents() -> String {
    let mut ctrl = DayNightController::new();
    let _ = enter_daybound_or_nightbound(&mut ctrl, ObjectId(54), true);
    ctrl.record_spells_cast(2);
    let outcome = ctrl.advance_turn_check();
    assert_eq!(outcome.next, DayNightState::Day);
    assert!(outcome.changed);
    assert_eq!(ctrl.is_night_face(ObjectId(54)), Some(false));
    "night_to_day:2_spells".to_owned()
}

fn n21_night_one_spell_stays_night() -> String {
    let mut ctrl = DayNightController::new();
    let _ = enter_daybound_or_nightbound(&mut ctrl, ObjectId(55), true);
    ctrl.record_spells_cast(1);
    let outcome = ctrl.advance_turn_check();
    assert_eq!(outcome.next, DayNightState::Night);
    assert!(!outcome.changed);
    assert!(outcome.transformed_objects.is_empty());
    "night:stays_1_spell".to_owned()
}

fn n22_daybound_entering_during_night_starts_night_face() -> String {
    let mut ctrl = DayNightController::new();
    let _ = ctrl.set_nighttime();
    let state = enter_daybound_or_nightbound(&mut ctrl, ObjectId(56), false);
    assert_eq!(state, DayNightState::Night);
    assert_eq!(ctrl.is_night_face(ObjectId(56)), Some(true));
    "daybound:enters_night".to_owned()
}

fn n23_disturb_casts_back_face_from_graveyard() -> String {
    let perm = DisturbPermanent::cast_from_graveyard(ObjectId(60), ZoneKind::Graveyard).unwrap();
    assert_eq!(perm.face, DfcFace::Back);
    assert!(perm.exile_instead_of_graveyard);
    "disturb:back_face".to_owned()
}

fn n24_disturb_rejects_hand_and_battlefield_origins() -> String {
    assert_eq!(
        DisturbPermanent::cast_from_graveyard(ObjectId(61), ZoneKind::Hand).unwrap_err(),
        DisturbError::NotInGraveyard {
            origin: ZoneKind::Hand
        }
    );
    assert_eq!(
        DisturbPermanent::cast_from_graveyard(ObjectId(62), ZoneKind::Battlefield).unwrap_err(),
        DisturbError::AlreadyOnBattlefield {
            object_id: ObjectId(62)
        }
    );
    "disturb:origin_gated".to_owned()
}

fn n25_disturb_routes_graveyard_to_exile_allows_hand() -> String {
    let perm = DisturbPermanent::cast_from_graveyard(ObjectId(63), ZoneKind::Graveyard).unwrap();
    assert_eq!(perm.route_destination(ZoneKind::Graveyard), ZoneKind::Exile);
    assert_eq!(perm.route_destination(ZoneKind::Hand), ZoneKind::Hand);
    assert_eq!(perm.route_destination(ZoneKind::Library), ZoneKind::Library);
    "disturb:exile_replacement".to_owned()
}

fn n26_craft_exiles_valid_battlefield_and_graveyard_materials() -> String {
    let mut dfc = sample_dfc();
    let mats = vec![
        CraftMaterial {
            object_id: ObjectId(71),
            source_zone: ZoneKind::Battlefield,
            tag: "Artifact".to_owned(),
        },
        CraftMaterial {
            object_id: ObjectId(72),
            source_zone: ZoneKind::Graveyard,
            tag: "artifact".to_owned(),
        },
    ];
    let out = resolve_craft_ability(ObjectId(70), &mut dfc, true, "Artifact", 2, &mats).unwrap();
    assert_eq!(out.active_face, DfcFace::Back);
    assert_eq!(out.exiled_material_ids, vec![ObjectId(71), ObjectId(72)]);
    assert_eq!(out.effective_mana_value, 2);
    format!(
        "craft:mv={}:exiled={}",
        out.effective_mana_value,
        out.exiled_material_ids.len()
    )
}

fn n27_craft_rejects_non_sorcery_and_already_crafted() -> String {
    let mut dfc = sample_dfc();
    assert!(matches!(
        resolve_craft_ability(ObjectId(73), &mut dfc, false, "Artifact", 0, &[]),
        Err(CraftError::NotSorcerySpeed { .. })
    ));
    let _ = resolve_craft_ability(ObjectId(73), &mut dfc, true, "Artifact", 0, &[]).unwrap();
    assert!(matches!(
        resolve_craft_ability(ObjectId(73), &mut dfc, true, "Artifact", 0, &[]),
        Err(CraftError::AlreadyCrafted { .. })
    ));
    "craft:timing_and_double_gated".to_owned()
}

fn n28_craft_rejects_insufficient_and_duplicate_materials() -> String {
    let mut dfc = sample_dfc();
    let short = vec![CraftMaterial {
        object_id: ObjectId(74),
        source_zone: ZoneKind::Battlefield,
        tag: "Artifact".to_owned(),
    }];
    assert!(matches!(
        resolve_craft_ability(ObjectId(75), &mut dfc, true, "Artifact", 2, &short),
        Err(CraftError::InsufficientMaterials {
            required: 2,
            provided: 1
        })
    ));
    let dup = vec![short[0].clone(), short[0].clone()];
    assert!(matches!(
        resolve_craft_ability(ObjectId(75), &mut dfc, true, "Artifact", 2, &dup),
        Err(CraftError::DuplicateMaterial {
            object_id: ObjectId(74)
        })
    ));
    "craft:count_and_dup_gated".to_owned()
}

fn n29_craft_rejects_wrong_zone_and_mismatched_tag() -> String {
    let mut dfc = sample_dfc();
    let hand_mat = vec![CraftMaterial {
        object_id: ObjectId(76),
        source_zone: ZoneKind::Hand,
        tag: "Artifact".to_owned(),
    }];
    assert!(matches!(
        resolve_craft_ability(ObjectId(77), &mut dfc, true, "Artifact", 1, &hand_mat),
        Err(CraftError::InvalidMaterialZone {
            zone: ZoneKind::Hand,
            ..
        })
    ));
    let wrong_tag = vec![CraftMaterial {
        object_id: ObjectId(78),
        source_zone: ZoneKind::Graveyard,
        tag: "Creature".to_owned(),
    }];
    assert!(matches!(
        resolve_craft_ability(ObjectId(77), &mut dfc, true, "Artifact", 1, &wrong_tag),
        Err(CraftError::MismatchedTag { .. })
    ));
    "craft:zone_and_tag_gated".to_owned()
}

fn n30_dfc_back_face_uses_front_mana_value() -> String {
    let mut dfc = sample_dfc();
    assert_eq!(dfc.effective_mana_value(), 2);
    let _ = dfc.flip();
    assert_eq!(dfc.current_face, DfcFace::Back);
    assert_eq!(dfc.active_face().mana_value, 0);
    assert_eq!(dfc.effective_mana_value(), 2);
    "dfc:front_mv_retained".to_owned()
}

fn n31_dfc_rejects_transform_into_instant_or_sorcery() -> String {
    let mut dfc = sample_dfc();
    let err = try_transform_tdfc(&mut dfc, true).unwrap_err();
    assert_eq!(err, TdfcTransformError::BackFaceIsInstantOrSorcery);
    assert_eq!(dfc.current_face, DfcFace::Front);
    "dfc:instant_back_rejected".to_owned()
}

fn n32_dfc_transform_preserves_object_id_counters_and_tap() -> String {
    let mut dfc = sample_dfc();
    let mut perm = make_perm(80, 1);
    let outcome = transform_permanent(&mut perm, &mut dfc, &[ObjectId(81)]);
    assert_eq!(outcome.object_id, ObjectId(80));
    assert_eq!(outcome.to_face, DfcFace::Back);
    assert_eq!(outcome.preserved_tapped_state, TapState::Tapped);
    assert_eq!(outcome.preserved_attachments, vec![ObjectId(81)]);
    assert_eq!(perm.counters.get(&CounterKind::PlusOnePlusOne), Some(&2));
    "dfc:identity_counters_tap_preserved".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 3: Dungeons & Venture / The Ring Tempts You / Class & Case
// ---------------------------------------------------------------------------

fn n33_lost_mine_left_branch_full_completion() -> String {
    let mut d = DungeonProgressState::new();
    assert_eq!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .room_entered,
        Some("Cave Entrance")
    );
    assert_eq!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .room_entered,
        Some("Goblin Lair")
    );
    assert_eq!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .room_entered,
        Some("Storeroom")
    );
    assert_eq!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left)
            .room_entered,
        Some("Temple of Dumathoin")
    );
    let done = d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left);
    assert!(done.completed);
    assert_eq!(done.completed_total, 1);
    "dungeon:lost_mine_left_done".to_owned()
}

fn n34_lost_mine_right_branch_full_completion() -> String {
    let mut d = DungeonProgressState::new();
    let _ = d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Right);
    assert_eq!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Right)
            .room_entered,
        Some("Mine Tunnels")
    );
    assert_eq!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Right)
            .room_entered,
        Some("Fungi Cavern")
    );
    assert_eq!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Right)
            .room_entered,
        Some("Temple of Dumathoin")
    );
    assert!(
        d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Right)
            .completed
    );
    "dungeon:lost_mine_right_done".to_owned()
}

fn n35_mad_mage_full_completion_tracks_count() -> String {
    let mut d = DungeonProgressState::new();
    for _ in 0..7 {
        let step = d.venture(ClassicDungeon::DungeonOfTheMadMage, DungeonBranch::Left);
        assert!(!step.completed);
    }
    let done = d.venture(ClassicDungeon::DungeonOfTheMadMage, DungeonBranch::Left);
    assert!(done.completed);
    assert_eq!(done.completed_total, 1);
    "dungeon:mad_mage_done".to_owned()
}

fn n36_tomb_of_annihilation_right_shortcut_completion() -> String {
    let mut d = DungeonProgressState::new();
    assert_eq!(
        d.venture(ClassicDungeon::TombOfAnnihilation, DungeonBranch::Right)
            .room_entered,
        Some("Trapped Entry")
    );
    assert_eq!(
        d.venture(ClassicDungeon::TombOfAnnihilation, DungeonBranch::Right)
            .room_entered,
        Some("Oubliette")
    );
    assert_eq!(
        d.venture(ClassicDungeon::TombOfAnnihilation, DungeonBranch::Right)
            .room_entered,
        Some("Cradle of the Death God")
    );
    assert!(
        d.venture(ClassicDungeon::TombOfAnnihilation, DungeonBranch::Right)
            .completed
    );
    "dungeon:tomb_shortcut_done".to_owned()
}

fn n37_next_venture_after_completion_allows_new_dungeon() -> String {
    let mut d = DungeonProgressState::new();
    for _ in 0..4 {
        let _ = d.venture(ClassicDungeon::TombOfAnnihilation, DungeonBranch::Right);
    }
    assert_eq!(d.active_dungeon, None);
    let next = d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left);
    assert_eq!(next.dungeon, ClassicDungeon::LostMineOfPhandelver);
    assert_eq!(next.room_entered, Some("Cave Entrance"));
    assert_eq!(d.completed_count, 1);
    "dungeon:switch_after_complete".to_owned()
}

fn n38_undercity_branching_via_initiative() -> String {
    let mut init = RulesInitiativeState::new();
    assert_eq!(
        claim_initiative_room(&mut init, PlayerId(1)),
        Some(RulesUndercityRoom::SecretEntrance)
    );
    let r2 = venture_undercity_branch(RulesUndercityRoom::SecretEntrance, UndercityBranch::Left);
    assert_eq!(r2, Some(RulesUndercityRoom::Forge));
    let r3 = venture_undercity_branch(RulesUndercityRoom::Forge, UndercityBranch::Right);
    assert_eq!(r3, Some(RulesUndercityRoom::Arena));
    let r4 = venture_undercity_branch(RulesUndercityRoom::Archives, UndercityBranch::Left);
    assert_eq!(r4, Some(RulesUndercityRoom::ThroneOfTheDeadThree));
    assert_eq!(
        venture_undercity_branch(
            RulesUndercityRoom::ThroneOfTheDeadThree,
            UndercityBranch::Left
        ),
        None
    );
    "undercity:branch_verified".to_owned()
}

fn n39_ring_tempts_tier_progression_caps_at_four() -> String {
    let mut ring = RingTemptsState::new();
    for expected in [1, 2, 3, 4, 4, 4] {
        assert_eq!(ring.tempt(Some(ObjectId(90))), expected);
    }
    assert_eq!(ring.tempt_count, 6);
    assert_eq!(ring.unlocked_tier(), 4);
    "ring:capped_at_4".to_owned()
}

fn n40_ring_bearer_legendary_and_power_evasion() -> String {
    let mut ring = RingTemptsState::new();
    assert!(!ring.bearer_is_legendary());
    let _ = ring.tempt(Some(ObjectId(91)));
    assert!(ring.bearer_is_legendary());
    assert!(ring.can_block_bearer(2, 2));
    assert!(ring.can_block_bearer(1, 2));
    assert!(!ring.can_block_bearer(3, 2));
    "ring:legendary_evasion".to_owned()
}

fn n41_ring_bearer_tier_four_combat_damage_life_loss() -> String {
    let mut ring = RingTemptsState::new();
    for _ in 0..3 {
        let _ = ring.tempt(Some(ObjectId(92)));
    }
    assert_eq!(ring.combat_damage_opponent_life_loss(), 0);
    let _ = ring.tempt(Some(ObjectId(92)));
    assert_eq!(ring.combat_damage_opponent_life_loss(), 3);
    "ring:tier4_life_loss_3".to_owned()
}

fn n42_ring_bearer_cleared_on_zone_change_keeps_tier() -> String {
    let mut ring = RingTemptsState::new();
    let _ = ring.tempt(Some(ObjectId(93)));
    let _ = ring.tempt(Some(ObjectId(93)));
    assert!(!ring.clear_bearer_if_matches(ObjectId(99)));
    assert!(ring.clear_bearer_if_matches(ObjectId(93)));
    assert_eq!(ring.ring_bearer, None);
    assert_eq!(ring.unlocked_tier(), 2);
    assert!(!ring.bearer_is_legendary());
    "ring:bearer_cleared_tier_kept".to_owned()
}

fn n43_class_advances_sequentially_cumulative_abilities() -> String {
    let mut cls = ClassEnchantment::new(vec!["l1".to_owned(), "l2".to_owned(), "l3".to_owned()]);
    assert_eq!(cls.active_abilities().len(), 1);
    assert_eq!(advance_class_safely(&mut cls, true, true).unwrap(), 2);
    assert_eq!(advance_class_safely(&mut cls, true, true).unwrap(), 3);
    assert_eq!(cls.active_abilities(), &["l1", "l2", "l3"]);
    "class:levels_1_2_3".to_owned()
}

fn n44_class_rejects_non_sorcery_and_beyond_max() -> String {
    let mut cls = ClassEnchantment::new(vec!["only".to_owned()]);
    assert_eq!(
        advance_class_safely(&mut cls, false, true).unwrap_err(),
        LevelError::NotSorcerySpeed
    );
    assert_eq!(
        advance_class_safely(&mut cls, true, false).unwrap_err(),
        LevelError::NotSorcerySpeed
    );
    assert_eq!(
        advance_class_safely(&mut cls, true, true).unwrap_err(),
        LevelError::AlreadyMaxLevel { max_level: 1 }
    );
    "class:sorcery_and_max_gated".to_owned()
}

fn n45_case_solves_at_own_end_step_when_met() -> String {
    let mut case = CaseEnchantment::new("Case of the Crimson Pulse", "discard_draw", "draw_two");
    assert_eq!(case.active_abilities(), vec!["discard_draw"]);
    assert!(case.try_solve_at_end_step(true, true).unwrap());
    assert!(case.is_solved);
    assert_eq!(case.active_abilities(), vec!["discard_draw", "draw_two"]);
    "case:solved".to_owned()
}

fn n46_case_rejects_opponents_end_step() -> String {
    let mut case = CaseEnchantment::new("Case of the Locked Hothouse", "play_lands", "top_deck");
    assert_eq!(
        case.try_solve_at_end_step(false, true).unwrap_err(),
        CaseError::NotControllersEndStep
    );
    assert!(!case.is_solved);
    "case:own_end_step_only".to_owned()
}

fn n47_case_unmet_condition_stays_unsolved() -> String {
    let mut case = CaseEnchantment::new("Case of the Stashed Skeleton", "suspect", "tutor");
    assert!(!case.try_solve_at_end_step(true, false).unwrap());
    assert!(!case.is_solved);
    "case:unmet_stays_unsolved".to_owned()
}

fn n48_case_once_solved_remains_solved_permanently() -> String {
    let mut case = CaseEnchantment::new("Case of the Filched Falcon", "clue", "animate");
    assert!(case.try_solve_at_end_step(true, true).unwrap());
    assert!(!case.try_solve_at_end_step(true, false).unwrap());
    assert!(case.is_solved);
    "case:stays_solved".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 4: Split Second / Phyrexian Mana / Improvise / Emerge / Undaunted / Assist
// ---------------------------------------------------------------------------

fn n49_split_second_blocks_cast_spell() -> String {
    assert_eq!(
        check_action_under_split_second(true, SplitSecondActionKind::CastSpell).unwrap_err(),
        SplitSecondError {
            action: SplitSecondActionKind::CastSpell
        }
    );
    "split_second:blocks_cast".to_owned()
}

fn n50_split_second_blocks_non_mana_activated_ability() -> String {
    assert_eq!(
        check_action_under_split_second(true, SplitSecondActionKind::ActivatedAbility).unwrap_err(),
        SplitSecondError {
            action: SplitSecondActionKind::ActivatedAbility
        }
    );
    "split_second:blocks_activated".to_owned()
}

fn n51_split_second_allows_mana_special_and_triggered() -> String {
    assert!(check_action_under_split_second(true, SplitSecondActionKind::ManaAbility).is_ok());
    assert!(check_action_under_split_second(true, SplitSecondActionKind::SpecialAction).is_ok());
    assert!(check_action_under_split_second(true, SplitSecondActionKind::TriggeredAbility).is_ok());
    "split_second:allows_exceptions".to_owned()
}

fn n52_split_second_inactive_allows_all_actions() -> String {
    for kind in [
        SplitSecondActionKind::CastSpell,
        SplitSecondActionKind::ActivatedAbility,
        SplitSecondActionKind::ManaAbility,
        SplitSecondActionKind::SpecialAction,
        SplitSecondActionKind::TriggeredAbility,
    ] {
        assert!(check_action_under_split_second(false, kind).is_ok());
    }
    "split_second:inactive_allows_all".to_owned()
}

fn n53_phyrexian_paid_with_colored_mana() -> String {
    let mut pool = single_color_pool(Color::Black, 2);
    let mut life = 20;
    let cost = ManaCost::new(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Phyrexian(Color::Black),
    ]);
    let out =
        pay_cost_with_phyrexian(&mut pool, &mut life, &cost, &[PhyrexianChoice::PayMana]).unwrap();
    assert_eq!(out.life_paid, 0);
    assert_eq!(out.mana_symbols_paid, 1);
    assert_eq!(pool.total(), 0);
    assert_eq!(life, 20);
    "phyrexian:mana_paid".to_owned()
}

fn n54_phyrexian_paid_with_two_life_mixed() -> String {
    let mut pool = single_color_pool(Color::Blue, 1);
    let mut life = 20;
    let cost = ManaCost::new(vec![
        ManaSymbol::Phyrexian(Color::Blue),
        ManaSymbol::Phyrexian(Color::Blue),
    ]);
    let out = pay_cost_with_phyrexian(
        &mut pool,
        &mut life,
        &cost,
        &[PhyrexianChoice::PayMana, PhyrexianChoice::PayTwoLife],
    )
    .unwrap();
    assert_eq!(out.life_paid, 2);
    assert_eq!(out.mana_symbols_paid, 1);
    assert_eq!(out.remaining_life, 18);
    assert_eq!(pool.total(), 0);
    "phyrexian:mixed_paid".to_owned()
}

fn n55_phyrexian_rejects_life_payment_below_two_atomic() -> String {
    let mut pool = single_color_pool(Color::Red, 1);
    let mut life = 1;
    let cost = ManaCost::new(vec![ManaSymbol::Phyrexian(Color::Red)]);
    let err = pay_cost_with_phyrexian(&mut pool, &mut life, &cost, &[PhyrexianChoice::PayTwoLife])
        .unwrap_err();
    assert_eq!(
        err,
        PhyrexianPaymentError::InsufficientLife { available: 1 }
    );
    assert_eq!(life, 1);
    assert_eq!(pool.total(), 1);
    "phyrexian:low_life_atomic".to_owned()
}

fn n56_phyrexian_rejects_choice_mismatch_and_short_mana_atomic() -> String {
    let mut pool = ManaPool::new();
    let mut life = 20;
    let cost = ManaCost::new(vec![
        ManaSymbol::Phyrexian(Color::Green),
        ManaSymbol::Phyrexian(Color::Green),
    ]);
    assert!(matches!(
        pay_cost_with_phyrexian(&mut pool, &mut life, &cost, &[PhyrexianChoice::PayMana]),
        Err(PhyrexianPaymentError::ChoiceCountMismatch {
            expected: 2,
            provided: 1
        })
    ));
    assert!(matches!(
        pay_cost_with_phyrexian(
            &mut pool,
            &mut life,
            &cost,
            &[PhyrexianChoice::PayMana, PhyrexianChoice::PayTwoLife]
        ),
        Err(PhyrexianPaymentError::Mana(_))
    ));
    assert_eq!(life, 20);
    "phyrexian:mismatch_and_short_atomic".to_owned()
}

fn n57_improvise_reduces_generic_preserves_colored() -> String {
    let out = compute_improvise_cost(
        5,
        &[Color::Blue, Color::Blue],
        &[ObjectId(101), ObjectId(102), ObjectId(103)],
    )
    .unwrap();
    assert_eq!(out.remaining_generic, 2);
    assert_eq!(out.artifacts_tapped, 3);
    assert_eq!(out.preserved_colored, vec![Color::Blue, Color::Blue]);
    "improvise:5_minus_3=2UU".to_owned()
}

fn n58_improvise_rejects_duplicate_artifact() -> String {
    let err =
        compute_improvise_cost(3, &[Color::Black], &[ObjectId(104), ObjectId(104)]).unwrap_err();
    assert_eq!(
        err,
        ImproviseError::DuplicateArtifact {
            object_id: ObjectId(104)
        }
    );
    "improvise:dup_rejected".to_owned()
}

fn n59_improvise_rejects_excess_artifacts() -> String {
    let err = compute_improvise_cost(
        2,
        &[Color::Red],
        &[ObjectId(105), ObjectId(106), ObjectId(107)],
    )
    .unwrap_err();
    assert_eq!(
        err,
        ImproviseError::ExcessArtifactsTapped {
            generic_cost: 2,
            tapped: 3
        }
    );
    "improvise:excess_rejected".to_owned()
}

fn n60_emerge_reduces_generic_floors_at_zero_preserves_colored() -> String {
    let a = compute_emerge_cost(6, &[Color::Blue], 4);
    assert_eq!((a.remaining_generic, a.reduction_applied), (2, 4));
    let b = compute_emerge_cost(3, &[Color::Blue, Color::Green], 7);
    assert_eq!((b.remaining_generic, b.reduction_applied), (0, 3));
    assert_eq!(b.preserved_colored, vec![Color::Blue, Color::Green]);
    "emerge:floored_and_colored_kept".to_owned()
}

fn n61_undaunted_reduces_generic_per_opponent_floors_zero() -> String {
    assert_eq!(compute_undaunted_cost(5, 3), 2);
    assert_eq!(compute_undaunted_cost(5, 1), 4);
    assert_eq!(compute_undaunted_cost(2, 5), 0);
    "undaunted:5-3=2_floor=0".to_owned()
}

fn n62_assist_splits_generic_between_caster_and_opponent() -> String {
    let mut opp = single_color_pool(Color::White, 4);
    let mut caster = single_color_pool(Color::Red, 3);
    let out = resolve_assist_cost(5, 3, &mut opp, &mut caster).unwrap();
    assert_eq!(
        (out.caster_paid, out.assistant_paid, out.total_paid),
        (2, 3, 5)
    );
    assert_eq!(opp.amount(ManaUnit::Colored(Color::White)), 1);
    assert_eq!(caster.amount(ManaUnit::Colored(Color::Red)), 1);
    "assist:2+3=5".to_owned()
}

fn n63_assist_rejects_exceeding_generic_cost() -> String {
    let mut opp = single_color_pool(Color::Green, 6);
    let mut caster = ManaPool::new();
    let err = resolve_assist_cost(4, 5, &mut opp, &mut caster).unwrap_err();
    assert_eq!(
        err,
        AssistError::ExceedsGenericCost {
            total_generic: 4,
            requested: 5
        }
    );
    assert_eq!(opp.total(), 6);
    "assist:overpay_rejected".to_owned()
}

fn n64_assist_rejects_insufficient_pools_atomically() -> String {
    let mut opp = single_color_pool(Color::Green, 1);
    let mut caster = single_color_pool(Color::Blue, 5);
    assert_eq!(
        resolve_assist_cost(4, 2, &mut opp, &mut caster).unwrap_err(),
        AssistError::InsufficientAssistantMana {
            requested: 2,
            available: 1
        }
    );
    assert_eq!(opp.total(), 1);
    assert_eq!(caster.total(), 5);
    let mut caster_short = single_color_pool(Color::Blue, 1);
    assert_eq!(
        resolve_assist_cost(4, 1, &mut opp, &mut caster_short).unwrap_err(),
        AssistError::InsufficientCasterMana {
            required: 3,
            available: 1
        }
    );
    assert_eq!(opp.total(), 1);
    assert_eq!(caster_short.total(), 1);
    "assist:short_pools_atomic".to_owned()
}

#[test]
fn g168_wave_n_64_scenarios_parity_and_digest() {
    let scenarios: [(&str, ScenarioFn); 64] = [
        (
            "n01",
            n01_mutate_over_replaces_top_characteristics_merges_abilities,
        ),
        ("n02", n02_mutate_under_retains_top_pt_adds_bottom_abilities),
        ("n03", n03_mutate_rejects_human_target),
        (
            "n04",
            n04_mutate_missing_target_resolves_as_separate_creature,
        ),
        ("n05", n05_mutate_leave_battlefield_splits_all_components),
        ("n06", n06_bestow_attaches_as_aura_not_creature),
        (
            "n07",
            n07_bestow_missing_host_enters_as_enchantment_creature,
        ),
        ("n08", n08_bestow_host_leaves_reverts_to_creature),
        ("n09", n09_reconfigure_attach_ceases_creature),
        ("n10", n10_reconfigure_unattach_restores_creature),
        (
            "n11",
            n11_reconfigure_rejects_non_sorcery_and_non_controller,
        ),
        ("n12", n12_reconfigure_rejects_self_and_invalid_host),
        ("n13", n13_reconfigure_host_leaves_auto_detaches_creature),
        (
            "n14",
            n14_living_weapon_germ_survives_with_bonus_dies_on_detach,
        ),
        (
            "n15",
            n15_for_mirrodin_rebel_survives_both_attached_and_detached,
        ),
        ("n16", n16_living_weapon_zero_bonus_germ_dies_immediately),
        ("n17", n17_daybound_initializes_neither_to_day),
        ("n18", n18_nightbound_initializes_neither_to_night),
        (
            "n19",
            n19_day_zero_spells_flips_to_night_and_syncs_permanents,
        ),
        (
            "n20",
            n20_night_two_spells_flips_to_day_and_syncs_permanents,
        ),
        ("n21", n21_night_one_spell_stays_night),
        ("n22", n22_daybound_entering_during_night_starts_night_face),
        ("n23", n23_disturb_casts_back_face_from_graveyard),
        ("n24", n24_disturb_rejects_hand_and_battlefield_origins),
        ("n25", n25_disturb_routes_graveyard_to_exile_allows_hand),
        (
            "n26",
            n26_craft_exiles_valid_battlefield_and_graveyard_materials,
        ),
        ("n27", n27_craft_rejects_non_sorcery_and_already_crafted),
        (
            "n28",
            n28_craft_rejects_insufficient_and_duplicate_materials,
        ),
        ("n29", n29_craft_rejects_wrong_zone_and_mismatched_tag),
        ("n30", n30_dfc_back_face_uses_front_mana_value),
        ("n31", n31_dfc_rejects_transform_into_instant_or_sorcery),
        (
            "n32",
            n32_dfc_transform_preserves_object_id_counters_and_tap,
        ),
        ("n33", n33_lost_mine_left_branch_full_completion),
        ("n34", n34_lost_mine_right_branch_full_completion),
        ("n35", n35_mad_mage_full_completion_tracks_count),
        ("n36", n36_tomb_of_annihilation_right_shortcut_completion),
        ("n37", n37_next_venture_after_completion_allows_new_dungeon),
        ("n38", n38_undercity_branching_via_initiative),
        ("n39", n39_ring_tempts_tier_progression_caps_at_four),
        ("n40", n40_ring_bearer_legendary_and_power_evasion),
        ("n41", n41_ring_bearer_tier_four_combat_damage_life_loss),
        ("n42", n42_ring_bearer_cleared_on_zone_change_keeps_tier),
        ("n43", n43_class_advances_sequentially_cumulative_abilities),
        ("n44", n44_class_rejects_non_sorcery_and_beyond_max),
        ("n45", n45_case_solves_at_own_end_step_when_met),
        ("n46", n46_case_rejects_opponents_end_step),
        ("n47", n47_case_unmet_condition_stays_unsolved),
        ("n48", n48_case_once_solved_remains_solved_permanently),
        ("n49", n49_split_second_blocks_cast_spell),
        ("n50", n50_split_second_blocks_non_mana_activated_ability),
        ("n51", n51_split_second_allows_mana_special_and_triggered),
        ("n52", n52_split_second_inactive_allows_all_actions),
        ("n53", n53_phyrexian_paid_with_colored_mana),
        ("n54", n54_phyrexian_paid_with_two_life_mixed),
        ("n55", n55_phyrexian_rejects_life_payment_below_two_atomic),
        (
            "n56",
            n56_phyrexian_rejects_choice_mismatch_and_short_mana_atomic,
        ),
        ("n57", n57_improvise_reduces_generic_preserves_colored),
        ("n58", n58_improvise_rejects_duplicate_artifact),
        ("n59", n59_improvise_rejects_excess_artifacts),
        (
            "n60",
            n60_emerge_reduces_generic_floors_at_zero_preserves_colored,
        ),
        (
            "n61",
            n61_undaunted_reduces_generic_per_opponent_floors_zero,
        ),
        ("n62", n62_assist_splits_generic_between_caster_and_opponent),
        ("n63", n63_assist_rejects_exceeding_generic_cost),
        ("n64", n64_assist_rejects_insufficient_pools_atomically),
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
        "G168_2_STATS total={} passed={} failed=0 digest={hash:016x}",
        scenarios.len(),
        passed
    );
}
