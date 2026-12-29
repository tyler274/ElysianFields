//! Complex board-state QA torture suite I covering five demanding multiplayer scenarios:
//!
//! - Scenario A: 200+ creature and treasure tokens plus mass board-wipe SBA cleanup.
//! - Scenario B: Deep 12-item LIFO stack across 4 seats with interleaved counterspells and triggers.
//! - Scenario C: Smart auto-pass under contested stack across 4 seats.
//! - Scenario D: Simultaneous Legend Rule (`CR 704.5j`), Saga final chapter (`CR 704.5s`),
//!   and transforming DFC (`CR 712`) preserving `ObjectId` identity.
//! - Scenario E: Monarch crown transfer, Goad attack-target enforcement, and Ante wager
//!   starter-card and learned-design immunity.
//!
//! Zero-Bevy, `#![forbid(unsafe_code)]`, pure integer, zero floats, zero
//! `HashMap`/`HashSet`/`std::time`/`rand`, and `wasm32`-clean.

use std::collections::BTreeSet;

use ef_mtg_mechanics::{
    FaceKind, LegendRuleResolution, LegendaryPermanent, SagaChapter, SagaState,
    advance_saga_on_etb, evaluate_saga_guard, firefly_sam_transforming_dfc,
    flip_tdfc_preserving_identity, mark_saga_stack_clear, resolve_all_legend_violations_unique,
};
use ef_mtg_rules::{
    AbilityId, AutoPassVerdict, CardDefId, ObjectId, PlayerId, Stack, StackItem, StackItemKind,
    TokenStackLedger, decide_autopass_priority, destroy_token_count_pure,
};
use ef_pvpve_betrayal_engine::{
    ESCROW_SEAT_COUNT, EscrowSlotClass, SeatEscrowLedger, SeatExtractionOutcome,
    check_unanimous_ante_gate, resolve_loot_attempt_pure, settle_seat_escrow_pure,
};
use serde::{Deserialize, Serialize};

/// Minimum token swarm threshold required by Scenario A.
pub const SCENARIO_A_MIN_TOKENS: u64 = 200;
/// Creature tokens spawned in Scenario A.
pub const SCENARIO_A_CREATURE_TOKENS: u64 = 160;
/// Treasure tokens spawned in Scenario A.
pub const SCENARIO_A_TREASURE_TOKENS: u64 = 80;
/// Exact initial stack depth pushed in Scenario B.
pub const SCENARIO_B_STACK_DEPTH: usize = 12;

/// Summary of Scenario A (200+ token swarm + mass board-wipe SBA cleanup).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenSwarmWipeReport {
    pub spawned_total: u64,
    pub creature_tokens_spawned: u64,
    pub treasure_tokens_spawned: u64,
    pub destroyed_total: u64,
    pub surviving_total: u64,
    pub dangling_token_ids: usize,
    pub zone_conserved: bool,
    pub passed: bool,
}

/// Summary of Scenario B (12-item 4-seat LIFO stack with counterspells and triggers).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeepStackLifoReport {
    pub initial_depth: usize,
    pub countered_ids: Vec<u64>,
    pub resolved_order_ids: Vec<u64>,
    pub expected_resolved_order_ids: Vec<u64>,
    pub lifo_exact: bool,
    pub all_items_accounted: bool,
    pub passed: bool,
}

/// Per-seat auto-pass decision row in Scenario C.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContestedSeatDecision {
    pub seat: u8,
    pub priority_seat: u8,
    pub auto_pass_enabled: bool,
    pub legal_action_count: u32,
    pub verdict: AutoPassVerdict,
}

/// Summary of Scenario C (smart auto-pass under contested stack).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContestedStackAutopassReport {
    pub decisions: Vec<ContestedSeatDecision>,
    pub checks_passed: usize,
    pub checks_total: usize,
    pub passed: bool,
}

