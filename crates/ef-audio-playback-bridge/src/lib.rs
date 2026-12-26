//! Offline HOYO-MiX & Voicebox audio playback bridge integrating `ef-audio-director`,
//! `ef-stage3d-theater-player`, and `ef-voice-cast-bridge`.

#![forbid(unsafe_code)]

pub mod error;
pub mod gate;
pub mod manifest;
pub mod mixer;
pub mod report;

pub use ef_audio_director::{
    CANONICAL_NARRATOR_FALLBACK_ID, DEFAULT_DUCK_ATTENUATION_DB, DistributionProfile,
    MusicCueEvent, MusicState, WorldAlbum, db_to_linear,
};
pub use error::AudioPlaybackError;
pub use gate::{VoiceGateOutcome, enforce_voice_gate};
pub use manifest::{
    BossPhaseStem, BossPhaseTransitionRecord, BossTransitionMode, CastManifestEntry,
    HsrAudioManifestBundle, MasterAudioFormat, PronunciationEntry, SoundscapeCue,
    load_from_hsr_manifest_dir, parse_act_json, parse_boss_transitions_manifest,
    parse_cast_manifest, parse_pronunciation_manifest, parse_soundscapes_manifest,
};
pub use mixer::{
    DEFAULT_BITS_PER_SAMPLE, DEFAULT_CHANNELS, DEFAULT_SAMPLE_RATE_HZ, DialogueCueWindow,
    MixMetrics, MixerRenderConfig, RenderedMix, WAV_HEADER_BYTES, WavHeaderInfo,
    encode_wav_pcm_s16le, equal_power_crossfade_gains, fnv1a_bytes, parse_and_verify_wav_header,
    render_boss_phase_mix, soft_knee_limit,
};
pub use report::{
    AudioPlaybackReport, InvariantCheck, StemTimelineEntry, build_audio_playback_report,
    run_audio_playback_bridge_showcase, run_audio_playback_bridge_showcase_json,
};
