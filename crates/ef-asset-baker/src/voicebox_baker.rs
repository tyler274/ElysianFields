//! Offline Voicebox PCM `.wav` cue baker and validated manifest emitter enforcing
//! the fail-closed `DistributionProfile::Commercial` voice licensing gate.

use std::fs;
use std::path::Path;

use ef_asset_pipeline::{DistributionProfile, validate_audio_graph};
use ef_card_assets::{
    CardAssetInput, CardAudioCueKind, build_audio_graph, generate_card_sfx_wav, sanitize_card_id,
};
use ef_hsr_sets::CardRarity;
use serde::{Deserialize, Serialize};

use crate::error::AssetBakerError;

/// Maximum permitted sample rate (Hz) for offline Voicebox PCM baking.
pub const MAX_VOICE_SAMPLE_RATE_HZ: u32 = 192_000;

const DEFAULT_VOICE_CUE_DURATION_MS: u32 = 250;
const FNV_OFFSET_BASIS: u64 = ef_core::digest::FNV1A_OFFSET_BASIS_64;

/// Metadata record for a single baked offline Voicebox `.wav` cue file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceboxLineCue {
    /// Source card definition ID.
    pub card_id: String,
    /// Printed collector number.
    pub collector_number: String,
    /// Relative `.wav` cue filename emitted inside the Voicebox pack directory.
    pub cue_filename: String,
    /// Sample rate in Hertz.
    pub sample_rate_hz: u32,
    /// Total PCM sample frames encoded in the cue.
    pub frame_count: u64,
    /// `true` when this voice cue uses a cloned voice subject to commercial gating.
    pub cloned_voice: bool,
    /// Optional non-cloned fallback voice identifier.
    pub fallback_voice_id: Option<String>,
    /// Encoded RIFF/WAVE file length in bytes.
    pub bytes: usize,
}

/// Validated Voicebox line pack manifest serialized alongside `.wav` cues.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceboxPackManifest {
    /// Sanitized set code identifying the pack.
    pub set_code: String,
    /// Distribution profile enforced during validation.
    pub profile: DistributionProfile,
    /// Ordered list of emitted Voicebox cue entries.
    pub cues: Vec<VoiceboxLineCue>,
    /// `true` when `ef_asset_pipeline::validate_audio_graph` passed.
    pub validation_passed: bool,
    /// Total bytes across all emitted `.wav` cues in this pack.
    pub total_bytes: u64,
    /// Deterministic FNV-1a 64-bit digest over set code, cue names, and WAV payloads.
    pub pack_hash: u64,
}

/// Synthesizes offline PCM `.wav` Voicebox cues and writes `voicebox_manifest.json`
/// under `out_dir`, validating the full stem graph with `ef_asset_pipeline::validate_audio_graph`.
///
/// Fails closed under [`DistributionProfile::Commercial`] if any `cloned_voice` cue lacks
/// active commercially-cleared fallback stem resolution.
pub fn bake_voicebox_pack(
    set_code: &str,
    inputs: &[CardAssetInput],
    out_dir: &Path,
    sample_rate_hz: u32,
    profile: DistributionProfile,
) -> Result<VoiceboxPackManifest, AssetBakerError> {
    if sample_rate_hz == 0 || sample_rate_hz > MAX_VOICE_SAMPLE_RATE_HZ {
        return Err(AssetBakerError::InvalidConfig {
            reason: format!(
                "sample_rate_hz must be in 1..={MAX_VOICE_SAMPLE_RATE_HZ}, got {sample_rate_hz}"
            ),
        });
    }

    let safe_set = sanitize_card_id(set_code);

    // Validate the full audio stem graph before touching the filesystem so Commercial
    // licensing rejections fail closed cleanly without emitting partial packs.
    let (stems, edges) = build_audio_graph(
        &safe_set,
        inputs,
        sample_rate_hz,
        DEFAULT_VOICE_CUE_DURATION_MS,
    );
    let audio_report = validate_audio_graph(&stems, &edges, profile);
    if !audio_report.passed {
        let summary = audio_report
            .issues
            .iter()
            .map(|issue| issue.message.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(AssetBakerError::AudioValidation {
            issues: audio_report.issues.len(),
            blocked_commercial_stems: audio_report.blocked_commercial_stems,
            summary,
        });
    }

    fs::create_dir_all(out_dir).map_err(|source| AssetBakerError::Io {
        path: safe_set.clone(),
        source,
    })?;

    let frame_count =
        ((u64::from(sample_rate_hz) * u64::from(DEFAULT_VOICE_CUE_DURATION_MS)) / 1_000).max(1);
    let mut cues = Vec::new();
    let mut total_bytes = 0_u64;
    let mut pack_hash = FNV_OFFSET_BASIS;
    pack_hash = ef_core::digest::fnv1a_64_update(pack_hash, safe_set.as_bytes());
    pack_hash = ef_core::digest::fnv1a_64_update(pack_hash, &sample_rate_hz.to_le_bytes());

    for input in inputs {
        let Some(voice_id) = input
            .voice_cue_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        else {
            continue;
        };

        let safe_voice = sanitize_card_id(voice_id);
        let cue_filename = format!("{safe_voice}.wav");
        let cue_kind = if input.spec.boss_saga.is_some() {
            CardAudioCueKind::BossPhase
        } else if input.spec.rarity == CardRarity::Mythic {
            CardAudioCueKind::Ultimate
        } else {
            CardAudioCueKind::EnterBattlefield
        };

        let wav = generate_card_sfx_wav(
            input,
            cue_kind,
            sample_rate_hz,
            DEFAULT_VOICE_CUE_DURATION_MS,
        );
        let target = out_dir.join(&cue_filename);
        fs::write(&target, &wav).map_err(|source| AssetBakerError::Io {
            path: cue_filename.clone(),
            source,
        })?;

        pack_hash = ef_core::digest::fnv1a_64_update(pack_hash, cue_filename.as_bytes());
        pack_hash = ef_core::digest::fnv1a_64_update(pack_hash, &wav);
        let cue_bytes = wav.len();
        total_bytes = total_bytes.saturating_add(cue_bytes as u64);

        cues.push(VoiceboxLineCue {
            card_id: input.spec.id.as_str().to_owned(),
            collector_number: input.collector_number.clone(),
            cue_filename,
            sample_rate_hz,
            frame_count,
            cloned_voice: input.cloned_voice,
            fallback_voice_id: input.fallback_voice_id.clone(),
            bytes: cue_bytes,
        });
    }

    let manifest = VoiceboxPackManifest {
        set_code: safe_set,
        profile,
        cues,
        validation_passed: audio_report.passed,
        total_bytes,
        pack_hash,
    };

    let manifest_json =
        serde_json::to_vec_pretty(&manifest).map_err(|source| AssetBakerError::Serialization {
            context: "voicebox_manifest.json".to_owned(),
            source,
        })?;
    let manifest_path = out_dir.join("voicebox_manifest.json");
    fs::write(&manifest_path, &manifest_json).map_err(|source| AssetBakerError::Io {
        path: "voicebox_manifest.json".to_owned(),
        source,
    })?;

    Ok(manifest)
}
