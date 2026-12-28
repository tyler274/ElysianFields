//! Deterministic multi-run 3-plane Divergent Universe and Currency Wars soak harness.

use ef_currency_wars::{
    CurrencyBoard, EconomyWallet, EquipmentComponent, MAX_LEVEL, MIN_LEVEL, OfferState,
    RoundOutcome, ShopOffer, StarRank, UnitPosition, default_unit_pool, evaluate_bonds, level_odds,
    synthesize,
};
use ef_mtg_rules::PlayerId;
use ef_roguelike_core::{
    Blessing, BlessingEnhancement, BlessingTier, Curio, CurioKind, DayNightPhase,
    DivergentEquation, DomainKind, EquationTier, ExpeditionMode, GoldenBloodBoon, HsrPath,
    MAX_THRESHOLD_PROTOCOL, PLANE_COUNT, PlaneIndex, RoguelikeRunState, RunSaveFile,
    ThresholdProtocol,
};
use serde::{Deserialize, Serialize};

use crate::{Fnv1a, mix_seed};

const DEFAULT_SQUAD_HP: u32 = 100;
const INITIAL_WALLET_GOLD: u32 = 60;

/// Maximum permitted expedition runs in a single [`run_roguelike_soak`] call.
pub const MAX_ROGUELIKE_SOAK_RUNS: usize = 10_000;

/// Configuration controlling a deterministic Roguelike and Currency Wars soak run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoguelikeSoakConfig {
    /// Number of complete 3-plane expedition runs to simulate.
    pub runs: usize,
    /// Root deterministic seed used to derive per-run seeds.
    pub base_seed: u64,
}

/// Summary report emitted by [`run_roguelike_soak`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoguelikeSoakReport {
    /// Number of 3-plane runs completed.
    pub runs_completed: usize,
    /// Total number of planes validated for 100% entry-to-Boss reachability.
    pub planes_verified: usize,
    /// Total number of Currency Wars 3-to-1 star merges executed during soak runs.
    pub star_merges_executed: usize,
    /// Total number of `RunSaveFile` + `RoguelikeRunState` JSON round-trips verified.
    pub save_roundtrips_verified: usize,
    /// Ordered list of invariant violation descriptions (empty when healthy).
    pub invariant_violations: Vec<String>,
    /// Deterministic FNV-1a fingerprint of the soak pass outcomes.
    pub determinism_hash: u64,
}

/// Executes `config.runs` deterministic 3-plane Divergent Universe + Currency Wars simulations,
/// cycling `ThresholdProtocol(0..=8)` and checking reachability, odds, synthesis symmetry,
/// star merging, and JSON snapshot round-trips.
#[must_use]
pub fn run_roguelike_soak(config: &RoguelikeSoakConfig) -> RoguelikeSoakReport {
    let mut hasher = Fnv1a::new(config.base_seed);
    hasher.write_usize(config.runs);

    let mut report = RoguelikeSoakReport {
        runs_completed: 0,
        planes_verified: 0,
        star_merges_executed: 0,
        save_roundtrips_verified: 0,
        invariant_violations: Vec::new(),
        determinism_hash: 0,
    };

    if config.runs > MAX_ROGUELIKE_SOAK_RUNS {
        report.invariant_violations.push(format!(
            "roguelike soak runs {} exceeds limit {MAX_ROGUELIKE_SOAK_RUNS}",
            config.runs
        ));
        report.determinism_hash = hasher.finish();
        return report;
    }

    verify_global_economy_odds(&mut report, &mut hasher);
    verify_symmetric_synthesis(&mut report, &mut hasher);

    let equations = default_equation_catalog();
    let unit_pool = default_unit_pool();
    let protocol_count = usize::from(MAX_THRESHOLD_PROTOCOL) + 1;

    for run_idx in 0..config.runs {
        let run_seed = mix_seed(config.base_seed, run_idx as u64);
        let protocol_level = (run_idx % protocol_count) as u8;
        let Ok(protocol) = ThresholdProtocol::new(protocol_level) else {
            report.invariant_violations.push(format!(
                "run {run_idx}: invalid threshold protocol {protocol_level}"
            ));
            continue;
        };

        let mode = expedition_mode_for(run_idx);
        let Ok(mut run) = RoguelikeRunState::new(
            run_seed,
            mode,
            protocol,
            DEFAULT_SQUAD_HP,
            equations.clone(),
        ) else {
            report
                .invariant_violations
                .push(format!("run {run_idx}: failed to initialize run state"));
            continue;
        };

        hasher.write_u64(run_seed);
        hasher.write_u8(protocol.level());

        verify_three_plane_reachability(run_idx, &run, &mut report, &mut hasher);
        traverse_and_populate_run(run_idx, run_seed, &mut run, &mut report, &mut hasher);
        simulate_currency_wars_pass(run_idx, run_seed, &unit_pool, &mut report, &mut hasher);
        verify_save_and_snapshot_roundtrip(run_idx, &run, &mut report, &mut hasher);

        report.runs_completed = report.runs_completed.saturating_add(1);
    }

    report.determinism_hash = hasher.finish();
    report
}

