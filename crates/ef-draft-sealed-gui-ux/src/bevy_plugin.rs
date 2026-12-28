//! Opt-in Bevy `0.20.1` `bevy_ui` + `bevy_feathers` + `bevy_state` plugin for the
//! 8-player Booster Draft Pod and 6-pack Sealed Pool deckbuilder UI.

use bevy::app::{App, Plugin, Startup, Update};
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader};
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
use ef_draft_sealed_engine::{CardPool, DraftPhase, PickRecord};

use crate::controller::LimitedArenaController;
use crate::deckbuilder_ui::LimitedMode;

/// System ordering sets registered by [`DraftSealedBevyPlugin`] in [`Update`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DraftSealedSystemSet {
    /// Drain incoming [`LimitedArenaCommandEvent`] messages into [`LimitedArenaResource`].
    ApplyCommands,
    /// Mirror active Limited event mode/phase into Bevy `States` ([`LimitedScreenState`]).
    SyncState,
    /// Refresh `bevy_ui` + `bevy_feathers` labels from redacted pod/deckbuilder views.
    SyncUi,
    /// Resolve `bevy_feathers` [`UiTheme`] tokens onto UI colors.
    ApplyTheme,
}

/// Bevy state tracking the active Limited event screen.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LimitedScreenState {
    /// No draft or sealed event started yet.
    #[default]
    Idle,
    /// 8-player Booster Draft in progress (`P1L` -> `P2R` -> `P3L`).
    BoosterDraft,
    /// All 3 draft packs complete; pod pools revealed.
    DraftComplete,
    /// 6-pack Sealed Pool 40-card Limited deckbuilder active.
    SealedPool,
}

/// Live Bevy ECS resource wrapping [`LimitedArenaController`].
#[derive(Resource, Debug, Clone, Default)]
pub struct LimitedArenaResource {
    /// Active Booster Draft or Sealed Pool controller, if started.
    pub controller: Option<LimitedArenaController>,
    /// Local viewer seat used for strictly redacted Booster Draft projections.
    pub viewer_seat: usize,
    /// Most recent pick record produced by timer auto-pick or manual lock.
    pub last_pick: Option<PickRecord>,
    /// Most recent error string emitted by a command.
    pub last_error: Option<String>,
    /// Cumulative `Update` ticks processed.
    pub ticks: u64,
}

/// Command messages accepted by [`DraftSealedBevyPlugin`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum LimitedArenaCommandEvent {
    /// Start a standard 8-player HSR Booster Draft pod (`P1L`, `P2R`, `P3L`).
    StartStandard8pDraft { seed: u64 },
    /// Start a standard 6-pack 90-card HSR Sealed Pool event.
    StartSealedEvent { seed: u64 },
    /// Soft-select a card in `seat`'s active pack before locking.
    ReserveCard { seat: usize, card_uid: Option<u64> },
    /// Lock in the card previously reserved by `seat`.
    LockReservedPick { seat: usize },
    /// Directly lock a pick for `seat`.
    PickCard { seat: usize, card_uid: u64 },
    /// Advance the draft pick timer countdown (auto-picks highest-rated on timeout).
    TickPickTimer { elapsed_secs: u32 },
    /// Auto-build a recommended 40-card Limited deck with proportional basic lands.
    AutoBuildSealedDeck,
    /// Switch the local viewer seat for redacted draft projections.
    SelectViewerSeat { seat: usize },
}

/// Marker component for the root `bevy_ui` + `bevy_feathers` Limited event pane.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitedUiRoot;

/// Marker component for the mode / pass-code header text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitedHeaderText;

/// Marker component for the 8-seat pod ring summary text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitedPodRingPanel;

/// Marker component for the color-signal hint banner text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitedSignalHintBanner;

/// Marker component for the Sealed deckbuilder status panel text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitedDeckbuilderPanel;

/// Marker component for the 40-card Limited legality badge text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitedLegalityBadge;

/// Opt-in Bevy `0.20.1` plugin rendering the 8-player Booster Draft & 6-pack Sealed UI
/// via `bevy_ui`, `bevy_feathers` dark-theme tokens, and `bevy_state`.
#[derive(Debug, Default, Clone, Copy)]
pub struct DraftSealedBevyPlugin;

