//! HOYO-MiX 3-layer dynamic intensity transitions (`Exploration -> Skirmish -> BossPhase2 / Betrayal`)
//! paired with all six planetary destination soundtrack profiles and spoiler-safe
//! Aeon Aha commercial narrator cue hooks.

use std::f32::consts::TAU;

use ef_audio_director::{
    CANONICAL_NARRATOR_FALLBACK_ID, CombatMusicDirector, DEFAULT_DUCK_ATTENUATION_DB,
    DistributionProfile, MusicCueEvent, MusicState, WorldAlbum,
};
use serde::{Deserialize, Serialize};

use crate::error::AudioPlaybackError;
use crate::mixer::{
    DEFAULT_CHANNELS, encode_wav_pcm_s16le, equal_power_crossfade_gains, fnv1a_bytes,
    soft_knee_limit,
};

/// Total canonical planetary soundtrack destinations matching Solari lighting presets.
pub const PLANETARY_SOUNDTRACK_COUNT: usize = 6;

/// Canonical spoiler-safe persona label for the frame narrator.
pub const FRAME_NARRATOR_PERSONA_LABEL: &str = "aeon_aha_frame_narrator";

/// Six planetary soundtrack profiles aligned 1:1 with Solari destination lighting presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanetarySoundtrackProfile {
    /// Herta Space Station synth ambient & sci-fi pulse suite.
    HertaSpaceStation,
    /// Belobog Eternal Freeze glacial brass & ember strings suite.
    BelobogEternalFreeze,
    /// Xianzhou Luofu silk-and-percussion fleet suite.
    XianzhouLuofu,
    /// Penacony Dreamscape jazz & neon orchestral suite.
    PenaconyDreamscape,
    /// Amphoreus Dawn mythic choral & lyre epic suite.
    AmphoreusDawn,
    /// Astral Express Cosmos cabin warmth & cosmic rail suite.
    AstralExpressCosmos,
}

impl PlanetarySoundtrackProfile {
    /// All six planetary soundtrack profiles in canonical order.
    pub const ALL: [Self; PLANETARY_SOUNDTRACK_COUNT] = [
        Self::HertaSpaceStation,
        Self::BelobogEternalFreeze,
        Self::XianzhouLuofu,
        Self::PenaconyDreamscape,
        Self::AmphoreusDawn,
        Self::AstralExpressCosmos,
    ];

    /// Pure-ASCII snake_case destination identifier.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "herta_space_station",
            Self::BelobogEternalFreeze => "belobog_eternal_freeze",
            Self::XianzhouLuofu => "xianzhou_luofu",
            Self::PenaconyDreamscape => "penacony_dreamscape",
            Self::AmphoreusDawn => "amphoreus_dawn",
            Self::AstralExpressCosmos => "astral_express_cosmos",
        }
    }

    /// Pure-ASCII short album/stem code.
    #[must_use]
    pub const fn profile_code(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "hss",
            Self::BelobogEternalFreeze => "jvi",
            Self::XianzhouLuofu => "xlu",
            Self::PenaconyDreamscape => "pnc",
            Self::AmphoreusDawn => "amp",
            Self::AstralExpressCosmos => "cos",
        }
    }

    /// Maps this profile onto the closest `ef_audio_director::WorldAlbum`.
    #[must_use]
    pub const fn world_album(self) -> WorldAlbum {
        match self {
            Self::HertaSpaceStation | Self::AstralExpressCosmos => WorldAlbum::Hss,
            Self::BelobogEternalFreeze => WorldAlbum::Jvi,
            Self::XianzhouLuofu => WorldAlbum::Xlu,
            Self::PenaconyDreamscape => WorldAlbum::Pnc,
            Self::AmphoreusDawn => WorldAlbum::Amp,
        }
    }

    /// Ordered 3-layer stem identifiers: `[exploration, skirmish, climax]`.
    #[must_use]
    pub fn three_layer_stem_ids(self) -> [String; 3] {
        let code = self.profile_code();
        [
            format!("ost.{code}.layer1_exploration"),
            format!("ost.{code}.layer2_skirmish"),
            format!("ost.{code}.layer3_climax"),
        ]
    }
}

