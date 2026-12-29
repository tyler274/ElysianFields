//! G144.54 Bevy ECS integration QA tests:
//! 1. Story/Campaign panel and Desktop Politics/Ante header both render always-visible
//!    `[SPOILER FIREWALL: ACTIVE]` + `[STARTERS SAFE]` guarantee pills (`B0004`-safe, pure ASCII).
//! 2. Tabletop card hover banner renders the polished `Card Hover: Mana ... | Type: ... | Keywords: ...`
//!    readout alongside existing shape-coded pip and folded-reminder labels (pure ASCII, non-overlapping,
//!    clears cleanly when hover ends).

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, ArenaPolishResource,
    CardHoverSummaryReadoutMarker, DesktopHubTab, DesktopModeHubResource,
    G143CardHoverBannerMarker, PoliticsGuaranteePillsMarker, SpoilerFirewallPillMarker,
    StartersSafePillMarker, StoryGuaranteePillsMarker, build_headless_arena_app,
};
use ef_arena_gui_state::{
    ArenaScreen, ArenaUiInput, CardKindFlag, CardZone, CombatStepMode, GuiCardView, GuiTableView,
    LegalityStatus, LocalPlayerView, PhaseStop, SeatTurnState,
};

fn collect_subtree_texts_checked(world: &bevy::ecs::world::World, root: Entity) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if let Some(text) = world.get::<Text>(entity) {
            out.push(text.0.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            assert!(
                world.get::<Node>(entity).is_some(),
                "parent entity {entity:?} missing Node (B0004 risk)"
            );
            for child in children.iter() {
                stack.push(*child);
            }
        }
    }
    out
}

fn sample_table_with_card(card: GuiCardView) -> GuiTableView {
    GuiTableView {
        turn_number: 1,
        active_seat: 0,
        priority_seat: 0,
        current_phase: PhaseStop::Main1,
        combat_mode: CombatStepMode::None,
        local_player: LocalPlayerView {
            seat: 0,
            player_name: "Stelle".to_owned(),
            deck_name: "Astral Express".to_owned(),
            life: 40,
            poison: 0,
            commander_tax: 0,
            commander_damage_taken: BTreeMap::new(),
            mana_pool_summary: String::new(),
            available_mana: 4,
            land_drops_remaining: 1,
            library_count: 90,
            graveyard_count: 0,
            exile_count: 0,
            hand: Vec::new(),
            battlefield: vec![card],
            commanders: Vec::new(),
            graveyard_preview: Vec::new(),
            exile_preview: Vec::new(),
            turn_state: SeatTurnState::ActiveWithPriority,
        },
        opponents: Vec::new(),
        stack: Vec::new(),
        token_clusters: Vec::new(),
        legal_attacker_ids: Vec::new(),
        legal_blocker_ids: Vec::new(),
        legal_target_ids: Vec::new(),
        auto_tap_preview_ids: Vec::new(),
        action_log_entries: Vec::new(),
        winner_seat: None,
    }
}

