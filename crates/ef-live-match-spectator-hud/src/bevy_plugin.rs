//! Opt-in Bevy `0.20.1` plugin wiring [`BroadcastSpectatorHud`] to a
//! `bevy_ui` + `bevy_feathers` + `bevy_picking` broadcast spectator HUD.
//!
//! Strictly preserves anti-snipe delay gating and hidden-info redaction: every
//! rendered view flows exclusively through [`BroadcastSpectatorHud::latest_view`]
//! or [`BroadcastSpectatorHud::jump_to_bookmark`] under `requested_mode`.

use std::collections::BTreeMap;

use bevy::app::{App, Plugin, Startup, Update};
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::observer::On;
use bevy::ecs::query::{With, Without};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::feathers::controls::ButtonVariant;
use bevy::feathers::dark_theme::create_dark_theme;
use bevy::feathers::rounded_corners::RoundedCorners;
use bevy::feathers::theme::{
    InheritableThemeTextColor, SurfaceLevel, ThemeBackgroundColor, ThemeBorderColor, ThemeContext,
    UiTheme,
};
use bevy::feathers::tokens;
use bevy::picking::events::{PointerClick, PointerOut, PointerOver};
use bevy::picking::hover::Hovered;
use bevy::ui::widget::Text;
use bevy::ui::{
    AlignItems, BackgroundColor, BorderColor, Display, FlexDirection, JustifyContent, Node, UiRect,
    Val, px,
};
use bevy::ui_widgets::Button;

use crate::bookmarks::HighlightKind;
use crate::delay::BroadcastAccessMode;
use crate::odds::{DecklistEntry, SeatZoneState};
use crate::sidebar::DecklistRedactionMode;
use crate::win_prob::SeatWinProbInput;
use crate::{BroadcastSpectatorHud, HudFrameView};

/// Root marker component for the Feathers-styled broadcast spectator HUD.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SpectatorHudRoot;

/// Marker component for the HUD header text line (match ID, visible tick, turn).
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SpectatorHeaderText;

/// Marker component for the anti-snipe privacy & redaction badge text.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SpectatorPrivacyBadge;

/// Marker component for each seat's proportional win-probability bar segment.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpectatorWinProbBarSegment {
    pub seat_id: u8,
    /// Pure integer win probability share summing strictly to `10_000` bps.
    pub share_bps: u16,
}

/// Marker component for each seat's top-deck odds ticker row.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpectatorOddsRow {
    pub seat_id: u8,
    pub remaining_library_count: u32,
}

/// Marker component for each seat's decklist sidebar panel (carrying redaction flag).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpectatorSeatSidebarPanel {
    pub seat_id: u8,
    /// `true` when private hand identities are redacted from this UI panel.
    pub redacted: bool,
    /// Total cards currently in hand (always visible as a scalar count on the HUD).
    pub public_hand_count: u32,
}

/// Marker component for each clickable highlight bookmark chip.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct SpectatorBookmarkButton {
    pub bookmark_id: String,
    pub tick: u64,
    pub kind: HighlightKind,
}

/// ECS message initializing a broadcast spectator session.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SpectatorInitMatchEvent {
    pub match_id: String,
    pub delay_ticks: u64,
    pub capacity: usize,
    pub draw_horizon: u32,
    pub decklists: BTreeMap<u8, Vec<DecklistEntry>>,
    pub named_outs: BTreeMap<u8, Vec<String>>,
    pub initial_mode: BroadcastAccessMode,
}

/// ECS message ingesting an authoritative simulation frame into the ring buffer.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SpectatorIngestFrameEvent {
    pub tick: u64,
    pub turn: u32,
    pub timestamp_secs: u64,
    pub active_seat_id: u8,
    pub seats: Vec<SeatWinProbInput>,
    pub seat_zones: BTreeMap<u8, SeatZoneState>,
    pub stack_headline: Option<String>,
}

/// ECS message requesting a viewer access mode change (still gated by `caster_live_override`).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpectatorSetAccessModeEvent {
    pub mode: BroadcastAccessMode,
}

/// ECS message toggling the authorized caster live-feed override.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpectatorSetCasterLiveOverrideEvent {
    pub enabled: bool,
}

/// ECS message updating the anti-snipe delay window (`0..=600` ticks).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpectatorSetDelayTicksEvent {
    pub delay_ticks: u64,
}

