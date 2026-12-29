//! Headless Bevy `0.20.1` `App::new()` Schedule Frame-Step QA Harness for the Desktop
//! `ef-arena-bevy-gui` client.
//!
//! Boots `MinimalPlugins` + `StatesPlugin` + [`ArenaBevyGuiPlugin`] directly on `App::new()`,
//! drives real `app.update()` schedule ticks across every primary screen (`MainMenu`,
//! `Deckbuilder`, `Lobby`, `LiveTabletop`, `MatchSummary`) and every requested Desktop All-Modes
//! Hub tab (`DraftSealed`, `ReplayTheater`, `ExpansionPacks`, `CosmeticsPlaymats`,
//! `MatchmakerAndLadder`, `DeckVaultAndGoldfish`, `QuestsMastery`, `SideboardBo3`,
//! `BoardPresetsAndZones`, `SpectatorHud`), and verifies:
//! - zero panics across full frame-step scripts,
//! - deterministic FNV-1a state digest stability across identical action scripts,
//! - strict per-seat Smart Auto-Pass isolation and Full Control override,
//! - clean reset/shutdown back to `MainMenu` across repeated match cycles.

use std::time::{Duration, Instant};

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::state::app::StatesPlugin;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaBevyGuiPlugin, ArenaBevyScreenState, ArenaButtonAction, ArenaFullSuiteResource,
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, ArenaPolishResource, ArenaScreenMarker,
    DesktopHubTab, DesktopModeHubResource,
};
use ef_arena_board_presets::{BrowsableZone, CameraPreset};
use ef_arena_gui_state::ArenaScreen;
use ef_draft_sealed_gui_ux::LimitedMode;
use ef_replay_match_theater::PerspectiveMode;
use ef_sideboard_bo3_ux::PlayDrawChoice;
use ef_stack_trigger_ux::{
    LegalMovesSummary, PhaseId as StackPhaseId, PriorityHoldMode, SeatId as StackSeatId,
};
use ef_turn_phase_cinema_ux::{AutoPassMode, EmoteKind, PhaseRailStep};
use ef_voice_emote_director::VoiceEventKind;

const DEFAULT_SEED: u64 = 0x0074_D35C_BEEF;

/// Ordered list of all 10 Desktop All-Modes Hub tabs exercised by the harness.
const ALL_HUB_TABS: [DesktopHubTab; 10] = [
    DesktopHubTab::DraftSealed,
    DesktopHubTab::ReplayTheater,
    DesktopHubTab::ExpansionPacks,
    DesktopHubTab::CosmeticsPlaymats,
    DesktopHubTab::MatchmakerAndLadder,
    DesktopHubTab::DeckVaultAndGoldfish,
    DesktopHubTab::QuestsMastery,
    DesktopHubTab::SideboardBo3,
    DesktopHubTab::BoardPresetsAndZones,
    DesktopHubTab::SpectatorHud,
];

/// Simple deterministic FNV-1a 64-bit hasher for cross-run state digest verification.
struct Fnv1a64(u64);

impl Fnv1a64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;

    const fn new() -> Self {
        Self(Self::OFFSET_BASIS)
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
    }

    fn write_u64(&mut self, val: u64) {
        self.write_bytes(&val.to_le_bytes());
    }

    fn write_usize(&mut self, val: usize) {
        self.write_u64(val as u64);
    }

    fn write_bool(&mut self, val: bool) {
        self.write_bytes(&[u8::from(val)]);
    }

    fn write_str(&mut self, s: &str) {
        self.write_usize(s.len());
        self.write_bytes(s.as_bytes());
    }

    const fn finish(self) -> u64 {
        self.0
    }
}

/// Boots a real headless Bevy `0.20.1` `App::new()` with `MinimalPlugins`, `StatesPlugin`,
/// and [`ArenaBevyGuiPlugin`].
fn boot_headless_app(seed: u64) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        ArenaBevyGuiPlugin::new(ArenaGuiLaunchConfig::SoloVsBots {
            player_name: "Stelle".to_owned(),
            deck_id: "astral-express".to_owned(),
            seed,
        }),
    ));
    // Bind any host lobby pod to an ephemeral OS port so parallel test runs never collide.
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .gui
        .join_form
        .server_address = "127.0.0.1:0".to_owned();
    app.finish();
    app.cleanup();
    step_frames(&mut app, 2);
    app
}

