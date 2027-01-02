#![forbid(unsafe_code)]
//! Wave G208.2: Clean-room Comprehensive Rules audit suite covering mana pools,
//! cost pipeline, and filter-land enumeration (CR 106, 107.4, 202.3, 500.4,
//! 601.2f, 605, 903.4), zones and attachments (CR 301.5, 303.4, 400-408,
//! 704.5d/j/m/n/q), and deterministic die rolls, coin flips, choice queues, and
//! day/night transitions (CR 705, 706, 730).

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::mana::{
    Color, ColorIdentity, CostPaymentChoices, CostPipelineSpec, ManaAutoPaymentPolicy, ManaCost,
    ManaError, ManaPool, ManaSourceOption, ManaSourceSpec, ManaSpendFilter, ManaSymbol, ManaUnit,
    TRINISPHERE_MINIMUM_MANA, compute_total_cost_cr601_2f, enumerate_mana_options,
    enumerate_maximal_mana_options, mana_pool_sort_key,
};
use ef_mtg_rules::state::CounterKind;
use ef_mtg_rules::zones::{
    AttachmentError, AttachmentKind, AttachmentRegistry, AttachmentUnattachReason,
    RULE_COUNTER_ANNIHILATION, RULE_LEGEND_RULE, RULE_TOKEN_EVAPORATION, ZoneContents, ZoneKind,
    ZoneSbaError, annihilate_plus_minus_counters, apply_counter_annihilation,
    evaporate_tokens_in_zone, select_legend_rule_survivor,
};
use ef_mtg_rules::{
    ChoiceAmountQueue, DayNightState, DieRollQueue, MAX_QUEUED_OVERRIDES, ObjectId, PlayerId,
    ZoneId,
};

fn pool_with(entries: &[(ManaUnit, u32)]) -> ManaPool {
    let mut pool = ManaPool::new();
    for &(unit, amount) in entries {
        pool.add(unit, amount);
    }
    pool
}

fn m01_color_identity_wubrg_bits_and_display() -> String {
    assert!(ColorIdentity::EMPTY.is_empty());
    assert_eq!(ColorIdentity::EMPTY.to_string(), "C");
    assert_eq!(ColorIdentity::EMPTY.bits(), 0);
    let esper = ColorIdentity::from_color(Color::White)
        .union(ColorIdentity::from_color(Color::Blue))
        .union(ColorIdentity::from_color(Color::Black));
    assert_eq!(esper.to_string(), "WUB");
    assert!(ColorIdentity::from_color(Color::Blue).is_subset_of(esper));
    assert!(!ColorIdentity::from_color(Color::Red).is_subset_of(esper));
    assert_eq!(
        esper.colors().collect::<Vec<_>>(),
        vec![Color::White, Color::Blue, Color::Black]
    );
    "m01:WUB".to_owned()
}

fn m02_mana_symbol_mv_and_color_identity_all_variants() -> String {
    let cost = ManaCost::new(vec![
        ManaSymbol::Generic(2),
        ManaSymbol::Colorless,
        ManaSymbol::Colored(Color::White),
        ManaSymbol::Hybrid(Color::Blue, Color::Black),
        ManaSymbol::Phyrexian(Color::Red),
        ManaSymbol::VariableX,
    ]);
    assert_eq!(cost.mana_value(), 6);
    assert_eq!(cost.color_identity().to_string(), "WUBR");
    let taxed = cost.with_additional_generic(2);
    assert_eq!(taxed.mana_value(), 8);
    "m02:mv6:tax8".to_owned()
}

fn m03_mana_pool_add_saturating_and_step_end_empty_cr500_4() -> String {
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Green), u32::MAX - 1);
    pool.add(ManaUnit::Colored(Color::Green), 10);
    assert_eq!(pool.amount(ManaUnit::Colored(Color::Green)), u32::MAX);
    assert_eq!(pool.total(), u32::MAX);
    pool.add(ManaUnit::Colorless, 5);
    assert_eq!(pool.total(), u32::MAX);
    pool.empty_on_step_end();
    assert!(pool.is_empty());
    "m03:sat_empty".to_owned()
}

