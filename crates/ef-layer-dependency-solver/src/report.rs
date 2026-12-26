//! Typed showcase report API for `[G48.4]` MCP/CLI and vertical-slice wiring.

use serde::{Deserialize, Serialize};

use crate::error::LayerSolverError;
use crate::fixtures::{
    JudgeFixture, blood_moon_and_urborg, dress_down_and_magus_of_the_moon, dryad_and_blood_moon,
    humility_and_opalescence, ids, multi_layer_three_way_cycle_stress,
    mycosynth_lattice_and_march_of_the_machines, painters_servant_and_grindstone,
    three_way_layer4_cycle, yixlid_jailer_and_humility_auras,
};
use crate::solver::{objects_share_color, solve_layers};
use crate::types::fnv1a_64_hex;

/// Compact summary of one canonical judge fixture evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixtureSummary {
    /// Fixture identifier.
    pub name: String,
    /// Number of applied trace steps.
    pub trace_steps: usize,
    /// Number of skipped effects (removed before applying).
    pub skipped_effects: usize,
    /// Number of CR 613.8a dependency edges observed.
    pub dependency_edges: usize,
    /// Number of CR 613.8b dependency cycles broken via timestamp order.
    pub cycles_broken: usize,
    /// Number of battlefield creatures left at toughness `<= 0`.
    pub zero_toughness_creatures: usize,
    /// Human-readable assertion outcome note.
    pub outcome_note: String,
    /// Deterministic FNV-1a 64-bit hex digest.
    pub digest_hex: String,
}

/// Top-level showcase report returned by [`run_layer_dependency_solver_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerDependencySolverReport {
    /// Showcase schema version.
    pub schema_version: u32,
    /// Total canonical fixtures evaluated.
    pub fixtures_run: usize,
    /// Total CR 613.8a dependency edges detected across all fixtures.
    pub total_dependency_edges: usize,
    /// Total CR 613.8b cycles broken across all fixtures.
    pub total_cycles_broken: usize,
    /// Whether every canonical fixture met its expected judge ruling invariant.
    pub all_invariants_passed: bool,
    /// Per-fixture summaries.
    pub fixtures: Vec<FixtureSummary>,
    /// Combined deterministic FNV-1a digest over all fixture digests.
    pub digest_hex: String,
}

/// Evaluates all canonical CR 613 judge stress fixtures and returns a typed report.
#[must_use]
pub fn run_layer_dependency_solver_showcase() -> LayerDependencySolverReport {
    let cases: Vec<(JudgeFixture, String, bool)> = vec![
        eval_humility_opalescence(10, 20),
        eval_humility_opalescence(20, 10),
        eval_blood_moon_urborg(10, 20),
        eval_blood_moon_urborg(20, 10),
        eval_dress_down_magus(),
        eval_lattice_march(10, 20),
        eval_lattice_march(20, 10),
        eval_painter_grindstone(false),
        eval_painter_grindstone(true),
        eval_dryad_blood_moon(10, 20),
        eval_dryad_blood_moon(20, 10),
        eval_yixlid_humility_aura(20, 10),
        eval_yixlid_humility_aura(10, 20),
        eval_three_way_cycle(),
        eval_multi_layer_stress(),
    ];

    let mut fixtures = Vec::with_capacity(cases.len());
    let mut total_dependency_edges = 0usize;
    let mut total_cycles_broken = 0usize;
    let mut all_invariants_passed = true;

    for (fixture, note, passed) in cases {
        match solve_layers(&fixture.board, &fixture.effects) {
            Ok(result) => {
                total_dependency_edges += result.dependency_edges.len();
                total_cycles_broken += result.cycle_breaks.len();
                if !passed {
                    all_invariants_passed = false;
                }
                fixtures.push(FixtureSummary {
                    name: fixture.name.to_owned(),
                    trace_steps: result.trace.len(),
                    skipped_effects: result.skipped_effects.len(),
                    dependency_edges: result.dependency_edges.len(),
                    cycles_broken: result.cycle_breaks.len(),
                    zero_toughness_creatures: result.zero_toughness_creatures.len(),
                    outcome_note: note,
                    digest_hex: result.digest_hex,
                });
            }
            Err(err) => {
                all_invariants_passed = false;
                fixtures.push(FixtureSummary {
                    name: fixture.name.to_owned(),
                    trace_steps: 0,
                    skipped_effects: 0,
                    dependency_edges: 0,
                    cycles_broken: 0,
                    zero_toughness_creatures: 0,
                    outcome_note: format!("error: {err}"),
                    digest_hex: "0000000000000000".to_owned(),
                });
            }
        }
    }

    let combined_payload = serde_json::to_vec(&fixtures).unwrap_or_default();
    let digest_hex = fnv1a_64_hex(&combined_payload);

    LayerDependencySolverReport {
        schema_version: 1,
        fixtures_run: fixtures.len(),
        total_dependency_edges,
        total_cycles_broken,
        all_invariants_passed,
        fixtures,
        digest_hex,
    }
}

