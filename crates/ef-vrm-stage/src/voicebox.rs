//! Strict loopback-only Voicebox endpoint validation and cue request builder.

use ef_stage3d_core::{BeatEntry, DistributionProfile, Stage3dAct, VocalFx};
use serde::{Deserialize, Serialize};

use crate::error::StageTheaterError;

const LOOPBACK_SCHEME: &str = "http";
const SCHEME_SEPARATOR: &str = "://";

const fn is_invisible_format_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x00AD
            | 0x061C
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2069
            | 0xFEFF
    )
}

/// Validated plain-HTTP loopback endpoint targeting `127.0.0.1`, `localhost`, or `[::1]`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VoiceboxEndpoint {
    url: String,
    host: String,
    port: Option<u16>,
}

impl VoiceboxEndpoint {
    /// Parses and validates a loopback HTTP Voicebox base URL.
    ///
    /// Only plain HTTP URLs targeting `127.0.0.1`, `localhost`, or `[::1]` with an
    /// optional TCP port (`1..=65535`) are accepted. Userinfo, remote hosts, spoofed
    /// host suffixes, and non-HTTP schemes are rejected.
    pub fn parse_loopback(url: &str) -> Result<Self, StageTheaterError> {
        let reject = || StageTheaterError::NonLoopbackVoiceboxEndpoint(url.to_owned());

        let trimmed = url.trim();
        if trimmed.is_empty()
            || trimmed != url
            || trimmed.contains('\\')
            || trimmed
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || is_invisible_format_char(c))
        {
            return Err(reject());
        }

        let after_scheme = trimmed
            .strip_prefix(LOOPBACK_SCHEME)
            .and_then(|rest| rest.strip_prefix(SCHEME_SEPARATOR))
            .ok_or_else(reject)?;

        let authority = after_scheme.split('/').next().unwrap_or_default();

        if authority.is_empty() || authority.contains('@') {
            return Err(reject());
        }

        let (host, port) = parse_loopback_authority(authority).ok_or_else(reject)?;

        Ok(Self {
            url: trimmed.to_owned(),
            host: host.to_owned(),
            port,
        })
    }

    /// Returns the validated endpoint URL string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.url
    }

    /// Returns the validated loopback host (`127.0.0.1`, `localhost`, or `[::1]`).
    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Returns the explicit TCP port, if provided.
    #[must_use]
    pub const fn port(&self) -> Option<u16> {
        self.port
    }
}

impl std::fmt::Display for VoiceboxEndpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.url)
    }
}

/// Serializable cue synthesis request emitted for a single stage beat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceboxCueRequest {
    pub audio_cue_id: String,
    pub speaker: String,
    pub voice_id: String,
    pub synthesis_text: String,
    pub instruct: Option<String>,
    pub vocal_fx: VocalFx,
    pub distribution_profile: DistributionProfile,
}

/// Builds a [`VoiceboxCueRequest`] for `beat`, enforcing fail-closed commercial licensing.
///
/// Rejects beats targeting unknown cast members and blocks `non_commercial_only` cast
/// voices whenever `act.distribution_profile` is [`DistributionProfile::Commercial`].
pub fn build_voicebox_cue_request(
    act: &Stage3dAct,
    beat: &BeatEntry,
) -> Result<VoiceboxCueRequest, StageTheaterError> {
    let member = act
        .cast
        .iter()
        .find(|entry| entry.id == beat.speaker)
        .ok_or_else(|| StageTheaterError::UnknownSpeaker(beat.speaker.clone()))?;

    if act.distribution_profile == DistributionProfile::Commercial && member.non_commercial_only {
        return Err(StageTheaterError::CommercialVoiceBlocked {
            speaker_id: member.id.clone(),
        });
    }

    let synthesis_text = beat
        .qwen_performance_text
        .as_deref()
        .filter(|text| !text.trim().is_empty())
        .or_else(|| {
            beat.omnivoice_performance_text
                .as_deref()
                .filter(|text| !text.trim().is_empty())
        })
        .unwrap_or(beat.text.as_str())
        .to_owned();

    Ok(VoiceboxCueRequest {
        audio_cue_id: beat.audio_cue_id.clone(),
        speaker: beat.speaker.clone(),
        voice_id: member.voice_id.clone(),
        synthesis_text,
        instruct: beat.qwen_instruct.clone(),
        vocal_fx: beat.vocal_fx,
        distribution_profile: act.distribution_profile,
    })
}

fn parse_loopback_authority(authority: &str) -> Option<(&str, Option<u16>)> {
    if let Some(rest) = authority.strip_prefix("[::1]") {
        let port = parse_optional_port(rest)?;
        return Some(("[::1]", port));
    }

    let (host, port_suffix) = match authority.split_once(':') {
        Some((host, port_str)) => (host, Some(port_str)),
        None => (authority, None),
    };

    if host != "127.0.0.1" && !host.eq_ignore_ascii_case("localhost") {
        return None;
    }

    let port = match port_suffix {
        Some(raw) => Some(parse_port_str(raw)?),
        None => None,
    };

    Some((host, port))
}

fn parse_optional_port(rest: &str) -> Option<Option<u16>> {
    if rest.is_empty() {
        return Some(None);
    }
    let raw = rest.strip_prefix(':')?;
    Some(Some(parse_port_str(raw)?))
}

fn parse_port_str(raw: &str) -> Option<u16> {
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let port = raw.parse::<u16>().ok()?;
    (port > 0).then_some(port)
}
