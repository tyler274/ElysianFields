//! Deterministic dual-format HSR-MD parser extracting frontmatter, `@dir` cues,
//! OmniVoice non-verbal tags, boss phase markers, sound directives, and frame-narrator attribution.

use ef_stage3d_core::{
    BeatKind, CameraShot, DistributionProfile, Mood, Pace, SoundCueType, StageZone, VocalFx,
};
use serde::{Deserialize, Serialize};

use crate::error::HsrmdCompilerError;

/// Canonical speaker ID for the cosmic frame narrator.
pub const FRAME_NARRATOR_SPEAKER: &str = "narrator";

/// Canonical internal persona lock for the overall frame narrator (`staged-3d-play-spec.md`).
///
/// This is an internal machine attribution identifier, never rendered verbatim in Books 1-4B
/// reader-facing prose, front-matter, or stage captions.
pub const FRAME_NARRATOR_PERSONA: &str = "aeon_aha_nihilux";

/// Canonical commercially cleared fallback voice ID for the frame narrator.
pub const FRAME_NARRATOR_VOICE_ID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// All 13 verified OmniVoice inline non-verbal tags from `dual-format-spec.md`.
pub const CANONICAL_OMNIVOICE_TAGS: [&str; 13] = [
    "laughter",
    "sigh",
    "confirmation-en",
    "question-en",
    "question-ah",
    "question-oh",
    "question-ei",
    "question-yi",
    "surprise-ah",
    "surprise-oh",
    "surprise-wa",
    "surprise-yo",
    "dissatisfaction-hnn",
];

/// Additional stage-performance non-verbal / prosody cues recognized by the compiler.
pub const STAGE_PERFORMANCE_TAGS: [&str; 7] = [
    "pause", "whisper", "breath", "gasp", "chuckle", "scoff", "laugh",
];

/// Classification of a parsed bracketed performance tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OmniVoiceTagKind {
    /// One of the 13 canonical OmniVoice `NonVerbalTag` tokens.
    CanonicalOmniVoice,
    /// Stage/prosody performance cue (for example `[pause]`, `[whisper]`, `[breath]`).
    StagePerformance,
}

/// Extracted inline or directive-attached non-verbal performance tag.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OmniVoiceTag {
    /// Unbracketed lowercase slug (for example `"sigh"`, `"pause"`, `"whisper"`).
    pub slug: String,
    /// Bracketed token form (for example `"[sigh]"`).
    pub token: String,
    /// Canonical vs stage-performance classification.
    pub kind: OmniVoiceTagKind,
}

impl OmniVoiceTag {
    /// Parses a raw tag slug or bracketed token (case-insensitive) against the allowed registry.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .trim()
            .to_ascii_lowercase();
        let slug = trimmed.replace('_', "-");
        if CANONICAL_OMNIVOICE_TAGS.contains(&slug.as_str()) {
            return Some(Self {
                token: format!("[{slug}]"),
                slug,
                kind: OmniVoiceTagKind::CanonicalOmniVoice,
            });
        }
        if STAGE_PERFORMANCE_TAGS.contains(&slug.as_str()) {
            return Some(Self {
                token: format!("[{slug}]"),
                slug,
                kind: OmniVoiceTagKind::StagePerformance,
            });
        }
        None
    }
}

/// Parsed YAML-subset frontmatter metadata for an HSR-MD chapter or act script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrmdFrontmatter {
    /// Canonical volume ID (`book-01`..`book-05b`, `n1-1`..`n5-1`, `nc1`..`nc3`).
    pub volume_id: String,
    /// Optional reader-facing book title override.
    pub book_title: Option<String>,
    /// Unique chapter identifier (for example `"B01.P5.C01"`).
    pub chapter_id: String,
    /// One-based act number (`1..=5` for main books; `1` for novellas).
    pub act_number: u32,
    /// Reader-facing act or chapter title.
    pub act_title: String,
    /// Close third-person POV speaker ID.
    pub pov: String,
    /// Canonical scene location slug.
    pub location: String,
    /// Default scene lighting mood preset.
    pub lighting_mood: String,
    /// Locked overall frame narrator persona ID (`"aeon_aha_nihilux"` by default).
    pub narrator_persona: String,
    /// Optional soundtrack album hint (`hss`, `jvi`, `xlu`, `pen`, `amp`).
    pub world_album: Option<String>,
    /// Default target distribution profile for licensing checks.
    pub distribution_profile: DistributionProfile,
    /// Optional serialized chapter epigraph (checked by Spoiler Firewall).
    pub epigraph: Option<String>,
    /// Optional Dramatis Personae front-matter blurb (checked by Spoiler Firewall).
    pub dramatis_personae_note: Option<String>,
}

impl HsrmdFrontmatter {
    fn new_default(volume_id: String) -> Self {
        Self {
            volume_id,
            book_title: None,
            chapter_id: "ch-01".to_owned(),
            act_number: 1,
            act_title: "Act One".to_owned(),
            pov: "stelle".to_owned(),
            location: "hss_master_control_zone".to_owned(),
            lighting_mood: "cool_slate".to_owned(),
            narrator_persona: FRAME_NARRATOR_PERSONA.to_owned(),
            world_album: None,
            distribution_profile: DistributionProfile::NonCommercial,
            epigraph: None,
            dramatis_personae_note: None,
        }
    }
}

/// Parsed scene header within an HSR-MD script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrmdScene {
    /// Deterministic scene ID within the document.
    pub scene_id: String,
    /// Owning chapter ID.
    pub chapter_id: String,
    /// Reader-facing scene heading/title.
    pub title: String,
    /// Locked POV character ID.
    pub pov: String,
    /// Canonical location slug.
    pub location: String,
    /// Baseline scene lighting preset label.
    pub lighting_mood: String,
}

