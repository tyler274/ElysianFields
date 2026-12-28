//! 24 kHz mono PCM WAV normalization command specs (zero shell interpolation),
//! voice-clone clip quality scoring, and MediaWiki transcript cleanup/pairing.

use serde::{Deserialize, Serialize};

use crate::{VoiceCatalogError, to_ascii_display};

/// Target output sample rate in Hertz for voice-cloning reference WAVs.
pub const TARGET_SAMPLE_RATE_HZ: u32 = 24_000;

/// Target channel count (mono).
pub const TARGET_CHANNELS: u8 = 1;

/// Target PCM codec identifier.
pub const TARGET_CODEC: &str = "pcm_s16le";

/// Target integrated loudness in LUFS (EBU R128 / `loudnorm`).
pub const TARGET_LOUDNESS_LUFS: f32 = -16.0;

/// Target true peak ceiling in dBTP.
pub const TARGET_TRUE_PEAK_DBTP: f32 = -1.5;

/// Target loudness range in LU.
pub const TARGET_LRA_LU: f32 = 11.0;

/// Default high-pass filter cutoff in Hertz.
pub const DEFAULT_HIGHPASS_HZ: u32 = 80;

/// Minimum acceptable clip duration in seconds.
pub const MIN_CLIP_DURATION_SECS: f32 = 3.0;

/// Maximum acceptable un-trimmed clip duration in seconds.
pub const MAX_CLIP_DURATION_SECS: f32 = 15.0;

/// Maximum trimmable clip duration in seconds before rejection.
pub const MAX_TRIMMABLE_DURATION_SECS: f32 = 45.0;

/// Default minimum SNR threshold in decibels.
pub const DEFAULT_MIN_SNR_DB: f32 = 18.0;

/// Default maximum silence ratio for direct acceptance (`0.0..=1.0`).
pub const DEFAULT_MAX_SILENCE_RATIO: f32 = 0.45;

/// Maximum silence ratio eligible for trimming before rejection (`0.0..=1.0`).
pub const MAX_TRIMMABLE_SILENCE_RATIO: f32 = 0.70;

/// Default maximum fraction of clipped PCM samples (`0.0..=1.0`).
pub const DEFAULT_MAX_CLIPPED_RATIO: f32 = 0.005;

/// Deterministic audio normalization target for cloning reference clips.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NormalizationSpec {
    /// Output sample rate in Hertz.
    pub sample_rate_hz: u32,
    /// Output channel count.
    pub channels: u8,
    /// Output ffmpeg audio codec name.
    pub codec: String,
    /// Target integrated loudness in LUFS.
    pub target_lufs: f32,
    /// Target true peak in dBTP.
    pub true_peak_dbtp: f32,
    /// Target loudness range in LU.
    pub lra_lu: f32,
    /// High-pass cutoff frequency in Hertz (`0` disables high-pass filter).
    pub highpass_hz: u32,
}

impl Default for NormalizationSpec {
    fn default() -> Self {
        Self {
            sample_rate_hz: TARGET_SAMPLE_RATE_HZ,
            channels: TARGET_CHANNELS,
            codec: TARGET_CODEC.to_owned(),
            target_lufs: TARGET_LOUDNESS_LUFS,
            true_peak_dbtp: TARGET_TRUE_PEAK_DBTP,
            lra_lu: TARGET_LRA_LU,
            highpass_hz: DEFAULT_HIGHPASS_HZ,
        }
    }
}