/// ECS message recording a timestamped highlight bookmark.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SpectatorAddBookmarkEvent {
    pub bookmark_id: String,
    pub tick: u64,
    pub turn: u32,
    pub timestamp_secs: u64,
    pub kind: HighlightKind,
    pub headline: String,
    pub featured_seat_id: u8,
}

/// ECS message jumping the HUD view to a delay-gated highlight bookmark.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SpectatorJumpBookmarkEvent {
    pub bookmark_id: String,
}

/// ECS message returning the HUD view to the latest visible frame under `requested_mode`.
#[derive(Message, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SpectatorReturnLiveEvent;

/// Bevy ECS resource wrapping [`BroadcastSpectatorHud`] with strict delay & redaction gating.
#[derive(Resource, Debug, Clone)]
pub struct SpectatorHudState {
    /// Authoritative broadcast spectator HUD state engine (`None` until initialized).
    pub hud: Option<BroadcastSpectatorHud>,
    /// Requested access mode (enforced through `hud`'s `effective_mode` privacy gate).
    pub requested_mode: BroadcastAccessMode,
    /// Latest delay-gated, redaction-safe frame view materialized into the UI.
    pub latest_view: Option<HudFrameView>,
    /// Active bookmark ID if jumped away from the live delayed edge.
    pub selected_bookmark_id: Option<String>,
    /// Seat ID currently hovered via `bevy_picking`.
    pub hovered_seat_id: Option<u8>,
    /// Last error returned by delay gating or validation.
    pub last_error: Option<String>,
    /// Monotonic revision counter triggering UI tree synchronization.
    pub revision: u64,
    /// Revision last materialized into Bevy UI entities.
    pub synced_revision: u64,
    /// Total `Update` ticks processed.
    pub update_ticks: u64,
}

impl Default for SpectatorHudState {
    fn default() -> Self {
        Self {
            hud: None,
            requested_mode: BroadcastAccessMode::PublicDelayed,
            latest_view: None,
            selected_bookmark_id: None,
            hovered_seat_id: None,
            last_error: None,
            revision: 1,
            synced_revision: 0,
            update_ticks: 0,
        }
    }
}

impl SpectatorHudState {
    /// Re-projects `latest_view` strictly through `BroadcastSpectatorHud`'s privacy & delay gate.
    pub fn refresh_view(&mut self) {
        self.latest_view = match (&self.hud, &self.selected_bookmark_id) {
            (Some(hud), Some(bm_id)) => match hud.jump_to_bookmark(bm_id, self.requested_mode) {
                Ok(view) => {
                    self.last_error = None;
                    Some(view)
                }
                Err(err) => {
                    self.last_error = Some(err.to_string());
                    self.selected_bookmark_id = None;
                    hud.latest_view(self.requested_mode)
                }
            },
            (Some(hud), None) => hud.latest_view(self.requested_mode),
            (None, _) => None,
        };
        self.revision = self.revision.saturating_add(1);
    }

    /// Formats the compact header label displayed in [`SpectatorHeaderText`].
    #[must_use]
    pub fn header_label(&self) -> String {
        match (&self.hud, &self.latest_view) {
            (Some(hud), Some(view)) => format!(
                "Spectator {} | Tick {} | Turn {} | Mode: {:?}",
                hud.match_id(),
                view.tick,
                view.turn,
                view.access_mode
            ),
            (Some(hud), None) => format!(
                "Spectator {} | Waiting for delayed frame (delay={}t)",
                hud.match_id(),
                hud.delay_ticks()
            ),
            (None, _) => "Spectator HUD: Idle".to_owned(),
        }
    }

    /// Formats the privacy & anti-snipe status badge displayed in [`SpectatorPrivacyBadge`].
    #[must_use]
    pub fn privacy_badge_label(&self) -> String {
        match (&self.hud, &self.latest_view) {
            (Some(hud), Some(view)) => format!(
                "Delay: {}t | CasterOverride: {} | HandsHidden: {}",
                hud.delay_ticks(),
                hud.is_caster_live_enabled(),
                !view.access_mode.can_view_private_hands()
            ),
            (Some(hud), None) => format!(
                "Delay: {}t | CasterOverride: {} | HandsHidden: true",
                hud.delay_ticks(),
                hud.is_caster_live_enabled()
            ),
            (None, _) => "Delay: -- | HandsHidden: true".to_owned(),
        }
    }
}

