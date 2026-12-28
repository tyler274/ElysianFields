#![forbid(unsafe_code)]
//! Versioned, checksummed `SaveProfileV1` with strict fail-closed validation
//! and deterministic atomic backup-slot recovery.

use std::collections::BTreeSet;

use ef_meta_progression::{SaveEnvelope, decode_and_verify_meta_save};
use serde::{Deserialize, Serialize};

use crate::ShellError;

/// Current binary/JSON schema version for [`SaveProfileV1`].
pub const SAVE_PROFILE_SCHEMA_V1: u32 = 1;

/// Maximum permitted serialized byte size of a single save profile payload (`64 KiB`).
pub const MAX_SAVE_PAYLOAD_BYTES: usize = 64 * 1024;

/// Total canonical campaign volumes tracked in the clear bitset (`7` main books + `16` novellas).
pub const CAMPAIGN_VOLUME_COUNT: usize = 23;

/// Valid bitmask covering all [`CAMPAIGN_VOLUME_COUNT`] volume clear bits.
pub const CAMPAIGN_CLEAR_VALID_MASK: u32 = (1_u32 << CAMPAIGN_VOLUME_COUNT) - 1;

/// Canonical FNV-1a 64-bit constants and one-shot digest re-exported from `ef-core`.
pub use ef_core::digest::{
    FNV1A_OFFSET_BASIS_64 as FNV1A_64_OFFSET_BASIS, FNV1A_PRIME_64 as FNV1A_64_PRIME,
    fnv1a_64 as fnv1a_64_digest,
};

/// Preferred accessibility and color-vision profile persisted inside [`SaveProfileV1`].
///
/// Mirrors the 5 WCAG profiles audited by the playable arena slice HUD.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ColorVisionPreference {
    /// Standard full-spectrum palette with unique shape glyphs.
    #[default]
    Standard,
    /// Protanopia-safe palette (red-deficient).
    Protanopia,
    /// Deuteranopia-safe palette (green-deficient).
    Deuteranopia,
    /// Tritanopia-safe palette (blue-deficient).
    Tritanopia,
    /// High-contrast WCAG AAA monochrome/accent profile.
    HighContrast,
}

impl ColorVisionPreference {
    /// All supported color-vision preferences in deterministic cycle order.
    pub const ALL: [Self; 5] = [
        Self::Standard,
        Self::Protanopia,
        Self::Deuteranopia,
        Self::Tritanopia,
        Self::HighContrast,
    ];

    /// Advance to the next accessibility profile in deterministic cycle order.
    #[must_use]
    pub const fn cycle_next(self) -> Self {
        match self {
            Self::Standard => Self::Protanopia,
            Self::Protanopia => Self::Deuteranopia,
            Self::Deuteranopia => Self::Tritanopia,
            Self::Tritanopia => Self::HighContrast,
            Self::HighContrast => Self::Standard,
        }
    }
}

/// Audio distribution licensing mode persisted in [`SaveProfileV1`].
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum AudioDistributionMode {
    /// Fail-closed commercial mode requiring narrator fallback for cloned voices.
    #[default]
    Commercial,
    /// Non-commercial mode permitting attributed offline cloned voices.
    NonCommercial,
}

/// Persisted audio mixing, subtitle scaling, and licensing preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioSubtitlePreferences {
    /// Master bus volume (`0..=100`).
    pub master_volume_pct: u8,
    /// Music bus volume (`0..=100`).
    pub music_volume_pct: u8,
    /// Voice bus volume (`0..=100`).
    pub voice_volume_pct: u8,
    /// SFX bus volume (`0..=100`).
    pub sfx_volume_pct: u8,
    /// Whether synchronized subtitles are displayed.
    pub subtitles_enabled: bool,
    /// Subtitle font scale percentage (`75..=200`).
    pub subtitle_scale_pct: u16,
    /// Active audio distribution licensing mode.
    pub distribution_mode: AudioDistributionMode,
}

impl Default for AudioSubtitlePreferences {
    fn default() -> Self {
        Self {
            master_volume_pct: 80,
            music_volume_pct: 70,
            voice_volume_pct: 90,
            sfx_volume_pct: 80,
            subtitles_enabled: true,
            subtitle_scale_pct: 100,
            distribution_mode: AudioDistributionMode::Commercial,
        }
    }
}

