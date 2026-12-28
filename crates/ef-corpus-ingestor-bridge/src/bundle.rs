//! Deterministic offline corpus bundle manifests with FIPS 180-4 SHA-256 verification.
//!
//! All ingestion operates strictly on local in-memory byte slices or local snapshot
//! locators (`wasm32`-clean, zero network calls). Network URI schemes are rejected
//! fail-closed before hashing or parsing.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ef_mtg_catalog_scale::parse_atomic_cards_slice;
use ef_mtg_importer::{NormalizedSetImport, parse_auto_detect, sha256_hex};
use serde::{Deserialize, Serialize};

use crate::error::IngestorBridgeError;

/// Current schema version for serialized [`OfflineCorpusBundle`] manifests.
pub const BUNDLE_SCHEMA_VERSION: u32 = 1;

/// Maximum permitted byte length for a single offline snapshot locator.
pub const MAX_LOCATOR_LEN: usize = 1_024;

/// Maximum permitted byte length for a single offline snapshot payload (64 MiB).
pub const MAX_SNAPSHOT_PAYLOAD_BYTES: usize = 64 * 1024 * 1024;

const FORBIDDEN_URI_SCHEMES: &[&str] = &[
    "http://",
    "https://",
    "http:",
    "https:",
    "ftp://",
    "ftps://",
    "ftp:",
    "ftps:",
    "ws://",
    "wss://",
    "ws:",
    "wss:",
    "git://",
    "git:",
    "ssh://",
    "ssh:",
    "s3://",
    "s3:",
    "gs://",
    "gs:",
    "file://",
    "file:",
    "data:",
    "blob:",
    "javascript:",
];

/// Canonical external-snapshot source categories supported by the offline corpus bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotSource {
    /// MTGJSON v5 `AtomicCards.json` or set catalog snapshot.
    MtgJson,
    /// Moxfield Commander decklist export snapshot.
    Moxfield,
    /// Archidekt Commander decklist export snapshot.
    Archidekt,
    /// EDHREC commander synergy and staple aggregation snapshot.
    Edhrec,
    /// XMage rules/script/log differential oracle snapshot.
    XMage,
}

impl SnapshotSource {
    /// All five canonical snapshot sources in deterministic manifest order.
    pub const ALL: [Self; 5] = [
        Self::MtgJson,
        Self::Moxfield,
        Self::Archidekt,
        Self::Edhrec,
        Self::XMage,
    ];

    /// Stable lowercase identifier used in manifests and canonical SHA-256 framing.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MtgJson => "mtgjson",
            Self::Moxfield => "moxfield",
            Self::Archidekt => "archidekt",
            Self::Edhrec => "edhrec",
            Self::XMage => "xmage",
        }
    }
}

impl fmt::Display for SnapshotSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Local snapshot bytes and metadata supplied to [`build_offline_bundle`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalSnapshotInput {
    /// Canonical source classification.
    pub source: SnapshotSource,
    /// Stable snapshot revision identifier (for example, `"mtgjson-v5-2026-12"`).
    pub snapshot_id: String,
    /// Relative or absolute local path describing where the snapshot was staged offline.
    pub local_path: String,
    /// Raw local snapshot bytes verified with SHA-256.
    pub payload: Vec<u8>,
    /// Optional pinned lowercase SHA-256 hex digest verified fail-closed when present.
    pub expected_sha256: Option<String>,
    /// Parsed record count within this snapshot (cards, decks, commander entries, or logs).
    pub record_count: usize,
    /// Total card count represented by this snapshot for monotonic regression checks.
    pub card_count: usize,
}

/// Deterministic manifest entry recorded for a single verified offline snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotManifestEntry {
    /// Canonical source classification.
    pub source: SnapshotSource,
    /// Stable snapshot revision identifier.
    pub snapshot_id: String,
    /// Local offline path recorded for provenance.
    pub local_path: String,
    /// Exact payload length in bytes.
    pub byte_len: u64,
    /// FIPS 180-4 SHA-256 lowercase hex digest computed via `ef_mtg_importer::sha256_hex`.
    pub sha256: String,
    /// Parsed record count within this snapshot.
    pub record_count: usize,
    /// Total card count tracked for monotonic regression checks.
    pub card_count: usize,
    /// Indicates that the entry passed offline URI and SHA-256 checks.
    pub offline_verified: bool,
}

