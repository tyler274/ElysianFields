//! Pure-integer explanation cards for WUBRG color-identity violations,
//! standard banlist vs. lobby-admin override badges, exact mana-curve
//! distribution, and `u128` GCD-cancelled hypergeometric opening-hand odds.
//!
//! Zero floating-point math, zero `unsafe`, zero `HashMap`/`HashSet`, zero
//! wall-clock/RNG access, zero new hash helpers (reuses `crate::fnv1a_64`),
//! `wasm32`-clean, and strictly pure ASCII.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::fnv1a_64;
use crate::lapidary_upgrade::BPS_DENOMINATOR;
use crate::view::BadgeTone;

/// 5-bit WUBRG color-identity mask ceiling (`W=1, U=2, B=4, R=8, G=16`).
pub const WUBRG_ALL_MASK: u8 = 0b1_1111;

/// Number of mana-curve buckets (`0, 1, 2, 3, 4, 5, 6, 7+`).
pub const CURVE_BUCKET_COUNT: usize = 8;

/// Standard opening hand size for deck odds summaries.
pub const DEFAULT_OPENING_HAND_SIZE: u32 = 7;

/// Maximum deck size supported by exact integer hypergeometric ratio math.
pub const MAX_EXACT_DECK_SIZE: u32 = 120;

/// Full basis-point ceiling (`100.00%`).
pub const LEGALITY_EXPLAINER_BPS_FULL: u16 = BPS_DENOMINATOR;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const LEGALITY_EXPLAINER_KANI_HARNESS_COUNT: usize = 2;

const WUBRG_BITS: [(u8, char); 5] = [
    (1 << 0, 'W'),
    (1 << 1, 'U'),
    (1 << 2, 'B'),
    (1 << 3, 'R'),
    (1 << 4, 'G'),
];

/// Pure computation of offending WUBRG color-identity pips outside `commander_mask`.
#[must_use]
pub const fn offending_wubrg_mask_pure(commander_mask: u8, card_mask: u8) -> u8 {
    card_mask & !commander_mask & WUBRG_ALL_MASK
}

/// Maps a card mana value into curve bucket `0..8` (`7+` clamped to index `7`).
#[must_use]
pub const fn curve_bucket_index_pure(mana_value: u8) -> usize {
    let mv = mana_value as usize;
    if mv >= CURVE_BUCKET_COUNT {
        CURVE_BUCKET_COUNT - 1
    } else {
        mv
    }
}

/// Structured UI explanation card for a WUBRG color-identity violation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorIdentityViolationCard {
    pub card_name: String,
    pub commander_ci_mask: u8,
    pub card_ci_mask: u8,
    pub offending_mask: u8,
    pub offending_pips: Vec<char>,
    pub explanation: String,
    pub tone: BadgeTone,
}

/// Formats a 5-bit WUBRG mask into canonical `W, U, B, R, G` characters.
#[must_use]
pub fn wubrg_pips_from_mask(mask: u8) -> Vec<char> {
    WUBRG_BITS
        .iter()
        .filter_map(|&(bit, ch)| ((mask & bit) != 0).then_some(ch))
        .collect()
}

/// Produces an explanation card when `card_mask` contains pips outside `commander_mask`.
#[must_use]
pub fn explain_wubrg_violation(
    card_name: &str,
    commander_mask: u8,
    card_mask: u8,
) -> Option<ColorIdentityViolationCard> {
    let offending_mask = offending_wubrg_mask_pure(commander_mask, card_mask);
    if offending_mask == 0 {
        return None;
    }
    let offending_pips = wubrg_pips_from_mask(offending_mask);
    let pip_list: String =
        offending_pips
            .iter()
            .enumerate()
            .fold(String::new(), |mut acc, (idx, ch)| {
                if idx > 0 {
                    acc.push_str(", ");
                }
                acc.push(*ch);
                acc
            });
    let explanation = format!(
        "{card_name} adds off-identity color pip(s): {pip_list}. Outside commander identity."
    );
    Some(ColorIdentityViolationCard {
        card_name: card_name.to_owned(),
        commander_ci_mask: commander_mask & WUBRG_ALL_MASK,
        card_ci_mask: card_mask & WUBRG_ALL_MASK,
        offending_mask,
        offending_pips,
        explanation,
        tone: BadgeTone::Red,
    })
}

/// Resolved banlist standing after applying optional lobby-admin Rule-0 overrides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BanlistResolutionKind {
    Legal,
    StandardBanned,
    LobbyAdminUnbanned,
    LobbyAdminExtraBanned,
}

/// Pure precedence resolver between standard banlist and lobby-admin overrides.
#[must_use]
pub const fn resolve_banlist_kind_pure(
    standard_banned: bool,
    admin_unbanned: bool,
    admin_extra_banned: bool,
) -> BanlistResolutionKind {
    if admin_extra_banned {
        BanlistResolutionKind::LobbyAdminExtraBanned
    } else if standard_banned && admin_unbanned {
        BanlistResolutionKind::LobbyAdminUnbanned
    } else if standard_banned {
        BanlistResolutionKind::StandardBanned
    } else {
        BanlistResolutionKind::Legal
    }
}

