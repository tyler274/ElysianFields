//! Integration tests for `ef-raccoon-betrayal-director`.

use ef_mtg_rules::PlayerId;
use ef_pvpve_betrayal_engine::{
    DEFAULT_BASE_BOSS_HP, DEFAULT_INITIAL_TEAM_VAULT, DEFAULT_LOOT_HEIST_PCT,
    DEFAULT_SEAT_STARTING_GOLD,
};
use ef_raccoon_betrayal_director::{
    CUE_COOP_RAID_STEM, CUE_FINAL_HEIST_SHIFT, CUE_HEEL_TURN_SHIFT, ContractProgress,
    DEFAULT_SOAK_SEED, DefectionContract, DefectionContractKind, DirectorError, DirectorOutcome,
    FALSE_VOTE_PENALTY_GOLD, MusicPhase, RaccoonBetrayalDirector, SOAK_RAID_COUNT,
    TRUE_VOTE_BOUNTY_SEIZE_GOLD, VoteOutcome, audit_view_zero_leak, run_fairness_soak,
    run_raccoon_betrayal_director_showcase, run_raccoon_betrayal_director_showcase_json,
};
use ef_roguelike_pvpve::{BETRAYAL_STINGER_CUE, SuspicionTier};

fn make_director(seed: u64, heist_pct: u8) -> RaccoonBetrayalDirector {
    let mut director = RaccoonBetrayalDirector::new_1v3(
        format!("test-raid-{seed:04x}"),
        seed,
        "Stellaron Trash-Lord",
        DEFAULT_BASE_BOSS_HP,
        DEFAULT_SEAT_STARTING_GOLD,
        DEFAULT_INITIAL_TEAM_VAULT,
        heist_pct,
    )
    .expect("valid 1v3 director");
    let _ = director.start_raid().expect("raid starts cleanly");
    director
}

#[test]
fn redaction_zero_leak_for_all_non_traitors_before_reveal() {
    let mut director = make_director(0x1234, DEFAULT_LOOT_HEIST_PCT);
    let traitor = director.authoritative_traitor();
    let _ = director
        .perform_covert_skim(traitor, 18)
        .expect("covert skim succeeds");

    let violations = director.verify_all_views_redacted();
    assert!(
        violations.is_empty(),
        "expected zero redaction leaks, got {violations:?}"
    );

    let contract_id = director.authoritative_contract().contract_id.clone();
    for seat in [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)] {
        if seat == traitor {
            continue;
        }
        let view = director.redact_for_seat(seat);
        assert_eq!(view.revealed_traitor, None);
        assert_eq!(view.private_contract, None);
        assert!(view.private_objective_notes.is_empty());
        assert!(!view.seats[&traitor].is_revealed_traitor);
        assert_eq!(view.seats[&traitor].exact_suspicion, None);
        assert_eq!(view.seats[&traitor].self_role_known, None);
        assert_eq!(view.seats[&seat].self_role_known, Some(false));
        let json = serde_json::to_string(&view).expect("view serializes");
        assert!(!json.contains(&contract_id));
        assert!(!json.contains("self_covert_raccoon"));
    }
}

#[test]
fn traitor_self_view_exposes_own_contract_and_suspicion_only() {
    let mut director = make_director(0x2345, DEFAULT_LOOT_HEIST_PCT);
    let traitor = director.authoritative_traitor();
    let _ = director
        .perform_covert_skim(traitor, 22)
        .expect("covert skim succeeds");

    let view = director.redact_for_seat(traitor);
    assert_eq!(view.revealed_traitor, None);
    assert!(view.private_contract.is_some());
    assert_eq!(view.seats[&traitor].self_role_known, Some(true));
    assert_eq!(view.seats[&traitor].exact_suspicion, Some(11));
    assert_eq!(view.seats[&traitor].suspicion_tier, SuspicionTier::Calm);

    for seat in [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)] {
        if seat != traitor {
            assert_eq!(view.seats[&seat].exact_suspicion, None);
            assert_eq!(view.seats[&seat].self_role_known, None);
        }
    }
}

