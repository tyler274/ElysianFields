#![forbid(unsafe_code)]

//! Wave G211.1 clean-room CR edge-case E2E suite covering:
//! - `g155_attachments_daynight_xspells`: attachments, CR 301.5c, CR 704.5m-n, Day/Night (CR 730),
//!   X-spells/kicker/alternate costs/CR 107.3b, and CR 800.4a concede zone cleanup.
//! - `g158_morph_mutate_classes_split`: face-down permanents (CR 708/116.2b), Split/Fuse/Aftermath/
//!   Adventure/Rooms (CR 709/715), Level-Up/Class (CR 711/716), Undercity branching (CR 309),
//!   Phasing (CR 702.26), Ward (CR 702.21), Protection DEBT (CR 702.16), and Hexproof-From (CR 702.11).
//! - `g160_suspect_dfc_tokens_evasion`: Suspect (CR 701.58), Impending (CR 702.176), Plot/Foretell
//!   (CR 702.170/702.143), TDFC/MDFC/Meld (CR 712/701.28), Predefined tokens/Role aura uniqueness
//!   (CR 111.10/303.4n), and Attack tax/Evasion (CR 508.1/509.1).

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::commander::RulesUndercityRoom;
use ef_mtg_rules::dfc::DfcFaceSpec;
use ef_mtg_rules::g155_attachments_daynight_xspells::{
    AlternateCostKind, AttachHostSpec, AttachmentSbaInput, DayNightController, EquipError,
    EquipTimingContext, HostBlockReason, SpellCostSpec, attach_aura_checked,
    attach_equipment_checked, compute_spell_cost, concede_player,
    evaluate_and_apply_attachment_sbas, is_attached_to,
};
use ef_mtg_rules::zones::{AttachmentKind, AttachmentRegistry};
use ef_mtg_rules::{
    AttackDenialReason, AttackRestrictionKind, AttackTaxCheck, AttackerProfile, BlockerCapability,
    CardDefId, ClassEnchantment, Color, ColorIdentity, DayNightState, DebtVerdict, DfcFace,
    DfcState, EvasionBlockerProfile, EvasionKind, ExiledPlanCard, ExiledPlanError,
    FaceDownCardKind, FaceDownError, FaceDownMethod, FaceDownPermanentState, FormatRules,
    GameState, HexproofFilter, ImpendingState, LevelBand, LevelError, LevelUpPermanent, LossReason,
    ManaCost, ManaSymbol, MdfcCardSpec, MdfcChoice, MdfcError, MeldPairState, ObjectId,
    PermanentState, PhasingState, PlayerId, PlayerStatus, PredefinedTokenEffect,
    PredefinedTokenKind, ProtectionDomain, RoleAuraRegistry, RoomState, SplitCardKind,
    SplitCastChoice, SplitCastError, SplitHalf, Stack, StackItem, StackItemKind, SuspectState,
    TapState, TdfcTransformError, TurnOrder, UndercityBranch, WardOutcome, ZoneContents, ZoneId,
    ZoneKind, cast_or_play_mdfc, cast_split_card, check_may_attack_defender,
    evaluate_protection_debt, evasion_allows_block, hexproof_blocks_targeting,
    predefined_token_cost, predefined_token_effect, resolve_ward, split_mana_value_off_stack,
    try_transform_tdfc, undercity_next_room,
};

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

fn fnv1a_hash_str(mut hash: u64, text: &str) -> u64 {
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash ^= u64::from(b'|');
    hash.wrapping_mul(FNV_PRIME)
}

fn plain_perm(oid: u64, def: &str, owner: u32, controller: u32) -> PermanentState {
    PermanentState {
        object_id: ObjectId(oid),
        card_def_id: CardDefId(def.to_owned()),
        controller: PlayerId(controller),
        owner: PlayerId(owner),
        tapped_state: TapState::Untapped,
        counters: BTreeMap::new(),
        power: 2,
        toughness: 2,
        marked_damage: 0,
        is_creature: true,
    }
}

fn s01_equip_timing_and_control_checks() -> String {
    let mut reg = AttachmentRegistry::new();
    let eq = ObjectId(10);
    let host = AttachHostSpec {
        host_id: ObjectId(20),
        exists: true,
        is_creature: true,
        blocked_by_warding: HostBlockReason::None,
    };
    let wrong_ctrl = EquipTimingContext {
        actor: PlayerId(2),
        active_player: PlayerId(2),
        equipment_controller: PlayerId(1),
        sorcery_speed: true,
        equipment_is_creature: false,
    };
    assert!(matches!(
        attach_equipment_checked(&mut reg, eq, wrong_ctrl, host),
        Err(EquipError::NotController { .. })
    ));
    let instant_speed = EquipTimingContext {
        actor: PlayerId(1),
        active_player: PlayerId(1),
        equipment_controller: PlayerId(1),
        sorcery_speed: false,
        equipment_is_creature: false,
    };
    assert!(matches!(
        attach_equipment_checked(&mut reg, eq, instant_speed, host),
        Err(EquipError::NotSorcerySpeed { .. })
    ));
    let ok_ctx = EquipTimingContext {
        sorcery_speed: true,
        ..instant_speed
    };
    attach_equipment_checked(&mut reg, eq, ok_ctx, host).expect("legal equip");
    assert!(is_attached_to(&reg, eq, ObjectId(20)));
    "s01:equip_ok".to_owned()
}

fn s02_equip_rejects_creature_equipment_and_self_attach() -> String {
    let mut reg = AttachmentRegistry::new();
    let eq = ObjectId(11);
    let host = AttachHostSpec {
        host_id: ObjectId(21),
        exists: true,
        is_creature: true,
        blocked_by_warding: HostBlockReason::None,
    };
    let animated = EquipTimingContext {
        actor: PlayerId(1),
        active_player: PlayerId(1),
        equipment_controller: PlayerId(1),
        sorcery_speed: true,
        equipment_is_creature: true,
    };
    assert!(matches!(
        attach_equipment_checked(&mut reg, eq, animated, host),
        Err(EquipError::EquipmentIsCreature { .. })
    ));
    let self_ctx = EquipTimingContext {
        equipment_is_creature: false,
        ..animated
    };
    let self_host = AttachHostSpec {
        host_id: eq,
        ..host
    };
    assert!(matches!(
        attach_equipment_checked(&mut reg, eq, self_ctx, self_host),
        Err(EquipError::SelfAttachment { .. })
    ));
    "s02:equip_cr301_5c".to_owned()
}

