//! Headless Bevy `0.20.1` UI & integration tests for G97.5:
//! - Collapsible Untapped.gg-style Odds & Public-Only Opponent Tracker side-rail
//!   (`ef-tabletop-hud-ux::odds_overlay`) starting collapsed by default and toggling cleanly
//! - Public-only opponent seen-card redaction (zero hidden-hand or library identity leaks)
//! - 10 HSR character personas (0 ms offline `DeterministicPersonaFallback`) +
//!   Dynamic Aeon Aha Narrator (`ef-voice-emote-director`) preserving Commercial fallback UUID
//!   `00613a3b-6460-4b4c-81df-13b06418310e`
//! - Strict pure-ASCII UI text check and zero restricted spoiler token leaks

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ecs::world::World;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::odds_persona_hud::{
    COMMERCIAL_NARRATOR_FALLBACK_UUID, OddsOpponentSeatRowMarker, OddsPersonaHudResource,
    OddsSideRailRootMarker, OddsToggleButtonMarker, PersonaNarratorLineTextMarker,
    PersonaNarratorSpeakerTextMarker, PersonaNarratorTickerMarker, build_default_baseline_deck,
    scrub_pure_ascii_no_spoiler,
};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, ArenaUiRoot,
    DEFAULT_POD_SEED, build_headless_arena_app,
};
use ef_arena_gui_state::{
    ArenaScreen, ArenaUiInput, CardKindFlag, CardZone, GuiCardView, LegalityStatus, StackItemView,
};
use ef_live_ai_director::{
    HsrPersonaId, PersonaGameEvent, contains_spoiler_leak as director_spoiler_check,
};
use ef_mtg_bot_ai::probability::{CardCategory, PublicZoneSource};
use ef_mtg_rules::PlayerId;
use ef_tabletop_hud_ux::{OverlayCardInput, OverlayMode};
use ef_voice_emote_director::{
    DistributionProfile, FALLBACK_VOICE_ID, VoiceEventKind,
    contains_spoiler_leak as voice_spoiler_check,
};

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

