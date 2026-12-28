//! Twenty executable MTG Judge Scenarios (`JS-01`..`JS-20`) validating edge-case rules
//! across `ef-mtg-subgames`, `ef-mtg-oracle`, `ef-mtg-politics`, and extended multiplayer formats.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use ef_mtg_oracle::{
    CopyOverlay, DayNightGlobal, FaceDownState, MutateStack, OracleIr, PhasingState,
    wild_showcase_catalog,
};
use ef_mtg_politics::{
    DealStatus, DealTerms, GoadTracker, InitiativeError, InitiativeState, MonarchState,
    PoliticsBoard, UndercityRoom, VoteError, VoteProposal, VoteSession, VoteStyle,
};
use ef_mtg_rules::{
    BaseCharacteristics, Color, ColorIdentity, ContinuousEffect, EffectModification, FormatRules,
    GameState, KeywordAbility, Layer, ManaCost, ManaPool, ManaSymbol, ManaUnit, ObjectId, PlayerId,
    PlayerStatus, PtSublayer, evaluate_layers,
};
use ef_mtg_subgames::{
    AlternateCost, CastRollbackError, CostModifier, DependentEffect, OrderReason, PaymentOption,
    ReplacementChoiceOrder, ReplacementEvent, ReplacementEventKind, ReplacementKind,
    ReplacementPriority, ReplacementRule, SubgameConfig, SubgameError, SubgameLossPenalty,
    SubgameSession, attempt_cast_with_rollback, compute_total_cost, evaluate_with_dependencies,
    resolve_replacement_chain,
};
use serde::{Deserialize, Serialize};

use crate::corpus::{CorpusSuiteReport, fnv1a_64};
use crate::formats::{FormatConfig, FormatHarness, MultiplayerFormat};

/// Declarative descriptor for a single executable Judge Scenario.
#[derive(Debug, Clone, Copy)]
pub struct JudgeScenario {
    /// Stable identifier (`JS-01`..`JS-20`).
    pub id: &'static str,
    /// Human-readable title summarizing the rules interaction under test.
    pub title: &'static str,
    /// Comprehensive Rules citation(s) verified by this scenario.
    pub cr_citation: &'static str,
    /// Deterministic execution entry point.
    pub execute: fn() -> ScenarioResult,
}

/// Deterministic pass/fail audit emitted by executing a [`JudgeScenario`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioResult {
    /// Stable scenario identifier (`JS-01`..`JS-20`).
    pub id: String,
    /// Human-readable scenario title.
    pub title: String,
    /// Comprehensive Rules citation(s).
    pub cr_citation: String,
    /// `true` when every assertion in the scenario passed.
    pub passed: bool,
    /// Concise deterministic diagnostic or verification summary.
    pub detail: String,
    /// Number of discrete rule assertions checked.
    pub invariants_checked: usize,
}

/// Returns all 20 executable Judge Scenarios in canonical order (`JS-01`..`JS-20`).
#[must_use]
pub fn all_judge_scenarios() -> Vec<JudgeScenario> {
    vec![
        JudgeScenario {
            id: "JS-01",
            title: "Nested Shahrazad life halving (rounded up) & library restoration",
            cr_citation: "CR 727.4",
            execute: js01_shahrazad_nested_life_halving,
        },
        JudgeScenario {
            id: "JS-02",
            title: "Shahrazad max_depth guard fails closed",
            cr_citation: "CR 727.2",
            execute: js02_shahrazad_max_depth_guard,
        },
        JudgeScenario {
            id: "JS-03",
            title: "Blood Moon + Urborg CR 613.8 dependency",
            cr_citation: "CR 613.8",
            execute: js03_blood_moon_urborg_dependency,
        },
        JudgeScenario {
            id: "JS-04",
            title: "Humility + Opalescence CR 613.8b cycle timestamp fallback",
            cr_citation: "CR 613.8b",
            execute: js04_humility_opalescence_cycle,
        },
        JudgeScenario {
            id: "JS-05",
            title: "Doubling Season + Hardened Scales CR 614/616 ordering",
            cr_citation: "CR 614, CR 616.1",
            execute: js05_doubling_season_hardened_scales,
        },
        JudgeScenario {
            id: "JS-06",
            title: "Rest in Peace vs Commander graveyard replacement",
            cr_citation: "CR 616.1, CR 903.9a",
            execute: js06_rest_in_peace_vs_commander,
        },
        JudgeScenario {
            id: "JS-07",
            title: "Trinisphere CR 601.2f floor with Convoke, Delve, and Phyrexian mana",
            cr_citation: "CR 601.2f, CR 601.2h, CR 107.4f",
            execute: js07_trinisphere_floor_and_payments,
        },
        JudgeScenario {
            id: "JS-08",
            title: "Illegal cast rollback restores exact pre-cast snapshot",
            cr_citation: "CR 729",
            execute: js08_illegal_cast_rollback,
        },
        JudgeScenario {
            id: "JS-09",
            title: "Face-down Morph, Disguise, and Cloak characteristics",
            cr_citation: "CR 708.2a, CR 702.37, CR 701.58, CR 702.168",
            execute: js09_face_down_morph_disguise_cloak,
        },
        JudgeScenario {
            id: "JS-10",
            title: "Phasing toggle cycle on untap step",
            cr_citation: "CR 702.26",
            execute: js10_phasing_untap_cycle,
        },
        JudgeScenario {
            id: "JS-11",
            title: "Day/Night global transition matrix",
            cr_citation: "CR 730.2",
            execute: js11_day_night_transitions,
        },
        JudgeScenario {
            id: "JS-12",
            title: "Mutate merge stack top/under ordering",
            cr_citation: "CR 729",
            execute: js12_mutate_merge_order,
        },
        JudgeScenario {
            id: "JS-13",
            title: "Layer 1 copy overlay and characteristic exceptions",
            cr_citation: "CR 707, CR 613.1a",
            execute: js13_copy_overlay_layer_one,
        },
        JudgeScenario {
            id: "JS-14",
            title: "Wild showcase catalog (26 cards) Oracle IR compilation",
            cr_citation: "CR 613, CR 727",
            execute: js14_wild_showcase_ir_compilation,
        },
        JudgeScenario {
            id: "JS-15",
            title: "Goad combat obligation, fallback, and turn expiry",
            cr_citation: "CR 701.15",
            execute: js15_goad_combat_obligation,
        },
        JudgeScenario {
            id: "JS-16",
            title: "Monarch crown claim, end-step draw, and combat steal",
            cr_citation: "CR 724",
            execute: js16_monarch_draw_and_steal,
        },
        JudgeScenario {
            id: "JS-17",
            title: "Initiative and Undercity branching venture",
            cr_citation: "CR 725",
            execute: js17_initiative_undercity_venture,
        },
        JudgeScenario {
            id: "JS-18",
            title: "Multiplayer APNAP Voting and tie detection",
            cr_citation: "CR 701.38",
            execute: js18_multiplayer_voting_apnap,
        },
        JudgeScenario {
            id: "JS-19",
            title: "Table deal lifecycle and breach tracking",
            cr_citation: "CR 800",
            execute: js19_deal_tracking_and_breaches,
        },
        JudgeScenario {
            id: "JS-20",
            title: "2HG shared damage/poison and Emperor range-of-influence filtering",
            cr_citation: "CR 801, CR 809, CR 810",
            execute: js20_two_headed_giant_and_emperor,
        },
    ]
}