/// Deterministic SHA-256-sealed manifest uniting local multi-source corpus snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineCorpusBundle {
    /// Manifest schema version ([`BUNDLE_SCHEMA_VERSION`]).
    pub schema_version: u32,
    /// Stable bundle identifier.
    pub bundle_id: String,
    /// Number of distinct snapshot sources present in `entries`.
    pub sources_present: usize,
    /// Sum of payload byte lengths across all entries.
    pub total_bytes: u64,
    /// Sum of record counts across all entries.
    pub total_records: usize,
    /// Sum of card counts across all entries.
    pub total_cards: usize,
    /// Entries sorted canonically by [`SnapshotSource`] then `snapshot_id`.
    pub entries: Vec<SnapshotManifestEntry>,
    /// Canonical SHA-256 digest sealing the ordered manifest entries.
    pub bundle_sha256: String,
    /// Always `true`; network ingestion is prohibited in this crate.
    pub offline_only: bool,
}

const fn is_forbidden_locator_char(c: char) -> bool {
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
}

/// Rejects network URI locators, traversal segments, control/invisible/bidi chars,
/// alternate Unicode separators, percent-encoded traversal, and over-long paths
/// fail-closed so ingestion stays strictly offline and bounded.
pub fn validate_offline_locator(
    source: SnapshotSource,
    local_path: &str,
) -> Result<(), IngestorBridgeError> {
    let trimmed = local_path.trim();
    let lowered = trimmed.to_ascii_lowercase();
    let has_control = local_path.chars().any(is_forbidden_locator_char);
    let has_traversal = trimmed.split(['/', '\\']).any(|segment| segment == "..");
    let has_encoded_traversal = lowered.contains("%2e")
        || lowered.contains("%2f")
        || lowered.contains("%5c")
        || lowered.contains("%00")
        || lowered.contains("%25")
        || lowered.contains("%3a")
        || lowered.contains("%40");
    let has_scheme = lowered.starts_with("//")
        || lowered.contains("://")
        || FORBIDDEN_URI_SCHEMES
            .iter()
            .any(|scheme| lowered.starts_with(scheme));
    if trimmed.is_empty()
        || trimmed.len() > MAX_LOCATOR_LEN
        || has_control
        || has_traversal
        || has_encoded_traversal
        || has_scheme
    {
        let sanitized_uri = local_path
            .chars()
            .take(256)
            .map(|ch| {
                if is_forbidden_locator_char(ch) {
                    '?'
                } else {
                    ch
                }
            })
            .collect();
        return Err(IngestorBridgeError::NetworkUriRejected {
            source_kind: source,
            uri: sanitized_uri,
        });
    }
    Ok(())
}

/// Validates that `digest` is a 64-character lowercase hexadecimal SHA-256 string.
pub fn validate_sha256_hex(
    source: SnapshotSource,
    digest: &str,
) -> Result<(), IngestorBridgeError> {
    let valid = digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if !valid {
        return Err(IngestorBridgeError::DigestFormatInvalid {
            source_kind: source,
            digest: digest.to_owned(),
        });
    }
    Ok(())
}

/// Computes a length-prefixed canonical SHA-256 digest over ordered manifest entries.
#[must_use]
pub fn compute_bundle_sha256(entries: &[SnapshotManifestEntry]) -> String {
    let mut frame = Vec::new();
    push_framed_u32(&mut frame, BUNDLE_SCHEMA_VERSION);
    push_framed_u64(&mut frame, entries.len() as u64);
    for entry in entries {
        push_framed_str(&mut frame, entry.source.as_str());
        push_framed_str(&mut frame, &entry.snapshot_id);
        push_framed_str(&mut frame, &entry.local_path);
        push_framed_u64(&mut frame, entry.byte_len);
        push_framed_str(&mut frame, &entry.sha256);
        push_framed_u64(&mut frame, entry.record_count as u64);
        push_framed_u64(&mut frame, entry.card_count as u64);
        frame.push(u8::from(entry.offline_verified));
    }
    sha256_hex(&frame)
}

