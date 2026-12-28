//! Compiles parsed HSR-MD scripts into deterministic Stage3D timelines, camera shots,
//! lighting presets, boss phase transitions, and VFX choreography beats with 0 ms skip safety.

use std::collections::{BTreeMap, BTreeSet};

use ef_hsr_story_campaign_complete::build_campaign_catalog;
use ef_stage3d_core::{
    BeatEntry, BeatKind, CameraShot, CastEntry, DistributionProfile, Mood, Pace,
    STAGE3D_SCHEMA_VERSION, SceneEntry, SoundCueType, SoundEvent, Stage3dAct, StageZone, VocalFx,
    VoiceBaseline, validate_act,
};
use ef_stage3d_theater_player::{
    CompiledActTimeline, FNV1A_OFFSET_BASIS, FNV1A_PRIME, PlaybackSpeedMode, Stage3dTheaterPlayer,
    WorldAlbum, format_act_id, validate_cue_timeline,
};
use ef_vfx_timeline::{
    ChoreographyKind, CompiledChoreography, compile_choreography, validate_choreography,
};
use serde::{Deserialize, Serialize};

use crate::error::HsrmdCompilerError;
use crate::parser::{
    FRAME_NARRATOR_SPEAKER, FRAME_NARRATOR_VOICE_ID, HsrmdDocument, HsrmdTurn, parse_hsrmd,
};
use crate::spoiler::{
    EARLY_FIREWALL_MAX_BOOK_ORDINAL, SpoilerScanReport, audit_compiled_act_spoiler_firewall,
    audit_document_spoiler_firewall, classify_volume_book_ordinal, contains_restricted_alias,
};

/// Deterministic stage lighting preset derived from scene mood and boss phase escalation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledStagePreset {
    /// Logical lighting mood identifier (for example `"cool_slate"`, `"crimson_rupture"`).
    pub lighting_mood: String,
    /// Hex color tint for ambient fill lighting.
    pub ambient_hex: String,
    /// Normalized directional key light intensity (`0.0..=2.0`).
    pub key_light_intensity: f32,
    /// Volumetric atmospheric fog density (`0.0..=1.0`).
    pub fog_density: f32,
}

/// Synchronized boss phase transition cue combining lighting, audio track, and VFX choreography.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledBossTransitionCue {
    /// Cue identifier matching the triggering beat.
    pub audio_cue_id: String,
    /// Boss phase ordinal (`>= 1`).
    pub phase: u32,
    /// Optional boss display name (spoiler-checked).
    pub boss_name: Option<String>,
    /// Optional soundtrack or stinger track identifier.
    pub music_track_id: Option<String>,
    /// Lighting preset triggered on phase transition.
    pub lighting_preset: CompiledStagePreset,
    /// Synchronized VFX choreography compiled under the requested speed mode.
    pub choreography: CompiledChoreography,
}

/// Compilation options controlling speed mode, licensing profile, Spoiler Firewall ceiling,
/// and soundtrack album selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrmdCompileOptions {
    /// Playback speed mode (`Normal1x`, `Turbo2x`, `SkipInstant`).
    pub speed_mode: PlaybackSpeedMode,
    /// Distribution profile enforced for voice licensing checks.
    pub distribution_profile: DistributionProfile,
    /// Highest book ordinal unlocked for the Spoiler Firewall.
    pub max_unlocked_book: u32,
    /// Optional explicit soundtrack album override.
    pub world_album: Option<WorldAlbum>,
    /// Optional extra FNV-1a token hashes to enforce during Spoiler Firewall scanning.
    pub extra_forbidden_hashes: Vec<u64>,
}

impl Default for HsrmdCompileOptions {
    fn default() -> Self {
        Self {
            speed_mode: PlaybackSpeedMode::Normal1x,
            distribution_profile: DistributionProfile::NonCommercial,
            max_unlocked_book: 5,
            world_album: None,
            extra_forbidden_hashes: Vec::new(),
        }
    }
}

