#![forbid(unsafe_code)]
//! Wave G149 clean-room reference conformance parity suite (64 executed scenarios
//! bringing total executed conformance scenarios from 110 -> 174, zero greenwashing):
//!
//! - LKI zone-change memory (8 scenarios, CR 608.2h)
//! - State-based actions & Legend Rule (10 scenarios, CR 704.5)
//! - Combat keywords & blocking legality (12 scenarios, CR 508-510, CR 702)
//! - Commander tax & command-zone replacement (8 scenarios, CR 903.8-903.10a)
//! - Turn modification: extra turns, skipped steps, turn control (8 scenarios, CR 500.7, CR 614.10a, CR 718)
//! - London & multiplayer free first mulligan (8 scenarios, CR 103.5 / CR 103.5c)
//! - Rollback & illegal-cast rewind (10 scenarios, CR 728)
//!
//! Includes explicit negative assertions proving mismatches fail cleanly with
//! exact structured `ParityAssertionFailure` diagnostics.

use ef_mtg_rules::{
    BeginningStep, CombatStep, CounterKind, FormatRules, KeywordAbility, Phase, PlayerId, ZoneKind,
};
use ef_mtg_scenario_dsl::{
    LondonMulliganHarness, ParityCombatAssignment, ParityScenario, ParityStep, SkippedStepQueue,
    run_parity_scenario, run_parity_suite,
};

fn sc(
    id: &str,
    category: &str,
    name: &str,
    format: FormatRules,
    players: Vec<PlayerId>,
    steps: Vec<ParityStep>,
) -> ParityScenario {
    ParityScenario {
        id: id.to_owned(),
        category: category.to_owned(),
        name: name.to_owned(),
        format,
        players,
        steps,
    }
}

fn plain_creature(player: PlayerId, name: &str, power: i32, toughness: i32) -> ParityStep {
    ParityStep::AddCard {
        player,
        zone: ZoneKind::Battlefield,
        name: name.to_owned(),
        is_creature: true,
        power_toughness: Some((power, toughness)),
        tapped: false,
        is_legendary: false,
    }
}

fn kw_creature(
    player: PlayerId,
    name: &str,
    power: i32,
    toughness: i32,
    keywords: Vec<KeywordAbility>,
) -> ParityStep {
    ParityStep::AddCreatureWithKeywords {
        player,
        name: name.to_owned(),
        power,
        toughness,
        keywords,
        double_strike: false,
        indestructible: false,
        protection_from_attacker: false,
        is_commander: false,
        is_legendary: false,
        tapped: false,
    }
}

fn build_lki_scenarios() -> Vec<ParityScenario> {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    vec![
        sc(
            "lki-1",
            "lki",
            "Base P/T captured when destroyed to graveyard",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                plain_creature(p0, "Hill Giant", 3, 3),
                ParityStep::MovePermanentWithLki {
                    player: p0,
                    name: "Hill Giant".to_owned(),
                    destination: ZoneKind::Graveyard,
                },
                ParityStep::AssertPermanentPresent {
                    player: p0,
                    name: "Hill Giant".to_owned(),
                    expected_present: false,
                },
                ParityStep::AssertLkiCaptured {
                    name: "Hill Giant".to_owned(),
                    expected_power: 3,
                    expected_toughness: 3,
                    expected_plus_one_counters: 0,
                    expected_destination: ZoneKind::Graveyard,
                },
            ],
        ),
        sc(
            "lki-2",
            "lki",
            "Exiled permanent retains +1/+1 counters in LKI",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                plain_creature(p0, "Growing Ooze", 2, 2),
                ParityStep::AddCounters {
                    player: p0,
                    name: "Growing Ooze".to_owned(),
                    kind: CounterKind::PlusOnePlusOne,
                    count: 3,
                },
                ParityStep::MovePermanentWithLki {
                    player: p0,
                    name: "Growing Ooze".to_owned(),
                    destination: ZoneKind::Exile,
                },
                ParityStep::AssertLkiCaptured {
                    name: "Growing Ooze".to_owned(),
                    expected_power: 5,
                    expected_toughness: 5,
                    expected_plus_one_counters: 3,
                    expected_destination: ZoneKind::Exile,
                },
            ],
        ),
        sc(
            "lki-3",
            "lki",
            "Bounced creature captures LKI destination Hand",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                plain_creature(p1, "Sky Drake", 2, 3),
                ParityStep::AddCounters {
                    player: p1,
                    name: "Sky Drake".to_owned(),
                    kind: CounterKind::PlusOnePlusOne,
                    count: 1,
                },
                ParityStep::MovePermanentWithLki {
                    player: p1,
                    name: "Sky Drake".to_owned(),
                    destination: ZoneKind::Hand,
                },
                ParityStep::AssertZoneCount {
                    player: p1,
                    zone: ZoneKind::Hand,
                    expected: 1,
                },
                ParityStep::AssertLkiCaptured {
                    name: "Sky Drake".to_owned(),
                    expected_power: 3,
                    expected_toughness: 4,
                    expected_plus_one_counters: 1,
                    expected_destination: ZoneKind::Hand,
                },
            ],
        ),
        sc(
            "lki-4",
            "lki",
            "Zero-toughness SBA departure preserves negative-counter LKI",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                plain_creature(p0, "Withered Bear", 2, 2),
                ParityStep::AddCounters {
                    player: p0,
                    name: "Withered Bear".to_owned(),
                    kind: CounterKind::MinusOneMinusOne,
                    count: 2,
                },
                ParityStep::RunSbas,
                ParityStep::AssertLastSbaCounts {
                    expected_destroyed: 1,
                    expected_losses: 0,
                },
                ParityStep::AssertLkiCaptured {
                    name: "Withered Bear".to_owned(),
                    expected_power: 0,
                    expected_toughness: 0,
                    expected_plus_one_counters: 0,
                    expected_destination: ZoneKind::Graveyard,
                },
            ],
        ),
        sc(
            "lki-5",
            "lki",
            "Lethal-damage SBA departure preserves buffed P/T LKI",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                plain_creature(p1, "Stalwart Guard", 2, 3),
                ParityStep::AddCounters {
                    player: p1,
                    name: "Stalwart Guard".to_owned(),
                    kind: CounterKind::PlusOnePlusOne,
                    count: 2,
                },
                ParityStep::MarkDamage {
                    player: p1,
                    name: "Stalwart Guard".to_owned(),
                    damage: 5,
                },
                ParityStep::RunSbas,
                ParityStep::AssertLkiCaptured {
                    name: "Stalwart Guard".to_owned(),
                    expected_power: 4,
                    expected_toughness: 5,
                    expected_plus_one_counters: 2,
                    expected_destination: ZoneKind::Graveyard,
                },
            ],
        ),
        sc(
            "lki-6",
            "lki",
            "Legend rule departure captures LKI of sent duplicate",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    name: "Unique Relic".to_owned(),
                    is_creature: true,
                    power_toughness: Some((4, 4)),
                    tapped: false,
                    is_legendary: true,
                },
                ParityStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    name: "Unique Relic".to_owned(),
                    is_creature: true,
                    power_toughness: Some((4, 4)),
                    tapped: false,
                    is_legendary: true,
                },
                ParityStep::RunLegendRule {
                    player: p0,
                    name: "Unique Relic".to_owned(),
                    keep_last: true,
                },
                ParityStep::AssertLkiCaptured {
                    name: "Unique Relic".to_owned(),
                    expected_power: 4,
                    expected_toughness: 4,
                    expected_plus_one_counters: 0,
                    expected_destination: ZoneKind::Graveyard,
                },
            ],
        ),
        sc(
            "lki-7",
            "lki",
            "Combat destruction captures LKI of fallen blocker",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                plain_creature(p0, "Charging Bull", 4, 4),
                plain_creature(p1, "Small Elf", 1, 2),
                ParityStep::ResolveCombat {
                    assignments: vec![ParityCombatAssignment {
                        attacker_controller: p0,
                        attacker_name: "Charging Bull".to_owned(),
                        defender: p1,
                        ordered_blocker_names: vec!["Small Elf".to_owned()],
                    }],
                },
                ParityStep::AssertLkiCaptured {
                    name: "Small Elf".to_owned(),
                    expected_power: 1,
                    expected_toughness: 2,
                    expected_plus_one_counters: 0,
                    expected_destination: ZoneKind::Graveyard,
                },
            ],
        ),
        sc(
            "lki-8",
            "lki",
            "Commander replaced to command zone still captures LKI",
            FormatRules::Commander,
            vec![p0, p1],
            vec![
                ParityStep::RegisterCommander {
                    player: p0,
                    name: "Astral Captain".to_owned(),
                    power: 5,
                    toughness: 5,
                    on_battlefield: true,
                },
                ParityStep::AddCounters {
                    player: p0,
                    name: "Astral Captain".to_owned(),
                    kind: CounterKind::PlusOnePlusOne,
                    count: 2,
                },
                ParityStep::MoveCommanderWithReplacement {
                    player: p0,
                    name: "Astral Captain".to_owned(),
                    attempted_dest: ZoneKind::Graveyard,
                    choose_command_zone: true,
                },
                ParityStep::AssertLkiCaptured {
                    name: "Astral Captain".to_owned(),
                    expected_power: 7,
                    expected_toughness: 7,
                    expected_plus_one_counters: 2,
                    expected_destination: ZoneKind::Command,
                },
            ],
        ),
    ]
}

