//! Theater, adaptive audio, VFX summon choreography, and fail-closed Commercial
//! voice licensing bridge across every book and novella boss fight.

use ef_audio_director::{
    AssetGateDisposition, AudioAssetLicense, AudioBus, BossPhaseTransitionEdge,
    CANONICAL_NARRATOR_FALLBACK_ID, CombatMusicDirector, CommercialAudioGateReport,
    DEFAULT_DUCK_ATTENUATION_DB, DistributionProfile, MixerState, MusicCueEvent, MusicState,
    VoiceSourceKind, WorldAlbum, audit_commercial_audio_gate,
};
use ef_stage3d_theater_player::{CameraShotKind, PlaybackSpeedMode, run_stage3d_theater_showcase};
use ef_vfx_timeline::{
    AnimationPaceMode, ChoreographyKind, compile_choreography, validate_choreography,
};
use ef_voice_cast_bridge::{
    DEFAULT_FALLBACK_NARRATOR_ID, NonVerbalTag, OfflineVoiceManifest, PronunciationLexicon,
    VoiceProfileRef, VoiceResolutionMode, format_tagged_line, resolve_voice_cue_for_profile,
};
use serde::{Deserialize, Serialize};

use crate::CampaignCompleteError;
use crate::campaign_catalog::{CampaignCatalog, CampaignVolumeSpec};

/// Synchronized theater/audio/VFX/licensing binding compiled for one volume boss fight.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossBridgeBinding {
    /// Owning volume identifier (`book-01`..`book-05b`, `n1-1`..`nc3`).
    pub volume_id: String,
    /// Finale boss act identifier.
    pub act_id: String,
    /// Boss display name.
    pub boss_name: String,
    /// Verified planar card ID linked to this boss.
    pub boss_card_id: String,
    /// Optional canonical `ef-story-campaign-ux` encounter ID.
    pub linked_encounter_id: Option<String>,
    /// Soundtrack album exercised in `ef-audio-director`.
    pub world_album: WorldAlbum,
    /// Ordered music states traversed during the boss fight (`BossPhaseOne -> BossPhaseTwoTransition -> VictoryFanfare`).
    pub music_states_visited: Vec<MusicState>,
    /// Total music cue events emitted by `CombatMusicDirector`.
    pub music_events_count: usize,
    /// Exported boss-phase transition edge validated by `ef-audio-director`.
    pub boss_phase_edge: BossPhaseTransitionEdge,
    /// Ducked music bus gain (dB) measured during voiced boss intro (`-6.0`).
    pub ducked_music_gain_db: f32,
    /// Recovered music bus gain (dB) measured after release (`0.0`).
    pub recovered_music_gain_db: f32,
    /// VFX summon choreography kind selected for this boss fight.
    pub vfx_choreography_kind: ChoreographyKind,
    /// VFX duration under `AnimationPaceMode::Cinematic` (ms).
    pub vfx_cinematic_duration_ms: u64,
    /// VFX duration under `AnimationPaceMode::FastTurbo` (ms).
    pub vfx_turbo_duration_ms: u64,
    /// VFX blocking duration under `AnimationPaceMode::InstantTacticalSkip` (`0` ms).
    pub vfx_skip_blocking_ms: u64,
    /// Total keyframes verified in the compiled VFX choreography.
    pub vfx_keyframe_count: usize,
    /// Theater act duration under `PlaybackSpeedMode::Normal1x` (ms).
    pub theater_normal_duration_ms: u64,
    /// Theater act duration under `PlaybackSpeedMode::Turbo2x` (ms).
    pub theater_turbo_duration_ms: u64,
    /// Theater act duration under `PlaybackSpeedMode::SkipInstant` (`0` ms).
    pub theater_skip_duration_ms: u64,
    /// Theater blocking duration under `PlaybackSpeedMode::SkipInstant` (`0` ms).
    pub theater_skip_blocking_ms: u64,
    /// Dominant camera framing preset for the boss reveal beat.
    pub camera_shot: CameraShotKind,
    /// Formatted OmniVoice boss prompt carrying non-verbal tags and lexicon substitutions.
    pub formatted_boss_line: String,
    /// Clean display subtitle line stripped of inline performance markers.
    pub subtitle_boss_line: String,
    /// Distribution profile enforced by the licensing gate.
    pub distribution_profile: DistributionProfile,
    /// Resolved voice IDs across the boss act cast.
    pub resolved_voice_ids: Vec<String>,
    /// Voice resolution modes selected for the boss act cast.
    pub voice_resolution_modes: Vec<VoiceResolutionMode>,
    /// Number of non-commercial cloned cast members substituted via narrator fallback.
    pub commercial_fallback_count: usize,
    /// Full commercial licensing audit report returned by `ef-audio-director`.
    pub commercial_gate_report: CommercialAudioGateReport,
}