/// Three-layer dynamic HOYO-MiX intensity states including PvPvE Betrayal escalation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DynamicIntensityTier {
    /// Layer 1: sparse exploration bed.
    Exploration,
    /// Layer 2: active combat percussion & harmonic drive.
    Skirmish,
    /// Layer 3: orchestral boss phase 2 climax.
    BossPhase2,
    /// Layer 3 variant: dramatic heel-turn betrayal escalation.
    Betrayal,
}

impl DynamicIntensityTier {
    /// All supported dynamic intensity tiers in escalation order.
    pub const ALL: [Self; 4] = [
        Self::Exploration,
        Self::Skirmish,
        Self::BossPhase2,
        Self::Betrayal,
    ];

    /// Pure-ASCII snake_case tier identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Exploration => "exploration",
            Self::Skirmish => "skirmish",
            Self::BossPhase2 => "boss_phase_2",
            Self::Betrayal => "betrayal",
        }
    }

    /// Zero-based stem layer index (`0`, `1`, or `2`).
    #[must_use]
    pub const fn layer_index(self) -> usize {
        match self {
            Self::Exploration => 0,
            Self::Skirmish => 1,
            Self::BossPhase2 | Self::Betrayal => 2,
        }
    }

    /// Maps this tier onto `ef_audio_director::MusicState`.
    #[must_use]
    pub const fn to_music_state(self) -> MusicState {
        match self {
            Self::Exploration => MusicState::ExplorationAmbient,
            Self::Skirmish => MusicState::CombatEscalation,
            Self::BossPhase2 => MusicState::BossPhaseTwoTransition,
            Self::Betrayal => MusicState::StackTension,
        }
    }

    /// Target normalized 3-layer stem gains `[exploration, skirmish, climax]`.
    ///
    /// Under `reduced_motion`, climax peak gain is softly capped at `0.85`.
    #[must_use]
    pub fn target_stem_gains(self, reduced_motion: bool) -> [f32; 3] {
        let raw = match self {
            Self::Exploration => [1.0, 0.0, 0.0],
            Self::Skirmish => [0.35, 0.94, 0.0],
            Self::BossPhase2 => [0.15, 0.45, 0.88],
            Self::Betrayal => [0.08, 0.52, 0.85],
        };
        if reduced_motion {
            [raw[0], raw[1].min(0.82), raw[2].min(0.75)]
        } else {
            raw
        }
    }

    /// Crossfade duration in milliseconds when entering this tier.
    #[must_use]
    pub const fn crossfade_ms(self, reduced_motion: bool) -> u32 {
        match (self, reduced_motion) {
            (Self::Exploration, false) => 1_200,
            (Self::Exploration, true) => 1_500,
            (Self::Skirmish, false) => 750,
            (Self::Skirmish, true) => 1_100,
            (Self::BossPhase2, false) => 450,
            (Self::BossPhase2, true) => 950,
            (Self::Betrayal, false) => 350,
            (Self::Betrayal, true) => 900,
        }
    }

    /// Beat-drop silence duration in milliseconds before entering climax (`0` under reduced motion).
    #[must_use]
    pub const fn beat_drop_silence_ms(self, reduced_motion: bool) -> u32 {
        if reduced_motion {
            return 0;
        }
        match self {
            Self::Exploration | Self::Skirmish => 0,
            Self::BossPhase2 => 220,
            Self::Betrayal => 300,
        }
    }
}

/// Snapshot of active gains across all three HOYO-MiX intensity stem layers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreeLayerStemMix {
    /// Layer 1 (Exploration) linear gain in `[0.0, 1.0]`.
    pub exploration_gain: f32,
    /// Layer 2 (Skirmish) linear gain in `[0.0, 1.0]`.
    pub skirmish_gain: f32,
    /// Layer 3 (BossPhase2 / Betrayal climax) linear gain in `[0.0, 1.0]`.
    pub climax_gain: f32,
    /// Stem identifiers aligned to `[exploration, skirmish, climax]`.
    pub stem_ids: [String; 3],
    /// Currently targeted intensity tier.
    pub active_tier: DynamicIntensityTier,
    /// Music bus ducking attenuation in dB during narrator callouts.
    pub ducking_db: f32,
    /// Whether reduced-motion calm audio shaping is active.
    pub reduced_motion_calm: bool,
}