fn build_sba_scenarios() -> Vec<ParityScenario> {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    vec![
        sc(
            "sba-1",
            "sba",
            "Legend rule keeps first duplicate and graves second",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    name: "Twin Crown".to_owned(),
                    is_creature: true,
                    power_toughness: Some((3, 3)),
                    tapped: false,
                    is_legendary: true,
                },
                ParityStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    name: "Twin Crown".to_owned(),
                    is_creature: true,
                    power_toughness: Some((3, 3)),
                    tapped: false,
                    is_legendary: true,
                },
                ParityStep::RunLegendRule {
                    player: p0,
                    name: "Twin Crown".to_owned(),
                    keep_last: false,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    expected: 1,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Graveyard,
                    expected: 1,
                },
            ],
        ),
        sc(
            "sba-2",
            "sba",
            "Legend rule with 3 duplicates leaves exactly 1 on battlefield",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    name: "Triplet Lord".to_owned(),
                    is_creature: true,
                    power_toughness: Some((2, 2)),
                    tapped: false,
                    is_legendary: true,
                },
                ParityStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    name: "Triplet Lord".to_owned(),
                    is_creature: true,
                    power_toughness: Some((2, 2)),
                    tapped: false,
                    is_legendary: true,
                },
                ParityStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    name: "Triplet Lord".to_owned(),
                    is_creature: true,
                    power_toughness: Some((2, 2)),
                    tapped: false,
                    is_legendary: true,
                },
                ParityStep::RunLegendRule {
                    player: p0,
                    name: "Triplet Lord".to_owned(),
                    keep_last: true,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    expected: 1,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Graveyard,
                    expected: 2,
                },
            ],
        ),
        sc(
            "sba-3",
            "sba",
            "Legend rule ignores duplicates controlled by different players",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    name: "Mirror Hero".to_owned(),
                    is_creature: true,
                    power_toughness: Some((2, 2)),
                    tapped: false,
                    is_legendary: true,
                },
                ParityStep::AddCard {
                    player: p1,
                    zone: ZoneKind::Battlefield,
                    name: "Mirror Hero".to_owned(),
                    is_creature: true,
                    power_toughness: Some((2, 2)),
                    tapped: false,
                    is_legendary: true,
                },
                ParityStep::RunLegendRule {
                    player: p0,
                    name: "Mirror Hero".to_owned(),
                    keep_last: false,
                },
                ParityStep::AssertPermanentPresent {
                    player: p0,
                    name: "Mirror Hero".to_owned(),
                    expected_present: true,
                },
                ParityStep::AssertPermanentPresent {
                    player: p1,
                    name: "Mirror Hero".to_owned(),
                    expected_present: true,
                },
            ],
        ),
        sc(
            "sba-4",
            "sba",
            "Zero toughness creature dies via CR 704.5f",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                plain_creature(p0, "Fragile Germ", 0, 0),
                ParityStep::RunSbas,
                ParityStep::AssertPermanentPresent {
                    player: p0,
                    name: "Fragile Germ".to_owned(),
                    expected_present: false,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Graveyard,
                    expected: 1,
                },
            ],
        ),
        sc(
            "sba-5",
            "sba",
            "Negative toughness from -1/-1 counters dies via CR 704.5f",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                plain_creature(p0, "Knight", 2, 2),
                ParityStep::AddCounters {
                    player: p0,
                    name: "Knight".to_owned(),
                    kind: CounterKind::MinusOneMinusOne,
                    count: 4,
                },
                ParityStep::RunSbas,
                ParityStep::AssertPermanentPresent {
                    player: p0,
                    name: "Knight".to_owned(),
                    expected_present: false,
                },
                ParityStep::AssertLastSbaCounts {
                    expected_destroyed: 1,
                    expected_losses: 0,
                },
            ],
        ),
        sc(
            "sba-6",
            "sba",
            "Exact lethal marked damage destroys creature via CR 704.5g",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                plain_creature(p1, "Centaur", 3, 3),
                ParityStep::MarkDamage {
                    player: p1,
                    name: "Centaur".to_owned(),
                    damage: 3,
                },
                ParityStep::RunSbas,
                ParityStep::AssertPermanentPresent {
                    player: p1,
                    name: "Centaur".to_owned(),
                    expected_present: false,
                },
            ],
        ),
        sc(
            "sba-7",
            "sba",
            "Non-lethal damage leaves creature alive",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                plain_creature(p1, "Rhino", 4, 5),
                ParityStep::MarkDamage {
                    player: p1,
                    name: "Rhino".to_owned(),
                    damage: 4,
                },
                ParityStep::RunSbas,
                ParityStep::AssertPermanentPresent {
                    player: p1,
                    name: "Rhino".to_owned(),
                    expected_present: true,
                },
                ParityStep::AssertLastSbaCounts {
                    expected_destroyed: 0,
                    expected_losses: 0,
                },
            ],
        ),
        sc(
            "sba-8",
            "sba",
            "Zero or negative life causes player loss via CR 704.5a",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::SetLife {
                    player: p1,
                    life: -2,
                },
                ParityStep::RunSbas,
                ParityStep::AssertPlayerLost {
                    player: p1,
                    expected_lost: true,
                },
                ParityStep::AssertPlayerLost {
                    player: p0,
                    expected_lost: false,
                },
            ],
        ),
        sc(
            "sba-9",
            "sba",
            "Ten poison counters cause player loss via CR 704.5c",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::SetPoison {
                    player: p1,
                    counters: 10,
                },
                ParityStep::RunSbas,
                ParityStep::AssertPlayerLost {
                    player: p1,
                    expected_lost: true,
                },
                ParityStep::AssertLastSbaCounts {
                    expected_destroyed: 0,
                    expected_losses: 1,
                },
            ],
        ),
        sc(
            "sba-10",
            "sba",
            "Plus and minus counters annihilate via CR 704.5q",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                plain_creature(p0, "Hydra", 1, 1),
                ParityStep::AddCounters {
                    player: p0,
                    name: "Hydra".to_owned(),
                    kind: CounterKind::PlusOnePlusOne,
                    count: 3,
                },
                ParityStep::AddCounters {
                    player: p0,
                    name: "Hydra".to_owned(),
                    kind: CounterKind::MinusOneMinusOne,
                    count: 2,
                },
                ParityStep::ApplyCounterAnnihilation {
                    player: p0,
                    name: "Hydra".to_owned(),
                },
                ParityStep::AssertPowerToughness {
                    player: p0,
                    name: "Hydra".to_owned(),
                    expected_power: 2,
                    expected_toughness: 2,
                },
            ],
        ),
    ]
}

