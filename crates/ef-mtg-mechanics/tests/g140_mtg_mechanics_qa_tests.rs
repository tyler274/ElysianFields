#![forbid(unsafe_code)]

//! Additional QA coverage for `ef-mtg-mechanics`:
//! boundary saturation/overflow guards, error-path atomicity,
//! deterministic grouping/sorting, and rule-module invariants.

use ef_mtg_mechanics::{
    AdventureCardState, AltCostKind, AttachmentKind, AttachmentSbaAction, AttachmentState,
    BattleSbaAction, BattleState, CastDestination, Cr613Layer, Cr613LayerStamp, DfcKind,
    DoubleFacedCardState, FaceKind, HostKind, HostSnapshot, LayerGuardError, LegendRuleResolution,
    LegendRuleViolation, LegendaryPermanent, LoyaltyAbility, MechanicError, PlaneswalkerSbaAction,
    PlaneswalkerState, SagaChapter, SagaState, SorceryTimingContext, activate_loyalty_ability,
    advance_saga_lore, apply_damage_to_planeswalker, apply_dfc_flips_pure,
    audit_legend_resolution_uniqueness, cast_adventure_half, cast_creature_from_adventure,
    cast_foretold, cast_with_escape, cast_with_flashback, check_attachment_sba, check_battle_sba,
    check_planeswalker_sba, check_saga_sba, deal_damage_to_battle, detach_on_host_departure,
    detect_legend_rule_violations, evaluate_saga_guard, foretell_from_hand,
    legend_group_survivor_count, normalize_cr613_sublayer, pay_kicker_cost,
    resolve_legend_rule_choice, run_mechanics_parity_suite, saga_chapter_step_pure,
    sort_cr613_stamps, validate_cr613_layer_and_sublayer, validate_equip_activation,
    verify_cr613_monotonic,
};
use ef_mtg_rules::{
    CardDefId, Color, ManaCost, ManaPool, ManaSymbol, ManaUnit, ObjectId, Phase, PlayerId, ZoneKind,
};