/// Summary of Scenario D (simultaneous Legend Rule + Saga final chapter + DFC transform).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimultaneousSbaReport {
    pub legend_resolutions: Vec<LegendRuleResolution>,
    pub legend_survivor_count: usize,
    pub saga_held_while_on_stack: bool,
    pub saga_sacrificed_after_clear: bool,
    pub dfc_object_id_before: u64,
    pub dfc_object_id_after: u64,
    pub dfc_active_face_after_flip: FaceKind,
    pub passed: bool,
}

/// Pure Monarch crown state for Scenario E.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonarchState {
    pub crown_holder: u8,
}

/// Pure Goad attack validation result for Scenario E.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoadAttackVerdict {
    pub attacker_seat: u8,
    pub goaded_by_seat: u8,
    pub chosen_defender_seat: u8,
    pub has_non_goader_target: bool,
    pub legal: bool,
}

/// Pure Monarch transfer rule: unblocked combat damage to the current Monarch steals the crown.
#[must_use]
pub const fn transfer_monarch_on_combat_damage(
    state: MonarchState,
    attacker_seat: u8,
    damaged_defender_seat: u8,
    unblocked_combat_damage: u32,
) -> MonarchState {
    if unblocked_combat_damage > 0 && damaged_defender_seat == state.crown_holder {
        MonarchState {
            crown_holder: attacker_seat,
        }
    } else {
        state
    }
}

/// Pure Goad legality rule: a goaded creature must attack a player other than its goader
/// whenever at least one other valid defending player exists.
#[must_use]
pub const fn validate_goaded_attack_pure(
    attacker_seat: u8,
    goaded_by_seat: u8,
    chosen_defender_seat: u8,
    has_non_goader_target: bool,
) -> GoadAttackVerdict {
    let legal = if chosen_defender_seat == attacker_seat {
        false
    } else if has_non_goader_target {
        chosen_defender_seat != goaded_by_seat
    } else {
        chosen_defender_seat == goaded_by_seat
    };
    GoadAttackVerdict {
        attacker_seat,
        goaded_by_seat,
        chosen_defender_seat,
        has_non_goader_target,
        legal,
    }
}

/// Structured Goad attack validation check summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoadCheckSummary {
    pub blocks_attack_on_goader: bool,
    pub allows_attack_on_other: bool,
}

/// Structured Ante immunity check summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteImmunitySummary {
    pub non_unanimous_blocked: bool,
    pub starter_loot_blocked: bool,
    pub learned_design_loot_blocked: bool,
}

/// Structured protected asset preservation summary after betrayal/elimination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectedAssetsPreservedSummary {
    pub starter_cards_preserved: bool,
    pub learned_designs_preserved: bool,
    pub banked_stash_preserved: bool,
}

/// Summary of Scenario E (Monarch + Goad + Ante wager starter-card immunity).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonarchGoadAnteReport {
    pub monarch_initial_holder: u8,
    pub monarch_after_hit_holder: u8,
    pub goad: GoadCheckSummary,
    pub ante_immunity: AnteImmunitySummary,
    pub preserved_assets: ProtectedAssetsPreservedSummary,
    pub passed: bool,
}

/// Aggregate result for all 5 complex board-state QA scenarios.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComplexBoardStateQaReport {
    pub scenario_a_token_swarm_wipe: TokenSwarmWipeReport,
    pub scenario_b_deep_stack_lifo: DeepStackLifoReport,
    pub scenario_c_contested_stack_autopass: ContestedStackAutopassReport,
    pub scenario_d_simultaneous_sba: SimultaneousSbaReport,
    pub scenario_e_monarch_goad_ante: MonarchGoadAnteReport,
    pub total_scenarios: usize,
    pub passed_scenarios: usize,
    pub all_passed: bool,
}