impl ThreeLayerStemMix {
    /// Constructs a canonical 3-layer mix snapshot for `destination` and `tier`.
    #[must_use]
    pub fn for_tier(
        destination: PlanetarySoundtrackProfile,
        tier: DynamicIntensityTier,
        reduced_motion: bool,
    ) -> Self {
        let [exploration_gain, skirmish_gain, climax_gain] = tier.target_stem_gains(reduced_motion);
        Self {
            exploration_gain,
            skirmish_gain,
            climax_gain,
            stem_ids: destination.three_layer_stem_ids(),
            active_tier: tier,
            ducking_db: DEFAULT_DUCK_ATTENUATION_DB,
            reduced_motion_calm: reduced_motion,
        }
    }
}

/// Commercial-safe Aeon Aha frame narrator cue hook triggered on intensity transitions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AhaNarratorCueHook {
    /// Pure-ASCII cue identifier.
    pub cue_id: String,
    /// Destination soundtrack profile.
    pub destination: PlanetarySoundtrackProfile,
    /// Intensity tier that triggered this callout.
    pub intensity: DynamicIntensityTier,
    /// Resolved voice UUID (always [`CANONICAL_NARRATOR_FALLBACK_ID`] in `Commercial`).
    pub voice_id: String,
    /// `true` when the commercial narrator fallback substituted a non-commercial/unknown ID.
    pub fallback_applied: bool,
    /// Spoiler-safe frame narrator persona label.
    pub persona_label: String,
    /// Pure-ASCII, spoiler-safe wry callout line.
    pub callout_line: String,
    /// Music bus ducking attenuation applied while speaking (`-6.0 dB`).
    pub duck_db: f32,
}

/// Emitted record describing a single dynamic HOYO-MiX intensity transition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DynamicIntensityTransition {
    /// Previous intensity tier.
    pub from: DynamicIntensityTier,
    /// Target intensity tier.
    pub to: DynamicIntensityTier,
    /// Active planetary soundtrack profile.
    pub destination: PlanetarySoundtrackProfile,
    /// Monotonic transition timestamp in milliseconds.
    pub transition_ms: u64,
    /// Equal-power crossfade duration in milliseconds.
    pub crossfade_duration_ms: u32,
    /// Optional beat-drop silence duration (`0` under reduced motion).
    pub beat_drop_silence_ms: u32,
    /// Equal-power gain pair at transition start (`t = 0.0`).
    pub equal_power_start: (f32, f32),
    /// Equal-power gain pair at transition end (`t = 1.0`).
    pub equal_power_end: (f32, f32),
    /// Emitted `CombatMusicDirector` events for this transition.
    pub music_events: Vec<MusicCueEvent>,
    /// Target 3-layer stem gains after transition settles.
    pub stem_mix: ThreeLayerStemMix,
    /// Optional Aeon Aha commercial narrator cue hook.
    pub narrator_cue: Option<AhaNarratorCueHook>,
}

/// Checks that `text` is printable ASCII (no control chars) and free of the
/// early-volume forbidden narrator name.
#[must_use]
pub fn is_spoiler_safe_ascii(text: &str) -> bool {
    if !text.is_ascii() || text.bytes().any(|b| b.is_ascii_control()) {
        return false;
    }
    let forbidden = String::from_utf8(vec![b'n', b'i', b'h', b'i', b'l', b'u', b'x'])
        .expect("static ascii bytes");
    !text.to_ascii_lowercase().contains(&forbidden)
}

