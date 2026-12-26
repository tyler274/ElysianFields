//! Pure-integer domain types for tabletop card-foley, WUBRG mana chimes,
//! voice priorities, HOYO-MiX OST crossfades, audio ducking, and haptics.

use serde::{Deserialize, Serialize};

/// Basis-point denominator representing `100.00%` gain, progress, or intensity.
pub const BPS_SCALE: u16 = 10_000;

/// Default maximum simultaneous active audio voices before preemption/throttling.
pub const DEFAULT_MAX_SIMULTANEOUS_VOICES: usize = 12;

/// Equal-temperament semitone frequency ratios scaled by `1_000_000`.
const SEMITONE_RATIOS_PPM: [u64; 12] = [
    1_000_000, // 0 semitones
    1_059_463, // 1 semitone
    1_122_462, // 2 semitones
    1_189_207, // 3 semitones
    1_259_921, // 4 semitones
    1_334_840, // 5 semitones
    1_414_214, // 6 semitones
    1_498_307, // 7 semitones
    1_587_401, // 8 semitones
    1_681_793, // 9 semitones
    1_781_797, // 10 semitones
    1_887_749, // 11 semitones
];

/// Transposes a frequency expressed in millihertz up by `semitones` using pure integer math.
#[must_use]
pub fn transpose_millihz(base_millihz: u32, semitones: u8) -> u32 {
    let octaves = u32::from(semitones / 12);
    let rem = usize::from(semitones % 12);
    let shifted = (u64::from(base_millihz) * SEMITONE_RATIOS_PPM[rem]) / 1_000_000;
    let with_octave = shifted.saturating_mul(1u64.checked_shl(octaves).unwrap_or(u64::MAX));
    u32::try_from(with_octave.min(u64::from(u32::MAX))).unwrap_or(u32::MAX)
}

/// Deterministic FNV-1a 64-bit hash seed.
pub const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// Deterministic FNV-1a 64-bit prime.
pub const FNV1A_PRIME: u64 = 0x0100_0000_01b3;

/// Feeds raw bytes into an FNV-1a 64-bit accumulator.
#[must_use]
pub fn fnv1a_extend(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

/// Feeds a `u64` (little-endian) into an FNV-1a 64-bit accumulator.
#[must_use]
pub fn fnv1a_u64(hash: u64, value: u64) -> u64 {
    fnv1a_extend(hash, &value.to_le_bytes())
}

/// Feeds a `str` prefixed by its length into an FNV-1a 64-bit accumulator.
#[must_use]
pub fn fnv1a_str(hash: u64, s: &str) -> u64 {
    let with_len = fnv1a_u64(hash, s.len() as u64);
    fnv1a_extend(with_len, s.as_bytes())
}

/// Canonical mana colors for distinct WUBRG+C audio chimes and land thuds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ManaColor {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}

impl ManaColor {
    /// Returns all six mana colors in canonical WUBRG+C order.
    #[must_use]
    pub const fn all() -> [Self; 6] {
        [
            Self::White,
            Self::Blue,
            Self::Black,
            Self::Red,
            Self::Green,
            Self::Colorless,
        ]
    }

    /// Returns the distinct musical pitch, semitone, and timbre profile for this color.
    #[must_use]
    pub const fn pitch_profile(self) -> ManaPitchProfile {
        match self {
            Self::White => ManaPitchProfile {
                color: self,
                base_midi_note: 62, // D4
                freq_millihz: 293_665,
                semitone_offset: 2,
                timbre: ManaTimbre::CelestialBell,
                harmonic_interval_semitones: 7, // pure fifth
            },
            Self::Blue => ManaPitchProfile {
                color: self,
                base_midi_note: 69, // A4
                freq_millihz: 440_000,
                semitone_offset: 9,
                timbre: ManaTimbre::CrystallineHarp,
                harmonic_interval_semitones: 12, // octave shimmer
            },
            Self::Black => ManaPitchProfile {
                color: self,
                base_midi_note: 48, // C3
                freq_millihz: 130_813,
                semitone_offset: 0,
                timbre: ManaTimbre::ObsidianDrone,
                harmonic_interval_semitones: 6, // tritone tension
            },
            Self::Red => ManaPitchProfile {
                color: self,
                base_midi_note: 55, // G3
                freq_millihz: 195_998,
                semitone_offset: 7,
                timbre: ManaTimbre::EmberBrass,
                harmonic_interval_semitones: 5, // driven fourth
            },
            Self::Green => ManaPitchProfile {
                color: self,
                base_midi_note: 65, // F4
                freq_millihz: 349_228,
                semitone_offset: 5,
                timbre: ManaTimbre::SylvanMarimba,
                harmonic_interval_semitones: 4, // warm major third
            },
            Self::Colorless => ManaPitchProfile {
                color: self,
                base_midi_note: 64, // E4
                freq_millihz: 329_628,
                semitone_offset: 4,
                timbre: ManaTimbre::VoidGlass,
                harmonic_interval_semitones: 1, // stark minor second
            },
        }
    }

    /// Stable lowercase identifier for cue tags and digests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::White => "w",
            Self::Blue => "u",
            Self::Black => "b",
            Self::Red => "r",
            Self::Green => "g",
            Self::Colorless => "c",
        }
    }
}