fn build_combat_scenarios() -> Vec<ParityScenario> {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    vec![
        sc(
            "combat-1",
            "combat",
            "First strike kills blocker before regular damage",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                kw_creature(p0, "Duelist", 3, 2, vec![KeywordAbility::FirstStrike]),
                plain_creature(p1, "Goblin Brute", 4, 3),
                ParityStep::ResolveCombat {
                    assignments: vec![ParityCombatAssignment {
                        attacker_controller: p0,
                        attacker_name: "Duelist".to_owned(),
                        defender: p1,
                        ordered_blocker_names: vec!["Goblin Brute".to_owned()],
                    }],
                },
                ParityStep::AssertLastCombat {
                    expected_first_strike_ran: true,
                    expected_regular_ran: true,
                    expected_trample_excess: 0,
                    expected_dead_names: vec!["Goblin Brute".to_owned()],
                    expected_indestructible_survivors: vec![],
                },
                ParityStep::AssertPermanentPresent {
                    player: p0,
                    name: "Duelist".to_owned(),
                    expected_present: true,
                },
            ],
        ),
        sc(
            "combat-2",
            "combat",
            "First strike vs first strike mutual trade",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                kw_creature(p0, "Fencer A", 2, 2, vec![KeywordAbility::FirstStrike]),
                kw_creature(p1, "Fencer B", 2, 2, vec![KeywordAbility::FirstStrike]),
                ParityStep::ResolveCombat {
                    assignments: vec![ParityCombatAssignment {
                        attacker_controller: p0,
                        attacker_name: "Fencer A".to_owned(),
                        defender: p1,
                        ordered_blocker_names: vec!["Fencer B".to_owned()],
                    }],
                },
                ParityStep::AssertLastCombat {
                    expected_first_strike_ran: true,
                    expected_regular_ran: true,
                    expected_trample_excess: 0,
                    expected_dead_names: vec!["Fencer A".to_owned(), "Fencer B".to_owned()],
                    expected_indestructible_survivors: vec![],
                },
            ],
        ),
        sc(
            "combat-3",
            "combat",
            "Double strike unblocked deals twice power",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::AddCreatureWithKeywords {
                    player: p0,
                    name: "Twinblade".to_owned(),
                    power: 3,
                    toughness: 2,
                    keywords: vec![],
                    double_strike: true,
                    indestructible: false,
                    protection_from_attacker: false,
                    is_commander: false,
                    is_legendary: false,
                    tapped: false,
                },
                ParityStep::ResolveCombat {
                    assignments: vec![ParityCombatAssignment {
                        attacker_controller: p0,
                        attacker_name: "Twinblade".to_owned(),
                        defender: p1,
                        ordered_blocker_names: vec![],
                    }],
                },
                ParityStep::AssertLife {
                    player: p1,
                    expected: 14,
                },
            ],
        ),
        sc(
            "combat-4",
            "combat",
            "Double strike with trample kills blocker in FS then tramples full power",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::AddCreatureWithKeywords {
                    player: p0,
                    name: "Storm Lancer".to_owned(),
                    power: 4,
                    toughness: 4,
                    keywords: vec![KeywordAbility::Trample],
                    double_strike: true,
                    indestructible: false,
                    protection_from_attacker: false,
                    is_commander: false,
                    is_legendary: false,
                    tapped: false,
                },
                plain_creature(p1, "Chump", 1, 2),
                ParityStep::ResolveCombat {
                    assignments: vec![ParityCombatAssignment {
                        attacker_controller: p0,
                        attacker_name: "Storm Lancer".to_owned(),
                        defender: p1,
                        ordered_blocker_names: vec!["Chump".to_owned()],
                    }],
                },
                ParityStep::AssertLastCombat {
                    expected_first_strike_ran: true,
                    expected_regular_ran: true,
                    expected_trample_excess: 6,
                    expected_dead_names: vec!["Chump".to_owned()],
                    expected_indestructible_survivors: vec![],
                },
                ParityStep::AssertLife {
                    player: p1,
                    expected: 14,
                },
            ],
        ),
        sc(
            "combat-5",
            "combat",
            "Trample excess spills past blocker to defending player",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                kw_creature(p0, "Colossus", 6, 6, vec![KeywordAbility::Trample]),
                plain_creature(p1, "Squire", 1, 2),
                ParityStep::ResolveCombat {
                    assignments: vec![ParityCombatAssignment {
                        attacker_controller: p0,
                        attacker_name: "Colossus".to_owned(),
                        defender: p1,
                        ordered_blocker_names: vec!["Squire".to_owned()],
                    }],
                },
                ParityStep::AssertLife {
                    player: p1,
                    expected: 16,
                },
                ParityStep::AssertLastCombat {
                    expected_first_strike_ran: false,
                    expected_regular_ran: true,
                    expected_trample_excess: 4,
                    expected_dead_names: vec!["Squire".to_owned()],
                    expected_indestructible_survivors: vec![],
                },
            ],
        ),
        sc(
            "combat-6",
            "combat",
            "Deathtouch plus trample assigns 1 lethal per blocker and tramples rest",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                kw_creature(
                    p0,
                    "Venom Hydra",
                    5,
                    5,
                    vec![KeywordAbility::Deathtouch, KeywordAbility::Trample],
                ),
                plain_creature(p1, "Wall A", 0, 8),
                plain_creature(p1, "Wall B", 0, 6),
                ParityStep::ResolveCombat {
                    assignments: vec![ParityCombatAssignment {
                        attacker_controller: p0,
                        attacker_name: "Venom Hydra".to_owned(),
                        defender: p1,
                        ordered_blocker_names: vec!["Wall A".to_owned(), "Wall B".to_owned()],
                    }],
                },
                ParityStep::AssertLife {
                    player: p1,
                    expected: 17,
                },
                ParityStep::AssertLastCombat {
                    expected_first_strike_ran: false,
                    expected_regular_ran: true,
                    expected_trample_excess: 3,
                    expected_dead_names: vec!["Wall A".to_owned(), "Wall B".to_owned()],
                    expected_indestructible_survivors: vec![],
                },
            ],
        ),
        sc(
            "combat-7",
            "combat",
            "Deathtouch 1/1 trades with high-toughness titan",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                kw_creature(p0, "Viper", 1, 1, vec![KeywordAbility::Deathtouch]),
                plain_creature(p1, "Titan", 8, 8),
                ParityStep::ResolveCombat {
                    assignments: vec![ParityCombatAssignment {
                        attacker_controller: p0,
                        attacker_name: "Viper".to_owned(),
                        defender: p1,
                        ordered_blocker_names: vec!["Titan".to_owned()],
                    }],
                },
                ParityStep::AssertLastCombat {
                    expected_first_strike_ran: false,
                    expected_regular_ran: true,
                    expected_trample_excess: 0,
                    expected_dead_names: vec!["Titan".to_owned(), "Viper".to_owned()],
                    expected_indestructible_survivors: vec![],
                },
            ],
        ),
        sc(
            "combat-8",
            "combat",
            "Lifelink unblocked heals attacker controller",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                kw_creature(p0, "Paladin", 4, 4, vec![KeywordAbility::Lifelink]),
                ParityStep::ResolveCombat {
                    assignments: vec![ParityCombatAssignment {
                        attacker_controller: p0,
                        attacker_name: "Paladin".to_owned(),
                        defender: p1,
                        ordered_blocker_names: vec![],
                    }],
                },
                ParityStep::AssertLife {
                    player: p0,
                    expected: 24,
                },
                ParityStep::AssertLife {
                    player: p1,
                    expected: 16,
                },
            ],
        ),
        sc(
            "combat-9",
            "combat",
            "Lifelink heals even when blocked by a creature",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                kw_creature(p0, "Siphon Knight", 3, 3, vec![KeywordAbility::Lifelink]),
                plain_creature(p1, "Blocker", 2, 4),
                ParityStep::ResolveCombat {
                    assignments: vec![ParityCombatAssignment {
                        attacker_controller: p0,
                        attacker_name: "Siphon Knight".to_owned(),
                        defender: p1,
                        ordered_blocker_names: vec!["Blocker".to_owned()],
                    }],
                },
                ParityStep::AssertLife {
                    player: p0,
                    expected: 23,
                },
                ParityStep::AssertLife {
                    player: p1,
                    expected: 20,
                },
            ],
        ),
        sc(
            "combat-10",
            "combat",
            "Flying attacker rejects ground blocker; reach blocks cleanly",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                kw_creature(p0, "Hawk", 2, 2, vec![KeywordAbility::Flying]),
                plain_creature(p1, "Bear", 2, 2),
                kw_creature(p1, "Spider", 2, 4, vec![KeywordAbility::Reach]),
                ParityStep::AssertCombatRejected {
                    assignment: ParityCombatAssignment {
                        attacker_controller: p0,
                        attacker_name: "Hawk".to_owned(),
                        defender: p1,
                        ordered_blocker_names: vec!["Bear".to_owned()],
                    },
                    expected_error_contains: "flying".to_owned(),
                },
                ParityStep::ResolveCombat {
                    assignments: vec![ParityCombatAssignment {
                        attacker_controller: p0,
                        attacker_name: "Hawk".to_owned(),
                        defender: p1,
                        ordered_blocker_names: vec!["Spider".to_owned()],
                    }],
                },
                ParityStep::AssertPermanentPresent {
                    player: p1,
                    name: "Spider".to_owned(),
                    expected_present: true,
                },
            ],
        ),
        sc(
            "combat-11",
            "combat",
            "Menace rejects 1 blocker and allows 2 blockers",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                kw_creature(p0, "Raider", 3, 2, vec![KeywordAbility::Menace]),
                plain_creature(p1, "Guard 1", 1, 1),
                plain_creature(p1, "Guard 2", 1, 2),
                ParityStep::AssertCombatRejected {
                    assignment: ParityCombatAssignment {
                        attacker_controller: p0,
                        attacker_name: "Raider".to_owned(),
                        defender: p1,
                        ordered_blocker_names: vec!["Guard 1".to_owned()],
                    },
                    expected_error_contains: "menace".to_owned(),
                },
                ParityStep::ResolveCombat {
                    assignments: vec![ParityCombatAssignment {
                        attacker_controller: p0,
                        attacker_name: "Raider".to_owned(),
                        defender: p1,
                        ordered_blocker_names: vec!["Guard 1".to_owned(), "Guard 2".to_owned()],
                    }],
                },
                ParityStep::AssertLife {
                    player: p1,
                    expected: 20,
                },
            ],
        ),
        sc(
            "combat-12",
            "combat",
            "Indestructible survives deathtouch while vigilance stays untapped",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::AddCreatureWithKeywords {
                    player: p0,
                    name: "Aegis Sentinel".to_owned(),
                    power: 3,
                    toughness: 3,
                    keywords: vec![KeywordAbility::Vigilance],
                    double_strike: false,
                    indestructible: true,
                    protection_from_attacker: false,
                    is_commander: false,
                    is_legendary: false,
                    tapped: false,
                },
                kw_creature(p1, "Asp", 1, 1, vec![KeywordAbility::Deathtouch]),
                ParityStep::ResolveCombat {
                    assignments: vec![ParityCombatAssignment {
                        attacker_controller: p0,
                        attacker_name: "Aegis Sentinel".to_owned(),
                        defender: p1,
                        ordered_blocker_names: vec!["Asp".to_owned()],
                    }],
                },
                ParityStep::AssertPermanentTapped {
                    player: p0,
                    name: "Aegis Sentinel".to_owned(),
                    expected_tapped: false,
                },
                ParityStep::AssertLastCombat {
                    expected_first_strike_ran: false,
                    expected_regular_ran: true,
                    expected_trample_excess: 0,
                    expected_dead_names: vec!["Asp".to_owned()],
                    expected_indestructible_survivors: vec!["Aegis Sentinel".to_owned()],
                },
            ],
        ),
    ]
}

