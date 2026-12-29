//! Headless integration and layout tests for the kinetic foreground menu overhaul.
//!
//! Verifies:
//! - Theme switching (`PunkCutout` / `PainterlySerif` / `StickerOrbit`)
//! - Analytical spring hover/active pops and settle convergence
//! - `0 ms` instant skip completion for wipes, slashes, flashes, and springs
//! - `REDUCED_MOTION` clamp synchronization across stage, foreground, and Perf HUD
//! - `UiSfxEvent` emission counts and `ef-stem-mixer-hud` / `ef-audio-playback-bridge` cue specs
//! - Zero NaN/overflow transforms, `1280x720` and `1920x1080` fit safety, pure ASCII text
//! - Preservation of existing menu, deckbuilder, lobby, and Rule-0 Decklist Visibility controls

use std::fs;
use std::path::Path;

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::message::Messages;
use bevy::ecs::query::With;
use bevy::ui::widget::Text;
#[allow(deprecated)]
use bevy::ui::{Display, Interaction, Node, Overflow, Pressed, UiTransform};
use bevy_kinetic_ui::{
    KineticThemeStyle, MotionMode, REDUCED_MOTION_SPEED_SCALE, UiSfxEvent, UiSfxKind,
};
use ef_arena_bevy_gui::ui::{ArenaUiRoot, HomeNavTab, HomePrimaryCtaMarker, HomeTopNavBarMarker};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DEFAULT_POD_SEED,
    DesktopHubTab, DesktopModeHubResource, KINETIC_VIEWPORT_HEIGHT_FHD,
    KINETIC_VIEWPORT_HEIGHT_MIN, KINETIC_VIEWPORT_WIDTH_FHD, KINETIC_VIEWPORT_WIDTH_MIN,
    KineticControlRole, KineticForegroundState, KineticGhostTypography, KineticPanelRole,
    KineticReducedMotionToggleMarker, KineticSkewedPanel, KineticSkipTransitionButtonMarker,
    KineticSlashPlate, KineticSpringControl, KineticStyleSelection, KineticThemePillMarker,
    KineticThemeSwitcherBarMarker, KineticWipeOverlayMarker, MAX_KINETIC_OFFSET_PX,
    MAX_KINETIC_SPRING_SCALE, MIN_KINETIC_SPRING_SCALE, ReducedMotion, build_headless_arena_app,
    evaluate_kinetic_viewport_fit, kinetic_sfx_to_audio_cue_spec, preset_color_to_bevy_ldr,
};
use ef_arena_gui_state::{ArenaScreen, ArenaUiInput};
use ef_stem_mixer_hud::StemChannel;

fn test_app() -> App {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Pilot".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();
    app.update();
    app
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

fn assert_all_transforms_finite_and_bounded(app: &mut App) {
    let world = app.world_mut();
    let mut q = world.query::<(&KineticSpringControl, &UiTransform)>();
    let mut count = 0usize;
    for (ctrl, tf) in q.iter(world) {
        count += 1;
        assert!(
            ctrl.is_finite(),
            "non-finite KineticSpringControl: {ctrl:?}"
        );
        assert!(
            tf.scale.x.is_finite()
                && tf.scale.y.is_finite()
                && (MIN_KINETIC_SPRING_SCALE - 1e-3..=MAX_KINETIC_SPRING_SCALE + 1e-3)
                    .contains(&tf.scale.x),
            "out-of-bounds scale: {:?}",
            tf.scale
        );
        match tf.translation.x {
            bevy::ui::Val::Px(x) => {
                assert!(
                    x.is_finite() && x.abs() <= MAX_KINETIC_OFFSET_PX + 1e-3,
                    "out-of-bounds offset x: {x}"
                );
            }
            other => assert!(
                matches!(other, bevy::ui::Val::Px(_)),
                "unexpected translation unit: {other:?}"
            ),
        }
        assert!(tf.rotation.cos.is_finite() && tf.rotation.sin.is_finite());
    }
    assert!(count > 0, "expected at least one KineticSpringControl");
}

fn assert_all_texts_ascii(app: &mut App) {
    let world = app.world_mut();
    let root = world
        .query_filtered::<Entity, With<ArenaUiRoot>>()
        .single(world)
        .expect("ArenaUiRoot");
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        if let Some(text) = world.get::<Text>(cur) {
            assert!(
                text.0.is_ascii(),
                "non-ASCII character in foreground UI text: {:?}",
                text.0
            );
        }
        if let Some(children) = world.get::<Children>(cur) {
            for ch in children.iter() {
                stack.push(*ch);
            }
        }
    }
}