fn m04_spend_cost_atomic_failure_preserves_pool() -> String {
    let mut pool = pool_with(&[
        (ManaUnit::Colored(Color::White), 1),
        (ManaUnit::Colorless, 2),
    ]);
    let before = pool;
    let err = pool
        .spend_cost(&ManaCost::new(vec![
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::Blue),
        ]))
        .expect_err("missing blue must fail");
    assert_eq!(
        err,
        ManaError::InsufficientColored {
            color: Color::Blue,
            required: 1,
            available: 0,
        }
    );
    assert_eq!(pool, before);
    "m04:atomic_fail".to_owned()
}

fn m05_spend_cost_colorless_pip_not_paid_by_colored() -> String {
    let mut pool = pool_with(&[(ManaUnit::Colored(Color::Red), 3)]);
    let err = pool
        .spend_cost(&ManaCost::new(vec![ManaSymbol::Colorless]))
        .expect_err("colored mana cannot pay C");
    assert_eq!(
        err,
        ManaError::InsufficientColorless {
            required: 1,
            available: 0,
        }
    );
    assert_eq!(pool.red, 3);
    "m05:strict_c".to_owned()
}

fn m06_spend_cost_hybrid_backtracking_order_independent() -> String {
    let mut pool = pool_with(&[
        (ManaUnit::Colored(Color::White), 1),
        (ManaUnit::Colored(Color::Blue), 1),
    ]);
    let cost = ManaCost::new(vec![
        ManaSymbol::Hybrid(Color::White, Color::Blue),
        ManaSymbol::Hybrid(Color::White, Color::Black),
    ]);
    assert!(pool.spend_cost(&cost).is_ok());
    assert!(pool.is_empty());

    let mut unpayable = pool_with(&[
        (ManaUnit::Colored(Color::Red), 1),
        (ManaUnit::Colored(Color::Green), 1),
    ]);
    assert!(matches!(
        unpayable.spend_cost(&cost),
        Err(ManaError::InsufficientHybrid { .. })
    ));
    assert_eq!(unpayable.total(), 2);
    "m06:hybrid_bt".to_owned()
}

fn m07_spend_cost_overflow_fails_closed_unchanged_pool() -> String {
    let mut pool = pool_with(&[(ManaUnit::Colorless, 5)]);
    let cost = ManaCost::new(vec![ManaSymbol::Generic(u32::MAX), ManaSymbol::Generic(1)]);
    assert_eq!(pool.spend_cost(&cost), Err(ManaError::Overflow));
    assert_eq!(pool.colorless, 5);
    assert_eq!(
        pool.spend_cost_with_filter(&cost, ManaSpendFilter::AnyColor),
        Err(ManaError::Overflow)
    );
    assert_eq!(pool.colorless, 5);
    "m07:overflow_fc".to_owned()
}

fn m08_spend_filter_any_color_still_requires_colorless_pip() -> String {
    let mut no_c = pool_with(&[(ManaUnit::Colored(Color::Black), 4)]);
    let cost_with_c = ManaCost::new(vec![
        ManaSymbol::Colorless,
        ManaSymbol::Colored(Color::White),
    ]);
    assert!(!no_c.can_pay_with_filter(&cost_with_c, ManaSpendFilter::AnyColor));
    assert_eq!(
        no_c.spend_cost_with_filter(&cost_with_c, ManaSpendFilter::AnyColor),
        Err(ManaError::InsufficientColorless {
            required: 1,
            available: 0,
        })
    );
    let mut with_c = pool_with(&[
        (ManaUnit::Colorless, 1),
        (ManaUnit::Colored(Color::Black), 1),
    ]);
    assert!(
        with_c
            .spend_cost_with_filter(&cost_with_c, ManaSpendFilter::AnyColor)
            .is_ok()
    );
    assert!(with_c.is_empty());
    "m08:anycolor_c".to_owned()
}

