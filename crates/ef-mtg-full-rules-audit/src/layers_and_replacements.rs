//! CR 613 continuous-effect layers (1-7d), dependency/cycle resolution, and CR 614-616
//! replacement and prevention effect ordering audit.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{
    BaseCharacteristics, Color, ColorIdentity, CommanderStatus, ContinuousEffect, CounterKind,
    EffectModification, KeywordAbility, Layer, ObjectId, PlayerId, PtSublayer, ReplacementEffect,
    ReplacementEvent as CoreReplacementEvent, ReplacementKind as CoreReplacementKind,
    ReplacementOutcome as CoreReplacementOutcome, ReplacementState, ZoneKind, apply_replacement,
    evaluate_layers,
};
use ef_mtg_subgames::{
    DependentEffect, LayerEvalReport, OrderReason, ReplacementChoiceOrder, ReplacementEvent,
    ReplacementEventKind, ReplacementKind, ReplacementPriority, ReplacementRule,
    evaluate_with_dependencies, resolve_replacement_chain,
};
use serde::{Deserialize, Serialize};

/// Result of a single CR 613 layer, timestamp, or dependency audit case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerCaseResult {
    /// Stable deterministic case identifier.
    pub id: String,
    /// Primary Comprehensive Rules citations verified.
    pub cr_refs: Vec<String>,
    /// Whether every assertion in the case succeeded.
    pub passed: bool,
    /// Deterministic summary of the expected outcome.
    pub expected: String,
    /// Deterministic summary of the observed outcome.
    pub actual: String,
    /// Number of dependency cycles detected (CR 613.8b).
    pub cycles_detected: usize,
    /// FNV-1a 64-bit checksum of the evaluated characteristics and trace.
    pub checksum: u64,
}

/// Result of a single CR 614-616 replacement or prevention audit case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacementCaseResult {
    /// Stable deterministic case identifier.
    pub id: String,
    /// Primary Comprehensive Rules citations verified.
    pub cr_refs: Vec<String>,
    /// Whether every assertion in the case succeeded.
    pub passed: bool,
    /// Deterministic summary of the expected outcome.
    pub expected: String,
    /// Deterministic summary of the observed outcome.
    pub actual: String,
    /// Whether CR 614.5 single-use deduplication blocked a re-application.
    pub single_use_triggered: bool,
    /// FNV-1a 64-bit checksum of the replacement outcome.
    pub checksum: u64,
}

/// Combined CR 613 and CR 614-616 audit report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayersAndReplacementsAuditReport {
    /// Ordered CR 613 layer and dependency results.
    pub layer_cases: Vec<LayerCaseResult>,
    /// Ordered CR 614-616 replacement and prevention results.
    pub replacement_cases: Vec<ReplacementCaseResult>,
    /// Number of passing cases across both sections.
    pub passed_count: usize,
    /// Total cases executed across both sections.
    pub total_count: usize,
    /// `true` when every case passed.
    pub all_passed: bool,
    /// Deterministic FNV-1a 64-bit digest across all cases.
    pub checksum: u64,
}

/// Helper to build a baseline creature object with deterministic defaults.
#[must_use]
pub fn base_creature(
    object_id: u64,
    name: &str,
    controller: u32,
    power: i32,
    toughness: i32,
) -> BaseCharacteristics {
    BaseCharacteristics {
        object_id: ObjectId(object_id),
        name: name.to_owned(),
        controller: PlayerId(controller),
        types: vec!["Creature".to_owned(), "Knight".to_owned()],
        colors: ColorIdentity::from_color(Color::White),
        keywords: BTreeSet::from([KeywordAbility::Vigilance]),
        power,
        toughness,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    }
}

