//! CR-cited verification tests for extended MTG mechanics.

use ef_mtg_mechanics::{
    AdventureCardState, AltCostKind, AttachmentKind, AttachmentSbaAction, AttachmentState,
    BattleSbaAction, BattleState, CastDestination, DfcKind, DoubleFacedCardState, FaceKind,
    HostKind, HostSnapshot, LegendaryPermanent, LoyaltyAbility, MechanicError,
    PlaneswalkerSbaAction, PlaneswalkerState, RULE_AURA_SBA, RULE_BATTLE_DEFEAT,
    RULE_EQUIPMENT_SBA, RULE_FORTIFICATION_SBA, RULE_LEGEND_RULE, RULE_PLANESWALKER_ZERO_LOYALTY,
    RULE_SAGA_SACRIFICE, SagaChapter, SagaSbaAction, SagaState, SorceryTimingContext,
    activate_loyalty_ability, advance_saga_lore, advance_saga_on_etb,
    advance_saga_on_precombat_main, apply_damage_to_planeswalker, cast_adventure_half,
    cast_creature_from_adventure, cast_foretold, cast_with_escape, cast_with_flashback,
    check_attachment_sba, check_battle_sba, check_planeswalker_sba, check_saga_sba,
    deal_damage_to_battle, detach_on_host_departure, detect_legend_rule_violations,
    firefly_sam_transforming_dfc, flashback_leave_stack_destination, foretell_from_hand,
    mark_saga_stack_clear, pay_kicker_cost, reset_loyalty_activation, resolve_legend_rule_choice,
    run_mechanics_parity_suite, select_mdfc_cast_face, transform_dfc, validate_equip_activation,
};
use ef_mtg_rules::{
    CardDefId, Color, CombatStep, ManaCost, ManaPool, ManaSymbol, ManaUnit, ObjectId, Phase,
    PlayerId, ZoneKind,
};

fn sample_planeswalker(controller: PlayerId, loyalty: u32) -> PlaneswalkerState {
    PlaneswalkerState {
        object_id: ObjectId(10),
        controller,
        loyalty,
        activated_this_turn: false,
        abilities: vec![
            LoyaltyAbility {
                ability_index: 0,
                delta: 1,
                effect_label: "Draw a card, then discard a card".to_owned(),
            },
            LoyaltyAbility {
                ability_index: 1,
                delta: 0,
                effect_label: "Create a 1/1 token".to_owned(),
            },
            LoyaltyAbility {
                ability_index: 2,
                delta: -4,
                effect_label: "Destroy target creature".to_owned(),
            },
        ],
    }
}

fn sample_saga(controller: PlayerId) -> SagaState {
    SagaState {
        object_id: ObjectId(20),
        controller,
        lore_counters: 0,
        chapters: vec![
            SagaChapter {
                chapter: 1,
                effect_label: "Search library for basic land".to_owned(),
            },
            SagaChapter {
                chapter: 2,
                effect_label: "Put +1/+1 counters on creatures".to_owned(),
            },
            SagaChapter {
                chapter: 3,
                effect_label: "Deal 3 damage to each opponent".to_owned(),
            },
        ],
        source_on_stack: false,
    }
}

#[test]
fn cr_606_6_planeswalker_rejects_negative_loyalty_cost_when_insufficient() {
    let p1 = PlayerId(1);
    let mut pw = sample_planeswalker(p1, 3);
    let timing = SorceryTimingContext::new(p1, Phase::PrecombatMain, true);

    let err = activate_loyalty_ability(&mut pw, p1, 2, timing)
        .expect_err("cannot pay -4 with only 3 loyalty");
    assert_eq!(
        err,
        MechanicError::InsufficientLoyalty {
            object_id: ObjectId(10),
            required: 4,
            available: 3,
        }
    );
    assert_eq!(pw.loyalty, 3);
    assert!(!pw.activated_this_turn);
}