fn s03_aura_protection_shroud_and_missing_host() -> String {
    let mut reg = AttachmentRegistry::new();
    let aura = ObjectId(30);
    let missing = AttachHostSpec {
        host_id: ObjectId(31),
        exists: false,
        is_creature: true,
        blocked_by_warding: HostBlockReason::None,
    };
    assert!(matches!(
        attach_aura_checked(&mut reg, aura, missing),
        Err(EquipError::HostMissing { .. })
    ));
    let prot = AttachHostSpec {
        host_id: ObjectId(32),
        exists: true,
        is_creature: true,
        blocked_by_warding: HostBlockReason::ProtectionFromSource,
    };
    assert!(matches!(
        attach_aura_checked(&mut reg, aura, prot),
        Err(EquipError::HostBlocked {
            reason: HostBlockReason::ProtectionFromSource,
            ..
        })
    ));
    let legal = AttachHostSpec {
        blocked_by_warding: HostBlockReason::None,
        ..prot
    };
    attach_aura_checked(&mut reg, aura, legal).expect("legal aura");
    assert!(is_attached_to(&reg, aura, ObjectId(32)));
    "s03:aura_checks".to_owned()
}

fn s04_attachment_sba_aura_gy_and_animated_equipment_detach() -> String {
    let mut reg = AttachmentRegistry::new();
    let host = ObjectId(40);
    let aura = ObjectId(41);
    let eq = ObjectId(42);
    reg.attach(aura, host, AttachmentKind::Aura)
        .expect("attach aura");
    reg.attach(eq, host, AttachmentKind::Equipment)
        .expect("attach eq");

    let input = AttachmentSbaInput {
        present_attachments: [aura, eq].into_iter().collect(),
        valid_hosts: [host].into_iter().collect(),
        creature_hosts: [host].into_iter().collect(),
        phased_out_hosts: BTreeSet::new(),
        protected_attachments: [aura].into_iter().collect(),
        creature_equipments: [eq].into_iter().collect(),
    };
    let outcome = evaluate_and_apply_attachment_sbas(&mut reg, &input);
    assert_eq!(outcome.auras_to_graveyard, vec![aura]);
    assert_eq!(outcome.equipments_remaining_on_battlefield, vec![eq]);
    assert!(!is_attached_to(&reg, aura, host));
    assert!(!is_attached_to(&reg, eq, host));
    "s04:sba_detach".to_owned()
}

fn s05_day_night_neither_stays_neither() -> String {
    let mut dn = DayNightController::new();
    let ww = ObjectId(50);
    dn.register_permanent(ww);
    assert_eq!(dn.state(), DayNightState::Neither);
    let out = dn.advance_turn_check();
    assert!(!out.changed);
    assert_eq!(out.next, DayNightState::Neither);
    assert_eq!(dn.is_night_face(ww), Some(false));
    "s05:dn_neither".to_owned()
}

fn s06_day_to_night_zero_spells_and_night_to_day_two_spells() -> String {
    let mut dn = DayNightController::new();
    let wolf = ObjectId(51);
    dn.register_permanent(wolf);
    let day = dn.set_daytime();
    assert_eq!(day.next, DayNightState::Day);
    assert_eq!(dn.is_night_face(wolf), Some(false));

    // 1 spell cast keeps it Day.
    dn.record_spells_cast(1);
    let stay_day = dn.advance_turn_check();
    assert!(!stay_day.changed);
    assert_eq!(dn.spells_cast_this_turn(), 0);

    // 0 spells transitions Day -> Night and transforms wolf.
    let to_night = dn.advance_turn_check();
    assert!(to_night.changed);
    assert_eq!(to_night.next, DayNightState::Night);
    assert_eq!(to_night.transformed_objects, vec![wolf]);
    assert_eq!(dn.is_night_face(wolf), Some(true));

    // 1 spell cast keeps it Night.
    dn.record_spells_cast(1);
    assert!(!dn.advance_turn_check().changed);

    // 2 spells transitions Night -> Day and transforms wolf back.
    dn.record_spells_cast(2);
    let to_day = dn.advance_turn_check();
    assert!(to_day.changed);
    assert_eq!(to_day.next, DayNightState::Day);
    assert_eq!(to_day.transformed_objects, vec![wolf]);
    assert_eq!(dn.is_night_face(wolf), Some(false));
    "s06:dn_transitions".to_owned()
}

fn s07_daynight_late_entrant_syncs_to_night() -> String {
    let mut dn = DayNightController::new();
    let _ = dn.set_nighttime();
    let late = ObjectId(52);
    dn.register_permanent(late);
    assert_eq!(dn.is_night_face(late), Some(true));
    "s07:dn_late_sync".to_owned()
}

fn s08_x_spell_multikicker_and_generic_reduction_floor() -> String {
    let spec = SpellCostSpec {
        base_cost: ManaCost::new(vec![
            ManaSymbol::VariableX,
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Red),
        ]),
        x_value: 3,
        kicker_cost: Some(ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colorless,
        ])),
        kicker_count: 2,
        alternate_cost: None,
        additional_generic: 1,
        generic_reduction: 99,
    };
    let out = compute_spell_cost(&spec);
    assert_eq!(out.total_generic, 0);
    assert_eq!(out.colorless_count, 2);
    assert_eq!(out.colored_counts.get(&Color::Red).copied(), Some(1));
    assert_eq!(out.mana_value_on_stack, 5);
    assert_eq!(out.mana_value_off_stack, 2);
    assert!(!out.used_alternate_cost);
    "s08:x_kicker_floor".to_owned()
}

