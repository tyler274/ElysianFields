//! Opt-in Bevy `0.20.1` `bevy_ui` + `bevy_feathers` + `bevy_state` plugin for the
//! 5-Step MTG Arena Color Challenge & HSR Trailblazer guided onboarding flow.
//!
//! Preserves all 5 HSR mentors (Gepard / Dan Heng / Kafka / Himeko / March 7th),
//! 20 progressive lessons + 5 mentor duel finales, `0 ms` veteran skip, idempotent
//! reward claiming, and commercial-safe `Aha - Calibre narrator` fallback tagging.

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

use crate::catalog::default_onboarding_catalog;
use crate::progress::{
    ClaimOutcome, CompletionOutcome, OnboardingError, OnboardingProgress, OnboardingStatus,
};
use crate::types::{
    FRAME_NARRATOR_ID, FRAME_NARRATOR_NAME, GameModeId, ManaColor, OnboardingCatalog,
    VoiceDistributionProfile,
};

/// System ordering sets registered by [`OnboardingQuestsBevyPlugin`] in [`Update`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OnboardingQuestsSystemSet {
    /// Drain incoming [`OnboardingCommandEvent`] messages into [`OnboardingQuestsResource`].
    ApplyCommands,
    /// Mirror [`OnboardingStatus`] into Bevy `States` ([`OnboardingScreenState`]).
    SyncState,
    /// Refresh `bevy_ui` + `bevy_feathers` text widgets from live progress.
    SyncUi,
    /// Resolve `bevy_feathers` [`UiTheme`] tokens onto `BackgroundColor`/`BorderColor`/`TextColor`.
    ApplyTheme,
}

/// Bevy state tracking the active onboarding screen phase.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum OnboardingScreenState {
    /// No lessons completed yet.
    #[default]
    NotStarted,
    /// At least one lesson completed; remaining color challenges in progress.
    InProgress,
    /// All 5 color challenges completed.
    Completed,
    /// Veteran `0 ms` fast-path skip activated; starter decks & modes unlocked.
    SkippedVeteran,
}

impl From<OnboardingStatus> for OnboardingScreenState {
    fn from(status: OnboardingStatus) -> Self {
        match status {
            OnboardingStatus::NotStarted => Self::NotStarted,
            OnboardingStatus::InProgress => Self::InProgress,
            OnboardingStatus::Completed => Self::Completed,
            OnboardingStatus::SkippedVeteran => Self::SkippedVeteran,
        }
    }
}

/// Live Bevy ECS resource wrapping the 5-color HSR onboarding catalog and save state.
#[derive(Resource, Debug, Clone)]
pub struct OnboardingQuestsResource {
    /// Static 5-color, 5-mentor, 25-node onboarding catalog.
    pub catalog: OnboardingCatalog,
    /// Mutable save/resume onboarding progress.
    pub progress: OnboardingProgress,
    /// Active voice distribution profile (defaults to `Commercial` fail-closed).
    pub voice_profile: VoiceDistributionProfile,
    /// Currently highlighted color challenge tab.
    pub active_color: ManaColor,
    /// Most recent reward claim result.
    pub last_claim: Option<ClaimOutcome>,
    /// Most recent lesson completion result.
    pub last_completion: Option<CompletionOutcome>,
    /// Most recent validation error string, if any.
    pub last_error: Option<OnboardingError>,
    /// Cumulative `Update` ticks processed.
    pub ticks: u64,
}

impl Default for OnboardingQuestsResource {
    fn default() -> Self {
        Self::new("trailblazer.local")
    }
}

impl OnboardingQuestsResource {
    /// Creates a fresh onboarding resource initialized with the canonical 5-mentor catalog.
    #[must_use]
    pub fn new(player_id: impl Into<String>) -> Self {
        Self {
            catalog: default_onboarding_catalog(),
            progress: OnboardingProgress::new(player_id),
            voice_profile: VoiceDistributionProfile::Commercial,
            active_color: ManaColor::White,
            last_claim: None,
            last_completion: None,
            last_error: None,
            ticks: 0,
        }
    }

    /// Returns all currently unlocked game modes under the active progress state.
    #[must_use]
    pub fn unlocked_modes(&self) -> Vec<GameModeId> {
        self.progress.unlocked_modes(&self.catalog)
    }

    /// Resolves the commercial-safe voice ID for the currently active color's mentor.
    #[must_use]
    pub fn active_mentor_voice_id(&self) -> &str {
        self.catalog
            .challenges
            .iter()
            .find(|c| c.color == self.active_color)
            .map_or(FRAME_NARRATOR_ID, |c| {
                c.mentor.intro_voice.resolved_voice_id(self.voice_profile)
            })
    }
}