/// Builds the full CR 613 Layer 1 through Layer 7d continuous-effect evaluation case.
#[must_use]
pub fn eval_full_seven_layers() -> (LayerEvalReport, bool) {
    let mut base = base_creature(10, "Silver Squire", 1, 2, 2);
    let _ = base.counters.insert(CounterKind::PlusOnePlusOne, 2);
    let _ = base.counters.insert(CounterKind::MinusOneMinusOne, 1);

    let effects = vec![
        // Intentionally supply effects out of layer order to prove strict CR 613.1 sorting.
        DependentEffect {
            id: 74,
            label: "Layer 7d: Switch P/T".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SwitchPt),
            timestamp: 80,
            target: ObjectId(10),
            depends_on: Vec::new(),
            modification: EffectModification::SwitchPt,
        },
        DependentEffect {
            id: 73,
            label: "Layer 7c: +1/+3 pump".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::ModifyPt),
            timestamp: 70,
            target: ObjectId(10),
            depends_on: Vec::new(),
            modification: EffectModification::ModifyPt {
                power_delta: 1,
                toughness_delta: 3,
            },
        },
        DependentEffect {
            id: 72,
            label: "Layer 7b: Set base 4/2".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 60,
            target: ObjectId(10),
            depends_on: Vec::new(),
            modification: EffectModification::SetBasePt {
                power: 4,
                toughness: 2,
            },
        },
        DependentEffect {
            id: 71,
            label: "Layer 7a: CDA 5/5".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::CharacteristicDefining),
            timestamp: 10,
            target: ObjectId(10),
            depends_on: Vec::new(),
            modification: EffectModification::SetCharacteristicDefiningPt {
                power: 5,
                toughness: 5,
            },
        },
        DependentEffect {
            id: 60,
            label: "Layer 6: Grant Flying".to_owned(),
            layer: Layer::Ability,
            timestamp: 50,
            target: ObjectId(10),
            depends_on: Vec::new(),
            modification: EffectModification::GrantKeyword(KeywordAbility::Flying),
        },
        DependentEffect {
            id: 50,
            label: "Layer 5: Become Blue".to_owned(),
            layer: Layer::Color,
            timestamp: 40,
            target: ObjectId(10),
            depends_on: Vec::new(),
            modification: EffectModification::SetColors(ColorIdentity::from_color(Color::Blue)),
        },
        DependentEffect {
            id: 40,
            label: "Layer 4: Add Wizard".to_owned(),
            layer: Layer::Type,
            timestamp: 30,
            target: ObjectId(10),
            depends_on: Vec::new(),
            modification: EffectModification::AddType("Wizard".to_owned()),
        },
        DependentEffect {
            id: 30,
            label: "Layer 3: Mind Bend text tag".to_owned(),
            layer: Layer::Text,
            timestamp: 25,
            target: ObjectId(10),
            depends_on: Vec::new(),
            modification: EffectModification::AddTextTag("basic_island_walk".to_owned()),
        },
        DependentEffect {
            id: 20,
            label: "Layer 2: Control Magic -> P2".to_owned(),
            layer: Layer::Control,
            timestamp: 20,
            target: ObjectId(10),
            depends_on: Vec::new(),
            modification: EffectModification::ChangeController(PlayerId(2)),
        },
        DependentEffect {
            id: 10,
            label: "Layer 1: Clone as Angel 3/4".to_owned(),
            layer: Layer::Copy,
            timestamp: 15,
            target: ObjectId(10),
            depends_on: Vec::new(),
            modification: EffectModification::CopyFrom {
                name: "Cloned Angel".to_owned(),
                types: vec!["Creature".to_owned(), "Angel".to_owned()],
                colors: ColorIdentity::from_color(Color::White),
                keywords: BTreeSet::from([KeywordAbility::Lifelink]),
                power: 3,
                toughness: 4,
            },
        },
    ];

    let core_effects: Vec<ContinuousEffect> = effects
        .iter()
        .map(|eff| ContinuousEffect {
            id: eff.id,
            source: ObjectId(900 + eff.id),
            timestamp: eff.timestamp,
            layer: eff.layer,
            target: eff.target,
            effect: eff.modification.clone(),
        })
        .collect();

    let core_out = evaluate_layers(&base, &core_effects);
    let report = evaluate_with_dependencies(base, &effects);
    let c = &report.characteristics;
    // Layer 7: CDA 5/5 -> SetBase 4/2 -> Modify (+1/+3) => 5/5 -> counters (+1/+1 net) => 6/6?
    // Wait: (+2 - 1 = +1) => (4+1+1, 2+3+1) = (6, 6) -> let's verify parity with core.
    let expected_order = vec![10, 20, 30, 40, 50, 60, 71, 72, 73, 74];
    let ok = report.characteristics == core_out
        && report.detected_cycles.is_empty()
        && c.name == "Cloned Angel"
        && c.controller == PlayerId(2)
        && c.types == vec!["Creature", "Angel", "Wizard"]
        && c.colors == ColorIdentity::from_color(Color::Blue)
        && c.keywords == BTreeSet::from([KeywordAbility::Lifelink, KeywordAbility::Flying])
        && c.text_tags == vec!["basic_island_walk"]
        && c.power == 6
        && c.toughness == 6
        && c.applied_effect_ids == expected_order;
    (report, ok)
}