fn m09_spend_policy_manual_vs_auto_hybrid_and_generic() -> String {
    let pool = pool_with(&[
        (ManaUnit::Colored(Color::White), 2),
        (ManaUnit::Colorless, 1),
    ]);
    let hybrid_cost = ManaCost::new(vec![ManaSymbol::Hybrid(Color::White, Color::Blue)]);
    assert!(pool.can_pay_with_policy(
        &hybrid_cost,
        ManaAutoPaymentPolicy::Auto,
        ManaSpendFilter::Strict
    ));
    assert!(!pool.can_pay_with_policy(
        &hybrid_cost,
        ManaAutoPaymentPolicy::Manual,
        ManaSpendFilter::Strict
    ));
    let exact = ManaCost::new(vec![
        ManaSymbol::Colored(Color::White),
        ManaSymbol::Generic(1),
    ]);
    assert!(pool.can_pay_with_policy(
        &exact,
        ManaAutoPaymentPolicy::Manual,
        ManaSpendFilter::Strict
    ));
    let mut pool2 = pool;
    assert_eq!(
        pool2.spend_cost_with_policy(
            &ManaCost::new(vec![ManaSymbol::Generic(2)]),
            ManaAutoPaymentPolicy::Manual,
            ManaSpendFilter::Strict
        ),
        Err(ManaError::ManualPaymentRequired)
    );
    assert_eq!(pool2, pool);
    "m09:policy".to_owned()
}

fn m10_cost_pipeline_cr601_2f_full_order_and_trinisphere_floor() -> String {
    let mut colored_red = BTreeMap::new();
    let _ = colored_red.insert(Color::White, 1);
    let spec = CostPipelineSpec {
        base_cost: ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::Blue),
        ]),
        alternative_cost: None,
        additional_costs: vec![ManaCost::new(vec![ManaSymbol::Generic(1)])],
        kicker_cost: None,
        previous_commander_casts: 1,
        cost_increasers: vec![1],
        cost_reducers_generic: vec![5],
        cost_reducers_colored: colored_red,
        minimum_total_mana: Some(TRINISPHERE_MINIMUM_MANA),
        spend_filter: ManaSpendFilter::Strict,
    };
    let computed = compute_total_cost_cr601_2f(&spec, &CostPaymentChoices::default());
    // Generic: 1 + 1 (add) + 2 (tax) + 1 (inc) - 5 (red) = 0; colored: U; floor adds 2 -> 2U.
    assert_eq!(computed.commander_tax, 2);
    assert_eq!(computed.total_reductions_colored, 1);
    assert_eq!(computed.minimum_floor_added, 2);
    assert_eq!(computed.mana_value_locked, 3);
    assert_eq!(
        computed.pre_payment_cost,
        ManaCost::new(vec![
            ManaSymbol::Generic(2),
            ManaSymbol::Colored(Color::Blue)
        ])
    );
    "m10:floor3".to_owned()
}

fn m11_cost_pipeline_phyrexian_convoke_delve_and_x_kicker() -> String {
    let spec = CostPipelineSpec {
        base_cost: ManaCost::new(vec![
            ManaSymbol::VariableX,
            ManaSymbol::Phyrexian(Color::Black),
            ManaSymbol::Colored(Color::Green),
        ]),
        alternative_cost: None,
        additional_costs: Vec::new(),
        kicker_cost: Some(ManaCost::new(vec![ManaSymbol::Generic(1)])),
        previous_commander_casts: 0,
        cost_increasers: Vec::new(),
        cost_reducers_generic: Vec::new(),
        cost_reducers_colored: BTreeMap::new(),
        minimum_total_mana: Some(TRINISPHERE_MINIMUM_MANA),
        spend_filter: ManaSpendFilter::Strict,
    };
    let choices = CostPaymentChoices {
        x_value: 2,
        kicker_count: 2,
        convoke_generic: 1,
        convoke_colors: vec![Color::Green],
        delve_count: 2,
        affinity_count: 0,
        phyrexian_life_payments: 1,
    };
    let out = compute_total_cost_cr601_2f(&spec, &choices);
    assert_eq!(out.mana_value_locked, 6);
    assert_eq!(out.phyrexian_life_paid, 1);
    assert_eq!(out.life_payment_required, 2);
    assert_eq!(out.convoke_applied, 2);
    assert_eq!(out.delve_applied, 2);
    assert_eq!(
        out.total_mana_cost,
        ManaCost::new(vec![ManaSymbol::Generic(1)])
    );
    "m11:pay6->1".to_owned()
}