impl NormalizationSpec {
    /// Validates normalization parameters before generating an ffmpeg command.
    pub fn validate(&self) -> Result<(), VoiceCatalogError> {
        if self.sample_rate_hz == 0 {
            return Err(VoiceCatalogError::InvalidNormalizationSpec(
                "sample_rate_hz must be > 0".to_owned(),
            ));
        }
        if self.channels == 0 {
            return Err(VoiceCatalogError::InvalidNormalizationSpec(
                "channels must be > 0".to_owned(),
            ));
        }
        if self.codec.trim().is_empty()
            || !self
                .codec
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err(VoiceCatalogError::InvalidNormalizationSpec(
                "codec must contain only ASCII alphanumeric, '_', or '-' characters".to_owned(),
            ));
        }
        if !self.target_lufs.is_finite()
            || !(-70.0..=-5.0).contains(&self.target_lufs)
            || !self.true_peak_dbtp.is_finite()
            || !(-9.0..=0.0).contains(&self.true_peak_dbtp)
            || !self.lra_lu.is_finite()
            || !(1.0..=20.0).contains(&self.lra_lu)
        {
            return Err(VoiceCatalogError::InvalidNormalizationSpec(
                "loudnorm parameters out of supported range".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Safe argv-based ffmpeg command specification with zero shell interpolation.
///
/// Execute directly via `std::process::Command::new(&spec.program).args(&spec.args)`;
/// never pass `args` through `sh -c`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfmpegCommandSpec {
    /// Executable program name (`"ffmpeg"`).
    pub program: String,
    /// Ordered argument vector passed verbatim to the OS exec API.
    pub args: Vec<String>,
    /// Validated input media path.
    pub input_path: String,
    /// Validated output WAV path.
    pub output_path: String,
    /// Pure-ASCII human summary of the target format.
    pub spec_summary: String,
}

fn is_forbidden_path_format_char(ch: char) -> bool {
    ef_core::spoiler_norm::is_invisible_format_char(ch)
}

fn validate_media_path(path: &str) -> Result<String, VoiceCatalogError> {
    if path.is_empty() || path.trim().is_empty() {
        return Err(VoiceCatalogError::InvalidMediaPath {
            path: path.to_owned(),
            reason: "path must not be empty".to_owned(),
        });
    }
    if path
        .chars()
        .any(|c| c.is_control() || is_forbidden_path_format_char(c))
    {
        return Err(VoiceCatalogError::InvalidMediaPath {
            path: to_ascii_display(path),
            reason: "path must not contain control or invisible/bidi characters".to_owned(),
        });
    }
    if path.starts_with('-') {
        return Err(VoiceCatalogError::InvalidMediaPath {
            path: to_ascii_display(path),
            reason: "path must not start with '-' (option injection guard)".to_owned(),
        });
    }
    if path.split(['/', '\\']).any(|seg| seg == "..") {
        return Err(VoiceCatalogError::InvalidMediaPath {
            path: to_ascii_display(path),
            reason: "path must not contain parent-directory traversal '..'".to_owned(),
        });
    }
    Ok(path.to_owned())
}

/// Generates a deterministic, shell-injection-safe `ffmpeg` argv spec targeting
/// 24 kHz mono `pcm_s16le` WAV with loudness normalization.
pub fn build_ffmpeg_command(
    input_path: &str,
    output_path: &str,
    spec: &NormalizationSpec,
) -> Result<FfmpegCommandSpec, VoiceCatalogError> {
    spec.validate()?;
    let input = validate_media_path(input_path)?;
    let output = validate_media_path(output_path)?;

    let loudnorm = format!(
        "loudnorm=I={:.1}:TP={:.1}:LRA={:.1}",
        spec.target_lufs, spec.true_peak_dbtp, spec.lra_lu
    );
    let filter_chain = if spec.highpass_hz > 0 {
        format!("highpass=f={},{}", spec.highpass_hz, loudnorm)
    } else {
        loudnorm
    };

    let args = vec![
        "-hide_banner".to_owned(),
        "-nostdin".to_owned(),
        "-y".to_owned(),
        "-i".to_owned(),
        input.clone(),
        "-vn".to_owned(),
        "-ac".to_owned(),
        spec.channels.to_string(),
        "-ar".to_owned(),
        spec.sample_rate_hz.to_string(),
        "-af".to_owned(),
        filter_chain,
        "-c:a".to_owned(),
        spec.codec.clone(),
        output.clone(),
    ];

    let spec_summary = format!(
        "{} Hz, {} ch, {}, {:.1} LUFS / {:.1} dBTP",
        spec.sample_rate_hz, spec.channels, spec.codec, spec.target_lufs, spec.true_peak_dbtp
    );

    Ok(FfmpegCommandSpec {
        program: "ffmpeg".to_owned(),
        args,
        input_path: input,
        output_path: output,
        spec_summary,
    })
}

fn quote_posix_arg(arg: &str) -> String {
    if !arg.is_empty()
        && arg.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/' | b':' | b'=' | b',')
        })
    {
        return arg.to_owned();
    }
    let mut quoted = String::with_capacity(arg.len() + 2);
    quoted.push('\'');
    for ch in arg.chars() {
        if ch == '\'' {
            quoted.push_str("'\\''");
        } else {
            quoted.push(ch);
        }
    }
    quoted.push('\'');
    quoted
}

/// Renders a strictly single-quoted POSIX preview string for display only.
#[must_use]
pub fn render_shell_preview(cmd: &FfmpegCommandSpec) -> String {
    let mut parts = Vec::with_capacity(cmd.args.len() + 1);
    parts.push(quote_posix_arg(&cmd.program));
    for arg in &cmd.args {
        parts.push(quote_posix_arg(arg));
    }
    parts.join(" ")
}

/// Formats an [`FfmpegCommandSpec`] as deterministic pure-ASCII text.
#[must_use]
pub fn format_ffmpeg_command_text(cmd: &FfmpegCommandSpec) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Target: {}\n",
        to_ascii_display(&cmd.spec_summary)
    ));
    out.push_str(&format!("Program: {}\n", to_ascii_display(&cmd.program)));
    out.push_str("Args:\n");
    for arg in &cmd.args {
        out.push_str(&format!("  - {}\n", to_ascii_display(arg)));
    }
    out.push_str(&format!(
        "Preview: {}\n",
        to_ascii_display(&render_shell_preview(cmd))
    ));
    out
}