fn verify_global_economy_odds(report: &mut RoguelikeSoakReport, hasher: &mut Fnv1a) {
    for level in MIN_LEVEL..=MAX_LEVEL {
        let odds = level_odds(level);
        let total: u16 = odds
            .iter()
            .copied()
            .fold(0u16, |acc, v| acc.saturating_add(u16::from(v)));
        if total != 100 {
            report.invariant_violations.push(format!(
                "level_odds({level}) summed to {total}, expected 100"
            ));
        }
        hasher.write_u8(level);
        hasher.write_bytes(&odds);
    }
}

fn verify_symmetric_synthesis(report: &mut RoguelikeSoakReport, hasher: &mut Fnv1a) {
    for &first in &EquipmentComponent::ALL {
        for &second in &EquipmentComponent::ALL {
            let ab = synthesize(first, second);
            let ba = synthesize(second, first);
            if ab != ba {
                report.invariant_violations.push(format!(
                    "asymmetric synthesis for ({first:?}, {second:?}): `{}` != `{}`",
                    ab.id, ba.id
                ));
            }
            if ab.components[0] > ab.components[1] {
                report
                    .invariant_violations
                    .push(format!("non-canonical synthesis order for `{}`", ab.id));
            }
            hasher.write_str(&ab.id);
        }
    }
}

fn expedition_mode_for(run_idx: usize) -> ExpeditionMode {
    match run_idx % 3 {
        0 => ExpeditionMode::solo(PlayerId(0)),
        1 => ExpeditionMode::co_op(vec![PlayerId(0), PlayerId(1)], PlayerId(0))
            .unwrap_or_else(|_| ExpeditionMode::solo(PlayerId(0))),
        _ => ExpeditionMode::co_op(
            vec![PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)],
            PlayerId(0),
        )
        .unwrap_or_else(|_| ExpeditionMode::solo(PlayerId(0))),
    }
}

fn verify_three_plane_reachability(
    run_idx: usize,
    run: &RoguelikeRunState,
    report: &mut RoguelikeSoakReport,
    hasher: &mut Fnv1a,
) {
    for plane_num in 1..=PLANE_COUNT {
        let Ok(plane) = PlaneIndex::new(plane_num) else {
            report
                .invariant_violations
                .push(format!("run {run_idx}: invalid plane index {plane_num}"));
            continue;
        };

        if run.map.plane_reaches_boss(plane) {
            report.planes_verified = report.planes_verified.saturating_add(1);
        } else {
            report.invariant_violations.push(format!(
                "run {run_idx}: plane {plane_num} boss is unreachable from row 0"
            ));
        }

        if plane_num < PLANE_COUNT {
            let boss_links_next = run
                .map
                .boss_node(plane)
                .zip(
                    PlaneIndex::new(plane_num + 1)
                        .ok()
                        .and_then(|p| run.map.entry_node(p)),
                )
                .is_some_and(|(boss, next_entry)| boss.next.contains(&next_entry.id));
            if !boss_links_next {
                report.invariant_violations.push(format!(
                    "run {run_idx}: plane {plane_num} boss missing edge to plane {} entry",
                    plane_num + 1
                ));
            }
        }

        hasher.write_u8(plane_num);
        hasher.write_usize(run.map.plane_nodes(plane).len());
    }
}