#[test]
fn cr_306_5d_planeswalker_enforces_sorcery_speed_and_once_per_turn() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut pw = sample_planeswalker(p1, 3);

    // Non-empty stack fails.
    let err_stack = activate_loyalty_ability(
        &mut pw,
        p1,
        0,
        SorceryTimingContext::new(p1, Phase::PrecombatMain, false),
    )
    .expect_err("stack must be empty");
    assert!(matches!(err_stack, MechanicError::NotSorcerySpeed { .. }));

    // Opponent turn fails.
    let err_turn = activate_loyalty_ability(
        &mut pw,
        p1,
        0,
        SorceryTimingContext::new(p2, Phase::PrecombatMain, true),
    )
    .expect_err("must be active player");
    assert!(matches!(err_turn, MechanicError::NotSorcerySpeed { .. }));

    // Combat phase fails.
    let err_phase = activate_loyalty_ability(
        &mut pw,
        p1,
        0,
        SorceryTimingContext::new(p1, Phase::Combat(CombatStep::DeclareAttackers), true),
    )
    .expect_err("must be main phase");
    assert!(matches!(err_phase, MechanicError::NotSorcerySpeed { .. }));

    // Valid activation succeeds and locks out second activation on the same turn.
    let ok = activate_loyalty_ability(
        &mut pw,
        p1,
        0,
        SorceryTimingContext::new(p1, Phase::PostcombatMain, true),
    )
    .expect("valid +1 loyalty activation");
    assert_eq!(ok.previous_loyalty, 3);
    assert_eq!(ok.new_loyalty, 4);

    let err_second = activate_loyalty_ability(
        &mut pw,
        p1,
        1,
        SorceryTimingContext::new(p1, Phase::PostcombatMain, true),
    )
    .expect_err("once per turn");
    assert_eq!(
        err_second,
        MechanicError::LoyaltyAlreadyActivated {
            object_id: ObjectId(10),
        }
    );

    // Next turn unlocks activation and allows -4 bringing loyalty to 0.
    reset_loyalty_activation(&mut pw);
    let ult = activate_loyalty_ability(
        &mut pw,
        p1,
        2,
        SorceryTimingContext::new(p1, Phase::PrecombatMain, true),
    )
    .expect("ultimate succeeds with 4 loyalty");
    assert_eq!(ult.new_loyalty, 0);
}

#[test]
fn cr_704_5i_planeswalker_damage_and_zero_loyalty_sba() {
    let p1 = PlayerId(1);
    let mut pw = sample_planeswalker(p1, 5);

    assert_eq!(apply_damage_to_planeswalker(&mut pw, 2), 3);
    assert!(check_planeswalker_sba(&[pw.clone()]).is_empty());

    assert_eq!(apply_damage_to_planeswalker(&mut pw, 10), 0);
    let sbas = check_planeswalker_sba(&[pw]);
    assert_eq!(
        sbas,
        vec![PlaneswalkerSbaAction::PutIntoGraveyard {
            object_id: ObjectId(10),
            controller: p1,
            rule: RULE_PLANESWALKER_ZERO_LOYALTY.to_owned(),
        }]
    );
}

#[test]
fn cr_714_saga_etb_precombat_main_and_multi_chapter_order() {
    let p1 = PlayerId(1);
    let mut saga = sample_saga(p1);

    let ch1 = advance_saga_on_etb(&mut saga);
    assert_eq!(ch1.len(), 1);
    assert_eq!(ch1[0].chapter, 1);
    assert_eq!(saga.lore_counters, 1);
    assert!(saga.source_on_stack);

    // Non-precombat main phase must not add lore counters.
    assert!(advance_saga_on_precombat_main(&mut saga, Phase::PostcombatMain).is_empty());
    assert_eq!(saga.lore_counters, 1);

    // Adding 2 counters at once triggers chapters 2 and 3 in ascending order (CR 714.2b).
    let ch23 = advance_saga_lore(&mut saga, 2);
    let nums: Vec<u32> = ch23.iter().map(|t| t.chapter).collect();
    assert_eq!(nums, vec![2, 3]);
    assert_eq!(saga.lore_counters, 3);
}

#[test]
fn cr_704_5s_saga_not_sacrificed_while_chapter_trigger_is_on_stack() {
    let p1 = PlayerId(1);
    let mut saga = sample_saga(p1);

    let _ = advance_saga_on_etb(&mut saga);
    mark_saga_stack_clear(&mut saga);
    let _ = advance_saga_on_precombat_main(&mut saga, Phase::PrecombatMain);
    mark_saga_stack_clear(&mut saga);
    let final_ch = advance_saga_on_precombat_main(&mut saga, Phase::PrecombatMain);
    assert_eq!(final_ch[0].chapter, 3);

    // Still on stack -> must NOT be sacrificed yet!
    assert!(saga.source_on_stack);
    assert!(check_saga_sba(&[saga.clone()]).is_empty());

    // Once chapter trigger resolves/leaves stack -> sacrificed by CR 704.5s.
    mark_saga_stack_clear(&mut saga);
    let sbas = check_saga_sba(&[saga]);
    assert_eq!(
        sbas,
        vec![SagaSbaAction::Sacrifice {
            object_id: ObjectId(20),
            controller: p1,
            max_chapter: 3,
            rule: RULE_SAGA_SACRIFICE.to_owned(),
        }]
    );
}