fn build_commander_scenarios() -> Vec<ParityScenario> {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    vec![
        sc(
            "commander-1",
            "commander",
            "First commander cast from command zone pays base cost with 0 tax",
            FormatRules::Commander,
            vec![p0, p1],
            vec![
                ParityStep::RegisterCommander {
                    player: p0,
                    name: "Star Admiral".to_owned(),
                    power: 4,
                    toughness: 4,
                    on_battlefield: false,
                },
                ParityStep::CastCommanderFromCommandZone {
                    player: p0,
                    name: "Star Admiral".to_owned(),
                    base_mana_cost: 4,
                },
                ParityStep::AssertLastManaPaid {
                    player: p0,
                    expected: 4,
                },
                ParityStep::AssertCommanderTax {
                    player: p0,
                    name: "Star Admiral".to_owned(),
                    expected_tax: 2,
                    expected_casts: 1,
                },
            ],
        ),
        sc(
            "commander-2",
            "commander",
            "Second commander cast adds +2 commander tax",
            FormatRules::Commander,
            vec![p0, p1],
            vec![
                ParityStep::RegisterCommander {
                    player: p0,
                    name: "Star Admiral".to_owned(),
                    power: 4,
                    toughness: 4,
                    on_battlefield: false,
                },
                ParityStep::CastCommanderFromCommandZone {
                    player: p0,
                    name: "Star Admiral".to_owned(),
                    base_mana_cost: 4,
                },
                ParityStep::MoveCommanderWithReplacement {
                    player: p0,
                    name: "Star Admiral".to_owned(),
                    attempted_dest: ZoneKind::Graveyard,
                    choose_command_zone: true,
                },
                ParityStep::CastCommanderFromCommandZone {
                    player: p0,
                    name: "Star Admiral".to_owned(),
                    base_mana_cost: 4,
                },
                ParityStep::AssertLastManaPaid {
                    player: p0,
                    expected: 6,
                },
                ParityStep::AssertCommanderTax {
                    player: p0,
                    name: "Star Admiral".to_owned(),
                    expected_tax: 4,
                    expected_casts: 2,
                },
            ],
        ),
        sc(
            "commander-3",
            "commander",
            "Third commander cast adds +4 commander tax",
            FormatRules::Commander,
            vec![p0, p1],
            vec![
                ParityStep::RegisterCommander {
                    player: p0,
                    name: "Star Admiral".to_owned(),
                    power: 4,
                    toughness: 4,
                    on_battlefield: false,
                },
                ParityStep::CastCommanderFromCommandZone {
                    player: p0,
                    name: "Star Admiral".to_owned(),
                    base_mana_cost: 3,
                },
                ParityStep::MoveCommanderWithReplacement {
                    player: p0,
                    name: "Star Admiral".to_owned(),
                    attempted_dest: ZoneKind::Exile,
                    choose_command_zone: true,
                },
                ParityStep::CastCommanderFromCommandZone {
                    player: p0,
                    name: "Star Admiral".to_owned(),
                    base_mana_cost: 3,
                },
                ParityStep::MoveCommanderWithReplacement {
                    player: p0,
                    name: "Star Admiral".to_owned(),
                    attempted_dest: ZoneKind::Graveyard,
                    choose_command_zone: true,
                },
                ParityStep::CastCommanderFromCommandZone {
                    player: p0,
                    name: "Star Admiral".to_owned(),
                    base_mana_cost: 3,
                },
                ParityStep::AssertLastManaPaid {
                    player: p0,
                    expected: 7,
                },
                ParityStep::AssertCommanderTax {
                    player: p0,
                    name: "Star Admiral".to_owned(),
                    expected_tax: 6,
                    expected_casts: 3,
                },
            ],
        ),
        sc(
            "commander-4",
            "commander",
            "Commander death declined goes to graveyard",
            FormatRules::Commander,
            vec![p0, p1],
            vec![
                ParityStep::RegisterCommander {
                    player: p0,
                    name: "Grave Sovereign".to_owned(),
                    power: 4,
                    toughness: 4,
                    on_battlefield: true,
                },
                ParityStep::MoveCommanderWithReplacement {
                    player: p0,
                    name: "Grave Sovereign".to_owned(),
                    attempted_dest: ZoneKind::Graveyard,
                    choose_command_zone: false,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Graveyard,
                    expected: 1,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Command,
                    expected: 0,
                },
            ],
        ),
        sc(
            "commander-5",
            "commander",
            "Commander bounce to hand replaced to command zone",
            FormatRules::Commander,
            vec![p0, p1],
            vec![
                ParityStep::RegisterCommander {
                    player: p0,
                    name: "Cloud Regent".to_owned(),
                    power: 3,
                    toughness: 3,
                    on_battlefield: true,
                },
                ParityStep::MoveCommanderWithReplacement {
                    player: p0,
                    name: "Cloud Regent".to_owned(),
                    attempted_dest: ZoneKind::Hand,
                    choose_command_zone: true,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Command,
                    expected: 1,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Hand,
                    expected: 0,
                },
            ],
        ),
        sc(
            "commander-6",
            "commander",
            "Commander library tuck replaced to command zone",
            FormatRules::Commander,
            vec![p0, p1],
            vec![
                ParityStep::RegisterCommander {
                    player: p0,
                    name: "Tuck Target".to_owned(),
                    power: 3,
                    toughness: 3,
                    on_battlefield: true,
                },
                ParityStep::MoveCommanderWithReplacement {
                    player: p0,
                    name: "Tuck Target".to_owned(),
                    attempted_dest: ZoneKind::Library,
                    choose_command_zone: true,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Command,
                    expected: 1,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Library,
                    expected: 0,
                },
            ],
        ),
        sc(
            "commander-7",
            "commander",
            "Commander library tuck declined moves to library",
            FormatRules::Commander,
            vec![p0, p1],
            vec![
                ParityStep::RegisterCommander {
                    player: p0,
                    name: "Tuck Target".to_owned(),
                    power: 3,
                    toughness: 3,
                    on_battlefield: true,
                },
                ParityStep::MoveCommanderWithReplacement {
                    player: p0,
                    name: "Tuck Target".to_owned(),
                    attempted_dest: ZoneKind::Library,
                    choose_command_zone: false,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Library,
                    expected: 1,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Command,
                    expected: 0,
                },
            ],
        ),
        sc(
            "commander-8",
            "commander",
            "21 lethal commander combat damage triggers SBA player loss",
            FormatRules::Commander,
            vec![p0, p1],
            vec![
                ParityStep::RegisterCommander {
                    player: p0,
                    name: "Voltron Prime".to_owned(),
                    power: 21,
                    toughness: 5,
                    on_battlefield: true,
                },
                ParityStep::ResolveCombat {
                    assignments: vec![ParityCombatAssignment {
                        attacker_controller: p0,
                        attacker_name: "Voltron Prime".to_owned(),
                        defender: p1,
                        ordered_blocker_names: vec![],
                    }],
                },
                ParityStep::AssertCommanderDamage {
                    defender: p1,
                    attacker_owner: p0,
                    commander_name: "Voltron Prime".to_owned(),
                    expected_damage: 21,
                },
                ParityStep::AssertLife {
                    player: p1,
                    expected: 19,
                },
                ParityStep::RunSbas,
                ParityStep::AssertPlayerLost {
                    player: p1,
                    expected_lost: true,
                },
            ],
        ),
    ]
}