fn s09_cr107_3b_freecast_forces_x_zero() -> String {
    let spec = SpellCostSpec {
        base_cost: ManaCost::new(vec![ManaSymbol::VariableX, ManaSymbol::Colored(Color::Red)]),
        x_value: 7,
        kicker_cost: Some(ManaCost::new(vec![
            ManaSymbol::VariableX,
            ManaSymbol::Colored(Color::Red),
        ])),
        kicker_count: 1,
        alternate_cost: Some(AlternateCostKind::FreeCast),
        additional_generic: 0,
        generic_reduction: 0,
    };
    let out = compute_spell_cost(&spec);
    assert!(out.used_alternate_cost);
    assert_eq!(out.mana_value_on_stack, 1);
    assert_eq!(out.mana_value_off_stack, 1);
    assert_eq!(out.total_generic, 0);
    assert_eq!(out.colored_counts.get(&Color::Red).copied(), Some(1));
    "s09:cr107_3b_freecast_x0".to_owned()
}

fn s10_alternate_cost_with_x_preserves_chosen_x() -> String {
    let spec = SpellCostSpec {
        base_cost: ManaCost::new(vec![
            ManaSymbol::VariableX,
            ManaSymbol::Colored(Color::Blue),
        ]),
        x_value: 4,
        kicker_cost: None,
        kicker_count: 0,
        alternate_cost: Some(AlternateCostKind::Custom(ManaCost::new(vec![
            ManaSymbol::VariableX,
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Blue),
        ]))),
        additional_generic: 0,
        generic_reduction: 0,
    };
    let out = compute_spell_cost(&spec);
    assert!(out.used_alternate_cost);
    assert_eq!(out.total_generic, 5);
    assert_eq!(out.mana_value_on_stack, 5);
    assert_eq!(out.mana_value_off_stack, 1);
    "s10:alt_with_x".to_owned()
}

fn s11_concede_cleans_per_player_battlefield_and_reverts_stolen() -> String {
    let mut state = GameState::new_game(
        FormatRules::Commander,
        vec![PlayerId(1), PlayerId(2), PlayerId(3)],
    )
    .expect("new game");
    let bf1 = ZoneContents::new(ZoneId(101), ZoneKind::Battlefield, Some(PlayerId(1)));
    let mut bf2 = ZoneContents::new(ZoneId(102), ZoneKind::Battlefield, Some(PlayerId(2)));
    let owned_p2 = ObjectId(201);
    let stolen_from_p1 = ObjectId(202);
    bf2.push_top(owned_p2);
    bf2.push_top(stolen_from_p1);
    let _ = state.zones.insert(ZoneId(101), bf1);
    let _ = state.zones.insert(ZoneId(102), bf2);
    let _ = state
        .permanents
        .insert(owned_p2, plain_perm(201, "p2_perm", 2, 2));
    let _ = state
        .permanents
        .insert(stolen_from_p1, plain_perm(202, "p1_perm", 1, 2));
    state
        .attachments
        .attach(owned_p2, stolen_from_p1, AttachmentKind::Aura)
        .expect("attach");
    let mut stack = Stack::new();
    stack.push(StackItem {
        id: ObjectId(301),
        kind: StackItemKind::Spell {
            object_id: ObjectId(301),
            controller: PlayerId(2),
            card_def_id: CardDefId("p2_spell".to_owned()),
        },
    });
    let mut turn_order = TurnOrder::new(vec![PlayerId(1), PlayerId(2), PlayerId(3)]).expect("turn");
    let _ = turn_order.advance_turn(); // P2 active

    let out = concede_player(&mut state, &mut stack, &mut turn_order, PlayerId(2));
    assert_eq!(
        state.players.get(&PlayerId(2)).map(|p| p.status),
        Some(PlayerStatus::Lost(LossReason::Conceded))
    );
    assert_eq!(out.removed_owned_permanents, vec![owned_p2]);
    assert_eq!(out.reverted_to_owners, vec![(stolen_from_p1, PlayerId(1))]);
    assert_eq!(out.removed_stack_items, vec![ObjectId(301)]);
    assert_eq!(out.next_active_player, Some(PlayerId(3)));
    assert!(!state.zones.get(&ZoneId(102)).unwrap().contains(owned_p2));
    assert!(
        !state
            .zones
            .get(&ZoneId(102))
            .unwrap()
            .contains(stolen_from_p1)
    );
    assert!(
        state
            .zones
            .get(&ZoneId(101))
            .unwrap()
            .contains(stolen_from_p1)
    );
    assert_eq!(
        state.permanents.get(&stolen_from_p1).map(|p| p.controller),
        Some(PlayerId(1))
    );
    assert!(state.attachments.host_of(owned_p2).is_none());
    let bf1_after = state.zones.get(&ZoneId(101)).unwrap();
    assert_eq!(bf1_after.len(), 1);
    "s11:concede_zones_cr800_4a".to_owned()
}

fn s12_concede_shared_battlefield_zone_cleanup() -> String {
    let mut state =
        GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).expect("game");
    let mut shared = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    let owned_p1 = ObjectId(401);
    let stolen_from_p2 = ObjectId(402);
    shared.push_top(owned_p1);
    shared.push_top(stolen_from_p2);
    let _ = state.zones.insert(ZoneId(1), shared);
    let _ = state
        .permanents
        .insert(owned_p1, plain_perm(401, "p1_perm", 1, 1));
    let _ = state
        .permanents
        .insert(stolen_from_p2, plain_perm(402, "p2_perm", 2, 1));
    let mut stack = Stack::new();
    let mut to = TurnOrder::new(vec![PlayerId(1), PlayerId(2)]).expect("to");
    let _ = concede_player(&mut state, &mut stack, &mut to, PlayerId(1));
    let bf = state.zones.get(&ZoneId(1)).unwrap();
    assert!(!bf.contains(owned_p1));
    assert!(bf.contains(stolen_from_p2));
    assert_eq!(
        state.permanents.get(&stolen_from_p2).unwrap().controller,
        PlayerId(2)
    );
    "s12:concede_shared_bf".to_owned()
}