/// Complete compiled Stage3D package emitted from an HSR-MD script.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledHsrmdStage {
    /// Stable act identifier (`<volume_id>-act-<act_number:02>`).
    pub act_id: String,
    /// Source volume identifier.
    pub volume_id: String,
    /// Resolved 1-based book ordinal.
    pub book_ordinal: u32,
    /// Internal frame narrator persona lock (`"aeon_aha_nihilux"`).
    pub narrator_persona: String,
    /// Commercially cleared fallback voice ID for the frame narrator.
    pub narrator_voice_id: String,
    /// Active soundtrack album used by the theater player.
    pub world_album: WorldAlbum,
    /// Speed mode applied during compilation.
    pub speed_mode: PlaybackSpeedMode,
    /// Distribution profile enforced during compilation.
    pub distribution_profile: DistributionProfile,
    /// Spoiler Firewall scan report confirming zero early-volume alias leaks.
    pub spoiler_report: SpoilerScanReport,
    /// Compiled and schema-validated Stage3D v1.0 act interchange document.
    pub stage3d_act: Stage3dAct,
    /// Compiled synchronized theater playback timeline.
    pub theater_timeline: CompiledActTimeline,
    /// Ordered per-beat lighting presets aligned 1:1 with `stage3d_act.beats`.
    pub lighting_presets: Vec<CompiledStagePreset>,
    /// Compiled boss phase transitions with lighting and VFX choreography.
    pub boss_transitions: Vec<CompiledBossTransitionCue>,
    /// All validated VFX choreographies compiled for this act.
    pub vfx_choreographies: Vec<CompiledChoreography>,
    /// Total compiled duration in milliseconds (`0` under `SkipInstant`).
    pub total_duration_ms: u64,
    /// Blocking duration in milliseconds (`0` under `SkipInstant`).
    pub blocking_duration_ms: u64,
    /// Total extracted OmniVoice and stage-performance tags.
    pub omnivoice_tag_count: usize,
    /// Total parsed `<!-- @dir -->` direction cues.
    pub direction_cue_count: usize,
    /// Deterministic 64-bit FNV-1a digest over the compiled package.
    pub digest: u64,
}

/// Maps a volume ID and optional frontmatter hint to the canonical [`WorldAlbum`].
#[must_use]
pub fn infer_world_album(volume_id: &str, hint: Option<&str>) -> WorldAlbum {
    if let Some(raw) = hint {
        match raw.trim().to_ascii_lowercase().as_str() {
            "hss" | "herta_space_station" => return WorldAlbum::Hss,
            "jvi" | "jarilo" | "belobog" => return WorldAlbum::Jvi,
            "xlu" | "luofu" | "xianzhou" => return WorldAlbum::Xlu,
            "pen" | "pnc" | "penacony" => return WorldAlbum::Pnc,
            "amp" | "amphoreus" => return WorldAlbum::Amp,
            _ => {}
        }
    }

    let lower = volume_id.trim().to_ascii_lowercase();
    if lower.starts_with("book-01") || lower.starts_with("n1-") || lower.starts_with("nc") {
        WorldAlbum::Hss
    } else if lower.starts_with("book-02") || lower.starts_with("n2-") {
        WorldAlbum::Jvi
    } else if lower.starts_with("book-03") || lower.starts_with("n3-") {
        WorldAlbum::Xlu
    } else if lower.starts_with("book-04") || lower.starts_with("n4-") {
        WorldAlbum::Pnc
    } else {
        WorldAlbum::Amp
    }
}

