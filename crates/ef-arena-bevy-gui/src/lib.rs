//! Launchable Bevy `0.20.1` 4-player MTG Arena Commander GUI client uniting
//! `ef-commander-live-session`, `ef-commander-tcp-net`, and `ef-arena-gui-state`.

#![forbid(unsafe_code)]

pub mod adapter;
pub mod error;
pub mod plugin;
pub mod ruleset_bridge;
pub mod showcase;
pub mod ui;

pub use adapter::{
    DEFAULT_POD_SEED, LiveSessionPodHandler, SharedLiveSessionPodHandler, card_view_to_gui,
    deck_id_from_str, deck_slug_for_gui, format_mana_cost, format_mana_pool,
    gui_intent_to_client_command, lobby_snapshot_to_gui_view, mana_pool_total,
    phase_to_combat_mode, phase_to_phase_stop, project_match_summary, project_mulligan_view,
    project_snapshot_to_gui_view, seat_id, seat_u8,
};
pub use error::ArenaGuiError;
#[cfg(feature = "native-window")]
pub use plugin::run_native_arena_gui;
pub use plugin::{
    ArenaBevyGuiPlugin, ArenaBevyScreenState, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    build_headless_arena_app, run_headless_pod_server,
};
pub use showcase::{
    ArenaBevyGuiShowcaseReport, run_arena_bevy_gui_showcase, run_arena_bevy_gui_showcase_json,
};
pub use ui::{
    ArenaButtonAction, ArenaButtonStyle, ArenaScreenMarker, ArenaUiRoot,
    arena_handle_button_interactions, arena_handle_keyboard_shortcuts, arena_sync_ui_tree,
    arena_update_button_hover_visuals, setup_arena_ui_root,
};
