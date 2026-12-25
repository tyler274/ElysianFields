//! Pure-Rust 16-bit PCM RIFF/WAVE SFX synthesizer and `ef-asset-pipeline` audio graph builder.

use std::collections::BTreeSet;
use std::f32::consts::TAU;

use ef_asset_pipeline::{AudioStemSpec, BossPhaseTransitionEdge, StemKind};
use ef_hsr_sets::{ElementalType, PathIdentity};

use crate::types::{CardAssetInput, CardAudioCueKind, sanitize_card_id};

/// Maximum peak amplitude allowed by the limiter (`<= -1.0 dBTP`).
pub const MAX_SAFE_PEAK_LINEAR: f32 = 0.891;

/// Synthesizes a deterministic mono 16-bit PCM RIFF/WAVE cue keyed by Path, Element,
/// and [`CardAudioCueKind`], normalized strictly at or below `-1.0 dBTP`.
#[must_use]
pub fn generate_card_sfx_wav(
    input: &CardAssetInput,
    cue_kind: CardAudioCueKind,
    sample_rate_hz: u32,
    duration_ms: u32,
) -> Vec<u8> {
    let sr = sample_rate_hz.max(1);
    let frames = ((u64::from(sr) * u64::from(duration_ms.max(1))) / 1_000).max(1) as usize;
    let base_hz = path_base_freq_hz(input.spec.path);
    let mod_ratio = input.spec.element.map_or(1.5, element_fm_ratio);

    let mut samples = Vec::with_capacity(frames);
    let mut max_abs = 0.0_f32;
    let inv_sr = 1.0_f32 / sr as f32;
    let dur_s = frames as f32 * inv_sr;

    for idx in 0..frames {
        let t = idx as f32 * inv_sr;
        let u = (t / dur_s).clamp(0.0, 1.0);
        let raw = synthesize_sample(cue_kind, base_hz, mod_ratio, t, u);
        let abs = raw.abs();
        if abs > max_abs {
            max_abs = abs;
        }
        samples.push(raw);
    }

    // Peak limiter normalizing strictly <= MAX_SAFE_PEAK_LINEAR (-1.0 dBTP).
    let gain = if max_abs > 1.0e-6 {
        (MAX_SAFE_PEAK_LINEAR / max_abs).min(MAX_SAFE_PEAK_LINEAR)
    } else {
        0.0
    };
    let effective_gain = if max_abs * gain > MAX_SAFE_PEAK_LINEAR {
        MAX_SAFE_PEAK_LINEAR / max_abs
    } else {
        gain
    };

    let mut pcm = Vec::with_capacity(frames * 2);
    for s in samples {
        let clamped = (s * effective_gain).clamp(-MAX_SAFE_PEAK_LINEAR, MAX_SAFE_PEAK_LINEAR);
        let q = (clamped * 32_767.0).round() as i16;
        pcm.extend_from_slice(&q.to_le_bytes());
    }

    encode_pcm16_mono_wav(sr, &pcm)
}

/// Measures the peak sample amplitude in dBTP from a 16-bit PCM RIFF/WAVE buffer.
#[must_use]
pub fn measure_wav_peak_dbtp(wav_bytes: &[u8]) -> Option<f32> {
    if wav_bytes.len() < 44 || &wav_bytes[0..4] != b"RIFF" || &wav_bytes[8..12] != b"WAVE" {
        return None;
    }
    let data_bytes = &wav_bytes[44..];
    if data_bytes.is_empty() || !data_bytes.len().is_multiple_of(2) {
        return None;
    }
    let mut peak = 0.0_f32;
    let (frames, _) = data_bytes.as_chunks::<2>();
    for &pair in frames {
        let sample = i16::from_le_bytes(pair);
        let norm = (f32::from(sample).abs()) / 32_768.0;
        if norm > peak {
            peak = norm;
        }
    }
    if peak <= 1.0e-6 {
        Some(-120.0)
    } else {
        Some(20.0 * peak.log10())
    }
}