impl Plugin for DraftSealedBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<StatesPlugin>() {
            app.add_plugins(StatesPlugin);
        }
        if !app.world().contains_resource::<UiTheme>() {
            app.insert_resource(UiTheme(create_dark_theme()));
        }

        app.init_state::<LimitedScreenState>()
            .init_resource::<LimitedArenaResource>()
            .add_message::<LimitedArenaCommandEvent>()
            .configure_sets(
                Update,
                (
                    DraftSealedSystemSet::ApplyCommands,
                    DraftSealedSystemSet::SyncState,
                    DraftSealedSystemSet::SyncUi,
                    DraftSealedSystemSet::ApplyTheme,
                )
                    .chain(),
            )
            .add_systems(Startup, spawn_limited_ui)
            .add_systems(
                Update,
                (
                    apply_limited_commands.in_set(DraftSealedSystemSet::ApplyCommands),
                    sync_limited_state.in_set(DraftSealedSystemSet::SyncState),
                    sync_limited_ui.in_set(DraftSealedSystemSet::SyncUi),
                    apply_feathers_theme_headless.in_set(DraftSealedSystemSet::ApplyTheme),
                ),
            );
    }
}

fn spawn_limited_ui(mut commands: Commands) {
    commands
        .spawn((
            LimitedUiRoot,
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
                    LimitedHeaderText,
                    Text::new("Limited Arena | Idle"),
                    ThemedText,
                    ThemeTextColor(tokens::PANE_HEADER_TEXT),
                ));
                hdr.spawn((
                    LimitedLegalityBadge,
                    Text::new("Legality: N/A"),
                    ThemedText,
                    ThemeTextColor(tokens::TEXT_DIM),
                ));
            });

            root.spawn((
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
                    LimitedPodRingPanel,
                    Text::new("Pod Ring: No active draft"),
                    ThemedText,
                    ThemeTextColor(tokens::TEXT_MAIN),
                ));
                body.spawn((
                    LimitedSignalHintBanner,
                    Text::new("Color Signals: Waiting"),
                    ThemedText,
                    ThemeTextColor(tokens::TEXT_DIM),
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
                .with_children(|deck| {
                    deck.spawn((
                        LimitedDeckbuilderPanel,
                        Text::new("Deckbuilder: Idle"),
                        ThemedText,
                        ThemeTextColor(tokens::TEXT_MAIN),
                    ));
                });
            });
        });
}

fn apply_limited_commands(
    mut events: MessageReader<LimitedArenaCommandEvent>,
    mut res: ResMut<LimitedArenaResource>,
) {
    res.ticks = res.ticks.saturating_add(1);
    let res = &mut *res;
    for ev in events.read() {
        res.last_error = None;
        match ev {
            LimitedArenaCommandEvent::StartStandard8pDraft { seed } => {
                match LimitedArenaController::new_standard_8p_draft(
                    CardPool::from_hsr_combined(),
                    *seed,
                ) {
                    Ok(ctrl) => {
                        res.controller = Some(ctrl);
                        res.viewer_seat = 0;
                        res.last_pick = None;
                    }
                    Err(err) => res.last_error = Some(err.to_string()),
                }
            }
            LimitedArenaCommandEvent::StartSealedEvent { seed } => {
                match LimitedArenaController::new_standard_sealed(*seed) {
                    Ok(ctrl) => {
                        res.controller = Some(ctrl);
                        res.viewer_seat = 0;
                        res.last_pick = None;
                    }
                    Err(err) => res.last_error = Some(err.to_string()),
                }
            }
            LimitedArenaCommandEvent::ReserveCard { seat, card_uid } => {
                if let Some(ctrl) = res.controller.as_mut() {
                    if let Err(err) = ctrl.reserve_card(*seat, *card_uid) {
                        res.last_error = Some(err.to_string());
                    }
                } else {
                    res.last_error = Some("no active limited controller".to_owned());
                }
            }
            LimitedArenaCommandEvent::LockReservedPick { seat } => {
                if let Some(ctrl) = res.controller.as_mut() {
                    match ctrl.lock_reserved_pick(*seat) {
                        Ok(record) => res.last_pick = Some(record),
                        Err(err) => res.last_error = Some(err.to_string()),
                    }
                } else {
                    res.last_error = Some("no active limited controller".to_owned());
                }
            }
            LimitedArenaCommandEvent::PickCard { seat, card_uid } => {
                if let Some(ctrl) = res.controller.as_mut() {
                    match ctrl.lock_pick(*seat, *card_uid) {
                        Ok(record) => res.last_pick = Some(record),
                        Err(err) => res.last_error = Some(err.to_string()),
                    }
                } else {
                    res.last_error = Some("no active limited controller".to_owned());
                }
            }
            LimitedArenaCommandEvent::TickPickTimer { elapsed_secs } => {
                if let Some(ctrl) = res.controller.as_mut() {
                    match ctrl.tick_timer(*elapsed_secs) {
                        Ok(record) => {
                            if record.is_some() {
                                res.last_pick = record;
                            }
                        }
                        Err(err) => res.last_error = Some(err.to_string()),
                    }
                } else {
                    res.last_error = Some("no active limited controller".to_owned());
                }
            }
            LimitedArenaCommandEvent::AutoBuildSealedDeck => {
                if let Some(builder) = res.controller.as_mut().and_then(|c| c.deckbuilder_mut()) {
                    if let Err(err) = builder.auto_build_recommended() {
                        res.last_error = Some(err.to_string());
                    }
                } else {
                    res.last_error = Some("deckbuilder is not active".to_owned());
                }
            }
            LimitedArenaCommandEvent::SelectViewerSeat { seat } => {
                res.viewer_seat = *seat;
            }
        }
    }
}

