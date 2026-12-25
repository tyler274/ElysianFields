//! Adaptive combat music state machine, SFX priority ducking mixer, and
//! fail-closed commercial voice licensing gate.

#![forbid(unsafe_code)]

pub mod commercial_gate;
pub mod error;
pub mod mixer;
pub mod state_machine;

pub use commercial_gate::{
    AssetGateDecision, AssetGateDisposition, AudioAssetLicense, CANONICAL_NARRATOR_FALLBACK_ID,
    CommercialAudioGateReport, DistributionProfile, VoiceSourceKind, audit_commercial_audio_gate,
    voicebox_cues_to_licenses,
};
pub use ef_asset_baker::VoiceboxLineCue;
pub use ef_asset_pipeline::BossPhaseTransitionEdge;
pub use error::AudioDirectorError;
pub use mixer::{
    ActiveCue, AudioBus, DEFAULT_DUCK_ATTENUATION_DB, DEFAULT_MYTHIC_ATTACK_MS,
    DEFAULT_MYTHIC_HOLD_MS, DEFAULT_MYTHIC_RELEASE_MS, DEFAULT_VOICE_ATTACK_MS,
    DEFAULT_VOICE_HOLD_MS, DEFAULT_VOICE_RELEASE_MS, DuckingEnvelope, DuckingRule, EnvelopePhase,
    MixerState, db_to_linear,
};
use serde::{Deserialize, Serialize};
pub use state_machine::{CombatMusicDirector, MusicCueEvent, MusicState, WorldAlbum};

/// Deterministic snapshot produced by [`step_audio_director_showcase`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioDirectorReport {
    /// Active world album key exercised in the showcase.
    pub world_key: String,
    /// Terminal music state after stepping through combat escalation and victory.
    pub final_music_state: MusicState,
    /// Ordered cue events emitted across the showcase transitions.
    pub emitted_cue_events: Vec<MusicCueEvent>,
    /// Boss phase transition edge exported for audio-graph validation.
    pub boss_phase_edge: BossPhaseTransitionEdge,
    /// Music bus gain (dB) measured during active voice/mythic ducking (`-6.0`).
    pub ducked_music_gain_db: f32,
    /// Music bus gain (dB) measured after hold and release complete (`0.0`).
    pub recovered_music_gain_db: f32,
    /// Commercial audit report failing closed on an unbacked cloned voice.
    pub commercial_blocked_report: CommercialAudioGateReport,
    /// Commercial audit report resolving a cloned voice via OmniVoice + narrator fallback.
    pub commercial_resolved_report: CommercialAudioGateReport,
    /// Non-commercial audit report permitting cloned voices with attribution notes.
    pub non_commercial_report: CommercialAudioGateReport,
}

/// Runs an end-to-end deterministic showcase exercising adaptive music transitions,
/// `-6.0 dB` ducking with full recovery, and both `Commercial` and `NonCommercial` gates.
#[must_use]
pub fn step_audio_director_showcase() -> AudioDirectorReport {
    let mut director =
        CombatMusicDirector::from_album(WorldAlbum::Pnc, MusicState::ExplorationAmbient);
    let mut emitted_cue_events = vec![director.start_initial()];

    director.advance_ms(900);
    emitted_cue_events.extend(director.transition_to(MusicState::MatchSetup, true));
    director.advance_ms(1_200);
    emitted_cue_events.extend(director.transition_to(MusicState::DuelCalm, true));
    director.advance_ms(1_600);
    emitted_cue_events.extend(director.transition_to(MusicState::CombatEscalation, true));
    director.advance_ms(800);
    emitted_cue_events.extend(director.transition_to(MusicState::StackTension, false));
    emitted_cue_events.extend(director.transition_to(MusicState::BossPhaseOne, true));
    director.advance_ms(1_000);
    emitted_cue_events.extend(director.transition_to(MusicState::BossPhaseTwoTransition, true));
    emitted_cue_events.extend(director.transition_to(MusicState::VictoryFanfare, true));

    let boss_phase_edge = director.boss_phase_edge(
        MusicState::BossPhaseOne,
        MusicState::BossPhaseTwoTransition,
        2,
        2,
    );

    let mut mixer = MixerState::new();
    mixer.trigger_cue(AudioBus::Voice, "vo.showcase.intro", 500);
    mixer.trigger_cue(AudioBus::SfxMythic, "sfx.showcase.mythic_etb", 400);
    mixer.step_ms(100);
    let ducked_music_gain_db = mixer.effective_music_gain_db();
    mixer.step_ms(1_200);
    let recovered_music_gain_db = mixer.effective_music_gain_db();

    let blocked_assets = vec![AudioAssetLicense {
        asset_id: "vo.wiki.unbacked_clone".to_owned(),
        source_kind: VoiceSourceKind::WikiClonedVoice,
        non_commercial_only: true,
        fallback_design_prompt: None,
        narrator_fallback_id: None,
    }];
    let commercial_blocked_report =
        audit_commercial_audio_gate(&blocked_assets, DistributionProfile::Commercial);

    let resolved_assets = vec![
        AudioAssetLicense {
            asset_id: "vo.wiki.backed_clone".to_owned(),
            source_kind: VoiceSourceKind::WikiClonedVoice,
            non_commercial_only: true,
            fallback_design_prompt: Some(
                "calm poised alto storyteller, measured cadence".to_owned(),
            ),
            narrator_fallback_id: Some(CANONICAL_NARRATOR_FALLBACK_ID.to_owned()),
        },
        AudioAssetLicense {
            asset_id: "vo.design.commander".to_owned(),
            source_kind: VoiceSourceKind::OmniVoiceDesignPrompt,
            non_commercial_only: false,
            fallback_design_prompt: Some("warm resonant baritone strategist".to_owned()),
            narrator_fallback_id: None,
        },
    ];
    let commercial_resolved_report =
        audit_commercial_audio_gate(&resolved_assets, DistributionProfile::Commercial);
    let non_commercial_report =
        audit_commercial_audio_gate(&resolved_assets, DistributionProfile::NonCommercial);

    AudioDirectorReport {
        world_key: director.world_key().to_owned(),
        final_music_state: director.active_state(),
        emitted_cue_events,
        boss_phase_edge,
        ducked_music_gain_db,
        recovered_music_gain_db,
        commercial_blocked_report,
        commercial_resolved_report,
        non_commercial_report,
    }
}
