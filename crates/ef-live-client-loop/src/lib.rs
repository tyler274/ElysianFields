//! Unified headless client screen FSM and live playable session driver.
#![forbid(unsafe_code)]

pub mod client_tick_and_input_queue_bounds;
pub mod driver;
pub mod screen_fsm;

pub use client_tick_and_input_queue_bounds::{
    CLIENT_LOOP_BOUNDS_KANI_HARNESS_COUNT, ClientLoopBoundsError, DEFAULT_INPUT_QUEUE_CAP,
    FIXED_STEP_TICKS, FixedTimestepOutcome, FixedTimestepState, InputQueueRingState,
    MAX_ACCUMULATOR_TICKS, MAX_FIXED_STEP_TICKS, MAX_INPUT_QUEUE_CAP, MAX_STEPS_PER_FRAME,
    MIN_FIXED_STEP_TICKS, MIN_INPUT_QUEUE_CAP, advance_tick_sequence,
    check_tick_sequence_monotonic, clamp_accumulator_ticks, clamp_fixed_step_ticks,
    clamp_input_queue_cap, clamp_u32, clamp_u64, clamp_usize, step_fixed_timestep_pure,
};
pub use driver::{
    ClientFrameReport, CommanderLobbySmokeSummary, DEFAULT_FRAME_DELTA_TICKS,
    DeckbuilderSmokeSummary, LifecycleVerification, LiveClientDriver, LiveClientLoopReport,
    MetaProgressSmokeSummary, ModeSmokeSummary, PlayableSessionConfig, PvPvESmokeSummary,
    RoguelikeSmokeSummary, SpectatorSmokeSummary, StoryCampaignSmokeSummary,
    run_live_client_loop_showcase, run_live_client_loop_with_config,
};
pub use screen_fsm::{
    ActiveSessionKind, ClientError, ClientEvent, ClientScreen, ClientSessionState, MAX_DIAG_BYTES,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_state_starts_at_title_with_empty_history_and_nonzero_digest() {
        let state = ClientSessionState::new(42);
        assert_eq!(state.current_screen(), ClientScreen::Title);
        assert!(state.history().is_empty());
        assert_eq!(state.active_session(), ActiveSessionKind::None);
        assert!(!state.is_paused());
        assert!(!state.is_disconnected());
        assert_eq!(state.disconnect_reason(), None);
        assert_eq!(state.frame_index(), 0);
        assert_eq!(state.total_ticks(), 0);
        assert_eq!(state.transition_count(), 0);
        assert_eq!(state.seed(), 42);
        assert_ne!(state.digest(), 0);
    }

    #[test]
    fn navigate_to_non_match_screens_updates_history_and_pop_back_restores() {
        let mut state = ClientSessionState::new(1);
        for screen in [
            ClientScreen::Deckbuilder,
            ClientScreen::StoryCampaign,
            ClientScreen::RoguelikeRun,
            ClientScreen::PvPvERaid,
            ClientScreen::CommanderLobby,
            ClientScreen::SpectatorBroadcast,
            ClientScreen::MetaProgress,
        ] {
            state
                .apply(ClientEvent::NavigateTo { screen })
                .expect("non-match screen navigation should succeed");
            assert_eq!(state.current_screen(), screen);
        }

        // Navigating to the current screen is an idempotent no-op without duplicating history.
        let history_len_before = state.history().len();
        state
            .apply(ClientEvent::NavigateTo {
                screen: ClientScreen::MetaProgress,
            })
            .expect("same-screen navigate is valid");
        assert_eq!(state.history().len(), history_len_before);

        while !state.history().is_empty() {
            state.apply(ClientEvent::PopBack).expect("pop back");
        }
        assert_eq!(state.current_screen(), ClientScreen::Title);
        assert_eq!(
            state.apply(ClientEvent::PopBack),
            Err(ClientError::CannotPopFromTitle)
        );
    }

    #[test]
    fn direct_navigation_to_match_or_theater_without_session_is_rejected() {
        let mut state = ClientSessionState::new(7);
        let digest_before = state.digest();

        assert_eq!(
            state.apply(ClientEvent::NavigateTo {
                screen: ClientScreen::MatchTable,
            }),
            Err(ClientError::SessionRequired {
                screen: ClientScreen::MatchTable,
            })
        );
        assert_eq!(
            state.apply(ClientEvent::NavigateTo {
                screen: ClientScreen::Stage3dTheater,
            }),
            Err(ClientError::SessionRequired {
                screen: ClientScreen::Stage3dTheater,
            })
        );
        assert_eq!(state.current_screen(), ClientScreen::Title);
        assert_eq!(state.digest(), digest_before);
    }

    #[test]
    fn start_session_rejects_invalid_kind_and_screen_pairings() {
        let mut state = ClientSessionState::new(9);
        assert_eq!(
            state.apply(ClientEvent::StartSession {
                kind: ActiveSessionKind::None,
                target_screen: ClientScreen::Deckbuilder,
            }),
            Err(ClientError::InvalidSessionStart {
                kind: ActiveSessionKind::None,
                target_screen: ClientScreen::Deckbuilder,
            })
        );
        assert_eq!(
            state.apply(ClientEvent::StartSession {
                kind: ActiveSessionKind::Deckbuilder,
                target_screen: ClientScreen::Title,
            }),
            Err(ClientError::InvalidSessionStart {
                kind: ActiveSessionKind::Deckbuilder,
                target_screen: ClientScreen::Title,
            })
        );
        assert_eq!(
            state.apply(ClientEvent::StartSession {
                kind: ActiveSessionKind::Deckbuilder,
                target_screen: ClientScreen::MatchTable,
            }),
            Err(ClientError::InvalidSessionStart {
                kind: ActiveSessionKind::Deckbuilder,
                target_screen: ClientScreen::MatchTable,
            })
        );
        assert_eq!(
            state.apply(ClientEvent::StartSession {
                kind: ActiveSessionKind::MetaProgress,
                target_screen: ClientScreen::Stage3dTheater,
            }),
            Err(ClientError::InvalidSessionStart {
                kind: ActiveSessionKind::MetaProgress,
                target_screen: ClientScreen::Stage3dTheater,
            })
        );
    }

    #[test]
    fn match_capable_session_unlocks_match_table_and_stage3d_theater() {
        let mut state = ClientSessionState::new(11);
        state
            .apply(ClientEvent::StartSession {
                kind: ActiveSessionKind::StoryCampaign,
                target_screen: ClientScreen::StoryCampaign,
            })
            .expect("start story session");
        state
            .apply(ClientEvent::NavigateTo {
                screen: ClientScreen::MatchTable,
            })
            .expect("enter match table");
        state
            .apply(ClientEvent::NavigateTo {
                screen: ClientScreen::Stage3dTheater,
            })
            .expect("enter stage 3d theater");
        assert_eq!(state.current_screen(), ClientScreen::Stage3dTheater);
        assert_eq!(state.active_session(), ActiveSessionKind::StoryCampaign);
    }

    #[test]
    fn resume_session_requires_active_session_and_returns_to_home_screen() {
        let mut state = ClientSessionState::new(13);
        assert_eq!(
            state.apply(ClientEvent::ResumeSession),
            Err(ClientError::NoActiveSession)
        );

        state
            .apply(ClientEvent::StartSession {
                kind: ActiveSessionKind::RoguelikeRun,
                target_screen: ClientScreen::MatchTable,
            })
            .expect("start roguelike match");
        state.apply(ClientEvent::Pause).expect("pause");
        state
            .apply(ClientEvent::ResumeSession)
            .expect("resume session");
        assert_eq!(state.current_screen(), ClientScreen::RoguelikeRun);
        assert!(!state.is_paused());
    }

    #[test]
    fn pause_and_resume_lifecycle_blocks_stepping_and_rejects_duplicates() {
        let mut state = ClientSessionState::new(17);
        assert_eq!(
            state.apply(ClientEvent::ResumeFromPause),
            Err(ClientError::NotPaused)
        );
        state
            .apply(ClientEvent::StepFrame { delta_ticks: 16 })
            .expect("unpaused step succeeds");
        assert_eq!(state.frame_index(), 1);
        assert_eq!(state.total_ticks(), 16);

        state.apply(ClientEvent::Pause).expect("pause");
        assert_eq!(
            state.apply(ClientEvent::Pause),
            Err(ClientError::AlreadyPaused)
        );
        assert_eq!(
            state.apply(ClientEvent::StepFrame { delta_ticks: 16 }),
            Err(ClientError::StepWhilePaused { frame_index: 1 })
        );

        state
            .apply(ClientEvent::ResumeFromPause)
            .expect("resume from pause");
        state
            .apply(ClientEvent::StepFrame { delta_ticks: 32 })
            .expect("step after resume succeeds");
        assert_eq!(state.frame_index(), 2);
        assert_eq!(state.total_ticks(), 48);
    }

    #[test]
    fn disconnect_and_reconnect_lifecycle_gates_navigation_and_stepping() {
        let mut state = ClientSessionState::new(23);
        assert_eq!(
            state.apply(ClientEvent::Reconnect),
            Err(ClientError::NotDisconnected)
        );

        state
            .apply(ClientEvent::StartSession {
                kind: ActiveSessionKind::CommanderLobby,
                target_screen: ClientScreen::CommanderLobby,
            })
            .expect("start lobby");
        state
            .apply(ClientEvent::Disconnect {
                reason: "timeout".to_owned(),
            })
            .expect("disconnect");
        assert!(state.is_disconnected());
        assert_eq!(state.disconnect_reason(), Some("timeout"));

        assert_eq!(
            state.apply(ClientEvent::Disconnect {
                reason: "again".to_owned(),
            }),
            Err(ClientError::AlreadyDisconnected)
        );
        assert_eq!(
            state.apply(ClientEvent::NavigateTo {
                screen: ClientScreen::MetaProgress,
            }),
            Err(ClientError::InvalidScreenWhileDisconnected {
                screen: ClientScreen::MetaProgress,
            })
        );
        assert_eq!(
            state.apply(ClientEvent::StepFrame { delta_ticks: 10 }),
            Err(ClientError::StepWhileDisconnected { frame_index: 0 })
        );
        assert_eq!(
            state.apply(ClientEvent::PopBack),
            Err(ClientError::InvalidScreenWhileDisconnected {
                screen: ClientScreen::CommanderLobby,
            })
        );
        assert_eq!(
            state.apply(ClientEvent::StartSession {
                kind: ActiveSessionKind::Deckbuilder,
                target_screen: ClientScreen::Deckbuilder,
            }),
            Err(ClientError::InvalidScreenWhileDisconnected {
                screen: ClientScreen::Deckbuilder,
            })
        );
        assert_eq!(
            state.apply(ClientEvent::ResumeSession),
            Err(ClientError::InvalidScreenWhileDisconnected {
                screen: ClientScreen::CommanderLobby,
            })
        );

        state.apply(ClientEvent::Reconnect).expect("reconnect");
        assert!(!state.is_disconnected());
        assert_eq!(state.disconnect_reason(), None);
        state
            .apply(ClientEvent::StepFrame { delta_ticks: 10 })
            .expect("step after reconnect succeeds");
        assert_eq!(state.frame_index(), 1);
    }

    #[test]
    fn zero_frame_delta_is_rejected_without_mutating_state() {
        let mut state = ClientSessionState::new(31);
        let digest = state.digest();
        assert_eq!(
            state.apply(ClientEvent::StepFrame { delta_ticks: 0 }),
            Err(ClientError::ZeroFrameDelta)
        );
        assert_eq!(state.frame_index(), 0);
        assert_eq!(state.digest(), digest);
    }

    #[test]
    fn exit_to_title_clears_session_history_pause_and_disconnect() {
        let mut state = ClientSessionState::new(37);
        state
            .apply(ClientEvent::StartSession {
                kind: ActiveSessionKind::PvPvERaid,
                target_screen: ClientScreen::PvPvERaid,
            })
            .expect("start raid");
        state.apply(ClientEvent::Pause).expect("pause");
        state
            .apply(ClientEvent::Disconnect {
                reason: "link_lost".to_owned(),
            })
            .expect("disconnect");

        state
            .apply(ClientEvent::ExitToTitle)
            .expect("exit to title clears all flags");
        assert_eq!(state.current_screen(), ClientScreen::Title);
        assert_eq!(state.active_session(), ActiveSessionKind::None);
        assert!(state.history().is_empty());
        assert!(!state.is_paused());
        assert!(!state.is_disconnected());
        assert_eq!(state.disconnect_reason(), None);
    }

    #[test]
    fn client_screen_helpers_and_display_cover_all_ten_screens() {
        assert_eq!(ClientScreen::ALL.len(), 10);
        for screen in ClientScreen::ALL {
            assert_eq!(screen.to_string(), screen.as_str());
            assert!(!screen.as_str().is_empty());
        }
        assert!(ClientScreen::MatchTable.requires_active_session());
        assert!(ClientScreen::Stage3dTheater.requires_active_session());
        assert!(!ClientScreen::Title.requires_active_session());
        assert!(ClientScreen::StoryCampaign.is_gameplay_screen());
        assert!(!ClientScreen::Deckbuilder.is_gameplay_screen());
    }

    #[test]
    fn state_and_events_round_trip_through_serde_json() {
        let mut state = ClientSessionState::new(2026);
        state
            .apply(ClientEvent::StartSession {
                kind: ActiveSessionKind::RoguelikeRun,
                target_screen: ClientScreen::RoguelikeRun,
            })
            .expect("start run");
        state
            .apply(ClientEvent::StepFrame { delta_ticks: 16 })
            .expect("step frame");

        let json = serde_json::to_string(&state).expect("serialize state");
        let back: ClientSessionState = serde_json::from_str(&json).expect("deserialize state");
        assert_eq!(state, back);

        let event = ClientEvent::Disconnect {
            reason: "packet_loss".to_owned(),
        };
        let event_json = serde_json::to_string(&event).expect("serialize event");
        let event_back: ClientEvent = serde_json::from_str(&event_json).expect("deserialize event");
        assert_eq!(event, event_back);
    }

    #[test]
    fn driver_individual_mode_smokes_cover_all_eight_dependencies() {
        let mut driver = LiveClientDriver::new(PlayableSessionConfig {
            seed: 0xABCD_1234_5678_90EF,
            player_name: "March 7th".to_owned(),
            guidance_enabled: false,
        });

        let r1 = driver.run_deckbuilder_smoke().expect("deckbuilder smoke");
        assert_eq!(r1.screen, ClientScreen::Deckbuilder);
        let r2 = driver.run_story_campaign_smoke().expect("story smoke");
        assert_eq!(r2.screen, ClientScreen::StoryCampaign);
        let r3 = driver.run_roguelike_smoke().expect("roguelike smoke");
        assert_eq!(r3.screen, ClientScreen::RoguelikeRun);
        let r4 = driver.run_pvpve_smoke().expect("pvpve smoke");
        assert_eq!(r4.screen, ClientScreen::PvPvERaid);
        let r5 = driver.run_commander_lobby_smoke().expect("lobby smoke");
        assert_eq!(r5.screen, ClientScreen::CommanderLobby);
        let r6 = driver.run_match_table_smoke().expect("match table smoke");
        assert_eq!(r6.screen, ClientScreen::MatchTable);
        let r7 = driver.run_stage3d_theater_smoke().expect("theater smoke");
        assert_eq!(r7.screen, ClientScreen::Stage3dTheater);
        let r8 = driver
            .run_spectator_broadcast_smoke()
            .expect("spectator smoke");
        assert_eq!(r8.screen, ClientScreen::SpectatorBroadcast);
        let r9 = driver.run_meta_progress_smoke().expect("meta smoke");
        assert_eq!(r9.screen, ClientScreen::MetaProgress);

        assert!(driver.smoke_summary().all_verified());
        assert_eq!(driver.state().frame_index(), 9);
        assert!(driver.to_json().expect("driver json").contains("March 7th"));
    }

    #[test]
    fn showcase_report_visits_all_screens_and_verifies_all_modes() {
        let report = run_live_client_loop_showcase();
        assert!(report.lifecycle.all_modes_verified);
        assert!(report.lifecycle.pause_resume_verified);
        assert!(report.lifecycle.disconnect_reconnect_verified);
        assert!(report.total_frames >= 10);
        assert!(report.total_ticks >= report.total_frames * u64::from(DEFAULT_FRAME_DELTA_TICKS));
        for screen in ClientScreen::ALL {
            assert!(
                report.screens_visited.contains(&screen),
                "missing screen `{screen}` in showcase"
            );
        }
        assert_eq!(
            report.screens_visited.first().copied(),
            Some(ClientScreen::Title)
        );
        assert_eq!(
            report.screens_visited.last().copied(),
            Some(ClientScreen::Title)
        );

        let json = serde_json::to_string(&report).expect("serialize report");
        let back: LiveClientLoopReport = serde_json::from_str(&json).expect("deserialize report");
        assert_eq!(report, back);
    }

    #[test]
    fn identical_seeds_produce_bit_for_bit_identical_reports() {
        let cfg = PlayableSessionConfig {
            seed: 987_654_321,
            player_name: "Dan Heng".to_owned(),
            guidance_enabled: true,
        };
        let a = run_live_client_loop_with_config(cfg.clone()).expect("run a");
        let b = run_live_client_loop_with_config(cfg).expect("run b");
        assert_eq!(a, b);
        assert_eq!(a.final_digest, b.final_digest);
    }

    #[test]
    fn different_seeds_produce_divergent_digests() {
        let a = run_live_client_loop_with_config(PlayableSessionConfig {
            seed: 1001,
            player_name: "Stelle".to_owned(),
            guidance_enabled: true,
        })
        .expect("run a");
        let b = run_live_client_loop_with_config(PlayableSessionConfig {
            seed: 1002,
            player_name: "Stelle".to_owned(),
            guidance_enabled: true,
        })
        .expect("run b");
        assert_ne!(a.final_digest, b.final_digest);
        assert_ne!(
            a.smoke.roguelike.replay_digest,
            b.smoke.roguelike.replay_digest
        );
    }

    #[test]
    fn driver_match_table_smoke_fails_closed_without_match_session() {
        let mut driver = LiveClientDriver::new(PlayableSessionConfig::default());
        assert_eq!(
            driver.run_match_table_smoke(),
            Err(ClientError::SessionRequired {
                screen: ClientScreen::MatchTable,
            })
        );
        assert_eq!(driver.state().current_screen(), ClientScreen::Title);
        assert!(driver.frame_log().is_empty());
    }

    #[test]
    fn frame_log_records_monotonic_indices_and_consistent_digests() {
        let report = run_live_client_loop_showcase();
        assert!(!report.frames.is_empty());
        let mut prev_idx = 0u64;
        for frame in &report.frames {
            assert!(frame.frame_index >= prev_idx);
            assert_ne!(frame.digest, 0);
            prev_idx = frame.frame_index;
        }
        assert_eq!(
            report.frames.last().map(|f| f.frame_index),
            Some(report.total_frames)
        );
    }
}