/// Executes all 20 Judge Scenarios deterministically and returns a [`CorpusSuiteReport`].
#[must_use]
pub fn run_all_judge_scenarios() -> CorpusSuiteReport {
    let start = Instant::now();
    let scenarios = all_judge_scenarios();
    let mut results = Vec::with_capacity(scenarios.len());
    let mut violations = Vec::new();
    let mut digest = String::new();

    for scenario in &scenarios {
        let res = (scenario.execute)();
        digest.push_str(&res.id);
        digest.push('|');
        digest.push_str(if res.passed { "PASS" } else { "FAIL" });
        digest.push('|');
        digest.push_str(&res.invariants_checked.to_string());
        digest.push('|');
        digest.push_str(&res.detail);
        digest.push('\n');

        if !res.passed {
            violations.push(format!("{}: {}", res.id, res.detail));
        }
        results.push(res);
    }

    let corpus_hash = fnv1a_64(digest.as_bytes());
    let all_passed = results.iter().all(|res| res.passed) && violations.is_empty();
    let duration_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);

    let mut format_counts = BTreeMap::new();
    let _ = format_counts.insert("judge_scenarios".to_owned(), results.len());

    CorpusSuiteReport {
        games_played: 0,
        format_counts,
        invariant_violations: violations,
        scenario_results: results,
        game_summaries: Vec::new(),
        corpus_hash,
        duration_ms,
        all_passed,
    }
}

struct CheckRecorder {
    id: &'static str,
    title: &'static str,
    cr_citation: &'static str,
    checks: usize,
    failure: Option<String>,
}

impl CheckRecorder {
    const fn new(id: &'static str, title: &'static str, cr_citation: &'static str) -> Self {
        Self {
            id,
            title,
            cr_citation,
            checks: 0,
            failure: None,
        }
    }

    fn check(&mut self, condition: bool, message: impl Into<String>) {
        self.checks += 1;
        if !condition && self.failure.is_none() {
            self.failure = Some(message.into());
        }
    }

    fn finish(self, ok_detail: impl Into<String>) -> ScenarioResult {
        match self.failure {
            None => ScenarioResult {
                id: self.id.to_owned(),
                title: self.title.to_owned(),
                cr_citation: self.cr_citation.to_owned(),
                passed: true,
                detail: ok_detail.into(),
                invariants_checked: self.checks,
            },
            Some(err) => ScenarioResult {
                id: self.id.to_owned(),
                title: self.title.to_owned(),
                cr_citation: self.cr_citation.to_owned(),
                passed: false,
                detail: err,
                invariants_checked: self.checks,
            },
        }
    }
}

fn try_two_player_state(
    format: FormatRules,
    p1_life: i32,
    p2_life: i32,
) -> Result<(GameState, PlayerId, PlayerId), String> {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut state = GameState::new_game(format, vec![p1, p2])
        .map_err(|err| format!("failed to initialize 2-player state: {err}"))?;
    if let Some(ps) = state.players.get_mut(&p1) {
        ps.life = p1_life;
    }
    if let Some(ps) = state.players.get_mut(&p2) {
        ps.life = p2_life;
    }
    Ok((state, p1, p2))
}