/// UI badge distinguishing standard banlist hits from lobby-admin Rule-0 overrides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BanlistResolutionBadge {
    pub card_name: String,
    pub kind: BanlistResolutionKind,
    pub label: &'static str,
    pub explanation: String,
    pub tone: BadgeTone,
}

/// Builds a human-readable banlist or lobby-admin override badge.
#[must_use]
pub fn resolve_banlist_badge(
    card_name: &str,
    standard_banned: bool,
    admin_unbanned: bool,
    admin_extra_banned: bool,
) -> BanlistResolutionBadge {
    let kind = resolve_banlist_kind_pure(standard_banned, admin_unbanned, admin_extra_banned);
    let (label, tone, explanation) = match kind {
        BanlistResolutionKind::Legal => (
            "LEGAL",
            BadgeTone::Green,
            format!("{card_name} is legal under format and lobby rules."),
        ),
        BanlistResolutionKind::StandardBanned => (
            "STD BANNED",
            BadgeTone::Red,
            format!("{card_name} is banned on the standard format banlist."),
        ),
        BanlistResolutionKind::LobbyAdminUnbanned => (
            "ADMIN UNBAN",
            BadgeTone::Teal,
            format!("{card_name} is standard-banned but explicitly allowed by lobby admin."),
        ),
        BanlistResolutionKind::LobbyAdminExtraBanned => (
            "ADMIN BAN",
            BadgeTone::Amber,
            format!("{card_name} is blocked by a lobby-admin extra ban override."),
        ),
    };
    BanlistResolutionBadge {
        card_name: card_name.to_owned(),
        kind,
        label,
        explanation,
        tone,
    }
}

/// Exact integer mana-curve summary (`0, 1, 2, 3, 4, 5, 6, 7+`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaCurveSummary {
    pub buckets: [u32; CURVE_BUCKET_COUNT],
    pub nonland_total: u32,
    pub land_total: u32,
    pub total_cards: u32,
    /// Average nonland mana value scaled by `100` (e.g. `250` == `2.50`).
    pub avg_mv_hundredths: u32,
}

/// Exact integer hypergeometric opening-hand land/keep odds summary (`0..=10_000` bps).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningHandOddsSummary {
    pub deck_size: u32,
    pub land_count: u32,
    pub hand_size: u32,
    pub exact_zero_lands_bps: u16,
    pub exact_two_to_four_lands_bps: u16,
    pub at_least_two_lands_bps: u16,
    pub at_least_three_lands_bps: u16,
    pub digest_hex: String,
}

const fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

fn reduce_factors(num: &mut [u128], den: &mut [u128]) {
    for n in num.iter_mut() {
        for d in den.iter_mut() {
            if *d > 1 && *n > 1 {
                let g = gcd_u128(*n, *d);
                if g > 1 {
                    *n /= g;
                    *d /= g;
                }
            }
        }
    }
}

/// Computes exact `P(X = k) * 10_000` using `u128` GCD-cancelled factor ratios.
#[must_use]
pub fn hypergeometric_exact_bps(deck_size: u32, successes: u32, draws: u32, k: u32) -> u16 {
    if deck_size == 0 || deck_size > MAX_EXACT_DECK_SIZE || draws > deck_size {
        return 0;
    }
    if k > draws || k > successes {
        return 0;
    }
    let failures = deck_size - successes;
    let miss_draws = draws - k;
    if miss_draws > failures {
        return 0;
    }
    if draws == 0 {
        return if k == 0 {
            LEGALITY_EXPLAINER_BPS_FULL
        } else {
            0
        };
    }

    // Numerator: 10_000 * (h choose k) * falling(L, k) * falling(N - L, h - k)
    // Denominator: falling(N, h)
    // Where (h choose k) = falling(h, k) / k!
    let mut num: Vec<u128> = Vec::with_capacity((draws * 2 + 2) as usize);
    let mut den: Vec<u128> = Vec::with_capacity((draws + k + 1) as usize);

    num.push(u128::from(LEGALITY_EXPLAINER_BPS_FULL));
    for i in 0..k {
        num.push(u128::from(draws - i));
        den.push(u128::from(i + 1));
    }
    for i in 0..k {
        num.push(u128::from(successes - i));
    }
    for j in 0..miss_draws {
        num.push(u128::from(failures - j));
    }
    for m in 0..draws {
        den.push(u128::from(deck_size - m));
    }

    reduce_factors(&mut num, &mut den);

    let numerator: u128 = num.into_iter().fold(1_u128, u128::saturating_mul);
    let denominator: u128 = den.into_iter().fold(1_u128, u128::saturating_mul);
    if denominator == 0 {
        return 0;
    }
    let bps = numerator / denominator;
    if bps > u128::from(LEGALITY_EXPLAINER_BPS_FULL) {
        LEGALITY_EXPLAINER_BPS_FULL
    } else {
        bps as u16
    }
}

