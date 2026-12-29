//! G143.3 Bevy ECS integration QA tests for `G143AnalyticsHoverBridgePlugin`:
//! - Live Deckbuilder `DeckAnalyticsPreview` (mana curve + WUBRG pips + pure-ASCII strips)
//! - Live Lobby Admin `Rule0InstantDiffPreview` (banlist/life/visibility diffs + invalid guard)
//! - Live Tabletop/Deckbuilder card hover explainer summary (colorblind pip shapes, folded
//!   reminders, bounded mechanics chain, screen-change clearing, and deterministic digests)

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, G143AnalyticsHoverState,
    G143CardHoverBannerMarker, G143DeckPipsBannerMarker, G143Rule0DiffBannerMarker,
    build_gui_card_hover_summary, build_headless_arena_app,
};
use ef_arena_deckbuilder_ui::{DeckPaneSection, DeckbuilderInput};
use ef_arena_gui_state::{
    ArenaScreen, ArenaUiInput, CardKindFlag, CardZone, CombatStepMode, GuiCardView, GuiTableView,
    LegalityStatus, LocalPlayerView, PhaseStop, SeatTurnState,
};
use ef_format_ruleset_engine::DecklistVisibility;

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
fn deckbuilder_live_analytics_updates_mana_curve_and_pips_on_deck_edit() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    let initial_digest = app
        .world()
        .resource::<G143AnalyticsHoverState>()
        .snapshot_digest;
    assert!(
        app.world()
            .resource::<G143AnalyticsHoverState>()
            .deck_analytics
            .is_some()
    );

    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.apply_deckbuilder_input(DeckbuilderInput::AddCard {
            section: DeckPaneSection::Mainboard,
            card_name: "Sol Ring".to_owned(),
            quantity: 1,
        });
        session.apply_deckbuilder_input(DeckbuilderInput::AddCard {
            section: DeckPaneSection::Mainboard,
            card_name: "Counterspell".to_owned(),
            quantity: 1,
        });
        session.apply_deckbuilder_input(DeckbuilderInput::AddCard {
            section: DeckPaneSection::Mainboard,
            card_name: "Island".to_owned(),
            quantity: 4,
        });
    }
    app.update();

    let state = app.world().resource::<G143AnalyticsHoverState>();
    let preview = state
        .deck_analytics
        .as_ref()
        .expect("deck analytics populated");
    assert_eq!(preview.curve_buckets.len(), 8);
    assert!(preview.analytics.total_cards >= 6);
    assert!(preview.pips_summary.blue_pips >= 2 || preview.pips_summary.land_cards >= 4);
    assert!(state.mana_curve_summary.is_ascii());
    assert!(state.pips_badge_summary.is_ascii());
    assert!(state.mana_curve_summary.contains("0:"));
    assert!(state.pips_badge_summary.contains("U:"));
    assert_ne!(state.snapshot_digest, initial_digest);
}

#[test]
fn lobby_rule0_draft_produces_instant_diff_and_handles_invalid_format() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    let baseline = app.world().resource::<G143AnalyticsHoverState>();
    let base_diff = baseline.rule0_diff.as_ref().expect("baseline rule0 diff");
    assert!(!base_diff.hash_changed);
    assert!(baseline.starter_floor_safe);
    let base_digest = baseline.snapshot_digest;

    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.rule0_draft.starting_life = 30;
        session
            .rule0_draft
            .house_banned_cards
            .insert("Sol Ring".to_owned());
        session.rule0_draft_decklist_visibility = DecklistVisibility::Open;
    }
    app.update();

    let updated = app.world().resource::<G143AnalyticsHoverState>();
    let diff = updated.rule0_diff.as_ref().expect("updated rule0 diff");
    assert!(diff.hash_changed);
    assert_eq!(diff.starting_life_before, 40);
    assert_eq!(diff.starting_life_after, 30);
    assert_eq!(diff.visibility_after, DecklistVisibility::Open);
    assert!(diff.added_bans.iter().any(|c| c == "sol ring"));
    assert!(updated.rule0_summary_line.is_ascii());
    assert!(updated.rule0_summary_line.contains("life 40->30"));
    assert!(
        updated
            .rule0_summary_line
            .contains("visibility closed->open")
    );
    assert_ne!(updated.snapshot_digest, base_digest);

    // Invalid format slug fails closed without panicking.
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .rule0_draft
        .format_id = "nonexistent_format".to_owned();
    app.update();

    let invalid = app.world().resource::<G143AnalyticsHoverState>();
    assert!(invalid.rule0_diff.is_none());
    assert!(!invalid.starter_floor_safe);
    assert_eq!(invalid.rule0_summary_line, "Invalid Rule-0 draft");
}