/// Serializes [`run_layer_dependency_solver_showcase`] as pretty-printed deterministic JSON.
pub fn run_layer_dependency_solver_showcase_json() -> Result<String, LayerSolverError> {
    let report = run_layer_dependency_solver_showcase();
    Ok(serde_json::to_string_pretty(&report)?)
}

fn eval_humility_opalescence(
    humility_ts: u64,
    opalescence_ts: u64,
) -> (JudgeFixture, String, bool) {
    let f = humility_and_opalescence(humility_ts, opalescence_ts);
    let Ok(r) = solve_layers(&f.board, &f.effects) else {
        return (f, "solve failed".to_owned(), false);
    };
    let hum = &r.board.objects[&ids::HUMILITY];
    let bears = &r.board.objects[&ids::GRIZZLY_BEARS];
    let expected_hum = if humility_ts < opalescence_ts { 4 } else { 1 };
    let ok = hum.power == expected_hum
        && hum.toughness == expected_hum
        && hum.abilities.is_empty()
        && bears.power == 1
        && bears.toughness == 1;
    let note = format!(
        "Humility={}/{}, Bears={}/{}",
        hum.power, hum.toughness, bears.power, bears.toughness
    );
    (f, note, ok)
}

fn eval_blood_moon_urborg(moon_ts: u64, urborg_ts: u64) -> (JudgeFixture, String, bool) {
    let f = blood_moon_and_urborg(moon_ts, urborg_ts);
    let Ok(r) = solve_layers(&f.board, &f.effects) else {
        return (f, "solve failed".to_owned(), false);
    };
    let nonbasic = &r.board.objects[&ids::NONBASIC_LAND];
    let basic = &r.board.objects[&ids::BASIC_LAND];
    let ok = nonbasic.has_subtype("Mountain")
        && !nonbasic.has_subtype("Swamp")
        && !basic.has_subtype("Swamp")
        && r.skipped_effects.len() == 1;
    let note = format!(
        "nonbasic={:?}, skipped={}",
        nonbasic.subtypes,
        r.skipped_effects.len()
    );
    (f, note, ok)
}

fn eval_dress_down_magus() -> (JudgeFixture, String, bool) {
    let f = dress_down_and_magus_of_the_moon();
    let Ok(r) = solve_layers(&f.board, &f.effects) else {
        return (f, "solve failed".to_owned(), false);
    };
    let nonbasic = &r.board.objects[&ids::NONBASIC_LAND];
    let magus = &r.board.objects[&ids::MAGUS_OF_THE_MOON];
    let ok = nonbasic.has_subtype("Mountain") && magus.abilities.is_empty();
    let note = format!(
        "nonbasic={:?}, magus_abilities={}",
        nonbasic.subtypes,
        magus.abilities.len()
    );
    (f, note, ok)
}

fn eval_lattice_march(lattice_ts: u64, march_ts: u64) -> (JudgeFixture, String, bool) {
    let f = mycosynth_lattice_and_march_of_the_machines(lattice_ts, march_ts);
    let Ok(r) = solve_layers(&f.board, &f.effects) else {
        return (f, "solve failed".to_owned(), false);
    };
    let land = &r.board.objects[&ids::BASIC_LAND];
    let ok = land.is_card_type("Artifact")
        && land.is_card_type("Creature")
        && land.power == 0
        && land.toughness == 0
        && r.zero_toughness_creatures.contains(&ids::BASIC_LAND);
    let note = format!(
        "land_pt={}/{}, zero_toughness={:?}",
        land.power, land.toughness, r.zero_toughness_creatures
    );
    (f, note, ok)
}

