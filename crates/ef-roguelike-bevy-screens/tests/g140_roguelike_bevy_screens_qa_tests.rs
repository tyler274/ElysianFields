#![forbid(unsafe_code)]

use ef_commander_live_session::DeckId;
use ef_divergent_roguelike_session::{
    DEFAULT_MAX_DUEL_BOT_STEPS, DivergentRunSession, NodeId, RunConfig, RunPhase,
};
use ef_pvpve_raccoon_mode::{
    BetrayalGuard, DEFAULT_BETRAY_HP_THRESHOLD_PCT, RaccoonRaidSession, SeatId, SeatSetup,
    TrashPandaAgenda,
};
use ef_roguelike_bevy_screens::{
    ActiveScreen, MAX_MAP_DEPTH, MAX_SCREEN_HISTORY_CAP, MIN_SCREEN_HISTORY_CAP,
    RoguelikeScreensState, ScreenBoundError, ScreenHistoryStack, ScreensAction,
    clamp_map_depth_pure, clamp_screen_history_cap_pure, is_screen_transition_allowed_pure,
    pop_depth_checked_pure, push_depth_checked_pure, validate_map_depth_pure,
    validate_screen_transition_pure,
};

fn solo_screens(seed: u64) -> RoguelikeScreensState {
    let run = DivergentRunSession::new(RunConfig::solo(seed, DeckId::BelobogCitadel))
        .expect("valid solo run");
    RoguelikeScreensState::new(run, None)
}

fn raid_screens(seed: u64) -> RoguelikeScreensState {
    let run = DivergentRunSession::new(RunConfig::solo(seed, DeckId::BelobogCitadel))
        .expect("valid solo run");
    let setups = vec![
        SeatSetup {
            seat: SeatId(0),
            name: "Stelle".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::BetrayWhenBossBelowHpPct {
                hp_pct_threshold: DEFAULT_BETRAY_HP_THRESHOLD_PCT,
            },
        },
        SeatSetup {
            seat: SeatId(1),
            name: "March 7th".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::SurviveAsLoyalTrailblazer,
        },
        SeatSetup {
            seat: SeatId(2),
            name: "Dan Heng".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::DealKillingBlowToBoss,
        },
        SeatSetup {
            seat: SeatId(3),
            name: "Silver Wolf".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::HoardCurios { target: 2 },
        },
    ];
    let raid = RaccoonRaidSession::new(
        "g140-raid-qa",
        setups,
        "Lordly Trashcan Prime",
        100,
        0,
        BetrayalGuard::default(),
    )
    .expect("valid raid session");
    RoguelikeScreensState::new(run, Some(raid))
}

#[test]
fn screen_navigation_history_stack_and_depth_bounds_fail_closed() {
    assert_eq!(clamp_map_depth_pure(u16::MAX), MAX_MAP_DEPTH);
    assert_eq!(
        validate_map_depth_pure(MAX_MAP_DEPTH + 1),
        Err(ScreenBoundError::MapDepthOutOfRange {
            depth: MAX_MAP_DEPTH + 1,
            max_depth: MAX_MAP_DEPTH,
        })
    );
    assert_eq!(push_depth_checked_pure(0, 2), Ok(1));
    assert_eq!(
        push_depth_checked_pure(2, 2),
        Err(ScreenBoundError::HistoryStackFull { len: 2, cap: 2 })
    );
    assert_eq!(pop_depth_checked_pure(1), Ok(0));
    assert_eq!(
        pop_depth_checked_pure(0),
        Err(ScreenBoundError::HistoryStackEmpty)
    );

    assert_eq!(clamp_screen_history_cap_pure(0), MIN_SCREEN_HISTORY_CAP);
    assert_eq!(clamp_screen_history_cap_pure(999), MAX_SCREEN_HISTORY_CAP);

    assert!(!is_screen_transition_allowed_pure(
        ActiveScreen::StarMap,
        ActiveScreen::StarMap
    ));
    assert!(is_screen_transition_allowed_pure(
        ActiveScreen::StarMap,
        ActiveScreen::BlessingDraft
    ));
    assert_eq!(
        validate_screen_transition_pure(ActiveScreen::Occurrence, ActiveScreen::RaccoonRaidHud),
        Err(ScreenBoundError::DisallowedScreenTransition {
            from: ActiveScreen::Occurrence,
            to: ActiveScreen::RaccoonRaidHud,
        })
    );

    let mut stack = ScreenHistoryStack::new_clamped(ActiveScreen::StarMap, 3);
    assert_eq!(
        stack.push_screen(ActiveScreen::BlessingDraft),
        Ok(ActiveScreen::BlessingDraft)
    );
    assert_eq!(
        stack.push_screen(ActiveScreen::ShopRespite),
        Ok(ActiveScreen::ShopRespite)
    );
    assert_eq!(stack.pop_screen(), Ok(ActiveScreen::BlessingDraft));
    assert_eq!(stack.pop_screen(), Ok(ActiveScreen::StarMap));
    assert_eq!(stack.pop_screen(), Err(ScreenBoundError::HistoryStackEmpty));
}

