//! Adaptive combat music state machine with beat-synced crossfades and mandatory
//! boss-phase transition stingers.

use ef_asset_pipeline::BossPhaseTransitionEdge;
use serde::{Deserialize, Serialize};

use crate::error::AudioDirectorError;

/// Supported soundtrack world/album keys across the five astral regions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorldAlbum {
    /// Space Station ambient & sci-fi synth suite (`hss`).
    Hss,
    /// Glacial brass & industrial strings suite (`jvi`).
    Jvi,
    /// Silk-and-percussion fleet suite (`xlu`).
    Xlu,
    /// Dreamscape jazz & neon orchestral suite (`pnc`).
    Pnc,
    /// Mythic choral & lyre epic suite (`amp`).
    Amp,
}

impl WorldAlbum {
    /// All supported world/album keys in canonical order.
    pub const ALL: [Self; 5] = [Self::Hss, Self::Jvi, Self::Xlu, Self::Pnc, Self::Amp];

    /// Parses a case-insensitive short world/album key (`hss`, `jvi`, `xlu`, `pnc`, `amp`).
    pub fn parse(key: &str) -> Result<Self, AudioDirectorError> {
        match key.trim().to_ascii_lowercase().as_str() {
            "hss" => Ok(Self::Hss),
            "jvi" => Ok(Self::Jvi),
            "xlu" => Ok(Self::Xlu),
            "pnc" => Ok(Self::Pnc),
            "amp" => Ok(Self::Amp),
            _ => Err(AudioDirectorError::UnknownWorldAlbum {
                key: key.to_owned(),
            }),
        }
    }

    /// Lowercase canonical album code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Hss => "hss",
            Self::Jvi => "jvi",
            Self::Xlu => "xlu",
            Self::Pnc => "pnc",
            Self::Amp => "amp",
        }
    }

    /// Default base tempo (BPM) for this album's duel stem.
    #[must_use]
    pub const fn base_bpm(self) -> u16 {
        match self {
            Self::Hss => 118,
            Self::Jvi => 124,
            Self::Xlu => 132,
            Self::Pnc => 128,
            Self::Amp => 136,
        }
    }

    /// Default beats per bar for beat-synced phrasing.
    #[must_use]
    pub const fn default_beats_per_bar(self) -> u8 {
        match self {
            Self::Hss | Self::Jvi | Self::Xlu | Self::Pnc | Self::Amp => 4,
        }
    }
}

/// Adaptive combat music intensity and narrative states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicState {
    /// Quiet overworld exploration bed.
    ExplorationAmbient,
    /// Pre-match deck/commander setup pulse.
    MatchSetup,
    /// Opening turns before major escalation.
    DuelCalm,
    /// Active creature combat and rising board tension.
    CombatEscalation,
    /// High-stakes response stack tension layer.
    StackTension,
    /// Boss encounter first phase theme.
    BossPhaseOne,
    /// Boss phase two awakening with mandatory stinger transition.
    BossPhaseTwoTransition,
    /// Post-match victory fanfare.
    VictoryFanfare,
    /// Post-match defeat elegy.
    DefeatElegy,
}

impl MusicState {
    /// All music states in progression order.
    pub const ALL: [Self; 9] = [
        Self::ExplorationAmbient,
        Self::MatchSetup,
        Self::DuelCalm,
        Self::CombatEscalation,
        Self::StackTension,
        Self::BossPhaseOne,
        Self::BossPhaseTwoTransition,
        Self::VictoryFanfare,
        Self::DefeatElegy,
    ];

    /// Snake-case identifier used in track and stinger keys.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ExplorationAmbient => "exploration_ambient",
            Self::MatchSetup => "match_setup",
            Self::DuelCalm => "duel_calm",
            Self::CombatEscalation => "combat_escalation",
            Self::StackTension => "stack_tension",
            Self::BossPhaseOne => "boss_phase_one",
            Self::BossPhaseTwoTransition => "boss_phase_two_transition",
            Self::VictoryFanfare => "victory_fanfare",
            Self::DefeatElegy => "defeat_elegy",
        }
    }

    /// `true` for end-of-match fanfare/elegy states.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::VictoryFanfare | Self::DefeatElegy)
    }

    /// `true` for boss encounter states.
    #[must_use]
    pub const fn is_boss_state(self) -> bool {
        matches!(self, Self::BossPhaseOne | Self::BossPhaseTwoTransition)
    }

    /// Default phrase crossfade length in beats when entering this state.
    #[must_use]
    pub const fn default_crossfade_beats(self) -> u16 {
        match self {
            Self::ExplorationAmbient | Self::MatchSetup | Self::DuelCalm => 4,
            Self::CombatEscalation | Self::BossPhaseOne => 4,
            Self::StackTension | Self::BossPhaseTwoTransition => 2,
            Self::VictoryFanfare | Self::DefeatElegy => 1,
        }
    }

    /// Signed BPM offset relative to the active world album base tempo.
    #[must_use]
    pub const fn bpm_offset(self) -> i16 {
        match self {
            Self::ExplorationAmbient => -24,
            Self::MatchSetup => -12,
            Self::DuelCalm => 0,
            Self::CombatEscalation => 10,
            Self::StackTension => 14,
            Self::BossPhaseOne => 18,
            Self::BossPhaseTwoTransition => 28,
            Self::VictoryFanfare => -4,
            Self::DefeatElegy => -32,
        }
    }

    /// Computes the deterministic tempo (BPM) for this state in the given album.
    #[must_use]
    pub fn target_bpm(self, album: WorldAlbum) -> u16 {
        let base = i32::from(album.base_bpm());
        let adjusted = base + i32::from(self.bpm_offset());
        adjusted.max(60) as u16
    }
}

