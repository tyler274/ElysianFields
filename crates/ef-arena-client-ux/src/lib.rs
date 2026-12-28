//! Pure-Rust headless MTG Arena multiplayer client UX ViewModel and reducer designed to
//! drop cleanly into `ef-arena-bevy-gui`.
//!
//! Includes:
//! - Dedicated server lobby browser (`LobbyBrowserState`)
//! - Interactive targeting arrows & multi-target selector (`TargetingOverlay`)
//! - LIFO stack visualizer & F2/F6/Full-Control priority strip (`StackInspectorState`)
//! - Card zoom & oracle hover inspector with DFC flip (`CardInspectorPanel`)
//! - Redacted zone drawer viewer with tutor search (`ZoneDrawerState`)
//! - Multi-blocker combat damage order modal with lethal/trample math (`BlockerOrderModal`)
//! - Dual-track phase stops bar & CR 903.9a command-zone modal (`PhaseStopsBar`, `CommandZonePromptModal`)

#![forbid(unsafe_code)]

pub mod combat_modal;
pub mod digest;
pub mod draw_odds_and_autopass_ux;
pub mod error;
pub mod inspector;
pub mod lobby_browser;
pub mod phase_and_cz;
pub mod showcase;
pub mod stack_priority;
pub mod state;
pub mod targeting;
pub mod zone_drawer;

pub use combat_modal::{
    AttackerDamageProfile, BlockerDamageSlot, BlockerOrderEntry, BlockerOrderModal,
    CombatDamagePreview, ConfirmedBlockerOrder,
};
pub use digest::{fnv1a_64, json_digest};
pub use draw_odds_and_autopass_ux::{
    AutoPassUxBanner, AutoPassUxInputs, AutoPassUxStatus, DRAW_ODDS_BPS_SCALE, DrawOddsError,
    MAX_HYPERGEOM_POPULATION, checked_comb_u128, decide_auto_pass_status_pure,
    evaluate_auto_pass_ux_banner, gcd_u128, hypergeometric_at_least_bps, hypergeometric_exact_bps,
};
pub use error::ArenaClientUxError;
pub use inspector::{
    CardFaceView, CardInspectorPanel, CommanderDamageSummary, InspectableCardView, InspectedFace,
    ManaPip, RulingTip, parse_color_identity_pips, parse_mana_pips,
};
pub use lobby_browser::{
    CreateRoomForm, CreateRoomRequest, LobbyBrowserState, LobbyFilter, LobbyRoomFormat,
    PasswordPromptModal, RoomLifecycleStatus, RoomPrivacy, RoomSummaryView, SpectatorPolicy,
};
pub use phase_and_cz::{
    CommandZoneDecision, CommandZoneDestination, CommandZonePromptModal, PendingCommandZonePrompt,
    PhaseStopPillView, PhaseStopsBar, TurnOwnership,
};
pub use showcase::{
    ArenaClientUxShowcaseReport, showcase_arena_client_ux, showcase_arena_client_ux_json,
};
pub use stack_priority::{
    FullControlHold, PriorityControlKind, PriorityControlView, PriorityYieldMode, StackCardView,
    StackInspectorState, StackTargetLink, seat_color_hex, seat_color_name,
};
pub use state::{
    ArenaClientUxState, ClientUxAction, ClientUxInput, ClientUxToast, DEFAULT_UX_TOAST_TTL_TICKS,
    MAX_UX_TOASTS,
};
pub use targeting::{
    ArrowColorRole, ArrowCurveKind, ConfirmedTargetingSelection, TargetAnchor,
    TargetingArrowDescriptor, TargetingConstraints, TargetingOverlay, UiPoint,
};
pub use zone_drawer::{
    CardTypeTab, DrawerZoneKind, ZoneCardClickOutcome, ZoneCardEntry, ZoneDrawerState,
    ZoneSortOrder,
};
