//! Offline YAML/JSON manifest loader for HSR soundscapes, boss phase transitions,
//! pronunciation entries, cast entries, and Stage3D act scripts.

use std::collections::BTreeMap;
use std::path::Path;

use ef_audio_director::{
    AudioAssetLicense, CANONICAL_NARRATOR_FALLBACK_ID, VoiceSourceKind, WorldAlbum,
};
use ef_stage3d_theater_player::Stage3dAct;
use ef_voice_cast_bridge::{OfflineVoiceManifest, PronunciationLexicon, VoiceProfileRef};
use serde::{Deserialize, Serialize};

use crate::error::AudioPlaybackError;

/// Master output PCM format metadata parsed from `soundscapes.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasterAudioFormat {
    /// Output sample rate in Hertz (default `24_000` Hz).
    pub sample_rate_hz: u32,
    /// Output channel count (default `2` for stereo).
    pub channels: u16,
    /// Bits per sample (default `16` for `pcm_s16le`).
    pub bit_depth: u16,
    /// Encoding label (default `"pcm_s16le"`).
    pub encoding: String,
    /// Limiter mode label (default `"soft_knee"`).
    pub limiter: String,
    /// Panning law label (default `"equal_power"`).
    pub panning: String,
}

impl Default for MasterAudioFormat {
    fn default() -> Self {
        Self {
            sample_rate_hz: 24_000,
            channels: 2,
            bit_depth: 16,
            encoding: "pcm_s16le".to_owned(),
            limiter: "soft_knee".to_owned(),
            panning: "equal_power".to_owned(),
        }
    }
}

/// Soundtrack cue metadata loaded from `soundscapes.yaml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundscapeCue {
    /// Logical key in `music_cues` (e.g. `"crisis"`, `"wildfire"`).
    pub cue_id: String,
    /// Catalog OST reference (e.g. `"ost:crises"`).
    pub ost_ref: String,
    /// Human-readable track title.
    pub title: String,
    /// Album title.
    pub album: String,
    /// Tempo in beats per minute.
    pub bpm: u16,
    /// Musical key label (e.g. `"C minor"`).
    pub key: String,
    /// Default fade-in duration in milliseconds.
    pub fade_in_ms: u32,
    /// Default fade-out duration in milliseconds.
    pub fade_out_ms: u32,
    /// Nominal bed gain in decibels.
    pub gain_db: f32,
    /// Recommended dialogue ducking depth in decibels (`<= 0.0`).
    pub duck_db: f32,
    /// Default stereo pan (`-1.0..=1.0`).
    pub default_pan: f32,
    /// Distribution label (e.g. `"NonCommercial"`).
    pub distribution: String,
    /// Optional commercial-safe replacement bed identifier.
    pub commercial_replacement: Option<String>,
}

/// Transition behavior between consecutive boss encounter music phases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BossTransitionMode {
    /// Smooth equal-power crossfade between Phase N and Phase N+1 stems.
    Crossfade,
    /// Brief dramatic drop followed by stinger entry into the new phase stem.
    StingerDrop,
    /// Immediate cut with micro-click guard ramp.
    HardCut,
}

impl BossTransitionMode {
    /// Parses a transition mode label case-insensitively.
    #[must_use]
    pub fn parse_label(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "stinger_drop" => Self::StingerDrop,
            "hard_cut" => Self::HardCut,
            _ => Self::Crossfade,
        }
    }
}

/// Single phase stem definition inside a [`BossPhaseTransitionRecord`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossPhaseStem {
    /// One-based phase index (`1`, `2`, ...).
    pub phase: u32,
    /// Catalog track reference (e.g. `"ost:crises"`).
    pub track_id: String,
    /// Human-readable phase track title.
    pub title: String,
    /// Album title.
    pub album: String,
    /// Transition mode entering this phase.
    pub transition_mode: BossTransitionMode,
    /// Fade-in duration in milliseconds.
    pub fade_in_ms: u32,
    /// Fade-out duration in milliseconds.
    pub fade_out_ms: u32,
    /// Optional beat-drop silence duration in milliseconds before the new phase enters.
    pub beat_drop_silence_ms: u32,
    /// Dialogue ducking attenuation in decibels (`<= 0.0`).
    pub duck_db: f32,
    /// Short spoiler-safe narrative trigger summary.
    pub narrative_trigger: String,
}

/// Multi-phase boss music transition specification parsed from `boss_phase_transitions.yaml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossPhaseTransitionRecord {
    /// Canonical boss identifier (e.g. `"doomsday_beast"`).
    pub boss_id: String,
    /// Display name.
    pub display_name: String,
    /// Book identifier (e.g. `"book-01"`).
    pub book_id: String,
    /// `true` when the boss has at least two music phases.
    pub is_multi_phase: bool,
    /// `true` when the referenced OST stems are restricted to non-commercial builds.
    pub non_commercial_only: bool,
    /// Ordered phase stems.
    pub phases: Vec<BossPhaseStem>,
}

/// Single pronunciation entry parsed from `pronunciation.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PronunciationEntry {
    /// Canonical term (e.g. `"Stellaron"`, `"Qlipoth"`).
    pub term: String,
    /// Plain English phonetic respelling.
    pub respelling: String,
    /// International Phonetic Alphabet transcription.
    pub ipa: String,
    /// OmniVoice ARPAbet phoneme override token.
    pub omnivoice_phoneme: String,
}

/// Single speaker record parsed from `cast_manifest.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CastManifestEntry {
    /// Canonical speaker key (e.g. `"narrator"`, `"stelle"`).
    pub id: String,
    /// Display name.
    pub canonical_name: String,
    /// Local voice UUID or identifier.
    pub voice_id: String,
    /// Voice source classification (`"preset"`, `"cloned"`, or `"design"`).
    pub voice_type: String,
    /// `true` when derived from non-commercial cloned `.ogg` audio.
    pub non_commercial_only: bool,
    /// OmniVoice synthesis design prompt for commercial fallback.
    pub design_prompt: String,
    /// Commercially cleared fallback voice UUID (`CANONICAL_NARRATOR_FALLBACK_ID`).
    pub fallback_voice_id: String,
    /// Human-readable fallback voice label (e.g. `"Aha | Calibre narrator"`).
    pub fallback_voice_name: String,
    /// Acting direction style note.
    pub style: String,
    /// Optional local avatar path metadata.
    pub avatar_path: Option<String>,
}