/// Returns the deterministic [`CompiledStagePreset`] for a lighting mood string.
#[must_use]
pub fn lighting_preset_for_mood(mood_name: &str, is_boss_phase: bool) -> CompiledStagePreset {
    let lower = mood_name.trim().to_ascii_lowercase();
    if is_boss_phase && (lower.is_empty() || lower == "cool_slate") {
        return CompiledStagePreset {
            lighting_mood: "crimson_rupture".to_owned(),
            ambient_hex: "#4a121b".to_owned(),
            key_light_intensity: 1.65,
            fog_density: 0.42,
        };
    }

    match lower.as_str() {
        "crimson_rupture" | "boss_crimson" | "crimson" => CompiledStagePreset {
            lighting_mood: "crimson_rupture".to_owned(),
            ambient_hex: "#4a121b".to_owned(),
            key_light_intensity: 1.65,
            fog_density: 0.42,
        },
        "amber_alert" | "alert" => CompiledStagePreset {
            lighting_mood: "amber_alert".to_owned(),
            ambient_hex: "#5c3410".to_owned(),
            key_light_intensity: 1.35,
            fog_density: 0.28,
        },
        "frost_dawn" | "everwinter" | "belobog_frost" => CompiledStagePreset {
            lighting_mood: "frost_dawn".to_owned(),
            ambient_hex: "#273f5b".to_owned(),
            key_light_intensity: 1.15,
            fog_density: 0.35,
        },
        "rain_lantern_cool" | "jade_lantern" => CompiledStagePreset {
            lighting_mood: "rain_lantern_cool".to_owned(),
            ambient_hex: "#1c3338".to_owned(),
            key_light_intensity: 0.95,
            fog_density: 0.30,
        },
        "golden_dream" | "penacony_gilt" => CompiledStagePreset {
            lighting_mood: "golden_dream".to_owned(),
            ambient_hex: "#52411a".to_owned(),
            key_light_intensity: 1.40,
            fog_density: 0.22,
        },
        "aeon_void" | "cosmic_dusk" => CompiledStagePreset {
            lighting_mood: "aeon_void".to_owned(),
            ambient_hex: "#181529".to_owned(),
            key_light_intensity: 0.85,
            fog_density: 0.48,
        },
        _ => CompiledStagePreset {
            lighting_mood: if lower.is_empty() {
                "cool_slate".to_owned()
            } else {
                lower
            },
            ambient_hex: "#252f3f".to_owned(),
            key_light_intensity: 1.0,
            fog_density: 0.18,
        },
    }
}

/// Parses and compiles raw HSR-MD text directly into a validated [`CompiledHsrmdStage`].
///
/// # Errors
/// Returns [`HsrmdCompilerError`] on parse errors, Spoiler Firewall violations, schema errors,
/// theater licensing failures, or skip-latency violations.
pub fn compile_hsrmd_to_stage(
    source: &str,
    options: &HsrmdCompileOptions,
) -> Result<CompiledHsrmdStage, HsrmdCompilerError> {
    let doc = parse_hsrmd(source)?;
    compile_document_to_stage(&doc, options)
}