fn traverse_and_populate_run(
    run_idx: usize,
    run_seed: u64,
    run: &mut RoguelikeRunState,
    report: &mut RoguelikeSoakReport,
    hasher: &mut Fnv1a,
) {
    let seats: Vec<PlayerId> = run.mode.seats().to_vec();
    if seats.is_empty() {
        report
            .invariant_violations
            .push(format!("run {run_idx}: expedition mode has zero seats"));
        return;
    }
    let final_boss_id = PlaneIndex::new(PLANE_COUNT)
        .ok()
        .and_then(|p| run.map.boss_node(p))
        .map(|node| node.id);

    let mut steps = 0usize;
    let mut reached_final_boss = run.current_node == final_boss_id.unwrap_or(run.current_node);

    run.add_boon(GoldenBloodBoon {
        id: format!("boon-{run_idx}"),
        name: "Dawn and Dusk Signet".to_owned(),
        day_bonus: "Boost opening tempo.".to_owned(),
        night_bonus: "Amplify follow-up damage.".to_owned(),
        active_phase: DayNightPhase::Day,
    });

    while !reached_final_boss && steps < 64 {
        let outgoing = run
            .map
            .node(run.current_node)
            .map(|node| node.next.clone())
            .unwrap_or_default();
        if outgoing.is_empty() {
            break;
        }

        let pick_idx = run.rng.gen_range(outgoing.len());
        let next_id = outgoing[pick_idx];
        match run.move_to_node(next_id) {
            Ok(node) => {
                steps = steps.saturating_add(1);
                let seat = seats[steps % seats.len()];
                let path = HsrPath::ALL[(run_seed as usize + steps) % HsrPath::ALL.len()];
                let enhancement = if steps.is_multiple_of(3) {
                    BlessingEnhancement::Enhanced
                } else {
                    BlessingEnhancement::Base
                };

                if let Err(err) = run.add_blessing(
                    seat,
                    Blessing {
                        id: format!("bless-{run_idx}-{steps}"),
                        name: format!("{path} Insight"),
                        path,
                        tier: BlessingTier::OneStar,
                        enhancement,
                        summary: "Deterministic soak blessing.".to_owned(),
                    },
                ) {
                    report.invariant_violations.push(format!(
                        "run {run_idx}: failed to grant blessing at step {steps}: {err}"
                    ));
                }

                if node.kind == DomainKind::Boss {
                    let phase = run.advance_day_night_cycle();
                    run.add_curio(Curio {
                        id: format!("curio-{run_idx}-{steps}"),
                        name: "Astral Compass".to_owned(),
                        kind: CurioKind::Weighted { target_path: path },
                        summary: "Biases future path offerings.".to_owned(),
                    });
                    hasher.write_u8(u8::from(matches!(phase, DayNightPhase::Night)));
                }

                hasher.write_u32(node.id.0);
                if Some(node.id) == final_boss_id {
                    reached_final_boss = true;
                }
            }
            Err(err) => {
                report.invariant_violations.push(format!(
                    "run {run_idx}: illegal traversal step {steps}: {err}"
                ));
                break;
            }
        }
    }

    if !reached_final_boss {
        report
            .invariant_violations
            .push(format!("run {run_idx}: failed to traverse to plane 3 boss"));
    }
}

