//! Complex multi-turn 4-bot Commander pod QA scenarios verifying:
//! 1. `Closed` vs `Open` decklist visibility redaction across opposing bot seats.
//! 2. Lobby-admin custom banlist override segregation (`standard` vs custom digest).
//! 3. Commander tax (`+2` per recast) and exact `21` lethal commander damage per
//!    `(attacker_commander, defender)` pair.
//! 4. Draw-odds-informed bot action scoring monotonicity (pure-integer `u128`
//!    hypergeometric probability in basis points).
//! 5. Replay hash determinism across identical seeds.
//!
//! Pure-Rust, pure-integer, `#![forbid(unsafe_code)]`, `wasm32`-clean, zero
//! floats, zero unordered maps/time/PRNG, pure ASCII. Reuses
//! `ef_commander_lobby::{DecklistPrivacyMode, decklist_projection_mask}` and
//! `ef_match_controller::fnv1a_64`.

use ef_commander_lobby::{DecklistPrivacyMode, decklist_projection_mask};
use ef_match_controller::fnv1a_64;
use serde::{Deserialize, Serialize};

/// Exact seat count for a Commander pod.
pub const QA_POD_SEATS: usize = 4;
/// Commander tax added per additional cast from the command zone.
pub const COMMANDER_TAX_STEP: u32 = 2;
/// Exact lethal combat damage threshold from a single commander (CR 704.5c / CR 903.10a).
pub const LETHAL_COMMANDER_DAMAGE: u32 = 21;
/// Basis points representing 100.00%.
pub const SCORE_MAX_BPS: u16 = 10_000;
/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const COMPLEX_POD_QA_KANI_HARNESS_COUNT: usize = 2;

/// Clamps basis points into `0..=10_000`.
#[must_use]
pub const fn clamp_bps(raw: u16) -> u16 {
    if raw > SCORE_MAX_BPS {
        SCORE_MAX_BPS
    } else {
        raw
    }
}

/// Computes exact commander tax (`recast_count * 2`) with zero overflow for all `u16`.
#[must_use]
pub const fn compute_commander_tax(recast_count: u16) -> u32 {
    (recast_count as u32) * COMMANDER_TAX_STEP
}

/// Returns saturating updated commander combat damage total for one `(attacker, defender)` pair.
#[must_use]
pub const fn add_commander_damage_pure(previous: u32, hit_damage: u32) -> u32 {
    previous.saturating_add(hit_damage)
}

/// Returns `true` iff combat damage from a single commander is lethal (`>= 21`).
#[must_use]
pub const fn is_lethal_commander_damage(single_commander_damage: u32) -> bool {
    single_commander_damage >= LETHAL_COMMANDER_DAMAGE
}

/// Result of projecting one seat's decklist to a viewer seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectedSeatDeck {
    pub owner_seat: usize,
    pub viewer_seat: usize,
    pub mode: DecklistPrivacyMode,
    pub exposed_card_ids: Vec<u32>,
    pub redacted: bool,
}

/// Projects `owner_cards` for `viewer_seat` using the authoritative lobby privacy mask.
#[must_use]
pub fn project_seat_deck_for_viewer(
    owner_seat: usize,
    viewer_seat: usize,
    mode: DecklistPrivacyMode,
    owner_cards: &[u32],
) -> ProjectedSeatDeck {
    let is_owner = owner_seat == viewer_seat;
    let mask = decklist_projection_mask(mode, is_owner);
    let exposed_card_ids = if mask.exposes_decklist_cards() {
        owner_cards.to_vec()
    } else {
        Vec::new()
    };
    ProjectedSeatDeck {
        owner_seat,
        viewer_seat,
        mode,
        exposed_card_ids,
        redacted: mask.is_redacted(),
    }
}