impl CastManifestEntry {
    /// Returns `true` if this speaker represents a non-commercial cloned voice.
    #[must_use]
    pub fn is_cloned_voice(&self) -> bool {
        self.non_commercial_only || self.voice_type.trim().eq_ignore_ascii_case("cloned")
    }

    /// Converts this record into an `ef_audio_director::AudioAssetLicense` for gate auditing.
    #[must_use]
    pub fn to_audio_asset_license(&self) -> AudioAssetLicense {
        let source_kind = if self.is_cloned_voice() {
            VoiceSourceKind::WikiClonedVoice
        } else if self.voice_id == CANONICAL_NARRATOR_FALLBACK_ID
            || self.id.eq_ignore_ascii_case("narrator")
        {
            VoiceSourceKind::NarratorFallbackAha
        } else {
            VoiceSourceKind::OmniVoiceDesignPrompt
        };
        let fallback_design_prompt =
            (!self.design_prompt.trim().is_empty()).then(|| self.design_prompt.clone());
        let narrator_fallback_id =
            (!self.fallback_voice_id.trim().is_empty()).then(|| self.fallback_voice_id.clone());

        AudioAssetLicense {
            asset_id: format!("vo.{}", self.id),
            source_kind,
            non_commercial_only: self.is_cloned_voice(),
            fallback_design_prompt,
            narrator_fallback_id,
        }
    }

    /// Converts this record into an `ef_voice_cast_bridge::VoiceProfileRef`.
    #[must_use]
    pub fn to_voice_profile_ref(&self) -> VoiceProfileRef {
        let mut profile = VoiceProfileRef::new(
            self.id.clone(),
            self.canonical_name.clone(),
            self.voice_id.clone(),
            self.is_cloned_voice(),
            self.design_prompt.clone(),
        );
        if !self.fallback_voice_id.trim().is_empty() {
            profile = profile.with_fallback_narrator_id(self.fallback_voice_id.clone());
        }
        if self.is_cloned_voice() {
            profile = profile
                .with_offline_asset_path(format!("local_mirror/voices/{}.voicebox.zip", self.id));
        }
        profile
    }
}

/// Complete offline bundle of soundscapes, boss transitions, pronunciations, cast, and act script.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HsrAudioManifestBundle {
    /// Human-readable description of where this bundle originated.
    pub source_label: String,
    /// Master PCM output format.
    pub master_format: MasterAudioFormat,
    /// Loaded soundtrack cues indexed by `cue_id`.
    pub soundscapes: BTreeMap<String, SoundscapeCue>,
    /// Loaded boss phase transition records indexed by `boss_id`.
    pub boss_transitions: BTreeMap<String, BossPhaseTransitionRecord>,
    /// Loaded pronunciation entries indexed by lowercase term.
    pub pronunciations: BTreeMap<String, PronunciationEntry>,
    /// Loaded cast manifest entries indexed by speaker `id`.
    pub cast: BTreeMap<String, CastManifestEntry>,
    /// Default Stage3D act synchronized with the audio bridge.
    pub default_act: Stage3dAct,
    /// Soundtrack album paired with `default_act`.
    pub world_album: WorldAlbum,
}

impl HsrAudioManifestBundle {
    /// Builds the embedded deterministic sample bundle so CI runs 100% self-contained
    /// even when external HSR manifest directories are absent.
    ///
    /// # Panics
    /// Never panics for valid embedded static manifests.
    #[must_use]
    pub fn embedded_default() -> Self {
        let soundscapes_parsed = parse_soundscapes_manifest(EMBEDDED_SOUNDSCAPES_YAML)
            .expect("embedded soundscapes YAML must parse");
        let bosses_vec = parse_boss_transitions_manifest(EMBEDDED_BOSS_TRANSITIONS_YAML)
            .expect("embedded boss transitions YAML must parse");
        let pron_vec = parse_pronunciation_manifest(EMBEDDED_PRONUNCIATION_YAML)
            .expect("embedded pronunciation YAML must parse");
        let cast_vec = parse_cast_manifest(EMBEDDED_CAST_MANIFEST_YAML)
            .expect("embedded cast manifest YAML must parse");
        let default_act =
            parse_act_json(EMBEDDED_SAMPLE_ACT_JSON).expect("embedded sample act JSON must parse");

        let boss_transitions = bosses_vec
            .into_iter()
            .map(|b| (b.boss_id.clone(), b))
            .collect();
        let pronunciations = pron_vec
            .into_iter()
            .map(|p| (p.term.to_ascii_lowercase(), p))
            .collect();
        let cast = cast_vec.into_iter().map(|c| (c.id.clone(), c)).collect();

        Self {
            source_label: "embedded_default_hsr_sample".to_owned(),
            master_format: soundscapes_parsed.0,
            soundscapes: soundscapes_parsed.1,
            boss_transitions,
            pronunciations,
            cast,
            default_act,
            world_album: WorldAlbum::Hss,
        }
    }

    /// Looks up a pronunciation entry case-insensitively.
    #[must_use]
    pub fn lookup_pronunciation(&self, term: &str) -> Option<&PronunciationEntry> {
        let key = term.trim().to_ascii_lowercase();
        self.pronunciations.get(&key)
    }

    /// Looks up a boss phase transition record by `boss_id`.
    pub fn boss_transition(
        &self,
        boss_id: &str,
    ) -> Result<&BossPhaseTransitionRecord, AudioPlaybackError> {
        self.boss_transitions
            .get(boss_id.trim())
            .ok_or_else(|| AudioPlaybackError::UnknownBoss {
                boss_id: boss_id.to_owned(),
            })
    }

    /// Looks up a soundscape cue by `cue_id`.
    pub fn soundscape(&self, cue_id: &str) -> Result<&SoundscapeCue, AudioPlaybackError> {
        self.soundscapes
            .get(cue_id.trim())
            .ok_or_else(|| AudioPlaybackError::UnknownSoundscape {
                cue_id: cue_id.to_owned(),
            })
    }