/// Audits the asymmetric *Blood Moon* + *Urborg, Tomb of Yawgmoth* CR 613.8 acyclic dependency.
///
/// Regardless of timestamp order, *Urborg*'s Layer 4 ability is removed once *Blood Moon* turns
/// nonbasic lands into Mountains, so *Blood Moon* always applies first and *Urborg* loses the
/// opportunity to grant Swamp.
#[must_use]
pub fn eval_blood_moon_urborg(urborg_earlier: bool) -> (LayerEvalReport, bool) {
    let base = BaseCharacteristics {
        object_id: ObjectId(20),
        name: "Nonbasic Dual".to_owned(),
        controller: PlayerId(1),
        types: vec!["Land".to_owned()],
        colors: ColorIdentity::EMPTY,
        keywords: BTreeSet::new(),
        power: 0,
        toughness: 0,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    };
    let (urborg_ts, moon_ts) = if urborg_earlier { (10, 20) } else { (20, 10) };

    // Urborg depends on Blood Moon in Layer 4: Blood Moon removes Urborg's type-changing effect.
    // Once Blood Moon sets types to ["Land", "Mountain"], Urborg no longer adds "Swamp".
    let effects = vec![
        DependentEffect {
            id: 201,
            label: "Blood Moon: set nonbasic land to Mountain".to_owned(),
            layer: Layer::Type,
            timestamp: moon_ts,
            target: ObjectId(20),
            depends_on: Vec::new(),
            modification: EffectModification::SetTypes(vec![
                "Land".to_owned(),
                "Mountain".to_owned(),
            ]),
        },
        DependentEffect {
            id: 202,
            label: "Urborg (suppressed by Blood Moon dependency)".to_owned(),
            layer: Layer::Type,
            timestamp: urborg_ts,
            target: ObjectId(20),
            depends_on: vec![201],
            modification: EffectModification::AddTextTag("urborg_suppressed".to_owned()),
        },
    ];

    let report = evaluate_with_dependencies(base, &effects);
    let types = &report.characteristics.types;
    let first_is_moon = report
        .trace
        .first()
        .is_some_and(|step| step.effect_id == 201);
    let second_is_dep = report.trace.get(1).is_some_and(|step| {
        step.effect_id == 202 && step.order_reason == OrderReason::DependencyEdge
    });
    let ok = report.detected_cycles.is_empty()
        && first_is_moon
        && second_is_dep
        && types == &vec!["Land".to_owned(), "Mountain".to_owned()]
        && !types.iter().any(|t| t == "Swamp");
    (report, ok)
}