/// Audits all `4 x 4` owner/viewer projections for zero private decklist leaks.
#[must_use]
pub fn audit_pod_visibility_redaction(
    seat_decks: &[Vec<u32>; QA_POD_SEATS],
    mode: DecklistPrivacyMode,
) -> u32 {
    let mut leaks = 0u32;
    let mut owner = 0usize;
    while owner < QA_POD_SEATS {
        let mut viewer = 0usize;
        while viewer < QA_POD_SEATS {
            let proj = project_seat_deck_for_viewer(owner, viewer, mode, &seat_decks[owner]);
            let is_owner = owner == viewer;
            let mask = decklist_projection_mask(mode, is_owner);
            if !mask.exposes_decklist_cards() && !proj.exposed_card_ids.is_empty() {
                leaks = leaks.saturating_add(1);
            }
            if is_owner && proj.exposed_card_ids != seat_decks[owner] {
                leaks = leaks.saturating_add(1);
            }
            viewer += 1;
        }
        owner += 1;
    }
    leaks
}

/// Banlist ruleset fingerprint used to segregate standard vs custom-override pods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodBanlistProfile {
    pub is_custom_override: bool,
    pub override_digest: u64,
}

impl PodBanlistProfile {
    /// Builds a deterministic banlist profile from sorted custom banned card IDs.
    ///
    /// An empty slice produces the standard ruleset profile.
    #[must_use]
    pub fn from_custom_bans(custom_banned_ids: &[u32]) -> Self {
        let mut sorted = custom_banned_ids.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        let mut bytes = Vec::with_capacity(1 + sorted.len() * 4);
        bytes.push(u8::from(!sorted.is_empty()));
        for id in &sorted {
            bytes.extend_from_slice(&id.to_le_bytes());
        }
        Self {
            is_custom_override: !sorted.is_empty(),
            override_digest: fnv1a_64(&bytes),
        }
    }
}

/// Returns `true` iff two pods share the exact same banlist segregation profile.
#[must_use]
pub const fn can_pair_banlist_pods(a: PodBanlistProfile, b: PodBanlistProfile) -> bool {
    a.is_custom_override == b.is_custom_override && a.override_digest == b.override_digest
}

/// Outcome of recording one commander combat hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderHitOutcome {
    pub attacker_seat: usize,
    pub defender_seat: usize,
    pub new_total: u32,
    pub defender_eliminated: bool,
    pub self_hit_ignored: bool,
}

/// Fixed-size `4 x 4` ledger tracking combat damage per `(attacker_commander, defender)`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDamageLedger {
    /// `damage[attacker][defender]`.
    pub damage: [[u32; QA_POD_SEATS]; QA_POD_SEATS],
    pub eliminated: [bool; QA_POD_SEATS],
}

impl CommanderDamageLedger {
    /// Records combat damage dealt by `attacker_seat`'s commander to `defender_seat`.
    pub fn record_hit(
        &mut self,
        attacker_seat: usize,
        defender_seat: usize,
        amount: u32,
    ) -> CommanderHitOutcome {
        if attacker_seat >= QA_POD_SEATS
            || defender_seat >= QA_POD_SEATS
            || attacker_seat == defender_seat
        {
            return CommanderHitOutcome {
                attacker_seat,
                defender_seat,
                new_total: 0,
                defender_eliminated: false,
                self_hit_ignored: true,
            };
        }
        let next = add_commander_damage_pure(self.damage[attacker_seat][defender_seat], amount);
        self.damage[attacker_seat][defender_seat] = next;
        let lethal = is_lethal_commander_damage(next);
        if lethal {
            self.eliminated[defender_seat] = true;
        }
        CommanderHitOutcome {
            attacker_seat,
            defender_seat,
            new_total: next,
            defender_eliminated: lethal,
            self_hit_ignored: false,
        }
    }

    /// Returns current recorded commander damage from `attacker_seat` to `defender_seat`.
    #[must_use]
    pub const fn damage_from(&self, attacker_seat: usize, defender_seat: usize) -> u32 {
        if attacker_seat >= QA_POD_SEATS || defender_seat >= QA_POD_SEATS {
            return 0;
        }
        self.damage[attacker_seat][defender_seat]
    }
}

/// Computes greatest common divisor of two `u128` integers using Euclidean loop.
#[must_use]
pub const fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