/// Timbre family paired with each mana color chime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ManaTimbre {
    CelestialBell,
    CrystallineHarp,
    ObsidianDrone,
    EmberBrass,
    SylvanMarimba,
    VoidGlass,
}

/// Pure-integer pitch and timbre specification for a mana color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ManaPitchProfile {
    pub color: ManaColor,
    pub base_midi_note: u8,
    pub freq_millihz: u32,
    pub semitone_offset: u8,
    pub timbre: ManaTimbre,
    pub harmonic_interval_semitones: u8,
}

/// Cosmic Path identity driving Commander summon fanfare motifs.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum HsrPath {
    Destruction,
    Hunt,
    Erudition,
    Harmony,
    Nihility,
    Preservation,
    Abundance,
    Remembrance,
    Trailblaze,
    Custom(String),
}

impl HsrPath {
    /// Cue motif identifier for the summon fanfare.
    #[must_use]
    pub fn fanfare_motif_id(&self) -> &str {
        match self {
            Self::Destruction => "fanfare.path.destruction",
            Self::Hunt => "fanfare.path.hunt",
            Self::Erudition => "fanfare.path.erudition",
            Self::Harmony => "fanfare.path.harmony",
            Self::Nihility => "fanfare.path.nihility",
            Self::Preservation => "fanfare.path.preservation",
            Self::Abundance => "fanfare.path.abundance",
            Self::Remembrance => "fanfare.path.remembrance",
            Self::Trailblaze => "fanfare.path.trailblaze",
            Self::Custom(_) => "fanfare.path.custom",
        }
    }

    /// Root MIDI note for the Path's summon fanfare chord.
    #[must_use]
    pub fn root_midi_note(&self) -> u8 {
        match self {
            Self::Destruction => 50,  // D3
            Self::Hunt => 67,         // G4
            Self::Erudition => 64,    // E4
            Self::Harmony => 60,      // C4
            Self::Nihility => 45,     // A2
            Self::Preservation => 55, // G3
            Self::Abundance => 65,    // F4
            Self::Remembrance => 69,  // A4
            Self::Trailblaze => 62,   // D4
            Self::Custom(_) => 58,    // Bb3
        }
    }
}

/// Audio routing bus assigned to every emitted tabletop cue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AudioBus {
    Foley,
    Chime,
    Sfx,
    Voice,
    Stinger,
    Bgm,
}

/// Strict preemption priority tiers.
/// Higher tiers may steal voices from strictly lower tiers; lower tiers never steal higher tiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum VoicePriority {
    Low = 0,
    Normal = 1,
    High = 2,
    Critical = 3,
}

/// Coalescing key classifying tabletop audio events without payload variation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EventKind {
    CardHoverRustle,
    HandFanFlick,
    LandDropThud,
    ManaTapChime,
    SpellCastWhoosh,
    CounterspellShatter,
    CommanderSummonFanfare,
    CombatImpact,
    BoardWipeShockwave,
    BossPhaseTransition,
    RaccoonBetrayalSiren,
    TurnStartChime,
    PriorityWarningTick,
    VictoryFanfare,
    DefeatStinger,
}