/// Pure token board-wipe conservation check returning lossless `u128` totals.
///
/// Because `2 * u64::MAX < u128::MAX`, `spawned`, `surviving`, `destroyed`, and
/// `surviving + destroyed == spawned` never silently saturate or wrap.
#[must_use]
pub const fn check_token_wipe_conservation_u128_pure(
    spawned_creatures: u64,
    spawned_treasures: u64,
    wipe_creatures: u64,
    wipe_treasures: u64,
) -> (u128, u128, bool) {
    let (rem_c, dest_c) = destroy_token_count_pure(spawned_creatures, wipe_creatures);
    let (rem_t, dest_t) = destroy_token_count_pure(spawned_treasures, wipe_treasures);
    let spawned = (spawned_creatures as u128) + (spawned_treasures as u128);
    let surviving = (rem_c as u128) + (rem_t as u128);
    let destroyed = (dest_c as u128) + (dest_t as u128);
    let conserved = surviving + destroyed == spawned;
    (surviving, destroyed, conserved)
}

/// Pure token board-wipe conservation check shared with Kani proofs.
///
/// Conservation arithmetic is evaluated in lossless `u128` via
/// [`check_token_wipe_conservation_u128_pure`] so overflow cannot mask a
/// mismatch. Returned `surviving`/`destroyed` counts are clamped to `u64::MAX`
/// only when projecting back to the legacy `(u64, u64, bool)` tuple signature.
#[must_use]
pub const fn check_token_wipe_conservation_pure(
    spawned_creatures: u64,
    spawned_treasures: u64,
    wipe_creatures: u64,
    wipe_treasures: u64,
) -> (u64, u64, bool) {
    let (surviving_u128, destroyed_u128, conserved) = check_token_wipe_conservation_u128_pure(
        spawned_creatures,
        spawned_treasures,
        wipe_creatures,
        wipe_treasures,
    );
    let surviving = if surviving_u128 > (u64::MAX as u128) {
        u64::MAX
    } else {
        surviving_u128 as u64
    };
    let destroyed = if destroyed_u128 > (u64::MAX as u128) {
        u64::MAX
    } else {
        destroyed_u128 as u64
    };
    (surviving, destroyed, conserved)
}

/// Scenario A: 240 creature/treasure tokens + mass board-wipe SBA cleanup.
#[must_use]
pub fn run_scenario_a_token_swarm_wipe() -> TokenSwarmWipeReport {
    let creature_bucket = 1_u64;
    let treasure_bucket = 2_u64;
    let mut ledger = TokenStackLedger::new();
    let spawned_c = ledger
        .spawn_tokens(creature_bucket, SCENARIO_A_CREATURE_TOKENS)
        .unwrap_or(0);
    let spawned_t = ledger
        .spawn_tokens(treasure_bucket, SCENARIO_A_TREASURE_TOKENS)
        .unwrap_or(0);
    let spawned_total = ledger.total_tokens();

    let mut battlefield_token_ids = BTreeSet::new();
    let mut graveyard_ceased_ids = BTreeSet::new();
    for id in 10_000_u64..(10_000 + spawned_total) {
        let _ = battlefield_token_ids.insert(id);
    }

    // Mass board wipe destroys all creature and treasure tokens.
    let destroyed_c = ledger
        .destroy_tokens(creature_bucket, SCENARIO_A_CREATURE_TOKENS)
        .unwrap_or(0);
    let destroyed_t = ledger
        .destroy_tokens(treasure_bucket, SCENARIO_A_TREASURE_TOKENS)
        .unwrap_or(0);
    let destroyed_total = destroyed_c.saturating_add(destroyed_t);
    let surviving_total = ledger.total_tokens();

    // SBA removes ceased token IDs from battlefield; none may dangle in both zones or stay live.
    let to_cease: Vec<u64> = battlefield_token_ids.iter().copied().collect();
    for id in to_cease {
        let _ = battlefield_token_ids.remove(&id);
        let _ = graveyard_ceased_ids.insert(id);
    }
    let dangling_token_ids = battlefield_token_ids
        .iter()
        .filter(|id| graveyard_ceased_ids.contains(id))
        .count()
        .saturating_add(battlefield_token_ids.len());

    let (_, _, pure_conserved) = check_token_wipe_conservation_pure(
        spawned_c,
        spawned_t,
        SCENARIO_A_CREATURE_TOKENS,
        SCENARIO_A_TREASURE_TOKENS,
    );
    let zone_conserved = pure_conserved
        && surviving_total.saturating_add(destroyed_total) == spawned_total
        && u64::try_from(graveyard_ceased_ids.len()).unwrap_or(u64::MAX) == spawned_total;
    let passed = spawned_total >= SCENARIO_A_MIN_TOKENS
        && surviving_total == 0
        && destroyed_total == spawned_total
        && dangling_token_ids == 0
        && ledger.bucket_count() == 0
        && zone_conserved;

    TokenSwarmWipeReport {
        spawned_total,
        creature_tokens_spawned: spawned_c,
        treasure_tokens_spawned: spawned_t,
        destroyed_total,
        surviving_total,
        dangling_token_ids,
        zone_conserved,
        passed,
    }
}