fn s13_facedown_morph_and_megamorph() -> String {
    let mut morph = FaceDownPermanentState::new_face_down(
        ObjectId(500),
        CardDefId("morph_1".to_owned()),
        PlayerId(1),
        PlayerId(1),
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 3,
            toughness: 4,
        },
    );
    assert!(!morph.has_ward_two());
    assert_eq!(morph.effective_pt(), Some((2, 2)));
    let m_out = morph.turn_face_up().expect("morph flip");
    assert!(!m_out.uses_stack);
    assert_eq!(m_out.object_id, ObjectId(500));
    assert_eq!((m_out.power, m_out.toughness), (Some(3), Some(4)));
    assert_eq!(m_out.plus_one_counters_added, 0);
    assert!(matches!(
        morph.turn_face_up(),
        Err(FaceDownError::AlreadyFaceUp { .. })
    ));

    let mut mega = FaceDownPermanentState::new_face_down(
        ObjectId(501),
        CardDefId("mega_1".to_owned()),
        PlayerId(1),
        PlayerId(1),
        FaceDownMethod::Megamorph,
        FaceDownCardKind::Creature {
            power: 2,
            toughness: 1,
        },
    );
    let mg_out = mega.turn_face_up().expect("megamorph flip");
    assert_eq!(mg_out.plus_one_counters_added, 1);
    assert_eq!((mg_out.power, mg_out.toughness), (Some(3), Some(2)));
    "s13:morph_megamorph".to_owned()
}

fn s14_facedown_disguise_cloak_and_manifest_restrictions() -> String {
    let mut disg = FaceDownPermanentState::new_face_down(
        ObjectId(502),
        CardDefId("disg_1".to_owned()),
        PlayerId(1),
        PlayerId(1),
        FaceDownMethod::Disguise,
        FaceDownCardKind::NonCreaturePermanent,
    );
    assert!(disg.has_ward_two());
    let d_out = disg.turn_face_up().expect("disguise noncreature");
    assert!(d_out.had_ward_two_before_flip);
    assert!(!disg.has_ward_two());
    assert_eq!(disg.effective_pt(), None);

    let mut cloak_spell = FaceDownPermanentState::new_face_down(
        ObjectId(503),
        CardDefId("cloak_1".to_owned()),
        PlayerId(1),
        PlayerId(1),
        FaceDownMethod::Cloak,
        FaceDownCardKind::InstantOrSorcery,
    );
    assert!(cloak_spell.has_ward_two());
    assert!(matches!(
        cloak_spell.turn_face_up(),
        Err(FaceDownError::NotCreatureCard {
            method: FaceDownMethod::Cloak,
            ..
        })
    ));

    let mut manifest_nc = FaceDownPermanentState::new_face_down(
        ObjectId(504),
        CardDefId("manifest_1".to_owned()),
        PlayerId(1),
        PlayerId(1),
        FaceDownMethod::Manifest,
        FaceDownCardKind::NonCreaturePermanent,
    );
    assert!(!manifest_nc.has_ward_two());
    assert!(matches!(
        manifest_nc.turn_face_up(),
        Err(FaceDownError::NotCreatureCard {
            method: FaceDownMethod::Manifest,
            ..
        })
    ));
    "s14:disguise_cloak_manifest".to_owned()
}

fn s15_split_and_fuse_mana_values() -> String {
    let split = SplitCardKind::StandardSplit {
        left: SplitHalf {
            name: "Fire".to_owned(),
            mana_value: 2,
        },
        right: SplitHalf {
            name: "Ice".to_owned(),
            mana_value: 2,
        },
    };
    assert_eq!(split_mana_value_off_stack(&split), 4);
    assert_eq!(
        cast_split_card(&split, ZoneKind::Hand, SplitCastChoice::Left)
            .unwrap()
            .stack_mana_value,
        2
    );

    let fuse = SplitCardKind::Fuse {
        left: SplitHalf {
            name: "Wear".to_owned(),
            mana_value: 2,
        },
        right: SplitHalf {
            name: "Tear".to_owned(),
            mana_value: 1,
        },
    };
    assert!(matches!(
        cast_split_card(&fuse, ZoneKind::Graveyard, SplitCastChoice::BothFuse),
        Err(SplitCastError::FuseRequiresHand { .. })
    ));
    let fused = cast_split_card(&fuse, ZoneKind::Hand, SplitCastChoice::BothFuse).expect("fuse");
    assert_eq!(fused.stack_mana_value, 3);
    assert_eq!(fused.zone_after_resolution, ZoneKind::Graveyard);
    "s15:split_fuse".to_owned()
}

fn s16_aftermath_and_adventure_zones() -> String {
    let aftermath = SplitCardKind::Aftermath {
        front: SplitHalf {
            name: "Commit".to_owned(),
            mana_value: 4,
        },
        aftermath: SplitHalf {
            name: "Memory".to_owned(),
            mana_value: 6,
        },
    };
    assert!(matches!(
        cast_split_card(&aftermath, ZoneKind::Graveyard, SplitCastChoice::Left),
        Err(SplitCastError::AftermathFrontFromGraveyard)
    ));
    assert!(matches!(
        cast_split_card(&aftermath, ZoneKind::Hand, SplitCastChoice::Right),
        Err(SplitCastError::AftermathRequiresGraveyard { .. })
    ));
    let am =
        cast_split_card(&aftermath, ZoneKind::Graveyard, SplitCastChoice::Right).expect("after");
    assert_eq!(am.stack_mana_value, 6);
    assert_eq!(am.zone_after_resolution, ZoneKind::Exile);

    let adv = SplitCardKind::Adventure {
        creature: SplitHalf {
            name: "Giant".to_owned(),
            mana_value: 3,
        },
        adventure: SplitHalf {
            name: "Stomp".to_owned(),
            mana_value: 2,
        },
    };
    assert_eq!(split_mana_value_off_stack(&adv), 3);
    let spell = cast_split_card(&adv, ZoneKind::Hand, SplitCastChoice::Right).expect("adv");
    assert_eq!(spell.zone_after_resolution, ZoneKind::Exile);
    assert!(spell.can_cast_creature_later);
    let creat = cast_split_card(&adv, ZoneKind::Exile, SplitCastChoice::Left).expect("creature");
    assert_eq!(creat.zone_after_resolution, ZoneKind::Battlefield);
    "s16:aftermath_adventure".to_owned()
}

