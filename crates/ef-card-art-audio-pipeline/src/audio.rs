//! HOYO-MiX OST phase-transition stem crossfades and OmniVoice/Qwen-TTS cue routing
//! with a fail-closed `Commercial` vs `NonCommercial` voice licensing gate.

use serde::{Deserialize, Serialize};

use crate::error::AssetPipelineError;

/// Canonical OmniVoice narrator fallback voice identifier.
pub const CANONICAL_NARRATOR_VOICE_ID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Human-readable label for the canonical frame narrator fallback voice.
pub const CANONICAL_NARRATOR_LABEL: &str = "Aha - Calibre Narrator";

/// Distribution profile controlling whether cloned non-commercial voices may emit directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistributionProfile {
    /// Non-commercial local/fan builds may play cloned reference voices with attribution tags.
    NonCommercial,
    /// Commercial builds fail closed on cloned voices unless backed by design prompt + narrator fallback.
    Commercial,
}

/// Synthesis or recording engine backing a voice cue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceEngine {
    /// Cloned voice derived from offline `.ogg` reference clips (`non_commercial_only`).
    WikiOggClone,
    /// Synthesized via OmniVoice design prompt (commercial-safe).
    OmniVoiceDesign,
    /// Synthesized via local Qwen-TTS model preset (commercial-safe).
    QwenTtsLocal,
    /// Rerouted to the canonical narrator fallback voice.
    CanonicalNarratorFallback,
}

/// Voice licensing and fallback metadata bound to a speaker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceLicenseSpec {
    /// Logical speaker identifier (e.g. `stelle`, `cocolia`, `narrator`).
    pub speaker_id: String,
    /// Primary synthesis or clone engine.
    pub engine: VoiceEngine,
    /// `true` when the primary voice is restricted to non-commercial distribution.
    pub non_commercial_only: bool,
    /// Required OmniVoice design prompt enabling commercial fallback synthesis.
    pub omni_voice_design_prompt: Option<String>,
    /// Required fallback voice UUID (normally [`CANONICAL_NARRATOR_VOICE_ID`]).
    pub fallback_voice_id: Option<String>,
    /// Target WAV sample rate in Hz (canonical offline standard: `24_000`).
    pub sample_rate_hz: u32,
}

/// Gameplay or narrative event driving an audio cue or stem crossfade.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AudioTriggerKind {
    /// Card cast stinger or subtle motif accent.
    CardCast {
        /// Card identifier.
        card_id: String,
    },
    /// Commander entering the battlefield.
    CommanderEntrance {
        /// Commander card identifier.
        commander_id: String,
    },
    /// Boss encounter phase transition (e.g. Phase 1 -> Phase 2 Wildfire vocal drop).
    BossPhaseTransition {
        /// Source boss phase (`>= 1`).
        from_phase: u8,
        /// Target boss phase (must be strictly greater than `from_phase`).
        to_phase: u8,
        /// Named cue motif (e.g. `wildfire_vocal_drop`).
        motif: String,
    },
    /// Frame narrator spoken line.
    NarratorLine,
    /// Match or encounter victory fanfare.
    VictoryStinger,
}

/// Audio bus assignment for OST stems and ducking coordination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StemBus {
    /// Instrumental foundation stem (strings, percussion, ambience).
    MusicBase,
    /// High-intensity rhythm or brass layer.
    MusicIntensity,
    /// Lead vocal drop layer (e.g. Wildfire chorus).
    MusicVocal,
    /// Spoken character/narrator voice bus.
    Voice,
    /// Mythic/phase-transition SFX stinger bus.
    SfxImpact,
}

/// Single OST stem track participating in a transition crossfade.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StemLayer {
    /// Stable stem identifier.
    pub stem_id: String,
    /// Local mirror asset ID supplying the stem audio payload.
    pub asset_id: String,
    /// Mixer bus assignment.
    pub bus: StemBus,
    /// Target gain in dB (`0.0` = unity, negative = attenuated).
    pub target_gain_db: f32,
    /// Whether the stem loops seamlessly.
    pub looping: bool,
}

/// Beat-synced crossfade definition between two sets of HOYO-MiX OST stems.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StemCrossfade {
    /// Unique transition identifier.
    pub transition_id: String,
    /// Event triggering this stem transition.
    pub trigger: AudioTriggerKind,
    /// Outgoing stems attenuated across `fade_out_ms`.
    pub from_stems: Vec<StemLayer>,
    /// Incoming stems raised across `fade_in_ms`.
    pub to_stems: Vec<StemLayer>,
    /// Outgoing fade duration in milliseconds.
    pub fade_out_ms: u32,
    /// Incoming fade duration in milliseconds.
    pub fade_in_ms: u32,
    /// Quantize transition start to the next musical bar boundary when `true`.
    pub beat_sync_quantize: bool,
    /// Optional delay (ms) before triggering the lead vocal drop stem.
    pub vocal_drop_offset_ms: Option<u32>,
    /// Ducking attenuation applied to base music during impact/voice (dB).
    pub ducking_db: f32,
}

