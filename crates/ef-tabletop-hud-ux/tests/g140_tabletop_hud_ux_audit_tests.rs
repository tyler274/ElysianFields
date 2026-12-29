//! Regression tests for the `ef-tabletop-hud-ux` hardening audit.

#![forbid(unsafe_code)]

use ef_mtg_rules::{Color, ManaCost, ManaSymbol, ObjectId};
use ef_tabletop_hud_ux::autotapper::MAX_AUTOTAP_HISTORY;
use ef_tabletop_hud_ux::{AutoTapPlanner, ManaSourceState, PixelRect, ViewportSize};

#[test]
fn autotapper_failed_preview_does_not_pollute_undo_stack_and_history_is_bounded() {
    let sources = vec![ManaSourceState::basic_land(
        ObjectId(1),
        "Plains",
        Color::White,
    )];
    let mut planner = AutoTapPlanner::new(sources);
    let unpayable = ManaCost::new(vec![ManaSymbol::Generic(5)]);

    assert!(planner.preview_cost(&unpayable).is_err());
    assert_eq!(planner.undo_depth(), 0);
    assert!(planner.undo().is_err());

    let payable = ManaCost::new(vec![ManaSymbol::Colored(Color::White)]);
    for _ in 0..(MAX_AUTOTAP_HISTORY + 12) {
        let _ = planner.preview_cost(&payable).expect("payable cost");
    }
    assert_eq!(planner.undo_depth(), MAX_AUTOTAP_HISTORY);
}

#[test]
fn pixel_rect_fits_within_rejects_u32_overflow() {
    let vp = ViewportSize::new(u32::MAX, u32::MAX);
    let overflowing = PixelRect::new(u32::MAX, 0, 10, 10);
    assert!(!overflowing.fits_within(vp));

    let overflowing_y = PixelRect::new(0, u32::MAX, 10, 10);
    assert!(!overflowing_y.fits_within(vp));

    let valid = PixelRect::new(100, 100, 200, 150);
    assert!(valid.fits_within(ViewportSize::new(1280, 720)));
}

#[cfg(feature = "bevy-plugin")]
#[test]
fn bevy_hud_scrubs_non_ascii_bounds_text_resets_cleanly_and_avoids_b0004() {
    use std::collections::{BTreeMap, BTreeSet};

    use bevy::MinimalPlugins;
    use bevy::app::App;
    use bevy::ecs::hierarchy::ChildOf;
    use bevy::ui::Node;
    use bevy::ui::widget::Text;
    use ef_arena_table_ux::{CombatRole, PermanentVisualSnapshot};
    use ef_mtg_rules::{CardDefId, PlayerId, SummoningSickness, TapState};
    use ef_tabletop_hud_ux::HintGuidanceMode;
    use ef_tabletop_hud_ux::bevy_plugin::{
        HudSetGuidanceModeEvent, HudUpdateGroupingEvent, MAX_HUD_TEXT_BYTES,
        TabletopHudUxBevyPlugin, TabletopHudUxState,
    };

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TabletopHudUxBevyPlugin));
    app.update();

    app.world_mut().write_message(HudSetGuidanceModeEvent {
        mode: HintGuidanceMode::ExperiencedMinimal,
    });
    app.world_mut().write_message(HudUpdateGroupingEvent {
        permanents: vec![PermanentVisualSnapshot {
            object_id: ObjectId(42),
            owner: PlayerId(1),
            controller: PlayerId(1),
            card_def_id: CardDefId("tok_audit".to_owned()),
            name: format!("Sol\n\u{2014}Token {}", "X".repeat(320)),
            is_token: true,
            is_commander: false,
            is_mythic: false,
            is_land: false,
            is_creature: true,
            tapped_state: TapState::Untapped,
            summoning_sickness: SummoningSickness::Ready,
            base_power: Some(1),
            base_toughness: Some(1),
            effective_power: Some(1),
            effective_toughness: Some(1),
            marked_damage: 0,
            counters: BTreeMap::new(),
            keywords: BTreeSet::new(),
            attachment_signature: Vec::new(),
            combat_role: CombatRole::Idle,
            path_aura_id: None,
        }],
    });
    app.update();

    let world = app.world_mut();
    let mut text_q = world.query::<&Text>();
    for text in text_q.iter(world) {
        assert!(text.0.is_ascii(), "non-ASCII HUD text: {:?}", text.0);
        assert!(
            text.0.len() <= MAX_HUD_TEXT_BYTES,
            "HUD text exceeded bound: {}",
            text.0.len()
        );
        assert!(!text.0.contains('\n'), "newline in HUD text: {:?}", text.0);
    }

    let mut node_child_q = world.query::<(&Node, &ChildOf)>();
    let parents: Vec<_> = node_child_q
        .iter(world)
        .map(|(_, child_of)| child_of.parent())
        .collect();
    for parent in parents {
        assert!(
            world.get::<Node>(parent).is_some(),
            "HUD Node parent {parent:?} missing Node component"
        );
    }

    let mut state = world.resource_mut::<TabletopHudUxState>();
    assert!(state.grouping.is_some());
    state.reset_for_new_match();
    assert_eq!(state.guidance_mode, HintGuidanceMode::ExperiencedMinimal);
    assert!(state.grouping.is_none());
    assert!(state.autotap_preview.is_none());
    assert!(state.last_error.is_none());
}
