//! Bounded G50 Formal Proof Ratchet VI models and zero-assumption Kani harnesses for:
//! - CR 727 subgame recursion depth (`<= 4`) and rounded-up life-halving return bounds
//! - Currency Wars integer ledger conservation across buy, sell, interest, merge, and escrow auction
//! - Trashy Raccoon 1v3 betrayal loot conservation and per-seat redaction non-interference
//! - Holo-summon hitbox floor/ceiling clamping and `<= 600 ms` combo-storm compression bounds

/// Total number of new `#[kani::proof]` harnesses introduced in this G50 module.
pub const KANI_FV6_HARNESS_COUNT: usize = 4;

/// Maximum permitted CR 727 recursive subgame nesting depth.
pub const MAX_SUBGAME_DEPTH: u8 = 4;

/// Number of seated players in a Currency Wars or betrayal lobby.
pub const FV6_POD_SEATS: usize = 4;

/// Default maximum Currency Wars interest payout per round (`wallet / 10`).
pub const CW_DEFAULT_INTEREST_CAP: u32 = 5;

/// Number of identical units consumed to merge into the next star rank.
pub const CW_STAR_MERGE_COST: u8 = 3;

/// Minimum allowed Trashy Raccoon loot heist percentage.
pub const BETRAYAL_MIN_HEIST_PCT: u8 = 35;

/// Maximum allowed Trashy Raccoon loot heist percentage.
pub const BETRAYAL_MAX_HEIST_PCT: u8 = 60;

/// Minimum non-degenerate holo-summon hitbox radius in millimeters.
pub const MIN_HOLO_HITBOX_MM: u32 = 250;

/// Maximum holo-summon hitbox radius in millimeters.
pub const MAX_HOLO_HITBOX_MM: u32 = 4_000;

/// Maximum allowed summon presentation duration during combo-storm compression (ms).
pub const MAX_COMBO_SUMMON_MS: u32 = 600;

/// Default uncompressed hero/boss summon duration (ms).
pub const DEFAULT_BASE_SUMMON_MS: u32 = 2_400;

/* ============================================================================
 * 1. Subgame Recursion Depth & CR 727.4 Life-Halving Return Bounds
 * ============================================================================ */

/// Bounded CR 727 subgame stack depth tracker capped at `max_depth` (`<= MAX_SUBGAME_DEPTH`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubgameDepthStackModel {
    depth: u8,
    max_depth: u8,
}

impl SubgameDepthStackModel {
    /// Creates a new stack model capping depth at `min(max_depth, MAX_SUBGAME_DEPTH)`.
    #[must_use]
    pub const fn new(max_depth: u8) -> Self {
        let cap = if max_depth > MAX_SUBGAME_DEPTH {
            MAX_SUBGAME_DEPTH
        } else {
            max_depth
        };
        Self {
            depth: 0,
            max_depth: cap,
        }
    }

    /// Enters one nested subgame layer if below `max_depth`.
    pub fn enter(&mut self) -> Option<u8> {
        if self.depth < self.max_depth {
            self.depth += 1;
            Some(self.depth)
        } else {
            None
        }
    }

    /// Unwinds one subgame layer, saturating cleanly at depth `0`.
    pub fn unwind(&mut self) -> u8 {
        self.depth = self.depth.saturating_sub(1);
        self.depth
    }

    /// Returns the active nesting depth (`0` for the main game).
    #[must_use]
    pub const fn depth(&self) -> u8 {
        self.depth
    }

    /// Returns the effective maximum nesting depth.
    #[must_use]
    pub const fn max_depth(&self) -> u8 {
        self.max_depth
    }
}

/// Computes CR 727.4 rounded-up life loss (`ceil(life / 2)` for positive life, `0` otherwise).
#[must_use]
pub const fn subgame_life_loss_rounded_up(life: i32) -> i32 {
    if life <= 0 {
        0
    } else {
        (((life as i64) + 1) / 2) as i32
    }
}