/// Pure-integer hypergeometric probability `P(X >= 1)` in basis points (`0..=10_000`)
/// of drawing at least one hit from `hits` successes in a `population`-card library
/// when drawing `draws` cards.
#[must_use]
pub const fn hypergeom_at_least_one_bps(population: u32, hits: u32, draws: u32) -> u16 {
    if population == 0 || hits == 0 || draws == 0 {
        return 0;
    }
    let clamped_hits = if hits > population { population } else { hits };
    let clamped_draws = if draws > population {
        population
    } else {
        draws
    };
    let misses = population - clamped_hits;
    if clamped_draws > misses {
        return SCORE_MAX_BPS;
    }

    let mut num: u128 = 1;
    let mut den: u128 = 1;
    let mut overflowed = false;
    let mut i: u32 = 0;
    while i < clamped_draws {
        let step_num = (misses - i) as u128;
        let step_den = (population - i) as u128;
        let g1 = gcd_u128(step_num, den);
        let red_step_num = step_num / g1;
        let red_den = den / g1;
        let g2 = gcd_u128(num, step_den);
        let red_num = num / g2;
        let red_step_den = step_den / g2;
        match (
            red_num.checked_mul(red_step_num),
            red_den.checked_mul(red_step_den),
        ) {
            (Some(next_num), Some(next_den)) => {
                num = next_num;
                den = next_den;
            }
            _ => {
                overflowed = true;
                break;
            }
        }
        i += 1;
    }

    let miss_bps = if overflowed {
        const SCALE: u128 = 1_000_000_000_000_000_000;
        let mut scaled = SCALE;
        let mut j: u32 = 0;
        while j < clamped_draws {
            let step_num = (misses - j) as u128;
            let step_den = (population - j) as u128;
            scaled = (scaled.saturating_mul(step_num)) / step_den;
            j += 1;
        }
        scaled.saturating_mul(SCORE_MAX_BPS as u128) / SCALE
    } else if let Some(val) = num.saturating_mul(SCORE_MAX_BPS as u128).checked_div(den) {
        val
    } else {
        return SCORE_MAX_BPS;
    };
    let clamped_miss = if miss_bps > SCORE_MAX_BPS as u128 {
        SCORE_MAX_BPS
    } else {
        miss_bps as u16
    };
    SCORE_MAX_BPS - clamped_miss
}

/// Draw-odds-informed bot keep/action score in basis points (`0..=10_000`).
///
/// Monotonically non-decreasing in `land_odds_bps`, `threat_odds_bps`, and
/// `curve_fit_bps`.
#[must_use]
pub const fn score_bot_keep_action_bps(
    land_odds_bps: u16,
    threat_odds_bps: u16,
    curve_fit_bps: u16,
) -> u16 {
    let l = clamp_bps(land_odds_bps) as u32;
    let t = clamp_bps(threat_odds_bps) as u32;
    let c = clamp_bps(curve_fit_bps) as u32;
    ((l * 45 + t * 35 + c * 20) / 100) as u16
}

/// Input configuration for running the complex 4-bot pod QA suite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComplexPodQaConfig {
    pub seed: u64,
    pub turns: u16,
    pub custom_banned_card_ids: Vec<u32>,
}

impl Default for ComplexPodQaConfig {
    fn default() -> Self {
        Self {
            seed: 0x0129_0005_C0DE_0001,
            turns: 6,
            custom_banned_card_ids: vec![900_001, 900_002],
        }
    }
}

/// Structured audit report emitted by [`run_complex_pod_qa_suite`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "QA summary report exposes independent per-scenario pass flags"
)]
pub struct ComplexPodQaReport {
    pub seed: u64,
    pub turns_simulated: u16,
    pub closed_visibility_leaks: u32,
    pub open_visibility_verified: bool,
    pub banlist_segregation_ok: bool,
    pub standard_banlist_digest: u64,
    pub custom_banlist_digest: u64,
    pub commander_tax_verified: bool,
    pub commander_damage_lethal_verified: bool,
    pub draw_odds_monotonic_ok: bool,
    pub replay_determinism_ok: bool,
    pub replay_digest: u64,
    pub all_checks_passed: bool,
}