fn spell_item(id: u64, seat: u8, def: &str) -> StackItem {
    StackItem {
        id: ObjectId(id),
        kind: StackItemKind::Spell {
            object_id: ObjectId(id),
            controller: PlayerId(u32::from(seat)),
            card_def_id: CardDefId::new(def),
        },
    }
}

fn trigger_item(id: u64, source: u64, seat: u8, ability_id: u64) -> StackItem {
    StackItem {
        id: ObjectId(id),
        kind: StackItemKind::TriggeredAbility {
            source: ObjectId(source),
            controller: PlayerId(u32::from(seat)),
            ability_id: AbilityId(ability_id),
        },
    }
}

/// Scenario B: Deep 12-item LIFO stack across 4 seats with counterspells and triggers.
#[must_use]
pub fn run_scenario_b_deep_12_item_lifo_stack() -> DeepStackLifoReport {
    let mut stack = Stack::new();
    let pushes = [
        spell_item(1, 0, "board_wipe"),
        trigger_item(2, 1, 1, 2001),
        spell_item(3, 1, "protection_spell"),
        spell_item(4, 2, "counterspell_on_3"),
        trigger_item(5, 4, 3, 2002),
        spell_item(6, 3, "redirect_spell"),
        spell_item(7, 0, "fork_copy"),
        trigger_item(8, 7, 0, 2003),
        spell_item(9, 2, "instant_burn"),
        spell_item(10, 1, "counterspell_on_9"),
        trigger_item(11, 10, 2, 2004),
        spell_item(12, 3, "fluster_check"),
    ];
    let initial_depth = pushes.len();
    for item in pushes {
        stack.push(item);
    }

    let mut countered_ids = Vec::new();
    let mut resolved_order_ids = Vec::new();

    // Resolve top-down; counterspell 10 counters spell 9, counterspell 4 counters spell 3.
    while let Some(top) = stack.pop() {
        let id = top.id.0;
        resolved_order_ids.push(id);
        let target_to_counter = match id {
            10 => Some(9_u64),
            4 => Some(3_u64),
            _ => None,
        };
        if let Some(target_id) = target_to_counter {
            let removed = stack.remove_where(|item| item.id.0 == target_id);
            for r in removed {
                countered_ids.push(r.id.0);
            }
        }
    }

    let expected_resolved_order_ids = vec![12, 11, 10, 8, 7, 6, 5, 4, 2, 1];
    let lifo_exact = resolved_order_ids == expected_resolved_order_ids;
    let all_items_accounted = resolved_order_ids.len().saturating_add(countered_ids.len())
        == initial_depth
        && countered_ids == vec![9, 3];
    let passed = initial_depth == SCENARIO_B_STACK_DEPTH && lifo_exact && all_items_accounted;

    DeepStackLifoReport {
        initial_depth,
        countered_ids,
        resolved_order_ids,
        expected_resolved_order_ids,
        lifo_exact,
        all_items_accounted,
        passed,
    }
}