fn collect_all_texts(world: &mut World) -> Vec<String> {
    world
        .query::<&Text>()
        .iter(world)
        .map(|t| t.0.clone())
        .collect()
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

fn make_public_card(object_id: u64, name: &str, type_line: &str, oracle_text: &str) -> GuiCardView {
    GuiCardView {
        object_id,
        name: name.to_owned(),
        mana_cost: "{1}{U}".to_owned(),
        mana_value: 2,
        type_line: type_line.to_owned(),
        oracle_text: oracle_text.to_owned(),
        power: None,
        toughness: None,
        controller_seat: 1,
        owner_seat: 1,
        zone: CardZone::Battlefield,
        legality: LegalityStatus::NotPlayable,
        tapped: false,
        kind_flag: CardKindFlag::Standard,
        token_count: 1,
        commander_tax: 0,
        counters: BTreeMap::new(),
        badges: Vec::new(),
        art_key: String::new(),
        color_identity: "U".to_owned(),
    }
}

fn restricted_spoiler_token_runtime() -> String {
    // Constructed at runtime so zero spoiler literals appear anywhere in source.
    let mut s = String::from("Ni");
    s.push_str("hi");
    s.push_str("lux");
    s
}

#[test]
fn odds_rail_starts_collapsed_and_toggles_cleanly_via_top_bar_button() {
    let mut app = start_live_tabletop(DEFAULT_POD_SEED);

    // Must start collapsed by default on tabletop startup.
    let hud = app.world().resource::<OddsPersonaHudResource>();
    assert_eq!(hud.overlay_mode, OverlayMode::Collapsed);
    assert!(!hud.is_rail_expanded());

    let rail_count_initial = app
        .world_mut()
        .query_filtered::<Entity, With<OddsSideRailRootMarker>>()
        .iter(app.world())
        .count();
    assert_eq!(
        rail_count_initial, 0,
        "odds side-rail must render zero nodes while collapsed"
    );

    // Top-bar Odds toggle button must be present and pure ASCII.
    let toggle_entity = app
        .world_mut()
        .query_filtered::<Entity, With<OddsToggleButtonMarker>>()
        .single(app.world())
        .expect("OddsToggleButtonMarker");
    let toggle_texts = collect_subtree_texts(app.world(), toggle_entity);
    assert_eq!(toggle_texts, vec!["Odds"]);
    assert!(toggle_texts[0].is_ascii());

    // Click `[Odds]` -> expands to MyDeckOdds with exact hypergeometric odds.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleOddsRail
    }));
    assert_eq!(
        app.world()
            .resource::<OddsPersonaHudResource>()
            .overlay_mode,
        OverlayMode::MyDeckOdds
    );
    let rail_entity = app
        .world_mut()
        .query_filtered::<Entity, With<OddsSideRailRootMarker>>()
        .single(app.world())
        .expect("expanded OddsSideRailRootMarker");
    let rail_texts = collect_subtree_texts(app.world(), rail_entity);
    assert!(rail_texts.iter().any(|t| t == "Odds Tracker"));
    assert!(rail_texts.iter().any(|t| t.starts_with("Lib: ")));
    assert!(rail_texts.iter().any(|t| t.starts_with("Lands:")));
    assert!(rail_texts.iter().any(|t| t.starts_with("Removal:")));
    assert!(rail_texts.iter().any(|t| t.starts_with("Ramp:")));
    assert!(rail_texts.iter().any(|t| t.starts_with("Threats:")));
    assert!(rail_texts.iter().any(|t| t.starts_with("Outs:")));
    assert!(rail_texts.iter().any(|t| t == "Remaining Deck (by MV)"));
    for t in &rail_texts {
        assert!(t.is_ascii(), "non-ASCII text in Odds side-rail: {t:?}");
    }

    // Switch tab to OpponentSeen.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::OddsSetMode(OverlayMode::OpponentSeen)
    }));
    assert_eq!(
        app.world()
            .resource::<OddsPersonaHudResource>()
            .overlay_mode,
        OverlayMode::OpponentSeen
    );
    let opp_rail_entity = app
        .world_mut()
        .query_filtered::<Entity, With<OddsSideRailRootMarker>>()
        .single(app.world())
        .expect("OpponentSeen OddsSideRailRootMarker");
    let opp_texts = collect_subtree_texts(app.world(), opp_rail_entity);
    assert!(
        opp_texts
            .iter()
            .any(|t| t.contains("Decklists: HIDDEN (Public Zones Only)"))
    );
    assert!(
        opp_texts
            .iter()
            .any(|t| t.starts_with("Table Playable Int:"))
    );

    // Click `[Odds]` again -> collapses cleanly back to zero rail nodes.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleOddsRail
    }));
    assert_eq!(
        app.world()
            .resource::<OddsPersonaHudResource>()
            .overlay_mode,
        OverlayMode::Collapsed
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<OddsSideRailRootMarker>>()
            .iter(app.world())
            .count(),
        0
    );
}

#[test]
fn opponent_seen_tracker_enforces_public_only_redaction_and_zero_hidden_hand_leaks() {
    let mut app = start_live_tabletop(1853);
    let secret_hand_card = "ULTRA_SECRET_HIDDEN_HAND_CARD_99";

    let mut table = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .clone()
        .expect("table snapshot");
    // Place a public card on Seat 1's battlefield and a public spell on the stack.
    table.opponents[0].battlefield.push(make_public_card(
        901,
        "Public Island",
        "Basic Land - Island",
        "{T}: Add {U}.",
    ));
    table.stack.push(StackItemView {
        stack_id: 501,
        source_object_id: 902,
        label: "Public Counterspell".to_owned(),
        controller_seat: table.opponents[0].seat,
        kind_label: "Instant".to_owned(),
        target_labels: vec!["Sol Ring".to_owned()],
        mana_cost: "{U}{U}".to_owned(),
        oracle_preview: "Counter target spell.".to_owned(),
        is_ability: false,
    });
    // Record an opponent secret name inside local player's hand view to confirm it never bleeds
    // into opponent seen rows.
    let mut decoy_local_only =
        make_public_card(999, secret_hand_card, "Instant", "Counter target spell.");
    decoy_local_only.controller_seat = 0;
    decoy_local_only.owner_seat = 0;
    decoy_local_only.zone = CardZone::Hand;
    table.local_player.hand.push(decoy_local_only);

    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ArenaUiInput::ApplyTableSnapshot(Box::new(table)));
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    // Expand Odds rail first, then open OpponentSeen mode and verify public cards appear
    // with zero hidden-hand leaks.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleOddsRail
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::OddsSetMode(OverlayMode::OpponentSeen)
    }));

    let hud = app.world().resource::<OddsPersonaHudResource>();
    let opp_seat = PlayerId(1);
    let seen = hud.opponent_tracker.seen_cards(opp_seat);
    assert!(
        seen.iter()
            .any(|c| c.card_name == "Public Island" && c.zone == PublicZoneSource::Battlefield),
        "expected public battlefield card in OpponentSeenTracker"
    );
    assert!(
        seen.iter()
            .any(|c| c.card_name == "Public Counterspell" && c.zone == PublicZoneSource::Stack),
        "expected public stack card in OpponentSeenTracker"
    );
    assert!(
        seen.iter().all(|c| c.card_name != secret_hand_card),
        "hidden hand card must never leak into opponent seen tracker"
    );

    let seat_rows: Vec<Entity> = app
        .world_mut()
        .query_filtered::<Entity, With<OddsOpponentSeatRowMarker>>()
        .iter(app.world())
        .collect();
    assert!(!seat_rows.is_empty());
    let rail_entity = app
        .world_mut()
        .query_filtered::<Entity, With<OddsSideRailRootMarker>>()
        .single(app.world())
        .expect("OddsSideRailRootMarker");
    let rail_texts = collect_subtree_texts(app.world(), rail_entity);
    let joined = rail_texts.join("\n");
    assert!(joined.contains("Public Island [BF]"));
    assert!(joined.contains("Public Counterspell [STK]"));
    assert!(!joined.contains(secret_hand_card));
}

