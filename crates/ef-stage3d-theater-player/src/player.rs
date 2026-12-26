//! Stage3D theater player bridging audio direction, voice casting, VFX choreography,
//! and strict Spoiler Firewall + Commercial licensing gates.

use std::collections::{BTreeMap, BTreeSet};

use ef_audio_director::{
    AudioAssetLicense, AudioBus, CANONICAL_NARRATOR_FALLBACK_ID, CombatMusicDirector,
    CommercialAudioGateReport, MixerState, MusicCueEvent, MusicState, VoiceSourceKind, WorldAlbum,
    audit_commercial_audio_gate,
};
use ef_stage3d_core::{
    BeatEntry, BeatKind, CameraShot, CastEntry, DistributionProfile, Mood, Pace,
    STAGE3D_SCHEMA_VERSION, SceneEntry, SoundCueType, SoundEvent, Stage3dAct, StageZone, VocalFx,
    VoiceBaseline, check_spoiler_firewall, map_beat_to_vrm_pose, validate_act,
};
use ef_vfx_timeline::{ChoreographyKind, compile_choreography, validate_choreography};
use ef_voice_cast_bridge::{
    OfflineVoiceManifest, PronunciationLexicon, ResolvedVoiceCue, SubtitleCueInput,
    build_subtitle_timeline, format_tagged_line, parse_nv_tags, resolve_voice_cue_for_profile,
    validate_subtitle_timeline,
};
use serde::{Deserialize, Serialize};

use crate::timeline::{
    CameraShotKind, FNV1A_OFFSET_BASIS, PlaybackSpeedMode, TheaterCueFrame, TheaterPlayerError,
    VisemeHint, compute_frames_digest, fnv1a_str, fnv1a_u8, fnv1a_u32, fnv1a_u64, format_act_id,
    validate_cue_timeline, volume_book_ordinal,
};

/// Immutable compiled act timeline sealed with a deterministic FNV-1a digest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledActTimeline {
    /// Stable act identifier (`<volume_id>-act-<act_number:02>`).
    pub act_id: String,
    /// Source volume identifier.
    pub volume_id: String,
    /// Parsed 1-based book ordinal checked against `max_unlocked_book`.
    pub book_ordinal: u32,
    /// One-based act number within the volume.
    pub act_number: u32,
    /// Reader-facing act title.
    pub act_title: String,
    /// Active soundtrack album used by `CombatMusicDirector`.
    pub world_album: WorldAlbum,
    /// Speed mode applied when compiling frame timestamps and VFX choreography.
    pub speed_mode: PlaybackSpeedMode,
    /// Distribution profile enforced during voice and commercial gate resolution.
    pub distribution_profile: DistributionProfile,
    /// Highest book ordinal permitted when this act was compiled.
    pub max_unlocked_book: u32,
    /// Total duration of this compiled act in milliseconds.
    pub total_duration_ms: u64,
    /// Blocking duration in milliseconds (`0` under [`PlaybackSpeedMode::SkipInstant`]).
    pub blocking_duration_ms: u64,
    /// Ordered synchronized cue frames.
    pub frames: Vec<TheaterCueFrame>,
    /// Ordered music director events emitted during act compilation.
    pub music_events: Vec<MusicCueEvent>,
    /// Fail-closed commercial audio licensing report covering every act voice cue.
    pub commercial_gate_report: CommercialAudioGateReport,
    /// Deterministic 64-bit FNV-1a digest covering header metadata and every frame.
    pub digest: u64,
}

/// Summary report returned by [`run_stage3d_theater_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage3dTheaterReport {
    /// Showcase act identifier.
    pub act_id: String,
    /// Showcase volume identifier.
    pub volume_id: String,
    /// Number of cue frames in the showcase act.
    pub frame_count: usize,
    /// Total compiled duration under [`PlaybackSpeedMode::Normal1x`].
    pub normal_duration_ms: u64,
    /// Total compiled duration under [`PlaybackSpeedMode::Turbo2x`].
    pub turbo_duration_ms: u64,
    /// Total compiled duration under [`PlaybackSpeedMode::SkipInstant`] (`0`).
    pub skip_duration_ms: u64,
    /// Blocking duration under [`PlaybackSpeedMode::SkipInstant`] (`0`).
    pub skip_blocking_ms: u64,
    /// `true` iff every emitted cue frame passed the Spoiler Firewall.
    pub all_frames_spoiler_safe: bool,
    /// `true` iff the commercial licensing gate passed without blocked assets.
    pub commercial_gate_passed: bool,
    /// Count of cue frames rerouted to the commercially cleared narrator fallback.
    pub commercial_fallback_count: usize,
    /// Distinct camera shots used across the showcase act, in order of first appearance.
    pub camera_shots_used: Vec<CameraShotKind>,
    /// Distinct music states visited across the showcase act, in order of first appearance.
    pub music_states_visited: Vec<MusicState>,
    /// Total number of synchronized VFX choreography timelines embedded in the act.
    pub vfx_choreography_count: usize,
    /// Deterministic FNV-1a digest under `Normal1x`.
    pub normal_digest: u64,
    /// Deterministic FNV-1a digest under `Turbo2x`.
    pub turbo_digest: u64,
    /// Deterministic FNV-1a digest under `SkipInstant`.
    pub skip_digest: u64,
    /// Deterministic FNV-1a playback digest after stepping through the showcase player.
    pub playback_digest: u64,
}