/// Scenario C: Smart auto-pass under contested stack across 4 seats.
#[must_use]
pub fn run_scenario_c_contested_stack_autopass() -> ContestedStackAutopassReport {
    let cases = [
        // Seat 0 holds priority with 0 legal actions and auto-pass enabled -> must AutoPass.
        (0_u8, 0_u8, true, 0_u32),
        // Seat 1 holds priority with 2 instant-speed responses -> must keep priority.
        (1_u8, 1_u8, true, 2_u32),
        // Seat 2 is queried while seat 1 holds priority -> never pass on opponent's behalf.
        (1_u8, 2_u8, true, 0_u32),
        // Seat 3 holds priority with 0 actions but disabled auto-pass -> must hold.
        (3_u8, 3_u8, false, 0_u32),
    ];

    let mut decisions = Vec::with_capacity(cases.len());
    for (priority_seat, seat, auto_pass_enabled, legal_action_count) in cases {
        let verdict =
            decide_autopass_priority(priority_seat, seat, auto_pass_enabled, legal_action_count);
        decisions.push(ContestedSeatDecision {
            seat,
            priority_seat,
            auto_pass_enabled,
            legal_action_count,
            verdict,
        });
    }

    let checks = [
        decisions[0].verdict.should_pass(),
        decisions[1].verdict == AutoPassVerdict::HoldHasLegalActions,
        decisions[2].verdict == AutoPassVerdict::HoldNotPriorityHolder,
        decisions[3].verdict == AutoPassVerdict::HoldDisabled,
    ];
    let checks_total = checks.len();
    let checks_passed = checks.iter().filter(|&&ok| ok).count();
    let passed = checks_passed == checks_total;

    ContestedStackAutopassReport {
        decisions,
        checks_passed,
        checks_total,
        passed,
    }
}

/// Scenario D: Simultaneous Legend Rule (`CR 704.5j`) + Saga final chapter (`CR 704.5s`)
/// + transforming DFC (`CR 712`) preserving `ObjectId` identity.
#[must_use]
pub fn run_scenario_d_simultaneous_legend_saga_dfc() -> SimultaneousSbaReport {
    let p1 = PlayerId(1);
    let perms = vec![
        LegendaryPermanent {
            object_id: ObjectId(601),
            controller: p1,
            owner: p1,
            name: "Bronya".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(602),
            controller: p1,
            owner: p1,
            name: "Bronya".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(603),
            controller: p1,
            owner: p1,
            name: "Bronya".to_owned(),
        },
    ];
    let choices = [(p1, "Bronya", ObjectId(602))];
    let legend_resolutions =
        resolve_all_legend_violations_unique(&perms, &choices).unwrap_or_default();
    let legend_survivor_count = legend_resolutions.len();

    let mut saga = SagaState {
        object_id: ObjectId(701),
        controller: p1,
        lore_counters: 0,
        chapters: vec![SagaChapter {
            chapter: 1,
            effect_label: "Final Chapter".to_owned(),
        }],
        source_on_stack: false,
    };
    let _ = advance_saga_on_etb(&mut saga);
    let held = evaluate_saga_guard(&saga);
    let saga_held_while_on_stack = held.blocked_by_stack && !held.should_sacrifice;
    mark_saga_stack_clear(&mut saga);
    let cleared = evaluate_saga_guard(&saga);
    let saga_sacrificed_after_clear = cleared.should_sacrifice && !cleared.blocked_by_stack;

    let mut tdfc = firefly_sam_transforming_dfc(ObjectId(801));
    let dfc_object_id_before = tdfc.object_id.0;
    let flip_ok = flip_tdfc_preserving_identity(&mut tdfc).is_ok();
    let dfc_object_id_after = tdfc.object_id.0;
    let dfc_active_face_after_flip = tdfc.active_face;

    let passed = legend_resolutions.len() == 1
        && legend_survivor_count == 1
        && legend_resolutions[0].kept == ObjectId(602)
        && legend_resolutions[0].put_into_graveyard.len() == 2
        && saga_held_while_on_stack
        && saga_sacrificed_after_clear
        && flip_ok
        && dfc_object_id_before == dfc_object_id_after
        && dfc_active_face_after_flip == FaceKind::Back;

    SimultaneousSbaReport {
        legend_resolutions,
        legend_survivor_count,
        saga_held_while_on_stack,
        saga_sacrificed_after_clear,
        dfc_object_id_before,
        dfc_object_id_after,
        dfc_active_face_after_flip,
        passed,
    }
}

