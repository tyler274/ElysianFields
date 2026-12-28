//! CR 727 recursive subgame nesting audit (cataloged under CR 730 in the 2026-11-06 rules text)
//! plus command-zone/commander preservation, strict depth cap, and CR 104.4b mandatory-loop
//! draw guard.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{FormatRules, GameState, ObjectId, PlayerId, ZoneContents, ZoneId, ZoneKind};
use ef_mtg_subgames::{SubgameConfig, SubgameError, SubgameLossPenalty, SubgameSession};
use serde::{Deserialize, Serialize};

use crate::RulesAuditError;

/// Default strict nesting cap exercised by the subgame audit.
pub const DEFAULT_AUDIT_MAX_DEPTH: usize = 3;

/// Outcome of the CR 104.4b mandatory-loop draw guard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopGuardOutcome {
    /// No cycle or step limit was reached during evaluation.
    NoLoopDetected {
        /// Number of distinct state fingerprints observed.
        unique_states: usize,
    },
    /// Mandatory repeating cycle with no optional exit ends the game in a draw (CR 104.4b).
    DrawByLoop {
        /// Zero-based index where the repeated state first appeared.
        cycle_start: usize,
        /// Zero-based index where the repeat was detected.
        repeat_at: usize,
    },
    /// Cycle contains at least one optional action, so it does not force a draw (CR 104.4b).
    OptionalExitAvailable {
        /// Zero-based index where the repeated state first appeared.
        cycle_start: usize,
        /// Zero-based index where the repeat was detected.
        repeat_at: usize,
    },
    /// Evaluation hit the configured runaway-step guard before observing a repeat.
    StepCapExceeded {
        /// Maximum allowed steps before halting.
        max_steps: usize,
    },
}

/// Result of a single CR 727 subgame or CR 104.4b loop-guard audit case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgameCaseResult {
    /// Stable deterministic case identifier.
    pub id: String,
    /// Primary Comprehensive Rules citations verified.
    pub cr_refs: Vec<String>,
    /// Maximum nesting depth reached during this case.
    pub max_depth_reached: usize,
    /// Whether every assertion in the case succeeded.
    pub passed: bool,
    /// Deterministic summary of the expected outcome.
    pub expected: String,
    /// Deterministic summary of the observed outcome.
    pub actual: String,
    /// FNV-1a 64-bit checksum of the case outcome.
    pub checksum: u64,
}

/// Aggregate report emitted by [`run_subgames_audit`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgamesAuditReport {
    /// Ordered subgame and loop-guard audit case results.
    pub cases: Vec<SubgameCaseResult>,
    /// Number of passing cases.
    pub passed_count: usize,
    /// Total cases executed.
    pub total_count: usize,
    /// `true` when every case passed.
    pub all_passed: bool,
    /// Deterministic FNV-1a 64-bit digest across all cases.
    pub checksum: u64,
}

/// Evaluates a sequence of deterministic state fingerprints against CR 104.4b.
///
/// - Mandatory repeating cycle (`has_optional_action == false`) yields
///   [`LoopGuardOutcome::DrawByLoop`].
/// - Repeating cycle with an optional action yields [`LoopGuardOutcome::OptionalExitAvailable`].
/// - Exceeding `max_steps` without terminating yields [`LoopGuardOutcome::StepCapExceeded`].
#[must_use]
pub fn evaluate_mandatory_loop_guard(
    fingerprints: &[u64],
    has_optional_action: bool,
    max_steps: usize,
) -> LoopGuardOutcome {
    let mut seen: BTreeMap<u64, usize> = BTreeMap::new();
    let mut unique = BTreeSet::new();

    for (idx, &fp) in fingerprints.iter().enumerate() {
        if idx >= max_steps {
            return LoopGuardOutcome::StepCapExceeded { max_steps };
        }
        if let Some(&cycle_start) = seen.get(&fp) {
            return if has_optional_action {
                LoopGuardOutcome::OptionalExitAvailable {
                    cycle_start,
                    repeat_at: idx,
                }
            } else {
                LoopGuardOutcome::DrawByLoop {
                    cycle_start,
                    repeat_at: idx,
                }
            };
        }
        let _ = seen.insert(fp, idx);
        let _ = unique.insert(fp);
    }

    LoopGuardOutcome::NoLoopDetected {
        unique_states: unique.len(),
    }
}