fn assert_viewport_fit_for_active_screen(app: &mut App, style: KineticThemeStyle) {
    let preset = style.preset();
    let world = app.world_mut();
    let mut q = world.query::<&KineticSpringControl>();
    let owned: Vec<KineticSpringControl> = q.iter(world).cloned().collect();
    let refs: Vec<&KineticSpringControl> = owned.iter().collect();
    assert!(!refs.is_empty());

    for (w, h) in [
        (KINETIC_VIEWPORT_WIDTH_MIN, KINETIC_VIEWPORT_HEIGHT_MIN),
        (KINETIC_VIEWPORT_WIDTH_FHD, KINETIC_VIEWPORT_HEIGHT_FHD),
    ] {
        let report = evaluate_kinetic_viewport_fit(w, h, &preset, &refs);
        assert!(
            report.is_ok(),
            "viewport check failed at {w}x{h} for {style:?}: {report:?}"
        );
    }
}

#[test]
fn theme_switching_updates_state_panels_ghost_tilt_and_emits_sfx() {
    let mut app = test_app();

    // Default style is StickerOrbit.
    assert_eq!(
        app.world().resource::<KineticStyleSelection>().active(),
        KineticThemeStyle::StickerOrbit
    );
    assert_eq!(
        app.world().resource::<KineticForegroundState>().style,
        KineticThemeStyle::StickerOrbit
    );

    // Theme switcher pills must all be mounted inside the Main Menu top nav.
    {
        let world = app.world_mut();
        assert_eq!(
            world
                .query_filtered::<Entity, With<KineticThemeSwitcherBarMarker>>()
                .iter(world)
                .count(),
            1
        );
        let pill_styles: Vec<KineticThemeStyle> = world
            .query::<&KineticThemePillMarker>()
            .iter(world)
            .map(|p| p.0)
            .collect();
        for style in KineticThemeStyle::ALL {
            assert!(
                pill_styles.contains(&style),
                "missing theme switcher pill for {style:?}"
            );
        }
    }

    // Switch through PunkCutout -> PainterlySerif -> StickerOrbit via real button clicks.
    for target in [
        KineticThemeStyle::PunkCutout,
        KineticThemeStyle::PainterlySerif,
        KineticThemeStyle::StickerOrbit,
    ] {
        assert!(
            click_button(&mut app, |a| {
                *a == ArenaButtonAction::KineticSelectStyle(target)
            }),
            "failed to click theme pill {target:?}"
        );
        assert_eq!(
            app.world().resource::<KineticStyleSelection>().active(),
            target
        );
        assert_eq!(
            app.world().resource::<KineticForegroundState>().style,
            target
        );
        let preset = target.preset();
        let fg = app.world().resource::<KineticForegroundState>();
        assert!(fg.is_finite());
        assert!((fg.wipe_angle_deg - preset.diagonal_split_deg).abs() < 1e-4);

        let world = app.world_mut();
        let mut panel_q = world.query::<&KineticSkewedPanel>();
        let panels: Vec<KineticSkewedPanel> = panel_q.iter(world).cloned().collect();
        assert!(
            panels
                .iter()
                .any(|p| p.role == KineticPanelRole::MainMenuShell),
            "MainMenuShell skewed panel missing for {target:?}"
        );
        assert!(
            panels
                .iter()
                .any(|p| p.role == KineticPanelRole::PlayModeHub),
            "PlayModeHub skewed panel missing for {target:?}"
        );

        let mut ghost_q = world.query::<&KineticGhostTypography>();
        let ghosts: Vec<KineticGhostTypography> = ghost_q.iter(world).cloned().collect();
        assert!(
            ghosts
                .iter()
                .any(|g| g.text == "ELYSIAN FIELDS" && g.tilt_deg.abs() > 0.5),
            "expected tilted ghost watermark for {target:?}"
        );

        assert_all_transforms_finite_and_bounded(&mut app);
        assert_viewport_fit_for_active_screen(&mut app, target);
    }

    let fg = app.world().resource::<KineticForegroundState>();
    assert_eq!(fg.style_switch_count, 3);
    assert!(fg.sfx_counts.confirm_slash >= 3);
    assert!(fg.sfx_counts.flash_invert >= 1, "PunkCutout should flash");
    assert_all_texts_ascii(&mut app);
}

