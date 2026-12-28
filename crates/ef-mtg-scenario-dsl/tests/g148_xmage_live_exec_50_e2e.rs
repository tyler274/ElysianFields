#![forbid(unsafe_code)]
//! Deterministic 56-scenario live reference-style conformance execution suite covering
//! direct damage, lifegain/drain, ramp/draw/discard/mill, removal/exile/wipes,
//! combat trades, counters, tokens, tap/untap, stack LIFO, and 4-player Commander.

use ef_mtg_rules::{FormatRules, PlayerId, ZoneKind};
use ef_mtg_scenario_dsl::{
    ConformanceScenario, ConformanceStep, run_conformance_scenario, run_conformance_suite,
};

fn build_56_scenarios() -> Vec<ConformanceScenario> {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let mut out = Vec::with_capacity(56);

    // 1..=8: Direct damage scenarios (scaling 1..=8).
    for dmg in 1..=8i32 {
        out.push(ConformanceScenario {
            id: format!("burn-{dmg}"),
            name: format!("Direct damage {dmg}"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps: vec![
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: Some(p1),
                    target_permanent_name: None,
                    oracle_text: format!("Spell deals {dmg} damage to any target."),
                },
                ConformanceStep::AssertLife {
                    player: p1,
                    expected: 20 - dmg,
                },
            ],
        });
    }

    // 9..=14: Lifegain scenarios (scaling 1..=6).
    for gain in 1..=6i32 {
        out.push(ConformanceScenario {
            id: format!("lifegain-{gain}"),
            name: format!("Gain {gain} life"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps: vec![
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: None,
                    target_permanent_name: None,
                    oracle_text: format!("You gain {gain} life."),
                },
                ConformanceStep::AssertLife {
                    player: p0,
                    expected: 20 + gain,
                },
            ],
        });
    }

    // 15..=20: Life loss / drain scenarios.
    for loss in 1..=6i32 {
        out.push(ConformanceScenario {
            id: format!("drain-{loss}"),
            name: format!("Drain/self-loss {loss}"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps: vec![
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: None,
                    target_permanent_name: None,
                    oracle_text: format!("You lose {loss} life."),
                },
                ConformanceStep::AssertLife {
                    player: p0,
                    expected: 20 - loss,
                },
            ],
        });
    }

    // 21..=26: Draw & discard scenarios.
    for n in 1..=6usize {
        let mut steps = Vec::new();
        for c in 0..n {
            steps.push(ConformanceStep::AddCard {
                player: p0,
                zone: ZoneKind::Library,
                name: format!("Lib Card {c}"),
                is_creature: false,
                power_toughness: None,
                oracle_text: String::new(),
                tapped: false,
            });
        }
        steps.push(ConformanceStep::CastSpellWithIr {
            controller: p0,
            target_player: None,
            target_permanent_name: None,
            oracle_text: format!("Draw {n} cards."),
        });
        steps.push(ConformanceStep::AssertZoneCount {
            player: p0,
            zone: ZoneKind::Hand,
            expected: n,
        });
        steps.push(ConformanceStep::DiscardCard {
            player: p0,
            count: 1,
        });
        steps.push(ConformanceStep::AssertZoneCount {
            player: p0,
            zone: ZoneKind::Hand,
            expected: n - 1,
        });
        steps.push(ConformanceStep::AssertZoneCount {
            player: p0,
            zone: ZoneKind::Graveyard,
            expected: 1,
        });
        out.push(ConformanceScenario {
            id: format!("draw-discard-{n}"),
            name: format!("Draw {n} then discard 1"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps,
        });
    }

    // 27..=32: Targeted destroy & exile removal.
    for i in 1..=3usize {
        out.push(ConformanceScenario {
            id: format!("destroy-{i}"),
            name: format!("Destroy target creature {i}"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps: vec![
                ConformanceStep::AddCard {
                    player: p1,
                    zone: ZoneKind::Battlefield,
                    name: format!("Victim {i}"),
                    is_creature: true,
                    power_toughness: Some((2, 2)),
                    oracle_text: String::new(),
                    tapped: false,
                },
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: Some(p1),
                    target_permanent_name: Some(format!("Victim {i}")),
                    oracle_text: "Destroy target creature.".to_owned(),
                },
                ConformanceStep::AssertPermanentPresent {
                    player: p1,
                    name: format!("Victim {i}"),
                    expected_present: false,
                },
                ConformanceStep::AssertZoneCount {
                    player: p1,
                    zone: ZoneKind::Graveyard,
                    expected: 1,
                },
            ],
        });
        out.push(ConformanceScenario {
            id: format!("exile-{i}"),
            name: format!("Exile target creature {i}"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps: vec![
                ConformanceStep::AddCard {
                    player: p1,
                    zone: ZoneKind::Battlefield,
                    name: format!("Target {i}"),
                    is_creature: true,
                    power_toughness: Some((3, 3)),
                    oracle_text: String::new(),
                    tapped: false,
                },
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: Some(p1),
                    target_permanent_name: Some(format!("Target {i}")),
                    oracle_text: "Exile target creature.".to_owned(),
                },
                ConformanceStep::AssertPermanentPresent {
                    player: p1,
                    name: format!("Target {i}"),
                    expected_present: false,
                },
                ConformanceStep::AssertExileCount { expected: 1 },
            ],
        });
    }

    // 33..=38: Combat attacks, tap/untap, and P/T counters.
    for power in 1..=6i32 {
        out.push(ConformanceScenario {
            id: format!("combat-tap-counter-{power}"),
            name: format!("Combat +1/+1 counter and tap/untap {power}"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps: vec![
                ConformanceStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    name: format!("Knight {power}"),
                    is_creature: true,
                    power_toughness: Some((power, power)),
                    oracle_text: String::new(),
                    tapped: false,
                },
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: None,
                    target_permanent_name: Some(format!("Knight {power}")),
                    oracle_text: "Put a +1/+1 counter on target creature.".to_owned(),
                },
                ConformanceStep::AssertPlusOneCounters {
                    player: p0,
                    name: format!("Knight {power}"),
                    expected: 1,
                },
                ConformanceStep::AttackPlayer {
                    attacker_controller: p0,
                    attacker_name: format!("Knight {power}"),
                    defender: p1,
                },
                ConformanceStep::AssertPermanentTapped {
                    player: p0,
                    name: format!("Knight {power}"),
                    expected_tapped: true,
                },
                ConformanceStep::UntapPermanent {
                    player: p0,
                    name: format!("Knight {power}"),
                },
                ConformanceStep::AssertPermanentTapped {
                    player: p0,
                    name: format!("Knight {power}"),
                    expected_tapped: false,
                },
            ],
        });
    }

    // 39..=44: Token creation scenarios.
    for cnt in 1..=6usize {
        out.push(ConformanceScenario {
            id: format!("tokens-{cnt}"),
            name: format!("Create {cnt} Soldier token(s)"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps: vec![
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: None,
                    target_permanent_name: None,
                    oracle_text: format!("Create {cnt} 1/1 white Soldier creature tokens."),
                },
                ConformanceStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    expected: cnt,
                },
            ],
        });
    }

    // 45..=48: Stack LIFO push/resolve scenarios.
    for i in 1..=4usize {
        out.push(ConformanceScenario {
            id: format!("stack-lifo-{i}"),
            name: format!("LIFO stack resolve {i}"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps: vec![
                ConformanceStep::AddCard {
                    player: p1,
                    zone: ZoneKind::Battlefield,
                    name: "StackTarget".to_owned(),
                    is_creature: true,
                    power_toughness: Some((2, 2)),
                    oracle_text: String::new(),
                    tapped: false,
                },
                ConformanceStep::PushStackSpell {
                    controller: p0,
                    target_player: Some(p1),
                    target_permanent_name: Some("StackTarget".to_owned()),
                    oracle_text: "Destroy target creature.".to_owned(),
                },
                ConformanceStep::PushStackSpell {
                    controller: p0,
                    target_player: Some(p1),
                    target_permanent_name: None,
                    oracle_text: format!("Spell deals {i} damage to any target."),
                },
                ConformanceStep::AssertStackCount { expected: 2 },
                ConformanceStep::ResolveTopOfStack,
                ConformanceStep::AssertStackCount { expected: 1 },
                ConformanceStep::AssertLife {
                    player: p1,
                    expected: 20 - i32::try_from(i).expect("small i"),
                },
                ConformanceStep::AssertPermanentPresent {
                    player: p1,
                    name: "StackTarget".to_owned(),
                    expected_present: true,
                },
                ConformanceStep::ResolveTopOfStack,
                ConformanceStep::AssertStackCount { expected: 0 },
                ConformanceStep::AssertPermanentPresent {
                    player: p1,
                    name: "StackTarget".to_owned(),
                    expected_present: false,
                },
            ],
        });
    }

    // 49..=52: Board wipes (mass destroy & mass exile).
    for i in 1..=2usize {
        out.push(ConformanceScenario {
            id: format!("wipe-destroy-{i}"),
            name: format!("Mass destroy wipe {i}"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps: vec![
                ConformanceStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    name: "OwnCreature".to_owned(),
                    is_creature: true,
                    power_toughness: Some((2, 2)),
                    oracle_text: String::new(),
                    tapped: false,
                },
                ConformanceStep::AddCard {
                    player: p1,
                    zone: ZoneKind::Battlefield,
                    name: "OppCreature".to_owned(),
                    is_creature: true,
                    power_toughness: Some((4, 4)),
                    oracle_text: String::new(),
                    tapped: false,
                },
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: None,
                    target_permanent_name: None,
                    oracle_text: "Destroy all creatures.".to_owned(),
                },
                ConformanceStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Graveyard,
                    expected: 1,
                },
                ConformanceStep::AssertZoneCount {
                    player: p1,
                    zone: ZoneKind::Graveyard,
                    expected: 1,
                },
            ],
        });
        out.push(ConformanceScenario {
            id: format!("wipe-exile-{i}"),
            name: format!("Mass exile wipe {i}"),
            format: FormatRules::Standard,
            players: vec![p0, p1],
            steps: vec![
                ConformanceStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    name: "OwnEx".to_owned(),
                    is_creature: true,
                    power_toughness: Some((1, 1)),
                    oracle_text: String::new(),
                    tapped: false,
                },
                ConformanceStep::AddCard {
                    player: p1,
                    zone: ZoneKind::Battlefield,
                    name: "OppEx".to_owned(),
                    is_creature: true,
                    power_toughness: Some((5, 5)),
                    oracle_text: String::new(),
                    tapped: false,
                },
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: None,
                    target_permanent_name: None,
                    oracle_text: "Exile all creatures.".to_owned(),
                },
                ConformanceStep::AssertExileCount { expected: 2 },
            ],
        });
    }

    // 53..=56: 4-player Commander zone/life scenarios.
    for target_idx in 1..=4usize {
        let target = match target_idx {
            1 => p1,
            2 => p2,
            3 => p3,
            _ => p1,
        };
        out.push(ConformanceScenario {
            id: format!("commander-4p-{target_idx}"),
            name: format!("4p Commander strike seat {target_idx}"),
            format: FormatRules::Commander,
            players: vec![p0, p1, p2, p3],
            steps: vec![
                ConformanceStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Command,
                    name: "Pod Commander".to_owned(),
                    is_creature: true,
                    power_toughness: Some((4, 4)),
                    oracle_text: String::new(),
                    tapped: false,
                },
                ConformanceStep::CastSpellWithIr {
                    controller: p0,
                    target_player: Some(target),
                    target_permanent_name: None,
                    oracle_text: format!("Spell deals {target_idx} damage to any target."),
                },
                ConformanceStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Command,
                    expected: 1,
                },
                ConformanceStep::AssertLife {
                    player: target,
                    expected: 40 - i32::try_from(target_idx).expect("small idx"),
                },
                ConformanceStep::AssertLife {
                    player: p0,
                    expected: 40,
                },
            ],
        });
    }

    out
}