/// Compiles a pre-parsed [`HsrmdDocument`] into a validated [`CompiledHsrmdStage`].
///
/// # Errors
/// Returns [`HsrmdCompilerError`] on Spoiler Firewall violations, schema errors, theater
/// licensing failures, VFX validation failures, or skip-latency violations.
pub fn compile_document_to_stage(
    doc: &HsrmdDocument,
    options: &HsrmdCompileOptions,
) -> Result<CompiledHsrmdStage, HsrmdCompilerError> {
    // 1. Fail-closed Spoiler Firewall audit across all prose, front-matter, and stage captions.
    let spoiler_report = audit_document_spoiler_firewall(doc, &options.extra_forbidden_hashes)?;
    let book_ordinal = classify_volume_book_ordinal(&doc.frontmatter.volume_id)?;
    let act_id = format_act_id(&doc.frontmatter.volume_id, doc.frontmatter.act_number);

    // 2. Resolve canonical book title from ef-hsr-story-campaign-complete catalog when available.
    let catalog = build_campaign_catalog().ok();
    let book_title = doc
        .frontmatter
        .book_title
        .clone()
        .or_else(|| {
            catalog
                .as_ref()
                .and_then(|c| c.find_volume(&doc.frontmatter.volume_id))
                .map(|v| v.title.clone())
        })
        .unwrap_or_else(|| doc.frontmatter.volume_id.clone());

    let world_album = options.world_album.unwrap_or_else(|| {
        infer_world_album(
            &doc.frontmatter.volume_id,
            doc.frontmatter.world_album.as_deref(),
        )
    });

    // 3. Build Stage3D cast roster preserving canonical narrator and fallback attributes.
    let cast = build_cast_roster(&doc.turns);

    // 4. Build scene entries with participating speaker lists.
    let mut scene_participants: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for turn in &doc.turns {
        scene_participants
            .entry(turn.scene_id.as_str())
            .or_default()
            .insert(turn.speaker.as_str());
    }
    let scenes: Vec<SceneEntry> = doc
        .scenes
        .iter()
        .map(|sc| SceneEntry {
            scene_id: sc.scene_id.clone(),
            chapter_id: sc.chapter_id.clone(),
            title: sc.title.clone(),
            pov: sc.pov.clone(),
            location: sc.location.clone(),
            lighting_mood: sc.lighting_mood.clone(),
            participants: scene_participants
                .get(sc.scene_id.as_str())
                .map(|set| set.iter().copied().map(str::to_owned).collect())
                .unwrap_or_default(),
        })
        .collect();

    let scene_lighting: BTreeMap<&str, &str> = doc
        .scenes
        .iter()
        .map(|sc| (sc.scene_id.as_str(), sc.lighting_mood.as_str()))
        .collect();

    // 5. Convert parsed turns into Stage3D beats, sound events, lighting presets, and VFX beats.
    let vfx_pace = options.speed_mode.to_vfx_pace_mode();
    let mut beats = Vec::with_capacity(doc.turns.len());
    let mut sound_events = Vec::new();
    let mut lighting_presets = Vec::with_capacity(doc.turns.len());
    let mut boss_transitions = Vec::new();
    let mut vfx_choreographies = Vec::new();

    for (turn_idx, turn) in doc.turns.iter().enumerate() {
        let dir = turn.direction.as_ref();
        let is_boss_phase = turn.boss_phase.is_some();

        let (default_zone, default_pan) = default_zone_and_pan(&turn.speaker, turn_idx);
        let stage_zone = dir.and_then(|d| d.stage_zone).unwrap_or(default_zone);
        let stereo_pan = dir.and_then(|d| d.stereo_pan).unwrap_or(default_pan);

        let camera_shot = dir
            .and_then(|d| d.camera_shot)
            .unwrap_or_else(|| select_camera_shot(turn, turn_idx == 0, is_boss_phase));

        let raw_lighting = dir
            .and_then(|d| d.lighting_mood.as_deref())
            .or_else(|| {
                turn.boss_phase
                    .as_ref()
                    .and_then(|b| b.lighting_mood.as_deref())
            })
            .or_else(|| scene_lighting.get(turn.scene_id.as_str()).copied())
            .unwrap_or("cool_slate");
        let preset = lighting_preset_for_mood(raw_lighting, is_boss_phase);

        let mood = dir.and_then(|d| d.mood).unwrap_or(if is_boss_phase {
            Mood::Anger
        } else {
            Mood::Neutral
        });
        let intensity = dir
            .and_then(|d| d.intensity)
            .unwrap_or(if is_boss_phase { 2 } else { 0 });
        let pace = dir.and_then(|d| d.pace).unwrap_or(Pace::Normal);
        let pause_ms = dir.and_then(|d| d.pause_ms).unwrap_or(250);
        let vocal_fx = dir.and_then(|d| d.vocal_fx).unwrap_or(
            if turn.is_frame_narrator && matches!(turn.kind, BeatKind::Narration) {
                VocalFx::AeonResonance
            } else {
                VocalFx::None
            },
        );
        let facial_expression = dir
            .and_then(|d| d.facial_expression.clone())
            .unwrap_or_else(|| default_expression(mood, intensity));

        let nv_tag_tokens: Vec<String> = turn.nv_tags.iter().map(|t| t.token.clone()).collect();

        for sound in &turn.sound_directives {
            sound_events.push(SoundEvent {
                audio_cue_id: Some(turn.audio_cue_id.clone()),
                chapter_id: Some(turn.chapter_id.clone()),
                scene_id: Some(turn.scene_id.clone()),
                cue_type: sound.cue_type,
                track_id: sound.track_id.clone(),
                phase: sound.phase,
                detail: sound.detail.clone(),
            });
        }

        if let Some(boss) = &turn.boss_phase {
            let track_id = boss
                .track_id
                .clone()
                .or_else(|| Some("ost.boss_phase_two_transition".to_owned()));
            sound_events.push(SoundEvent {
                audio_cue_id: Some(turn.audio_cue_id.clone()),
                chapter_id: Some(turn.chapter_id.clone()),
                scene_id: Some(turn.scene_id.clone()),
                cue_type: SoundCueType::BossPhase,
                track_id: track_id.clone(),
                phase: Some(boss.phase),
                detail: boss.detail.clone().or_else(|| boss.boss_name.clone()),
            });

            let choreo = compile_choreography(
                ChoreographyKind::BossPhaseTwoTransition,
                u64::try_from(turn_idx).unwrap_or(0).saturating_add(1),
                vfx_pace,
            );
            validate_choreography(&choreo).map_err(|err| {
                HsrmdCompilerError::VfxTimelineInvalid {
                    act_id: act_id.clone(),
                    reason: err.to_string(),
                }
            })?;
            if options.speed_mode == PlaybackSpeedMode::SkipInstant
                && choreo.blocking_duration_ms != 0
            {
                return Err(HsrmdCompilerError::SkipLatencyViolation {
                    act_id: act_id.clone(),
                    blocking_ms: choreo.blocking_duration_ms,
                });
            }
            vfx_choreographies.push(choreo.clone());
            boss_transitions.push(CompiledBossTransitionCue {
                audio_cue_id: turn.audio_cue_id.clone(),
                phase: boss.phase,
                boss_name: boss.boss_name.clone(),
                music_track_id: track_id,
                lighting_preset: preset.clone(),
                choreography: choreo,
            });
        } else if intensity == 2 {
            let choreo = compile_choreography(
                ChoreographyKind::PlaneswalkerUltimate,
                u64::try_from(turn_idx).unwrap_or(0).saturating_add(1),
                vfx_pace,
            );
            validate_choreography(&choreo).map_err(|err| {
                HsrmdCompilerError::VfxTimelineInvalid {
                    act_id: act_id.clone(),
                    reason: err.to_string(),
                }
            })?;
            if options.speed_mode == PlaybackSpeedMode::SkipInstant
                && choreo.blocking_duration_ms != 0
            {
                return Err(HsrmdCompilerError::SkipLatencyViolation {
                    act_id: act_id.clone(),
                    blocking_ms: choreo.blocking_duration_ms,
                });
            }
            vfx_choreographies.push(choreo);
        }

        lighting_presets.push(preset.clone());
        beats.push(BeatEntry {
            audio_cue_id: turn.audio_cue_id.clone(),
            chapter_id: turn.chapter_id.clone(),
            scene_id: turn.scene_id.clone(),
            speaker: turn.speaker.clone(),
            is_frame_narrator: turn.is_frame_narrator,
            kind: turn.kind,
            stage_zone,
            stereo_pan,
            camera_shot,
            lighting_mood: preset.lighting_mood,
            mood,
            intensity,
            pace,
            pause_ms,
            nv_tags: nv_tag_tokens,
            facial_expression,
            blendshape_hint: BTreeMap::new(),
            vocal_fx,
            text: turn.clean_text.clone(),
            omnivoice_performance_text: Some(turn.omnivoice_text.clone()),
            qwen_performance_text: Some(turn.clean_text.clone()),
            qwen_instruct: Some(format!(
                "{} {mood:?} intensity={intensity} pace={pace:?}",
                turn.speaker
            )),
        });
    }

    let stage3d_narrator_persona = if book_ordinal <= EARLY_FIREWALL_MAX_BOOK_ORDINAL
        && contains_restricted_alias(
            &doc.frontmatter.narrator_persona,
            &options.extra_forbidden_hashes,
        ) {
        "aeon_aha".to_owned()
    } else {
        doc.frontmatter.narrator_persona.clone()
    };

    let stage3d_act = Stage3dAct {
        schema_version: STAGE3D_SCHEMA_VERSION.to_owned(),
        volume_id: doc.frontmatter.volume_id.clone(),
        book_title,
        act_number: doc.frontmatter.act_number,
        act_title: doc.frontmatter.act_title.clone(),
        narrator_persona: stage3d_narrator_persona,
        narrator_voice_id: FRAME_NARRATOR_VOICE_ID.to_owned(),
        distribution_profile: options.distribution_profile,
        cast,
        scenes,
        beats,
        sound_events,
    };

    // 6. Validate synthesized Stage3D act (delegating Commercial fallback enforcement to theater player).
    let mut structural_act = stage3d_act.clone();
    structural_act.distribution_profile = DistributionProfile::NonCommercial;
    if let Err(errors) = validate_act(&structural_act) {
        let joined = errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        return Err(HsrmdCompilerError::Stage3dSchemaInvalid {
            act_id,
            reason: joined,
        });
    }
    audit_compiled_act_spoiler_firewall(&stage3d_act, &options.extra_forbidden_hashes)?;

    // 7. Compile synchronized Stage3D theater timeline via ef-stage3d-theater-player.
    let player = Stage3dTheaterPlayer::new(
        options.speed_mode,
        options.distribution_profile,
        options.max_unlocked_book,
    );
    let theater_timeline = player.compile_act(&stage3d_act, world_album)?;
    validate_cue_timeline(&act_id, &theater_timeline.frames, options.speed_mode)?;

    if options.speed_mode == PlaybackSpeedMode::SkipInstant
        && (theater_timeline.total_duration_ms != 0 || theater_timeline.blocking_duration_ms != 0)
    {
        return Err(HsrmdCompilerError::SkipLatencyViolation {
            act_id,
            blocking_ms: theater_timeline
                .blocking_duration_ms
                .max(theater_timeline.total_duration_ms),
        });
    }

    let total_duration_ms = theater_timeline.total_duration_ms;
    let blocking_duration_ms = theater_timeline.blocking_duration_ms;
    let digest = compute_stage_digest(
        &act_id,
        options.speed_mode,
        options.distribution_profile,
        theater_timeline.digest,
        &lighting_presets,
        &boss_transitions,
        &vfx_choreographies,
    );

    Ok(CompiledHsrmdStage {
        act_id,
        volume_id: doc.frontmatter.volume_id.clone(),
        book_ordinal,
        narrator_persona: doc.frontmatter.narrator_persona.clone(),
        narrator_voice_id: FRAME_NARRATOR_VOICE_ID.to_owned(),
        world_album,
        speed_mode: options.speed_mode,
        distribution_profile: options.distribution_profile,
        spoiler_report,
        stage3d_act,
        theater_timeline,
        lighting_presets,
        boss_transitions,
        vfx_choreographies,
        total_duration_ms,
        blocking_duration_ms,
        omnivoice_tag_count: doc.omnivoice_tag_count,
        direction_cue_count: doc.direction_cue_count,
        digest,
    })
}