/// Runs the full CR 727 recursive subgame and CR 104.4b loop-guard audit suite.
pub fn run_subgames_audit() -> Result<SubgamesAuditReport, RulesAuditError> {
    let cases = vec![
        audit_single_shahrazad_halve_life()?,
        audit_nested_depth_3_lifo_unwind()?,
        audit_strict_max_depth_cap()?,
        audit_empty_unwind_rejected(),
        audit_commander_and_command_zone_preservation()?,
        audit_snapshot_roundtrip_mid_subgame()?,
        audit_fixed_and_none_penalties()?,
        audit_mandatory_loop_draw_guard(),
        audit_optional_loop_escape_guard(),
        audit_step_cap_guard(),
    ];

    let total_count = cases.len();
    let passed_count = cases.iter().filter(|c| c.passed).count();
    let mut digest = String::new();
    for c in &cases {
        digest.push_str(&format!("S:{}:{}:{:016x};", c.id, c.passed, c.checksum));
    }

    Ok(SubgamesAuditReport {
        cases,
        passed_count,
        total_count,
        all_passed: passed_count == total_count,
        checksum: ef_core::digest::fnv1a_64(digest.as_bytes()),
    })
}

fn audit_single_shahrazad_halve_life() -> Result<SubgameCaseResult, RulesAuditError> {
    let players = vec![PlayerId(1), PlayerId(2)];
    let mut parent = GameState::new_game(FormatRules::Standard, players)?;
    if let Some(p1) = parent.players.get_mut(&PlayerId(1)) {
        p1.life = 19; // odd -> loses (19+1)/2 = 10 -> 9 remaining
    }
    if let Some(p2) = parent.players.get_mut(&PlayerId(2)) {
        p2.life = 20; // even -> loses 10 -> 10 remaining
    }

    let mut libs = BTreeMap::new();
    let _ = libs.insert(PlayerId(1), vec![ObjectId(1), ObjectId(2), ObjectId(3)]);
    let _ = libs.insert(PlayerId(2), vec![ObjectId(4), ObjectId(5)]);

    let mut session = SubgameSession::new();
    session.enter_subgame(
        SubgameConfig {
            max_depth: DEFAULT_AUDIT_MAX_DEPTH,
            starting_life: 20,
            penalty: SubgameLossPenalty::HalveLifeRoundedUp,
            source_spell_name: "Shahrazad".to_owned(),
        },
        &parent,
        libs,
    )?;

    let depth_seen = session.current_depth();
    let (restored, rep) = session.resolve_current_subgame(&[PlayerId(1), PlayerId(2)])?;
    let p1_life = restored.players.get(&PlayerId(1)).map_or(-1, |p| p.life);
    let p2_life = restored.players.get(&PlayerId(2)).map_or(-1, |p| p.life);
    let ok = depth_seen == 1
        && session.current_depth() == 0
        && p1_life == 9
        && p2_life == 10
        && rep.returned_library_cards == 5
        && rep.life_deltas.get(&PlayerId(1)) == Some(&-10)
        && rep.life_deltas.get(&PlayerId(2)) == Some(&-10);

    Ok(make_case(
        "cr727_single_shahrazad_halve_life",
        &["CR 727.2", "CR 727.4", "CR 730.4"],
        depth_seen,
        ok,
        "p1=9 (-10), p2=10 (-10), libs=5",
        &format!(
            "p1={p1_life} ({:?}), p2={p2_life} ({:?}), libs={}",
            rep.life_deltas.get(&PlayerId(1)),
            rep.life_deltas.get(&PlayerId(2)),
            rep.returned_library_cards
        ),
    ))
}