#[test]
fn analytical_springs_hover_pop_overshoot_and_converge_without_nan() {
    let dt = 1.0 / 120.0;

    // StickerOrbit exhibits underdamped overshoot while staying inside safe bounds.
    let sticker_preset = KineticThemeStyle::StickerOrbit.preset();
    let mut sticker = KineticSpringControl::for_preset(
        KineticControlRole::PrimaryCta,
        &sticker_preset,
        false,
        0.0,
    );
    let sfx = sticker.apply_interaction(true, false, MotionMode::Standard);
    assert_eq!(sfx, Some(UiSfxKind::HoverTick));

    let mut peak_scale = 1.0_f32;
    for _ in 0..180 {
        sticker.step(dt, MotionMode::Standard);
        assert!(sticker.is_finite());
        let tf = sticker.to_ui_transform(MotionMode::Standard);
        assert!(tf.scale.x.is_finite() && tf.scale.x <= MAX_KINETIC_SPRING_SCALE + 1e-3);
        peak_scale = peak_scale.max(sticker.scale.value);
    }
    assert!(
        peak_scale > sticker.hover_pop_scale,
        "StickerOrbit spring should slightly overshoot hover target ({peak_scale} <= {})",
        sticker.hover_pop_scale
    );
    assert!(sticker.is_settled(), "StickerOrbit spring must settle");

    // PunkCutout is critically damped (no overshoot beyond hover target).
    let punk_preset = KineticThemeStyle::PunkCutout.preset();
    let mut punk =
        KineticSpringControl::for_preset(KineticControlRole::NavTab, &punk_preset, false, 0.2);
    let _ = punk.apply_interaction(true, false, MotionMode::Standard);
    let mut punk_peak = 1.0_f32;
    for _ in 0..180 {
        punk.step(dt, MotionMode::Standard);
        assert!(punk.is_finite());
        punk_peak = punk_peak.max(punk.scale.value);
    }
    assert!(
        punk_peak <= punk.hover_pop_scale + 1e-3,
        "PunkCutout spring must be critically damped ({punk_peak} > {})",
        punk.hover_pop_scale
    );
    assert!(punk.is_settled());

    // Press squash emits ConfirmSlash and dips below 1.0.
    let press_sfx = punk.apply_interaction(true, true, MotionMode::Standard);
    assert_eq!(press_sfx, Some(UiSfxKind::ConfirmSlash));
    for _ in 0..120 {
        punk.step(dt, MotionMode::Standard);
    }
    assert!(punk.scale.value < 1.0);
    assert!(punk.is_settled());

    // Extreme/huge dt must never produce NaN or Inf.
    punk.step(10.0, MotionMode::Standard);
    punk.step(f32::NAN, MotionMode::Standard);
    punk.step(-1.0, MotionMode::Standard);
    assert!(punk.is_finite());
}

