//! Clean-room UI tests for Wave G210.3 live tabletop UX polish.
//!
//! Covers:
//! 1. 4-player compass opponent HUD pods (`Left=P2`, `Top=P3`, `Right=P4`).
//! 2. MTG Arena right-side LIFO stack tray (collapsed empty state + LIFO `[TOP]` ordering).
//! 3. Turn/priority action banner text and live rendering.
//! 4. Hand card playability rim glow + art thumbnail slot preserving 4-band art windows.

#![forbid(unsafe_code)]

use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ui::widget::Text;
use bevy::ui::{BorderColor, Node, Val};
use ef_arena_bevy_gui::DEFAULT_POD_SEED;
use ef_arena_bevy_gui::plugin::{
    ArenaClientUxResource, ArenaGuiLaunchConfig, ArenaGuiSessionResource, build_headless_arena_app,
};
use ef_arena_bevy_gui::ui::{
    CompassOpponentPodMarker, HandCardArtThumbnailSlotMarker, HandCardArtWindow,
    HandCardPlayabilityGlowMarker, OpponentCompassSlot, TabletopLiveStackTrayMarker,
    TabletopPriorityBannerMarker, format_priority_banner_text, opponent_compass_slot,
    opponent_compass_slot_for,
};
use ef_arena_client_ux::StackCardView;
use ef_arena_gui_state::{ArenaUiInput, CombatStepMode, LegalityStatus, PhaseStop, TargetMode};

fn collect_subtree_texts(
    world: &bevy::ecs::world::World,
    root: bevy::ecs::entity::Entity,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(e) = stack.pop() {
        if let Some(t) = world.get::<Text>(e) {
            out.push(t.0.clone());
        }
        if let Some(ch) = world.get::<Children>(e) {
            for &c in ch.iter().rev() {
                stack.push(c);
            }
        }
    }
    out
}

fn live_tabletop_app() -> bevy::app::App {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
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
        .expect("live tabletop snapshot");
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ArenaUiInput::ApplyTableSnapshot(Box::new(table)));
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    app
}

#[test]
fn compass_slots_map_four_player_opponents_left_top_right() {
    assert_eq!(opponent_compass_slot(0), OpponentCompassSlot::Bottom);
    assert_eq!(opponent_compass_slot(1), OpponentCompassSlot::Left);
    assert_eq!(opponent_compass_slot(2), OpponentCompassSlot::Top);
    assert_eq!(opponent_compass_slot(3), OpponentCompassSlot::Right);
    // Relative compass mapping when local client sits at Seat 2 (P3).
    assert_eq!(opponent_compass_slot_for(2, 2), OpponentCompassSlot::Bottom);
    assert_eq!(opponent_compass_slot_for(3, 2), OpponentCompassSlot::Left);
    assert_eq!(opponent_compass_slot_for(0, 2), OpponentCompassSlot::Top);
    assert_eq!(opponent_compass_slot_for(1, 2), OpponentCompassSlot::Right);

    let mut app = live_tabletop_app();
    let pods: Vec<(u8, Vec<String>)> = app
        .world_mut()
        .query::<(&CompassOpponentPodMarker, bevy::ecs::entity::Entity)>()
        .iter(app.world())
        .map(|(m, e)| (m.0, collect_subtree_texts(app.world(), e)))
        .collect();
    assert_eq!(pods.len(), 3, "expected 3 compass opponent pods");
    for seat in [1_u8, 2_u8, 3_u8] {
        let (_, texts) = pods
            .iter()
            .find(|(s, _)| *s == seat)
            .unwrap_or_else(|| panic!("missing compass pod for seat {seat}"));
        let joined = texts.join(" | ");
        let label = match seat {
            1 => "WEST P2",
            2 => "NORTH P3",
            _ => "EAST P4",
        };
        assert!(
            joined.contains(label),
            "seat {seat} pod missing {label:?}: {joined:?}"
        );
        assert!(joined.is_ascii(), "non-ASCII compass pod text: {joined:?}");
    }

    // Verify Seat 0 (P1) renders as NORTH P1 when local client sits at Seat 2 (P3).
    let mut table = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .clone()
        .expect("table");
    if let Some(opp) = table.opponents.iter_mut().find(|o| o.seat == 2) {
        opp.seat = 0;
        opp.player_name = "SeatZero".to_owned();
    }
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.local_seat = 2;
        session.queue_input(ArenaUiInput::ApplyTableSnapshot(Box::new(table)));
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    let rel_pods: Vec<(u8, String)> = app
        .world_mut()
        .query::<(&CompassOpponentPodMarker, bevy::ecs::entity::Entity)>()
        .iter(app.world())
        .map(|(m, e)| (m.0, collect_subtree_texts(app.world(), e).join(" | ")))
        .collect();
    assert_eq!(
        rel_pods.len(),
        3,
        "expected all 3 opponents when local_seat=2"
    );
    let (_, p0_txt) = rel_pods
        .iter()
        .find(|(s, _)| *s == 0)
        .expect("missing compass pod for seat 0 when local_seat=2");
    assert!(p0_txt.contains("NORTH P1"), "got {p0_txt:?}");
}

