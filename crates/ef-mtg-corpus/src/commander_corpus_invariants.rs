#![forbid(unsafe_code)]
//! Deterministic 4-seat permutation auditing, Commander color-identity and
//! singleton legality checks, and Rule-0 custom banlist override parity trails.
//!
//! Pure integer, zero-float, `wasm32`-clean, and strictly free of unordered maps,
//! wall-clock reads, or PRNG state. Reuses `ef_core::digest::fnv1a_64` for all
//! canonical digests.

use std::collections::{BTreeMap, BTreeSet};

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::formats::COMMANDER_TOTAL_DECK_SIZE;

/// Fixed seat count for canonical Commander pod permutation auditing.
pub const FOUR_SEAT_COUNT: usize = 4;

/// Total number of permutations of 4 distinct seats (`4! = 24`).
pub const FOUR_SEAT_PERMUTATION_COUNT: usize = 24;

/// White mana color-identity bit.
pub const COLOR_BIT_WHITE: u8 = 1 << 0;
/// Blue mana color-identity bit.
pub const COLOR_BIT_BLUE: u8 = 1 << 1;
/// Black mana color-identity bit.
pub const COLOR_BIT_BLACK: u8 = 1 << 2;
/// Red mana color-identity bit.
pub const COLOR_BIT_RED: u8 = 1 << 3;
/// Green mana color-identity bit.
pub const COLOR_BIT_GREEN: u8 = 1 << 4;
/// Union mask of all 5 valid WUBRG color-identity bits (`0b1_1111`).
pub const COLOR_BIT_MASK_ALL: u8 =
    COLOR_BIT_WHITE | COLOR_BIT_BLUE | COLOR_BIT_BLACK | COLOR_BIT_RED | COLOR_BIT_GREEN;

/// Maximum supported number of commanders in a Commander deck (solo or partner).
pub const MAX_COMMANDERS_PER_DECK: u8 = 2;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const CORPUS_INVARIANTS_KANI_HARNESS_COUNT: usize = 2;

/// Typed error for invalid 4-seat turn-order / seating permutations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum SeatPermutationError {
    /// A seat index in the permutation is outside `0..4`.
    #[error("seat index {seat} out of bounds for 4-seat pod (expected 0..4)")]
    SeatOutOfBounds { seat: u8 },
    /// A seat index appeared more than once, breaking bijection.
    #[error("duplicate seat index {seat} in 4-seat permutation")]
    DuplicateSeat { seat: u8 },
}

/// Returns `true` iff `perm` is a bijection on `0..4`.
#[must_use]
pub const fn is_valid_four_seat_permutation(perm: [u8; FOUR_SEAT_COUNT]) -> bool {
    let mut seen: u8 = 0;
    let mut i = 0;
    while i < FOUR_SEAT_COUNT {
        let seat = perm[i];
        if seat >= FOUR_SEAT_COUNT as u8 {
            return false;
        }
        let bit = 1u8 << seat;
        if (seen & bit) != 0 {
            return false;
        }
        seen |= bit;
        i += 1;
    }
    seen == 0b1111
}

/// Computes the canonical inverse mapping `inv` such that
/// `inv[perm[turn] as usize] == turn` and `perm[inv[seat] as usize] == seat`.
pub fn canonical_four_seat_mapping(
    perm: [u8; FOUR_SEAT_COUNT],
) -> Result<[u8; FOUR_SEAT_COUNT], SeatPermutationError> {
    let mut seen: u8 = 0;
    let mut inverse = [0u8; FOUR_SEAT_COUNT];
    for (turn, &seat) in perm.iter().enumerate() {
        if seat >= FOUR_SEAT_COUNT as u8 {
            return Err(SeatPermutationError::SeatOutOfBounds { seat });
        }
        let bit = 1u8 << seat;
        if (seen & bit) != 0 {
            return Err(SeatPermutationError::DuplicateSeat { seat });
        }
        seen |= bit;
        inverse[seat as usize] = turn as u8;
    }
    Ok(inverse)
}

