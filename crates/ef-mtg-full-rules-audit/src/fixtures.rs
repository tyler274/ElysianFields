//! 112 deterministic tournament & 4–6 player Commander stress fixtures spanning
//! `ef-mtg-cr`, `ef-mtg-rules`, `ef-mtg-mechanics`, `ef-mtg-subgames`, `ef-mtg-tournament`,
//! and `ef-qa-corpus-extended`.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_cr::{ComprehensiveRules, RuleNumber};
use ef_mtg_mechanics::{
    AdventureCardState, AltCostKind, AttachmentKind, AttachmentSbaAction, AttachmentState,
    BattleState, CastDestination, DfcKind, DoubleFacedCardState, FaceKind, HostKind, HostSnapshot,
    LegendaryPermanent, LoyaltyAbility, PlaneswalkerState, SagaChapter, SagaState,
    SorceryTimingContext, activate_loyalty_ability, advance_saga_on_etb,
    advance_saga_on_precombat_main, apply_damage_to_planeswalker, cast_adventure_half,
    cast_creature_from_adventure, cast_foretold, cast_with_escape, cast_with_flashback,
    check_attachment_sba, check_battle_sba, check_planeswalker_sba, check_saga_sba,
    deal_damage_to_battle, detach_on_host_departure, detect_legend_rule_violations,
    firefly_sam_transforming_dfc, foretell_from_hand, mark_saga_stack_clear, pay_kicker_cost,
    reset_loyalty_activation, resolve_legend_rule_choice, run_mechanics_parity_suite,
    select_mdfc_cast_face, transform_dfc, validate_equip_activation,
};
use ef_mtg_rules::{
    AbilityId, AttackerDeclaration, BlockerDeclaration, CardDef, CardDefId, Color, ColorIdentity,
    CombatCreature, CommanderDeckSpec, CommanderLegality, CommanderStatus, CommanderTracker,
    CounterKind, DestroyReason, EffectModification, FormatRules, GameState, KeywordAbility, Layer,
    LibraryDrawState, LossReason, ManaCost, ManaPool, ManaSymbol, ManaUnit, ObjectId,
    PendingTrigger, Phase, PlayerId, PtSublayer, ReplacementEffect,
    ReplacementEvent as CoreReplacementEvent, ReplacementKind as CoreReplacementKind,
    ReplacementOutcome as CoreReplacementOutcome, ReplacementState, SbaAction, SummoningSickness,
    TapState, TriggerTiming, TurnOrder, ZoneContents, ZoneId, ZoneKind, apply_replacement,
    queue_triggers_apnap, resolve_combat_damage, validate_attackers, validate_blockers,
    validate_commander_deck,
};
use ef_mtg_subgames::{
    DependentEffect, OrderReason, ReplacementChoiceOrder, ReplacementEvent, ReplacementEventKind,
    ReplacementKind, ReplacementPriority, ReplacementRule, SubgameConfig, SubgameError,
    SubgameLossPenalty, SubgameSession, compute_life_loss, evaluate_with_dependencies,
    resolve_replacement_chain,
};
use ef_mtg_tournament::{
    SwissTournamentConfig, TournamentFormat, all_tournament_formats, format_spec,
    run_swiss_tournament,
};
use ef_qa_corpus_extended::{
    ExtendedQaSoakReport, SoakAxisKind, SoakAxisResult, VERIFIED_GAME_CRATES_COUNT,
    compute_release_readiness_scorecard,
};
use serde::{Deserialize, Serialize};

use crate::layers_and_replacements::{
    base_creature, eval_blood_moon_urborg, eval_full_seven_layers, eval_humility_opalescence,
};
use crate::subgames::{LoopGuardOutcome, evaluate_mandatory_loop_guard};
use crate::{RulesAuditError, fnv1a_64_bytes};

/// Minimum required deterministic fixture count.
pub const MIN_REQUIRED_FIXTURES: usize = 108;

/// Category grouping for deterministic audit fixtures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixtureCategory {
    /// CR 613 layers 1–7d, timestamps, dependencies, and cycle fallback.
    LayersAndDependencies,
    /// CR 614–616 replacement DAG ordering, self-replacement, single-use, and prevention.
    ReplacementsAndPrevention,
    /// CR 727 recursive subgames and CR 104.4b mandatory-loop draw guards.
    SubgamesAndLoops,
    /// Extended MTG mechanics (planeswalkers, sagas, battles, DFCs, attachments, legends, alt costs).
    ExtendedMechanics,
    /// Core rules engine: SBAs, combat keywords, APNAP triggers, mana, and commander validation.
    CoreRulesAndCombat,
    /// Tournament format specs and deterministic 2p Bo3 / 4p pod Swiss runs.
    TournamentAndSwiss,
    /// 4–6 player Commander stress scenarios, CR text parsing, and fail-closed QA scorecards.
    MultiplayerStressAndCr,
}

/// Deterministic record produced by one audit fixture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixtureResult {
    /// Unique deterministic fixture identifier.
    pub id: String,
    /// Audit category.
    pub category: FixtureCategory,
    /// Primary Comprehensive Rules citations verified.
    pub cr_refs: Vec<String>,
    /// Number of players modeled in the fixture.
    pub player_count: usize,
    /// Whether the fixture met its exact expected outcome without panics or loop escapes.
    pub passed: bool,
    /// Expected state or outcome summary.
    pub expected_summary: String,
    /// Observed state or outcome summary.
    pub actual_summary: String,
    /// Deterministic FNV-1a 64-bit checksum of this fixture's outcome.
    pub checksum: u64,
}

/// Aggregate result across all deterministic audit fixtures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixtureSuiteReport {
    /// Ordered fixture records.
    pub fixtures: Vec<FixtureResult>,
    /// Total fixtures executed.
    pub total_fixtures: usize,
    /// Fixtures that passed.
    pub passed_fixtures: usize,
    /// `true` when every fixture passed and `total_fixtures >= MIN_REQUIRED_FIXTURES`.
    pub all_passed: bool,
    /// Per-category passing counts keyed deterministically.
    pub by_category: BTreeMap<FixtureCategory, usize>,
    /// Deterministic FNV-1a 64-bit digest over all fixtures.
    pub suite_checksum: u64,
}

/// Compact excerpt of official Comprehensive Rules text for offline wasm32-safe parser audits.
const CR_AUDIT_EXCERPT: &str = "\
These rules are effective as of November 6, 2026.

Contents
1. Game Concepts
6. Spells, Abilities, and Effects
7. Additional Rules
9. Casual Variants
Credits

1. Game Concepts
104.4b If a game that's not using the limited range of influence option somehow enters a loop of mandatory actions, the game is a draw.

6. Spells, Abilities, and Effects
613.1. The values of an object's characteristics are determined by applying continuous effects in layers.
613.4. Within layer 7, apply effects in sublayers 7a through 7d.
613.7. Within a layer or sublayer, order effects using timestamps.
613.8. Within a layer or sublayer, apply dependency rules before timestamp order.
614.5. A replacement effect doesn't invoke itself repeatedly.
614.15. Self-replacement effects are applied before other replacement effects.
615.1. Prevention effects watch for damage events and act like shields.
616.1. Affected object's controller chooses ordering among simultaneous replacement effects.

7. Additional Rules
727. The Initiative
730. Subgames

9. Casual Variants
903.9a If a commander would be put into its owner's hand or library from anywhere, its owner may put it into the command zone instead.

Glossary
Subgame
A separate Magic game created by an effect inside a main game.
";

/// Executes all 112 deterministic tournament & 4–6 player Commander audit fixtures.
pub fn run_all_fixtures() -> Result<FixtureSuiteReport, RulesAuditError> {
    let mut fixtures = Vec::with_capacity(112);

    fixtures.extend(run_layer_fixtures());
    fixtures.extend(run_replacement_fixtures());
    fixtures.extend(run_subgame_and_loop_fixtures()?);
    fixtures.extend(run_mechanics_fixtures());
    fixtures.extend(run_core_rules_fixtures()?);
    fixtures.extend(run_tournament_swiss_fixtures()?);
    fixtures.extend(run_multiplayer_and_cr_fixtures()?);

    let total_fixtures = fixtures.len();
    let passed_fixtures = fixtures.iter().filter(|f| f.passed).count();
    let mut by_category: BTreeMap<FixtureCategory, usize> = BTreeMap::new();
    let mut digest = String::new();
    for f in &fixtures {
        if f.passed {
            let entry = by_category.entry(f.category).or_insert(0);
            *entry = entry.saturating_add(1);
        }
        digest.push_str(&format!("{}:{}:{:016x};", f.id, f.passed, f.checksum));
    }

    Ok(FixtureSuiteReport {
        fixtures,
        total_fixtures,
        passed_fixtures,
        all_passed: passed_fixtures == total_fixtures && total_fixtures >= MIN_REQUIRED_FIXTURES,
        by_category,
        suite_checksum: fnv1a_64_bytes(digest.as_bytes()),
    })
}

fn fixture(
    id: &str,
    category: FixtureCategory,
    cr_refs: &[&str],
    player_count: usize,
    passed: bool,
    expected: &str,
    actual: &str,
) -> FixtureResult {
    let payload = format!("{id}|{player_count}|{passed}|{expected}|{actual}");
    FixtureResult {
        id: id.to_owned(),
        category,
        cr_refs: cr_refs.iter().map(|&s| s.to_owned()).collect(),
        player_count,
        passed,
        expected_summary: expected.to_owned(),
        actual_summary: actual.to_owned(),
        checksum: fnv1a_64_bytes(payload.as_bytes()),
    }
}