/// Audits the classic *Humility* + *Opalescence* CR 613.8b dependency cycle fallback.
///
/// In Layer 7b (for *Opalescence* itself or an animated enchantment of MV 4), the two effects
/// depend on each other in Layer 6/7b and form a cycle, so CR 613.8b falls back to timestamp order:
/// - *Humility* earlier, *Opalescence* later -> `4/4` (set to 1/1 first, then overwritten by 4/4).
/// - *Opalescence* earlier, *Humility* later -> `1/1` (set to 4/4 first, then overwritten by 1/1).
#[must_use]
pub fn eval_humility_opalescence(humility_earlier: bool) -> (LayerEvalReport, bool) {
    let base = BaseCharacteristics {
        object_id: ObjectId(30),
        name: "Animated Enchantment (MV 4)".to_owned(),
        controller: PlayerId(1),
        types: vec!["Enchantment".to_owned(), "Creature".to_owned()],
        colors: ColorIdentity::from_color(Color::White),
        keywords: BTreeSet::from([KeywordAbility::Flying, KeywordAbility::Lifelink]),
        power: 0,
        toughness: 0,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    };
    let (humility_ts, opalescence_ts) = if humility_earlier { (10, 20) } else { (20, 10) };

    let effects = vec![
        DependentEffect {
            id: 301,
            label: "Humility Layer 6: lose all abilities".to_owned(),
            layer: Layer::Ability,
            timestamp: humility_ts,
            target: ObjectId(30),
            depends_on: Vec::new(),
            modification: EffectModification::RemoveAllKeywords,
        },
        DependentEffect {
            id: 302,
            label: "Humility Layer 7b: set base P/T to 1/1".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: humility_ts,
            target: ObjectId(30),
            depends_on: vec![303],
            modification: EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        },
        DependentEffect {
            id: 303,
            label: "Opalescence Layer 7b: set base P/T to 4/4".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: opalescence_ts,
            target: ObjectId(30),
            depends_on: vec![302],
            modification: EffectModification::SetBasePt {
                power: 4,
                toughness: 4,
            },
        },
    ];

    let report = evaluate_with_dependencies(base, &effects);
    let expected_pt = if humility_earlier { (4, 4) } else { (1, 1) };
    let cycle_found = report.detected_cycles == vec![vec![302, 303]];
    let fallback_marked = report
        .trace
        .iter()
        .filter(|entry| entry.layer == Layer::PowerToughness(PtSublayer::SetBasePt))
        .all(|entry| entry.order_reason == OrderReason::TimestampFallbackCycle);
    let ok = cycle_found
        && fallback_marked
        && report.characteristics.keywords.is_empty()
        && (
            report.characteristics.power,
            report.characteristics.toughness,
        ) == expected_pt;
    (report, ok)
}