#[test]
fn cr_704_5v_battle_damage_and_defeat_cast_transformed_sba() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut battle = BattleState {
        object_id: ObjectId(30),
        owner: p1,
        controller: p1,
        protector: p2,
        defense: 4,
        transformed_back_face: CardDefId::new("battle_transformed_back"),
    };

    assert_eq!(deal_damage_to_battle(&mut battle, 3), 1);
    assert!(check_battle_sba(&[battle.clone()]).is_empty());

    assert_eq!(deal_damage_to_battle(&mut battle, 5), 0);
    let sbas = check_battle_sba(&[battle]);
    assert_eq!(
        sbas,
        vec![BattleSbaAction::DefeatAndCastTransformed {
            object_id: ObjectId(30),
            owner: p1,
            controller: p1,
            protector: p2,
            transformed_back_face: CardDefId::new("battle_transformed_back"),
            rule: RULE_BATTLE_DEFEAT.to_owned(),
        }]
    );
}

#[test]
fn cr_712_14_firefly_sam_transforming_dfc_toggles_cleanly() {
    let mut card = firefly_sam_transforming_dfc(ObjectId(40));
    assert_eq!(card.active_face, FaceKind::Front);
    assert_eq!(card.active_def_id().as_str(), "hsr_firefly_glamoth_cavalry");

    // Cannot use modal face selector on a transforming DFC.
    assert_eq!(
        select_mdfc_cast_face(&mut card, FaceKind::Back),
        Err(MechanicError::NotModalDfc {
            object_id: ObjectId(40),
        })
    );

    let back = transform_dfc(&mut card).expect("transforms to SAM");
    assert_eq!(card.active_face, FaceKind::Back);
    assert_eq!(back.as_str(), "hsr_sam_complete_combustion");

    let front = transform_dfc(&mut card).expect("transforms back to Firefly");
    assert_eq!(card.active_face, FaceKind::Front);
    assert_eq!(front.as_str(), "hsr_firefly_glamoth_cavalry");
}

#[test]
fn cr_712_14a_mdfc_allows_face_selection_and_rejects_transform() {
    let mut mdfc = DoubleFacedCardState {
        object_id: ObjectId(41),
        kind: DfcKind::ModalDfc,
        active_face: FaceKind::Front,
        front_def_id: CardDefId::new("bolt_front"),
        back_def_id: CardDefId::new("land_back"),
    };

    let selected = select_mdfc_cast_face(&mut mdfc, FaceKind::Back).expect("may cast back face");
    assert_eq!(selected.as_str(), "land_back");
    assert_eq!(mdfc.active_face, FaceKind::Back);

    let err = transform_dfc(&mut mdfc).expect_err("MDFC can never transform");
    assert_eq!(
        err,
        MechanicError::CannotTransformModalDfc {
            object_id: ObjectId(41),
        }
    );
    assert_eq!(mdfc.active_face, FaceKind::Back);
}