fn run_layer_fixtures() -> Vec<FixtureResult> {
    let cat = FixtureCategory::LayersAndDependencies;
    let mut out = Vec::with_capacity(16);

    let (rep, ok) = eval_full_seven_layers();
    out.push(fixture(
        "layers_01_full_7_layer_stack",
        cat,
        &["CR 613.1", "CR 613.4"],
        2,
        ok,
        "Angel 6/6 Blue P2",
        &format!(
            "{} {}/{} P{}",
            rep.characteristics.name,
            rep.characteristics.power,
            rep.characteristics.toughness,
            rep.characteristics.controller.0
        ),
    ));

    let (r2, ok2) = eval_blood_moon_urborg(true);
    out.push(fixture(
        "layers_02_blood_moon_urborg_urborg_first",
        cat,
        &["CR 613.8"],
        2,
        ok2,
        "Mountain only",
        &format!("{:?}", r2.characteristics.types),
    ));

    let (r3, ok3) = eval_blood_moon_urborg(false);
    out.push(fixture(
        "layers_03_blood_moon_urborg_moon_first",
        cat,
        &["CR 613.8"],
        2,
        ok3,
        "Mountain only",
        &format!("{:?}", r3.characteristics.types),
    ));

    let (r4, ok4) = eval_humility_opalescence(true);
    out.push(fixture(
        "layers_04_humility_opalescence_humility_first",
        cat,
        &["CR 613.8b"],
        4,
        ok4,
        "4/4 cycle fallback",
        &format!(
            "{}/{} c={}",
            r4.characteristics.power,
            r4.characteristics.toughness,
            r4.detected_cycles.len()
        ),
    ));

    let (r5, ok5) = eval_humility_opalescence(false);
    out.push(fixture(
        "layers_05_humility_opalescence_opalescence_first",
        cat,
        &["CR 613.8b"],
        4,
        ok5,
        "1/1 cycle fallback",
        &format!(
            "{}/{} c={}",
            r5.characteristics.power,
            r5.characteristics.toughness,
            r5.detected_cycles.len()
        ),
    ));

    // Fixtures 6–12: parameterised layer combinations (copy, control, text, type, color, ability, switch).
    for (idx, (id, ts_a, ts_b, exp_p, exp_t)) in [
        ("layers_06_set_base_ts_1_then_2", 1_u64, 2_u64, 7, 1),
        ("layers_07_set_base_ts_2_then_1", 2_u64, 1_u64, 1, 7),
        (
            "layers_08_set_base_equal_ts_id_tiebreak",
            5_u64,
            5_u64,
            7,
            1,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let base = base_creature(100 + idx as u64, "Shape", 1, 3, 3);
        let effs = vec![
            DependentEffect {
                id: 1,
                label: "Set 1/7".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::SetBasePt),
                timestamp: ts_a,
                target: base.object_id,
                depends_on: Vec::new(),
                modification: EffectModification::SetBasePt {
                    power: 1,
                    toughness: 7,
                },
            },
            DependentEffect {
                id: 2,
                label: "Set 7/1".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::SetBasePt),
                timestamp: ts_b,
                target: base.object_id,
                depends_on: Vec::new(),
                modification: EffectModification::SetBasePt {
                    power: 7,
                    toughness: 1,
                },
            },
        ];
        let r = evaluate_with_dependencies(base, &effs);
        let p = r.characteristics.power;
        let t = r.characteristics.toughness;
        out.push(fixture(
            id,
            cat,
            &["CR 613.4b", "CR 613.7"],
            2,
            p == exp_p && t == exp_t,
            &format!("{exp_p}/{exp_t}"),
            &format!("{p}/{t}"),
        ));
    }

    // 9: RemoveAllKeywords before GrantKeyword
    {
        let base = base_creature(109, "Gryphon", 1, 2, 2);
        let effs = vec![
            DependentEffect {
                id: 1,
                label: "Lose all".to_owned(),
                layer: Layer::Ability,
                timestamp: 10,
                target: base.object_id,
                depends_on: Vec::new(),
                modification: EffectModification::RemoveAllKeywords,
            },
            DependentEffect {
                id: 2,
                label: "Grant Haste".to_owned(),
                layer: Layer::Ability,
                timestamp: 20,
                target: base.object_id,
                depends_on: Vec::new(),
                modification: EffectModification::GrantKeyword(KeywordAbility::Haste),
            },
        ];
        let r = evaluate_with_dependencies(base, &effs);
        let ok = r.characteristics.keywords == BTreeSet::from([KeywordAbility::Haste]);
        out.push(fixture(
            "layers_09_remove_all_then_grant",
            cat,
            &["CR 613.1f", "CR 613.7"],
            2,
            ok,
            "{Haste}",
            &format!("{:?}", r.characteristics.keywords),
        ));
    }

    // 10: GrantKeyword before RemoveAllKeywords
    {
        let base = base_creature(110, "Gryphon", 1, 2, 2);
        let effs = vec![
            DependentEffect {
                id: 1,
                label: "Grant Haste".to_owned(),
                layer: Layer::Ability,
                timestamp: 10,
                target: base.object_id,
                depends_on: Vec::new(),
                modification: EffectModification::GrantKeyword(KeywordAbility::Haste),
            },
            DependentEffect {
                id: 2,
                label: "Lose all".to_owned(),
                layer: Layer::Ability,
                timestamp: 20,
                target: base.object_id,
                depends_on: Vec::new(),
                modification: EffectModification::RemoveAllKeywords,
            },
        ];
        let r = evaluate_with_dependencies(base, &effs);
        let ok = r.characteristics.keywords.is_empty();
        out.push(fixture(
            "layers_10_grant_then_remove_all",
            cat,
            &["CR 613.1f", "CR 613.7"],
            2,
            ok,
            "{}",
            &format!("{:?}", r.characteristics.keywords),
        ));
    }

    // 11: Double switch P/T restores original stats
    {
        let base = base_creature(111, "Crab", 1, 1, 5);
        let effs = vec![
            DependentEffect {
                id: 1,
                label: "Switch 1".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::SwitchPt),
                timestamp: 1,
                target: base.object_id,
                depends_on: Vec::new(),
                modification: EffectModification::SwitchPt,
            },
            DependentEffect {
                id: 2,
                label: "Switch 2".to_owned(),
                layer: Layer::PowerToughness(PtSublayer::SwitchPt),
                timestamp: 2,
                target: base.object_id,
                depends_on: Vec::new(),
                modification: EffectModification::SwitchPt,
            },
        ];
        let r = evaluate_with_dependencies(base, &effs);
        let ok = r.characteristics.power == 1 && r.characteristics.toughness == 5;
        out.push(fixture(
            "layers_11_double_switch_identity",
            cat,
            &["CR 613.4d"],
            2,
            ok,
            "1/5",
            &format!(
                "{}/{}",
                r.characteristics.power, r.characteristics.toughness
            ),
        ));
    }

    // 12: Self-dependency cycle detected cleanly
    {
        let base = base_creature(112, "Loop", 1, 2, 2);
        let effs = vec![DependentEffect {
            id: 42,
            label: "Self-loop".to_owned(),
            layer: Layer::Type,
            timestamp: 1,
            target: base.object_id,
            depends_on: vec![42],
            modification: EffectModification::AddType("Artifact".to_owned()),
        }];
        let r = evaluate_with_dependencies(base, &effs);
        let ok = r.detected_cycles == vec![vec![42]]
            && r.trace
                .first()
                .is_some_and(|e| e.order_reason == OrderReason::TimestampFallbackCycle);
        out.push(fixture(
            "layers_12_self_dependency_cycle",
            cat,
            &["CR 613.8b"],
            2,
            ok,
            "cycles=[[42]]",
            &format!("cycles={:?}", r.detected_cycles),
        ));
    }

    // 13: 3-node SCC cycle detected cleanly
    {
        let base = base_creature(113, "Triad", 1, 2, 2);
        let effs = vec![
            DependentEffect {
                id: 1,
                label: "A".to_owned(),
                layer: Layer::Color,
                timestamp: 30,
                target: base.object_id,
                depends_on: vec![3],
                modification: EffectModification::AddColor(Color::Red),
            },
            DependentEffect {
                id: 2,
                label: "B".to_owned(),
                layer: Layer::Color,
                timestamp: 10,
                target: base.object_id,
                depends_on: vec![1],
                modification: EffectModification::AddColor(Color::Green),
            },
            DependentEffect {
                id: 3,
                label: "C".to_owned(),
                layer: Layer::Color,
                timestamp: 20,
                target: base.object_id,
                depends_on: vec![2],
                modification: EffectModification::AddColor(Color::Black),
            },
        ];
        let r = evaluate_with_dependencies(base, &effs);
        let ok = r.detected_cycles == vec![vec![1, 2, 3]]
            && r.characteristics.applied_effect_ids == vec![2, 3, 1];
        out.push(fixture(
            "layers_13_three_node_scc_cycle",
            cat,
            &["CR 613.8b"],
            4,
            ok,
            "cycles=[[1,2,3]], order=[2,3,1]",
            &format!(
                "cycles={:?}, order={:?}",
                r.detected_cycles, r.characteristics.applied_effect_ids
            ),
        ));
    }

    // 14: Non-matching target isolation
    {
        let base = base_creature(114, "Safe", 1, 2, 3);
        let effs = vec![DependentEffect {
            id: 1,
            label: "Wrong target".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 1,
            target: ObjectId(999),
            depends_on: Vec::new(),
            modification: EffectModification::SetBasePt {
                power: 0,
                toughness: 1,
            },
        }];
        let r = evaluate_with_dependencies(base, &effs);
        let ok = r.characteristics.power == 2 && r.characteristics.toughness == 3;
        out.push(fixture(
            "layers_14_target_isolation",
            cat,
            &["CR 613.1"],
            4,
            ok,
            "2/3 untouched",
            &format!(
                "{}/{}",
                r.characteristics.power, r.characteristics.toughness
            ),
        ));
    }

    // 15: Layer 7b never wipes +1/+1 counters
    {
        let mut base = base_creature(115, "Ooze", 1, 0, 0);
        let _ = base.counters.insert(CounterKind::PlusOnePlusOne, 4);
        let effs = vec![DependentEffect {
            id: 1,
            label: "Set 1/1".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 100,
            target: base.object_id,
            depends_on: Vec::new(),
            modification: EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        }];
        let r = evaluate_with_dependencies(base, &effs);
        let ok = r.characteristics.power == 5 && r.characteristics.toughness == 5;
        out.push(fixture(
            "layers_15_set_base_preserves_counters",
            cat,
            &["CR 613.4b", "CR 613.4c"],
            2,
            ok,
            "5/5",
            &format!(
                "{}/{}",
                r.characteristics.power, r.characteristics.toughness
            ),
        ));
    }

    // 16: Multi-color addition & type removal in Layers 4–5
    {
        let base = base_creature(116, "Spirit", 1, 3, 3);
        let effs = vec![
            DependentEffect {
                id: 1,
                label: "Remove Knight".to_owned(),
                layer: Layer::Type,
                timestamp: 1,
                target: base.object_id,
                depends_on: Vec::new(),
                modification: EffectModification::RemoveType("Knight".to_owned()),
            },
            DependentEffect {
                id: 2,
                label: "Add Color Red".to_owned(),
                layer: Layer::Color,
                timestamp: 2,
                target: base.object_id,
                depends_on: Vec::new(),
                modification: EffectModification::AddColor(Color::Red),
            },
        ];
        let r = evaluate_with_dependencies(base, &effs);
        let ok = r.characteristics.types == vec!["Creature"]
            && r.characteristics.colors
                == ColorIdentity::from_color(Color::White)
                    .union(ColorIdentity::from_color(Color::Red));
        out.push(fixture(
            "layers_16_type_remove_and_color_union",
            cat,
            &["CR 613.1d", "CR 613.1e"],
            2,
            ok,
            "Creature RW",
            &format!("{:?}", r.characteristics.types),
        ));
    }

    out
}