/// Applies CR 727.4 rounded-up life-halving to `life` when a non-winner returns from a subgame.
#[must_use]
pub const fn halve_life_rounded_up(life: i32) -> i32 {
    life - subgame_life_loss_rounded_up(life)
}

/* ============================================================================
 * 2. Currency Wars Integer Ledger Conservation
 * ============================================================================ */

/// Fixed 4-seat Currency Wars integer economy and star-merge ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrencyWarsLedgerModel {
    wallets: [u32; FV6_POD_SEATS],
    shop_bank: u32,
    escrow: u32,
    tier1_units: [u8; FV6_POD_SEATS],
    tier2_units: [u8; FV6_POD_SEATS],
    tier3_units: [u8; FV6_POD_SEATS],
}

impl CurrencyWarsLedgerModel {
    /// Initializes a 4-seat ledger with equal starting wallets and a bank reserve.
    #[must_use]
    pub const fn new(starting_wallet: u32, shop_bank: u32) -> Self {
        Self {
            wallets: [starting_wallet; FV6_POD_SEATS],
            shop_bank,
            escrow: 0,
            tier1_units: [0; FV6_POD_SEATS],
            tier2_units: [0; FV6_POD_SEATS],
            tier3_units: [0; FV6_POD_SEATS],
        }
    }

    /// Returns total gold conserved across all wallets, shop bank, and auction escrow.
    #[must_use]
    pub fn total_gold(&self) -> u64 {
        let mut total = u64::from(self.shop_bank) + u64::from(self.escrow);
        let mut i = 0;
        while i < FV6_POD_SEATS {
            total += u64::from(self.wallets[i]);
            i += 1;
        }
        total
    }

    /// Returns the weighted star-unit count (`tier1 + 3*tier2 + 9*tier3`) for `seat`.
    #[must_use]
    pub fn weighted_units(&self, seat: usize) -> Option<u16> {
        if seat >= FV6_POD_SEATS {
            return None;
        }
        Some(
            u16::from(self.tier1_units[seat])
                + 3 * u16::from(self.tier2_units[seat])
                + 9 * u16::from(self.tier3_units[seat]),
        )
    }

    /// Buys a Tier-1 unit for `seat`, moving `cost` from wallet to `shop_bank`.
    pub fn buy_unit(&mut self, seat: usize, cost: u32) -> bool {
        if seat >= FV6_POD_SEATS || self.wallets[seat] < cost {
            return false;
        }
        let Some(next_bank) = self.shop_bank.checked_add(cost) else {
            return false;
        };
        let Some(next_t1) = self.tier1_units[seat].checked_add(1) else {
            return false;
        };
        self.wallets[seat] -= cost;
        self.shop_bank = next_bank;
        self.tier1_units[seat] = next_t1;
        true
    }

    /// Sells a Tier-1 unit for `seat`, moving `refund` from `shop_bank` to wallet.
    pub fn sell_unit(&mut self, seat: usize, refund: u32) -> bool {
        if seat >= FV6_POD_SEATS || self.tier1_units[seat] == 0 || self.shop_bank < refund {
            return false;
        }
        let Some(next_wallet) = self.wallets[seat].checked_add(refund) else {
            return false;
        };
        self.tier1_units[seat] -= 1;
        self.shop_bank -= refund;
        self.wallets[seat] = next_wallet;
        true
    }

    /// Pays capped round interest (`min(wallet / 10, cap, shop_bank)`) from bank to `seat`.
    pub fn pay_interest(&mut self, seat: usize, cap: u32) -> u32 {
        if seat >= FV6_POD_SEATS {
            return 0;
        }
        let raw = self.wallets[seat] / 10;
        let capped = if raw > cap { cap } else { raw };
        let payout = if capped > self.shop_bank {
            self.shop_bank
        } else {
            capped
        };
        let Some(next_wallet) = self.wallets[seat].checked_add(payout) else {
            return 0;
        };
        self.shop_bank -= payout;
        self.wallets[seat] = next_wallet;
        payout
    }

