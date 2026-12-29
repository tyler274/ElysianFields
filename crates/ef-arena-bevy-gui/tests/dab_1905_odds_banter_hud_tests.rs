//! Headless Bevy `0.20.1` integration tests for the Arena draw-odds HUD overlay
//! and toggleable character banter toast strip.

#![forbid(unsafe_code)]

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ecs::world::World;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, ArenaUiRoot,
    BanterHistoryBadgeMarker, BanterStripToggleButtonMarker, COMMERCIAL_NARRATOR_FALLBACK_UUID,
    DEFAULT_POD_SEED, MANA_CURVE_BUCKET_COUNT, MAX_BANTER_HISTORY_LEN, MAX_MANA_CURVE_PIP_COUNT,
    OddsManaCurveStripMarker, OddsPersonaHudResource, OddsSideRailRootMarker,
    OddsWinconSummaryMarker, PersonaNarratorTickerMarker, ReducedMotion, build_headless_arena_app,
    format_mana_curve_pips_ascii,
};
use ef_arena_gui_state::{
    ArenaScreen, ArenaUiInput, CardKindFlag, CardZone, GuiCardView, LegalityStatus,
};
use ef_format_ruleset_engine::DecklistVisibility;
use ef_tabletop_hud_ux::OverlayMode;
use ef_voice_emote_director::DistributionProfile;

const EXPECTED_COMMERCIAL_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

fn collect_subtree_texts(world: &World, root: Entity) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        if let Some(txt) = world.get::<Text>(cur) {
            out.push(txt.0.clone());
        }
        if let Some(children) = world.get::<Children>(cur) {
            for ch in children.iter() {
                stack.push(*ch);
            }
        }
    }
    out
}

fn click_button(app: &mut App, predicate: impl Fn(&ArenaButtonAction) -> bool) -> bool {
    let target = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &ArenaButtonAction)>();
        q.iter(world)
            .find(|(_, act)| predicate(act))
            .map(|(e, _)| e)
    };
    let Some(entity) = target else {
        return false;
    };
    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    app.update();
    true
}

fn start_live_tabletop(seed: u64) -> App {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed,
    });
    app.update();
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.auto_step_bots = false;
        session.queue_input(ArenaUiInput::ClickPlaySoloVsBots);
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ArenaUiInput::ClickKeepHand);
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    let table = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .clone()
        .expect("live tabletop snapshot after keep hand");
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ArenaUiInput::ApplyTableSnapshot(Box::new(table)));
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::LiveTabletop
    );
    app
}