fn js01_shahrazad_nested_life_halving() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-01",
        "Nested Shahrazad life halving (rounded up) & library restoration",
        "CR 727.4",
    );
    let (main_state, p1, p2) = match try_two_player_state(FormatRules::Commander, 39, 25) {
        Ok(tuple) => tuple,
        Err(err) => {
            r.check(false, err);
            return r.finish("unreachable");
        }
    };
    let mut libs = BTreeMap::new();
    let _ = libs.insert(p1, vec![ObjectId(101), ObjectId(102)]);
    let _ = libs.insert(p2, vec![ObjectId(201)]);

    let mut session = SubgameSession::new();
    let cfg = SubgameConfig {
        max_depth: 2,
        starting_life: 20,
        penalty: SubgameLossPenalty::HalveLifeRoundedUp,
        source_spell_name: "Shahrazad".to_owned(),
    };
    r.check(
        session
            .enter_subgame(cfg.clone(), &main_state, libs)
            .is_ok(),
        "outer subgame failed to start",
    );
    let Some(outer_state) = session.active_state().cloned() else {
        r.check(false, "outer active state missing");
        return r.finish("unreachable");
    };
    let mut inner_libs = BTreeMap::new();
    let _ = inner_libs.insert(p1, vec![ObjectId(301)]);
    r.check(
        session.enter_subgame(cfg, &outer_state, inner_libs).is_ok(),
        "nested subgame failed to start",
    );
    r.check(session.current_depth() == 2, "expected nesting depth 2");

    let inner_unwind = session.resolve_current_subgame(&[p1]);
    r.check(inner_unwind.is_ok(), "inner subgame failed to resolve");
    if let Ok((restored_outer, report)) = inner_unwind {
        r.check(report.resolved_depth == 2, "inner depth mismatch");
        r.check(
            report.returned_library_cards == 1,
            "inner library count mismatch",
        );
        r.check(
            restored_outer
                .players
                .get(&p1)
                .is_some_and(|p| p.life == 10),
            "inner loser life 20 -> 10 expected",
        );
    }

    let outer_unwind = session.resolve_current_subgame(&[p1, p2]);
    r.check(outer_unwind.is_ok(), "outer subgame failed to resolve");
    if let Ok((restored_main, report)) = outer_unwind {
        r.check(report.resolved_depth == 1, "outer depth mismatch");
        r.check(
            report.returned_library_cards == 3,
            "outer library count mismatch",
        );
        r.check(
            restored_main.players.get(&p1).is_some_and(|p| p.life == 19),
            "39 minus ceil(39/2)=20 should equal 19",
        );
        r.check(
            restored_main.players.get(&p2).is_some_and(|p| p.life == 12),
            "25 minus ceil(25/2)=13 should equal 12",
        );
    }
    r.check(
        session.current_depth() == 0,
        "session must unwind to depth 0",
    );

    r.finish("nested 2-level Shahrazad halved 39->19 and 25->12 with all library cards restored")
}

fn js02_shahrazad_max_depth_guard() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-02",
        "Shahrazad max_depth guard fails closed",
        "CR 727.2",
    );
    let (main_state, _, _) = match try_two_player_state(FormatRules::Standard, 20, 20) {
        Ok(tuple) => tuple,
        Err(err) => {
            r.check(false, err);
            return r.finish("unreachable");
        }
    };
    let mut session = SubgameSession::new();
    let cfg = SubgameConfig {
        max_depth: 2,
        starting_life: 20,
        penalty: SubgameLossPenalty::HalveLifeRoundedUp,
        source_spell_name: "Shahrazad".to_owned(),
    };
    r.check(
        session
            .enter_subgame(cfg.clone(), &main_state, BTreeMap::new())
            .is_ok(),
        "depth 1 should succeed",
    );
    r.check(
        session
            .enter_subgame(cfg.clone(), &main_state, BTreeMap::new())
            .is_ok(),
        "depth 2 should succeed",
    );
    let err = session.enter_subgame(cfg, &main_state, BTreeMap::new());
    r.check(
        matches!(
            err,
            Err(SubgameError::MaxDepthExceeded {
                current_depth: 2,
                max_depth: 2
            })
        ),
        "depth 3 must fail closed with MaxDepthExceeded",
    );
    r.check(
        session.current_depth() == 2,
        "failed entry must not alter depth",
    );

    r.finish("depth 3 rejected cleanly with MaxDepthExceeded; stack remained at depth 2")
}

fn js03_blood_moon_urborg_dependency() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-03",
        "Blood Moon + Urborg CR 613.8 dependency",
        "CR 613.8",
    );
    let urborg_id = ObjectId(10);
    let base = BaseCharacteristics {
        object_id: urborg_id,
        name: "Urborg, Tomb of Yawgmoth".to_owned(),
        controller: PlayerId(1),
        types: vec!["Legendary".to_owned(), "Land".to_owned()],
        colors: ColorIdentity::EMPTY,
        keywords: BTreeSet::new(),
        power: 0,
        toughness: 0,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    };
    // Even with Urborg entering later (higher timestamp), Blood Moon sets types first
    // so Urborg's dependent effect is ordered after Blood Moon in Layer 4.
    let effects = vec![
        DependentEffect {
            id: 1,
            label: "Blood Moon".to_owned(),
            layer: Layer::Type,
            timestamp: 100,
            target: urborg_id,
            depends_on: Vec::new(),
            modification: EffectModification::SetTypes(vec![
                "Land".to_owned(),
                "Mountain".to_owned(),
            ]),
        },
        DependentEffect {
            id: 2,
            label: "Urborg (suppressed by Blood Moon dependency)".to_owned(),
            layer: Layer::Type,
            timestamp: 50,
            target: urborg_id,
            depends_on: vec![1],
            modification: EffectModification::RemoveType("Swamp".to_owned()),
        },
    ];
    let report = evaluate_with_dependencies(base, &effects);
    r.check(
        report.detected_cycles.is_empty(),
        "expected acyclic dependency graph",
    );
    r.check(
        report.trace.len() == 2 && report.trace[0].effect_id == 1 && report.trace[1].effect_id == 2,
        "Blood Moon must apply before dependent Urborg effect",
    );
    r.check(
        report.trace[1].order_reason == OrderReason::DependencyEdge,
        "second step must cite DependencyEdge",
    );
    r.check(
        report
            .characteristics
            .types
            .contains(&"Mountain".to_owned())
            && !report.characteristics.types.contains(&"Swamp".to_owned()),
        "Urborg must end as Mountain without Swamp subtype",
    );

    r.finish("Blood Moon ordered ahead of earlier-timestamp Urborg via CR 613.8 dependency edge")
}

