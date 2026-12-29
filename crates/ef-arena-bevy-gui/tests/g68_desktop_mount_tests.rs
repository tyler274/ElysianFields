//! Integration tests verifying that all G68 Desktop Arena-polish, Commander politics,
//! Library modals, Replay Theater, Tabletop Audio/Haptics, Draft/Sealed Limited, Deck Upgrade
//! Advisor, and 7-pack / 8-precon HSR expansion (including `EFX` DFC/Sagas/PW) crates are cleanly
//! mounted in `ef-arena-bevy-gui`.

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, ArenaPolishResource,
    DesktopHubTab, DesktopModeHubResource, build_headless_arena_app, build_hsr_pack_catalog,
};
use ef_arena_gui_state::{ArenaScreen, ArenaUiInput};
use ef_draft_sealed_gui_ux::LimitedMode;
use ef_replay_match_theater::PerspectiveMode;
use ef_turn_phase_cinema_ux::{AutoPassMode, EmoteKind, PhaseRailStep};

fn test_app() -> App {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: 0x0068_D35C,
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
    // Open collapsible G80.3 Tools drawer so legacy feature strips are mounted.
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
fn g68_combat_choreography_panel_and_shortcuts() {
    let mut app = test_app();
    enter_live_tabletop(&mut app);

    let ui = collect_all_ui_text(&mut app);
    assert!(ui.contains("Combat Choreography"));
    assert!(ui.contains("Seat 2 predicted:"));

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishCombatClear
    }));
    assert!(
        app.world()
            .resource::<ArenaPolishResource>()
            .combat
            .attackers()
            .is_empty()
    );

    let cues_before = app
        .world()
        .resource::<ArenaPolishResource>()
        .total_audio_cues_dispatched;
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishCombatAttackAll
    }));
    assert!(
        !app.world()
            .resource::<ArenaPolishResource>()
            .combat
            .attackers()
            .is_empty()
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishCombatAutoBlock
    }));
    let cues_after = app
        .world()
        .resource::<ArenaPolishResource>()
        .total_audio_cues_dispatched;
    assert!(cues_after >= cues_before + 2);
}

#[test]
fn g68_phase_rail_emote_wheel_and_audio_mute() {
    let mut app = test_app();
    enter_live_tabletop(&mut app);

    // Toggle stop pin on DeclareAttackers
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishTogglePhasePin(PhaseRailStep::DeclareAttackers)
    }));
    assert!(
        app.world()
            .resource::<ArenaPolishResource>()
            .cinema
            .phase_rail
            .is_stop_pinned(0, PhaseRailStep::DeclareAttackers)
    );

    // Cycle AutoPass mode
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

    // Open emote wheel and send emote bubble
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishToggleEmoteWheel
    }));
    let cues_before = app
        .world()
        .resource::<ArenaPolishResource>()
        .total_audio_cues_dispatched;
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishSendEmote(EmoteKind::RulesAreMadeToBeBroken)
    }));
    assert!(
        app.world()
            .resource::<ArenaPolishResource>()
            .total_audio_cues_dispatched
            > cues_before
    );
    let ui = collect_all_ui_text(&mut app);
    assert!(ui.contains("[P1 Emote]"));

    // Audio mute toggle
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishToggleAudioMute
    }));
    assert!(
        app.world()
            .resource::<ArenaPolishResource>()
            .audio
            .config()
            .accessibility
            .muted
    );
}

#[test]
fn g68_commander_politics_hud_and_partner_damage_isolation() {
    let mut app = test_app();
    enter_live_tabletop(&mut app);

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishTogglePoliticsPanel
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishProposeDemoTruce
    }));

    // Partner commander slots 0 and 1 must never pool (CR 903.10a).
    {
        let mut polish = app.world_mut().resource_mut::<ArenaPolishResource>();
        let _ = polish.politics.record_commander_damage(2, 0, 0, 12);
        let _ = polish.politics.record_commander_damage(2, 1, 0, 11);
        assert_eq!(
            polish.politics.commander_damage().damage_dealt(2, 0, 0),
            Ok(12)
        );
        assert_eq!(
            polish.politics.commander_damage().damage_dealt(2, 1, 0),
            Ok(11)
        );
        assert!(
            polish
                .politics
                .commander_damage()
                .active_alerts()
                .is_empty()
        );
    }
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .ui_revision += 1;
    app.update();
    app.update();

    let ui = collect_all_ui_text(&mut app);
    assert!(ui.contains("Commander Politics HUD"));
    assert!(ui.contains("Table Deals: 1"));
    assert!(ui.contains("P3[12/11]"));
}

