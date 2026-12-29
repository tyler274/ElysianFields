//! Opt-in Bevy `0.20.1` `bevy_ui` + `bevy_feathers` + `bevy_state` plugin for
//! guided HSR story duels with adaptive `GuidanceLevel` tips, safe undo offers,
//! and single-fire Boss Phase 2 transitions across all 5 playable worlds.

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

use crate::encounters::{BossPhaseState, BossPhaseTransitionEvent};
use crate::guidance::{ContextualStepTip, GuidanceLevel, SafeUndoOffer, SafeUndoReason};
use crate::runner::{EncounterOutcome, StoryEncounterSession};

/// System ordering sets registered by [`StoryCampaignBevyPlugin`] in [`Update`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StoryCampaignSystemSet {
    /// Drain incoming [`StoryCampaignCommandEvent`] commands into [`StoryCampaignResource`].
    ApplyCommands,
    /// Advance [`StoryCampaignScreenState`] from the active session phase.
    SyncState,
    /// Refresh `bevy_ui` + `bevy_feathers` widgets from live encounter telemetry.
    SyncUi,
    /// Resolve `bevy_feathers` [`UiTheme`] tokens onto UI colors.
    ApplyTheme,
}

/// Bevy state tracking the active HSR story encounter phase.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum StoryCampaignScreenState {
    /// Waiting for an encounter selection command.
    #[default]
    EncounterSelect,
    /// Duel active in Boss Phase 1.
    ActiveDuel,
    /// Single-fire Boss Phase 2 escalation triggered.
    BossPhaseTwo,
    /// Encounter completed with recorded [`EncounterOutcome`].
    EncounterComplete,
}

/// Live Bevy ECS resource wrapping an active [`StoryEncounterSession`].
#[derive(Resource, Debug, Clone)]
pub struct StoryCampaignResource {
    /// Active story encounter session, if started.
    pub session: Option<StoryEncounterSession>,
    /// Final outcome recorded when the encounter completes.
    pub last_outcome: Option<EncounterOutcome>,
    /// Most recent contextual guidance tip emitted for the UI panel.
    pub last_tip: Option<ContextualStepTip>,
    /// Most recent safe-undo offer emitted for recoverable mistakes.
    pub last_undo_offer: Option<SafeUndoOffer>,
    /// Captured single-fire Boss Phase 2 transition event.
    pub last_phase2_event: Option<BossPhaseTransitionEvent>,
    /// Preferred adaptive guidance level applied to newly started encounters.
    pub guidance_level: GuidanceLevel,
    /// Most recent command error string, if any.
    pub last_error: Option<String>,
    /// Cumulative `Update` ticks processed.
    pub ticks: u64,
}

impl Default for StoryCampaignResource {
    fn default() -> Self {
        Self {
            session: None,
            last_outcome: None,
            last_tip: None,
            last_undo_offer: None,
            last_phase2_event: None,
            guidance_level: GuidanceLevel::ContextualTips,
            last_error: None,
            ticks: 0,
        }
    }
}

/// Command messages accepted by [`StoryCampaignBevyPlugin`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum StoryCampaignCommandEvent {
    /// Start one of the 5 canonical HSR story encounters by `encounter_id`.
    StartEncounter {
        encounter_id: String,
        seed: u64,
        guidance_level: GuidanceLevel,
    },
    /// Advance the lobby/mulligan flow into the active duel and emit the opening tip.
    EnterActiveGame,
    /// Apply damage to the tracked boss HP and fire Boss Phase 2 if crossed.
    ApplyBossDamage { amount: i32 },
    /// Explicitly evaluate Boss Phase 2 transition against `(boss_hp, turn_number)`.
    EvaluateBossPhase { boss_hp: i32, turn_number: u32 },
    /// Report a recoverable player mistake and emit a safe-undo offer if allowed.
    ReportMistake {
        reason: SafeUndoReason,
        detail: String,
        recommended_action_label: String,
    },
    /// Adjust active guidance level.
    SetGuidanceLevel { level: GuidanceLevel },
    /// Finalize the current encounter with an [`EncounterOutcome`].
    FinishEncounter { player_won: bool },
}

/// Output message emitted once when Boss Phase 2 triggers.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct StoryBossPhaseTransitionMsg(pub BossPhaseTransitionEvent);

/// Marker component for the root `bevy_ui` + `bevy_feathers` story campaign pane.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoryCampaignUiRoot;

/// Marker component for the encounter title / HP header text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoryEncounterHeaderText;

/// Marker component for the world arc badge text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoryWorldBadge;

