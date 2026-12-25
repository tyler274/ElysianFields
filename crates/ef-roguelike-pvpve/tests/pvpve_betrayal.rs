//! Integration tests for the headless PvPvE Trashy Raccoon betrayal layer.

use ef_mtg_rules::PlayerId;
use ef_roguelike_core::NodeId;
use ef_roguelike_pvpve::{
    Allegiance, BETRAYAL_STINGER_CUE, BetrayalLobbyRule, BetrayalMode, BossStatus,
    DEFAULT_EXTRACTION_STASH_TARGET, FALSE_ACCUSATION_CHAOS_DELTA, FALSE_ACCUSATION_COMPENSATION,
    PvPvEError, PvPvEEvent, PvPvEOutcome, PvPvERaidState, RaccoonAction, RedactedAllegianceView,
    SuspicionTier, TRUE_ACCUSATION_BOUNTY, redact_pvpve_for_seat,
};

fn p(id: u32) -> PlayerId {
    PlayerId(id)
}

fn enabled_raid(
    extraction_stash_target: u32,
    max_syndicate_size: usize,
    shared_loot_gold: u32,
    loyalist_squad_hp: u32,
) -> PvPvERaidState {
    PvPvERaidState::new(
        BetrayalLobbyRule::PvPvEBetrayalEnabled {
            extraction_stash_target,
            max_syndicate_size,
        },
        [p(1), p(2), p(3), p(4)],
        shared_loot_gold,
        loyalist_squad_hp,
    )
}

#[test]
fn pure_coop_only_fails_closed_on_every_betrayal_action() {
    let mut state = PvPvERaidState::new(
        BetrayalLobbyRule::PureCoOpOnly,
        [p(1), p(2), p(3), p(4)],
        100,
        40,
    );

    let actions = vec![
        RaccoonAction::EnterCovertRaccoon,
        RaccoonAction::RummageTrashcan {
            node_id: NodeId(1),
            seed_roll: 7,
        },
        RaccoonAction::SkimSharedLoot { amount: 10 },
        RaccoonAction::SlipNegativeCurio {
            victim: p(2),
            curio_id: "void-grease-vial".to_owned(),
        },
        RaccoonAction::TriggerOvertBetrayal {
            mode: BetrayalMode::SoloHeist,
        },
        RaccoonAction::AcceptSyndicate { inviter: p(2) },
        RaccoonAction::AccuseSeat { suspect: p(2) },
        RaccoonAction::AttemptDumpsterExtraction,
    ];

    for action in actions {
        assert_eq!(
            state.apply_action(p(1), action),
            Err(PvPvEError::BetrayalDisabled)
        );
    }
    assert_eq!(state.loyalist_seats().len(), 4);
    assert!(state.raccoon_seats().is_empty());
    assert!(state.emitted_cues.is_empty());
}

#[test]
fn covert_actions_build_suspicion_and_auto_unmask_at_100_with_stinger() {
    let mut state = enabled_raid(DEFAULT_EXTRACTION_STASH_TARGET, 2, 120, 40);

    let enter_events = state
        .apply_action(p(2), RaccoonAction::EnterCovertRaccoon)
        .expect("enter covert");
    assert_eq!(
        enter_events,
        vec![PvPvEEvent::EnteredCovert { player: p(2) }]
    );
    assert_eq!(state.loyalist_seats(), vec![p(1), p(2), p(3), p(4)]);

    let skim_events = state
        .apply_action(p(2), RaccoonAction::SkimSharedLoot { amount: 60 })
        .expect("skim shared loot");
    assert_eq!(state.shared_loot_gold, 60);
    assert!(matches!(
        skim_events.as_slice(),
        [PvPvEEvent::SharedLootSkimmed {
            player,
            amount: 60,
            suspicion_delta: 30,
            new_suspicion: 30,
        }] if *player == p(2)
    ));

    let plant_events = state
        .apply_action(
            p(2),
            RaccoonAction::SlipNegativeCurio {
                victim: p(3),
                curio_id: "bent-express-ticket".to_owned(),
            },
        )
        .expect("slip negative curio");
    assert_eq!(
        state.planted_curios,
        vec![(p(3), "bent-express-ticket".to_owned())]
    );
    assert!(matches!(
        plant_events.as_slice(),
        [PvPvEEvent::NegativeCurioPlanted {
            suspicion_delta: 30,
            new_suspicion: 60,
            ..
        }]
    ));

    // Rummage repeatedly until suspicion reaches 100 and triggers auto-unmask.
    let mut saw_unmask = false;
    let mut saw_stinger = false;
    for step in 0..4u64 {
        if matches!(
            state.seats.get(&p(2)),
            Some(Allegiance::OvertRaccoon { .. })
        ) {
            break;
        }
        let events = state
            .apply_action(
                p(2),
                RaccoonAction::RummageTrashcan {
                    node_id: NodeId(10 + u32::try_from(step).expect("small step")),
                    seed_roll: 42 + step,
                },
            )
            .expect("rummage");
        for event in events {
            if matches!(
                event,
                PvPvEEvent::RaccoonUnmasked {
                    player,
                    by_accuser: None,
                    mode: BetrayalMode::SoloHeist,
                    ..
                } if player == p(2)
            ) {
                saw_unmask = true;
            }
            if matches!(
                &event,
                PvPvEEvent::Stage3dCue { cue_id } if cue_id == BETRAYAL_STINGER_CUE
            ) {
                saw_stinger = true;
            }
        }
    }

    assert!(saw_unmask, "expected auto-unmask at suspicion >= 100");
    assert!(saw_stinger, "expected betrayal stinger cue on auto-unmask");
    assert_eq!(state.raccoon_seats(), vec![p(2)]);
    assert_eq!(state.loyalist_seats(), vec![p(1), p(3), p(4)]);
    assert_eq!(state.emitted_cues, vec![BETRAYAL_STINGER_CUE.to_owned()]);
}