/// Resolves an Aeon Aha narrator cue hook enforcing `CANONICAL_NARRATOR_FALLBACK_ID`
/// under [`DistributionProfile::Commercial`] and strict spoiler/ASCII hygiene.
pub fn resolve_aha_narrator_cue(
    destination: PlanetarySoundtrackProfile,
    intensity: DynamicIntensityTier,
    profile: DistributionProfile,
    requested_voice_id: Option<&str>,
) -> Result<AhaNarratorCueHook, AudioPlaybackError> {
    let (voice_id, fallback_applied) = match profile {
        DistributionProfile::Commercial => match requested_voice_id {
            Some(id) if id.trim() == CANONICAL_NARRATOR_FALLBACK_ID => {
                (CANONICAL_NARRATOR_FALLBACK_ID.to_owned(), false)
            }
            _ => (CANONICAL_NARRATOR_FALLBACK_ID.to_owned(), true),
        },
        DistributionProfile::NonCommercial => match requested_voice_id {
            Some(id) if !id.trim().is_empty() => (id.trim().to_owned(), false),
            _ => (CANONICAL_NARRATOR_FALLBACK_ID.to_owned(), true),
        },
    };

    let cue_id = format!("aha.{}.{}", destination.profile_code(), intensity.as_str());
    let callout_line = default_aha_callout_line(destination, intensity).to_owned();
    if !is_spoiler_safe_ascii(&cue_id)
        || !is_spoiler_safe_ascii(&callout_line)
        || !is_spoiler_safe_ascii(&voice_id)
    {
        return Err(AudioPlaybackError::CommercialGateBlocked {
            blocked_count: 1,
            blocked_ids: cue_id,
        });
    }

    Ok(AhaNarratorCueHook {
        cue_id,
        destination,
        intensity,
        voice_id,
        fallback_applied,
        persona_label: FRAME_NARRATOR_PERSONA_LABEL.to_owned(),
        callout_line,
        duck_db: DEFAULT_DUCK_ATTENUATION_DB,
    })
}

/// Validates an [`AhaNarratorCueHook`] against distribution, ASCII, and Spoiler Firewall rules.
#[must_use]
pub fn is_aha_narrator_hook_valid(hook: &AhaNarratorCueHook, profile: DistributionProfile) -> bool {
    let ascii_and_clean = is_spoiler_safe_ascii(&hook.cue_id)
        && is_spoiler_safe_ascii(&hook.voice_id)
        && is_spoiler_safe_ascii(&hook.persona_label)
        && is_spoiler_safe_ascii(&hook.callout_line)
        && hook.duck_db.is_finite()
        && hook.duck_db <= 0.0;
    if !ascii_and_clean {
        return false;
    }
    if profile == DistributionProfile::Commercial {
        return hook.voice_id == CANONICAL_NARRATOR_FALLBACK_ID;
    }
    !hook.voice_id.trim().is_empty()
}

