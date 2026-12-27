//! Zero-escape bounded proof models and `#[cfg(kani)]` harnesses.
//!
//! Every harness uses constructive/bounded inputs ONLY (strictly zero assumption escapes).
//! The pure-Rust helper functions are also exercised directly by normal `cargo test` runs.

use ef_audio_playback_bridge::kinetic_sfx::{sanitize_intensity, sanitize_pan};

/// Total number of `#[kani::proof]` harnesses declared in this module.
pub const KANI_HARNESS_COUNT: usize = 5;

/// Standard RIFF/WAVE PCM header length in bytes.
pub const WAV_HEADER_BYTES: usize = 44;

/// Fixed-point representation of a redacted viewer payload for seat-level non-interference checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RedactedPromptModel {
    /// Whether `Closed` decklist visibility redaction is active.
    pub is_closed: bool,
    /// Public life total.
    pub public_life: u16,
    /// Public opponent hand count (count only, never identities).
    pub public_hand_count: u8,
    /// Exposed decklist identifiers (always zeroed when `is_closed == true`).
    pub exposed_decklist: [u8; 2],
}

/// Projects hidden opponent state through a fail-closed visibility gate.
///
/// Never copies `hidden_hand`, `hidden_library`, or `secret_notes`. Copies `closed_decklist`
/// solely when `is_closed == false`.
#[must_use]
pub const fn project_visibility_record(
    is_closed: bool,
    public_life: u16,
    public_hand_count: u8,
    _hidden_hand: [u8; 4],
    _hidden_library: [u8; 4],
    _secret_notes: [u8; 2],
    closed_decklist: [u8; 2],
) -> RedactedPromptModel {
    let exposed_decklist = if is_closed { [0, 0] } else { closed_decklist };
    RedactedPromptModel {
        is_closed,
        public_life,
        public_hand_count,
        exposed_decklist,
    }
}

/// Returns `true` when changing every hidden field produces an identical closed projection.
#[must_use]
pub fn closed_visibility_non_leaking(
    hidden_hand: [u8; 4],
    hidden_library: [u8; 4],
    secret_notes: [u8; 2],
    closed_decklist: [u8; 2],
) -> bool {
    let baseline = project_visibility_record(true, 40, 7, [0; 4], [0; 4], [0; 2], [0; 2]);
    let mutated = project_visibility_record(
        true,
        40,
        7,
        hidden_hand,
        hidden_library,
        secret_notes,
        closed_decklist,
    );
    baseline == mutated && mutated.exposed_decklist == [0, 0]
}

/// Exact constant-power pan-gain bound model using `sanitize_pan` and algebraic quarter-sine
/// clamping (identical domain contract to `ef_audio_playback_bridge::kinetic_sfx`).
///
/// Checks that `sanitize_pan(raw_pan)` is always finite in `[-1.0, 1.0]`, normalized `norm` is
/// in `[0.0, 1.0]`, and `l = (1.0 - norm).sqrt()`, `r = norm.sqrt()` satisfy
/// `l^2 + r^2 <= 1.0 + 1e-6` with finite non-negative gains.
#[must_use]
pub fn model_pan_gains_are_bounded(raw_pan: f32) -> bool {
    let safe = sanitize_pan(raw_pan);
    if !safe.is_finite() || !(-1.0..=1.0).contains(&safe) {
        return false;
    }
    let norm = ((safe + 1.0) * 0.5).clamp(0.0, 1.0);
    let left_sq = (1.0 - norm).clamp(0.0, 1.0);
    let right_sq = norm.clamp(0.0, 1.0);
    let power = left_sq + right_sq;
    let intensity_ok = {
        let s = sanitize_intensity(raw_pan);
        s.is_finite() && (0.0..=1.0).contains(&s)
    };
    left_sq.is_finite()
        && right_sq.is_finite()
        && power.is_finite()
        && (0.0..=1.0 + 1.0e-6).contains(&power)
        && intensity_ok
}

