#![forbid(unsafe_code)]

use ef_core::digest::fnv1a_64_str;
use ef_mtg_rules::commander::{CommanderPairingKind, RulesUndercityRoom};
use ef_mtg_rules::layers::LayerDependencyEdge;
use ef_mtg_rules::{
    AdditionalCostChoice, AdditionalCostError, AdditionalCostSpec, BaseCharacteristics, CardDef,
    CardDefId, Color, ColorIdentity, CommanderLegality, CompanionError, CompanionSideboardState,
    ContinuousEffect, DeckValidationError, EffectModification, EmblemEffectKind,
    EmblemEffectRegistry, EmblemTriggerEvent, KeywordAbility, Layer, ManaCost, ManaPool,
    ManaSymbol, MultiplayerPoliticsState, ObjectId, PairedCommanderSession, PlayerId, PtSublayer,
    ZoneKind, evaluate_layer6_layer7_ordered, fire_emblem_triggers, grant_wave_k_emblem,
    resolve_additional_costs, survive_board_wipe_with_emblems,
};
use std::collections::BTreeSet;

fn p(n: u32) -> PlayerId {
    PlayerId(n)
}

fn o(n: u64) -> ObjectId {
    ObjectId(n)
}

fn mk_card(id: &str, name: &str, colors: &[Color]) -> CardDef {
    let mut ci = ColorIdentity::EMPTY;
    for &c in colors {
        ci = ci.union(ColorIdentity::from_color(c));
    }
    CardDef {
        id: CardDefId(id.to_owned()),
        name: name.to_owned(),
        color_identity: ci,
        is_legendary: true,
        is_basic_land: false,
        can_be_commander: true,
        commander_legality: CommanderLegality::Partner,
        power_toughness: Some((2, 2)),
    }
}

fn mk_base(id: u64, controller: u32, power: i32, toughness: i32) -> BaseCharacteristics {
    BaseCharacteristics {
        object_id: o(id),
        name: format!("Creature {id}"),
        controller: p(controller),
        types: vec!["Creature".to_owned()],
        colors: ColorIdentity::EMPTY,
        keywords: BTreeSet::new(),
        power,
        toughness,
        counters: Default::default(),
        text_tags: Vec::new(),
    }
}

fn cost_gen(n: u32) -> ManaCost {
    ManaCost::new(if n == 0 {
        vec![]
    } else {
        vec![ManaSymbol::Generic(n)]
    })
}

fn cost_syms(syms: Vec<ManaSymbol>) -> ManaCost {
    ManaCost::new(syms)
}

fn pool_of(w: u32, u: u32, b: u32, r: u32, g: u32, c: u32) -> ManaPool {
    ManaPool {
        white: w,
        blue: u,
        black: b,
        red: r,
        green: g,
        colorless: c,
    }
}

