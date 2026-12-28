//! `calibre-studio`-compatible `StudioSnapshotV1` JSON exporter with narrator lock,
//! HOYO-MiX boss-phase `StemTrack` cue sheets, and FIPS 180-4 SHA-256 manifest digests.

use std::collections::BTreeMap;

use ef_audio_director::{CombatMusicDirector, MusicCueEvent, MusicState, WorldAlbum, db_to_linear};
use ef_audio_playback_bridge::{BossTransitionMode, HsrAudioManifestBundle, PronunciationEntry};
use ef_release_packager::{sha256_hex, validate_sha256_hex};
use ef_voice_cast_bridge::{NonVerbalTag, format_tagged_line, parse_nv_tags};
use serde::{Deserialize, Serialize};

use crate::error::AudiobookExportError;
use crate::lexicon::ExportPronunciationLexicon;
use crate::licensing::{
    CANONICAL_NARRATOR_NAME, CANONICAL_NARRATOR_SPEAKER_ID, CANONICAL_NARRATOR_UUID,
    DistributionProfile, enforce_cast_licensing,
};

/// Schema identifier emitted inside [`StudioSnapshotV1::schema_version`].
pub const STUDIO_SNAPSHOT_SCHEMA_VERSION: &str = "studio_snapshot.v1";

/// Target consumer format identifier emitted inside [`StudioSnapshotV1::format`].
pub const STUDIO_SNAPSHOT_FORMAT_ID: &str = "calibre-studio";

/// Exported cast member record inside a [`StudioSnapshotV1`] manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotCastMember {
    /// Canonical speaker ID (e.g. `"narrator"`, `"stelle"`).
    pub speaker_id: String,
    /// Human-readable display name.
    pub canonical_name: String,
    /// Resolved voice UUID (never leaks cloned IDs under `Commercial`).
    pub voice_id: String,
    /// Effective voice type (`"preset"`, `"omnivoice_design_fallback"`, `"cloned"`, `"design"`).
    pub voice_type: String,
    /// `true` if the source voice carried a non-commercial restriction.
    pub non_commercial_only: bool,
    /// `true` if commercial fallback substituted `Aha - Calibre narrator`.
    pub fallback_applied: bool,
    /// Locked fallback narrator UUID (`CANONICAL_NARRATOR_UUID`).
    pub fallback_voice_id: String,
    /// Locked fallback narrator label (`"Aha - Calibre narrator"`).
    pub fallback_voice_name: String,
    /// OmniVoice synthesis design prompt used for fallback or voice guidance.
    pub omnivoice_design_prompt: Option<String>,
    /// Offline `.voicebox.zip` asset path (`None` for cloned voices under `Commercial`).
    pub offline_asset_path: Option<String>,
    /// Acting direction style note.
    pub style: String,
    /// Default vocal FX preset key.
    pub vocal_fx: String,
}

/// Exported chapter narration/dialogue cue with monotonic timing and OmniVoice rendering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotChapterCue {
    /// Unique beat/cue identifier.
    pub cue_id: String,
    /// Owning chapter identifier.
    pub chapter_id: String,
    /// Owning scene identifier.
    pub scene_id: String,
    /// Speaker key referencing [`SnapshotCastMember::speaker_id`].
    pub speaker_id: String,
    /// Human-readable speaker label.
    pub speaker_name: String,
    /// Licensing-resolved voice profile UUID.
    pub resolved_voice_id: String,
    /// `true` when spoken by the canonical frame narrator.
    pub is_frame_narrator: bool,
    /// Inclusive cue start timestamp in milliseconds.
    pub start_ms: u64,
    /// Exclusive cue end timestamp in milliseconds.
    pub end_ms: u64,
    /// Post-line silence padding in milliseconds.
    pub pause_after_ms: u32,
    /// Clean text stripped of inline performance tags.
    pub plain_text: String,
    /// OmniVoice/Qwen synthesis prompt with tags and lexicon substitutions.
    pub rendered_prompt: String,
    /// Extracted non-verbal performance tags in order.
    pub nv_tags: Vec<NonVerbalTag>,
    /// Optional accessibility caption summarizing non-verbal tags.
    pub accessibility_caption: Option<String>,
    /// Stereo pan position (`-1.0..=1.0`).
    pub stereo_pan: f32,
    /// Vocal FX preset label.
    pub vocal_fx: String,
}