#[test]
fn redaction_auditor_catches_injected_leaks() {
    let director = make_director(0x3456, DEFAULT_LOOT_HEIST_PCT);
    let traitor = director.authoritative_traitor();
    let loyalist = director.living_loyalists()[0];
    let contract_id = director.authoritative_contract().contract_id.clone();

    let mut tampered = director.redact_for_seat(loyalist);
    tampered.revealed_traitor = Some(traitor);
    tampered.private_contract = Some(director.authoritative_contract().clone());
    if let Some(sv) = tampered.seats.get_mut(&traitor) {
        sv.is_revealed_traitor = true;
        sv.exact_suspicion = Some(42);
    }

    let violations = audit_view_zero_leak(&tampered, traitor, &contract_id, "tok-xyz", false);
    assert!(
        violations.len() >= 4,
        "expected multiple leaks caught: {violations:?}"
    );
    let codes: Vec<&str> = violations.iter().map(|v| v.code.as_str()).collect();
    assert!(codes.contains(&"traitor_identity_leaked"));
    assert!(codes.contains(&"private_contract_leaked"));
    assert!(codes.contains(&"exact_suspicion_leaked"));
    assert!(codes.contains(&"json_contract_id_leaked"));
}

#[test]
fn secret_token_never_exposed_even_after_reveal() {
    let mut director = make_director(0x4567, DEFAULT_LOOT_HEIST_PCT);
    let _ = director
        .trigger_mid_boss_heel_turn(true)
        .expect("heel turn fires");
    assert!(director.is_revealed());
    assert!(director.verify_all_views_redacted().is_empty());

    let traitor = director.authoritative_traitor();
    let view = director.redact_for_seat(traitor);
    let leaks = audit_view_zero_leak(&view, traitor, "unused", "raccoon-", true);
    assert!(
        leaks.is_empty(),
        "secret token prefix must never serialize into view: {leaks:?}"
    );
}

#[test]
fn hidden_contract_vault_skim_triggers_once() {
    let mut contract = DefectionContract {
        contract_id: "c-skim".to_owned(),
        kind: DefectionContractKind::VaultSkimTarget { required_gold: 25 },
        bonus_heist_pct_points: 5,
        completed: false,
        triggered_turn: None,
    };

    assert!(
        contract
            .evaluate_trigger(ContractProgress {
                turn: 1,
                skimmed_gold: 20,
                boss_damage_dealt: 10,
                suspicion: 10,
                personal_gold: 70,
                heel_turn_firing: false,
            })
            .is_none()
    );

    let ev = contract
        .evaluate_trigger(ContractProgress {
            turn: 2,
            skimmed_gold: 25,
            boss_damage_dealt: 10,
            suspicion: 15,
            personal_gold: 75,
            heel_turn_firing: false,
        })
        .expect("contract triggers at exact target");
    assert_eq!(ev.kind_label, "vault_skim_target");
    assert_eq!(ev.turn, 2);
    assert_eq!(ev.bonus_heist_pct_points, 5);
    assert!(contract.completed);

    // Must not double-trigger.
    assert!(
        contract
            .evaluate_trigger(ContractProgress {
                turn: 3,
                skimmed_gold: 40,
                boss_damage_dealt: 10,
                suspicion: 20,
                personal_gold: 90,
                heel_turn_firing: false,
            })
            .is_none()
    );
}