/// Deterministic Stage3D theater player coordinating voice resolution, audio ducking,
/// adaptive music, VFX choreography, and fail-closed Spoiler Firewall & licensing gates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stage3dTheaterPlayer {
    speed_mode: PlaybackSpeedMode,
    distribution_profile: DistributionProfile,
    max_unlocked_book: u32,
    strict_commercial_cast: bool,
    voice_manifest: OfflineVoiceManifest,
    pronunciation_lexicon: PronunciationLexicon,
    source_acts: Vec<(Stage3dAct, WorldAlbum)>,
    acts: Vec<CompiledActTimeline>,
    active_act_index: usize,
    cursor_ms: u64,
    next_frame_index: usize,
}

impl Stage3dTheaterPlayer {
    /// Creates a new theater player seeded with the canonical offline voice manifest and
    /// pronunciation lexicon.
    #[must_use]
    pub fn new(
        speed_mode: PlaybackSpeedMode,
        distribution_profile: DistributionProfile,
        max_unlocked_book: u32,
    ) -> Self {
        Self::with_manifest(
            OfflineVoiceManifest::canonical(),
            PronunciationLexicon::canonical(),
            speed_mode,
            distribution_profile,
            max_unlocked_book,
        )
    }

    /// Creates a new theater player backed by a custom offline voice manifest and lexicon.
    #[must_use]
    pub fn with_manifest(
        voice_manifest: OfflineVoiceManifest,
        pronunciation_lexicon: PronunciationLexicon,
        speed_mode: PlaybackSpeedMode,
        distribution_profile: DistributionProfile,
        max_unlocked_book: u32,
    ) -> Self {
        Self {
            speed_mode,
            distribution_profile,
            max_unlocked_book,
            strict_commercial_cast: false,
            voice_manifest,
            pronunciation_lexicon,
            source_acts: Vec::new(),
            acts: Vec::new(),
            active_act_index: 0,
            cursor_ms: 0,
            next_frame_index: 0,
        }
    }

    /// When enabled, rejects raw `Stage3dAct` cast entries marked `non_commercial_only`
    /// under `Commercial` even if the manifest provides a fallback narrator and design prompt.
    #[must_use]
    pub const fn with_strict_commercial_cast(mut self, strict: bool) -> Self {
        self.strict_commercial_cast = strict;
        self
    }

    /// Active playback speed mode.
    #[must_use]
    pub const fn speed_mode(&self) -> PlaybackSpeedMode {
        self.speed_mode
    }

    /// Active distribution profile enforced during compilation and gating.
    #[must_use]
    pub const fn distribution_profile(&self) -> DistributionProfile {
        self.distribution_profile
    }

    /// Highest book ordinal permitted by the Spoiler Firewall.
    #[must_use]
    pub const fn max_unlocked_book(&self) -> u32 {
        self.max_unlocked_book
    }

    /// Index of the currently selected act timeline.
    #[must_use]
    pub const fn active_act_index(&self) -> usize {
        self.active_act_index
    }

    /// Number of compiled act timelines loaded into this player.
    #[must_use]
    pub const fn act_count(&self) -> usize {
        self.acts.len()
    }

    /// Current monotonic playback cursor in milliseconds.
    #[must_use]
    pub const fn cursor_ms(&self) -> u64 {
        self.cursor_ms
    }

    /// Number of cue frames already emitted for the active act.
    #[must_use]
    pub const fn emitted_frame_count(&self) -> usize {
        self.next_frame_index
    }

    /// Returns the currently selected compiled act timeline, if any act is loaded.
    #[must_use]
    pub fn active_act(&self) -> Option<&CompiledActTimeline> {
        self.acts.get(self.active_act_index)
    }

    /// Returns all compiled act timelines loaded into this player.
    #[must_use]
    pub fn loaded_acts(&self) -> &[CompiledActTimeline] {
        &self.acts
    }

    /// Returns `true` when an act is loaded, every frame has fired, and blocking time elapsed.
    #[must_use]
    pub fn is_act_finished(&self) -> bool {
        let Some(act) = self.active_act() else {
            return true;
        };
        self.next_frame_index >= act.frames.len() && self.cursor_ms >= act.blocking_duration_ms
    }

    /// Compiles a `Stage3dAct` against the player's active speed mode, licensing gate,
    /// and Spoiler Firewall without mutating loaded playback state.
    ///
    /// # Errors
    /// Returns [`TheaterPlayerError`] on schema, Spoiler Firewall, licensing, voice,
    /// subtitle, VFX, or ordering violations.
    pub fn compile_act(
        &self,
        act: &Stage3dAct,
        world_album: WorldAlbum,
    ) -> Result<CompiledActTimeline, TheaterPlayerError> {
        compile_act_timeline(
            act,
            world_album,
            self.speed_mode,
            self.distribution_profile,
            self.max_unlocked_book,
            self.strict_commercial_cast,
            &self.voice_manifest,
            &self.pronunciation_lexicon,
        )
    }

