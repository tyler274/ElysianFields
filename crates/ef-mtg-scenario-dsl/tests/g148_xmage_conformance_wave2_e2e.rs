//! Wave 2 clean-room E2E suite adding 90 live-executed custom-fixture scenarios
//! (expanding the live-executed reference-style suite from 110 -> 200 scenarios).

#![forbid(unsafe_code)]

use ef_mtg_rules::commander::RulesUndercityRoom;
use ef_mtg_rules::{FormatRules, PlayerId, ZoneKind};
use ef_mtg_scenario_dsl::{
    FixtureDayNight, FixtureScenario, FixtureStep, run_fixture_scenario, run_fixture_suite,
};

fn p(id: u32) -> PlayerId {
    PlayerId(id)
}

fn build_90_wave2_scenarios() -> Vec<FixtureScenario> {
    let mut list = Vec::with_capacity(90);

    // 1. 12 CustomTargetDestroy & CustomTargetDamage scenarios.
    for i in 1..=6u32 {
        let dmg = i as i32 * 2;
        list.push(FixtureScenario {
            id: format!("w2-destroy-dmg-{i:02}"),
            name: format!("Custom destroy and damage {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1), p(2), p(3)],
            seed: 100 + u64::from(i),
            steps: vec![
                FixtureStep::CustomCardWithAbility {
                    player: p(1),
                    name: format!("Target Construct {i}"),
                    is_creature: true,
                    power_toughness: Some((i as i32, i as i32 + 1)),
                    ability_text: "Vigilance".to_owned(),
                },
                FixtureStep::CustomTargetDestroy {
                    controller: p(0),
                    target_player: p(1),
                    target_name: format!("Target Construct {i}"),
                },
                FixtureStep::CustomTargetDamage {
                    controller: p(0),
                    target_player: p(1),
                    amount: dmg,
                },
                FixtureStep::AssertPermanentPresent {
                    player: p(1),
                    name: format!("Target Construct {i}"),
                    expected_present: false,
                },
                FixtureStep::AssertZoneCount {
                    player: p(1),
                    zone: ZoneKind::Graveyard,
                    expected: 1,
                },
                FixtureStep::AssertLife {
                    player: p(1),
                    expected: 40 - dmg,
                },
            ],
        });
    }
    for i in 1..=6u32 {
        let target = p(i % 4);
        list.push(FixtureScenario {
            id: format!("w2-multi-dmg-{i:02}"),
            name: format!("Multi-player damage chain {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1), p(2), p(3)],
            seed: 200 + u64::from(i),
            steps: vec![
                FixtureStep::CustomTargetDamage {
                    controller: p(0),
                    target_player: target,
                    amount: 5,
                },
                FixtureStep::CustomTargetDamage {
                    controller: p(0),
                    target_player: target,
                    amount: i as i32,
                },
                FixtureStep::AssertLife {
                    player: target,
                    expected: 35 - i as i32,
                },
            ],
        });
    }

    // 2. 10 CustomCardWithAbility scenarios.
    for i in 1..=10u32 {
        let is_creature = i % 2 == 0;
        list.push(FixtureScenario {
            id: format!("w2-custom-card-{i:02}"),
            name: format!("Custom card with ability {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1)],
            seed: 300 + u64::from(i),
            steps: vec![
                FixtureStep::CustomCardWithAbility {
                    player: p(0),
                    name: format!("Relic {i}"),
                    is_creature,
                    power_toughness: if is_creature { Some((3, 3)) } else { None },
                    ability_text: format!("Activated ability {i}: draw a card."),
                },
                FixtureStep::AssertPermanentPresent {
                    player: p(0),
                    name: format!("Relic {i}"),
                    expected_present: true,
                },
                FixtureStep::AssertZoneCount {
                    player: p(0),
                    zone: ZoneKind::Battlefield,
                    expected: 1,
                },
            ],
        });
    }

    // 3. 10 SetChoiceAmount & DisableManaAutoPayment scenarios.
    for i in 1..=10u32 {
        let disabled = i % 2 == 1;
        list.push(FixtureScenario {
            id: format!("w2-choice-mana-{i:02}"),
            name: format!("Choice amount and manual mana {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1)],
            seed: 400 + u64::from(i),
            steps: vec![
                FixtureStep::SetChoiceAmount {
                    player: p(0),
                    amount: i * 3,
                },
                FixtureStep::DisableManaAutoPayment {
                    player: p(0),
                    disabled,
                },
                FixtureStep::AssertChoiceAmount {
                    player: p(0),
                    expected: Some(i * 3),
                },
                FixtureStep::AssertManaAutoPaymentDisabled {
                    player: p(0),
                    expected: disabled,
                },
            ],
        });
    }

    // 4. 10 SetDieRollResult & seeded RollDie scenarios.
    for i in 1..=5u32 {
        let forced = (i % 6) + 1;
        list.push(FixtureScenario {
            id: format!("w2-die-override-{i:02}"),
            name: format!("Die roll override {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1)],
            seed: 500 + u64::from(i),
            steps: vec![
                FixtureStep::SetDieRollResult {
                    player: p(0),
                    result: forced,
                },
                FixtureStep::RollDie {
                    player: p(0),
                    sides: 6,
                    expected_min: forced,
                    expected_max: forced,
                },
            ],
        });
    }
    for i in 1..=5u32 {
        list.push(FixtureScenario {
            id: format!("w2-die-seeded-{i:02}"),
            name: format!("Die roll seeded d20 {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1)],
            seed: 600 + u64::from(i),
            steps: vec![FixtureStep::RollDie {
                player: p(0),
                sides: 20,
                expected_min: 1,
                expected_max: 20,
            }],
        });
    }

    // 5. 12 RollbackTurns scenarios wired to real RollbackJournal.
    for i in 1..=12u32 {
        list.push(FixtureScenario {
            id: format!("w2-rollback-{i:02}"),
            name: format!("Rollback turns checkpoint {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1)],
            seed: 700 + u64::from(i),
            steps: vec![
                FixtureStep::SetMonarch { player: p(0) },
                FixtureStep::SetDayNight {
                    state: FixtureDayNight::Day,
                },
                FixtureStep::CheckpointTurn,
                FixtureStep::CustomTargetDamage {
                    controller: p(0),
                    target_player: p(1),
                    amount: 7 + i as i32,
                },
                FixtureStep::SetMonarch { player: p(1) },
                FixtureStep::SetDayNight {
                    state: FixtureDayNight::Night,
                },
                FixtureStep::RollbackTurns { count: 1 },
                FixtureStep::AssertLife {
                    player: p(1),
                    expected: 40,
                },
                FixtureStep::AssertMonarch {
                    expected: Some(p(0)),
                },
                FixtureStep::AssertDayNight {
                    expected: FixtureDayNight::Day,
                },
            ],
        });
    }

    // 6. 10 Monarch transfer scenarios.
    for i in 1..=10u32 {
        let initial = p(i % 4);
        let attacker = p((i + 1) % 4);
        list.push(FixtureScenario {
            id: format!("w2-monarch-{i:02}"),
            name: format!("Monarch combat steal {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1), p(2), p(3)],
            seed: 800 + u64::from(i),
            steps: vec![
                FixtureStep::SetMonarch { player: initial },
                FixtureStep::AssertMonarch {
                    expected: Some(initial),
                },
                FixtureStep::CombatTransferMonarch {
                    attacker,
                    damaged: initial,
                },
                FixtureStep::AssertMonarch {
                    expected: Some(attacker),
                },
            ],
        });
    }

    // 7. 8 Day/Night transition scenarios.
    for i in 1..=8u32 {
        let final_state = if i % 2 == 0 {
            FixtureDayNight::Night
        } else {
            FixtureDayNight::Day
        };
        list.push(FixtureScenario {
            id: format!("w2-day-night-{i:02}"),
            name: format!("Day Night transition {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1)],
            seed: 900 + u64::from(i),
            steps: vec![
                FixtureStep::AssertDayNight {
                    expected: FixtureDayNight::Neither,
                },
                FixtureStep::SetDayNight {
                    state: FixtureDayNight::Day,
                },
                FixtureStep::SetDayNight { state: final_state },
                FixtureStep::AssertDayNight {
                    expected: final_state,
                },
            ],
        });
    }

    // 8. 8 Emblem count scenarios.
    for i in 1..=8u32 {
        let mut steps = Vec::new();
        let emblem_n = ((i % 3) + 1) as usize;
        for e in 0..emblem_n {
            steps.push(FixtureStep::AddEmblem {
                controller: p(0),
                source_card: format!("Walker {i}-{e}"),
                effect_summary: "Draw an extra card".to_owned(),
            });
        }
        steps.push(FixtureStep::AssertEmblemCount {
            player: p(0),
            expected: emblem_n,
        });
        steps.push(FixtureStep::AssertEmblemCount {
            player: p(1),
            expected: 0,
        });
        list.push(FixtureScenario {
            id: format!("w2-emblem-{i:02}"),
            name: format!("Emblem registry {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1)],
            seed: 1_000 + u64::from(i),
            steps,
        });
    }

    // 9. 10 Initiative / Dungeon / Attacking / Won scenarios.
    for i in 1..=10u32 {
        let should_win = i % 2 == 0;
        let mut steps = vec![
            FixtureStep::CustomCardWithAbility {
                player: p(0),
                name: format!("Vanguard {i}"),
                is_creature: true,
                power_toughness: Some((4, 4)),
                ability_text: "Haste".to_owned(),
            },
            FixtureStep::DeclareAttacker {
                player: p(0),
                name: format!("Vanguard {i}"),
            },
            FixtureStep::AssertAttacking {
                player: p(0),
                name: format!("Vanguard {i}"),
                expected: true,
            },
            FixtureStep::TakeInitiative { player: p(0) },
            FixtureStep::AdvanceDungeonRoom { player: p(0) },
            FixtureStep::AssertDungeonRoom {
                player: p(0),
                expected: Some(RulesUndercityRoom::Forge),
            },
        ];
        if should_win {
            steps.push(FixtureStep::MarkPlayerWon { player: p(0) });
        }
        steps.push(FixtureStep::AssertWonTheGame {
            player: p(0),
            expected: should_win,
        });
        list.push(FixtureScenario {
            id: format!("w2-init-atk-win-{i:02}"),
            name: format!("Initiative attack win {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1), p(2), p(3)],
            seed: 1_100 + u64::from(i),
            steps,
        });
    }

    list
}

#[test]
fn executes_90_deterministic_wave2_conformance_scenarios() {
    let scenarios = build_90_wave2_scenarios();
    assert_eq!(scenarios.len(), 90);

    let summary_a = run_fixture_suite(&scenarios);
    let summary_b = run_fixture_suite(&scenarios);

    assert_eq!(summary_a.total_scenarios, 90);
    assert_eq!(summary_a.passed_scenarios, 90);
    assert_eq!(summary_a.failed_scenarios, 0);
    assert_eq!(summary_a.total_rollbacks, 12);
    assert_eq!(summary_a.suite_digest, summary_b.suite_digest);
    println!(
        "REF_WAVE2_90: scenarios={} total_combined={} passed={} failed={} steps={} assertions={} rollbacks={} digest={:016x}",
        summary_a.total_scenarios,
        110 + summary_a.total_scenarios,
        summary_a.passed_scenarios,
        summary_a.failed_scenarios,
        summary_a.total_steps,
        summary_a.total_assertions,
        summary_a.total_rollbacks,
        summary_a.suite_digest
    );
}

#[test]
fn negative_fixture_diagnostics_fail_loudly() {
    let bad = FixtureScenario {
        id: "w2-negative-check".to_owned(),
        name: "Deliberately mismatched assertions".to_owned(),
        format: FormatRules::Commander,
        players: vec![p(0), p(1)],
        seed: 7,
        steps: vec![
            FixtureStep::AssertMonarch {
                expected: Some(p(0)),
            },
            FixtureStep::AssertDayNight {
                expected: FixtureDayNight::Night,
            },
            FixtureStep::AssertEmblemCount {
                player: p(0),
                expected: 3,
            },
            FixtureStep::AssertWonTheGame {
                player: p(0),
                expected: true,
            },
            FixtureStep::AssertDungeonRoom {
                player: p(0),
                expected: Some(RulesUndercityRoom::ThroneOfTheDeadThree),
            },
            FixtureStep::RollbackTurns { count: 1 },
        ],
    };

    let res = run_fixture_scenario(&bad);
    assert!(!res.passed);
    assert_eq!(res.failures.len(), 6);
}