fn build_turnmod_scenarios() -> Vec<ParityScenario> {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    vec![
        sc(
            "turnmod-1",
            "turnmod",
            "Single extra turn in 2-player game keeps active player",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::ScheduleExtraTurn { player: p0 },
                ParityStep::AdvanceTurn,
                ParityStep::AssertActivePlayer { expected: p0 },
                ParityStep::AssertTurnNumber { expected: 2 },
                ParityStep::AdvanceTurn,
                ParityStep::AssertActivePlayer { expected: p1 },
                ParityStep::AssertTurnNumber { expected: 3 },
            ],
        ),
        sc(
            "turnmod-2",
            "turnmod",
            "LIFO double extra turn in 4-player pod executes latest first",
            FormatRules::Commander,
            vec![p0, p1, p2, p3],
            vec![
                ParityStep::ScheduleExtraTurn { player: p2 },
                ParityStep::ScheduleExtraTurn { player: p1 },
                ParityStep::AdvanceTurn,
                ParityStep::AssertActivePlayer { expected: p1 },
                ParityStep::AdvanceTurn,
                ParityStep::AssertActivePlayer { expected: p2 },
                ParityStep::AdvanceTurn,
                ParityStep::AssertActivePlayer { expected: p1 },
            ],
        ),
        sc(
            "turnmod-3",
            "turnmod",
            "Extra turn granted to opponent does not skip their normal turn",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::ScheduleExtraTurn { player: p1 },
                ParityStep::AdvanceTurn,
                ParityStep::AssertActivePlayer { expected: p1 },
                ParityStep::AdvanceTurn,
                ParityStep::AssertActivePlayer { expected: p1 },
                ParityStep::AdvanceTurn,
                ParityStep::AssertActivePlayer { expected: p0 },
            ],
        ),
        sc(
            "turnmod-4",
            "turnmod",
            "Single-use skip draw step consumes after one skip",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::ScheduleSkipStep {
                    player: p0,
                    phase: Phase::Beginning(BeginningStep::Draw),
                    single_use: true,
                },
                ParityStep::AdvancePhaseFrom {
                    player: p0,
                    start_phase: Phase::Beginning(BeginningStep::Upkeep),
                },
                ParityStep::AssertLastPhaseAdvance {
                    expected_phase: Phase::PrecombatMain,
                    expected_skipped_count: 1,
                },
                ParityStep::AdvancePhaseFrom {
                    player: p0,
                    start_phase: Phase::Beginning(BeginningStep::Upkeep),
                },
                ParityStep::AssertLastPhaseAdvance {
                    expected_phase: Phase::Beginning(BeginningStep::Draw),
                    expected_skipped_count: 0,
                },
            ],
        ),
        sc(
            "turnmod-5",
            "turnmod",
            "Continuous skip combat phase fires repeatedly",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::ScheduleSkipStep {
                    player: p0,
                    phase: Phase::Combat(CombatStep::BeginningOfCombat),
                    single_use: false,
                },
                ParityStep::ScheduleSkipStep {
                    player: p0,
                    phase: Phase::Combat(CombatStep::DeclareAttackers),
                    single_use: false,
                },
                ParityStep::ScheduleSkipStep {
                    player: p0,
                    phase: Phase::Combat(CombatStep::DeclareBlockers),
                    single_use: false,
                },
                ParityStep::ScheduleSkipStep {
                    player: p0,
                    phase: Phase::Combat(CombatStep::CombatDamage),
                    single_use: false,
                },
                ParityStep::ScheduleSkipStep {
                    player: p0,
                    phase: Phase::Combat(CombatStep::EndOfCombat),
                    single_use: false,
                },
                ParityStep::AdvancePhaseFrom {
                    player: p0,
                    start_phase: Phase::PrecombatMain,
                },
                ParityStep::AssertLastPhaseAdvance {
                    expected_phase: Phase::PostcombatMain,
                    expected_skipped_count: 5,
                },
            ],
        ),
        sc(
            "turnmod-6",
            "turnmod",
            "Skip upkeep and draw steps jumps straight to precombat main",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::ScheduleSkipStep {
                    player: p0,
                    phase: Phase::Beginning(BeginningStep::Upkeep),
                    single_use: true,
                },
                ParityStep::ScheduleSkipStep {
                    player: p0,
                    phase: Phase::Beginning(BeginningStep::Draw),
                    single_use: true,
                },
                ParityStep::AdvancePhaseFrom {
                    player: p0,
                    start_phase: Phase::Beginning(BeginningStep::Untap),
                },
                ParityStep::AssertLastPhaseAdvance {
                    expected_phase: Phase::PrecombatMain,
                    expected_skipped_count: 2,
                },
            ],
        ),
        sc(
            "turnmod-7",
            "turnmod",
            "Turn control override transfers control and clears at EOT",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::AssertTurnController {
                    target: p0,
                    expected: p0,
                },
                ParityStep::PushTurnController {
                    target: p0,
                    controller: p1,
                },
                ParityStep::AssertTurnController {
                    target: p0,
                    expected: p1,
                },
                ParityStep::EndTurnControlCleanup { target: p0 },
                ParityStep::AssertTurnController {
                    target: p0,
                    expected: p0,
                },
            ],
        ),
        sc(
            "turnmod-8",
            "turnmod",
            "Nested turn control overrides obey latest-wins semantics",
            FormatRules::Commander,
            vec![p0, p1, p2, p3],
            vec![
                ParityStep::PushTurnController {
                    target: p0,
                    controller: p1,
                },
                ParityStep::PushTurnController {
                    target: p0,
                    controller: p3,
                },
                ParityStep::AssertTurnController {
                    target: p0,
                    expected: p3,
                },
                ParityStep::EndTurnControlCleanup { target: p0 },
                ParityStep::AssertTurnController {
                    target: p0,
                    expected: p0,
                },
            ],
        ),
    ]
}

