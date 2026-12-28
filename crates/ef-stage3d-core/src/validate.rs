//! Structural, licensing, path-safety, and spoiler-firewall validation for Stage3D v1.0 acts.

use std::collections::BTreeSet;

use thiserror::Error;

use crate::schema::{DistributionProfile, Stage3dAct};

/// Supported Stage3D interchange schema version.
pub const STAGE3D_SCHEMA_VERSION: &str = "1.0";

const EARLY_VOLUME_IDS: &[&str] = &["book-01", "book-02", "book-03", "book-04a", "book-04b"];
const EARLY_VOLUME_PREFIXES: &[&str] = &["n1-", "n2-", "n3-", "n4-", "nc"];
const FORBIDDEN_EARLY_TERM: &str = concat!("nihi", "lux");

/// Validation errors reported by [`validate_act`] and [`check_spoiler_firewall`].
#[derive(Debug, Clone, PartialEq, Error)]
pub enum Stage3dValidationError {
    #[error("unsupported schema_version: expected `{expected}`, got `{actual}`")]
    UnsupportedSchemaVersion {
        expected: &'static str,
        actual: String,
    },

    #[error("duplicate cast id `{cast_id}`")]
    DuplicateCastId { cast_id: String },

    #[error("duplicate scene id `{scene_id}`")]
    DuplicateSceneId { scene_id: String },

    #[error(
        "invalid repo-relative POSIX path for cast `{cast_id}` field `{field}` (`{path}`): {reason}"
    )]
    InvalidAssetPath {
        cast_id: String,
        field: &'static str,
        path: String,
        reason: &'static str,
    },

    #[error("beat `{audio_cue_id}` references unknown scene_id `{scene_id}`")]
    UnknownSceneReference {
        audio_cue_id: String,
        scene_id: String,
    },

    #[error("beat `{audio_cue_id}` references unknown speaker `{speaker}`")]
    UnknownSpeakerReference {
        audio_cue_id: String,
        speaker: String,
    },

    #[error(
        "beat `{audio_cue_id}` has out-of-range stereo_pan {value} (expected finite value in -1.0..=1.0)"
    )]
    InvalidStereoPan { audio_cue_id: String, value: f32 },

    #[error("beat `{audio_cue_id}` has invalid intensity {value} (expected 0..=2)")]
    InvalidIntensity { audio_cue_id: String, value: u8 },

    #[error(
        "beat `{audio_cue_id}` blendshape `{key}` has out-of-range weight {value} (expected finite value in 0.0..=1.0)"
    )]
    InvalidBlendshapeWeight {
        audio_cue_id: String,
        key: String,
        value: f32,
    },

    #[error(
        "commercial distribution profile rejects non-commercial voice `{voice_id}` on cast `{cast_id}`"
    )]
    CommercialVoiceLicenseViolation { cast_id: String, voice_id: String },

    #[error(
        "spoiler firewall violation in volume `{volume_id}` at `{location}`: forbidden term `{forbidden_term}`"
    )]
    SpoilerFirewallViolation {
        volume_id: String,
        location: String,
        forbidden_term: &'static str,
    },
}