impl EventKind {
    /// Numeric tag for deterministic hashing.
    #[must_use]
    pub const fn tag(self) -> u64 {
        match self {
            Self::CardHoverRustle => 1,
            Self::HandFanFlick => 2,
            Self::LandDropThud => 3,
            Self::ManaTapChime => 4,
            Self::SpellCastWhoosh => 5,
            Self::CounterspellShatter => 6,
            Self::CommanderSummonFanfare => 7,
            Self::CombatImpact => 8,
            Self::BoardWipeShockwave => 9,
            Self::BossPhaseTransition => 10,
            Self::RaccoonBetrayalSiren => 11,
            Self::TurnStartChime => 12,
            Self::PriorityWarningTick => 13,
            Self::VictoryFanfare => 14,
            Self::DefeatStinger => 15,
        }
    }

    /// Default per-kind coalescing window in milliseconds.
    #[must_use]
    pub const fn default_coalesce_window_ms(self) -> u32 {
        match self {
            Self::CardHoverRustle => 45,
            Self::HandFanFlick => 55,
            Self::LandDropThud => 60,
            Self::ManaTapChime => 65,
            Self::SpellCastWhoosh => 80,
            Self::CounterspellShatter => 90,
            Self::CommanderSummonFanfare => 250,
            Self::CombatImpact => 75,
            Self::BoardWipeShockwave => 300,
            Self::BossPhaseTransition => 400,
            Self::RaccoonBetrayalSiren => 350,
            Self::TurnStartChime => 150,
            Self::PriorityWarningTick => 100,
            Self::VictoryFanfare => 500,
            Self::DefeatStinger => 500,
        }
    }

    /// Base playback duration in milliseconds.
    #[must_use]
    pub const fn base_duration_ms(self) -> u32 {
        match self {
            Self::CardHoverRustle => 120,
            Self::HandFanFlick => 180,
            Self::LandDropThud => 260,
            Self::ManaTapChime => 340,
            Self::SpellCastWhoosh => 420,
            Self::CounterspellShatter => 520,
            Self::CommanderSummonFanfare => 1_800,
            Self::CombatImpact => 360,
            Self::BoardWipeShockwave => 1_400,
            Self::BossPhaseTransition => 2_200,
            Self::RaccoonBetrayalSiren => 1_600,
            Self::TurnStartChime => 450,
            Self::PriorityWarningTick => 150,
            Self::VictoryFanfare => 3_000,
            Self::DefeatStinger => 2_600,
        }
    }

    /// Assigned mixer bus.
    #[must_use]
    pub const fn bus(self) -> AudioBus {
        match self {
            Self::CardHoverRustle | Self::HandFanFlick | Self::LandDropThud => AudioBus::Foley,
            Self::ManaTapChime | Self::TurnStartChime => AudioBus::Chime,
            Self::SpellCastWhoosh
            | Self::CounterspellShatter
            | Self::CombatImpact
            | Self::BoardWipeShockwave
            | Self::PriorityWarningTick => AudioBus::Sfx,
            Self::CommanderSummonFanfare
            | Self::RaccoonBetrayalSiren
            | Self::VictoryFanfare
            | Self::DefeatStinger => AudioBus::Stinger,
            Self::BossPhaseTransition => AudioBus::Bgm,
        }
    }
}

/// High-level tabletop gameplay event routed to audio, ducking, OST crossfade, and haptics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TabletopAudioEvent {
    CardHoverRustle,
    HandFanFlick,
    LandDropThud {
        color: ManaColor,
    },
    ManaTapChime {
        color: ManaColor,
    },
    SpellCastWhoosh {
        mv: u16,
        instant: bool,
    },
    CounterspellShatter,
    CommanderSummonFanfare {
        hsr_path: HsrPath,
    },
    CombatImpact {
        damage: u32,
        trample: bool,
        lethal: bool,
    },
    BoardWipeShockwave,
    BossPhaseTransition {
        boss_id: String,
        phase_index: u8,
        ost_stem: String,
    },
    RaccoonBetrayalSiren,
    TurnStartChime,
    PriorityWarningTick,
    VictoryFanfare,
    DefeatStinger,
}

