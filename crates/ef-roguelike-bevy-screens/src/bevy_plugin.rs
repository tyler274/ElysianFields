//! Opt-in Bevy `0.20.1` `bevy_ui` + `bevy_feathers` + `bevy_state` plugin for
//! Divergent Universe Star-Map, 3-card Blessing Draft, Currency Wars Shop/Respite,
//! branching Occurrences, and the redacted PvPvE Raccoon Betrayal HUD.

use bevy::app::{App, Plugin, Startup, Update};
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::feathers::{
    dark_theme::create_dark_theme,
    rounded_corners::RoundedCorners,
    theme::{ThemeBackgroundColor, ThemeBorderColor, ThemeTextColor, ThemedText, UiTheme},
    tokens,
};
use bevy::state::app::{AppExtStates, StatesPlugin};
use bevy::state::state::{NextState, State, States};
use bevy::text::TextColor;
use bevy::ui::{
    AlignItems, BackgroundColor, BorderColor, Display, FlexDirection, JustifyContent, Node, UiRect,
    Val, widget::Text,
};

use crate::{ActiveScreen, RoguelikeScreensState, ScreensAction, ToastMessage};

/// System ordering sets registered by [`RoguelikeScreensBevyPlugin`] in [`Update`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoguelikeScreensSystemSet {
    /// Drain incoming [`RoguelikeScreenActionEvent`] actions into [`RoguelikeScreensResource`].
    ApplyActions,
    /// Mirror [`ActiveScreen`] into Bevy `States` ([`RoguelikeScreenState`]).
    SyncState,
    /// Refresh `bevy_ui` + `bevy_feathers` text and panel views from the active session.
    SyncUi,
    /// Resolve `bevy_feathers` [`UiTheme`] tokens onto UI colors.
    ApplyTheme,
}

/// Bevy state mirroring [`ActiveScreen`] for declarative `OnEnter`/`OnExit` transitions.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RoguelikeScreenState {
    /// Layered 3-Act Star-Map DAG screen.
    #[default]
    StarMap,
    /// 3-card Path Blessing draft modal.
    BlessingDraft,
    /// Currency Wars Curio Shop or Respite screen.
    ShopRespite,
    /// Branching risk/reward Occurrence modal.
    Occurrence,
    /// Co-op Raid & Dramatic Raccoon Betrayal HUD.
    RaccoonRaidHud,
}

impl From<ActiveScreen> for RoguelikeScreenState {
    fn from(screen: ActiveScreen) -> Self {
        match screen {
            ActiveScreen::StarMap => Self::StarMap,
            ActiveScreen::BlessingDraft => Self::BlessingDraft,
            ActiveScreen::ShopRespite => Self::ShopRespite,
            ActiveScreen::Occurrence => Self::Occurrence,
            ActiveScreen::RaccoonRaidHud => Self::RaccoonRaidHud,
        }
    }
}

impl From<RoguelikeScreenState> for ActiveScreen {
    fn from(state: RoguelikeScreenState) -> Self {
        match state {
            RoguelikeScreenState::StarMap => Self::StarMap,
            RoguelikeScreenState::BlessingDraft => Self::BlessingDraft,
            RoguelikeScreenState::ShopRespite => Self::ShopRespite,
            RoguelikeScreenState::Occurrence => Self::Occurrence,
            RoguelikeScreenState::RaccoonRaidHud => Self::RaccoonRaidHud,
        }
    }
}

/// Live Bevy ECS resource wrapping [`RoguelikeScreensState`].
#[derive(Resource, Debug, Clone, Default)]
pub struct RoguelikeScreensResource {
    /// Attached roguelike/raid screen controller (`None` until seeded by host app).
    pub state: Option<RoguelikeScreensState>,
    /// Most recent action dispatch error string, if any.
    pub last_error: Option<String>,
    /// Number of toast messages previously relayed as Bevy messages.
    pub relayed_toasts: usize,
    /// Cumulative `Update` ticks processed.
    pub ticks: u64,
}

impl RoguelikeScreensResource {
    /// Wraps an initialized [`RoguelikeScreensState`].
    #[must_use]
    pub const fn new(state: RoguelikeScreensState) -> Self {
        Self {
            state: Some(state),
            last_error: None,
            relayed_toasts: 0,
            ticks: 0,
        }
    }
}