impl AudioSubtitlePreferences {
    /// Validate volume bounds (`<= 100`) and subtitle scale bounds (`75..=200`).
    pub fn validate(&self) -> Result<(), ShellError> {
        for (name, pct) in [
            ("master_volume_pct", self.master_volume_pct),
            ("music_volume_pct", self.music_volume_pct),
            ("voice_volume_pct", self.voice_volume_pct),
            ("sfx_volume_pct", self.sfx_volume_pct),
        ] {
            if pct > 100 {
                return Err(ShellError::InvalidSaveField {
                    field: name,
                    reason: format!("volume percentage {pct} exceeds 100"),
                });
            }
        }
        if !(75..=200).contains(&self.subtitle_scale_pct) {
            return Err(ShellError::InvalidSaveField {
                field: "subtitle_scale_pct",
                reason: format!(
                    "subtitle scale {} outside allowed range 75..=200",
                    self.subtitle_scale_pct
                ),
            });
        }
        Ok(())
    }
}

/// Persisted tutorial onboarding progress flags and completed lesson IDs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TutorialCompletionState {
    /// Whether initial onboarding flow has been completed.
    pub onboarding_complete: bool,
    /// Canonical lesson identifiers cleared by the player.
    pub completed_lesson_ids: BTreeSet<String>,
    /// Whether the player completed the hand-held guidance walkthrough.
    pub hand_held_completed: bool,
    /// Whether the `0 ms` instant skip shortcut was confirmed operational.
    pub instant_skip_verified: bool,
}

/// Versioned, FNV-1a 64-bit checksummed player profile shared across all 6 shell modes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveProfileV1 {
    /// Explicit schema version (must equal [`SAVE_PROFILE_SCHEMA_V1`]).
    pub schema_version: u32,
    /// Non-empty stable player identifier.
    pub player_id: String,
    /// Clear bitset for the 23 canonical campaign volumes (`bit 0..22`).
    pub campaign_clear_bitset: u32,
    /// Unlocked deck preset identifiers.
    pub unlocked_decks: BTreeSet<String>,
    /// Unlocked cosmetic identifiers.
    pub unlocked_cosmetics: BTreeSet<String>,
    /// Tutorial onboarding state.
    pub tutorial: TutorialCompletionState,
    /// Preferred WCAG/color-vision accessibility profile.
    pub color_vision: ColorVisionPreference,
    /// Audio mixer, subtitle scaling, and distribution mode settings.
    pub audio_prefs: AudioSubtitlePreferences,
    /// Optional embedded `ef-meta-progression` tamper-evident v2 save envelope.
    pub meta_save_envelope: Option<SaveEnvelope>,
    /// Monotonic revision counter bumped on each atomic commit.
    pub revision: u64,
    /// FNV-1a 64-bit integrity checksum over the canonical JSON encoding (with checksum zeroed).
    pub checksum_fnv1a64: u64,
}

impl SaveProfileV1 {
    /// Create a fresh, valid, sealed [`SaveProfileV1`] for `player_id`.
    pub fn new_default(player_id: impl Into<String>) -> Result<Self, ShellError> {
        let mut unlocked_decks = BTreeSet::new();
        unlocked_decks.insert("starter-astral-express".to_owned());

        let mut profile = Self {
            schema_version: SAVE_PROFILE_SCHEMA_V1,
            player_id: player_id.into(),
            campaign_clear_bitset: 0,
            unlocked_decks,
            unlocked_cosmetics: BTreeSet::new(),
            tutorial: TutorialCompletionState::default(),
            color_vision: ColorVisionPreference::Standard,
            audio_prefs: AudioSubtitlePreferences::default(),
            meta_save_envelope: None,
            revision: 0,
            checksum_fnv1a64: 0,
        };
        profile.validate_fields()?;
        let _ = profile.reseal()?;
        Ok(profile)
    }

    /// Mark campaign volume index (`0..23`) as cleared and reseal on demand.
    pub fn mark_volume_cleared(&mut self, volume_index: u8) -> Result<(), ShellError> {
        let idx = usize::from(volume_index);
        if idx >= CAMPAIGN_VOLUME_COUNT {
            return Err(ShellError::InvalidSaveField {
                field: "campaign_clear_bitset",
                reason: format!("volume index {volume_index} >= {CAMPAIGN_VOLUME_COUNT}"),
            });
        }
        self.campaign_clear_bitset |= 1_u32 << volume_index;
        Ok(())
    }

    /// Returns `true` if campaign volume index (`0..23`) is marked cleared.
    #[must_use]
    pub const fn is_volume_cleared(&self, volume_index: u8) -> bool {
        if (volume_index as usize) >= CAMPAIGN_VOLUME_COUNT {
            return false;
        }
        (self.campaign_clear_bitset & (1_u32 << volume_index)) != 0
    }

    /// Number of campaign volumes marked cleared in `campaign_clear_bitset`.
    #[must_use]
    pub const fn cleared_volume_count(&self) -> u32 {
        (self.campaign_clear_bitset & CAMPAIGN_CLEAR_VALID_MASK).count_ones()
    }