/// Validated, licensing-resolved spoken voice cue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedVoiceCue {
    /// Unique cue identifier.
    pub cue_id: String,
    /// Logical speaker identifier.
    pub speaker_id: String,
    /// Trigger event associated with this cue.
    pub trigger: AudioTriggerKind,
    /// Engine originally requested by the speaker profile.
    pub requested_engine: VoiceEngine,
    /// Engine actually used after applying the [`DistributionProfile`] gate.
    pub effective_engine: VoiceEngine,
    /// Effective voice ID routed for playback or synthesis.
    pub effective_voice_id: String,
    /// Design prompt supplied when rerouted to commercial-safe synthesis.
    pub effective_design_prompt: Option<String>,
    /// `true` when the commercial gate rerouted a cloned voice to fallback.
    pub fallback_applied: bool,
    /// `true` if the resolved output remains restricted to non-commercial builds.
    pub non_commercial_only: bool,
    /// Spoken line text.
    pub text: String,
    /// Inline OmniVoice/Qwen non-verbal performance tags (e.g. `sigh`, `wry`, `whisper`).
    pub non_verbal_tags: Vec<String>,
    /// Optional local mirror asset ID for pre-rendered 24 kHz WAV playback.
    pub asset_id: Option<String>,
}

/// Complete encounter audio cue bundle ready for runtime playback or offline baking.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioCueBundle {
    /// Stable bundle identifier.
    pub bundle_id: String,
    /// Encounter or match template key.
    pub encounter_key: String,
    /// Licensing profile enforced when building this bundle.
    pub distribution_profile: DistributionProfile,
    /// Ordered stem crossfade transitions.
    pub stem_crossfades: Vec<StemCrossfade>,
    /// Licensing-resolved spoken voice cues.
    pub voice_cues: Vec<ResolvedVoiceCue>,
    /// Number of voice cues that triggered commercial fallback routing.
    pub fallback_count: usize,
    /// Global music ducking floor during active voice/mythic stingers (dB).
    pub ducking_floor_db: f32,
}

/// Parameters for building a validated boss phase-transition stem crossfade.
#[derive(Debug, Clone, PartialEq)]
pub struct BossPhaseCrossfadeSpec {
    /// Unique transition identifier.
    pub transition_id: String,
    /// Source boss phase (`>= 1`).
    pub from_phase: u8,
    /// Target boss phase (strictly greater than `from_phase`).
    pub to_phase: u8,
    /// Named cue motif (e.g. `wildfire_vocal_drop`).
    pub motif: String,
    /// Outgoing stems attenuated across `fade_out_ms`.
    pub from_stems: Vec<StemLayer>,
    /// Incoming stems raised across `fade_in_ms`.
    pub to_stems: Vec<StemLayer>,
    /// Outgoing fade duration in milliseconds.
    pub fade_out_ms: u32,
    /// Incoming fade duration in milliseconds.
    pub fade_in_ms: u32,
    /// Optional delay (ms) before triggering the lead vocal drop stem.
    pub vocal_drop_offset_ms: Option<u32>,
}

/// Validates and builds a boss phase-transition stem crossfade.
pub fn build_boss_phase_crossfade(
    spec: BossPhaseCrossfadeSpec,
) -> Result<StemCrossfade, AssetPipelineError> {
    if spec.from_phase == 0 || spec.to_phase <= spec.from_phase {
        return Err(AssetPipelineError::InvalidPhaseTransition {
            from_phase: spec.from_phase,
            to_phase: spec.to_phase,
        });
    }
    Ok(StemCrossfade {
        transition_id: spec.transition_id,
        trigger: AudioTriggerKind::BossPhaseTransition {
            from_phase: spec.from_phase,
            to_phase: spec.to_phase,
            motif: spec.motif,
        },
        from_stems: spec.from_stems,
        to_stems: spec.to_stems,
        fade_out_ms: spec.fade_out_ms,
        fade_in_ms: spec.fade_in_ms,
        beat_sync_quantize: true,
        vocal_drop_offset_ms: spec.vocal_drop_offset_ms,
        ducking_db: -6.0,
    })
}

