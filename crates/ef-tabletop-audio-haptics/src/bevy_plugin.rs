//! Opt-in Bevy `0.20.1` plugin exposing deterministic tabletop card foley, WUBRG mana chimes,
//! voice-cap governance, BGM ducking, and haptics over `bevy::audio`.

use bevy::app::{App, Plugin, Update};
use bevy::audio::{AudioPlugin, GlobalVolume, PlaybackMode, PlaybackSettings, Volume};
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, ResMut};

use crate::director::TabletopAudioHapticsDirector;
use crate::types::{
    AccessibilityConfig, AudioBus, BPS_SCALE, EventDispatchReport, HapticPulse, ManaColor,
    ManaTimbre, TabletopAudioEvent, VoiceOutcome,
};

/// System ordering stages registered by [`TabletopAudioHapticsBevyPlugin`] in [`Update`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TabletopAudioHapticsSystemSet {
    /// Apply accessibility updates and tabletop audio/foley/chime events.
    ApplyCommands,
    /// Advance the deterministic monotonic clock.
    StepClock,
    /// Sync [`GlobalVolume`] and BGM ducking linear gains with `bevy::audio`.
    SyncAudio,
}

/// Dispatches a tabletop card foley, WUBRG mana chime, OST transition, or combat event.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct TabletopAudioCommand {
    /// Milliseconds to advance before triggering `event`.
    pub delta_ms: u64,
    /// Tabletop audio/haptics event to route through the director.
    pub event: TabletopAudioEvent,
}

/// Advances the deterministic tabletop audio clock without triggering a new event.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabletopAudioTickCommand {
    /// Milliseconds to advance.
    pub delta_ms: u64,
}

/// Updates accessibility settings (mute, reduced haptics, volume/intensity scaling).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabletopAccessibilityCommand {
    /// Replacement accessibility configuration.
    pub accessibility: AccessibilityConfig,
}

/// Structured telemetry describing a dispatched WUBRG+C mana chime cue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManaChimeCue {
    /// Mana color driving pitch and timbre.
    pub color: ManaColor,
    /// Musical timbre family for the chime.
    pub timbre: ManaTimbre,
    /// Fundamental frequency in millihertz.
    pub freq_millihz: u32,
    /// Canonical cue tag (e.g. `"chime.mana.tap.u"`).
    pub cue_tag: String,
}

/// Component attached to spawned tabletop cue entities alongside [`PlaybackSettings`].
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct TabletopCueEmission {
    /// Logical cue tag.
    pub cue_tag: String,
    /// Mixer bus routing this cue.
    pub bus: AudioBus,
    /// Associated mana color if this cue is a WUBRG+C chime or land drop.
    pub mana_color: Option<ManaColor>,
    /// Dispatch timestamp in milliseconds.
    pub timestamp_ms: u64,
}

/// Converts integer basis points (`0..=10_000`) to a linear amplitude in `[0.0, 1.0]`.
#[must_use]
pub fn bps_to_linear(bps: u16) -> f32 {
    f32::from(bps.min(BPS_SCALE)) / f32::from(BPS_SCALE)
}

/// Maximum retained entries per session telemetry vector inside [`TabletopAudioHapticsResource`].
pub const MAX_TELEMETRY_HISTORY: usize = 1024;

fn push_capped<T>(vec: &mut Vec<T>, item: T) {
    if vec.len() >= MAX_TELEMETRY_HISTORY {
        let excess = vec
            .len()
            .saturating_add(1)
            .saturating_sub(MAX_TELEMETRY_HISTORY)
            .min(vec.len());
        let _ = vec.drain(0..excess);
    }
    vec.push(item);
}

/// ECS resource owning [`TabletopAudioHapticsDirector`], cue telemetry, and linear gains.
#[derive(Resource, Debug, Clone)]
pub struct TabletopAudioHapticsResource {
    /// Pure-integer deterministic tabletop audio & haptics director.
    pub director: TabletopAudioHapticsDirector,
    /// Effective master linear gain synced to [`GlobalVolume`] (`0.0` when muted).
    pub master_linear_volume: f32,
    /// Effective BGM ducking linear multiplier (`1.0` when unducked).
    pub bgm_duck_linear_volume: f32,
    /// Reports emitted during the session.
    pub dispatched_reports: Vec<EventDispatchReport>,
    /// Haptic pulses emitted during the session.
    pub emitted_haptics: Vec<HapticPulse>,
    /// WUBRG+C mana chimes emitted during the session.
    pub emitted_mana_chimes: Vec<ManaChimeCue>,
    /// Last non-fatal error message (e.g. invalid accessibility bps).
    pub last_error: Option<String>,
}