fn s17_room_doors_and_mana_values() -> String {
    let mut room = RoomState::enter_left(2, 5);
    assert_eq!(room.battlefield_mana_value(), 2);
    assert_eq!(room.off_battlefield_mana_value(), 7);
    assert!(!room.unlock_left());
    assert!(room.unlock_right());
    assert_eq!(room.battlefield_mana_value(), 7);

    let room_r = RoomState::enter_right(3, 4);
    assert_eq!(room_r.battlefield_mana_value(), 4);
    "s17:room_state".to_owned()
}

fn s18_level_up_bands_and_timing() -> String {
    let mut lvl = LevelUpPermanent::new(vec![
        LevelBand {
            min_level: 0,
            max_level: Some(1),
            power: 1,
            toughness: 1,
            ability_tag: "base".to_owned(),
        },
        LevelBand {
            min_level: 2,
            max_level: None,
            power: 4,
            toughness: 4,
            ability_tag: "flying".to_owned(),
        },
    ]);
    assert!(matches!(
        lvl.activate_level_up(false, true),
        Err(LevelError::NotSorcerySpeed)
    ));
    assert_eq!(lvl.activate_level_up(true, true).unwrap(), 1);
    assert_eq!(lvl.current_band().unwrap().ability_tag, "base");
    assert_eq!(lvl.activate_level_up(true, true).unwrap(), 2);
    assert_eq!(lvl.current_band().unwrap().ability_tag, "flying");
    "s18:level_up".to_owned()
}

fn s19_class_cumulative_levels_and_cap() -> String {
    let mut cls = ClassEnchantment::new(vec!["l1".to_owned(), "l2".to_owned(), "l3".to_owned()]);
    assert_eq!(cls.active_abilities(), &["l1"]);
    assert!(matches!(
        cls.advance_level(true, false),
        Err(LevelError::NotSorcerySpeed)
    ));
    assert_eq!(cls.advance_level(true, true).unwrap(), 2);
    assert_eq!(cls.active_abilities(), &["l1", "l2"]);
    assert_eq!(cls.advance_level(true, true).unwrap(), 3);
    assert_eq!(cls.active_abilities(), &["l1", "l2", "l3"]);
    assert!(matches!(
        cls.advance_level(true, true),
        Err(LevelError::AlreadyMaxLevel { max_level: 3 })
    ));
    "s19:class_levels".to_owned()
}

fn s20_undercity_all_branches_incl_arena_catacombs() -> String {
    assert_eq!(
        undercity_next_room(RulesUndercityRoom::SecretEntrance, UndercityBranch::Left),
        Some(RulesUndercityRoom::Forge)
    );
    assert_eq!(
        undercity_next_room(RulesUndercityRoom::SecretEntrance, UndercityBranch::Right),
        Some(RulesUndercityRoom::LostWell)
    );
    assert_eq!(
        undercity_next_room(RulesUndercityRoom::Forge, UndercityBranch::Left),
        Some(RulesUndercityRoom::Trap)
    );
    assert_eq!(
        undercity_next_room(RulesUndercityRoom::Forge, UndercityBranch::Right),
        Some(RulesUndercityRoom::Arena)
    );
    assert_eq!(
        undercity_next_room(RulesUndercityRoom::LostWell, UndercityBranch::Left),
        Some(RulesUndercityRoom::Arena)
    );
    assert_eq!(
        undercity_next_room(RulesUndercityRoom::LostWell, UndercityBranch::Right),
        Some(RulesUndercityRoom::Stash)
    );
    assert_eq!(
        undercity_next_room(RulesUndercityRoom::Trap, UndercityBranch::Right),
        Some(RulesUndercityRoom::Archives)
    );
    assert_eq!(
        undercity_next_room(RulesUndercityRoom::Arena, UndercityBranch::Left),
        Some(RulesUndercityRoom::Archives)
    );
    assert_eq!(
        undercity_next_room(RulesUndercityRoom::Arena, UndercityBranch::Right),
        Some(RulesUndercityRoom::Catacombs)
    );
    assert_eq!(
        undercity_next_room(RulesUndercityRoom::Stash, UndercityBranch::Left),
        Some(RulesUndercityRoom::Catacombs)
    );
    assert_eq!(
        undercity_next_room(RulesUndercityRoom::Archives, UndercityBranch::Left),
        Some(RulesUndercityRoom::ThroneOfTheDeadThree)
    );
    assert_eq!(
        undercity_next_room(RulesUndercityRoom::Catacombs, UndercityBranch::Right),
        Some(RulesUndercityRoom::ThroneOfTheDeadThree)
    );
    assert_eq!(
        undercity_next_room(
            RulesUndercityRoom::ThroneOfTheDeadThree,
            UndercityBranch::Left
        ),
        None
    );
    "s20:undercity_arena_catacombs".to_owned()
}

fn s21_phasing_never_triggers_ltb_or_etb() -> String {
    let mut ph = PhasingState::new();
    let out = ph.phase_out();
    assert!(out.phased_out && !out.triggers_ltb && !out.triggers_etb);
    let back = ph.phase_in_before_untap();
    assert!(!back.phased_out && !back.triggers_ltb && !back.triggers_etb);
    "s21:phasing_cr702_26d".to_owned()
}

fn s22_ward_paid_unpaid_and_uncounterable() -> String {
    assert_eq!(resolve_ward(true, false), WardOutcome::ResolvedPaid);
    assert_eq!(resolve_ward(false, false), WardOutcome::CounteredUnpaid);
    assert_eq!(
        resolve_ward(false, true),
        WardOutcome::BypassedUncounterable
    );
    assert_eq!(resolve_ward(true, true), WardOutcome::ResolvedPaid);
    "s22:ward_cr702_21".to_owned()
}