#[test]
fn card_hover_explainer_syncs_live_and_clears_across_screen_changes() {
    let direct_a = build_gui_card_hover_summary(
        "Astral Sentinel",
        "{1}{W}{U}",
        "Artifact Creature -- Construct",
        "Flying, Vigilance (This creature can only be blocked by creatures with flying or reach.)",
        true,
    )
    .expect("direct hover summary builds");
    let direct_b = build_gui_card_hover_summary(
        "Astral Sentinel",
        "{1}{W}{U}",
        "Artifact Creature -- Construct",
        "Flying, Vigilance (This creature can only be blocked by creatures with flying or reach.)",
        true,
    )
    .expect("deterministic repeat hover summary");
    assert_eq!(direct_a.digest_u64, direct_b.digest_u64);
    assert!(direct_a.fit_summary.all_pure_ascii);
    assert_eq!(direct_a.fit_summary.folded_reminders_ascii.len(), 1);
    assert!(!direct_a.fit_summary.oracle_display_ascii.contains('('));
    assert!(
        direct_a
            .fit_summary
            .pip_badges
            .iter()
            .any(|b| b.shape_tag == "SUN")
    );
    assert!(!direct_a.keyword_chain.is_empty());

    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    let card = GuiCardView {
        object_id: 42,
        name: "Astral Sentinel".to_owned(),
        mana_cost: "{1}{W}{U}".to_owned(),
        mana_value: 3,
        type_line: "Artifact Creature -- Construct".to_owned(),
        oracle_text: "Flying, Vigilance (This creature can only be blocked by flying or reach.)"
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
        let _ = session.gui.apply(ArenaUiInput::HoverCard(Some(42)));
    }
    app.update();

    let state = app.world().resource::<G143AnalyticsHoverState>();
    let hover = state.active_hover.as_ref().expect("hover summary active");
    assert_eq!(hover.title_ascii, "Astral Sentinel");
    assert_eq!(hover.fit_summary.folded_reminders_ascii.len(), 1);
    assert!(hover.fit_summary.all_pure_ascii);
    assert!(!hover.keyword_chain.is_empty());

    // Leaving LiveTabletop/Deckbuilder clears stale hover state cleanly.
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .gui
        .screen = ArenaScreen::MainMenu;
    app.update();

    assert!(
        app.world()
            .resource::<G143AnalyticsHoverState>()
            .active_hover
            .is_none()
    );
}

fn collect_subtree_texts(
    world: &bevy::ecs::world::World,
    root: bevy::ecs::entity::Entity,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if let Some(text) = world.get::<Text>(entity) {
            out.push(text.0.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            assert!(
                world.get::<Node>(entity).is_some(),
                "parent entity {entity:?} inside G143 widget subtree missing Node (B0004 risk)"
            );
            for child in children.iter() {
                stack.push(*child);
            }
        }
    }
    out
}

#[test]
fn visible_deckbuilder_pips_banner_renders_and_updates_without_b0004() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .gui
        .screen = ArenaScreen::Deckbuilder;
    app.update();

    let mut q = app
        .world_mut()
        .query_filtered::<bevy::ecs::entity::Entity, (With<G143DeckPipsBannerMarker>, With<Node>)>(
        );
    let banners: Vec<_> = q.iter(app.world()).collect();
    assert_eq!(
        banners.len(),
        1,
        "expected exactly one Deckbuilder pips banner"
    );
    let texts = collect_subtree_texts(app.world(), banners[0]);
    assert!(
        texts.iter().any(|t| t.starts_with("Pips: W:")),
        "missing Pips label in {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.starts_with("Curve: 0:")),
        "missing Curve label in {texts:?}"
    );
    assert!(texts.iter().all(|t| !t.is_empty() && t.is_ascii()));

    // Mutating the deck updates the live rendered banner without manual ui_revision bumps.
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .apply_deckbuilder_input(DeckbuilderInput::AddCard {
            section: DeckPaneSection::Mainboard,
            card_name: "Counterspell".to_owned(),
            quantity: 2,
        });
    app.update();

    let mut q2 = app
        .world_mut()
        .query_filtered::<bevy::ecs::entity::Entity, (With<G143DeckPipsBannerMarker>, With<Node>)>(
        );
    let banner = q2
        .single(app.world())
        .expect("updated Deckbuilder pips banner");
    let updated_texts = collect_subtree_texts(app.world(), banner);
    let expected_pips = format!(
        "Pips: {}",
        app.world()
            .resource::<G143AnalyticsHoverState>()
            .pips_badge_summary
    );
    assert!(
        updated_texts.contains(&expected_pips),
        "expected {expected_pips:?} in {updated_texts:?}"
    );
}