impl TabletopAudioEvent {
    /// Returns the coalescing kind discriminant.
    #[must_use]
    pub const fn kind(&self) -> EventKind {
        match self {
            Self::CardHoverRustle => EventKind::CardHoverRustle,
            Self::HandFanFlick => EventKind::HandFanFlick,
            Self::LandDropThud { .. } => EventKind::LandDropThud,
            Self::ManaTapChime { .. } => EventKind::ManaTapChime,
            Self::SpellCastWhoosh { .. } => EventKind::SpellCastWhoosh,
            Self::CounterspellShatter => EventKind::CounterspellShatter,
            Self::CommanderSummonFanfare { .. } => EventKind::CommanderSummonFanfare,
            Self::CombatImpact { .. } => EventKind::CombatImpact,
            Self::BoardWipeShockwave => EventKind::BoardWipeShockwave,
            Self::BossPhaseTransition { .. } => EventKind::BossPhaseTransition,
            Self::RaccoonBetrayalSiren => EventKind::RaccoonBetrayalSiren,
            Self::TurnStartChime => EventKind::TurnStartChime,
            Self::PriorityWarningTick => EventKind::PriorityWarningTick,
            Self::VictoryFanfare => EventKind::VictoryFanfare,
            Self::DefeatStinger => EventKind::DefeatStinger,
        }
    }

    /// Returns the strict voice preemption priority for this event.
    #[must_use]
    pub const fn priority(&self) -> VoicePriority {
        match self {
            Self::CardHoverRustle | Self::HandFanFlick | Self::PriorityWarningTick => {
                VoicePriority::Low
            }
            Self::LandDropThud { .. } | Self::ManaTapChime { .. } | Self::TurnStartChime => {
                VoicePriority::Normal
            }
            Self::SpellCastWhoosh { mv, .. } => {
                if *mv >= 6 {
                    VoicePriority::High
                } else {
                    VoicePriority::Normal
                }
            }
            Self::CounterspellShatter => VoicePriority::High,
            Self::CombatImpact { lethal, .. } => {
                if *lethal {
                    VoicePriority::Critical
                } else {
                    VoicePriority::High
                }
            }
            Self::CommanderSummonFanfare { .. }
            | Self::BoardWipeShockwave
            | Self::BossPhaseTransition { .. }
            | Self::RaccoonBetrayalSiren
            | Self::VictoryFanfare
            | Self::DefeatStinger => VoicePriority::Critical,
        }
    }

    /// Resolves base MIDI note, base millihertz frequency, and cue tag.
    #[must_use]
    pub fn pitch_and_cue(&self) -> (u8, u32, String) {
        match self {
            Self::CardHoverRustle => (72, 523_251, "foley.card.hover".to_owned()),
            Self::HandFanFlick => (67, 391_995, "foley.hand.fan".to_owned()),
            Self::LandDropThud { color } => {
                let p = color.pitch_profile();
                let low_hz = (p.freq_millihz / 2).max(55_000);
                (
                    p.base_midi_note.saturating_sub(12),
                    low_hz,
                    format!("foley.land.drop.{}", color.as_str()),
                )
            }
            Self::ManaTapChime { color } => {
                let p = color.pitch_profile();
                (
                    p.base_midi_note,
                    p.freq_millihz,
                    format!("chime.mana.tap.{}", color.as_str()),
                )
            }
            Self::SpellCastWhoosh { mv, instant } => {
                let semi = u8::try_from((*mv).min(12)).unwrap_or(12);
                let base_hz = transpose_millihz(261_626, semi);
                let speed = if *instant { "instant" } else { "sorcery" };
                (
                    60u8.saturating_add(semi),
                    base_hz,
                    format!("sfx.spell.cast.{speed}.mv{mv}"),
                )
            }
            Self::CounterspellShatter => (79, 783_991, "sfx.counterspell.shatter".to_owned()),
            Self::CommanderSummonFanfare { hsr_path } => {
                let root = hsr_path.root_midi_note();
                let semi = root.saturating_sub(45);
                (
                    root,
                    transpose_millihz(110_000, semi),
                    hsr_path.fanfare_motif_id().to_owned(),
                )
            }
            Self::CombatImpact {
                damage,
                trample,
                lethal,
            } => {
                let tag = if *lethal {
                    "sfx.combat.impact.lethal"
                } else if *trample {
                    "sfx.combat.impact.trample"
                } else {
                    "sfx.combat.impact.hit"
                };
                let down = u8::try_from((*damage / 4).min(12)).unwrap_or(12);
                let note = 56u8.saturating_sub(down);
                let hz = transpose_millihz(110_000, note.saturating_sub(45));
                (note, hz, tag.to_owned())
            }
            Self::BoardWipeShockwave => (36, 65_406, "sfx.board_wipe.shockwave".to_owned()),
            Self::BossPhaseTransition {
                boss_id,
                phase_index,
                ost_stem,
            } => (
                48,
                130_813,
                format!("bgm.boss.{boss_id}.phase{phase_index}.{ost_stem}"),
            ),
            Self::RaccoonBetrayalSiren => (74, 587_330, "stinger.raccoon.betrayal".to_owned()),
            Self::TurnStartChime => (69, 440_000, "chime.turn.start".to_owned()),
            Self::PriorityWarningTick => (84, 1_046_502, "sfx.priority.tick".to_owned()),
            Self::VictoryFanfare => (72, 523_251, "stinger.match.victory".to_owned()),
            Self::DefeatStinger => (41, 87_307, "stinger.match.defeat".to_owned()),
        }
    }

