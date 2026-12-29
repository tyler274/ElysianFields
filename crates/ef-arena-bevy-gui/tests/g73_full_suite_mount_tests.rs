//! Integration tests for G73.2: Smart Auto-Pass (`auto_pass_when_no_legal_moves`, default ON,
//! strictly per-seat) + Full Control + all 10 `G67`-`G72` Arena crates mounted in
//! First-Class Desktop `ef-arena-bevy-gui`.

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaFullSuiteResource, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    DesktopHubTab, build_headless_arena_app,
};
use ef_arena_board_presets::{BrowsableZone, CameraPreset};
use ef_arena_gui_state::ArenaScreen;
use ef_cosmetics_playmats::DistributionProfile as CosmeticsProfile;
use ef_live_match_spectator_hud::TOTAL_WIN_PROB_BPS;
use ef_quests_mastery_pass::default_achievement_catalog;
use ef_sideboard_bo3_ux::{PlayDrawChoice, SIDEBOARD_TIMER_SECS};
use ef_stack_trigger_ux::{
    LegalMovesSummary, PhaseId as StackPhaseId, PriorityHoldMode, SeatId as StackSeatId,
};
use ef_voice_emote_director::{DistributionProfile as VoiceProfile, VoiceEventKind};

fn test_app() -> App {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: 0x0073_D35C,
    });
    app.update();
    app.update();
    app
}

fn enter_live_tabletop(app: &mut App) {
    assert!(click_button(app, |a| *a == ArenaButtonAction::PlaySoloVsBots));
    assert!(click_button(app, |a| *a == ArenaButtonAction::KeepHand));
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::LiveTabletop
    );
    // Open collapsible G80.3 Tools drawer so Smart Auto-Pass / Full Control / Stack / Quip strips are mounted.
    assert!(click_button(app, |a| {
        *a == ArenaButtonAction::ToggleTabletopDrawer
    }));
}

fn click_button(app: &mut App, predicate: impl Fn(&ArenaButtonAction) -> bool) -> bool {
    let entity = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &ArenaButtonAction)>();
        q.iter(world)
            .find(|(_, action)| predicate(action))
            .map(|(entity, _)| entity)
    };
    let Some(entity) = entity else {
        return false;
    };
    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    app.update();
    true
}

fn collect_all_ui_text(app: &mut App) -> String {
    let world = app.world_mut();
    let mut q = world.query::<&Text>();
    q.iter(world)
        .map(|t| t.0.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn g73_smart_auto_pass_defaults_on_and_is_strictly_per_seat() {
    let mut app = test_app();
    enter_live_tabletop(&mut app);

    {
        let suite = app.world().resource::<ArenaFullSuiteResource>();
        // Smart Auto-Pass defaults ON for all 4 seats.
        for seat in 0..4 {
            assert!(suite.auto_pass_when_no_legal_moves(seat));
        }

        // Seat 0 has zero meaningful moves -> auto-passes.
        let no_moves = LegalMovesSummary::default();
        assert!(suite.evaluate_seat_auto_pass(0, false, &no_moves));

        // Opponents (Seats 1-3) with legal options STILL receive priority!
        let has_instant = LegalMovesSummary {
            castable_spells: 1,
            ..LegalMovesSummary::default()
        };
        assert!(!suite.evaluate_seat_auto_pass(1, false, &has_instant));
        assert!(!suite.evaluate_seat_auto_pass(2, false, &has_instant));
        assert!(!suite.evaluate_seat_auto_pass(3, false, &has_instant));

        let next = suite.evaluate_next_priority_seat(
            0,
            [false; 4],
            [no_moves, has_instant, no_moves, no_moves],
        );
        assert_eq!(next, Some(StackSeatId(1)));

        // Pinned stop on Seat 0 overrides Smart Auto-Pass even with zero moves.
        assert!(!suite.evaluate_seat_auto_pass(0, true, &no_moves));
    }

    // Toggle Smart Auto-Pass OFF on Seat 0 via Live Tabletop button.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73ToggleAutoPass(StackSeatId(0))
    }));
    {
        let suite = app.world().resource::<ArenaFullSuiteResource>();
        assert!(!suite.auto_pass_when_no_legal_moves(0));
        // Seats 1-3 remain unaffected (still ON).
        assert!(suite.auto_pass_when_no_legal_moves(1));
        assert!(suite.auto_pass_when_no_legal_moves(2));
        assert!(suite.auto_pass_when_no_legal_moves(3));
        // With auto-pass OFF, Seat 0 holds priority even with zero moves.
        assert!(!suite.evaluate_seat_auto_pass(0, false, &LegalMovesSummary::default()));
    }

    // Toggle back ON, then verify Full Control overrides Smart Auto-Pass.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73ToggleAutoPass(StackSeatId(0))
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73ToggleFullControl(StackSeatId(0))
    }));
    {
        let suite = app.world().resource::<ArenaFullSuiteResource>();
        assert!(suite.auto_pass_when_no_legal_moves(0));
        assert_eq!(
            suite.seat_prefs[0].mode(),
            PriorityHoldMode::HoldFullControl
        );
        assert!(!suite.evaluate_seat_auto_pass(0, false, &LegalMovesSummary::default()));
    }

    // Verify step stop pin helper works per-seat.
    {
        let mut suite = app.world_mut().resource_mut::<ArenaFullSuiteResource>();
        assert!(suite.toggle_step_stop(2, StackPhaseId::DeclareAttackers));
        assert!(suite.seat_prefs[2].has_phase_stop(StackSeatId(2), StackPhaseId::DeclareAttackers));
        assert!(
            !suite.seat_prefs[0].has_phase_stop(StackSeatId(0), StackPhaseId::DeclareAttackers)
        );
    }
}