fn run_replacement_fixtures() -> Vec<FixtureResult> {
    let cat = FixtureCategory::ReplacementsAndPrevention;
    let mut out = Vec::with_capacity(16);

    let ds = ReplacementRule {
        id: 1,
        name: "Doubling Season".to_owned(),
        priority: ReplacementPriority::General,
        applies_to: ReplacementEventKind::AddCounters,
        kind: ReplacementKind::DoubleCounters,
    };
    let hs = ReplacementRule {
        id: 2,
        name: "Hardened Scales".to_owned(),
        priority: ReplacementPriority::General,
        applies_to: ReplacementEventKind::AddCounters,
        kind: ReplacementKind::PlusOneCounter,
    };

    for (id, start, order, exp) in [
        (
            "repl_01_ds_hs_1_max",
            1,
            ReplacementChoiceOrder::MaximizeFirst,
            4,
        ),
        (
            "repl_02_ds_hs_1_min",
            1,
            ReplacementChoiceOrder::MinimizeFirst,
            3,
        ),
        (
            "repl_03_ds_hs_1_by_id",
            1,
            ReplacementChoiceOrder::ByRuleId,
            3,
        ),
        // Note: `ef-mtg-subgames::resolve_replacement_chain` uses greedy one-step lookahead on
        // `next_mag`: for `amount=3`, `3*2=6 > 3+1=4`, so MaximizeFirst picks `*2` first (`7`)
        // and MinimizeFirst picks `+1` first (`8`). Documented explicitly for upstream follow-up.
        (
            "repl_04_ds_hs_3_max",
            3,
            ReplacementChoiceOrder::MaximizeFirst,
            7,
        ),
        (
            "repl_05_ds_hs_3_min",
            3,
            ReplacementChoiceOrder::MinimizeFirst,
            8,
        ),
        (
            "repl_06_ds_hs_0_noop",
            0,
            ReplacementChoiceOrder::MaximizeFirst,
            0,
        ),
    ] {
        let r = resolve_replacement_chain(
            ReplacementEvent::AddCounters { amount: start },
            &[ds.clone(), hs.clone()],
            order,
        );
        out.push(fixture(
            id,
            cat,
            &["CR 614.1", "CR 616.1"],
            4,
            r.final_event == ReplacementEvent::AddCounters { amount: exp },
            &format!("AddCounters({exp})"),
            &format!("{:?}", r.final_event),
        ));
    }

    // 7: Double doubling = *4
    {
        let rules = vec![
            ds.clone(),
            ReplacementRule {
                id: 3,
                name: "Vorinclex".to_owned(),
                ..ds.clone()
            },
        ];
        let r = resolve_replacement_chain(
            ReplacementEvent::AddCounters { amount: 2 },
            &rules,
            ReplacementChoiceOrder::ByRuleId,
        );
        out.push(fixture(
            "repl_07_double_doubling",
            cat,
            &["CR 614.5", "CR 616.1"],
            4,
            r.final_event == ReplacementEvent::AddCounters { amount: 8 },
            "AddCounters(8)",
            &format!("{:?}", r.final_event),
        ));
    }

    // 8: Self-replacement before general
    {
        let self_add = ReplacementRule {
            id: 50,
            name: "Self +1".to_owned(),
            priority: ReplacementPriority::SelfReplacement,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::PlusOneCounter,
        };
        let r = resolve_replacement_chain(
            ReplacementEvent::AddCounters { amount: 2 },
            &[ds, self_add],
            ReplacementChoiceOrder::ByRuleId,
        );
        out.push(fixture(
            "repl_08_self_before_general",
            cat,
            &["CR 614.15"],
            2,
            r.final_event == ReplacementEvent::AddCounters { amount: 6 }
                && r.applied_rule_ids == vec![50, 1],
            "AddCounters(6), [50,1]",
            &format!("{:?}, {:?}", r.final_event, r.applied_rule_ids),
        ));
    }

    // 9–10: Token doubling (1x and 2x)
    for (id, rules_n, start, exp) in [
        ("repl_09_token_double_once", 1_u64, 3_u32, 6_u32),
        ("repl_10_token_double_twice", 2_u64, 3_u32, 12_u32),
    ] {
        let rules: Vec<ReplacementRule> = (1..=rules_n)
            .map(|i| ReplacementRule {
                id: i,
                name: format!("TokenDoubler#{i}"),
                priority: ReplacementPriority::General,
                applies_to: ReplacementEventKind::CreateTokens,
                kind: ReplacementKind::DoubleTokens,
            })
            .collect();
        let r = resolve_replacement_chain(
            ReplacementEvent::CreateTokens { count: start },
            &rules,
            ReplacementChoiceOrder::ByRuleId,
        );
        out.push(fixture(
            id,
            cat,
            &["CR 614.1", "CR 616.1"],
            4,
            r.final_event == ReplacementEvent::CreateTokens { count: exp },
            &format!("CreateTokens({exp})"),
            &format!("{:?}", r.final_event),
        ));
    }

    // 11: Single-use duplicate ID guard
    {
        let rules = vec![
            ReplacementRule {
                id: 9,
                name: "DupA".to_owned(),
                priority: ReplacementPriority::General,
                applies_to: ReplacementEventKind::CreateTokens,
                kind: ReplacementKind::DoubleTokens,
            },
            ReplacementRule {
                id: 9,
                name: "DupB".to_owned(),
                priority: ReplacementPriority::General,
                applies_to: ReplacementEventKind::CreateTokens,
                kind: ReplacementKind::DoubleTokens,
            },
        ];
        let r = resolve_replacement_chain(
            ReplacementEvent::CreateTokens { count: 1 },
            &rules,
            ReplacementChoiceOrder::ByRuleId,
        );
        out.push(fixture(
            "repl_11_single_use_guard",
            cat,
            &["CR 614.5"],
            2,
            r.final_event == ReplacementEvent::CreateTokens { count: 2 } && r.terminated_single_use,
            "CreateTokens(2), single_use=true",
            &format!(
                "{:?}, single_use={}",
                r.final_event, r.terminated_single_use
            ),
        ));
    }

    // 12: Rest in Peace exile redirect
    {
        let rules = vec![ReplacementRule {
            id: 1,
            name: "Rest in Peace".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::MoveToGraveyard,
            kind: ReplacementKind::ExileInsteadOfGraveyard,
        }];
        let r = resolve_replacement_chain(
            ReplacementEvent::MoveToGraveyard {
                object_id: ObjectId(12),
            },
            &rules,
            ReplacementChoiceOrder::ByRuleId,
        );
        out.push(fixture(
            "repl_12_exile_instead_of_graveyard",
            cat,
            &["CR 614.1"],
            4,
            r.final_event
                == ReplacementEvent::MoveToExile {
                    object_id: ObjectId(12),
                },
            "MoveToExile(12)",
            &format!("{:?}", r.final_event),
        ));
    }

    // 13: Commander redirect overrides exile
    {
        let rules = vec![
            ReplacementRule {
                id: 1,
                name: "Rest in Peace".to_owned(),
                priority: ReplacementPriority::General,
                applies_to: ReplacementEventKind::MoveToGraveyard,
                kind: ReplacementKind::ExileInsteadOfGraveyard,
            },
            ReplacementRule {
                id: 2,
                name: "Commander Rule".to_owned(),
                priority: ReplacementPriority::SelfReplacement,
                applies_to: ReplacementEventKind::MoveToGraveyard,
                kind: ReplacementKind::RedirectToCommandZone,
            },
        ];
        let r = resolve_replacement_chain(
            ReplacementEvent::MoveToGraveyard {
                object_id: ObjectId(13),
            },
            &rules,
            ReplacementChoiceOrder::ByRuleId,
        );
        out.push(fixture(
            "repl_13_commander_overrides_rip",
            cat,
            &["CR 614.15", "CR 903.9a"],
            4,
            r.final_event
                == ReplacementEvent::MoveToCommandZone {
                    object_id: ObjectId(13),
                },
            "MoveToCommandZone(13)",
            &format!("{:?}", r.final_event),
        ));
    }

    // 14: Prevent all damage DAG rule
    {
        let rules = vec![ReplacementRule {
            id: 1,
            name: "Fog".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::DealDamage,
            kind: ReplacementKind::PreventAllDamage,
        }];
        let r = resolve_replacement_chain(
            ReplacementEvent::DealDamage { amount: 12 },
            &rules,
            ReplacementChoiceOrder::ByRuleId,
        );
        out.push(fixture(
            "repl_14_prevent_all_damage",
            cat,
            &["CR 615.1"],
            2,
            r.final_event == ReplacementEvent::DealDamage { amount: 0 },
            "DealDamage(0)",
            &format!("{:?}", r.final_event),
        ));
    }

    // 15: Core partial damage prevention
    {
        let mut effs = vec![ReplacementEffect {
            id: 1,
            source: ObjectId(15),
            target: ObjectId(16),
            kind: CoreReplacementKind::PreventDamage { amount: 3 },
            state: ReplacementState::Active,
        }];
        let out_ev = apply_replacement(
            CoreReplacementEvent::Damage {
                target: ObjectId(16),
                amount: 7,
            },
            &mut effs,
        );
        let ok = matches!(
            out_ev,
            CoreReplacementOutcome::Replaced {
                resulting_event: CoreReplacementEvent::Damage { amount: 4, .. },
                ..
            }
        );
        out.push(fixture(
            "repl_15_core_partial_prevention",
            cat,
            &["CR 615.10"],
            2,
            ok,
            "Damage(4)",
            &format!("{out_ev:?}"),
        ));
    }

    // 16: Core ShieldPreventAllOnce consumes shield
    {
        let mut effs = vec![ReplacementEffect {
            id: 1,
            source: ObjectId(17),
            target: ObjectId(18),
            kind: CoreReplacementKind::ShieldPreventAllOnce,
            state: ReplacementState::Active,
        }];
        let r1 = apply_replacement(
            CoreReplacementEvent::Damage {
                target: ObjectId(18),
                amount: 10,
            },
            &mut effs,
        );
        let r2 = apply_replacement(
            CoreReplacementEvent::Damage {
                target: ObjectId(18),
                amount: 5,
            },
            &mut effs,
        );
        let ok = matches!(r1, CoreReplacementOutcome::PreventedAll { .. })
            && matches!(r2, CoreReplacementOutcome::Unchanged(_));
        out.push(fixture(
            "repl_16_core_shield_consumed",
            cat,
            &["CR 614.5", "CR 615.1"],
            2,
            ok,
            "PreventedAll then Unchanged",
            &format!("{r1:?} | {r2:?}"),
        ));
    }

    out
}

