//! Dual-profile (`NonCommercial` vs `Commercial`) voice-cloning catalog,
//! pure-Rust FIPS 180-4 SHA-256 content deduplication, fail-closed licensing
//! gate, and franchise hydration coverage auditing.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::normalizer::{ClipMetrics, CloneClipQuality};
use crate::sources::WikiFranchise;
use crate::{VoiceCatalogError, to_ascii_display};

/// Locked canonical narrator fallback UUID for commercial distribution builds.
pub const COMMERCIAL_FALLBACK_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Canonical UTF-8 display name of the narrator fallback (escaped as pure ASCII
/// in source code to keep every crate file strictly ASCII).
pub const COMMERCIAL_FALLBACK_NARRATOR_NAME: &str = "Aha \u{00b7} Calibre narrator";

/// Pure-ASCII display label for text reports and docs.
pub const COMMERCIAL_FALLBACK_NARRATOR_ASCII_NAME: &str = "Aha - Calibre narrator";

/// Target distribution profile controlling voice licensing enforcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistributionProfile {
    /// Non-commercial fan/research builds where flagged wiki-cloned voices are permitted.
    NonCommercial,
    /// Commercial builds that fail closed on wiki-cloned or non-commercial voices.
    Commercial,
}

impl fmt::Display for DistributionProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonCommercial => f.write_str("non-commercial"),
            Self::Commercial => f.write_str("commercial"),
        }
    }
}

/// Origin classification of a cast entry's voice profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceSourceKind {
    /// Voice cloned from third-party wiki `.ogg`/audio reference clips.
    WikiCloned,
    /// Commercially safe synthesized voice driven by an OmniVoice `design_prompt`.
    DesignedFallback,
    /// Commercially cleared preset voice profile.
    LicensedPreset,
}

/// Individual voice reference clip entry within a cast member record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceClipRecord {
    /// Unique clip identifier within the speaker.
    pub clip_id: String,
    /// Canonical wiki source URL (never fetched automatically).
    pub source_url: String,
    /// Optional local normalized WAV path (never committed to git).
    pub local_path: Option<String>,
    /// Optional lowercase 64-char SHA-256 hex digest of the clip content.
    pub sha256_hex: Option<String>,
    /// Cleaned transcript paired with the clip.
    pub transcript: String,
    /// Quality scorer disposition.
    pub quality: CloneClipQuality,
    /// Optional measured acoustic metrics.
    pub metrics: Option<ClipMetrics>,
    /// Whether the clip audio has been hydrated locally.
    pub hydrated: bool,
}

/// Dual-profile cast entry linking wiki reference clips with commercial fallback metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceCastEntry {
    /// Canonical speaker identifier (e.g., `"stelle"`, `"narrator"`).
    pub speaker_id: String,
    /// Display name for the speaker.
    pub display_name: String,
    /// Source wiki franchise.
    pub franchise: WikiFranchise,
    /// Voice origin classification.
    pub source_kind: VoiceSourceKind,
    /// Mandatory `true` for all `WikiCloned` voices.
    pub non_commercial_only: bool,
    /// Optional active voice profile UUID (e.g., cloned or licensed preset ID).
    pub voice_id: Option<String>,
    /// Mandatory OmniVoice `design_prompt` describing target vocal characteristics.
    pub design_prompt: String,
    /// Mandatory locked commercial narrator fallback UUID.
    pub commercial_fallback_uuid: String,
    /// Candidate or hydrated reference clips.
    pub clips: Vec<VoiceClipRecord>,
}

/// Top-level JSON manifest describing a multi-wiki voice catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceCatalogManifest {
    /// Manifest schema version (currently `1`).
    pub schema_version: u32,
    /// Cast entries indexed in the catalog.
    pub entries: Vec<VoiceCastEntry>,
}

/// Resolved voice binding after applying distribution-profile licensing checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedVoiceBinding {
    /// Speaker identifier.
    pub speaker_id: String,
    /// Active profile evaluated.
    pub profile: DistributionProfile,
    /// Resolved voice UUID.
    pub resolved_voice_id: String,
    /// `true` when the locked commercial narrator fallback substituted for a cloned voice.
    pub fallback_applied: bool,
    /// Active OmniVoice design prompt.
    pub design_prompt: String,
}

