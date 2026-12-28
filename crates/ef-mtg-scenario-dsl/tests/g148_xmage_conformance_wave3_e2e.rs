//! Wave 3 clean-room E2E suite adding 100 live-executed custom-fixture scenarios
//! (expanding the live-executed reference-style suite from 200 -> 300 scenarios).

#![forbid(unsafe_code)]

use ef_mtg_rules::{FormatRules, PlayerId, ZoneKind};
use ef_mtg_scenario_dsl::{FixtureScenario, FixtureStep, run_fixture_scenario, run_fixture_suite};

fn p(id: u32) -> PlayerId {
    PlayerId(id)
}

fn build_100_wave3_scenarios() -> Vec<FixtureScenario> {
    let mut list = Vec::with_capacity(100);

    // 1. 15 CustomTargetBlink scenarios (resets blitzed/attacking flags, stays on battlefield).
    for i in 1..=15u32 {
        list.push(FixtureScenario {
            id: format!("w3-blink-{i:02}"),
            name: format!("Custom target blink {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1), p(2), p(3)],
            seed: 2_000 + u64::from(i),
            steps: vec![
                FixtureStep::CustomCardWithAbility {
                    player: p(0),
                    name: format!("Blink Relic {i}"),
                    is_creature: true,
                    power_toughness: Some((3, 2)),
                    ability_text: "ETB: draw a card.".to_owned(),
                },
                FixtureStep::MarkBlitzed {
                    player: p(0),
                    name: format!("Blink Relic {i}"),
                },
                FixtureStep::DeclareAttacker {
                    player: p(0),
                    name: format!("Blink Relic {i}"),
                },
                FixtureStep::AssertBlitzed {
                    player: p(0),
                    name: format!("Blink Relic {i}"),
                    expected: true,
                },
                FixtureStep::CustomTargetBlink {
                    controller: p(0),
                    target_player: p(0),
                    target_name: format!("Blink Relic {i}"),
                },
                FixtureStep::AssertPermanentPresent {
                    player: p(0),
                    name: format!("Blink Relic {i}"),
                    expected_present: true,
                },
                FixtureStep::AssertBlitzed {
                    player: p(0),
                    name: format!("Blink Relic {i}"),
                    expected: false,
                },
                FixtureStep::AssertAttacking {
                    player: p(0),
                    name: format!("Blink Relic {i}"),
                    expected: false,
                },
            ],
        });
    }

    // 2. 15 InitLibrary & AssertLibrary scenarios (exact top-to-bottom order).
    for i in 1..=15u32 {
        let cards = vec![
            format!("Top Card {i}"),
            format!("Mid Card {i}"),
            format!("Bottom Card {i}"),
        ];
        list.push(FixtureScenario {
            id: format!("w3-library-{i:02}"),
            name: format!("Init and assert library order {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1)],
            seed: 2_100 + u64::from(i),
            steps: vec![
                FixtureStep::InitLibrary {
                    player: p(0),
                    cards_top_to_bottom: cards.clone(),
                },
                FixtureStep::AssertLibrary {
                    player: p(0),
                    expected_top_to_bottom: cards,
                },
                FixtureStep::AssertZoneCount {
                    player: p(0),
                    zone: ZoneKind::Library,
                    expected: 3,
                },
            ],
        });
    }

    // 3. 12 AssertBlitzed scenarios (marked vs unmarked permanence).
    for i in 1..=12u32 {
        let should_blitz = i % 2 == 0;
        let mut steps = vec![FixtureStep::CustomCardWithAbility {
            player: p(0),
            name: format!("Blitz Runner {i}"),
            is_creature: true,
            power_toughness: Some((4, 3)),
            ability_text: "Blitz".to_owned(),
        }];
        if should_blitz {
            steps.push(FixtureStep::MarkBlitzed {
                player: p(0),
                name: format!("Blitz Runner {i}"),
            });
        }
        steps.push(FixtureStep::AssertBlitzed {
            player: p(0),
            name: format!("Blitz Runner {i}"),
            expected: should_blitz,
        });
        list.push(FixtureScenario {
            id: format!("w3-blitz-{i:02}"),
            name: format!("Blitz marker check {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1)],
            seed: 2_200 + u64::from(i),
            steps,
        });
    }

    // 4. 15 Battle / Siege defense & protector scenarios.
    for i in 1..=15u32 {
        let start_def = 4 + (i % 5);
        let dmg = i % (start_def + 2);
        let expected_def = start_def.saturating_sub(dmg);
        let protector = p((i % 3) + 1);
        list.push(FixtureScenario {
            id: format!("w3-battle-{i:02}"),
            name: format!("Battle Siege defense {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1), p(2), p(3)],
            seed: 2_300 + u64::from(i),
            steps: vec![
                FixtureStep::AddBattle {
                    controller: p(0),
                    protector,
                    name: format!("Siege {i}"),
                    defense: start_def,
                },
                FixtureStep::DamageBattle {
                    controller: p(0),
                    name: format!("Siege {i}"),
                    amount: dmg,
                },
                FixtureStep::AssertBattle {
                    controller: p(0),
                    name: format!("Siege {i}"),
                    expected_defense: Some(expected_def),
                    expected_protector: Some(protector),
                },
            ],
        });
    }

    // 5. 13 Exiled-card counter scenarios (CR 702.126 time/suspend/stash counters).
    for i in 1..=13u32 {
        let first = (i % 4) + 1;
        let second = 2u32;
        list.push(FixtureScenario {
            id: format!("w3-exile-counter-{i:02}"),
            name: format!("Exiled card counter {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1)],
            seed: 2_400 + u64::from(i),
            steps: vec![
                FixtureStep::AddCounterOnExiledCard {
                    player: p(0),
                    card_name: format!("Suspended Relic {i}"),
                    counter_label: "time".to_owned(),
                    amount: first,
                },
                FixtureStep::AddCounterOnExiledCard {
                    player: p(0),
                    card_name: format!("Suspended Relic {i}"),
                    counter_label: "time".to_owned(),
                    amount: second,
                },
                FixtureStep::AssertCounterOnExiledCardCount {
                    player: p(0),
                    card_name: format!("Suspended Relic {i}"),
                    counter_label: "time".to_owned(),
                    expected: first + second,
                },
            ],
        });
    }

    // 6. 10 RollbackAfterActionsStart / End scenarios restoring life, plane, and exile counters.
    for i in 1..=10u32 {
        list.push(FixtureScenario {
            id: format!("w3-rollback-bracket-{i:02}"),
            name: format!("Rollback after actions bracket {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1)],
            seed: 2_500 + u64::from(i),
            steps: vec![
                FixtureStep::AddPlane {
                    controller: p(0),
                    name: format!("Origin Plane {i}"),
                },
                FixtureStep::RollbackAfterActionsStart,
                FixtureStep::CustomTargetDamage {
                    controller: p(0),
                    target_player: p(1),
                    amount: 12,
                },
                FixtureStep::AddPlane {
                    controller: p(1),
                    name: format!("Temporary Plane {i}"),
                },
                FixtureStep::AddCounterOnExiledCard {
                    player: p(0),
                    card_name: format!("Temp Card {i}"),
                    counter_label: "void".to_owned(),
                    amount: 3,
                },
                FixtureStep::RollbackAfterActionsEnd,
                FixtureStep::AssertLife {
                    player: p(1),
                    expected: 40,
                },
                FixtureStep::AssertActivePlane {
                    expected: Some(format!("Origin Plane {i}")),
                },
                FixtureStep::AssertCounterOnExiledCardCount {
                    player: p(0),
                    card_name: format!("Temp Card {i}"),
                    counter_label: "void".to_owned(),
                    expected: 0,
                },
            ],
        });
    }

    // 7. 10 AddPlane scenarios.
    for i in 1..=10u32 {
        list.push(FixtureScenario {
            id: format!("w3-plane-{i:02}"),
            name: format!("Planechase plane switch {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1), p(2), p(3)],
            seed: 2_600 + u64::from(i),
            steps: vec![
                FixtureStep::AssertActivePlane { expected: None },
                FixtureStep::AddPlane {
                    controller: p(0),
                    name: format!("Astral Plane {i}"),
                },
                FixtureStep::AssertActivePlane {
                    expected: Some(format!("Astral Plane {i}")),
                },
            ],
        });
    }

    // 8. 10 PlayerChooseOnActivate & PlayerChooseOnResolve scenarios.
    for i in 1..=10u32 {
        let act_choice = format!("mode_activate_{i}");
        let res_choice = format!("mode_resolve_{i}");
        list.push(FixtureScenario {
            id: format!("w3-choices-{i:02}"),
            name: format!("Activate and resolve choices {i}"),
            format: FormatRules::Commander,
            players: vec![p(0), p(1)],
            seed: 2_700 + u64::from(i),
            steps: vec![
                FixtureStep::PlayerChooseOnActivate {
                    player: p(0),
                    choice: act_choice.clone(),
                },
                FixtureStep::PlayerChooseOnResolve {
                    player: p(0),
                    choice: res_choice.clone(),
                },
                FixtureStep::AssertRecordedChoice {
                    player: p(0),
                    on_resolve: false,
                    expected: Some(act_choice),
                },
                FixtureStep::AssertRecordedChoice {
                    player: p(0),
                    on_resolve: true,
                    expected: Some(res_choice),
                },
            ],
        });
    }

    list
}

#[test]
fn executes_100_deterministic_wave3_conformance_scenarios() {
    let scenarios = build_100_wave3_scenarios();
    assert_eq!(scenarios.len(), 100);

    let summary_a = run_fixture_suite(&scenarios);
    let summary_b = run_fixture_suite(&scenarios);

    assert_eq!(summary_a.total_scenarios, 100);
    assert_eq!(summary_a.passed_scenarios, 100);
    assert_eq!(summary_a.failed_scenarios, 0);
    assert_eq!(summary_a.total_rollbacks, 10);
    assert_eq!(summary_a.suite_digest, summary_b.suite_digest);
    println!(
        "REF_WAVE3_100: scenarios={} total_combined={} passed={} failed={} steps={} assertions={} rollbacks={} digest={:016x}",
        summary_a.total_scenarios,
        200 + summary_a.total_scenarios,
        summary_a.passed_scenarios,
        summary_a.failed_scenarios,
        summary_a.total_steps,
        summary_a.total_assertions,
        summary_a.total_rollbacks,
        summary_a.suite_digest
    );
}

#[test]
fn wave3_negative_diagnostics_fail_loudly() {
    let bad = FixtureScenario {
        id: "w3-negative-check".to_owned(),
        name: "Deliberately mismatched wave3 assertions".to_owned(),
        format: FormatRules::Commander,
        players: vec![p(0), p(1)],
        seed: 9,
        steps: vec![
            FixtureStep::AssertLibrary {
                player: p(0),
                expected_top_to_bottom: vec!["Missing".to_owned()],
            },
            FixtureStep::AssertBlitzed {
                player: p(0),
                name: "Ghost".to_owned(),
                expected: true,
            },
            FixtureStep::AssertBattle {
                controller: p(0),
                name: "Ghost Siege".to_owned(),
                expected_defense: Some(5),
                expected_protector: Some(p(1)),
            },
            FixtureStep::AssertCounterOnExiledCardCount {
                player: p(0),
                card_name: "Ghost Card".to_owned(),
                counter_label: "time".to_owned(),
                expected: 2,
            },
            FixtureStep::RollbackAfterActionsEnd,
            FixtureStep::AssertActivePlane {
                expected: Some("Wrong Plane".to_owned()),
            },
            FixtureStep::AssertRecordedChoice {
                player: p(0),
                on_resolve: false,
                expected: Some("missing".to_owned()),
            },
        ],
    };

    let res = run_fixture_scenario(&bad);
    assert!(!res.passed);
    assert_eq!(res.failures.len(), 7);
}