#[test]
fn planeswalker_battle_and_saga_bounds_overflow_and_order() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let timing = SorceryTimingContext::new(p1, Phase::PrecombatMain, true);

    // Planeswalker overflow, i32::MIN cost, wrong controller, and bad index leave state untouched.
    let mut pw = PlaneswalkerState {
        object_id: ObjectId(100),
        controller: p1,
        loyalty: u32::MAX,
        activated_this_turn: false,
        abilities: vec![
            LoyaltyAbility {
                ability_index: 0,
                delta: 1,
                effect_label: "Plus overflow".to_owned(),
            },
            LoyaltyAbility {
                ability_index: 1,
                delta: i32::MIN,
                effect_label: "Extreme minus".to_owned(),
            },
        ],
    };

    assert_eq!(
        activate_loyalty_ability(&mut pw, p2, 0, timing),
        Err(MechanicError::NotController {
            object_id: ObjectId(100),
            expected: p1,
            actual: p2,
        })
    );
    assert_eq!(
        activate_loyalty_ability(&mut pw, p1, 9, timing),
        Err(MechanicError::InvalidAbilityIndex {
            object_id: ObjectId(100),
            index: 9,
            count: 2,
        })
    );
    assert_eq!(
        activate_loyalty_ability(&mut pw, p1, 0, timing),
        Err(MechanicError::LoyaltyOverflow {
            object_id: ObjectId(100),
        })
    );
    assert_eq!(pw.loyalty, u32::MAX);
    assert!(!pw.activated_this_turn);

    // i32::MIN uses unsigned_abs() == 2_147_483_648 without panicking.
    let extreme = activate_loyalty_ability(&mut pw, p1, 1, timing).expect("i32::MIN minus cost");
    assert_eq!(extreme.previous_loyalty, u32::MAX);
    assert_eq!(extreme.new_loyalty, u32::MAX - 2_147_483_648);
    assert!(pw.activated_this_turn);

    let mut pw_short = PlaneswalkerState {
        object_id: ObjectId(101),
        controller: p1,
        loyalty: 2_147_483_647,
        activated_this_turn: false,
        abilities: vec![LoyaltyAbility {
            ability_index: 0,
            delta: i32::MIN,
            effect_label: "Too expensive".to_owned(),
        }],
    };
    assert_eq!(
        activate_loyalty_ability(&mut pw_short, p1, 0, timing),
        Err(MechanicError::InsufficientLoyalty {
            object_id: ObjectId(101),
            required: 2_147_483_648,
            available: 2_147_483_647,
        })
    );
    assert_eq!(apply_damage_to_planeswalker(&mut pw_short, u32::MAX), 0);
    let pw_sbas = check_planeswalker_sba(&[pw, pw_short]);
    assert_eq!(pw_sbas.len(), 1);
    assert!(matches!(
        pw_sbas.first(),
        Some(PlaneswalkerSbaAction::PutIntoGraveyard {
            object_id: ObjectId(101),
            ..
        })
    ));

    // Battle zero-damage no-op, u32::MAX saturation, and input-order SBA preservation.
    let mut b1 = BattleState {
        object_id: ObjectId(201),
        owner: p1,
        controller: p1,
        protector: p2,
        defense: 2,
        transformed_back_face: CardDefId::new("back_1"),
    };
    let mut b2 = BattleState {
        object_id: ObjectId(202),
        owner: p2,
        controller: p2,
        protector: p1,
        defense: 5,
        transformed_back_face: CardDefId::new("back_2"),
    };
    let mut b3 = BattleState {
        object_id: ObjectId(203),
        owner: p1,
        controller: p1,
        protector: p2,
        defense: 1,
        transformed_back_face: CardDefId::new("back_3"),
    };
    assert_eq!(deal_damage_to_battle(&mut b2, 0), 5);
    assert_eq!(deal_damage_to_battle(&mut b3, u32::MAX), 0);
    assert_eq!(deal_damage_to_battle(&mut b1, 2), 0);
    let battle_sbas = check_battle_sba(&[b3, b2, b1]);
    let battle_ids: Vec<ObjectId> = battle_sbas
        .iter()
        .map(|sba| match sba {
            BattleSbaAction::DefeatAndCastTransformed { object_id, .. } => *object_id,
        })
        .collect();
    assert_eq!(battle_ids, vec![ObjectId(203), ObjectId(201)]);

    // Saga empty chapters, zero-lore no-op, unsorted chapter ordering, and u32 saturation.
    let mut empty_saga = SagaState {
        object_id: ObjectId(300),
        controller: p1,
        lore_counters: 10,
        chapters: Vec::new(),
        source_on_stack: false,
    };
    assert_eq!(empty_saga.max_chapter(), 0);
    assert!(check_saga_sba(&[empty_saga.clone()]).is_empty());
    let empty_guard = evaluate_saga_guard(&empty_saga);
    assert!(!empty_guard.should_sacrifice);
    assert!(!empty_guard.blocked_by_stack);
    assert!(advance_saga_lore(&mut empty_saga, 3).is_empty());
    assert!(!empty_saga.source_on_stack);

    let mut unsorted_saga = SagaState {
        object_id: ObjectId(301),
        controller: p1,
        lore_counters: 0,
        chapters: vec![
            SagaChapter {
                chapter: 4,
                effect_label: "Ch IV".to_owned(),
            },
            SagaChapter {
                chapter: 2,
                effect_label: "Ch II".to_owned(),
            },
            SagaChapter {
                chapter: 1,
                effect_label: "Ch I".to_owned(),
            },
        ],
        source_on_stack: false,
    };
    assert!(advance_saga_lore(&mut unsorted_saga, 0).is_empty());
    assert!(!unsorted_saga.source_on_stack);

    let triggered = advance_saga_lore(&mut unsorted_saga, u32::MAX);
    let chapter_order: Vec<u32> = triggered.iter().map(|t| t.chapter).collect();
    assert_eq!(chapter_order, vec![1, 2, 4]);
    assert_eq!(unsorted_saga.lore_counters, u32::MAX);
    assert!(unsorted_saga.source_on_stack);

    // Further lore past max does not re-trigger.
    assert!(advance_saga_lore(&mut unsorted_saga, 5).is_empty());

    let pure_sat = saga_chapter_step_pure(u32::MAX - 1, 10, 4, false);
    assert_eq!(pure_sat.new_lore, u32::MAX);
    assert_eq!(pure_sat.triggered_chapter_count, 0);
    assert!(pure_sat.should_sacrifice);
}