fn build_cast_roster(turns: &[HsrmdTurn]) -> Vec<CastEntry> {
    let mut ids: BTreeSet<&str> = BTreeSet::new();
    ids.insert(FRAME_NARRATOR_SPEAKER);
    for turn in turns {
        ids.insert(turn.speaker.as_str());
    }

    ids.into_iter().map(canonical_cast_entry).collect()
}

fn canonical_cast_entry(speaker_id: &str) -> CastEntry {
    match speaker_id {
        FRAME_NARRATOR_SPEAKER => CastEntry {
            id: FRAME_NARRATOR_SPEAKER.to_owned(),
            voice_id: FRAME_NARRATOR_VOICE_ID.to_owned(),
            voicebox_zip: Some("local_mirror/voices/aha_narrator.voicebox.zip".to_owned()),
            avatar_path: None,
            baseline: VoiceBaseline::Measured,
            style: "wry cosmic storyteller".to_owned(),
            non_commercial_only: false,
            default_stage_zone: StageZone::OffstageNarrator,
        },
        "stelle" => CastEntry {
            id: "stelle".to_owned(),
            voice_id: "vb-stelle-en-01".to_owned(),
            voicebox_zip: Some("local_mirror/voices/stelle.voicebox.zip".to_owned()),
            avatar_path: None,
            baseline: VoiceBaseline::Low,
            style: "deadpan".to_owned(),
            non_commercial_only: true,
            default_stage_zone: StageZone::Center,
        },
        "dan_heng" => CastEntry {
            id: "dan_heng".to_owned(),
            voice_id: "vb-dan-heng-en-01".to_owned(),
            voicebox_zip: Some("local_mirror/voices/dan_heng.voicebox.zip".to_owned()),
            avatar_path: None,
            baseline: VoiceBaseline::Measured,
            style: "measured scholarly".to_owned(),
            non_commercial_only: true,
            default_stage_zone: StageZone::StageLeft,
        },
        "march_7th" => CastEntry {
            id: "march_7th".to_owned(),
            voice_id: "vb-march-7th-en-01".to_owned(),
            voicebox_zip: Some("local_mirror/voices/march_7th.voicebox.zip".to_owned()),
            avatar_path: None,
            baseline: VoiceBaseline::Bright,
            style: "lively inquisitive".to_owned(),
            non_commercial_only: true,
            default_stage_zone: StageZone::StageRight,
        },
        "herta" => CastEntry {
            id: "herta".to_owned(),
            voice_id: "vb-herta-en-01".to_owned(),
            voicebox_zip: Some("local_mirror/voices/herta.voicebox.zip".to_owned()),
            avatar_path: None,
            baseline: VoiceBaseline::Brisk,
            style: "aloof genius".to_owned(),
            non_commercial_only: true,
            default_stage_zone: StageZone::Upstage,
        },
        "bronya" => CastEntry {
            id: "bronya".to_owned(),
            voice_id: "vb-bronya-en-01".to_owned(),
            voicebox_zip: Some("local_mirror/voices/bronya.voicebox.zip".to_owned()),
            avatar_path: None,
            baseline: VoiceBaseline::Measured,
            style: "steady diplomatic".to_owned(),
            non_commercial_only: true,
            default_stage_zone: StageZone::StageLeft,
        },
        "seele" => CastEntry {
            id: "seele".to_owned(),
            voice_id: "vb-seele-en-01".to_owned(),
            voicebox_zip: Some("local_mirror/voices/seele.voicebox.zip".to_owned()),
            avatar_path: None,
            baseline: VoiceBaseline::Brisk,
            style: "fierce blunt".to_owned(),
            non_commercial_only: true,
            default_stage_zone: StageZone::StageRight,
        },
        "firefly" => CastEntry {
            id: "firefly".to_owned(),
            voice_id: "vb-firefly-en-01".to_owned(),
            voicebox_zip: Some("local_mirror/voices/firefly.voicebox.zip".to_owned()),
            avatar_path: None,
            baseline: VoiceBaseline::Neutral,
            style: "earnest resolve".to_owned(),
            non_commercial_only: true,
            default_stage_zone: StageZone::Center,
        },
        "sunday" => CastEntry {
            id: "sunday".to_owned(),
            voice_id: "vb-sunday-en-01".to_owned(),
            voicebox_zip: Some("local_mirror/voices/sunday.voicebox.zip".to_owned()),
            avatar_path: None,
            baseline: VoiceBaseline::Measured,
            style: "velvet ceremonial".to_owned(),
            non_commercial_only: true,
            default_stage_zone: StageZone::Upstage,
        },
        other => CastEntry {
            id: other.to_owned(),
            voice_id: format!("vb-{}-en-01", other.replace('_', "-")),
            voicebox_zip: None,
            avatar_path: None,
            baseline: VoiceBaseline::Neutral,
            style: "dramatic".to_owned(),
            non_commercial_only: true,
            default_stage_zone: StageZone::Center,
        },
    }
}