    /// Compute the deterministic FNV-1a 64-bit integrity checksum over the profile payload
    /// with `checksum_fnv1a64` normalized to `0`.
    pub fn compute_checksum(&self) -> Result<u64, ShellError> {
        let mut canonical = self.clone();
        canonical.checksum_fnv1a64 = 0;
        let bytes = serde_json::to_vec(&canonical)
            .map_err(|err| ShellError::SaveSerialization(err.to_string()))?;
        Ok(fnv1a_64_digest(&bytes))
    }

    /// Stamp `schema_version = SAVE_PROFILE_SCHEMA_V1` and update `checksum_fnv1a64`.
    pub fn reseal(&mut self) -> Result<u64, ShellError> {
        self.schema_version = SAVE_PROFILE_SCHEMA_V1;
        let digest = self.compute_checksum()?;
        self.checksum_fnv1a64 = digest;
        Ok(digest)
    }

    /// Validate schema version, field invariants, and any embedded `ef-meta-progression` envelope.
    pub fn validate_fields(&self) -> Result<(), ShellError> {
        if self.schema_version != SAVE_PROFILE_SCHEMA_V1 {
            return Err(ShellError::SaveSchemaMismatch {
                expected: SAVE_PROFILE_SCHEMA_V1,
                found: self.schema_version,
            });
        }
        if self.player_id.trim().is_empty()
            || ef_core::spoiler_norm::strip_control_and_invisible(&self.player_id)
                .trim()
                .is_empty()
        {
            return Err(ShellError::InvalidSaveField {
                field: "player_id",
                reason: "player_id must be non-empty".to_owned(),
            });
        }
        if self.player_id.len() > 128
            || self
                .player_id
                .chars()
                .any(ef_core::spoiler_norm::is_control_or_invisible_char)
        {
            return Err(ShellError::InvalidSaveField {
                field: "player_id",
                reason:
                    "player_id must be <= 128 bytes and contain no control or invisible characters"
                        .to_owned(),
            });
        }
        if (self.campaign_clear_bitset & !CAMPAIGN_CLEAR_VALID_MASK) != 0 {
            return Err(ShellError::InvalidSaveField {
                field: "campaign_clear_bitset",
                reason: format!(
                    "unexpected bits set outside 23-volume mask: {:#010x}",
                    self.campaign_clear_bitset
                ),
            });
        }
        self.audio_prefs.validate()?;

        if let Some(envelope) = &self.meta_save_envelope {
            let _ = decode_and_verify_meta_save(envelope)?;
        }
        Ok(())
    }

    /// Validate, reseal, serialize, and enforce [`MAX_SAVE_PAYLOAD_BYTES`].
    pub fn encode_bytes(&mut self) -> Result<Vec<u8>, ShellError> {
        self.validate_fields()?;
        let _ = self.reseal()?;
        let bytes = serde_json::to_vec(self)
            .map_err(|err| ShellError::SaveSerialization(err.to_string()))?;
        if bytes.len() > MAX_SAVE_PAYLOAD_BYTES {
            return Err(ShellError::SavePayloadTooLarge {
                actual_bytes: bytes.len(),
                max_bytes: MAX_SAVE_PAYLOAD_BYTES,
            });
        }
        Ok(bytes)
    }

    /// Strictly decode and verify a raw save payload.
    ///
    /// Fails closed on oversized payloads, malformed JSON, schema mismatch, checksum
    /// corruption, invalid field ranges, or tampered embedded meta-progression envelopes.
    pub fn decode_and_verify(bytes: &[u8]) -> Result<Self, ShellError> {
        if bytes.len() > MAX_SAVE_PAYLOAD_BYTES {
            return Err(ShellError::SavePayloadTooLarge {
                actual_bytes: bytes.len(),
                max_bytes: MAX_SAVE_PAYLOAD_BYTES,
            });
        }

        let profile: Self = serde_json::from_slice(bytes)
            .map_err(|err| ShellError::SaveSerialization(err.to_string()))?;

        if profile.schema_version != SAVE_PROFILE_SCHEMA_V1 {
            return Err(ShellError::SaveSchemaMismatch {
                expected: SAVE_PROFILE_SCHEMA_V1,
                found: profile.schema_version,
            });
        }

        let expected_checksum = profile.compute_checksum()?;
        if profile.checksum_fnv1a64 != expected_checksum {
            return Err(ShellError::SaveChecksumMismatch {
                expected: expected_checksum,
                actual: profile.checksum_fnv1a64,
            });
        }

        profile.validate_fields()?;
        Ok(profile)
    }
}