/// Marker component for the Boss Phase 1 / Phase 2 escalation banner text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoryBossPhaseBanner;

/// Marker component for the adaptive `GuidanceLevel` tip panel text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoryGuidanceTipPanel;

/// Marker component for the post-encounter outcome summary text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoryOutcomeText;

/// Opt-in Bevy `0.20.1` plugin rendering HSR story campaign duels with
/// `bevy_ui`, `bevy_feathers` dark-theme tokens, and `bevy_state` lifecycle tracking.
#[derive(Debug, Default, Clone, Copy)]
pub struct StoryCampaignBevyPlugin;

impl Plugin for StoryCampaignBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<StatesPlugin>() {
            app.add_plugins(StatesPlugin);
        }
        if !app.world().contains_resource::<UiTheme>() {
            app.insert_resource(UiTheme(create_dark_theme()));
        }

        app.init_state::<StoryCampaignScreenState>()
            .init_resource::<StoryCampaignResource>()
            .add_message::<StoryCampaignCommandEvent>()
            .add_message::<StoryBossPhaseTransitionMsg>()
            .configure_sets(
                Update,
                (
                    StoryCampaignSystemSet::ApplyCommands,
                    StoryCampaignSystemSet::SyncState,
                    StoryCampaignSystemSet::SyncUi,
                    StoryCampaignSystemSet::ApplyTheme,
                )
                    .chain(),
            )
            .add_systems(Startup, spawn_story_campaign_ui)
            .add_systems(
                Update,
                (
                    apply_story_commands.in_set(StoryCampaignSystemSet::ApplyCommands),
                    sync_story_state.in_set(StoryCampaignSystemSet::SyncState),
                    sync_story_ui.in_set(StoryCampaignSystemSet::SyncUi),
                    apply_feathers_theme_headless.in_set(StoryCampaignSystemSet::ApplyTheme),
                ),
            );
    }
}

fn spawn_story_campaign_ui(mut commands: Commands) {
    commands
        .spawn((
            StoryCampaignUiRoot,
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
                    StoryEncounterHeaderText,
                    Text::new("HSR Story Campaign | Select Encounter"),
                    ThemedText,
                    ThemeTextColor(tokens::PANE_HEADER_TEXT),
                ));
                hdr.spawn((
                    StoryWorldBadge,
                    Text::new("World: Unselected"),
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
                    StoryBossPhaseBanner,
                    Text::new("Boss Phase: Idle"),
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
                .with_children(|tip| {
                    tip.spawn((
                        StoryGuidanceTipPanel,
                        Text::new("Guidance: Ready"),
                        ThemedText,
                        ThemeTextColor(tokens::TEXT_MAIN),
                    ));
                });
                body.spawn((
                    StoryOutcomeText,
                    Text::new("Outcome: Pending"),
                    ThemedText,
                    ThemeTextColor(tokens::TEXT_DIM),
                ));
            });
        });
}

fn apply_story_commands(
    mut events: MessageReader<StoryCampaignCommandEvent>,
    mut phase2_out: MessageWriter<StoryBossPhaseTransitionMsg>,
    mut res: ResMut<StoryCampaignResource>,
) {
    res.ticks = res.ticks.saturating_add(1);
    let res = &mut *res;
    for ev in events.read() {
        res.last_error = None;
        match ev {
            StoryCampaignCommandEvent::StartEncounter {
                encounter_id,
                seed,
                guidance_level,
            } => match StoryEncounterSession::start_by_id(encounter_id, *seed, *guidance_level) {
                Ok(session) => {
                    res.guidance_level = *guidance_level;
                    res.session = Some(session);
                    res.last_outcome = None;
                    res.last_tip = None;
                    res.last_undo_offer = None;
                    res.last_phase2_event = None;
                }
                Err(err) => res.last_error = Some(err.to_string()),
            },
            StoryCampaignCommandEvent::EnterActiveGame => {
                if let Some(session) = res.session.as_mut() {
                    if let Err(err) = session.enter_active_game() {
                        res.last_error = Some(err.to_string());
                    } else {
                        res.last_tip = session.guidance().emitted_tips().last().cloned();
                    }
                } else {
                    res.last_error = Some("no story encounter session started".to_owned());
                }
            }
            StoryCampaignCommandEvent::ApplyBossDamage { amount } => {
                if let Some(session) = res.session.as_mut() {
                    if let Some(transition) = session.apply_boss_damage(*amount) {
                        res.last_phase2_event = Some(transition.clone());
                        let _id = phase2_out.write(StoryBossPhaseTransitionMsg(transition));
                    }
                } else {
                    res.last_error = Some("no story encounter session started".to_owned());
                }
            }
            StoryCampaignCommandEvent::EvaluateBossPhase {
                boss_hp,
                turn_number,
            } => {
                if let Some(session) = res.session.as_mut() {
                    if let Some(transition) =
                        session.evaluate_boss_phase_transition(*boss_hp, *turn_number)
                    {
                        res.last_phase2_event = Some(transition.clone());
                        let _id = phase2_out.write(StoryBossPhaseTransitionMsg(transition));
                    }
                } else {
                    res.last_error = Some("no story encounter session started".to_owned());
                }
            }
            StoryCampaignCommandEvent::ReportMistake {
                reason,
                detail,
                recommended_action_label,
            } => {
                if let Some(session) = res.session.as_mut() {
                    res.last_undo_offer =
                        session.report_mistake(*reason, detail, recommended_action_label);
                } else {
                    res.last_error = Some("no story encounter session started".to_owned());
                }
            }
            StoryCampaignCommandEvent::SetGuidanceLevel { level } => {
                res.guidance_level = *level;
                if let Some(session) = res.session.as_mut() {
                    session.guidance_mut().set_level(*level);
                }
            }
            StoryCampaignCommandEvent::FinishEncounter { player_won } => {
                if let Some(session) = res.session.as_ref() {
                    res.last_outcome = Some(session.finish_encounter(*player_won));
                } else {
                    res.last_error = Some("no story encounter session started".to_owned());
                }
            }
        }
    }
}

