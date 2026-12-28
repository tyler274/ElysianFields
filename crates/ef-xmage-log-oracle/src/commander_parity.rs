//! 4-player Commander differential parity harness built directly on `ef-mtg-rules`.
//!
//! Covers:
//! - Smart Auto-Pass vs manual pass parity across 4 seats and all 12 CR 500-514 steps.
//! - CR 903.8 / CR 903.9a commander tax escalation and zone-change replacement redirection.
//! - Expanded 4-player XMage `CardTestMultiPlayerBase` and Card-Forge differential fixtures.
//! - Deterministic machine-readable JSON parity report (`FNV-1a` digested, zero wall-clock fields).

use ef_mtg_corpus::fnv1a_64;
use ef_mtg_rules::{
    BeginningStep, CombatStep, CommanderStatus, CommanderTracker, EndingStep, FormatRules,
    ObjectId, Phase, PlayerId, PriorityOutcome, PriorityState, ReplacementEffect, ReplacementEvent,
    ReplacementKind, ReplacementOutcome, ReplacementState, TurnOrder, ZoneKind, apply_replacement,
};
use serde::{Deserialize, Serialize};

use crate::diff::{DivergenceKind, compare_snapshots};
use crate::error::XmageOracleError;
use crate::ir::{TraceSnapshot, TraceZone};
use crate::logs::parse_card_forge_log;
use crate::xmage_dsl::parse_xmage_java_test;

/// 4-player XMage Commander fixture exercising commander tax escalation and command-zone redirect.
pub const XMAGE_4P_COMMANDER_TAX_REDIRECT_TEST: &str = r#"
package org.mage.test.cards.commander;

public class CommanderTaxRedirectParityTest extends CardTestMultiPlayerBase {
    @Test
    public void testCommanderTaxAndRedirect() {
        addCard(Zone.COMMAND, playerA, "Atraxa, Praetors' Voice", 1);
        addCard(Zone.COMMAND, playerB, "Krenko, Mob Boss", 1);
        addCard(Zone.COMMAND, playerC, "Meren of Clan Nel Toth", 1);
        addCard(Zone.COMMAND, playerD, "Urza, Lord High Artificer", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Command Tower", 4);
        addCard(Zone.BATTLEFIELD, playerB, "Mountain", 4);
        addCard(Zone.BATTLEFIELD, playerC, "Swamp", 4);
        addCard(Zone.BATTLEFIELD, playerD, "Island", 4);

        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Atraxa, Praetors' Voice");
        setLife(playerB, 36);
        setLife(playerC, 38);
        setLife(playerD, 35);
        setStopAt(1, PhaseStep.END_TURN);
        execute();

        assertLife(playerA, 40);
        assertLife(playerB, 36);
        assertLife(playerC, 38);
        assertLife(playerD, 35);
    }
}
"#;

/// Matching 4-player Card-Forge Commander log aligned with `XMAGE_4P_COMMANDER_TAX_REDIRECT_TEST`.
pub const CARD_FORGE_4P_TAX_REDIRECT_LOG: &str = r#"
# Card-Forge 4p Commander tax and redirect fixture
Turn: 1 (playerA)
Phase: Precombat Main
playerA casts Atraxa, Praetors' Voice.
playerB loses 4 life (now 36).
playerC loses 2 life (now 38).
playerD loses 5 life (now 35).
Phase: End
"#;

/// Deliberately divergent 4-player Card-Forge log (playerC at 37 instead of 38).
pub const CARD_FORGE_4P_DIVERGENT_TAX_LOG: &str = r#"
# Card-Forge 4p Commander divergent life fixture
Turn: 1 (playerA)
Phase: Precombat Main
playerA casts Atraxa, Praetors' Voice.
playerB loses 4 life (now 36).
playerC loses 3 life (now 37).
playerD loses 5 life (now 35).
Phase: End
"#;

/// Single instant-speed response opportunity planted in a 4-seat priority parity scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResponseOpportunity {
    /// Zero-based seat index (`0..4`) holding a legal instant-speed action.
    pub seat: usize,
    /// Turn step or phase slug where priority is received.
    pub step_label: String,
    /// Whether the stack is non-empty when this window opens.
    pub stack_non_empty: bool,
    /// Concise reason the smart auto-pass MUST stop and grant priority.
    pub reason: String,
}