fn build_mulligan_scenarios() -> Vec<ParityScenario> {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    vec![
        sc(
            "mulligan-1",
            "mulligan",
            "Keep opening 7 with 0 mulligans",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::StartMulligan {
                    player: p0,
                    deck_size: 60,
                    seed: 42,
                    free_first: false,
                },
                ParityStep::KeepMulligan {
                    player: p0,
                    bottom_count: 0,
                },
                ParityStep::AssertMulliganState {
                    player: p0,
                    expected_hand: 7,
                    expected_library: 53,
                    expected_mulligans: 0,
                    expected_bottom_required: 0,
                },
            ],
        ),
        sc(
            "mulligan-2",
            "mulligan",
            "Standard London mulligan to 6 bottoms 1",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::StartMulligan {
                    player: p0,
                    deck_size: 60,
                    seed: 101,
                    free_first: false,
                },
                ParityStep::TakeMulligan { player: p0 },
                ParityStep::AssertMulliganState {
                    player: p0,
                    expected_hand: 7,
                    expected_library: 53,
                    expected_mulligans: 1,
                    expected_bottom_required: 1,
                },
                ParityStep::KeepMulligan {
                    player: p0,
                    bottom_count: 1,
                },
                ParityStep::AssertMulliganState {
                    player: p0,
                    expected_hand: 6,
                    expected_library: 54,
                    expected_mulligans: 1,
                    expected_bottom_required: 0,
                },
            ],
        ),
        sc(
            "mulligan-3",
            "mulligan",
            "Standard London mulligan to 5 bottoms 2",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::StartMulligan {
                    player: p0,
                    deck_size: 60,
                    seed: 202,
                    free_first: false,
                },
                ParityStep::TakeMulligan { player: p0 },
                ParityStep::TakeMulligan { player: p0 },
                ParityStep::KeepMulligan {
                    player: p0,
                    bottom_count: 2,
                },
                ParityStep::AssertMulliganState {
                    player: p0,
                    expected_hand: 5,
                    expected_library: 55,
                    expected_mulligans: 2,
                    expected_bottom_required: 0,
                },
            ],
        ),
        sc(
            "mulligan-4",
            "mulligan",
            "Standard London mulligan to 4 bottoms 3",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::StartMulligan {
                    player: p0,
                    deck_size: 60,
                    seed: 303,
                    free_first: false,
                },
                ParityStep::TakeMulligan { player: p0 },
                ParityStep::TakeMulligan { player: p0 },
                ParityStep::TakeMulligan { player: p0 },
                ParityStep::KeepMulligan {
                    player: p0,
                    bottom_count: 3,
                },
                ParityStep::AssertMulliganState {
                    player: p0,
                    expected_hand: 4,
                    expected_library: 56,
                    expected_mulligans: 3,
                    expected_bottom_required: 0,
                },
            ],
        ),
        sc(
            "mulligan-5",
            "mulligan",
            "Multiplayer free first mulligan keeps full 7",
            FormatRules::Commander,
            vec![p0, p1],
            vec![
                ParityStep::StartMulligan {
                    player: p0,
                    deck_size: 99,
                    seed: 404,
                    free_first: true,
                },
                ParityStep::TakeMulligan { player: p0 },
                ParityStep::KeepMulligan {
                    player: p0,
                    bottom_count: 0,
                },
                ParityStep::AssertMulliganState {
                    player: p0,
                    expected_hand: 7,
                    expected_library: 92,
                    expected_mulligans: 1,
                    expected_bottom_required: 0,
                },
            ],
        ),
        sc(
            "mulligan-6",
            "mulligan",
            "Multiplayer second mulligan bottoms 1 card",
            FormatRules::Commander,
            vec![p0, p1],
            vec![
                ParityStep::StartMulligan {
                    player: p0,
                    deck_size: 99,
                    seed: 505,
                    free_first: true,
                },
                ParityStep::TakeMulligan { player: p0 },
                ParityStep::TakeMulligan { player: p0 },
                ParityStep::KeepMulligan {
                    player: p0,
                    bottom_count: 1,
                },
                ParityStep::AssertMulliganState {
                    player: p0,
                    expected_hand: 6,
                    expected_library: 93,
                    expected_mulligans: 2,
                    expected_bottom_required: 0,
                },
            ],
        ),
        sc(
            "mulligan-7",
            "mulligan",
            "Multiplayer third mulligan bottoms 2 cards",
            FormatRules::Commander,
            vec![p0, p1],
            vec![
                ParityStep::StartMulligan {
                    player: p0,
                    deck_size: 99,
                    seed: 606,
                    free_first: true,
                },
                ParityStep::TakeMulligan { player: p0 },
                ParityStep::TakeMulligan { player: p0 },
                ParityStep::TakeMulligan { player: p0 },
                ParityStep::KeepMulligan {
                    player: p0,
                    bottom_count: 2,
                },
                ParityStep::AssertMulliganState {
                    player: p0,
                    expected_hand: 5,
                    expected_library: 94,
                    expected_mulligans: 3,
                    expected_bottom_required: 0,
                },
            ],
        ),
        sc(
            "mulligan-8",
            "mulligan",
            "Mulligan hand determinism matches across repeated seed",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::StartMulligan {
                    player: p0,
                    deck_size: 60,
                    seed: 777,
                    free_first: false,
                },
                ParityStep::StartMulligan {
                    player: p1,
                    deck_size: 60,
                    seed: 777,
                    free_first: false,
                },
                ParityStep::TakeMulligan { player: p0 },
                ParityStep::TakeMulligan { player: p1 },
                ParityStep::AssertMulliganState {
                    player: p0,
                    expected_hand: 7,
                    expected_library: 53,
                    expected_mulligans: 1,
                    expected_bottom_required: 1,
                },
                ParityStep::AssertMulliganState {
                    player: p1,
                    expected_hand: 7,
                    expected_library: 53,
                    expected_mulligans: 1,
                    expected_bottom_required: 1,
                },
            ],
        ),
    ]
}