fn s23_protection_debt_all_four_domains() -> String {
    assert_eq!(
        evaluate_protection_debt(false, ProtectionDomain::Damage),
        DebtVerdict::Allowed
    );
    assert_eq!(
        evaluate_protection_debt(true, ProtectionDomain::Damage),
        DebtVerdict::DamagePrevented
    );
    assert_eq!(
        evaluate_protection_debt(true, ProtectionDomain::EnchantOrEquip),
        DebtVerdict::AttachmentDetached
    );
    assert_eq!(
        evaluate_protection_debt(true, ProtectionDomain::Block),
        DebtVerdict::IllegalBlock
    );
    assert_eq!(
        evaluate_protection_debt(true, ProtectionDomain::Target),
        DebtVerdict::IllegalTarget
    );
    "s23:debt_cr702_16".to_owned()
}

fn s24_hexproof_and_hexproof_from_color_or_type() -> String {
    let mono_b = ColorIdentity::from_color(Color::Black);
    let mono_u = ColorIdentity::from_color(Color::Blue);
    assert!(!hexproof_blocks_targeting(
        &HexproofFilter::All,
        false,
        mono_b,
        &["Instant"]
    ));
    assert!(hexproof_blocks_targeting(
        &HexproofFilter::All,
        true,
        mono_u,
        &["Creature"]
    ));
    assert!(hexproof_blocks_targeting(
        &HexproofFilter::Color(Color::Black),
        true,
        mono_b,
        &["Sorcery"]
    ));
    assert!(!hexproof_blocks_targeting(
        &HexproofFilter::Color(Color::Black),
        true,
        mono_u,
        &["Sorcery"]
    ));
    assert!(hexproof_blocks_targeting(
        &HexproofFilter::CardType("instant".to_owned()),
        true,
        mono_u,
        &["Instant"]
    ));
    assert!(!hexproof_blocks_targeting(
        &HexproofFilter::CardType("instant".to_owned()),
        true,
        mono_u,
        &["Sorcery"]
    ));
    "s24:hexproof_from".to_owned()
}

fn s25_suspect_menace_and_cant_block() -> String {
    let mut s = SuspectState::default();
    assert!(!s.grants_menace() && s.can_block());
    s.suspect();
    assert!(s.grants_menace() && !s.can_block());
    s.clear();
    assert!(!s.grants_menace() && s.can_block());
    "s25:suspect_cr701_58".to_owned()
}

fn s26_impending_time_counter_transition() -> String {
    let mut imp = ImpendingState::new(2);
    assert!(!imp.is_creature());
    assert!(!imp.tick_end_step());
    assert!(!imp.is_creature());
    assert!(imp.tick_end_step());
    assert!(imp.is_creature());
    assert!(!imp.tick_end_step());
    "s26:impending_cr702_176".to_owned()
}

fn s27_plot_face_up_free_sorcery_later_turn() -> String {
    let mut plot = ExiledPlanCard::plot(ObjectId(600), PlayerId(1), 2);
    assert!(!plot.is_face_down);
    assert!(matches!(
        plot.cast_from_exile(PlayerId(2), 3, true),
        Err(ExiledPlanError::NotOwner { .. })
    ));
    assert!(matches!(
        plot.cast_from_exile(PlayerId(1), 2, true),
        Err(ExiledPlanError::SameTurnForbidden { .. })
    ));
    assert!(matches!(
        plot.cast_from_exile(PlayerId(1), 3, false),
        Err(ExiledPlanError::PlotRequiresSorcerySpeed { .. })
    ));
    assert_eq!(plot.cast_from_exile(PlayerId(1), 3, true).unwrap(), 0);
    assert!(matches!(
        plot.cast_from_exile(PlayerId(1), 4, true),
        Err(ExiledPlanError::AlreadyCast { .. })
    ));
    "s27:plot_cr702_170".to_owned()
}

fn s28_foretell_face_down_instant_speed_later_turn() -> String {
    let mut ft = ExiledPlanCard::foretell(ObjectId(601), PlayerId(1), 1, 2);
    assert!(ft.is_face_down);
    assert!(matches!(
        ft.cast_from_exile(PlayerId(1), 1, false),
        Err(ExiledPlanError::SameTurnForbidden { .. })
    ));
    assert_eq!(ft.cast_from_exile(PlayerId(1), 2, false).unwrap(), 2);
    "s28:foretell_cr702_143".to_owned()
}

fn s29_tdfc_transform_rejects_instant_sorcery_back() -> String {
    let front = DfcFaceSpec::creature("Delver", CardDefId("delver_f".to_owned()), 1, 1, 1);
    let back = DfcFaceSpec::creature("Insectile", CardDefId("delver_b".to_owned()), 1, 3, 2);
    let mut st = DfcState::new(front, back);
    assert!(matches!(
        try_transform_tdfc(&mut st, true),
        Err(TdfcTransformError::BackFaceIsInstantOrSorcery)
    ));
    assert_eq!(try_transform_tdfc(&mut st, false).unwrap(), DfcFace::Back);
    assert_eq!(st.transform_count, 1);
    assert_eq!(try_transform_tdfc(&mut st, false).unwrap(), DfcFace::Front);
    assert_eq!(st.transform_count, 2);
    "s29:tdfc_cr712_14a".to_owned()
}

fn s30_mdfc_spell_and_land_choices() -> String {
    let pathway = MdfcCardSpec {
        front_name: "Riverglide Pathway".to_owned(),
        back_name: "Lavaglide Pathway".to_owned(),
        front_mv: 0,
        back_mv: 0,
        back_is_land: true,
    };
    assert!(matches!(
        cast_or_play_mdfc(&pathway, MdfcChoice::BackSpell),
        Err(MdfcError::BackFaceIsLand)
    ));
    let land = cast_or_play_mdfc(&pathway, MdfcChoice::BackLand).expect("mdfc land");
    assert_eq!(
        land,
        ("Lavaglide Pathway".to_owned(), 0, ZoneKind::Battlefield)
    );

    let dual_spell = MdfcCardSpec {
        front_name: "Front".to_owned(),
        back_name: "Back".to_owned(),
        front_mv: 3,
        back_mv: 5,
        back_is_land: false,
    };
    assert!(matches!(
        cast_or_play_mdfc(&dual_spell, MdfcChoice::BackLand),
        Err(MdfcError::BackFaceNotLand)
    ));
    let back = cast_or_play_mdfc(&dual_spell, MdfcChoice::BackSpell).expect("back spell");
    assert_eq!(back, ("Back".to_owned(), 5, ZoneKind::Stack));
    "s30:mdfc_cr712_11".to_owned()
}

