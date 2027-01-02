#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{
    BaseCharacteristics, Color, ColorIdentity, CounterKind, EffectModification, FormatRules,
    GameState, Layer, ManaCost, ManaPool, ManaSymbol, ManaUnit, ObjectId, PlayerId, PtSublayer,
    ZoneKind,
};
use ef_mtg_subgames::{
    AlternateCost, BoundedSubgameReturnStack, CastRollbackError, CostModifier,
    DEFAULT_MAX_REPLACEMENT_STEPS, DependentEffect, ManaAbilitySpec, OrderReason, OwnedCardSlot,
    PaymentOption, ReplacementChoiceOrder, ReplacementDagError, ReplacementDagNode,
    ReplacementEvent, ReplacementEventKind, ReplacementKind, ReplacementPriority, ReplacementRule,
    SubgameBoundaryError, SubgameBoundarySnapshot, SubgameBoundaryTransition, SubgameConfig,
    SubgameError, SubgameLossPenalty, SubgameSession, SubgameStackBoundsError,
    advance_bounded_step_pure, attempt_cast_with_rollback, can_push_subgame_pure,
    canonical_tiebreak_cmp_pure, compute_life_loss, compute_total_cost, evaluate_with_dependencies,
    resolve_mana_ability, resolve_parent_life_after_subgame_pure, resolve_replacement_chain,
    resolve_replacement_dag_bounded, try_pop_subgame_pure, validate_subgame_boundary,
    verify_ownership_restoration, verify_ownership_restoration_pair_pure,
};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;
const EXPECTED_DIGEST: u64 = 0x1b80_fa43_7a80_dce7;

struct Digest {
    state: u64,
}

impl Digest {
    const fn new() -> Self {
        Self { state: FNV_OFFSET }
    }

    fn byte(&mut self, b: u8) {
        self.state ^= u64::from(b);
        self.state = self.state.wrapping_mul(FNV_PRIME);
    }

    fn u64_val(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.byte(b);
        }
    }

    fn i64_val(&mut self, v: i64) {
        self.u64_val(v as u64);
    }

    fn str_val(&mut self, s: &str) {
        self.u64_val(s.len() as u64);
        for b in s.bytes() {
            self.byte(b);
        }
    }

    const fn finish(&self) -> u64 {
        self.state
    }
}

fn base_creature(object_id: ObjectId, power: i32, toughness: i32) -> BaseCharacteristics {
    BaseCharacteristics {
        object_id,
        name: "Edge Creature".to_owned(),
        controller: PlayerId(1),
        types: vec!["Creature".to_owned()],
        colors: ColorIdentity::EMPTY,
        keywords: BTreeSet::new(),
        power,
        toughness,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    }
}

fn two_player_state(p1_life: i32, p2_life: i32) -> GameState {
    let mut state = GameState::new_game(FormatRules::Standard, vec![PlayerId(1), PlayerId(2)])
        .expect("valid state");
    state.players.get_mut(&PlayerId(1)).expect("p1").life = p1_life;
    state.players.get_mut(&PlayerId(2)).expect("p2").life = p2_life;
    state
}

fn subgame_cfg(max_depth: usize, starting_life: i32, penalty: SubgameLossPenalty) -> SubgameConfig {
    SubgameConfig {
        max_depth,
        starting_life,
        penalty,
        source_spell_name: "Shahrazad".to_owned(),
    }
}

fn add_rule(
    id: u64,
    priority: ReplacementPriority,
    applies_to: ReplacementEventKind,
    kind: ReplacementKind,
) -> ReplacementRule {
    ReplacementRule {
        id,
        name: format!("R{id}"),
        priority,
        applies_to,
        kind,
    }
}