    /// Builds an [`OfflineVoiceManifest`] from the loaded cast entries.
    #[must_use]
    pub fn to_offline_voice_manifest(&self) -> OfflineVoiceManifest {
        let mut manifest = OfflineVoiceManifest::new();
        for entry in self.cast.values() {
            manifest.insert(entry.to_voice_profile_ref());
        }
        manifest
    }

    /// Builds a [`PronunciationLexicon`] combining loaded entries with canonical HSR overrides.
    #[must_use]
    pub fn to_pronunciation_lexicon(&self) -> PronunciationLexicon {
        let mut lexicon = PronunciationLexicon::canonical();
        for entry in self.pronunciations.values() {
            lexicon.insert(entry.term.clone(), entry.respelling.clone());
        }
        lexicon
    }
}

/// Loads real offline HSR audio manifests (`soundscapes.yaml`, `boss_phase_transitions.yaml`,
/// `pronunciation.yaml`, `cast_manifest.yaml`) from a local directory such as
/// `$HSR_REPO/audio/`.
///
/// Missing optional files fall back cleanly to the embedded deterministic defaults.
/// On `wasm32`, this returns [`AudioPlaybackError::UnsupportedTarget`].
#[cfg(not(target_arch = "wasm32"))]
pub fn load_from_hsr_manifest_dir(
    path: &Path,
) -> Result<HsrAudioManifestBundle, AudioPlaybackError> {
    if !path.exists() {
        return Err(AudioPlaybackError::Io {
            path: path.display().to_string(),
            reason: "manifest directory does not exist".to_owned(),
        });
    }

    let mut bundle = HsrAudioManifestBundle::embedded_default();
    bundle.source_label = path.display().to_string();

    let soundscapes_path = path.join("soundscapes.yaml");
    if soundscapes_path.is_file() {
        let text = read_text_file(&soundscapes_path)?;
        let (fmt, cues) = parse_soundscapes_manifest(&text)?;
        if !cues.is_empty() {
            bundle.master_format = fmt;
            bundle.soundscapes = cues;
        }
    }

    let bosses_path = path.join("boss_phase_transitions.yaml");
    if bosses_path.is_file() {
        let text = read_text_file(&bosses_path)?;
        let bosses = parse_boss_transitions_manifest(&text)?;
        if !bosses.is_empty() {
            bundle.boss_transitions = bosses.into_iter().map(|b| (b.boss_id.clone(), b)).collect();
        }
    }

    let pron_path = path.join("pronunciation.yaml");
    if pron_path.is_file() {
        let text = read_text_file(&pron_path)?;
        let entries = parse_pronunciation_manifest(&text)?;
        if !entries.is_empty() {
            bundle.pronunciations = entries
                .into_iter()
                .map(|p| (p.term.to_ascii_lowercase(), p))
                .collect();
        }
    }

    let cast_path = path.join("cast_manifest.yaml");
    if cast_path.is_file() {
        let text = read_text_file(&cast_path)?;
        let entries = parse_cast_manifest(&text)?;
        if !entries.is_empty() {
            bundle.cast = entries.into_iter().map(|c| (c.id.clone(), c)).collect();
        }
    }

    Ok(bundle)
}