/// Builds a deterministic, SHA-256-sealed [`OfflineCorpusBundle`] from local snapshot inputs.
///
/// Fails closed if the bundle id is empty, no snapshots are supplied, a source appears
/// more than once, a locator uses a network URI scheme, a payload is empty, or an
/// expected SHA-256 digest is malformed or does not match the payload bytes.
pub fn build_offline_bundle(
    bundle_id: &str,
    inputs: Vec<LocalSnapshotInput>,
) -> Result<OfflineCorpusBundle, IngestorBridgeError> {
    let trimmed_id = bundle_id.trim();
    if trimmed_id.is_empty() {
        return Err(IngestorBridgeError::EmptyBundleId);
    }
    if inputs.is_empty() {
        return Err(IngestorBridgeError::EmptySourceList);
    }

    let mut seen_sources = BTreeSet::new();
    let mut entries = Vec::with_capacity(inputs.len());

    for input in inputs {
        if !seen_sources.insert(input.source) {
            return Err(IngestorBridgeError::DuplicateSource {
                source_kind: input.source,
            });
        }
        validate_offline_locator(input.source, &input.local_path)?;
        if input.payload.is_empty() {
            return Err(IngestorBridgeError::EmptyPayload {
                source_kind: input.source,
            });
        }
        if input.payload.len() > MAX_SNAPSHOT_PAYLOAD_BYTES {
            return Err(IngestorBridgeError::ByteLengthMismatch {
                source_kind: input.source,
                expected: MAX_SNAPSHOT_PAYLOAD_BYTES as u64,
                actual: input.payload.len() as u64,
            });
        }

        let actual_sha256 = sha256_hex(&input.payload);
        if let Some(expected) = input.expected_sha256.as_deref() {
            validate_sha256_hex(input.source, expected)?;
            if expected != actual_sha256 {
                return Err(IngestorBridgeError::DigestMismatch {
                    source_kind: input.source,
                    expected: expected.to_owned(),
                    actual: actual_sha256,
                });
            }
        }

        entries.push(SnapshotManifestEntry {
            source: input.source,
            snapshot_id: input.snapshot_id,
            local_path: input.local_path,
            byte_len: input.payload.len() as u64,
            sha256: actual_sha256,
            record_count: input.record_count,
            card_count: input.card_count,
            offline_verified: true,
        });
    }

    entries.sort_by(|left, right| {
        left.source
            .cmp(&right.source)
            .then_with(|| left.snapshot_id.cmp(&right.snapshot_id))
    });

    let total_bytes = entries
        .iter()
        .fold(0_u64, |acc, entry| acc.saturating_add(entry.byte_len));
    let total_records = entries
        .iter()
        .fold(0_usize, |acc, entry| acc.saturating_add(entry.record_count));
    let total_cards = entries
        .iter()
        .fold(0_usize, |acc, entry| acc.saturating_add(entry.card_count));
    let bundle_sha256 = compute_bundle_sha256(&entries);

    Ok(OfflineCorpusBundle {
        schema_version: BUNDLE_SCHEMA_VERSION,
        bundle_id: trimmed_id.to_owned(),
        sources_present: entries.len(),
        total_bytes,
        total_records,
        total_cards,
        entries,
        bundle_sha256,
        offline_only: true,
    })
}