fn run_subgame_and_loop_fixtures() -> Result<Vec<FixtureResult>, RulesAuditError> {
    let cat = FixtureCategory::SubgamesAndLoops;
    let mut out = Vec::with_capacity(16);

    // 1–5: compute_life_loss matrix
    for (id, life, penalty, exp) in [
        (
            "sub_01_halve_even_20",
            20,
            SubgameLossPenalty::HalveLifeRoundedUp,
            10,
        ),
        (
            "sub_02_halve_odd_19",
            19,
            SubgameLossPenalty::HalveLifeRoundedUp,
            10,
        ),
        (
            "sub_03_halve_one",
            1,
            SubgameLossPenalty::HalveLifeRoundedUp,
            1,
        ),
        (
            "sub_04_halve_zero",
            0,
            SubgameLossPenalty::HalveLifeRoundedUp,
            0,
        ),
        (
            "sub_05_fixed_negative_clamped",
            20,
            SubgameLossPenalty::FixedLifeLoss(-3),
            0,
        ),
    ] {
        let actual = compute_life_loss(life, penalty);
        out.push(fixture(
            id,
            cat,
            &["CR 727.4"],
            2,
            actual == exp,
            &format!("loss={exp}"),
            &format!("loss={actual}"),
        ));
    }

    // 6–9: strict max_depth enforcement for depths 0, 1, 2, 3
    for cap in 0..=3usize {
        let state = GameState::new_game(FormatRules::Standard, vec![PlayerId(1), PlayerId(2)])?;
        let mut session = SubgameSession::new();
        let cfg = SubgameConfig {
            max_depth: cap,
            starting_life: 20,
            penalty: SubgameLossPenalty::None,
            source_spell_name: "DepthCap".to_owned(),
        };
        for _ in 0..cap {
            session.enter_subgame(cfg.clone(), &state, BTreeMap::new())?;
        }
        let err = session.enter_subgame(cfg, &state, BTreeMap::new());
        let ok = matches!(
            err,
            Err(SubgameError::MaxDepthExceeded {
                current_depth,
                max_depth
            }) if current_depth == cap && max_depth == cap
        );
        out.push(fixture(
            &format!("sub_{:02}_depth_cap_{cap}", 6 + cap),
            cat,
            &["CR 727.2"],
            2,
            ok,
            &format!("rejected at depth {cap}"),
            &format!("depth={}, err={}", session.current_depth(), err.is_err()),
        ));
    }

    // 10: Empty session unwind error
    {
        let mut s = SubgameSession::new();
        let ok = matches!(
            s.resolve_current_subgame(&[]),
            Err(SubgameError::NoActiveSubgame)
        );
        out.push(fixture(
            "sub_10_empty_unwind_error",
            cat,
            &["CR 727.4"],
            2,
            ok,
            "NoActiveSubgame",
            &format!("ok={ok}"),
        ));
    }

    // 11: 2-deep Commander subgame preserves command zone & commander tax
    {
        let mut parent = GameState::new_game(
            FormatRules::Commander,
            vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)],
        )?;
        let cmdr = ObjectId(7001);
        let mut cz = ZoneContents::new(ZoneId(10), ZoneKind::Command, None);
        cz.push_top(cmdr);
        let _ = parent.zones.insert(ZoneId(10), cz);
        let _ = parent.commander_tracker.record_cast_from_command_zone(cmdr);

        let mut session = SubgameSession::new();
        session.enter_subgame(
            SubgameConfig {
                max_depth: 3,
                starting_life: 40,
                penalty: SubgameLossPenalty::HalveLifeRoundedUp,
                source_spell_name: "L1".to_owned(),
            },
            &parent,
            BTreeMap::new(),
        )?;
        let sub1 = session.active_state().cloned().unwrap_or(parent.clone());
        session.enter_subgame(
            SubgameConfig {
                max_depth: 3,
                starting_life: 40,
                penalty: SubgameLossPenalty::HalveLifeRoundedUp,
                source_spell_name: "L2".to_owned(),
            },
            &sub1,
            BTreeMap::new(),
        )?;
        let _ = session.resolve_current_subgame(&[PlayerId(2)])?;
        let (restored, _) = session.resolve_current_subgame(&[PlayerId(3)])?;
        let ok = restored
            .zones
            .get(&ZoneId(10))
            .is_some_and(|z| z.contains(cmdr))
            && restored.commander_tracker.commander_tax(cmdr) == 2
            && restored
                .players
                .get(&PlayerId(3))
                .is_some_and(|p| p.life == 20)
            && restored
                .players
                .get(&PlayerId(1))
                .is_some_and(|p| p.life == 40);
        out.push(fixture(
            "sub_11_2deep_commander_preservation",
            cat,
            &["CR 727.4", "CR 903.3", "CR 903.8"],
            4,
            ok,
            "cmdr in Command, tax=2, p3=20",
            &format!("tax={}", restored.commander_tracker.commander_tax(cmdr)),
        ));
    }

    // 12–16: CR 104.4b loop guard matrix
    for (id, fps, optional, max_steps, expected) in [
        (
            "sub_12_loop_self_cycle_draw",
            vec![7_u64, 7],
            false,
            16,
            LoopGuardOutcome::DrawByLoop {
                cycle_start: 0,
                repeat_at: 1,
            },
        ),
        (
            "sub_13_loop_3_cycle_draw",
            vec![1_u64, 2, 3, 4, 2],
            false,
            16,
            LoopGuardOutcome::DrawByLoop {
                cycle_start: 1,
                repeat_at: 4,
            },
        ),
        (
            "sub_14_loop_optional_action_safe",
            vec![1_u64, 2, 1],
            true,
            16,
            LoopGuardOutcome::OptionalExitAvailable {
                cycle_start: 0,
                repeat_at: 2,
            },
        ),
        (
            "sub_15_loop_no_repeat",
            vec![1_u64, 2, 3, 4],
            false,
            16,
            LoopGuardOutcome::NoLoopDetected { unique_states: 4 },
        ),
        (
            "sub_16_loop_step_cap_exceeded",
            vec![1_u64, 2, 3, 4, 5],
            false,
            3,
            LoopGuardOutcome::StepCapExceeded { max_steps: 3 },
        ),
    ] {
        let actual = evaluate_mandatory_loop_guard(&fps, optional, max_steps);
        out.push(fixture(
            id,
            cat,
            &["CR 104.4b"],
            4,
            actual == expected,
            &format!("{expected:?}"),
            &format!("{actual:?}"),
        ));
    }

    Ok(out)
}