#[test]
fn hidden_contract_boss_sabotage_triggers_with_low_damage() {
    let mut contract = DefectionContract {
        contract_id: "c-sabotage".to_owned(),
        kind: DefectionContractKind::BossSabotage {
            max_boss_damage_ceiling: 30,
            min_turns_elapsed: 2,
        },
        bonus_heist_pct_points: 6,
        completed: false,
        triggered_turn: None,
    };

    assert!(
        contract
            .evaluate_trigger(ContractProgress {
                turn: 1,
                skimmed_gold: 0,
                boss_damage_dealt: 10,
                suspicion: 0,
                personal_gold: 50,
                heel_turn_firing: false,
            })
            .is_none()
    );

    let ev = contract
        .evaluate_trigger(ContractProgress {
            turn: 2,
            skimmed_gold: 0,
            boss_damage_dealt: 25,
            suspicion: 0,
            personal_gold: 50,
            heel_turn_firing: false,
        })
        .expect("sabotage triggers on turn 2");
    assert_eq!(ev.kind_label, "boss_sabotage");
    assert_eq!(ev.bonus_heist_pct_points, 6);
}

#[test]
fn hidden_contract_suspicion_shadow_requires_heel_turn_below_cap() {
    let mut contract = DefectionContract {
        contract_id: "c-shadow".to_owned(),
        kind: DefectionContractKind::SuspicionShadow { max_suspicion: 65 },
        bonus_heist_pct_points: 8,
        completed: false,
        triggered_turn: None,
    };

    assert!(
        contract
            .evaluate_trigger(ContractProgress {
                turn: 2,
                skimmed_gold: 10,
                boss_damage_dealt: 20,
                suspicion: 30,
                personal_gold: 60,
                heel_turn_firing: false,
            })
            .is_none()
    );

    assert!(
        contract
            .evaluate_trigger(ContractProgress {
                turn: 2,
                skimmed_gold: 10,
                boss_damage_dealt: 20,
                suspicion: 70,
                personal_gold: 60,
                heel_turn_firing: true,
            })
            .is_none()
    );

    let ev = contract
        .evaluate_trigger(ContractProgress {
            turn: 2,
            skimmed_gold: 10,
            boss_damage_dealt: 20,
            suspicion: 65,
            personal_gold: 60,
            heel_turn_firing: true,
        })
        .expect("shadow contract fires on heel turn at exact cap");
    assert_eq!(ev.kind_label, "suspicion_shadow");
}

#[test]
fn hidden_contract_extraction_stash_triggers_at_threshold() {
    let mut contract = DefectionContract {
        contract_id: "c-stash".to_owned(),
        kind: DefectionContractKind::ExtractionStash { target_stash: 80 },
        bonus_heist_pct_points: 7,
        completed: false,
        triggered_turn: None,
    };

    assert!(
        contract
            .evaluate_trigger(ContractProgress {
                turn: 1,
                skimmed_gold: 25,
                boss_damage_dealt: 5,
                suspicion: 12,
                personal_gold: 79,
                heel_turn_firing: false,
            })
            .is_none()
    );

    let ev = contract
        .evaluate_trigger(ContractProgress {
            turn: 2,
            skimmed_gold: 30,
            boss_damage_dealt: 5,
            suspicion: 15,
            personal_gold: 80,
            heel_turn_firing: false,
        })
        .expect("stash contract fires at threshold");
    assert_eq!(ev.kind_label, "extraction_stash");
}

#[test]
fn mid_boss_heel_turn_rejects_early_unforced_trigger() {
    let mut director = make_director(0x5678, DEFAULT_LOOT_HEIST_PCT);
    let err = director
        .trigger_mid_boss_heel_turn(false)
        .expect_err("cannot trigger unforced before mid-boss threshold");
    assert!(matches!(
        err,
        DirectorError::HeelTurnThresholdNotReached { .. }
    ));
    assert!(!director.is_revealed());
    assert_eq!(director.music_phase(), MusicPhase::CoOpRaid);
}