    /// Base gain in basis points prior to master scaling and crescendo boost.
    #[must_use]
    pub const fn base_gain_bps(&self) -> u16 {
        match self {
            Self::CardHoverRustle | Self::PriorityWarningTick => 3_000,
            Self::HandFanFlick => 4_200,
            Self::LandDropThud { .. } => 6_500,
            Self::ManaTapChime { .. } => 6_800,
            Self::TurnStartChime => 7_000,
            Self::SpellCastWhoosh { mv, .. } => {
                let extra = if *mv >= 6 { 1_200 } else { 0 };
                6_200 + extra
            }
            Self::CounterspellShatter => 8_600,
            Self::CombatImpact { lethal, .. } => {
                if *lethal {
                    9_800
                } else {
                    8_400
                }
            }
            Self::CommanderSummonFanfare { .. }
            | Self::BossPhaseTransition { .. }
            | Self::RaccoonBetrayalSiren
            | Self::BoardWipeShockwave
            | Self::VictoryFanfare
            | Self::DefeatStinger => 9_500,
        }
    }
}

/// Deterministic gamepad / controller / mobile rumble pulse envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HapticPulse {
    /// Low-frequency motor rumble intensity (`0..=10_000`).
    pub low_freq_bps: u16,
    /// High-frequency motor rumble intensity (`0..=10_000`).
    pub high_freq_bps: u16,
    /// Pulse duration in milliseconds.
    pub duration_ms: u32,
}

/// Accessibility and user-facing volume/haptics preferences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessibilityConfig {
    /// Softens rumble intensity and shortens durations for motion/tactile comfort.
    pub reduced_haptics: bool,
    /// Mutes both audio voice allocation and haptic output.
    pub muted: bool,
    /// User haptic gain multiplier (`0..=10_000`).
    pub haptic_intensity_bps: u16,
    /// Master audio gain multiplier (`0..=10_000`).
    pub master_volume_bps: u16,
}

impl Default for AccessibilityConfig {
    fn default() -> Self {
        Self {
            reduced_haptics: false,
            muted: false,
            haptic_intensity_bps: BPS_SCALE,
            master_volume_bps: BPS_SCALE,
        }
    }
}

/// Configuration for [`crate::TabletopAudioHapticsDirector`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectorConfig {
    pub max_simultaneous_voices: usize,
    pub coalesce_window_override_ms: Option<u32>,
    pub max_crescendo_semitones: u8,
    pub duck_attack_ms: u32,
    pub duck_release_ms: u32,
    pub commander_duck_bps: u16,
    pub boss_transition_duck_bps: u16,
    pub siren_duck_bps: u16,
    pub board_wipe_duck_bps: u16,
    pub ost_crossfade_ms: u32,
    pub accessibility: AccessibilityConfig,
}