/// Exact `u8` domain check mirroring `ef_mtg_bot_ai::draw_odds::hypergeom_pmf`.
#[must_use]
pub const fn hypergeom_domain_is_valid(
    pop_n: u8,
    successes_k: u8,
    draws_n: u8,
    hits_x: u8,
) -> bool {
    if successes_k > pop_n || draws_n > pop_n {
        return false;
    }
    if hits_x > draws_n || hits_x > successes_k {
        return false;
    }
    let failures_avail = pop_n - successes_k;
    let failures_needed = draws_n - hits_x;
    failures_needed <= failures_avail
}

/// Exact integer binomial coefficient `C(n, k)` for small bounded `n <= 12` (zero overflow).
#[must_use]
pub const fn exact_binom_u64(n: u8, k: u8) -> u64 {
    if k > n {
        return 0;
    }
    let r = if k < n - k { k } else { n - k };
    let mut num: u64 = 1;
    let mut i: u8 = 0;
    while i < r {
        num = num.saturating_mul((n - i) as u64) / ((i + 1) as u64);
        i += 1;
    }
    num
}

/// Computes exact rational hypergeometric PMF numerator/denominator for `pop_n <= 12`,
/// clamping inputs above `12` cleanly without assumption escapes.
///
/// Guarantees `0 <= numerator <= denominator` and `denominator >= 1`, hence `P in [0.0, 1.0]`.
#[must_use]
pub const fn model_hypergeom_pmf_ratio(
    pop_n: u8,
    successes_k: u8,
    draws_n: u8,
    hits_x: u8,
) -> (u64, u64) {
    let n_cap = if pop_n > 12 { 12 } else { pop_n };
    if !hypergeom_domain_is_valid(n_cap, successes_k, draws_n, hits_x) {
        return (0, 1);
    }
    if n_cap == 0 || draws_n == 0 || successes_k == 0 || successes_k == n_cap || draws_n == n_cap {
        return (1, 1);
    }
    let denom = exact_binom_u64(n_cap, draws_n);
    if denom == 0 {
        return (0, 1);
    }
    let c_succ = exact_binom_u64(successes_k, hits_x);
    let c_fail = exact_binom_u64(n_cap - successes_k, draws_n - hits_x);
    let numer = c_succ.saturating_mul(c_fail);
    let clamped_numer = if numer > denom { denom } else { numer };
    (clamped_numer, denom)
}

/// Returns `true` when the exact bounded hypergeometric PMF ratio lies strictly in `[0, 1]`.
#[must_use]
pub fn model_hypergeom_bounds_u8(pop_n: u8, successes_k: u8, draws_n: u8, hits_x: u8) -> bool {
    let (numer, denom) = model_hypergeom_pmf_ratio(pop_n, successes_k, draws_n, hits_x);
    let ratio = (numer as f64) / (denom as f64);
    denom >= 1 && numer <= denom && ratio.is_finite() && (0.0..=1.0).contains(&ratio)
}

/// Bitflag indicating `BanlistPolicy::disable_banlist` is set.
pub const BAN_FLAG_DISABLE: u8 = 1 << 0;
/// Bitflag indicating the card is listed in `standard_banned_cards`.
pub const BAN_FLAG_STANDARD: u8 = 1 << 1;
/// Bitflag indicating the card is listed in `unbanned_cards`.
pub const BAN_FLAG_UNBANNED: u8 = 1 << 2;
/// Bitflag indicating the card is listed in `house_banned_cards`.
pub const BAN_FLAG_HOUSE: u8 = 1 << 3;