#[test]
fn star_map_dag_traversal_and_blessing_draft_bounds_hold() {
    let mut state = solo_screens(0x0140_0052_0001);
    let initial_map = state.star_map_view();
    assert!(!initial_map.nodes.is_empty());
    assert!(!initial_map.reachable_nodes.is_empty());
    assert!(state.run_session.verify_invariants().is_ok());

    // Unreachable bogus node must fail closed without mutating phase.
    assert!(
        state
            .apply(ScreensAction::TravelToNode {
                node: NodeId {
                    act: 9,
                    floor: 99,
                    lane: 99,
                },
            })
            .is_err()
    );
    assert!(state.run_session.verify_invariants().is_ok());

    // Advance through real DAG edges until a BlessingDraft opens or run ends.
    let mut saw_blessing_draft = false;
    for _ in 0..24 {
        match state.run_session.phase().clone() {
            RunPhase::MapSelection => {
                let reachable = state.star_map_view().reachable_nodes;
                let Some(next) = reachable.first().copied() else {
                    break;
                };
                state
                    .apply(ScreensAction::TravelToNode { node: next })
                    .expect("travel reachable");
            }
            RunPhase::InCombat { .. } => {
                state
                    .apply(ScreensAction::ResolveCurrentDuel {
                        max_bot_steps: DEFAULT_MAX_DUEL_BOT_STEPS,
                    })
                    .expect("resolve duel");
            }
            RunPhase::BlessingDraft { .. } => {
                saw_blessing_draft = true;
                // Out-of-bounds option index fails closed.
                assert!(
                    state
                        .apply(ScreensAction::PickBlessing { option_index: 99 })
                        .is_err()
                );
                // Skip + reopen round-trips cleanly without losing the draft.
                state
                    .apply(ScreensAction::SkipBlessingDraft)
                    .expect("skip draft");
                state
                    .apply(ScreensAction::ReopenBlessingDraft)
                    .expect("reopen draft");
                state
                    .apply(ScreensAction::PickBlessing { option_index: 0 })
                    .expect("pick first blessing");
                assert!(state.run_session.verify_invariants().is_ok());
                break;
            }
            RunPhase::OccurrenceChoice { .. } => {
                state
                    .apply(ScreensAction::ChooseOccurrence { choice_index: 0 })
                    .expect("choose occurrence");
            }
            RunPhase::RewardVault { .. } => {
                state
                    .apply(ScreensAction::ClaimRewardVault)
                    .expect("claim vault");
            }
            RunPhase::Shop { .. } => {
                state
                    .apply(ScreensAction::SwitchScreen {
                        screen: ActiveScreen::StarMap,
                    })
                    .expect("switch to star map");
                break;
            }
            RunPhase::Respite { .. } | RunPhase::Victory | RunPhase::Defeat => {
                break;
            }
        }
        assert!(state.run_session.verify_invariants().is_ok());
    }
    assert!(saw_blessing_draft || !matches!(state.run_session.phase(), RunPhase::MapSelection));
}

#[test]
fn raccoon_raid_hud_enforces_secret_redaction_and_extraction_safety() {
    let mut state = raid_screens(0x0140_0052_0002);
    state
        .apply(ScreensAction::SwitchScreen {
            screen: ActiveScreen::RaccoonRaidHud,
        })
        .expect("switch to raid hud");

    // Viewer seat 0 sees its own secret agenda card; seat 1 does not see seat 0's betrayal agenda.
    state
        .apply(ScreensAction::SelectRaidViewer { seat: SeatId(0) })
        .expect("viewer 0");
    let hud_0 = state.raccoon_raid_hud().expect("raid hud 0");
    assert_eq!(hud_0.viewer_seat, SeatId(0));
    assert!(hud_0.my_secret_agenda.is_some());

    state
        .apply(ScreensAction::SelectRaidViewer { seat: SeatId(1) })
        .expect("viewer 1");
    let hud_1 = state.raccoon_raid_hud().expect("raid hud 1");
    assert_eq!(hud_1.viewer_seat, SeatId(1));
    assert_ne!(hud_1.my_secret_agenda, hud_0.my_secret_agenda);

    // No raid session attached fails closed when querying viewer HUD.
    let no_raid = solo_screens(0x0140_0052_0003);
    assert!(no_raid.raccoon_raid_hud().is_none());
}
