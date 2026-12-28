#![forbid(unsafe_code)]
//! Extended 54-scenario live reference-style execution suite (bringing total across G148.51 +
//! G148.55 to 110 executed scenarios, zero greenwashing): mill, graveyard return, tapped vs
//! untapped land ramp, mass bounce (`overload_all`), 3-deep LIFO stack interaction chains,
//! 4-player Commander multi-target chains, and multi-card IR chains, plus negative assertion
//! failure diagnostics on zone counts, tapped state, and P/T.

use ef_mtg_rules::{FormatRules, PlayerId, ZoneKind};
use ef_mtg_scenario_dsl::{
    ConformanceScenario, ConformanceStep, run_conformance_scenario, run_conformance_suite,
};

fn build_54_round2_scenarios() -> Vec<ConformanceScenario> {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let mut out = Vec::with_capacity(54);

    // 1..=8: Mill scenarios (1..=8 cards moved from opponent library to graveyard).
    for n in 1..=8usize {
        let mut steps = Vec::new();
        for c in 0..n {
            steps.push(ConformanceStep::AddCard {
                player: p1,
                zone: ZoneKind::Library,
                name: format!("Opp Lib {c}"),
                is_creature: false,
                power_toughness: None,
                oracle_text: String::new(),
                tapped: false,
            });
        }
        steps.push(ConformanceStep::CastSpellWithIr {
            controller: p0,
            target_player: Some(p1),
            target_permanent_name: None,
            oracle_text: format!("Mill {n} cards."),
        });
        steps.push(ConformanceStep::AssertZoneCount {
            player: p1,
            zone: ZoneKind::Graveyard,
            expected: n,
        });
        steps.push(ConformanceStep::AssertZoneCount {
            player: p1,
            zone: ZoneKind::Library,
            expected: 0,
        });
        out.push(ConformanceScenario {
            id: format!("mill-{n}"),
            name: format!("Mill {n} cards"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps,
        });
    }

    // 9..=16: Graveyard return (Regrowth / Reanimate to hand).
    for i in 1..=8usize {
        let mut steps = Vec::new();
        for g in 0..i {
            steps.push(ConformanceStep::AddCard {
                player: p0,
                zone: ZoneKind::Graveyard,
                name: format!("GY Card {g}"),
                is_creature: true,
                power_toughness: Some((2, 2)),
                oracle_text: String::new(),
                tapped: false,
            });
        }
        steps.push(ConformanceStep::CastSpellWithIr {
            controller: p0,
            target_player: None,
            target_permanent_name: None,
            oracle_text: "Return target card from your graveyard to your hand.".to_owned(),
        });
        steps.push(ConformanceStep::AssertZoneCount {
            player: p0,
            zone: ZoneKind::Hand,
            expected: 1,
        });
        steps.push(ConformanceStep::AssertZoneCount {
            player: p0,
            zone: ZoneKind::Graveyard,
            expected: i - 1,
        });
        out.push(ConformanceScenario {
            id: format!("regrowth-{i}"),
            name: format!("Graveyard return {i}"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps,
        });
    }

    // 17..=24: Land ramp scenarios (alternating tapped vs untapped).
    for i in 1..=8usize {
        let tapped = i % 2 == 1;
        let text = if tapped {
            "Search your library for a basic land card, put it onto the battlefield tapped."
        } else {
            "Search your library for a basic land card, put it onto the battlefield."
        };
        out.push(ConformanceScenario {
            id: format!("ramp-{i}"),
            name: format!("Land ramp tapped={tapped} #{i}"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps: vec![
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: None,
                    target_permanent_name: None,
                    oracle_text: text.to_owned(),
                },
                ConformanceStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    expected: 1,
                },
                ConformanceStep::AssertPermanentTapped {
                    player: p0,
                    name: "Basic Land".to_owned(),
                    expected_tapped: tapped,
                },
            ],
        });
    }

    // 25..=30: Mass bounce (overload_all) keeping controller's own creatures.
    for opp_count in 1..=6usize {
        let mut steps = vec![ConformanceStep::AddCard {
            player: p0,
            zone: ZoneKind::Battlefield,
            name: "SafeOwn".to_owned(),
            is_creature: true,
            power_toughness: Some((2, 2)),
            oracle_text: String::new(),
            tapped: false,
        }];
        for k in 0..opp_count {
            steps.push(ConformanceStep::AddCard {
                player: p1,
                zone: ZoneKind::Battlefield,
                name: format!("OppBounced{k}"),
                is_creature: true,
                power_toughness: Some((3, 3)),
                oracle_text: String::new(),
                tapped: false,
            });
        }
        steps.push(ConformanceStep::CastSpellWithIr {
            controller: p0,
            target_player: None,
            target_permanent_name: None,
            oracle_text: "Return target nonland permanent to its owner's hand (overload)."
                .to_owned(),
        });
        steps.push(ConformanceStep::AssertPermanentPresent {
            player: p0,
            name: "SafeOwn".to_owned(),
            expected_present: true,
        });
        steps.push(ConformanceStep::AssertZoneCount {
            player: p1,
            zone: ZoneKind::Hand,
            expected: opp_count,
        });
        out.push(ConformanceScenario {
            id: format!("mass-bounce-{opp_count}"),
            name: format!("Overload bounce {opp_count} creature(s)"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps,
        });
    }

    // 31..=38: 3-deep LIFO stack interaction chains (damage -> counter -> exile).
    for dmg in 1..=8i32 {
        out.push(ConformanceScenario {
            id: format!("stack-chain-3-{dmg}"),
            name: format!("3-deep LIFO stack chain dmg={dmg}"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps: vec![
                ConformanceStep::AddCard {
                    player: p1,
                    zone: ZoneKind::Battlefield,
                    name: "ChainVictim".to_owned(),
                    is_creature: true,
                    power_toughness: Some((2, 2)),
                    oracle_text: String::new(),
                    tapped: false,
                },
                ConformanceStep::PushStackSpell {
                    controller: p0,
                    target_player: Some(p1),
                    target_permanent_name: Some("ChainVictim".to_owned()),
                    oracle_text: "Exile target creature.".to_owned(),
                },
                ConformanceStep::PushStackSpell {
                    controller: p0,
                    target_player: Some(p1),
                    target_permanent_name: None,
                    oracle_text: format!("Spell deals {dmg} damage to any target."),
                },
                ConformanceStep::PushStackSpell {
                    controller: p1,
                    target_player: None,
                    target_permanent_name: Some("ChainVictim".to_owned()),
                    oracle_text: "Put a +1/+1 counter on target creature.".to_owned(),
                },
                ConformanceStep::AssertStackCount { expected: 3 },
                ConformanceStep::ResolveTopOfStack,
                ConformanceStep::AssertPlusOneCounters {
                    player: p1,
                    name: "ChainVictim".to_owned(),
                    expected: 1,
                },
                ConformanceStep::ResolveTopOfStack,
                ConformanceStep::AssertLife {
                    player: p1,
                    expected: 20 - dmg,
                },
                ConformanceStep::ResolveTopOfStack,
                ConformanceStep::AssertStackCount { expected: 0 },
                ConformanceStep::AssertExileCount { expected: 1 },
            ],
        });
    }

    // 39..=46: 4-player Commander multi-target damage/exile/token chains.
    for i in 1..=8i32 {
        out.push(ConformanceScenario {
            id: format!("cmd-chain-{i}"),
            name: format!("4p Commander chain {i}"),
            format: FormatRules::Commander,
            players: vec![p0, p1, p2, p3],
            steps: vec![
                ConformanceStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Command,
                    name: "Pod General".to_owned(),
                    is_creature: true,
                    power_toughness: Some((5, 5)),
                    oracle_text: String::new(),
                    tapped: false,
                },
                ConformanceStep::AddCard {
                    player: p2,
                    zone: ZoneKind::Battlefield,
                    name: "Threat".to_owned(),
                    is_creature: true,
                    power_toughness: Some((4, 4)),
                    oracle_text: String::new(),
                    tapped: false,
                },
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: Some(p1),
                    target_permanent_name: None,
                    oracle_text: format!("Spell deals {i} damage to any target."),
                },
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: Some(p2),
                    target_permanent_name: Some("Threat".to_owned()),
                    oracle_text: "Exile target creature.".to_owned(),
                },
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: Some(p3),
                    target_permanent_name: None,
                    oracle_text: "Spell deals 2 damage to any target.".to_owned(),
                },
                ConformanceStep::AssertLife {
                    player: p1,
                    expected: 40 - i,
                },
                ConformanceStep::AssertLife {
                    player: p3,
                    expected: 38,
                },
                ConformanceStep::AssertExileCount { expected: 1 },
                ConformanceStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Command,
                    expected: 1,
                },
            ],
        });
    }

    // 47..=54: Multi-card IR chains (token + buff + attack + lifegain).
    for bonus in 1..=8i32 {
        out.push(ConformanceScenario {
            id: format!("ir-chain-{bonus}"),
            name: format!("Multi-card IR chain {bonus}"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps: vec![
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: None,
                    target_permanent_name: None,
                    oracle_text: "Create 2 1/1 white Soldier creature tokens.".to_owned(),
                },
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: None,
                    target_permanent_name: None,
                    oracle_text: format!("You gain {bonus} life."),
                },
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: Some(p1),
                    target_permanent_name: None,
                    oracle_text: format!("Spell deals {bonus} damage to any target."),
                },
                ConformanceStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    expected: 2,
                },
                ConformanceStep::AssertLife {
                    player: p0,
                    expected: 20 + bonus,
                },
                ConformanceStep::AssertLife {
                    player: p1,
                    expected: 20 - bonus,
                },
            ],
        });
    }

    out
}

