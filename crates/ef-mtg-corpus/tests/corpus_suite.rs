//! Integration tests for `ef-mtg-corpus` formats, 20 Judge Scenarios, and 120-game corpus.

use std::collections::BTreeSet;

use ef_mtg_corpus::{
    ARCHENEMY_MIN_SCHEME_DECK, ARCHENEMY_STARTING_LIFE, CorpusRunConfig, CorpusSuiteReport,
    DEFAULT_CORPUS_SEED, EmperorRole, FormatConfig, FormatDeckInput, FormatHarness,
    FormatViolation, MultiplayerFormat, OATHBREAKER_LIBRARY_SIZE, OathbreakerDeckSpec,
    PLANECHASE_MIN_PLANAR_DECK, PlanarDeck, PlanarDieFace, SchemeDeck, SeatEntry, SeatLayout,
    all_judge_scenarios, fnv1a_64, run_all_judge_scenarios, run_corpus_suite,
};
use ef_mtg_rules::{CardDefId, PlayerId, PlayerStatus};

fn players_n(count: u32) -> Vec<PlayerId> {
    (1..=count).map(PlayerId).collect()
}

#[test]
fn all_six_formats_validate_and_initialize_starting_life() {
    for format in MultiplayerFormat::ALL {
        let players = players_n(u32::try_from(format.default_seat_count()).expect("seat count"));
        let config = FormatConfig::for_format(format, &players);
        let mut harness = FormatHarness::new(config).expect("valid format harness");

        if format == MultiplayerFormat::Archenemy {
            harness = harness
                .with_scheme_deck(SchemeDeck::deterministic(ARCHENEMY_MIN_SCHEME_DECK))
                .expect("valid scheme deck");
        } else if format == MultiplayerFormat::Planechase {
            harness = harness
                .with_planar_deck(PlanarDeck::deterministic(PLANECHASE_MIN_PLANAR_DECK))
                .expect("valid planar deck");
        }

        let decks: Vec<FormatDeckInput> = players
            .iter()
            .copied()
            .map(|player| FormatDeckInput::valid_for(format, player))
            .collect();
        assert!(
            harness.validate_setup(&decks).is_ok(),
            "format {format} setup should pass"
        );
        assert!(!format.cr_citation().is_empty());

        let state = harness.init_game_state().expect("init game state");
        for &player in &players {
            let expected_life = if format == MultiplayerFormat::Archenemy
                && harness.config.seat_layout.is_archenemy(player)
            {
                ARCHENEMY_STARTING_LIFE
            } else {
                format.default_starting_life()
            };
            assert_eq!(
                state.players[&player].life, expected_life,
                "{format} starting life mismatch for {player}"
            );
        }
    }
}