fn audit_nested_depth_3_lifo_unwind() -> Result<SubgameCaseResult, RulesAuditError> {
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut state = GameState::new_game(FormatRules::Commander, players)?;
    let mut session = SubgameSession::new();
    let mut max_depth_reached = 0usize;

    for depth in 1..=3usize {
        let mut libs = BTreeMap::new();
        let _ = libs.insert(PlayerId(1), vec![ObjectId(100 * depth as u64 + 1)]);
        session.enter_subgame(
            SubgameConfig {
                max_depth: DEFAULT_AUDIT_MAX_DEPTH,
                starting_life: 40,
                penalty: SubgameLossPenalty::HalveLifeRoundedUp,
                source_spell_name: format!("Nested Subgame #{depth}"),
            },
            &state,
            libs,
        )?;
        max_depth_reached = max_depth_reached.max(session.current_depth());
        if let Some(active) = session.active_state() {
            state = active.clone();
        }
    }

    let mut unwind_depths = Vec::new();
    while session.current_depth() > 0 {
        let (restored, rep) = session.resolve_current_subgame(&[PlayerId(2)])?;
        unwind_depths.push(rep.resolved_depth);
        state = restored;
    }

    let p2_final = state.players.get(&PlayerId(2)).map_or(-1, |p| p.life);
    let p1_final = state.players.get(&PlayerId(1)).map_or(-1, |p| p.life);
    let ok = max_depth_reached == 3
        && unwind_depths == vec![3, 2, 1]
        && p2_final == 20
        && p1_final == 40;

    Ok(make_case(
        "cr727_nested_depth_3_lifo_unwind",
        &["CR 727.1", "CR 727.4", "CR 727.5"],
        max_depth_reached,
        ok,
        "depth=3, unwind=[3,2,1], p1=40, p2=20",
        &format!(
            "depth={max_depth_reached}, unwind={unwind_depths:?}, p1={p1_final}, p2={p2_final}"
        ),
    ))
}

fn audit_strict_max_depth_cap() -> Result<SubgameCaseResult, RulesAuditError> {
    let state = GameState::new_game(FormatRules::Standard, vec![PlayerId(1), PlayerId(2)])?;
    let mut session = SubgameSession::new();
    let cfg = SubgameConfig {
        max_depth: 2,
        starting_life: 20,
        penalty: SubgameLossPenalty::None,
        source_spell_name: "Capped Subgame".to_owned(),
    };
    session.enter_subgame(cfg.clone(), &state, BTreeMap::new())?;
    session.enter_subgame(cfg.clone(), &state, BTreeMap::new())?;
    let rejected = matches!(
        session.enter_subgame(cfg, &state, BTreeMap::new()),
        Err(SubgameError::MaxDepthExceeded {
            current_depth: 2,
            max_depth: 2
        })
    );
    let depth_kept = session.current_depth();
    Ok(make_case(
        "cr727_strict_max_depth_cap",
        &["CR 727.2", "CR 104.4b"],
        depth_kept,
        rejected && depth_kept == 2,
        "MaxDepthExceeded(2,2), depth stays 2",
        &format!("rejected={rejected}, depth={depth_kept}"),
    ))
}

fn audit_empty_unwind_rejected() -> SubgameCaseResult {
    let mut session = SubgameSession::new();
    let rejected = matches!(
        session.resolve_current_subgame(&[PlayerId(1)]),
        Err(SubgameError::NoActiveSubgame)
    );
    make_case(
        "cr727_empty_unwind_rejected",
        &["CR 727.4"],
        0,
        rejected,
        "Err(NoActiveSubgame)",
        &format!("rejected={rejected}"),
    )
}