fn select_boss_choreography(volume: &CampaignVolumeSpec) -> ChoreographyKind {
    match volume.sequence_index % 5 {
        0 => ChoreographyKind::BossPhaseTwoTransition,
        1 => ChoreographyKind::MythicEtbCutIn,
        2 => ChoreographyKind::PlaneswalkerUltimate,
        3 => ChoreographyKind::CommanderSummon,
        _ => ChoreographyKind::TokenSwarmSurge,
    }
}

fn profile_to_audio_license(profile: &VoiceProfileRef) -> AudioAssetLicense {
    let is_narrator = profile.speaker_id == "narrator"
        && profile.profile_id == CANONICAL_NARRATOR_FALLBACK_ID
        && !profile.non_commercial_only;

    let source_kind = if is_narrator {
        VoiceSourceKind::NarratorFallbackAha
    } else if profile.non_commercial_only {
        VoiceSourceKind::WikiClonedVoice
    } else {
        VoiceSourceKind::OmniVoiceDesignPrompt
    };

    let fallback_design_prompt = if profile.omnivoice_design_prompt.trim().is_empty() {
        None
    } else {
        Some(profile.omnivoice_design_prompt.clone())
    };
    let narrator_fallback_id = if profile.fallback_narrator_id.trim().is_empty() {
        None
    } else {
        Some(profile.fallback_narrator_id.clone())
    };

    AudioAssetLicense {
        asset_id: profile.profile_id.clone(),
        source_kind,
        non_commercial_only: profile.non_commercial_only,
        fallback_design_prompt,
        narrator_fallback_id,
    }
}