fn js04_humility_opalescence_cycle() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-04",
        "Humility + Opalescence CR 613.8b cycle timestamp fallback",
        "CR 613.8b",
    );
    let target = ObjectId(20);
    let base = BaseCharacteristics {
        object_id: target,
        name: "Opalescence Target Enchantment".to_owned(),
        controller: PlayerId(1),
        types: vec!["Enchantment".to_owned(), "Creature".to_owned()],
        colors: ColorIdentity::from_color(Color::White),
        keywords: BTreeSet::new(),
        power: 0,
        toughness: 0,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    };

    // Case A: Humility earlier (ts 1), Opalescence later (ts 2) -> 4/4.
    let cycle_a = vec![
        DependentEffect {
            id: 10,
            label: "Humility".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 1,
            target,
            depends_on: vec![20],
            modification: EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        },
        DependentEffect {
            id: 20,
            label: "Opalescence".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 2,
            target,
            depends_on: vec![10],
            modification: EffectModification::SetBasePt {
                power: 4,
                toughness: 4,
            },
        },
    ];
    let rep_a = evaluate_with_dependencies(base.clone(), &cycle_a);
    r.check(!rep_a.detected_cycles.is_empty(), "cycle must be detected");
    r.check(
        rep_a
            .trace
            .iter()
            .all(|entry| entry.order_reason == OrderReason::TimestampFallbackCycle),
        "cycle entries must report TimestampFallbackCycle",
    );
    r.check(
        rep_a.characteristics.power == 4 && rep_a.characteristics.toughness == 4,
        "later Opalescence should leave 4/4",
    );

    // Case B: Opalescence earlier (ts 1), Humility later (ts 2) -> 1/1.
    let cycle_b = vec![
        DependentEffect {
            id: 10,
            label: "Humility".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 2,
            target,
            depends_on: vec![20],
            modification: EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        },
        DependentEffect {
            id: 20,
            label: "Opalescence".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 1,
            target,
            depends_on: vec![10],
            modification: EffectModification::SetBasePt {
                power: 4,
                toughness: 4,
            },
        },
    ];
    let rep_b = evaluate_with_dependencies(base, &cycle_b);
    r.check(
        rep_b.characteristics.power == 1 && rep_b.characteristics.toughness == 1,
        "later Humility should leave 1/1",
    );

    r.finish("CR 613.8b cycle detected; timestamp fallback yielded 4/4 and 1/1 deterministically")
}

fn js05_doubling_season_hardened_scales() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-05",
        "Doubling Season + Hardened Scales CR 614/616 ordering",
        "CR 614, CR 616.1",
    );
    let rules = vec![
        ReplacementRule {
            id: 1,
            name: "Doubling Season".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::DoubleCounters,
        },
        ReplacementRule {
            id: 2,
            name: "Hardened Scales".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::PlusOneCounter,
        },
    ];
    let event = ReplacementEvent::AddCounters { amount: 1 };
    let max_out = resolve_replacement_chain(event, &rules, ReplacementChoiceOrder::MaximizeFirst);
    let min_out = resolve_replacement_chain(event, &rules, ReplacementChoiceOrder::MinimizeFirst);

    r.check(
        max_out.final_event == ReplacementEvent::AddCounters { amount: 4 },
        "MaximizeFirst must yield (1+1)*2 = 4 counters",
    );
    r.check(
        min_out.final_event == ReplacementEvent::AddCounters { amount: 3 },
        "MinimizeFirst must yield (1*2)+1 = 3 counters",
    );
    r.check(
        max_out.applied_rule_ids == vec![2, 1],
        "MaximizeFirst must apply Hardened Scales before Doubling Season",
    );
    r.check(
        min_out.applied_rule_ids == vec![1, 2],
        "MinimizeFirst must apply Doubling Season before Hardened Scales",
    );

    r.finish("CR 616.1 ordering produced 4 (maximize) and 3 (minimize) with single-use guarantee")
}

fn js06_rest_in_peace_vs_commander() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-06",
        "Rest in Peace vs Commander graveyard replacement",
        "CR 616.1, CR 903.9a",
    );
    let cmd = ObjectId(77);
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
            name: "Command Zone Redirect".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::MoveToGraveyard,
            kind: ReplacementKind::RedirectToCommandZone,
        },
    ];
    let event = ReplacementEvent::MoveToGraveyard { object_id: cmd };
    let redirect = resolve_replacement_chain(event, &rules, ReplacementChoiceOrder::MinimizeFirst);
    let exile = resolve_replacement_chain(event, &rules, ReplacementChoiceOrder::ByRuleId);

    r.check(
        redirect.final_event == ReplacementEvent::MoveToCommandZone { object_id: cmd }
            && redirect.applied_rule_ids == vec![2],
        "Commander redirect must terminate chain with 1 rule applied",
    );
    r.check(
        exile.final_event == ReplacementEvent::MoveToExile { object_id: cmd }
            && exile.applied_rule_ids == vec![1],
        "Rest in Peace first must exile and terminate chain",
    );

    r.finish(
        "single replacement redirected commander cleanly without double-applying graveyard rules",
    )
}