/// Computes exact integer mana-curve distribution and opening-hand land/keep odds.
#[must_use]
pub fn build_mana_curve_and_odds(
    nonland_mvs: &[u8],
    land_count: u32,
    hand_size: u32,
) -> (ManaCurveSummary, OpeningHandOddsSummary) {
    let mut buckets = [0_u32; CURVE_BUCKET_COUNT];
    let mut mv_sum = 0_u64;
    for &mv in nonland_mvs {
        buckets[curve_bucket_index_pure(mv)] += 1;
        mv_sum = mv_sum.saturating_add(u64::from(mv));
    }
    let nonland_total = u32::try_from(nonland_mvs.len()).unwrap_or(u32::MAX);
    let total_cards = nonland_total.saturating_add(land_count);
    let avg_mv_hundredths = if nonland_total == 0 {
        0
    } else {
        u32::try_from(mv_sum.saturating_mul(100) / u64::from(nonland_total)).unwrap_or(u32::MAX)
    };

    let curve = ManaCurveSummary {
        buckets,
        nonland_total,
        land_total: land_count,
        total_cards,
        avg_mv_hundredths,
    };

    let clamped_hand = hand_size.min(total_cards);
    let exact_zero_lands_bps = hypergeometric_exact_bps(total_cards, land_count, clamped_hand, 0);
    let exact_one = hypergeometric_exact_bps(total_cards, land_count, clamped_hand, 1);
    let exact_two = hypergeometric_exact_bps(total_cards, land_count, clamped_hand, 2);
    let exact_three = hypergeometric_exact_bps(total_cards, land_count, clamped_hand, 3);
    let exact_four = hypergeometric_exact_bps(total_cards, land_count, clamped_hand, 4);

    let exact_two_to_four_lands_bps = exact_two
        .saturating_add(exact_three)
        .saturating_add(exact_four)
        .min(LEGALITY_EXPLAINER_BPS_FULL);
    let at_least_two_lands_bps =
        LEGALITY_EXPLAINER_BPS_FULL.saturating_sub(exact_zero_lands_bps.saturating_add(exact_one));
    let at_least_three_lands_bps = LEGALITY_EXPLAINER_BPS_FULL.saturating_sub(
        exact_zero_lands_bps
            .saturating_add(exact_one)
            .saturating_add(exact_two),
    );

    let mut digest_buf = String::with_capacity(96);
    let _ = write!(
        digest_buf,
        "CURVE-ODDS-V1|n={total_cards}|l={land_count}|h={clamped_hand}|b={buckets:?}|avg={avg_mv_hundredths}|z={exact_zero_lands_bps}|k24={exact_two_to_four_lands_bps}"
    );
    let digest_hex = format!("{:016x}", fnv1a_64(digest_buf.as_bytes()));

    let odds = OpeningHandOddsSummary {
        deck_size: total_cards,
        land_count,
        hand_size: clamped_hand,
        exact_zero_lands_bps,
        exact_two_to_four_lands_bps,
        at_least_two_lands_bps,
        at_least_three_lands_bps,
        digest_hex,
    };

    (curve, odds)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// offending WUBRG mask only contains valid color bits absent from the commander mask.
    #[kani::proof]
    fn proof_offending_wubrg_mask_sound() {
        let commander_mask: u8 = kani::any();
        let card_mask: u8 = kani::any();
        let offending = offending_wubrg_mask_pure(commander_mask, card_mask);
        assert!((offending & !WUBRG_ALL_MASK) == 0);
        assert!((offending & commander_mask) == 0);
        assert!((offending & !card_mask) == 0);
    }

    /// Unconditional proof (zero assumption escapes):
    /// lobby-admin extra ban always takes highest precedence, unban only overrides
    /// standard bans, and curve bucket indexing stays strictly inside `0..8`.
    #[kani::proof]
    fn proof_banlist_precedence_and_curve_bucket_bounded() {
        let std_banned: bool = kani::any();
        let admin_unbanned: bool = kani::any();
        let admin_extra_banned: bool = kani::any();
        let kind = resolve_banlist_kind_pure(std_banned, admin_unbanned, admin_extra_banned);
        if admin_extra_banned {
            assert!(kind == BanlistResolutionKind::LobbyAdminExtraBanned);
        } else if std_banned && admin_unbanned {
            assert!(kind == BanlistResolutionKind::LobbyAdminUnbanned);
        } else if std_banned {
            assert!(kind == BanlistResolutionKind::StandardBanned);
        } else {
            assert!(kind == BanlistResolutionKind::Legal);
        }

        let mv: u8 = kani::any();
        assert!(curve_bucket_index_pure(mv) < CURVE_BUCKET_COUNT);
    }
}