/// Cue commands emitted by [`CombatMusicDirector`] for downstream audio playback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicCueEvent {
    /// Starts playback of the stem/track associated with a state.
    StartTrack {
        /// Logical track identifier.
        track_id: String,
        /// State bound to this track.
        state: MusicState,
        /// Target playback tempo in BPM.
        bpm: u16,
    },
    /// Performs a beat-synced crossfade between two states.
    BeatSyncedCrossfade {
        /// Previous active state.
        from: MusicState,
        /// Target state entering playback.
        to: MusicState,
        /// Duration of the crossfade measured in beats.
        beats: u16,
        /// Tempo in BPM used to schedule the crossfade.
        bpm: u16,
    },
    /// Fires a mandatory one-shot stinger cue (e.g. boss phase two awakening).
    FireStinger {
        /// Logical stinger cue identifier.
        cue_id: String,
    },
    /// Keeps the current track loop running without retriggering or crossfading.
    HoldLoop,
}

/// Deterministic adaptive music state machine tracking world album, tempo, and bar phase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatMusicDirector {
    active_state: MusicState,
    world_album: WorldAlbum,
    bpm: u16,
    beats_per_bar: u8,
    total_millibeats: u64,
    phase_remainder: u64,
    elapsed_ms: u64,
    transition_count: u64,
}

impl CombatMusicDirector {
    /// Constructs a director from a world/album key string (`hss`, `jvi`, `xlu`, `pnc`, `amp`).
    pub fn new(world_key: &str, initial_state: MusicState) -> Result<Self, AudioDirectorError> {
        let world_album = WorldAlbum::parse(world_key)?;
        Ok(Self::from_album(world_album, initial_state))
    }

    /// Constructs a director directly from a validated [`WorldAlbum`].
    #[must_use]
    pub fn from_album(world_album: WorldAlbum, initial_state: MusicState) -> Self {
        let bpm = initial_state.target_bpm(world_album);
        Self {
            active_state: initial_state,
            world_album,
            bpm,
            beats_per_bar: world_album.default_beats_per_bar(),
            total_millibeats: 0,
            phase_remainder: 0,
            elapsed_ms: 0,
            transition_count: 0,
        }
    }

    /// Overrides the active tempo in BPM.
    pub fn set_bpm(&mut self, bpm: u16) -> Result<(), AudioDirectorError> {
        if bpm == 0 {
            return Err(AudioDirectorError::InvalidBpm { bpm });
        }
        self.bpm = bpm;
        Ok(())
    }

    /// Overrides the bar meter (beats per bar).
    pub fn set_beats_per_bar(&mut self, beats_per_bar: u8) -> Result<(), AudioDirectorError> {
        if beats_per_bar == 0 {
            return Err(AudioDirectorError::InvalidMeter { beats_per_bar });
        }
        self.beats_per_bar = beats_per_bar;
        Ok(())
    }

    /// Current active music state.
    #[must_use]
    pub const fn active_state(&self) -> MusicState {
        self.active_state
    }

    /// Active world album enum.
    #[must_use]
    pub const fn world_album(&self) -> WorldAlbum {
        self.world_album
    }

