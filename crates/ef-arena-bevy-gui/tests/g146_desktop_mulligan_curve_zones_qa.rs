//! G146.24 Bevy ECS integration QA tests:
//!
//! 1. Mulligan Coach probability strip stays single-line (`FlexWrap::NoWrap` +
//!    `LineBreak::NoWrap` + parent `max_width >= 1100 px`) so `Mull: 0)` never wraps awkwardly
//!    at `1440x900` (`B0004`-safe, pure ASCII).
//! 2. Deckbuilder live legality/mana-curve quick-status line reflects loaded archetype card counts,
//!    land/nonland split, average MV, and legality status (`LEGAL` / `ERR`).
//! 3. Tabletop active player dock renders scannable `LIB:<n>`, `GY:<n>`, and `EX:<n>` badges
//!    inside the `240px` left dock budget.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::query::With;
use bevy::text::{LineBreak, TextLayout};
use bevy::ui::widget::Text;
use bevy::ui::{FlexWrap, Node, Val};
use ef_arena_bevy_gui::{
    ActiveSeatZoneBadgeMarker, ActiveSeatZoneBadgesMarker, ArenaButtonAction, ArenaGuiLaunchConfig,
    ArenaGuiSessionResource, DeckbuilderQuickStatusStripMarker, DeckbuilderQuickStatusTextMarker,
    MulliganProbabilityReadoutMarker, MulliganProbabilityStripMarker, build_headless_arena_app,
};
use ef_arena_gui_state::{
    ArenaScreen, CardKindFlag, CardZone, CombatStepMode, GuiCardView, GuiTableView, LegalityStatus,
    LocalPlayerView, PhaseStop, SeatTurnState,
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

fn sample_card(id: u64, name: &str, cost: &str, mv: u8, type_line: &str) -> GuiCardView {
    GuiCardView {
        object_id: id,
        name: name.to_owned(),
        mana_cost: cost.to_owned(),
        mana_value: mv,
        type_line: type_line.to_owned(),
        oracle_text: String::new(),
        power: None,
        toughness: None,
        controller_seat: 0,
        owner_seat: 0,
        zone: CardZone::Hand,
        legality: LegalityStatus::Playable,
        tapped: false,
        kind_flag: CardKindFlag::Standard,
        token_count: 1,
        commander_tax: 0,
        counters: BTreeMap::new(),
        badges: Vec::new(),
        art_key: String::new(),
        color_identity: "WU".to_owned(),
    }
}

#[test]
fn mulligan_probability_strip_enforces_single_line_layout() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::MulliganModal;
        session.gui.mulligan.hand = vec![
            sample_card(1, "Plains", "", 0, "Basic Land -- Plains"),
            sample_card(2, "Island", "", 0, "Basic Land -- Island"),
            sample_card(3, "Command Tower", "", 0, "Land"),
            sample_card(4, "Sol Ring", "{1}", 1, "Artifact"),
            sample_card(5, "Swords to Plowshares", "{W}", 1, "Instant"),
            sample_card(6, "Arcane Signet", "{2}", 2, "Artifact"),
            sample_card(7, "Counterspell", "{U}{U}", 2, "Instant"),
        ];
        session.gui.mulligan.mulligan_count = 0;
        session.gui.mulligan.free_first_mulligan_available = true;
        session.gui.mulligan.bottom_required = 0;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let world = app.world_mut();
    let (strip_entity, strip_node, strip_parent) = world
        .query_filtered::<(Entity, &Node, &ChildOf), With<MulliganProbabilityStripMarker>>()
        .single(world)
        .expect("MulliganProbabilityStripMarker");
    assert_eq!(strip_node.flex_wrap, FlexWrap::NoWrap);
    let parent_node = world
        .get::<Node>(strip_parent.parent())
        .expect("coach box Node");
    match parent_node.max_width {
        Val::Px(w) => assert!(
            w >= 1_100.0,
            "coach box max_width {w}px too narrow for single-line probability strip"
        ),
        other => panic!("expected Val::Px max_width, got {other:?}"),
    }

    let strip_texts = collect_subtree_texts_checked(world, strip_entity);
    assert!(strip_texts.iter().all(|t| t.is_ascii()));

    let (readout_text, layout) = world
        .query_filtered::<(&Text, &TextLayout), With<MulliganProbabilityReadoutMarker>>()
        .single(world)
        .expect("MulliganProbabilityReadoutMarker");
    assert_eq!(layout.linebreak, LineBreak::NoWrap);
    assert!(readout_text.0.contains("Bottom Now: 0 (Next Mull: 0)"));
}

#[test]
fn deckbuilder_quick_status_line_tracks_archetype_and_legality() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::Deckbuilder;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    // Load Rule-0 Showcase (100 cards, flags Mana Crypt / Lightning Bolt).
    let click_ent = app
        .world_mut()
        .spawn((
            ArenaButtonAction::LoadDeckArchetype("rule0_showcase"),
            #[allow(deprecated)]
            bevy::ui::Interaction::Pressed,
        ))
        .id();
    app.update();
    app.world_mut().despawn(click_ent);
    app.update();

    let strip_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<DeckbuilderQuickStatusStripMarker>, With<Node>)>();
        let strip = q.single(app.world()).expect("quick status strip");
        collect_subtree_texts_checked(app.world(), strip)
    };
    assert!(strip_texts.iter().all(|t| t.is_ascii()));

    let status_text = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<DeckbuilderQuickStatusTextMarker>>();
        q.single(app.world()).expect("quick status text").0.clone()
    };
    assert!(status_text.contains("Status: "));
    assert!(
        status_text.contains("ERR"),
        "expected ERR on rule0_showcase: {status_text}"
    );
    assert!(status_text.contains("100 Cards"));
    assert!(status_text.contains("Avg MV: "));
    assert!(status_text.contains("Curve: "));
}

#[test]
fn tabletop_active_seat_renders_lib_gy_ex_quick_count_badges() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    let table = GuiTableView {
        turn_number: 5,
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
            available_mana: 6,
            land_drops_remaining: 1,
            library_count: 82,
            graveyard_count: 7,
            exile_count: 3,
            hand: Vec::new(),
            battlefield: Vec::new(),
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
    };
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::LiveTabletop;
        session.gui.table = Some(table);
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<ActiveSeatZoneBadgesMarker>, With<Node>)>();
        let row = q.single(app.world()).expect("active seat zone badges row");
        collect_subtree_texts_checked(app.world(), row)
    };
    assert!(texts.iter().all(|t| t.is_ascii()));
    assert!(
        texts.iter().any(|t| t == "LIB:82"),
        "missing LIB:82 in {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t == "GY:7"),
        "missing GY:7 in {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t == "EX:3"),
        "missing EX:3 in {texts:?}"
    );

    let badge_count = app
        .world_mut()
        .query_filtered::<Entity, (With<ActiveSeatZoneBadgeMarker>, With<Node>)>()
        .iter(app.world())
        .count();
    assert_eq!(badge_count, 3);
}