/// Group of clips sharing an identical SHA-256 content digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuplicateDigest {
    /// Lowercase 64-character SHA-256 hex digest.
    pub sha256_hex: String,
    /// Sorted identifiers referencing the identical digest.
    pub occurrences: Vec<String>,
}

/// Per-franchise hydration coverage summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FranchiseHydrationStats {
    /// Wiki franchise.
    pub franchise: WikiFranchise,
    /// Total speakers belonging to this franchise.
    pub speakers: usize,
    /// Speakers with at least one hydrated clip.
    pub hydrated_speakers: usize,
    /// Total clip records.
    pub total_clips: usize,
    /// Hydrated clip records.
    pub hydrated_clips: usize,
    /// Clips accepted by the quality scorer.
    pub accepted_clips: usize,
    /// Ratio of hydrated speakers to total speakers (`0.0..=1.0`).
    pub coverage_ratio: f32,
}

/// Severity level for catalog audit findings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditSeverity {
    /// Blocking failure causing `audit_catalog` to report `ok: false`.
    Error,
    /// Non-blocking hygiene warning.
    Warning,
}

/// Structured audit diagnostic entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditFinding {
    /// Diagnostic severity.
    pub severity: AuditSeverity,
    /// Stable machine-readable finding code.
    pub code: String,
    /// Optional speaker identifier associated with this finding.
    pub speaker_id: Option<String>,
    /// Pure-ASCII explanatory message.
    pub message: String,
}

/// Complete audit report emitted by [`audit_catalog`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogAuditReport {
    /// Active distribution profile evaluated.
    pub profile: DistributionProfile,
    /// `true` when zero `AuditSeverity::Error` findings were emitted.
    pub ok: bool,
    /// Total speakers inspected.
    pub total_speakers: usize,
    /// Number of `WikiCloned` or `non_commercial_only` speakers.
    pub cloned_speakers: usize,
    /// Speakers missing or mismatching the locked commercial fallback UUID.
    pub missing_commercial_fallback_speakers: Vec<String>,
    /// Speakers missing a non-empty `design_prompt`.
    pub missing_design_prompt_speakers: Vec<String>,
    /// `WikiCloned` speakers that failed to set `non_commercial_only = true`.
    pub unflagged_cloned_speakers: Vec<String>,
    /// Speakers blocked under `DistributionProfile::Commercial`.
    pub blocked_for_commercial_speakers: Vec<String>,
    /// Speakers with zero hydrated clips.
    pub unhydrated_speakers: Vec<String>,
    /// Duplicate SHA-256 digests detected across clips.
    pub duplicate_digests: Vec<DuplicateDigest>,
    /// Coverage breakdown across all four wiki franchises.
    pub franchise_coverage: Vec<FranchiseHydrationStats>,
    /// Ordered audit diagnostics.
    pub findings: Vec<AuditFinding>,
}

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// Computes a pure-Rust FIPS 180-4 SHA-256 digest of `data`.
#[must_use]
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 9 + (64 - (data.len() + 9) % 64) % 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (dst, bytes) in w.iter_mut().take(16).zip(chunk.as_chunks::<4>().0) {
            *dst = u32::from_be_bytes(*bytes);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut digest = [0u8; 32];
    for (i, word) in h.into_iter().enumerate() {
        let bytes = word.to_be_bytes();
        let offset = i * 4;
        digest[offset..offset + 4].copy_from_slice(&bytes);
    }
    digest
}

/// Computes a lowercase 64-character SHA-256 hex digest of `data`.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    let bytes = sha256_bytes(data);
    let mut out = String::with_capacity(64);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Returns `true` when `digest` is an exact 64-character ASCII hex SHA-256 digest.