#[test]
fn draw_odds_overlay_computes_bounded_percentages_curve_pips_and_hides_opponent_deck() {
    let mut app = start_live_tabletop(DEFAULT_POD_SEED);

    // Inject a secret card only in the viewer's hand and verify opponent deck metadata stays closed.
    let secret_opponent_card = "SECRET_OPPONENT_LIBRARY_TOP_CARD_XYZ";
    {
        let mut table = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .table
            .clone()
            .expect("table snapshot");
        table.local_player.hand.push(GuiCardView {
            object_id: 7777,
            name: secret_opponent_card.to_owned(),
            mana_cost: "{2}{U}".to_owned(),
            mana_value: 3,
            type_line: "Creature - Construct".to_owned(),
            oracle_text: "Flying".to_owned(),
            power: Some(3),
            toughness: Some(3),
            controller_seat: 0,
            owner_seat: 0,
            zone: CardZone::Hand,
            legality: LegalityStatus::Playable,
            tapped: false,
            kind_flag: CardKindFlag::Standard,
            token_count: 1,
            commander_tax: 0,
            counters: Default::default(),
            badges: Vec::new(),
            art_key: String::new(),
            color_identity: "U".to_owned(),
        });
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ArenaUiInput::ApplyTableSnapshot(Box::new(table)));
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    // Verify lazy/cached draw-odds summary bounds and idempotence.
    let (first, second, curve_ascii) = {
        let mut hud = app.world_mut().resource_mut::<OddsPersonaHudResource>();
        assert_eq!(hud.decklist_visibility, DecklistVisibility::Closed);
        assert_eq!(hud.open_opponent_decklist_count(), 0);
        let s1 = hud.draw_odds_summary();
        let s2 = hud.draw_odds_summary();
        assert_eq!(
            s1, s2,
            "cached draw-odds summary must be stable across reads"
        );
        let curve = format_mana_curve_pips_ascii(&s1.curve_pips);
        (s1, s2, curve)
    };
    assert_eq!(first.curve_pips.len(), MANA_CURVE_BUCKET_COUNT);
    assert!(first.land_draw_bps <= 10_000);
    assert!(first.removal_draw_bps <= 10_000);
    assert!(first.wincon_draw_bps <= 10_000);
    for bucket in &second.curve_pips {
        assert!(bucket.pip_count <= MAX_MANA_CURVE_PIP_COUNT);
    }
    assert!(curve_ascii.starts_with("Curve 0:"));
    assert!(curve_ascii.contains("6+:"));
    assert!(curve_ascii.is_ascii());

    // Expand Odds rail to MyDeckOdds and verify summary + curve pip markers render cleanly.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleOddsRail
    }));
    assert_eq!(
        app.world()
            .resource::<OddsPersonaHudResource>()
            .overlay_mode,
        OverlayMode::MyDeckOdds
    );
    let wincon_text = app
        .world_mut()
        .query_filtered::<&Text, With<OddsWinconSummaryMarker>>()
        .single(app.world())
        .expect("OddsWinconSummaryMarker")
        .0
        .clone();
    assert!(wincon_text.contains("Land:"));
    assert!(wincon_text.contains("Rem:"));
    assert!(wincon_text.contains("Wincon:"));
    assert!(wincon_text.contains('%'));
    assert!(wincon_text.is_ascii());

    let curve_text = app
        .world_mut()
        .query_filtered::<&Text, With<OddsManaCurveStripMarker>>()
        .single(app.world())
        .expect("OddsManaCurveStripMarker")
        .0
        .clone();
    assert!(curve_text.starts_with("Curve 0:"));
    assert!(curve_text.contains("6+:"));
    assert!(curve_text.is_ascii());

    // Switch to OpponentSeen and confirm hidden deck order / hand card never leaks.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::OddsSetMode(OverlayMode::OpponentSeen)
    }));
    let rail_entity = app
        .world_mut()
        .query_filtered::<Entity, With<OddsSideRailRootMarker>>()
        .single(app.world())
        .expect("OddsSideRailRootMarker");
    let opp_joined = collect_subtree_texts(app.world(), rail_entity).join("\n");
    assert!(opp_joined.contains("HIDDEN"));
    assert!(!opp_joined.contains(secret_opponent_card));
}