const fn default_aha_callout_line(
    destination: PlanetarySoundtrackProfile,
    intensity: DynamicIntensityTier,
) -> &'static str {
    match (destination, intensity) {
        (PlanetarySoundtrackProfile::HertaSpaceStation, DynamicIntensityTier::Exploration) => {
            "Glass corridors hum politely while science prepares a small disaster."
        }
        (PlanetarySoundtrackProfile::HertaSpaceStation, DynamicIntensityTier::Skirmish) => {
            "Alarm bells ring in crisp lab acoustics. Try not to break the curios."
        }
        (PlanetarySoundtrackProfile::HertaSpaceStation, DynamicIntensityTier::BossPhase2) => {
            "The star-eater wakes up early. Cue the brass section."
        }
        (PlanetarySoundtrackProfile::HertaSpaceStation, DynamicIntensityTier::Betrayal) => {
            "Someone just swapped the lab keycard for a knife. How delightfully unscientific."
        }
        (PlanetarySoundtrackProfile::BelobogEternalFreeze, DynamicIntensityTier::Exploration) => {
            "Snow falls evenly over the iron wall while secrets thaw underneath."
        }
        (PlanetarySoundtrackProfile::BelobogEternalFreeze, DynamicIntensityTier::Skirmish) => {
            "Lantern light flashes against frost and steel. Keep your footing."
        }
        (PlanetarySoundtrackProfile::BelobogEternalFreeze, DynamicIntensityTier::BossPhase2) => {
            "Even the glacier remembers how to roar when the second bell tolls."
        }
        (PlanetarySoundtrackProfile::BelobogEternalFreeze, DynamicIntensityTier::Betrayal) => {
            "A friend pockets the bounty right beside the heater. Cold move."
        }
        (PlanetarySoundtrackProfile::XianzhouLuofu, DynamicIntensityTier::Exploration) => {
            "Jade eaves sway calmly above ten thousand years of paperwork."
        }
        (PlanetarySoundtrackProfile::XianzhouLuofu, DynamicIntensityTier::Skirmish) => {
            "Drums answer swords along the dock. Graceful chaos begins."
        }
        (PlanetarySoundtrackProfile::XianzhouLuofu, DynamicIntensityTier::BossPhase2) => {
            "Sky-splitting thunder arrives on schedule. Mind the rafters."
        }
        (PlanetarySoundtrackProfile::XianzhouLuofu, DynamicIntensityTier::Betrayal) => {
            "An ally flips their seal mid-banquet. Aha approves the timing."
        }
        (PlanetarySoundtrackProfile::PenaconyDreamscape, DynamicIntensityTier::Exploration) => {
            "Neon fizz promises sweet dreams and suspiciously fine print."
        }
        (PlanetarySoundtrackProfile::PenaconyDreamscape, DynamicIntensityTier::Skirmish) => {
            "The marquee lights sharpen into spotlights. Dance faster."
        }
        (PlanetarySoundtrackProfile::PenaconyDreamscape, DynamicIntensityTier::BossPhase2) => {
            "Encore time! The dreamscape drops its velvet curtain."
        }
        (PlanetarySoundtrackProfile::PenaconyDreamscape, DynamicIntensityTier::Betrayal) => {
            "Double-crossed under a champagne sky. Nobody checks the bill twice."
        }
        (PlanetarySoundtrackProfile::AmphoreusDawn, DynamicIntensityTier::Exploration) => {
            "Morning hits marble pillars like a line waiting for a hero."
        }
        (PlanetarySoundtrackProfile::AmphoreusDawn, DynamicIntensityTier::Skirmish) => {
            "Lyre strings tighten as bronze shields meet the first charge."
        }
        (PlanetarySoundtrackProfile::AmphoreusDawn, DynamicIntensityTier::BossPhase2) => {
            "The chorus swells past dawn. Legends rarely stay quiet."
        }
        (PlanetarySoundtrackProfile::AmphoreusDawn, DynamicIntensityTier::Betrayal) => {
            "An oath snaps cleanly before sunrise. What a tragic plot twist."
        }
        (PlanetarySoundtrackProfile::AstralExpressCosmos, DynamicIntensityTier::Exploration) => {
            "Coffee steams in brass cups while starlight drifts past the rail."
        }
        (PlanetarySoundtrackProfile::AstralExpressCosmos, DynamicIntensityTier::Skirmish) => {
            "Brace the parlour car! Turbulence brought uninvited guests."
        }
        (PlanetarySoundtrackProfile::AstralExpressCosmos, DynamicIntensityTier::BossPhase2) => {
            "Full steam past the horizon. Everybody grab a seat."
        }
        (PlanetarySoundtrackProfile::AstralExpressCosmos, DynamicIntensityTier::Betrayal) => {
            "Who hid the Express ticket and doubled the bounty? Encore!"
        }
    }
}

/// Deterministic HOYO-MiX 3-layer intensity transition director.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DynamicIntensityDirector {
    destination: PlanetarySoundtrackProfile,
    current_tier: DynamicIntensityTier,
    reduced_motion: bool,
    distribution_profile: DistributionProfile,
    music_director: CombatMusicDirector,
    elapsed_ms: u64,
    history: Vec<DynamicIntensityTransition>,
}