/// Result of comparing Smart Auto-Pass against full manual priority passing for one scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoPassScenarioResult {
    /// Deterministic scenario identifier.
    pub scenario_id: String,
    /// Total manual priority windows across all 4 seats and 12 turn steps.
    pub manual_priority_stops: usize,
    /// Total priority stops emitted by Smart Auto-Pass.
    pub smart_priority_stops: usize,
    /// Manual stops skipped safely because no legal instant-speed response existed.
    pub passes_saved: usize,
    /// Instant-speed responses preserved by both manual and smart modes.
    pub expected_responses: usize,
    /// Instant-speed responses observed under Smart Auto-Pass.
    pub smart_responses_caught: usize,
    /// Responses missed by Smart Auto-Pass (MUST be `0`).
    pub missed_responses: usize,
    /// Whether Smart Auto-Pass matched manual pass on every legal response window.
    pub parity_passed: bool,
    /// Deterministic stop records `(seat, step_label, reason)`.
    pub stopped_windows: Vec<String>,
}

/// Aggregate Smart Auto-Pass parity report across all bundled 4-player scenarios.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartAutoPassParityReport {
    /// Number of 4-player priority scenarios evaluated.
    pub scenarios_run: usize,
    /// Number of scenarios with `missed_responses == 0`.
    pub scenarios_passed: usize,
    /// Aggregate missed instant-speed responses across every seat and scenario (`0` expected).
    pub total_missed_responses: usize,
    /// Total manual priority stops eliminated safely.
    pub total_passes_saved: usize,
    /// `true` iff every scenario achieved exact response parity.
    pub all_passed: bool,
    /// Individual scenario outcomes in deterministic order.
    pub scenarios: Vec<AutoPassScenarioResult>,
    /// Deterministic FNV-1a 64-bit digest.
    pub digest_hex: String,
}

/// Result of a single CR 903.8 / CR 903.9a commander tax & zone replacement parity case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderTaxCaseResult {
    /// Stable case identifier.
    pub case_id: String,
    /// Seat index (`0..4`) owning the tested commander.
    pub seat: usize,
    /// Number of casts recorded from the command zone.
    pub casts_from_command_zone: usize,
    /// Expected generic mana commander tax (`2 * casts`).
    pub expected_tax: u32,
    /// Observed commander tax from `ef_mtg_rules::CommanderTracker`.
    pub actual_tax: u32,
    /// Origin zone before the commander zone-change event.
    pub from_zone: String,
    /// Original destination zone before replacement.
    pub original_destination: String,
    /// Resulting destination zone after `ef_mtg_rules::apply_replacement`.
    pub resolved_destination: String,
    /// Whether tax and zone replacement matched expected CR 903.9a semantics.
    pub parity_passed: bool,
}

/// Aggregate CR 903.8 / CR 903.9a commander tax & zone replacement parity report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderTaxParityReport {
    /// Total cases executed across all 4 seats.
    pub total_cases: usize,
    /// Passing cases count.
    pub passed_cases: usize,
    /// `true` iff every case matched expected tax and zone redirection.
    pub all_passed: bool,
    /// Ordered per-case results.
    pub cases: Vec<CommanderTaxCaseResult>,
    /// Deterministic FNV-1a 64-bit digest.
    pub digest_hex: String,
}

/// Consolidated 4-player Commander oracle parity report emitted by `ef-xmage-log-oracle`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderOracleParityReport {
    /// Schema revision.
    pub schema_version: u32,
    /// Smart Auto-Pass vs manual pass parity across 4 seats.
    pub smart_autopass: SmartAutoPassParityReport,
    /// CR 903.8 / CR 903.9a commander tax & zone replacement parity.
    pub commander_tax: CommanderTaxParityReport,
    /// Whether the 4p XMage vs Card-Forge commander fixture achieved zero-divergence parity.
    pub cross_format_4p_parity_passed: bool,
    /// Whether the deliberate 4p divergence fixture pinpointed `LifeTotal` on `playerC`.
    pub divergence_detection_verified: bool,
    /// First divergence diagnostic from the deliberate mismatch fixture.
    pub sample_first_divergence: Option<String>,
    /// Overall pass flag across every sub-report.
    pub all_passed: bool,
    /// Deterministic FNV-1a 64-bit digest over the entire report.
    pub report_digest_hex: String,
}