#[test]
fn legend_rule_attachments_dfc_and_cr613_deterministic_ordering() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);

    // Legend rule grouping is deterministic across input permutations.
    let perms_a = vec![
        LegendaryPermanent {
            object_id: ObjectId(2),
            controller: p2,
            owner: p2,
            name: "Alpha".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(1),
            controller: p1,
            owner: p1,
            name: "Zeta".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(3),
            controller: p2,
            owner: p2,
            name: "Alpha".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(4),
            controller: p1,
            owner: p1,
            name: "Zeta".to_owned(),
        },
    ];
    let perms_b = vec![
        perms_a[3].clone(),
        perms_a[0].clone(),
        perms_a[2].clone(),
        perms_a[1].clone(),
    ];
    let va = detect_legend_rule_violations(&perms_a);
    let vb = detect_legend_rule_violations(&perms_b);
    assert_eq!(va.len(), 2);
    assert_eq!(va[0].controller, p1);
    assert_eq!(va[0].name, "Zeta");
    assert_eq!(va[1].controller, p2);
    assert_eq!(va[1].name, "Alpha");
    assert_eq!(vb[0].controller, p1);
    assert_eq!(vb[1].controller, p2);

    // Empty violation and mismatched/duplicate audits fail closed.
    let empty_v = LegendRuleViolation {
        controller: p1,
        name: "Empty".to_owned(),
        permanents: Vec::new(),
    };
    assert!(matches!(
        resolve_legend_rule_choice(&empty_v, ObjectId(1)),
        Err(MechanicError::EmptyLegendRuleViolation { .. })
    ));
    let dummy_res = LegendRuleResolution {
        controller: p1,
        name: "Empty".to_owned(),
        kept: ObjectId(1),
        put_into_graveyard: Vec::new(),
        rule: "CR 704.5j".to_owned(),
    };
    assert!(matches!(
        audit_legend_resolution_uniqueness(&empty_v, &dummy_res),
        Err(LayerGuardError::LegendGroupEmpty)
    ));

    let v_three = LegendRuleViolation {
        controller: p1,
        name: "Tri".to_owned(),
        permanents: vec![ObjectId(10), ObjectId(11), ObjectId(12)],
    };
    let dup_bin = LegendRuleResolution {
        controller: p1,
        name: "Tri".to_owned(),
        kept: ObjectId(10),
        put_into_graveyard: vec![ObjectId(11), ObjectId(11)],
        rule: "CR 704.5j".to_owned(),
    };
    assert!(matches!(
        audit_legend_resolution_uniqueness(&v_three, &dup_bin),
        Err(LayerGuardError::LegendDuplicateObjectId {
            object_id: ObjectId(11)
        })
    ));
    let kept_in_bin = LegendRuleResolution {
        controller: p1,
        name: "Tri".to_owned(),
        kept: ObjectId(10),
        put_into_graveyard: vec![ObjectId(10), ObjectId(11)],
        rule: "CR 704.5j".to_owned(),
    };
    assert!(matches!(
        audit_legend_resolution_uniqueness(&v_three, &kept_in_bin),
        Err(LayerGuardError::LegendResolutionMismatch { .. })
    ));
    assert_eq!(
        legend_group_survivor_count(u16::MAX, 0).binned_count,
        u16::MAX - 1
    );

    // Attachments: NotEquipment, NotController, MissingEquipCost, and host-order invariance.
    let timing = SorceryTimingContext::new(p1, Phase::PrecombatMain, true);
    let creature = HostSnapshot {
        object_id: ObjectId(50),
        controller: p1,
        kind: HostKind::Creature,
        legal_for_aura: true,
    };
    let pool = ManaPool::new();
    let aura = AttachmentState {
        object_id: ObjectId(51),
        kind: AttachmentKind::Aura,
        controller: p1,
        attached_to: None,
        equip_cost: None,
    };
    assert!(matches!(
        validate_equip_activation(&aura, p1, &creature, timing, &pool),
        Err(MechanicError::NotEquipment {
            actual: AttachmentKind::Aura,
            ..
        })
    ));
    let eq_no_cost = AttachmentState {
        object_id: ObjectId(52),
        kind: AttachmentKind::Equipment,
        controller: p1,
        attached_to: None,
        equip_cost: None,
    };
    assert!(matches!(
        validate_equip_activation(&eq_no_cost, p2, &creature, timing, &pool),
        Err(MechanicError::NotController { .. })
    ));
    assert!(matches!(
        validate_equip_activation(&eq_no_cost, p1, &creature, timing, &pool),
        Err(MechanicError::MissingEquipCost { .. })
    ));

    // Unattached Equipment/Fortification remain on battlefield; unattached Aura goes to graveyard.
    let mut mixed = vec![
        aura,
        eq_no_cost,
        AttachmentState {
            object_id: ObjectId(53),
            kind: AttachmentKind::Fortification,
            controller: p1,
            attached_to: Some(ObjectId(50)),
            equip_cost: None,
        },
    ];
    let detached = detach_on_host_departure(&mut mixed, ObjectId(50));
    assert_eq!(detached, vec![ObjectId(53)]);
    let sbas = check_attachment_sba(&mixed, &[creature]);
    assert_eq!(sbas.len(), 1);
    assert!(matches!(
        sbas.first(),
        Some(AttachmentSbaAction::PutAuraIntoGraveyard {
            object_id: ObjectId(51),
            ..
        })
    ));

    // DFC pure flip normalization for arbitrary start_face and u8::MAX flip count.
    assert_eq!(apply_dfc_flips_pure(7, 5, u8::MAX), (7, 0));
    assert_eq!(apply_dfc_flips_pure(7, 4, u8::MAX), (7, 1));
    let mdfc = DoubleFacedCardState {
        object_id: ObjectId(90),
        kind: DfcKind::ModalDfc,
        active_face: FaceKind::Front,
        front_def_id: CardDefId::new("f"),
        back_def_id: CardDefId::new("b"),
    };
    assert_eq!(mdfc.active_def_id().as_str(), "f");

    // CR 613 clamping, validation, and permutation-invariant total order.
    assert_eq!(Cr613Layer::from_u8(0), None);
    assert_eq!(Cr613Layer::from_u8(8), None);
    assert_eq!(Cr613Layer::clamped_from_u8(0), Cr613Layer::Copy);
    assert_eq!(
        Cr613Layer::clamped_from_u8(u8::MAX),
        Cr613Layer::PowerToughness
    );
    assert_eq!(normalize_cr613_sublayer(Cr613Layer::Copy, 9), 0);
    assert_eq!(normalize_cr613_sublayer(Cr613Layer::PowerToughness, 9), 4);
    assert!(matches!(
        validate_cr613_layer_and_sublayer(0, 0),
        Err(LayerGuardError::InvalidCr613Layer { layer: 0 })
    ));
    assert!(matches!(
        validate_cr613_layer_and_sublayer(3, 1),
        Err(LayerGuardError::InvalidCr613Sublayer {
            layer: 3,
            sublayer: 1
        })
    ));

    let s_a = Cr613LayerStamp {
        layer: Cr613Layer::PowerToughness,
        sublayer: 9,
        dependency_depth: 1,
        timestamp: 2,
    };
    let s_b = Cr613LayerStamp {
        layer: Cr613Layer::PowerToughness,
        sublayer: 4,
        dependency_depth: 0,
        timestamp: 99,
    };
    let s_c = Cr613LayerStamp {
        layer: Cr613Layer::PowerToughness,
        sublayer: 4,
        dependency_depth: 0,
        timestamp: 10,
    };
    let s_d = Cr613LayerStamp {
        layer: Cr613Layer::Copy,
        sublayer: 3,
        dependency_depth: 5,
        timestamp: 1,
    };
    let mut order_1 = vec![s_a, s_b, s_c, s_d];
    let mut order_2 = vec![s_c, s_d, s_a, s_b];
    sort_cr613_stamps(&mut order_1);
    sort_cr613_stamps(&mut order_2);
    assert_eq!(order_1, order_2);
    assert!(verify_cr613_monotonic(&order_1));
    assert_eq!(order_1[0], s_d);
    assert_eq!(order_1[1], s_c);
    assert_eq!(order_1[2], s_b);
    assert_eq!(order_1[3], s_a);
}

