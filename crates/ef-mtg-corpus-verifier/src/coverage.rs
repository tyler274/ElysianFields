//! Coverage matrix tracking and deterministic offline digests (FNV-1a 64 and SHA-256).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// Mechanic and rule-surface buckets tracked across corpus fixtures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MechanicBucket {
    CommanderSolo,
    CommanderPartner,
    CommanderChooseABackground,
    CommanderDoctorsCompanion,
    DualFacedSplitSaga,
    FoilMarker,
    EtchedMarker,
    Sideboard,
    Companion,
    ColorIdentityUnion,
    StandardBanlistViolation,
    HouseBanOverride,
    BanlistDisabled,
    PauperRarityGate,
    StarterAnteBlocked,
}

impl MechanicBucket {
    /// Stable snake_case identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CommanderSolo => "commander_solo",
            Self::CommanderPartner => "commander_partner",
            Self::CommanderChooseABackground => "commander_choose_a_background",
            Self::CommanderDoctorsCompanion => "commander_doctors_companion",
            Self::DualFacedSplitSaga => "dual_faced_split_saga",
            Self::FoilMarker => "foil_marker",
            Self::EtchedMarker => "etched_marker",
            Self::Sideboard => "sideboard",
            Self::Companion => "companion",
            Self::ColorIdentityUnion => "color_identity_union",
            Self::StandardBanlistViolation => "standard_banlist_violation",
            Self::HouseBanOverride => "house_ban_override",
            Self::BanlistDisabled => "banlist_disabled",
            Self::PauperRarityGate => "pauper_rarity_gate",
            Self::StarterAnteBlocked => "starter_ante_blocked",
        }
    }
}

/// Aggregated offline coverage summary across verified corpus fixtures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageMatrix {
    /// Total positive fixtures counted.
    pub positive_fixtures_count: usize,
    /// Total negative fixtures counted.
    pub negative_fixtures_count: usize,
    /// Sorted unique normalized card names exercised across valid decklists.
    pub unique_cards: BTreeSet<String>,
    /// Cardinality of `unique_cards`.
    pub unique_card_count: usize,
    /// Count of fixtures per MTG format slug.
    pub formats_covered: BTreeMap<String, usize>,
    /// Count of fixtures per decklist importer format slug.
    pub importer_formats_covered: BTreeMap<String, usize>,
    /// Distinct Commander archetypes exercised.
    pub archetypes_covered: BTreeSet<String>,
    /// Hit count per mechanic bucket.
    pub mechanic_buckets: BTreeMap<String, usize>,
    /// Deterministic FNV-1a 64-bit digest over canonical coverage state.
    pub fnv1a_digest: u64,
    /// Deterministic lowercase hex SHA-256 digest over canonical coverage state.
    pub sha256_digest: String,
}

impl CoverageMatrix {
    /// Creates an empty coverage matrix before recording fixtures.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            positive_fixtures_count: 0,
            negative_fixtures_count: 0,
            unique_cards: BTreeSet::new(),
            unique_card_count: 0,
            formats_covered: BTreeMap::new(),
            importer_formats_covered: BTreeMap::new(),
            archetypes_covered: BTreeSet::new(),
            mechanic_buckets: BTreeMap::new(),
            fnv1a_digest: 0,
            sha256_digest: String::new(),
        }
    }

    /// Records a mechanic bucket hit.
    pub fn record_bucket(&mut self, bucket: MechanicBucket) {
        let entry = self
            .mechanic_buckets
            .entry(bucket.as_str().to_owned())
            .or_insert(0);
        *entry = entry.saturating_add(1);
    }

    /// Updates derived counts and deterministic FNV-1a / SHA-256 digests.
    pub fn finalize(&mut self, fixture_digests: &[(String, u64)]) {
        self.unique_card_count = self.unique_cards.len();
        let canonical = self.canonical_digest_bytes(fixture_digests);
        self.fnv1a_digest = fnv1a_64(&canonical);
        self.sha256_digest = sha256_hex(&canonical);
    }

    fn canonical_digest_bytes(&self, fixture_digests: &[(String, u64)]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"ef-mtg-corpus-coverage-v1\n");
        out.extend_from_slice(&(self.positive_fixtures_count as u64).to_le_bytes());
        out.extend_from_slice(&(self.negative_fixtures_count as u64).to_le_bytes());
        out.extend_from_slice(&(self.unique_cards.len() as u64).to_le_bytes());
        for card in &self.unique_cards {
            write_len_prefixed(&mut out, card);
        }
        out.extend_from_slice(&(self.formats_covered.len() as u64).to_le_bytes());
        for (k, v) in &self.formats_covered {
            write_len_prefixed(&mut out, k);
            out.extend_from_slice(&(*v as u64).to_le_bytes());
        }
        out.extend_from_slice(&(self.importer_formats_covered.len() as u64).to_le_bytes());
        for (k, v) in &self.importer_formats_covered {
            write_len_prefixed(&mut out, k);
            out.extend_from_slice(&(*v as u64).to_le_bytes());
        }
        out.extend_from_slice(&(self.archetypes_covered.len() as u64).to_le_bytes());
        for arch in &self.archetypes_covered {
            write_len_prefixed(&mut out, arch);
        }
        out.extend_from_slice(&(self.mechanic_buckets.len() as u64).to_le_bytes());
        for (k, v) in &self.mechanic_buckets {
            write_len_prefixed(&mut out, k);
            out.extend_from_slice(&(*v as u64).to_le_bytes());
        }
        let mut sorted = fixture_digests.to_vec();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        out.extend_from_slice(&(sorted.len() as u64).to_le_bytes());
        for (id, digest) in sorted {
            write_len_prefixed(&mut out, &id);
            out.extend_from_slice(&digest.to_le_bytes());
        }
        out
    }
}

pub(crate) fn write_len_prefixed(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u64).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

/// Canonical 64-bit FNV-1a and FIPS 180-4 SHA-256 digests re-exported from `ef-core`.
pub use ef_core::digest::{fnv1a_64, sha256_hex};