/// Scenario E: Monarch + Goad + Ante wager starter-card and learned-design immunity.
#[must_use]
pub fn run_scenario_e_monarch_goad_ante_immunity() -> MonarchGoadAnteReport {
    let initial = MonarchState { crown_holder: 0 };
    let after_hit = transfer_monarch_on_combat_damage(initial, 2, 0, 3);

    let attack_goader = validate_goaded_attack_pure(1, 0, 0, true);
    let attack_other = validate_goaded_attack_pure(1, 0, 2, true);

    let mut seats: [SeatEscrowLedger; ESCROW_SEAT_COUNT] = [
        SeatEscrowLedger::new(0),
        SeatEscrowLedger::new(1),
        SeatEscrowLedger::new(2),
        SeatEscrowLedger::new(3),
    ];
    seats[0].ante_opt_in = true;
    seats[1].ante_opt_in = true;
    seats[2].ante_opt_in = true;
    seats[3].ante_opt_in = false;
    let non_unanimous_ante_blocked = !check_unanimous_ante_gate(&seats);

    let starter_loot = resolve_loot_attempt_pure(EscrowSlotClass::StarterDeckProtected, 100, 100);
    let design_loot = resolve_loot_attempt_pure(EscrowSlotClass::LearnedDesignProtected, 12, 12);

    let mut pre = SeatEscrowLedger::new(1);
    pre.starter_cards_count = 100;
    pre.banked_stash_units = 500;
    pre.learned_designs_count = 12;
    pre.pending_satchel_units = 75;
    let after_betrayed = settle_seat_escrow_pure(pre, SeatExtractionOutcome::Betrayed);
    let after_elim = settle_seat_escrow_pure(pre, SeatExtractionOutcome::BetrayerEliminated);

    let starter_cards_preserved = after_betrayed.starter_cards_count == pre.starter_cards_count
        && after_elim.starter_cards_count == pre.starter_cards_count;
    let learned_designs_preserved = after_betrayed.learned_designs_count
        == pre.learned_designs_count
        && after_elim.learned_designs_count == pre.learned_designs_count;
    let banked_stash_preserved = after_betrayed.banked_stash_units >= pre.banked_stash_units
        && after_elim.banked_stash_units >= pre.banked_stash_units;
    let goad_blocks_attack_on_goader = !attack_goader.legal;
    let goad_allows_attack_on_other = attack_other.legal;
    let starter_loot_blocked = starter_loot.blocked_by_protection && starter_loot.units_looted == 0;
    let learned_design_loot_blocked =
        design_loot.blocked_by_protection && design_loot.units_looted == 0;

    let passed = initial.crown_holder == 0
        && after_hit.crown_holder == 2
        && goad_blocks_attack_on_goader
        && goad_allows_attack_on_other
        && non_unanimous_ante_blocked
        && starter_loot_blocked
        && learned_design_loot_blocked
        && starter_cards_preserved
        && learned_designs_preserved
        && banked_stash_preserved;

    MonarchGoadAnteReport {
        monarch_initial_holder: initial.crown_holder,
        monarch_after_hit_holder: after_hit.crown_holder,
        goad: GoadCheckSummary {
            blocks_attack_on_goader: goad_blocks_attack_on_goader,
            allows_attack_on_other: goad_allows_attack_on_other,
        },
        ante_immunity: AnteImmunitySummary {
            non_unanimous_blocked: non_unanimous_ante_blocked,
            starter_loot_blocked,
            learned_design_loot_blocked,
        },
        preserved_assets: ProtectedAssetsPreservedSummary {
            starter_cards_preserved,
            learned_designs_preserved,
            banked_stash_preserved,
        },
        passed,
    }
}