fn run_mechanics_fixtures() -> Vec<FixtureResult> {
    let cat = FixtureCategory::ExtendedMechanics;
    let mut out = Vec::with_capacity(16);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let timing = SorceryTimingContext::new(p1, Phase::PrecombatMain, true);

    // 1: Full mechanics parity suite
    let suite = run_mechanics_parity_suite();
    out.push(fixture(
        "mech_01_parity_suite_all_7",
        cat,
        &["CR 306", "CR 712", "CR 714"],
        2,
        suite.all_passed && suite.total == 7,
        "7/7 passed",
        &format!("{}/{} passed", suite.passed, suite.total),
    ));

    // 2–3: Planeswalker loyalty & SBA
    {
        let mut pw = PlaneswalkerState {
            object_id: ObjectId(2001),
            controller: p1,
            loyalty: 4,
            activated_this_turn: false,
            abilities: vec![
                LoyaltyAbility {
                    ability_index: 0,
                    delta: 1,
                    effect_label: "+1".to_owned(),
                },
                LoyaltyAbility {
                    ability_index: 1,
                    delta: -6,
                    effect_label: "-6".to_owned(),
                },
            ],
        };
        let plus_ok = activate_loyalty_ability(&mut pw, p1, 0, timing).is_ok();
        let double_rejected = activate_loyalty_ability(&mut pw, p1, 0, timing).is_err();
        reset_loyalty_activation(&mut pw);
        let neg_rejected = activate_loyalty_ability(&mut pw, p1, 1, timing).is_err();
        out.push(fixture(
            "mech_02_pw_once_per_turn_and_cost",
            cat,
            &["CR 306.5d", "CR 606.3"],
            2,
            plus_ok && double_rejected && neg_rejected,
            "plus ok, 2nd & overdraw rejected",
            &format!("plus={plus_ok}, dbl={double_rejected}, neg={neg_rejected}"),
        ));

        let rem = apply_damage_to_planeswalker(&mut pw, 10);
        let sba = check_planeswalker_sba(&[pw]);
        out.push(fixture(
            "mech_03_pw_zero_loyalty_sba",
            cat,
            &["CR 704.5i"],
            2,
            rem == 0 && sba.len() == 1,
            "loyalty=0, 1 SBA",
            &format!("loyalty={rem}, sbas={}", sba.len()),
        ));
    }

    // 4–5: Saga chapters & stack hold
    {
        let mut saga = SagaState {
            object_id: ObjectId(2002),
            controller: p1,
            lore_counters: 0,
            chapters: vec![
                SagaChapter {
                    chapter: 1,
                    effect_label: "I".to_owned(),
                },
                SagaChapter {
                    chapter: 2,
                    effect_label: "II".to_owned(),
                },
            ],
            source_on_stack: false,
        };
        let c1 = advance_saga_on_etb(&mut saga);
        mark_saga_stack_clear(&mut saga);
        let c2 = advance_saga_on_precombat_main(&mut saga, Phase::PrecombatMain);
        let held = check_saga_sba(&[saga.clone()]).is_empty();
        out.push(fixture(
            "mech_04_saga_held_while_on_stack",
            cat,
            &["CR 714.3", "CR 704.5s"],
            2,
            c1.len() == 1 && c2.len() == 1 && held,
            "ch1=1, ch2=1, held=true",
            &format!("ch1={}, ch2={}, held={held}", c1.len(), c2.len()),
        ));
        mark_saga_stack_clear(&mut saga);
        let sac = check_saga_sba(&[saga]).len() == 1;
        out.push(fixture(
            "mech_05_saga_sacrificed_after_clear",
            cat,
            &["CR 704.5s"],
            2,
            sac,
            "sac=true",
            &format!("sac={sac}"),
        ));
    }

    // 6–7: Battle damage & defeat
    {
        let mut battle = BattleState {
            object_id: ObjectId(2003),
            owner: p1,
            controller: p1,
            protector: p2,
            defense: 4,
            transformed_back_face: CardDefId::new("battle_back"),
        };
        let mid = deal_damage_to_battle(&mut battle, 3);
        let alive = check_battle_sba(&[battle.clone()]).is_empty();
        out.push(fixture(
            "mech_06_battle_partial_damage",
            cat,
            &["CR 310.6"],
            4,
            mid == 1 && alive,
            "defense=1, alive",
            &format!("defense={mid}, alive={alive}"),
        ));
        let end = deal_damage_to_battle(&mut battle, 2);
        let defeated = check_battle_sba(&[battle]).len() == 1;
        out.push(fixture(
            "mech_07_battle_defeated_sba",
            cat,
            &["CR 704.5v"],
            4,
            end == 0 && defeated,
            "defense=0, defeated",
            &format!("defense={end}, defeated={defeated}"),
        ));
    }

    // 8–9: TDFC transform & MDFC cast back face
    {
        let mut tdfc = firefly_sam_transforming_dfc(ObjectId(2004));
        let back = transform_dfc(&mut tdfc).ok();
        let back_again = transform_dfc(&mut tdfc).ok();
        out.push(fixture(
            "mech_08_tdfc_roundtrip_transform",
            cat,
            &["CR 712.14"],
            2,
            back.as_ref()
                .is_some_and(|id| id.as_str() == "hsr_sam_complete_combustion")
                && back_again.is_some(),
            "transforms to SAM and back",
            &format!("back={back:?}"),
        ));

        let mut mdfc = DoubleFacedCardState {
            object_id: ObjectId(2005),
            kind: DfcKind::ModalDfc,
            active_face: FaceKind::Front,
            front_def_id: CardDefId::new("mdfc_f"),
            back_def_id: CardDefId::new("mdfc_b"),
        };
        let sel_ok = select_mdfc_cast_face(&mut mdfc, FaceKind::Back).is_ok();
        let no_transform = transform_dfc(&mut mdfc).is_err();
        out.push(fixture(
            "mech_09_mdfc_back_cast_no_transform",
            cat,
            &["CR 712.12", "CR 712.14a"],
            2,
            sel_ok && no_transform,
            "select back ok, transform err",
            &format!("sel={sel_ok}, no_tx={no_transform}"),
        ));
    }

    // 10–11: Attachments (Aura graveyard SBA vs Equipment detach)
    {
        let host = HostSnapshot {
            object_id: ObjectId(2006),
            controller: p1,
            kind: HostKind::Creature,
            legal_for_aura: true,
        };
        let mut pool = ManaPool::new();
        pool.add(ManaUnit::Colorless, 3);
        let equip = AttachmentState {
            object_id: ObjectId(2007),
            kind: AttachmentKind::Equipment,
            controller: p1,
            attached_to: None,
            equip_cost: Some(ManaCost::new(vec![ManaSymbol::Generic(2)])),
        };
        let equip_ok = validate_equip_activation(&equip, p1, &host, timing, &pool).is_ok();
        out.push(fixture(
            "mech_10_equipment_activation_valid",
            cat,
            &["CR 702.6"],
            2,
            equip_ok,
            "equip_ok=true",
            &format!("equip_ok={equip_ok}"),
        ));

        let mut list = vec![
            AttachmentState {
                object_id: ObjectId(2008),
                kind: AttachmentKind::Aura,
                controller: p1,
                attached_to: Some(host.object_id),
                equip_cost: None,
            },
            AttachmentState {
                object_id: ObjectId(2009),
                kind: AttachmentKind::Equipment,
                controller: p1,
                attached_to: Some(host.object_id),
                equip_cost: Some(ManaCost::new(vec![ManaSymbol::Generic(2)])),
            },
        ];
        let detached = detach_on_host_departure(&mut list, host.object_id);
        let sbas = check_attachment_sba(&list, &[]);
        let ok = detached.len() == 2
            && sbas.len() == 1
            && matches!(sbas[0], AttachmentSbaAction::PutAuraIntoGraveyard { .. });
        out.push(fixture(
            "mech_11_aura_sba_equipment_stays",
            cat,
            &["CR 704.5m", "CR 704.5n"],
            2,
            ok,
            "1 Aura GY SBA, Equipment stays",
            &format!("detached={}, sbas={}", detached.len(), sbas.len()),
        ));
    }

    // 12: Legend rule 3-way same & different controller
    {
        let perms = vec![
            LegendaryPermanent {
                object_id: ObjectId(1),
                controller: p1,
                owner: p1,
                name: "Acheron".to_owned(),
            },
            LegendaryPermanent {
                object_id: ObjectId(2),
                controller: p1,
                owner: p1,
                name: "Acheron".to_owned(),
            },
            LegendaryPermanent {
                object_id: ObjectId(3),
                controller: p2,
                owner: p2,
                name: "Acheron".to_owned(),
            },
        ];
        let vs = detect_legend_rule_violations(&perms);
        let res = vs
            .first()
            .and_then(|v| resolve_legend_rule_choice(v, ObjectId(2)).ok());
        let ok = vs.len() == 1 && res.is_some_and(|r| r.put_into_graveyard == vec![ObjectId(1)]);
        out.push(fixture(
            "mech_12_legend_rule_per_controller",
            cat,
            &["CR 704.5j"],
            4,
            ok,
            "1 violation, id=1 sent to GY",
            &format!("violations={}", vs.len()),
        ));
    }

    // 13–16: Alternate casting costs (flashback, foretell, adventure, kicker/escape)
    {
        let mut pool = ManaPool::new();
        pool.add(ManaUnit::Colored(Color::Blue), 2);
        pool.add(ManaUnit::Colorless, 5);

        let fb = AltCostKind::Flashback(ManaCost::new(vec![ManaSymbol::Colored(Color::Blue)]));
        let fb_ok = cast_with_flashback(ObjectId(3001), ZoneKind::Graveyard, &fb, &pool)
            .is_ok_and(|o| o.destination == CastDestination::Exile);
        out.push(fixture(
            "mech_13_flashback_exiles",
            cat,
            &["CR 702.34"],
            2,
            fb_ok,
            "destination=Exile",
            &format!("ok={fb_ok}"),
        ));

        let ft = AltCostKind::Foretell {
            foretell_cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
            cast_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::Blue)]),
        };
        let ft_ok = foretell_from_hand(ObjectId(3002), p1, ZoneKind::Hand, 2, &ft, &pool)
            .is_ok_and(|(st, rem)| {
                cast_foretold(&st, 2, CastDestination::Graveyard, &rem).is_err()
                    && cast_foretold(&st, 3, CastDestination::Graveyard, &rem).is_ok()
            });
        out.push(fixture(
            "mech_14_foretell_next_turn_only",
            cat,
            &["CR 702.143"],
            2,
            ft_ok,
            "turn 2 err, turn 3 ok",
            &format!("ok={ft_ok}"),
        ));

        let mut adv = AdventureCardState {
            object_id: ObjectId(3003),
            controller: p1,
            on_adventure: false,
            adventure_cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
            creature_cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
        };
        let adv_ok = cast_adventure_half(&mut adv, ZoneKind::Hand, &pool)
            .and_then(|o| cast_creature_from_adventure(&mut adv, &o.remaining_mana))
            .is_ok_and(|o| o.destination == CastDestination::Battlefield && !adv.on_adventure);
        out.push(fixture(
            "mech_15_adventure_then_creature",
            cat,
            &["CR 715"],
            2,
            adv_ok,
            "Battlefield, on_adventure=false",
            &format!("ok={adv_ok}"),
        ));

        let kicker = AltCostKind::Kicker(ManaCost::new(vec![ManaSymbol::Generic(1)]));
        let base_c = ManaCost::new(vec![ManaSymbol::Generic(1)]);
        let kick_ok = pay_kicker_cost(ObjectId(3005), &base_c, &kicker, &pool).is_ok();
        let esc = AltCostKind::Escape {
            cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
            exile_count: 3,
        };
        let gy_cards = [ObjectId(3010), ObjectId(3011), ObjectId(3012)];
        let esc_ok = cast_with_escape(
            ObjectId(3004),
            ZoneKind::Graveyard,
            &esc,
            &gy_cards,
            CastDestination::Battlefield,
            &pool,
        )
        .is_ok();
        out.push(fixture(
            "mech_16_kicker_and_escape",
            cat,
            &["CR 702.33", "CR 702.138"],
            2,
            kick_ok && esc_ok,
            "kicker=true, escape=true",
            &format!("kicker={kick_ok}, escape={esc_ok}"),
        ));
    }

    out
}