    /// Compiles and appends `act` to this player's roster, returning a reference to the
    /// newly sealed [`CompiledActTimeline`].
    ///
    /// # Errors
    /// Returns [`TheaterPlayerError`] without mutating state if compilation fails.
    pub fn compile_and_load_act(
        &mut self,
        act: Stage3dAct,
        world_album: WorldAlbum,
    ) -> Result<&CompiledActTimeline, TheaterPlayerError> {
        let compiled = self.compile_act(&act, world_album)?;
        self.source_acts.push((act, world_album));
        self.acts.push(compiled);
        Ok(self.acts.last().expect("act pushed"))
    }

    /// Switches playback to the loaded act at `index` and resets the monotonic cursor to `0`.
    ///
    /// # Errors
    /// Returns [`TheaterPlayerError::ActIndexOutOfRange`] if `index >= self.act_count()`.
    pub fn select_act(&mut self, index: usize) -> Result<&CompiledActTimeline, TheaterPlayerError> {
        if index >= self.acts.len() {
            return Err(TheaterPlayerError::ActIndexOutOfRange {
                index,
                total_acts: self.acts.len(),
            });
        }
        self.active_act_index = index;
        self.cursor_ms = 0;
        self.next_frame_index = 0;
        Ok(&self.acts[index])
    }

    /// Reconfigures playback speed mode and recompiles every loaded act timeline deterministically.
    ///
    /// Keeps `active_act_index` and `next_frame_index` aligned to the same frame boundary so
    /// frames are neither skipped nor double-emitted after changing speed.
    ///
    /// # Errors
    /// Returns [`TheaterPlayerError`] if any loaded act fails recompilation under `speed_mode`.
    pub fn set_speed(&mut self, speed_mode: PlaybackSpeedMode) -> Result<(), TheaterPlayerError> {
        if self.speed_mode == speed_mode {
            return Ok(());
        }

        let mut recompiled = Vec::with_capacity(self.source_acts.len());
        for (act, album) in &self.source_acts {
            recompiled.push(compile_act_timeline(
                act,
                *album,
                speed_mode,
                self.distribution_profile,
                self.max_unlocked_book,
                self.strict_commercial_cast,
                &self.voice_manifest,
                &self.pronunciation_lexicon,
            )?);
        }

        self.speed_mode = speed_mode;
        self.acts = recompiled;

        if let Some(active) = self.acts.get(self.active_act_index) {
            if self.next_frame_index == 0 {
                self.cursor_ms = 0;
            } else if let Some(prev_frame) = active.frames.get(self.next_frame_index - 1) {
                self.cursor_ms = prev_frame.frame_ms;
            } else {
                self.cursor_ms = active.total_duration_ms;
            }
        } else {
            self.cursor_ms = 0;
            self.next_frame_index = 0;
        }
        Ok(())
    }

    /// Seeks monotonically forward to `target_ms`, returning every cue frame due in
    /// `[prev_cursor, target_ms]` strictly once in chronological order.
    ///
    /// # Errors
    /// Returns [`TheaterPlayerError::EmptyTimeline`] if no act is loaded, or
    /// [`TheaterPlayerError::NonMonotonicSeek`] if `target_ms < self.cursor_ms`.
    pub fn seek_ms(&mut self, target_ms: u64) -> Result<Vec<TheaterCueFrame>, TheaterPlayerError> {
        let Some(act) = self.acts.get(self.active_act_index) else {
            return Err(TheaterPlayerError::EmptyTimeline);
        };
        if target_ms < self.cursor_ms {
            return Err(TheaterPlayerError::NonMonotonicSeek {
                current_ms: self.cursor_ms,
                requested_ms: target_ms,
            });
        }

        self.cursor_ms = target_ms;
        let mut emitted = Vec::new();
        while let Some(frame) = act.frames.get(self.next_frame_index) {
            if frame.frame_ms <= self.cursor_ms {
                emitted.push(frame.clone());
                self.next_frame_index += 1;
            } else {
                break;
            }
        }
        Ok(emitted)
    }

    /// Advances playback by `dt_ms` using saturating arithmetic and emits newly due cue frames.
    ///
    /// # Errors
    /// Returns [`TheaterPlayerError::EmptyTimeline`] if no act is loaded.
    pub fn step_ms(&mut self, dt_ms: u64) -> Result<Vec<TheaterCueFrame>, TheaterPlayerError> {
        let target = self.cursor_ms.saturating_add(dt_ms);
        self.seek_ms(target)
    }

    /// Computes a deterministic 64-bit FNV-1a digest over the player's entire configuration,
    /// loaded act digests, active act index, cursor, and emitted frame count.
    #[must_use]
    pub fn playback_digest(&self) -> u64 {
        let mut hash = FNV1A_OFFSET_BASIS;
        hash = fnv1a_str(hash, self.speed_mode.label());
        hash = fnv1a_u8(
            hash,
            match self.distribution_profile {
                DistributionProfile::NonCommercial => 0,
                DistributionProfile::Commercial => 1,
            },
        );
        hash = fnv1a_u32(hash, self.max_unlocked_book);
        hash = fnv1a_u64(hash, self.active_act_index as u64);
        hash = fnv1a_u64(hash, self.cursor_ms);
        hash = fnv1a_u64(hash, self.next_frame_index as u64);
        hash = fnv1a_u64(hash, self.acts.len() as u64);
        for act in &self.acts {
            hash = fnv1a_u64(hash, act.digest);
        }
        hash
    }
}