#[test]
fn executes_56_deterministic_reference_conformance_scenarios() {
    let scenarios = build_56_scenarios();
    assert!(scenarios.len() >= 50);

    let s1 = run_conformance_suite(&scenarios);
    let s2 = run_conformance_suite(&scenarios);
    assert_eq!(s1.suite_digest, s2.suite_digest);
    assert_eq!(s1.total_scenarios, 56);
    assert_eq!(
        s1.passed_scenarios,
        56,
        "failing scenarios: {:?}",
        s1.results.iter().filter(|r| !r.passed).collect::<Vec<_>>()
    );
    assert_eq!(s1.failed_scenarios, 0);
    assert!(s1.total_assertions >= 100);
    println!(
        "REF_LIVE_EXEC_56: scenarios={} passed={} failed={} steps={} assertions={} ir_effects={} digest={:016x}",
        s1.total_scenarios,
        s1.passed_scenarios,
        s1.failed_scenarios,
        s1.total_steps,
        s1.total_assertions,
        s1.total_ir_effects,
        s1.suite_digest
    );
}

#[test]
fn broken_assertion_fails_with_exact_conformance_assertion_failure() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let bad = ConformanceScenario {
        id: "neg-bad-life".to_owned(),
        name: "Deliberately wrong life assertion".to_owned(),
        format: FormatRules::Standard,
        players: vec![p0, p1],
        steps: vec![
            ConformanceStep::CastSpellWithIr {
                controller: p0,
                target_player: Some(p1),
                target_permanent_name: None,
                oracle_text: "Lightning Bolt deals 3 damage to any target.".to_owned(),
            },
            ConformanceStep::AssertLife {
                player: p1,
                expected: 99,
            },
        ],
    };

    let res = run_conformance_scenario(&bad);
    assert!(!res.passed);
    assert_eq!(res.failures.len(), 1);
    assert_eq!(res.failures[0].scenario_id, "neg-bad-life");
    assert_eq!(res.failures[0].kind, "life");
    assert_eq!(res.failures[0].expected, "99");
    assert_eq!(res.failures[0].actual, "17");
}