fn sync_story_state(
    res: Res<StoryCampaignResource>,
    current: Res<State<StoryCampaignScreenState>>,
    mut next: ResMut<NextState<StoryCampaignScreenState>>,
) {
    let target = if res.last_outcome.is_some() {
        StoryCampaignScreenState::EncounterComplete
    } else if let Some(session) = res.session.as_ref() {
        if session.boss_phase() == BossPhaseState::Phase2Triggered {
            StoryCampaignScreenState::BossPhaseTwo
        } else {
            StoryCampaignScreenState::ActiveDuel
        }
    } else {
        StoryCampaignScreenState::EncounterSelect
    };
    if *current.get() != target {
        next.set(target);
    }
}

type StoryTextQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Text,
        Option<&'static StoryEncounterHeaderText>,
        Option<&'static StoryWorldBadge>,
        Option<&'static StoryBossPhaseBanner>,
        Option<&'static StoryGuidanceTipPanel>,
        Option<&'static StoryOutcomeText>,
    ),
>;

fn sync_story_ui(res: Res<StoryCampaignResource>, mut text_q: StoryTextQuery) {
    let tip_label = match res.last_tip.as_ref() {
        Some(tip) => format!(
            "Guidance ({:?}): {} - {}",
            res.guidance_level, tip.headline, tip.body
        ),
        None => format!("Guidance ({:?}): Ready", res.guidance_level),
    };
    let outcome_label = match res.last_outcome.as_ref() {
        Some(out) => format!(
            "Outcome: {} | XP {} | Phase2={}",
            if out.player_won { "Victory" } else { "Defeat" },
            out.xp_awarded,
            out.boss_phase2_triggered
        ),
        None => "Outcome: Pending".to_owned(),
    };

    for (mut text, header, world, phase, tip, outcome) in &mut text_q {
        if let Some(session) = res.session.as_ref() {
            let spec = session.spec();
            if header.is_some() {
                text.0 = format!(
                    "{} | {} ({} HP vs Boss {} HP)",
                    spec.title,
                    spec.boss_name,
                    session.player_life(),
                    session.boss_life()
                );
                continue;
            }
            if world.is_some() {
                text.0 = format!("World: {:?}", spec.world);
                continue;
            }
            if phase.is_some() {
                text.0 = match (session.boss_phase(), res.last_phase2_event.as_ref()) {
                    (BossPhaseState::Phase2Triggered, Some(ev)) => {
                        format!(
                            "Boss Phase 2: {} (+{}/+{})",
                            ev.phase2_title, ev.power_bonus, ev.toughness_bonus
                        )
                    }
                    (BossPhaseState::Phase2Triggered, None) => "Boss Phase 2: Triggered".to_owned(),
                    (BossPhaseState::Phase1, _) => "Boss Phase 1".to_owned(),
                };
                continue;
            }
        }
        if tip.is_some() {
            text.0 = tip_label.clone();
        } else if outcome.is_some() {
            text.0 = outcome_label.clone();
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