/// Bevy command message dispatched into [`OnboardingQuestsBevyPlugin`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum OnboardingCommandEvent {
    /// Mark a lesson or mentor finale complete.
    CompleteLesson { lesson_id: String },
    /// Claim an earned onboarding reward idempotently.
    ClaimReward { reward_id: String },
    /// Trigger the `0 ms` Veteran Skip path granting all 5 starter decks immediately.
    SkipTutorialVeteran,
    /// Focus a color challenge tab (`W/U/B/R/G`).
    SelectColor { color: ManaColor },
    /// Switch the active voice distribution profile (`Commercial` vs `NonCommercial`).
    SetVoiceProfile { profile: VoiceDistributionProfile },
    /// Reset progress for a new player profile ID.
    ResetPlayer { player_id: String },
}

/// Output message emitted whenever a lesson completion succeeds.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct OnboardingCompletedMsg(pub CompletionOutcome);

/// Output message emitted whenever a reward claim succeeds or returns `AlreadyClaimed`.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct OnboardingRewardClaimedMsg(pub ClaimOutcome);

/// Marker component for the root `bevy_ui` + `bevy_feathers` onboarding shell node.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardingUiRoot;

/// Marker component for the header text displaying onboarding status and completion %.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardingHeaderText;

/// Marker component attached to each of the 5 HSR mentor cards (`W/U/B/R/G`).
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct OnboardingMentorCard {
    /// Color challenge paired with this mentor.
    pub color: ManaColor,
    /// HSR mentor display name (e.g., `"Gepard"`, `"Dan Heng"`).
    pub mentor_name: String,
    /// Path title (e.g., `"Preservation"`, `"The Hunt"`).
    pub path_title: String,
}

/// Marker component for the progress summary text node.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardingProgressText;

/// Marker component for the commercial-safe narrator fallback footer.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardingNarratorFooter;

/// Marker component for the `0 ms` Veteran Skip button node.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardingVeteranSkipButton;

/// Opt-in Bevy `0.20.1` plugin rendering the 5-Color HSR Onboarding UI with
/// `bevy_ui`, `bevy_feathers` dark-theme tokens, and `bevy_state` lifecycle tracking.
#[derive(Debug, Default, Clone, Copy)]
pub struct OnboardingQuestsBevyPlugin;

impl Plugin for OnboardingQuestsBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<StatesPlugin>() {
            app.add_plugins(StatesPlugin);
        }
        if !app.world().contains_resource::<UiTheme>() {
            app.insert_resource(UiTheme(create_dark_theme()));
        }

        app.init_state::<OnboardingScreenState>()
            .init_resource::<OnboardingQuestsResource>()
            .add_message::<OnboardingCommandEvent>()
            .add_message::<OnboardingCompletedMsg>()
            .add_message::<OnboardingRewardClaimedMsg>()
            .configure_sets(
                Update,
                (
                    OnboardingQuestsSystemSet::ApplyCommands,
                    OnboardingQuestsSystemSet::SyncState,
                    OnboardingQuestsSystemSet::SyncUi,
                    OnboardingQuestsSystemSet::ApplyTheme,
                )
                    .chain(),
            )
            .add_systems(Startup, spawn_onboarding_ui)
            .add_systems(
                Update,
                (
                    apply_onboarding_commands.in_set(OnboardingQuestsSystemSet::ApplyCommands),
                    sync_onboarding_state.in_set(OnboardingQuestsSystemSet::SyncState),
                    sync_onboarding_ui.in_set(OnboardingQuestsSystemSet::SyncUi),
                    apply_feathers_theme_headless.in_set(OnboardingQuestsSystemSet::ApplyTheme),
                ),
            );
    }
}

fn spawn_onboarding_ui(mut commands: Commands, res: Res<OnboardingQuestsResource>) {
    let pct = res.progress.completion_bps(&res.catalog) / 100;
    let voice_id = res.active_mentor_voice_id().to_owned();

    commands
        .spawn((
            OnboardingUiRoot,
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
                    OnboardingHeaderText,
                    Text::new(format!(
                        "HSR 5-Color Onboarding | {:?} | {pct}%",
                        res.progress.status
                    )),
                    ThemedText,
                    ThemeTextColor(tokens::PANE_HEADER_TEXT),
                ));
                hdr.spawn((
                    OnboardingVeteranSkipButton,
                    Node {
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                        border_radius: RoundedCorners::All.to_border_radius(4.0),
                        ..Node::default()
                    },
                    ThemeBackgroundColor(tokens::BUTTON_PRIMARY_BG),
                ))
                .with_children(|btn| {
                    btn.spawn((
                        Text::new("Veteran Skip (0 ms)"),
                        ThemedText,
                        ThemeTextColor(tokens::BUTTON_PRIMARY_TEXT),
                    ));
                });
            });

            root.spawn((
                Node {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(8.0),
                    padding: UiRect::all(Val::Px(8.0)),
                    border_radius: RoundedCorners::Bottom.to_border_radius(4.0),
                    ..Node::default()
                },
                ThemeBackgroundColor(tokens::PANE_BODY_BG),
            ))
            .with_children(|row| {
                for ch in &res.catalog.challenges {
                    row.spawn((
                        OnboardingMentorCard {
                            color: ch.color,
                            mentor_name: ch.mentor.name.clone(),
                            path_title: ch.mentor.path_title.clone(),
                        },
                        Node {
                            display: Display::Flex,
                            flex_direction: FlexDirection::Column,
                            padding: UiRect::all(Val::Px(6.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: RoundedCorners::All.to_border_radius(4.0),
                            ..Node::default()
                        },
                        ThemeBackgroundColor(tokens::SUBPANE_BODY_BG),
                        ThemeBorderColor(tokens::SUBPANE_BODY_BORDER),
                    ))
                    .with_children(|card| {
                        card.spawn((
                            Text::new(format!(
                                "[{}] {} - {}",
                                ch.color.code(),
                                ch.mentor.name,
                                ch.mentor.path_title
                            )),
                            ThemedText,
                            ThemeTextColor(tokens::TEXT_MAIN),
                        ));
                    });
                }
            });

            root.spawn((
                OnboardingProgressText,
                Text::new(format!(
                    "Lessons: {}/{} | Decks: {} | Unlocked modes: {}",
                    res.progress.completed_lessons.len(),
                    res.catalog.total_node_count(),
                    res.progress.granted_starter_decks.len(),
                    res.unlocked_modes().len()
                )),
                ThemedText,
                ThemeTextColor(tokens::TEXT_MAIN),
            ));

            root.spawn((
                OnboardingNarratorFooter,
                Text::new(format!(
                    "Narrator Fallback: {FRAME_NARRATOR_NAME} ({voice_id})"
                )),
                ThemedText,
                ThemeTextColor(tokens::TEXT_DIM),
            ));
        });
}