/// Bevy `0.20.1` plugin registering the Feathers-themed broadcast spectator HUD
/// with delay-gated `bevy_picking` bookmark and seat observers.
#[derive(Debug, Default, Clone, Copy)]
pub struct SpectatorHudBevyPlugin;

impl Plugin for SpectatorHudBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<UiTheme>() {
            app.insert_resource(UiTheme(create_dark_theme()));
        }
        if !app.world().contains_resource::<SpectatorHudState>() {
            app.init_resource::<SpectatorHudState>();
        }

        app.add_message::<SpectatorInitMatchEvent>()
            .add_message::<SpectatorIngestFrameEvent>()
            .add_message::<SpectatorSetAccessModeEvent>()
            .add_message::<SpectatorSetCasterLiveOverrideEvent>()
            .add_message::<SpectatorSetDelayTicksEvent>()
            .add_message::<SpectatorAddBookmarkEvent>()
            .add_message::<SpectatorJumpBookmarkEvent>()
            .add_message::<SpectatorReturnLiveEvent>()
            .add_observer(on_sidebar_pointer_over)
            .add_observer(on_sidebar_pointer_out)
            .add_observer(on_bookmark_pointer_click)
            .add_systems(Startup, spawn_spectator_hud_root)
            .add_systems(
                Update,
                (
                    apply_spectator_ingest_events,
                    apply_spectator_control_events,
                    sync_spectator_hud_ui,
                )
                    .chain(),
            );
    }
}

fn spawn_spectator_hud_root(
    mut commands: Commands,
    existing: Query<Entity, With<SpectatorHudRoot>>,
    state: Res<SpectatorHudState>,
) {
    if !existing.is_empty() {
        return;
    }

    let root = commands
        .spawn((
            SpectatorHudRoot,
            Node {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Stretch,
                row_gap: px(4),
                padding: UiRect::all(px(6)),
                border: UiRect::all(px(1)),
                border_radius: RoundedCorners::All.to_border_radius(4.0),
                ..Default::default()
            },
            BackgroundColor(Color::srgb(0.09, 0.11, 0.15)),
            BorderColor::all(Color::srgb(0.24, 0.32, 0.42)),
            ThemeBackgroundColor(tokens::PANE_BODY_BG),
            ThemeBorderColor(tokens::PANE_HEADER_BORDER),
            InheritableThemeTextColor(tokens::TEXT_MAIN),
            ThemeContext(SurfaceLevel::Higher),
        ))
        .id();

    commands.spawn((
        ChildOf(root),
        SpectatorHeaderText,
        Text::new(state.header_label()),
        Node::default(),
    ));
    commands.spawn((
        ChildOf(root),
        SpectatorPrivacyBadge,
        Text::new(state.privacy_badge_label()),
        Node::default(),
    ));
}

fn on_sidebar_pointer_over(
    event: On<PointerOver>,
    panels: Query<&SpectatorSeatSidebarPanel>,
    mut state: ResMut<SpectatorHudState>,
) {
    let Ok(panel) = panels.get(event.entity) else {
        return;
    };
    state.hovered_seat_id = Some(panel.seat_id);
    state.revision = state.revision.saturating_add(1);
}

fn on_sidebar_pointer_out(
    event: On<PointerOut>,
    panels: Query<&SpectatorSeatSidebarPanel>,
    mut state: ResMut<SpectatorHudState>,
) {
    let Ok(panel) = panels.get(event.entity) else {
        return;
    };
    if state.hovered_seat_id == Some(panel.seat_id) {
        state.hovered_seat_id = None;
        state.revision = state.revision.saturating_add(1);
    }
}

fn on_bookmark_pointer_click(
    event: On<PointerClick>,
    buttons: Query<&SpectatorBookmarkButton>,
    mut state: ResMut<SpectatorHudState>,
) {
    let Ok(btn) = buttons.get(event.entity) else {
        return;
    };
    state.selected_bookmark_id = Some(btn.bookmark_id.clone());
    state.refresh_view();
}