fn js07_trinisphere_floor_and_payments() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-07",
        "Trinisphere CR 601.2f floor with Convoke, Delve, and Phyrexian mana",
        "CR 601.2f, CR 601.2h, CR 107.4f",
    );
    let base = ManaCost::new(vec![ManaSymbol::Colored(Color::Blue)]);
    let modifiers = vec![
        CostModifier::MinimumFloor { floor_generic: 3 },
        CostModifier::Reduction { generic: 2 },
    ];
    let total = compute_total_cost(&base, &AlternateCost::None, &modifiers);
    r.check(
        total == 3,
        "Trinisphere floor must apply last and raise cost to 3",
    );

    let (mut state, _, _) = match try_two_player_state(FormatRules::Standard, 20, 20) {
        Ok(tuple) => tuple,
        Err(err) => {
            r.check(false, err);
            return r.finish("unreachable");
        }
    };
    let mut pool = ManaPool::new();
    let mut life = 20;
    let payments = vec![
        PaymentOption::Convoke {
            tapped_creatures: 1,
        },
        PaymentOption::Delve { exiled_cards: 1 },
        PaymentOption::PhyrexianLife { life_cost: 2 },
    ];
    let outcome = attempt_cast_with_rollback(&mut state, total, &mut pool, &payments, &mut life);
    r.check(
        outcome.is_ok(),
        "payment combining Convoke+Delve+Phyrexian must succeed",
    );
    if let Ok(ok) = outcome {
        r.check(
            ok.convoked == 1 && ok.delved == 1 && ok.life_spent == 2,
            "payment accounting mismatch",
        );
        r.check(life == 18, "life after 2 Phyrexian life must be 18");
    }

    r.finish("Trinisphere held floor at 3 after -2 reduction; Convoke(1)+Delve(1)+Phyrexian(2 life) paid cleanly")
}

fn js08_illegal_cast_rollback() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-08",
        "Illegal cast rollback restores exact pre-cast snapshot",
        "CR 729",
    );
    let (mut state, _, _) = match try_two_player_state(FormatRules::Standard, 20, 20) {
        Ok(tuple) => tuple,
        Err(err) => {
            r.check(false, err);
            return r.finish("unreachable");
        }
    };
    let Ok(state_before) = state.to_snapshot_json() else {
        r.check(false, "failed to serialize pre-cast snapshot");
        return r.finish("unreachable");
    };
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Red), 1);
    let pool_before = pool;
    let mut life = 17;

    let insufficient = attempt_cast_with_rollback(
        &mut state,
        4,
        &mut pool,
        &[PaymentOption::Convoke {
            tapped_creatures: 1,
        }],
        &mut life,
    );
    r.check(
        matches!(
            insufficient,
            Err(CastRollbackError::InsufficientPayment {
                required: 4,
                covered: 1
            })
        ),
        "insufficient payment error expected",
    );

    let odd_phyrexian = attempt_cast_with_rollback(
        &mut state,
        2,
        &mut pool,
        &[PaymentOption::PhyrexianLife { life_cost: 3 }],
        &mut life,
    );
    r.check(
        matches!(
            odd_phyrexian,
            Err(CastRollbackError::InvalidPhyrexianLifeAmount { life_cost: 3 })
        ),
        "odd Phyrexian life error expected",
    );

    let state_after_ok = state
        .to_snapshot_json()
        .is_ok_and(|after| after == state_before);
    r.check(state_after_ok, "state snapshot mutated across failed casts");
    r.check(pool == pool_before, "mana pool mutated across failed casts");
    r.check(life == 17, "life mutated across failed casts");

    r.finish("insufficient and odd-Phyrexian casts rolled back GameState, ManaPool, and life identically")
}

fn js09_face_down_morph_disguise_cloak() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-09",
        "Face-down Morph, Disguise, and Cloak characteristics",
        "CR 708.2a, CR 702.37, CR 701.58, CR 702.168",
    );
    r.check(
        FaceDownState::FaceUp
            .effective_characteristics_when_face_down()
            .is_none(),
        "FaceUp must return None",
    );
    for state in [
        FaceDownState::Morph,
        FaceDownState::Disguise,
        FaceDownState::Cloak,
    ] {
        let Some(chars) = state.effective_characteristics_when_face_down() else {
            r.check(false, "face-down chars missing");
            return r.finish("unreachable");
        };
        r.check(
            chars.name.is_none()
                && chars.power == 2
                && chars.toughness == 2
                && chars.mana_value == 0
                && chars.color_identity == ColorIdentity::EMPTY
                && chars.types == vec!["Creature".to_owned()],
            "CR 708.2a 2/2 colorless nameless MV 0 invariant failed",
        );
    }
    r.check(
        !FaceDownState::Morph.grants_ward_two(),
        "Morph must not grant Ward {2}",
    );
    r.check(
        FaceDownState::Disguise.grants_ward_two(),
        "Disguise must grant Ward {2}",
    );
    r.check(
        FaceDownState::Cloak.grants_ward_two(),
        "Cloak must grant Ward {2}",
    );

    r.finish("Morph, Disguise, and Cloak all produce 2/2 colorless MV 0 with Ward {2} on Disguise/Cloak only")
}