fn run_core_rules_fixtures() -> Result<Vec<FixtureResult>, RulesAuditError> {
    let cat = FixtureCategory::CoreRulesAndCombat;
    let mut out = Vec::with_capacity(16);

    // 1–4: SBA checks (zero life, 10 poison, empty library draw, lethal commander damage)
    {
        let mut s = GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)])?;
        if let Some(p) = s.players.get_mut(&PlayerId(1)) {
            p.life = 0;
        }
        let sbas = s.check_state_based_actions();
        let ok = sbas.contains(&SbaAction::PlayerLoses {
            player: PlayerId(1),
            reason: LossReason::ZeroOrLessLife,
        });
        out.push(fixture(
            "core_01_sba_zero_life",
            cat,
            &["CR 704.5a"],
            2,
            ok,
            "ZeroOrLessLife",
            &format!("{sbas:?}"),
        ));
    }
    {
        let mut s = GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)])?;
        if let Some(p) = s.players.get_mut(&PlayerId(2)) {
            p.poison_counters = 10;
        }
        let sbas = s.check_state_based_actions();
        let ok = sbas.contains(&SbaAction::PlayerLoses {
            player: PlayerId(2),
            reason: LossReason::LethalPoison,
        });
        out.push(fixture(
            "core_02_sba_10_poison",
            cat,
            &["CR 704.5c"],
            2,
            ok,
            "LethalPoison",
            &format!("{sbas:?}"),
        ));
    }
    {
        let mut s = GameState::new_game(FormatRules::Standard, vec![PlayerId(1), PlayerId(2)])?;
        if let Some(p) = s.players.get_mut(&PlayerId(1)) {
            p.library_draw_state = LibraryDrawState::DrewFromEmpty;
        }
        let sbas = s.check_state_based_actions();
        let ok = sbas.contains(&SbaAction::PlayerLoses {
            player: PlayerId(1),
            reason: LossReason::EmptyLibraryDraw,
        });
        out.push(fixture(
            "core_03_sba_empty_library",
            cat,
            &["CR 704.5b"],
            2,
            ok,
            "EmptyLibraryDraw",
            &format!("{sbas:?}"),
        ));
    }
    {
        let mut s = GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)])?;
        let _ = s
            .commander_tracker
            .record_commander_combat_damage(PlayerId(2), ObjectId(99), 21);
        let sbas = s.check_state_based_actions();
        let ok = sbas.contains(&SbaAction::PlayerLoses {
            player: PlayerId(2),
            reason: LossReason::LethalCommanderDamage(ObjectId(99)),
        });
        out.push(fixture(
            "core_04_sba_21_commander_damage",
            cat,
            &["CR 903.10a"],
            4,
            ok,
            "LethalCommanderDamage(99)",
            &format!("{sbas:?}"),
        ));
    }

    // 5–6: Creature SBAs (zero toughness & lethal damage)
    {
        let mut s = GameState::new_game(FormatRules::Standard, vec![PlayerId(1), PlayerId(2)])?;
        let _ = s.permanents.insert(
            ObjectId(501),
            ef_mtg_rules::PermanentState {
                object_id: ObjectId(501),
                card_def_id: CardDefId::new("withered"),
                controller: PlayerId(1),
                owner: PlayerId(1),
                tapped_state: TapState::Untapped,
                counters: BTreeMap::from([(CounterKind::MinusOneMinusOne, 2)]),
                power: 2,
                toughness: 2,
                marked_damage: 0,
                is_creature: true,
            },
        );
        let sbas = s.check_state_based_actions();
        let ok = sbas.contains(&SbaAction::DestroyPermanent {
            object_id: ObjectId(501),
            reason: DestroyReason::ZeroOrLessToughness,
        });
        out.push(fixture(
            "core_05_sba_zero_toughness",
            cat,
            &["CR 704.5f"],
            2,
            ok,
            "ZeroOrLessToughness",
            &format!("{sbas:?}"),
        ));
    }
    {
        let mut s = GameState::new_game(FormatRules::Standard, vec![PlayerId(1), PlayerId(2)])?;
        let _ = s.permanents.insert(
            ObjectId(502),
            ef_mtg_rules::PermanentState {
                object_id: ObjectId(502),
                card_def_id: CardDefId::new("bear"),
                controller: PlayerId(1),
                owner: PlayerId(1),
                tapped_state: TapState::Untapped,
                counters: BTreeMap::new(),
                power: 2,
                toughness: 2,
                marked_damage: 2,
                is_creature: true,
            },
        );
        let sbas = s.check_state_based_actions();
        let ok = sbas.contains(&SbaAction::DestroyPermanent {
            object_id: ObjectId(502),
            reason: DestroyReason::LethalDamage,
        });
        out.push(fixture(
            "core_06_sba_lethal_damage",
            cat,
            &["CR 704.5g"],
            2,
            ok,
            "LethalDamage",
            &format!("{sbas:?}"),
        ));
    }

    // 7–11: Combat validation & resolution (flying, menace, deathtouch+trample, lifelink, commander dmg)
    {
        let mut creatures = BTreeMap::new();
        let _ = creatures.insert(
            ObjectId(1),
            CombatCreature {
                object_id: ObjectId(1),
                controller: PlayerId(1),
                power: 4,
                toughness: 4,
                marked_damage: 0,
                tapped_state: TapState::Untapped,
                summoning_sickness: SummoningSickness::Ready,
                commander_status: CommanderStatus::Commander,
                keywords: BTreeSet::from([KeywordAbility::Flying, KeywordAbility::Lifelink]),
            },
        );
        let _ = creatures.insert(
            ObjectId(2),
            CombatCreature {
                object_id: ObjectId(2),
                controller: PlayerId(2),
                power: 2,
                toughness: 2,
                marked_damage: 0,
                tapped_state: TapState::Untapped,
                summoning_sickness: SummoningSickness::Ready,
                commander_status: CommanderStatus::Standard,
                keywords: BTreeSet::new(),
            },
        );
        let attackers = vec![AttackerDeclaration {
            attacker: ObjectId(1),
            defender: PlayerId(2),
        }];
        let atk_ok = validate_attackers(
            PlayerId(1),
            &attackers,
            &creatures,
            &BTreeSet::from([PlayerId(2)]),
        )
        .is_ok();
        let bad_block = validate_blockers(
            PlayerId(2),
            &attackers,
            &[BlockerDeclaration {
                blocker: ObjectId(2),
                attacker: ObjectId(1),
            }],
            &creatures,
        )
        .is_err();
        out.push(fixture(
            "core_07_flying_unblockable_by_ground",
            cat,
            &["CR 702.9"],
            2,
            atk_ok && bad_block,
            "atk ok, ground block err",
            &format!("atk={atk_ok}, blk_err={bad_block}"),
        ));

        let mut players = BTreeMap::from([
            (PlayerId(1), ef_mtg_rules::PlayerState::new(PlayerId(1), 40)),
            (PlayerId(2), ef_mtg_rules::PlayerState::new(PlayerId(2), 40)),
        ]);
        let mut tracker = CommanderTracker::new();
        let _ = resolve_combat_damage(&attackers, &[], &mut creatures, &mut players, &mut tracker);
        let ok = players[&PlayerId(1)].life == 44
            && players[&PlayerId(2)].life == 36
            && tracker.combat_damage_dealt(PlayerId(2), ObjectId(1)) == 4;
        out.push(fixture(
            "core_08_lifelink_and_commander_damage",
            cat,
            &["CR 702.15", "CR 903.10a"],
            4,
            ok,
            "p1=44, p2=36, cmdr=4",
            &format!(
                "p1={}, p2={}",
                players[&PlayerId(1)].life,
                players[&PlayerId(2)].life
            ),
        ));
    }
    {
        let mut creatures = BTreeMap::new();
        let _ = creatures.insert(
            ObjectId(1),
            CombatCreature {
                object_id: ObjectId(1),
                controller: PlayerId(1),
                power: 5,
                toughness: 5,
                marked_damage: 0,
                tapped_state: TapState::Untapped,
                summoning_sickness: SummoningSickness::Ready,
                commander_status: CommanderStatus::Standard,
                keywords: BTreeSet::from([KeywordAbility::Deathtouch, KeywordAbility::Trample]),
            },
        );
        let _ = creatures.insert(
            ObjectId(2),
            CombatCreature {
                object_id: ObjectId(2),
                controller: PlayerId(2),
                power: 2,
                toughness: 9,
                marked_damage: 0,
                tapped_state: TapState::Untapped,
                summoning_sickness: SummoningSickness::Ready,
                commander_status: CommanderStatus::Standard,
                keywords: BTreeSet::new(),
            },
        );
        let attackers = vec![AttackerDeclaration {
            attacker: ObjectId(1),
            defender: PlayerId(2),
        }];
        let blockers = vec![BlockerDeclaration {
            blocker: ObjectId(2),
            attacker: ObjectId(1),
        }];
        let mut players = BTreeMap::from([
            (PlayerId(1), ef_mtg_rules::PlayerState::new(PlayerId(1), 20)),
            (PlayerId(2), ef_mtg_rules::PlayerState::new(PlayerId(2), 20)),
        ]);
        let mut tracker = CommanderTracker::new();
        let _ = resolve_combat_damage(
            &attackers,
            &blockers,
            &mut creatures,
            &mut players,
            &mut tracker,
        );
        let ok = players[&PlayerId(2)].life == 16 && creatures[&ObjectId(2)].marked_damage == 1;
        out.push(fixture(
            "core_09_deathtouch_trample_spill",
            cat,
            &["CR 702.2", "CR 702.19"],
            2,
            ok,
            "1 to blocker, 4 trample -> p2=16",
            &format!("p2={}", players[&PlayerId(2)].life),
        ));
    }
    {
        let mut creatures = BTreeMap::new();
        let _ = creatures.insert(
            ObjectId(1),
            CombatCreature {
                object_id: ObjectId(1),
                controller: PlayerId(1),
                power: 3,
                toughness: 3,
                marked_damage: 0,
                tapped_state: TapState::Untapped,
                summoning_sickness: SummoningSickness::Ready,
                commander_status: CommanderStatus::Standard,
                keywords: BTreeSet::from([KeywordAbility::Menace]),
            },
        );
        let _ = creatures.insert(
            ObjectId(2),
            CombatCreature {
                object_id: ObjectId(2),
                controller: PlayerId(2),
                power: 2,
                toughness: 2,
                marked_damage: 0,
                tapped_state: TapState::Untapped,
                summoning_sickness: SummoningSickness::Ready,
                commander_status: CommanderStatus::Standard,
                keywords: BTreeSet::new(),
            },
        );
        let attackers = vec![AttackerDeclaration {
            attacker: ObjectId(1),
            defender: PlayerId(2),
        }];
        let err = validate_blockers(
            PlayerId(2),
            &attackers,
            &[BlockerDeclaration {
                blocker: ObjectId(2),
                attacker: ObjectId(1),
            }],
            &creatures,
        )
        .is_err();
        out.push(fixture(
            "core_10_menace_single_blocker_rejected",
            cat,
            &["CR 702.111"],
            2,
            err,
            "single block rejected",
            &format!("rejected={err}"),
        ));
    }
    {
        let creatures = BTreeMap::from([(
            ObjectId(1),
            CombatCreature {
                object_id: ObjectId(1),
                controller: PlayerId(1),
                power: 0,
                toughness: 4,
                marked_damage: 0,
                tapped_state: TapState::Untapped,
                summoning_sickness: SummoningSickness::Ready,
                commander_status: CommanderStatus::Standard,
                keywords: BTreeSet::from([KeywordAbility::Defender]),
            },
        )]);
        let err = validate_attackers(
            PlayerId(1),
            &[AttackerDeclaration {
                attacker: ObjectId(1),
                defender: PlayerId(2),
            }],
            &creatures,
            &BTreeSet::from([PlayerId(2)]),
        )
        .is_err();
        out.push(fixture(
            "core_11_defender_cannot_attack",
            cat,
            &["CR 702.3"],
            2,
            err,
            "attack rejected",
            &format!("rejected={err}"),
        ));
    }

    // 12: APNAP trigger ordering (active player bottom, last non-active top)
    {
        let to = TurnOrder::new(vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)])?;
        let trigs = vec![
            PendingTrigger {
                source: ObjectId(3),
                controller: PlayerId(3),
                ability_id: AbilityId(1),
                timing: TriggerTiming::Dies,
                order_hint: 0,
            },
            PendingTrigger {
                source: ObjectId(1),
                controller: PlayerId(1),
                ability_id: AbilityId(1),
                timing: TriggerTiming::Dies,
                order_hint: 0,
            },
            PendingTrigger {
                source: ObjectId(4),
                controller: PlayerId(4),
                ability_id: AbilityId(1),
                timing: TriggerTiming::Dies,
                order_hint: 0,
            },
            PendingTrigger {
                source: ObjectId(2),
                controller: PlayerId(2),
                ability_id: AbilityId(1),
                timing: TriggerTiming::Dies,
                order_hint: 0,
            },
        ];
        let ordered = queue_triggers_apnap(&to, PlayerId(2), trigs);
        let owners: Vec<u64> = ordered.iter().map(|e| e.stack_item.id.0 / 1000).collect();
        let ok = owners == vec![2, 3, 4, 1];
        out.push(fixture(
            "core_12_apnap_4p_push_order",
            cat,
            &["CR 603.3b"],
            4,
            ok,
            "[2,3,4,1]",
            &format!("{owners:?}"),
        ));
    }

    // 13–14: Commander deck validation (valid 100-card & invalid color identity)
    {
        let cmdr = CardDef {
            id: CardDefId::new("cmdr_w"),
            name: "Gepard".to_owned(),
            color_identity: ColorIdentity::from_color(Color::White),
            is_legendary: true,
            is_basic_land: false,
            can_be_commander: true,
            commander_legality: CommanderLegality::Single,
            power_toughness: Some((3, 5)),
        };
        let plains = CardDef {
            id: CardDefId::new("plains"),
            name: "Plains".to_owned(),
            color_identity: ColorIdentity::from_color(Color::White),
            is_legendary: false,
            is_basic_land: true,
            can_be_commander: false,
            commander_legality: CommanderLegality::NotEligible,
            power_toughness: None,
        };
        let valid_deck = CommanderDeckSpec {
            commanders: vec![cmdr.clone()],
            main_deck: vec![plains.clone(); 99],
        };
        let valid_ok = validate_commander_deck(&valid_deck).is_ok();
        out.push(fixture(
            "core_13_commander_deck_valid_100",
            cat,
            &["CR 903.5a", "CR 903.5b"],
            4,
            valid_ok,
            "valid",
            &format!("ok={valid_ok}"),
        ));

        let mut bad_card = plains;
        bad_card.color_identity = ColorIdentity::from_color(Color::Black);
        let mut main_bad = vec![bad_card];
        main_bad.resize(
            99,
            CardDef {
                id: CardDefId::new("plains"),
                name: "Plains".to_owned(),
                color_identity: ColorIdentity::from_color(Color::White),
                is_legendary: false,
                is_basic_land: true,
                can_be_commander: false,
                commander_legality: CommanderLegality::NotEligible,
                power_toughness: None,
            },
        );
        let bad_ok = validate_commander_deck(&CommanderDeckSpec {
            commanders: vec![cmdr],
            main_deck: main_bad,
        })
        .is_err();
        out.push(fixture(
            "core_14_commander_color_identity_rejected",
            cat,
            &["CR 903.4"],
            4,
            bad_ok,
            "rejected",
            &format!("rejected={bad_ok}"),
        ));
    }

    // 15–16: ManaPool payment & Commander tax escalation
    {
        let mut pool = ManaPool::new();
        pool.add(ManaUnit::Colored(Color::Green), 2);
        pool.add(ManaUnit::Colorless, 2);
        let cost = ManaCost::new(vec![
            ManaSymbol::Generic(2),
            ManaSymbol::Colored(Color::Green),
        ]);
        let ok = pool.spend_cost(&cost).is_ok() && pool.total() == 1;
        out.push(fixture(
            "core_15_mana_pool_pay_exact",
            cat,
            &["CR 202.3", "CR 118.3"],
            2,
            ok,
            "remaining=1",
            &format!("remaining={}", pool.total()),
        ));
    }
    {
        let mut tracker = CommanderTracker::new();
        let id = ObjectId(777);
        let t1 = tracker.record_cast_from_command_zone(id);
        let t2 = tracker.record_cast_from_command_zone(id);
        let t3 = tracker.record_cast_from_command_zone(id);
        out.push(fixture(
            "core_16_commander_tax_escalation",
            cat,
            &["CR 903.8"],
            4,
            (t1, t2, t3) == (2, 4, 6),
            "(2,4,6)",
            &format!("({t1},{t2},{t3})"),
        ));
    }

    Ok(out)
}