/// Parsed `<!-- @dir: ... -->` acting and staging direction cue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct HsrmdDirectionCue {
    /// Normalized speaker ID (`^[a-z0-9_]+$`).
    pub speaker: Option<String>,
    /// Emotional mood override.
    pub mood: Option<Mood>,
    /// Delivery intensity override (`0..=2`).
    pub intensity: Option<u8>,
    /// Delivery pace override.
    pub pace: Option<Pace>,
    /// Post-beat silence pad (`0 | 120 | 250 | 500` ms).
    pub pause_ms: Option<u32>,
    /// Vocal DSP preset override.
    pub vocal_fx: Option<VocalFx>,
    /// Camera shot override.
    pub camera_shot: Option<CameraShot>,
    /// Lighting preset override.
    pub lighting_mood: Option<String>,
    /// Stage blocking zone override.
    pub stage_zone: Option<StageZone>,
    /// Stereo pan override (`-1.0..=1.0`).
    pub stereo_pan: Option<f32>,
    /// Non-verbal tag prepended before spoken performance text.
    pub nv_prefix: Option<OmniVoiceTag>,
    /// Non-verbal tag appended after spoken performance text.
    pub nv_suffix: Option<OmniVoiceTag>,
    /// Optional explicit facial expression label.
    pub facial_expression: Option<String>,
    /// Source line number of the `@dir` directive.
    pub source_line: usize,
}

/// Parsed `@boss_phase` marker transitioning an encounter into a new boss phase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrmdBossPhaseMarker {
    /// Boss phase ordinal (`>= 1`, commonly `2` or `3`).
    pub phase: u32,
    /// Optional display name of the boss (checked by Spoiler Firewall).
    pub boss_name: Option<String>,
    /// Optional OST / stinger track identifier.
    pub track_id: Option<String>,
    /// Optional lighting preset override for the phase transition.
    pub lighting_mood: Option<String>,
    /// Optional dramatic stage caption/detail (checked by Spoiler Firewall).
    pub detail: Option<String>,
    /// Source line number of the directive.
    pub source_line: usize,
}

/// Parsed `@sfx`, `@amb`, or `@music` directive attached to the next turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrmdSoundDirective {
    /// Cue category (`sfx`, `amb`, `music`).
    pub cue_type: SoundCueType,
    /// Optional track or stem identifier.
    pub track_id: Option<String>,
    /// Optional descriptive detail (checked by Spoiler Firewall).
    pub detail: Option<String>,
    /// Optional boss phase index if specified.
    pub phase: Option<u32>,
    /// Source line number of the directive.
    pub source_line: usize,
}

/// Single parsed speaker, narrator, epigraph, or stage-direction turn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HsrmdTurn {
    /// Sequential 1-based cue identifier within the document (for example `"cue-0001"`).
    pub audio_cue_id: String,
    /// Owning scene identifier.
    pub scene_id: String,
    /// Owning chapter identifier.
    pub chapter_id: String,
    /// Canonical speaker ID (`"narrator"` for frame narration).
    pub speaker: String,
    /// `true` iff `speaker == "narrator"`.
    pub is_frame_narrator: bool,
    /// Frame narrator persona attribution when `is_frame_narrator == true`.
    pub frame_narrator_persona: Option<String>,
    /// Structural beat classification.
    pub kind: BeatKind,
    /// Raw text prior to tag stripping (excluding HTML directive comments).
    pub raw_text: String,
    /// Clean reader/subtitle text with all `[tag]` markers stripped.
    pub clean_text: String,
    /// Performance text retaining OmniVoice/non-verbal `[tag]` tokens inline.
    pub omnivoice_text: String,
    /// All non-verbal tags collected from inline markers, `@nv`, and `@dir`.
    pub nv_tags: Vec<OmniVoiceTag>,
    /// Attached `@dir` cue, if any.
    pub direction: Option<HsrmdDirectionCue>,
    /// Attached `@boss_phase` marker, if any.
    pub boss_phase: Option<HsrmdBossPhaseMarker>,
    /// Attached `@sfx` / `@amb` / `@music` directives.
    pub sound_directives: Vec<HsrmdSoundDirective>,
    /// Optional `@play` / `@caption` stage caption text (checked by Spoiler Firewall).
    pub stage_caption: Option<String>,
    /// Source line number where this turn started.
    pub source_line: usize,
}

/// Fully parsed dual-format HSR-MD document AST ready for Spoiler Firewall audit and compilation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HsrmdDocument {
    /// Chapter/act frontmatter metadata.
    pub frontmatter: HsrmdFrontmatter,
    /// Ordered scene entries.
    pub scenes: Vec<HsrmdScene>,
    /// Ordered performance turns (narration, dialogue, epigraph, stage directions).
    pub turns: Vec<HsrmdTurn>,
    /// Total count of explicit `<!-- @dir -->` directives consumed.
    pub direction_cue_count: usize,
    /// Total count of extracted OmniVoice / stage performance tags.
    pub omnivoice_tag_count: usize,
    /// Total count of `@boss_phase` transition markers.
    pub boss_phase_count: usize,
}

#[derive(Default)]
struct PendingAnnotations {
    direction: Option<HsrmdDirectionCue>,
    boss_phase: Option<HsrmdBossPhaseMarker>,
    sound_directives: Vec<HsrmdSoundDirective>,
    nv_tags: Vec<OmniVoiceTag>,
    stage_caption: Option<String>,
}

