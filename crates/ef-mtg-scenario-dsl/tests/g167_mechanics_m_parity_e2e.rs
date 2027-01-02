#![forbid(unsafe_code)]

use ef_core::digest::fnv1a_64_str;
use ef_mtg_rules::{
    AlternateHandError, BasicLandType, BlockerDamageSlot, Color, DamageAssignmentError,
    DestructionCause, DredgeError, DurabilityState, ForecastTracker, GraveyardBlitzKind,
    GraveyardBlitzState, ManaCost, ManaPool, ManaSymbol, ObjectId, PlayerId, SurvivalOutcome,
    TapState, ZoneKind, activate_cycling, activate_dash, activate_transmute, affinity_generic_cost,
    apply_dredge_draw_replacement, converge_colors_spent, devotion_to, domain_count,
    evaluate_durability, resolve_connive, resolve_explore, resolve_manifest_dread, resolve_surveil,
    validate_multiblocker_damage_assignment,
};

fn p(n: u32) -> PlayerId {
    PlayerId(n)
}

fn o(n: u64) -> ObjectId {
    ObjectId(n)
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
    // Subsystem 1: Devotion, Domain, Affinity & Converge/Sunburst (D01-D16)
    // ========================================================================
    {
        // D01: Empty board gives devotion 0
        assert_eq!(devotion_to(&[], &[Color::Black]), 0);
        log.push("D01:ok".to_owned());

        // D02: Single-color devotion counts colored pips accurately
        let costs = vec![
            ManaCost::new(vec![
                ManaSymbol::Generic(1),
                ManaSymbol::Colored(Color::Black),
                ManaSymbol::Colored(Color::Black),
            ]),
            ManaCost::new(vec![
                ManaSymbol::Generic(3),
                ManaSymbol::Colored(Color::Black),
                ManaSymbol::Colored(Color::Black),
            ]),
        ];
        assert_eq!(devotion_to(&costs, &[Color::Black]), 4);
        assert_eq!(devotion_to(&costs, &[Color::White]), 0);
        log.push("D02:ok".to_owned());

        // D03: Generic, colorless, and X contribute 0 to devotion
        let non_dev = vec![ManaCost::new(vec![
            ManaSymbol::Generic(4),
            ManaSymbol::Colorless,
            ManaSymbol::VariableX,
        ])];
        assert_eq!(devotion_to(&non_dev, &[Color::Blue]), 0);
        log.push("D03:ok".to_owned());

        // D04: Hybrid symbol counts as 1 toward either constituent color
        let hybrid = vec![ManaCost::new(vec![ManaSymbol::Hybrid(
            Color::White,
            Color::Blue,
        )])];
        assert_eq!(devotion_to(&hybrid, &[Color::White]), 1);
        assert_eq!(devotion_to(&hybrid, &[Color::Blue]), 1);
        log.push("D04:ok".to_owned());

        // D05: Dual-color devotion counts matching hybrid symbol ONLY ONCE (CR 700.5)
        assert_eq!(devotion_to(&hybrid, &[Color::White, Color::Blue]), 1);
        log.push("D05:ok".to_owned());

        // D06: Phyrexian mana symbol contributes 1 to its color's devotion
        let phy = vec![ManaCost::new(vec![
            ManaSymbol::Phyrexian(Color::Green),
            ManaSymbol::Colored(Color::Green),
        ])];
        assert_eq!(devotion_to(&phy, &[Color::Green]), 2);
        log.push("D06:ok".to_owned());

        // D07: Domain with 0 basic land types is 0
        assert_eq!(domain_count(&[]), 0);
        log.push("D07:ok".to_owned());

        // D08: Domain deduplicates repeated basic land types
        assert_eq!(
            domain_count(&[
                BasicLandType::Forest,
                BasicLandType::Forest,
                BasicLandType::Mountain,
            ]),
            2
        );
        log.push("D08:ok".to_owned());

        // D09: Full Domain across all 5 basic land types returns 5
        assert_eq!(
            domain_count(&[
                BasicLandType::Plains,
                BasicLandType::Island,
                BasicLandType::Swamp,
                BasicLandType::Mountain,
                BasicLandType::Forest,
            ]),
            5
        );
        log.push("D09:ok".to_owned());

        // D10: Affinity reduces generic cost by matching count
        assert_eq!(affinity_generic_cost(7, 3), 4);
        log.push("D10:ok".to_owned());

        // D11: Affinity floors at 0 when permanents exceed base generic cost
        assert_eq!(affinity_generic_cost(7, 10), 0);
        log.push("D11:ok".to_owned());

        // D12: Affinity with 0 permanents leaves cost unchanged
        assert_eq!(affinity_generic_cost(5, 0), 5);
        log.push("D12:ok".to_owned());

        // D13: Converge with 0 colors spent returns 0
        assert_eq!(converge_colors_spent(&[]), 0);
        log.push("D13:ok".to_owned());

        // D14: Converge deduplicates repeated colors
        assert_eq!(
            converge_colors_spent(&[Color::Red, Color::Red, Color::Green]),
            2
        );
        log.push("D14:ok".to_owned());

        // D15: Converge caps cleanly at 5 distinct colors
        assert_eq!(
            converge_colors_spent(&[
                Color::White,
                Color::Blue,
                Color::Black,
                Color::Red,
                Color::Green,
                Color::Blue,
            ]),
            5
        );
        log.push("D15:ok".to_owned());

        // D16: Multi-color devotion combines colored + hybrid + Phyrexian accurately
        let mixed = vec![ManaCost::new(vec![
            ManaSymbol::Colored(Color::Black),
            ManaSymbol::Hybrid(Color::Black, Color::Red),
            ManaSymbol::Phyrexian(Color::Red),
            ManaSymbol::Colored(Color::Blue),
        ])];
        assert_eq!(devotion_to(&mixed, &[Color::Black, Color::Red]), 3);
        log.push("D16:ok".to_owned());
    }

    // ========================================================================
    // Subsystem 2: Dredge, Surveil, Explore, Connive & Manifest Dread (G01-G16)
    // ========================================================================
    {
        // G01: Dredge succeeds when library has exact N cards
        let dr1 = apply_dredge_draw_replacement(5, 5, o(10)).expect("dredge 5");
        assert_eq!(dr1.milled_count, 5);
        assert_eq!(dr1.returned_to_hand, o(10));
        assert_eq!(dr1.destination, ZoneKind::Hand);
        log.push("G01:ok".to_owned());

        // G02: Dredge refuses when library has fewer than N cards (CR 702.52a)
        assert_eq!(
            apply_dredge_draw_replacement(5, 4, o(10)),
            Err(DredgeError::InsufficientLibrary {
                required: 5,
                available: 4
            })
        );
        log.push("G02:ok".to_owned());

        // G03: Dredge 0 succeeds even on empty library
        assert_eq!(
            apply_dredge_draw_replacement(0, 0, o(11))
                .expect("dredge 0")
                .milled_count,
            0
        );
        log.push("G03:ok".to_owned());

        // G04: Surveil splits cards cleanly between graveyard and top
        let s4 = resolve_surveil(&[o(1), o(2), o(3)], &[o(2)]);
        assert_eq!(s4.to_graveyard, vec![o(2)]);
        assert_eq!(s4.kept_on_top, vec![o(1), o(3)]);
        log.push("G04:ok".to_owned());

        // G05: Surveil all to graveyard
        let s5 = resolve_surveil(&[o(1), o(2)], &[o(1), o(2)]);
        assert_eq!(s5.to_graveyard, vec![o(1), o(2)]);
        assert!(s5.kept_on_top.is_empty());
        log.push("G05:ok".to_owned());

        // G06: Surveil none to graveyard keeps exact top order
        let s6 = resolve_surveil(&[o(7), o(8)], &[]);
        assert!(s6.to_graveyard.is_empty());
        assert_eq!(s6.kept_on_top, vec![o(7), o(8)]);
        log.push("G06:ok".to_owned());

        // G07: Explore reveals land -> goes to Hand, 0 counters
        let ex7 = resolve_explore(o(20), true, false);
        assert_eq!(ex7.destination, ZoneKind::Hand);
        assert_eq!(ex7.plus_one_counters_added, 0);
        log.push("G07:ok".to_owned());

        // G08: Explore reveals nonland, keep on top -> Library, +1/+1 counter
        let ex8 = resolve_explore(o(21), false, true);
        assert_eq!(ex8.destination, ZoneKind::Library);
        assert_eq!(ex8.plus_one_counters_added, 1);
        log.push("G08:ok".to_owned());

        // G09: Explore reveals nonland, send to graveyard -> Graveyard, +1/+1 counter
        let ex9 = resolve_explore(o(22), false, false);
        assert_eq!(ex9.destination, ZoneKind::Graveyard);
        assert_eq!(ex9.plus_one_counters_added, 1);
        log.push("G09:ok".to_owned());

        // G10: Connive discarding nonland adds +1/+1 counter
        let cn10 = resolve_connive(o(30), o(31), true);
        assert_eq!(cn10.plus_one_counters_added, 1);
        log.push("G10:ok".to_owned());

        // G11: Connive discarding land adds 0 counters
        let cn11 = resolve_connive(o(30), o(32), false);
        assert_eq!(cn11.plus_one_counters_added, 0);
        log.push("G11:ok".to_owned());

        // G12: Manifest Dread picking first puts first face-down 2/2, second to graveyard
        let md12 = resolve_manifest_dread([o(40), o(41)], true);
        assert_eq!(md12.manifested_card, o(40));
        assert_eq!(md12.graveyard_card, o(41));
        assert_eq!(md12.face_down_pt, (2, 2));
        log.push("G12:ok".to_owned());

        // G13: Manifest Dread picking second puts second face-down 2/2, first to graveyard
        let md13 = resolve_manifest_dread([o(40), o(41)], false);
        assert_eq!(md13.manifested_card, o(41));
        assert_eq!(md13.graveyard_card, o(40));
        log.push("G13:ok".to_owned());

        // G14: Surveil serde round-trip preserves exact order
        let json = serde_json::to_string(&s4).expect("serialize surveil");
        let back: ef_mtg_rules::SurveilOutcome =
            serde_json::from_str(&json).expect("deserialize surveil");
        assert_eq!(s4, back);
        log.push("G14:ok".to_owned());

        // G15: Dredge on large library returns exact mill count
        assert_eq!(
            apply_dredge_draw_replacement(6, 50, o(99))
                .expect("dredge 6")
                .milled_count,
            6
        );
        log.push("G15:ok".to_owned());

        // G16: Explore ignores keep_on_top when revealed card is a land
        assert_eq!(
            resolve_explore(o(23), true, true).destination,
            ZoneKind::Hand
        );
        log.push("G16:ok".to_owned());
    }

    // ========================================================================
    // Subsystem 3: Forecast, Transmute, Cycling, Unearth, Encore, Dash (H01-H16)
    // ========================================================================
    {
        // H01: Plain cycling pays cost and draws card
        let c_cost = ManaCost::new(vec![ManaSymbol::Generic(2)]);
        let mut p1 = pool_of(0, 0, 0, 0, 0, 2);
        let cy1 = activate_cycling(o(50), &c_cost, None, &mut p1).expect("cycling");
        assert!(cy1.draws_card);
        assert_eq!(p1.total(), 0);
        log.push("H01:ok".to_owned());

        // H02: Typecycling tutors instead of drawing
        let mut p2 = pool_of(0, 1, 0, 0, 0, 0);
        let tc_cost = ManaCost::new(vec![ManaSymbol::Colored(Color::Blue)]);
        let cy2 = activate_cycling(o(51), &tc_cost, Some("Island"), &mut p2).expect("islandcycle");
        assert!(!cy2.draws_card);
        assert_eq!(cy2.typecycle_filter.as_deref(), Some("Island"));
        log.push("H02:ok".to_owned());

        // H03: Cycling fails atomically when mana is short
        let mut p3 = pool_of(0, 0, 0, 0, 0, 1);
        assert_eq!(
            activate_cycling(o(50), &c_cost, None, &mut p3),
            Err(AlternateHandError::InsufficientMana { required_mv: 2 })
        );
        assert_eq!(p3.total(), 1);
        log.push("H03:ok".to_owned());

        // H04: Forecast succeeds during controller upkeep
        let mut fc = ForecastTracker::new();
        assert!(fc.activate(o(60), true).is_ok());
        log.push("H04:ok".to_owned());

        // H05: Forecast rejects second activation same turn
        assert_eq!(
            fc.activate(o(60), true),
            Err(AlternateHandError::ForecastAlreadyUsedThisTurn { card_id: o(60) })
        );
        log.push("H05:ok".to_owned());

        // H06: Forecast rejects activation outside upkeep
        assert_eq!(
            fc.activate(o(61), false),
            Err(AlternateHandError::ForecastRequiresUpkeep)
        );
        log.push("H06:ok".to_owned());

        // H07: Forecast resets cleanly on next turn
        fc.begin_turn(2);
        assert!(fc.activate(o(60), true).is_ok());
        log.push("H07:ok".to_owned());

        // H08: Transmute succeeds at sorcery speed with matching mana value
        let tr_cost = ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::Blue),
        ]);
        let mut p8 = pool_of(0, 2, 0, 0, 0, 1);
        let tr8 =
            activate_transmute(o(70), 2, o(71), 2, &tr_cost, true, &mut p8).expect("transmute");
        assert_eq!(tr8.mana_value, 2);
        assert_eq!(tr8.found_card, o(71));
        log.push("H08:ok".to_owned());

        // H09: Transmute rejects instant speed
        let mut p9 = pool_of(0, 2, 0, 0, 0, 1);
        assert_eq!(
            activate_transmute(o(70), 2, o(71), 2, &tr_cost, false, &mut p9),
            Err(AlternateHandError::TransmuteRequiresSorcerySpeed)
        );
        log.push("H09:ok".to_owned());

        // H10: Transmute rejects mismatched mana value
        assert_eq!(
            activate_transmute(o(70), 2, o(72), 3, &tr_cost, true, &mut p9),
            Err(AlternateHandError::TransmuteManaValueMismatch {
                expected_mv: 2,
                found_mv: 3
            })
        );
        log.push("H10:ok".to_owned());

        // H11: Unearth enters with haste and replaces leave-battlefield to Graveyard with Exile
        let u11 = GraveyardBlitzState::new(o(80), GraveyardBlitzKind::Unearth, p(1));
        assert!(u11.has_haste);
        assert_eq!(
            u11.leave_battlefield_destination(ZoneKind::Graveyard),
            ZoneKind::Exile
        );
        log.push("H11:ok".to_owned());

        // H12: Unearth replaces bounce-to-hand with Exile
        assert_eq!(
            u11.leave_battlefield_destination(ZoneKind::Hand),
            ZoneKind::Exile
        );
        log.push("H12:ok".to_owned());

        // H13: Encore sacrifices at end step (Graveyard before CR 704.5d ceases the token)
        let e13 = GraveyardBlitzState::new(o(81), GraveyardBlitzKind::Encore, p(1));
        assert_eq!(e13.end_step_destination(), ZoneKind::Graveyard);
        log.push("H13:ok".to_owned());

        // H14: Dash grants haste and schedules return-to-hand at end step
        let dash_cost = ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Red),
        ]);
        let mut p14 = pool_of(0, 0, 0, 1, 0, 1);
        let d14 = activate_dash(&dash_cost, &mut p14).expect("dash");
        assert!(d14.has_haste);
        assert_eq!(d14.end_step_destination, ZoneKind::Hand);
        assert_eq!(p14.total(), 0);
        log.push("H14:ok".to_owned());

        // H15: Dash fails atomically if mana short
        let mut p15 = pool_of(0, 0, 0, 1, 0, 0);
        assert_eq!(
            activate_dash(&dash_cost, &mut p15),
            Err(AlternateHandError::InsufficientMana { required_mv: 2 })
        );
        assert_eq!(p15.red, 1);
        log.push("H15:ok".to_owned());

        // H16: Transmute fails atomically if mana short
        let mut p16 = pool_of(0, 1, 0, 0, 0, 1);
        assert_eq!(
            activate_transmute(o(70), 2, o(71), 2, &tr_cost, true, &mut p16),
            Err(AlternateHandError::InsufficientMana { required_mv: 3 })
        );
        assert_eq!(p16.total(), 2);
        log.push("H16:ok".to_owned());
    }

    // ========================================================================
    // Subsystem 4: Regenerate, Umbra Armor, Indestructible, Multi-Blocker (R01-R16)
    // ========================================================================
    {
        // R01: Normal creature dies to destroy effect
        let mut s1 = DurabilityState {
            tap_state: TapState::Untapped,
            in_combat: true,
            marked_damage: 3,
            indestructible: false,
            regen_shields: 0,
            umbra_armors: 0,
        };
        assert_eq!(
            evaluate_durability(&mut s1, DestructionCause::DestroyEffect),
            SurvivalOutcome::PutIntoGraveyard
        );
        log.push("R01:ok".to_owned());

        // R02: Regeneration shield saves from destroy: taps, exits combat, clears damage
        let mut s2 = DurabilityState {
            tap_state: TapState::Untapped,
            in_combat: true,
            marked_damage: 4,
            indestructible: false,
            regen_shields: 1,
            umbra_armors: 0,
        };
        assert_eq!(
            evaluate_durability(&mut s2, DestructionCause::DestroyEffect),
            SurvivalOutcome::Regenerated
        );
        assert_eq!(s2.regen_shields, 0);
        assert_eq!(s2.tap_state, TapState::Tapped);
        assert!(!s2.in_combat);
        assert_eq!(s2.marked_damage, 0);
        log.push("R02:ok".to_owned());

        // R03: Regeneration shield saves from lethal damage
        let mut s3 = DurabilityState {
            regen_shields: 1,
            ..s2
        };
        s3.marked_damage = 5;
        assert_eq!(
            evaluate_durability(&mut s3, DestructionCause::LethalDamage),
            SurvivalOutcome::Regenerated
        );
        assert_eq!(s3.marked_damage, 0);
        log.push("R03:ok".to_owned());

        // R04: Umbra Armor sacrifices Aura to save from destroy effect
        let mut s4 = DurabilityState {
            tap_state: TapState::Untapped,
            in_combat: true,
            marked_damage: 5,
            indestructible: false,
            regen_shields: 0,
            umbra_armors: 1,
        };
        assert_eq!(
            evaluate_durability(&mut s4, DestructionCause::DestroyEffect),
            SurvivalOutcome::SavedByUmbraArmor
        );
        assert_eq!(s4.umbra_armors, 0);
        assert_eq!(s4.marked_damage, 0);
        assert_eq!(s4.tap_state, TapState::Untapped);
        log.push("R04:ok".to_owned());

        // R05: Umbra Armor does NOT save from zero toughness (CR 704.5f)
        let mut s5 = DurabilityState {
            umbra_armors: 2,
            ..s4
        };
        assert_eq!(
            evaluate_durability(&mut s5, DestructionCause::ZeroOrLessToughness),
            SurvivalOutcome::PutIntoGraveyard
        );
        log.push("R05:ok".to_owned());

        // R06: Regeneration does NOT save from zero toughness or sacrifice
        let mut s6 = DurabilityState {
            regen_shields: 2,
            ..s4
        };
        assert_eq!(
            evaluate_durability(&mut s6, DestructionCause::ZeroOrLessToughness),
            SurvivalOutcome::PutIntoGraveyard
        );
        assert_eq!(
            evaluate_durability(&mut s6, DestructionCause::Sacrifice),
            SurvivalOutcome::PutIntoGraveyard
        );
        log.push("R06:ok".to_owned());

        // R07: Indestructible ignores destroy and lethal damage
        let mut s7 = DurabilityState {
            tap_state: TapState::Untapped,
            in_combat: true,
            marked_damage: 10,
            indestructible: true,
            regen_shields: 0,
            umbra_armors: 0,
        };
        assert_eq!(
            evaluate_durability(&mut s7, DestructionCause::DestroyEffect),
            SurvivalOutcome::SurvivedIndestructible
        );
        assert_eq!(
            evaluate_durability(&mut s7, DestructionCause::LethalDamage),
            SurvivalOutcome::SurvivedIndestructible
        );
        log.push("R07:ok".to_owned());

        // R08: Indestructible dies to zero-or-less toughness (-X/-X SBA, CR 704.5f)
        assert_eq!(
            evaluate_durability(&mut s7, DestructionCause::ZeroOrLessToughness),
            SurvivalOutcome::PutIntoGraveyard
        );
        log.push("R08:ok".to_owned());

        // R09: Indestructible dies to sacrifice
        assert_eq!(
            evaluate_durability(&mut s7, DestructionCause::Sacrifice),
            SurvivalOutcome::PutIntoGraveyard
        );
        log.push("R09:ok".to_owned());

        // R10: Regeneration preferred before Umbra Armor when both exist
        let mut s10 = DurabilityState {
            tap_state: TapState::Untapped,
            in_combat: true,
            marked_damage: 3,
            indestructible: false,
            regen_shields: 1,
            umbra_armors: 1,
        };
        assert_eq!(
            evaluate_durability(&mut s10, DestructionCause::DestroyEffect),
            SurvivalOutcome::Regenerated
        );
        assert_eq!(s10.umbra_armors, 1);
        log.push("R10:ok".to_owned());

        // R11: Valid multi-blocker damage assignment in declared order
        let slots = [
            BlockerDamageSlot {
                blocker_id: o(1),
                lethal_needed: 2,
            },
            BlockerDamageSlot {
                blocker_id: o(2),
                lethal_needed: 3,
            },
        ];
        assert!(validate_multiblocker_damage_assignment(5, false, &slots, &[2, 3], 0).is_ok());
        log.push("R11:ok".to_owned());

        // R12: Multi-blocker order violation rejected when first blocker gets sub-lethal
        assert_eq!(
            validate_multiblocker_damage_assignment(5, false, &slots, &[1, 4], 0),
            Err(DamageAssignmentError::OrderViolation {
                blocker_id: o(1),
                needed: 2,
                assigned: 1,
            })
        );
        log.push("R12:ok".to_owned());

        // R13: Trample damage to defending player valid after lethal to all blockers
        assert!(validate_multiblocker_damage_assignment(7, true, &slots, &[2, 3], 2).is_ok());
        log.push("R13:ok".to_owned());

        // R14: Trample damage rejected without Trample keyword
        assert_eq!(
            validate_multiblocker_damage_assignment(7, false, &slots, &[2, 3], 2),
            Err(DamageAssignmentError::TrampleRequired { excess: 2 })
        );
        log.push("R14:ok".to_owned());

        // R15: Total damage mismatch rejected
        assert_eq!(
            validate_multiblocker_damage_assignment(6, true, &slots, &[2, 3], 0),
            Err(DamageAssignmentError::TotalMismatch {
                expected: 6,
                assigned: 5,
            })
        );
        log.push("R15:ok".to_owned());

        // R16: Trample + Deathtouch assigns 1 lethal per blocker and tramples rest
        let dt_slots = [
            BlockerDamageSlot {
                blocker_id: o(10),
                lethal_needed: 1,
            },
            BlockerDamageSlot {
                blocker_id: o(11),
                lethal_needed: 1,
            },
        ];
        assert!(validate_multiblocker_damage_assignment(6, true, &dt_slots, &[1, 1], 4).is_ok());
        log.push("R16:ok".to_owned());
    }

    log
}

#[test]
fn wave_m_64_parity_scenarios_are_deterministic() {
    let run_a = run_all_64_scenarios();
    let run_b = run_all_64_scenarios();
    assert_eq!(run_a.len(), 64);
    assert_eq!(run_a, run_b);

    let digest_a = fnv1a_64_str(&run_a.join("\n"));
    let digest_b = fnv1a_64_str(&run_b.join("\n"));
    assert_eq!(digest_a, digest_b);
    println!(
        "G167_1_STATS total={} passed={} failed=0 digest={digest_a:016x}",
        run_a.len(),
        run_a.len()
    );
}

#[test]
fn wave_m_serde_roundtrips() {
    let dur = DurabilityState {
        tap_state: TapState::Tapped,
        in_combat: false,
        marked_damage: 2,
        indestructible: true,
        regen_shields: 1,
        umbra_armors: 2,
    };
    let json = serde_json::to_string(&dur).expect("serialize durability");
    let back: DurabilityState = serde_json::from_str(&json).expect("deserialize durability");
    assert_eq!(dur, back);
}