#[test]
fn banter_strip_respects_toggle_bounded_history_and_reduced_motion() {
    assert_eq!(COMMERCIAL_NARRATOR_FALLBACK_UUID, EXPECTED_COMMERCIAL_UUID);
    let mut app = start_live_tabletop(DEFAULT_POD_SEED);

    {
        let hud = app.world().resource::<OddsPersonaHudResource>();
        assert_eq!(hud.distribution_profile, DistributionProfile::Commercial);
        assert_eq!(hud.narrator_voice_id(), EXPECTED_COMMERCIAL_UUID);
        assert!(hud.ticker_visible);
        assert!(hud.banter_animation_enabled());
    }

    // Push well beyond MAX_BANTER_HISTORY_LEN and verify strict bounded eviction.
    {
        let mut hud = app.world_mut().resource_mut::<OddsPersonaHudResource>();
        for i in 0..10 {
            hud.push_banter_entry(
                "[AHA | Stelle]",
                &format!("Line {i}"),
                EXPECTED_COMMERCIAL_UUID,
                true,
            );
        }
        assert_eq!(hud.banter_history.len(), MAX_BANTER_HISTORY_LEN);
        assert_eq!(hud.banter_history.back().expect("latest").line, "Line 9");
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let badge_text = app
        .world_mut()
        .query_filtered::<&Text, With<BanterHistoryBadgeMarker>>()
        .single(app.world())
        .expect("BanterHistoryBadgeMarker")
        .0
        .clone();
    assert_eq!(
        badge_text,
        format!("{MAX_BANTER_HISTORY_LEN}/{MAX_BANTER_HISTORY_LEN}")
    );

    // Enable reduced motion via action and confirm static indicator appears.
    {
        let mut reduced = app.world_mut().resource_mut::<ReducedMotion>();
        reduced.enabled = false;
        let mut hud = app.world_mut().resource_mut::<OddsPersonaHudResource>();
        hud.set_reduced_motion(true);
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    assert!(
        !app.world()
            .resource::<OddsPersonaHudResource>()
            .banter_animation_enabled()
    );
    let ticker_entity = app
        .world_mut()
        .query_filtered::<Entity, With<PersonaNarratorTickerMarker>>()
        .single(app.world())
        .expect("PersonaNarratorTickerMarker");
    let ticker_texts = collect_subtree_texts(app.world(), ticker_entity);
    assert!(ticker_texts.iter().any(|t| t == "STATIC"));
    for txt in &ticker_texts {
        assert!(txt.is_ascii(), "non-ASCII banter strip text: {txt:?}");
    }

    // Hide banter strip via its toggle button -> zero ticker nodes, reopen pill present.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleBanterTicker
    }));
    assert!(
        !app.world()
            .resource::<OddsPersonaHudResource>()
            .ticker_visible
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<PersonaNarratorTickerMarker>>()
            .iter(app.world())
            .count(),
        0
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<BanterStripToggleButtonMarker>>()
            .iter(app.world())
            .count(),
        1
    );

    // Reopen banter strip cleanly.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleBanterTicker
    }));
    assert!(
        app.world()
            .resource::<OddsPersonaHudResource>()
            .ticker_visible
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<PersonaNarratorTickerMarker>>()
            .iter(app.world())
            .count(),
        1
    );
}

#[test]
fn odds_and_banter_have_zero_layout_conflict_with_main_menu_and_tabletop() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MainMenu
    );

    // Main Menu must not mount tabletop odds rail or banter ticker nodes.
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<OddsSideRailRootMarker>>()
            .iter(app.world())
            .count(),
        0
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<PersonaNarratorTickerMarker>>()
            .iter(app.world())
            .count(),
        0
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<OddsWinconSummaryMarker>>()
            .iter(app.world())
            .count(),
        0
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<OddsManaCurveStripMarker>>()
            .iter(app.world())
            .count(),
        0
    );

    // Verify KineticToggleReducedMotion stays synced when triggered from the Main Menu.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::KineticToggleReducedMotion
    }));
    assert_eq!(
        app.world().resource::<ReducedMotion>().enabled,
        app.world()
            .resource::<OddsPersonaHudResource>()
            .reduced_motion
    );

    // Verify Live Tabletop keeps odds rail collapsed by default and all HUD text pure ASCII.
    let mut live_app = start_live_tabletop(DEFAULT_POD_SEED);
    assert_eq!(
        live_app
            .world_mut()
            .query_filtered::<Entity, With<OddsSideRailRootMarker>>()
            .iter(live_app.world())
            .count(),
        0
    );
    let ui_root = live_app
        .world_mut()
        .query_filtered::<Entity, With<ArenaUiRoot>>()
        .single(live_app.world())
        .expect("ArenaUiRoot");
    for txt in collect_subtree_texts(live_app.world(), ui_root) {
        assert!(
            txt.is_ascii(),
            "non-ASCII UI text under ArenaUiRoot: {txt:?}"
        );
    }
}