/// Runs an end-to-end deterministic showcase exercising `Normal1x`, `Turbo2x`, and `SkipInstant`
/// speed modes, camera shot switching, adaptive music escalation, ducking, VFX choreography,
/// Spoiler Firewall enforcement, and commercial voice fallback auditing.
#[must_use]
pub fn run_stage3d_theater_showcase() -> Stage3dTheaterReport {
    let act = build_showcase_act();
    let album = WorldAlbum::Jvi;

    let mut normal_player = Stage3dTheaterPlayer::new(
        PlaybackSpeedMode::Normal1x,
        DistributionProfile::Commercial,
        1,
    );
    let normal_compiled = normal_player
        .compile_and_load_act(act.clone(), album)
        .expect("showcase act compiles under Normal1x");
    let act_id = normal_compiled.act_id.clone();
    let volume_id = normal_compiled.volume_id.clone();
    let frame_count = normal_compiled.frames.len();
    let normal_duration_ms = normal_compiled.total_duration_ms;
    let normal_digest = normal_compiled.digest;
    let all_frames_spoiler_safe = normal_compiled.frames.iter().all(|f| f.spoiler_safe);
    let commercial_gate_passed = normal_compiled.commercial_gate_report.passed;
    let commercial_fallback_count = normal_compiled
        .frames
        .iter()
        .filter(|f| f.fallback_applied)
        .count();
    let vfx_choreography_count = normal_compiled
        .frames
        .iter()
        .filter(|f| f.vfx_choreography.is_some())
        .count();

    let mut camera_shots_used = Vec::new();
    let mut music_states_visited = Vec::new();
    for frame in &normal_compiled.frames {
        if !camera_shots_used.contains(&frame.camera_shot) {
            camera_shots_used.push(frame.camera_shot);
        }
        if !music_states_visited.contains(&frame.music_state) {
            music_states_visited.push(frame.music_state);
        }
    }

    let _ = normal_player
        .step_ms(normal_duration_ms)
        .expect("normal playback steps to end");
    let playback_digest = normal_player.playback_digest();

    let turbo_player = Stage3dTheaterPlayer::new(
        PlaybackSpeedMode::Turbo2x,
        DistributionProfile::Commercial,
        1,
    );
    let turbo_compiled = turbo_player
        .compile_act(&act, album)
        .expect("showcase act compiles under Turbo2x");

    let skip_player = Stage3dTheaterPlayer::new(
        PlaybackSpeedMode::SkipInstant,
        DistributionProfile::Commercial,
        1,
    );
    let skip_compiled = skip_player
        .compile_act(&act, album)
        .expect("showcase act compiles under SkipInstant");

    Stage3dTheaterReport {
        act_id,
        volume_id,
        frame_count,
        normal_duration_ms,
        turbo_duration_ms: turbo_compiled.total_duration_ms,
        skip_duration_ms: skip_compiled.total_duration_ms,
        skip_blocking_ms: skip_compiled.blocking_duration_ms,
        all_frames_spoiler_safe,
        commercial_gate_passed,
        commercial_fallback_count,
        camera_shots_used,
        music_states_visited,
        vfx_choreography_count,
        normal_digest,
        turbo_digest: turbo_compiled.digest,
        skip_digest: skip_compiled.digest,
        playback_digest,
    }
}