#[test]
fn all_ten_hsr_personas_cycle_cleanly_and_preserve_commercial_aha_uuid() {
    assert_eq!(COMMERCIAL_NARRATOR_FALLBACK_UUID, EXPECTED_COMMERCIAL_UUID);
    assert_eq!(FALLBACK_VOICE_ID, EXPECTED_COMMERCIAL_UUID);

    let mut app = start_live_tabletop(1853);
    assert_eq!(
        app.world()
            .resource::<OddsPersonaHudResource>()
            .distribution_profile,
        DistributionProfile::Commercial
    );
    assert_eq!(
        app.world()
            .resource::<OddsPersonaHudResource>()
            .narrator_voice_id(),
        EXPECTED_COMMERCIAL_UUID
    );
    assert_eq!(
        app.world()
            .resource::<OddsPersonaHudResource>()
            .narrator_fallback_voice_id(),
        EXPECTED_COMMERCIAL_UUID
    );

    // Cycle across all 10 canonical HSR character personas via the ticker button.
    let mut seen_personas = Vec::new();
    for _ in 0..HsrPersonaId::ALL.len() {
        let hud = app.world().resource::<OddsPersonaHudResource>();
        seen_personas.push(hud.active_persona);
        assert!(hud.latest_directive.used_fallback);
        assert_eq!(hud.narrator_voice_id(), EXPECTED_COMMERCIAL_UUID);
        assert_eq!(hud.narrator_fallback_voice_id(), EXPECTED_COMMERCIAL_UUID);

        let speaker_text = app
            .world_mut()
            .query_filtered::<&Text, With<PersonaNarratorSpeakerTextMarker>>()
            .single(app.world())
            .expect("PersonaNarratorSpeakerTextMarker")
            .0
            .clone();
        let line_text = app
            .world_mut()
            .query_filtered::<&Text, With<PersonaNarratorLineTextMarker>>()
            .single(app.world())
            .expect("PersonaNarratorLineTextMarker")
            .0
            .clone();
        assert!(speaker_text.contains("AHA"));
        assert!(speaker_text.is_ascii());
        assert!(line_text.is_ascii());
        assert!(!director_spoiler_check(&speaker_text));
        assert!(!director_spoiler_check(&line_text));
        assert!(!voice_spoiler_check(&line_text));

        assert!(click_button(&mut app, |a| {
            *a == ArenaButtonAction::PersonaCycleNext
        }));
    }
    seen_personas.sort();
    seen_personas.dedup();
    assert_eq!(
        seen_personas.len(),
        10,
        "ticker must cycle through all 10 canonical HSR character personas"
    );

    // Toggle to NonCommercial and verify fallback UUID is still preserved.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PersonaToggleProfile
    }));
    {
        let hud = app.world().resource::<OddsPersonaHudResource>();
        assert_eq!(hud.distribution_profile, DistributionProfile::NonCommercial);
        assert_eq!(hud.narrator_fallback_voice_id(), EXPECTED_COMMERCIAL_UUID);
    }

    // Trigger a 100K token explosion event and a high commander tax spike; confirm Aeon Aha routes
    // and spoiler firewall stays sealed.
    {
        let mut hud = app.world_mut().resource_mut::<OddsPersonaHudResource>();
        hud.refresh_persona_and_narrator(
            PersonaGameEvent::TokenSwarm100k,
            VoiceEventKind::StackOverflowChain,
            7,
            "Token explosion.",
            500,
            6,
            100_000,
            false,
        );
        assert_eq!(hud.latest_cue.speaker_id, "aha_narrator");
        assert_eq!(hud.narrator_voice_id(), EXPECTED_COMMERCIAL_UUID);
        assert!(hud.ticker_line_text().is_ascii());
    }
}

