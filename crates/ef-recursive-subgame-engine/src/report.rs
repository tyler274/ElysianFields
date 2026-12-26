//! Deterministic showcase runner and JSON report for `[G48.1]` (`ef-recursive-subgame-engine`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::SubgameEngineError;
use crate::hash::Fnv1a64;
use crate::stack::RecursiveSubgameEngine;
use crate::types::{
    CardDefId, LossPenalty, MAX_SUBGAME_DEPTH, ObjectId, PlayerId, SideboardCard, StackItemKind,
    SubgameConfig, SubgameOriginKind, SubgameOutcome, SubgameUnwindReport, apply_life_penalty,
    compute_life_loss,
};

/// Showcase life-halving math check entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HalvingCheckEntry {
    /// Input life total before CR 727.4 penalty.
    pub life_before: i32,
    /// Life lost under `HalveLifeRoundedUp`.
    pub life_loss: i32,
    /// Life remaining after penalty.
    pub life_after: i32,
}

/// Typed summary report emitted by [`run_recursive_subgame_showcase`].
#[expect(
    clippy::struct_excessive_bools,
    reason = "showcase report surfaces independent boolean readiness gates for CLI/MCP checks"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecursiveSubgameShowcaseReport {
    /// Hard recursion cap enforced (`MAX_SUBGAME_DEPTH == 4`).
    pub max_depth_cap: usize,
    /// Deepest active recursion depth successfully reached (`4`).
    pub max_depth_reached: usize,
    /// `true` iff pushing depth `5` was rejected with `DepthCapExceeded`.
    pub depth_5_rejected_fail_closed: bool,
    /// `true` iff every unwound level verified bit-exact pre-penalty parent digest parity.
    pub all_parent_digests_exact: bool,
    /// `true` iff every unwound level kept parent tax, damage, and stack completely isolated.
    pub all_commander_scopes_isolated: bool,
    /// Sideboard boundary verification: true sideboard wish permitted & parent card blocked.
    pub sideboard_boundary_enforced: bool,
    /// Sample CR 727.4 life-halving checks (`40`, `21`, `1`, `0`).
    pub halving_checks: Vec<HalvingCheckEntry>,
    /// Final root-game life totals after unwinding `4 -> 3 -> 2 -> 1 -> 0`.
    pub final_root_lives: BTreeMap<PlayerId, i32>,
    /// Final root-game commander tax counts preserved untouched from pre-subgame setup.
    pub final_root_commander_tax_casts: u32,
    /// Final root-game commander combat damage preserved untouched from pre-subgame setup.
    pub final_root_commander_damage: u32,
    /// Total unwound subgame frames (`4`).
    pub unwound_frame_count: usize,
    /// Ordered audit trail of each unwind step (`4 -> 3 -> 2 -> 1 -> 0`).
    pub unwind_reports: Vec<SubgameUnwindReport>,
    /// Deterministic FNV-1a 64-bit showcase digest.
    pub showcase_digest: u64,
}

