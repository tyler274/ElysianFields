//! Deterministic ARKit blendshape and mood-to-VRM expression pose mapper.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::schema::{BeatEntry, Mood};

const MAX_HEAD_ANGLE_DEG: f32 = 15.0;

/// Normalized VRM 1.0 facial expression weights (`0.0..=1.0`) and subtle head posture hints.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct VrmExpressionPose {
    pub happy: f32,
    pub angry: f32,
    pub sad: f32,
    pub relaxed: f32,
    pub surprised: f32,
    pub aa: f32,
    pub ih: f32,
    pub ou: f32,
    pub ee: f32,
    pub oh: f32,
    pub blink: f32,
    pub head_nod_deg: f32,
    pub head_tilt_deg: f32,
}

/// Deterministically maps a beat's mood, intensity, non-verbal tags, and ARKit
/// `blendshape_hint` weights into a normalized [`VrmExpressionPose`].
#[must_use]
pub fn map_beat_to_vrm_pose(beat: &BeatEntry) -> VrmExpressionPose {
    let scale = match beat.intensity {
        0 => 0.35_f32,
        1 => 0.65_f32,
        _ => 1.0_f32,
    };

    let mut pose = VrmExpressionPose::default();

    // Baseline mood contribution scaled by beat intensity.
    match beat.mood {
        Mood::Neutral => {}
        Mood::Relief => {
            pose.relaxed = 0.70 * scale;
            pose.happy = 0.20 * scale;
            pose.head_nod_deg = 2.0 * scale;
            pose.head_tilt_deg = 2.0 * scale;
        }
        Mood::Suspicion => {
            pose.angry = 0.25 * scale;
            pose.head_tilt_deg = -4.0 * scale;
        }
        Mood::Joy => {
            pose.happy = 0.80 * scale;
            pose.head_nod_deg = 3.0 * scale;
            pose.head_tilt_deg = 3.0 * scale;
        }
        Mood::Fear => {
            pose.surprised = 0.60 * scale;
            pose.sad = 0.35 * scale;
            pose.head_nod_deg = -3.0 * scale;
            pose.head_tilt_deg = -2.0 * scale;
        }
        Mood::Anger => {
            pose.angry = 0.85 * scale;
            pose.head_nod_deg = -2.5 * scale;
        }
        Mood::Sadness => {
            pose.sad = 0.80 * scale;
            pose.head_nod_deg = 5.0 * scale;
            pose.head_tilt_deg = -3.0 * scale;
        }
    }

    // Non-verbal performance tag modulation.
    for raw_tag in &beat.nv_tags {
        let tag = raw_tag
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_ascii_lowercase();

        if matches_any(
            &tag,
            &["gasp", "surprise", "surprised", "shock", "startled"],
        ) {
            pose.surprised = pose.surprised.max(0.75 * scale);
            pose.oh = pose.oh.max(0.35 * scale);
            pose.head_nod_deg -= 2.0 * scale;
        }
        if matches_any(&tag, &["laugh", "chuckle", "giggle", "smile"]) {
            pose.happy = (pose.happy + 0.40 * scale).min(1.0);
            pose.aa = pose.aa.max(0.25 * scale);
        }
        if matches_any(&tag, &["sigh", "exhale", "relief"]) {
            pose.relaxed = (pose.relaxed + 0.35 * scale).min(1.0);
            pose.head_nod_deg += 2.5 * scale;
        }
        if matches_any(&tag, &["blink", "wink"]) {
            pose.blink = pose.blink.max(0.85);
        }
        if tag.contains("whisper") {
            pose.ou = pose.ou.max(0.15 * scale);
            pose.head_tilt_deg += 1.5 * scale;
        }
        if matches_any(&tag, &["growl", "snarl", "scoff", "hiss"]) {
            pose.angry = (pose.angry + 0.35 * scale).min(1.0);
        }
        if matches_any(&tag, &["sob", "cry", "whimper", "tremble"]) {
            pose.sad = (pose.sad + 0.40 * scale).min(1.0);
            pose.head_nod_deg += 2.0 * scale;
        }
    }

    // ARKit blendshape hint projection onto VRM expression channels.
    let hints = &beat.blendshape_hint;
    let mouth_smile = pair_hint(hints, "mouthSmileLeft", "mouthSmileRight");
    let brow_down = pair_hint(hints, "browDownLeft", "browDownRight");
    let brow_inner_up = single_hint(hints, "browInnerUp");
    let brow_outer_up = pair_hint(hints, "browOuterUpLeft", "browOuterUpRight");
    let eye_wide = pair_hint(hints, "eyeWideLeft", "eyeWideRight");
    let eye_squint = pair_hint(hints, "eyeSquintLeft", "eyeSquintRight");
    let mouth_frown = pair_hint(hints, "mouthFrownLeft", "mouthFrownRight");
    let jaw_open = single_hint(hints, "jawOpen");
    let mouth_funnel = single_hint(hints, "mouthFunnel");
    let mouth_pucker = single_hint(hints, "mouthPucker");
    let mouth_stretch = pair_hint(hints, "mouthStretchLeft", "mouthStretchRight");
    let mouth_dimple = pair_hint(hints, "mouthDimpleLeft", "mouthDimpleRight");
    let eye_blink = pair_hint(hints, "eyeBlinkLeft", "eyeBlinkRight");

    pose.happy = pose.happy.max(mouth_smile).max(eye_squint * mouth_smile);
    pose.angry = pose.angry.max(brow_down);
    pose.sad = pose.sad.max(mouth_frown).max(brow_inner_up * 0.75);
    pose.relaxed = pose.relaxed.max(eye_squint * 0.50);
    pose.surprised = pose
        .surprised
        .max(eye_wide)
        .max(brow_outer_up * 0.80)
        .max(brow_inner_up * 0.35);

    pose.aa = pose.aa.max(jaw_open);
    pose.oh = pose.oh.max(mouth_funnel);
    pose.ou = pose.ou.max(mouth_pucker);
    pose.ee = pose.ee.max(mouth_stretch);

    let grin_ih = if mouth_funnel < 0.2 && mouth_pucker < 0.2 {
        (jaw_open * mouth_smile * 0.60).max(mouth_dimple * 0.50)
    } else {
        mouth_dimple * 0.50
    };
    pose.ih = pose.ih.max(grin_ih);
    pose.blink = pose.blink.max(eye_blink);

    // Clamp every output channel unconditionally so no out-of-bounds or non-finite value escapes.
    pose.happy = clamp01(pose.happy);
    pose.angry = clamp01(pose.angry);
    pose.sad = clamp01(pose.sad);
    pose.relaxed = clamp01(pose.relaxed);
    pose.surprised = clamp01(pose.surprised);
    pose.aa = clamp01(pose.aa);
    pose.ih = clamp01(pose.ih);
    pose.ou = clamp01(pose.ou);
    pose.ee = clamp01(pose.ee);
    pose.oh = clamp01(pose.oh);
    pose.blink = clamp01(pose.blink);
    pose.head_nod_deg = clamp_angle(pose.head_nod_deg);
    pose.head_tilt_deg = clamp_angle(pose.head_tilt_deg);

    pose
}

fn single_hint(hints: &BTreeMap<String, f32>, key: &str) -> f32 {
    hints.get(key).copied().map(clamp01).unwrap_or(0.0)
}

fn pair_hint(hints: &BTreeMap<String, f32>, left: &str, right: &str) -> f32 {
    match (hints.get(left), hints.get(right)) {
        (Some(&l), Some(&r)) => (clamp01(l) + clamp01(r)) * 0.5,
        (Some(&l), None) => clamp01(l),
        (None, Some(&r)) => clamp01(r),
        (None, None) => 0.0,
    }
}

fn matches_any(tag: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| tag.contains(needle))
}

fn clamp01(value: f32) -> f32 {
    if !value.is_finite() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

fn clamp_angle(value: f32) -> f32 {
    if !value.is_finite() {
        0.0
    } else {
        value.clamp(-MAX_HEAD_ANGLE_DEG, MAX_HEAD_ANGLE_DEG)
    }
}