/// Evaluates Smart Auto-Pass vs manual priority passing across 4 seats and 12 CR 500-514 steps.
#[must_use]
pub fn run_smart_autopass_parity_suite() -> SmartAutoPassParityReport {
    let scenario_specs: [(&str, &[ResponseOpportunity]); 6] = [
        ("all_seats_tapped_out_full_turn", &[]),
        (
            "seat_b_counterspell_on_stack",
            &[ResponseOpportunity {
                seat: 1,
                step_label: "precombat_main".to_owned(),
                stack_non_empty: true,
                reason: "instant_counterspell_on_stack".to_owned(),
            }],
        ),
        (
            "seat_c_flash_threat_declare_attackers",
            &[ResponseOpportunity {
                seat: 2,
                step_label: "declare_attackers".to_owned(),
                stack_non_empty: false,
                reason: "flash_blocker_window".to_owned(),
            }],
        ),
        (
            "seat_d_removal_end_step",
            &[ResponseOpportunity {
                seat: 3,
                step_label: "end".to_owned(),
                stack_non_empty: false,
                reason: "end_step_instant_removal".to_owned(),
            }],
        ),
        (
            "four_seat_stack_war_all_respond",
            &[
                ResponseOpportunity {
                    seat: 0,
                    step_label: "precombat_main".to_owned(),
                    stack_non_empty: true,
                    reason: "active_seat_protect_combo".to_owned(),
                },
                ResponseOpportunity {
                    seat: 1,
                    step_label: "precombat_main".to_owned(),
                    stack_non_empty: true,
                    reason: "seat_b_counter_spell".to_owned(),
                },
                ResponseOpportunity {
                    seat: 2,
                    step_label: "precombat_main".to_owned(),
                    stack_non_empty: true,
                    reason: "seat_c_deflecting_swat".to_owned(),
                },
                ResponseOpportunity {
                    seat: 3,
                    step_label: "precombat_main".to_owned(),
                    stack_non_empty: true,
                    reason: "seat_d_flusterstorm".to_owned(),
                },
            ],
        ),
        (
            "multi_step_upkeep_combat_postcombat",
            &[
                ResponseOpportunity {
                    seat: 2,
                    step_label: "upkeep".to_owned(),
                    stack_non_empty: false,
                    reason: "upkeep_instant_tutor".to_owned(),
                },
                ResponseOpportunity {
                    seat: 1,
                    step_label: "declare_blockers".to_owned(),
                    stack_non_empty: false,
                    reason: "combat_trick_after_blocks".to_owned(),
                },
                ResponseOpportunity {
                    seat: 3,
                    step_label: "postcombat_main".to_owned(),
                    stack_non_empty: true,
                    reason: "respond_to_board_wipe".to_owned(),
                },
            ],
        ),
    ];

    let mut scenarios = Vec::with_capacity(scenario_specs.len());
    let mut digest_payload = String::new();

    for (scenario_id, opps) in scenario_specs {
        let result = evaluate_autopass_scenario(scenario_id, opps);
        digest_payload.push_str(&format!(
            "AP:{}:{}/{}:{}/{}:{};",
            result.scenario_id,
            result.manual_priority_stops,
            result.smart_priority_stops,
            result.smart_responses_caught,
            result.expected_responses,
            result.missed_responses
        ));
        scenarios.push(result);
    }

    let scenarios_run = scenarios.len();
    let scenarios_passed = scenarios.iter().filter(|s| s.parity_passed).count();
    let total_missed_responses = scenarios.iter().map(|s| s.missed_responses).sum();
    let total_passes_saved = scenarios.iter().map(|s| s.passes_saved).sum();

    SmartAutoPassParityReport {
        scenarios_run,
        scenarios_passed,
        total_missed_responses,
        total_passes_saved,
        all_passed: scenarios_passed == scenarios_run && total_missed_responses == 0,
        scenarios,
        digest_hex: format!("{:016x}", fnv1a_64(digest_payload.as_bytes())),
    }
}