#[allow(clippy::too_many_arguments)]
fn compile_act_timeline(
    act: &Stage3dAct,
    world_album: WorldAlbum,
    speed_mode: PlaybackSpeedMode,
    distribution_profile: DistributionProfile,
    max_unlocked_book: u32,
    strict_commercial_cast: bool,
    voice_manifest: &OfflineVoiceManifest,
    pronunciation_lexicon: &PronunciationLexicon,
) -> Result<CompiledActTimeline, TheaterPlayerError> {
    let act_id = format_act_id(&act.volume_id, act.act_number);
    let book_ordinal = volume_book_ordinal(&act.volume_id);

    // 1. Fail-closed Spoiler Firewall: volume unlock ordinal + early-volume text scan.
    if book_ordinal > max_unlocked_book {
        return Err(TheaterPlayerError::SpoilerFirewallBreach {
            act_id,
            volume_id: act.volume_id.clone(),
            book_ordinal,
            max_unlocked_book,
            reason: "act volume exceeds unlocked book ceiling".to_owned(),
        });
    }
    if let Err(spoiler_errors) = check_spoiler_firewall(act) {
        let joined = spoiler_errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        return Err(TheaterPlayerError::SpoilerFirewallBreach {
            act_id,
            volume_id: act.volume_id.clone(),
            book_ordinal,
            max_unlocked_book,
            reason: joined,
        });
    }

    // 2. Structural schema validation (ignoring raw cast Commercial flag when manifest fallback is allowed).
    let mut validation_act = act.clone();
    if !strict_commercial_cast && distribution_profile == DistributionProfile::Commercial {
        validation_act.distribution_profile = DistributionProfile::NonCommercial;
    } else {
        validation_act.distribution_profile = distribution_profile;
    }
    if let Err(schema_errors) = validate_act(&validation_act) {
        for err in &schema_errors {
            if let ef_stage3d_core::Stage3dValidationError::CommercialVoiceLicenseViolation {
                cast_id,
                voice_id,
            } = err
            {
                return Err(TheaterPlayerError::CommercialLicenseLeak {
                    act_id,
                    asset_id: format!("{cast_id}:{voice_id}"),
                    reason: err.to_string(),
                });
            }
        }
        let joined = schema_errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        return Err(TheaterPlayerError::InvalidActSchema {
            act_id,
            reason: joined,
        });
    }

    // 3. Resolve every beat speaker through the offline voice cast bridge.
    let mut resolved_voices: BTreeMap<String, ResolvedVoiceCue> = BTreeMap::new();
    let mut license_records: Vec<AudioAssetLicense> = Vec::with_capacity(act.beats.len());

    let cast_map: BTreeMap<&str, &CastEntry> = act
        .cast
        .iter()
        .map(|entry| (entry.id.as_str(), entry))
        .collect();

    for beat in &act.beats {
        if !resolved_voices.contains_key(&beat.speaker) {
            let resolved =
                resolve_voice_cue_for_profile(voice_manifest, &beat.speaker, distribution_profile)
                    .map_err(|err| {
                        if distribution_profile == DistributionProfile::Commercial {
                            TheaterPlayerError::CommercialLicenseLeak {
                                act_id: act_id.clone(),
                                asset_id: beat.speaker.clone(),
                                reason: err.to_string(),
                            }
                        } else {
                            TheaterPlayerError::VoiceResolutionFailed {
                                act_id: act_id.clone(),
                                speaker: beat.speaker.clone(),
                                reason: err.to_string(),
                            }
                        }
                    })?;

            // Enforce cast-level non_commercial_only flag even if manifest claims cleared.
            let cast_nc = cast_map
                .get(beat.speaker.as_str())
                .is_some_and(|entry| entry.non_commercial_only);
            let profile = voice_manifest.get(&beat.speaker);
            let is_nc = resolved.non_commercial_only || cast_nc;
            let source_kind = if is_nc {
                VoiceSourceKind::WikiClonedVoice
            } else if resolved.resolved_profile_id == CANONICAL_NARRATOR_FALLBACK_ID {
                VoiceSourceKind::NarratorFallbackAha
            } else {
                VoiceSourceKind::OmniVoiceDesignPrompt
            };
            let fallback_design_prompt = profile
                .map(|p| p.omnivoice_design_prompt.clone())
                .filter(|s| !s.trim().is_empty());
            let narrator_fallback_id = profile
                .map(|p| p.fallback_narrator_id.clone())
                .filter(|s| !s.trim().is_empty());

            license_records.push(AudioAssetLicense {
                asset_id: format!("{act_id}.{}", resolved.speaker_id),
                source_kind,
                non_commercial_only: is_nc,
                fallback_design_prompt,
                narrator_fallback_id,
            });
            resolved_voices.insert(beat.speaker.clone(), resolved);
        }
    }

    // 4. Fail-closed commercial audio licensing audit via ef-audio-director.
    let audio_profile = to_audio_distribution_profile(distribution_profile);
    let commercial_gate_report = audit_commercial_audio_gate(&license_records, audio_profile);
    if !commercial_gate_report.passed {
        let blocked = commercial_gate_report
            .blocked_assets
            .first()
            .cloned()
            .unwrap_or_else(|| act_id.clone());
        return Err(TheaterPlayerError::CommercialLicenseLeak {
            act_id,
            asset_id: blocked,
            reason: format!(
                "audio director gate blocked {} asset(s) under Commercial profile",
                commercial_gate_report.blocked_assets.len()
            ),
        });
    }

    // 5. Build and validate monotonic subtitle timeline via ef-voice-cast-bridge.
    let subtitle_inputs: Vec<SubtitleCueInput> = act
        .beats
        .iter()
        .map(|beat| {
            let speaker_name = resolved_voices
                .get(&beat.speaker)
                .map_or_else(|| beat.speaker.clone(), |cue| cue.display_name.clone());
            // Normalize text with pronunciation lexicon tags without mutating raw subtitle cleanup.
            let _formatted = format_tagged_line(
                &beat.text,
                &parse_nv_tags(&beat.nv_tags),
                pronunciation_lexicon,
            );
            SubtitleCueInput::from_beat(beat, speaker_name)
        })
        .collect();
    let normal_subtitles = build_subtitle_timeline(&subtitle_inputs, 0);
    validate_subtitle_timeline(&normal_subtitles).map_err(|err| {
        TheaterPlayerError::SubtitleTimelineInvalid {
            act_id: act_id.clone(),
            reason: err.to_string(),
        }
    })?;

    // Index boss-phase sound events by beat cue ID for tight audio/camera/VFX sync.
    let boss_cue_ids: BTreeSet<&str> = act
        .sound_events
        .iter()
        .filter(|ev| ev.cue_type == SoundCueType::BossPhase)
        .filter_map(|ev| ev.audio_cue_id.as_deref())
        .collect();

    // 6. Step CombatMusicDirector, MixerState, and Choreography compiler in lockstep.
    let mut music_director =
        CombatMusicDirector::from_album(world_album, MusicState::ExplorationAmbient);
    let mut music_events = vec![music_director.start_initial()];
    let mut mixer = MixerState::new();

    let mut frames = Vec::with_capacity(act.beats.len());
    let mut cursor_ms = 0_u64;
    let vfx_pace = speed_mode.to_vfx_pace_mode();

    for (index, (beat, subtitle)) in act.beats.iter().zip(normal_subtitles.iter()).enumerate() {
        let is_boss_cue = boss_cue_ids.contains(beat.audio_cue_id.as_str());
        let target_music_state =
            select_music_state(beat, is_boss_cue, music_director.active_state());
        let events = music_director.transition_to(target_music_state, true);
        music_events.extend(events);

        let base_duration_ms = subtitle.end_ms.saturating_sub(subtitle.start_ms);
        let pause_after_ms = u64::from(beat.pause_ms);
        let scaled_duration_ms = speed_mode.scale_duration_ms(base_duration_ms);
        let scaled_pause_ms = speed_mode.scale_duration_ms(pause_after_ms);

        let frame_ms = if speed_mode == PlaybackSpeedMode::SkipInstant {
            0
        } else {
            cursor_ms
        };
        let end_ms = frame_ms.saturating_add(scaled_duration_ms);

        // Drive sidechain ducking mixer deterministically across spoken/boss cues.
        let spoken = matches!(
            beat.kind,
            BeatKind::Dialogue | BeatKind::Narration | BeatKind::Epigraph
        );
        let duck_duration_u32 = scaled_duration_ms.max(120).min(u64::from(u32::MAX)) as u32;
        if spoken {
            mixer.trigger_cue(AudioBus::Voice, &beat.audio_cue_id, duck_duration_u32);
        }
        if is_boss_cue {
            mixer.trigger_cue(
                AudioBus::SfxMythic,
                format!("sfx.boss.{}", beat.audio_cue_id),
                duck_duration_u32,
            );
        }
        mixer.step_ms(50);
        let music_gain_db = mixer.effective_music_gain_db();

        let vfx_choreography = select_choreography_kind(beat, is_boss_cue)
            .map(|kind| compile_choreography(kind, (index as u64).saturating_add(1), vfx_pace));
        if let Some(ref choreo) = vfx_choreography {
            validate_choreography(choreo).map_err(|err| {
                TheaterPlayerError::VfxChoreographyInvalid {
                    act_id: act_id.clone(),
                    reason: err.to_string(),
                }
            })?;
        }

        let pose = map_beat_to_vrm_pose(beat);
        let viseme_hint = VisemeHint::from_pose_and_text(pose, &subtitle.display_text, spoken);
        let resolved = resolved_voices
            .get(&beat.speaker)
            .expect("speaker resolved in step 3");

        let camera_shot = CameraShotKind::from_beat(beat, is_boss_cue);
        let music_state = music_director.active_state();
        let music_track_id = music_director.track_id_for(music_state);

        frames.push(TheaterCueFrame {
            frame_ms,
            duration_ms: scaled_duration_ms,
            end_ms,
            act_id: act_id.clone(),
            audio_cue_id: beat.audio_cue_id.clone(),
            scene_id: beat.scene_id.clone(),
            speaker: beat.speaker.clone(),
            speaker_display_name: resolved.display_name.clone(),
            resolved_voice_id: resolved.resolved_profile_id.clone(),
            voice_resolution_mode: resolved.mode,
            fallback_applied: resolved.fallback_applied,
            viseme_hint,
            subtitle_text: subtitle.display_text.clone(),
            non_verbal_caption: subtitle.non_verbal_caption.clone(),
            music_state,
            music_track_id,
            music_gain_db,
            camera_shot,
            vfx_choreography,
            spoiler_safe: true,
        });

        let advance_ms = scaled_duration_ms.saturating_add(scaled_pause_ms);
        music_director.advance_ms(advance_ms);
        let recover_ms = advance_ms.min(u64::from(u32::MAX)) as u32;
        mixer.step_ms(recover_ms);

        cursor_ms = if speed_mode == PlaybackSpeedMode::SkipInstant {
            0
        } else {
            end_ms.saturating_add(scaled_pause_ms)
        };
    }

    validate_cue_timeline(&act_id, &frames, speed_mode)?;

    let total_duration_ms = if speed_mode == PlaybackSpeedMode::SkipInstant {
        0
    } else {
        frames.last().map_or(0, |frame| frame.end_ms)
    };
    let blocking_duration_ms = if speed_mode.is_blocking() {
        total_duration_ms
    } else {
        0
    };

    let digest = compute_frames_digest(
        &act_id,
        &frames,
        speed_mode,
        distribution_profile,
        max_unlocked_book,
    );

    Ok(CompiledActTimeline {
        act_id,
        volume_id: act.volume_id.clone(),
        book_ordinal,
        act_number: act.act_number,
        act_title: act.act_title.clone(),
        world_album,
        speed_mode,
        distribution_profile,
        max_unlocked_book,
        total_duration_ms,
        blocking_duration_ms,
        frames,
        music_events,
        commercial_gate_report,
        digest,
    })
}