fn apply_onboarding_commands(
    mut events: MessageReader<OnboardingCommandEvent>,
    mut completed_out: MessageWriter<OnboardingCompletedMsg>,
    mut claimed_out: MessageWriter<OnboardingRewardClaimedMsg>,
    mut res: ResMut<OnboardingQuestsResource>,
) {
    res.ticks = res.ticks.saturating_add(1);
    let res = &mut *res;
    for ev in events.read() {
        res.last_error = None;
        match ev {
            OnboardingCommandEvent::CompleteLesson { lesson_id } => {
                match res
                    .progress
                    .record_lesson_completion(&res.catalog, lesson_id)
                {
                    Ok(outcome) => {
                        res.last_completion = Some(outcome.clone());
                        let _id = completed_out.write(OnboardingCompletedMsg(outcome));
                    }
                    Err(err) => res.last_error = Some(err),
                }
            }
            OnboardingCommandEvent::ClaimReward { reward_id } => {
                match res.progress.claim_reward(&res.catalog, reward_id) {
                    Ok(outcome) => {
                        res.last_claim = Some(outcome.clone());
                        let _id = claimed_out.write(OnboardingRewardClaimedMsg(outcome));
                    }
                    Err(err) => res.last_error = Some(err),
                }
            }
            OnboardingCommandEvent::SkipTutorialVeteran => {
                let _granted = res.progress.skip_tutorial(&res.catalog);
            }
            OnboardingCommandEvent::SelectColor { color } => {
                res.active_color = *color;
            }
            OnboardingCommandEvent::SetVoiceProfile { profile } => {
                res.voice_profile = *profile;
            }
            OnboardingCommandEvent::ResetPlayer { player_id } => {
                res.progress = OnboardingProgress::new(player_id.clone());
                res.last_claim = None;
                res.last_completion = None;
            }
        }
    }
}

fn sync_onboarding_state(
    res: Res<OnboardingQuestsResource>,
    current: Res<State<OnboardingScreenState>>,
    mut next: ResMut<NextState<OnboardingScreenState>>,
) {
    let target = OnboardingScreenState::from(res.progress.status);
    if *current.get() != target {
        next.set(target);
    }
}

type OnboardingTextQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Text,
        Option<&'static OnboardingHeaderText>,
        Option<&'static OnboardingProgressText>,
        Option<&'static OnboardingNarratorFooter>,
    ),
>;

fn sync_onboarding_ui(res: Res<OnboardingQuestsResource>, mut text_q: OnboardingTextQuery) {
    let pct = res.progress.completion_bps(&res.catalog) / 100;
    let unlocked = res.unlocked_modes().len();
    let voice_id = res.active_mentor_voice_id();
    for (mut text, header, progress, footer) in &mut text_q {
        if header.is_some() {
            text.0 = format!(
                "HSR 5-Color Onboarding | {:?} | {pct}% | Active: {}",
                res.progress.status,
                res.active_color.label()
            );
        } else if progress.is_some() {
            text.0 = format!(
                "Lessons: {}/{} | Decks: {} | Unlocked modes: {} | Skip: {} ms",
                res.progress.completed_lessons.len(),
                res.catalog.total_node_count(),
                res.progress.granted_starter_decks.len(),
                unlocked,
                res.progress.skip_latency_ms
            );
        } else if footer.is_some() {
            text.0 = format!("Narrator Fallback: {FRAME_NARRATOR_NAME} ({voice_id})");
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