/// HOYO-MiX boss-phase `StemTrack` cue sheet entry synchronized with the snapshot timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StemTrackCue {
    /// Soundtrack reference identifier (e.g. `"ost:crises"`).
    pub stem_id: String,
    /// Boss encounter identifier.
    pub boss_id: String,
    /// One-based boss phase index.
    pub phase: u32,
    /// Track title.
    pub track_title: String,
    /// Album title.
    pub album: String,
    /// Active soundtrack world album code.
    pub world_album: WorldAlbum,
    /// Inclusive start timestamp in milliseconds.
    pub start_ms: u64,
    /// Exclusive end timestamp in milliseconds.
    pub end_ms: u64,
    /// Transition mode entering this phase.
    pub transition_mode: BossTransitionMode,
    /// Fade-in duration in milliseconds.
    pub fade_in_ms: u32,
    /// Fade-out duration in milliseconds.
    pub fade_out_ms: u32,
    /// Optional pre-entry silence drop in milliseconds.
    pub beat_drop_silence_ms: u32,
    /// Dialogue ducking depth in decibels (`<= 0.0`).
    pub duck_db: f32,
    /// Linear dialogue ducking gain computed via `ef_audio_director::db_to_linear`.
    pub duck_linear_gain: f32,
    /// Whether the original OST stem is restricted to non-commercial builds.
    pub non_commercial_only: bool,
    /// Commercial-safe replacement bed ID when available.
    pub commercial_replacement_bed: Option<String>,
    /// Spoiler-safe narrative trigger description.
    pub narrative_trigger: String,
}

/// `calibre-studio`-compatible StudioSnapshot v1 manifest exported for acted audiobooks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioSnapshotV1 {
    /// Schema version (`"studio_snapshot.v1"`).
    pub schema_version: String,
    /// Consumer format ID (`"calibre-studio"`).
    pub format: String,
    /// Volume identifier (e.g. `"book-01"`).
    pub volume_id: String,
    /// Book title.
    pub book_title: String,
    /// Act number within the volume.
    pub act_number: u32,
    /// Act display title.
    pub act_title: String,
    /// Licensing distribution profile enforced during export.
    pub distribution_profile: DistributionProfile,
    /// Active soundtrack world album.
    pub world_album: WorldAlbum,
    /// Locked canonical frame narrator display name (`"Aha - Calibre narrator"`).
    pub narrator_name: String,
    /// Locked canonical frame narrator UUID (`"00613a3b-6460-4b4c-81df-13b06418310e"`).
    pub narrator_voice_id: String,
    /// Master PCM sample rate in Hertz.
    pub master_sample_rate_hz: u32,
    /// Master PCM channel count.
    pub master_channels: u16,
    /// Master PCM bit depth.
    pub master_bit_depth: u16,
    /// Deterministically sorted cast manifest.
    pub cast_manifest: Vec<SnapshotCastMember>,
    /// Deterministically sorted pronunciation lexicon entries.
    pub pronunciation_lexicon: Vec<PronunciationEntry>,
    /// Monotonically timed narration/dialogue cues.
    pub chapter_cues: Vec<SnapshotChapterCue>,
    /// HOYO-MiX boss-phase `StemTrack` cue sheet.
    pub stem_track_cues: Vec<StemTrackCue>,
    /// Adaptive music director cue events emitted across escalation and boss phases.
    pub music_director_events: Vec<MusicCueEvent>,
    /// Total snapshot timeline duration in milliseconds.
    pub total_duration_ms: u64,
    /// FIPS 180-4 SHA-256 hex digest over canonical payload JSON (with this field empty).
    pub manifest_sha256: String,
}

impl StudioSnapshotV1 {
    /// Computes the canonical FIPS 180-4 SHA-256 hex digest via `ef-release-packager`.
    pub fn compute_payload_sha256(&self) -> Result<String, AudiobookExportError> {
        let mut unsigned = self.clone();
        unsigned.manifest_sha256.clear();
        let bytes =
            serde_json::to_vec(&unsigned).map_err(|err| AudiobookExportError::Serialization {
                reason: err.to_string(),
            })?;
        Ok(sha256_hex(&bytes))
    }