#[test]
fn alt_costs_error_paths_atomicity_and_suite_determinism() {
    let p1 = PlayerId(1);
    let one_generic = ManaCost::new(vec![ManaSymbol::Generic(1)]);
    let wrong_kind = AltCostKind::Flashback(one_generic.clone());
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colorless, 3);

    // Mismatched AltCostKind variants fail closed without mutating pool.
    assert!(matches!(
        pay_kicker_cost(ObjectId(1), &one_generic, &wrong_kind, &pool),
        Err(MechanicError::InvalidAltCostKind { .. })
    ));
    let kicker = AltCostKind::Kicker(one_generic.clone());
    assert!(matches!(
        cast_with_flashback(ObjectId(2), ZoneKind::Graveyard, &kicker, &pool),
        Err(MechanicError::InvalidAltCostKind { .. })
    ));
    assert!(matches!(
        cast_with_escape(
            ObjectId(3),
            ZoneKind::Graveyard,
            &kicker,
            &[],
            CastDestination::Battlefield,
            &pool
        ),
        Err(MechanicError::InvalidAltCostKind { .. })
    ));
    assert!(matches!(
        foretell_from_hand(ObjectId(4), p1, ZoneKind::Hand, 1, &kicker, &pool),
        Err(MechanicError::InvalidAltCostKind { .. })
    ));
    assert_eq!(pool.total(), 3);

    // Escape with exile_count == 0 succeeds even with empty graveyard and ignores self duplicates.
    let escape_zero = AltCostKind::Escape {
        cost: one_generic.clone(),
        exile_count: 0,
    };
    let esc_out = cast_with_escape(
        ObjectId(5),
        ZoneKind::Graveyard,
        &escape_zero,
        &[ObjectId(5), ObjectId(5)],
        CastDestination::Battlefield,
        &pool,
    )
    .expect("zero-exile escape succeeds");
    assert!(esc_out.exiled_graveyard_cards.is_empty());
    assert_eq!(esc_out.remaining_mana.total(), 2);

    // Duplicate non-self graveyard ObjectIds must not satisfy Escape twice.
    let escape_two = AltCostKind::Escape {
        cost: one_generic.clone(),
        exile_count: 2,
    };
    assert_eq!(
        cast_with_escape(
            ObjectId(5),
            ZoneKind::Graveyard,
            &escape_two,
            &[ObjectId(10), ObjectId(10), ObjectId(5)],
            CastDestination::Battlefield,
            &pool,
        ),
        Err(MechanicError::InsufficientGraveyardCards {
            required: 2,
            available: 1,
        })
    );
    assert_eq!(pool.total(), 3);

    // When enough unique non-self cards exist, duplicates collapse while keeping first-seen order.
    let esc_dedup = cast_with_escape(
        ObjectId(5),
        ZoneKind::Graveyard,
        &escape_two,
        &[ObjectId(10), ObjectId(10), ObjectId(5), ObjectId(11)],
        CastDestination::Battlefield,
        &pool,
    )
    .expect("deduplicated escape succeeds with two distinct cards");
    assert_eq!(
        esc_dedup.exiled_graveyard_cards,
        vec![ObjectId(10), ObjectId(11)]
    );
    assert_eq!(esc_dedup.remaining_mana.total(), 2);

    // Wrong zones rejected for Escape, Foretell, and Adventure.
    assert!(matches!(
        cast_with_escape(
            ObjectId(5),
            ZoneKind::Hand,
            &escape_zero,
            &[],
            CastDestination::Battlefield,
            &pool
        ),
        Err(MechanicError::InvalidZoneForAltCast {
            expected: ZoneKind::Graveyard,
            actual: ZoneKind::Hand,
            ..
        })
    ));
    let foretell = AltCostKind::Foretell {
        foretell_cost: one_generic.clone(),
        cast_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::Blue)]),
    };
    assert!(matches!(
        foretell_from_hand(ObjectId(6), p1, ZoneKind::Exile, 2, &foretell, &pool),
        Err(MechanicError::InvalidZoneForAltCast {
            expected: ZoneKind::Hand,
            actual: ZoneKind::Exile,
            ..
        })
    ));
    let (ft_state, ft_rem) =
        foretell_from_hand(ObjectId(6), p1, ZoneKind::Hand, 5, &foretell, &pool)
            .expect("foretell on turn 5");
    assert!(ft_state.face_down);
    assert_eq!(ft_rem.total(), 2);
    // Earlier turn (< foretold_turn) is also blocked.
    assert_eq!(
        cast_foretold(&ft_state, 4, CastDestination::Graveyard, &ft_rem),
        Err(MechanicError::ForetellSameTurnBlocked {
            object_id: ObjectId(6),
            foretold_turn: 5,
            current_turn: 4,
        })
    );

    // Adventure payment failures do not flip on_adventure.
    let mut adv = AdventureCardState {
        object_id: ObjectId(7),
        controller: p1,
        on_adventure: false,
        adventure_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::White)]),
        creature_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::Green)]),
    };
    assert!(matches!(
        cast_adventure_half(&mut adv, ZoneKind::Graveyard, &pool),
        Err(MechanicError::InvalidZoneForAltCast { .. })
    ));
    assert!(matches!(
        cast_adventure_half(&mut adv, ZoneKind::Hand, &ManaPool::new()),
        Err(MechanicError::ManaPaymentFailed { .. })
    ));
    assert!(!adv.on_adventure);

    let mut white_pool = ManaPool::new();
    white_pool.add(ManaUnit::Colored(Color::White), 1);
    let _ = cast_adventure_half(&mut adv, ZoneKind::Hand, &white_pool).expect("spell half ok");
    assert!(adv.on_adventure);
    assert!(matches!(
        cast_creature_from_adventure(&mut adv, &ManaPool::new()),
        Err(MechanicError::ManaPaymentFailed { .. })
    ));
    assert!(adv.on_adventure);

    // Parity suite is deterministic across invocations and serde round-trips MechanicError.
    let r1 = run_mechanics_parity_suite();
    let r2 = run_mechanics_parity_suite();
    assert_eq!(r1, r2);
    assert!(r1.all_passed);
    let err = MechanicError::ForetellSameTurnBlocked {
        object_id: ObjectId(6),
        foretold_turn: 5,
        current_turn: 4,
    };
    let encoded = serde_json::to_string(&err).expect("serialize MechanicError");
    let decoded: MechanicError = serde_json::from_str(&encoded).expect("deserialize MechanicError");
    assert_eq!(decoded, err);
}