fn to_audio_distribution_profile(
    profile: DistributionProfile,
) -> ef_audio_director::DistributionProfile {
    match profile {
        DistributionProfile::NonCommercial => ef_audio_director::DistributionProfile::NonCommercial,
        DistributionProfile::Commercial => ef_audio_director::DistributionProfile::Commercial,
    }
}

fn select_music_state(beat: &BeatEntry, is_boss_cue: bool, current: MusicState) -> MusicState {
    if is_boss_cue {
        return MusicState::BossPhaseTwoTransition;
    }
    if beat.is_frame_narrator && matches!(beat.kind, BeatKind::Epigraph) {
        return MusicState::ExplorationAmbient;
    }
    match beat.mood {
        Mood::Neutral => {
            if matches!(beat.camera_shot, CameraShot::WideEstablish) {
                MusicState::MatchSetup
            } else {
                current
            }
        }
        Mood::Relief | Mood::Joy => MusicState::DuelCalm,
        Mood::Suspicion => MusicState::StackTension,
        Mood::Fear => MusicState::BossPhaseOne,
        Mood::Anger => MusicState::CombatEscalation,
        Mood::Sadness => MusicState::DefeatElegy,
    }
}

fn select_choreography_kind(beat: &BeatEntry, is_boss_cue: bool) -> Option<ChoreographyKind> {
    if is_boss_cue {
        return Some(ChoreographyKind::BossPhaseTwoTransition);
    }
    match beat.camera_shot {
        CameraShot::DramaticPush if beat.intensity >= 2 => {
            Some(ChoreographyKind::PlaneswalkerUltimate)
        }
        CameraShot::WideEstablish
            if matches!(beat.kind, BeatKind::Narration) && beat.intensity >= 1 =>
        {
            Some(ChoreographyKind::MythicEtbCutIn)
        }
        _ => None,
    }
}

