#![cfg(feature = "bevy-plugin")]

use bevy::MinimalPlugins;
use bevy::app::App;
use ef_arena_ux::bevy_plugin::{
    ArenaUxBevyPlugin, ArenaUxControlModeButton, ArenaUxHudRoot, ArenaUxManaSourceChip,
    ArenaUxState, ComputeAutoTapEvent, ShowActionTooltipEvent, UpdateCombatPreviewEvent,
};
use ef_arena_ux::{CombatPreviewCreature, ControlMode, ManaSourceSpec, SourcePriority};
use ef_mtg_rules::{
    ActionLegality, Color, CommanderStatus, ManaCost, ManaSymbol, ObjectId, TapState,
};
use ef_mtg_tutorial::GuidanceLevel;

#[test]
fn arena_ux_plugin_computes_auto_tap_preview_and_tooltip() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ArenaUxBevyPlugin));
    app.update();

    assert_eq!(
        app.world_mut()
            .query::<&ArenaUxHudRoot>()
            .iter(app.world())
            .count(),
        1
    );
    assert_eq!(
        app.world_mut()
            .query::<&ArenaUxControlModeButton>()
            .iter(app.world())
            .count(),
        1
    );

    let sources = vec![
        ManaSourceSpec {
            object_id: ObjectId(10),
            produces: vec![Color::Blue],
            produces_colorless: false,
            priority: SourcePriority::Basic,
            tapped: TapState::Untapped,
        },
        ManaSourceSpec {
            object_id: ObjectId(20),
            produces: vec![Color::Blue, Color::Red],
            produces_colorless: false,
            priority: SourcePriority::Dual,
            tapped: TapState::Untapped,
        },
    ];

    app.world_mut().write_message(ComputeAutoTapEvent {
        sources,
        cost: ManaCost::new(vec![ManaSymbol::Colored(Color::Blue)]),
        locked_sources: vec![],
    });
    app.world_mut().write_message(UpdateCombatPreviewEvent {
        attacker: CombatPreviewCreature {
            object_id: ObjectId(100),
            power: 4,
            toughness: 4,
            marked_damage: 0,
            keywords: vec![],
            commander_status: CommanderStatus::Commander,
        },
        blockers: vec![],
    });
    app.world_mut().write_message(ShowActionTooltipEvent {
        action_label: "Cast Counterspell".to_owned(),
        legality: ActionLegality::Legal,
        guidance: GuidanceLevel::HandHeld,
    });
    app.update();

    let state = app.world().resource::<ArenaUxState>();
    assert_eq!(state.priority_config.control_mode, ControlMode::SmartPass);
    assert_eq!(state.planned_tap_sources, vec![ObjectId(10)]);
    assert_eq!(
        state
            .combat_preview
            .as_ref()
            .expect("combat preview")
            .commander_damage_delta,
        4
    );
    assert!(
        state
            .active_tooltip
            .as_ref()
            .expect("tooltip")
            .headline
            .contains("Cast Counterspell")
    );
    assert_eq!(
        app.world_mut()
            .query::<&ArenaUxManaSourceChip>()
            .iter(app.world())
            .count(),
        2
    );
}