impl DynamicIntensityDirector {
    /// Constructs a director initialized at [`DynamicIntensityTier::Exploration`].
    #[must_use]
    pub fn new(
        destination: PlanetarySoundtrackProfile,
        distribution_profile: DistributionProfile,
        reduced_motion: bool,
    ) -> Self {
        let music_director = CombatMusicDirector::from_album(
            destination.world_album(),
            DynamicIntensityTier::Exploration.to_music_state(),
        );
        Self {
            destination,
            current_tier: DynamicIntensityTier::Exploration,
            reduced_motion,
            distribution_profile,
            music_director,
            elapsed_ms: 0,
            history: Vec::new(),
        }
    }

    /// Active planetary soundtrack profile.
    #[must_use]
    pub const fn destination(&self) -> PlanetarySoundtrackProfile {
        self.destination
    }

    /// Current dynamic intensity tier.
    #[must_use]
    pub const fn current_tier(&self) -> DynamicIntensityTier {
        self.current_tier
    }

    /// Whether reduced-motion calm audio shaping is active.
    #[must_use]
    pub const fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// Active licensing distribution profile.
    #[must_use]
    pub const fn distribution_profile(&self) -> DistributionProfile {
        self.distribution_profile
    }

    /// Transition history recorded by this director.
    #[must_use]
    pub fn history(&self) -> &[DynamicIntensityTransition] {
        &self.history
    }

    /// Toggles reduced-motion calm audio shaping.
    pub fn set_reduced_motion(&mut self, reduced_motion: bool) {
        self.reduced_motion = reduced_motion;
    }

    /// Switches the active planetary destination soundtrack profile.
    pub fn set_destination(&mut self, destination: PlanetarySoundtrackProfile) {
        self.destination = destination;
        self.music_director = CombatMusicDirector::from_album(
            destination.world_album(),
            self.current_tier.to_music_state(),
        );
    }

    /// Returns the active 3-layer stem mix snapshot.
    #[must_use]
    pub fn current_stem_mix(&self) -> ThreeLayerStemMix {
        ThreeLayerStemMix::for_tier(self.destination, self.current_tier, self.reduced_motion)
    }

    /// Executes a dynamic transition to `target`, emitting `CombatMusicDirector` cues
    /// and optionally resolving a spoiler-safe Aeon Aha narrator cue hook.
    pub fn transition_to(
        &mut self,
        target: DynamicIntensityTier,
        trigger_narrator_callout: bool,
        requested_voice_id: Option<&str>,
    ) -> Result<DynamicIntensityTransition, AudioPlaybackError> {
        let from = self.current_tier;
        let crossfade_duration_ms = target.crossfade_ms(self.reduced_motion);
        let beat_drop_silence_ms = target.beat_drop_silence_ms(self.reduced_motion);
        let transition_ms = self.elapsed_ms;
        self.elapsed_ms = self
            .elapsed_ms
            .saturating_add(u64::from(crossfade_duration_ms));
        self.music_director
            .advance_ms(u64::from(crossfade_duration_ms));

        let mut music_events = self
            .music_director
            .transition_to(target.to_music_state(), !self.reduced_motion);
        if target == DynamicIntensityTier::Betrayal && from != target {
            music_events.insert(
                0,
                MusicCueEvent::FireStinger {
                    cue_id: format!("stinger.{}.betrayal_turn", self.destination.profile_code()),
                },
            );
        }

        let narrator_cue = if trigger_narrator_callout {
            Some(resolve_aha_narrator_cue(
                self.destination,
                target,
                self.distribution_profile,
                requested_voice_id,
            )?)
        } else {
            None
        };

        let transition = DynamicIntensityTransition {
            from,
            to: target,
            destination: self.destination,
            transition_ms,
            crossfade_duration_ms,
            beat_drop_silence_ms,
            equal_power_start: equal_power_crossfade_gains(0.0),
            equal_power_end: equal_power_crossfade_gains(1.0),
            music_events,
            stem_mix: ThreeLayerStemMix::for_tier(self.destination, target, self.reduced_motion),
            narrator_cue,
        };
        self.current_tier = target;
        self.history.push(transition.clone());
        Ok(transition)
    }
}