/// Outcome tag describing whether a load used the primary slot or rolled back to backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaveRecoveryStatus {
    /// Primary slot passed schema, size, checksum, and field validation.
    LoadedPrimary,
    /// Primary slot failed validation; last-good backup slot was restored atomically.
    RecoveredFromBackup {
        /// Diagnostic description of why the primary slot was rejected.
        primary_error: String,
    },
}

/// Result emitted by [`SaveSlotStore::load_with_recovery`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveLoadOutcome {
    /// Verified loaded player profile.
    pub profile: SaveProfileV1,
    /// Recovery status explaining which slot satisfied the load.
    pub status: SaveRecoveryStatus,
    /// `true` iff the corrupted primary slot was atomically replaced from backup.
    pub primary_repaired: bool,
}

/// Pure-Rust in-memory atomic two-slot save store (`primary` + last-good `backup`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveSlotStore {
    primary_bytes: Option<Vec<u8>>,
    backup_bytes: Option<Vec<u8>>,
    commit_count: u64,
}

impl SaveSlotStore {
    /// Construct an empty two-slot save store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Total successful atomic commits recorded in this store.
    #[must_use]
    pub const fn commit_count(&self) -> u64 {
        self.commit_count
    }

    /// Inspect raw primary slot bytes.
    #[must_use]
    pub fn primary_bytes(&self) -> Option<&[u8]> {
        self.primary_bytes.as_deref()
    }

    /// Inspect raw backup slot bytes.
    #[must_use]
    pub fn backup_bytes(&self) -> Option<&[u8]> {
        self.backup_bytes.as_deref()
    }

    /// Atomically commit `profile`:
    /// 1. Validate, bump revision, reseal checksum, and encode within size cap.
    /// 2. Re-verify the encoded bytes before mutating either slot.
    /// 3. Promote the previous verified primary slot into backup (never overwrite backup with corrupt bytes).
    /// 4. Install the new verified bytes into primary.
    pub fn save_atomic(&mut self, profile: &mut SaveProfileV1) -> Result<u64, ShellError> {
        let prev_revision = profile.revision;
        profile.revision = prev_revision.saturating_add(1);
        let encoded = match profile.encode_bytes() {
            Ok(bytes) => bytes,
            Err(err) => {
                profile.revision = prev_revision;
                return Err(err);
            }
        };
        let verified = SaveProfileV1::decode_and_verify(&encoded)?;

        if let Some(prev_primary) = self.primary_bytes.as_ref()
            && SaveProfileV1::decode_and_verify(prev_primary).is_ok()
        {
            self.backup_bytes = Some(prev_primary.clone());
        }

        self.primary_bytes = Some(encoded);
        self.commit_count = self.commit_count.saturating_add(1);
        Ok(verified.checksum_fnv1a64)
    }

    /// Load and verify the primary save slot, deterministically recovering from the
    /// last-good backup slot if primary is missing, oversized, mismatched, or corrupted.
    ///
    /// Fails closed with [`ShellError::SaveUnrecoverable`] if neither slot passes verification.
    pub fn load_with_recovery(&mut self) -> Result<SaveLoadOutcome, ShellError> {
        let primary_err = match self.primary_bytes.as_deref() {
            Some(bytes) => match SaveProfileV1::decode_and_verify(bytes) {
                Ok(profile) => {
                    return Ok(SaveLoadOutcome {
                        profile,
                        status: SaveRecoveryStatus::LoadedPrimary,
                        primary_repaired: false,
                    });
                }
                Err(err) => err.to_string(),
            },
            None => "primary save slot is empty".to_owned(),
        };

        let backup_err = match self.backup_bytes.as_deref() {
            Some(bytes) => match SaveProfileV1::decode_and_verify(bytes) {
                Ok(profile) => {
                    self.primary_bytes = Some(bytes.to_vec());
                    return Ok(SaveLoadOutcome {
                        profile,
                        status: SaveRecoveryStatus::RecoveredFromBackup {
                            primary_error: primary_err,
                        },
                        primary_repaired: true,
                    });
                }
                Err(err) => err.to_string(),
            },
            None => "backup save slot is empty".to_owned(),
        };

        Err(ShellError::SaveUnrecoverable {
            primary_error: primary_err,
            backup_error: backup_err,
        })
    }

    /// Replace primary slot bytes directly to simulate storage corruption in tests/audits.
    pub fn replace_primary_raw(&mut self, raw: Vec<u8>) {
        self.primary_bytes = Some(raw);
    }

    /// Replace backup slot bytes directly to simulate double corruption in tests/audits.
    pub fn replace_backup_raw(&mut self, raw: Vec<u8>) {
        self.backup_bytes = Some(raw);
    }
}