/// Computes a deterministic domain-separated FNV-1a 64-bit digest for a valid
/// 4-seat turn-order / seating permutation.
pub fn four_seat_permutation_digest(
    perm: [u8; FOUR_SEAT_COUNT],
) -> Result<u64, SeatPermutationError> {
    let _ = canonical_four_seat_mapping(perm)?;
    let mut payload = [0u8; 36];
    let domain = b"ef-mtg-corpus::four-seat-perm::v";
    payload[..32].copy_from_slice(domain);
    payload[32..36].copy_from_slice(&perm);
    Ok(fnv1a_64(&payload))
}

/// Deterministically enumerates all 24 permutations of `[0, 1, 2, 3]` in
/// lexicographic order.
#[must_use]
pub const fn all_four_seat_permutations() -> [[u8; FOUR_SEAT_COUNT]; FOUR_SEAT_PERMUTATION_COUNT] {
    [
        [0, 1, 2, 3],
        [0, 1, 3, 2],
        [0, 2, 1, 3],
        [0, 2, 3, 1],
        [0, 3, 1, 2],
        [0, 3, 2, 1],
        [1, 0, 2, 3],
        [1, 0, 3, 2],
        [1, 2, 0, 3],
        [1, 2, 3, 0],
        [1, 3, 0, 2],
        [1, 3, 2, 0],
        [2, 0, 1, 3],
        [2, 0, 3, 1],
        [2, 1, 0, 3],
        [2, 1, 3, 0],
        [2, 3, 0, 1],
        [2, 3, 1, 0],
        [3, 0, 1, 2],
        [3, 0, 2, 1],
        [3, 1, 0, 2],
        [3, 1, 2, 0],
        [3, 2, 0, 1],
        [3, 2, 1, 0],
    ]
}

/// Summary report proving bijection and digest uniqueness across all 24
/// permutations of a 4-seat pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FourSeatPermutationAudit {
    pub total_checked: usize,
    pub distinct_digests: usize,
    pub all_bijective: bool,
    pub all_distinct: bool,
    pub audit_digest_hex: String,
}

/// Audits all 24 permutations of 4 seats for bijection and unique digests.
#[must_use]
pub fn verify_all_four_seat_permutations() -> FourSeatPermutationAudit {
    let perms = all_four_seat_permutations();
    let mut digests = BTreeSet::new();
    let mut all_bijective = true;
    let mut digest_bytes = Vec::with_capacity(FOUR_SEAT_PERMUTATION_COUNT * 12);

    for perm in perms {
        if let Ok(inv) = canonical_four_seat_mapping(perm) {
            for (turn, &seat) in perm.iter().enumerate() {
                if inv[seat as usize] as usize != turn {
                    all_bijective = false;
                }
            }
            for (seat, &turn) in inv.iter().enumerate() {
                if perm[turn as usize] as usize != seat {
                    all_bijective = false;
                }
            }
            if let Ok(d) = four_seat_permutation_digest(perm) {
                let _ = digests.insert(d);
                digest_bytes.extend_from_slice(&perm);
                digest_bytes.extend_from_slice(&d.to_le_bytes());
            } else {
                all_bijective = false;
            }
        } else {
            all_bijective = false;
        }
    }

    let distinct_digests = digests.len();
    let audit_digest = fnv1a_64(&digest_bytes);
    FourSeatPermutationAudit {
        total_checked: perms.len(),
        distinct_digests,
        all_bijective,
        all_distinct: distinct_digests == FOUR_SEAT_PERMUTATION_COUNT,
        audit_digest_hex: format!("{audit_digest:016x}"),
    }
}

/// Copy-limit rule governing an entry in a Commander deck audit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DeckCardCopyRule {
    /// Standard singleton card (at most 1 copy across the entire deck).
    Singleton,
    /// Basic land (any number of copies permitted).
    BasicLand,
    /// Non-basic card explicitly marked repeatable ("any number of cards named...").
    RepeatableAnyNumber,
}

/// Single deterministic card entry for Commander color-identity and singleton auditing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDeckEntry {
    pub card_id: u32,
    pub quantity: u8,
    pub color_identity_mask: u8,
    pub copy_rule: DeckCardCopyRule,
    pub is_commander: bool,
}