#[test]
fn overt_betrayal_detaches_from_loyalists_enables_pvp_and_fires_stinger() {
    let mut state = enabled_raid(100, 2, 80, 35);

    assert!(!state.can_target_pvp(p(1), p(2)));
    assert!(!state.can_target_pvp(p(2), p(3)));

    let events = state
        .apply_action(
            p(2),
            RaccoonAction::TriggerOvertBetrayal {
                mode: BetrayalMode::SoloHeist,
            },
        )
        .expect("trigger overt betrayal");

    assert!(events.iter().any(|e| matches!(
        e,
        PvPvEEvent::OvertBetrayalTriggered {
            player,
            mode: BetrayalMode::SoloHeist,
            personal_hp: 35,
            ..
        } if *player == p(2)
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        PvPvEEvent::Stage3dCue { cue_id } if cue_id == BETRAYAL_STINGER_CUE
    )));
    assert_eq!(state.loyalist_seats(), vec![p(1), p(3), p(4)]);
    assert_eq!(state.raccoon_seats(), vec![p(2)]);

    // Loyalist <-> OvertRaccoon PvP targeting enabled; Loyalists still protected.
    assert!(state.can_target_pvp(p(1), p(2)));
    assert!(state.can_target_pvp(p(2), p(1)));
    assert!(!state.can_target_pvp(p(1), p(3)));

    // A second rival SoloHeist raccoon can target the first overt raccoon.
    state
        .apply_action(
            p(4),
            RaccoonAction::TriggerOvertBetrayal {
                mode: BetrayalMode::BossOpportunist,
            },
        )
        .expect("second overt betrayal");
    assert!(state.can_target_pvp(p(2), p(4)));
    assert!(state.can_target_pvp(p(4), p(2)));
    assert!(!state.can_target_pvp(p(2), p(2)));
}

#[test]
fn trash_syndicate_respects_max_size_and_blocks_friendly_fire() {
    let mut state = enabled_raid(100, 2, 100, 40);

    state
        .apply_action(
            p(1),
            RaccoonAction::TriggerOvertBetrayal {
                mode: BetrayalMode::FormTrashSyndicate,
            },
        )
        .expect("founder declares syndicate intent");
    let join_events = state
        .apply_action(p(2), RaccoonAction::AcceptSyndicate { inviter: p(1) })
        .expect("second raccoon joins syndicate");

    assert!(join_events.iter().any(|e| matches!(
        e,
        PvPvEEvent::SyndicateFormedOrJoined {
            syndicate_id: 1,
            inviter,
            member,
        } if *inviter == p(1) && *member == p(2)
    )));
    assert!(matches!(
        state.seats.get(&p(1)),
        Some(Allegiance::RaccoonSyndicate {
            syndicate_id: 1,
            ..
        })
    ));
    assert!(matches!(
        state.seats.get(&p(2)),
        Some(Allegiance::RaccoonSyndicate {
            syndicate_id: 1,
            ..
        })
    ));

    // Friendly fire inside the same syndicate is forbidden; Loyalists remain valid targets.
    assert!(!state.can_target_pvp(p(1), p(2)));
    assert!(!state.can_target_pvp(p(2), p(1)));
    assert!(state.can_target_pvp(p(1), p(3)));
    assert!(state.can_target_pvp(p(3), p(2)));

    // Third seat cannot exceed max_syndicate_size == 2.
    assert_eq!(
        state.apply_action(p(3), RaccoonAction::AcceptSyndicate { inviter: p(1) }),
        Err(PvPvEError::SyndicateFull {
            syndicate_id: 1,
            max_size: 2,
        })
    );
}