#[test]
fn mid_boss_heel_turn_emits_monotonic_audio_shift_chain() {
    let mut director = make_director(0x6789, DEFAULT_LOOT_HEIST_PCT);
    assert_eq!(director.music_phase(), MusicPhase::CoOpRaid);
    assert_eq!(director.audio_cues()[0].cue_id, CUE_COOP_RAID_STEM);

    // Chip boss down past the 55% HP threshold to auto-trigger Heel-Turn.
    let target_dmg = u32::try_from(director.boss_hp() / 2 + 10).unwrap_or(100);
    let (_, maybe_cue) = director
        .execute_coop_turn(&[(PlayerId(1), target_dmg)], 0)
        .expect("turn drops boss past mid-boss threshold");

    let heel_cue = maybe_cue.expect("Heel-Turn audio shift cue must fire");
    assert_eq!(heel_cue.from, MusicPhase::CoOpRaid);
    assert_eq!(heel_cue.to, MusicPhase::HeelTurnBetrayal);
    assert_eq!(heel_cue.cue_id, CUE_HEEL_TURN_SHIFT);
    assert_eq!(
        heel_cue.stinger_cue_id.as_deref(),
        Some(BETRAYAL_STINGER_CUE)
    );
    assert_eq!(director.music_phase(), MusicPhase::HeelTurnBetrayal);

    let final_cue = director
        .enter_final_heist()
        .expect("transitions to FinalHeist");
    assert_eq!(final_cue.from, MusicPhase::HeelTurnBetrayal);
    assert_eq!(final_cue.to, MusicPhase::FinalHeist);
    assert_eq!(final_cue.cue_id, CUE_FINAL_HEIST_SHIFT);
    assert_eq!(director.audio_cues().len(), 3);
}

#[test]
fn music_phase_transition_monotonicity_enforced() {
    assert!(MusicPhase::CoOpRaid.can_transition_to(MusicPhase::HeelTurnBetrayal));
    assert!(MusicPhase::HeelTurnBetrayal.can_transition_to(MusicPhase::FinalHeist));
    assert!(!MusicPhase::CoOpRaid.can_transition_to(MusicPhase::FinalHeist));
    assert!(!MusicPhase::FinalHeist.can_transition_to(MusicPhase::CoOpRaid));
    assert!(!MusicPhase::HeelTurnBetrayal.can_transition_to(MusicPhase::CoOpRaid));

    let mut director = make_director(0x789a, DEFAULT_LOOT_HEIST_PCT);
    let err = director
        .enter_final_heist()
        .expect_err("cannot skip directly to FinalHeist");
    assert!(matches!(err, DirectorError::InvalidPhase { .. }));
}

#[test]
fn suspicion_threshold_100_auto_unmasks_traitor() {
    let mut director = RaccoonBetrayalDirector::new_1v3(
        "test-raid-unmask",
        0x89ab,
        "Stellaron Trash-Lord",
        DEFAULT_BASE_BOSS_HP,
        DEFAULT_SEAT_STARTING_GOLD,
        200,
        DEFAULT_LOOT_HEIST_PCT,
    )
    .expect("valid 1v3 director");
    let _ = director.start_raid().expect("raid starts cleanly");
    let traitor = director.authoritative_traitor();
    let initial_pool = director.initial_gold_pool();

    // Skim 100 -> +50 suspicion (still hidden).
    let (_, _, cue1) = director
        .perform_covert_skim(traitor, 100)
        .expect("first large skim");
    assert!(cue1.is_none());
    assert!(!director.is_revealed());
    assert_eq!(director.suspicion_score(traitor), 50);
    assert_eq!(director.total_gold_in_circulation(), initial_pool);

    // Second skim of 100 drives suspicion to 100 and auto-triggers Heel-Turn.
    let (_, _, cue2) = director
        .perform_covert_skim(traitor, 100)
        .expect("second skim triggers auto-unmask");
    assert!(cue2.is_some());
    assert!(director.is_revealed());
    assert_eq!(director.suspicion_score(traitor), 100);
    assert_eq!(director.music_phase(), MusicPhase::HeelTurnBetrayal);
    assert_eq!(director.total_gold_in_circulation(), initial_pool);
}