#[test]
fn visible_lobby_rule0_diff_banner_renders_collapsed_and_invalid_states() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::MultiplayerLobby;
        session.rule0_panel_open = false;
    }
    app.update();

    // Visible even when Rule-0 editor panel is collapsed.
    let mut q = app
        .world_mut()
        .query_filtered::<bevy::ecs::entity::Entity, (With<G143Rule0DiffBannerMarker>, With<Node>)>(
        );
    let banner = q.single(app.world()).expect("collapsed lobby rule0 banner");
    let texts = collect_subtree_texts(app.world(), banner);
    assert!(texts.iter().any(|t| t.starts_with("Rule-0 Diff:")));
    assert!(texts.iter().any(|t| t == "[STARTERS SAFE]"));
    assert!(texts.iter().all(|t| !t.is_empty() && t.is_ascii()));

    // Updating draft refreshes banner text directly.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.rule0_draft.starting_life = 30;
        session.rule0_draft_decklist_visibility = DecklistVisibility::Open;
    }
    app.update();

    let mut q2 = app
        .world_mut()
        .query_filtered::<bevy::ecs::entity::Entity, (With<G143Rule0DiffBannerMarker>, With<Node>)>(
        );
    let banner = q2.single(app.world()).expect("updated lobby rule0 banner");
    let updated_texts = collect_subtree_texts(app.world(), banner);
    assert!(
        updated_texts
            .iter()
            .any(|t| t.contains("life 40->30") && t.contains("visibility closed->open")),
        "expected live diff text in {updated_texts:?}"
    );

    // Invalid draft shows fail-closed crimson badge.
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .rule0_draft
        .format_id = "nonexistent_format".to_owned();
    app.update();

    let mut q3 = app
        .world_mut()
        .query_filtered::<bevy::ecs::entity::Entity, (With<G143Rule0DiffBannerMarker>, With<Node>)>(
        );
    let banner = q3.single(app.world()).expect("invalid lobby rule0 banner");
    let invalid_texts = collect_subtree_texts(app.world(), banner);
    assert!(
        invalid_texts
            .iter()
            .any(|t| t.contains("Invalid Rule-0 draft"))
    );
    assert!(invalid_texts.iter().any(|t| t == "[INVALID DRAFT]"));
}

#[test]
fn visible_tabletop_hover_banner_appears_on_inspect_and_clears_when_idle() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    let card = GuiCardView {
        object_id: 77,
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
    }
    app.update();

    // No card hovered -> no hover banner spawned.
    let mut empty_q = app
        .world_mut()
        .query_filtered::<bevy::ecs::entity::Entity, With<G143CardHoverBannerMarker>>();
    assert_eq!(empty_q.iter(app.world()).count(), 0);

    // Hover card 77 -> visible banner with pure-ASCII title, shape tags, and reminder count.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        let _ = session.gui.apply(ArenaUiInput::HoverCard(Some(77)));
    }
    app.update();

    let mut active_q = app
        .world_mut()
        .query_filtered::<bevy::ecs::entity::Entity, (With<G143CardHoverBannerMarker>, With<Node>)>(
        );
    let banner = active_q
        .single(app.world())
        .expect("active tabletop hover banner");
    let texts = collect_subtree_texts(app.world(), banner);
    assert!(texts.iter().any(|t| t == "Hover: Astral Sentinel"));
    assert!(
        texts
            .iter()
            .any(|t| t.contains("SUN") && t.contains("1 reminder(s) folded")),
        "expected shape-coded pip tag and reminder count in {texts:?}"
    );
    assert!(texts.iter().all(|t| !t.is_empty() && t.is_ascii()));

    // Clear hover -> banner removed cleanly.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        let _ = session.gui.apply(ArenaUiInput::HoverCard(None));
    }
    app.update();

    let mut cleared_q = app
        .world_mut()
        .query_filtered::<bevy::ecs::entity::Entity, With<G143CardHoverBannerMarker>>();
    assert_eq!(cleared_q.iter(app.world()).count(), 0);
}