fn s31_meld_pair_splits_on_leave_battlefield() -> String {
    let mut meld = MeldPairState::meld(ObjectId(801), ObjectId(802), ObjectId(803));
    assert!(meld.is_melded);
    let split = meld.leave_battlefield(ZoneKind::Exile);
    assert!(!meld.is_melded);
    assert_eq!(
        split,
        [
            (ObjectId(801), ZoneKind::Exile),
            (ObjectId(802), ZoneKind::Exile)
        ]
    );
    "s31:meld_cr701_28".to_owned()
}

fn s32_predefined_tokens_cr111_10() -> String {
    let food = PredefinedTokenKind::Food;
    assert_eq!(predefined_token_cost(&food).generic_mana, 2);
    assert!(predefined_token_cost(&food).requires_tap);
    assert_eq!(
        predefined_token_effect(&food),
        PredefinedTokenEffect::GainLife(3)
    );
    let clue = PredefinedTokenKind::Clue;
    assert!(!predefined_token_cost(&clue).requires_tap);
    assert_eq!(
        predefined_token_effect(&clue),
        PredefinedTokenEffect::DrawCards(1)
    );
    let treasure = PredefinedTokenKind::Treasure;
    assert_eq!(predefined_token_cost(&treasure).generic_mana, 0);
    assert_eq!(
        predefined_token_effect(&treasure),
        PredefinedTokenEffect::AddAnyColorMana(1)
    );
    let blood = PredefinedTokenKind::Blood;
    assert!(predefined_token_cost(&blood).requires_discard);
    assert_eq!(
        predefined_token_effect(&blood),
        PredefinedTokenEffect::DiscardThenDraw
    );
    let map = PredefinedTokenKind::Map;
    assert_eq!(
        predefined_token_effect(&map),
        PredefinedTokenEffect::Explore
    );
    let role = PredefinedTokenKind::Role("Monster".to_owned());
    assert!(!predefined_token_cost(&role).requires_sacrifice);
    assert_eq!(
        predefined_token_effect(&role),
        PredefinedTokenEffect::AttachRoleAura
    );
    "s32:predefined_tokens".to_owned()
}

fn s33_role_aura_uniqueness_per_controller() -> String {
    let mut reg = RoleAuraRegistry::new();
    let creature = ObjectId(900);
    assert_eq!(reg.attach_role(creature, PlayerId(1), ObjectId(901)), None);
    assert_eq!(reg.attach_role(creature, PlayerId(2), ObjectId(902)), None);
    assert_eq!(
        reg.attach_role(creature, PlayerId(1), ObjectId(903)),
        Some(ObjectId(901))
    );
    assert_eq!(reg.active_role(creature, PlayerId(1)), Some(ObjectId(903)));
    assert_eq!(reg.active_role(creature, PlayerId(2)), Some(ObjectId(902)));
    "s33:role_uniqueness_cr303_4n".to_owned()
}

fn s34_attack_restrictions_sickness_and_tax() -> String {
    let non_creature = AttackerProfile {
        is_creature: false,
        summoning_sick: false,
        has_haste: false,
        restriction: AttackRestrictionKind::None,
    };
    assert_eq!(
        check_may_attack_defender(non_creature, AttackTaxCheck::default()),
        Err(AttackDenialReason::NotCreature)
    );
    let defender = AttackerProfile {
        is_creature: true,
        restriction: AttackRestrictionKind::Defender,
        ..non_creature
    };
    assert_eq!(
        check_may_attack_defender(defender, AttackTaxCheck::default()),
        Err(AttackDenialReason::HasDefender)
    );
    let sick = AttackerProfile {
        summoning_sick: true,
        restriction: AttackRestrictionKind::None,
        ..defender
    };
    assert_eq!(
        check_may_attack_defender(sick, AttackTaxCheck::default()),
        Err(AttackDenialReason::SummoningSickness)
    );
    let haste = AttackerProfile {
        has_haste: true,
        ..sick
    };
    assert_eq!(
        check_may_attack_defender(
            haste,
            AttackTaxCheck {
                required_mana: 2,
                available_mana: 1,
            }
        ),
        Err(AttackDenialReason::InsufficientAttackTax {
            required: 2,
            available: 1,
        })
    );
    assert!(
        check_may_attack_defender(
            haste,
            AttackTaxCheck {
                required_mana: 2,
                available_mana: 2,
            }
        )
        .is_ok()
    );
    "s34:attack_checks".to_owned()
}