fn audit_commander_and_command_zone_preservation() -> Result<SubgameCaseResult, RulesAuditError> {
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut parent = GameState::new_game(FormatRules::Commander, players)?;
    let cmdr_p1 = ObjectId(9001);
    let cmdr_p2 = ObjectId(9002);

    let mut cmd_zone = ZoneContents::new(ZoneId(50), ZoneKind::Command, None);
    cmd_zone.push_top(cmdr_p1);
    cmd_zone.push_top(cmdr_p2);
    let _ = parent.zones.insert(ZoneId(50), cmd_zone);

    let _ = parent
        .commander_tracker
        .record_cast_from_command_zone(cmdr_p1);
    let _ = parent
        .commander_tracker
        .record_cast_from_command_zone(cmdr_p1);
    let _ = parent
        .commander_tracker
        .record_commander_combat_damage(PlayerId(3), cmdr_p2, 14);

    let mut session = SubgameSession::new();
    session.enter_subgame(
        SubgameConfig {
            max_depth: DEFAULT_AUDIT_MAX_DEPTH,
            starting_life: 40,
            penalty: SubgameLossPenalty::HalveLifeRoundedUp,
            source_spell_name: "Commander Shahrazad".to_owned(),
        },
        &parent,
        BTreeMap::new(),
    )?;

    // Mutate commander tracker inside the subgame and confirm zero bleed back into parent.
    if let Some(sub) = session.active_state_mut() {
        let _ = sub.commander_tracker.record_cast_from_command_zone(cmdr_p2);
        let _ = sub
            .commander_tracker
            .record_commander_combat_damage(PlayerId(1), cmdr_p2, 21);
    }

    let (restored, _rep) = session.resolve_current_subgame(&[PlayerId(4)])?;
    let cmd_zone_ok = restored.zones.get(&ZoneId(50)).is_some_and(|z| {
        z.kind() == ZoneKind::Command && z.contains(cmdr_p1) && z.contains(cmdr_p2)
    });
    let tax_p1 = restored.commander_tracker.commander_tax(cmdr_p1);
    let tax_p2 = restored.commander_tracker.commander_tax(cmdr_p2);
    let dmg_p3 = restored
        .commander_tracker
        .combat_damage_dealt(PlayerId(3), cmdr_p2);
    let dmg_p1 = restored
        .commander_tracker
        .combat_damage_dealt(PlayerId(1), cmdr_p2);
    let ok = cmd_zone_ok && tax_p1 == 4 && tax_p2 == 0 && dmg_p3 == 14 && dmg_p1 == 0;

    Ok(make_case(
        "cr727_commander_zone_and_tax_preservation",
        &["CR 727.2", "CR 903.3", "CR 903.8", "CR 903.10a"],
        1,
        ok,
        "cmd_zone intact, tax(p1=4,p2=0), dmg(p3=14,p1=0)",
        &format!("zone_ok={cmd_zone_ok}, tax=({tax_p1},{tax_p2}), dmg=({dmg_p3},{dmg_p1})"),
    ))
}

fn audit_snapshot_roundtrip_mid_subgame() -> Result<SubgameCaseResult, RulesAuditError> {
    let parent = GameState::new_game(FormatRules::Standard, vec![PlayerId(1), PlayerId(2)])?;
    let mut session = SubgameSession::new();
    session.enter_subgame(
        SubgameConfig {
            max_depth: DEFAULT_AUDIT_MAX_DEPTH,
            starting_life: 20,
            penalty: SubgameLossPenalty::FixedLifeLoss(5),
            source_spell_name: "Snapshot Subgame".to_owned(),
        },
        &parent,
        BTreeMap::new(),
    )?;
    let json = session.to_snapshot_json()?;
    let mut reloaded = SubgameSession::from_snapshot_json(&json)?;
    let same = reloaded == session;
    let (restored, rep) = reloaded.resolve_current_subgame(&[PlayerId(2)])?;
    let p2_life = restored.players.get(&PlayerId(2)).map_or(-1, |p| p.life);
    let ok = same && rep.resolved_depth == 1 && p2_life == 15;
    Ok(make_case(
        "cr727_snapshot_json_roundtrip",
        &["CR 727.2", "CR 727.4"],
        1,
        ok,
        "roundtrip equal, p2=15",
        &format!("same={same}, depth={}, p2={p2_life}", rep.resolved_depth),
    ))
}