/// Advances the Bevy schedule by `frames` real `app.update()` ticks.
fn step_frames(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

/// Simulates pressing a rendered Bevy UI button matching `predicate` and steps 2 frames.
fn click_button(app: &mut App, predicate: impl Fn(&ArenaButtonAction) -> bool) -> bool {
    let entity = {
        let world = app.world_mut();
        let mut query = world.query::<(Entity, &ArenaButtonAction)>();
        query
            .iter(world)
            .find(|(_, action)| predicate(action))
            .map(|(entity, _)| entity)
    };
    let Some(entity) = entity else {
        return false;
    };
    app.world_mut().entity_mut(entity).insert(Pressed);
    step_frames(app, 2);
    true
}

fn collect_all_ui_text(app: &mut App) -> String {
    let world = app.world_mut();
    let mut query = world.query::<&Text>();
    query
        .iter(world)
        .map(|t| t.0.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn active_screen_markers(app: &mut App) -> Vec<ArenaScreen> {
    let world = app.world_mut();
    let mut query = world.query::<&ArenaScreenMarker>();
    query.iter(world).map(|m| m.0).collect()
}

fn assert_screen(app: &mut App, expected: ArenaScreen) {
    let gui_screen = app.world().resource::<ArenaGuiSessionResource>().gui.screen;
    assert_eq!(gui_screen, expected, "session gui.screen mismatch");
    let markers = active_screen_markers(app);
    assert_eq!(
        markers,
        vec![expected],
        "expected exactly one ArenaScreenMarker({expected:?})"
    );
}

/// Waits for an asynchronous loopback TCP pod event by calling `poll_network_events()`
/// directly without advancing `session.ticks`, keeping frame counts and state digests
/// deterministic across runs.
fn wait_for_network_state(
    app: &mut App,
    timeout: Duration,
    predicate: impl Fn(&ArenaGuiSessionResource) -> bool,
) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        {
            let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
            let _ = session.poll_network_events();
            if predicate(&session) {
                return true;
            }
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Computes a deterministic digest of all key semantic resources across the Desktop GUI client.
fn compute_state_digest(app: &App) -> u64 {
    let mut h = Fnv1a64::new();

    let session = app.world().resource::<ArenaGuiSessionResource>();
    h.write_u64(session.ticks);
    h.write_str(&format!("{:?}", session.gui.screen));
    h.write_usize(session.gui.toasts.len());
    h.write_bool(session.rule0_panel_open);

    let hub = app.world().resource::<DesktopModeHubResource>();
    h.write_str(&format!("{:?}", hub.active_tab));

    let polish = app.world().resource::<ArenaPolishResource>();
    h.write_usize(polish.total_audio_cues_dispatched as usize);
    h.write_usize(polish.combat.attackers().len());
    h.write_usize(polish.replay.current_frame());
    h.write_str(&format!("{:?}", polish.replay.perspective()));
    h.write_str(&format!("{:?}", polish.limited_mode));
    h.write_str(&format!("{:?}", polish.cinema.phase_rail.auto_pass_mode(0)));
    for step in PhaseRailStep::ALL {
        h.write_bool(polish.cinema.phase_rail.is_stop_pinned(0, step));
    }
    h.write_bool(polish.audio.config().accessibility.muted);

    let suite = app.world().resource::<ArenaFullSuiteResource>();
    for seat in 0..4u8 {
        h.write_bool(suite.auto_pass_when_no_legal_moves(seat));
        h.write_str(&format!("{:?}", suite.seat_prefs[usize::from(seat)].mode()));
    }
    h.write_usize(suite.stack_priority.stack_len());
    h.write_str(&suite.search_query);
    h.write_usize(suite.last_search_result.matches.len());
    h.write_usize(suite.matched_pod_count);
    h.write_usize(suite.deck_vault.deck_count());
    h.write_str(&format!("{:?}", suite.board_presets.preset()));
    h.write_u64(suite.spectator_hud.delay_ticks());
    h.write_bool(suite.spectator_hud.is_caster_live_enabled());
    h.write_usize(suite.spectator_hud.bookmarks().len());
    h.write_str(&format!("{:?}", suite.cosmetics_profile));
    h.write_str(&format!(
        "{:?}",
        suite.voice_director.config().distribution_profile
    ));
    h.write_str(&suite.sideboard.formatted_timer());

    h.finish()
}

/// Runs the complete scripted walkthrough across every screen and hub tab, returning
/// step-by-step deterministic digests captured at each milestone checkpoint.
fn run_full_frame_step_script(seed: u64) -> Vec<(&'static str, u64)> {
    let mut app = boot_headless_app(seed);
    let mut digests = Vec::new();

    // 1. MainMenu
    assert_screen(&mut app, ArenaScreen::MainMenu);
    step_frames(&mut app, 3);
    digests.push(("main_menu", compute_state_digest(&app)));

    // 2. Deckbuilder (Scryfall query filter + Upgrade Advisor)
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::OpenDeckbuilder
    }));
    assert_screen(&mut app, ArenaScreen::Deckbuilder);
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73ApplySearchQuery("t:creature mv<=3".to_owned())
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .search_query,
        "t:creature mv<=3"
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishAdvisorSnapshotBaseline
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishAdvisorRunAudit
    }));
    let db_ui = collect_all_ui_text(&mut app);
    assert!(db_ui.contains("Scryfall Search:"));
    assert!(db_ui.contains("Deck Upgrade Advisor & Revision Diff Changelog"));
    step_frames(&mut app, 2);
    digests.push(("deckbuilder", compute_state_digest(&app)));

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::CloseDeckbuilder
    }));
    assert_screen(&mut app, ArenaScreen::MainMenu);

    // 3. Lobby (with Rule-0 Editor toggle, format preset, and apply)
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HostPod
    }));
    // Wait for the embedded loopback TCP pod server handshake without stepping extra frames.
    assert!(
        wait_for_network_state(&mut app, Duration::from_secs(2), |s| {
            s.reconnect_token.is_some()
        }),
        "timed out waiting for embedded HostPod Connected event"
    );
    step_frames(&mut app, 2);
    let after_host = app.world().resource::<ArenaGuiSessionResource>().gui.screen;
    assert_eq!(after_host, ArenaScreen::MultiplayerLobby);
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleRule0Panel
    }));
    assert!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .rule0_panel_open
    );
    assert!(click_button(&mut app, |a| {
        matches!(a, ArenaButtonAction::Rule0SelectFormat(_))
    }));
    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::Rule0Apply
    )));
    // Wait for the loopback RulesetUpdated -> RULE0_SYNC toast without stepping extra frames.
    assert!(
        wait_for_network_state(&mut app, Duration::from_secs(2), |s| {
            s.gui.toasts.iter().any(|t| t.code == "RULE0_SYNC")
        }),
        "timed out waiting for embedded HostPod RULE0_SYNC event"
    );
    step_frames(&mut app, 2);
    digests.push(("lobby_rule0", compute_state_digest(&app)));

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ReturnToMenu
    }));
    assert_screen(&mut app, ArenaScreen::MainMenu);

    // 4. All 10 requested Desktop All-Modes Hub tabs
    for tab in ALL_HUB_TABS {
        assert!(
            click_button(&mut app, |a| *a == ArenaButtonAction::HubOpenTab(tab)),
            "failed to open hub tab {tab:?}"
        );
        assert_eq!(
            app.world().resource::<DesktopModeHubResource>().active_tab,
            tab
        );
        step_frames(&mut app, 2);

        match tab {
            DesktopHubTab::DraftSealed => {
                assert!(collect_all_ui_text(&mut app).contains("Limited Arena"));
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::PolishLimitedSwitchMode(LimitedMode::SealedPool)
                }));
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::PolishSealedSuggestLands
                }));
            }
            DesktopHubTab::ReplayTheater => {
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::PolishReplayStepForward
                }));
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::PolishReplaySetPerspective(PerspectiveMode::Omniscient)
                }));
            }
            DesktopHubTab::ExpansionPacks => {
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::PolishSelectPackFilter(Some("EFX".to_owned()))
                }));
                assert!(collect_all_ui_text(&mut app).contains("EFX"));
            }
            DesktopHubTab::CosmeticsPlaymats => {
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73FidgetBoardPet
                }));
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73ToggleCosmeticsCommercial
                }));
            }
            DesktopHubTab::MatchmakerAndLadder => {
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73SelectQueueBracket(4)
                }));
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73EnqueueAndFormPod
                }));
            }
            DesktopHubTab::DeckVaultAndGoldfish => {
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73VaultCreateDemoDeck
                }));
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73VaultRunGoldfish
                }));
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73VaultDeleteSelected
                }));
            }
            DesktopHubTab::QuestsMastery => {
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73RecordDemoProgression
                }));
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73ClaimReadyRewards
                }));
            }
            DesktopHubTab::SideboardBo3 => {
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73SideboardSwapDemo
                }));
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73SideboardUndo
                }));
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73SideboardReset
                }));
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73SideboardTickTimer(15_000)
                }));
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73SideboardPlayDraw(PlayDrawChoice::Play)
                }));
            }
            DesktopHubTab::BoardPresetsAndZones => {
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73SetBoardPreset(CameraPreset::SpectatorBroadcast)
                }));
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73SetZoneBrowser(BrowsableZone::Graveyard)
                }));
            }
            DesktopHubTab::SpectatorHud => {
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73SetSpectatorDelay(120)
                }));
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73ToggleSpectatorCasterLive
                }));
                assert!(click_button(&mut app, |a| {
                    *a == ArenaButtonAction::G73AddSpectatorBookmark
                }));
            }
            _ => unreachable!("unexpected hub tab in ALL_HUB_TABS"),
        }

        step_frames(&mut app, 2);
        digests.push(("hub_tab", compute_state_digest(&app)));
    }

    // Close hub overlay before entering tabletop.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::None)
    }));
    assert_eq!(
        app.world().resource::<DesktopModeHubResource>().active_tab,
        DesktopHubTab::None
    );

    // 5. Tabletop (Smart Auto-Pass ON/OFF + Full Control + 11-step Phase Rail +
    //    HSR Emotes + Combat Arrows + Politics + Voice Quips)
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PlaySoloVsBots
    }));
    assert!(click_button(&mut app, |a| *a == ArenaButtonAction::KeepHand));
    assert_screen(&mut app, ArenaScreen::LiveTabletop);
    step_frames(&mut app, 2);
    // Open collapsible G80.3 Tools drawer to access Full Control, Phase Rail, Emotes, Politics, and Quips.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleTabletopDrawer
    }));

    // Smart Auto-Pass defaults ON for all 4 seats.
    for seat in 0..4u8 {
        assert!(
            app.world()
                .resource::<ArenaFullSuiteResource>()
                .auto_pass_when_no_legal_moves(seat)
        );
    }
    // Toggle OFF Seat 0 and verify Seats 1-3 remain ON.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73ToggleAutoPass(StackSeatId(0))
    }));
    {
        let suite = app.world().resource::<ArenaFullSuiteResource>();
        assert!(!suite.auto_pass_when_no_legal_moves(0));
        assert!(suite.auto_pass_when_no_legal_moves(1));
        assert!(suite.auto_pass_when_no_legal_moves(2));
        assert!(suite.auto_pass_when_no_legal_moves(3));
    }
    // Toggle back ON, then enable Full Control override.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73ToggleAutoPass(StackSeatId(0))
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73ToggleFullControl(StackSeatId(0))
    }));
    assert_eq!(
        app.world().resource::<ArenaFullSuiteResource>().seat_prefs[0].mode(),
        PriorityHoldMode::HoldFullControl
    );

    // 11-step Phase Rail: verify every step is pinnable and cycle AutoPassMode.
    assert_eq!(PhaseRailStep::ALL.len(), 11);
    for step in PhaseRailStep::ALL {
        assert!(
            click_button(&mut app, |a| {
                *a == ArenaButtonAction::PolishTogglePhasePin(step)
            }),
            "missing PhaseRailStep button for {step:?}"
        );
        assert!(
            app.world()
                .resource::<ArenaPolishResource>()
                .cinema
                .phase_rail
                .is_stop_pinned(0, step)
        );
    }
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishCycleAutoPass
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaPolishResource>()
            .cinema
            .phase_rail
            .auto_pass_mode(0),
        AutoPassMode::PassUntilResponse
    );

    // HSR Emotes
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishToggleEmoteWheel
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishSendEmote(EmoteKind::RulesAreMadeToBeBroken)
    }));
    assert!(collect_all_ui_text(&mut app).contains("[P1 Emote]"));

    // Combat Arrows
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishCombatClear
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishCombatAttackAll
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishCombatAutoBlock
    }));

    // Politics HUD
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishTogglePoliticsPanel
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishProposeDemoTruce
    }));
    assert!(collect_all_ui_text(&mut app).contains("Commander Politics HUD"));

    // Voice Quips
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73TriggerVoice(VoiceEventKind::CommanderCast)
    }));
    assert!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .last_voice_decision
            .is_some()
    );

    step_frames(&mut app, 3);
    digests.push(("tabletop", compute_state_digest(&app)));

    // 6. Clean shutdown / reset back to MainMenu
    assert!(click_button(&mut app, |a| *a == ArenaButtonAction::Concede));
    assert_screen(&mut app, ArenaScreen::MatchSummary);
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ReturnToMenu
    }));
    assert_screen(&mut app, ArenaScreen::MainMenu);
    step_frames(&mut app, 2);
    digests.push(("shutdown_reset", compute_state_digest(&app)));

    assert_eq!(
        *app.world()
            .resource::<bevy::state::state::State<ArenaBevyScreenState>>()
            .get(),
        ArenaBevyScreenState::MainMenu
    );

    digests
}