    /// Active world album key string (`hss`, `jvi`, `xlu`, `pnc`, `amp`).
    #[must_use]
    pub const fn world_key(&self) -> &'static str {
        self.world_album.code()
    }

    /// Current playback tempo in BPM.
    #[must_use]
    pub const fn bpm(&self) -> u16 {
        self.bpm
    }

    /// Beats per bar used for phrasing and beat-synced transitions.
    #[must_use]
    pub const fn beats_per_bar(&self) -> u8 {
        self.beats_per_bar
    }

    /// Total elapsed director playback time in milliseconds.
    #[must_use]
    pub const fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms
    }

    /// Total completed state transitions since initialization.
    #[must_use]
    pub const fn transition_count(&self) -> u64 {
        self.transition_count
    }

    /// Current bar index (0-based).
    #[must_use]
    pub fn bar_index(&self) -> u64 {
        let bar_mb = u64::from(self.beats_per_bar.max(1)) * 1_000;
        self.total_millibeats / bar_mb
    }

    /// Current position within the active bar measured in millibeats (`[0, beats_per_bar * 1000)`).
    #[must_use]
    pub fn bar_phase_millibeats(&self) -> u32 {
        let bar_mb = u64::from(self.beats_per_bar.max(1)) * 1_000;
        (self.total_millibeats % bar_mb) as u32
    }

    /// Current position within the active bar measured in fractional beats (`[0.0, beats_per_bar)`).
    #[must_use]
    pub fn bar_phase_beats(&self) -> f32 {
        self.bar_phase_millibeats() as f32 / 1_000.0
    }

    /// Whole beats remaining until the next bar downbeat (`0` when exactly on a downbeat).
    #[must_use]
    pub fn beats_until_next_bar(&self) -> u16 {
        let phase_mb = self.bar_phase_millibeats();
        if phase_mb == 0 {
            return 0;
        }
        let bar_mb = u32::from(self.beats_per_bar.max(1)) * 1_000;
        let remaining_mb = bar_mb - phase_mb;
        remaining_mb.div_ceil(1_000) as u16
    }

    /// Logical track identifier for a given state under the active world album.
    #[must_use]
    pub fn track_id_for(&self, state: MusicState) -> String {
        format!("ost.{}.{}", self.world_album.code(), state.as_str())
    }

    /// Logical stinger identifier for states that trigger mandatory one-shot stingers.
    #[must_use]
    pub fn stinger_id_for(&self, state: MusicState) -> Option<String> {
        match state {
            MusicState::BossPhaseTwoTransition => Some(format!(
                "stinger.{}.boss_phase_two",
                self.world_album.code()
            )),
            MusicState::VictoryFanfare => Some(format!(
                "stinger.{}.victory_fanfare",
                self.world_album.code()
            )),
            MusicState::DefeatElegy => {
                Some(format!("stinger.{}.defeat_elegy", self.world_album.code()))
            }
            _ => None,
        }
    }

    /// Emits the initial `StartTrack` cue for the current state.
    #[must_use]
    pub fn start_initial(&self) -> MusicCueEvent {
        MusicCueEvent::StartTrack {
            track_id: self.track_id_for(self.active_state),
            state: self.active_state,
            bpm: self.bpm,
        }
    }

    /// Advances the internal beat clock deterministically with zero drift accumulation.
    pub fn advance_ms(&mut self, dt_ms: u64) {
        if dt_ms == 0 {
            return;
        }
        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);
        // 1 millibeat = 60 ms / bpm => delta_millibeats = dt_ms * bpm / 60.
        let numerator = dt_ms
            .saturating_mul(u64::from(self.bpm))
            .saturating_add(self.phase_remainder);
        let delta_millibeats = numerator / 60;
        self.phase_remainder = numerator % 60;
        self.total_millibeats = self.total_millibeats.saturating_add(delta_millibeats);
    }

    /// Transitions to `next_state` and emits the exact sequence of [`MusicCueEvent`]s.
    ///
    /// Entering [`MusicState::BossPhaseTwoTransition`] always emits a mandatory
    /// [`MusicCueEvent::FireStinger`] followed by [`MusicCueEvent::BeatSyncedCrossfade`]
    /// and [`MusicCueEvent::StartTrack`]. Re-entering the current state emits
    /// [`MusicCueEvent::HoldLoop`].
    pub fn transition_to(&mut self, next_state: MusicState, beat_sync: bool) -> Vec<MusicCueEvent> {
        if next_state == self.active_state {
            return vec![MusicCueEvent::HoldLoop];
        }

        let from = self.active_state;
        let current_bpm = self.bpm;
        let next_bpm = next_state.target_bpm(self.world_album);
        let base_beats = next_state.default_crossfade_beats();
        let beats = if beat_sync {
            base_beats.saturating_add(self.beats_until_next_bar())
        } else {
            1
        };

        let mut events = Vec::with_capacity(3);
        if let Some(cue_id) = self.stinger_id_for(next_state) {
            events.push(MusicCueEvent::FireStinger { cue_id });
        }
        events.push(MusicCueEvent::BeatSyncedCrossfade {
            from,
            to: next_state,
            beats,
            bpm: current_bpm,
        });
        events.push(MusicCueEvent::StartTrack {
            track_id: self.track_id_for(next_state),
            state: next_state,
            bpm: next_bpm,
        });

        self.active_state = next_state;
        self.bpm = next_bpm;
        self.transition_count = self.transition_count.saturating_add(1);
        events
    }

    /// Builds an `ef_asset_pipeline::BossPhaseTransitionEdge` linking two states for graph validation.
    #[must_use]
    pub fn boss_phase_edge(
        &self,
        from: MusicState,
        to: MusicState,
        phase_index: u32,
        crossfade_beats: u16,
    ) -> BossPhaseTransitionEdge {
        let bpm = u64::from(from.target_bpm(self.world_album));
        let crossfade_ms = (u64::from(crossfade_beats) * 60_000 / bpm.max(1)) as u32;
        BossPhaseTransitionEdge {
            from_stem_id: self.track_id_for(from),
            to_stem_id: self.track_id_for(to),
            phase_index,
            crossfade_ms,
            stinger_stem_id: self.stinger_id_for(to),
        }
    }
}