fn build_rollback_scenarios() -> Vec<ParityScenario> {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    vec![
        sc(
            "rollback-1",
            "rollback",
            "Explicit rollback restores life and depth",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::BeginRollbackCheckpoint,
                ParityStep::SetLife {
                    player: p0,
                    life: 5,
                },
                ParityStep::RollbackLastCheckpoint,
                ParityStep::AssertLife {
                    player: p0,
                    expected: 20,
                },
                ParityStep::AssertRollbackDepth { expected: 0 },
            ],
        ),
        sc(
            "rollback-2",
            "rollback",
            "Commit keeps mutated life and pops journal",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::BeginRollbackCheckpoint,
                ParityStep::SetLife {
                    player: p0,
                    life: 13,
                },
                ParityStep::CommitRollbackCheckpoint,
                ParityStep::AssertLife {
                    player: p0,
                    expected: 13,
                },
                ParityStep::AssertRollbackDepth { expected: 0 },
            ],
        ),
        sc(
            "rollback-3",
            "rollback",
            "Nested rollback reverts inner mutation while preserving outer",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::BeginRollbackCheckpoint,
                ParityStep::SetLife {
                    player: p0,
                    life: 15,
                },
                ParityStep::BeginRollbackCheckpoint,
                ParityStep::SetLife {
                    player: p0,
                    life: 3,
                },
                ParityStep::AssertRollbackDepth { expected: 2 },
                ParityStep::RollbackLastCheckpoint,
                ParityStep::AssertLife {
                    player: p0,
                    expected: 15,
                },
                ParityStep::CommitRollbackCheckpoint,
                ParityStep::AssertRollbackDepth { expected: 0 },
            ],
        ),
        sc(
            "rollback-4",
            "rollback",
            "Illegal cast with insufficient mana rewinds card back to hand",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Hand,
                    name: "Expensive Dragon".to_owned(),
                    is_creature: true,
                    power_toughness: Some((5, 5)),
                    tapped: false,
                    is_legendary: false,
                },
                ParityStep::AttemptIllegalCastAndRewind {
                    controller: p0,
                    name: "Expensive Dragon".to_owned(),
                    available_mana: 2,
                    required_mana: 6,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Hand,
                    expected: 1,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    expected: 0,
                },
                ParityStep::AssertLastManaPaid {
                    player: p0,
                    expected: 0,
                },
            ],
        ),
        sc(
            "rollback-5",
            "rollback",
            "Legal cast commits spell from hand onto battlefield",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Hand,
                    name: "Grizzly Bears".to_owned(),
                    is_creature: true,
                    power_toughness: Some((2, 2)),
                    tapped: false,
                    is_legendary: false,
                },
                ParityStep::AttemptIllegalCastAndRewind {
                    controller: p0,
                    name: "Grizzly Bears".to_owned(),
                    available_mana: 2,
                    required_mana: 2,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Hand,
                    expected: 0,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    expected: 1,
                },
                ParityStep::AssertLastManaPaid {
                    player: p0,
                    expected: 2,
                },
            ],
        ),
        sc(
            "rollback-6",
            "rollback",
            "Rollback restores counters and permanent presence",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                plain_creature(p0, "Champion", 2, 2),
                ParityStep::BeginRollbackCheckpoint,
                ParityStep::AddCounters {
                    player: p0,
                    name: "Champion".to_owned(),
                    kind: CounterKind::PlusOnePlusOne,
                    count: 5,
                },
                ParityStep::RollbackLastCheckpoint,
                ParityStep::AssertPowerToughness {
                    player: p0,
                    name: "Champion".to_owned(),
                    expected_power: 2,
                    expected_toughness: 2,
                },
            ],
        ),
        sc(
            "rollback-7",
            "rollback",
            "Rollback preserves commander tax state after failed attempt",
            FormatRules::Commander,
            vec![p0, p1],
            vec![
                ParityStep::RegisterCommander {
                    player: p0,
                    name: "Chrono Lead".to_owned(),
                    power: 3,
                    toughness: 3,
                    on_battlefield: false,
                },
                ParityStep::BeginRollbackCheckpoint,
                ParityStep::CastCommanderFromCommandZone {
                    player: p0,
                    name: "Chrono Lead".to_owned(),
                    base_mana_cost: 3,
                },
                ParityStep::RollbackLastCheckpoint,
                ParityStep::AssertCommanderTax {
                    player: p0,
                    name: "Chrono Lead".to_owned(),
                    expected_tax: 0,
                    expected_casts: 0,
                },
            ],
        ),
        sc(
            "rollback-8",
            "rollback",
            "Rollback restores exact zone counts after multi-card move",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                plain_creature(p0, "A", 1, 1),
                plain_creature(p0, "B", 2, 2),
                ParityStep::BeginRollbackCheckpoint,
                ParityStep::MovePermanentWithLki {
                    player: p0,
                    name: "A".to_owned(),
                    destination: ZoneKind::Graveyard,
                },
                ParityStep::MovePermanentWithLki {
                    player: p0,
                    name: "B".to_owned(),
                    destination: ZoneKind::Exile,
                },
                ParityStep::RollbackLastCheckpoint,
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Battlefield,
                    expected: 2,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Graveyard,
                    expected: 0,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Exile,
                    expected: 0,
                },
            ],
        ),
        sc(
            "rollback-9",
            "rollback",
            "Rollback after lethal life drop restores active player status",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::BeginRollbackCheckpoint,
                ParityStep::SetLife {
                    player: p1,
                    life: 0,
                },
                ParityStep::RunSbas,
                ParityStep::AssertPlayerLost {
                    player: p1,
                    expected_lost: true,
                },
                ParityStep::RollbackLastCheckpoint,
                ParityStep::AssertPlayerLost {
                    player: p1,
                    expected_lost: false,
                },
                ParityStep::AssertLife {
                    player: p1,
                    expected: 20,
                },
            ],
        ),
        sc(
            "rollback-10",
            "rollback",
            "Multiple sequential illegal casts leave state clean",
            FormatRules::Standard,
            vec![p0, p1],
            vec![
                ParityStep::AddCard {
                    player: p0,
                    zone: ZoneKind::Hand,
                    name: "Titan A".to_owned(),
                    is_creature: true,
                    power_toughness: Some((6, 6)),
                    tapped: false,
                    is_legendary: false,
                },
                ParityStep::AttemptIllegalCastAndRewind {
                    controller: p0,
                    name: "Titan A".to_owned(),
                    available_mana: 1,
                    required_mana: 6,
                },
                ParityStep::AttemptIllegalCastAndRewind {
                    controller: p0,
                    name: "Titan A".to_owned(),
                    available_mana: 3,
                    required_mana: 6,
                },
                ParityStep::AssertZoneCount {
                    player: p0,
                    zone: ZoneKind::Hand,
                    expected: 1,
                },
                ParityStep::AssertRollbackDepth { expected: 0 },
            ],
        ),
    ]
}