/// Parses a dual-format HSR-MD script into a deterministic [`HsrmdDocument`].
///
/// # Errors
/// Returns [`HsrmdCompilerError`] on malformed frontmatter, invalid directives,
/// unrecognized controlled-vocabulary values, invalid OmniVoice tags, or empty scripts.
#[expect(
    clippy::too_many_lines,
    reason = "single-pass deterministic state machine keeps line numbers and pending annotations in sync"
)]
pub fn parse_hsrmd(input: &str) -> Result<HsrmdDocument, HsrmdCompilerError> {
    let normalized = input.replace("\r\n", "\n");
    for (line_idx, line) in normalized.split('\n').enumerate() {
        if line
            .chars()
            .any(|ch| matches!(ch as u32, 0x00..=0x08 | 0x0B..=0x0C | 0x0E..=0x1F | 0x7F..=0x9F))
        {
            return Err(HsrmdCompilerError::InvalidFrontmatter {
                line: line_idx + 1,
                reason: "disallowed control character in HSR-MD script".to_owned(),
            });
        }
    }
    let lines: Vec<&str> = normalized.split('\n').collect();

    let (frontmatter, body_start_idx) = parse_frontmatter(&lines)?;

    let mut scenes = vec![HsrmdScene {
        scene_id: "sc-01".to_owned(),
        chapter_id: frontmatter.chapter_id.clone(),
        title: frontmatter.act_title.clone(),
        pov: frontmatter.pov.clone(),
        location: frontmatter.location.clone(),
        lighting_mood: frontmatter.lighting_mood.clone(),
    }];
    let mut current_scene_idx = 0_usize;
    let mut scene_break_pending = false;

    let mut turns: Vec<HsrmdTurn> = Vec::new();
    let mut pending = PendingAnnotations::default();
    let mut direction_cue_count = 0_usize;
    let mut omnivoice_tag_count = 0_usize;
    let mut boss_phase_count = 0_usize;

    if let Some(epigraph) = frontmatter
        .epigraph
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (clean_text, omnivoice_text, inline_tags) = extract_and_strip_tags(epigraph, 1)?;
        omnivoice_tag_count += inline_tags.len();
        turns.push(HsrmdTurn {
            audio_cue_id: format!("cue-{:04}", turns.len() + 1),
            scene_id: scenes[0].scene_id.clone(),
            chapter_id: frontmatter.chapter_id.clone(),
            speaker: FRAME_NARRATOR_SPEAKER.to_owned(),
            is_frame_narrator: true,
            frame_narrator_persona: Some(frontmatter.narrator_persona.clone()),
            kind: BeatKind::Epigraph,
            raw_text: epigraph.to_owned(),
            clean_text,
            omnivoice_text,
            nv_tags: inline_tags,
            direction: None,
            boss_phase: None,
            sound_directives: Vec::new(),
            stage_caption: None,
            source_line: 1,
        });
    }

    let mut idx = body_start_idx;
    while idx < lines.len() {
        let line_no = idx + 1;
        let trimmed = lines[idx].trim();

        if trimmed.is_empty() {
            idx += 1;
            continue;
        }

        if is_scene_break(trimmed) {
            scene_break_pending = true;
            idx += 1;
            continue;
        }

        if let Some(heading) = parse_heading(trimmed) {
            if scene_break_pending {
                let next_num = scenes.len() + 1;
                scenes.push(HsrmdScene {
                    scene_id: format!("sc-{next_num:02}"),
                    chapter_id: frontmatter.chapter_id.clone(),
                    title: heading.to_owned(),
                    pov: scenes[current_scene_idx].pov.clone(),
                    location: scenes[current_scene_idx].location.clone(),
                    lighting_mood: scenes[current_scene_idx].lighting_mood.clone(),
                });
                current_scene_idx = scenes.len() - 1;
                scene_break_pending = false;
            } else {
                scenes[current_scene_idx].title = heading.to_owned();
            }
            idx += 1;
            continue;
        }

        if let Some((directive_name, directive_body)) = parse_html_directive(trimmed) {
            match directive_name.as_str() {
                "dir" => {
                    let cue = parse_dir_directive(directive_body, line_no)?;
                    direction_cue_count += 1;
                    pending.direction = Some(cue);
                }
                "scene" => {
                    let new_scene = parse_scene_directive(
                        directive_body,
                        line_no,
                        scenes.len() + 1,
                        &frontmatter.chapter_id,
                        &scenes[current_scene_idx],
                    )?;
                    if scene_break_pending || !turns.is_empty() {
                        scenes.push(new_scene);
                        current_scene_idx = scenes.len() - 1;
                    } else {
                        scenes[current_scene_idx] = HsrmdScene {
                            scene_id: scenes[current_scene_idx].scene_id.clone(),
                            ..new_scene
                        };
                    }
                    scene_break_pending = false;
                }
                "boss_phase" | "boss-phase" => {
                    let marker = parse_boss_phase_directive(directive_body, line_no)?;
                    boss_phase_count += 1;
                    pending.boss_phase = Some(marker);
                }
                "sfx" | "amb" | "music" => {
                    let cue_type = match directive_name.as_str() {
                        "sfx" => SoundCueType::Sfx,
                        "amb" => SoundCueType::Amb,
                        _ => SoundCueType::Music,
                    };
                    let sound = parse_sound_directive(cue_type, directive_body, line_no)?;
                    pending.sound_directives.push(sound);
                }
                "nv" => {
                    let tag = OmniVoiceTag::parse(directive_body).ok_or_else(|| {
                        HsrmdCompilerError::InvalidOmniVoiceTag {
                            line: line_no,
                            tag: directive_body.trim().to_owned(),
                        }
                    })?;
                    pending.nv_tags.push(tag);
                }
                "play" | "caption" => {
                    let caption = parse_play_or_caption_directive(
                        directive_name.as_str(),
                        directive_body,
                        line_no,
                    )?;
                    if let Some(text) = caption {
                        if directive_name == "caption" {
                            // Standalone caption emits a stage direction turn immediately.
                            let (clean_text, omnivoice_text, inline_tags) =
                                extract_and_strip_tags(&text, line_no)?;
                            let mut all_tags = std::mem::take(&mut pending.nv_tags);
                            all_tags.extend(inline_tags);
                            omnivoice_tag_count += all_tags.len();
                            turns.push(HsrmdTurn {
                                audio_cue_id: format!("cue-{:04}", turns.len() + 1),
                                scene_id: scenes[current_scene_idx].scene_id.clone(),
                                chapter_id: frontmatter.chapter_id.clone(),
                                speaker: FRAME_NARRATOR_SPEAKER.to_owned(),
                                is_frame_narrator: true,
                                frame_narrator_persona: Some(frontmatter.narrator_persona.clone()),
                                kind: BeatKind::StageDirection,
                                raw_text: text.clone(),
                                clean_text,
                                omnivoice_text,
                                nv_tags: all_tags,
                                direction: pending.direction.take(),
                                boss_phase: pending.boss_phase.take(),
                                sound_directives: std::mem::take(&mut pending.sound_directives),
                                stage_caption: Some(text),
                                source_line: line_no,
                            });
                        } else {
                            pending.stage_caption = Some(text);
                        }
                    }
                }
                other => {
                    return Err(HsrmdCompilerError::InvalidDirective {
                        line: line_no,
                        directive: format!("@{other}"),
                        reason: "unsupported HSR-MD directive".to_owned(),
                    });
                }
            }
            idx += 1;
            continue;
        }

        // Reject unclosed HTML directive comments cleanly.
        if trimmed.starts_with("<!--") && trimmed.contains('@') && !trimmed.contains("-->") {
            return Err(HsrmdCompilerError::InvalidDirective {
                line: line_no,
                directive: trimmed.to_owned(),
                reason: "unterminated HTML comment directive".to_owned(),
            });
        }

        if scene_break_pending {
            let next_num = scenes.len() + 1;
            scenes.push(HsrmdScene {
                scene_id: format!("sc-{next_num:02}"),
                chapter_id: frontmatter.chapter_id.clone(),
                title: format!("Scene {next_num}"),
                pov: scenes[current_scene_idx].pov.clone(),
                location: scenes[current_scene_idx].location.clone(),
                lighting_mood: scenes[current_scene_idx].lighting_mood.clone(),
            });
            current_scene_idx = scenes.len() - 1;
            scene_break_pending = false;
        }

        // Accumulate contiguous paragraph lines (stopping at blank lines, comments, headings, or scene breaks).
        let start_line = line_no;
        let mut para_lines = vec![trimmed];
        idx += 1;
        while idx < lines.len() {
            let next = lines[idx].trim();
            if next.is_empty()
                || is_scene_break(next)
                || parse_heading(next).is_some()
                || next.starts_with("<!--")
            {
                break;
            }
            // Stop before a new script-style SPEAKER: turn line.
            if parse_script_speaker_line(next).is_some() {
                break;
            }
            para_lines.push(next);
            idx += 1;
        }

        let paragraph = para_lines.join(" ");
        let mut explicit_script_speaker: Option<String> = None;
        let effective_raw = if pending.direction.is_none()
            && let Some((spk, spoken)) = parse_script_speaker_line(&paragraph)
        {
            explicit_script_speaker = Some(spk);
            spoken.to_owned()
        } else {
            paragraph
        };

        let direction = pending.direction.take();
        let boss_phase = pending.boss_phase.take();
        let sound_directives = std::mem::take(&mut pending.sound_directives);
        let stage_caption = pending.stage_caption.take();
        let mut nv_tags = std::mem::take(&mut pending.nv_tags);

        let speaker = direction
            .as_ref()
            .and_then(|d| d.speaker.clone())
            .or(explicit_script_speaker)
            .unwrap_or_else(|| FRAME_NARRATOR_SPEAKER.to_owned());

        let is_frame_narrator = speaker == FRAME_NARRATOR_SPEAKER;
        let frame_narrator_persona =
            is_frame_narrator.then(|| frontmatter.narrator_persona.clone());

        let (mut clean_text, mut omnivoice_text, inline_tags) =
            extract_and_strip_tags(&effective_raw, start_line)?;

        if let Some(dir) = &direction
            && let Some(prefix) = &dir.nv_prefix
        {
            if !omnivoice_text.starts_with(&prefix.token) {
                omnivoice_text = format!("{} {omnivoice_text}", prefix.token);
            }
            nv_tags.insert(0, prefix.clone());
        }
        nv_tags.extend(inline_tags);
        if let Some(dir) = &direction
            && let Some(suffix) = &dir.nv_suffix
        {
            if !omnivoice_text.ends_with(&suffix.token) {
                omnivoice_text = format!("{omnivoice_text} {}", suffix.token);
            }
            nv_tags.push(suffix.clone());
        }

        // Clean surrounding straight/curly quotes only? Keep punctuation intact while ensuring no raw tags remain.
        clean_text = clean_text.trim().to_owned();
        if clean_text.is_empty()
            && let Some(cap) = &stage_caption
        {
            clean_text.clone_from(cap);
        }

        let kind = if stage_caption.is_some() && effective_raw.trim().is_empty() {
            BeatKind::StageDirection
        } else if is_frame_narrator {
            BeatKind::Narration
        } else {
            BeatKind::Dialogue
        };

        omnivoice_tag_count += nv_tags.len();
        turns.push(HsrmdTurn {
            audio_cue_id: format!("cue-{:04}", turns.len() + 1),
            scene_id: scenes[current_scene_idx].scene_id.clone(),
            chapter_id: frontmatter.chapter_id.clone(),
            speaker,
            is_frame_narrator,
            frame_narrator_persona,
            kind,
            raw_text: effective_raw,
            clean_text,
            omnivoice_text,
            nv_tags,
            direction,
            boss_phase,
            sound_directives,
            stage_caption,
            source_line: start_line,
        });
    }

    // If a trailing @play stage caption or @boss_phase marker appeared without body prose, emit a StageDirection turn.
    if pending.stage_caption.is_some() || pending.boss_phase.is_some() {
        let caption_text = pending
            .stage_caption
            .take()
            .or_else(|| pending.boss_phase.as_ref().and_then(|b| b.detail.clone()))
            .unwrap_or_else(|| "Boss phase transition.".to_owned());
        let (clean_text, omnivoice_text, inline_tags) =
            extract_and_strip_tags(&caption_text, lines.len())?;
        let mut all_tags = std::mem::take(&mut pending.nv_tags);
        all_tags.extend(inline_tags);
        omnivoice_tag_count += all_tags.len();
        turns.push(HsrmdTurn {
            audio_cue_id: format!("cue-{:04}", turns.len() + 1),
            scene_id: scenes[current_scene_idx].scene_id.clone(),
            chapter_id: frontmatter.chapter_id.clone(),
            speaker: FRAME_NARRATOR_SPEAKER.to_owned(),
            is_frame_narrator: true,
            frame_narrator_persona: Some(frontmatter.narrator_persona.clone()),
            kind: BeatKind::StageDirection,
            raw_text: caption_text.clone(),
            clean_text,
            omnivoice_text,
            nv_tags: all_tags,
            direction: pending.direction.take(),
            boss_phase: pending.boss_phase.take(),
            sound_directives: std::mem::take(&mut pending.sound_directives),
            stage_caption: Some(caption_text),
            source_line: lines.len(),
        });
    }

    if turns.is_empty() {
        return Err(HsrmdCompilerError::EmptyDocument);
    }

    Ok(HsrmdDocument {
        frontmatter,
        scenes,
        turns,
        direction_cue_count,
        omnivoice_tag_count,
        boss_phase_count,
    })
}