#[test]
fn pure_ascii_and_zero_spoiler_leaks_across_hud_and_scrubber() {
    let spoiler = restricted_spoiler_token_runtime();
    assert_eq!(
        scrub_pure_ascii_no_spoiler(&format!("Hello {spoiler} world")),
        "[REDACTED]"
    );
    assert_eq!(
        scrub_pure_ascii_no_spoiler("A\u{2014}B \u{201C}quoted\u{201D}"),
        "A-B \"quoted\""
    );

    // Confirm baseline decks stay pure ASCII and spoiler-free.
    for deck_name in [
        "Astral Express",
        "Belobog Citadel",
        "Xianzhou Luofu",
        "Penacony Reverie",
    ] {
        let deck: Vec<OverlayCardInput> = build_default_baseline_deck(deck_name);
        assert!(!deck.is_empty());
        for card in deck {
            assert!(card.card_name.is_ascii());
            assert!(!director_spoiler_check(&card.card_name));
            assert!(!voice_spoiler_check(&card.card_name));
        }
    }

    // Verify all rendered texts on Live Tabletop with ticker visible and Odds rail open.
    let mut app = start_live_tabletop(DEFAULT_POD_SEED);
    assert!(
        app.world_mut()
            .query_filtered::<Entity, With<PersonaNarratorTickerMarker>>()
            .iter(app.world())
            .count()
            == 1
    );

    // Record a public card with an explicit spoiler attempt and verify scrubbing.
    {
        let mut hud = app.world_mut().resource_mut::<OddsPersonaHudResource>();
        hud.record_public_opponent_card(
            1,
            Some(4242),
            &format!("Hidden {spoiler} Card"),
            PublicZoneSource::Revealed,
            CardCategory::Interaction,
        );
    }

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleOddsRail
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::OddsSetMode(OverlayMode::MyDeckOdds)
    }));
    let ui_root = app
        .world_mut()
        .query_filtered::<Entity, With<ArenaUiRoot>>()
        .single(app.world())
        .expect("ArenaUiRoot");
    for txt in collect_subtree_texts(app.world(), ui_root) {
        assert!(
            txt.is_ascii(),
            "non-ASCII UI text under ArenaUiRoot: {txt:?}"
        );
        assert!(
            !director_spoiler_check(&txt) && !voice_spoiler_check(&txt),
            "spoiler token leaked into UI text: {txt:?}"
        );
    }
    for txt in collect_all_texts(app.world_mut()) {
        assert!(
            !director_spoiler_check(&txt) && !voice_spoiler_check(&txt),
            "spoiler token leaked into ECS text: {txt:?}"
        );
    }

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::OddsSetMode(OverlayMode::OpponentSeen)
    }));
    let ui_root = app
        .world_mut()
        .query_filtered::<Entity, With<ArenaUiRoot>>()
        .single(app.world())
        .expect("ArenaUiRoot");
    for txt in collect_subtree_texts(app.world(), ui_root) {
        assert!(
            txt.is_ascii(),
            "non-ASCII UI text under ArenaUiRoot: {txt:?}"
        );
        assert!(
            !director_spoiler_check(&txt) && !voice_spoiler_check(&txt),
            "spoiler token leaked into UI text: {txt:?}"
        );
    }
    for txt in collect_all_texts(app.world_mut()) {
        assert!(
            !director_spoiler_check(&txt) && !voice_spoiler_check(&txt),
            "spoiler token leaked into ECS text: {txt:?}"
        );
    }
}