fn js10_phasing_untap_cycle() -> ScenarioResult {
    let mut r = CheckRecorder::new("JS-10", "Phasing toggle cycle on untap step", "CR 702.26");
    let mut phase = PhasingState::PhasedIn;
    r.check(phase.is_phased_in(), "starts phased in");
    r.check(
        phase.toggle_phase_on_untap() == PhasingState::PhasedOut,
        "first untap phases out",
    );
    r.check(!phase.is_phased_in(), "not phased in after toggle");
    r.check(
        phase.toggle_phase_on_untap() == PhasingState::PhasedIn,
        "second untap phases in",
    );
    r.check(
        PhasingState::cr_rule().major == 702,
        "CR 702.26 citation check",
    );

    r.finish("PhasedIn -> PhasedOut -> PhasedIn cycle verified under CR 702.26")
}

fn js11_day_night_transitions() -> ScenarioResult {
    let mut r = CheckRecorder::new("JS-11", "Day/Night global transition matrix", "CR 730.2");
    let mut dn = DayNightGlobal::Unset;
    r.check(
        dn.advance_for_spells_cast(0) == DayNightGlobal::Unset,
        "Unset stays Unset",
    );
    r.check(dn.set_day() == DayNightGlobal::Day, "explicit set_day");
    r.check(
        dn.advance_for_spells_cast(1) == DayNightGlobal::Day,
        "Day + 1 spell stays Day",
    );
    r.check(
        dn.advance_for_spells_cast(0) == DayNightGlobal::Night,
        "Day + 0 spells -> Night",
    );
    r.check(
        dn.advance_for_spells_cast(1) == DayNightGlobal::Night,
        "Night + 1 spell stays Night",
    );
    r.check(
        dn.advance_for_spells_cast(2) == DayNightGlobal::Day,
        "Night + 2 spells -> Day",
    );

    r.finish("CR 730.2 Day/Night transition matrix verified across all branches")
}

fn js12_mutate_merge_order() -> ScenarioResult {
    let mut r = CheckRecorder::new("JS-12", "Mutate merge stack top/under ordering", "CR 729");
    let base_id = ef_mtg_rules::CardDefId::new("base-creature");
    let top_id = ef_mtg_rules::CardDefId::new("gemrazer");
    let under_id = ef_mtg_rules::CardDefId::new("parcelbeast");

    let mut stack = MutateStack::new(base_id.clone());
    stack.mutate_on_top(top_id.clone());
    stack.mutate_under(under_id.clone());
    r.check(stack.len() == 3, "merged stack length must be 3");
    r.check(!stack.is_empty(), "mutate stack never empty");
    let order = stack.stack_order();
    r.check(
        order == vec![&top_id, &base_id, &under_id],
        "expected [gemrazer, base-creature, parcelbeast] top-to-bottom order",
    );

    r.finish("Mutate stack ordered [top, previous_top, under] cleanly")
}

fn js13_copy_overlay_layer_one() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-13",
        "Layer 1 copy overlay and characteristic exceptions",
        "CR 707, CR 613.1a",
    );
    let mut overlay = CopyOverlay::new("Runeclaw Bear", vec!["name".to_owned()]);
    overlay.record_override("types");
    overlay.record_override("name");
    r.check(
        overlay.copiable_values_overridden == vec!["name".to_owned(), "types".to_owned()],
        "override recording must remain deduplicated and ordered",
    );

    let obj = ObjectId(55);
    let base = BaseCharacteristics {
        object_id: obj,
        name: "Clone".to_owned(),
        controller: PlayerId(1),
        types: vec!["Creature".to_owned(), "Shapeshifter".to_owned()],
        colors: ColorIdentity::from_color(Color::Blue),
        keywords: BTreeSet::new(),
        power: 0,
        toughness: 0,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    };
    let copy_eff = ContinuousEffect {
        id: 1,
        source: obj,
        timestamp: 10,
        layer: Layer::Copy,
        target: obj,
        effect: EffectModification::CopyFrom {
            name: "Runeclaw Bear".to_owned(),
            types: vec!["Creature".to_owned(), "Bear".to_owned()],
            colors: ColorIdentity::from_color(Color::Green),
            keywords: BTreeSet::from([KeywordAbility::Trample]),
            power: 2,
            toughness: 2,
        },
    };
    let effective = evaluate_layers(&base, &[copy_eff]);
    r.check(
        effective.name == "Runeclaw Bear",
        "Layer 1 copy name mismatch",
    );
    r.check(
        effective.power == 2 && effective.toughness == 2,
        "Layer 1 copy P/T mismatch",
    );
    r.check(
        effective.keywords.contains(&KeywordAbility::Trample),
        "copied keyword missing",
    );

    r.finish("CopyOverlay deduplicated overrides and Layer 1 CopyFrom updated copiable stats")
}

fn js14_wild_showcase_ir_compilation() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-14",
        "Wild showcase catalog (26 cards) Oracle IR compilation",
        "CR 613, CR 727",
    );
    let catalog = wild_showcase_catalog();
    r.check(
        catalog.len() == 26,
        "expected exactly 26 wild showcase cards",
    );
    let shahrazad = catalog.iter().find(|card| card.card.name == "Shahrazad");
    r.check(
        shahrazad.is_some_and(|card| {
            card.ir
                .iter()
                .any(|ir| matches!(ir, OracleIr::SubgameSpec { .. }))
        }),
        "Shahrazad must emit SubgameSpec IR",
    );
    let humility = catalog.iter().find(|card| card.card.name == "Humility");
    r.check(
        humility.is_some_and(|card| {
            card.ir
                .iter()
                .any(|ir| matches!(ir, OracleIr::ContinuousLayerEffect { layer: 6, .. }))
        }),
        "Humility must emit Layer 6 continuous effect IR",
    );
    let blood_moon = catalog.iter().find(|card| card.card.name == "Blood Moon");
    r.check(
        blood_moon.is_some_and(|card| {
            card.ir
                .iter()
                .any(|ir| matches!(ir, OracleIr::ContinuousLayerEffect { layer: 4, .. }))
        }),
        "Blood Moon must emit Layer 4 continuous effect IR",
    );
    let all_have_ir = catalog.iter().all(|card| !card.ir.is_empty());
    r.check(
        all_have_ir,
        "every showcase card must compile to non-empty IR",
    );

    r.finish("26/26 wild showcase cards compiled with expected SubgameSpec and CR 613 layer IR")
}