/// Unavailable on `wasm32`: returns [`AudioPlaybackError::UnsupportedTarget`].
#[cfg(target_arch = "wasm32")]
pub fn load_from_hsr_manifest_dir(
    _path: &Path,
) -> Result<HsrAudioManifestBundle, AudioPlaybackError> {
    Err(AudioPlaybackError::UnsupportedTarget {
        target: "wasm32",
        reason: "direct filesystem manifest loading is unavailable on wasm32; use HsrAudioManifestBundle::embedded_default()".to_owned(),
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn read_text_file(path: &Path) -> Result<String, AudioPlaybackError> {
    std::fs::read_to_string(path).map_err(|err| AudioPlaybackError::Io {
        path: path.display().to_string(),
        reason: err.to_string(),
    })
}

/// Parses a `Stage3dAct` JSON document.
pub fn parse_act_json(raw: &str) -> Result<Stage3dAct, AudioPlaybackError> {
    serde_json::from_str(raw).map_err(|err| AudioPlaybackError::ManifestParse {
        source_name: "stage3d_act.json".to_owned(),
        reason: err.to_string(),
    })
}

/// Parses a soundscapes manifest in either JSON or compact YAML format.
pub fn parse_soundscapes_manifest(
    raw: &str,
) -> Result<(MasterAudioFormat, BTreeMap<String, SoundscapeCue>), AudioPlaybackError> {
    let trimmed = raw.trim();
    if trimmed.starts_with('{') {
        #[derive(Deserialize)]
        struct JsonDoc {
            #[serde(default)]
            master_format: MasterAudioFormat,
            #[serde(default)]
            music_cues: BTreeMap<String, SoundscapeCue>,
        }
        let doc: JsonDoc =
            serde_json::from_str(trimmed).map_err(|err| AudioPlaybackError::ManifestParse {
                source_name: "soundscapes.json".to_owned(),
                reason: err.to_string(),
            })?;
        return Ok((doc.master_format, doc.music_cues));
    }

    let mut format = MasterAudioFormat::default();
    let mut cues: BTreeMap<String, SoundscapeCue> = BTreeMap::new();
    let mut section = "";
    let mut current_cue_id: Option<String> = None;
    let mut current_cue: Option<SoundscapeCue> = None;

    for line in raw.lines() {
        let content = strip_yaml_comment(line);
        let trimmed_line = content.trim();
        if trimmed_line.is_empty() {
            continue;
        }
        let indent = leading_spaces(content);
        if indent == 0 {
            flush_cue(&mut cues, &mut current_cue_id, &mut current_cue);
            if trimmed_line.starts_with("master_format:") {
                section = "master_format";
            } else if trimmed_line.starts_with("music_cues:") {
                section = "music_cues";
            } else {
                section = "";
            }
            continue;
        }

        match section {
            "master_format" if indent >= 2 => {
                if let Some((key, val)) = split_yaml_kv(trimmed_line) {
                    match key {
                        "sample_rate_hz" => {
                            if let Ok(v) = val.parse::<u32>() {
                                format.sample_rate_hz = v;
                            }
                        }
                        "channels" => {
                            if let Ok(v) = val.parse::<u16>() {
                                format.channels = v;
                            }
                        }
                        "bit_depth" => {
                            if let Ok(v) = val.parse::<u16>() {
                                format.bit_depth = v;
                            }
                        }
                        "encoding" => format.encoding = unquote_yaml(val),
                        "limiter" => format.limiter = unquote_yaml(val),
                        "panning" => format.panning = unquote_yaml(val),
                        _ => {}
                    }
                }
            }
            "music_cues" if indent == 2 && trimmed_line.ends_with(':') => {
                flush_cue(&mut cues, &mut current_cue_id, &mut current_cue);
                let cue_id = trimmed_line.trim_end_matches(':').trim().to_owned();
                current_cue_id = Some(cue_id.clone());
                current_cue = Some(SoundscapeCue {
                    cue_id,
                    ost_ref: String::new(),
                    title: String::new(),
                    album: String::new(),
                    bpm: 120,
                    key: String::new(),
                    fade_in_ms: 400,
                    fade_out_ms: 1_200,
                    gain_db: -12.0,
                    duck_db: -6.0,
                    default_pan: 0.0,
                    distribution: "NonCommercial".to_owned(),
                    commercial_replacement: None,
                });
            }
            "music_cues" if indent >= 4 => {
                if let (Some(cue), Some((key, val))) =
                    (current_cue.as_mut(), split_yaml_kv(trimmed_line))
                {
                    match key {
                        "ost_ref" => cue.ost_ref = unquote_yaml(val),
                        "title" => cue.title = unquote_yaml(val),
                        "album" => cue.album = unquote_yaml(val),
                        "bpm" => {
                            if let Ok(v) = val.parse::<u16>() {
                                cue.bpm = v;
                            }
                        }
                        "key" => cue.key = unquote_yaml(val),
                        "fade_in_ms" => {
                            if let Ok(v) = val.parse::<u32>() {
                                cue.fade_in_ms = v;
                            }
                        }
                        "fade_out_ms" => {
                            if let Ok(v) = val.parse::<u32>() {
                                cue.fade_out_ms = v;
                            }
                        }
                        "gain_db" => {
                            if let Ok(v) = val.parse::<f32>() {
                                cue.gain_db = v;
                            }
                        }
                        "duck_db" => {
                            if let Ok(v) = val.parse::<f32>() {
                                cue.duck_db = v;
                            }
                        }
                        "default_pan" => {
                            if let Ok(v) = val.parse::<f32>() {
                                cue.default_pan = v;
                            }
                        }
                        "distribution" => cue.distribution = unquote_yaml(val),
                        "commercial_replacement" => {
                            let s = unquote_yaml(val);
                            cue.commercial_replacement =
                                (!s.is_empty() && s != "null").then_some(s);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    flush_cue(&mut cues, &mut current_cue_id, &mut current_cue);
    if cues.is_empty() {
        return Err(AudioPlaybackError::ManifestParse {
            source_name: "soundscapes.yaml".to_owned(),
            reason: "no music_cues entries parsed".to_owned(),
        });
    }
    Ok((format, cues))
}

fn flush_cue(
    cues: &mut BTreeMap<String, SoundscapeCue>,
    id: &mut Option<String>,
    cue: &mut Option<SoundscapeCue>,
) {
    if let (Some(key), Some(val)) = (id.take(), cue.take()) {
        cues.insert(key, val);
    }
}

/// Parses a boss phase transitions manifest in either JSON or compact YAML format.
pub fn parse_boss_transitions_manifest(
    raw: &str,
) -> Result<Vec<BossPhaseTransitionRecord>, AudioPlaybackError> {
    let trimmed = raw.trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if trimmed.starts_with('[') {
            return serde_json::from_str(trimmed).map_err(|err| {
                AudioPlaybackError::ManifestParse {
                    source_name: "boss_phase_transitions.json".to_owned(),
                    reason: err.to_string(),
                }
            });
        }
        #[derive(Deserialize)]
        struct JsonDoc {
            bosses: Vec<BossPhaseTransitionRecord>,
        }
        let doc: JsonDoc =
            serde_json::from_str(trimmed).map_err(|err| AudioPlaybackError::ManifestParse {
                source_name: "boss_phase_transitions.json".to_owned(),
                reason: err.to_string(),
            })?;
        return Ok(doc.bosses);
    }

    let mut bosses = Vec::new();
    let mut in_bosses = false;
    let mut in_phases = false;
    let mut current_boss: Option<BossPhaseTransitionRecord> = None;
    let mut current_phase: Option<BossPhaseStem> = None;

    for line in raw.lines() {
        let content = strip_yaml_comment(line);
        let trimmed_line = content.trim();
        if trimmed_line.is_empty() {
            continue;
        }
        let indent = leading_spaces(content);
        if indent == 0 {
            flush_boss_phase(&mut current_boss, &mut current_phase);
            if let Some(b) = current_boss.take() {
                bosses.push(b);
            }
            in_bosses = trimmed_line.starts_with("bosses:");
            in_phases = false;
            continue;
        }
        if !in_bosses {
            continue;
        }

        if trimmed_line.starts_with("- boss_id:") {
            flush_boss_phase(&mut current_boss, &mut current_phase);
            if let Some(b) = current_boss.take() {
                bosses.push(b);
            }
            let val = unquote_yaml(trimmed_line.trim_start_matches("- boss_id:").trim());
            current_boss = Some(new_boss_record(val));
            in_phases = false;
            continue;
        }

        if trimmed_line.starts_with("- phase:") {
            flush_boss_phase(&mut current_boss, &mut current_phase);
            let phase_num = trimmed_line
                .trim_start_matches("- phase:")
                .trim()
                .parse::<u32>()
                .unwrap_or(1);
            current_phase = Some(new_phase_stem(phase_num));
            in_phases = true;
            continue;
        }

        if trimmed_line == "phases:" {
            in_phases = true;
            continue;
        }

        if in_phases && indent >= 4 {
            if let (Some(phase), Some((key, val))) =
                (current_phase.as_mut(), split_yaml_kv(trimmed_line))
            {
                match key {
                    "phase" => {
                        if let Ok(v) = val.parse::<u32>() {
                            phase.phase = v;
                        }
                    }
                    "track_id" => phase.track_id = unquote_yaml(val),
                    "title" => phase.title = unquote_yaml(val),
                    "album" => phase.album = unquote_yaml(val),
                    "transition_mode" => {
                        phase.transition_mode = BossTransitionMode::parse_label(val)
                    }
                    "fade_in_ms" => {
                        if let Ok(v) = val.parse::<u32>() {
                            phase.fade_in_ms = v;
                        }
                    }
                    "fade_out_ms" => {
                        if let Ok(v) = val.parse::<u32>() {
                            phase.fade_out_ms = v;
                        }
                    }
                    "beat_drop_silence_ms" => {
                        if let Ok(v) = val.parse::<u32>() {
                            phase.beat_drop_silence_ms = v;
                        }
                    }
                    "duck_db" => {
                        if let Ok(v) = val.parse::<f32>() {
                            phase.duck_db = v;
                        }
                    }
                    "narrative_trigger" => phase.narrative_trigger = unquote_yaml(val),
                    _ => {}
                }
            }
        } else if let (Some(boss), Some((key, val))) =
            (current_boss.as_mut(), split_yaml_kv(trimmed_line))
        {
            match key {
                "display_name" => boss.display_name = unquote_yaml(val),
                "book_id" => boss.book_id = unquote_yaml(val),
                "is_multi_phase" => boss.is_multi_phase = parse_yaml_bool(val),
                "non_commercial_only" => boss.non_commercial_only = parse_yaml_bool(val),
                _ => {}
            }
        }
    }

    flush_boss_phase(&mut current_boss, &mut current_phase);
    if let Some(b) = current_boss.take() {
        bosses.push(b);
    }

    // Also handle zero-indent `- boss_id:` right under `bosses:` in real HSR files.
    if bosses.is_empty() && raw.contains("- boss_id:") {
        let mut alt_bosses = Vec::new();
        let mut alt_boss: Option<BossPhaseTransitionRecord> = None;
        let mut alt_phase: Option<BossPhaseStem> = None;
        let mut alt_in_phases = false;
        for line in raw.lines() {
            let trimmed_line = strip_yaml_comment(line).trim();
            if trimmed_line.is_empty() {
                continue;
            }
            if let Some(rest) = trimmed_line.strip_prefix("- boss_id:") {
                flush_boss_phase(&mut alt_boss, &mut alt_phase);
                if let Some(b) = alt_boss.take() {
                    alt_bosses.push(b);
                }
                alt_boss = Some(new_boss_record(unquote_yaml(rest.trim())));
                alt_in_phases = false;
                continue;
            }
            if let Some(rest) = trimmed_line.strip_prefix("- phase:") {
                flush_boss_phase(&mut alt_boss, &mut alt_phase);
                let num = rest.trim().parse::<u32>().unwrap_or(1);
                alt_phase = Some(new_phase_stem(num));
                alt_in_phases = true;
                continue;
            }
            if trimmed_line == "phases:" {
                alt_in_phases = true;
                continue;
            }
            if alt_in_phases {
                if let (Some(phase), Some((key, val))) =
                    (alt_phase.as_mut(), split_yaml_kv(trimmed_line))
                {
                    apply_phase_kv(phase, key, val);
                }
            } else if let (Some(boss), Some((key, val))) =
                (alt_boss.as_mut(), split_yaml_kv(trimmed_line))
            {
                apply_boss_kv(boss, key, val);
            }
        }
        flush_boss_phase(&mut alt_boss, &mut alt_phase);
        if let Some(b) = alt_boss.take() {
            alt_bosses.push(b);
        }
        bosses = alt_bosses;
    }

    if bosses.is_empty() {
        return Err(AudioPlaybackError::ManifestParse {
            source_name: "boss_phase_transitions.yaml".to_owned(),
            reason: "no boss transition entries parsed".to_owned(),
        });
    }
    Ok(bosses)
}

fn new_boss_record(boss_id: String) -> BossPhaseTransitionRecord {
    BossPhaseTransitionRecord {
        boss_id,
        display_name: String::new(),
        book_id: String::new(),
        is_multi_phase: false,
        non_commercial_only: true,
        phases: Vec::new(),
    }
}

fn new_phase_stem(phase: u32) -> BossPhaseStem {
    BossPhaseStem {
        phase,
        track_id: String::new(),
        title: String::new(),
        album: String::new(),
        transition_mode: BossTransitionMode::Crossfade,
        fade_in_ms: 400,
        fade_out_ms: 1_200,
        beat_drop_silence_ms: 0,
        duck_db: -6.0,
        narrative_trigger: String::new(),
    }
}

fn apply_boss_kv(boss: &mut BossPhaseTransitionRecord, key: &str, val: &str) {
    match key {
        "display_name" => boss.display_name = unquote_yaml(val),
        "book_id" => boss.book_id = unquote_yaml(val),
        "is_multi_phase" => boss.is_multi_phase = parse_yaml_bool(val),
        "non_commercial_only" => boss.non_commercial_only = parse_yaml_bool(val),
        _ => {}
    }
}

fn apply_phase_kv(phase: &mut BossPhaseStem, key: &str, val: &str) {
    match key {
        "track_id" => phase.track_id = unquote_yaml(val),
        "title" => phase.title = unquote_yaml(val),
        "album" => phase.album = unquote_yaml(val),
        "transition_mode" => phase.transition_mode = BossTransitionMode::parse_label(val),
        "fade_in_ms" => {
            if let Ok(v) = val.parse::<u32>() {
                phase.fade_in_ms = v;
            }
        }
        "fade_out_ms" => {
            if let Ok(v) = val.parse::<u32>() {
                phase.fade_out_ms = v;
            }
        }
        "beat_drop_silence_ms" => {
            if let Ok(v) = val.parse::<u32>() {
                phase.beat_drop_silence_ms = v;
            }
        }
        "duck_db" => {
            if let Ok(v) = val.parse::<f32>() {
                phase.duck_db = v;
            }
        }
        "narrative_trigger" => phase.narrative_trigger = unquote_yaml(val),
        _ => {}
    }
}

fn flush_boss_phase(
    boss: &mut Option<BossPhaseTransitionRecord>,
    phase: &mut Option<BossPhaseStem>,
) {
    if let (Some(b), Some(p)) = (boss.as_mut(), phase.take()) {
        b.phases.push(p);
    }
}

/// Parses a pronunciation manifest in either JSON or compact YAML format.
pub fn parse_pronunciation_manifest(
    raw: &str,
) -> Result<Vec<PronunciationEntry>, AudioPlaybackError> {
    let trimmed = raw.trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if trimmed.starts_with('[') {
            return serde_json::from_str(trimmed).map_err(|err| {
                AudioPlaybackError::ManifestParse {
                    source_name: "pronunciation.json".to_owned(),
                    reason: err.to_string(),
                }
            });
        }
        #[derive(Deserialize)]
        struct JsonDoc {
            entries: Vec<PronunciationEntry>,
        }
        let doc: JsonDoc =
            serde_json::from_str(trimmed).map_err(|err| AudioPlaybackError::ManifestParse {
                source_name: "pronunciation.json".to_owned(),
                reason: err.to_string(),
            })?;
        return Ok(doc.entries);
    }

    let mut entries = Vec::new();
    let mut current: Option<PronunciationEntry> = None;
    for line in raw.lines() {
        let trimmed_line = strip_yaml_comment(line).trim();
        if trimmed_line.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed_line.strip_prefix("- term:") {
            if let Some(prev) = current.take() {
                entries.push(prev);
            }
            current = Some(PronunciationEntry {
                term: unquote_yaml(rest.trim()),
                respelling: String::new(),
                ipa: String::new(),
                omnivoice_phoneme: String::new(),
            });
            continue;
        }
        if let (Some(entry), Some((key, val))) = (current.as_mut(), split_yaml_kv(trimmed_line)) {
            match key {
                "respelling" => entry.respelling = unquote_yaml(val),
                "ipa" => entry.ipa = unquote_yaml(val),
                "omnivoice_phoneme" => entry.omnivoice_phoneme = unquote_yaml(val),
                _ => {}
            }
        }
    }
    if let Some(prev) = current.take() {
        entries.push(prev);
    }
    if entries.is_empty() {
        return Err(AudioPlaybackError::ManifestParse {
            source_name: "pronunciation.yaml".to_owned(),
            reason: "no pronunciation entries parsed".to_owned(),
        });
    }
    Ok(entries)
}

/// Parses a cast manifest in either JSON or compact YAML format.
pub fn parse_cast_manifest(raw: &str) -> Result<Vec<CastManifestEntry>, AudioPlaybackError> {
    let trimmed = raw.trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if trimmed.starts_with('[') {
            return serde_json::from_str(trimmed).map_err(|err| {
                AudioPlaybackError::ManifestParse {
                    source_name: "cast_manifest.json".to_owned(),
                    reason: err.to_string(),
                }
            });
        }
        #[derive(Deserialize)]
        struct JsonDoc {
            cast: BTreeMap<String, CastManifestEntry>,
        }
        let doc: JsonDoc =
            serde_json::from_str(trimmed).map_err(|err| AudioPlaybackError::ManifestParse {
                source_name: "cast_manifest.json".to_owned(),
                reason: err.to_string(),
            })?;
        return Ok(doc.cast.into_values().collect());
    }

    let mut entries = Vec::new();
    let mut in_cast = false;
    let mut current: Option<CastManifestEntry> = None;
    let mut last_field: &str = "";

    for line in raw.lines() {
        let content = strip_yaml_comment(line);
        let trimmed_line = content.trim();
        if trimmed_line.is_empty() {
            continue;
        }
        let indent = leading_spaces(content);
        if indent == 0 {
            if let Some(c) = current.take() {
                entries.push(c);
            }
            in_cast = trimmed_line.starts_with("cast:");
            last_field = "";
            continue;
        }
        if !in_cast {
            continue;
        }
        if indent == 2 && trimmed_line.ends_with(':') {
            if let Some(c) = current.take() {
                entries.push(c);
            }
            let id = trimmed_line.trim_end_matches(':').trim().to_owned();
            current = Some(CastManifestEntry {
                id,
                canonical_name: String::new(),
                voice_id: String::new(),
                voice_type: "cloned".to_owned(),
                non_commercial_only: true,
                design_prompt: String::new(),
                fallback_voice_id: CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
                fallback_voice_name: "Aha \u{00B7} Calibre narrator".to_owned(),
                style: String::new(),
                avatar_path: None,
            });
            last_field = "";
            continue;
        }
        if indent >= 4
            && let Some(entry) = current.as_mut()
        {
            if let Some((key, val)) = split_yaml_kv(trimmed_line) {
                last_field = match key {
                    "canonical_name" => {
                        entry.canonical_name = unquote_yaml(val);
                        "canonical_name"
                    }
                    "voice_id" => {
                        entry.voice_id = unquote_yaml(val);
                        "voice_id"
                    }
                    "voice_type" => {
                        entry.voice_type = unquote_yaml(val);
                        "voice_type"
                    }
                    "non_commercial_only" => {
                        entry.non_commercial_only = parse_yaml_bool(val);
                        "non_commercial_only"
                    }
                    "design_prompt" => {
                        entry.design_prompt = unquote_yaml(val);
                        "design_prompt"
                    }
                    "fallback_voice_id" => {
                        entry.fallback_voice_id = unquote_yaml(val);
                        "fallback_voice_id"
                    }
                    "fallback_voice_name" => {
                        entry.fallback_voice_name = unquote_yaml(val);
                        "fallback_voice_name"
                    }
                    "style" => {
                        entry.style = unquote_yaml(val);
                        "style"
                    }
                    "avatar_path" => {
                        let s = unquote_yaml(val);
                        entry.avatar_path = (!s.is_empty() && s != "null").then_some(s);
                        "avatar_path"
                    }
                    _ => "",
                };
            } else if last_field == "design_prompt" && !trimmed_line.starts_with('-') {
                if !entry.design_prompt.is_empty() {
                    entry.design_prompt.push(' ');
                }
                entry.design_prompt.push_str(trimmed_line);
            } else if last_field == "style" && !trimmed_line.starts_with('-') {
                if !entry.style.is_empty() {
                    entry.style.push(' ');
                }
                entry.style.push_str(trimmed_line);
            }
        }
    }
    if let Some(c) = current.take() {
        entries.push(c);
    }
    if entries.is_empty() {
        return Err(AudioPlaybackError::ManifestParse {
            source_name: "cast_manifest.yaml".to_owned(),
            reason: "no cast entries parsed".to_owned(),
        });
    }
    Ok(entries)
}

fn leading_spaces(line: &str) -> usize {
    line.chars().take_while(|c| *c == ' ').count()
}

fn strip_yaml_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    for (idx, ch) in line.char_indices() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '#' if !in_single
                && !in_double
                && (idx == 0 || line.as_bytes()[idx - 1].is_ascii_whitespace()) =>
            {
                return &line[..idx];
            }
            _ => {}
        }
    }
    line
}

fn split_yaml_kv(line: &str) -> Option<(&str, &str)> {
    if line.starts_with('-') {
        return None;
    }
    let idx = line.find(':')?;
    let key = line[..idx].trim();
    if key.is_empty() || key.contains(' ') {
        return None;
    }
    let val = line[idx + 1..].trim();
    Some((key, val))
}

fn unquote_yaml(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('\'') && trimmed.ends_with('\''))
            || (trimmed.starts_with('"') && trimmed.ends_with('"')))
    {
        return trimmed[1..trimmed.len() - 1].to_owned();
    }
    trimmed.to_owned()
}

fn parse_yaml_bool(raw: &str) -> bool {
    matches!(
        unquote_yaml(raw).to_ascii_lowercase().as_str(),
        "true" | "yes" | "1"
    )
}

const EMBEDDED_SOUNDSCAPES_YAML: &str = r#"schema_version: '1.0'
master_format:
  sample_rate_hz: 24000
  channels: 2
  bit_depth: 16
  encoding: pcm_s16le
  limiter: soft_knee
  panning: equal_power
music_cues:
  space-walk:
    ost_ref: ost:space_walk
    title: Space Walk
    album: Out of Control
    bpm: 112
    key: F major
    fade_in_ms: 1500
    fade_out_ms: 2000
    gain_db: -15.0
    duck_db: -6.0
    default_pan: 0.0
    distribution: NonCommercial
    commercial_replacement: original_bed:orbital_glass_pad_f_maj
  crisis:
    ost_ref: ost:crises
    title: Crises
    album: Out of Control
    bpm: 146
    key: C minor
    fade_in_ms: 400
    fade_out_ms: 1200
    gain_db: -12.0
    duck_db: -6.0
    default_pan: 0.0
    distribution: NonCommercial
    commercial_replacement: original_bed:industrial_pulse_c_min
  dawn-of-disaster:
    ost_ref: ost:dawn_of_disaster
    title: Dawn of Disaster
    album: Out of Control
    bpm: 156
    key: C minor
    fade_in_ms: 250
    fade_out_ms: 1600
    gain_db: -11.0
    duck_db: -6.0
    default_pan: 0.0
    distribution: NonCommercial
    commercial_replacement: original_bed:orbital_boss_awakening_c_min
"#;

const EMBEDDED_BOSS_TRANSITIONS_YAML: &str = r#"schema_version: '1.0'
bosses:
- boss_id: doomsday_beast
  display_name: Doomsday Beast
  book_id: book-01
  is_multi_phase: true
  non_commercial_only: true
  phases:
  - phase: 1
    track_id: ost:crises
    title: Crises
    album: Out of Control
    transition_mode: crossfade
    fade_in_ms: 400
    fade_out_ms: 1200
    beat_drop_silence_ms: 0
    duck_db: -6.0
    narrative_trigger: Antimatter Legion breaches the railway platform.
  - phase: 2
    track_id: ost:dawn_of_disaster
    title: Dawn of Disaster
    album: Out of Control
    transition_mode: crossfade
    fade_in_ms: 250
    fade_out_ms: 1600
    beat_drop_silence_ms: 0
    duck_db: -6.0
    narrative_trigger: The Antimatter Engine exposes its core and the Stellaron flares awake.
"#;

const EMBEDDED_PRONUNCIATION_YAML: &str = "schema_version: '1.0'
default_language: en
entries:
- term: Aeon
  respelling: Ee-on
  ipa: /\u{02C8}i\u{02D0}.\u{0252}n/
  omnivoice_phoneme: '[IY1 AA0 N]'
- term: Akivili
  respelling: Ah-kee-vee-lee
  ipa: /\u{02CC}\u{0251}\u{02D0}.ki\u{02C8}vi\u{02D0}.li/
  omnivoice_phoneme: '[AA0 K IY0 V IY1 L IY0]'
- term: Qlipoth
  respelling: Klee-poth
  ipa: /\u{02C8}kli\u{02D0}.p\u{0252}\u{03B8}/
  omnivoice_phoneme: '[K L IY1 P AA0 TH]'
- term: Stellaron
  respelling: Stel-uh-ron
  ipa: /\u{02C8}st\u{025B}l.\u{0259}.r\u{0252}n/
  omnivoice_phoneme: '[S T EH1 L AH0 R AA0 N]'
- term: Jarilo
  respelling: Jah-ree-loh
  ipa: /d\u{0292}\u{0259}\u{02C8}ri\u{02D0}.lo\u{028A}/
  omnivoice_phoneme: '[JH AH0 R IY1 L OW0]'
- term: Penacony
  respelling: Pen-uh-koh-nee
  ipa: /p\u{025B}n.\u{0259}\u{02C8}ko\u{028A}.ni/
  omnivoice_phoneme: '[P EH0 N AH0 K OW1 N IY0]'
";

const EMBEDDED_CAST_MANIFEST_YAML: &str = "schema_version: '1.0'
cast:
  narrator:
    id: narrator
    canonical_name: Aha \u{00B7} Calibre narrator
    voice_id: 00613a3b-6460-4b4c-81df-13b06418310e
    style: wry cosmic storyteller narrator, clear resonant poise
    non_commercial_only: false
    voice_type: preset
    design_prompt: Warm resonant baritone-tenor cosmic storyteller with crisp diction and dry timing.
    fallback_voice_id: 00613a3b-6460-4b4c-81df-13b06418310e
    fallback_voice_name: Aha \u{00B7} Calibre narrator
  stelle:
    id: stelle
    canonical_name: Stelle
    voice_id: b2f15805-b1e9-5309-ad54-420fc275cb15
    style: calm young woman, dry understated cadence
    non_commercial_only: true
    voice_type: cloned
    design_prompt: Young adult woman in her early twenties, calm contralto-mezzo register, dry understated delivery.
    fallback_voice_id: 00613a3b-6460-4b4c-81df-13b06418310e
    fallback_voice_name: Aha \u{00B7} Calibre narrator
  dan_heng:
    id: dan_heng
    canonical_name: Dan Heng
    voice_id: d4b1c69d-6d17-5e77-a29f-00b8c9d0a1e2
    style: restrained composed baritone, precise scholarly diction
    non_commercial_only: true
    voice_type: cloned
    design_prompt: Composed young man, smooth low tenor-baritone, analytical and measured delivery.
    fallback_voice_id: 00613a3b-6460-4b4c-81df-13b06418310e
    fallback_voice_name: Aha \u{00B7} Calibre narrator
  march_7th:
    id: march_7th
    canonical_name: March 7th
    voice_id: c54df1ea-b41f-5ba9-91d9-ffea7f62382f
    style: energetic young woman, bright agile phrasing
    non_commercial_only: true
    voice_type: cloned
    design_prompt: Young woman with bright mezzo-soprano timbre, animated natural rhythm, warm earnest tone.
    fallback_voice_id: 00613a3b-6460-4b4c-81df-13b06418310e
    fallback_voice_name: Aha \u{00B7} Calibre narrator
";

const EMBEDDED_SAMPLE_ACT_JSON: &str = r#"{
  "schema_version": "1.0",
  "volume_id": "book-01",
  "book_title": "Of Snow and Ember",
  "act_number": 1,
  "act_title": "Act One: Railway Platform",
  "narrator_persona": "aeon_frame_narrator",
  "narrator_voice_id": "00613a3b-6460-4b4c-81df-13b06418310e",
  "distribution_profile": "non_commercial",
  "cast": [
    {
      "id": "narrator",
      "voice_id": "00613a3b-6460-4b4c-81df-13b06418310e",
      "voicebox_zip": null,
      "avatar_path": null,
      "baseline": "measured",
      "style": "wry",
      "non_commercial_only": false,
      "default_stage_zone": "offstage_narrator"
    },
    {
      "id": "stelle",
      "voice_id": "b2f15805-b1e9-5309-ad54-420fc275cb15",
      "voicebox_zip": "local_mirror/voices/stelle.voicebox.zip",
      "avatar_path": null,
      "baseline": "low",
      "style": "deadpan",
      "non_commercial_only": true,
      "default_stage_zone": "center"
    },
    {
      "id": "dan_heng",
      "voice_id": "d4b1c69d-6d17-5e77-a29f-00b8c9d0a1e2",
      "voicebox_zip": "local_mirror/voices/dan_heng.voicebox.zip",
      "avatar_path": null,
      "baseline": "measured",
      "style": "measured",
      "non_commercial_only": true,
      "default_stage_zone": "stage_left"
    }
  ],
  "scenes": [
    {
      "scene_id": "sc-01",
      "chapter_id": "ch-01",
      "title": "Platform Breach",
      "pov": "stelle",
      "location": "Supply Zone Railway Platform",
      "lighting_mood": "amber_alert",
      "participants": ["narrator", "stelle", "dan_heng"]
    }
  ],
  "beats": [
    {
      "audio_cue_id": "b-01",
      "chapter_id": "ch-01",
      "scene_id": "sc-01",
      "speaker": "narrator",
      "is_frame_narrator": true,
      "kind": "narration",
      "stage_zone": "offstage_narrator",
      "stereo_pan": 0.0,
      "camera_shot": "wide_establish",
      "lighting_mood": "amber_alert",
      "mood": "neutral",
      "intensity": 1,
      "pace": "normal",
      "pause_ms": 180,
      "nv_tags": [],
      "facial_expression": "calm",
      "blendshape_hint": {},
      "vocal_fx": "aeon_resonance",
      "text": "The station platform rattled beneath the gaze of an unseen Aeon."
    },
    {
      "audio_cue_id": "b-02",
      "chapter_id": "ch-01",
      "scene_id": "sc-01",
      "speaker": "stelle",
      "is_frame_narrator": false,
      "kind": "dialogue",
      "stage_zone": "center",
      "stereo_pan": 0.0,
      "camera_shot": "medium_two_shot",
      "lighting_mood": "amber_alert",
      "mood": "suspicion",
      "intensity": 2,
      "pace": "normal",
      "pause_ms": 120,
      "nv_tags": [],
      "facial_expression": "focused",
      "blendshape_hint": {},
      "vocal_fx": "none",
      "text": "[sigh] The Stellaron is humming louder than the engine."
    },
    {
      "audio_cue_id": "b-03",
      "chapter_id": "ch-01",
      "scene_id": "sc-01",
      "speaker": "dan_heng",
      "is_frame_narrator": false,
      "kind": "dialogue",
      "stage_zone": "stage_left",
      "stereo_pan": -0.35,
      "camera_shot": "closeup_dialogue",
      "lighting_mood": "amber_alert",
      "mood": "fear",
      "intensity": 2,
      "pace": "fast",
      "pause_ms": 0,
      "nv_tags": [],
      "facial_expression": "tense",
      "blendshape_hint": {},
      "vocal_fx": "none",
      "text": "Brace for impact. Qlipoth willing, the barrier holds."
    }
  ],
  "sound_events": [
    {
      "audio_cue_id": "b-03",
      "chapter_id": "ch-01",
      "scene_id": "sc-01",
      "cue_type": "boss_phase",
      "track_id": "ost.hss.boss_phase_two_transition",
      "phase": 2,
      "detail": "Doomsday Beast phase two awakening"
    }
  ]
}"#;