fn eval_painter_grindstone(sleight_to_red: bool) -> (JudgeFixture, String, bool) {
    let f = painters_servant_and_grindstone(sleight_to_red);
    let Ok(r) = solve_layers(&f.board, &f.effects) else {
        return (f, "solve failed".to_owned(), false);
    };
    let shared = objects_share_color(&r.board, ids::GRINDSTONE_CARD_A, ids::GRINDSTONE_CARD_B);
    let hosed = &r.board.objects[&ids::COLOR_HOSED_CREATURE];
    let ok = if sleight_to_red {
        shared && hosed.abilities.contains("flying") && hosed.power == 3
    } else {
        shared && !hosed.abilities.contains("flying") && hosed.power == 2
    };
    let note = format!(
        "grindstone_match={}, hosed_pt={}/{}, flying={}",
        shared,
        hosed.power,
        hosed.toughness,
        hosed.abilities.contains("flying")
    );
    (f, note, ok)
}

fn eval_dryad_blood_moon(dryad_ts: u64, moon_ts: u64) -> (JudgeFixture, String, bool) {
    let f = dryad_and_blood_moon(dryad_ts, moon_ts);
    let Ok(r) = solve_layers(&f.board, &f.effects) else {
        return (f, "solve failed".to_owned(), false);
    };
    let land = &r.board.objects[&ids::NONBASIC_LAND];
    let expected_count = if dryad_ts < moon_ts { 1 } else { 5 };
    let ok = land.subtypes.len() == expected_count && r.dependency_edges.is_empty();
    let note = format!("subtypes={:?}", land.subtypes);
    (f, note, ok)
}

fn eval_yixlid_humility_aura(humility_ts: u64, aura_ts: u64) -> (JudgeFixture, String, bool) {
    let f = yixlid_jailer_and_humility_auras(humility_ts, aura_ts);
    let Ok(r) = solve_layers(&f.board, &f.effects) else {
        return (f, "solve failed".to_owned(), false);
    };
    let wonder = &r.board.objects[&ids::GRAVEYARD_WONDER];
    let bears = &r.board.objects[&ids::GRIZZLY_BEARS];
    let has_flying = bears.abilities.contains("flying");
    // Real judge ruling: Humility strips Yixlid Jailer via CR 613.8a dependency, so Wonder keeps its abilities!
    let ok = wonder.abilities.contains("flying")
        && r.skipped_effects.iter().any(|s| s.effect_id == 7011)
        && (has_flying == (humility_ts < aura_ts));
    let note = format!(
        "wonder_abilities={}, bears_flying={}, yixlid_skipped={}",
        wonder.abilities.len(),
        has_flying,
        r.skipped_effects.iter().any(|s| s.effect_id == 7011)
    );
    (f, note, ok)
}

fn eval_three_way_cycle() -> (JudgeFixture, String, bool) {
    let f = three_way_layer4_cycle(30, 10, 20);
    let Ok(r) = solve_layers(&f.board, &f.effects) else {
        return (f, "solve failed".to_owned(), false);
    };
    let ok = !r.cycle_breaks.is_empty() && r.cycle_breaks[0].chosen_effect_id == 8021;
    let note = format!(
        "cycle_breaks={}, winner={}",
        r.cycle_breaks.len(),
        r.cycle_breaks.first().map_or(0, |c| c.chosen_effect_id)
    );
    (f, note, ok)
}

fn eval_multi_layer_stress() -> (JudgeFixture, String, bool) {
    let f = multi_layer_three_way_cycle_stress();
    let Ok(r) = solve_layers(&f.board, &f.effects) else {
        return (f, "solve failed".to_owned(), false);
    };
    let obj1 = &r.board.objects[&ids::CYCLE_OBJ_1];
    // 1/4 (7b) -> +2/+0 (7c) = 3/4 -> +1/+1 counter (7d) = 4/5 -> switch (7e) = 5/4
    let ok = r.cycle_breaks.len() >= 2
        && obj1.power == 5
        && obj1.toughness == 4
        && obj1.abilities.contains("vigilance")
        && !obj1.abilities.contains("flying")
        && r.board.players[&1].traits.contains("hexproof")
        && r.board.players[&1].max_hand_size.is_none();
    let note = format!(
        "cycles_broken={}, obj1_pt={}/{}, rules={:?}",
        r.cycle_breaks.len(),
        obj1.power,
        obj1.toughness,
        r.board.rules.active_rules
    );
    (f, note, ok)
}