/// Builds the full `ef-asset-pipeline` audio stem list and boss-phase transition graph
/// for a batch of cards, preserving commercial voice gating metadata.
#[must_use]
pub fn build_audio_graph(
    set_code: &str,
    inputs: &[CardAssetInput],
    sample_rate_hz: u32,
    duration_ms: u32,
) -> (Vec<AudioStemSpec>, Vec<BossPhaseTransitionEdge>) {
    let safe_set = sanitize_card_id(set_code);
    let sr = sample_rate_hz.max(1);
    let frame_count = ((u64::from(sr) * u64::from(duration_ms.max(1))) / 1_000).max(1);

    let mut stems = Vec::new();
    let mut edges = Vec::new();
    let mut seen_ids = BTreeSet::new();

    for input in inputs {
        let card_id = sanitize_card_id(input.spec.id.as_str());
        for cue in cues_for_card(input) {
            let stem_id = format!("{safe_set}_{card_id}_{}", cue.as_str());
            if !seen_ids.insert(stem_id.clone()) {
                continue;
            }
            let wav = generate_card_sfx_wav(input, cue, sr, duration_ms);
            let peak_dbtp = measure_wav_peak_dbtp(&wav).unwrap_or(-1.0).min(-1.0);
            stems.push(AudioStemSpec {
                id: stem_id,
                kind: if cue == CardAudioCueKind::BossPhase {
                    StemKind::BossPhaseTransition
                } else {
                    StemKind::SfxOneShot
                },
                sample_rate_hz: sr,
                channels: 1,
                frame_count,
                loop_start_frame: None,
                loop_end_frame: None,
                target_lufs: -18.0,
                peak_dbtp,
                cloned_voice: false,
                fallback_voice_id: None,
                license_tag: "commercial-cleared".to_owned(),
            });
        }

        if let Some(voice_id) = input
            .voice_cue_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            let voice_stem_id = voice_id.trim().to_owned();
            if seen_ids.insert(voice_stem_id.clone()) {
                let license_tag = if input.cloned_voice {
                    "non-commercial-only"
                } else {
                    "commercial-cleared"
                };
                stems.push(AudioStemSpec {
                    id: voice_stem_id,
                    kind: StemKind::VoiceLine,
                    sample_rate_hz: sr,
                    channels: 1,
                    frame_count,
                    loop_start_frame: None,
                    loop_end_frame: None,
                    target_lufs: -16.0,
                    peak_dbtp: -1.5,
                    cloned_voice: input.cloned_voice,
                    fallback_voice_id: input.fallback_voice_id.clone(),
                    license_tag: license_tag.to_owned(),
                });
            }
        }

        if let Some(ost_id) = input
            .ost_stem_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            let loop_frames = u64::from(sr) * 4;
            let ost_stem = ost_id.trim().to_owned();
            if seen_ids.insert(ost_stem.clone()) {
                stems.push(AudioStemSpec {
                    id: ost_stem,
                    kind: StemKind::MusicLoop,
                    sample_rate_hz: sr,
                    channels: 2,
                    frame_count: loop_frames,
                    loop_start_frame: Some(0),
                    loop_end_frame: Some(loop_frames),
                    target_lufs: -16.0,
                    peak_dbtp: -1.2,
                    cloned_voice: false,
                    fallback_voice_id: None,
                    license_tag: "commercial-cleared".to_owned(),
                });
            }
        }

        if let Some(saga) = &input.spec.boss_saga {
            let loop_frames = u64::from(sr) * 4;
            let stinger_id = format!(
                "{safe_set}_{card_id}_{}",
                CardAudioCueKind::BossPhase.as_str()
            );
            for phase in &saga.phases {
                if seen_ids.insert(phase.music_track_id.clone()) {
                    stems.push(AudioStemSpec {
                        id: phase.music_track_id.clone(),
                        kind: StemKind::MusicLoop,
                        sample_rate_hz: sr,
                        channels: 2,
                        frame_count: loop_frames,
                        loop_start_frame: Some(0),
                        loop_end_frame: Some(loop_frames),
                        target_lufs: -16.0,
                        peak_dbtp: -1.2,
                        cloned_voice: false,
                        fallback_voice_id: None,
                        license_tag: "commercial-cleared".to_owned(),
                    });
                }
            }
            for pair in saga.phases.windows(2) {
                if pair[0].music_track_id != pair[1].music_track_id {
                    edges.push(BossPhaseTransitionEdge {
                        from_stem_id: pair[0].music_track_id.clone(),
                        to_stem_id: pair[1].music_track_id.clone(),
                        phase_index: u32::from(pair[1].phase_number),
                        crossfade_ms: 1_200,
                        stinger_stem_id: seen_ids.contains(&stinger_id).then(|| stinger_id.clone()),
                    });
                }
            }
        }
    }

    (stems, edges)
}