fn js15_goad_combat_obligation() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-15",
        "Goad combat obligation, fallback, and turn expiry",
        "CR 701.15",
    );
    let (p1, p2, p3, p4) = (PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4));
    let creature = ObjectId(90);
    let mut tracker = GoadTracker::new();
    tracker.goad_creature(creature, p1, p1);
    r.check(
        tracker.must_attack(creature, p2),
        "goaded creature must attack",
    );

    let targets = tracker.valid_attack_targets(creature, p2, &[p1, p3, p4]);
    r.check(
        targets == vec![p3, p4],
        "goader p1 must be excluded when others remain",
    );

    tracker.goad_creature(creature, p3, p3);
    tracker.goad_creature(creature, p4, p4);
    let fallback = tracker.valid_attack_targets(creature, p2, &[p1, p3, p4]);
    r.check(
        fallback == vec![p1, p3, p4],
        "when all opponents goad, fallback includes all",
    );

    tracker.expire_for_turn(p1);
    r.check(
        tracker.goaders_of(creature).len() == 2,
        "expiry before p1 turn drops p1 goad only",
    );

    r.finish(
        "goad excluded goaders, applied fallback when all goaded, and expired on turn boundary",
    )
}

fn js16_monarch_draw_and_steal() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-16",
        "Monarch crown claim, end-step draw, and combat steal",
        "CR 724",
    );
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut monarch = MonarchState::new();
    monarch.claim(p1);
    r.check(monarch.draws_on_end_step(p1), "p1 should draw on end step");
    r.check(
        !monarch.draws_on_end_step(p2),
        "p2 must not draw on end step",
    );
    r.check(
        monarch.steal_on_combat_damage(p2, p1),
        "combat damage steals crown",
    );
    r.check(monarch.holder == Some(p2), "p2 now holds crown");
    r.check(
        !monarch.steal_on_combat_damage(p1, p1),
        "self-damage cannot steal",
    );

    r.finish("Monarch draw trigger and combat-damage steal verified under CR 724")
}

fn js17_initiative_undercity_venture() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-17",
        "Initiative and Undercity branching venture",
        "CR 725",
    );
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut init = InitiativeState::new();
    r.check(
        init.take_initiative(p1) == UndercityRoom::SecretEntrance,
        "taking initiative enters SecretEntrance",
    );
    r.check(
        matches!(
            init.venture_to(p1, UndercityRoom::ThroneOfTheDeadThree),
            Err(InitiativeError::InvalidTransition { .. })
        ),
        "skipping rooms must return InvalidTransition",
    );
    r.check(
        init.venture_to(p1, UndercityRoom::LostWell).is_ok(),
        "SecretEntrance -> LostWell valid branch",
    );
    r.check(
        init.steal_on_combat_damage(p2, p1) == Some(UndercityRoom::SecretEntrance),
        "stealing initiative immediately ventures into SecretEntrance",
    );
    r.check(init.holder == Some(p2), "p2 holds initiative after steal");

    r.finish("Undercity valid branch, invalid jump rejection, and combat steal venture verified")
}

fn js18_multiplayer_voting_apnap() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-18",
        "Multiplayer APNAP Voting and tie detection",
        "CR 701.38",
    );
    let (p1, p2, p3, p4) = (PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4));
    let proposal = VoteProposal {
        id: "council-1".to_owned(),
        title: "Expropriate".to_owned(),
        style: VoteStyle::CouncilsDilemma,
        options: vec!["Time".to_owned(), "Money".to_owned()],
    };
    let mut session = match VoteSession::new(proposal, vec![p1, p2, p3, p4]) {
        Ok(session) => session,
        Err(err) => {
            r.check(false, format!("vote session init failed: {err}"));
            return r.finish("unreachable");
        }
    };
    r.check(
        matches!(
            session.cast_ballot(p2, 0, 0),
            Err(VoteError::OutOfTurnOrder {
                expected: PlayerId(1),
                got: PlayerId(2)
            })
        ),
        "out-of-turn ballot must fail with OutOfTurnOrder",
    );
    r.check(
        session.cast_ballot(p1, 0, 1).is_ok(),
        "p1 casts Time +1 extra",
    );
    r.check(session.cast_ballot(p2, 1, 0).is_ok(), "p2 casts Money");
    r.check(session.cast_ballot(p3, 1, 0).is_ok(), "p3 casts Money");
    r.check(session.cast_ballot(p4, 0, 0).is_ok(), "p4 casts Time");
    let tally = session.tally();
    r.check(
        tally.counts == vec![3, 2],
        "expected Time=3, Money=2 with extra vote",
    );
    r.check(
        tally.winners == vec![0] && !tally.is_tie,
        "Time wins without tie",
    );

    r.finish("APNAP ballot enforcement and extra-vote tally (3-2) verified under CR 701.38")
}