fn sync_limited_state(
    res: Res<LimitedArenaResource>,
    current: Res<State<LimitedScreenState>>,
    mut next: ResMut<NextState<LimitedScreenState>>,
) {
    let target = match res.controller.as_ref() {
        None => LimitedScreenState::Idle,
        Some(ctrl) => match ctrl.mode() {
            LimitedMode::SealedPool => LimitedScreenState::SealedPool,
            LimitedMode::BoosterDraft => match ctrl.draft_engine().map(|e| e.phase()) {
                Some(DraftPhase::Complete) => LimitedScreenState::DraftComplete,
                _ => LimitedScreenState::BoosterDraft,
            },
        },
    };
    if *current.get() != target {
        next.set(target);
    }
}

type LimitedTextQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Text,
        Option<&'static LimitedHeaderText>,
        Option<&'static LimitedPodRingPanel>,
        Option<&'static LimitedSignalHintBanner>,
        Option<&'static LimitedDeckbuilderPanel>,
        Option<&'static LimitedLegalityBadge>,
    ),
>;

fn sync_limited_ui(res: Res<LimitedArenaResource>, mut text_q: LimitedTextQuery) {
    let Some(ctrl) = res.controller.as_ref() else {
        return;
    };

    let (header_opt, pod_opt, signal_opt) = match ctrl.mode() {
        LimitedMode::BoosterDraft => match ctrl.view_for_seat(res.viewer_seat) {
            Ok(view) => (
                Some(format!(
                    "Booster Draft | {} | Picks: {}",
                    view.pass_code,
                    view.viewer_picks.len()
                )),
                Some(format!(
                    "Pod Ring: {} seats | Active Pack: {}",
                    view.pod_ring.seat_count,
                    view.active_pack.as_ref().map_or(0, Vec::len)
                )),
                Some(view.color_signal_hint.message),
            ),
            Err(_) => (None, None, None),
        },
        LimitedMode::SealedPool => (
            Some(format!("Sealed Pool | {}", ctrl.last_event_summary())),
            Some("Pod Ring: Sealed 6-pack event".to_owned()),
            None,
        ),
    };

    let (deck_opt, legal_opt) = ctrl.deckbuilder().map_or((None, None), |builder| {
        let legality = builder.legality_status();
        (
            Some(format!(
                "Deckbuilder | Pool: {} | Mainboard: {}",
                builder.pool_size(),
                legality.current_mainboard
            )),
            Some(format!(
                "Legality: {}",
                if legality.is_legal {
                    "Legal"
                } else {
                    "Incomplete"
                }
            )),
        )
    });

    for (mut text, header, pod, signal, deck, legal) in &mut text_q {
        if header.is_some() {
            if let Some(val) = &header_opt {
                text.0 = val.clone();
            }
        } else if pod.is_some() {
            if let Some(val) = &pod_opt {
                text.0 = val.clone();
            }
        } else if signal.is_some() {
            if let Some(val) = &signal_opt {
                text.0 = val.clone();
            }
        } else if deck.is_some() {
            if let Some(val) = &deck_opt {
                text.0 = val.clone();
            }
        } else if legal.is_some()
            && let Some(val) = &legal_opt
        {
            text.0 = val.clone();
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