fn parse_frontmatter(lines: &[&str]) -> Result<(HsrmdFrontmatter, usize), HsrmdCompilerError> {
    let Some(first_non_empty) = lines.iter().position(|line| !line.trim().is_empty()) else {
        return Err(HsrmdCompilerError::EmptyDocument);
    };

    if lines[first_non_empty].trim() != "---" {
        return Err(HsrmdCompilerError::InvalidFrontmatter {
            line: first_non_empty + 1,
            reason: "HSR-MD script must begin with `---` frontmatter block".to_owned(),
        });
    }

    let Some(end_offset) = lines[first_non_empty + 1..]
        .iter()
        .position(|line| line.trim() == "---")
    else {
        return Err(HsrmdCompilerError::InvalidFrontmatter {
            line: first_non_empty + 1,
            reason: "unclosed YAML frontmatter block (missing closing `---`)".to_owned(),
        });
    };
    let end_idx = first_non_empty + 1 + end_offset;

    let mut fm = HsrmdFrontmatter::new_default(String::new());
    for (offset, raw_line) in lines[first_non_empty + 1..end_idx].iter().enumerate() {
        let line_no = first_non_empty + 2 + offset;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, val)) = trimmed.split_once(':') else {
            return Err(HsrmdCompilerError::InvalidFrontmatter {
                line: line_no,
                reason: format!("expected `key: value`, got `{trimmed}`"),
            });
        };
        let key = key.trim().to_ascii_lowercase();
        let val = unquote(val.trim()).to_owned();
        match key.as_str() {
            "volume_id" | "book_id" => fm.volume_id = val,
            "book_title" => fm.book_title = (!val.is_empty()).then_some(val),
            "chapter_id" => {
                if !val.is_empty() {
                    fm.chapter_id = val;
                }
            }
            "act_number" | "play_act" => {
                let parsed = val.parse::<u32>().map_err(|parse_err| {
                    HsrmdCompilerError::InvalidFrontmatter {
                        line: line_no,
                        reason: format!("invalid act_number `{val}`: {parse_err}"),
                    }
                })?;
                if parsed == 0 {
                    return Err(HsrmdCompilerError::InvalidFrontmatter {
                        line: line_no,
                        reason: "act_number must be >= 1".to_owned(),
                    });
                }
                fm.act_number = parsed;
            }
            "act_title" | "title" => {
                if !val.is_empty() {
                    fm.act_title = val;
                }
            }
            "pov" => {
                fm.pov = normalize_speaker_id(&val, line_no)?;
            }
            "location" => {
                if !val.is_empty() {
                    fm.location = val;
                }
            }
            "lighting_mood" | "lighting" => {
                if !val.is_empty() {
                    fm.lighting_mood = val;
                }
            }
            "narrator_persona" | "frame_narrator_persona" => {
                if !val.is_empty() {
                    fm.narrator_persona = val;
                }
            }
            "world_album" | "album" => {
                fm.world_album = (!val.is_empty()).then_some(val);
            }
            "distribution_profile" => {
                fm.distribution_profile = parse_distribution_profile(&val, line_no)?;
            }
            "epigraph" => {
                fm.epigraph = (!val.is_empty()).then_some(val);
            }
            "dramatis_personae_note" | "dramatis_personae" => {
                fm.dramatis_personae_note = (!val.is_empty()).then_some(val);
            }
            _ => {
                // Unknown optional frontmatter metadata keys are ignored gracefully for CommonMark compatibility.
            }
        }
    }

    if fm.volume_id.trim().is_empty() {
        return Err(HsrmdCompilerError::MissingFrontmatterField { field: "volume_id" });
    }

    Ok((fm, end_idx + 1))
}