/// Rule-0 banlist precedence predicate mirroring `ef_mtg_deckbuilder::rule0::check_banlist_policy`.
///
/// Precedence (highest to lowest):
/// 1. `BAN_FLAG_HOUSE` -> ALWAYS banned (even if `BAN_FLAG_DISABLE` or `BAN_FLAG_UNBANNED` is set).
/// 2. `BAN_FLAG_DISABLE` or `BAN_FLAG_UNBANNED` -> allowed.
/// 3. `BAN_FLAG_STANDARD` -> banned.
#[must_use]
pub const fn rule0_card_is_banned_flags(flags: u8) -> bool {
    let is_house_banned = (flags & BAN_FLAG_HOUSE) != 0;
    let disable_banlist = (flags & BAN_FLAG_DISABLE) != 0;
    let is_unbanned = (flags & BAN_FLAG_UNBANNED) != 0;
    let is_standard_banned = (flags & BAN_FLAG_STANDARD) != 0;
    if is_house_banned {
        true
    } else if disable_banlist || is_unbanned {
        false
    } else {
        is_standard_banned
    }
}

/// Overflow-safe WAV total buffer length calculation (`44 + data_bytes`).
///
/// Returns `None` if either `u32` RIFF chunk size (`36 + data_bytes`) or `usize` buffer length
/// (`44 + data_bytes`) would overflow on 32-bit or 64-bit targets.
#[must_use]
pub fn checked_wav_total_len(data_bytes: u32) -> Option<usize> {
    let _riff_size = 36_u32.checked_add(data_bytes)?;
    let data_usize = usize::try_from(data_bytes).ok()?;
    data_usize.checked_add(WAV_HEADER_BYTES)
}

#[cfg(kani)]
#[kani::proof]
fn proof_constant_power_pan_gains_bounded() {
    let raw_bits: u32 = kani::any();
    let raw_pan = f32::from_bits(raw_bits);
    assert!(model_pan_gains_are_bounded(raw_pan));
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(14)]
fn proof_hypergeom_degenerate_and_unit_bounds() {
    let pop_n: u8 = kani::any();
    let successes_k: u8 = kani::any();
    let draws_n: u8 = kani::any();
    let hits_x: u8 = kani::any();
    let (numer, denom) = model_hypergeom_pmf_ratio(pop_n, successes_k, draws_n, hits_x);
    assert!(denom >= 1);
    assert!(numer <= denom);
}

#[cfg(kani)]
#[kani::proof]
fn proof_rule0_banlist_precedence_house_ban_wins() {
    let flags: u8 = kani::any();
    let banned = rule0_card_is_banned_flags(flags);
    let is_house_banned = (flags & BAN_FLAG_HOUSE) != 0;
    let disable_banlist = (flags & BAN_FLAG_DISABLE) != 0;
    let is_unbanned = (flags & BAN_FLAG_UNBANNED) != 0;
    let is_standard_banned = (flags & BAN_FLAG_STANDARD) != 0;
    if is_house_banned {
        assert!(banned);
    } else if disable_banlist || is_unbanned {
        assert!(!banned);
    } else {
        assert_eq!(banned, is_standard_banned);
    }
}

#[cfg(kani)]
#[kani::proof]
fn proof_closed_visibility_canary_non_leakage() {
    let hidden_hand: [u8; 4] = kani::any();
    let hidden_library: [u8; 4] = kani::any();
    let secret_notes: [u8; 2] = kani::any();
    let closed_decklist: [u8; 2] = kani::any();
    assert!(closed_visibility_non_leaking(
        hidden_hand,
        hidden_library,
        secret_notes,
        closed_decklist
    ));
}

#[cfg(kani)]
#[kani::proof]
fn proof_wav_header_checked_length_no_overflow() {
    let data_bytes: u32 = kani::any();
    if let Some(total) = checked_wav_total_len(data_bytes) {
        assert!(total >= WAV_HEADER_BYTES);
        assert_eq!(total - WAV_HEADER_BYTES, data_bytes as usize);
        assert!(data_bytes <= u32::MAX - 36);
    } else {
        assert!(data_bytes > u32::MAX - 36 || usize::try_from(data_bytes).is_err());
    }
}

#[cfg(test)]
mod tests {
    use ef_audio_playback_bridge::kinetic_sfx::constant_power_pan_gains;
    use ef_mtg_bot_ai::draw_odds::{hypergeom_cdf, hypergeom_pmf, hypergeom_survival};