fn m12_filter_land_hybrid_and_generic_enumerate_all_spend_paths() -> String {
    let hybrid_filter = vec![ManaSourceSpec {
        name: "Mystic Gate".to_owned(),
        available: true,
        options: vec![ManaSourceOption::Filter {
            input_cost: ManaCost::new(vec![ManaSymbol::Hybrid(Color::White, Color::Blue)]),
            outputs: vec![
                vec![(ManaUnit::Colored(Color::White), 2)],
                vec![
                    (ManaUnit::Colored(Color::White), 1),
                    (ManaUnit::Colored(Color::Blue), 1),
                ],
                vec![(ManaUnit::Colored(Color::Blue), 2)],
            ],
        }],
    }];
    let base = pool_with(&[
        (ManaUnit::Colored(Color::White), 1),
        (ManaUnit::Colored(Color::Blue), 1),
    ]);
    let report = enumerate_mana_options(base, &hybrid_filter);
    // Spending Blue yields {W: 3, U: 0}; spending White yields {W: 0, U: 3}.
    assert!(report.can_pay(
        &ManaCost::new(vec![
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::White),
        ]),
        ManaSpendFilter::Strict
    ));
    assert!(report.can_pay(
        &ManaCost::new(vec![
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::Blue),
        ]),
        ManaSpendFilter::Strict
    ));

    let generic_filter = vec![ManaSourceSpec {
        name: "Signet".to_owned(),
        available: true,
        options: vec![ManaSourceOption::Filter {
            input_cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
            outputs: vec![vec![(ManaUnit::Colored(Color::Red), 1)]],
        }],
    }];
    let gen_report = enumerate_maximal_mana_options(base, &generic_filter);
    assert!(gen_report.options.contains(&pool_with(&[
        (ManaUnit::Colored(Color::White), 1),
        (ManaUnit::Colored(Color::Red), 1),
    ])));
    assert!(gen_report.options.contains(&pool_with(&[
        (ManaUnit::Colored(Color::Blue), 1),
        (ManaUnit::Colored(Color::Red), 1),
    ])));
    let keys: Vec<_> = gen_report.options.iter().map(mana_pool_sort_key).collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);
    "m12:filter_all".to_owned()
}

fn z01_zone_kind_display_and_no_ante() -> String {
    let labels = [
        (ZoneKind::Library, "library"),
        (ZoneKind::Hand, "hand"),
        (ZoneKind::Battlefield, "battlefield"),
        (ZoneKind::Graveyard, "graveyard"),
        (ZoneKind::Stack, "stack"),
        (ZoneKind::Exile, "exile"),
        (ZoneKind::Command, "command"),
    ];
    for (kind, expected) in labels {
        assert_eq!(kind.to_string(), expected);
    }
    "z01:7zones".to_owned()
}

fn z02_zone_contents_library_top_bottom_and_iter_top_down() -> String {
    let mut lib = ZoneContents::new(ZoneId(1), ZoneKind::Library, Some(PlayerId(0)));
    lib.push_top(ObjectId(10));
    lib.push_top(ObjectId(20));
    lib.push_bottom(ObjectId(5));
    assert_eq!(lib.len(), 3);
    assert_eq!(lib.objects(), &[ObjectId(5), ObjectId(10), ObjectId(20)]);
    assert_eq!(
        lib.iter_top_down().collect::<Vec<_>>(),
        vec![ObjectId(20), ObjectId(10), ObjectId(5)]
    );
    assert_eq!(lib.pop_top(), Some(ObjectId(20)));
    assert_eq!(lib.pop_top(), Some(ObjectId(10)));
    assert_eq!(lib.pop_top(), Some(ObjectId(5)));
    assert_eq!(lib.pop_top(), None);
    assert!(lib.is_empty());
    "z02:lib_ord".to_owned()
}

fn z03_zone_contents_remove_first_occurrence_preserves_order() -> String {
    let mut gy = ZoneContents::new(ZoneId(2), ZoneKind::Graveyard, Some(PlayerId(1)));
    gy.push_top(ObjectId(1));
    gy.push_top(ObjectId(2));
    gy.push_top(ObjectId(1));
    gy.push_top(ObjectId(3));
    assert_eq!(gy.remove(ObjectId(1)), Some(ObjectId(1)));
    assert_eq!(gy.objects(), &[ObjectId(2), ObjectId(1), ObjectId(3)]);
    assert_eq!(gy.remove(ObjectId(99)), None);
    "z03:rem_first".to_owned()
}