fn s35_evasion_flying_shadow_horsemanship_fear_intimidate_skulk() -> String {
    let black_ground = EvasionBlockerProfile {
        power: 3,
        colors: ColorIdentity::from_color(Color::Black),
        capabilities: BTreeSet::new(),
    };
    let artifact_small = EvasionBlockerProfile {
        power: 1,
        colors: ColorIdentity::EMPTY,
        capabilities: [BlockerCapability::ArtifactCreature].into_iter().collect(),
    };
    let reach = EvasionBlockerProfile {
        power: 2,
        colors: ColorIdentity::from_color(Color::Green),
        capabilities: [BlockerCapability::Reach].into_iter().collect(),
    };
    let shadow = EvasionBlockerProfile {
        power: 2,
        colors: ColorIdentity::EMPTY,
        capabilities: [BlockerCapability::Shadow].into_iter().collect(),
    };
    let horse = EvasionBlockerProfile {
        power: 2,
        colors: ColorIdentity::EMPTY,
        capabilities: [BlockerCapability::Horsemanship].into_iter().collect(),
    };
    let red = ColorIdentity::from_color(Color::Red);

    assert!(evasion_allows_block(EvasionKind::Flying, red, 2, &reach));
    assert!(!evasion_allows_block(
        EvasionKind::Flying,
        red,
        2,
        &black_ground
    ));
    assert!(evasion_allows_block(EvasionKind::Shadow, red, 2, &shadow));
    assert!(evasion_allows_block(
        EvasionKind::Horsemanship,
        red,
        2,
        &horse
    ));
    assert!(evasion_allows_block(
        EvasionKind::Fear,
        red,
        2,
        &black_ground
    ));
    assert!(evasion_allows_block(
        EvasionKind::Fear,
        red,
        2,
        &artifact_small
    ));
    assert!(!evasion_allows_block(EvasionKind::Fear, red, 2, &reach));
    assert!(evasion_allows_block(
        EvasionKind::Intimidate,
        ColorIdentity::EMPTY,
        2,
        &artifact_small
    ));
    assert!(!evasion_allows_block(
        EvasionKind::Intimidate,
        ColorIdentity::EMPTY,
        2,
        &black_ground
    ));
    assert!(evasion_allows_block(
        EvasionKind::Skulk,
        red,
        2,
        &artifact_small
    ));
    assert!(!evasion_allows_block(
        EvasionKind::Skulk,
        red,
        2,
        &black_ground
    ));
    assert!(!evasion_allows_block(
        EvasionKind::CantBeBlocked,
        red,
        2,
        &reach
    ));
    assert!(evasion_allows_block(
        EvasionKind::MustBeBlockedIfAble,
        red,
        2,
        &black_ground
    ));
    "s35:evasion_cr509_1b".to_owned()
}

fn s36_serde_roundtrip_state_models() -> String {
    let room = RoomState::enter_left(2, 4);
    let room_rt: RoomState =
        serde_json::from_str(&serde_json::to_string(&room).unwrap()).expect("room rt");
    assert_eq!(room, room_rt);

    let mut roles = RoleAuraRegistry::new();
    let _ = roles.attach_role(ObjectId(1), PlayerId(1), ObjectId(2));
    let roles_rt: RoleAuraRegistry =
        serde_json::from_str(&serde_json::to_string(&roles).unwrap()).expect("roles rt");
    assert_eq!(roles, roles_rt);

    let mut dn = DayNightController::new();
    let _ = dn.set_nighttime();
    dn.register_permanent(ObjectId(7));
    let dn_rt: DayNightController =
        serde_json::from_str(&serde_json::to_string(&dn).unwrap()).expect("dn rt");
    assert_eq!(dn, dn_rt);
    "s36:serde_rt".to_owned()
}

#[test]
fn g211_1_g155_g158_g160_edges_suite() {
    type ScenarioFn = (&'static str, fn() -> String);
    let scenarios: &[ScenarioFn] = &[
        ("s01", s01_equip_timing_and_control_checks),
        ("s02", s02_equip_rejects_creature_equipment_and_self_attach),
        ("s03", s03_aura_protection_shroud_and_missing_host),
        (
            "s04",
            s04_attachment_sba_aura_gy_and_animated_equipment_detach,
        ),
        ("s05", s05_day_night_neither_stays_neither),
        (
            "s06",
            s06_day_to_night_zero_spells_and_night_to_day_two_spells,
        ),
        ("s07", s07_daynight_late_entrant_syncs_to_night),
        ("s08", s08_x_spell_multikicker_and_generic_reduction_floor),
        ("s09", s09_cr107_3b_freecast_forces_x_zero),
        ("s10", s10_alternate_cost_with_x_preserves_chosen_x),
        (
            "s11",
            s11_concede_cleans_per_player_battlefield_and_reverts_stolen,
        ),
        ("s12", s12_concede_shared_battlefield_zone_cleanup),
        ("s13", s13_facedown_morph_and_megamorph),
        ("s14", s14_facedown_disguise_cloak_and_manifest_restrictions),
        ("s15", s15_split_and_fuse_mana_values),
        ("s16", s16_aftermath_and_adventure_zones),
        ("s17", s17_room_doors_and_mana_values),
        ("s18", s18_level_up_bands_and_timing),
        ("s19", s19_class_cumulative_levels_and_cap),
        ("s20", s20_undercity_all_branches_incl_arena_catacombs),
        ("s21", s21_phasing_never_triggers_ltb_or_etb),
        ("s22", s22_ward_paid_unpaid_and_uncounterable),
        ("s23", s23_protection_debt_all_four_domains),
        ("s24", s24_hexproof_and_hexproof_from_color_or_type),
        ("s25", s25_suspect_menace_and_cant_block),
        ("s26", s26_impending_time_counter_transition),
        ("s27", s27_plot_face_up_free_sorcery_later_turn),
        ("s28", s28_foretell_face_down_instant_speed_later_turn),
        ("s29", s29_tdfc_transform_rejects_instant_sorcery_back),
        ("s30", s30_mdfc_spell_and_land_choices),
        ("s31", s31_meld_pair_splits_on_leave_battlefield),
        ("s32", s32_predefined_tokens_cr111_10),
        ("s33", s33_role_aura_uniqueness_per_controller),
        ("s34", s34_attack_restrictions_sickness_and_tax),
        (
            "s35",
            s35_evasion_flying_shadow_horsemanship_fear_intimidate_skulk,
        ),
        ("s36", s36_serde_roundtrip_state_models),
    ];

    let mut digest = FNV_OFFSET_BASIS;
    for (id, func) in scenarios {
        let label = func();
        digest = fnv1a_hash_str(digest, id);
        digest = fnv1a_hash_str(digest, &label);
    }

    println!(
        "G211_1_DIGEST=0x{digest:016x} SCENARIOS={}",
        scenarios.len()
    );
    assert_eq!(scenarios.len(), 36);
    assert_eq!(digest, 0x1b53_d8af_5106_d13c);
}