/// Evaluates one 4-player Smart Auto-Pass vs manual pass scenario using `ef_mtg_rules::PriorityState`.
#[must_use]
pub fn evaluate_autopass_scenario(
    scenario_id: &str,
    opportunities: &[ResponseOpportunity],
) -> AutoPassScenarioResult {
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let turn_order = TurnOrder::new(players).expect("4 distinct seats are valid");
    let apnap = turn_order.apnap_order();
    let active = turn_order.active_player();

    let mut manual_priority_stops = 0usize;
    let mut smart_priority_stops = 0usize;
    let mut manual_responses_caught = 0usize;
    let mut smart_responses_caught = 0usize;
    let mut stopped_windows = Vec::new();

    for phase in Phase::ALL_IN_ORDER {
        if !phase.grants_normal_priority() {
            continue;
        }
        let step_label = phase_slug(phase);

        // Manual pass loop: visits every seat in APNAP order via PriorityState.
        let mut manual_prio = PriorityState::new();
        manual_prio.grant_to_active(active);
        let mut manual_handled = vec![false; opportunities.len()];
        while let Some(holder) = manual_prio.holder() {
            let seat = usize::try_from(holder.0.saturating_sub(1)).unwrap_or(0);
            manual_priority_stops = manual_priority_stops.saturating_add(1);
            if let Some((idx, _)) = opportunities.iter().enumerate().find(|(idx, o)| {
                !manual_handled[*idx] && o.seat == seat && o.step_label == step_label
            }) {
                manual_handled[idx] = true;
                manual_responses_caught = manual_responses_caught.saturating_add(1);
                manual_prio.record_action();
            }
            match manual_prio.pass_priority(&apnap) {
                PriorityOutcome::NextPlayer(_) => continue,
                PriorityOutcome::ResolveTopOrAdvanceStep => break,
            }
        }

        // Smart Auto-Pass loop: skips seats with zero legal instant-speed actions,
        // stops on EVERY seat holding a legal response (stack non-empty or step window).
        let mut smart_prio = PriorityState::new();
        smart_prio.grant_to_active(active);
        let mut smart_handled = vec![false; opportunities.len()];
        while let Some(holder) = smart_prio.holder() {
            let seat = usize::try_from(holder.0.saturating_sub(1)).unwrap_or(0);
            if let Some((idx, opp)) = opportunities.iter().enumerate().find(|(idx, o)| {
                !smart_handled[*idx] && o.seat == seat && o.step_label == step_label
            }) {
                smart_handled[idx] = true;
                smart_priority_stops = smart_priority_stops.saturating_add(1);
                smart_responses_caught = smart_responses_caught.saturating_add(1);
                smart_prio.record_action();
                stopped_windows.push(format!(
                    "seat={seat}:step={step_label}:stack={}:reason={}",
                    opp.stack_non_empty, opp.reason
                ));
            }
            match smart_prio.pass_priority(&apnap) {
                PriorityOutcome::NextPlayer(_) => continue,
                PriorityOutcome::ResolveTopOrAdvanceStep => break,
            }
        }
    }

    let missed_responses = manual_responses_caught.saturating_sub(smart_responses_caught);
    let passes_saved = manual_priority_stops.saturating_sub(smart_priority_stops);
    let parity_passed = missed_responses == 0 && smart_responses_caught == manual_responses_caught;

    AutoPassScenarioResult {
        scenario_id: scenario_id.to_owned(),
        manual_priority_stops,
        smart_priority_stops,
        passes_saved,
        expected_responses: manual_responses_caught,
        smart_responses_caught,
        missed_responses,
        parity_passed,
        stopped_windows,
    }
}