fn simulate_currency_wars_pass(
    run_idx: usize,
    run_seed: u64,
    unit_pool: &[ef_currency_wars::UnitTemplate],
    report: &mut RoguelikeSoakReport,
    hasher: &mut Fnv1a,
) {
    if unit_pool.is_empty() {
        report
            .invariant_violations
            .push(format!("run {run_idx}: currency wars unit pool is empty"));
        return;
    }
    let mut wallet = EconomyWallet::new(INITIAL_WALLET_GOLD);
    let mut board = CurrencyBoard::with_pool(run_seed, unit_pool.to_vec());

    // Execute a deterministic round income settlement and XP purchase.
    let outcome = if run_idx.is_multiple_of(2) {
        RoundOutcome::Victory
    } else {
        RoundOutcome::Defeat
    };
    let income = wallet.settle_round_income(outcome);
    if wallet.buy_xp().is_err() {
        report
            .invariant_violations
            .push(format!("run {run_idx}: expected affordable buy_xp"));
    }

    // Roll the shop normally to exercise level-odds sampling.
    if board.roll_shop(&mut wallet).is_err() {
        report
            .invariant_violations
            .push(format!("run {run_idx}: expected successful shop roll"));
    }

    // Guarantee one deterministic 3-to-1 star merge with synthesized equipment transfer.
    let merge_template = &unit_pool[run_idx % unit_pool.len()];
    let deployed_id = board.add_unit_direct(merge_template, StarRank::One, UnitPosition::OnField);
    let _ = board.add_unit_direct(merge_template, StarRank::One, UnitPosition::Bench);

    let comp_a = EquipmentComponent::ALL[run_idx % EquipmentComponent::ALL.len()];
    let comp_b = EquipmentComponent::ALL[(run_idx + 2) % EquipmentComponent::ALL.len()];
    if let Err(err) = board.equip_item(deployed_id, synthesize(comp_a, comp_b)) {
        report
            .invariant_violations
            .push(format!("run {run_idx}: failed to equip test item: {err}"));
    }

    board.shop = vec![ShopOffer {
        slot: 0,
        unit: merge_template.clone(),
        purchased: OfferState::Available,
    }];

    match board.purchase_and_auto_merge(&mut wallet, 0) {
        Ok(purchase) => {
            if purchase.final_star != StarRank::Two || purchase.merges_performed < 1 {
                report.invariant_violations.push(format!(
                    "run {run_idx}: expected 1* -> 2* merge, got {:?} ({} merges)",
                    purchase.final_star, purchase.merges_performed
                ));
            }
            report.star_merges_executed = report
                .star_merges_executed
                .saturating_add(purchase.merges_performed as usize);
            hasher.write_u32(purchase.merges_performed);
        }
        Err(err) => {
            report
                .invariant_violations
                .push(format!("run {run_idx}: star merge purchase failed: {err}"));
        }
    }

    let bonds = evaluate_bonds(&board.units);
    hasher.write_u32(income.total);
    hasher.write_u32(wallet.gold);
    hasher.write_u8(wallet.level);
    hasher.write_usize(board.units.len());
    hasher.write_usize(bonds.len());
}

fn verify_save_and_snapshot_roundtrip(
    run_idx: usize,
    run: &RoguelikeRunState,
    report: &mut RoguelikeSoakReport,
    hasher: &mut Fnv1a,
) {
    let save = run.extract_save_file();
    let save_ok = match serde_json::to_string(&save)
        .and_then(|json| serde_json::from_str::<RunSaveFile>(&json))
    {
        Ok(decoded) if decoded == save => true,
        Ok(_) => {
            report
                .invariant_violations
                .push(format!("run {run_idx}: RunSaveFile round-trip mismatch"));
            false
        }
        Err(err) => {
            report
                .invariant_violations
                .push(format!("run {run_idx}: RunSaveFile serde failure: {err}"));
            false
        }
    };

    let snapshot_ok = match run
        .to_snapshot_json()
        .and_then(|json| RoguelikeRunState::from_snapshot_json(&json))
    {
        Ok(decoded) if &decoded == run => true,
        Ok(_) => {
            report.invariant_violations.push(format!(
                "run {run_idx}: RoguelikeRunState round-trip mismatch"
            ));
            false
        }
        Err(err) => {
            report.invariant_violations.push(format!(
                "run {run_idx}: RoguelikeRunState snapshot failure: {err}"
            ));
            false
        }
    };

    if save_ok && snapshot_ok {
        report.save_roundtrips_verified = report.save_roundtrips_verified.saturating_add(1);
    }

    hasher.write_u32(save.squad_hp_remaining);
    hasher.write_usize(save.curios.len());
    hasher.write_usize(save.equations_status.len());
}

fn default_equation_catalog() -> Vec<DivergentEquation> {
    vec![
        DivergentEquation {
            id: "eq-astral-bastion".to_owned(),
            name: "Astral Bastion".to_owned(),
            tier: EquationTier::OneStar,
            primary_path: HsrPath::Preservation,
            primary_required: 2,
            secondary_path: HsrPath::Destruction,
            secondary_required: 1,
            effect_summary: "Converts shields into retaliation bursts.".to_owned(),
        },
        DivergentEquation {
            id: "eq-swift-echo".to_owned(),
            name: "Swift Echo".to_owned(),
            tier: EquationTier::TwoStar,
            primary_path: HsrPath::Hunt,
            primary_required: 2,
            secondary_path: HsrPath::Elation,
            secondary_required: 2,
            effect_summary: "Follow-up actions advance the next turn.".to_owned(),
        },
    ]
}