impl Default for DirectorConfig {
    fn default() -> Self {
        Self {
            max_simultaneous_voices: DEFAULT_MAX_SIMULTANEOUS_VOICES,
            coalesce_window_override_ms: None,
            max_crescendo_semitones: 18,
            duck_attack_ms: 120,
            duck_release_ms: 450,
            commander_duck_bps: 3_500,
            boss_transition_duck_bps: 2_500,
            siren_duck_bps: 2_000,
            board_wipe_duck_bps: 3_000,
            ost_crossfade_ms: 1_200,
            accessibility: AccessibilityConfig::default(),
        }
    }
}

/// Live active voice tracked by the priority-throttled governor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceState {
    pub voice_id: u64,
    pub kind: EventKind,
    pub bus: AudioBus,
    pub priority: VoicePriority,
    pub started_ms: u64,
    pub last_trigger_ms: u64,
    pub ends_ms: u64,
    pub base_midi_note: u8,
    pub base_freq_millihz: u32,
    pub pitch_freq_millihz: u32,
    pub crescendo_semitones: u8,
    pub gain_bps: u16,
    pub coalesce_count: u32,
    pub cue_tag: String,
}

/// Reason an event did not spawn or coalesce into a voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ThrottleReason {
    VoiceCapReached,
    Muted,
}

/// Result of attempting to schedule an audio event through the voice governor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoiceOutcome {
    Played {
        voice_id: u64,
        preempted_voice_id: Option<u64>,
    },
    Coalesced {
        voice_id: u64,
        coalesce_count: u32,
        crescendo_semitones: u8,
    },
    Throttled {
        reason: ThrottleReason,
    },
}

/// Reason background music ducking is currently active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DuckReason {
    CommanderFanfare,
    BossPhaseTransition,
    BetrayalSiren,
    BoardWipe,
    Victory,
    Defeat,
}

/// Pure-integer envelope tracking BGM music ducking gain (`0..=10_000` bps).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuckEnvelopeState {
    pub current_bgm_gain_bps: u16,
    pub target_bgm_gain_bps: u16,
    pub active_reason: Option<DuckReason>,
    pub hold_until_ms: u64,
}

impl Default for DuckEnvelopeState {
    fn default() -> Self {
        Self {
            current_bgm_gain_bps: BPS_SCALE,
            target_bgm_gain_bps: BPS_SCALE,
            active_reason: None,
            hold_until_ms: 0,
        }
    }
}

/// Active HOYO-MiX OST stem crossfade state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OstCrossfadeState {
    pub from_stem: Option<String>,
    pub to_stem: String,
    pub boss_id: String,
    pub phase_index: u8,
    pub started_ms: u64,
    pub duration_ms: u32,
    pub progress_bps: u16,
    pub from_gain_bps: u16,
    pub to_gain_bps: u16,
}

/// Per-event dispatch result returned to the audio backend, VFX layer, and telemetry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventDispatchReport {
    pub timestamp_ms: u64,
    pub kind: EventKind,
    pub priority: VoicePriority,
    pub outcome: VoiceOutcome,
    pub haptic: Option<HapticPulse>,
    pub bgm_duck_bps: u16,
    pub active_voices: usize,
    pub cue_tag: String,
}

/// Immutable snapshot of the director's live state and deterministic digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectorSnapshot {
    pub now_ms: u64,
    pub active_voices: Vec<VoiceState>,
    pub max_simultaneous_voices: usize,
    pub peak_active_voices: usize,
    pub total_events_received: u64,
    pub total_played: u64,
    pub total_coalesced: u64,
    pub total_preempted: u64,
    pub total_throttled: u64,
    pub total_haptics_emitted: u64,
    pub bgm_duck_bps: u16,
    pub active_ost_stem: Option<String>,
    pub ost_crossfade: Option<OstCrossfadeState>,
    pub digest_fnv1a64: u64,
}

/// Compact summary helper for MCP/CLI inspection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioHapticsShowcase {
    pub scenario: String,
    pub events_processed: u64,
    pub played_voices: u64,
    pub coalesced_voices: u64,
    pub preempted_voices: u64,
    pub throttled_voices: u64,
    pub peak_active_voices: usize,
    pub max_simultaneous_voices: usize,
    pub haptic_pulses_emitted: u64,
    pub min_bgm_duck_bps: u16,
    pub active_ost_stem: Option<String>,
    pub digest_fnv1a64: u64,
}