#[test]
fn format_violation_checks_fail_closed() {
    // 1. Invalid seat count and duplicate player.
    let bad_commander =
        FormatConfig::for_format(MultiplayerFormat::FreeForAllCommander, &players_n(3));
    let errs = FormatHarness::new(bad_commander).expect_err("3-seat commander rejected");
    assert!(errs.iter().any(|err| matches!(
        err,
        FormatViolation::InvalidSeatCount {
            expected: 4,
            actual: 3,
            ..
        }
    )));

    let dup_players = vec![PlayerId(1), PlayerId(1), PlayerId(2), PlayerId(3)];
    let dup_cfg = FormatConfig::for_format(MultiplayerFormat::FreeForAllCommander, &dup_players);
    let errs = FormatHarness::new(dup_cfg).expect_err("duplicate player rejected");
    assert!(errs.iter().any(|err| matches!(
        err,
        FormatViolation::DuplicatePlayer {
            player: PlayerId(1)
        }
    )));

    // 2. Invalid starting life.
    let mut bad_life_cfg = FormatConfig::for_format(MultiplayerFormat::Oathbreaker, &players_n(4));
    bad_life_cfg.starting_life = 40;
    let errs = FormatHarness::new(bad_life_cfg).expect_err("wrong Oathbreaker life rejected");
    assert!(errs.iter().any(|err| matches!(
        err,
        FormatViolation::InvalidStartingLife {
            expected: 20,
            actual: 40,
            ..
        }
    )));

    // 3. Invalid Oathbreaker deck (wrong library size & missing signature spell spec).
    let ob_cfg = FormatConfig::for_format(MultiplayerFormat::Oathbreaker, &players_n(4));
    let ob_harness = FormatHarness::new(ob_cfg).expect("valid Oathbreaker harness");
    let bad_ob_decks = vec![
        FormatDeckInput {
            player: PlayerId(1),
            deck_size: 59,
            oathbreaker: Some(OathbreakerDeckSpec {
                oathbreaker: CardDefId::new("jace"),
                signature_spell: CardDefId::new("brainstorm"),
                library_cards: vec![CardDefId::new("island"); OATHBREAKER_LIBRARY_SIZE - 1],
            }),
        },
        FormatDeckInput {
            player: PlayerId(2),
            deck_size: 60,
            oathbreaker: None,
        },
        FormatDeckInput::valid_for(MultiplayerFormat::Oathbreaker, PlayerId(3)),
        FormatDeckInput::valid_for(MultiplayerFormat::Oathbreaker, PlayerId(4)),
    ];
    let errs = ob_harness
        .validate_setup(&bad_ob_decks)
        .expect_err("bad Oathbreaker decks rejected");
    assert!(errs.iter().any(|err| matches!(
        err,
        FormatViolation::InvalidDeckSize {
            player: PlayerId(1),
            ..
        }
    )));
    assert!(errs.iter().any(|err| matches!(
        err,
        FormatViolation::InvalidOathbreakerDeck {
            player: PlayerId(2),
            ..
        }
    )));

    // 4. Short Archenemy Scheme deck and missing/multiple Archenemy seats.
    let mut arch_cfg = FormatConfig::for_format(MultiplayerFormat::Archenemy, &players_n(4));
    arch_cfg.seat_layout.seats[0].is_archenemy = false;
    assert!(
        FormatHarness::new(arch_cfg.clone())
            .expect_err("missing archenemy")
            .iter()
            .any(|err| matches!(err, FormatViolation::MissingArchenemySeat))
    );
    arch_cfg.seat_layout.seats[0].is_archenemy = true;
    arch_cfg.seat_layout.seats[1].is_archenemy = true;
    assert!(
        FormatHarness::new(arch_cfg)
            .expect_err("multiple archenemies")
            .iter()
            .any(|err| matches!(err, FormatViolation::MultipleArchenemySeats { count: 2 }))
    );

    let valid_arch = FormatHarness::new(FormatConfig::for_format(
        MultiplayerFormat::Archenemy,
        &players_n(4),
    ))
    .expect("valid archenemy harness");
    assert!(matches!(
        valid_arch.with_scheme_deck(SchemeDeck::deterministic(19)),
        Err(FormatViolation::InvalidSchemeDeckSize {
            min_required: 20,
            actual: 19
        })
    ));

    // 5. Short Planechase Planar deck.
    let valid_pc = FormatHarness::new(FormatConfig::for_format(
        MultiplayerFormat::Planechase,
        &players_n(4),
    ))
    .expect("valid planechase harness");
    assert!(matches!(
        valid_pc.with_planar_deck(PlanarDeck::deterministic(9)),
        Err(FormatViolation::InvalidPlanarDeckSize {
            min_required: 10,
            actual: 9
        })
    ));

    // 6. Invalid Emperor team role structure (two Emperors on team 0).
    let mut emp_cfg = FormatConfig::for_format(MultiplayerFormat::Emperor, &players_n(6));
    emp_cfg.seat_layout = SeatLayout {
        seats: vec![
            SeatEntry {
                player: PlayerId(1),
                team: emp_cfg.seat_layout.seats[0].team,
                role: Some(EmperorRole::Emperor),
                is_archenemy: false,
            },
            emp_cfg.seat_layout.seats[1],
            emp_cfg.seat_layout.seats[2],
            emp_cfg.seat_layout.seats[3],
            emp_cfg.seat_layout.seats[4],
            emp_cfg.seat_layout.seats[5],
        ],
        range_of_influence: emp_cfg.range_of_influence,
    };
    let errs = FormatHarness::new(emp_cfg).expect_err("bad emperor team rejected");
    assert!(
        errs.iter()
            .any(|err| matches!(err, FormatViolation::InvalidEmperorStructure { .. }))
    );
}

#[test]
fn auxiliary_decks_conserve_cards_and_cycle_deterministically() {
    let mut schemes = SchemeDeck::deterministic(ARCHENEMY_MIN_SCHEME_DECK);
    let mut first_ongoing = None;
    for i in 0..25 {
        let ongoing = i % 3 == 0;
        let card = schemes.set_in_motion(ongoing).expect("scheme drawn");
        if first_ongoing.is_none() && ongoing {
            first_ongoing = Some(card);
        }
        assert_eq!(schemes.total_cards(), ARCHENEMY_MIN_SCHEME_DECK);
    }
    assert!(schemes.abandon(&first_ongoing.expect("ongoing card")));
    assert_eq!(schemes.total_cards(), ARCHENEMY_MIN_SCHEME_DECK);

    let mut planes = PlanarDeck::deterministic(PLANECHASE_MIN_PLANAR_DECK);
    assert_eq!(PlanarDeck::roll_planar_die(0), PlanarDieFace::Chaos);
    assert_eq!(PlanarDeck::roll_planar_die(5), PlanarDieFace::Planeswalk);
    assert_eq!(PlanarDeck::roll_planar_die(3), PlanarDieFace::Blank);
    for _ in 0..15 {
        assert!(planes.planeswalk().is_some());
        assert_eq!(planes.total_cards(), PLANECHASE_MIN_PLANAR_DECK);
    }
}