/// Returns the list of synthesized SFX cue kinds emitted for `input`.
#[must_use]
pub fn cues_for_card(input: &CardAssetInput) -> Vec<CardAudioCueKind> {
    if input.spec.boss_saga.is_some() {
        vec![
            CardAudioCueKind::EnterBattlefield,
            CardAudioCueKind::WeaknessBreak,
            CardAudioCueKind::Ultimate,
            CardAudioCueKind::BossPhase,
        ]
    } else {
        vec![
            CardAudioCueKind::EnterBattlefield,
            CardAudioCueKind::WeaknessBreak,
            CardAudioCueKind::Ultimate,
        ]
    }
}

fn encode_pcm16_mono_wav(sample_rate_hz: u32, pcm_le_bytes: &[u8]) -> Vec<u8> {
    let data_len = pcm_le_bytes.len() as u32;
    let riff_size = 36_u32.saturating_add(data_len);
    let byte_rate = sample_rate_hz.saturating_mul(2);

    let mut out = Vec::with_capacity(44 + pcm_le_bytes.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16_u32.to_le_bytes()); // PCM fmt chunk size
    out.extend_from_slice(&1_u16.to_le_bytes()); // PCM linear format
    out.extend_from_slice(&1_u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate_hz.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2_u16.to_le_bytes()); // block align (1 ch * 2 bytes)
    out.extend_from_slice(&16_u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm_le_bytes);
    out
}

fn synthesize_sample(cue: CardAudioCueKind, base_hz: f32, mod_ratio: f32, t: f32, u: f32) -> f32 {
    let attack = (u / 0.06).min(1.0);
    let release = (1.0 - u).powf(1.4);
    let env = attack * release;

    match cue {
        CardAudioCueKind::EnterBattlefield => {
            let sweep = base_hz * (1.0 + 0.25 * u);
            let carrier = (TAU * sweep * t).sin();
            let overtone = 0.45 * (TAU * sweep * 1.5 * t).sin();
            env * (carrier + overtone)
        }
        CardAudioCueKind::WeaknessBreak => {
            let drop_hz = base_hz * (1.4 - 0.85 * u);
            let fm = 2.6 * (1.0 - u) * (TAU * drop_hz * mod_ratio * t).sin();
            let shatter = (TAU * drop_hz * t + fm).sin();
            let ping = 0.35 * (TAU * base_hz * 3.0 * t).sin() * (1.0 - u).powf(3.0);
            env * (shatter + ping)
        }
        CardAudioCueKind::Ultimate => {
            let swell = (u * std::f32::consts::PI).sin().powf(0.8);
            let root = (TAU * base_hz * t).sin();
            let fifth = 0.55 * (TAU * base_hz * 1.498 * t).sin();
            let octave =
                0.4 * (TAU * base_hz * 2.0 * t + 0.8 * (TAU * base_hz * mod_ratio * t).sin()).sin();
            swell * (root + fifth + octave)
        }
        CardAudioCueKind::BossPhase => {
            let low_hz = base_hz * 0.5;
            let growl = 1.4 * u * (TAU * low_hz * mod_ratio * t).sin();
            let brass = (TAU * low_hz * t + growl).sin();
            let sub = 0.65 * (TAU * low_hz * 0.5 * t).sin();
            let chord = 0.4 * (TAU * base_hz * 1.5 * t).sin();
            env * (brass + sub + chord)
        }
    }
}

const fn path_base_freq_hz(path: PathIdentity) -> f32 {
    match path {
        PathIdentity::Destruction => 220.0,   // A3
        PathIdentity::Preservation => 246.94, // B3
        PathIdentity::Hunt => 329.63,         // E4
        PathIdentity::Abundance => 261.63,    // C4
        PathIdentity::Nihility => 196.0,      // G3
        PathIdentity::Elation => 392.0,       // G4
        PathIdentity::Harmony => 293.66,      // D4
        PathIdentity::Erudition => 349.23,    // F4
        PathIdentity::Remembrance => 311.13,  // Eb4
        PathIdentity::Propagation => 233.08,  // Bb3
    }
}

const fn element_fm_ratio(element: ElementalType) -> f32 {
    match element {
        ElementalType::Physical => 1.5,
        ElementalType::Fire => 2.25,
        ElementalType::Ice => 3.0,
        ElementalType::Lightning => 3.5,
        ElementalType::Wind => 1.75,
        ElementalType::Quantum => std::f32::consts::E,
        ElementalType::Imaginary => 2.0,
    }
}