/// Input message dispatching a [`ScreensAction`] into [`RoguelikeScreensBevyPlugin`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct RoguelikeScreenActionEvent(pub ScreensAction);

/// Output message emitted when a new [`ToastMessage`] is pushed onto the screen queue.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct RoguelikeScreenToastEvent(pub ToastMessage);

/// Marker component for the root `bevy_ui` + `bevy_feathers` roguelike screen pane.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoguelikeUiRoot;

/// Marker component for the active screen header text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoguelikeHeaderText;

/// Marker component for the primary screen body pane.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoguelikeBodyPane;

/// Marker component for the status/digest readout text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoguelikeStatusText;

/// Marker component for the transient toast notification banner text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoguelikeToastBanner;

/// Marker component for the redacted PvPvE Raccoon Raid HUD panel text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoguelikeRaidHudPanel;

/// Opt-in Bevy `0.20.1` plugin exposing Divergent Universe & Raccoon Raid UI screens
/// via `bevy_ui`, `bevy_feathers` dark-theme tokens, and `bevy_state`.
#[derive(Debug, Default, Clone, Copy)]
pub struct RoguelikeScreensBevyPlugin;

impl Plugin for RoguelikeScreensBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<StatesPlugin>() {
            app.add_plugins(StatesPlugin);
        }
        if !app.world().contains_resource::<UiTheme>() {
            app.insert_resource(UiTheme(create_dark_theme()));
        }

        app.init_state::<RoguelikeScreenState>()
            .init_resource::<RoguelikeScreensResource>()
            .add_message::<RoguelikeScreenActionEvent>()
            .add_message::<RoguelikeScreenToastEvent>()
            .configure_sets(
                Update,
                (
                    RoguelikeScreensSystemSet::ApplyActions,
                    RoguelikeScreensSystemSet::SyncState,
                    RoguelikeScreensSystemSet::SyncUi,
                    RoguelikeScreensSystemSet::ApplyTheme,
                )
                    .chain(),
            )
            .add_systems(Startup, spawn_roguelike_ui)
            .add_systems(
                Update,
                (
                    apply_roguelike_actions.in_set(RoguelikeScreensSystemSet::ApplyActions),
                    sync_roguelike_state.in_set(RoguelikeScreensSystemSet::SyncState),
                    sync_roguelike_ui.in_set(RoguelikeScreensSystemSet::SyncUi),
                    apply_feathers_theme_headless.in_set(RoguelikeScreensSystemSet::ApplyTheme),
                ),
            );
    }
}