#[test]
fn g68_library_scry_surveil_tutor_cascade_modals() {
    let mut app = test_app();
    enter_live_tabletop(&mut app);

    assert!(click_button(&mut app, |a| *a == ArenaButtonAction::PolishOpenScry));
    assert!(collect_all_ui_text(&mut app).contains("Active Scry Modal"));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishConfirmLibraryModal
    }));
    assert!(
        !app.world()
            .resource::<ArenaPolishResource>()
            .library_modal
            .is_open()
    );

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishOpenSurveil
    }));
    assert!(collect_all_ui_text(&mut app).contains("Active Surveil Modal"));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishConfirmLibraryModal
    }));

    assert!(click_button(&mut app, |a| *a == ArenaButtonAction::PolishOpenTutor));
    assert!(collect_all_ui_text(&mut app).contains("Active Tutor Modal"));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishTutorFailToFind
    }));
    assert!(
        !app.world()
            .resource::<ArenaPolishResource>()
            .library_modal
            .is_open()
    );

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishOpenCascade
    }));
    assert!(collect_all_ui_text(&mut app).contains("Active Cascade Reveal"));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishCancelLibraryModal
    }));
    assert!(
        !app.world()
            .resource::<ArenaPolishResource>()
            .library_modal
            .is_open()
    );
}

#[test]
fn g68_replay_theater_in_hub_and_post_match_summary() {
    let mut app = test_app();

    // All-Modes Hub Replay Theater
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::ReplayTheater)
    }));
    assert_eq!(
        app.world().resource::<DesktopModeHubResource>().active_tab,
        DesktopHubTab::ReplayTheater
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishReplayStepForward
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaPolishResource>()
            .replay
            .current_frame(),
        1
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishReplayStepBack
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaPolishResource>()
            .replay
            .current_frame(),
        0
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishReplaySetPerspective(PerspectiveMode::Omniscient)
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaPolishResource>()
            .replay
            .perspective(),
        PerspectiveMode::Omniscient
    );

    // Post-Match Summary screen Replay Theater toggle
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickPlaySoloVsBots);
    app.update();
    app.update();
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickKeepHand);
    app.update();
    app.update();
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickConcede);
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MatchSummary
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishToggleSummaryReplay
    }));
    assert!(collect_all_ui_text(&mut app).contains("Replay Theater - Frame"));
}

#[test]
fn g68_draft_sealed_limited_from_all_modes_hub() {
    let mut app = test_app();

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::DraftSealed)
    }));
    assert!(collect_all_ui_text(&mut app).contains("Limited Arena"));

    // Pick first offered card in 8p Booster Draft
    let first_uid = app
        .world()
        .resource::<ArenaPolishResource>()
        .limited
        .view_for_seat(0)
        .expect("draft view")
        .active_pack
        .expect("active pack")[0]
        .uid;
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishDraftPickCard(first_uid)
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishDraftAutoFinish
    }));

    // Switch to 6-pack Sealed builder & auto-suggest basic lands
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishLimitedSwitchMode(LimitedMode::SealedPool)
    }));
    assert_eq!(
        app.world().resource::<ArenaPolishResource>().limited_mode,
        LimitedMode::SealedPool
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishSealedSuggestLands
    }));
    assert!(collect_all_ui_text(&mut app).contains("Sealed Pool:"));
}

#[test]
fn g68_deckbuilder_upgrade_advisor_and_seven_packs_eight_precons_efx() {
    let (packs, precons) = build_hsr_pack_catalog();
    assert_eq!(packs.len(), 7, "must expose all 7 HSR planetary packs");
    assert_eq!(precons.len(), 8, "must expose all 8 HSR Commander precons");
    assert!(packs.iter().any(|p| p.set_code == "EFX"
        && p.dfc_face_count == 8
        && p.planeswalker_count == 3
        && p.saga_count == 4));

    let mut app = test_app();
    let ui = collect_all_ui_text(&mut app);
    assert!(ui.contains("7 Packs / 8 Commander Precons"));
    assert!(ui.contains("EFX"));

    // Filter to EFX and select SAM's Superbreak Burn
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishSelectPackFilter(Some("EFX".to_owned()))
    }));
    assert!(collect_all_ui_text(&mut app).contains("SAM's Superbreak Burn"));
    assert!(collect_all_ui_text(&mut app).contains("Kafka's Stellaron Control"));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishSelectExpansionPrecon(
            "precon-efx-sams-superbreak-burn".to_owned(),
        )
    }));

    // Open Deckbuilder & verify Deck Upgrade Advisor panel works
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::OpenDeckbuilder
    }));
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::Deckbuilder
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishAdvisorSnapshotBaseline
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishAdvisorRunAudit
    }));
    let db_ui = collect_all_ui_text(&mut app);
    assert!(db_ui.contains("Deck Upgrade Advisor & Revision Diff Changelog"));
    assert!(db_ui.contains("Diff Changelog:"));
}