impl Default for TabletopAudioHapticsResource {
    fn default() -> Self {
        Self {
            director: TabletopAudioHapticsDirector::default(),
            master_linear_volume: 1.0,
            bgm_duck_linear_volume: 1.0,
            dispatched_reports: Vec::new(),
            emitted_haptics: Vec::new(),
            emitted_mana_chimes: Vec::new(),
            last_error: None,
        }
    }
}

impl TabletopAudioHapticsResource {
    /// Updates cached linear volumes from the director's accessibility and ducking state.
    pub fn sync_volumes(&mut self) {
        let a11y = self.director.config().accessibility;
        self.master_linear_volume = if a11y.muted {
            0.0
        } else {
            bps_to_linear(a11y.master_volume_bps)
        };
        self.bgm_duck_linear_volume = bps_to_linear(self.director.bgm_duck_bps());
    }

    /// Returns the effective master [`Volume::Linear`] value.
    #[must_use]
    pub fn master_volume(&self) -> Volume {
        Volume::Linear(self.master_linear_volume)
    }

    /// Returns the effective ducked BGM [`Volume::Linear`] value.
    #[must_use]
    pub fn bgm_volume(&self) -> Volume {
        Volume::Linear(self.bgm_duck_linear_volume)
    }

    /// Builds Bevy `0.20.1` [`PlaybackSettings`] for a tabletop audio event.
    #[must_use]
    pub fn playback_settings_for_event(&self, event: &TabletopAudioEvent) -> PlaybackSettings {
        let bus = event.kind().bus();
        let gain = if bus == AudioBus::Bgm {
            self.bgm_duck_linear_volume
        } else {
            bps_to_linear(event.base_gain_bps()) * self.master_linear_volume
        };
        PlaybackSettings {
            mode: if bus == AudioBus::Bgm {
                PlaybackMode::Loop
            } else {
                PlaybackMode::Despawn
            },
            volume: Volume::Linear(gain.clamp(0.0, 1.0)),
            spatial: false,
            ..Default::default()
        }
    }

    /// Builds Bevy `0.20.1` [`PlaybackSettings`] tailored to a specific [`ManaColor`] chime.
    #[must_use]
    pub fn mana_chime_settings(&self, color: ManaColor) -> PlaybackSettings {
        self.playback_settings_for_event(&TabletopAudioEvent::ManaTapChime { color })
    }
}

/// Bevy `0.20.1` plugin exposing deterministic card foley, WUBRG mana chimes, BGM ducking,
/// OST crossfades, and combat haptics over `bevy::audio` (`AudioPlugin`, `GlobalVolume`,
/// `Volume`, `PlaybackSettings`).
#[derive(Debug, Default, Clone, Copy)]
pub struct TabletopAudioHapticsBevyPlugin;

impl Plugin for TabletopAudioHapticsBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app
            .world()
            .contains_resource::<TabletopAudioHapticsResource>()
        {
            app.init_resource::<TabletopAudioHapticsResource>();
        }
        ensure_bevy_audio_plugin(app);

        app.add_message::<TabletopAudioCommand>()
            .add_message::<TabletopAudioTickCommand>()
            .add_message::<TabletopAccessibilityCommand>()
            .configure_sets(
                Update,
                (
                    TabletopAudioHapticsSystemSet::ApplyCommands
                        .before(TabletopAudioHapticsSystemSet::StepClock),
                    TabletopAudioHapticsSystemSet::StepClock
                        .before(TabletopAudioHapticsSystemSet::SyncAudio),
                ),
            )
            .add_systems(
                Update,
                (apply_accessibility_commands, apply_tabletop_audio_commands)
                    .chain()
                    .in_set(TabletopAudioHapticsSystemSet::ApplyCommands),
            )
            .add_systems(
                Update,
                apply_tabletop_tick_commands.in_set(TabletopAudioHapticsSystemSet::StepClock),
            )
            .add_systems(
                Update,
                sync_tabletop_audio_volumes.in_set(TabletopAudioHapticsSystemSet::SyncAudio),
            );
    }
}