/// Measured acoustic metrics for a candidate voice-cloning clip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClipMetrics {
    /// Total clip duration in seconds.
    pub duration_secs: f32,
    /// Estimated signal-to-noise ratio in decibels.
    pub snr_db: f32,
    /// Fraction of frames detected as silence (`0.0..=1.0`).
    pub silence_ratio: f32,
    /// Fraction of samples hitting digital full-scale clipping (`0.0..=1.0`).
    pub clipped_sample_ratio: f32,
    /// Peak sample level in dBFS.
    pub peak_dbfs: f32,
}

/// Configurable thresholds controlling clip acceptance, trimming, and rejection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QualityThresholds {
    /// Minimum duration for acceptance (seconds).
    pub min_duration_secs: f32,
    /// Maximum duration for direct acceptance without trimming (seconds).
    pub max_duration_secs: f32,
    /// Maximum duration eligible for trimming before rejection (seconds).
    pub max_trimmable_duration_secs: f32,
    /// Minimum acceptable SNR (dB).
    pub min_snr_db: f32,
    /// Maximum silence ratio for direct acceptance (`0.0..=1.0`).
    pub max_silence_ratio: f32,
    /// Maximum silence ratio eligible for trimming (`0.0..=1.0`).
    pub max_trimmable_silence_ratio: f32,
    /// Maximum fraction of clipped samples (`0.0..=1.0`).
    pub max_clipped_ratio: f32,
}

impl Default for QualityThresholds {
    fn default() -> Self {
        Self {
            min_duration_secs: MIN_CLIP_DURATION_SECS,
            max_duration_secs: MAX_CLIP_DURATION_SECS,
            max_trimmable_duration_secs: MAX_TRIMMABLE_DURATION_SECS,
            min_snr_db: DEFAULT_MIN_SNR_DB,
            max_silence_ratio: DEFAULT_MAX_SILENCE_RATIO,
            max_trimmable_silence_ratio: MAX_TRIMMABLE_SILENCE_RATIO,
            max_clipped_ratio: DEFAULT_MAX_CLIPPED_RATIO,
        }
    }
}

/// Classification emitted by the clip quality scorer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloneClipQuality {
    /// Clean voice clip ready for reference cloning.
    Accept,
    /// Good voice quality, but excess length or leading/trailing silence needs trimming.
    Trim,
    /// Unusable due to duration, noise floor, excessive silence, or clipping.
    Reject,
}

/// Deterministic quality assessment for a single clip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualityAssessment {
    /// Final disposition (`Accept`, `Trim`, or `Reject`).
    pub decision: CloneClipQuality,
    /// Deterministic heuristic score from `0` to `100`.
    pub score: u8,
    /// Pure-ASCII diagnostic reasons justifying the decision.
    pub reasons: Vec<String>,
}