/// Runs all five complex board-state QA scenarios deterministically.
#[must_use]
pub fn run_complex_board_state_qa_suite() -> ComplexBoardStateQaReport {
    let scenario_a = run_scenario_a_token_swarm_wipe();
    let scenario_b = run_scenario_b_deep_12_item_lifo_stack();
    let scenario_c = run_scenario_c_contested_stack_autopass();
    let scenario_d = run_scenario_d_simultaneous_legend_saga_dfc();
    let scenario_e = run_scenario_e_monarch_goad_ante_immunity();

    let results = [
        scenario_a.passed,
        scenario_b.passed,
        scenario_c.passed,
        scenario_d.passed,
        scenario_e.passed,
    ];
    let total_scenarios = results.len();
    let passed_scenarios = results.iter().filter(|&&p| p).count();

    ComplexBoardStateQaReport {
        scenario_a_token_swarm_wipe: scenario_a,
        scenario_b_deep_stack_lifo: scenario_b,
        scenario_c_contested_stack_autopass: scenario_c,
        scenario_d_simultaneous_sba: scenario_d,
        scenario_e_monarch_goad_ante: scenario_e,
        total_scenarios,
        passed_scenarios,
        all_passed: passed_scenarios == total_scenarios,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_token_wipe_conservation_and_autopass_safety() {
        let spawned_c: u64 = (kani::any::<u64>()) % 10_000;
        let spawned_t: u64 = (kani::any::<u64>()) % 10_000;
        let wipe_c: u64 = (kani::any::<u64>()) % 10_000;
        let wipe_t: u64 = (kani::any::<u64>()) % 10_000;
        let (surviving, destroyed, conserved) =
            check_token_wipe_conservation_pure(spawned_c, spawned_t, wipe_c, wipe_t);
        assert!(conserved);
        assert_eq!(surviving + destroyed, spawned_c + spawned_t);

        let priority_seat: u8 = kani::any();
        let querying_seat: u8 = kani::any();
        let enabled: bool = kani::any();
        let legal_actions: u32 = kani::any();
        let verdict =
            decide_autopass_priority(priority_seat, querying_seat, enabled, legal_actions);
        if verdict.should_pass() {
            assert!(enabled);
            assert_eq!(priority_seat, querying_seat);
            assert_eq!(legal_actions, 0);
        }
    }

    #[kani::proof]
    fn kani_monarch_goad_and_starter_card_immunity() {
        let crown: u8 = kani::any();
        let attacker: u8 = kani::any();
        let defender: u8 = kani::any();
        let damage: u32 = kani::any();
        let next_crown = transfer_monarch_on_combat_damage(
            MonarchState {
                crown_holder: crown,
            },
            attacker,
            defender,
            damage,
        );
        if damage > 0 && defender == crown {
            assert_eq!(next_crown.crown_holder, attacker);
        } else {
            assert_eq!(next_crown.crown_holder, crown);
        }

        let goad = validate_goaded_attack_pure(1, 0, 0, true);
        assert!(!goad.legal);

        let ledger = SeatEscrowLedger {
            seat_index: kani::any::<u8>() % 4,
            ante_opt_in: kani::any(),
            starter_cards_count: kani::any(),
            banked_stash_units: kani::any(),
            learned_designs_count: kani::any(),
            pending_satchel_units: kani::any(),
            reputation_score: kani::any(),
        };
        let outcome_tag: u8 = kani::any::<u8>() % 5;
        let outcome = match outcome_tag {
            0 => SeatExtractionOutcome::ExtractedCleanly,
            1 => SeatExtractionOutcome::FailedExtraction,
            2 => SeatExtractionOutcome::Betrayed,
            3 => SeatExtractionOutcome::BetrayerExtracted,
            _ => SeatExtractionOutcome::BetrayerEliminated,
        };
        let settled = settle_seat_escrow_pure(ledger, outcome);
        assert_eq!(settled.starter_cards_count, ledger.starter_cards_count);
        assert_eq!(settled.learned_designs_count, ledger.learned_designs_count);
        assert!(settled.banked_stash_units >= ledger.banked_stash_units);
    }
}