    /// Recomputes and verifies [`Self::manifest_sha256`].
    pub fn verify_checksum(&self) -> Result<(), AudiobookExportError> {
        validate_sha256_hex(&self.manifest_sha256).map_err(|err| match err {
            ef_release_packager::PackagerError::InvalidSha256Hex(digest) => {
                AudiobookExportError::InvalidChecksumFormat { digest }
            }
            other => AudiobookExportError::Packager(other),
        })?;
        let actual = self.compute_payload_sha256()?;
        if actual == self.manifest_sha256 {
            Ok(())
        } else {
            Err(AudiobookExportError::ChecksumMismatch {
                expected: self.manifest_sha256.clone(),
                actual,
            })
        }
    }

    /// Validates schema version, narrator lock, Commercial fail-closed invariants,
    /// monotonic cue timestamps, and SHA-256 integrity.
    pub fn validate(&self) -> Result<(), AudiobookExportError> {
        if self.schema_version != STUDIO_SNAPSHOT_SCHEMA_VERSION {
            return Err(AudiobookExportError::InvalidManifest {
                reason: format!(
                    "expected schema_version `{STUDIO_SNAPSHOT_SCHEMA_VERSION}`, got `{}`",
                    self.schema_version
                ),
            });
        }
        if self.format != STUDIO_SNAPSHOT_FORMAT_ID {
            return Err(AudiobookExportError::InvalidManifest {
                reason: format!(
                    "expected format `{STUDIO_SNAPSHOT_FORMAT_ID}`, got `{}`",
                    self.format
                ),
            });
        }
        if self.narrator_voice_id != CANONICAL_NARRATOR_UUID {
            return Err(AudiobookExportError::InvalidNarratorUuid {
                expected: CANONICAL_NARRATOR_UUID,
                actual: self.narrator_voice_id.clone(),
            });
        }
        if self.narrator_name != CANONICAL_NARRATOR_NAME {
            return Err(AudiobookExportError::InvalidManifest {
                reason: format!(
                    "expected narrator_name `{CANONICAL_NARRATOR_NAME}`, got `{}`",
                    self.narrator_name
                ),
            });
        }

        let narrator_member = self
            .cast_manifest
            .iter()
            .find(|m| m.speaker_id == CANONICAL_NARRATOR_SPEAKER_ID)
            .ok_or(AudiobookExportError::MissingNarratorEntry)?;
        if narrator_member.voice_id != CANONICAL_NARRATOR_UUID {
            return Err(AudiobookExportError::InvalidNarratorUuid {
                expected: CANONICAL_NARRATOR_UUID,
                actual: narrator_member.voice_id.clone(),
            });
        }
        if narrator_member.non_commercial_only {
            return Err(AudiobookExportError::NarratorMarkedNonCommercial {
                speaker_id: narrator_member.speaker_id.clone(),
            });
        }

        let mut cast_by_speaker: BTreeMap<&str, &SnapshotCastMember> = BTreeMap::new();
        for member in &self.cast_manifest {
            if cast_by_speaker
                .insert(member.speaker_id.as_str(), member)
                .is_some()
            {
                return Err(AudiobookExportError::InvalidManifest {
                    reason: format!(
                        "duplicate speaker_id `{}` in cast_manifest",
                        member.speaker_id
                    ),
                });
            }
            if let Some(asset_path) = member.offline_asset_path.as_deref()
                && !is_safe_offline_asset_path(asset_path)
            {
                return Err(AudiobookExportError::InvalidManifest {
                    reason: format!(
                        "unsafe offline_asset_path for speaker `{}`",
                        member.speaker_id
                    ),
                });
            }
            if self.distribution_profile == DistributionProfile::Commercial
                && member.non_commercial_only
            {
                let has_prompt = member
                    .omnivoice_design_prompt
                    .as_deref()
                    .is_some_and(|p| !p.trim().is_empty());
                if !member.fallback_applied
                    || member.voice_id != CANONICAL_NARRATOR_UUID
                    || member.fallback_voice_id.trim() != CANONICAL_NARRATOR_UUID
                    || member.offline_asset_path.is_some()
                    || !has_prompt
                {
                    return Err(AudiobookExportError::CommercialGateBlocked {
                        blocked_count: 1,
                        blocked_ids: member.speaker_id.clone(),
                    });
                }
            }
        }

        let mut prev_end = 0_u64;
        for cue in &self.chapter_cues {
            let Some(member) = cast_by_speaker.get(cue.speaker_id.as_str()) else {
                return Err(AudiobookExportError::UnknownSpeaker {
                    speaker_id: cue.speaker_id.clone(),
                });
            };
            if cue.resolved_voice_id != member.voice_id {
                return Err(AudiobookExportError::InvalidCue {
                    cue_id: cue.cue_id.clone(),
                    reason: format!(
                        "resolved_voice_id ({}) does not match cast member voice_id ({})",
                        cue.resolved_voice_id, member.voice_id
                    ),
                });
            }
            if !cue.stereo_pan.is_finite() || !(-1.0..=1.0).contains(&cue.stereo_pan) {
                return Err(AudiobookExportError::InvalidCue {
                    cue_id: cue.cue_id.clone(),
                    reason: "stereo_pan must be finite and within [-1.0, 1.0]".to_owned(),
                });
            }
            if cue.end_ms <= cue.start_ms {
                return Err(AudiobookExportError::InvalidCue {
                    cue_id: cue.cue_id.clone(),
                    reason: format!(
                        "end_ms ({}) must be > start_ms ({})",
                        cue.end_ms, cue.start_ms
                    ),
                });
            }
            if cue.start_ms < prev_end {
                return Err(AudiobookExportError::InvalidCue {
                    cue_id: cue.cue_id.clone(),
                    reason: format!(
                        "start_ms ({}) precedes previous cue end_ms ({prev_end})",
                        cue.start_ms
                    ),
                });
            }
            prev_end = cue.end_ms;
        }

        for stem in &self.stem_track_cues {
            if stem.end_ms <= stem.start_ms {
                return Err(AudiobookExportError::InvalidCue {
                    cue_id: stem.stem_id.clone(),
                    reason: format!(
                        "stem end_ms ({}) must be > start_ms ({})",
                        stem.end_ms, stem.start_ms
                    ),
                });
            }
            if !stem.duck_db.is_finite()
                || stem.duck_db > 0.0
                || !stem.duck_linear_gain.is_finite()
                || !(0.0..=1.0).contains(&stem.duck_linear_gain)
            {
                return Err(AudiobookExportError::InvalidCue {
                    cue_id: stem.stem_id.clone(),
                    reason: "stem ducking parameters must be finite with duck_db <= 0.0 and gain in [0.0, 1.0]".to_owned(),
                });
            }
        }

        self.verify_checksum()
    }