#[test]
fn cr_702_6a_equip_validation_enforces_timing_mana_type_and_controller() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let timing = SorceryTimingContext::new(p1, Phase::PrecombatMain, true);
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colorless, 3);

    let sword = AttachmentState {
        object_id: ObjectId(50),
        kind: AttachmentKind::Equipment,
        controller: p1,
        attached_to: None,
        equip_cost: Some(ManaCost::new(vec![ManaSymbol::Generic(2)])),
    };
    let own_creature = HostSnapshot {
        object_id: ObjectId(51),
        controller: p1,
        kind: HostKind::Creature,
        legal_for_aura: true,
    };
    let opp_creature = HostSnapshot {
        object_id: ObjectId(52),
        controller: p2,
        kind: HostKind::Creature,
        legal_for_aura: true,
    };
    let own_land = HostSnapshot {
        object_id: ObjectId(53),
        controller: p1,
        kind: HostKind::Land,
        legal_for_aura: true,
    };

    // Legal equip succeeds and drains exactly {2}.
    let remaining =
        validate_equip_activation(&sword, p1, &own_creature, timing, &pool).expect("legal equip");
    assert_eq!(remaining.total(), 1);

    // Opponent creature rejected.
    assert!(matches!(
        validate_equip_activation(&sword, p1, &opp_creature, timing, &pool),
        Err(MechanicError::InvalidEquipTarget { .. })
    ));

    // Non-creature land rejected.
    assert!(matches!(
        validate_equip_activation(&sword, p1, &own_land, timing, &pool),
        Err(MechanicError::InvalidEquipTarget { .. })
    ));

    // Instant-speed timing rejected.
    assert!(matches!(
        validate_equip_activation(
            &sword,
            p1,
            &own_creature,
            SorceryTimingContext::new(p1, Phase::Ending(ef_mtg_rules::EndingStep::End), true),
            &pool,
        ),
        Err(MechanicError::NotSorcerySpeed { .. })
    ));

    // Insufficient mana rejected.
    assert!(matches!(
        validate_equip_activation(&sword, p1, &own_creature, timing, &ManaPool::new()),
        Err(MechanicError::ManaPaymentFailed { .. })
    ));
}

#[test]
fn cr_704_5m_5n_5p_aura_goes_to_graveyard_while_equipment_and_fortification_stay() {
    let p1 = PlayerId(1);
    let creature_id = ObjectId(60);
    let land_id = ObjectId(61);

    let mut attachments = vec![
        AttachmentState {
            object_id: ObjectId(62),
            kind: AttachmentKind::Aura,
            controller: p1,
            attached_to: Some(creature_id),
            equip_cost: None,
        },
        AttachmentState {
            object_id: ObjectId(63),
            kind: AttachmentKind::Equipment,
            controller: p1,
            attached_to: Some(creature_id),
            equip_cost: Some(ManaCost::new(vec![ManaSymbol::Generic(2)])),
        },
        AttachmentState {
            object_id: ObjectId(64),
            kind: AttachmentKind::Fortification,
            controller: p1,
            attached_to: Some(land_id),
            equip_cost: None,
        },
    ];

    // Departing creature detaches Aura and Equipment, leaving Fortification untouched.
    let detached = detach_on_host_departure(&mut attachments, creature_id);
    assert_eq!(detached, vec![ObjectId(62), ObjectId(63)]);
    assert_eq!(attachments[2].attached_to, Some(land_id));

    let hosts = vec![HostSnapshot {
        object_id: land_id,
        controller: p1,
        kind: HostKind::Land,
        legal_for_aura: false,
    }];
    let sbas = check_attachment_sba(&attachments, &hosts);
    assert_eq!(
        sbas,
        vec![AttachmentSbaAction::PutAuraIntoGraveyard {
            object_id: ObjectId(62),
            controller: p1,
            rule: RULE_AURA_SBA.to_owned(),
        }]
    );

    // If Equipment is attached to a non-creature and Fortification to a non-land, they unattach.
    let bad_attachments = vec![
        AttachmentState {
            object_id: ObjectId(65),
            kind: AttachmentKind::Equipment,
            controller: p1,
            attached_to: Some(land_id),
            equip_cost: Some(ManaCost::new(vec![ManaSymbol::Generic(1)])),
        },
        AttachmentState {
            object_id: ObjectId(66),
            kind: AttachmentKind::Fortification,
            controller: p1,
            attached_to: Some(creature_id),
            equip_cost: None,
        },
    ];
    let mixed_hosts = vec![
        HostSnapshot {
            object_id: land_id,
            controller: p1,
            kind: HostKind::Land,
            legal_for_aura: false,
        },
        HostSnapshot {
            object_id: creature_id,
            controller: p1,
            kind: HostKind::Creature,
            legal_for_aura: true,
        },
    ];
    let unattach_sbas = check_attachment_sba(&bad_attachments, &mixed_hosts);
    assert_eq!(
        unattach_sbas,
        vec![
            AttachmentSbaAction::UnattachEquipment {
                object_id: ObjectId(65),
                previous_host: land_id,
                rule: RULE_EQUIPMENT_SBA.to_owned(),
            },
            AttachmentSbaAction::UnattachFortification {
                object_id: ObjectId(66),
                previous_host: creature_id,
                rule: RULE_FORTIFICATION_SBA.to_owned(),
            },
        ]
    );
}