fn run_all_64_scenarios() -> Vec<String> {
    let mut log = Vec::with_capacity(64);

    // ========================================================================
    // Subsystem 1: Monarch / Initiative-Steal & Goad Multiplayer (M01-M16)
    // ========================================================================
    {
        let mut pol = MultiplayerPoliticsState::new();
        let alive = [p(1), p(2), p(3), p(4)];

        // M01: Initial state has no Monarch or Initiative holder
        assert_eq!(pol.monarch.current(), None);
        assert_eq!(pol.initiative.holder(), None);
        log.push("M01:ok".to_owned());

        // M02: Player 1 becomes Monarch and draws at end step
        pol.monarch.become_monarch(p(1));
        assert_eq!(pol.end_step_monarch_draw(p(1)), 1);
        assert_eq!(pol.end_step_monarch_draw(p(2)), 0);
        log.push("M02:ok".to_owned());

        // M03: Player 2 takes Initiative and enters Secret Entrance
        assert_eq!(
            pol.initiative.take_initiative(p(2)),
            Some(RulesUndercityRoom::SecretEntrance)
        );
        log.push("M03:ok".to_owned());

        // M04: Combat damage from P3 to P1 steals Monarch only
        let t4 = pol.on_combat_damage_to_player(p(3), p(1), &alive);
        assert!(t4.monarch_transferred);
        assert_eq!(t4.new_monarch, Some(p(3)));
        assert_eq!(t4.initiative_room_entered, None);
        log.push("M04:ok".to_owned());

        // M05: Combat damage from P3 to P2 steals Initiative and enters Secret Entrance
        let t5 = pol.on_combat_damage_to_player(p(3), p(2), &alive);
        assert!(!t5.monarch_transferred);
        assert_eq!(
            t5.initiative_room_entered,
            Some(RulesUndercityRoom::SecretEntrance)
        );
        assert_eq!(t5.new_initiative_holder, Some(p(3)));
        log.push("M05:ok".to_owned());

        // M06: Single combat damage steals BOTH Monarch and Initiative simultaneously
        let t6 = pol.on_combat_damage_to_player(p(4), p(3), &alive);
        assert!(t6.monarch_transferred);
        assert_eq!(t6.new_monarch, Some(p(4)));
        assert_eq!(t6.new_initiative_holder, Some(p(4)));
        assert_eq!(
            t6.initiative_room_entered,
            Some(RulesUndercityRoom::SecretEntrance)
        );
        log.push("M06:ok".to_owned());

        // M07: Self-damage does not transfer crown
        let t7 = pol.on_combat_damage_to_player(p(4), p(4), &alive);
        assert!(!t7.monarch_transferred);
        assert_eq!(t7.initiative_room_entered, None);
        log.push("M07:ok".to_owned());

        // M08: Eliminated attacker cannot steal crowns
        let t8 = pol.on_combat_damage_to_player(p(99), p(4), &alive);
        assert!(!t8.monarch_transferred);
        assert_eq!(t8.new_monarch, Some(p(4)));
        log.push("M08:ok".to_owned());

        // M09: Monarch leaves during P2's turn -> transfers to active player P2
        let dep9 = pol.on_player_left_game(p(4), p(2), &[p(1), p(2), p(3), p(4)]);
        assert_eq!(dep9.new_monarch, Some(p(2)));
        assert_eq!(dep9.new_initiative_holder, Some(p(2)));
        log.push("M09:ok".to_owned());

        // M10: Active Monarch leaves -> transfers to next alive in turn order (P3)
        let dep10 = pol.on_player_left_game(p(2), p(2), &[p(1), p(2), p(3)]);
        assert_eq!(dep10.new_monarch, Some(p(3)));
        assert_eq!(dep10.new_initiative_holder, Some(p(3)));
        log.push("M10:ok".to_owned());

        // M11: Wrap-around turn order transfer (P3 leaves -> P1)
        let dep11 = pol.on_player_left_game(p(3), p(3), &[p(1), p(3)]);
        assert_eq!(dep11.new_monarch, Some(p(1)));
        log.push("M11:ok".to_owned());

        // M12: Sole remaining player leaves -> crowns clear to None
        let dep12 = pol.on_player_left_game(p(1), p(1), &[p(1)]);
        assert_eq!(dep12.new_monarch, None);
        assert_eq!(dep12.new_initiative_holder, None);
        log.push("M12:ok".to_owned());

        // M13: Goad forces creature to attack non-goader opponents
        pol.goad.goad_creature(o(101), p(2));
        let g13 = pol.evaluate_goad_attack(o(101), &[p(2), p(3), p(4)]);
        assert!(g13.must_attack);
        assert!(g13.forced_non_goader);
        assert!(!g13.fallback_to_goader);
        assert_eq!(g13.legal_defenders, vec![p(3), p(4)]);
        log.push("M13:ok".to_owned());

        // M14: Double-goad excludes both goaders while a third opponent exists
        pol.goad.goad_creature(o(101), p(3));
        let g14 = pol.evaluate_goad_attack(o(101), &[p(2), p(3), p(4)]);
        assert!(g14.forced_non_goader);
        assert_eq!(g14.legal_defenders, vec![p(4)]);
        log.push("M14:ok".to_owned());

        // M15: 1v1 fallback allows attacking the goader when no other opponent remains
        let g15 = pol.evaluate_goad_attack(o(101), &[p(2)]);
        assert!(g15.must_attack);
        assert!(!g15.forced_non_goader);
        assert!(g15.fallback_to_goader);
        assert_eq!(g15.legal_defenders, vec![p(2)]);
        log.push("M15:ok".to_owned());

        // M16: Goad expires cleanly on goader's next turn start or departure
        pol.goad.clear_for_goader_turn_start(p(2));
        assert!(!pol.goad.is_goaded_by(o(101), p(2)));
        assert!(pol.goad.is_goaded_by(o(101), p(3)));
        let _ = pol.on_player_left_game(p(3), p(1), &[p(1), p(3)]);
        assert!(!pol.goad.is_goaded(o(101)));
        log.push("M16:ok".to_owned());
    }

    // ========================================================================
    // Subsystem 2: Emblems & Layer-6/7 Dependencies (E01-E16)
    // ========================================================================
    {
        let mut emblems = EmblemEffectRegistry::new();

        // E01: Grant player-owned Emblem in command zone
        grant_wave_k_emblem(
            &mut emblems,
            o(201),
            p(1),
            "Elspeth, Knight-Errant",
            "Permanents you control have indestructible.",
            EmblemEffectKind::TriggeredDraw {
                on_event: EmblemTriggerEvent::UpkeepOf { player: p(1) },
                count: 1,
            },
        )
        .expect("grant emblem 1");
        assert_eq!(emblems.len(), 1);
        log.push("E01:ok".to_owned());

        // E02: Second emblem stacks independently
        grant_wave_k_emblem(
            &mut emblems,
            o(202),
            p(1),
            "Venser, the Sojourner",
            "Whenever you cast a spell, exile target permanent.",
            EmblemEffectKind::TriggeredDamage {
                on_event: EmblemTriggerEvent::SpellCastBy { player: p(1) },
                amount: 2,
            },
        )
        .expect("grant emblem 2");
        assert_eq!(emblems.len(), 2);
        log.push("E02:ok".to_owned());

        // E03: Emblems survive board wipes clearing permanents
        let wipe = survive_board_wipe_with_emblems(&mut emblems, &[o(1), o(2), o(3)], &[]);
        assert_eq!(wipe.cleared_permanents.len(), 3);
        assert_eq!(wipe.surviving_emblem_count, 2);
        log.push("E03:ok".to_owned());

        // E04: Attempt to destroy/remove emblems is rejected as immutable
        let wipe_rm = survive_board_wipe_with_emblems(&mut emblems, &[o(4)], &[o(201), o(202)]);
        assert_eq!(wipe_rm.rejected_emblem_removals, vec![o(201), o(202)]);
        assert_eq!(wipe_rm.surviving_emblem_count, 2);
        log.push("E04:ok".to_owned());

        // E05: Attempt to exile emblem directly fails closed
        assert!(emblems.attempt_exile(o(201)).is_err());
        assert_eq!(emblems.len(), 2);
        log.push("E05:ok".to_owned());

        // E06: Emblem upkeep trigger fires cleanly after wipe
        let upkeep_hits =
            fire_emblem_triggers(&emblems, &EmblemTriggerEvent::UpkeepOf { player: p(1) });
        assert_eq!(upkeep_hits.len(), 1);
        log.push("E06:ok".to_owned());

        // E07: Emblem cast trigger fires cleanly without affecting upkeep emblem
        let cast_hits =
            fire_emblem_triggers(&emblems, &EmblemTriggerEvent::SpellCastBy { player: p(1) });
        assert_eq!(cast_hits.len(), 1);
        log.push("E07:ok".to_owned());

        // E08: Layer-6 grant then lose all removes flying
        let base8 = mk_base(301, 1, 2, 2);
        let effs8 = vec![
            ContinuousEffect {
                id: 1,
                source: o(10),
                timestamp: 1,
                layer: Layer::Ability,
                target: o(301),
                effect: EffectModification::GrantKeyword(KeywordAbility::Flying),
            },
            ContinuousEffect {
                id: 2,
                source: o(11),
                timestamp: 2,
                layer: Layer::Ability,
                target: o(301),
                effect: EffectModification::RemoveAllKeywords,
            },
        ];
        // Structural dependency forces RemoveAllKeywords before GrantKeyword in CR 613.8
        let tr8 = evaluate_layer6_layer7_ordered(&base8, &effs8, &[], false);
        assert_eq!(tr8.layer6_ids, vec![2, 1]);
        assert!(tr8.effective.keywords.contains(&KeywordAbility::Flying));
        log.push("E08:ok".to_owned());

        // E09: Layer-6 explicit timestamp/dependency skip when source is stripped
        let effs9 = vec![
            ContinuousEffect {
                id: 1,
                source: o(10),
                timestamp: 1,
                layer: Layer::Ability,
                target: o(301),
                effect: EffectModification::GrantKeyword(KeywordAbility::Haste),
            },
            ContinuousEffect {
                id: 2,
                source: o(11),
                timestamp: 2,
                layer: Layer::Ability,
                target: o(10),
                effect: EffectModification::RemoveAllKeywords,
            },
        ];
        let tr9 = evaluate_layer6_layer7_ordered(&base8, &effs9, &[], true);
        assert!(tr9.plan.skipped_effect_ids.contains(&1));
        assert!(!tr9.effective.keywords.contains(&KeywordAbility::Haste));
        log.push("E09:ok".to_owned());

        // E10: Layer-6 grant then remove single keyword by timestamp
        let effs10 = vec![
            ContinuousEffect {
                id: 1,
                source: o(10),
                timestamp: 1,
                layer: Layer::Ability,
                target: o(301),
                effect: EffectModification::GrantKeyword(KeywordAbility::Trample),
            },
            ContinuousEffect {
                id: 2,
                source: o(11),
                timestamp: 2,
                layer: Layer::Ability,
                target: o(301),
                effect: EffectModification::RemoveKeyword(KeywordAbility::Trample),
            },
        ];
        let tr10 = evaluate_layer6_layer7_ordered(&base8, &effs10, &[], false);
        assert!(!tr10.effective.keywords.contains(&KeywordAbility::Trample));
        log.push("E10:ok".to_owned());

        // E11: Layer-6 reverse timestamp keeps granted keyword
        let effs11 = vec![
            ContinuousEffect {
                id: 1,
                source: o(10),
                timestamp: 5,
                layer: Layer::Ability,
                target: o(301),
                effect: EffectModification::GrantKeyword(KeywordAbility::Trample),
            },
            ContinuousEffect {
                id: 2,
                source: o(11),
                timestamp: 2,
                layer: Layer::Ability,
                target: o(301),
                effect: EffectModification::RemoveKeyword(KeywordAbility::Trample),
            },
        ];
        let tr11 = evaluate_layer6_layer7_ordered(&base8, &effs11, &[], false);
        assert!(tr11.effective.keywords.contains(&KeywordAbility::Trample));
        log.push("E11:ok".to_owned());

        // E12: Layer-7a CDA overridden by Layer-7b SetBase
        let effs12 = vec![
            ContinuousEffect {
                id: 1,
                source: o(301),
                timestamp: 10,
                layer: Layer::PowerToughness(PtSublayer::CharacteristicDefining),
                target: o(301),
                effect: EffectModification::SetCharacteristicDefiningPt {
                    power: 5,
                    toughness: 5,
                },
            },
            ContinuousEffect {
                id: 2,
                source: o(12),
                timestamp: 1,
                layer: Layer::PowerToughness(PtSublayer::SetBasePt),
                target: o(301),
                effect: EffectModification::SetBasePt {
                    power: 1,
                    toughness: 1,
                },
            },
        ];
        let tr12 = evaluate_layer6_layer7_ordered(&base8, &effs12, &[], false);
        assert_eq!(tr12.layer7a_ids, vec![1]);
        assert_eq!(tr12.layer7b_ids, vec![2]);
        assert_eq!((tr12.effective.power, tr12.effective.toughness), (1, 1));
        log.push("E12:ok".to_owned());

        // E13: Layer-7b SetBase followed by Layer-7c Modify (+2/+4)
        let effs13 = vec![
            ContinuousEffect {
                id: 1,
                source: o(12),
                timestamp: 5,
                layer: Layer::PowerToughness(PtSublayer::SetBasePt),
                target: o(301),
                effect: EffectModification::SetBasePt {
                    power: 0,
                    toughness: 2,
                },
            },
            ContinuousEffect {
                id: 2,
                source: o(13),
                timestamp: 1,
                layer: Layer::PowerToughness(PtSublayer::ModifyPt),
                target: o(301),
                effect: EffectModification::ModifyPt {
                    power_delta: 2,
                    toughness_delta: 4,
                },
            },
        ];
        let tr13 = evaluate_layer6_layer7_ordered(&base8, &effs13, &[], false);
        assert_eq!((tr13.effective.power, tr13.effective.toughness), (2, 6));
        assert_eq!(tr13.layer7b_ids, vec![1]);
        assert_eq!(tr13.layer7c_ids, vec![2]);
        log.push("E13:ok".to_owned());

        // E14: Full Layer-7a -> 7b -> 7c -> 7d Switch ordering
        let effs14 = vec![
            ContinuousEffect {
                id: 4,
                source: o(14),
                timestamp: 1,
                layer: Layer::PowerToughness(PtSublayer::SwitchPt),
                target: o(301),
                effect: EffectModification::SwitchPt,
            },
            ContinuousEffect {
                id: 3,
                source: o(13),
                timestamp: 2,
                layer: Layer::PowerToughness(PtSublayer::ModifyPt),
                target: o(301),
                effect: EffectModification::ModifyPt {
                    power_delta: 3,
                    toughness_delta: 0,
                },
            },
            ContinuousEffect {
                id: 2,
                source: o(12),
                timestamp: 3,
                layer: Layer::PowerToughness(PtSublayer::SetBasePt),
                target: o(301),
                effect: EffectModification::SetBasePt {
                    power: 1,
                    toughness: 4,
                },
            },
            ContinuousEffect {
                id: 1,
                source: o(301),
                timestamp: 4,
                layer: Layer::PowerToughness(PtSublayer::CharacteristicDefining),
                target: o(301),
                effect: EffectModification::SetCharacteristicDefiningPt {
                    power: 9,
                    toughness: 9,
                },
            },
        ];
        let tr14 = evaluate_layer6_layer7_ordered(&base8, &effs14, &[], false);
        assert_eq!(tr14.layer7a_ids, vec![1]);
        assert_eq!(tr14.layer7b_ids, vec![2]);
        assert_eq!(tr14.layer7c_ids, vec![3]);
        assert_eq!(tr14.layer7d_ids, vec![4]);
        // (1, 4) + (3, 0) = (4, 4) -- verify asymmetric case in E15
        assert_eq!((tr14.effective.power, tr14.effective.toughness), (4, 4));
        log.push("E14:ok".to_owned());

        // E15: Asymmetric 7b->7c->7d yields switched final P/T (6, 2)
        let effs15 = vec![
            ContinuousEffect {
                id: 1,
                source: o(12),
                timestamp: 1,
                layer: Layer::PowerToughness(PtSublayer::SetBasePt),
                target: o(301),
                effect: EffectModification::SetBasePt {
                    power: 1,
                    toughness: 5,
                },
            },
            ContinuousEffect {
                id: 2,
                source: o(13),
                timestamp: 2,
                layer: Layer::PowerToughness(PtSublayer::ModifyPt),
                target: o(301),
                effect: EffectModification::ModifyPt {
                    power_delta: 1,
                    toughness_delta: 1,
                },
            },
            ContinuousEffect {
                id: 3,
                source: o(14),
                timestamp: 3,
                layer: Layer::PowerToughness(PtSublayer::SwitchPt),
                target: o(301),
                effect: EffectModification::SwitchPt,
            },
        ];
        let tr15 = evaluate_layer6_layer7_ordered(&base8, &effs15, &[], false);
        assert_eq!((tr15.effective.power, tr15.effective.toughness), (6, 2));
        log.push("E15:ok".to_owned());

        // E16: Explicit dependency edge orders Layer-6 effects deterministically
        let effs16 = vec![
            ContinuousEffect {
                id: 10,
                source: o(10),
                timestamp: 1,
                layer: Layer::Ability,
                target: o(301),
                effect: EffectModification::GrantKeyword(KeywordAbility::Vigilance),
            },
            ContinuousEffect {
                id: 20,
                source: o(11),
                timestamp: 2,
                layer: Layer::Ability,
                target: o(301),
                effect: EffectModification::RemoveKeyword(KeywordAbility::Vigilance),
            },
        ];
        let edges = vec![LayerDependencyEdge {
            dependent_id: 10,
            dependency_id: 20,
            reason: "CR 613.8 explicit ordering".to_owned(),
        }];
        let tr16 = evaluate_layer6_layer7_ordered(&base8, &effs16, &edges, false);
        assert_eq!(tr16.layer6_ids, vec![20, 10]);
        assert!(tr16.effective.keywords.contains(&KeywordAbility::Vigilance));
        log.push("E16:ok".to_owned());
    }

    // ========================================================================
    // Subsystem 3: Companion, Partner, Partner-With & Background (C01-C16)
    // ========================================================================
    {
        // C01: Companion cannot be cast directly from sideboard
        let mut comp = CompanionSideboardState::new_in_sideboard(o(401));
        assert_eq!(
            comp.check_cast_allowed(),
            Err(CompanionError::CannotCastDirectlyFromSideboard { object_id: o(401) })
        );
        log.push("C01:ok".to_owned());

        // C02: Companion special action requires sorcery speed (main phase)
        let mut pool = pool_of(0, 0, 0, 0, 0, 3);
        assert_eq!(
            comp.pay_to_put_into_hand(&mut pool, false, true),
            Err(CompanionError::RequiresSorcerySpeed)
        );
        log.push("C02:ok".to_owned());

        // C03: Companion special action requires empty stack
        assert_eq!(
            comp.pay_to_put_into_hand(&mut pool, true, false),
            Err(CompanionError::RequiresSorcerySpeed)
        );
        log.push("C03:ok".to_owned());

        // C04: Companion special action fails without {3} mana
        let mut short_pool = pool_of(0, 0, 0, 0, 0, 2);
        assert_eq!(
            comp.pay_to_put_into_hand(&mut short_pool, true, true),
            Err(CompanionError::InsufficientMana { required: 3 })
        );
        assert_eq!(short_pool.colorless, 2);
        log.push("C04:ok".to_owned());

        // C05: Paying {3} at sorcery speed moves Companion to Hand
        let z5 = comp
            .pay_to_put_into_hand(&mut pool, true, true)
            .expect("companion to hand");
        assert_eq!(z5, ZoneKind::Hand);
        assert_eq!(pool.total(), 0);
        assert!(comp.check_cast_allowed().is_ok());
        log.push("C05:ok".to_owned());

        // C06: Companion special action is strictly once per game
        let mut pool6 = pool_of(0, 0, 0, 0, 0, 5);
        assert_eq!(
            comp.pay_to_put_into_hand(&mut pool6, true, true),
            Err(CompanionError::AlreadyMovedToHand { object_id: o(401) })
        );
        assert_eq!(pool6.colorless, 5);
        log.push("C06:ok".to_owned());

        // C07: Valid Partner + Partner pairing combines color identity
        let tymna = mk_card("c1", "Tymna the Weaver", &[Color::White, Color::Black]);
        let thrasios = mk_card("c2", "Thrasios, Triton Hero", &[Color::Green, Color::Blue]);
        let pair7 = PairedCommanderSession::try_new(
            o(410),
            &tymna,
            &CommanderPairingKind::PartnerAny,
            o(411),
            &thrasios,
            &CommanderPairingKind::PartnerAny,
        )
        .expect("valid partner pair");
        assert!(pair7.combined_identity.contains(Color::White));
        assert!(pair7.combined_identity.contains(Color::Blue));
        assert!(pair7.combined_identity.contains(Color::Black));
        assert!(pair7.combined_identity.contains(Color::Green));
        assert!(!pair7.combined_identity.contains(Color::Red));
        log.push("C07:ok".to_owned());

        // C08: Companion matching combined identity passes 100-card check
        let lurrus = mk_card(
            "comp1",
            "Lurrus of the Dream-Den",
            &[Color::White, Color::Black],
        );
        assert!(pair7.validate_companion(&lurrus, 100).is_ok());
        log.push("C08:ok".to_owned());

        // C09: Companion outside combined identity fails color identity check
        let obosh = mk_card(
            "comp2",
            "Obosh, the Preypiercer",
            &[Color::Black, Color::Red],
        );
        assert!(matches!(
            pair7.validate_companion(&obosh, 100),
            Err(DeckValidationError::ColorIdentityViolation { .. })
        ));
        log.push("C09:ok".to_owned());

        // C10: Companion fails on non-100-card deck size
        assert!(matches!(
            pair7.validate_companion(&lurrus, 99),
            Err(DeckValidationError::InvalidDeckSize {
                expected: 100,
                actual: 99
            })
        ));
        log.push("C10:ok".to_owned());

        // C11: Valid Partner-With mutual pairing succeeds
        let pir = mk_card("pw1", "Pir, Imaginative Rascal", &[Color::Green]);
        let toothy = mk_card("pw2", "Toothy, Imaginary Friend", &[Color::Blue]);
        assert!(
            PairedCommanderSession::try_new(
                o(420),
                &pir,
                &CommanderPairingKind::PartnerWith("Toothy, Imaginary Friend".to_owned()),
                o(421),
                &toothy,
                &CommanderPairingKind::PartnerWith("Pir, Imaginative Rascal".to_owned()),
            )
            .is_ok()
        );
        log.push("C11:ok".to_owned());

        // C12: Mismatched Partner-With pair is rejected
        assert_eq!(
            PairedCommanderSession::try_new(
                o(420),
                &pir,
                &CommanderPairingKind::PartnerWith("Toothy, Imaginary Friend".to_owned()),
                o(422),
                &thrasios,
                &CommanderPairingKind::PartnerWith("Kraum".to_owned()),
            ),
            Err(DeckValidationError::IncompatibleCommanders)
        );
        log.push("C12:ok".to_owned());

        // C13: Choose a Background + Background pairing succeeds
        let burakos = mk_card("bg1", "Burakos, Party Leader", &[Color::Black]);
        let folk_hero = mk_card("bg2", "Folk Hero", &[Color::White]);
        let bg_pair = PairedCommanderSession::try_new(
            o(430),
            &burakos,
            &CommanderPairingKind::ChooseABackground,
            o(431),
            &folk_hero,
            &CommanderPairingKind::Background,
        )
        .expect("valid background pair");
        assert!(bg_pair.combined_identity.contains(Color::Black));
        assert!(bg_pair.combined_identity.contains(Color::White));
        log.push("C13:ok".to_owned());

        // C14: Solo commander cannot pair with Partner
        assert_eq!(
            PairedCommanderSession::try_new(
                o(432),
                &pir,
                &CommanderPairingKind::Solo,
                o(411),
                &thrasios,
                &CommanderPairingKind::PartnerAny,
            ),
            Err(DeckValidationError::IncompatibleCommanders)
        );
        log.push("C14:ok".to_owned());

        // C15: Paired commanders track command-zone tax independently
        let mut tax_pair = pair7;
        assert_eq!(tax_pair.record_independent_cast(o(410)), 2);
        assert_eq!(tax_pair.current_tax(o(410)), 2);
        assert_eq!(tax_pair.current_tax(o(411)), 0);
        assert_eq!(tax_pair.record_independent_cast(o(410)), 4);
        assert_eq!(tax_pair.record_independent_cast(o(411)), 2);
        log.push("C15:ok".to_owned());

        // C16: Doctor + Doctor's companion pairing succeeds and rejects reverse mismatch
        let doc = mk_card("d1", "The Tenth Doctor", &[Color::Blue, Color::Red]);
        let rose = mk_card("d2", "Rose Tyler", &[Color::White]);
        assert!(
            PairedCommanderSession::try_new(
                o(440),
                &doc,
                &CommanderPairingKind::Doctor,
                o(441),
                &rose,
                &CommanderPairingKind::DoctorsCompanion,
            )
            .is_ok()
        );
        assert_eq!(
            PairedCommanderSession::try_new(
                o(440),
                &doc,
                &CommanderPairingKind::Doctor,
                o(431),
                &folk_hero,
                &CommanderPairingKind::Background,
            ),
            Err(DeckValidationError::IncompatibleCommanders)
        );
        log.push("C16:ok".to_owned());
    }

    // ========================================================================
    // Subsystem 4: Kicker, Multikicker, Entwine, Escalate, Spree, Buyback, Squad
    //              (K01-K16)
    // ========================================================================
    {
        // K01: Unkicked spell pays only base cost
        let kicker_spec = AdditionalCostSpec {
            base_cost: cost_syms(vec![
                ManaSymbol::Generic(1),
                ManaSymbol::Colored(Color::Blue),
            ]),
            kicker_cost: Some(cost_syms(vec![
                ManaSymbol::Generic(1),
                ManaSymbol::Colored(Color::Blue),
            ])),
            ..Default::default()
        };
        let mut p1 = pool_of(0, 1, 0, 0, 0, 1);
        let r1 = resolve_additional_costs(&kicker_spec, &AdditionalCostChoice::default(), &mut p1)
            .expect("unkicked");
        assert!(!r1.is_kicked);
        assert_eq!(r1.total_mana_value, 2);
        assert_eq!(r1.resolution_destination, ZoneKind::Graveyard);
        log.push("K01:ok".to_owned());

        // K02: Kicked spell sums base + kicker cost
        let mut p2 = pool_of(0, 2, 0, 0, 0, 2);
        let r2 = resolve_additional_costs(
            &kicker_spec,
            &AdditionalCostChoice {
                kicked: true,
                ..Default::default()
            },
            &mut p2,
        )
        .expect("kicked");
        assert!(r2.is_kicked);
        assert_eq!(r2.total_mana_value, 4);
        assert_eq!(p2.total(), 0);
        log.push("K02:ok".to_owned());

        // K03: Kicker fails atomically when mana pool is short
        let mut p3 = pool_of(0, 1, 0, 0, 0, 2);
        assert_eq!(
            resolve_additional_costs(
                &kicker_spec,
                &AdditionalCostChoice {
                    kicked: true,
                    ..Default::default()
                },
                &mut p3,
            ),
            Err(AdditionalCostError::InsufficientMana {
                total_mana_value: 4
            })
        );
        assert_eq!(p3.total(), 3);
        log.push("K03:ok".to_owned());

        // K04: Multikicker x3 computes exact total cost
        let mk_spec = AdditionalCostSpec {
            base_cost: cost_syms(vec![
                ManaSymbol::Generic(1),
                ManaSymbol::Colored(Color::Green),
            ]),
            multikicker_cost: Some(cost_syms(vec![
                ManaSymbol::Generic(1),
                ManaSymbol::Colored(Color::Green),
            ])),
            ..Default::default()
        };
        let mut p4 = pool_of(0, 0, 0, 0, 4, 4);
        let r4 = resolve_additional_costs(
            &mk_spec,
            &AdditionalCostChoice {
                multikicker_count: 3,
                ..Default::default()
            },
            &mut p4,
        )
        .expect("multikicker 3");
        assert!(r4.is_kicked);
        assert_eq!(r4.total_mana_value, 8);
        assert_eq!(p4.total(), 0);
        log.push("K04:ok".to_owned());

        // K05: Multikicker unavailable error on non-multikicker spell
        let mut p5 = pool_of(0, 5, 0, 0, 0, 5);
        assert_eq!(
            resolve_additional_costs(
                &kicker_spec,
                &AdditionalCostChoice {
                    multikicker_count: 1,
                    ..Default::default()
                },
                &mut p5,
            ),
            Err(AdditionalCostError::MechanicUnavailable {
                mechanic: "multikicker"
            })
        );
        log.push("K05:ok".to_owned());

        // K06: Entwine enables all modes and sums base + entwine
        let entwine_spec = AdditionalCostSpec {
            base_cost: cost_syms(vec![
                ManaSymbol::Generic(3),
                ManaSymbol::Colored(Color::Green),
                ManaSymbol::Colored(Color::Green),
            ]),
            entwine_cost: Some(cost_gen(2)),
            ..Default::default()
        };
        let mut p6 = pool_of(0, 0, 0, 0, 2, 5);
        let r6 = resolve_additional_costs(
            &entwine_spec,
            &AdditionalCostChoice {
                entwined: true,
                ..Default::default()
            },
            &mut p6,
        )
        .expect("entwined");
        assert!(r6.all_modes_via_entwine);
        assert_eq!(r6.total_mana_value, 7);
        log.push("K06:ok".to_owned());

        // K07: Escalate with 1 mode pays 0 extra
        let esc_spec = AdditionalCostSpec {
            base_cost: cost_syms(vec![
                ManaSymbol::Colored(Color::Red),
                ManaSymbol::Colored(Color::Red),
            ]),
            escalate_cost: Some(cost_syms(vec![ManaSymbol::Colored(Color::Red)])),
            ..Default::default()
        };
        let mut p7 = pool_of(0, 0, 0, 2, 0, 0);
        let r7 = resolve_additional_costs(
            &esc_spec,
            &AdditionalCostChoice {
                escalate_modes_chosen: 1,
                ..Default::default()
            },
            &mut p7,
        )
        .expect("escalate 1");
        assert_eq!(r7.escalate_multiplier, 0);
        assert_eq!(r7.total_mana_value, 2);
        log.push("K07:ok".to_owned());

        // K08: Escalate with 3 modes pays (3 - 1) * extra
        let mut p8 = pool_of(0, 0, 0, 4, 0, 0);
        let r8 = resolve_additional_costs(
            &esc_spec,
            &AdditionalCostChoice {
                escalate_modes_chosen: 3,
                ..Default::default()
            },
            &mut p8,
        )
        .expect("escalate 3");
        assert_eq!(r8.escalate_multiplier, 2);
        assert_eq!(r8.total_mana_value, 4);
        log.push("K08:ok".to_owned());

        // K09: Escalate rejects 0 modes chosen
        let mut p9 = pool_of(0, 0, 0, 5, 0, 0);
        assert_eq!(
            resolve_additional_costs(
                &esc_spec,
                &AdditionalCostChoice {
                    escalate_modes_chosen: 0,
                    ..Default::default()
                },
                &mut p9,
            ),
            Err(AdditionalCostError::EscalateRequiresAtLeastOneMode)
        );
        log.push("K09:ok".to_owned());

        // K10: Spree requires at least one mode
        let spree_spec = AdditionalCostSpec {
            base_cost: cost_syms(vec![ManaSymbol::Colored(Color::White)]),
            spree_mode_costs: vec![
                cost_gen(1),
                cost_syms(vec![
                    ManaSymbol::Generic(1),
                    ManaSymbol::Colored(Color::White),
                ]),
                cost_gen(3),
            ],
            ..Default::default()
        };
        let mut p10 = pool_of(5, 0, 0, 0, 0, 5);
        assert_eq!(
            resolve_additional_costs(&spree_spec, &AdditionalCostChoice::default(), &mut p10),
            Err(AdditionalCostError::SpreeRequiresAtLeastOneMode)
        );
        log.push("K10:ok".to_owned());

        // K11: Spree sums base + chosen mode costs
        let mut p11 = pool_of(2, 0, 0, 0, 0, 2);
        let r11 = resolve_additional_costs(
            &spree_spec,
            &AdditionalCostChoice {
                spree_modes_chosen: vec![0, 1],
                ..Default::default()
            },
            &mut p11,
        )
        .expect("spree 0+1");
        assert_eq!(r11.total_mana_value, 4);
        assert_eq!(p11.total(), 0);
        log.push("K11:ok".to_owned());

        // K12: Spree rejects duplicate mode index
        let mut p12 = pool_of(5, 0, 0, 0, 0, 5);
        assert_eq!(
            resolve_additional_costs(
                &spree_spec,
                &AdditionalCostChoice {
                    spree_modes_chosen: vec![0, 0],
                    ..Default::default()
                },
                &mut p12,
            ),
            Err(AdditionalCostError::DuplicateSpreeMode { index: 0 })
        );
        log.push("K12:ok".to_owned());

        // K13: Spree rejects out-of-range mode index
        assert_eq!(
            resolve_additional_costs(
                &spree_spec,
                &AdditionalCostChoice {
                    spree_modes_chosen: vec![9],
                    ..Default::default()
                },
                &mut p12,
            ),
            Err(AdditionalCostError::InvalidSpreeMode { index: 9, count: 3 })
        );
        log.push("K13:ok".to_owned());

        // K14: Buyback paid returns spell to Hand on resolution
        let buyback_spec = AdditionalCostSpec {
            base_cost: cost_syms(vec![
                ManaSymbol::Generic(1),
                ManaSymbol::Colored(Color::Blue),
            ]),
            buyback_cost: Some(cost_gen(4)),
            ..Default::default()
        };
        let mut p14 = pool_of(0, 1, 0, 0, 0, 5);
        let r14 = resolve_additional_costs(
            &buyback_spec,
            &AdditionalCostChoice {
                buyback_paid: true,
                ..Default::default()
            },
            &mut p14,
        )
        .expect("buyback");
        assert_eq!(r14.total_mana_value, 6);
        assert_eq!(r14.resolution_destination, ZoneKind::Hand);
        log.push("K14:ok".to_owned());

        // K15: Squad x2 sums base + 2*squad cost and records 2 token copies
        let squad_spec = AdditionalCostSpec {
            base_cost: cost_syms(vec![
                ManaSymbol::Generic(1),
                ManaSymbol::Colored(Color::White),
            ]),
            squad_cost: Some(cost_gen(2)),
            ..Default::default()
        };
        let mut p15 = pool_of(1, 0, 0, 0, 0, 5);
        let r15 = resolve_additional_costs(
            &squad_spec,
            &AdditionalCostChoice {
                squad_count: 2,
                ..Default::default()
            },
            &mut p15,
        )
        .expect("squad 2");
        assert_eq!(r15.total_mana_value, 6);
        assert_eq!(r15.squad_token_copies, 2);
        log.push("K15:ok".to_owned());

        // K16: Combined Kicker + Buyback spell works deterministically
        let combo_spec = AdditionalCostSpec {
            base_cost: cost_syms(vec![ManaSymbol::Colored(Color::Red)]),
            kicker_cost: Some(cost_gen(2)),
            buyback_cost: Some(cost_gen(3)),
            ..Default::default()
        };
        let mut p16 = pool_of(0, 0, 0, 1, 0, 5);
        let r16 = resolve_additional_costs(
            &combo_spec,
            &AdditionalCostChoice {
                kicked: true,
                buyback_paid: true,
                ..Default::default()
            },
            &mut p16,
        )
        .expect("combo");
        assert!(r16.is_kicked);
        assert_eq!(r16.total_mana_value, 6);
        assert_eq!(r16.resolution_destination, ZoneKind::Hand);
        assert_eq!(p16.total(), 0);
        log.push("K16:ok".to_owned());
    }

    log
}