#[test]
fn zero_ms_skip_immediately_completes_wipe_slash_flash_and_springs() {
    let mut app = test_app();

    // Switch to PunkCutout to start wipe + slash + flash.
    {
        let mut style = app.world_mut().resource_mut::<KineticStyleSelection>();
        style.set(KineticThemeStyle::PunkCutout);
    }
    {
        let mut fg = app.world_mut().resource_mut::<KineticForegroundState>();
        fg.set_style(KineticThemeStyle::PunkCutout);
        assert!(!fg.is_wipe_settled());
        assert!(fg.is_flash_active());
    }

    // Press the rendered "Skip 0ms" button.
    let skip_exists = app
        .world_mut()
        .query_filtered::<Entity, With<KineticSkipTransitionButtonMarker>>()
        .iter(app.world())
        .count();
    assert_eq!(skip_exists, 1);

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::KineticSkipTransition
    }));

    let fg = app.world().resource::<KineticForegroundState>();
    assert_eq!(fg.wipe_raw_progress, 1.0);
    assert_eq!(fg.wipe_progress, 1.0);
    assert_eq!(fg.slash_sweep_progress, 1.0);
    assert_eq!(fg.flash_frames_remaining, 0);
    assert!(fg.is_wipe_settled());
    assert!(!fg.is_flash_active());
    assert_eq!(fg.skip_count, 1);

    // Wipe overlay node must be hidden once settled.
    let world = app.world_mut();
    let wipe_node = world
        .query_filtered::<&Node, With<KineticWipeOverlayMarker>>()
        .single(world)
        .expect("KineticWipeOverlayMarker");
    assert_eq!(wipe_node.display, Display::None);

    // Every spring control must be settled at rest after skip.
    let mut spring_q = world.query::<&KineticSpringControl>();
    for ctrl in spring_q.iter(world) {
        assert!(ctrl.is_settled(), "spring did not snap on skip: {ctrl:?}");
    }
}

#[test]
fn reduced_motion_clamps_drift_snaps_transitions_and_syncs_perf_hud() {
    let mut app = test_app();

    // Baseline halftone drift at Standard motion.
    let (std_drift, red_drift_expected) = {
        let mut fg = app.world_mut().resource_mut::<KineticForegroundState>();
        fg.elapsed_secs = 2.0;
        let base = fg.halftone_drift_now();
        (base, base * REDUCED_MOTION_SPEED_SCALE)
    };
    assert!(std_drift > 0.0);

    // Toggle Reduced Motion via kinetic header pill.
    assert!(
        app.world_mut()
            .query_filtered::<Entity, With<KineticReducedMotionToggleMarker>>()
            .iter(app.world())
            .count()
            == 1
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::KineticToggleReducedMotion
    }));

    assert!(app.world().resource::<ReducedMotion>().enabled);
    assert!(
        app.world()
            .resource::<KineticForegroundState>()
            .reduced_motion
    );
    assert!(
        app.world()
            .resource::<DesktopModeHubResource>()
            .perf_hud
            .accessibility()
            .reduced_motion
    );

    // Triggering PunkCutout under ReducedMotion snaps immediately with zero flash.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::KineticSelectStyle(KineticThemeStyle::PunkCutout)
    }));
    {
        let fg = app.world().resource::<KineticForegroundState>();
        assert!(fg.is_wipe_settled());
        assert!(!fg.is_flash_active());
        assert_eq!(fg.flash_frames_remaining, 0);
        let red_drift = fg.halftone_drift_now();
        // elapsed_secs may have advanced slightly across update ticks; ratio must stay clamped.
        let expected_at_now =
            fg.elapsed_secs * fg.backdrop_uniforms.motion_params[1] * REDUCED_MOTION_SPEED_SCALE;
        assert!((red_drift - expected_at_now).abs() < 1e-5);
        assert!(red_drift_expected > 0.0);
    }

    // Ghost typography tilt must collapse to 0.0 deg under ReducedMotion.
    {
        let world = app.world_mut();
        for ghost in world.query::<&KineticGhostTypography>().iter(world) {
            assert_eq!(
                ghost.tilt_deg, 0.0,
                "ghost tilt must be 0 in reduced motion"
            );
        }
        for plate in world.query::<&KineticSlashPlate>().iter(world) {
            assert_eq!(
                plate.angle_deg, 0.0,
                "slash angle must be 0 in reduced motion"
            );
        }
    }

    // Toggling from Perf HUD button keeps ReducedMotion + KineticForegroundState in sync.
    {
        let mut hub = app.world_mut().resource_mut::<DesktopModeHubResource>();
        hub.active_tab = DesktopHubTab::PerfHud;
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubToggleReducedMotion
    }));
    assert!(!app.world().resource::<ReducedMotion>().enabled);
    assert!(
        !app.world()
            .resource::<KineticForegroundState>()
            .reduced_motion
    );
    assert!(
        !app.world()
            .resource::<DesktopModeHubResource>()
            .perf_hud
            .accessibility()
            .reduced_motion
    );
}