/// Scores a candidate clip against `thresholds`.
#[must_use]
pub fn score_clip(metrics: &ClipMetrics, thresholds: &QualityThresholds) -> QualityAssessment {
    let mut reject_reasons = Vec::new();
    let mut trim_reasons = Vec::new();

    if !metrics.duration_secs.is_finite()
        || !metrics.snr_db.is_finite()
        || !metrics.silence_ratio.is_finite()
        || !metrics.clipped_sample_ratio.is_finite()
        || !metrics.peak_dbfs.is_finite()
    {
        return QualityAssessment {
            decision: CloneClipQuality::Reject,
            score: 0,
            reasons: vec!["non-finite clip metric detected".to_owned()],
        };
    }

    if metrics.duration_secs < 0.0 || metrics.duration_secs < thresholds.min_duration_secs {
        reject_reasons.push(format!(
            "duration {:.2}s below minimum {:.2}s",
            metrics.duration_secs, thresholds.min_duration_secs
        ));
    } else if metrics.duration_secs > thresholds.max_trimmable_duration_secs {
        reject_reasons.push(format!(
            "duration {:.2}s exceeds max trimmable {:.2}s",
            metrics.duration_secs, thresholds.max_trimmable_duration_secs
        ));
    } else if metrics.duration_secs > thresholds.max_duration_secs {
        trim_reasons.push(format!(
            "duration {:.2}s exceeds ideal window {:.2}s; trim required",
            metrics.duration_secs, thresholds.max_duration_secs
        ));
    }

    if metrics.snr_db < thresholds.min_snr_db {
        reject_reasons.push(format!(
            "snr {:.1} dB below threshold {:.1} dB",
            metrics.snr_db, thresholds.min_snr_db
        ));
    }

    if !(0.0..=1.0).contains(&metrics.silence_ratio) {
        reject_reasons.push(format!(
            "silence_ratio {:.3} outside valid 0.0..=1.0 range",
            metrics.silence_ratio
        ));
    } else if metrics.silence_ratio > thresholds.max_trimmable_silence_ratio {
        reject_reasons.push(format!(
            "silence_ratio {:.3} exceeds max trimmable {:.3}",
            metrics.silence_ratio, thresholds.max_trimmable_silence_ratio
        ));
    } else if metrics.silence_ratio > thresholds.max_silence_ratio {
        trim_reasons.push(format!(
            "silence_ratio {:.3} exceeds {:.3}; silence trim required",
            metrics.silence_ratio, thresholds.max_silence_ratio
        ));
    }

    if metrics.clipped_sample_ratio < 0.0
        || metrics.clipped_sample_ratio > thresholds.max_clipped_ratio
    {
        reject_reasons.push(format!(
            "clipped_sample_ratio {:.4} exceeds limit {:.4}",
            metrics.clipped_sample_ratio, thresholds.max_clipped_ratio
        ));
    }

    if !reject_reasons.is_empty() {
        return QualityAssessment {
            decision: CloneClipQuality::Reject,
            score: 0,
            reasons: reject_reasons,
        };
    }

    let snr_bonus = ((metrics.snr_db - thresholds.min_snr_db).clamp(0.0, 20.0) / 20.0) * 40.0;
    let silence_score = (1.0 - metrics.silence_ratio.clamp(0.0, 1.0)) * 30.0;
    let clip_penalty = (metrics.clipped_sample_ratio / thresholds.max_clipped_ratio.max(0.0001))
        .clamp(0.0, 1.0)
        * 15.0;
    let duration_score = if metrics.duration_secs >= thresholds.min_duration_secs
        && metrics.duration_secs <= thresholds.max_duration_secs
    {
        30.0
    } else {
        15.0
    };
    let raw_score = (snr_bonus + silence_score + duration_score - clip_penalty).clamp(0.0, 100.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let score = raw_score.round() as u8;

    if !trim_reasons.is_empty() {
        return QualityAssessment {
            decision: CloneClipQuality::Trim,
            score: score.min(79),
            reasons: trim_reasons,
        };
    }

    QualityAssessment {
        decision: CloneClipQuality::Accept,
        score,
        reasons: vec!["meets duration, SNR, silence, and clipping targets".to_owned()],
    }
}

/// Paired clip identifier and cleaned transcript text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptPair {
    /// Clip identifier matching the audio record.
    pub clip_id: String,
    /// Original uncleaned wiki transcript text.
    pub raw_transcript: String,
    /// Cleaned plain-text transcript suitable for ASR/TTS alignment.
    pub clean_transcript: String,
    /// Whitespace-separated word count of `clean_transcript`.
    pub word_count: usize,
    /// Unicode scalar count of `clean_transcript`.
    pub char_count: usize,
}