fn z04_zone_ownership_vs_shared_zones() -> String {
    let hand = ZoneContents::new(ZoneId(10), ZoneKind::Hand, Some(PlayerId(2)));
    let bf = ZoneContents::new(ZoneId(11), ZoneKind::Battlefield, None);
    assert_eq!(hand.id(), ZoneId(10));
    assert_eq!(hand.kind(), ZoneKind::Hand);
    assert_eq!(hand.owner(), Some(PlayerId(2)));
    assert_eq!(bf.owner(), None);
    "z04:owner".to_owned()
}

fn z05_token_evaporation_preserves_battlefield_cr704_5d() -> String {
    let mut bf = ZoneContents::new(ZoneId(20), ZoneKind::Battlefield, None);
    bf.push_top(ObjectId(1));
    bf.push_top(ObjectId(2));
    let tokens: BTreeSet<ObjectId> = [ObjectId(2)].into_iter().collect();
    let out = evaporate_tokens_in_zone(&mut bf, &tokens);
    assert_eq!(out.rule, RULE_TOKEN_EVAPORATION);
    assert!(out.evaporated.is_empty());
    assert_eq!(out.preserved_on_battlefield, vec![ObjectId(2)]);
    assert_eq!(bf.len(), 2);
    "z05:tok_bf".to_owned()
}

fn z06_token_evaporation_all_non_battlefield_zones_preserve_cards() -> String {
    let non_bf = [
        ZoneKind::Library,
        ZoneKind::Hand,
        ZoneKind::Graveyard,
        ZoneKind::Stack,
        ZoneKind::Exile,
        ZoneKind::Command,
    ];
    let tokens: BTreeSet<ObjectId> = [ObjectId(7), ObjectId(9)].into_iter().collect();
    for (idx, kind) in non_bf.into_iter().enumerate() {
        let mut z = ZoneContents::new(ZoneId(30 + idx as u64), kind, None);
        z.push_top(ObjectId(6));
        z.push_top(ObjectId(7));
        z.push_top(ObjectId(8));
        z.push_top(ObjectId(9));
        let out = evaporate_tokens_in_zone(&mut z, &tokens);
        assert_eq!(out.evaporated, vec![ObjectId(7), ObjectId(9)]);
        assert!(out.preserved_on_battlefield.is_empty());
        assert_eq!(z.objects(), &[ObjectId(6), ObjectId(8)]);
    }
    "z06:tok_6zones".to_owned()
}

fn z07_legend_rule_survivor_dedup_and_ascending_gy_cr704_5j() -> String {
    let dups = [ObjectId(30), ObjectId(10), ObjectId(20), ObjectId(10)];
    let out = select_legend_rule_survivor(PlayerId(0), "Astral Relic", &dups, ObjectId(20))
        .expect("valid legend survivor");
    assert_eq!(out.rule, RULE_LEGEND_RULE);
    assert_eq!(out.kept_survivor, ObjectId(20));
    assert_eq!(out.sent_to_graveyard, vec![ObjectId(10), ObjectId(30)]);
    "z07:legend_ok".to_owned()
}

fn z08_legend_rule_rejects_empty_and_outsider_survivor() -> String {
    assert_eq!(
        select_legend_rule_survivor(PlayerId(0), "Relic", &[], ObjectId(1)),
        Err(ZoneSbaError::EmptyLegendGroup)
    );
    assert_eq!(
        select_legend_rule_survivor(
            PlayerId(1),
            "Relic",
            &[ObjectId(1), ObjectId(2)],
            ObjectId(9)
        ),
        Err(ZoneSbaError::InvalidLegendSurvivor {
            controller: PlayerId(1),
            name: "Relic".to_owned(),
            chosen: ObjectId(9),
        })
    );
    "z08:legend_err".to_owned()
}

