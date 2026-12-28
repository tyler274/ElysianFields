//! G148.16 E2E tests for `ef-mtg-scenario-dsl::conformance_harness`: executes
//! reference-style scenarios end-to-end against `GameState` and `execute_card_effect_ir`,
//! asserting real life totals, zone counts, permanent presence, tapped state,
//! exile counts, and effective P/T.

#![forbid(unsafe_code)]

use ef_mtg_rules::{FormatRules, PlayerId, ZoneKind};
use ef_mtg_scenario_dsl::{ConformanceScenario, ConformanceStep, run_conformance_suite};

#[test]
fn executes_real_reference_style_scenarios_against_gamestate_and_ir_executor() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);

    let scenarios = vec![
        ConformanceScenario {
            id: "exec-combat-and-bolt".to_owned(),
            name: "Combat Tap, Buff, and Lightning Bolt".to_owned(),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps: vec![
                ConformanceStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    name: "Silvercoat Lion".to_owned(),
                    is_creature: true,
                    power_toughness: Some((2, 2)),
                    oracle_text: String::new(),
                    tapped: false,
                },
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: None,
                    target_permanent_name: Some("Silvercoat Lion".to_owned()),
                    oracle_text: "Put a +1/+1 counter on Silvercoat Lion.".to_owned(),
                },
                ConformanceStep::AssertPowerToughness {
                    player: p0,
                    name: "Silvercoat Lion".to_owned(),
                    expected_power: 3,
                    expected_toughness: 3,
                },
                ConformanceStep::AttackPlayer {
                    attacker_controller: p0,
                    attacker_name: "Silvercoat Lion".to_owned(),
                    defender: p1,
                },
                ConformanceStep::AssertPermanentTapped {
                    player: p0,
                    name: "Silvercoat Lion".to_owned(),
                    expected_tapped: true,
                },
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: Some(p1),
                    target_permanent_name: None,
                    oracle_text: "Lightning Bolt deals 3 damage to any target.".to_owned(),
                },
                ConformanceStep::AssertLife {
                    player: p1,
                    expected: 14,
                },
            ],
        },
        ConformanceScenario {
            id: "exec-exile-and-draw".to_owned(),
            name: "Exile Removal and Card Draw".to_owned(),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps: vec![
                ConformanceStep::AddCard {
                    player: p1,
                    zone: ZoneKind::Battlefield,
                    name: "Hill Giant".to_owned(),
                    is_creature: true,
                    power_toughness: Some((3, 3)),
                    oracle_text: String::new(),
                    tapped: false,
                },
                ConformanceStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Library,
                    name: "Card A".to_owned(),
                    is_creature: false,
                    power_toughness: None,
                    oracle_text: String::new(),
                    tapped: false,
                },
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: Some(p1),
                    target_permanent_name: Some("Hill Giant".to_owned()),
                    oracle_text: "Exile target creature. Draw a card.".to_owned(),
                },
                ConformanceStep::AssertPermanentPresent {
                    player: p1,
                    name: "Hill Giant".to_owned(),
                    expected_present: false,
                },
                ConformanceStep::AssertExileCount { expected: 1 },
                ConformanceStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Hand,
                    expected: 1,
                },
            ],
        },
    ];

    let s1 = run_conformance_suite(&scenarios);
    let s2 = run_conformance_suite(&scenarios);
    assert_eq!(s1.suite_digest, s2.suite_digest);
    assert_eq!(s1.total_scenarios, 2);
    assert_eq!(
        s1.passed_scenarios, 2,
        "unexpected failures: {:?}",
        s1.results
    );
    assert_eq!(s1.failed_scenarios, 0);
    assert_eq!(s1.total_assertions, 6);
    assert!(s1.total_ir_effects >= 4);
}