#[test]
fn g222_1_ef_mtg_subgames_24_edge_scenarios() {
    let mut d = Digest::new();
    let mut count = 0u64;

    // S01: stat_counter_delta does not prematurely cancel u32::MAX against u32::MAX - 5.
    {
        let mut base = base_creature(ObjectId(1), 2, 3);
        let _ = base.counters.insert(CounterKind::PlusOnePlusOne, u32::MAX);
        let _ = base
            .counters
            .insert(CounterKind::MinusOneMinusOne, u32::MAX - 5);
        let report = evaluate_with_dependencies(base, &[]);
        assert_eq!(report.characteristics.power, 7);
        assert_eq!(report.characteristics.toughness, 8);
        d.str_val("s01");
        d.i64_val(i64::from(report.characteristics.power));
        d.i64_val(i64::from(report.characteristics.toughness));
        count += 1;
    }

    // S02: stat_counter_delta handles negative net delta beyond i32::MAX.
    {
        let mut base = base_creature(ObjectId(2), 10, 10);
        let _ = base
            .counters
            .insert(CounterKind::PlusOnePlusOne, (i32::MAX as u32) + 1);
        let _ = base
            .counters
            .insert(CounterKind::MinusOneMinusOne, (i32::MAX as u32) + 4);
        let report = evaluate_with_dependencies(base, &[]);
        assert_eq!(report.characteristics.power, 7);
        assert_eq!(report.characteristics.toughness, 7);
        d.str_val("s02");
        d.i64_val(i64::from(report.characteristics.power));
        d.i64_val(i64::from(report.characteristics.toughness));
        count += 1;
    }

    // S03: stat_counter_delta clamps extreme positive delta to i32::MAX safely.
    {
        let mut base = base_creature(ObjectId(3), 0, 0);
        let _ = base.counters.insert(CounterKind::PlusOnePlusOne, u32::MAX);
        let _ = base.counters.insert(CounterKind::MinusOneMinusOne, 0);
        let report = evaluate_with_dependencies(base, &[]);
        assert_eq!(report.characteristics.power, i32::MAX);
        assert_eq!(report.characteristics.toughness, i32::MAX);
        d.str_val("s03");
        d.i64_val(i64::from(report.characteristics.power));
        count += 1;
    }

    // S04: stat_counter_delta clamps extreme negative delta to i32::MIN safely.
    {
        let mut base = base_creature(ObjectId(4), 0, 0);
        let _ = base
            .counters
            .insert(CounterKind::MinusOneMinusOne, u32::MAX);
        let report = evaluate_with_dependencies(base, &[]);
        assert_eq!(report.characteristics.power, i32::MIN);
        assert_eq!(report.characteristics.toughness, i32::MIN);
        d.str_val("s04");
        d.i64_val(i64::from(report.characteristics.power));
        count += 1;
    }

    // S05: CR 613.8 dependency edge overrides earlier timestamp within Layer 7c.
    {
        let base = base_creature(ObjectId(5), 1, 1);
        let effects = vec![
            DependentEffect {
                id: 1,
                label: "Later SetBase".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::SetBasePt),
                timestamp: 10,
                target: ObjectId(5),
                depends_on: vec![2],
                modification: EffectModification::SetBasePt {
                    power: 5,
                    toughness: 6,
                },
            },
            DependentEffect {
                id: 2,
                label: "Prereq SetBase".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::SetBasePt),
                timestamp: 20,
                target: ObjectId(5),
                depends_on: vec![],
                modification: EffectModification::SetBasePt {
                    power: 2,
                    toughness: 2,
                },
            },
        ];
        let report = evaluate_with_dependencies(base, &effects);
        assert_eq!(report.characteristics.applied_effect_ids, vec![2, 1]);
        assert_eq!(report.characteristics.power, 5);
        assert_eq!(report.characteristics.toughness, 6);
        assert_eq!(report.trace[0].order_reason, OrderReason::LayerOrder);
        assert_eq!(report.trace[1].order_reason, OrderReason::DependencyEdge);
        assert!(report.detected_cycles.is_empty());
        d.str_val("s05");
        d.u64_val(report.characteristics.applied_effect_ids[0]);
        d.i64_val(i64::from(report.characteristics.power));
        count += 1;
    }

    // S06: CR 613.8b mutual 2-cycle falls back deterministically to timestamp order.
    {
        let base = base_creature(ObjectId(6), 2, 2);
        let effects = vec![
            DependentEffect {
                id: 10,
                label: "A".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::ModifyPt),
                timestamp: 2,
                target: ObjectId(6),
                depends_on: vec![20],
                modification: EffectModification::ModifyPt {
                    power_delta: 1,
                    toughness_delta: 0,
                },
            },
            DependentEffect {
                id: 20,
                label: "B".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::ModifyPt),
                timestamp: 1,
                target: ObjectId(6),
                depends_on: vec![10],
                modification: EffectModification::ModifyPt {
                    power_delta: 0,
                    toughness_delta: 3,
                },
            },
        ];
        let report = evaluate_with_dependencies(base, &effects);
        assert_eq!(report.characteristics.applied_effect_ids, vec![20, 10]);
        assert_eq!(report.detected_cycles, vec![vec![10, 20]]);
        assert!(
            report
                .trace
                .iter()
                .all(|t| t.order_reason == OrderReason::TimestampFallbackCycle)
        );
        assert_eq!(report.characteristics.power, 3);
        assert_eq!(report.characteristics.toughness, 5);
        d.str_val("s06");
        d.u64_val(report.detected_cycles.len() as u64);
        d.u64_val(report.characteristics.applied_effect_ids[0]);
        count += 1;
    }

    // S07: CR 613.8 self-dependency loop is recorded as single-node cycle.
    {
        let base = base_creature(ObjectId(7), 2, 2);
        let effects = vec![DependentEffect {
            id: 77,
            label: "SelfLoop".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::ModifyPt),
            timestamp: 1,
            target: ObjectId(7),
            depends_on: vec![77],
            modification: EffectModification::ModifyPt {
                power_delta: 2,
                toughness_delta: 2,
            },
        }];
        let report = evaluate_with_dependencies(base, &effects);
        assert_eq!(report.detected_cycles, vec![vec![77]]);
        assert_eq!(
            report.trace[0].order_reason,
            OrderReason::TimestampFallbackCycle
        );
        assert_eq!(report.characteristics.power, 4);
        d.str_val("s07");
        d.i64_val(i64::from(report.characteristics.power));
        count += 1;
    }

    // S08: Counters apply strictly before Layer 7d SwitchPt, and effects on other objects are ignored.
    {
        let mut base = base_creature(ObjectId(8), 1, 4);
        let _ = base.counters.insert(CounterKind::PlusOnePlusOne, 2);
        let effects = vec![
            DependentEffect {
                id: 1,
                label: "OtherObj".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::ModifyPt),
                timestamp: 1,
                target: ObjectId(999),
                depends_on: vec![],
                modification: EffectModification::ModifyPt {
                    power_delta: 50,
                    toughness_delta: 50,
                },
            },
            DependentEffect {
                id: 2,
                label: "Switch".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::SwitchPt),
                timestamp: 2,
                target: ObjectId(8),
                depends_on: vec![],
                modification: EffectModification::SwitchPt,
            },
        ];
        let report = evaluate_with_dependencies(base, &effects);
        assert_eq!(report.characteristics.power, 6);
        assert_eq!(report.characteristics.toughness, 3);
        assert_eq!(report.characteristics.applied_effect_ids, vec![2]);
        d.str_val("s08");
        d.i64_val(i64::from(report.characteristics.power));
        d.i64_val(i64::from(report.characteristics.toughness));
        count += 1;
    }

    // S09: PhyrexianLife overpayment charges only applied symbols (matching Convoke/Delve).
    {
        let mut state = two_player_state(10, 20);
        let mut pool = ManaPool::new();
        let mut life = 10;
        let outcome = attempt_cast_with_rollback(
            &mut state,
            1,
            &mut pool,
            &[PaymentOption::PhyrexianLife { life_cost: 4 }],
            &mut life,
        )
        .expect("cast succeeds without overcharging life");
        assert_eq!(outcome.life_spent, 2);
        assert_eq!(outcome.remaining_life, 8);
        assert_eq!(life, 8);
        assert_eq!(outcome.mana_spent, 0);
        d.str_val("s09");
        d.u64_val(u64::from(outcome.life_spent));
        d.i64_val(i64::from(outcome.remaining_life));
        count += 1;
    }

    // S10: PhyrexianLife with remaining=0 and sufficient life charges 0 life.
    {
        let mut state = two_player_state(10, 20);
        let mut pool = ManaPool::new();
        let mut life = 10;
        let outcome = attempt_cast_with_rollback(
            &mut state,
            1,
            &mut pool,
            &[
                PaymentOption::Convoke {
                    tapped_creatures: 3,
                },
                PaymentOption::PhyrexianLife { life_cost: 4 },
            ],
            &mut life,
        )
        .expect("already covered by convoke");
        assert_eq!(outcome.convoked, 1);
        assert_eq!(outcome.life_spent, 0);
        assert_eq!(life, 10);
        d.str_val("s10");
        d.u64_val(u64::from(outcome.convoked));
        d.u64_val(u64::from(outcome.life_spent));
        count += 1;
    }

    // S11: PhyrexianLife still rejects offered life above available even if remaining < life_cost/2.
    {
        let mut state = two_player_state(2, 20);
        let snap = state.to_snapshot_json().expect("snap");
        let mut pool = ManaPool::new();
        let mut life = 2;
        let err = attempt_cast_with_rollback(
            &mut state,
            1,
            &mut pool,
            &[PaymentOption::PhyrexianLife { life_cost: 4 }],
            &mut life,
        )
        .expect_err("cannot offer more life than available");
        assert_eq!(
            err,
            CastRollbackError::InsufficientLife {
                life_cost: 4,
                available: 2,
            }
        );
        assert_eq!(life, 2);
        assert_eq!(state.to_snapshot_json().expect("after"), snap);
        d.str_val("s11");
        d.i64_val(i64::from(life));
        count += 1;
    }

    // S12: CR 601.2f total cost order is independent of modifier slice order (floor applied last).
    {
        let base = ManaCost::new(vec![
            ManaSymbol::Generic(2),
            ManaSymbol::Colored(Color::Blue),
        ]);
        let a = compute_total_cost(
            &base,
            &AlternateCost::Free,
            &[
                CostModifier::MinimumFloor { floor_generic: 3 },
                CostModifier::Reduction { generic: 5 },
                CostModifier::Additional { generic: 2 },
            ],
        );
        let b = compute_total_cost(
            &base,
            &AlternateCost::Free,
            &[
                CostModifier::Additional { generic: 2 },
                CostModifier::Reduction { generic: 5 },
                CostModifier::MinimumFloor { floor_generic: 3 },
            ],
        );
        // Free (0) + 2 - 5 (sat 0) -> floor 3.
        assert_eq!(a, 3);
        assert_eq!(b, 3);
        let c = compute_total_cost(
            &ManaCost::new(vec![ManaSymbol::Generic(4)]),
            &AlternateCost::Override(ManaCost::new(vec![ManaSymbol::Generic(1)])),
            &[
                CostModifier::Additional { generic: 2 },
                CostModifier::Reduction { generic: 1 },
                CostModifier::MinimumFloor { floor_generic: 1 },
            ],
        );
        assert_eq!(c, 2);
        d.str_val("s12");
        d.u64_val(u64::from(a));
        d.u64_val(u64::from(c));
        count += 1;
    }

    // S13: CR 605 mana ability resolves directly into pool and pays remaining after delve.
    {
        let mut state = two_player_state(20, 20);
        let mut pool = ManaPool::new();
        let added = resolve_mana_ability(
            &ManaAbilitySpec {
                id: 9,
                produces: vec![Color::Green, Color::Blue],
                produces_colorless: true,
            },
            &mut pool,
        );
        assert_eq!(added, 3);
        assert_eq!(pool.amount(ManaUnit::Colorless), 1);
        let mut life = 20;
        let out = attempt_cast_with_rollback(
            &mut state,
            4,
            &mut pool,
            &[
                PaymentOption::Delve { exiled_cards: 2 },
                PaymentOption::ManaPool,
            ],
            &mut life,
        )
        .expect("cast succeeds");
        assert_eq!(out.delved, 2);
        assert_eq!(out.mana_spent, 2);
        assert_eq!(out.remaining_pool.total(), 1);
        d.str_val("s13");
        d.u64_val(u64::from(added));
        d.u64_val(u64::from(out.remaining_pool.total()));
        count += 1;
    }

    // S14: InsufficientPayment without ManaPool rolls back completely.
    {
        let mut state = two_player_state(15, 20);
        let mut pool = ManaPool::new();
        pool.add(ManaUnit::Colorless, 5);
        let mut life = 15;
        let err = attempt_cast_with_rollback(
            &mut state,
            4,
            &mut pool,
            &[PaymentOption::Delve { exiled_cards: 2 }],
            &mut life,
        )
        .expect_err("no ManaPool option supplied");
        assert_eq!(
            err,
            CastRollbackError::InsufficientPayment {
                required: 4,
                covered: 2,
            }
        );
        assert_eq!(pool.total(), 5);
        d.str_val("s14");
        d.u64_val(u64::from(pool.total()));
        count += 1;
    }

    // S15: CR 614/616 replacement DAG respects SelfReplacement before General and CR 614.5 single use.
    {
        let rules = vec![
            add_rule(
                1,
                ReplacementPriority::General,
                ReplacementEventKind::AddCounters,
                ReplacementKind::DoubleCounters,
            ),
            add_rule(
                2,
                ReplacementPriority::SelfReplacement,
                ReplacementEventKind::AddCounters,
                ReplacementKind::PlusOneCounter,
            ),
            add_rule(
                1,
                ReplacementPriority::General,
                ReplacementEventKind::AddCounters,
                ReplacementKind::PlusOneCounter,
            ),
        ];
        let max_out = resolve_replacement_chain(
            ReplacementEvent::AddCounters { amount: 2 },
            &rules,
            ReplacementChoiceOrder::MaximizeFirst,
        );
        // Self id=2 runs first: 2 -> 3. Then id=1 (*2) beats id=1 (+1): 3 -> 6.
        assert_eq!(
            max_out.final_event,
            ReplacementEvent::AddCounters { amount: 6 }
        );
        assert_eq!(max_out.applied_rule_ids, vec![2, 1]);
        assert!(max_out.terminated_single_use);
        d.str_val("s15");
        d.u64_val(u64::from(u8::from(max_out.terminated_single_use)));
        d.u64_val(max_out.applied_rule_ids[0]);
        count += 1;
    }

    // S16: Zero-amount AddCounters / CreateTokens / DealDamage skip rules cleanly.
    {
        let rules = vec![
            add_rule(
                1,
                ReplacementPriority::General,
                ReplacementEventKind::AddCounters,
                ReplacementKind::PlusOneCounter,
            ),
            add_rule(
                2,
                ReplacementPriority::General,
                ReplacementEventKind::CreateTokens,
                ReplacementKind::DoubleTokens,
            ),
            add_rule(
                3,
                ReplacementPriority::General,
                ReplacementEventKind::DealDamage,
                ReplacementKind::PreventAllDamage,
            ),
        ];
        assert!(
            resolve_replacement_chain(
                ReplacementEvent::AddCounters { amount: 0 },
                &rules,
                ReplacementChoiceOrder::MaximizeFirst
            )
            .applied_rule_ids
            .is_empty()
        );
        assert!(
            resolve_replacement_chain(
                ReplacementEvent::CreateTokens { count: 0 },
                &rules,
                ReplacementChoiceOrder::MaximizeFirst
            )
            .applied_rule_ids
            .is_empty()
        );
        assert!(
            resolve_replacement_chain(
                ReplacementEvent::DealDamage { amount: 0 },
                &rules,
                ReplacementChoiceOrder::MinimizeFirst
            )
            .applied_rule_ids
            .is_empty()
        );
        d.str_val("s16");
        d.u64_val(1);
        count += 1;
    }

    // S17: MoveToGraveyard stops after first redirect (Exile vs CommandZone) by choice order.
    {
        let rules = vec![
            add_rule(
                10,
                ReplacementPriority::General,
                ReplacementEventKind::MoveToGraveyard,
                ReplacementKind::ExileInsteadOfGraveyard,
            ),
            add_rule(
                20,
                ReplacementPriority::General,
                ReplacementEventKind::MoveToGraveyard,
                ReplacementKind::RedirectToCommandZone,
            ),
        ];
        let min_out = resolve_replacement_chain(
            ReplacementEvent::MoveToGraveyard {
                object_id: ObjectId(42),
            },
            &rules,
            ReplacementChoiceOrder::MinimizeFirst,
        );
        let max_out = resolve_replacement_chain(
            ReplacementEvent::MoveToGraveyard {
                object_id: ObjectId(42),
            },
            &rules,
            ReplacementChoiceOrder::MaximizeFirst,
        );
        assert_eq!(
            min_out.final_event,
            ReplacementEvent::MoveToCommandZone {
                object_id: ObjectId(42)
            }
        );
        assert_eq!(
            max_out.final_event,
            ReplacementEvent::MoveToExile {
                object_id: ObjectId(42)
            }
        );
        d.str_val("s17");
        d.u64_val(min_out.applied_rule_ids[0]);
        d.u64_val(max_out.applied_rule_ids[0]);
        count += 1;
    }

    // S18: CR 614/616 greedy fallback above EXACT_SEARCH_RULE_LIMIT (10 rules) is deterministic.
    {
        let rules: Vec<ReplacementRule> = (1..=10u64)
            .map(|i| {
                add_rule(
                    i,
                    ReplacementPriority::General,
                    ReplacementEventKind::AddCounters,
                    if i <= 5 {
                        ReplacementKind::DoubleCounters
                    } else {
                        ReplacementKind::PlusOneCounter
                    },
                )
            })
            .collect();
        let a = resolve_replacement_chain(
            ReplacementEvent::AddCounters { amount: 2 },
            &rules,
            ReplacementChoiceOrder::ByRuleId,
        );
        let b = resolve_replacement_chain(
            ReplacementEvent::AddCounters { amount: 2 },
            &rules,
            ReplacementChoiceOrder::ByRuleId,
        );
        assert_eq!(a, b);
        assert_eq!(a.final_event, ReplacementEvent::AddCounters { amount: 69 });
        d.str_val("s18");
        d.u64_val(a.applied_rule_ids.len() as u64);
        d.u64_val(69);
        count += 1;
    }

    // S19: SubgameSession depth cap, deduplicated losers, library restoration, and JSON round-trip.
    {
        let mut session = SubgameSession::new();
        let parent = two_player_state(21, 1);
        let mut libs = BTreeMap::new();
        let _ = libs.insert(PlayerId(1), vec![ObjectId(101), ObjectId(102)]);
        let _ = libs.insert(PlayerId(2), vec![ObjectId(201)]);
        session
            .enter_subgame(
                subgame_cfg(1, 20, SubgameLossPenalty::HalveLifeRoundedUp),
                &parent,
                libs.clone(),
            )
            .expect("depth 1 ok");
        assert_eq!(session.current_depth(), 1);
        let active_clone = session.active_state().expect("active").clone();
        assert!(matches!(
            session.enter_subgame(
                subgame_cfg(1, 20, SubgameLossPenalty::None),
                &active_clone,
                BTreeMap::new()
            ),
            Err(SubgameError::MaxDepthExceeded {
                current_depth: 1,
                max_depth: 1
            })
        ));
        let roundtrip =
            SubgameSession::from_snapshot_json(&session.to_snapshot_json().expect("json"))
                .expect("deserialize");
        assert_eq!(roundtrip, session);

        let mut rt = roundtrip;
        let (restored, report) = rt
            .resolve_current_subgame(&[PlayerId(2), PlayerId(1), PlayerId(1)])
            .expect("resolve");
        assert_eq!(report.losers, vec![PlayerId(1), PlayerId(2)]);
        assert_eq!(report.life_deltas[&PlayerId(1)], -11);
        assert_eq!(report.life_deltas[&PlayerId(2)], -1);
        assert_eq!(restored.players[&PlayerId(1)].life, 10);
        assert_eq!(restored.players[&PlayerId(2)].life, 0);
        assert_eq!(report.returned_library_cards, 3);
        let p1_lib = restored
            .zones
            .values()
            .find(|z| z.kind() == ZoneKind::Library && z.owner() == Some(PlayerId(1)))
            .expect("p1 library");
        assert!(p1_lib.contains(ObjectId(101)));
        assert!(p1_lib.contains(ObjectId(102)));
        d.str_val("s19");
        d.i64_val(i64::from(restored.players[&PlayerId(1)].life));
        d.u64_val(report.returned_library_cards as u64);
        count += 1;
    }

    // S20: SubgameSession empty resolve fails closed; compute_life_loss handles negative/zero/fixed.
    {
        let mut session = SubgameSession::new();
        assert!(matches!(
            session.resolve_current_subgame(&[PlayerId(1)]),
            Err(SubgameError::NoActiveSubgame)
        ));
        assert_eq!(
            compute_life_loss(0, SubgameLossPenalty::HalveLifeRoundedUp),
            0
        );
        assert_eq!(
            compute_life_loss(-5, SubgameLossPenalty::HalveLifeRoundedUp),
            0
        );
        assert_eq!(
            compute_life_loss(10, SubgameLossPenalty::FixedLifeLoss(-3)),
            0
        );
        assert_eq!(
            compute_life_loss(10, SubgameLossPenalty::FixedLifeLoss(4)),
            4
        );
        assert_eq!(compute_life_loss(i32::MAX, SubgameLossPenalty::None), 0);
        d.str_val("s20");
        d.i64_val(i64::from(compute_life_loss(
            i32::MAX,
            SubgameLossPenalty::HalveLifeRoundedUp,
        )));
        count += 1;
    }

    // S21: validate_subgame_boundary blocks starter/design/ante/duplicates/leakage and permits round-trips.
    {
        let parent = SubgameBoundarySnapshot {
            parent_starter_cards: BTreeSet::from([1, 2]),
            parent_learned_designs: BTreeSet::from([10]),
            parent_ante_escrow_ids: BTreeSet::from([20]),
            parent_ownership_ids: BTreeSet::from([1, 2, 10, 20]),
        };
        assert!(matches!(
            validate_subgame_boundary(
                &parent,
                &SubgameBoundaryTransition {
                    proposed_starter_removals: vec![2],
                    ..SubgameBoundaryTransition::default()
                }
            ),
            Err(SubgameBoundaryError::StarterDeckMutationBlocked { .. })
        ));
        assert!(matches!(
            validate_subgame_boundary(
                &parent,
                &SubgameBoundaryTransition {
                    proposed_design_removals: vec![10],
                    ..SubgameBoundaryTransition::default()
                }
            ),
            Err(SubgameBoundaryError::LearnedDesignMutationBlocked { .. })
        ));
        assert!(matches!(
            validate_subgame_boundary(
                &parent,
                &SubgameBoundaryTransition {
                    proposed_ante_cross_transfers: vec![20],
                    ..SubgameBoundaryTransition::default()
                }
            ),
            Err(SubgameBoundaryError::AnteEscrowLeakageBlocked { .. })
        ));
        assert!(matches!(
            validate_subgame_boundary(
                &parent,
                &SubgameBoundaryTransition {
                    entering_ownership_ids: vec![1, 1],
                    ..SubgameBoundaryTransition::default()
                }
            ),
            Err(SubgameBoundaryError::DuplicateOwnershipId { .. })
        ));
        assert!(matches!(
            validate_subgame_boundary(
                &parent,
                &SubgameBoundaryTransition {
                    exiting_ownership_ids: vec![999],
                    ..SubgameBoundaryTransition::default()
                }
            ),
            Err(SubgameBoundaryError::CrossBoundaryCardLeakage { .. })
        ));
        let ok = validate_subgame_boundary(
            &parent,
            &SubgameBoundaryTransition {
                entering_ownership_ids: vec![1, 2],
                exiting_ownership_ids: vec![1, 2],
                ..SubgameBoundaryTransition::default()
            },
        )
        .expect("round-trip ok");
        assert!(ok.boundary_isolated);
        assert_eq!(ok.unique_ownership_count, 4);
        d.str_val("s21");
        d.u64_val(ok.unique_ownership_count as u64);
        count += 1;
    }

    // S22: resolve_replacement_dag_bounded detects duplicate, unknown dep, cycle, and step budget.
    {
        assert!(matches!(
            resolve_replacement_dag_bounded(
                &[
                    ReplacementDagNode {
                        node_id: 1,
                        priority_rank: 0,
                        depends_on: vec![],
                    },
                    ReplacementDagNode {
                        node_id: 1,
                        priority_rank: 1,
                        depends_on: vec![],
                    },
                ],
                DEFAULT_MAX_REPLACEMENT_STEPS
            ),
            Err(ReplacementDagError::DuplicateNodeId { node_id: 1 })
        ));
        assert!(matches!(
            resolve_replacement_dag_bounded(
                &[ReplacementDagNode {
                    node_id: 1,
                    priority_rank: 0,
                    depends_on: vec![42],
                }],
                DEFAULT_MAX_REPLACEMENT_STEPS
            ),
            Err(ReplacementDagError::UnknownDependency {
                node_id: 1,
                missing_dep_id: 42
            })
        ));
        assert!(matches!(
            resolve_replacement_dag_bounded(
                &[
                    ReplacementDagNode {
                        node_id: 1,
                        priority_rank: 0,
                        depends_on: vec![2],
                    },
                    ReplacementDagNode {
                        node_id: 2,
                        priority_rank: 0,
                        depends_on: vec![1],
                    },
                ],
                DEFAULT_MAX_REPLACEMENT_STEPS
            ),
            Err(ReplacementDagError::CycleDetected { .. })
        ));
        assert!(matches!(
            resolve_replacement_dag_bounded(
                &[
                    ReplacementDagNode {
                        node_id: 1,
                        priority_rank: 0,
                        depends_on: vec![],
                    },
                    ReplacementDagNode {
                        node_id: 2,
                        priority_rank: 0,
                        depends_on: vec![],
                    },
                ],
                1
            ),
            Err(ReplacementDagError::StepBudgetExceeded {
                step_count: 1,
                max_steps: 1
            })
        ));
        assert_eq!(advance_bounded_step_pure(1, 2), Some(2));
        assert_eq!(advance_bounded_step_pure(2, 2), None);
        assert_eq!(
            canonical_tiebreak_cmp_pure(0, 5, 1, 1),
            std::cmp::Ordering::Less
        );
        d.str_val("s22");
        d.u64_val(1);
        count += 1;
    }

    // S23: resolve_replacement_dag_bounded deduplicates repeated deps and sorts deterministically.
    {
        let res = resolve_replacement_dag_bounded(
            &[
                ReplacementDagNode {
                    node_id: 30,
                    priority_rank: 1,
                    depends_on: vec![10, 10, 20],
                },
                ReplacementDagNode {
                    node_id: 20,
                    priority_rank: 2,
                    depends_on: vec![],
                },
                ReplacementDagNode {
                    node_id: 10,
                    priority_rank: 1,
                    depends_on: vec![],
                },
            ],
            DEFAULT_MAX_REPLACEMENT_STEPS,
        )
        .expect("dag resolves");
        assert_eq!(res.ordered_nodes, vec![10, 20, 30]);
        assert_eq!(res.steps_taken, 3);
        d.str_val("s23");
        d.u64_val(res.ordered_nodes[0]);
        d.u64_val(res.steps_taken as u64);
        count += 1;
    }

    // S24: BoundedSubgameReturnStack + ownership bijection + pure bounds helpers.
    {
        assert!(can_push_subgame_pure(0, 0).is_err());
        assert!(can_push_subgame_pure(0, 9).is_err());
        assert!(try_pop_subgame_pure(0, 1, 1, 0, 0).is_err());
        assert!(try_pop_subgame_pure(1, 1, 2, 0, 0).is_err());
        assert!(verify_ownership_restoration_pair_pure(7, 1, 7, 1));
        assert_eq!(
            resolve_parent_life_after_subgame_pure(
                21,
                SubgameLossPenalty::HalveLifeRoundedUp,
                false
            ),
            21
        );
        assert_eq!(
            resolve_parent_life_after_subgame_pure(
                21,
                SubgameLossPenalty::HalveLifeRoundedUp,
                true
            ),
            10
        );

        let before = vec![
            OwnedCardSlot {
                card_id: 1,
                owner_seat: 0,
            },
            OwnedCardSlot {
                card_id: 2,
                owner_seat: 1,
            },
        ];
        let dup = vec![before[0], before[0]];
        let swapped = vec![
            OwnedCardSlot {
                card_id: 1,
                owner_seat: 1,
            },
            OwnedCardSlot {
                card_id: 2,
                owner_seat: 0,
            },
        ];
        assert!(matches!(
            verify_ownership_restoration(&before, &dup),
            Err(SubgameStackBoundsError::DuplicateCardId { card_id: 1 })
        ));
        assert!(matches!(
            verify_ownership_restoration(&before, &swapped),
            Err(SubgameStackBoundsError::OwnershipMismatch { card_id: 1, .. })
        ));

        let mut stack = BoundedSubgameReturnStack::new(2).expect("cap 2");
        assert_eq!(
            stack
                .push_subgame(0xabcd, 2, SubgameLossPenalty::HalveLifeRoundedUp)
                .expect("push 1"),
            1
        );
        let popped = stack
            .pop_and_restore(0xabcd, &before, &before, true)
            .expect("pop 1");
        assert!(popped.ended_by_concession);
        assert_eq!(stack.depth(), 0);
        d.str_val("s24");
        d.u64_val(u64::from(popped.depth));
        count += 1;
    }

    assert_eq!(count, 24);
    let digest = d.finish();
    eprintln!("G222_1_SUBGAMES_DIGEST={digest:#018x}");
    assert_eq!(
        digest, EXPECTED_DIGEST,
        "digest mismatch: got {digest:#018x}"
    );
}