/// Parameters for routing a single spoken cue through the voice licensing gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceCueRequest {
    /// Unique cue identifier.
    pub cue_id: String,
    /// Event trigger.
    pub trigger: AudioTriggerKind,
    /// Spoken line text.
    pub text: String,
    /// Non-verbal performance tags (e.g. `["sigh", "measured"]`).
    pub non_verbal_tags: Vec<String>,
    /// Optional local mirror WAV asset ID.
    pub asset_id: Option<String>,
}

/// Routes a spoken voice cue through the fail-closed [`DistributionProfile`] gate.
///
/// Under [`DistributionProfile::Commercial`], any voice marked `non_commercial_only` or
/// backed by [`VoiceEngine::WikiOggClone`] is blocked unless BOTH an OmniVoice
/// `omni_voice_design_prompt` AND a `fallback_voice_id` are present, in which case it
/// reroutes cleanly to [`VoiceEngine::CanonicalNarratorFallback`].
pub fn route_voice_cue(
    request: VoiceCueRequest,
    spec: &VoiceLicenseSpec,
    profile: DistributionProfile,
) -> Result<ResolvedVoiceCue, AssetPipelineError> {
    let requires_commercial_fallback =
        spec.non_commercial_only || spec.engine == VoiceEngine::WikiOggClone;

    if profile == DistributionProfile::Commercial && requires_commercial_fallback {
        let prompt = spec
            .omni_voice_design_prompt
            .as_deref()
            .filter(|s| !s.trim().is_empty());
        let fallback_id = spec
            .fallback_voice_id
            .as_deref()
            .filter(|s| !s.trim().is_empty());

        match (prompt, fallback_id) {
            (Some(design_prompt), Some(voice_id)) => Ok(ResolvedVoiceCue {
                cue_id: request.cue_id,
                speaker_id: spec.speaker_id.clone(),
                trigger: request.trigger,
                requested_engine: spec.engine,
                effective_engine: VoiceEngine::CanonicalNarratorFallback,
                effective_voice_id: voice_id.to_owned(),
                effective_design_prompt: Some(design_prompt.to_owned()),
                fallback_applied: true,
                non_commercial_only: false,
                text: request.text,
                non_verbal_tags: request.non_verbal_tags,
                asset_id: None,
            }),
            (None, _) => Err(AssetPipelineError::CommercialVoiceBlocked {
                cue_id: request.cue_id,
                speaker: spec.speaker_id.clone(),
                reason: "missing omni_voice_design_prompt for commercial fallback".to_owned(),
            }),
            (_, None) => Err(AssetPipelineError::CommercialVoiceBlocked {
                cue_id: request.cue_id,
                speaker: spec.speaker_id.clone(),
                reason: "missing fallback_voice_id for commercial fallback".to_owned(),
            }),
        }
    } else {
        let effective_voice_id = spec
            .fallback_voice_id
            .clone()
            .unwrap_or_else(|| spec.speaker_id.clone());
        Ok(ResolvedVoiceCue {
            cue_id: request.cue_id,
            speaker_id: spec.speaker_id.clone(),
            trigger: request.trigger,
            requested_engine: spec.engine,
            effective_engine: spec.engine,
            effective_voice_id,
            effective_design_prompt: spec.omni_voice_design_prompt.clone(),
            fallback_applied: false,
            non_commercial_only: spec.non_commercial_only,
            text: request.text,
            non_verbal_tags: request.non_verbal_tags,
            asset_id: request.asset_id,
        })
    }
}