/// Compiles one synchronized boss-fight bridge binding connecting `ef-audio-director`,
/// `ef-vfx-timeline`, `ef-stage3d-theater-player`, and `ef-voice-cast-bridge`.
///
/// Fails closed under [`DistributionProfile::Commercial`] if any cast member uses an
/// unbacked wiki-cloned voice (missing OmniVoice `design_prompt` or canonical narrator
/// fallback ID).
///
/// # Errors
/// Returns [`CampaignCompleteError`] if the volume lacks a boss act, a speaker is missing,
/// VFX choreography validation fails, or the Commercial licensing gate blocks an asset.
pub fn compile_boss_bridge_binding(
    volume: &CampaignVolumeSpec,
    profile: DistributionProfile,
    voice_manifest: &OfflineVoiceManifest,
    lexicon: &PronunciationLexicon,
) -> Result<BossBridgeBinding, CampaignCompleteError> {
    if DEFAULT_FALLBACK_NARRATOR_ID != CANONICAL_NARRATOR_FALLBACK_ID {
        return Err(CampaignCompleteError::CatalogInvariantViolation {
            reason: "narrator fallback ID mismatch between voice bridge and audio director"
                .to_owned(),
        });
    }

    let Some(boss_act) = volume.boss_act() else {
        return Err(CampaignCompleteError::CatalogInvariantViolation {
            reason: format!("volume `{}` is missing a boss finale act", volume.volume_id),
        });
    };

    // 1. Adaptive boss-phase music state machine + voice ducking check.
    let mut director =
        CombatMusicDirector::from_album(volume.world_album, MusicState::BossPhaseOne);
    let mut music_events: Vec<MusicCueEvent> = vec![director.start_initial()];
    director.advance_ms(1_000);
    music_events.extend(director.transition_to(MusicState::BossPhaseTwoTransition, true));
    director.advance_ms(1_200);
    music_events.extend(director.transition_to(MusicState::VictoryFanfare, true));

    let boss_phase_edge = director.boss_phase_edge(
        MusicState::BossPhaseOne,
        MusicState::BossPhaseTwoTransition,
        2,
        2,
    );

    let mut mixer = MixerState::new();
    mixer.trigger_cue(
        AudioBus::Voice,
        format!("vo.{}.boss_intro", volume.volume_id),
        500,
    );
    mixer.trigger_cue(
        AudioBus::SfxMythic,
        format!("sfx.{}.boss_phase2", volume.volume_id),
        400,
    );
    mixer.step_ms(100);
    let ducked_music_gain_db = mixer.effective_music_gain_db();
    mixer.step_ms(1_200);
    let recovered_music_gain_db = mixer.effective_music_gain_db();

    if !ducked_music_gain_db.is_finite()
        || (ducked_music_gain_db - DEFAULT_DUCK_ATTENUATION_DB).abs() > 0.05
    {
        return Err(CampaignCompleteError::CatalogInvariantViolation {
            reason: format!(
                "expected ducking near {DEFAULT_DUCK_ATTENUATION_DB} dB, measured {ducked_music_gain_db}"
            ),
        });
    }

    // 2. VFX summon choreography across Cinematic / FastTurbo / InstantTacticalSkip.
    let vfx_kind = select_boss_choreography(volume);
    let seed_object = u64::from(volume.sequence_index).saturating_add(1);
    let choreo_cinematic =
        compile_choreography(vfx_kind, seed_object, AnimationPaceMode::Cinematic);
    let choreo_turbo = compile_choreography(vfx_kind, seed_object, AnimationPaceMode::FastTurbo);
    let choreo_skip = compile_choreography(
        vfx_kind,
        seed_object,
        AnimationPaceMode::InstantTacticalSkip,
    );

    for choreo in [&choreo_cinematic, &choreo_turbo, &choreo_skip] {
        validate_choreography(choreo).map_err(|err| {
            CampaignCompleteError::VfxChoreographyInvalid {
                act_id: boss_act.act_id.clone(),
                reason: err.to_string(),
            }
        })?;
    }

    if choreo_skip.blocking_duration_ms != 0 {
        return Err(CampaignCompleteError::SkipLatencyViolation {
            act_id: boss_act.act_id.clone(),
            blocking_ms: choreo_skip.blocking_duration_ms,
        });
    }

    // 3. Theater playback timing scaling (`0 ms` skip guarantee).
    let theater_normal_duration_ms = choreo_cinematic.total_duration_ms;
    let theater_turbo_duration_ms =
        PlaybackSpeedMode::Turbo2x.scale_duration_ms(theater_normal_duration_ms);
    let theater_skip_duration_ms =
        PlaybackSpeedMode::SkipInstant.scale_duration_ms(theater_normal_duration_ms);
    let theater_skip_blocking_ms = if PlaybackSpeedMode::SkipInstant.is_blocking() {
        theater_skip_duration_ms
    } else {
        0
    };

    if theater_skip_duration_ms != 0 || theater_skip_blocking_ms != 0 {
        return Err(CampaignCompleteError::SkipLatencyViolation {
            act_id: boss_act.act_id.clone(),
            blocking_ms: theater_skip_blocking_ms,
        });
    }

    // 4. Voice resolution + fail-closed Commercial audio licensing gate.
    let mut licenses = Vec::with_capacity(boss_act.speaker_cast.len());
    let mut resolved_voice_ids = Vec::with_capacity(boss_act.speaker_cast.len());
    let mut voice_resolution_modes = Vec::with_capacity(boss_act.speaker_cast.len());
    let mut commercial_fallback_count = 0_usize;

    for speaker_id in &boss_act.speaker_cast {
        let Some(profile_ref) = voice_manifest.get(speaker_id) else {
            return Err(CampaignCompleteError::MissingVoiceSpeaker {
                act_id: boss_act.act_id.clone(),
                speaker_id: speaker_id.clone(),
            });
        };
        licenses.push(profile_to_audio_license(profile_ref));
    }

    let commercial_gate_report = audit_commercial_audio_gate(&licenses, profile);
    if !commercial_gate_report.passed {
        let blocked_asset_id = commercial_gate_report
            .blocked_assets
            .first()
            .cloned()
            .unwrap_or_else(|| "unknown".to_owned());
        return Err(CampaignCompleteError::CommercialLicenseBlocked {
            act_id: boss_act.act_id.clone(),
            asset_id: blocked_asset_id,
            reason: "wiki-cloned voice lacks valid design prompt or canonical narrator fallback"
                .to_owned(),
        });
    }

    for speaker_id in &boss_act.speaker_cast {
        let resolved =
            resolve_voice_cue_for_profile(voice_manifest, speaker_id, profile).map_err(|err| {
                CampaignCompleteError::CommercialLicenseBlocked {
                    act_id: boss_act.act_id.clone(),
                    asset_id: speaker_id.clone(),
                    reason: err.to_string(),
                }
            })?;
        if resolved.fallback_applied {
            commercial_fallback_count = commercial_fallback_count.saturating_add(1);
        }
        resolved_voice_ids.push(resolved.resolved_profile_id);
        voice_resolution_modes.push(resolved.mode);
    }

    let raw_boss_line = format!(
        "[sigh] {} opens Phase Two under the Stellaron gaze across {}.",
        volume.boss_name, volume.title
    );
    let tagged_boss_line = format_tagged_line(
        &raw_boss_line,
        &[NonVerbalTag::ToneShift("commanding".to_owned())],
        lexicon,
    );
    let formatted_boss_line = tagged_boss_line.rendered_prompt;
    let subtitle_boss_line = tagged_boss_line.plain_text;

    Ok(BossBridgeBinding {
        volume_id: volume.volume_id.clone(),
        act_id: boss_act.act_id.clone(),
        boss_name: volume.boss_name.clone(),
        boss_card_id: volume.boss_card_id.clone(),
        linked_encounter_id: volume.linked_encounter_id.clone(),
        world_album: volume.world_album,
        music_states_visited: vec![
            MusicState::BossPhaseOne,
            MusicState::BossPhaseTwoTransition,
            MusicState::VictoryFanfare,
        ],
        music_events_count: music_events.len(),
        boss_phase_edge,
        ducked_music_gain_db,
        recovered_music_gain_db,
        vfx_choreography_kind: vfx_kind,
        vfx_cinematic_duration_ms: choreo_cinematic.total_duration_ms,
        vfx_turbo_duration_ms: choreo_turbo.total_duration_ms,
        vfx_skip_blocking_ms: choreo_skip.blocking_duration_ms,
        vfx_keyframe_count: choreo_cinematic.keyframes.len(),
        theater_normal_duration_ms,
        theater_turbo_duration_ms,
        theater_skip_duration_ms,
        theater_skip_blocking_ms,
        camera_shot: CameraShotKind::BossPhaseReveal,
        formatted_boss_line,
        subtitle_boss_line,
        distribution_profile: profile,
        resolved_voice_ids,
        voice_resolution_modes,
        commercial_fallback_count,
        commercial_gate_report,
    })
}