    /// Serializes this snapshot as deterministic pretty JSON.
    pub fn to_json_pretty(&self) -> Result<String, AudiobookExportError> {
        serde_json::to_string_pretty(self).map_err(|err| AudiobookExportError::Serialization {
            reason: err.to_string(),
        })
    }

    /// Deserializes and validates a [`StudioSnapshotV1`] JSON document.
    pub fn from_json(raw: &str) -> Result<Self, AudiobookExportError> {
        let snapshot: Self =
            serde_json::from_str(raw).map_err(|err| AudiobookExportError::Serialization {
                reason: err.to_string(),
            })?;
        snapshot.validate()?;
        Ok(snapshot)
    }
}

/// Exports a deterministic, checksum-sealed [`StudioSnapshotV1`] from an offline
/// [`HsrAudioManifestBundle`], boss transition ID, licensing profile, and optional
/// pronunciation lexicon override.
pub fn export_studio_snapshot(
    bundle: &HsrAudioManifestBundle,
    boss_id: &str,
    profile: DistributionProfile,
    lexicon_override: Option<&ExportPronunciationLexicon>,
) -> Result<StudioSnapshotV1, AudiobookExportError> {
    let boss = bundle.boss_transition(boss_id)?;
    let cast_vec: Vec<_> = bundle.cast.values().cloned().collect();
    let licensing = enforce_cast_licensing(&cast_vec, profile)?;

    let owned_default_lexicon;
    let lexicon = match lexicon_override {
        Some(lex) => lex,
        None => {
            owned_default_lexicon = ExportPronunciationLexicon::from_bundle(bundle);
            &owned_default_lexicon
        }
    };
    let voice_bridge_lexicon = lexicon.to_voice_bridge_lexicon();

    let mut cast_manifest = Vec::with_capacity(cast_vec.len());
    let mut cast_lookup: BTreeMap<String, &SnapshotCastMember> = BTreeMap::new();
    for (entry, decision) in cast_vec.iter().zip(licensing.decisions.iter()) {
        let effective_voice_type = if decision.fallback_applied {
            "omnivoice_design_fallback".to_owned()
        } else {
            entry.voice_type.clone()
        };
        let vocal_fx = if entry.id == CANONICAL_NARRATOR_SPEAKER_ID {
            "aeon_resonance".to_owned()
        } else {
            "none".to_owned()
        };
        cast_manifest.push(SnapshotCastMember {
            speaker_id: entry.id.clone(),
            canonical_name: entry.canonical_name.clone(),
            voice_id: decision.resolved_voice_id.clone(),
            voice_type: effective_voice_type,
            non_commercial_only: decision.non_commercial_only,
            fallback_applied: decision.fallback_applied,
            fallback_voice_id: CANONICAL_NARRATOR_UUID.to_owned(),
            fallback_voice_name: CANONICAL_NARRATOR_NAME.to_owned(),
            omnivoice_design_prompt: decision.omnivoice_design_prompt.clone(),
            offline_asset_path: decision.offline_asset_path.clone(),
            style: entry.style.clone(),
            vocal_fx,
        });
    }
    cast_manifest.sort_by(|a, b| a.speaker_id.cmp(&b.speaker_id));
    for member in &cast_manifest {
        cast_lookup.insert(member.speaker_id.clone(), member);
    }

    let mut chapter_cues = Vec::with_capacity(bundle.default_act.beats.len());
    let mut cursor_ms = 0_u64;
    for beat in &bundle.default_act.beats {
        let Some(member) = cast_lookup.get(&beat.speaker) else {
            return Err(AudiobookExportError::UnknownSpeaker {
                speaker_id: beat.speaker.clone(),
            });
        };
        let explicit_tags = parse_nv_tags(&beat.nv_tags);
        let formatted = format_tagged_line(&beat.text, &explicit_tags, &voice_bridge_lexicon);
        let duration_ms = estimate_cue_duration_ms(&formatted.plain_text, &formatted.tags);
        let start_ms = cursor_ms;
        let end_ms = start_ms.saturating_add(duration_ms);
        cursor_ms = end_ms.saturating_add(u64::from(beat.pause_ms));

        chapter_cues.push(SnapshotChapterCue {
            cue_id: beat.audio_cue_id.clone(),
            chapter_id: beat.chapter_id.clone(),
            scene_id: beat.scene_id.clone(),
            speaker_id: beat.speaker.clone(),
            speaker_name: member.canonical_name.clone(),
            resolved_voice_id: member.voice_id.clone(),
            is_frame_narrator: beat.is_frame_narrator,
            start_ms,
            end_ms,
            pause_after_ms: beat.pause_ms,
            plain_text: formatted.plain_text,
            rendered_prompt: formatted.rendered_prompt,
            nv_tags: formatted.tags,
            accessibility_caption: formatted.accessibility_caption,
            stereo_pan: beat.stereo_pan,
            vocal_fx: member.vocal_fx.clone(),
        });
    }
    let total_duration_ms = cursor_ms.max(4_000);

    // Build HOYO-MiX commercial replacement lookup keyed by `ost_ref`.
    let replacement_by_ost: BTreeMap<&str, Option<&str>> = bundle
        .soundscapes
        .values()
        .map(|cue| (cue.ost_ref.as_str(), cue.commercial_replacement.as_deref()))
        .collect();

    let phase_count = boss.phases.len().max(1) as u64;
    let phase_span_ms = (total_duration_ms / phase_count).max(1_000);
    let crossfade_overlap_ms = 500_u64;

    let mut stem_track_cues = Vec::with_capacity(boss.phases.len());
    for (idx, phase) in boss.phases.iter().enumerate() {
        let start_ms = (idx as u64).saturating_mul(phase_span_ms);
        let raw_end = if idx + 1 == boss.phases.len() {
            total_duration_ms
        } else {
            start_ms
                .saturating_add(phase_span_ms)
                .saturating_add(crossfade_overlap_ms)
                .min(total_duration_ms)
        };
        let end_ms = raw_end.max(start_ms.saturating_add(1));
        let commercial_replacement_bed = replacement_by_ost
            .get(phase.track_id.as_str())
            .and_then(|opt| opt.map(str::to_owned));

        stem_track_cues.push(StemTrackCue {
            stem_id: phase.track_id.clone(),
            boss_id: boss.boss_id.clone(),
            phase: phase.phase,
            track_title: phase.title.clone(),
            album: phase.album.clone(),
            world_album: bundle.world_album,
            start_ms,
            end_ms,
            transition_mode: phase.transition_mode,
            fade_in_ms: phase.fade_in_ms,
            fade_out_ms: phase.fade_out_ms,
            beat_drop_silence_ms: phase.beat_drop_silence_ms,
            duck_db: phase.duck_db,
            duck_linear_gain: db_to_linear(phase.duck_db),
            non_commercial_only: boss.non_commercial_only,
            commercial_replacement_bed,
            narrative_trigger: phase.narrative_trigger.clone(),
        });
    }

    let music_director_events = step_act_music_events(bundle.world_album);

    let mut snapshot = StudioSnapshotV1 {
        schema_version: STUDIO_SNAPSHOT_SCHEMA_VERSION.to_owned(),
        format: STUDIO_SNAPSHOT_FORMAT_ID.to_owned(),
        volume_id: bundle.default_act.volume_id.clone(),
        book_title: bundle.default_act.book_title.clone(),
        act_number: bundle.default_act.act_number,
        act_title: bundle.default_act.act_title.clone(),
        distribution_profile: profile,
        world_album: bundle.world_album,
        narrator_name: CANONICAL_NARRATOR_NAME.to_owned(),
        narrator_voice_id: CANONICAL_NARRATOR_UUID.to_owned(),
        master_sample_rate_hz: bundle.master_format.sample_rate_hz,
        master_channels: bundle.master_format.channels,
        master_bit_depth: bundle.master_format.bit_depth,
        cast_manifest,
        pronunciation_lexicon: lexicon.sorted_entries(),
        chapter_cues,
        stem_track_cues,
        music_director_events,
        total_duration_ms,
        manifest_sha256: String::new(),
    };
    snapshot.manifest_sha256 = snapshot.compute_payload_sha256()?;
    snapshot.validate()?;
    Ok(snapshot)
}