/// Legality violation detected while auditing a Commander decklist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum CommanderDeckViolation {
    /// Entry had quantity `0`.
    #[error("card {card_id} has zero quantity")]
    ZeroQuantityEntry { card_id: u32 },
    /// Deck did not contain exactly `100` cards including commander(s).
    #[error("invalid Commander deck size: expected {expected}, got {actual}")]
    InvalidDeckSize { expected: u32, actual: u32 },
    /// Deck contained zero commanders.
    #[error("Commander deck must declare at least one commander")]
    MissingCommander,
    /// Deck contained more than `MAX_COMMANDERS_PER_DECK` commanders.
    #[error("Commander deck declares too many commanders: {actual}")]
    TooManyCommanders { actual: u8 },
    /// A card entry carried bits outside the 5-bit WUBRG color-identity mask.
    #[error("card {card_id} has invalid color-identity bitmask 0x{mask:02x}")]
    InvalidColorMask { card_id: u32, mask: u8 },
    /// A card's color identity includes colors absent from the commander identity.
    #[error(
        "card {card_id} color mask 0x{card_mask:02x} exceeds commander identity 0x{commander_mask:02x}"
    )]
    OffColorIdentity {
        card_id: u32,
        card_mask: u8,
        commander_mask: u8,
    },
    /// A non-basic, non-repeatable card exceeded quantity `1`.
    #[error("non-basic card {card_id} violates singleton rule with quantity {total_quantity}")]
    DuplicateNonBasic { card_id: u32, total_quantity: u32 },
}

/// Deterministic report produced by `audit_commander_deck_legality`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDeckAuditReport {
    pub total_cards: u32,
    pub commander_count: u8,
    pub commander_color_mask: u8,
    pub is_legal: bool,
    pub violations: Vec<CommanderDeckViolation>,
    pub deck_digest_hex: String,
}

/// Computes the combined 5-bit WUBRG color-identity mask of all declared commanders.
#[must_use]
pub fn commander_color_identity_mask(entries: &[CommanderDeckEntry]) -> u8 {
    entries
        .iter()
        .filter(|e| e.is_commander && e.quantity > 0)
        .fold(0u8, |acc, e| {
            acc | (e.color_identity_mask & COLOR_BIT_MASK_ALL)
        })
}

/// Returns `true` iff both masks use only valid WUBRG bits and every color bit
/// set on `card_mask` is also present on `commander_mask`.
#[must_use]
pub const fn card_fits_color_identity(card_mask: u8, commander_mask: u8) -> bool {
    (card_mask & !COLOR_BIT_MASK_ALL) == 0
        && (commander_mask & !COLOR_BIT_MASK_ALL) == 0
        && (card_mask & !commander_mask) == 0
}