#[test]
fn non_traitor_covert_skim_fails_closed() {
    let mut director = make_director(0x9abc, DEFAULT_LOOT_HEIST_PCT);
    let innocent = director.living_loyalists()[0];
    let err = director
        .perform_covert_skim(innocent, 10)
        .expect_err("loyalist cannot perform covert skim");
    assert!(matches!(err, DirectorError::UnauthorizedCovertAction(_)));
}

#[test]
fn conservation_verified_on_coop_victory() {
    let mut director = make_director(0xabcd, DEFAULT_LOOT_HEIST_PCT);
    let initial_pool = director.initial_gold_pool();
    let traitor = director.authoritative_traitor();
    let loyalists = director.living_loyalists();

    let _ = director
        .perform_covert_skim(traitor, 20)
        .expect("skim before reveal");
    let _ = director
        .trigger_mid_boss_heel_turn(true)
        .expect("heel turn");
    let _ = director.enter_final_heist().expect("final heist");

    let _ = director
        .resolve_combat_attack_seat(loyalists[0], traitor, 20)
        .expect("hit 1");
    let _ = director
        .resolve_combat_attack_seat(loyalists[1], traitor, 25)
        .expect("killing blow");
    let remaining = u32::try_from(director.boss_hp().max(1)).unwrap_or(1);
    let _ = director
        .resolve_combat_attack_boss(loyalists[2], remaining)
        .expect("boss kill");

    let ledger = director.settle().expect("coop settlement");
    assert_eq!(ledger.outcome, DirectorOutcome::CoOpVictory);
    assert!(ledger.conservation_verified);
    assert_eq!(ledger.distributed_gold, initial_pool);
    assert_eq!(ledger.boss_retained_gold, 0);
    assert_eq!(ledger.distributed_shards, ledger.initial_shards_pool);
    assert_eq!(ledger.boss_retained_shards, 0);
}

#[test]
fn conservation_verified_on_traitor_heist_victory() {
    let mut director = make_director(0xbcde, 55);
    let initial_pool = director.initial_gold_pool();
    let traitor = director.authoritative_traitor();
    let loyalists = director.living_loyalists();

    let _ = director
        .trigger_mid_boss_heel_turn(true)
        .expect("heel turn");
    let _ = director.enter_final_heist().expect("final heist");

    for loyalist in loyalists {
        let _ = director
            .resolve_combat_attack_seat(traitor, loyalist, 50)
            .expect("traitor knocks out loyalist");
    }

    let ledger = director.settle().expect("traitor victory settlement");
    assert_eq!(ledger.outcome, DirectorOutcome::TraitorHeistVictory);
    assert!(ledger.conservation_verified);
    assert_eq!(ledger.distributed_gold, initial_pool);
    assert_eq!(ledger.boss_retained_gold, 0);
    assert_eq!(ledger.distributed_shards, ledger.initial_shards_pool);
    assert_eq!(ledger.boss_retained_shards, 0);
}

#[test]
fn conservation_verified_on_double_loss_boss_wipe() {
    let mut director = make_director(0xcdef, 45);
    let initial_pool = director.initial_gold_pool();

    let _ = director
        .trigger_mid_boss_heel_turn(true)
        .expect("heel turn");
    let _ = director.resolve_boss_aoe(100).expect("boss wipes table");

    let ledger = director.settle().expect("boss wipe settlement");
    assert_eq!(ledger.outcome, DirectorOutcome::DoubleLossBossWipe);
    assert!(ledger.conservation_verified);
    assert_eq!(
        ledger.distributed_gold + ledger.boss_retained_gold,
        initial_pool
    );
    assert!(ledger.boss_retained_gold > 0);
    assert_eq!(ledger.distributed_shards, 0);
    assert_eq!(ledger.boss_retained_shards, ledger.initial_shards_pool);
}