#[must_use]
pub fn is_valid_sha256_hex(digest: &str) -> bool {
    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Deduplicates raw byte payloads by FIPS 180-4 SHA-256 digest.
///
/// Returns `(unique_entries, duplicate_groups)` preserving first-seen order
/// for unique items and deterministic digest ordering for duplicate groups.
#[must_use]
pub fn deduplicate_byte_payloads<'a>(
    items: &[(&'a str, &'a [u8])],
) -> (Vec<(&'a str, String)>, Vec<DuplicateDigest>) {
    let mut unique = Vec::new();
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for &(id, payload) in items {
        let digest = sha256_hex(payload);
        let entry = groups.entry(digest.clone()).or_default();
        if entry.is_empty() {
            unique.push((id, digest));
        }
        entry.push(id.to_owned());
    }

    let duplicates = groups
        .into_iter()
        .filter_map(|(sha256_hex, mut occurrences)| {
            if occurrences.len() > 1 {
                occurrences.sort();
                Some(DuplicateDigest {
                    sha256_hex,
                    occurrences,
                })
            } else {
                None
            }
        })
        .collect();

    (unique, duplicates)
}

/// Finds duplicate SHA-256 digests recorded across all cast entries' clips.
#[must_use]
pub fn deduplicate_clips_by_sha256(entries: &[VoiceCastEntry]) -> Vec<DuplicateDigest> {
    let mut by_digest: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for entry in entries {
        for clip in &entry.clips {
            if let Some(raw_digest) = &clip.sha256_hex {
                let normalized = raw_digest.trim().to_ascii_lowercase();
                if is_valid_sha256_hex(&normalized) {
                    by_digest
                        .entry(normalized)
                        .or_default()
                        .push(format!("{}:{}", entry.speaker_id, clip.clip_id));
                }
            }
        }
    }

    by_digest
        .into_iter()
        .filter_map(|(sha256_hex, mut occurrences)| {
            if occurrences.len() > 1 {
                occurrences.sort();
                Some(DuplicateDigest {
                    sha256_hex,
                    occurrences,
                })
            } else {
                None
            }
        })
        .collect()
}

fn validate_entry_invariants(entry: &VoiceCastEntry) -> Result<(), VoiceCatalogError> {
    if entry.source_kind == VoiceSourceKind::WikiCloned && !entry.non_commercial_only {
        return Err(VoiceCatalogError::ClonedVoiceMissingFlag {
            speaker_id: entry.speaker_id.clone(),
        });
    }
    if entry.design_prompt.trim().is_empty() {
        return Err(VoiceCatalogError::MissingDesignPrompt {
            speaker_id: entry.speaker_id.clone(),
        });
    }
    if entry.commercial_fallback_uuid != COMMERCIAL_FALLBACK_NARRATOR_UUID {
        return Err(VoiceCatalogError::InvalidCommercialFallback {
            speaker_id: entry.speaker_id.clone(),
            expected: COMMERCIAL_FALLBACK_NARRATOR_UUID,
            actual: entry.commercial_fallback_uuid.clone(),
        });
    }
    Ok(())
}

/// Strictly resolves a cast entry for `profile`, failing closed when a cloned
/// or non-commercial voice is requested under [`DistributionProfile::Commercial`].
pub fn resolve_voice_for_profile(
    entry: &VoiceCastEntry,
    profile: DistributionProfile,
) -> Result<ResolvedVoiceBinding, VoiceCatalogError> {
    validate_entry_invariants(entry)?;

    let is_restricted =
        entry.source_kind == VoiceSourceKind::WikiCloned || entry.non_commercial_only;

    match profile {
        DistributionProfile::Commercial if is_restricted => {
            Err(VoiceCatalogError::CommercialClonedVoiceBlocked {
                speaker_id: entry.speaker_id.clone(),
                fallback_uuid: COMMERCIAL_FALLBACK_NARRATOR_UUID,
            })
        }
        DistributionProfile::Commercial => Ok(ResolvedVoiceBinding {
            speaker_id: entry.speaker_id.clone(),
            profile,
            resolved_voice_id: entry
                .voice_id
                .clone()
                .unwrap_or_else(|| entry.commercial_fallback_uuid.clone()),
            fallback_applied: false,
            design_prompt: entry.design_prompt.clone(),
        }),
        DistributionProfile::NonCommercial => Ok(ResolvedVoiceBinding {
            speaker_id: entry.speaker_id.clone(),
            profile,
            resolved_voice_id: entry
                .voice_id
                .clone()
                .unwrap_or_else(|| entry.commercial_fallback_uuid.clone()),
            fallback_applied: false,
            design_prompt: entry.design_prompt.clone(),
        }),
    }
}

/// Resolves a cast entry for `profile`, substituting the locked canonical
/// commercial narrator fallback UUID (`00613a3b-6460-4b4c-81df-13b06418310e`)
/// and OmniVoice `design_prompt` whenever a cloned voice is blocked under
/// [`DistributionProfile::Commercial`].
pub fn resolve_voice_with_commercial_fallback(
    entry: &VoiceCastEntry,
    profile: DistributionProfile,
) -> Result<ResolvedVoiceBinding, VoiceCatalogError> {
    match resolve_voice_for_profile(entry, profile) {
        Ok(binding) => Ok(binding),
        Err(VoiceCatalogError::CommercialClonedVoiceBlocked { .. }) => Ok(ResolvedVoiceBinding {
            speaker_id: entry.speaker_id.clone(),
            profile,
            resolved_voice_id: COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned(),
            fallback_applied: true,
            design_prompt: entry.design_prompt.clone(),
        }),
        Err(other) => Err(other),
    }
}

/// Audits a [`VoiceCatalogManifest`] against dual-profile licensing invariants,
/// SHA-256 deduplication, unhydrated speakers, and per-franchise coverage.
#[must_use]
pub fn audit_catalog(
    manifest: &VoiceCatalogManifest,
    profile: DistributionProfile,
) -> CatalogAuditReport {
    let mut findings = Vec::new();
    let mut missing_commercial_fallback_speakers = Vec::new();
    let mut missing_design_prompt_speakers = Vec::new();
    let mut unflagged_cloned_speakers = Vec::new();
    let mut blocked_for_commercial_speakers = Vec::new();
    let mut unhydrated_speakers = Vec::new();
    let mut cloned_speakers = 0usize;

    let mut per_franchise: BTreeMap<WikiFranchise, (usize, usize, usize, usize, usize)> =
        BTreeMap::new();
    for franchise in WikiFranchise::ALL {
        per_franchise.insert(franchise, (0, 0, 0, 0, 0));
    }

    for entry in &manifest.entries {
        let is_restricted =
            entry.source_kind == VoiceSourceKind::WikiCloned || entry.non_commercial_only;
        if is_restricted {
            cloned_speakers += 1;
        }

        if entry.source_kind == VoiceSourceKind::WikiCloned && !entry.non_commercial_only {
            unflagged_cloned_speakers.push(entry.speaker_id.clone());
            findings.push(AuditFinding {
                severity: AuditSeverity::Error,
                code: "cloned_missing_non_commercial_flag".to_owned(),
                speaker_id: Some(entry.speaker_id.clone()),
                message: format!(
                    "wiki-cloned speaker '{}' must set non_commercial_only=true",
                    to_ascii_display(&entry.speaker_id)
                ),
            });
        }

        if entry.design_prompt.trim().is_empty() {
            missing_design_prompt_speakers.push(entry.speaker_id.clone());
            findings.push(AuditFinding {
                severity: AuditSeverity::Error,
                code: "missing_design_prompt".to_owned(),
                speaker_id: Some(entry.speaker_id.clone()),
                message: format!(
                    "speaker '{}' is missing a non-empty design_prompt",
                    to_ascii_display(&entry.speaker_id)
                ),
            });
        }

        if entry.commercial_fallback_uuid != COMMERCIAL_FALLBACK_NARRATOR_UUID {
            missing_commercial_fallback_speakers.push(entry.speaker_id.clone());
            findings.push(AuditFinding {
                severity: AuditSeverity::Error,
                code: "invalid_commercial_fallback_uuid".to_owned(),
                speaker_id: Some(entry.speaker_id.clone()),
                message: format!(
                    "speaker '{}' commercial_fallback_uuid '{}' does not match locked UUID {}",
                    to_ascii_display(&entry.speaker_id),
                    to_ascii_display(&entry.commercial_fallback_uuid),
                    COMMERCIAL_FALLBACK_NARRATOR_UUID
                ),
            });
        }

        if profile == DistributionProfile::Commercial && is_restricted {
            blocked_for_commercial_speakers.push(entry.speaker_id.clone());
            findings.push(AuditFinding {
                severity: AuditSeverity::Error,
                code: "commercial_cloned_voice_blocked".to_owned(),
                speaker_id: Some(entry.speaker_id.clone()),
                message: format!(
                    "speaker '{}' blocked under commercial profile; must use {} ({})",
                    to_ascii_display(&entry.speaker_id),
                    COMMERCIAL_FALLBACK_NARRATOR_ASCII_NAME,
                    COMMERCIAL_FALLBACK_NARRATOR_UUID
                ),
            });
        }

        let mut speaker_hydrated = false;
        let mut hydrated_clips = 0usize;
        let mut accepted_clips = 0usize;
        for clip in &entry.clips {
            if clip.hydrated {
                speaker_hydrated = true;
                hydrated_clips += 1;
            }
            if clip.quality == CloneClipQuality::Accept {
                accepted_clips += 1;
            }
            if let Some(digest) = &clip.sha256_hex
                && !is_valid_sha256_hex(digest.trim())
            {
                findings.push(AuditFinding {
                    severity: AuditSeverity::Error,
                    code: "invalid_sha256_digest".to_owned(),
                    speaker_id: Some(entry.speaker_id.clone()),
                    message: format!(
                        "clip '{}:{}' has malformed sha256_hex '{}'",
                        to_ascii_display(&entry.speaker_id),
                        to_ascii_display(&clip.clip_id),
                        to_ascii_display(digest)
                    ),
                });
            }
        }

        if !speaker_hydrated {
            unhydrated_speakers.push(entry.speaker_id.clone());
            findings.push(AuditFinding {
                severity: AuditSeverity::Warning,
                code: "unhydrated_speaker".to_owned(),
                speaker_id: Some(entry.speaker_id.clone()),
                message: format!(
                    "speaker '{}' has zero hydrated reference clips",
                    to_ascii_display(&entry.speaker_id)
                ),
            });
        }

        if let Some(stats) = per_franchise.get_mut(&entry.franchise) {
            stats.0 += 1;
            if speaker_hydrated {
                stats.1 += 1;
            }
            stats.2 += entry.clips.len();
            stats.3 += hydrated_clips;
            stats.4 += accepted_clips;
        }
    }

    let duplicate_digests = deduplicate_clips_by_sha256(&manifest.entries);
    for dup in &duplicate_digests {
        findings.push(AuditFinding {
            severity: AuditSeverity::Warning,
            code: "duplicate_sha256_digest".to_owned(),
            speaker_id: None,
            message: format!(
                "duplicate sha256 {} shared by {}",
                dup.sha256_hex,
                dup.occurrences.join(", ")
            ),
        });
    }

    let franchise_coverage = per_franchise
        .into_iter()
        .map(
            |(
                franchise,
                (speakers, hydrated_speakers, total_clips, hydrated_clips, accepted_clips),
            )| {
                #[allow(clippy::cast_precision_loss)]
                let coverage_ratio = if speakers == 0 {
                    0.0
                } else {
                    hydrated_speakers as f32 / speakers as f32
                };
                FranchiseHydrationStats {
                    franchise,
                    speakers,
                    hydrated_speakers,
                    total_clips,
                    hydrated_clips,
                    accepted_clips,
                    coverage_ratio,
                }
            },
        )
        .collect();

    let ok = !findings
        .iter()
        .any(|finding| finding.severity == AuditSeverity::Error);

    CatalogAuditReport {
        profile,
        ok,
        total_speakers: manifest.entries.len(),
        cloned_speakers,
        missing_commercial_fallback_speakers,
        missing_design_prompt_speakers,
        unflagged_cloned_speakers,
        blocked_for_commercial_speakers,
        unhydrated_speakers,
        duplicate_digests,
        franchise_coverage,
        findings,
    }
}

/// Formats a [`CatalogAuditReport`] as deterministic pure-ASCII text.
#[must_use]
pub fn format_audit_text(report: &CatalogAuditReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Voice catalog audit (profile={}, ok={}, speakers={}, cloned={}, duplicates={}, unhydrated={})\n",
        report.profile,
        report.ok,
        report.total_speakers,
        report.cloned_speakers,
        report.duplicate_digests.len(),
        report.unhydrated_speakers.len()
    ));
    out.push_str("Coverage by wiki franchise:\n");
    for row in &report.franchise_coverage {
        out.push_str(&format!(
            "- [{}] speakers={}/{} clips={}/{} accepted={} coverage={:.1}%\n",
            row.franchise.slug(),
            row.hydrated_speakers,
            row.speakers,
            row.hydrated_clips,
            row.total_clips,
            row.accepted_clips,
            row.coverage_ratio * 100.0
        ));
    }
    if !report.findings.is_empty() {
        out.push_str("Findings:\n");
        for finding in &report.findings {
            let sev = match finding.severity {
                AuditSeverity::Error => "ERROR",
                AuditSeverity::Warning => "WARN",
            };
            out.push_str(&format!(
                "- [{sev}] {}: {}\n",
                to_ascii_display(&finding.code),
                to_ascii_display(&finding.message)
            ));
        }
    }
    out
}