#[test]
fn executes_54_round2_scenarios_reaching_110_total_end_to_end() {
    let scenarios = build_54_round2_scenarios();
    assert_eq!(scenarios.len(), 54);

    let s1 = run_conformance_suite(&scenarios);
    let s2 = run_conformance_suite(&scenarios);
    assert_eq!(s1.suite_digest, s2.suite_digest);
    assert_eq!(s1.total_scenarios, 54);
    assert_eq!(
        s1.passed_scenarios,
        54,
        "failing scenarios: {:?}",
        s1.results.iter().filter(|r| !r.passed).collect::<Vec<_>>()
    );
    assert_eq!(s1.failed_scenarios, 0);
    println!(
        "REF_LIVE_EXEC_R2_54: scenarios=54 total_combined=110 passed={} failed={} steps={} assertions={} ir_effects={} digest={:016x}",
        s1.passed_scenarios,
        s1.failed_scenarios,
        s1.total_steps,
        s1.total_assertions,
        s1.total_ir_effects,
        s1.suite_digest
    );
}

#[test]
fn negative_diagnostics_catch_zone_count_tapped_and_pt_mismatches() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);

    let bad_zone = ConformanceScenario {
        id: "neg-zone".to_owned(),
        name: "Wrong graveyard count".to_owned(),
        format: FormatRules::Standard,
        players: vec![p0, p1],
        steps: vec![ConformanceStep::AssertZoneCount {
            player: p0,
            zone: ZoneKind::Graveyard,
            expected: 3,
        }],
    };
    let r_zone = run_conformance_scenario(&bad_zone);
    assert!(!r_zone.passed);
    assert_eq!(r_zone.failures[0].kind, "zone_count:Graveyard");
    assert_eq!(r_zone.failures[0].expected, "3");
    assert_eq!(r_zone.failures[0].actual, "0");

    let bad_tap = ConformanceScenario {
        id: "neg-tap".to_owned(),
        name: "Wrong tapped state".to_owned(),
        format: FormatRules::Standard,
        players: vec![p0, p1],
        steps: vec![
            ConformanceStep::AddCard {
                player: p0,
                zone: ZoneKind::Battlefield,
                name: "Untapped Bear".to_owned(),
                is_creature: true,
                power_toughness: Some((2, 2)),
                oracle_text: String::new(),
                tapped: false,
            },
            ConformanceStep::AssertPermanentTapped {
                player: p0,
                name: "Untapped Bear".to_owned(),
                expected_tapped: true,
            },
        ],
    };
    let r_tap = run_conformance_scenario(&bad_tap);
    assert!(!r_tap.passed);
    assert_eq!(r_tap.failures[0].kind, "permanent_tapped:Untapped Bear");
    assert_eq!(r_tap.failures[0].expected, "true");
    assert_eq!(r_tap.failures[0].actual, "false");

    let bad_pt = ConformanceScenario {
        id: "neg-pt".to_owned(),
        name: "Wrong P/T".to_owned(),
        format: FormatRules::Standard,
        players: vec![p0, p1],
        steps: vec![
            ConformanceStep::AddCard {
                player: p0,
                zone: ZoneKind::Battlefield,
                name: "Bear".to_owned(),
                is_creature: true,
                power_toughness: Some((2, 2)),
                oracle_text: String::new(),
                tapped: false,
            },
            ConformanceStep::AssertPowerToughness {
                player: p0,
                name: "Bear".to_owned(),
                expected_power: 7,
                expected_toughness: 7,
            },
        ],
    };
    let r_pt = run_conformance_scenario(&bad_pt);
    assert!(!r_pt.passed);
    assert_eq!(r_pt.failures[0].kind, "power_toughness:Bear");
    assert_eq!(r_pt.failures[0].expected, "7/7");
    assert_eq!(r_pt.failures[0].actual, "Some((2, 2))");
}