#[test]
fn emergency_vote_failed_quorum_adds_minor_chaos_without_gold_transfer() {
    let mut director = make_director(0x1111, DEFAULT_LOOT_HEIST_PCT);
    let initial_pool = director.initial_gold_pool();
    let traitor = director.authoritative_traitor();
    let loyalists = director.living_loyalists();

    let res = director
        .call_emergency_vote(
            loyalists[0],
            traitor,
            &[
                (loyalists[0], true),
                (loyalists[1], false),
                (loyalists[2], false),
                (traitor, false),
            ],
        )
        .expect("vote resolves");

    assert_eq!(res.outcome, VoteOutcome::FailedNoQuorum);
    assert_eq!(res.penalty_gold_transferred, 0);
    assert_eq!(res.chaos_delta, 2);
    assert!(!director.is_revealed());
    assert_eq!(director.total_gold_in_circulation(), initial_pool);
}

#[test]
fn emergency_vote_true_reveal_penalizes_traitor_and_shifts_audio() {
    let mut director = make_director(0x2222, DEFAULT_LOOT_HEIST_PCT);
    let initial_pool = director.initial_gold_pool();
    let traitor = director.authoritative_traitor();
    let loyalists = director.living_loyalists();

    let res = director
        .call_emergency_vote(
            loyalists[0],
            traitor,
            &[
                (loyalists[0], true),
                (loyalists[1], true),
                (loyalists[2], true),
                (traitor, false),
            ],
        )
        .expect("vote exposes traitor");

    assert_eq!(res.outcome, VoteOutcome::TraitorRevealedAndPenalized);
    assert_eq!(res.penalty_gold_transferred, TRUE_VOTE_BOUNTY_SEIZE_GOLD);
    assert!(res.audio_cue_emitted.is_some());
    assert!(director.is_revealed());
    assert_eq!(director.music_phase(), MusicPhase::HeelTurnBetrayal);
    assert_eq!(director.total_gold_in_circulation(), initial_pool);
}

#[test]
fn emergency_vote_false_kick_transfers_conserved_restitution_and_adds_chaos() {
    let mut director = make_director(0x3333, DEFAULT_LOOT_HEIST_PCT);
    let initial_pool = director.initial_gold_pool();
    let loyalists = director.living_loyalists();
    let caller = loyalists[0];
    let innocent = loyalists[1];
    let before_innocent = director.redact_for_seat(innocent).seats[&innocent].personal_gold;
    let before_caller = director.redact_for_seat(caller).seats[&caller].personal_gold;

    let res = director
        .call_emergency_vote(
            caller,
            innocent,
            &[
                (caller, true),
                (loyalists[2], true),
                (director.authoritative_traitor(), true),
                (innocent, false),
            ],
        )
        .expect("false vote resolves");

    assert_eq!(res.outcome, VoteOutcome::InnocentFalselyKicked);
    assert_eq!(res.penalty_gold_transferred, FALSE_VOTE_PENALTY_GOLD);
    assert!(res.chaos_delta > 0);
    assert!(director.chaos_meter() >= res.chaos_delta);
    assert_eq!(director.total_gold_in_circulation(), initial_pool);

    let after_innocent = director.redact_for_seat(innocent).seats[&innocent].personal_gold;
    let after_caller = director.redact_for_seat(caller).seats[&caller].personal_gold;
    assert_eq!(after_innocent, before_innocent + FALSE_VOTE_PENALTY_GOLD);
    assert_eq!(after_caller, before_caller - FALSE_VOTE_PENALTY_GOLD);
}

#[test]
fn emergency_vote_rejects_self_duplicate_and_empty_ballots() {
    let mut director = make_director(0x4444, DEFAULT_LOOT_HEIST_PCT);
    let loyalists = director.living_loyalists();

    assert!(matches!(
        director.call_emergency_vote(loyalists[0], loyalists[0], &[(loyalists[1], true)]),
        Err(DirectorError::SelfVoteTarget(_))
    ));
    assert!(matches!(
        director.call_emergency_vote(
            loyalists[0],
            loyalists[1],
            &[(loyalists[0], true), (loyalists[0], false)],
        ),
        Err(DirectorError::DuplicateBallot(_))
    ));
    assert!(matches!(
        director.call_emergency_vote(loyalists[0], loyalists[1], &[]),
        Err(DirectorError::EmptyBallots)
    ));
}