#[test]
fn frame_harness_covers_every_screen_and_hub_tab_without_panic() {
    let digests = run_full_frame_step_script(DEFAULT_SEED);
    assert!(!digests.is_empty());
    assert_eq!(digests.first().map(|(label, _)| *label), Some("main_menu"));
    assert_eq!(
        digests.last().map(|(label, _)| *label),
        Some("shutdown_reset")
    );
}

#[test]
fn frame_harness_deterministic_digest_across_identical_scripts() {
    let run_a = run_full_frame_step_script(DEFAULT_SEED);
    let run_b = run_full_frame_step_script(DEFAULT_SEED);
    assert_eq!(run_a.len(), run_b.len(), "checkpoint count drifted");
    for ((label_a, digest_a), (label_b, digest_b)) in run_a.iter().zip(run_b.iter()) {
        assert_eq!(label_a, label_b);
        assert_eq!(
            digest_a, digest_b,
            "deterministic state digest mismatch at checkpoint {label_a}"
        );
    }
}

#[test]
fn frame_harness_per_seat_smart_auto_pass_and_clean_reset() {
    let mut app = boot_headless_app(DEFAULT_SEED ^ 0x55AA);

    // Cycle through two full matches to verify clean reset and zero leaked state.
    for cycle in 0..2 {
        assert!(click_button(&mut app, |a| {
            *a == ArenaButtonAction::PlaySoloVsBots
        }));
        assert!(click_button(&mut app, |a| *a == ArenaButtonAction::KeepHand));
        assert_screen(&mut app, ArenaScreen::LiveTabletop);

        if cycle == 0 {
            let no_moves = LegalMovesSummary::default();
            let has_instant = LegalMovesSummary {
                castable_spells: 1,
                ..LegalMovesSummary::default()
            };

            // Toggle Smart Auto-Pass per seat independently.
            let mut suite = app.world_mut().resource_mut::<ArenaFullSuiteResource>();
            assert!(suite.auto_pass_when_no_legal_moves(0));
            assert!(suite.auto_pass_when_no_legal_moves(1));
            assert!(suite.auto_pass_when_no_legal_moves(2));
            assert!(suite.auto_pass_when_no_legal_moves(3));

            suite.toggle_auto_pass_when_no_legal_moves(1);
            assert!(suite.auto_pass_when_no_legal_moves(0));
            assert!(!suite.auto_pass_when_no_legal_moves(1));
            assert!(suite.auto_pass_when_no_legal_moves(2));
            assert!(suite.auto_pass_when_no_legal_moves(3));

            // Seat 0 auto-passes, Seat 1 holds priority even with no legal moves.
            assert!(suite.evaluate_seat_auto_pass(0, false, &no_moves));
            assert!(!suite.evaluate_seat_auto_pass(1, false, &no_moves));
            assert!(!suite.evaluate_seat_auto_pass(2, false, &has_instant));
            assert!(suite.evaluate_seat_auto_pass(3, false, &no_moves));

            let next = suite.evaluate_next_priority_seat(
                0,
                [false; 4],
                [no_moves, no_moves, has_instant, no_moves],
            );
            assert_eq!(next, Some(StackSeatId(1)));

            // Step stop on Seat 2 does not bleed into Seat 0 or Seat 3.
            assert!(suite.toggle_step_stop(2, StackPhaseId::DeclareAttackers));
            assert!(
                suite.seat_prefs[2].has_phase_stop(StackSeatId(2), StackPhaseId::DeclareAttackers)
            );
            assert!(
                !suite.seat_prefs[0].has_phase_stop(StackSeatId(0), StackPhaseId::DeclareAttackers)
            );
            assert!(
                !suite.seat_prefs[3].has_phase_stop(StackSeatId(3), StackPhaseId::DeclareAttackers)
            );

            // Restore Seat 1 Smart Auto-Pass ON.
            suite.toggle_auto_pass_when_no_legal_moves(1);
            assert!(suite.auto_pass_when_no_legal_moves(1));
        }

        step_frames(&mut app, 2);
        assert!(click_button(&mut app, |a| *a == ArenaButtonAction::Concede));
        assert_screen(&mut app, ArenaScreen::MatchSummary);
        assert!(click_button(&mut app, |a| {
            *a == ArenaButtonAction::ReturnToMenu
        }));
        assert_screen(&mut app, ArenaScreen::MainMenu);
    }
}