#[test]
fn true_vs_false_accusation_awards_bounty_or_compensation_and_chaos() {
    let mut state = enabled_raid(100, 2, 50, 40);
    state
        .apply_action(p(3), RaccoonAction::EnterCovertRaccoon)
        .expect("seat 3 enters covert");

    // Self-accusation fails cleanly.
    assert_eq!(
        state.apply_action(p(1), RaccoonAction::AccuseSeat { suspect: p(1) }),
        Err(PvPvEError::SelfAccusation(p(1)))
    );

    // False accusation against innocent seat 2 pays compensation and raises chaos.
    let false_events = state
        .apply_action(p(1), RaccoonAction::AccuseSeat { suspect: p(2) })
        .expect("false accusation resolves");
    assert_eq!(
        false_events,
        vec![PvPvEEvent::FalseAccusationPenalized {
            accuser: p(1),
            suspect: p(2),
            compensation_paid: FALSE_ACCUSATION_COMPENSATION,
            chaos_delta: FALSE_ACCUSATION_CHAOS_DELTA,
        }]
    );
    assert_eq!(state.table_compensation_paid, FALSE_ACCUSATION_COMPENSATION);
    assert_eq!(state.chaos_meter, FALSE_ACCUSATION_CHAOS_DELTA);
    assert_eq!(state.shared_loot_gold, 50 + FALSE_ACCUSATION_COMPENSATION);

    // True accusation against covert seat 3 unmasks them, fires stinger, awards bounty.
    let true_events = state
        .apply_action(p(1), RaccoonAction::AccuseSeat { suspect: p(3) })
        .expect("true accusation unmasks covert raccoon");
    assert!(true_events.iter().any(|e| matches!(
        e,
        PvPvEEvent::RaccoonUnmasked {
            player,
            by_accuser: Some(accuser),
            ..
        } if *player == p(3) && *accuser == p(1)
    )));
    assert!(true_events.iter().any(|e| matches!(
        e,
        PvPvEEvent::TrueAccusationRewarded {
            bounty_awarded: TRUE_ACCUSATION_BOUNTY,
            ..
        }
    )));
    assert!(true_events.iter().any(|e| matches!(
        e,
        PvPvEEvent::Stage3dCue { cue_id } if cue_id == BETRAYAL_STINGER_CUE
    )));
    assert_eq!(
        state.shared_loot_gold,
        50 + FALSE_ACCUSATION_COMPENSATION + TRUE_ACCUSATION_BOUNTY
    );
}

#[test]
fn dumpster_extraction_beats_loyalist_boss_and_wipe_outcomes() {
    // Heist victory path: covert skim to reach target, go overt, extract.
    let mut heist_state = enabled_raid(60, 2, 100, 40);
    heist_state
        .apply_action(p(2), RaccoonAction::EnterCovertRaccoon)
        .expect("enter covert");
    heist_state
        .apply_action(p(2), RaccoonAction::SkimSharedLoot { amount: 60 })
        .expect("skim 60 gold");
    heist_state
        .apply_action(
            p(2),
            RaccoonAction::TriggerOvertBetrayal {
                mode: BetrayalMode::SoloHeist,
            },
        )
        .expect("go overt");
    assert_eq!(
        heist_state.evaluate_outcome(BossStatus::Alive),
        PvPvEOutcome::Ongoing
    );

    let extract_events = heist_state
        .apply_action(p(2), RaccoonAction::AttemptDumpsterExtraction)
        .expect("dumpster extraction succeeds");
    assert_eq!(
        extract_events,
        vec![PvPvEEvent::DumpsterExtractionSucceeded {
            winners: vec![p(2)],
            stash_value: 60,
        }]
    );
    assert_eq!(
        heist_state.evaluate_outcome(BossStatus::Defeated),
        PvPvEOutcome::RaccoonHeistVictory {
            winners: vec![p(2)],
        }
    );

    // Loyalist victory path when boss falls before extraction.
    let loyalist_state = enabled_raid(100, 2, 100, 25);
    assert_eq!(
        loyalist_state.evaluate_outcome(BossStatus::Defeated),
        PvPvEOutcome::LoyalistVictory
    );

    // Boss wipe path when squad HP drops to zero.
    let wipe_state = enabled_raid(100, 2, 100, 0);
    assert_eq!(
        wipe_state.evaluate_outcome(BossStatus::Alive),
        PvPvEOutcome::BossWipeDefeat
    );
}