#[test]
fn cr_704_5j_legend_rule_groups_per_controller_and_is_multiplayer_independent() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let perms = vec![
        LegendaryPermanent {
            object_id: ObjectId(70),
            controller: p1,
            owner: p1,
            name: "Welt Yang".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(71),
            controller: p1,
            owner: p1,
            name: "Welt Yang".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(72),
            controller: p1,
            owner: p1,
            name: "Welt Yang".to_owned(),
        },
        // Same name controlled by opponent -> completely legal!
        LegendaryPermanent {
            object_id: ObjectId(73),
            controller: p2,
            owner: p2,
            name: "Welt Yang".to_owned(),
        },
        // Different legend controlled by p1 -> completely legal!
        LegendaryPermanent {
            object_id: ObjectId(74),
            controller: p1,
            owner: p1,
            name: "Himeko".to_owned(),
        },
    ];

    let violations = detect_legend_rule_violations(&perms);
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].controller, p1);
    assert_eq!(
        violations[0].permanents,
        vec![ObjectId(70), ObjectId(71), ObjectId(72)]
    );

    // Keeping an ID not in the violation fails.
    assert!(matches!(
        resolve_legend_rule_choice(&violations[0], ObjectId(73)),
        Err(MechanicError::InvalidLegendRuleKeep { .. })
    ));

    // Choosing copy #71 bins #70 and #72.
    let resolution =
        resolve_legend_rule_choice(&violations[0], ObjectId(71)).expect("valid legend choice");
    assert_eq!(resolution.kept, ObjectId(71));
    assert_eq!(
        resolution.put_into_graveyard,
        vec![ObjectId(70), ObjectId(72)]
    );
    assert_eq!(resolution.rule, RULE_LEGEND_RULE);
}

#[test]
fn cr_702_33_kicker_pays_combined_base_and_kicker_cost() {
    let base = ManaCost::new(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Green),
    ]);
    let kicker = AltCostKind::Kicker(ManaCost::new(vec![
        ManaSymbol::Generic(2),
        ManaSymbol::Colored(Color::Green),
    ]));
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Green), 2);
    pool.add(ManaUnit::Colorless, 4);

    let remaining = pay_kicker_cost(ObjectId(80), &base, &kicker, &pool).expect("kicked cost paid");
    assert_eq!(remaining.total(), 1);
    assert_eq!(remaining.green, 0);
    assert_eq!(remaining.colorless, 1);
}

#[test]
fn cr_702_34_flashback_casts_from_graveyard_and_exiles_on_leave_stack() {
    let flashback = AltCostKind::Flashback(ManaCost::new(vec![
        ManaSymbol::Generic(2),
        ManaSymbol::Colored(Color::Blue),
    ]));
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Blue), 1);
    pool.add(ManaUnit::Colorless, 2);

    assert!(matches!(
        cast_with_flashback(ObjectId(81), ZoneKind::Hand, &flashback, &pool),
        Err(MechanicError::InvalidZoneForAltCast {
            expected: ZoneKind::Graveyard,
            actual: ZoneKind::Hand,
            ..
        })
    ));

    let outcome = cast_with_flashback(ObjectId(81), ZoneKind::Graveyard, &flashback, &pool)
        .expect("flashback cast");
    assert_eq!(outcome.source_zone, ZoneKind::Graveyard);
    assert_eq!(outcome.destination, CastDestination::Exile);
    assert_eq!(flashback_leave_stack_destination(), CastDestination::Exile);
    assert!(outcome.remaining_mana.is_empty());
}

#[test]
fn cr_702_138_escape_exiles_other_graveyard_cards_and_rejects_shortfall() {
    let escape_id = ObjectId(82);
    let escape = AltCostKind::Escape {
        cost: ManaCost::new(vec![
            ManaSymbol::Colored(Color::Red),
            ManaSymbol::Colored(Color::Green),
        ]),
        exile_count: 3,
    };
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Red), 1);
    pool.add(ManaUnit::Colored(Color::Green), 1);

    // Self does not count toward the 3 other cards to exile.
    let short_gy = vec![escape_id, ObjectId(91), ObjectId(92)];
    let err = cast_with_escape(
        escape_id,
        ZoneKind::Graveyard,
        &escape,
        &short_gy,
        CastDestination::Battlefield,
        &pool,
    )
    .expect_err("only 2 other cards available");
    assert_eq!(
        err,
        MechanicError::InsufficientGraveyardCards {
            required: 3,
            available: 2,
        }
    );

    let full_gy = vec![
        escape_id,
        ObjectId(91),
        ObjectId(92),
        ObjectId(93),
        ObjectId(94),
    ];
    let outcome = cast_with_escape(
        escape_id,
        ZoneKind::Graveyard,
        &escape,
        &full_gy,
        CastDestination::Battlefield,
        &pool,
    )
    .expect("escape cast succeeds");
    assert_eq!(outcome.destination, CastDestination::Battlefield);
    assert_eq!(
        outcome.exiled_graveyard_cards,
        vec![ObjectId(91), ObjectId(92), ObjectId(93)]
    );
    assert!(outcome.remaining_mana.is_empty());
}

