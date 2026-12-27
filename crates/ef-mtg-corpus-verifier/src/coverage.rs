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
        *self
            .mechanic_buckets
            .entry(bucket.as_str().to_owned())
            .or_insert(0) += 1;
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

/// Computes deterministic 64-bit FNV-1a digest over `bytes`.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Pure-Rust FIPS 180-4 SHA-256 returning a 64-character lowercase hex string.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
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

    let mut state: [u32; 8] = [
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
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, slot) in w.iter_mut().take(16).enumerate() {
            let base = i * 4;
            *slot = u32::from_be_bytes([
                chunk[base],
                chunk[base + 1],
                chunk[base + 2],
                chunk[base + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for word in state {
        for byte in word.to_be_bytes() {
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    out
}