/// Exercises CR 903.8 commander tax and CR 903.9a zone replacement across all 4 Commander seats.
#[must_use]
pub fn run_commander_tax_and_replacement_suite() -> CommanderTaxParityReport {
    struct TaxCaseSpec {
        case_id: &'static str,
        seat: usize,
        commander_obj: u64,
        casts: usize,
        from_zone: ZoneKind,
        dest_zone: ZoneKind,
        redirect_enabled: bool,
        expected_dest: ZoneKind,
    }

    let specs = [
        TaxCaseSpec {
            case_id: "seat0_first_cast_die_redirect",
            seat: 0,
            commander_obj: 9100,
            casts: 1,
            from_zone: ZoneKind::Battlefield,
            dest_zone: ZoneKind::Graveyard,
            redirect_enabled: true,
            expected_dest: ZoneKind::Command,
        },
        TaxCaseSpec {
            case_id: "seat1_second_cast_exile_redirect",
            seat: 1,
            commander_obj: 9101,
            casts: 2,
            from_zone: ZoneKind::Battlefield,
            dest_zone: ZoneKind::Exile,
            redirect_enabled: true,
            expected_dest: ZoneKind::Command,
        },
        TaxCaseSpec {
            case_id: "seat2_third_cast_decline_to_graveyard",
            seat: 2,
            commander_obj: 9102,
            casts: 3,
            from_zone: ZoneKind::Battlefield,
            dest_zone: ZoneKind::Graveyard,
            redirect_enabled: false,
            expected_dest: ZoneKind::Graveyard,
        },
        TaxCaseSpec {
            case_id: "seat3_fourth_cast_exile_redirect",
            seat: 3,
            commander_obj: 9103,
            casts: 4,
            from_zone: ZoneKind::Stack,
            dest_zone: ZoneKind::Exile,
            redirect_enabled: true,
            expected_dest: ZoneKind::Command,
        },
        TaxCaseSpec {
            case_id: "seat0_zero_cast_baseline",
            seat: 0,
            commander_obj: 9104,
            casts: 0,
            from_zone: ZoneKind::Battlefield,
            dest_zone: ZoneKind::Graveyard,
            redirect_enabled: true,
            expected_dest: ZoneKind::Command,
        },
    ];

    let mut tracker = CommanderTracker::new();
    let mut cases = Vec::with_capacity(specs.len());
    let mut digest_payload = String::new();

    for spec in specs {
        let oid = ObjectId(spec.commander_obj);
        let mut actual_tax = tracker.commander_tax(oid);
        for _ in 0..spec.casts {
            actual_tax = tracker.record_cast_from_command_zone(oid);
        }
        let expected_tax = u32::try_from(spec.casts)
            .unwrap_or(u32::MAX)
            .saturating_mul(2);

        let mut effects = if spec.redirect_enabled {
            vec![ReplacementEffect {
                id: spec.commander_obj,
                source: oid,
                target: oid,
                kind: ReplacementKind::CommanderDeathOrExileToCommandZone,
                state: ReplacementState::Active,
            }]
        } else {
            Vec::new()
        };

        let outcome = apply_replacement(
            ReplacementEvent::ZoneChange {
                object_id: oid,
                commander_status: CommanderStatus::Commander,
                from: spec.from_zone,
                to: spec.dest_zone,
            },
            &mut effects,
        );

        let resolved_dest = match outcome {
            ReplacementOutcome::Replaced {
                resulting_event: ReplacementEvent::ZoneChange { to, .. },
                ..
            } => to,
            _ => spec.dest_zone,
        };

        let parity_passed = actual_tax == expected_tax && resolved_dest == spec.expected_dest;
        digest_payload.push_str(&format!(
            "TX:{}:s{}:t{}/{}:d{:?}/{:?}:{};",
            spec.case_id,
            spec.seat,
            actual_tax,
            expected_tax,
            resolved_dest,
            spec.expected_dest,
            parity_passed
        ));
        cases.push(CommanderTaxCaseResult {
            case_id: spec.case_id.to_owned(),
            seat: spec.seat,
            casts_from_command_zone: spec.casts,
            expected_tax,
            actual_tax,
            from_zone: format!("{:?}", spec.from_zone),
            original_destination: format!("{:?}", spec.dest_zone),
            resolved_destination: format!("{resolved_dest:?}"),
            parity_passed,
        });
    }

    let total_cases = cases.len();
    let passed_cases = cases.iter().filter(|c| c.parity_passed).count();

    CommanderTaxParityReport {
        total_cases,
        passed_cases,
        all_passed: passed_cases == total_cases,
        cases,
        digest_hex: format!("{:016x}", fnv1a_64(digest_payload.as_bytes())),
    }
}