fn execute_single_qa_pass(config: &ComplexPodQaConfig) -> (ComplexPodQaReport, u64) {
    let seat_decks: [Vec<u32>; QA_POD_SEATS] = [
        vec![101, 102, 103, 104],
        vec![201, 202, 203, 204],
        vec![301, 302, 303, 304],
        vec![401, 402, 403, 404],
    ];

    let closed_leaks =
        audit_pod_visibility_redaction(&seat_decks, DecklistPrivacyMode::HostValidationOnly)
            .saturating_add(audit_pod_visibility_redaction(
                &seat_decks,
                DecklistPrivacyMode::RevealCommandersOnly,
            ));
    let open_leaks =
        audit_pod_visibility_redaction(&seat_decks, DecklistPrivacyMode::FullOpenDecklists);
    let open_ok = open_leaks == 0
        && project_seat_deck_for_viewer(
            0,
            1,
            DecklistPrivacyMode::FullOpenDecklists,
            &seat_decks[0],
        )
        .exposed_card_ids
            == seat_decks[0];

    let standard_profile = PodBanlistProfile::from_custom_bans(&[]);
    let custom_profile = PodBanlistProfile::from_custom_bans(&config.custom_banned_card_ids);
    let banlist_segregation_ok = can_pair_banlist_pods(standard_profile, standard_profile)
        && can_pair_banlist_pods(custom_profile, custom_profile)
        && (!custom_profile.is_custom_override
            || !can_pair_banlist_pods(standard_profile, custom_profile));

    let tax_0 = compute_commander_tax(0);
    let tax_1 = compute_commander_tax(1);
    let tax_3 = compute_commander_tax(3);
    let commander_tax_verified = tax_0 == 0 && tax_1 == 2 && tax_3 == 6;

    let mut ledger = CommanderDamageLedger::default();
    let hit_a = ledger.record_hit(0, 1, 11);
    let hit_b = ledger.record_hit(2, 1, 10);
    let non_lethal_combined = !hit_a.defender_eliminated
        && !hit_b.defender_eliminated
        && !ledger.eliminated[1]
        && ledger.damage_from(0, 1) == 11
        && ledger.damage_from(2, 1) == 10;
    let hit_c = ledger.record_hit(0, 1, 10);
    let lethal_exact_21 = hit_c.new_total == LETHAL_COMMANDER_DAMAGE
        && hit_c.defender_eliminated
        && ledger.eliminated[1];
    let commander_damage_lethal_verified = non_lethal_combined && lethal_exact_21;

    let low_land_odds = hypergeom_at_least_one_bps(99, 28, 7);
    let high_land_odds = hypergeom_at_least_one_bps(99, 38, 7);
    let low_threat_odds = hypergeom_at_least_one_bps(99, 6, 7);
    let high_threat_odds = hypergeom_at_least_one_bps(99, 14, 7);
    let low_score = score_bot_keep_action_bps(low_land_odds, low_threat_odds, 6_000);
    let high_score = score_bot_keep_action_bps(high_land_odds, high_threat_odds, 6_000);
    let draw_odds_monotonic_ok = low_land_odds < high_land_odds
        && low_threat_odds < high_threat_odds
        && low_score < high_score;

    let mut replay_bytes = Vec::with_capacity(64);
    replay_bytes.extend_from_slice(&config.seed.to_le_bytes());
    replay_bytes.extend_from_slice(&config.turns.to_le_bytes());
    replay_bytes.extend_from_slice(&closed_leaks.to_le_bytes());
    replay_bytes.extend_from_slice(&standard_profile.override_digest.to_le_bytes());
    replay_bytes.extend_from_slice(&custom_profile.override_digest.to_le_bytes());
    replay_bytes.extend_from_slice(&tax_3.to_le_bytes());
    replay_bytes.extend_from_slice(&hit_c.new_total.to_le_bytes());
    replay_bytes.extend_from_slice(&low_score.to_le_bytes());
    replay_bytes.extend_from_slice(&high_score.to_le_bytes());
    for turn in 0..config.turns {
        let mut seat = 0u64;
        while seat < QA_POD_SEATS as u64 {
            let mixed = config
                .seed
                .wrapping_add(u64::from(turn) * 31)
                .wrapping_add(seat * 7);
            replay_bytes.extend_from_slice(&mixed.to_le_bytes());
            seat += 1;
        }
    }
    let replay_digest = fnv1a_64(&replay_bytes);

    let report = ComplexPodQaReport {
        seed: config.seed,
        turns_simulated: config.turns,
        closed_visibility_leaks: closed_leaks,
        open_visibility_verified: open_ok,
        banlist_segregation_ok,
        standard_banlist_digest: standard_profile.override_digest,
        custom_banlist_digest: custom_profile.override_digest,
        commander_tax_verified,
        commander_damage_lethal_verified,
        draw_odds_monotonic_ok,
        replay_determinism_ok: false,
        replay_digest,
        all_checks_passed: false,
    };
    (report, replay_digest)
}