fn spawn_roguelike_ui(mut commands: Commands) {
    commands
        .spawn((
            RoguelikeUiRoot,
            Node {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                width: Val::Percent(100.0),
                row_gap: Val::Px(8.0),
                padding: UiRect::all(Val::Px(12.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: RoundedCorners::All.to_border_radius(6.0),
                ..Node::default()
            },
            ThemeBackgroundColor(tokens::WINDOW_BG),
            ThemeBorderColor(tokens::PANE_HEADER_BORDER),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    padding: UiRect::all(Val::Px(8.0)),
                    border_radius: RoundedCorners::Top.to_border_radius(4.0),
                    ..Node::default()
                },
                ThemeBackgroundColor(tokens::PANE_HEADER_BG),
                ThemeBorderColor(tokens::PANE_HEADER_BORDER),
            ))
            .with_children(|hdr| {
                hdr.spawn((
                    RoguelikeHeaderText,
                    Text::new("Divergent Universe | StarMap"),
                    ThemedText,
                    ThemeTextColor(tokens::PANE_HEADER_TEXT),
                ));
                hdr.spawn((
                    RoguelikeToastBanner,
                    Text::new("Ready"),
                    ThemedText,
                    ThemeTextColor(tokens::TEXT_DIM),
                ));
            });

            root.spawn((
                RoguelikeBodyPane,
                Node {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    padding: UiRect::all(Val::Px(8.0)),
                    border_radius: RoundedCorners::Bottom.to_border_radius(4.0),
                    ..Node::default()
                },
                ThemeBackgroundColor(tokens::PANE_BODY_BG),
            ))
            .with_children(|body| {
                body.spawn((
                    RoguelikeStatusText,
                    Text::new("No run session attached"),
                    ThemedText,
                    ThemeTextColor(tokens::TEXT_MAIN),
                ));
                body.spawn((
                    Node {
                        padding: UiRect::all(Val::Px(6.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: RoundedCorners::All.to_border_radius(4.0),
                        ..Node::default()
                    },
                    ThemeBackgroundColor(tokens::SUBPANE_BODY_BG),
                    ThemeBorderColor(tokens::SUBPANE_BODY_BORDER),
                ))
                .with_children(|raid| {
                    raid.spawn((
                        RoguelikeRaidHudPanel,
                        Text::new("Raccoon Raid HUD: Detached"),
                        ThemedText,
                        ThemeTextColor(tokens::TEXT_DIM),
                    ));
                });
            });
        });
}

fn apply_roguelike_actions(
    mut events: MessageReader<RoguelikeScreenActionEvent>,
    mut toasts_out: MessageWriter<RoguelikeScreenToastEvent>,
    mut res: ResMut<RoguelikeScreensResource>,
) {
    res.ticks = res.ticks.saturating_add(1);
    let res = &mut *res;
    for ev in events.read() {
        res.last_error = None;
        let Some(state) = res.state.as_mut() else {
            res.last_error = Some("no roguelike screen state attached".to_owned());
            continue;
        };
        if let Err(err) = state.apply(ev.0.clone()) {
            res.last_error = Some(err.to_string());
        }
        let toast_count = state.toasts.len();
        if toast_count < res.relayed_toasts {
            res.relayed_toasts = 0;
        }
        for toast in state.toasts.iter().skip(res.relayed_toasts) {
            let _id = toasts_out.write(RoguelikeScreenToastEvent(toast.clone()));
        }
        res.relayed_toasts = toast_count;
    }
}

fn sync_roguelike_state(
    res: Res<RoguelikeScreensResource>,
    current: Res<State<RoguelikeScreenState>>,
    mut next: ResMut<NextState<RoguelikeScreenState>>,
) {
    let Some(state) = res.state.as_ref() else {
        return;
    };
    let target = RoguelikeScreenState::from(state.active_screen);
    if *current.get() != target {
        next.set(target);
    }
}

type RoguelikeTextQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Text,
        Option<&'static RoguelikeHeaderText>,
        Option<&'static RoguelikeStatusText>,
        Option<&'static RoguelikeToastBanner>,
        Option<&'static RoguelikeRaidHudPanel>,
    ),
>;

fn sync_roguelike_ui(res: Res<RoguelikeScreensResource>, mut text_q: RoguelikeTextQuery) {
    let Some(state) = res.state.as_ref() else {
        return;
    };

    let star_map = state.star_map_view();
    let digest = state.state_digest_hex();
    let toast_label = state.toasts.last().map_or_else(
        || "Ready".to_owned(),
        |t| format!("{}: {}", t.title, t.detail),
    );
    let raid_label = match state.raccoon_raid_hud() {
        Some(hud) => format!(
            "Raccoon Raid HUD | Boss: {} | Bounty: {} | Seats: {}",
            hud.boss.name,
            hud.bounty_tracker.total_bounty_fragments,
            hud.seats.len()
        ),
        None => "Raccoon Raid HUD: Detached".to_owned(),
    };

    for (mut text, header, status, toast, raid) in &mut text_q {
        if header.is_some() {
            text.0 = format!(
                "Divergent Universe | {} | {:?}",
                star_map.act_title, state.active_screen
            );
        } else if status.is_some() {
            text.0 = format!(
                "Nodes: {} | Actor: P{} | Digest: {}",
                star_map.nodes.len(),
                state.run_actor.0,
                digest
            );
        } else if toast.is_some() {
            text.0 = toast_label.clone();
        } else if raid.is_some() {
            text.0 = raid_label.clone();
        }
    }
}

fn apply_feathers_theme_headless(
    theme: Res<UiTheme>,
    mut bg_q: Query<(&mut BackgroundColor, &ThemeBackgroundColor)>,
    mut border_q: Query<(&mut BorderColor, &ThemeBorderColor)>,
    mut text_q: Query<(&mut TextColor, &ThemeTextColor)>,
) {
    for (mut bg, token) in &mut bg_q {
        bg.0 = theme.color(&token.0);
    }
    for (mut border, token) in &mut border_q {
        border.set_all(theme.color(&token.0));
    }
    for (mut color, token) in &mut text_q {
        color.0 = theme.color(&token.0);
    }
}