/// Audits a Commander decklist for exact size (`100` including commander(s)),
/// commander count (`1..=2`), valid 5-bit color-identity inclusion, and singleton
/// legality across merged card IDs.
#[must_use]
pub fn audit_commander_deck_legality(entries: &[CommanderDeckEntry]) -> CommanderDeckAuditReport {
    let mut violations = Vec::new();
    let mut total_cards: u32 = 0;
    let mut commander_count: u8 = 0;
    let commander_color_mask = commander_color_identity_mask(entries);

    // Canonical aggregation keyed by card_id for deterministic order-independent checks.
    // Value: (total_qty, color_mask, copy_rule, is_commander)
    let mut by_card: BTreeMap<u32, (u32, u8, DeckCardCopyRule, bool)> = BTreeMap::new();

    for entry in entries {
        if entry.quantity == 0 {
            violations.push(CommanderDeckViolation::ZeroQuantityEntry {
                card_id: entry.card_id,
            });
            continue;
        }
        if (entry.color_identity_mask & !COLOR_BIT_MASK_ALL) != 0 {
            violations.push(CommanderDeckViolation::InvalidColorMask {
                card_id: entry.card_id,
                mask: entry.color_identity_mask,
            });
        }
        total_cards = total_cards.saturating_add(u32::from(entry.quantity));
        if entry.is_commander {
            commander_count = commander_count.saturating_add(entry.quantity);
        }

        by_card
            .entry(entry.card_id)
            .and_modify(|(qty, mask, rule, is_cmd)| {
                *qty = qty.saturating_add(u32::from(entry.quantity));
                *mask |= entry.color_identity_mask;
                // Strictest copy rule wins if the same card_id appears with conflicting flags.
                if entry.copy_rule < *rule {
                    *rule = entry.copy_rule;
                }
                *is_cmd |= entry.is_commander;
            })
            .or_insert((
                u32::from(entry.quantity),
                entry.color_identity_mask,
                entry.copy_rule,
                entry.is_commander,
            ));
    }

    if commander_count == 0 {
        violations.push(CommanderDeckViolation::MissingCommander);
    } else if commander_count > MAX_COMMANDERS_PER_DECK {
        violations.push(CommanderDeckViolation::TooManyCommanders {
            actual: commander_count,
        });
    }

    let expected_size = COMMANDER_TOTAL_DECK_SIZE as u32;
    if total_cards != expected_size {
        violations.push(CommanderDeckViolation::InvalidDeckSize {
            expected: expected_size,
            actual: total_cards,
        });
    }

    let mut digest_bytes = Vec::with_capacity(by_card.len() * 11 + 8);
    digest_bytes.extend_from_slice(&total_cards.to_le_bytes());
    digest_bytes.push(commander_count);
    digest_bytes.push(commander_color_mask);

    for (&card_id, &(qty, mask, rule, is_cmd)) in &by_card {
        if (mask & !COLOR_BIT_MASK_ALL) == 0
            && !card_fits_color_identity(mask, commander_color_mask)
        {
            violations.push(CommanderDeckViolation::OffColorIdentity {
                card_id,
                card_mask: mask,
                commander_mask: commander_color_mask,
            });
        }
        if matches!(rule, DeckCardCopyRule::Singleton) && qty > 1 {
            violations.push(CommanderDeckViolation::DuplicateNonBasic {
                card_id,
                total_quantity: qty,
            });
        }
        digest_bytes.extend_from_slice(&card_id.to_le_bytes());
        digest_bytes.extend_from_slice(&qty.to_le_bytes());
        digest_bytes.push(mask);
        digest_bytes.push(match rule {
            DeckCardCopyRule::Singleton => 0,
            DeckCardCopyRule::BasicLand => 1,
            DeckCardCopyRule::RepeatableAnyNumber => 2,
        });
        digest_bytes.push(u8::from(is_cmd));
    }

    let digest = fnv1a_64(&digest_bytes);
    CommanderDeckAuditReport {
        total_cards,
        commander_count,
        commander_color_mask,
        is_legal: violations.is_empty(),
        violations,
        deck_digest_hex: format!("{digest:016x}"),
    }
}

/// Direction of a Rule-0 pod custom banlist override.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Rule0OverrideKind {
    /// Admin-approved exception allowing a normally banned card.
    AllowBanned,
    /// Admin-approved house ban restricting a normally legal card.
    BanLegal,
}

/// Deterministic Rule-0 custom banlist override entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Rule0BanlistOverride {
    pub card_id: u32,
    pub kind: Rule0OverrideKind,
    pub reason_code: u16,
}

/// Canonical Rule-0 custom banlist audit trail and effective legality hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0BanlistAudit {
    pub canonical_overrides: Vec<Rule0BanlistOverride>,
    pub allow_banned_count: usize,
    pub ban_legal_count: usize,
    pub conflicting_card_ids: Vec<u32>,
    pub base_banlist_hash: u64,
    pub effective_banlist_hash: u64,
    pub effective_banlist_digest_hex: String,
}