/// Renders a deterministic 3-layer equal-power crossfade stereo PCM S16LE RIFF/WAV buffer.
pub fn render_intensity_crossfade_wav(
    from_mix: &ThreeLayerStemMix,
    to_mix: &ThreeLayerStemMix,
    duration_ms: u32,
    sample_rate_hz: u32,
) -> Result<(Vec<u8>, u64, f32), AudioPlaybackError> {
    if duration_ms == 0 || !(8_000..=96_000).contains(&sample_rate_hz) {
        return Err(AudioPlaybackError::InvalidMixerConfig {
            reason: "intensity crossfade duration must be > 0 and sample_rate_hz in [8000, 96000]"
                .to_owned(),
        });
    }
    let frame_count =
        (((u64::from(duration_ms) * u64::from(sample_rate_hz)) / 1_000) as usize).max(1);
    let mut pcm_i16 = Vec::with_capacity(frame_count * 2);
    let mut peak = 0.0_f32;

    for frame in 0..frame_count {
        let t = frame as f32 / frame_count.max(1) as f32;
        let (g_from, g_to) = equal_power_crossfade_gains(t);
        let exp_g = from_mix.exploration_gain * g_from + to_mix.exploration_gain * g_to;
        let ski_g = from_mix.skirmish_gain * g_from + to_mix.skirmish_gain * g_to;
        let cli_g = from_mix.climax_gain * g_from + to_mix.climax_gain * g_to;

        let t_sec = frame as f32 / sample_rate_hz as f32;
        let layer1 = 0.16 * (TAU * 130.81 * t_sec).sin();
        let layer2 = 0.18 * (TAU * 196.00 * t_sec).sin();
        let layer3_l = 0.20 * (TAU * 261.63 * t_sec).sin();
        let layer3_r = 0.20 * (TAU * 311.13 * t_sec).sin();

        let left = soft_knee_limit(layer1 * exp_g + layer2 * ski_g + layer3_l * cli_g);
        let right = soft_knee_limit(layer1 * exp_g + layer2 * ski_g + layer3_r * cli_g);
        peak = peak.max(left.abs()).max(right.abs());
        pcm_i16.push((left * f32::from(i16::MAX)).round() as i16);
        pcm_i16.push((right * f32::from(i16::MAX)).round() as i16);
    }

    let wav_bytes = encode_wav_pcm_s16le(&pcm_i16, sample_rate_hz, DEFAULT_CHANNELS)?;
    let checksum = fnv1a_bytes(&wav_bytes);
    Ok((wav_bytes, checksum, peak))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::parse_and_verify_wav_header;

    #[test]
    fn six_soundtrack_profiles_expose_three_layer_ascii_stems() {
        assert_eq!(PlanetarySoundtrackProfile::ALL.len(), 6);
        let mut codes = std::collections::BTreeSet::new();
        for profile in PlanetarySoundtrackProfile::ALL {
            assert!(profile.label().is_ascii());
            assert!(profile.profile_code().is_ascii());
            assert!(codes.insert(profile.profile_code()));
            let stems = profile.three_layer_stem_ids();
            assert_eq!(stems.len(), 3);
            assert!(stems.iter().all(|s| is_spoiler_safe_ascii(s)));
        }
    }

    #[test]
    fn intensity_progression_and_reduced_motion_shaping_are_deterministic() {
        let mut normal = DynamicIntensityDirector::new(
            PlanetarySoundtrackProfile::PenaconyDreamscape,
            DistributionProfile::Commercial,
            false,
        );
        let t_skirmish = normal
            .transition_to(DynamicIntensityTier::Skirmish, false, None)
            .expect("skirmish");
        let t_boss = normal
            .transition_to(
                DynamicIntensityTier::BossPhase2,
                true,
                Some("cloned-non-commercial-id"),
            )
            .expect("boss");
        let t_betrayal = normal
            .transition_to(DynamicIntensityTier::Betrayal, true, None)
            .expect("betrayal");

        assert_eq!(t_skirmish.from, DynamicIntensityTier::Exploration);
        assert_eq!(t_boss.from, DynamicIntensityTier::Skirmish);
        assert_eq!(t_betrayal.from, DynamicIntensityTier::BossPhase2);
        assert!(t_boss.beat_drop_silence_ms > 0);
        assert!(t_betrayal.beat_drop_silence_ms > 0);
        assert!(
            t_boss
                .music_events
                .iter()
                .any(|e| matches!(e, MusicCueEvent::FireStinger { .. }))
        );
        assert!(
            t_betrayal
                .music_events
                .iter()
                .any(|e| matches!(e, MusicCueEvent::FireStinger { .. }))
        );

        let hook = t_boss.narrator_cue.expect("narrator cue");
        assert_eq!(hook.voice_id, CANONICAL_NARRATOR_FALLBACK_ID);
        assert!(hook.fallback_applied);
        assert!(is_aha_narrator_hook_valid(
            &hook,
            DistributionProfile::Commercial
        ));

        let mut calm = DynamicIntensityDirector::new(
            PlanetarySoundtrackProfile::PenaconyDreamscape,
            DistributionProfile::Commercial,
            true,
        );
        let c_boss = calm
            .transition_to(DynamicIntensityTier::BossPhase2, true, None)
            .expect("calm boss");
        assert_eq!(c_boss.beat_drop_silence_ms, 0);
        assert!(c_boss.stem_mix.reduced_motion_calm);
        assert!(c_boss.stem_mix.climax_gain < t_boss.stem_mix.climax_gain);
        assert!(c_boss.crossfade_duration_ms > t_boss.crossfade_duration_ms);
    }

    #[test]
    fn commercial_narrator_cues_cover_all_destinations_and_tiers_without_spoilers() {
        let forbidden = String::from_utf8(vec![b'n', b'i', b'h', b'i', b'l', b'u', b'x']).unwrap();
        for dest in PlanetarySoundtrackProfile::ALL {
            for tier in DynamicIntensityTier::ALL {
                let hook = resolve_aha_narrator_cue(
                    dest,
                    tier,
                    DistributionProfile::Commercial,
                    Some("unauthorized-cloned-uuid"),
                )
                .expect("commercial narrator hook");
                assert_eq!(hook.voice_id, CANONICAL_NARRATOR_FALLBACK_ID);
                assert!(hook.fallback_applied);
                assert!(is_aha_narrator_hook_valid(
                    &hook,
                    DistributionProfile::Commercial
                ));
                let json = serde_json::to_string(&hook).expect("serialize hook");
                assert!(json.is_ascii());
                assert!(!json.to_ascii_lowercase().contains(&forbidden));
            }
        }
    }

    #[test]
    fn spoiler_guard_rejects_forbidden_term_and_non_ascii() {
        let forbidden = String::from_utf8(vec![b'N', b'i', b'h', b'i', b'l', b'u', b'x']).unwrap();
        assert!(!is_spoiler_safe_ascii(&format!("echoes of {forbidden}")));
        assert!(!is_spoiler_safe_ascii("caf\u{00e9}"));
        assert!(is_spoiler_safe_ascii(
            "Aeon Aha welcomes you to the encore."
        ));
    }

    #[test]
    fn intensity_crossfade_wav_renders_valid_stereo_pcm_without_clipping() {
        let from_mix = ThreeLayerStemMix::for_tier(
            PlanetarySoundtrackProfile::AmphoreusDawn,
            DynamicIntensityTier::Exploration,
            false,
        );
        let to_mix = ThreeLayerStemMix::for_tier(
            PlanetarySoundtrackProfile::AmphoreusDawn,
            DynamicIntensityTier::BossPhase2,
            false,
        );
        let (wav, checksum, peak) =
            render_intensity_crossfade_wav(&from_mix, &to_mix, 400, 24_000).expect("wav");
        let header = parse_and_verify_wav_header(&wav).expect("valid header");
        assert_eq!(header.sample_rate_hz, 24_000);
        assert_eq!(header.channels, 2);
        assert_eq!(header.bits_per_sample, 16);
        assert_ne!(checksum, 0);
        assert!(peak.is_finite() && peak > 0.0 && peak <= 0.98);
    }
}