fn strip_nested_delimiters(input: &str, open: &str, close: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    let mut depth: usize = 0;

    while !rest.is_empty() {
        if rest.starts_with(open) {
            depth = depth.saturating_add(1);
            rest = &rest[open.len()..];
            continue;
        }
        if depth > 0 && rest.starts_with(close) {
            depth -= 1;
            rest = &rest[close.len()..];
            continue;
        }
        if let Some(ch) = rest.chars().next() {
            if depth == 0 {
                out.push(ch);
            }
            rest = &rest[ch.len_utf8()..];
        } else {
            break;
        }
    }
    out
}

fn unwrap_wiki_links(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("[[") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        if let Some(end) = after_open.find("]]") {
            let inner = &after_open[..end];
            let display = inner.rsplit_once('|').map_or(inner, |(_, label)| label);
            out.push_str(display);
            rest = &after_open[end + 2..];
        } else {
            out.push_str(&rest[start..]);
            rest = "";
        }
    }
    out.push_str(rest);
    out
}

fn strip_ref_elements(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("<ref") {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        if let Some(self_close) = tail.find("/>") {
            let next_gt = tail.find('>').unwrap_or(self_close + 1);
            if self_close < next_gt {
                rest = &tail[self_close + 2..];
                continue;
            }
        }
        if let Some(end) = tail.find("</ref>") {
            rest = &tail[end + 6..];
        } else if let Some(gt) = tail.find('>') {
            rest = &tail[gt + 1..];
        } else {
            rest = "";
        }
    }
    out.push_str(rest);
    out
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn decode_common_entities(input: &str) -> String {
    input
        .replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Cleans MediaWiki transcript markup, HTML comments/tags, templates, stage
/// direction brackets (`[...]`), bold/italic quotes, and extraneous whitespace.
#[must_use]
pub fn clean_wiki_transcript(raw: &str) -> String {
    let no_comments = strip_nested_delimiters(raw, "<!--", "-->");
    let no_templates = strip_nested_delimiters(&no_comments, "{{", "}}");
    let unwrapped_links = unwrap_wiki_links(&no_templates);
    let no_stage_brackets = strip_nested_delimiters(&unwrapped_links, "[", "]");
    let no_refs = strip_ref_elements(&no_stage_brackets);
    let no_tags = strip_html_tags(&no_refs);
    let decoded = decode_common_entities(&no_tags);
    let no_wiki_quotes = decoded.replace("'''", "").replace("''", "");

    no_wiki_quotes
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Pairs a clip identifier with its cleaned transcript text.
pub fn pair_transcript(
    clip_id: &str,
    raw_transcript: &str,
) -> Result<TranscriptPair, VoiceCatalogError> {
    let trimmed_id = clip_id.trim();
    if trimmed_id.is_empty() {
        return Err(VoiceCatalogError::InvalidTranscript(
            "clip_id must not be empty".to_owned(),
        ));
    }
    let clean_transcript = clean_wiki_transcript(raw_transcript);
    if clean_transcript.is_empty() {
        return Err(VoiceCatalogError::InvalidTranscript(format!(
            "clip '{trimmed_id}' produced an empty transcript after cleanup"
        )));
    }
    let word_count = clean_transcript.split_whitespace().count();
    let char_count = clean_transcript.chars().count();
    Ok(TranscriptPair {
        clip_id: trimmed_id.to_owned(),
        raw_transcript: raw_transcript.to_owned(),
        clean_transcript,
        word_count,
        char_count,
    })
}