fn parse_html_directive(line: &str) -> Option<(String, &str)> {
    let rest = line.strip_prefix("<!--")?.strip_suffix("-->")?.trim();
    let after_at = rest.strip_prefix('@')?;
    let split_idx = after_at
        .find(|ch: char| ch == ':' || ch.is_ascii_whitespace())
        .unwrap_or(after_at.len());
    let name = after_at[..split_idx].trim().to_ascii_lowercase();
    if name.is_empty() {
        return None;
    }
    let body = after_at[split_idx..]
        .trim_start_matches(':')
        .trim_start()
        .trim();
    Some((name, body))
}

fn parse_dir_directive(body: &str, line: usize) -> Result<HsrmdDirectionCue, HsrmdCompilerError> {
    let mut cue = HsrmdDirectionCue {
        source_line: line,
        ..HsrmdDirectionCue::default()
    };
    let pairs = tokenize_kv_pairs(body, "@dir", line)?;
    for (k, v) in pairs {
        match k.as_str() {
            "speaker" => cue.speaker = Some(normalize_speaker_id(&v, line)?),
            "mood" => cue.mood = Some(parse_mood(&v, line)?),
            "intensity" => {
                let parsed =
                    v.parse::<u8>()
                        .map_err(|_parse_err| HsrmdCompilerError::InvalidIntensity {
                            line,
                            value: v.clone(),
                        })?;
                if parsed > 2 {
                    return Err(HsrmdCompilerError::InvalidIntensity { line, value: v });
                }
                cue.intensity = Some(parsed);
            }
            "pace" => cue.pace = Some(parse_pace(&v, line)?),
            "pause_ms" | "pause" => {
                let parsed =
                    v.parse::<u32>()
                        .map_err(|_parse_err| HsrmdCompilerError::InvalidPauseMs {
                            line,
                            value: v.clone(),
                        })?;
                if !matches!(parsed, 0 | 120 | 250 | 500) {
                    return Err(HsrmdCompilerError::InvalidPauseMs { line, value: v });
                }
                cue.pause_ms = Some(parsed);
            }
            "vocal_fx" => cue.vocal_fx = Some(parse_vocal_fx(&v, line)?),
            "camera" | "camera_shot" => cue.camera_shot = Some(parse_camera_shot(&v, line)?),
            "lighting" | "lighting_mood" => cue.lighting_mood = Some(v),
            "zone" | "stage_zone" => cue.stage_zone = Some(parse_stage_zone(&v, line)?),
            "pan" | "stereo_pan" => {
                let parsed = v.parse::<f32>().map_err(|_parse_err| {
                    HsrmdCompilerError::InvalidStereoPan {
                        line,
                        value: v.clone(),
                    }
                })?;
                if !parsed.is_finite() || !(-1.0..=1.0).contains(&parsed) {
                    return Err(HsrmdCompilerError::InvalidStereoPan { line, value: v });
                }
                cue.stereo_pan = Some(parsed);
            }
            "nv_prefix" => {
                let tag = OmniVoiceTag::parse(&v)
                    .ok_or(HsrmdCompilerError::InvalidOmniVoiceTag { line, tag: v })?;
                cue.nv_prefix = Some(tag);
            }
            "nv_suffix" => {
                let tag = OmniVoiceTag::parse(&v)
                    .ok_or(HsrmdCompilerError::InvalidOmniVoiceTag { line, tag: v })?;
                cue.nv_suffix = Some(tag);
            }
            "expression" | "facial_expression" => cue.facial_expression = Some(v),
            "baseline" => {
                // Accepted per dual-format-spec.md as optional character register hint.
            }
            other => {
                return Err(HsrmdCompilerError::InvalidDirective {
                    line,
                    directive: "@dir".to_owned(),
                    reason: format!("unknown attribute `{other}`"),
                });
            }
        }
    }
    Ok(cue)
}