#[test]
fn navigation_emits_bounded_ui_sfx_events_and_audio_bridge_cue_specs() {
    let mut app = test_app();

    // MainMenu -> Deckbuilder -> MainMenu -> Story -> Home.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HomeNavTab(HomeNavTab::Decks)
    }));
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::Deckbuilder
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::CloseDeckbuilder
    }));
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MainMenu
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HomeNavTab(HomeNavTab::Story)
    }));
    assert_eq!(
        app.world().resource::<DesktopModeHubResource>().active_tab,
        DesktopHubTab::StoryCampaign
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HomeNavTab(HomeNavTab::Home)
    }));

    // Trigger hover interaction on the primary CTA to confirm HoverTick emission.
    {
        let world = app.world_mut();
        let cta = world
            .query_filtered::<Entity, With<HomePrimaryCtaMarker>>()
            .single(world)
            .expect("HomePrimaryCtaMarker");
        #[allow(deprecated)]
        world.entity_mut(cta).insert(Interaction::Hovered);
    }
    app.update();

    let fg = app.world().resource::<KineticForegroundState>();
    assert!(fg.sfx_counts.tab_whip >= 2, "expected >=2 TabWhip SFX");
    assert!(
        fg.sfx_counts.back_cancel >= 1,
        "expected >=1 BackCancel SFX"
    );
    assert!(fg.sfx_counts.hover_tick >= 1, "expected >=1 HoverTick SFX");
    assert!(fg.sfx_counts.total() >= 4);

    // Inspect live ECS message queue & bridge spec mapping.
    let messages = app.world().resource::<Messages<UiSfxEvent>>();
    let mut reader = messages.get_cursor();
    for event in reader.read(messages) {
        assert!(event.is_valid(), "invalid UiSfxEvent emitted: {event:?}");
        let spec = kinetic_sfx_to_audio_cue_spec(*event);
        assert_eq!(spec.channel, StemChannel::Sfx);
        assert!(spec.cue_id.is_ascii() && spec.cue_id.starts_with("ui.kinetic."));
        assert!((-1.0..=1.0).contains(&spec.pan));
        assert!((0.0..=1.0).contains(&spec.linear_gain));
    }

    // Verify hue-preserving LDR color clamping rejects NaN/HDR blowouts cleanly.
    let clamped = preset_color_to_bevy_ldr([2.0, 1.0, 0.0, f32::NAN]).to_srgba();
    assert!((clamped.red - 1.0).abs() < 1e-5);
    assert!((clamped.green - 0.5).abs() < 1e-5);
    assert_eq!(clamped.blue, 0.0);
    assert_eq!(clamped.alpha, 1.0);
}