#[test]
fn g73_live_tabletop_stack_triggers_and_voice_quips() {
    let mut app = test_app();
    enter_live_tabletop(&mut app);

    let ui = collect_all_ui_text(&mut app);
    assert!(ui.contains("Smart Auto-Pass (Seat 1): ON"));

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73StackPushDemo
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .stack_priority
            .stack_len(),
        1
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73StackResolveTop
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .stack_priority
            .stack_len(),
        0
    );

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73TriggersEnqueueDemo
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .pending_trigger_count(0),
        2
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73TriggersFlush
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .stack_priority
            .stack_len(),
        2
    );

    // Voice quips + commercial gate toggle
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73TriggerVoice(VoiceEventKind::CommanderCast)
    }));
    assert!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .last_voice_decision
            .is_some()
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73ToggleVoiceCommercial
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .voice_director
            .config()
            .distribution_profile,
        VoiceProfile::Commercial
    );
}

#[test]
fn g73_cosmetics_matchmaker_vault_quests_sideboard_presets_and_spectator_tabs() {
    let mut app = test_app();

    // 1. Cosmetics & Playmats
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::CosmeticsPlaymats)
    }));
    {
        let suite = app.world().resource::<ArenaFullSuiteResource>();
        assert_eq!(suite.cosmetics_catalog.sleeves.len(), 12);
        assert_eq!(suite.cosmetics_catalog.playmats.len(), 7);
        assert_eq!(suite.cosmetics_catalog.card_styles.len(), 6);
    }
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73FidgetBoardPet
    }));
    assert!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .last_fidget_summary
            .is_some()
    );
    let profile_before = app
        .world()
        .resource::<ArenaFullSuiteResource>()
        .cosmetics_profile;
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73ToggleCosmeticsCommercial
    }));
    assert_ne!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .cosmetics_profile,
        profile_before
    );
    assert!(matches!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .cosmetics_profile,
        CosmeticsProfile::Commercial | CosmeticsProfile::NonCommercial
    ));

    // 2. Matchmaker & Elo Ladder
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::MatchmakerAndLadder)
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73SelectQueueBracket(4)
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73EnqueueAndFormPod
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73AdvanceTournamentRound
    }));
    assert!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .matched_pod_count
            >= 1
    );

    // 3. Deck Vault & Goldfish
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::DeckVaultAndGoldfish)
    }));
    let decks_before = app
        .world()
        .resource::<ArenaFullSuiteResource>()
        .deck_vault
        .deck_count();
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73VaultCreateDemoDeck
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .deck_vault
            .deck_count(),
        decks_before + 1
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73VaultRunGoldfish
    }));
    assert!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .last_goldfish_stats
            .is_some()
    );
    assert!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .last_gap_report
            .is_some()
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73VaultDeleteSelected
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .deck_vault
            .deck_count(),
        decks_before
    );

    // 4. Quests, 50-level Mastery & 18 Achievements
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::QuestsMastery)
    }));
    assert_eq!(default_achievement_catalog().len(), 18);
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73RecordDemoProgression
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73ClaimReadyRewards
    }));

    // 5. Bo3 Sideboard UX
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::SideboardBo3)
    }));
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
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .sideboard
            .formatted_timer(),
        format!("01:{:02}", (SIDEBOARD_TIMER_SECS - 15) % 60)
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73SideboardPlayDraw(PlayDrawChoice::Play)
    }));

    // 6. Board Presets, Zone Browser & 500-token grouping
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::BoardPresetsAndZones)
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73SetBoardPreset(CameraPreset::SpectatorBroadcast)
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .board_presets
            .preset(),
        CameraPreset::SpectatorBroadcast
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73SetZoneBrowser(BrowsableZone::Graveyard)
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .demo_500_token_total,
        500
    );

    // 7. Live Match Spectator HUD
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::SpectatorHud)
    }));
    let wp_sum: u32 = app
        .world()
        .resource::<ArenaFullSuiteResource>()
        .spectator_last_view
        .as_ref()
        .expect("seeded spectator frame exists")
        .win_probs
        .iter()
        .map(|w| u32::from(w.win_prob_bps))
        .sum();
    assert_eq!(wp_sum, u32::from(TOTAL_WIN_PROB_BPS));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73SetSpectatorDelay(120)
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .spectator_hud
            .delay_ticks(),
        120
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73ToggleSpectatorCasterLive
    }));
    assert!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .spectator_hud
            .is_caster_live_enabled()
    );
    let bms_before = app
        .world()
        .resource::<ArenaFullSuiteResource>()
        .spectator_hud
        .bookmarks()
        .len();
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73AddSpectatorBookmark
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .spectator_hud
            .bookmarks()
            .len(),
        bms_before + 1
    );
}

#[test]
fn g73_deckbuilder_scryfall_search_and_facets() {
    let mut app = test_app();
    assert!(click_button(&mut app, |a| *a == ArenaButtonAction::OpenDeckbuilder));
    let ui = collect_all_ui_text(&mut app);
    assert!(ui.contains("Scryfall Search:"));

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::G73ApplySearchQuery("t:creature mv<=3".to_owned())
    }));
    let suite = app.world().resource::<ArenaFullSuiteResource>();
    assert_eq!(suite.search_query, "t:creature mv<=3");
    assert!(suite.last_search_result.matches.len() <= suite.search_catalog.len());
}