fn parse_scene_directive(
    body: &str,
    line: usize,
    next_num: usize,
    chapter_id: &str,
    fallback: &HsrmdScene,
) -> Result<HsrmdScene, HsrmdCompilerError> {
    let mut scene = HsrmdScene {
        scene_id: format!("sc-{next_num:02}"),
        chapter_id: chapter_id.to_owned(),
        title: format!("Scene {next_num}"),
        pov: fallback.pov.clone(),
        location: fallback.location.clone(),
        lighting_mood: fallback.lighting_mood.clone(),
    };
    for (k, v) in tokenize_kv_pairs(body, "@scene", line)? {
        match k.as_str() {
            "id" | "scene_id" => {
                scene.scene_id = if v.chars().all(|c| c.is_ascii_digit()) {
                    let parsed = v.parse::<u32>().map_err(|_parse_err| {
                        HsrmdCompilerError::InvalidDirective {
                            line,
                            directive: "@scene".to_owned(),
                            reason: format!("numeric scene id `{v}` exceeds u32 range"),
                        }
                    })?;
                    format!("sc-{parsed:02}")
                } else {
                    v
                };
            }
            "title" => scene.title = v,
            "pov" => scene.pov = normalize_speaker_id(&v, line)?,
            "location" => scene.location = v,
            "lighting" | "lighting_mood" => scene.lighting_mood = v,
            other => {
                return Err(HsrmdCompilerError::InvalidDirective {
                    line,
                    directive: "@scene".to_owned(),
                    reason: format!("unknown attribute `{other}`"),
                });
            }
        }
    }
    Ok(scene)
}