#[test]
fn stack_tray_collapses_when_empty_and_renders_lifo_when_populated() {
    let mut app = live_tabletop_app();
    {
        let (tray_e, _) = app
            .world_mut()
            .query_filtered::<(bevy::ecs::entity::Entity, &Node), With<TabletopLiveStackTrayMarker>>()
            .single(app.world())
            .expect("TabletopLiveStackTrayMarker (empty)");
        let texts = collect_subtree_texts(app.world(), tray_e);
        assert!(
            texts.iter().any(|t| t == "STACK [EMPTY]"),
            "expected collapsed empty stack tray, got {texts:?}"
        );
    }

    {
        let mut ux = app.world_mut().resource_mut::<ArenaClientUxResource>();
        // `ux.stack_inspector.entries` is stored LIFO top-first (`rank: 1, resolves_next: true` at index 0).
        ux.0.stack_inspector.entries = vec![
            StackCardView {
                rank: 1,
                resolves_next: true,
                stack_id: 102,
                source_object_id: 2,
                label: "Counterspell".to_owned(),
                controller_seat: 1,
                controller_color_hex: "#33cc88".to_owned(),
                controller_color_name: "Green".to_owned(),
                kind_label: "Spell".to_owned(),
                mana_cost: "{U}{U}".to_owned(),
                oracle_preview: "Counter target spell.".to_owned(),
                is_ability: false,
                target_links: Vec::new(),
            },
            StackCardView {
                rank: 2,
                resolves_next: false,
                stack_id: 101,
                source_object_id: 1,
                label: "Lightning Bolt".to_owned(),
                controller_seat: 0,
                controller_color_hex: "#33aaff".to_owned(),
                controller_color_name: "Blue".to_owned(),
                kind_label: "Spell".to_owned(),
                mana_cost: "{R}".to_owned(),
                oracle_preview: "Deal 3 damage to any target.".to_owned(),
                is_ability: false,
                target_links: Vec::new(),
            },
        ];
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let (tray_e, _) = app
        .world_mut()
        .query_filtered::<(bevy::ecs::entity::Entity, &Node), With<TabletopLiveStackTrayMarker>>()
        .single(app.world())
        .expect("TabletopLiveStackTrayMarker (populated)");
    let texts = collect_subtree_texts(app.world(), tray_e);
    let top_pos = texts
        .iter()
        .position(|t| t.contains("[TOP] Counterspell"))
        .expect("expected Counterspell at [TOP]");
    let bottom_pos = texts
        .iter()
        .position(|t| t.contains("[1] Lightning Bolt"))
        .expect("expected Lightning Bolt at [1]");
    assert!(
        top_pos < bottom_pos,
        "stack tray must render LIFO top-first: {texts:?}"
    );
}

#[test]
fn priority_banner_covers_all_action_prompts_and_renders_live() {
    assert!(
        format_priority_banner_text(
            CombatStepMode::DeclareAttackers,
            false,
            false,
            0,
            0,
            PhaseStop::Attackers
        )
        .contains("DECLARE ATTACKERS")
    );
    assert!(
        format_priority_banner_text(
            CombatStepMode::DeclareBlockers,
            false,
            false,
            0,
            0,
            PhaseStop::Blockers
        )
        .contains("DECLARE BLOCKERS")
    );
    assert!(
        format_priority_banner_text(CombatStepMode::None, true, false, 0, 0, PhaseStop::Main1)
            .contains("SELECT TARGET")
    );
    assert!(
        format_priority_banner_text(CombatStepMode::None, false, true, 0, 0, PhaseStop::Main1)
            .contains("RESPOND OR RESOLVE")
    );
    assert!(
        format_priority_banner_text(CombatStepMode::None, false, false, 0, 0, PhaseStop::Main1)
            .contains("YOUR PRIORITY")
    );
    assert!(
        format_priority_banner_text(CombatStepMode::None, false, false, 2, 0, PhaseStop::Main2)
            .contains("WAITING FOR P3")
    );

    let mut app = live_tabletop_app();
    let (banner_e, _) = app
        .world_mut()
        .query_filtered::<(bevy::ecs::entity::Entity, &Node), With<TabletopPriorityBannerMarker>>()
        .single(app.world())
        .expect("TabletopPriorityBannerMarker");
    let texts = collect_subtree_texts(app.world(), banner_e);
    assert!(!texts.is_empty());
    assert!(texts.iter().all(|t| t.is_ascii()));
    assert!(!matches!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .target_mode,
        TargetMode::Selecting(_)
    ));
}

#[test]
fn hand_cards_have_playability_rim_glow_and_thumbnail_slot_preserving_four_bands() {
    let mut app = live_tabletop_app();
    let mut table = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .clone()
        .expect("table");
    if let Some(first) = table.local_player.hand.first_mut() {
        first.legality = LegalityStatus::Playable;
    }
    if let Some(second) = table.local_player.hand.get_mut(1) {
        second.legality = LegalityStatus::NotPlayable;
    }
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ArenaUiInput::ApplyTableSnapshot(Box::new(table)));
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let glow_borders: Vec<f32> = app
        .world_mut()
        .query_filtered::<(&Node, &BorderColor), With<HandCardPlayabilityGlowMarker>>()
        .iter(app.world())
        .map(|(n, _)| match n.border.left {
            Val::Px(px) => px,
            _ => 0.0,
        })
        .collect();
    assert!(
        !glow_borders.is_empty(),
        "expected hand card rim glow markers"
    );
    assert!(
        glow_borders.iter().any(|&w| w >= 2.5),
        "expected >= 2.5px rim glow on playable card, got {glow_borders:?}"
    );
    assert!(
        glow_borders.iter().any(|&w| (w - 1.5).abs() < 0.01),
        "expected 1.5px subdued rim on unplayable card, got {glow_borders:?}"
    );

    let thumb_count = app
        .world_mut()
        .query_filtered::<bevy::ecs::entity::Entity, With<HandCardArtThumbnailSlotMarker>>()
        .iter(app.world())
        .count();
    let art_bands: Vec<usize> = app
        .world_mut()
        .query_filtered::<&Children, With<HandCardArtWindow>>()
        .iter(app.world())
        .map(|c| c.len())
        .collect();
    assert_eq!(thumb_count, art_bands.len());
    assert!(art_bands.iter().all(|&n| n == 4));
}