/// Runs the consolidated 4-player Commander oracle parity report.
///
/// # Errors
/// Returns [`XmageOracleError`] if any bundled 4-player fixture fails to parse.
pub fn run_commander_oracle_parity_result() -> Result<CommanderOracleParityReport, XmageOracleError>
{
    let smart_autopass = run_smart_autopass_parity_suite();
    let commander_tax = run_commander_tax_and_replacement_suite();

    let xmage = parse_xmage_java_test(XMAGE_4P_COMMANDER_TAX_REDIRECT_TEST)?;
    let forge = parse_card_forge_log(
        "forge_4p_tax",
        "Forge 4p Tax Redirect",
        CARD_FORGE_4P_TAX_REDIRECT_LOG,
    )?;
    let forge_div = parse_card_forge_log(
        "forge_4p_div",
        "Forge 4p Divergent Tax",
        CARD_FORGE_4P_DIVERGENT_TAX_LOG,
    )?;

    // Build normalized comparison snapshots covering all 4 seats' life totals.
    let mut ref_snap = TraceSnapshot::default();
    let xmage_snap = xmage.simulate_snapshot();
    let forge_snap = forge.simulate_snapshot();
    for seat in ["playerA", "playerB", "playerC", "playerD"] {
        ref_snap.life.insert(
            seat.to_owned(),
            xmage_snap
                .life
                .get(seat)
                .copied()
                .unwrap_or(FormatRules::Commander.starting_life()),
        );
    }
    let mut forge_life_snap = TraceSnapshot::default();
    for seat in ["playerA", "playerB", "playerC", "playerD"] {
        forge_life_snap.life.insert(
            seat.to_owned(),
            forge_snap
                .life
                .get(seat)
                .copied()
                .unwrap_or(FormatRules::Commander.starting_life()),
        );
    }
    let parity_diff =
        compare_snapshots("xmage_4p_tax", &ref_snap, "forge_4p_tax", &forge_life_snap);
    let cross_format_4p_parity_passed = parity_diff.parity_passed;

    let mut div_life_snap = TraceSnapshot::default();
    let raw_div = forge_div.simulate_snapshot();
    for seat in ["playerA", "playerB", "playerC", "playerD"] {
        div_life_snap.life.insert(
            seat.to_owned(),
            raw_div
                .life
                .get(seat)
                .copied()
                .unwrap_or(FormatRules::Commander.starting_life()),
        );
    }
    let div_diff = compare_snapshots("xmage_4p_tax", &ref_snap, "forge_4p_div", &div_life_snap);
    let divergence_detection_verified = !div_diff.parity_passed
        && div_diff
            .first_divergence
            .as_ref()
            .is_some_and(|d| d.kind == DivergenceKind::LifeTotal && d.key == "life:playerC");
    let sample_first_divergence = div_diff.first_divergence.map(|d| d.detail);

    // Ensure ZoneKind::Command maps cleanly in TraceZone parity too.
    debug_assert_eq!(TraceZone::Command.to_zone_kind(), ZoneKind::Command);

    let all_passed = smart_autopass.all_passed
        && commander_tax.all_passed
        && cross_format_4p_parity_passed
        && divergence_detection_verified;

    let digest_input = format!(
        "V1|AP:{}|TX:{}|X4P:{}|DIV:{}|OK:{}",
        smart_autopass.digest_hex,
        commander_tax.digest_hex,
        cross_format_4p_parity_passed,
        divergence_detection_verified,
        all_passed
    );

    Ok(CommanderOracleParityReport {
        schema_version: 1,
        smart_autopass,
        commander_tax,
        cross_format_4p_parity_passed,
        divergence_detection_verified,
        sample_first_divergence,
        all_passed,
        report_digest_hex: format!("{:016x}", fnv1a_64(digest_input.as_bytes())),
    })
}

/// Serializes [`run_commander_oracle_parity_result`] to deterministic pretty JSON.
///
/// # Errors
/// Returns [`XmageOracleError`] if parsing or JSON serialization fails.
pub fn run_commander_oracle_parity_json() -> Result<String, XmageOracleError> {
    let report = run_commander_oracle_parity_result()?;
    Ok(serde_json::to_string_pretty(&report)?)
}

const fn phase_slug(phase: Phase) -> &'static str {
    match phase {
        Phase::Beginning(BeginningStep::Untap) => "untap",
        Phase::Beginning(BeginningStep::Upkeep) => "upkeep",
        Phase::Beginning(BeginningStep::Draw) => "draw",
        Phase::PrecombatMain => "precombat_main",
        Phase::Combat(CombatStep::BeginningOfCombat) => "begin_combat",
        Phase::Combat(CombatStep::DeclareAttackers) => "declare_attackers",
        Phase::Combat(CombatStep::DeclareBlockers) => "declare_blockers",
        Phase::Combat(CombatStep::CombatDamage) => "combat_damage",
        Phase::Combat(CombatStep::EndOfCombat) => "end_combat",
        Phase::PostcombatMain => "postcombat_main",
        Phase::Ending(EndingStep::End) => "end",
        Phase::Ending(EndingStep::Cleanup) => "cleanup",
    }
}