/// Validates schema version, asset paths, foreign keys, numeric bounds,
/// commercial voice licensing, and the volume spoiler firewall.
pub fn validate_act(act: &Stage3dAct) -> Result<(), Vec<Stage3dValidationError>> {
    let mut errors = Vec::new();

    if act.schema_version != STAGE3D_SCHEMA_VERSION {
        errors.push(Stage3dValidationError::UnsupportedSchemaVersion {
            expected: STAGE3D_SCHEMA_VERSION,
            actual: act.schema_version.clone(),
        });
    }

    let mut cast_ids = BTreeSet::new();
    for member in &act.cast {
        if !cast_ids.insert(member.id.as_str()) {
            errors.push(Stage3dValidationError::DuplicateCastId {
                cast_id: member.id.clone(),
            });
        }

        if let Some(path) = member.voicebox_zip.as_deref()
            && let Some(reason) = validate_repo_relative_posix_path(path)
        {
            errors.push(Stage3dValidationError::InvalidAssetPath {
                cast_id: member.id.clone(),
                field: "voicebox_zip",
                path: path.to_owned(),
                reason,
            });
        }

        if let Some(path) = member.avatar_path.as_deref()
            && let Some(reason) = validate_repo_relative_posix_path(path)
        {
            errors.push(Stage3dValidationError::InvalidAssetPath {
                cast_id: member.id.clone(),
                field: "avatar_path",
                path: path.to_owned(),
                reason,
            });
        }

        if act.distribution_profile == DistributionProfile::Commercial && member.non_commercial_only
        {
            errors.push(Stage3dValidationError::CommercialVoiceLicenseViolation {
                cast_id: member.id.clone(),
                voice_id: member.voice_id.clone(),
            });
        }
    }

    let mut scene_ids = BTreeSet::new();
    for scene in &act.scenes {
        if !scene_ids.insert(scene.scene_id.as_str()) {
            errors.push(Stage3dValidationError::DuplicateSceneId {
                scene_id: scene.scene_id.clone(),
            });
        }
    }

    for beat in &act.beats {
        if !scene_ids.contains(beat.scene_id.as_str()) {
            errors.push(Stage3dValidationError::UnknownSceneReference {
                audio_cue_id: beat.audio_cue_id.clone(),
                scene_id: beat.scene_id.clone(),
            });
        }

        if !cast_ids.contains(beat.speaker.as_str()) {
            errors.push(Stage3dValidationError::UnknownSpeakerReference {
                audio_cue_id: beat.audio_cue_id.clone(),
                speaker: beat.speaker.clone(),
            });
        }

        if !beat.stereo_pan.is_finite() || !(-1.0..=1.0).contains(&beat.stereo_pan) {
            errors.push(Stage3dValidationError::InvalidStereoPan {
                audio_cue_id: beat.audio_cue_id.clone(),
                value: beat.stereo_pan,
            });
        }

        if beat.intensity > 2 {
            errors.push(Stage3dValidationError::InvalidIntensity {
                audio_cue_id: beat.audio_cue_id.clone(),
                value: beat.intensity,
            });
        }

        for (key, &weight) in &beat.blendshape_hint {
            if !weight.is_finite() || !(0.0..=1.0).contains(&weight) {
                errors.push(Stage3dValidationError::InvalidBlendshapeWeight {
                    audio_cue_id: beat.audio_cue_id.clone(),
                    key: key.clone(),
                    value: weight,
                });
            }
        }
    }

    if let Err(spoiler_errors) = check_spoiler_firewall(act) {
        errors.extend(spoiler_errors);
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Checks early-volume spoiler firewall constraints against reader-facing text fields.
///
/// For volumes `book-01`, `book-02`, `book-03`, `book-04a`, `book-04b`, `n1-*`, `n2-*`,
/// `n3-*`, `n4-*`, and `nc*`, rejects case-insensitive (and zero-width/bidi-obfuscated)
/// occurrences of the gated v4.x alias inside reader-facing act, scene, beat, and sound fields.
pub fn check_spoiler_firewall(act: &Stage3dAct) -> Result<(), Vec<Stage3dValidationError>> {
    if !is_early_volume(&act.volume_id) {
        return Ok(());
    }

    let mut errors = Vec::new();
    check_text_field(&act.volume_id, "act_title", &act.act_title, &mut errors);
    check_text_field(&act.volume_id, "book_title", &act.book_title, &mut errors);
    check_text_field(
        &act.volume_id,
        "narrator_persona",
        &act.narrator_persona,
        &mut errors,
    );

    for scene in &act.scenes {
        let loc = format!("scenes[{}].title", scene.scene_id);
        check_text_field(&act.volume_id, &loc, &scene.title, &mut errors);
        let loc_pov = format!("scenes[{}].pov", scene.scene_id);
        check_text_field(&act.volume_id, &loc_pov, &scene.pov, &mut errors);
        let loc_place = format!("scenes[{}].location", scene.scene_id);
        check_text_field(&act.volume_id, &loc_place, &scene.location, &mut errors);
    }

    for beat in &act.beats {
        let text_loc = format!("beats[{}].text", beat.audio_cue_id);
        check_text_field(&act.volume_id, &text_loc, &beat.text, &mut errors);

        if let Some(ref perf) = beat.qwen_performance_text {
            let loc = format!("beats[{}].qwen_performance_text", beat.audio_cue_id);
            check_text_field(&act.volume_id, &loc, perf, &mut errors);
        }

        if let Some(ref perf) = beat.omnivoice_performance_text {
            let loc = format!("beats[{}].omnivoice_performance_text", beat.audio_cue_id);
            check_text_field(&act.volume_id, &loc, perf, &mut errors);
        }

        if let Some(ref instruct) = beat.qwen_instruct {
            let loc = format!("beats[{}].qwen_instruct", beat.audio_cue_id);
            check_text_field(&act.volume_id, &loc, instruct, &mut errors);
        }
    }

    for (idx, event) in act.sound_events.iter().enumerate() {
        if let Some(ref track_id) = event.track_id {
            let loc = format!("sound_events[{idx}].track_id");
            check_text_field(&act.volume_id, &loc, track_id, &mut errors);
        }
        if let Some(ref detail) = event.detail {
            let loc = format!("sound_events[{idx}].detail");
            check_text_field(&act.volume_id, &loc, detail, &mut errors);
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn is_early_volume(volume_id: &str) -> bool {
    let normalized = volume_id.trim().to_ascii_lowercase();
    EARLY_VOLUME_IDS.contains(&normalized.as_str())
        || EARLY_VOLUME_PREFIXES
            .iter()
            .any(|prefix| normalized.starts_with(prefix))
}

fn is_ignored_spoiler_format_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

fn has_rtl_bidi_control(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(
            ch,
            '\u{061C}' | '\u{200F}' | '\u{202B}' | '\u{202E}' | '\u{2067}'
        )
    })
}

fn check_text_field(
    volume_id: &str,
    location: &str,
    text: &str,
    errors: &mut Vec<Stage3dValidationError>,
) {
    let normalized: String = text
        .chars()
        .filter(|&ch| !is_ignored_spoiler_format_char(ch))
        .map(|ch| ch.to_ascii_lowercase())
        .collect();
    let matched = normalized.contains(FORBIDDEN_EARLY_TERM)
        || (has_rtl_bidi_control(text)
            && normalized
                .chars()
                .rev()
                .collect::<String>()
                .contains(FORBIDDEN_EARLY_TERM));
    if matched {
        errors.push(Stage3dValidationError::SpoilerFirewallViolation {
            volume_id: volume_id.to_owned(),
            location: location.to_owned(),
            forbidden_term: FORBIDDEN_EARLY_TERM,
        });
    }
}

fn validate_repo_relative_posix_path(path: &str) -> Option<&'static str> {
    if path.trim().is_empty() {
        return Some("path must not be empty");
    }
    if path.contains('\0') {
        return Some("path must not contain NUL bytes");
    }
    if path.chars().any(char::is_control) {
        return Some("path must not contain control characters");
    }
    if path.chars().any(is_ignored_spoiler_format_char) {
        return Some("path must not contain invisible or bidi format characters");
    }
    if path.contains('\\') {
        return Some("backslashes are forbidden; use POSIX forward slashes");
    }
    if path.starts_with('/') {
        return Some("absolute POSIX paths are forbidden");
    }
    if path.contains("://") {
        return Some("URI schemes are forbidden in asset paths");
    }
    if has_windows_drive_prefix(path) {
        return Some("Windows drive-letter paths are forbidden");
    }
    let lower = path.to_ascii_lowercase();
    if lower.starts_with("blob:") || lower.starts_with("file:") || lower.starts_with("javascript:")
    {
        return Some("URI schemes are forbidden in asset paths");
    }
    if lower.contains("%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
        || lower.contains("%00")
        || lower.contains("%25")
        || lower.contains("%3a")
        || lower.contains("%40")
    {
        return Some("percent-encoded path separators or traversal are forbidden");
    }
    if path.split('/').any(|segment| segment == "..") {
        return Some("parent directory traversal (`..`) is forbidden");
    }
    None
}

fn has_windows_drive_prefix(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}