fn audit_fixed_and_none_penalties() -> Result<SubgameCaseResult, RulesAuditError> {
    let parent = GameState::new_game(FormatRules::Standard, vec![PlayerId(1), PlayerId(2)])?;
    let mut session = SubgameSession::new();
    session.enter_subgame(
        SubgameConfig {
            max_depth: 2,
            starting_life: 20,
            penalty: SubgameLossPenalty::FixedLifeLoss(7),
            source_spell_name: "Fixed".to_owned(),
        },
        &parent,
        BTreeMap::new(),
    )?;
    let (after_fixed, _) = session.resolve_current_subgame(&[PlayerId(1)])?;
    session.enter_subgame(
        SubgameConfig {
            max_depth: 2,
            starting_life: 20,
            penalty: SubgameLossPenalty::None,
            source_spell_name: "None".to_owned(),
        },
        &after_fixed,
        BTreeMap::new(),
    )?;
    let (after_none, _) = session.resolve_current_subgame(&[PlayerId(1)])?;
    let life = after_none.players.get(&PlayerId(1)).map_or(-1, |p| p.life);
    Ok(make_case(
        "cr727_fixed_and_none_penalties",
        &["CR 727.4"],
        1,
        life == 13,
        "20 - 7 - 0 = 13",
        &format!("life={life}"),
    ))
}

fn audit_mandatory_loop_draw_guard() -> SubgameCaseResult {
    let trace = [0x11_u64, 0x22, 0x33, 0x22, 0x33];
    let out = evaluate_mandatory_loop_guard(&trace, false, 64);
    let ok = out
        == LoopGuardOutcome::DrawByLoop {
            cycle_start: 1,
            repeat_at: 3,
        };
    make_case(
        "cr104_4b_mandatory_loop_draw",
        &["CR 104.4b"],
        0,
        ok,
        "DrawByLoop(start=1, repeat=3)",
        &format!("{out:?}"),
    )
}

fn audit_optional_loop_escape_guard() -> SubgameCaseResult {
    let trace = [0xAA_u64, 0xBB, 0xAA];
    let out = evaluate_mandatory_loop_guard(&trace, true, 64);
    let ok = out
        == LoopGuardOutcome::OptionalExitAvailable {
            cycle_start: 0,
            repeat_at: 2,
        };
    make_case(
        "cr104_4b_optional_loop_no_draw",
        &["CR 104.4b"],
        0,
        ok,
        "OptionalExitAvailable(start=0, repeat=2)",
        &format!("{out:?}"),
    )
}

fn audit_step_cap_guard() -> SubgameCaseResult {
    let trace = [1_u64, 2, 3, 4, 5, 6];
    let out = evaluate_mandatory_loop_guard(&trace, false, 4);
    let ok = out == LoopGuardOutcome::StepCapExceeded { max_steps: 4 };
    make_case(
        "cr104_4b_step_cap_guard",
        &["CR 104.4b"],
        0,
        ok,
        "StepCapExceeded(max_steps=4)",
        &format!("{out:?}"),
    )
}

fn make_case(
    id: &str,
    cr_refs: &[&str],
    max_depth_reached: usize,
    passed: bool,
    expected: &str,
    actual: &str,
) -> SubgameCaseResult {
    let payload = format!("{id}|{max_depth_reached}|{passed}|{expected}|{actual}");
    SubgameCaseResult {
        id: id.to_owned(),
        cr_refs: cr_refs.iter().map(|&s| s.to_owned()).collect(),
        max_depth_reached,
        passed,
        expected: expected.to_owned(),
        actual: actual.to_owned(),
        checksum: ef_core::digest::fnv1a_64(payload.as_bytes()),
    }
}