#[test]
fn all_foreground_screens_keep_existing_controls_clipped_and_ascii_safe() {
    let mut app = test_app();

    // Main Menu invariants.
    {
        let world = app.world_mut();
        let nav_node = world
            .query_filtered::<&Node, With<HomeTopNavBarMarker>>()
            .single(world)
            .expect("HomeTopNavBarMarker");
        assert_eq!(nav_node.overflow.x, Overflow::clip().x);

        let actions: Vec<ArenaButtonAction> = world
            .query::<&ArenaButtonAction>()
            .iter(world)
            .cloned()
            .collect();
        for expected in [
            ArenaButtonAction::PlaySoloVsBots,
            ArenaButtonAction::HostPod,
            ArenaButtonAction::JoinPod,
            ArenaButtonAction::OpenLobbyBrowser,
            ArenaButtonAction::OpenDeckbuilder,
            ArenaButtonAction::ToggleDecklistVisibility,
            ArenaButtonAction::HomeNavTab(HomeNavTab::Home),
            ArenaButtonAction::HomeNavTab(HomeNavTab::Decks),
            ArenaButtonAction::HomeNavTab(HomeNavTab::PlayModes),
            ArenaButtonAction::HomeNavTab(HomeNavTab::Story),
            ArenaButtonAction::HomeNavTab(HomeNavTab::Draft),
        ] {
            assert!(
                actions.contains(&expected),
                "missing Main Menu control {expected:?}"
            );
        }
    }
    assert_all_transforms_finite_and_bounded(&mut app);
    assert_viewport_fit_for_active_screen(&mut app, KineticThemeStyle::StickerOrbit);
    assert_all_texts_ascii(&mut app);

    // Deckbuilder screen invariants.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ArenaUiInput::OpenDeckbuilder);
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    app.update();
    {
        let world = app.world_mut();
        let actions: Vec<ArenaButtonAction> = world
            .query::<&ArenaButtonAction>()
            .iter(world)
            .cloned()
            .collect();
        assert!(actions.contains(&ArenaButtonAction::ToggleMtgaBox));
        assert!(actions.contains(&ArenaButtonAction::UseDeckInLobby));
        assert!(actions.contains(&ArenaButtonAction::CloseDeckbuilder));
        assert!(actions.contains(&ArenaButtonAction::KineticSkipTransition));
        assert!(
            world
                .query::<&KineticSkewedPanel>()
                .iter(world)
                .any(|p| p.role == KineticPanelRole::DeckbuilderHeader)
        );
        assert!(
            world
                .query::<&KineticSkewedPanel>()
                .iter(world)
                .any(|p| p.role == KineticPanelRole::DeckbuilderFormatTabs)
        );
    }
    assert_all_transforms_finite_and_bounded(&mut app);
    assert_viewport_fit_for_active_screen(&mut app, KineticThemeStyle::StickerOrbit);
    assert_all_texts_ascii(&mut app);

    // Multiplayer Lobby + Rule-0 Decklist Visibility invariants.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::MultiplayerLobby;
        session.rule0_panel_open = true;
        session.gui.lobby.local_seat = 0;
        session.gui.lobby.host_seat = 0;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    app.update();
    {
        let world = app.world_mut();
        let actions: Vec<ArenaButtonAction> = world
            .query::<&ArenaButtonAction>()
            .iter(world)
            .cloned()
            .collect();
        assert!(actions.contains(&ArenaButtonAction::ToggleReady));
        assert!(actions.contains(&ArenaButtonAction::AddBot));
        assert!(actions.contains(&ArenaButtonAction::StartMatch));
        assert!(actions.contains(&ArenaButtonAction::OpenDeckbuilder));
        assert!(actions.contains(&ArenaButtonAction::ToggleRule0Panel));
        assert!(actions.contains(&ArenaButtonAction::ReturnToMenu));
        assert!(actions.contains(&ArenaButtonAction::Rule0TogglePolicy(
            "decklist_visibility".to_owned()
        )));
        assert!(
            world
                .query::<&KineticSkewedPanel>()
                .iter(world)
                .any(|p| p.role == KineticPanelRole::LobbyShell)
        );
        assert!(
            world
                .query::<&KineticSkewedPanel>()
                .iter(world)
                .any(|p| p.role == KineticPanelRole::LobbyControlsBar)
        );
    }
    assert_all_transforms_finite_and_bounded(&mut app);
    assert_viewport_fit_for_active_screen(&mut app, KineticThemeStyle::StickerOrbit);
    assert_all_texts_ascii(&mut app);
}

#[test]
fn kinetic_foreground_files_are_pure_ascii_and_clean_room() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let forbidden = [
        concat!("/ho", "me/"),
        concat!("da", "b-"),
        concat!("p-da", "b-"),
        concat!("nihi", "lux"),
        concat!("perso", "na 5"),
        concat!("metap", "hor:"),
        concat!("zenl", "ess"),
    ];
    for rel in [
        "src/kinetic_foreground.rs",
        "tests/kinetic_foreground_tests.rs",
    ] {
        let path = manifest_dir.join(rel);
        let content = fs::read_to_string(&path).expect("read utf-8 source file");
        assert!(content.is_ascii(), "non-ASCII byte in {}", path.display());
        if rel == "tests/kinetic_foreground_tests.rs" {
            continue;
        }
        let lower = content.to_ascii_lowercase();
        for term in forbidden {
            assert!(
                !lower.contains(term),
                "forbidden token '{term}' in {}",
                path.display()
            );
        }
    }
}