#[test]
fn cr_702_143_foretell_blocks_same_turn_and_allows_later_turn_cast() {
    let p1 = PlayerId(1);
    let foretell = AltCostKind::Foretell {
        foretell_cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
        cast_cost: ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::White),
        ]),
    };
    let mut hand_pool = ManaPool::new();
    hand_pool.add(ManaUnit::Colorless, 2);

    let (foretold, rem) =
        foretell_from_hand(ObjectId(83), p1, ZoneKind::Hand, 2, &foretell, &hand_pool)
            .expect("foretold from hand");
    assert!(foretold.face_down);
    assert_eq!(foretold.foretold_turn, 2);
    assert!(rem.is_empty());

    let mut cast_pool = ManaPool::new();
    cast_pool.add(ManaUnit::Colorless, 1);
    cast_pool.add(ManaUnit::Colored(Color::White), 1);

    // Same turn blocked (CR 702.143a).
    let same_turn_err = cast_foretold(&foretold, 2, CastDestination::Graveyard, &cast_pool)
        .expect_err("cannot cast on same turn it was foretold");
    assert_eq!(
        same_turn_err,
        MechanicError::ForetellSameTurnBlocked {
            object_id: ObjectId(83),
            foretold_turn: 2,
            current_turn: 2,
        }
    );

    // Turn 3 allowed.
    let outcome = cast_foretold(&foretold, 3, CastDestination::Graveyard, &cast_pool)
        .expect("cast on later turn succeeds");
    assert_eq!(outcome.source_zone, ZoneKind::Exile);
    assert!(outcome.remaining_mana.is_empty());
}

#[test]
fn cr_715_adventure_exiles_on_spell_half_and_casts_creature_from_exile() {
    let p1 = PlayerId(1);
    let mut adv = AdventureCardState {
        object_id: ObjectId(84),
        controller: p1,
        on_adventure: false,
        adventure_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::White)]),
        creature_cost: ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::White),
        ]),
    };

    // Cannot cast creature from adventure before going on adventure.
    assert_eq!(
        cast_creature_from_adventure(&mut adv, &ManaPool::new()),
        Err(MechanicError::NotOnAdventure {
            object_id: ObjectId(84),
        })
    );

    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::White), 2);
    pool.add(ManaUnit::Colorless, 1);

    let spell_out =
        cast_adventure_half(&mut adv, ZoneKind::Hand, &pool).expect("adventure half cast");
    assert_eq!(spell_out.source_zone, ZoneKind::Hand);
    assert_eq!(spell_out.destination, CastDestination::Exile);
    assert!(adv.on_adventure);

    // Cannot go on a second adventure while already on adventure.
    assert_eq!(
        cast_adventure_half(&mut adv, ZoneKind::Hand, &spell_out.remaining_mana),
        Err(MechanicError::AlreadyOnAdventure {
            object_id: ObjectId(84),
        })
    );

    let creature_out = cast_creature_from_adventure(&mut adv, &spell_out.remaining_mana)
        .expect("creature cast from exile");
    assert_eq!(creature_out.source_zone, ZoneKind::Exile);
    assert_eq!(creature_out.destination, CastDestination::Battlefield);
    assert!(!adv.on_adventure);
    assert!(creature_out.remaining_mana.is_empty());
}

#[test]
fn mechanics_parity_suite_and_serde_roundtrip_pass() {
    let report = run_mechanics_parity_suite();
    assert_eq!(report.total, 7);
    assert_eq!(report.passed, 7);
    assert!(report.all_passed);

    let json = serde_json::to_string(&report).expect("serialize report");
    let decoded: ef_mtg_mechanics::MechanicsSuiteReport =
        serde_json::from_str(&json).expect("deserialize report");
    assert_eq!(decoded, report);
}