#[test]
fn two_headed_giant_and_emperor_mechanics_enforce_cr_rules() {
    let players = players_n(4);
    let cfg = FormatConfig::for_format(MultiplayerFormat::TwoHeadedGiant, &players);
    let mut harness = FormatHarness::new(cfg).expect("2HG harness");
    let mut state = harness.init_game_state().expect("2HG state");

    assert_eq!(
        harness.apply_2hg_damage(&mut state, PlayerId(1), 12),
        Ok(18)
    );
    assert_eq!(state.players[&PlayerId(1)].life, 18);
    assert_eq!(state.players[&PlayerId(2)].life, 18);

    // 10 poison must not kill a 2HG team (threshold is 15 per CR 810.9g).
    assert_eq!(
        harness.apply_2hg_poison(&mut state, PlayerId(2), 10),
        Ok(10)
    );
    assert_eq!(state.players[&PlayerId(1)].status, PlayerStatus::Active);
    assert_eq!(harness.apply_2hg_poison(&mut state, PlayerId(1), 5), Ok(15));
    assert_ne!(state.players[&PlayerId(1)].status, PlayerStatus::Active);
    assert_ne!(state.players[&PlayerId(2)].status, PlayerStatus::Active);

    // Emperor range expands dynamically when an intervening General is eliminated.
    let emp_players = players_n(6);
    let emp_harness = FormatHarness::new(FormatConfig::for_format(
        MultiplayerFormat::Emperor,
        &emp_players,
    ))
    .expect("Emperor harness");
    let none = BTreeSet::new();
    assert!(
        emp_harness
            .validate_target(PlayerId(1), PlayerId(5), &none)
            .is_err()
    );

    let mut elim = BTreeSet::new();
    let _ = elim.insert(PlayerId(6));
    assert!(
        emp_harness
            .validate_target(PlayerId(1), PlayerId(5), &elim)
            .is_ok()
    );
}

#[test]
fn all_twenty_judge_scenarios_pass_deterministically() {
    let scenarios = all_judge_scenarios();
    assert_eq!(scenarios.len(), 20, "expected exactly 20 Judge Scenarios");

    let run1 = run_all_judge_scenarios();
    let run2 = run_all_judge_scenarios();

    assert!(
        run1.all_passed,
        "violations: {:?}",
        run1.invariant_violations
    );
    assert!(run1.invariant_violations.is_empty());
    assert_eq!(run1.scenario_results.len(), 20);
    assert_eq!(
        run1.scenario_results.iter().filter(|s| s.passed).count(),
        20
    );
    assert_eq!(
        run1.corpus_hash, run2.corpus_hash,
        "Judge Scenario digest must be deterministic"
    );
    println!("judge_scenarios_hash={:#018x}", run1.corpus_hash);
}

#[test]
fn simulated_120_game_corpus_is_deterministic_zero_violations_and_serializable() {
    let config = CorpusRunConfig::default();
    assert_eq!(config.games_per_format, 20);
    assert_eq!(config.formats.len(), 6);

    let report_a = run_corpus_suite(&config);
    let report_b = run_corpus_suite(&config);

    assert!(
        report_a.all_passed,
        "corpus violations: {:?}",
        report_a.invariant_violations
    );
    assert!(report_a.invariant_violations.is_empty());
    assert_eq!(report_a.games_played, 120);
    assert_eq!(report_a.game_summaries.len(), 120);
    for format in MultiplayerFormat::ALL {
        assert_eq!(
            report_a.format_counts.get(format.as_str()).copied(),
            Some(20),
            "expected 20 games for {format}"
        );
    }
    assert_eq!(
        report_a.corpus_hash, report_b.corpus_hash,
        "corpus_hash must be identical across repeated runs"
    );
    assert_ne!(report_a.corpus_hash, 0);
    println!(
        "corpus_hash={:#018x} games={} violations={}",
        report_a.corpus_hash,
        report_a.games_played,
        report_a.invariant_violations.len()
    );

    // Different seed must produce a distinct corpus hash.
    let alt_config = CorpusRunConfig {
        seed: DEFAULT_CORPUS_SEED ^ 0x00ff,
        ..config
    };
    let report_alt = run_corpus_suite(&alt_config);
    assert_ne!(report_a.corpus_hash, report_alt.corpus_hash);

    // Verify full serde_json round-trip fidelity.
    let json = serde_json::to_string(&report_a).expect("serialize corpus report");
    let decoded: CorpusSuiteReport =
        serde_json::from_str(&json).expect("deserialize corpus report");
    assert_eq!(decoded.games_played, report_a.games_played);
    assert_eq!(decoded.format_counts, report_a.format_counts);
    assert_eq!(decoded.corpus_hash, report_a.corpus_hash);
    assert_eq!(decoded.all_passed, report_a.all_passed);
    assert_eq!(decoded.game_summaries, report_a.game_summaries);

    // Sanity check FNV-1a empty vector test constant.
    assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
}