fn js19_deal_tracking_and_breaches() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-19",
        "Table deal lifecycle and breach tracking",
        "CR 800",
    );
    let (p1, p2, p3) = (PlayerId(1), PlayerId(2), PlayerId(3));
    let mut board = PoliticsBoard::new();
    r.check(
        board
            .propose_deal(p1, p1, DealTerms::NoAttackUntilTurn { until_turn: 5 }, 1)
            .is_err(),
        "self-deal must be rejected",
    );
    let deal_id =
        match board.propose_deal(p1, p2, DealTerms::NoAttackUntilTurn { until_turn: 5 }, 2) {
            Ok(id) => id,
            Err(err) => {
                r.check(false, format!("deal creation failed: {err}"));
                return r.finish("unreachable");
            }
        };
    r.check(
        board.accept_deal(deal_id, p2).is_ok(),
        "counterparty accepts deal",
    );
    r.check(
        board.report_breach(deal_id, p3, None).is_err(),
        "non-party breach must be rejected",
    );
    r.check(
        board
            .report_breach(deal_id, p1, Some("attacked on turn 3".to_owned()))
            .is_ok(),
        "breach recorded",
    );
    r.check(
        board.breach_count(p1) == 1,
        "offender breach count must equal 1",
    );
    r.check(
        board
            .get(deal_id)
            .is_some_and(|deal| deal.status == DealStatus::Broken),
        "deal must transition to Broken",
    );

    r.finish("deal propose->accept->breach lifecycle and reputation tally verified")
}

fn js20_two_headed_giant_and_emperor() -> ScenarioResult {
    let mut r = CheckRecorder::new(
        "JS-20",
        "2HG shared damage/poison and Emperor range-of-influence filtering",
        "CR 801, CR 809, CR 810",
    );
    // Part A: Two-Headed Giant shared life (30) and poison threshold (15).
    let thg_players = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let thg_cfg = FormatConfig::for_format(MultiplayerFormat::TwoHeadedGiant, &thg_players);
    let mut thg = match FormatHarness::new(thg_cfg) {
        Ok(harness) => harness,
        Err(errs) => {
            r.check(false, format!("invalid 2HG harness: {errs:?}"));
            return r.finish("unreachable");
        }
    };
    let mut thg_state = match thg.init_game_state() {
        Ok(state) => state,
        Err(err) => {
            r.check(false, format!("invalid 2HG state: {err}"));
            return r.finish("unreachable");
        }
    };
    r.check(
        thg.apply_2hg_damage(&mut thg_state, PlayerId(3), 7) == Ok(23),
        "2HG damage reduces shared life 30->23",
    );
    r.check(
        thg_state
            .players
            .get(&PlayerId(3))
            .is_some_and(|p| p.life == 23)
            && thg_state
                .players
                .get(&PlayerId(4))
                .is_some_and(|p| p.life == 23),
        "both teammates must share updated life 23",
    );
    r.check(
        thg.apply_2hg_poison(&mut thg_state, PlayerId(4), 10) == Ok(10),
        "10 poison is non-lethal in 2HG (threshold 15)",
    );
    r.check(
        thg_state
            .players
            .get(&PlayerId(3))
            .is_some_and(|p| p.status == PlayerStatus::Active),
        "team stays active at 10/15 poison",
    );
    r.check(
        thg.apply_2hg_poison(&mut thg_state, PlayerId(3), 5) == Ok(15),
        "15 poison reaches 2HG lethal threshold",
    );
    r.check(
        thg_state
            .players
            .get(&PlayerId(3))
            .is_some_and(|p| p.status != PlayerStatus::Active)
            && thg_state
                .players
                .get(&PlayerId(4))
                .is_some_and(|p| p.status != PlayerStatus::Active),
        "both teammates lose at 15 poison",
    );

    // Part B: Emperor range-of-influence (Generals = 1, Emperors = 2).
    let emp_players = [
        PlayerId(1), // Team 0 General (idx 0)
        PlayerId(2), // Team 0 Emperor (idx 1)
        PlayerId(3), // Team 0 General (idx 2)
        PlayerId(4), // Team 1 General (idx 3)
        PlayerId(5), // Team 1 Emperor (idx 4)
        PlayerId(6), // Team 1 General (idx 5)
    ];
    let emp_cfg = FormatConfig::for_format(MultiplayerFormat::Emperor, &emp_players);
    let emp = match FormatHarness::new(emp_cfg) {
        Ok(harness) => harness,
        Err(errs) => {
            r.check(false, format!("invalid Emperor harness: {errs:?}"));
            return r.finish("unreachable");
        }
    };
    let none_elim = BTreeSet::new();
    // General p1 (idx 0) range 1 sees p6 (left), p1 (self), p2 (right), NOT enemy Emperor p5 (idx 4).
    let p1_targets = emp.filter_targets_in_range(PlayerId(1), &emp_players, &none_elim);
    r.check(
        p1_targets == vec![PlayerId(1), PlayerId(2), PlayerId(6)],
        "General p1 range-1 must reach only [p1, p2, p6]",
    );
    r.check(
        emp.validate_target(PlayerId(1), PlayerId(5), &none_elim)
            .is_err(),
        "General p1 cannot target protected enemy Emperor p5",
    );
    // Emperor p2 (idx 1) range 2 reaches p6, p1, p2, p3, p4 (still not enemy Emperor p5).
    let p2_targets = emp.filter_targets_in_range(PlayerId(2), &emp_players, &none_elim);
    r.check(
        p2_targets
            == vec![
                PlayerId(1),
                PlayerId(2),
                PlayerId(3),
                PlayerId(4),
                PlayerId(6),
            ],
        "Emperor p2 range-2 must reach allies and flanking enemy generals, not enemy Emperor",
    );

    r.finish("2HG shared life/15-poison and Emperor range 1/2 target filtering verified")
}