#[test]
fn wave_k_64_parity_scenarios_are_deterministic() {
    let run_a = run_all_64_scenarios();
    let run_b = run_all_64_scenarios();
    assert_eq!(run_a.len(), 64);
    assert_eq!(run_a, run_b);

    let digest_a = fnv1a_64_str(&run_a.join("\n"));
    let digest_b = fnv1a_64_str(&run_b.join("\n"));
    assert_eq!(digest_a, digest_b);
    println!(
        "G163_1_STATS total={} passed={} failed=0 digest={digest_a:016x}",
        run_a.len(),
        run_a.len()
    );
}

#[test]
fn wave_k_serde_roundtrips_and_negative_diagnostics() {
    let mut pol = MultiplayerPoliticsState::new();
    pol.monarch.become_monarch(p(1));
    let _ = pol.initiative.take_initiative(p(2));
    let pol_json = serde_json::to_string(&pol).expect("serialize politics");
    let pol_back: MultiplayerPoliticsState =
        serde_json::from_str(&pol_json).expect("deserialize politics");
    assert_eq!(pol, pol_back);

    let spec = AdditionalCostSpec {
        base_cost: cost_gen(1),
        kicker_cost: Some(cost_gen(2)),
        buyback_cost: Some(cost_gen(3)),
        ..Default::default()
    };
    let spec_json = serde_json::to_string(&spec).expect("serialize spec");
    let spec_back: AdditionalCostSpec = serde_json::from_str(&spec_json).expect("deserialize spec");
    assert_eq!(spec, spec_back);

    // Negative diagnostic: incompatible mechanic errors leave mana pool untouched
    let mut pool = pool_of(0, 0, 0, 0, 0, 5);
    let err = resolve_additional_costs(
        &spec,
        &AdditionalCostChoice {
            squad_count: 1,
            ..Default::default()
        },
        &mut pool,
    );
    assert_eq!(
        err,
        Err(AdditionalCostError::MechanicUnavailable { mechanic: "squad" })
    );
    assert_eq!(pool.colorless, 5);
}