fn default_zone_and_pan(speaker: &str, turn_idx: usize) -> (StageZone, f32) {
    if speaker == FRAME_NARRATOR_SPEAKER {
        return (StageZone::OffstageNarrator, 0.0);
    }
    match speaker {
        "dan_heng" | "bronya" => (StageZone::StageLeft, -0.35),
        "march_7th" | "seele" => (StageZone::StageRight, 0.35),
        "herta" | "sunday" => (StageZone::Upstage, 0.0),
        "stelle" | "firefly" => (StageZone::Center, 0.0),
        _ => match turn_idx % 3 {
            0 => (StageZone::Center, 0.0),
            1 => (StageZone::StageLeft, -0.35),
            _ => (StageZone::StageRight, 0.35),
        },
    }
}

fn select_camera_shot(turn: &HsrmdTurn, is_opening: bool, is_boss_phase: bool) -> CameraShot {
    if is_boss_phase {
        return CameraShot::DramaticPush;
    }
    if turn.is_frame_narrator {
        if is_opening {
            return CameraShot::WideEstablish;
        }
        return CameraShot::NarratorOverlook;
    }
    if !turn.nv_tags.is_empty() {
        return CameraShot::CloseupDialogue;
    }
    CameraShot::MediumTwoShot
}

fn default_expression(mood: Mood, intensity: u8) -> String {
    match (mood, intensity) {
        (Mood::Neutral, _) => "neutral_calm",
        (Mood::Relief, _) => "relief_soft",
        (Mood::Suspicion, _) => "suspicion_narrow",
        (Mood::Joy, 0) => "joy_warm",
        (Mood::Joy, _) => "joy_laugh",
        (Mood::Fear, _) => "fear_wide",
        (Mood::Anger, 2) => "anger_fierce",
        (Mood::Anger, _) => "anger_tense",
        (Mood::Sadness, _) => "sadness_soft",
    }
    .to_owned()
}