#[test]
fn invalid_heist_pct_rejected_fail_closed() {
    assert!(matches!(
        RaccoonBetrayalDirector::new_1v3("bad-low", 1, "Boss", 120, 50, 100, 34),
        Err(DirectorError::InvalidLootHeistPct { pct: 34 })
    ));
    assert!(matches!(
        RaccoonBetrayalDirector::new_1v3("bad-high", 1, "Boss", 120, 50, 100, 61),
        Err(DirectorError::InvalidLootHeistPct { pct: 61 })
    ));
}

#[test]
fn revealed_traitor_containment_vote_deals_damage_and_preserves_gold() {
    let mut director = make_director(0x5555, DEFAULT_LOOT_HEIST_PCT);
    let initial_pool = director.initial_gold_pool();
    let traitor = director.authoritative_traitor();
    let loyalists = director.living_loyalists();

    let _ = director
        .trigger_mid_boss_heel_turn(true)
        .expect("heel turn");
    let before_hp = director.redact_for_seat(loyalists[0]).seats[&traitor].hp;
    let res = director
        .call_emergency_vote(
            loyalists[0],
            traitor,
            &[
                (loyalists[0], true),
                (loyalists[1], true),
                (loyalists[2], true),
                (traitor, false),
            ],
        )
        .expect("containment vote passes");
    assert_eq!(res.outcome, VoteOutcome::TraitorContained);
    let after_hp = director.redact_for_seat(loyalists[0]).seats[&traitor].hp;
    assert!(after_hp < before_hp);
    assert_eq!(director.total_gold_in_circulation(), initial_pool);
}

#[test]
fn fairness_soak_200_raids_zero_violations_and_deterministic() {
    let report_a = run_fairness_soak(DEFAULT_SOAK_SEED, SOAK_RAID_COUNT);
    let report_b = run_fairness_soak(DEFAULT_SOAK_SEED, SOAK_RAID_COUNT);

    assert_eq!(report_a, report_b, "soak must be 100% deterministic");
    assert_eq!(report_a.raid_count, 200);
    assert_eq!(
        report_a.coop_wins + report_a.traitor_heist_wins + report_a.double_losses,
        200
    );
    assert_eq!(
        report_a.conservation_violations, 0,
        "must have zero integer conservation violations"
    );
    assert_eq!(
        report_a.redaction_violations, 0,
        "must have zero fog-of-war redaction leaks"
    );
    assert!(report_a.traitor_win_rate_bps >= 2_000 && report_a.traitor_win_rate_bps <= 5_500);
    assert!(report_a.coop_win_rate_bps >= 2_500 && report_a.coop_win_rate_bps <= 6_500);
    assert!(report_a.average_reveal_turn_x100 > 0);
    assert_eq!(report_a.heel_turns_emitted, 200);
    assert!(report_a.votes_called > 0);
    assert!(report_a.contracts_triggered > 0);
}

#[test]
fn showcase_api_returns_verified_deterministic_json() {
    let report = run_raccoon_betrayal_director_showcase();
    assert_eq!(report.schema_version, 1);
    assert!(report.all_invariants_passed);
    assert!(report.sample_conservation_verified);
    assert_eq!(report.sample_redaction_violations, 0);
    assert_eq!(report.soak_summary.raid_count, 200);
    assert_eq!(report.soak_summary.conservation_violations, 0);
    assert_eq!(report.soak_summary.redaction_violations, 0);
    assert_eq!(report.music_progression.len(), 3);

    let json = run_raccoon_betrayal_director_showcase_json();
    let json2 = run_raccoon_betrayal_director_showcase_json();
    assert_eq!(json, json2);
    assert!(json.contains("aha-heel-turn-betrayal-shift"));
    assert!(json.contains("bgm-final-heist-climax"));
}