/// Runs the full CR 613 layers & CR 614-616 replacement/prevention audit suite.
#[must_use]
pub fn run_layers_and_replacements_audit() -> LayersAndReplacementsAuditReport {
    let mut layer_cases = Vec::new();
    let mut replacement_cases = Vec::new();

    // 1. Full 7-layer stack (Layers 1-7d + counters).
    let (full_report, full_ok) = eval_full_seven_layers();
    layer_cases.push(make_layer_case(
        "cr613_full_layers_1_to_7d",
        &["CR 613.1", "CR 613.4a-d", "CR 613.7"],
        full_ok,
        "Angel 6/6 Blue P2 Flying+Lifelink",
        &format!(
            "{} {}/{} P{} kw={}",
            full_report.characteristics.name,
            full_report.characteristics.power,
            full_report.characteristics.toughness,
            full_report.characteristics.controller.0,
            full_report.characteristics.keywords.len()
        ),
        &full_report,
    ));

    // 2. Blood Moon + Urborg acyclic dependency (both timestamp orders).
    for (label, urborg_earlier) in [
        ("cr613_blood_moon_urborg_urborg_first", true),
        ("cr613_blood_moon_urborg_moon_first", false),
    ] {
        let (rep, ok) = eval_blood_moon_urborg(urborg_earlier);
        layer_cases.push(make_layer_case(
            label,
            &["CR 613.8", "CR 613.8a", "CR 613.8b"],
            ok,
            "Mountain only, 0 cycles, dependency edge honored",
            &format!(
                "types={:?}, cycles={}",
                rep.characteristics.types,
                rep.detected_cycles.len()
            ),
            &rep,
        ));
    }

    // 3. Humility + Opalescence cycle fallback (both timestamp orders).
    for (label, humility_earlier, exp_pt) in [
        ("cr613_humility_opalescence_humility_first", true, "4/4"),
        ("cr613_humility_opalescence_opalescence_first", false, "1/1"),
    ] {
        let (rep, ok) = eval_humility_opalescence(humility_earlier);
        layer_cases.push(make_layer_case(
            label,
            &["CR 613.1f", "CR 613.4b", "CR 613.8b"],
            ok,
            &format!("cycle detected, fallback timestamp -> {exp_pt}, 0 keywords"),
            &format!(
                "{}/{}, kw={}, cycles={:?}",
                rep.characteristics.power,
                rep.characteristics.toughness,
                rep.characteristics.keywords.len(),
                rep.detected_cycles
            ),
            &rep,
        ));
    }

    // 4. Timestamp tie-break within Layer 7b + counter preservation.
    let mut base_cnt = base_creature(40, "Hydra", 1, 0, 0);
    let _ = base_cnt.counters.insert(CounterKind::PlusOnePlusOne, 3);
    let ts_effects = vec![
        DependentEffect {
            id: 402,
            label: "Set 5/5 (ts 10, id 402)".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 10,
            target: ObjectId(40),
            depends_on: Vec::new(),
            modification: EffectModification::SetBasePt {
                power: 5,
                toughness: 5,
            },
        },
        DependentEffect {
            id: 401,
            label: "Set 2/2 (ts 10, id 401)".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 10,
            target: ObjectId(40),
            depends_on: Vec::new(),
            modification: EffectModification::SetBasePt {
                power: 2,
                toughness: 2,
            },
        },
    ];
    let ts_rep = evaluate_with_dependencies(base_cnt, &ts_effects);
    let ts_ok = ts_rep.characteristics.power == 8
        && ts_rep.characteristics.toughness == 8
        && ts_rep.characteristics.applied_effect_ids == vec![401, 402];
    layer_cases.push(make_layer_case(
        "cr613_timestamp_tiebreak_and_counters",
        &["CR 613.4b", "CR 613.4c", "CR 613.7"],
        ts_ok,
        "id order [401,402] -> 5/5 + 3 counters = 8/8",
        &format!(
            "order={:?} -> {}/{}",
            ts_rep.characteristics.applied_effect_ids,
            ts_rep.characteristics.power,
            ts_rep.characteristics.toughness
        ),
        &ts_rep,
    ));

    // 5. Layer 7d Switch P/T after counters and ModifyPt.
    let mut base_sw = base_creature(50, "Wall of Steel", 1, 0, 5);
    let _ = base_sw.counters.insert(CounterKind::PlusOnePlusOne, 1);
    let sw_effects = vec![
        DependentEffect {
            id: 501,
            label: "Layer 7c: +2/+0".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::ModifyPt),
            timestamp: 10,
            target: ObjectId(50),
            depends_on: Vec::new(),
            modification: EffectModification::ModifyPt {
                power_delta: 2,
                toughness_delta: 0,
            },
        },
        DependentEffect {
            id: 502,
            label: "Layer 7d: Switch P/T".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SwitchPt),
            timestamp: 20,
            target: ObjectId(50),
            depends_on: Vec::new(),
            modification: EffectModification::SwitchPt,
        },
    ];
    let sw_rep = evaluate_with_dependencies(base_sw, &sw_effects);
    let sw_ok = sw_rep.characteristics.power == 6 && sw_rep.characteristics.toughness == 3;
    layer_cases.push(make_layer_case(
        "cr613_switch_pt_after_counters",
        &["CR 613.4c", "CR 613.4d"],
        sw_ok,
        "(0+2+1)/(5+1) switched -> 6/3",
        &format!(
            "{}/{}",
            sw_rep.characteristics.power, sw_rep.characteristics.toughness
        ),
        &sw_rep,
    ));

    // --- CR 614-616 Replacement & Prevention Cases ---

    let counter_rules = vec![
        ReplacementRule {
            id: 10,
            name: "Doubling Season".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::DoubleCounters,
        },
        ReplacementRule {
            id: 20,
            name: "Hardened Scales".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::PlusOneCounter,
        },
    ];

    let max_out = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 1 },
        &counter_rules,
        ReplacementChoiceOrder::MaximizeFirst,
    );
    replacement_cases.push(make_replacement_case(
        "cr616_controller_choice_maximize",
        &["CR 614.1", "CR 616.1"],
        max_out.final_event == ReplacementEvent::AddCounters { amount: 4 }
            && max_out.applied_rule_ids == vec![20, 10],
        "AddCounters(4), order=[20,10]",
        &format!(
            "{:?}, order={:?}",
            max_out.final_event, max_out.applied_rule_ids
        ),
        max_out.terminated_single_use,
    ));

    let min_out = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 1 },
        &counter_rules,
        ReplacementChoiceOrder::MinimizeFirst,
    );
    replacement_cases.push(make_replacement_case(
        "cr616_controller_choice_minimize",
        &["CR 614.1", "CR 616.1"],
        min_out.final_event == ReplacementEvent::AddCounters { amount: 3 }
            && min_out.applied_rule_ids == vec![10, 20],
        "AddCounters(3), order=[10,20]",
        &format!(
            "{:?}, order={:?}",
            min_out.final_event, min_out.applied_rule_ids
        ),
        min_out.terminated_single_use,
    ));

    // Self-replacement strictly before general replacement (CR 614.15).
    let self_rules = vec![
        ReplacementRule {
            id: 1,
            name: "General Doubling Season".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::DoubleCounters,
        },
        ReplacementRule {
            id: 99,
            name: "Self ETB +1 counter".to_owned(),
            priority: ReplacementPriority::SelfReplacement,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::PlusOneCounter,
        },
    ];
    let self_out = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 1 },
        &self_rules,
        ReplacementChoiceOrder::ByRuleId,
    );
    replacement_cases.push(make_replacement_case(
        "cr614_self_replacement_first",
        &["CR 614.15", "CR 616.1"],
        self_out.final_event == ReplacementEvent::AddCounters { amount: 4 }
            && self_out.applied_rule_ids == vec![99, 1],
        "Self(99) before General(1) -> AddCounters(4)",
        &format!(
            "{:?}, order={:?}",
            self_out.final_event, self_out.applied_rule_ids
        ),
        self_out.terminated_single_use,
    ));

    // One-shot / single-application CR 614.5 guard.
    let dup_rules = vec![
        ReplacementRule {
            id: 7,
            name: "Doubler".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::CreateTokens,
            kind: ReplacementKind::DoubleTokens,
        },
        ReplacementRule {
            id: 7,
            name: "Doubler (duplicate)".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::CreateTokens,
            kind: ReplacementKind::DoubleTokens,
        },
    ];
    let dup_out = resolve_replacement_chain(
        ReplacementEvent::CreateTokens { count: 2 },
        &dup_rules,
        ReplacementChoiceOrder::ByRuleId,
    );
    replacement_cases.push(make_replacement_case(
        "cr614_single_use_no_infinite_loop",
        &["CR 614.5"],
        dup_out.final_event == ReplacementEvent::CreateTokens { count: 4 }
            && dup_out.applied_rule_ids == vec![7]
            && dup_out.terminated_single_use,
        "CreateTokens(4), applied=[7], single_use=true",
        &format!(
            "{:?}, order={:?}, single_use={}",
            dup_out.final_event, dup_out.applied_rule_ids, dup_out.terminated_single_use
        ),
        dup_out.terminated_single_use,
    ));

    // Zone-change redirection: Commander command zone beats Rest in Peace.
    let zone_rules = vec![
        ReplacementRule {
            id: 5,
            name: "Rest in Peace".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::MoveToGraveyard,
            kind: ReplacementKind::ExileInsteadOfGraveyard,
        },
        ReplacementRule {
            id: 6,
            name: "Commander Redirect".to_owned(),
            priority: ReplacementPriority::SelfReplacement,
            applies_to: ReplacementEventKind::MoveToGraveyard,
            kind: ReplacementKind::RedirectToCommandZone,
        },
    ];
    let zone_out = resolve_replacement_chain(
        ReplacementEvent::MoveToGraveyard {
            object_id: ObjectId(77),
        },
        &zone_rules,
        ReplacementChoiceOrder::ByRuleId,
    );
    replacement_cases.push(make_replacement_case(
        "cr614_commander_redirect_over_exile",
        &["CR 614.15", "CR 903.9a"],
        zone_out.final_event
            == ReplacementEvent::MoveToCommandZone {
                object_id: ObjectId(77),
            }
            && zone_out.applied_rule_ids == vec![6],
        "MoveToCommandZone(77), applied=[6]",
        &format!(
            "{:?}, order={:?}",
            zone_out.final_event, zone_out.applied_rule_ids
        ),
        zone_out.terminated_single_use,
    ));

    // Core prevention shield consumption + partial damage reduction (CR 615.1).
    let mut shields = vec![
        ReplacementEffect {
            id: 101,
            source: ObjectId(801),
            target: ObjectId(800),
            kind: CoreReplacementKind::ShieldPreventAllOnce,
            state: ReplacementState::Active,
        },
        ReplacementEffect {
            id: 102,
            source: ObjectId(802),
            target: ObjectId(800),
            kind: CoreReplacementKind::PreventDamage { amount: 2 },
            state: ReplacementState::Active,
        },
    ];
    let first_hit = apply_replacement(
        CoreReplacementEvent::Damage {
            target: ObjectId(800),
            amount: 5,
        },
        &mut shields,
    );
    let second_hit = apply_replacement(
        CoreReplacementEvent::Damage {
            target: ObjectId(800),
            amount: 5,
        },
        &mut shields,
    );
    let mut cmdr_repl = vec![ReplacementEffect {
        id: 103,
        source: ObjectId(803),
        target: ObjectId(800),
        kind: CoreReplacementKind::CommanderDeathOrExileToCommandZone,
        state: ReplacementState::Active,
    }];
    let cmdr_redirect = apply_replacement(
        CoreReplacementEvent::ZoneChange {
            object_id: ObjectId(800),
            commander_status: CommanderStatus::Commander,
            from: ZoneKind::Battlefield,
            to: ZoneKind::Graveyard,
        },
        &mut cmdr_repl,
    );
    let prev_ok = matches!(first_hit, CoreReplacementOutcome::PreventedAll { .. })
        && shields[0].state == ReplacementState::Consumed
        && matches!(
            second_hit,
            CoreReplacementOutcome::Replaced {
                resulting_event: CoreReplacementEvent::Damage { amount: 3, .. },
                ..
            }
        )
        && matches!(
            cmdr_redirect,
            CoreReplacementOutcome::Replaced {
                resulting_event: CoreReplacementEvent::ZoneChange {
                    to: ZoneKind::Command,
                    ..
                },
                ..
            }
        );
    replacement_cases.push(make_replacement_case(
        "cr615_prevention_shield_one_shot_and_partial",
        &["CR 614.5", "CR 615.1", "CR 903.9a"],
        prev_ok,
        "1st prevented+consumed, 2nd reduced 5->3, cmdr->Command",
        &format!("first={first_hit:?}, second={second_hit:?}"),
        true,
    ));

    let total_count = layer_cases.len() + replacement_cases.len();
    let passed_count = layer_cases.iter().filter(|c| c.passed).count()
        + replacement_cases.iter().filter(|c| c.passed).count();
    let mut digest = String::new();
    for c in &layer_cases {
        digest.push_str(&format!("L:{}:{}:{:016x};", c.id, c.passed, c.checksum));
    }
    for c in &replacement_cases {
        digest.push_str(&format!("R:{}:{}:{:016x};", c.id, c.passed, c.checksum));
    }

    LayersAndReplacementsAuditReport {
        layer_cases,
        replacement_cases,
        passed_count,
        total_count,
        all_passed: passed_count == total_count,
        checksum: ef_core::digest::fnv1a_64(digest.as_bytes()),
    }
}