fn fold_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

fn compute_stage_digest(
    act_id: &str,
    speed_mode: PlaybackSpeedMode,
    profile: DistributionProfile,
    theater_digest: u64,
    lighting_presets: &[CompiledStagePreset],
    boss_transitions: &[CompiledBossTransitionCue],
    vfx_choreographies: &[CompiledChoreography],
) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    hash = fold_bytes(hash, act_id.as_bytes());
    hash = fold_bytes(hash, speed_mode.label().as_bytes());
    hash = fold_bytes(
        hash,
        &[u8::from(profile == DistributionProfile::Commercial)],
    );
    hash = fold_bytes(hash, &theater_digest.to_le_bytes());
    for preset in lighting_presets {
        hash = fold_bytes(hash, preset.lighting_mood.as_bytes());
        hash = fold_bytes(hash, preset.ambient_hex.as_bytes());
        hash = fold_bytes(hash, &preset.key_light_intensity.to_bits().to_le_bytes());
    }
    for boss in boss_transitions {
        hash = fold_bytes(hash, boss.audio_cue_id.as_bytes());
        hash = fold_bytes(hash, &boss.phase.to_le_bytes());
        hash = fold_bytes(hash, &boss.choreography.digest.to_le_bytes());
    }
    for vfx in vfx_choreographies {
        hash = fold_bytes(hash, &vfx.digest.to_le_bytes());
    }
    hash
}