fn apply_spectator_ingest_events(
    mut init: MessageReader<SpectatorInitMatchEvent>,
    mut ingest: MessageReader<SpectatorIngestFrameEvent>,
    mut bookmarks: MessageReader<SpectatorAddBookmarkEvent>,
    mut state: ResMut<SpectatorHudState>,
) {
    state.update_ticks = state.update_ticks.saturating_add(1);
    let mut dirty = false;

    for ev in init.read() {
        match BroadcastSpectatorHud::new(ev.match_id.clone(), ev.delay_ticks, ev.capacity) {
            Ok(mut hud) => {
                hud.set_draw_horizon(ev.draw_horizon);
                for (&seat_id, entries) in &ev.decklists {
                    hud.register_decklist(seat_id, entries.clone());
                }
                for (&seat_id, outs) in &ev.named_outs {
                    hud.set_named_outs(seat_id, outs.clone());
                }
                state.hud = Some(hud);
                state.requested_mode = ev.initial_mode;
                state.selected_bookmark_id = None;
                state.last_error = None;
            }
            Err(err) => {
                state.last_error = Some(err.to_string());
            }
        }
        dirty = true;
    }

    for ev in ingest.read() {
        if let Some(hud) = state.hud.as_mut() {
            match hud.ingest_frame(
                ev.tick,
                ev.turn,
                ev.timestamp_secs,
                ev.active_seat_id,
                ev.seats.clone(),
                ev.seat_zones.clone(),
                ev.stack_headline.clone(),
            ) {
                Ok(_) => state.last_error = None,
                Err(err) => state.last_error = Some(err.to_string()),
            }
            dirty = true;
        }
    }

    for ev in bookmarks.read() {
        if let Some(hud) = state.hud.as_mut() {
            let _ = hud.add_bookmark(
                ev.bookmark_id.clone(),
                ev.tick,
                ev.turn,
                ev.timestamp_secs,
                ev.kind,
                ev.headline.clone(),
                ev.featured_seat_id,
            );
            dirty = true;
        }
    }

    if dirty {
        state.refresh_view();
    }
}

fn apply_spectator_control_events(
    mut mode: MessageReader<SpectatorSetAccessModeEvent>,
    mut override_ev: MessageReader<SpectatorSetCasterLiveOverrideEvent>,
    mut delay: MessageReader<SpectatorSetDelayTicksEvent>,
    mut jump: MessageReader<SpectatorJumpBookmarkEvent>,
    mut live: MessageReader<SpectatorReturnLiveEvent>,
    mut state: ResMut<SpectatorHudState>,
) {
    let mut dirty = false;

    for ev in mode.read() {
        state.requested_mode = ev.mode;
        dirty = true;
    }
    for ev in override_ev.read() {
        if let Some(hud) = state.hud.as_mut() {
            hud.set_caster_live_override(ev.enabled);
            dirty = true;
        }
    }
    for ev in delay.read() {
        if let Some(hud) = state.hud.as_mut() {
            match hud.set_delay_ticks(ev.delay_ticks) {
                Ok(()) => state.last_error = None,
                Err(err) => state.last_error = Some(err.to_string()),
            }
            dirty = true;
        }
    }
    for ev in jump.read() {
        state.selected_bookmark_id = Some(ev.bookmark_id.clone());
        dirty = true;
    }
    for _ in live.read() {
        state.selected_bookmark_id = None;
        dirty = true;
    }

    if dirty {
        state.refresh_view();
    }
}