/// Builds a canonical Belobog Cocolia encounter [`AudioCueBundle`] showcasing the
/// Phase 1 -> Phase 2 **Wildfire vocal drop** crossfade, commander entrance, card cast,
/// and narrator voice cues gated by `profile`.
pub fn canonical_belobog_cocolia_bundle(
    profile: DistributionProfile,
) -> Result<AudioCueBundle, AssetPipelineError> {
    let phase1_strings = StemLayer {
        stem_id: "stem.belobog.phase1.strings".to_owned(),
        asset_id: "ost.belobog.cocolia.phase1_strings".to_owned(),
        bus: StemBus::MusicBase,
        target_gain_db: -2.0,
        looping: true,
    };
    let wildfire_vocal = StemLayer {
        stem_id: "stem.belobog.phase2.wildfire_vocal".to_owned(),
        asset_id: "ost.belobog.wildfire.vocal_drop".to_owned(),
        bus: StemBus::MusicVocal,
        target_gain_db: 0.0,
        looping: true,
    };
    let phase2_rhythm = StemLayer {
        stem_id: "stem.belobog.phase2.percussion".to_owned(),
        asset_id: "ost.belobog.wildfire.vocal_drop".to_owned(),
        bus: StemBus::MusicIntensity,
        target_gain_db: -1.5,
        looping: true,
    };

    let wildfire_crossfade = build_boss_phase_crossfade(BossPhaseCrossfadeSpec {
        transition_id: "xfade.belobog.cocolia.p1_to_p2".to_owned(),
        from_phase: 1,
        to_phase: 2,
        motif: "wildfire_vocal_drop".to_owned(),
        from_stems: vec![phase1_strings],
        to_stems: vec![phase2_rhythm, wildfire_vocal],
        fade_out_ms: 850,
        fade_in_ms: 420,
        vocal_drop_offset_ms: Some(120),
    })?;

    let stelle_spec = VoiceLicenseSpec {
        speaker_id: "stelle".to_owned(),
        engine: VoiceEngine::WikiOggClone,
        non_commercial_only: true,
        omni_voice_design_prompt: Some(
            "deadpan dry alto trailblazer, steady grounded delivery".to_owned(),
        ),
        fallback_voice_id: Some(CANONICAL_NARRATOR_VOICE_ID.to_owned()),
        sample_rate_hz: 24_000,
    };
    let cocolia_spec = VoiceLicenseSpec {
        speaker_id: "cocolia".to_owned(),
        engine: VoiceEngine::WikiOggClone,
        non_commercial_only: true,
        omni_voice_design_prompt: Some(
            "imperious frost-cold soprano, echoing cathedral resonance".to_owned(),
        ),
        fallback_voice_id: Some(CANONICAL_NARRATOR_VOICE_ID.to_owned()),
        sample_rate_hz: 24_000,
    };
    let narrator_spec = VoiceLicenseSpec {
        speaker_id: "narrator".to_owned(),
        engine: VoiceEngine::OmniVoiceDesign,
        non_commercial_only: false,
        omni_voice_design_prompt: Some(
            "wry cosmic storyteller baritone, crisp windowpane clarity".to_owned(),
        ),
        fallback_voice_id: Some(CANONICAL_NARRATOR_VOICE_ID.to_owned()),
        sample_rate_hz: 24_000,
    };

    let cues = vec![
        route_voice_cue(
            VoiceCueRequest {
                cue_id: "vo.belobog.narrator.open".to_owned(),
                trigger: AudioTriggerKind::NarratorLine,
                text: "Snow settles over Everwinter Hill as the Stellaron answers.".to_owned(),
                non_verbal_tags: vec!["wry".to_owned()],
                asset_id: None,
            },
            &narrator_spec,
            profile,
        )?,
        route_voice_cue(
            VoiceCueRequest {
                cue_id: "vo.belobog.cocolia.p2".to_owned(),
                trigger: AudioTriggerKind::BossPhaseTransition {
                    from_phase: 1,
                    to_phase: 2,
                    motif: "wildfire_vocal_drop".to_owned(),
                },
                text: "Witness the will of preservation forged in ice!".to_owned(),
                non_verbal_tags: vec!["breath".to_owned(), "commanding".to_owned()],
                asset_id: Some("voice.cocolia.phase2_decree_24k".to_owned()),
            },
            &cocolia_spec,
            profile,
        )?,
        route_voice_cue(
            VoiceCueRequest {
                cue_id: "vo.belobog.stelle.cast".to_owned(),
                trigger: AudioTriggerKind::CardCast {
                    card_id: "hsr.stelle.preservation_lance".to_owned(),
                },
                text: "Guess we're drawing the flaming lance now.".to_owned(),
                non_verbal_tags: vec!["sigh".to_owned(), "deadpan".to_owned()],
                asset_id: Some("voice.stelle.ult_lance_24k".to_owned()),
            },
            &stelle_spec,
            profile,
        )?,
        route_voice_cue(
            VoiceCueRequest {
                cue_id: "vo.belobog.commander.enter".to_owned(),
                trigger: AudioTriggerKind::CommanderEntrance {
                    commander_id: "hsr.commander.cocolia".to_owned(),
                },
                text: "The Eternal Freeze yields to no trespasser.".to_owned(),
                non_verbal_tags: vec!["pause_ms:200".to_owned()],
                asset_id: Some("voice.cocolia.phase2_decree_24k".to_owned()),
            },
            &cocolia_spec,
            profile,
        )?,
    ];

    let fallback_count = cues.iter().filter(|c| c.fallback_applied).count();

    Ok(AudioCueBundle {
        bundle_id: "audio.belobog.cocolia_wildfire".to_owned(),
        encounter_key: "belobog.everwinter.cocolia".to_owned(),
        distribution_profile: profile,
        stem_crossfades: vec![wildfire_crossfade],
        voice_cues: cues,
        fallback_count,
        ducking_floor_db: -6.0,
    })
}