/// Builds a canonical, order-independent Rule-0 banlist override audit trail
/// and computes its effective FNV-1a hash from `base_banlist_hash`.
#[must_use]
pub fn build_rule0_banlist_audit(
    base_banlist_hash: u64,
    overrides: &[Rule0BanlistOverride],
) -> Rule0BanlistAudit {
    let mut sorted: BTreeSet<Rule0BanlistOverride> = BTreeSet::new();
    let mut kinds_by_card: BTreeMap<u32, u8> = BTreeMap::new();

    for &ov in overrides {
        let _ = sorted.insert(ov);
        let bit = match ov.kind {
            Rule0OverrideKind::AllowBanned => 0b01,
            Rule0OverrideKind::BanLegal => 0b10,
        };
        kinds_by_card
            .entry(ov.card_id)
            .and_modify(|m| *m |= bit)
            .or_insert(bit);
    }

    let conflicting_card_ids: Vec<u32> = kinds_by_card
        .iter()
        .filter_map(|(&card_id, &mask)| if mask == 0b11 { Some(card_id) } else { None })
        .collect();

    let canonical_overrides: Vec<Rule0BanlistOverride> = sorted.into_iter().collect();
    let mut allow_banned_count = 0usize;
    let mut ban_legal_count = 0usize;

    let mut payload = Vec::with_capacity(40 + canonical_overrides.len() * 7);
    payload.extend_from_slice(b"ef-mtg-corpus::rule0-banlist::v1");
    payload.extend_from_slice(&base_banlist_hash.to_le_bytes());
    for ov in &canonical_overrides {
        let kind_byte = match ov.kind {
            Rule0OverrideKind::AllowBanned => {
                allow_banned_count += 1;
                1u8
            }
            Rule0OverrideKind::BanLegal => {
                ban_legal_count += 1;
                2u8
            }
        };
        payload.extend_from_slice(&ov.card_id.to_le_bytes());
        payload.push(kind_byte);
        payload.extend_from_slice(&ov.reason_code.to_le_bytes());
    }
    let effective_banlist_hash = fnv1a_64(&payload);

    Rule0BanlistAudit {
        canonical_overrides,
        allow_banned_count,
        ban_legal_count,
        conflicting_card_ids,
        base_banlist_hash,
        effective_banlist_hash,
        effective_banlist_digest_hex: format!("{effective_banlist_hash:016x}"),
    }
}

/// Result of checking Rule-0 effective banlist hash parity across all 4 seats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rule0ParityResult {
    /// All 4 seats agree on the identical effective banlist hash.
    Aligned { hash: u64 },
    /// One or more seats disagree with seat 0's effective banlist hash.
    Mismatch {
        expected: u64,
        seat_hashes: [u64; FOUR_SEAT_COUNT],
        mismatched_seat_mask: u8,
    },
}

/// Checks whether all 4 seats agree on the exact same Rule-0 effective banlist hash.
#[must_use]
pub const fn check_pod_rule0_hash_parity(seat_hashes: [u64; FOUR_SEAT_COUNT]) -> Rule0ParityResult {
    let expected = seat_hashes[0];
    let mut mask: u8 = 0;
    let mut i = 1;
    while i < FOUR_SEAT_COUNT {
        if seat_hashes[i] != expected {
            mask |= 1u8 << i;
        }
        i += 1;
    }
    if mask == 0 {
        Rule0ParityResult::Aligned { hash: expected }
    } else {
        Rule0ParityResult::Mismatch {
            expected,
            seat_hashes,
            mismatched_seat_mask: mask,
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn proof_valid_four_seat_permutation_is_bijection() {
        let perm = [
            kani::any::<u8>(),
            kani::any::<u8>(),
            kani::any::<u8>(),
            kani::any::<u8>(),
        ];
        if is_valid_four_seat_permutation(perm) {
            let mapped = canonical_four_seat_mapping(perm);
            assert!(mapped.is_ok());
            if let Ok(inv) = mapped {
                assert!(inv[perm[0] as usize] == 0);
                assert!(inv[perm[1] as usize] == 1);
                assert!(inv[perm[2] as usize] == 2);
                assert!(inv[perm[3] as usize] == 3);
                assert!(perm[inv[0] as usize] == 0);
                assert!(perm[inv[1] as usize] == 1);
                assert!(perm[inv[2] as usize] == 2);
                assert!(perm[inv[3] as usize] == 3);
            }
        } else {
            assert!(canonical_four_seat_mapping(perm).is_err());
        }
    }

    #[kani::proof]
    fn proof_off_color_card_mask_never_fits_commander_identity() {
        let card_mask: u8 = kani::any();
        let commander_mask: u8 = kani::any();
        let valid_bits =
            (card_mask & !COLOR_BIT_MASK_ALL) == 0 && (commander_mask & !COLOR_BIT_MASK_ALL) == 0;
        if valid_bits {
            if (card_mask & !commander_mask) != 0 {
                assert!(!card_fits_color_identity(card_mask, commander_mask));
            } else {
                assert!(card_fits_color_identity(card_mask, commander_mask));
            }
        } else {
            assert!(!card_fits_color_identity(card_mask, commander_mask));
        }
    }
}