#[test]
fn story_and_politics_panels_render_firewall_and_starter_safe_pills() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .active_tab = DesktopHubTab::StoryCampaign;
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    let story_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<StoryGuaranteePillsMarker>, With<Node>)>();
        let row = q.single(app.world()).expect("story guarantee pills row");
        collect_subtree_texts_checked(app.world(), row)
    };
    assert_eq!(story_texts.len(), 2);
    assert!(
        story_texts
            .iter()
            .any(|t| t == "[SPOILER FIREWALL: ACTIVE]")
    );
    assert!(story_texts.iter().any(|t| t == "[STARTERS SAFE]"));
    assert!(story_texts.iter().all(|t| t.is_ascii()));

    // Open LiveTabletop Politics panel and verify the exact same guarantee pills render.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::LiveTabletop;
        session.gui.table = Some(sample_table_with_card(GuiCardView {
            object_id: 1,
            name: "Plains".to_owned(),
            mana_cost: String::new(),
            mana_value: 0,
            type_line: "Basic Land -- Plains".to_owned(),
            oracle_text: String::new(),
            power: None,
            toughness: None,
            controller_seat: 0,
            owner_seat: 0,
            zone: CardZone::Battlefield,
            legality: LegalityStatus::NotPlayable,
            tapped: false,
            kind_flag: CardKindFlag::Standard,
            token_count: 1,
            commander_tax: 0,
            counters: BTreeMap::new(),
            badges: Vec::new(),
            art_key: String::new(),
            color_identity: "W".to_owned(),
        }));
        session.ui_revision += 1;
        let mut hub = app.world_mut().resource_mut::<DesktopModeHubResource>();
        hub.active_tab = DesktopHubTab::None;
        hub.tabletop_drawer_open = true;
        app.world_mut()
            .resource_mut::<ArenaPolishResource>()
            .politics_panel_open = true;
    }
    app.update();

    let politics_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<PoliticsGuaranteePillsMarker>, With<Node>)>();
        let row = q.single(app.world()).expect("politics guarantee pills row");
        collect_subtree_texts_checked(app.world(), row)
    };
    assert_eq!(politics_texts.len(), 2);
    assert!(
        politics_texts
            .iter()
            .any(|t| t == "[SPOILER FIREWALL: ACTIVE]")
    );
    assert!(politics_texts.iter().any(|t| t == "[STARTERS SAFE]"));

    let mut fw_q = app
        .world_mut()
        .query_filtered::<Entity, With<SpoilerFirewallPillMarker>>();
    let mut ss_q = app
        .world_mut()
        .query_filtered::<Entity, With<StartersSafePillMarker>>();
    assert_eq!(fw_q.iter(app.world()).count(), 1);
    assert_eq!(ss_q.iter(app.world()).count(), 1);
}

#[test]
fn tabletop_card_hover_renders_mana_type_keywords_summary_readout() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    let card = GuiCardView {
        object_id: 91,
        name: "Astral Sentinel".to_owned(),
        mana_cost: "{1}{W}{U}".to_owned(),
        mana_value: 3,
        type_line: "Artifact Creature -- Construct".to_owned(),
        oracle_text: "Flying, Vigilance (This creature can only be blocked by creatures with flying or reach.)"
            .to_owned(),
        power: Some(3),
        toughness: Some(4),
        controller_seat: 0,
        owner_seat: 0,
        zone: CardZone::Battlefield,
        legality: LegalityStatus::NotPlayable,
        tapped: false,
        kind_flag: CardKindFlag::Standard,
        token_count: 1,
        commander_tax: 0,
        counters: BTreeMap::new(),
        badges: Vec::new(),
        art_key: String::new(),
        color_identity: "WU".to_owned(),
    };
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::LiveTabletop;
        session.gui.table = Some(sample_table_with_card(card));
        let _ = session.gui.apply(ArenaUiInput::HoverCard(Some(91)));
    }
    app.update();

    let banner = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<G143CardHoverBannerMarker>, With<Node>)>();
        q.single(app.world()).expect("hover banner")
    };
    let all_texts = collect_subtree_texts_checked(app.world(), banner);
    assert!(all_texts.iter().all(|t| !t.is_empty() && t.is_ascii()));

    let readout = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<CardHoverSummaryReadoutMarker>>();
        q.single(app.world()).expect("summary readout").0.clone()
    };
    assert!(readout.starts_with("Card Hover: Mana "));
    assert!(readout.contains("{1}{W}{U}") || readout.contains("[1][W][U]"));
    assert!(readout.contains("Type: Artifact Creature -- Construct"));
    assert!(readout.contains("Keywords: "));
    assert!(readout.to_ascii_lowercase().contains("flying"));

    // Leaving hover clears the readout cleanly.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        let _ = session.gui.apply(ArenaUiInput::HoverCard(None));
    }
    app.update();
    let mut cleared_q = app
        .world_mut()
        .query_filtered::<Entity, With<CardHoverSummaryReadoutMarker>>();
    assert_eq!(cleared_q.iter(app.world()).count(), 0);
}