fn z09_counter_annihilation_pairs_and_map_cleanup_cr704_5q() -> String {
    let o = annihilate_plus_minus_counters(5, 3);
    assert_eq!(o.rule, RULE_COUNTER_ANNIHILATION);
    assert_eq!(o.annihilated_pairs, 3);
    assert_eq!(o.remaining_plus_one, 2);
    assert_eq!(o.remaining_minus_one, 0);

    let mut map = BTreeMap::new();
    let _ = map.insert(CounterKind::PlusOnePlusOne, 4);
    let _ = map.insert(CounterKind::MinusOneMinusOne, 4);
    let _ = map.insert(CounterKind::Charge, 1);
    let res = apply_counter_annihilation(&mut map);
    assert_eq!(res.annihilated_pairs, 4);
    assert!(!map.contains_key(&CounterKind::PlusOnePlusOne));
    assert!(!map.contains_key(&CounterKind::MinusOneMinusOne));
    assert_eq!(map.get(&CounterKind::Charge), Some(&1));
    "z09:annih4".to_owned()
}

fn z10_attachment_registry_self_attach_rejected_and_reattach() -> String {
    let mut reg = AttachmentRegistry::new();
    assert_eq!(
        reg.attach(ObjectId(5), ObjectId(5), AttachmentKind::Equipment),
        Err(AttachmentError::SelfAttachment {
            object_id: ObjectId(5),
        })
    );
    assert!(
        reg.attach(ObjectId(5), ObjectId(1), AttachmentKind::Equipment)
            .is_ok()
    );
    assert!(
        reg.attach(ObjectId(5), ObjectId(2), AttachmentKind::Equipment)
            .is_ok()
    );
    assert_eq!(reg.host_of(ObjectId(5)), Some(ObjectId(2)));
    assert!(!reg.is_attached_to(ObjectId(5), ObjectId(1)));
    assert_eq!(reg.attachments_on(ObjectId(2)), vec![ObjectId(5)]);
    assert_eq!(reg.len(), 1);
    "z10:reattach".to_owned()
}

fn z11_attachment_sba_equipment_vs_aura_vs_fortification() -> String {
    let mut reg = AttachmentRegistry::new();
    let equip = ObjectId(1);
    let aura = ObjectId(2);
    let fort = ObjectId(3);
    let land = ObjectId(10);
    let gone = ObjectId(11);
    reg.attach(equip, land, AttachmentKind::Equipment).unwrap();
    reg.attach(aura, gone, AttachmentKind::Aura).unwrap();
    reg.attach(fort, land, AttachmentKind::Fortification)
        .unwrap();

    let present: BTreeSet<ObjectId> = [equip, aura, fort].into_iter().collect();
    let valid_hosts: BTreeSet<ObjectId> = [land].into_iter().collect();
    let creatures: BTreeSet<ObjectId> = BTreeSet::new();
    let empty: BTreeSet<ObjectId> = BTreeSet::new();
    let sbas = reg.check_illegal_attachments(&present, &valid_hosts, &creatures, &empty, &empty);
    assert_eq!(sbas.len(), 2);
    assert_eq!(sbas[0].reason, AttachmentUnattachReason::HostNotCreature);
    assert!(!sbas[0].move_aura_to_graveyard);
    assert_eq!(sbas[1].reason, AttachmentUnattachReason::MissingHost);
    assert!(sbas[1].move_aura_to_graveyard);
    let to_gy = reg.apply_unattach_sbas(&sbas);
    assert_eq!(to_gy, vec![aura]);
    assert_eq!(reg.len(), 1);
    assert!(reg.is_attached_to(fort, land));
    "z11:attach_sba".to_owned()
}

fn z12_attachment_sba_phased_out_and_protection_and_missing_attachment() -> String {
    let mut reg = AttachmentRegistry::new();
    let a1 = ObjectId(1);
    let a2 = ObjectId(2);
    let a3 = ObjectId(3);
    let h = ObjectId(10);
    reg.attach(a1, h, AttachmentKind::Aura).unwrap();
    reg.attach(a2, h, AttachmentKind::Aura).unwrap();
    reg.attach(a3, h, AttachmentKind::Aura).unwrap();

    let present: BTreeSet<ObjectId> = [a2, a3].into_iter().collect();
    let valid_hosts: BTreeSet<ObjectId> = [h].into_iter().collect();
    let creatures: BTreeSet<ObjectId> = [h].into_iter().collect();
    let phased: BTreeSet<ObjectId> = BTreeSet::new();
    let prot: BTreeSet<ObjectId> = [a2].into_iter().collect();
    let sbas = reg.check_illegal_attachments(&present, &valid_hosts, &creatures, &phased, &prot);
    assert_eq!(sbas[0].reason, AttachmentUnattachReason::MissingAttachment);
    assert!(!sbas[0].move_aura_to_graveyard);
    assert_eq!(sbas[1].reason, AttachmentUnattachReason::HostHasProtection);
    assert!(sbas[1].move_aura_to_graveyard);

    let phased_only: BTreeSet<ObjectId> = [h].into_iter().collect();
    let psbas = reg.check_illegal_attachments(
        &[a3].into_iter().collect(),
        &valid_hosts,
        &creatures,
        &phased_only,
        &BTreeSet::new(),
    );
    let a3_sba = psbas
        .iter()
        .find(|s| s.attachment_id == a3)
        .expect("a3 phased-out sba");
    assert_eq!(a3_sba.reason, AttachmentUnattachReason::HostPhasedOut);
    assert!(!a3_sba.move_aura_to_graveyard);
    "z12:prot_phase".to_owned()
}