    /// Merges 3 Tier-1 units into 1 Tier-2 unit for `seat`, conserving weighted unit count.
    pub fn merge_tier1_to_tier2(&mut self, seat: usize) -> bool {
        if seat >= FV6_POD_SEATS || self.tier1_units[seat] < CW_STAR_MERGE_COST {
            return false;
        }
        let Some(next_t2) = self.tier2_units[seat].checked_add(1) else {
            return false;
        };
        self.tier1_units[seat] -= CW_STAR_MERGE_COST;
        self.tier2_units[seat] = next_t2;
        true
    }

    /// Locks `amount` from `seat`'s wallet into auction escrow.
    pub fn escrow_bid(&mut self, seat: usize, amount: u32) -> bool {
        if seat >= FV6_POD_SEATS || self.wallets[seat] < amount {
            return false;
        }
        let Some(next_escrow) = self.escrow.checked_add(amount) else {
            return false;
        };
        self.wallets[seat] -= amount;
        self.escrow = next_escrow;
        true
    }

    /// Settles all escrowed gold into `shop_bank`.
    pub fn settle_escrow_to_bank(&mut self) -> bool {
        let Some(next_bank) = self.shop_bank.checked_add(self.escrow) else {
            return false;
        };
        self.shop_bank = next_bank;
        self.escrow = 0;
        true
    }
}

/* ============================================================================
 * 3. Trashy Raccoon 1v3 Betrayal Loot Conservation & Redaction Non-Leak
 * ============================================================================ */

/// Clamps a raw betrayal heist percentage into `[BETRAYAL_MIN_HEIST_PCT, BETRAYAL_MAX_HEIST_PCT]`.
#[must_use]
pub const fn clamp_heist_pct(raw_pct: u8) -> u8 {
    if raw_pct < BETRAYAL_MIN_HEIST_PCT {
        BETRAYAL_MIN_HEIST_PCT
    } else if raw_pct > BETRAYAL_MAX_HEIST_PCT {
        BETRAYAL_MAX_HEIST_PCT
    } else {
        raw_pct
    }
}

/// Fixed 4-seat Trashy Raccoon betrayal vault and secret-plan state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BetrayalLootModel {
    vault: u32,
    seat_gold: [u32; FV6_POD_SEATS],
    betrayer: u8,
    heist_pct: u8,
    triggered: bool,
    seat_tokens: [u64; FV6_POD_SEATS],
}

/// Redacted per-viewer projection emitted before or after the betrayal reveal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BetrayalViewerProjection {
    pub public_vault: u32,
    pub public_seat_gold: [u32; FV6_POD_SEATS],
    pub triggered: bool,
    pub revealed_betrayer: Option<u8>,
    pub own_secret_token: Option<u64>,
    pub own_heist_pct: Option<u8>,
}

impl BetrayalLootModel {
    /// Creates an unarmed/armed betrayal session with bounded heist percentage.
    #[must_use]
    pub const fn new(
        vault: u32,
        seat_gold: [u32; FV6_POD_SEATS],
        betrayer: u8,
        raw_heist_pct: u8,
        seat_tokens: [u64; FV6_POD_SEATS],
    ) -> Self {
        let bounded_betrayer = betrayer & ((FV6_POD_SEATS - 1) as u8);
        Self {
            vault,
            seat_gold,
            betrayer: bounded_betrayer,
            heist_pct: clamp_heist_pct(raw_heist_pct),
            triggered: false,
            seat_tokens,
        }
    }

    /// Returns total gold across the shared vault and all 4 player seats.
    #[must_use]
    pub fn total_gold(&self) -> u64 {
        let mut total = u64::from(self.vault);
        let mut i = 0;
        while i < FV6_POD_SEATS {
            total += u64::from(self.seat_gold[i]);
            i += 1;
        }
        total
    }