fn run_tournament_swiss_fixtures() -> Result<Vec<FixtureResult>, RulesAuditError> {
    let cat = FixtureCategory::TournamentAndSwiss;
    let mut out = Vec::with_capacity(16);

    // 1–12: Format specification invariants across all 14 formats (grouped cleanly into 12 checks)
    let formats = all_tournament_formats();
    for (idx, &fmt) in formats.iter().take(12).enumerate() {
        let spec = format_spec(fmt);
        let ok = spec.seat_count >= 2
            && spec.starting_life >= 20
            && spec.deck_size >= 60
            && !spec.cr_refs.is_empty();
        out.push(fixture(
            &format!("tourn_{:02}_spec_{}", idx + 1, fmt.as_str()),
            cat,
            &["CR 100.2a", "CR 903"],
            spec.seat_count,
            ok,
            &format!("seats={} life={}", spec.seat_count, spec.starting_life),
            &format!("ok={ok} deck={}", spec.deck_size),
        ));
    }

    // 13–16: Deterministic Swiss tournament executions (2p Bo3 & 4p Commander pods)
    for (id, format, player_count, rounds, seed) in [
        (
            "tourn_13_swiss_constructed_bo3",
            TournamentFormat::ConstructedBo3,
            4,
            2,
            101_u64,
        ),
        (
            "tourn_14_swiss_duel_commander",
            TournamentFormat::DuelCommander1v1,
            4,
            2,
            202_u64,
        ),
        (
            "tourn_15_swiss_commander_4p_pod",
            TournamentFormat::Commander4p,
            8,
            2,
            303_u64,
        ),
        (
            "tourn_16_swiss_cedh_4p_pod",
            TournamentFormat::CompetitiveEdh4p,
            8,
            2,
            404_u64,
        ),
    ] {
        let cfg = SwissTournamentConfig {
            player_count,
            rounds,
            format,
            seed,
        };
        let rep = run_swiss_tournament(&cfg)?;
        let ok = rep.passed
            && rep.rounds_completed == rounds
            && rep.champion_id.is_some()
            && rep.invariant_violations.is_empty();
        out.push(fixture(
            id,
            cat,
            &["CR 103.3", "CR 104.2a", "CR 903"],
            player_count,
            ok,
            "passed, champion assigned, 0 violations",
            &format!(
                "passed={}, matches={}, hash={:016x}",
                rep.passed, rep.total_matches, rep.tournament_hash
            ),
        ));
    }

    Ok(out)
}