/// Executes the end-to-end G48.1 CR 727 recursive subgame showcase scenario.
pub fn run_recursive_subgame_showcase() -> Result<RecursiveSubgameShowcaseReport, SubgameEngineError>
{
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("G48.1 Commander Pod")?;

    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);
    let c1 = ObjectId(1001);
    let c2 = ObjectId(2001);

    // Seed true sideboard wish card for p1.
    let wish_card = ObjectId(9001);
    engine.register_sideboard_card(SideboardCard {
        object_id: wish_card,
        card_def: CardDefId::new("sideboard.golden_wish_relic"),
        name: "Golden Wish Relic".to_owned(),
        owner: p1,
    })?;

    // Root depth 0 state: record 1 commander cast for p1 (tax 2), 6 commander damage to p2,
    // and push a Shahrazad spell onto the root stack.
    let _ = engine.record_commander_cast(p1, c1)?;
    let _ = engine.record_commander_damage(p2, c1, 6)?;
    engine.push_stack_frame(
        ObjectId(8001),
        p1,
        StackItemKind::SubgameSpell,
        "Shahrazad",
        vec![p1, p2, p3, p4],
    )?;

    let root_tax_before = engine.active_scope().commander_scope.total_casts();
    let root_damage_before = engine.active_scope().commander_scope.total_damage();

    // Nest 0 -> 1 -> 2 -> 3 -> 4.
    let configs = [
        SubgameConfig {
            max_depth: MAX_SUBGAME_DEPTH,
            starting_life: 40,
            penalty: LossPenalty::HalveLifeRoundedUp,
            origin_kind: SubgameOriginKind::Shahrazad,
            source_spell_name: "Shahrazad (Depth 1)".to_owned(),
            draw_penalizes_all: true,
            return_shuffle_seed: None,
        },
        SubgameConfig {
            max_depth: MAX_SUBGAME_DEPTH,
            starting_life: 30,
            penalty: LossPenalty::HalveLifeRoundedUp,
            origin_kind: SubgameOriginKind::EnterTheDungeon,
            source_spell_name: "Enter the Dungeon (Depth 2)".to_owned(),
            draw_penalizes_all: true,
            return_shuffle_seed: None,
        },
        SubgameConfig {
            max_depth: MAX_SUBGAME_DEPTH,
            starting_life: 20,
            penalty: LossPenalty::HalveLifeRoundedUp,
            origin_kind: SubgameOriginKind::ChaosMirror,
            source_spell_name: "Chaos Mirror (Depth 3)".to_owned(),
            draw_penalizes_all: true,
            return_shuffle_seed: None,
        },
        SubgameConfig {
            max_depth: MAX_SUBGAME_DEPTH,
            starting_life: 15,
            penalty: LossPenalty::HalveLifeRoundedUp,
            origin_kind: SubgameOriginKind::NestedWish,
            source_spell_name: "Nested Wish Subgame (Depth 4)".to_owned(),
            draw_penalizes_all: true,
            return_shuffle_seed: None,
        },
    ];

    let mut max_depth_reached = 0usize;
    for cfg in configs {
        let _ = engine.enter_subgame(cfg)?;
        max_depth_reached = max_depth_reached.max(engine.current_depth());
        // Mutate isolated commander tax/damage/stack inside each depth.
        let _ = engine.record_commander_cast(p2, c2)?;
        let _ = engine.record_commander_damage(p1, c2, 7)?;
        engine.push_stack_frame(
            ObjectId(8100 + (engine.current_depth() as u64)),
            p2,
            StackItemKind::Spell,
            format!("Depth-{} Mirror Bolt", engine.current_depth()),
            vec![p1],
        )?;
    }

    // Attempt forbidden depth 5 push -> must fail closed with DepthCapExceeded.
    let depth_5_rejected_fail_closed = matches!(
        engine.enter_subgame(SubgameConfig::shahrazad(10, "Illegal Depth 5")),
        Err(SubgameEngineError::DepthCapExceeded {
            current_depth: 4,
            max_depth: 4,
        })
    );

    // Sideboard wish boundary check at depth 4:
    // - true sideboard card allowed
    // - suspended root stack card (8001) rejected
    let wish_allowed = engine.pull_wish_card(p1, wish_card).is_ok();
    let parent_blocked = matches!(
        engine.check_wish_boundary(p1, ObjectId(8001)),
        Err(SubgameEngineError::SideboardBoundaryViolation { .. })
    );
    let sideboard_boundary_enforced = wish_allowed && parent_blocked;

    // Unwind 4 -> 3 -> 2 -> 1 -> 0 with mixed outcomes (Draw, Concession, Winner).
    let r4 = engine.resolve_current_subgame(SubgameOutcome::Draw {
        participants: vec![p1, p2, p3, p4],
    })?;
    let r3 = engine.resolve_current_subgame(SubgameOutcome::Concession {
        conceded: vec![p4],
        survivors: vec![p1, p2, p3],
    })?;
    let r2 = engine.resolve_current_subgame(SubgameOutcome::Winner {
        winner: p1,
        losers: vec![p2, p3, p4],
    })?;
    let r1 = engine.resolve_current_subgame(SubgameOutcome::Winner {
        winner: p1,
        losers: vec![p2, p3, p4],
    })?;

    let unwind_reports = vec![r4, r3, r2, r1];
    let all_parent_digests_exact = unwind_reports.iter().all(|r| r.parent_digest_parity_ok);
    let all_commander_scopes_isolated = unwind_reports
        .iter()
        .all(|r| r.parent_tax_isolated && r.parent_damage_isolated && r.parent_stack_isolated);

    let halving_checks: Vec<HalvingCheckEntry> = [40, 21, 1, 0]
        .into_iter()
        .map(|life_before| HalvingCheckEntry {
            life_before,
            life_loss: compute_life_loss(life_before, LossPenalty::HalveLifeRoundedUp),
            life_after: apply_life_penalty(life_before, LossPenalty::HalveLifeRoundedUp),
        })
        .collect();

    let final_root_lives: BTreeMap<PlayerId, i32> = engine
        .active_scope()
        .players
        .iter()
        .map(|(&pid, state)| (pid, state.life))
        .collect();

    let final_root_commander_tax_casts = engine.active_scope().commander_scope.total_casts();
    let final_root_commander_damage = engine.active_scope().commander_scope.total_damage();

    let mut hasher = Fnv1a64::new();
    hasher.write_len(MAX_SUBGAME_DEPTH);
    hasher.write_len(max_depth_reached);
    hasher.write_bool(depth_5_rejected_fail_closed);
    hasher.write_bool(all_parent_digests_exact);
    hasher.write_bool(all_commander_scopes_isolated);
    hasher.write_bool(sideboard_boundary_enforced);
    hasher.write_u32(root_tax_before);
    hasher.write_u32(root_damage_before);
    hasher.write_u32(final_root_commander_tax_casts);
    hasher.write_u32(final_root_commander_damage);
    for (&pid, &life) in &final_root_lives {
        hasher.write_u32(pid.0);
        hasher.write_i32(life);
    }
    for r in &unwind_reports {
        hasher.write_u64(r.parent_digest_before);
        hasher.write_u64(r.parent_digest_after_penalty);
    }
    let showcase_digest = hasher.finish();

    Ok(RecursiveSubgameShowcaseReport {
        max_depth_cap: MAX_SUBGAME_DEPTH,
        max_depth_reached,
        depth_5_rejected_fail_closed,
        all_parent_digests_exact,
        all_commander_scopes_isolated,
        sideboard_boundary_enforced,
        halving_checks,
        final_root_lives,
        final_root_commander_tax_casts,
        final_root_commander_damage,
        unwound_frame_count: unwind_reports.len(),
        unwind_reports,
        showcase_digest,
    })
}

/// Executes [`run_recursive_subgame_showcase`] and returns deterministic pretty-printed JSON.
pub fn run_recursive_subgame_showcase_json() -> Result<String, SubgameEngineError> {
    let report = run_recursive_subgame_showcase()?;
    Ok(serde_json::to_string_pretty(&report)?)
}