#[allow(clippy::too_many_arguments)]
fn sync_spectator_hud_ui(
    mut commands: Commands,
    mut state: ResMut<SpectatorHudState>,
    roots: Query<Entity, With<SpectatorHudRoot>>,
    old_bars: Query<Entity, With<SpectatorWinProbBarSegment>>,
    old_odds: Query<Entity, With<SpectatorOddsRow>>,
    old_sidebars: Query<Entity, With<SpectatorSeatSidebarPanel>>,
    old_bookmarks: Query<Entity, With<SpectatorBookmarkButton>>,
    mut header: Query<&mut Text, (With<SpectatorHeaderText>, Without<SpectatorPrivacyBadge>)>,
    mut badge: Query<&mut Text, (With<SpectatorPrivacyBadge>, Without<SpectatorHeaderText>)>,
) {
    if state.synced_revision == state.revision {
        return;
    }

    for mut text in &mut header {
        text.0 = state.header_label();
    }
    for mut text in &mut badge {
        text.0 = state.privacy_badge_label();
    }

    if let Some(root) = roots.iter().next() {
        for e in &old_bars {
            commands.entity(e).despawn();
        }
        for e in &old_odds {
            commands.entity(e).despawn();
        }
        for e in &old_sidebars {
            commands.entity(e).despawn();
        }
        for e in &old_bookmarks {
            commands.entity(e).despawn();
        }

        if let Some(view) = state.latest_view.clone() {
            for wp in &view.win_probs {
                let width_pct = (wp.win_prob_bps as f32 / 100.0).clamp(0.0, 100.0);
                commands.spawn((
                    ChildOf(root),
                    SpectatorWinProbBarSegment {
                        seat_id: wp.seat_id,
                        share_bps: wp.win_prob_bps,
                    },
                    Node {
                        width: Val::Percent(width_pct),
                        padding: UiRect::all(px(2)),
                        border_radius: RoundedCorners::All.to_border_radius(2.0),
                        ..Default::default()
                    },
                    BackgroundColor(Color::srgb(0.18, 0.36, 0.60)),
                    ThemeBackgroundColor(tokens::BUTTON_PRIMARY_BG),
                    InheritableThemeTextColor(tokens::BUTTON_PRIMARY_TEXT),
                    Text::new(format!("S{} {}bps", wp.seat_id, wp.win_prob_bps)),
                ));
            }

            for (&seat_id, ticker) in &view.odds_tickers {
                commands.spawn((
                    ChildOf(root),
                    SpectatorOddsRow {
                        seat_id,
                        remaining_library_count: ticker.unseen_pool_size,
                    },
                    Node::default(),
                    Text::new(format!(
                        "Odds S{}: pool={} | entries={}",
                        seat_id,
                        ticker.unseen_pool_size,
                        ticker.entries.len()
                    )),
                ));
            }

            for (&seat_id, sidebar) in &view.sidebars {
                let redacted = sidebar.redaction_mode == DecklistRedactionMode::RedactedPublic;
                let bg = if state.hovered_seat_id == Some(seat_id) {
                    Color::srgb(0.20, 0.25, 0.34)
                } else {
                    Color::srgb(0.13, 0.15, 0.19)
                };
                commands.spawn((
                    ChildOf(root),
                    SpectatorSeatSidebarPanel {
                        seat_id,
                        redacted,
                        public_hand_count: sidebar.public_hand_count,
                    },
                    Hovered::default(),
                    Node {
                        display: Display::Flex,
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        padding: UiRect::all(px(3)),
                        border_radius: RoundedCorners::All.to_border_radius(3.0),
                        ..Default::default()
                    },
                    BackgroundColor(bg),
                    ThemeBackgroundColor(tokens::PANE_HEADER_BG),
                    InheritableThemeTextColor(if redacted {
                        tokens::TEXT_DIM
                    } else {
                        tokens::TEXT_MAIN
                    }),
                    Text::new(format!(
                        "Deck S{seat_id} | Redacted: {redacted} | Hand: {}",
                        sidebar.public_hand_count
                    )),
                ));
            }
        }

        // Only emit bookmarks visible under the active delay-gated effective mode!
        if let Some(hud) = &state.hud {
            let visible = hud.visible_bookmarks(state.requested_mode);
            for bm in visible {
                let selected =
                    state.selected_bookmark_id.as_deref() == Some(bm.bookmark_id.as_str());
                commands.spawn((
                    ChildOf(root),
                    SpectatorBookmarkButton {
                        bookmark_id: bm.bookmark_id.clone(),
                        tick: bm.tick,
                        kind: bm.kind,
                    },
                    Button,
                    ButtonVariant::selected(selected),
                    Hovered::default(),
                    Node {
                        display: Display::Flex,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        padding: UiRect::horizontal(px(6)),
                        border_radius: RoundedCorners::All.to_border_radius(3.0),
                        ..Default::default()
                    },
                    BackgroundColor(if selected {
                        Color::srgb(0.24, 0.42, 0.68)
                    } else {
                        Color::srgb(0.18, 0.20, 0.25)
                    }),
                    ThemeBackgroundColor(tokens::BUTTON_BG),
                    InheritableThemeTextColor(tokens::BUTTON_TEXT),
                    Text::new(format!(
                        "[t{}] {}: {}",
                        bm.tick,
                        bm.kind.label(),
                        bm.headline
                    )),
                ));
            }
        }
    }

    state.synced_revision = state.revision;
}