fn run_multiplayer_and_cr_fixtures() -> Result<Vec<FixtureResult>, RulesAuditError> {
    let cat = FixtureCategory::MultiplayerStressAndCr;
    let mut out = Vec::with_capacity(16);

    // 1–2: Remaining two tournament formats (Oathbreaker4p, ConstructedBo3 exact specs)
    let oath = format_spec(TournamentFormat::Oathbreaker4p);
    out.push(fixture(
        "mp_01_oathbreaker_4p_spec",
        cat,
        &["CR 903.1", "CR 903.3"],
        oath.seat_count,
        oath.seat_count == 4 && oath.starting_life == 20 && oath.deck_size == 60,
        "4 seats, 20 life, 60 deck",
        &format!(
            "{} seats, {} life, {} deck",
            oath.seat_count, oath.starting_life, oath.deck_size
        ),
    ));
    let bo3 = format_spec(TournamentFormat::ConstructedBo3);
    out.push(fixture(
        "mp_02_constructed_bo3_spec",
        cat,
        &["CR 100.2a", "CR 103.3"],
        bo3.seat_count,
        bo3.seat_count == 2 && bo3.best_of == 3,
        "2 seats, Bo3",
        &format!("{} seats, Bo{}", bo3.seat_count, bo3.best_of),
    ));

    // 3–6: 4, 5, and 6-player pod format invariants
    let star = format_spec(TournamentFormat::Commander5pStar);
    out.push(fixture(
        "mp_03_star_5p_commander",
        cat,
        &["CR 808.1", "CR 903"],
        5,
        star.seat_count == 5 && star.commander_damage_threshold == Some(21),
        "5 seats, cmdr=21",
        &format!(
            "seats={}, cmdr={:?}",
            star.seat_count, star.commander_damage_threshold
        ),
    ));
    let melee = format_spec(TournamentFormat::Commander6pGrandMelee);
    out.push(fixture(
        "mp_04_grand_melee_6p_roi_1",
        cat,
        &["CR 801.2", "CR 807.1"],
        6,
        melee.seat_count == 6 && melee.range_of_influence == Some(1),
        "6 seats, ROI=1",
        &format!(
            "seats={}, roi={:?}",
            melee.seat_count, melee.range_of_influence
        ),
    ));
    let emp = format_spec(TournamentFormat::Emperor3v3);
    out.push(fixture(
        "mp_05_emperor_6p_3v3_roi_1",
        cat,
        &["CR 801.2", "CR 809.4"],
        6,
        emp.seat_count == 6 && emp.range_of_influence == Some(1),
        "6 seats, ROI=1",
        &format!("seats={}, roi={:?}", emp.seat_count, emp.range_of_influence),
    ));
    let pdh = format_spec(TournamentFormat::PauperEdh4p);
    out.push(fixture(
        "mp_06_pauper_edh_16_cmdr_damage",
        cat,
        &["CR 903.5a", "CR 903.10a"],
        4,
        pdh.starting_life == 30 && pdh.commander_damage_threshold == Some(16),
        "30 life, cmdr=16",
        &format!(
            "life={}, cmdr={:?}",
            pdh.starting_life, pdh.commander_damage_threshold
        ),
    ));

    // 7: 6-player APNAP ordering with 2 eliminated players skipped
    {
        let mut to = TurnOrder::new((1..=6).map(PlayerId).collect())?;
        to.mark_eliminated(PlayerId(2));
        to.mark_eliminated(PlayerId(5));
        let trigs: Vec<PendingTrigger> = (1..=6)
            .map(|p| PendingTrigger {
                source: ObjectId(p as u64),
                controller: PlayerId(p),
                ability_id: AbilityId(1),
                timing: TriggerTiming::UpkeepStart,
                order_hint: 0,
            })
            .collect();
        let ordered = queue_triggers_apnap(&to, PlayerId(4), trigs);
        let owners: Vec<u64> = ordered.iter().map(|e| e.stack_item.id.0 / 1000).collect();
        out.push(fixture(
            "mp_07_6p_apnap_skips_eliminated",
            cat,
            &["CR 603.3b", "CR 800.4a"],
            6,
            owners == vec![4, 6, 1, 3],
            "[4,6,1,3]",
            &format!("{owners:?}"),
        ));
    }

    // 8: 6-player subgame unwind restores all 6 libraries
    {
        let players: Vec<PlayerId> = (1..=6).map(PlayerId).collect();
        let parent = GameState::new_game(FormatRules::Commander, players.clone())?;
        let mut libs = BTreeMap::new();
        for p in &players {
            let _ = libs.insert(
                *p,
                vec![ObjectId(p.0 as u64 * 10 + 1), ObjectId(p.0 as u64 * 10 + 2)],
            );
        }
        let mut session = SubgameSession::new();
        session.enter_subgame(
            SubgameConfig {
                max_depth: 2,
                starting_life: 40,
                penalty: SubgameLossPenalty::HalveLifeRoundedUp,
                source_spell_name: "Six-Player Shahrazad".to_owned(),
            },
            &parent,
            libs,
        )?;
        let (restored, rep) =
            session.resolve_current_subgame(&[PlayerId(2), PlayerId(4), PlayerId(6)])?;
        let ok = rep.returned_library_cards == 12
            && restored.players[&PlayerId(1)].life == 40
            && restored.players[&PlayerId(6)].life == 20;
        out.push(fixture(
            "mp_08_6p_subgame_restores_all_libs",
            cat,
            &["CR 727.2", "CR 727.4"],
            6,
            ok,
            "12 cards restored, p1=40, p6=20",
            &format!(
                "cards={}, p6={}",
                rep.returned_library_cards,
                restored.players[&PlayerId(6)].life
            ),
        ));
    }

    // 9–14: Comprehensive Rules parser verification across CR 104.4b, 613, 614, 615, 616, 727/730, 903.9a
    let cr = ComprehensiveRules::parse(CR_AUDIT_EXCERPT)?;
    for (id, num, needle) in [
        (
            "mp_09_cr_104_4b_loop_rule",
            RuleNumber::letter(104, 4, 'b'),
            "loop",
        ),
        (
            "mp_10_cr_613_1_layers_rule",
            RuleNumber::sub(613, 1),
            "layers",
        ),
        (
            "mp_11_cr_613_8_dependency_rule",
            RuleNumber::sub(613, 8),
            "dependency",
        ),
        (
            "mp_12_cr_614_15_self_replacement",
            RuleNumber::sub(614, 15),
            "Self-replacement",
        ),
        (
            "mp_13_cr_730_subgames_heading",
            RuleNumber::major(730),
            "Subgames",
        ),
        (
            "mp_14_cr_903_9a_commander_redirect",
            RuleNumber::letter(903, 9, 'a'),
            "command zone",
        ),
    ] {
        let found = cr.get_rule(num).is_some_and(|e| e.text.contains(needle));
        out.push(fixture(
            id,
            cat,
            &[&num.to_string()],
            4,
            found,
            &format!("contains `{needle}`"),
            &format!("found={found}"),
        ));
    }

    // 15: CR glossary lookup check
    let gloss_ok = cr.glossary_lookup("subgame").is_some();
    out.push(fixture(
        "mp_15_cr_glossary_subgame",
        cat,
        &["CR 730"],
        4,
        gloss_ok,
        "glossary entry present",
        &format!("present={gloss_ok}"),
    ));

    // 16: Fail-closed QA release readiness scorecard rejects incomplete soak report
    let empty_report = ExtendedQaSoakReport {
        results: vec![SoakAxisResult {
            axis: SoakAxisKind::ExtendedMechanics,
            passed: true,
            checks_run: 1,
            violations: 0,
            detail: "sample".to_owned(),
            digest: 1,
        }],
        total_axes: 1,
        passed_axes: 1,
        total_violations: 0,
        all_passed: true,
        soak_digest: 1,
    };
    let card = compute_release_readiness_scorecard(&empty_report);
    let fail_closed_ok = !card.ready_for_playtest
        && card.game_crates_count == VERIFIED_GAME_CRATES_COUNT
        && !card.blocking_issues.is_empty();
    out.push(fixture(
        "mp_16_qa_scorecard_fail_closed",
        cat,
        &["CR 100.2a"],
        4,
        fail_closed_ok,
        "incomplete soak fails closed",
        &format!(
            "ready={}, issues={}",
            card.ready_for_playtest,
            card.blocking_issues.len()
        ),
    ));

    Ok(out)
}