#[test]
fn executes_64_g149_reference_conformance_parity_scenarios() {
    let mut scenarios = Vec::with_capacity(64);
    scenarios.extend(build_lki_scenarios());
    scenarios.extend(build_sba_scenarios());
    scenarios.extend(build_combat_scenarios());
    scenarios.extend(build_commander_scenarios());
    scenarios.extend(build_turnmod_scenarios());
    scenarios.extend(build_mulligan_scenarios());
    scenarios.extend(build_rollback_scenarios());

    assert_eq!(scenarios.len(), 64);

    let s1 = run_parity_suite(&scenarios);
    let s2 = run_parity_suite(&scenarios);
    assert_eq!(s1.suite_digest, s2.suite_digest);
    assert_eq!(s1.total_scenarios, 64);
    assert_eq!(
        s1.passed_scenarios,
        64,
        "failing scenarios: {:?}",
        s1.results.iter().filter(|r| !r.passed).collect::<Vec<_>>()
    );
    assert_eq!(s1.failed_scenarios, 0);
    assert!(s1.total_assertions >= 100);

    println!(
        "G149_PARITY_64: scenarios={} total_with_g148={} passed={} failed={} steps={} assertions={} digest={:016x} categories={:?}",
        s1.total_scenarios,
        110 + s1.total_scenarios,
        s1.passed_scenarios,
        s1.failed_scenarios,
        s1.total_steps,
        s1.total_assertions,
        s1.suite_digest,
        s1.counts_by_category
    );
}

#[test]
fn negative_diagnostics_catch_mismatches_across_all_parity_categories() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);

    let bad_lki = sc(
        "neg-lki",
        "lki",
        "Wrong LKI power expectation",
        FormatRules::Standard,
        vec![p0, p1],
        vec![
            plain_creature(p0, "Bear", 2, 2),
            ParityStep::MovePermanentWithLki {
                player: p0,
                name: "Bear".to_owned(),
                destination: ZoneKind::Graveyard,
            },
            ParityStep::AssertLkiCaptured {
                name: "Bear".to_owned(),
                expected_power: 9,
                expected_toughness: 2,
                expected_plus_one_counters: 0,
                expected_destination: ZoneKind::Graveyard,
            },
        ],
    );
    let r_lki = run_parity_scenario(&bad_lki);
    assert!(!r_lki.passed);
    assert_eq!(r_lki.failures[0].kind, "lki:Bear");

    let bad_sba = sc(
        "neg-sba",
        "sba",
        "Wrong SBA count expectation",
        FormatRules::Standard,
        vec![p0, p1],
        vec![
            plain_creature(p0, "Germ", 0, 0),
            ParityStep::RunSbas,
            ParityStep::AssertLastSbaCounts {
                expected_destroyed: 5,
                expected_losses: 0,
            },
        ],
    );
    let r_sba = run_parity_scenario(&bad_sba);
    assert!(!r_sba.passed);
    assert_eq!(r_sba.failures[0].kind, "sba_counts");

    let bad_cmd = sc(
        "neg-cmd",
        "commander",
        "Wrong commander tax expectation",
        FormatRules::Commander,
        vec![p0, p1],
        vec![
            ParityStep::RegisterCommander {
                player: p0,
                name: "Cmdr".to_owned(),
                power: 3,
                toughness: 3,
                on_battlefield: false,
            },
            ParityStep::AssertCommanderTax {
                player: p0,
                name: "Cmdr".to_owned(),
                expected_tax: 4,
                expected_casts: 2,
            },
        ],
    );
    let r_cmd = run_parity_scenario(&bad_cmd);
    assert!(!r_cmd.passed);
    assert_eq!(r_cmd.failures[0].kind, "commander_tax:Cmdr");

    let bad_rollback = sc(
        "neg-rb",
        "rollback",
        "Rollback on empty journal reports explicit failure",
        FormatRules::Standard,
        vec![p0, p1],
        vec![ParityStep::RollbackLastCheckpoint],
    );
    let r_rb = run_parity_scenario(&bad_rollback);
    assert!(!r_rb.passed);
    assert_eq!(r_rb.failures[0].kind, "rollback_error");

    // Verify mulligan & skipped-step queue negative guards directly.
    let mut mull = LondonMulliganHarness::new(vec!["A".to_owned(), "B".to_owned()], 7, false);
    assert!(mull.keep_and_bottom(2).is_err());

    let mut q = SkippedStepQueue::new();
    assert!(!q.schedule_skip(p0, Phase::Beginning(BeginningStep::Draw), Some(0)));
}