fn r01_die_roll_queue_fifo_clamping_and_zero_sides() -> String {
    let mut q = DieRollQueue::new(42);
    assert_eq!(q.set_die_roll_results([0, 99, 4]), 3);
    assert_eq!(q.queued_len(), 3);
    assert_eq!(q.roll_d6(), 1);
    assert_eq!(q.roll_d20(), 20);
    assert_eq!(q.roll_die(0), 1);
    assert_eq!(q.rolls_made(), 3);
    assert_eq!(q.queued_len(), 0);
    "r01:die_clamp".to_owned()
}

fn r02_die_roll_queue_deterministic_seed_replay_and_divergence() -> String {
    let mut a = DieRollQueue::new(0x1234_5678);
    let mut b = DieRollQueue::new(0x1234_5678);
    let mut c = DieRollQueue::new(0x8765_4321);
    let seq_a: Vec<u32> = (0..10).map(|_| a.roll_d20()).collect();
    let seq_b: Vec<u32> = (0..10).map(|_| b.roll_d20()).collect();
    let seq_c: Vec<u32> = (0..10).map(|_| c.roll_d20()).collect();
    assert_eq!(seq_a, seq_b);
    assert_ne!(seq_a, seq_c);
    assert_eq!(a.seed_state(), b.seed_state());
    "r02:seed_det".to_owned()
}

fn r03_die_roll_queue_override_cap_and_clear_preserves_prng() -> String {
    let mut q = DieRollQueue::default();
    let added = q.set_die_roll_results(0..(MAX_QUEUED_OVERRIDES as u32 + 10));
    assert_eq!(added, MAX_QUEUED_OVERRIDES);
    assert!(!q.set_die_roll_result(7));
    let state_before = q.seed_state();
    q.clear_overrides();
    assert_eq!(q.queued_len(), 0);
    assert_eq!(q.seed_state(), state_before);
    "r03:die_cap".to_owned()
}

fn r04_coin_flip_overrides_and_seeded_stream_cr705() -> String {
    let mut q = DieRollQueue::new(99);
    assert_eq!(q.set_die_roll_results([0, 1, 5]), 3);
    assert!(!q.flip_coin());
    assert!(q.flip_coin());
    assert!(q.flip_coin());
    let mut q2 = DieRollQueue::new(99);
    let f1: Vec<bool> = (0..8).map(|_| q.flip_coin()).collect();
    let f2: Vec<bool> = (0..8).map(|_| q2.flip_coin()).collect();
    assert_eq!(f1, f2);
    "r04:coin_cr705".to_owned()
}

fn r05_choice_amount_queue_fifo_peek_and_fallback() -> String {
    let mut q = ChoiceAmountQueue::new();
    assert!(q.set_choice_amount(4));
    assert!(q.set_choice_amount(9));
    assert_eq!(q.peek(), Some(4));
    assert_eq!(q.queued_len(), 2);
    assert_eq!(q.take_choice_amount(), Some(4));
    assert_eq!(q.take_choice_amount_or(1), 9);
    assert_eq!(q.take_choice_amount_or(7), 7);
    assert_eq!(q.choices_consumed(), 2);
    "r05:choice_fifo".to_owned()
}