fn parse_boss_phase_directive(
    body: &str,
    line: usize,
) -> Result<HsrmdBossPhaseMarker, HsrmdCompilerError> {
    let mut phase = 2_u32;
    let mut boss_name = None;
    let mut track_id = None;
    let mut lighting_mood = None;
    let mut detail = None;

    for (k, v) in tokenize_kv_pairs(body, "@boss_phase", line)? {
        match k.as_str() {
            "phase" => {
                let parsed = v.parse::<u32>().map_err(|_parse_err| {
                    HsrmdCompilerError::InvalidBossPhase {
                        line,
                        value: v.clone(),
                    }
                })?;
                if parsed == 0 {
                    return Err(HsrmdCompilerError::InvalidBossPhase { line, value: v });
                }
                phase = parsed;
            }
            "boss" | "boss_name" => boss_name = Some(v),
            "track" | "track_id" | "stinger" => track_id = Some(v),
            "lighting" | "lighting_mood" => lighting_mood = Some(v),
            "detail" | "caption" => detail = Some(v),
            other => {
                return Err(HsrmdCompilerError::InvalidDirective {
                    line,
                    directive: "@boss_phase".to_owned(),
                    reason: format!("unknown attribute `{other}`"),
                });
            }
        }
    }

    Ok(HsrmdBossPhaseMarker {
        phase,
        boss_name,
        track_id,
        lighting_mood,
        detail,
        source_line: line,
    })
}

fn parse_sound_directive(
    cue_type: SoundCueType,
    body: &str,
    line: usize,
) -> Result<HsrmdSoundDirective, HsrmdCompilerError> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err(HsrmdCompilerError::InvalidDirective {
            line,
            directive: format!("@{cue_type:?}").to_ascii_lowercase(),
            reason: "missing sound cue identifier".to_owned(),
        });
    }
    // Support shorthand positional id: `<!-- @amb: amb_belobog_blizzard_howl -->`.
    if !trimmed.contains('=') && !trimmed.contains(':') {
        let track = trimmed.split('|').next().map(str::trim).unwrap_or(trimmed);
        return Ok(HsrmdSoundDirective {
            cue_type,
            track_id: Some(track.to_owned()),
            detail: None,
            phase: None,
            source_line: line,
        });
    }
    let mut track_id = None;
    let mut detail = None;
    let mut phase = None;
    for (k, v) in tokenize_kv_pairs(trimmed, "@sound", line)? {
        match k.as_str() {
            "id" | "track" | "track_id" => track_id = Some(v),
            "detail" | "caption" => detail = Some(v),
            "phase" => {
                let parsed = v.parse::<u32>().map_err(|_parse_err| {
                    HsrmdCompilerError::InvalidBossPhase {
                        line,
                        value: v.clone(),
                    }
                })?;
                phase = Some(parsed);
            }
            "action" | "gain_db" | "duck_db" | "fade_ms" | "pan" => {
                // Mixer envelope attributes are accepted and preserved cleanly by the spec.
            }
            _ => {}
        }
    }
    Ok(HsrmdSoundDirective {
        cue_type,
        track_id,
        detail,
        phase,
        source_line: line,
    })
}

fn parse_play_or_caption_directive(
    directive: &str,
    body: &str,
    line: usize,
) -> Result<Option<String>, HsrmdCompilerError> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if directive == "caption" && !trimmed.contains('=') {
        return Ok(Some(unquote(trimmed).to_owned()));
    }
    let mut text = None;
    for (k, v) in tokenize_kv_pairs(trimmed, directive, line)? {
        if matches!(k.as_str(), "stage" | "caption" | "text" | "line") {
            text = Some(v);
        }
    }
    Ok(text)
}

/// Tokenizes whitespace- or `|`-delimited `key=value` / `key: value` pairs, respecting double quotes.
fn tokenize_kv_pairs(
    input: &str,
    directive: &str,
    line: usize,
) -> Result<Vec<(String, String)>, HsrmdCompilerError> {
    let mut pairs = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        while i < chars.len() && (chars[i].is_whitespace() || chars[i] == '|') {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }

        let key_start = i;
        while i < chars.len() && chars[i] != '=' && chars[i] != ':' && chars[i] != '|' {
            i += 1;
        }
        let key = chars[key_start..i]
            .iter()
            .collect::<String>()
            .trim()
            .to_ascii_lowercase();
        if key.is_empty() || i >= chars.len() || chars[i] == '|' {
            return Err(HsrmdCompilerError::InvalidDirective {
                line,
                directive: directive.to_owned(),
                reason: format!("expected `key=value` pair near `{key}`"),
            });
        }
        i += 1; // skip '=' or ':'
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }

        let value = if i < chars.len() && (chars[i] == '"' || chars[i] == '\'') {
            let quote = chars[i];
            i += 1;
            let val_start = i;
            while i < chars.len() && chars[i] != quote {
                i += 1;
            }
            if i >= chars.len() {
                return Err(HsrmdCompilerError::InvalidDirective {
                    line,
                    directive: directive.to_owned(),
                    reason: format!("unterminated quoted value for `{key}`"),
                });
            }
            let val = chars[val_start..i].iter().collect::<String>();
            i += 1; // skip closing quote
            val
        } else {
            let val_start = i;
            while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '|' {
                i += 1;
            }
            chars[val_start..i].iter().collect::<String>()
        };

        pairs.push((key, value));
    }

    Ok(pairs)
}