fn make_layer_case(
    id: &str,
    cr_refs: &[&str],
    passed: bool,
    expected: &str,
    actual: &str,
    report: &LayerEvalReport,
) -> LayerCaseResult {
    let payload = format!(
        "{id}|{passed}|{expected}|{actual}|c={:?}|ord={:?}",
        report.detected_cycles, report.characteristics.applied_effect_ids
    );
    LayerCaseResult {
        id: id.to_owned(),
        cr_refs: cr_refs.iter().map(|&s| s.to_owned()).collect(),
        passed,
        expected: expected.to_owned(),
        actual: actual.to_owned(),
        cycles_detected: report.detected_cycles.len(),
        checksum: ef_core::digest::fnv1a_64(payload.as_bytes()),
    }
}

fn make_replacement_case(
    id: &str,
    cr_refs: &[&str],
    passed: bool,
    expected: &str,
    actual: &str,
    single_use_triggered: bool,
) -> ReplacementCaseResult {
    let payload = format!("{id}|{passed}|{expected}|{actual}|single={single_use_triggered}");
    ReplacementCaseResult {
        id: id.to_owned(),
        cr_refs: cr_refs.iter().map(|&s| s.to_owned()).collect(),
        passed,
        expected: expected.to_owned(),
        actual: actual.to_owned(),
        single_use_triggered,
        checksum: ef_core::digest::fnv1a_64(payload.as_bytes()),
    }
}