/// Re-verifies every manifest entry against raw local payload bytes and seals the bundle hash.
pub fn verify_bundle_integrity(
    bundle: &OfflineCorpusBundle,
    payloads: &BTreeMap<SnapshotSource, Vec<u8>>,
) -> Result<(), IngestorBridgeError> {
    if bundle.schema_version != BUNDLE_SCHEMA_VERSION
        || !bundle.offline_only
        || bundle.sources_present != bundle.entries.len()
    {
        let recomputed = compute_bundle_sha256(&bundle.entries);
        return Err(IngestorBridgeError::BundleDigestMismatch {
            expected: bundle.bundle_sha256.clone(),
            actual: recomputed,
        });
    }

    let mut seen_sources = BTreeSet::new();
    let mut sum_bytes = 0_u64;
    let mut sum_records = 0_usize;
    let mut sum_cards = 0_usize;

    for entry in &bundle.entries {
        if !seen_sources.insert(entry.source) {
            return Err(IngestorBridgeError::DuplicateSource {
                source_kind: entry.source,
            });
        }
        if !entry.offline_verified {
            let recomputed = compute_bundle_sha256(&bundle.entries);
            return Err(IngestorBridgeError::BundleDigestMismatch {
                expected: bundle.bundle_sha256.clone(),
                actual: recomputed,
            });
        }
        validate_offline_locator(entry.source, &entry.local_path)?;
        validate_sha256_hex(entry.source, &entry.sha256)?;

        if entry.byte_len > MAX_SNAPSHOT_PAYLOAD_BYTES as u64 {
            return Err(IngestorBridgeError::ByteLengthMismatch {
                source_kind: entry.source,
                expected: MAX_SNAPSHOT_PAYLOAD_BYTES as u64,
                actual: entry.byte_len,
            });
        }

        let Some(bytes) = payloads.get(&entry.source) else {
            return Err(IngestorBridgeError::MissingPayload {
                source_kind: entry.source,
            });
        };

        let actual_len = bytes.len() as u64;
        if actual_len > MAX_SNAPSHOT_PAYLOAD_BYTES as u64 {
            return Err(IngestorBridgeError::ByteLengthMismatch {
                source_kind: entry.source,
                expected: MAX_SNAPSHOT_PAYLOAD_BYTES as u64,
                actual: actual_len,
            });
        }
        if actual_len != entry.byte_len {
            return Err(IngestorBridgeError::ByteLengthMismatch {
                source_kind: entry.source,
                expected: entry.byte_len,
                actual: actual_len,
            });
        }

        let actual_sha = sha256_hex(bytes);
        if actual_sha != entry.sha256 {
            return Err(IngestorBridgeError::DigestMismatch {
                source_kind: entry.source,
                expected: entry.sha256.clone(),
                actual: actual_sha,
            });
        }

        sum_bytes = sum_bytes.saturating_add(entry.byte_len);
        sum_records = sum_records.saturating_add(entry.record_count);
        sum_cards = sum_cards.saturating_add(entry.card_count);
    }

    let recomputed = compute_bundle_sha256(&bundle.entries);
    if sum_bytes != bundle.total_bytes
        || sum_records != bundle.total_records
        || sum_cards != bundle.total_cards
        || recomputed != bundle.bundle_sha256
    {
        return Err(IngestorBridgeError::BundleDigestMismatch {
            expected: bundle.bundle_sha256.clone(),
            actual: recomputed,
        });
    }

    Ok(())
}

/// Ensures that all five canonical sources (`MTGJSON`, `Moxfield`, `Archidekt`, `EDHREC`, `XMage`)
/// are present in `bundle`.
pub fn verify_complete_five_source_bundle(
    bundle: &OfflineCorpusBundle,
) -> Result<(), IngestorBridgeError> {
    let present: BTreeSet<SnapshotSource> =
        bundle.entries.iter().map(|entry| entry.source).collect();
    for required in SnapshotSource::ALL {
        if !present.contains(&required) {
            return Err(IngestorBridgeError::MissingRequiredSource {
                source_kind: required,
            });
        }
    }
    Ok(())
}

/// Streams an in-memory MTGJSON v5 `AtomicCards.json` byte slice through
/// `ef_mtg_catalog_scale::parse_atomic_cards_slice` and returns the canonical card count.
pub fn stream_mtgjson_atomic_card_count(payload: &[u8]) -> Result<usize, IngestorBridgeError> {
    if payload.len() > MAX_SNAPSHOT_PAYLOAD_BYTES {
        return Err(IngestorBridgeError::ByteLengthMismatch {
            source_kind: SnapshotSource::MtgJson,
            expected: MAX_SNAPSHOT_PAYLOAD_BYTES as u64,
            actual: payload.len() as u64,
        });
    }
    let stats = parse_atomic_cards_slice(payload, |_card| Ok(()))?;
    Ok(stats.cards_read)
}

/// Parses a local MTGJSON/Scryfall snapshot via `ef_mtg_importer::parse_auto_detect`.
pub fn parse_local_mtgjson_import(json: &str) -> Result<NormalizedSetImport, IngestorBridgeError> {
    if json.len() > MAX_SNAPSHOT_PAYLOAD_BYTES {
        return Err(IngestorBridgeError::ByteLengthMismatch {
            source_kind: SnapshotSource::MtgJson,
            expected: MAX_SNAPSHOT_PAYLOAD_BYTES as u64,
            actual: json.len() as u64,
        });
    }
    Ok(parse_auto_detect(json)?)
}

fn push_framed_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_framed_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_framed_str(out: &mut Vec<u8>, value: &str) {
    push_framed_u64(out, value.len() as u64);
    out.extend_from_slice(value.as_bytes());
}