    /// Executes the one-shot vault heist, moving `floor(vault * heist_pct / 100)` to the betrayer.
    pub fn trigger_heist(&mut self) -> Option<u32> {
        if self.triggered {
            return None;
        }
        let idx = self.betrayer as usize;
        let stolen = ((u64::from(self.vault) * u64::from(self.heist_pct)) / 100) as u32;
        let next_gold = self.seat_gold[idx].checked_add(stolen)?;
        self.vault -= stolen;
        self.seat_gold[idx] = next_gold;
        self.triggered = true;
        Some(stolen)
    }

    /// Projects a viewer-safe redacted view; non-betrayers and spectators never see hidden secrets.
    #[must_use]
    pub const fn project_for_viewer(&self, viewer: Option<u8>) -> BetrayalViewerProjection {
        let revealed_betrayer = if self.triggered {
            Some(self.betrayer)
        } else {
            None
        };
        let (own_secret_token, own_heist_pct) = match viewer {
            Some(seat) if (seat as usize) < FV6_POD_SEATS => {
                let is_betrayer = seat == self.betrayer;
                (
                    Some(self.seat_tokens[seat as usize]),
                    if is_betrayer {
                        Some(self.heist_pct)
                    } else {
                        None
                    },
                )
            }
            _ => (None, None),
        };
        BetrayalViewerProjection {
            public_vault: self.vault,
            public_seat_gold: self.seat_gold,
            triggered: self.triggered,
            revealed_betrayer,
            own_secret_token,
            own_heist_pct,
        }
    }
}

/* ============================================================================
 * 4. Holo-Summon Hitbox Floor & Combo-Storm Compression Bounds
 * ============================================================================ */

/// Clamps a holo-summon hitbox radius (mm) into `[MIN_HOLO_HITBOX_MM, MAX_HOLO_HITBOX_MM]`.
#[must_use]
pub const fn clamp_holo_hitbox_mm(raw_mm: u32) -> u32 {
    if raw_mm < MIN_HOLO_HITBOX_MM {
        MIN_HOLO_HITBOX_MM
    } else if raw_mm > MAX_HOLO_HITBOX_MM {
        MAX_HOLO_HITBOX_MM
    } else {
        raw_mm
    }
}