#[test]
fn syndicate_pools_stash_for_extraction_and_rejects_shortfall() {
    let mut state = enabled_raid(80, 2, 120, 40);

    state
        .apply_action(p(1), RaccoonAction::EnterCovertRaccoon)
        .expect("p1 covert");
    state
        .apply_action(p(1), RaccoonAction::SkimSharedLoot { amount: 40 })
        .expect("p1 skim 40");
    state
        .apply_action(
            p(1),
            RaccoonAction::TriggerOvertBetrayal {
                mode: BetrayalMode::FormTrashSyndicate,
            },
        )
        .expect("p1 open syndicate");

    // Solo stash 40 < required 80.
    assert_eq!(
        state.apply_action(p(1), RaccoonAction::AttemptDumpsterExtraction),
        Err(PvPvEError::InsufficientStash {
            current: 40,
            required: 80,
        })
    );

    // p2 skims 40 covertly and joins p1's syndicate -> pooled stash == 80!
    state
        .apply_action(p(2), RaccoonAction::EnterCovertRaccoon)
        .expect("p2 covert");
    state
        .apply_action(p(2), RaccoonAction::SkimSharedLoot { amount: 40 })
        .expect("p2 skim 40");
    state
        .apply_action(p(2), RaccoonAction::AcceptSyndicate { inviter: p(1) })
        .expect("p2 joins syndicate");

    let events = state
        .apply_action(p(2), RaccoonAction::AttemptDumpsterExtraction)
        .expect("syndicate extracts together");
    assert_eq!(
        events,
        vec![PvPvEEvent::DumpsterExtractionSucceeded {
            winners: vec![p(1), p(2)],
            stash_value: 80,
        }]
    );
}

#[test]
fn fog_of_war_redaction_hides_covert_details_from_loyalists() {
    let mut state = enabled_raid(100, 2, 120, 40);
    state
        .apply_action(p(2), RaccoonAction::EnterCovertRaccoon)
        .expect("p2 covert");
    state
        .apply_action(p(2), RaccoonAction::SkimSharedLoot { amount: 54 })
        .expect("p2 skim 54");
    state
        .apply_action(
            p(2),
            RaccoonAction::SlipNegativeCurio {
                victim: p(3),
                curio_id: "void-grease-vial".to_owned(),
            },
        )
        .expect("p2 plant curio on p3");

    // Loyalist seat 1 sees ONLY coarse suspicion tier; no covert variant, exact score, gold, or curios.
    let loyalist_view = redact_pvpve_for_seat(&state, p(1));
    assert_eq!(
        loyalist_view.seats.get(&p(2)),
        Some(&RedactedAllegianceView::LoyalistOrUnproven {
            suspicion_tier: SuspicionTier::Shifty,
        })
    );
    assert!(loyalist_view.own_planted_curios.is_empty());
    let loyalist_json = serde_json::to_string(&loyalist_view).expect("serialize loyalist view");
    assert!(!loyalist_json.contains("self_covert_raccoon"));
    assert!(!loyalist_json.contains("stolen_gold"));
    assert!(!loyalist_json.contains("contraband_curios"));
    assert!(!loyalist_json.contains("void-grease-vial"));

    // Victim seat 3 sees its own planted curio, still nothing covert about seat 2.
    let victim_view = redact_pvpve_for_seat(&state, p(3));
    assert_eq!(
        victim_view.own_planted_curios,
        vec!["void-grease-vial".to_owned()]
    );
    assert!(matches!(
        victim_view.seats.get(&p(2)),
        Some(RedactedAllegianceView::LoyalistOrUnproven { .. })
    ));

    // Covert raccoon seat 2 sees its exact covert state.
    let self_view = redact_pvpve_for_seat(&state, p(2));
    assert_eq!(
        self_view.seats.get(&p(2)),
        Some(&RedactedAllegianceView::SelfCovertRaccoon {
            suspicion: 57,
            suspicion_tier: SuspicionTier::Shifty,
            stolen_gold: 54,
            contraband_curios: Vec::new(),
        })
    );
}

#[test]
fn deterministic_serde_json_snapshot_roundtrip() {
    let mut state = enabled_raid(90, 2, 140, 38);
    state
        .apply_action(p(4), RaccoonAction::EnterCovertRaccoon)
        .expect("p4 covert");
    state
        .apply_action(
            p(4),
            RaccoonAction::RummageTrashcan {
                node_id: NodeId(3),
                seed_roll: 99,
            },
        )
        .expect("p4 rummage");
    state
        .apply_action(p(1), RaccoonAction::AccuseSeat { suspect: p(2) })
        .expect("false accusation");

    let json_a = state.to_snapshot_json().expect("serialize snapshot");
    let restored = PvPvERaidState::from_snapshot_json(&json_a).expect("deserialize snapshot");
    let json_b = restored.to_snapshot_json().expect("reserialize snapshot");

    assert_eq!(state, restored);
    assert_eq!(json_a, json_b);
}