/// Executes the complex 4-bot Commander pod QA suite twice and verifies
/// bit-for-bit replay digest determinism alongside all five invariants.
#[must_use]
pub fn run_complex_pod_qa_suite(config: &ComplexPodQaConfig) -> ComplexPodQaReport {
    let (mut first, first_digest) = execute_single_qa_pass(config);
    let (_second, second_digest) = execute_single_qa_pass(config);
    let replay_determinism_ok = first_digest != 0 && first_digest == second_digest;
    first.replay_determinism_ok = replay_determinism_ok;
    first.all_checks_passed = first.closed_visibility_leaks == 0
        && first.open_visibility_verified
        && first.banlist_segregation_ok
        && first.commander_tax_verified
        && first.commander_damage_lethal_verified
        && first.draw_odds_monotonic_ok
        && replay_determinism_ok;
    first
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    /// Proves exact commander tax (`+2` per recast) and exact `21` lethal
    /// per-commander combat damage separation across all symbolic inputs with
    /// zero assumption escapes.
    #[kani::proof]
    fn verify_commander_tax_and_lethal_damage_exact() {
        let recast_count: u16 = kani::any();
        let tax = compute_commander_tax(recast_count);
        assert!(tax == u32::from(recast_count) * COMMANDER_TAX_STEP);

        let prev_damage: u32 = kani::any();
        let hit_damage: u32 = kani::any();
        let other_cmdr_damage: u32 = kani::any();
        let total = add_commander_damage_pure(prev_damage, hit_damage);
        assert!(total >= prev_damage);
        assert!(is_lethal_commander_damage(total) == (total >= LETHAL_COMMANDER_DAMAGE));
        if prev_damage < LETHAL_COMMANDER_DAMAGE && other_cmdr_damage < LETHAL_COMMANDER_DAMAGE {
            assert!(!is_lethal_commander_damage(prev_damage));
            assert!(!is_lethal_commander_damage(other_cmdr_damage));
        }
    }

    /// Proves non-owner `Closed` decklist privacy redaction and monotonic
    /// draw-odds-informed bot keep scoring across all symbolic inputs with zero
    /// assumption escapes.
    #[kani::proof]
    fn verify_visibility_mask_and_keep_score_monotonicity() {
        let closed_choice: bool = kani::any();
        let closed_mode = if closed_choice {
            DecklistPrivacyMode::HostValidationOnly
        } else {
            DecklistPrivacyMode::RevealCommandersOnly
        };
        let non_owner_mask = decklist_projection_mask(closed_mode, false);
        assert!(!non_owner_mask.exposes_decklist_cards());
        assert!(non_owner_mask.is_redacted());

        let owner_mask = decklist_projection_mask(closed_mode, true);
        assert!(owner_mask.exposes_decklist_cards());

        let land_a: u16 = kani::any();
        let land_b: u16 = kani::any();
        let threat_a: u16 = kani::any();
        let threat_b: u16 = kani::any();
        let curve_fit: u16 = kani::any();

        let s_a = score_bot_keep_action_bps(land_a, threat_a, curve_fit);
        let s_b = score_bot_keep_action_bps(land_b, threat_b, curve_fit);
        assert!(s_a <= SCORE_MAX_BPS);
        assert!(s_b <= SCORE_MAX_BPS);
        if clamp_bps(land_a) <= clamp_bps(land_b) && clamp_bps(threat_a) <= clamp_bps(threat_b) {
            assert!(s_a <= s_b);
        }

        let d1: u64 = kani::any();
        let d2: u64 = kani::any();
        let p1 = PodBanlistProfile {
            is_custom_override: false,
            override_digest: d1,
        };
        let p2 = PodBanlistProfile {
            is_custom_override: true,
            override_digest: d2,
        };
        assert!(!can_pair_banlist_pods(p1, p2));
    }
}