/// Compresses summon choreography duration so combo storms (`combo_depth >= 2`) or
/// skip requests never exceed `MAX_COMBO_SUMMON_MS` (`600 ms`).
#[must_use]
pub const fn compress_summon_duration_ms(base_ms: u32, combo_depth: u8, skip: bool) -> u32 {
    if skip {
        let fast = base_ms / 4;
        if fast > MAX_COMBO_SUMMON_MS {
            MAX_COMBO_SUMMON_MS
        } else {
            fast
        }
    } else if combo_depth >= 2 {
        let div = combo_depth as u32;
        let scaled = base_ms / div;
        if scaled > MAX_COMBO_SUMMON_MS {
            MAX_COMBO_SUMMON_MS
        } else {
            scaled
        }
    } else {
        base_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subgame_depth_and_life_halving_respect_cr727() {
        let mut stack = SubgameDepthStackModel::new(10);
        assert_eq!(stack.max_depth(), MAX_SUBGAME_DEPTH);
        for expected in 1..=MAX_SUBGAME_DEPTH {
            assert_eq!(stack.enter(), Some(expected));
        }
        assert_eq!(stack.enter(), None);
        assert_eq!(stack.unwind(), 3);
        assert_eq!(stack.unwind(), 2);
        assert_eq!(stack.unwind(), 1);
        assert_eq!(stack.unwind(), 0);
        assert_eq!(stack.unwind(), 0);

        assert_eq!(subgame_life_loss_rounded_up(1), 1);
        assert_eq!(halve_life_rounded_up(1), 0);
        assert_eq!(halve_life_rounded_up(5), 2);
        assert_eq!(halve_life_rounded_up(40), 20);
        assert_eq!(halve_life_rounded_up(-3), -3);
    }

    #[test]
    fn currency_wars_ledger_conserves_gold_and_star_weight() {
        let mut ledger = CurrencyWarsLedgerModel::new(25, 100);
        let initial = ledger.total_gold();
        assert!(ledger.buy_unit(0, 3));
        assert!(ledger.buy_unit(0, 3));
        assert!(ledger.buy_unit(0, 3));
        assert_eq!(ledger.weighted_units(0), Some(3));
        assert!(ledger.merge_tier1_to_tier2(0));
        assert_eq!(ledger.weighted_units(0), Some(3));
        assert!(ledger.pay_interest(1, CW_DEFAULT_INTEREST_CAP) > 0);
        assert!(ledger.escrow_bid(2, 10));
        assert!(ledger.settle_escrow_to_bank());
        assert_eq!(ledger.total_gold(), initial);
    }

    #[test]
    fn betrayal_loot_conserves_gold_and_hides_secrets() {
        let model = BetrayalLootModel::new(200, [10, 20, 30, 40], 2, 50, [11, 22, 33, 44]);
        let altered = BetrayalLootModel::new(200, [10, 20, 30, 40], 3, 60, [11, 99, 88, 77]);
        assert_eq!(
            model.project_for_viewer(Some(0)),
            altered.project_for_viewer(Some(0))
        );
        assert_eq!(
            model.project_for_viewer(None),
            altered.project_for_viewer(None)
        );
        assert_eq!(model.project_for_viewer(Some(2)).own_heist_pct, Some(50));

        let mut active = model;
        let initial = active.total_gold();
        assert_eq!(active.trigger_heist(), Some(100));
        assert_eq!(active.trigger_heist(), None);
        assert_eq!(active.total_gold(), initial);
        assert_eq!(active.project_for_viewer(None).revealed_betrayer, Some(2));
    }

    #[test]
    fn holo_hitbox_and_combo_compression_bounds() {
        assert_eq!(clamp_holo_hitbox_mm(0), MIN_HOLO_HITBOX_MM);
        assert_eq!(clamp_holo_hitbox_mm(1_200), 1_200);
        assert_eq!(clamp_holo_hitbox_mm(u32::MAX), MAX_HOLO_HITBOX_MM);

        assert_eq!(
            compress_summon_duration_ms(DEFAULT_BASE_SUMMON_MS, 1, false),
            DEFAULT_BASE_SUMMON_MS
        );
        assert!(compress_summon_duration_ms(DEFAULT_BASE_SUMMON_MS, 2, false) <= 600);
        assert!(compress_summon_duration_ms(DEFAULT_BASE_SUMMON_MS, 1, true) <= 600);
        assert!(compress_summon_duration_ms(u32::MAX, 5, false) <= MAX_COMBO_SUMMON_MS);
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(8)]
    fn verify_subgame_depth_and_life_halving_bounds() {
        let req_max: u8 = kani::any();
        let life: i32 = kani::any();

        let mut stack = SubgameDepthStackModel::new(req_max);
        assert!(stack.max_depth() <= MAX_SUBGAME_DEPTH);
        assert_eq!(stack.depth(), 0);

        let mut entered = 0u8;
        while entered < MAX_SUBGAME_DEPTH {
            let res = stack.enter();
            if entered < stack.max_depth() {
                assert_eq!(res, Some(entered + 1));
            } else {
                assert_eq!(res, None);
            }
            assert!(stack.depth() <= stack.max_depth());
            entered += 1;
        }
        // Strictly blocks depth beyond max_depth.
        assert_eq!(stack.enter(), None);
        assert!(stack.depth() <= MAX_SUBGAME_DEPTH);

        let start_depth = stack.depth();
        let after_unwind = stack.unwind();
        if start_depth == 0 {
            assert_eq!(after_unwind, 0);
        } else {
            assert_eq!(after_unwind, start_depth - 1);
        }

        // CR 727.4 rounded-up life loss conservation and bounds across all i32.
        let loss = subgame_life_loss_rounded_up(life);
        let remaining = halve_life_rounded_up(life);
        assert_eq!(i64::from(loss) + i64::from(remaining), i64::from(life));
        if life <= 0 {
            assert_eq!(loss, 0);
            assert_eq!(remaining, life);
        } else {
            let loss64 = i64::from(loss);
            let life64 = i64::from(life);
            assert!(loss >= 1);
            assert!(remaining >= 0);
            assert!(remaining <= life);
            assert!(2 * loss64 >= life64);
            assert!(2 * loss64 <= life64 + 1);
        }
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn verify_currency_wars_ledger_conservation() {
        let w0 = u32::from(kani::any::<u16>());
        let w1 = u32::from(kani::any::<u16>());
        let bank = u32::from(kani::any::<u16>());
        let cost = u32::from(kani::any::<u8>());
        let refund = u32::from(kani::any::<u8>());
        let bid = u32::from(kani::any::<u8>());
        let seat = (kani::any::<u8>() as usize) & (FV6_POD_SEATS - 1);

        let mut ledger = CurrencyWarsLedgerModel {
            wallets: [w0, w1, 20, 30],
            shop_bank: bank,
            escrow: 0,
            tier1_units: [3, 1, 0, 0],
            tier2_units: [0, 0, 0, 0],
            tier3_units: [0, 0, 0, 0],
        };
        let initial_gold = ledger.total_gold();
        let initial_weight = ledger.weighted_units(seat).unwrap();

        let _ = ledger.buy_unit(seat, cost);
        assert_eq!(ledger.total_gold(), initial_gold);

        let _ = ledger.sell_unit(seat, refund);
        assert_eq!(ledger.total_gold(), initial_gold);

        let payout = ledger.pay_interest(seat, CW_DEFAULT_INTEREST_CAP);
        assert!(payout <= CW_DEFAULT_INTEREST_CAP);
        assert_eq!(ledger.total_gold(), initial_gold);

        let _ = ledger.escrow_bid(seat, bid);
        assert_eq!(ledger.total_gold(), initial_gold);
        assert!(ledger.settle_escrow_to_bank());
        assert_eq!(ledger.escrow, 0);
        assert_eq!(ledger.total_gold(), initial_gold);

        // Star-merge preserves weighted unit count (3 * T1 == 1 * T2).
        let before_merge = ledger.weighted_units(seat).unwrap();
        let merged = ledger.merge_tier1_to_tier2(seat);
        let after_merge = ledger.weighted_units(seat).unwrap();
        assert_eq!(after_merge, before_merge);
        if !merged {
            assert_eq!(after_merge, before_merge);
        }
        // Buy/sell only shift weighted units; merge itself is strictly invariant.
        let _ = initial_weight;
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn verify_betrayal_loot_conservation_and_redaction() {
        let vault: u32 = kani::any();
        let g0 = u32::from(kani::any::<u16>());
        let g1 = u32::from(kani::any::<u16>());
        let g2 = u32::from(kani::any::<u16>());
        let g3 = u32::from(kani::any::<u16>());
        let betrayer_a = kani::any::<u8>() & ((FV6_POD_SEATS - 1) as u8);
        let betrayer_b = kani::any::<u8>() & ((FV6_POD_SEATS - 1) as u8);
        let pct_a: u8 = kani::any();
        let pct_b: u8 = kani::any();
        let tok0: u64 = kani::any();
        let tok_other: u64 = kani::any();

        let bounded_pct = clamp_heist_pct(pct_a);
        assert!(bounded_pct >= BETRAYAL_MIN_HEIST_PCT);
        assert!(bounded_pct <= BETRAYAL_MAX_HEIST_PCT);

        let mut model_a = BetrayalLootModel::new(
            vault,
            [g0, g1, g2, g3],
            betrayer_a,
            pct_a,
            [tok0, 10, 20, 30],
        );
        let model_b = BetrayalLootModel::new(
            vault,
            [g0, g1, g2, g3],
            betrayer_b,
            pct_b,
            [tok0, tok_other, tok_other, tok_other],
        );

        // Pre-reveal non-interference for spectators (elementwise to avoid memcmp unwind).
        let spec_a = model_a.project_for_viewer(None);
        let spec_b = model_b.project_for_viewer(None);
        assert_eq!(spec_a.public_vault, spec_b.public_vault);
        assert_eq!(spec_a.triggered, spec_b.triggered);
        assert_eq!(spec_a.revealed_betrayer, None);
        assert_eq!(spec_b.revealed_betrayer, None);
        assert_eq!(spec_a.own_secret_token, None);
        assert_eq!(spec_b.own_secret_token, None);
        assert_eq!(spec_a.own_heist_pct, None);
        assert_eq!(spec_b.own_heist_pct, None);
        let mut i = 0;
        while i < FV6_POD_SEATS {
            assert_eq!(spec_a.public_seat_gold[i], spec_b.public_seat_gold[i]);
            i += 1;
        }

        // Seat 0 cannot infer betrayer identity or other tokens when seat 0 is loyal in both worlds.
        if betrayer_a != 0 && betrayer_b != 0 {
            let p0_a = model_a.project_for_viewer(Some(0));
            let p0_b = model_b.project_for_viewer(Some(0));
            assert_eq!(p0_a.public_vault, p0_b.public_vault);
            assert_eq!(p0_a.triggered, p0_b.triggered);
            assert_eq!(p0_a.revealed_betrayer, p0_b.revealed_betrayer);
            assert_eq!(p0_a.own_secret_token, p0_b.own_secret_token);
            assert_eq!(p0_a.own_heist_pct, None);
            assert_eq!(p0_b.own_heist_pct, None);
            let mut j = 0;
            while j < FV6_POD_SEATS {
                assert_eq!(p0_a.public_seat_gold[j], p0_b.public_seat_gold[j]);
                j += 1;
            }
        }

        // Vault heist strictly conserves total gold and is one-shot.
        let initial_total = model_a.total_gold();
        let stolen = model_a.trigger_heist();
        assert_eq!(model_a.total_gold(), initial_total);
        assert!(stolen.is_some());
        let s = stolen.unwrap();
        assert!(s <= vault);
        assert_eq!(model_a.trigger_heist(), None);
        assert_eq!(model_a.total_gold(), initial_total);
        assert_eq!(
            model_a.project_for_viewer(None).revealed_betrayer,
            Some(betrayer_a)
        );
    }

    #[kani::proof]
    fn verify_holo_hitbox_floor_and_combo_compression() {
        let raw_a: u32 = kani::any();
        let raw_b: u32 = kani::any();
        let base_ms: u32 = kani::any();
        let combo_a: u8 = kani::any();
        let combo_b: u8 = kani::any();
        let skip: bool = kani::any();

        // Hitbox floor/ceiling, idempotency, and monotonicity across all u32.
        let h_a = clamp_holo_hitbox_mm(raw_a);
        let h_b = clamp_holo_hitbox_mm(raw_b);
        assert!(h_a >= MIN_HOLO_HITBOX_MM);
        assert!(h_a <= MAX_HOLO_HITBOX_MM);
        assert_eq!(clamp_holo_hitbox_mm(h_a), h_a);
        if raw_a <= raw_b {
            assert!(h_a <= h_b);
        } else {
            assert!(h_a >= h_b);
        }

        // Combo-storm / skip compression strictly obeys the 600 ms ceiling and stays contractive.
        let d_a = compress_summon_duration_ms(base_ms, combo_a, skip);
        assert!(d_a <= base_ms);
        if skip || combo_a >= 2 {
            assert!(d_a <= MAX_COMBO_SUMMON_MS);
            let d_a2 = compress_summon_duration_ms(d_a, combo_a, skip);
            assert!(d_a2 <= d_a);
            assert!(d_a2 <= MAX_COMBO_SUMMON_MS);
        }

        // Monotone non-increasing in combo depth when depth >= 2 and skip is constant.
        if !skip && combo_a >= 2 && combo_b >= combo_a {
            let d_b = compress_summon_duration_ms(base_ms, combo_b, false);
            assert!(d_b <= d_a);
            assert!(d_b <= MAX_COMBO_SUMMON_MS);
        }
    }
}