/// Extracts all bracketed performance tags (`[sigh]`, `[pause]`, `[whisper]`, etc.) from text,
/// returning `(clean_text_without_tags, omnivoice_text_with_tags, tags)`.
fn extract_and_strip_tags(
    raw: &str,
    line: usize,
) -> Result<(String, String, Vec<OmniVoiceTag>), HsrmdCompilerError> {
    let mut clean = String::with_capacity(raw.len());
    let mut omnivoice = String::with_capacity(raw.len());
    let mut tags = Vec::new();
    let mut chars = raw.char_indices().peekable();

    while let Some((idx, ch)) = chars.next() {
        if ch == '['
            && let Some(rel_end) = raw[idx + 1..].find(']')
        {
            let inner = &raw[idx + 1..idx + 1 + rel_end];
            if !inner.is_empty()
                && inner
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                let tag = OmniVoiceTag::parse(inner).ok_or_else(|| {
                    HsrmdCompilerError::InvalidOmniVoiceTag {
                        line,
                        tag: inner.to_owned(),
                    }
                })?;
                omnivoice.push_str(&tag.token);
                tags.push(tag);
                // Advance iterator past closing ']'.
                let end_byte = idx + 1 + rel_end;
                while let Some(&(next_idx, _)) = chars.peek() {
                    if next_idx <= end_byte {
                        let _ = chars.next();
                    } else {
                        break;
                    }
                }
                continue;
            }
        }
        clean.push(ch);
        omnivoice.push(ch);
    }

    // Collapse double spaces left after removing inline tags.
    let clean_collapsed = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let omni_collapsed = omnivoice.split_whitespace().collect::<Vec<_>>().join(" ");
    Ok((clean_collapsed, omni_collapsed, tags))
}

fn parse_script_speaker_line(line: &str) -> Option<(String, &str)> {
    let (prefix, rest) = line.split_once(':')?;
    let p = prefix.trim();
    if p.len() < 2 || p.len() > 24 {
        return None;
    }
    if !p
        .chars()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        return None;
    }
    if !p.chars().any(|c| c.is_ascii_uppercase()) {
        return None;
    }
    let speaker = p.to_ascii_lowercase().replace('-', "_");
    Some((speaker, rest.trim()))
}

fn is_scene_break(line: &str) -> bool {
    matches!(line, "***" | "---" | "* * *")
}

fn parse_heading(line: &str) -> Option<&str> {
    let stripped = line.trim_start_matches('#');
    if stripped.len() < line.len() && stripped.starts_with(' ') {
        let heading = stripped.trim();
        (!heading.is_empty()).then_some(heading)
    } else {
        None
    }
}

fn unquote(val: &str) -> &str {
    let trimmed = val.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

fn normalize_speaker_id(raw: &str, line: usize) -> Result<String, HsrmdCompilerError> {
    let normalized = raw.trim().to_ascii_lowercase().replace('-', "_");
    if normalized.is_empty()
        || !normalized
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return Err(HsrmdCompilerError::InvalidSpeakerId {
            line,
            speaker: raw.to_owned(),
        });
    }
    Ok(normalized)
}

fn parse_mood(raw: &str, line: usize) -> Result<Mood, HsrmdCompilerError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "neutral" => Ok(Mood::Neutral),
        "relief" => Ok(Mood::Relief),
        "suspicion" => Ok(Mood::Suspicion),
        "joy" => Ok(Mood::Joy),
        "fear" => Ok(Mood::Fear),
        "anger" => Ok(Mood::Anger),
        "sadness" => Ok(Mood::Sadness),
        _ => Err(HsrmdCompilerError::InvalidMood {
            line,
            value: raw.to_owned(),
        }),
    }
}

fn parse_pace(raw: &str, line: usize) -> Result<Pace, HsrmdCompilerError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "slow" => Ok(Pace::Slow),
        "normal" => Ok(Pace::Normal),
        "fast" => Ok(Pace::Fast),
        _ => Err(HsrmdCompilerError::InvalidPace {
            line,
            value: raw.to_owned(),
        }),
    }
}

fn parse_vocal_fx(raw: &str, line: usize) -> Result<VocalFx, HsrmdCompilerError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "none" => Ok(VocalFx::None),
        "aeon_resonance" => Ok(VocalFx::AeonResonance),
        "stellaron_whisper" | "stellaron_thought" => Ok(VocalFx::StellaronWhisper),
        "radio_comm" | "radio_comms" => Ok(VocalFx::RadioComm),
        "dreamscape_echo" => Ok(VocalFx::DreamscapeEcho),
        "sam_armor" => Ok(VocalFx::SamArmor),
        "scepter_telemetry" => Ok(VocalFx::ScepterTelemetry),
        _ => Err(HsrmdCompilerError::InvalidVocalFx {
            line,
            value: raw.to_owned(),
        }),
    }
}

fn parse_camera_shot(raw: &str, line: usize) -> Result<CameraShot, HsrmdCompilerError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "narrator_overlook" | "tabletop_pullback" => Ok(CameraShot::NarratorOverlook),
        "wide_establish" | "establishing_wide" | "wide" => Ok(CameraShot::WideEstablish),
        "medium_two_shot" | "two_shot" | "two_shot_conversation" => Ok(CameraShot::MediumTwoShot),
        "closeup_dialogue" | "speaker_close_up" | "closeup" => Ok(CameraShot::CloseupDialogue),
        "dramatic_push" | "boss_phase_reveal" => Ok(CameraShot::DramaticPush),
        _ => Err(HsrmdCompilerError::InvalidCameraShot {
            line,
            value: raw.to_owned(),
        }),
    }
}

fn parse_stage_zone(raw: &str, line: usize) -> Result<StageZone, HsrmdCompilerError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "offstage_narrator" | "offstage" => Ok(StageZone::OffstageNarrator),
        "center" => Ok(StageZone::Center),
        "stage_left" | "left" => Ok(StageZone::StageLeft),
        "stage_right" | "right" => Ok(StageZone::StageRight),
        "upstage" => Ok(StageZone::Upstage),
        _ => Err(HsrmdCompilerError::InvalidStageZone {
            line,
            value: raw.to_owned(),
        }),
    }
}

fn parse_distribution_profile(
    raw: &str,
    line: usize,
) -> Result<DistributionProfile, HsrmdCompilerError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "non_commercial" | "non-commercial" => Ok(DistributionProfile::NonCommercial),
        "commercial" => Ok(DistributionProfile::Commercial),
        _ => Err(HsrmdCompilerError::InvalidDistributionProfile {
            line,
            value: raw.to_owned(),
        }),
    }
}