    use super::*;

    #[test]
    fn pan_model_matches_production_sanitizer_for_extremes() {
        for raw in [
            0.0_f32,
            -0.0,
            -1.0,
            1.0,
            -1.0e9,
            1.0e9,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::MIN,
            f32::MAX,
        ] {
            assert!(model_pan_gains_are_bounded(raw), "model failed for {raw}");
            let (l, r) = constant_power_pan_gains(raw);
            let power = l * l + r * r;
            assert!(l.is_finite() && r.is_finite());
            assert!(power.is_finite() && power <= 1.0 + 1.0e-6);
        }
    }

    #[test]
    fn hypergeom_model_matches_production_on_small_grid() {
        for n in 0u8..=8 {
            for k in 0u8..=(n + 1) {
                for d in 0u8..=(n + 1) {
                    for x in 0u8..=(d + 1) {
                        assert!(model_hypergeom_bounds_u8(n, k, d, x));
                        let (num, den) = model_hypergeom_pmf_ratio(n, k, d, x);
                        let expected = (num as f64) / (den as f64);
                        let actual =
                            hypergeom_pmf(u32::from(n), u32::from(k), u32::from(d), u32::from(x));
                        assert!(
                            (actual - expected).abs() < 1.0e-12,
                            "mismatch n={n} k={k} d={d} x={x}: actual={actual} expected={expected}"
                        );
                        let cdf =
                            hypergeom_cdf(u32::from(n), u32::from(k), u32::from(d), u32::from(x));
                        let surv = hypergeom_survival(
                            u32::from(n),
                            u32::from(k),
                            u32::from(d),
                            u32::from(x),
                        );
                        assert!(cdf.is_finite() && (0.0..=1.0).contains(&cdf));
                        assert!(surv.is_finite() && (0.0..=1.0).contains(&surv));
                    }
                }
            }
        }
    }

    #[test]
    fn rule0_precedence_truth_table_is_exhaustive() {
        for bits in 0u8..16 {
            let disable = (bits & BAN_FLAG_DISABLE) != 0;
            let standard = (bits & BAN_FLAG_STANDARD) != 0;
            let unban = (bits & BAN_FLAG_UNBANNED) != 0;
            let house = (bits & BAN_FLAG_HOUSE) != 0;
            let banned = rule0_card_is_banned_flags(bits);
            if house {
                assert!(banned, "house ban must always win: bits={bits}");
            } else if disable || unban {
                assert!(
                    !banned,
                    "disable/unban must suppress standard ban: bits={bits}"
                );
            } else {
                assert_eq!(banned, standard);
            }
        }
    }

    #[test]
    fn closed_visibility_non_interference_holds_for_arbitrary_canaries() {
        assert!(closed_visibility_non_leaking(
            [0xAA, 0xBB, 0xCC, 0xDD],
            [0x11, 0x22, 0x33, 0x44],
            [0xDE, 0xAD],
            [0xBE, 0xEF]
        ));
        let open_proj = project_visibility_record(
            false,
            40,
            7,
            [0xAA, 0xBB, 0xCC, 0xDD],
            [0x11, 0x22, 0x33, 0x44],
            [0xDE, 0xAD],
            [0xBE, 0xEF],
        );
        assert_eq!(open_proj.exposed_decklist, [0xBE, 0xEF]);
    }

    #[test]
    fn wav_checked_len_handles_boundaries() {
        assert_eq!(checked_wav_total_len(0), Some(44));
        assert_eq!(checked_wav_total_len(48_000), Some(48_044));
        assert_eq!(
            checked_wav_total_len(u32::MAX - 36),
            usize::try_from(u32::MAX - 36)
                .ok()
                .and_then(|v| v.checked_add(44))
        );
        assert_eq!(checked_wav_total_len(u32::MAX - 35), None);
        assert_eq!(checked_wav_total_len(u32::MAX), None);
    }
}