fn is_safe_offline_asset_path(path: &str) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty()
        || path.chars().any(|c| {
            c.is_control()
                || matches!(
                    c,
                    '\u{00AD}'
                        | '\u{061C}'
                        | '\u{180E}'
                        | '\u{200B}'..='\u{200F}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2044}'
                        | '\u{2060}'..='\u{2069}'
                        | '\u{2215}'
                        | '\u{2216}'
                        | '\u{29F5}'
                        | '\u{FE68}'
                        | '\u{FEFF}'
                        | '\u{FF0F}'
                        | '\u{FF3C}'
                )
        })
    {
        return false;
    }
    let lowered = trimmed.to_ascii_lowercase();
    if lowered.starts_with("//")
        || lowered.starts_with('/')
        || lowered.starts_with('\\')
        || lowered.contains("://")
        || lowered.starts_with("data:")
        || lowered.starts_with("file:")
        || lowered.starts_with("http:")
        || lowered.starts_with("https:")
        || lowered.contains("%2e")
        || lowered.contains("%2f")
        || lowered.contains("%5c")
        || lowered.contains("%00")
        || lowered.contains("%3a")
        || lowered.contains("%25")
    {
        return false;
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return false;
    }
    !trimmed.split(['/', '\\']).any(|segment| segment == "..")
}

fn estimate_cue_duration_ms(plain_text: &str, tags: &[NonVerbalTag]) -> u64 {
    let words = plain_text.split_whitespace().count() as u64;
    let speech_ms = words.saturating_mul(360).max(800);
    let tag_ms = tags
        .iter()
        .map(NonVerbalTag::extra_duration_ms)
        .fold(0_u64, u64::saturating_add);
    speech_ms.saturating_add(tag_ms)
}

fn step_act_music_events(world_album: WorldAlbum) -> Vec<MusicCueEvent> {
    let mut director = CombatMusicDirector::from_album(world_album, MusicState::ExplorationAmbient);
    let mut events = vec![director.start_initial()];
    director.advance_ms(800);
    events.extend(director.transition_to(MusicState::CombatEscalation, true));
    director.advance_ms(900);
    events.extend(director.transition_to(MusicState::BossPhaseOne, true));
    director.advance_ms(1_000);
    events.extend(director.transition_to(MusicState::BossPhaseTwoTransition, true));
    director.advance_ms(800);
    events.extend(director.transition_to(MusicState::VictoryFanfare, true));
    events
}