fn r06_choice_amount_queue_clamped_and_inverted_bounds() -> String {
    let mut q = ChoiceAmountQueue::new();
    assert_eq!(q.set_choice_amounts([1, 50, 5]), 3);
    assert_eq!(q.take_choice_amount_clamped(10, 3, 0), 3);
    assert_eq!(q.take_choice_amount_clamped(10, 3, 0), 10);
    assert_eq!(q.take_choice_amount_clamped(10, 3, 0), 5);
    assert_eq!(q.take_choice_amount_clamped(10, 3, 99), 10);
    "r06:choice_clamp".to_owned()
}

fn r07_choice_amount_queue_cap_and_clear() -> String {
    let mut q = ChoiceAmountQueue::new();
    let added = q.set_choice_amounts(0..(MAX_QUEUED_OVERRIDES as u32 + 5));
    assert_eq!(added, MAX_QUEUED_OVERRIDES);
    assert!(!q.set_choice_amount(1));
    q.clear();
    assert_eq!(q.queued_len(), 0);
    assert_eq!(q.peek(), None);
    "r07:choice_cap".to_owned()
}

fn r08_day_night_state_flip_and_serde_roundtrip_cr730() -> String {
    assert_eq!(DayNightState::default(), DayNightState::Neither);
    assert_eq!(DayNightState::Neither.flip(), DayNightState::Neither);
    assert_eq!(DayNightState::Day.flip(), DayNightState::Night);
    assert_eq!(DayNightState::Night.flip(), DayNightState::Day);
    let json = serde_json::to_string(&DayNightState::Night).expect("serialize");
    let decoded: DayNightState = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, DayNightState::Night);
    "r08:day_night".to_owned()
}

#[test]
fn wave_g208_2_mana_zones_random_parity_digest() {
    let tokens = [
        m01_color_identity_wubrg_bits_and_display(),
        m02_mana_symbol_mv_and_color_identity_all_variants(),
        m03_mana_pool_add_saturating_and_step_end_empty_cr500_4(),
        m04_spend_cost_atomic_failure_preserves_pool(),
        m05_spend_cost_colorless_pip_not_paid_by_colored(),
        m06_spend_cost_hybrid_backtracking_order_independent(),
        m07_spend_cost_overflow_fails_closed_unchanged_pool(),
        m08_spend_filter_any_color_still_requires_colorless_pip(),
        m09_spend_policy_manual_vs_auto_hybrid_and_generic(),
        m10_cost_pipeline_cr601_2f_full_order_and_trinisphere_floor(),
        m11_cost_pipeline_phyrexian_convoke_delve_and_x_kicker(),
        m12_filter_land_hybrid_and_generic_enumerate_all_spend_paths(),
        z01_zone_kind_display_and_no_ante(),
        z02_zone_contents_library_top_bottom_and_iter_top_down(),
        z03_zone_contents_remove_first_occurrence_preserves_order(),
        z04_zone_ownership_vs_shared_zones(),
        z05_token_evaporation_preserves_battlefield_cr704_5d(),
        z06_token_evaporation_all_non_battlefield_zones_preserve_cards(),
        z07_legend_rule_survivor_dedup_and_ascending_gy_cr704_5j(),
        z08_legend_rule_rejects_empty_and_outsider_survivor(),
        z09_counter_annihilation_pairs_and_map_cleanup_cr704_5q(),
        z10_attachment_registry_self_attach_rejected_and_reattach(),
        z11_attachment_sba_equipment_vs_aura_vs_fortification(),
        z12_attachment_sba_phased_out_and_protection_and_missing_attachment(),
        r01_die_roll_queue_fifo_clamping_and_zero_sides(),
        r02_die_roll_queue_deterministic_seed_replay_and_divergence(),
        r03_die_roll_queue_override_cap_and_clear_preserves_prng(),
        r04_coin_flip_overrides_and_seeded_stream_cr705(),
        r05_choice_amount_queue_fifo_peek_and_fallback(),
        r06_choice_amount_queue_clamped_and_inverted_bounds(),
        r07_choice_amount_queue_cap_and_clear(),
        r08_day_night_state_flip_and_serde_roundtrip_cr730(),
    ];
    let joined = tokens.join("|");
    let digest = joined.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |acc, b| {
        (acc ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3_u64)
    });
    println!("G208_2_DIGEST=0x{digest:016x} scenarios={}", tokens.len());
    assert_eq!(tokens.len(), 32);
}