fn ensure_bevy_audio_plugin(app: &mut App) {
    if !app.is_plugin_added::<AudioPlugin>() {
        if !app.is_plugin_added::<bevy::asset::AssetPlugin>()
            && app.is_plugin_added::<bevy::app::TaskPoolPlugin>()
        {
            app.add_plugins(bevy::asset::AssetPlugin::default());
        }
        if app.is_plugin_added::<bevy::asset::AssetPlugin>() {
            app.add_plugins(AudioPlugin::default());
        } else if !app.world().contains_resource::<GlobalVolume>() {
            app.insert_resource(GlobalVolume::default());
        }
    }
}

fn apply_accessibility_commands(
    mut events: MessageReader<TabletopAccessibilityCommand>,
    mut res: ResMut<TabletopAudioHapticsResource>,
) {
    for cmd in events.read() {
        if let Err(err) = res.director.set_accessibility(cmd.accessibility) {
            res.last_error = Some(err.to_string());
        }
    }
}

fn apply_tabletop_audio_commands(
    mut events: MessageReader<TabletopAudioCommand>,
    mut res: ResMut<TabletopAudioHapticsResource>,
    mut commands: Commands,
) {
    for cmd in events.read() {
        let target_ts = res.director.now_ms().saturating_add(cmd.delta_ms);
        match res.director.trigger(target_ts, &cmd.event) {
            Ok(report) => {
                if let Some(haptic) = report.haptic {
                    push_capped(&mut res.emitted_haptics, haptic);
                }
                let mana_color = match &cmd.event {
                    TabletopAudioEvent::ManaTapChime { color } => {
                        let profile = color.pitch_profile();
                        push_capped(
                            &mut res.emitted_mana_chimes,
                            ManaChimeCue {
                                color: *color,
                                timbre: profile.timbre,
                                freq_millihz: profile.freq_millihz,
                                cue_tag: report.cue_tag.clone(),
                            },
                        );
                        Some(*color)
                    }
                    TabletopAudioEvent::LandDropThud { color } => Some(*color),
                    _ => None,
                };
                if matches!(
                    report.outcome,
                    VoiceOutcome::Played { .. } | VoiceOutcome::Coalesced { .. }
                ) {
                    res.sync_volumes();
                    let settings = res.playback_settings_for_event(&cmd.event);
                    commands.spawn((
                        TabletopCueEmission {
                            cue_tag: report.cue_tag.clone(),
                            bus: report.kind.bus(),
                            mana_color,
                            timestamp_ms: report.timestamp_ms,
                        },
                        settings,
                    ));
                }
                push_capped(&mut res.dispatched_reports, report);
                res.last_error = None;
            }
            Err(err) => {
                res.last_error = Some(err.to_string());
            }
        }
    }
}

fn apply_tabletop_tick_commands(
    mut events: MessageReader<TabletopAudioTickCommand>,
    mut res: ResMut<TabletopAudioHapticsResource>,
) {
    for cmd in events.read() {
        if cmd.delta_ms > 0 {
            let target_ts = res.director.now_ms().saturating_add(cmd.delta_ms);
            if let Err(err) = res.director.advance_to(target_ts) {
                res.last_error = Some(err.to_string());
            }
        }
    }
}

fn sync_tabletop_audio_volumes(
    mut res: ResMut<TabletopAudioHapticsResource>,
    global_volume: Option<ResMut<GlobalVolume>>,
) {
    res.sync_volumes();
    if let Some(mut gvol) = global_volume {
        gvol.volume = res.master_volume();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_vecs_cap_at_1024_fifo() {
        let mut app = App::new();
        app.add_plugins(TabletopAudioHapticsBevyPlugin);

        let total = MAX_TELEMETRY_HISTORY + 10;
        for _ in 0..total {
            app.world_mut().write_message(TabletopAudioCommand {
                delta_ms: 1_000,
                event: TabletopAudioEvent::CombatImpact {
                    damage: 3,
                    trample: false,
                    lethal: false,
                },
            });
            app.world_mut().write_message(TabletopAudioCommand {
                delta_ms: 1_000,
                event: TabletopAudioEvent::ManaTapChime {
                    color: ManaColor::Blue,
                },
            });
            app.update();
        }

        let res = app.world().resource::<TabletopAudioHapticsResource>();
        assert_eq!(res.dispatched_reports.len(), MAX_TELEMETRY_HISTORY);
        assert_eq!(res.emitted_haptics.len(), MAX_TELEMETRY_HISTORY);
        assert_eq!(res.emitted_mana_chimes.len(), MAX_TELEMETRY_HISTORY);
    }
}