fn build_showcase_act() -> Stage3dAct {
    let cast = vec![
        CastEntry {
            id: "narrator".to_owned(),
            voice_id: CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
            voicebox_zip: Some("local_mirror/voices/aha_narrator.voicebox.zip".to_owned()),
            avatar_path: None,
            baseline: VoiceBaseline::Measured,
            style: "wry".to_owned(),
            non_commercial_only: false,
            default_stage_zone: StageZone::OffstageNarrator,
        },
        CastEntry {
            id: "stelle".to_owned(),
            voice_id: "vb-stelle-en-01".to_owned(),
            voicebox_zip: Some("local_mirror/voices/stelle.voicebox.zip".to_owned()),
            avatar_path: Some("local_mirror/avatars/stelle.vrm".to_owned()),
            baseline: VoiceBaseline::Low,
            style: "deadpan".to_owned(),
            non_commercial_only: true,
            default_stage_zone: StageZone::Center,
        },
        CastEntry {
            id: "dan_heng".to_owned(),
            voice_id: "vb-dan-heng-en-01".to_owned(),
            voicebox_zip: Some("local_mirror/voices/dan_heng.voicebox.zip".to_owned()),
            avatar_path: Some("local_mirror/avatars/dan_heng.vrm".to_owned()),
            baseline: VoiceBaseline::Measured,
            style: "restraint".to_owned(),
            non_commercial_only: true,
            default_stage_zone: StageZone::StageLeft,
        },
        CastEntry {
            id: "march_7th".to_owned(),
            voice_id: "vb-march-7th-en-01".to_owned(),
            voicebox_zip: Some("local_mirror/voices/march_7th.voicebox.zip".to_owned()),
            avatar_path: Some("local_mirror/avatars/march_7th.vrm".to_owned()),
            baseline: VoiceBaseline::Bright,
            style: "lively".to_owned(),
            non_commercial_only: true,
            default_stage_zone: StageZone::StageRight,
        },
    ];

    let scenes = vec![SceneEntry {
        scene_id: "sc-01-snowline".to_owned(),
        chapter_id: "ch-01".to_owned(),
        title: "Lanterns Over the Snowline".to_owned(),
        pov: "stelle".to_owned(),
        location: "Belobog Overworld Rim".to_owned(),
        lighting_mood: "glacial_blue".to_owned(),
        participants: vec![
            "narrator".to_owned(),
            "stelle".to_owned(),
            "dan_heng".to_owned(),
            "march_7th".to_owned(),
        ],
    }];

    let mut smile_hints = BTreeMap::new();
    smile_hints.insert("mouthSmileLeft".to_owned(), 0.7);
    smile_hints.insert("mouthSmileRight".to_owned(), 0.7);
    smile_hints.insert("jawOpen".to_owned(), 0.45);

    let beats = vec![
        BeatEntry {
            audio_cue_id: "cue-001".to_owned(),
            chapter_id: "ch-01".to_owned(),
            scene_id: "sc-01-snowline".to_owned(),
            speaker: "narrator".to_owned(),
            is_frame_narrator: true,
            kind: BeatKind::Narration,
            stage_zone: StageZone::OffstageNarrator,
            stereo_pan: 0.0,
            camera_shot: CameraShot::WideEstablish,
            lighting_mood: "glacial_blue".to_owned(),
            mood: Mood::Neutral,
            intensity: 1,
            pace: Pace::Normal,
            pause_ms: 250,
            nv_tags: vec!["[sigh]".to_owned()],
            facial_expression: "wry".to_owned(),
            blendshape_hint: BTreeMap::new(),
            vocal_fx: VocalFx::AeonResonance,
            text: "Wind carved frost across the iron rail while the Express slowed.".to_owned(),
            omnivoice_performance_text: None,
            qwen_performance_text: None,
            qwen_instruct: None,
        },
        BeatEntry {
            audio_cue_id: "cue-002".to_owned(),
            chapter_id: "ch-01".to_owned(),
            scene_id: "sc-01-snowline".to_owned(),
            speaker: "march_7th".to_owned(),
            is_frame_narrator: false,
            kind: BeatKind::Dialogue,
            stage_zone: StageZone::StageRight,
            stereo_pan: 0.35,
            camera_shot: CameraShot::MediumTwoShot,
            lighting_mood: "lantern_amber".to_owned(),
            mood: Mood::Joy,
            intensity: 1,
            pace: Pace::Fast,
            pause_ms: 200,
            nv_tags: vec!["[laugh]".to_owned()],
            facial_expression: "bright".to_owned(),
            blendshape_hint: smile_hints,
            vocal_fx: VocalFx::None,
            text: "Look at those amber lamps! That has to be the city.".to_owned(),
            omnivoice_performance_text: None,
            qwen_performance_text: None,
            qwen_instruct: None,
        },
        BeatEntry {
            audio_cue_id: "cue-003".to_owned(),
            chapter_id: "ch-01".to_owned(),
            scene_id: "sc-01-snowline".to_owned(),
            speaker: "dan_heng".to_owned(),
            is_frame_narrator: false,
            kind: BeatKind::Dialogue,
            stage_zone: StageZone::StageLeft,
            stereo_pan: -0.35,
            camera_shot: CameraShot::CloseupDialogue,
            lighting_mood: "glacial_blue".to_owned(),
            mood: Mood::Suspicion,
            intensity: 1,
            pace: Pace::Slow,
            pause_ms: 220,
            nv_tags: Vec::new(),
            facial_expression: "guarded".to_owned(),
            blendshape_hint: BTreeMap::new(),
            vocal_fx: VocalFx::None,
            text: "[whisper] Keep your voice low. Sensors track every lantern out here.".to_owned(),
            omnivoice_performance_text: None,
            qwen_performance_text: None,
            qwen_instruct: None,
        },
        BeatEntry {
            audio_cue_id: "cue-004".to_owned(),
            chapter_id: "ch-01".to_owned(),
            scene_id: "sc-01-snowline".to_owned(),
            speaker: "stelle".to_owned(),
            is_frame_narrator: false,
            kind: BeatKind::Dialogue,
            stage_zone: StageZone::Center,
            stereo_pan: 0.0,
            camera_shot: CameraShot::DramaticPush,
            lighting_mood: "crimson_alert".to_owned(),
            mood: Mood::Anger,
            intensity: 2,
            pace: Pace::Normal,
            pause_ms: 300,
            nv_tags: vec!["[gasp]".to_owned()],
            facial_expression: "focused".to_owned(),
            blendshape_hint: BTreeMap::new(),
            vocal_fx: VocalFx::StellaronWhisper,
            text: "Too late. Something heavy just woke under the ridge.".to_owned(),
            omnivoice_performance_text: None,
            qwen_performance_text: None,
            qwen_instruct: None,
        },
        BeatEntry {
            audio_cue_id: "cue-005".to_owned(),
            chapter_id: "ch-01".to_owned(),
            scene_id: "sc-01-snowline".to_owned(),
            speaker: "narrator".to_owned(),
            is_frame_narrator: true,
            kind: BeatKind::Narration,
            stage_zone: StageZone::OffstageNarrator,
            stereo_pan: 0.0,
            camera_shot: CameraShot::NarratorOverlook,
            lighting_mood: "twilight_slate".to_owned(),
            mood: Mood::Relief,
            intensity: 0,
            pace: Pace::Slow,
            pause_ms: 0,
            nv_tags: Vec::new(),
            facial_expression: "calm".to_owned(),
            blendshape_hint: BTreeMap::new(),
            vocal_fx: VocalFx::AeonResonance,
            text: "And so the snowfield drew the curtain back on Act One.".to_owned(),
            omnivoice_performance_text: None,
            qwen_performance_text: None,
            qwen_instruct: None,
        },
    ];

    let sound_events = vec![SoundEvent {
        audio_cue_id: Some("cue-004".to_owned()),
        chapter_id: Some("ch-01".to_owned()),
        scene_id: Some("sc-01-snowline".to_owned()),
        cue_type: SoundCueType::BossPhase,
        track_id: Some("ost.jvi.boss_phase_two_transition".to_owned()),
        phase: Some(2),
        detail: Some("Automaton awakening beneath the ridge".to_owned()),
    }];

    Stage3dAct {
        schema_version: STAGE3D_SCHEMA_VERSION.to_owned(),
        volume_id: "book-01".to_owned(),
        book_title: "Jarilo Overlook".to_owned(),
        act_number: 1,
        act_title: "Act One: Lanterns Over the Snowline".to_owned(),
        narrator_persona: "aeon_frame_narrator".to_owned(),
        narrator_voice_id: CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
        distribution_profile: DistributionProfile::NonCommercial,
        cast,
        scenes,
        beats,
        sound_events,
    }
}