/// Compiles synchronized boss-fight bridge bindings for all 23 volumes (7 books + 16 novellas).
///
/// # Errors
/// Returns [`CampaignCompleteError`] on the first volume whose licensing, VFX, or audio check fails.
pub fn compile_all_boss_bindings(
    catalog: &CampaignCatalog,
    profile: DistributionProfile,
    voice_manifest: &OfflineVoiceManifest,
    lexicon: &PronunciationLexicon,
) -> Result<Vec<BossBridgeBinding>, CampaignCompleteError> {
    let mut bindings = Vec::with_capacity(catalog.volumes.len());
    for volume in &catalog.volumes {
        bindings.push(compile_boss_bridge_binding(
            volume,
            profile,
            voice_manifest,
            lexicon,
        )?);
    }
    Ok(bindings)
}

/// Probes the `ef-audio-director` fail-closed Commercial gate against an unbacked
/// wiki-cloned voice asset, confirming it is explicitly blocked.
#[must_use]
pub fn probe_unbacked_commercial_block() -> CommercialAudioGateReport {
    let unbacked = vec![AudioAssetLicense {
        asset_id: "vb-unbacked-wiki-clone".to_owned(),
        source_kind: VoiceSourceKind::WikiClonedVoice,
        non_commercial_only: true,
        fallback_design_prompt: None,
        narrator_fallback_id: None,
    }];
    audit_commercial_audio_gate(&unbacked, DistributionProfile::Commercial)
}

/// Captures a deterministic snapshot from `ef-stage3d-theater-player::run_stage3d_theater_showcase`
/// confirming viseme/camera/music alignment and `0 ms` skip mode.
#[must_use]
pub fn verify_theater_player_baseline() -> (bool, u64, u64, usize) {
    let report = run_stage3d_theater_showcase();
    let baseline_ok = report.all_frames_spoiler_safe
        && report.commercial_gate_passed
        && report.skip_duration_ms == 0
        && report.skip_blocking_ms == 0;
    (
        baseline_ok,
        report.skip_duration_ms,
        report.skip_blocking_ms,
        report.camera_shots_used.len(),
    )
}

/// Helper returning `true` when every blocked decision in a report used `AssetGateDisposition::Blocked`.
#[must_use]
pub fn report_is_fail_closed_blocked(report: &CommercialAudioGateReport) -> bool {
    !report.passed
        && !report.blocked_assets.is_empty()
        && report.decisions.iter().any(|dec| {
            dec.disposition == AssetGateDisposition::Blocked && dec.resolved_voice_id.is_none()
        })
}
