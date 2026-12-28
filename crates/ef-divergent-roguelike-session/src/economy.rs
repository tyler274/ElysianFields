//! Curios, Weighted Curios, Run Deck Cards, and strict integer-only Currency Wars economy ledger.

use std::collections::BTreeMap;

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::blessings::{DuelModifier, HsrPath};
use crate::error::RunError;
use crate::rng::RunRng;

/// Base price to upgrade a card at a Curio Shop.
pub const BASE_UPGRADE_PRICE: u64 = 60;

/// Base price to remove a card at a Curio Shop.
pub const BASE_REMOVAL_PRICE: u64 = 75;

/// Price increment per prior card removal for that player.
pub const REMOVAL_PRICE_STEP: u64 = 25;

/// Base cost to reroll a 3-pick Blessing draft.
pub const BASE_BLESSING_REROLL_COST: u64 = 35;

/// Maximum base interest accrued per checkpoint before curio multipliers.
pub const BASE_MAX_INTEREST: u64 = 50;

/// Polarity classification for Curios.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurioPolarity {
    /// Strictly beneficial Curio.
    Positive,
    /// Negative or chaotic drawback Curio.
    Negative,
    /// Weighted risk-reward Curio trading drawbacks for amplified upside.
    Weighted,
}

/// Static definition of a Curio carried by a player seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurioDef {
    /// Stable identifier.
    pub id: String,
    /// Display title.
    pub name: String,
    /// Polarity classification.
    pub polarity: CurioPolarity,
    /// Short gameplay summary.
    pub summary: String,
    /// Shop purchase price in Cosmic Fragments.
    pub price: u64,
    /// Immediate Cosmic Fragment adjustment granted/taken when acquired.
    pub fragment_delta_on_pick: i64,
    /// Additional interest rate in basis points (e.g. `1000` = +10%).
    pub interest_bps: u32,
    /// Shop discount in basis points (capped at 5000 when combined).
    pub shop_discount_bps: u32,
    /// Tax rate in basis points levied on rewards (negative/chaotic curios).
    pub tax_bps: u32,
    /// Passive combat/economy modifier.
    pub duel_mod: DuelModifier,
    /// Whether this curio is chaotic/fragile under loss conditions.
    pub fragile: bool,
}

/// Returns the built-in catalog of 12 Curios (Positive, Negative/chaotic, and Weighted).
#[must_use]
pub fn curio_catalog() -> Vec<CurioDef> {
    vec![
        CurioDef {
            id: "curio_laurel_crown".to_owned(),
            name: "Laurel Crown of Planar Shifts".to_owned(),
            polarity: CurioPolarity::Positive,
            summary: "Steady defense and bonus Cosmic Fragments on clear.".to_owned(),
            price: 120,
            fragment_delta_on_pick: 0,
            interest_bps: 0,
            shop_discount_bps: 0,
            tax_bps: 0,
            duel_mod: DuelModifier {
                shield_bonus: 5,
                fragment_bonus_pct: 10,
                ..DuelModifier::default()
            },
            fragile: false,
        },
        CurioDef {
            id: "curio_gilded_abacus".to_owned(),
            name: "Gilded IPC Abacus".to_owned(),
            polarity: CurioPolarity::Positive,
            summary: "Increases checkpoint interest (+5%) and grants 10% shop discount.".to_owned(),
            price: 140,
            fragment_delta_on_pick: 25,
            interest_bps: 500,
            shop_discount_bps: 1000,
            tax_bps: 0,
            duel_mod: DuelModifier {
                fragment_bonus_pct: 15,
                ..DuelModifier::default()
            },
            fragile: false,
        },
        CurioDef {
            id: "curio_doctor_robe".to_owned(),
            name: "Doctor of Chaos Robe".to_owned(),
            polarity: CurioPolarity::Positive,
            summary: "Boosts card draw velocity and reduces enemy effective HP.".to_owned(),
            price: 130,
            fragment_delta_on_pick: 0,
            interest_bps: 0,
            shop_discount_bps: 0,
            tax_bps: 0,
            duel_mod: DuelModifier {
                damage_bonus: 4,
                draw_bonus: 3,
                enemy_hp_reduction_pct: 5,
                ..DuelModifier::default()
            },
            fragile: false,
        },
        CurioDef {
            id: "curio_amber_chalice".to_owned(),
            name: "Preservation Amber Chalice".to_owned(),
            polarity: CurioPolarity::Positive,
            summary: "Grants shielding and post-battle healing.".to_owned(),
            price: 110,
            fragment_delta_on_pick: 0,
            interest_bps: 0,
            shop_discount_bps: 0,
            tax_bps: 0,
            duel_mod: DuelModifier {
                shield_bonus: 6,
                heal_bonus: 6,
                ..DuelModifier::default()
            },
            fragile: false,
        },
        CurioDef {
            id: "curio_society_ticket".to_owned(),
            name: "Genius Society Ticket".to_owned(),
            polarity: CurioPolarity::Positive,
            summary: "Reduces Curio Shop prices by 20%.".to_owned(),
            price: 150,
            fragment_delta_on_pick: 0,
            interest_bps: 0,
            shop_discount_bps: 2000,
            tax_bps: 0,
            duel_mod: DuelModifier {
                draw_bonus: 2,
                ..DuelModifier::default()
            },
            fragile: false,
        },
        CurioDef {
            id: "curio_cosmic_prism".to_owned(),
            name: "Astral Resonance Prism".to_owned(),
            polarity: CurioPolarity::Positive,
            summary: "Adds flat combat damage and softens bosses.".to_owned(),
            price: 145,
            fragment_delta_on_pick: 0,
            interest_bps: 0,
            shop_discount_bps: 0,
            tax_bps: 0,
            duel_mod: DuelModifier {
                damage_bonus: 7,
                enemy_hp_reduction_pct: 6,
                ..DuelModifier::default()
            },
            fragile: false,
        },
        CurioDef {
            id: "curio_cuckoo_clock".to_owned(),
            name: "Cuckoo Clock".to_owned(),
            polarity: CurioPolarity::Negative,
            summary: "Chaotic tax: levies 10% tax on earned Cosmic Fragments.".to_owned(),
            price: 0,
            fragment_delta_on_pick: 0,
            interest_bps: 0,
            shop_discount_bps: 0,
            tax_bps: 1000,
            duel_mod: DuelModifier {
                damage_bonus: -2,
                ..DuelModifier::default()
            },
            fragile: true,
        },
        CurioDef {
            id: "curio_rotten_cog".to_owned(),
            name: "Rotten Mechanical Cog".to_owned(),
            polarity: CurioPolarity::Negative,
            summary: "Reduces fragment yield and mildly dulls combat output.".to_owned(),
            price: 0,
            fragment_delta_on_pick: -15,
            interest_bps: 0,
            shop_discount_bps: 0,
            tax_bps: 500,
            duel_mod: DuelModifier {
                damage_bonus: -1,
                shield_bonus: -2,
                ..DuelModifier::default()
            },
            fragile: true,
        },
        CurioDef {
            id: "curio_insect_web".to_owned(),
            name: "Insect Web".to_owned(),
            polarity: CurioPolarity::Negative,
            summary: "Saps recovery while boosting desperate attack power.".to_owned(),
            price: 0,
            fragment_delta_on_pick: 0,
            interest_bps: 0,
            shop_discount_bps: 0,
            tax_bps: 0,
            duel_mod: DuelModifier {
                damage_bonus: 3,
                heal_bonus: -4,
                ..DuelModifier::default()
            },
            fragile: true,
        },
        CurioDef {
            id: "curio_rubert_empire_piston".to_owned(),
            name: "Rubert Empire Piston".to_owned(),
            polarity: CurioPolarity::Weighted,
            summary: "Weighted Relic: massive damage (+14) and +20% yield, but levies 12% tax."
                .to_owned(),
            price: 180,
            fragment_delta_on_pick: 40,
            interest_bps: 500,
            shop_discount_bps: 0,
            tax_bps: 1200,
            duel_mod: DuelModifier {
                damage_bonus: 14,
                enemy_hp_reduction_pct: 10,
                fragment_bonus_pct: 20,
                ..DuelModifier::default()
            },
            fragile: true,
        },
        CurioDef {
            id: "curio_ambergris_cheese".to_owned(),
            name: "Ambergris Cheese".to_owned(),
            polarity: CurioPolarity::Weighted,
            summary: "Weighted Relic: strong healing and shields at the cost of a 5% reward tax."
                .to_owned(),
            price: 135,
            fragment_delta_on_pick: 20,
            interest_bps: 0,
            shop_discount_bps: 0,
            tax_bps: 500,
            duel_mod: DuelModifier {
                shield_bonus: 8,
                heal_bonus: 8,
                ..DuelModifier::default()
            },
            fragile: false,
        },
        CurioDef {
            id: "curio_iou_dispenser".to_owned(),
            name: "Angel-type I.O.U. Dispenser".to_owned(),
            polarity: CurioPolarity::Weighted,
            summary: "Weighted Relic: immediate +100 Cosmic Fragments with a 15% reward tax."
                .to_owned(),
            price: 90,
            fragment_delta_on_pick: 100,
            interest_bps: 0,
            shop_discount_bps: 0,
            tax_bps: 1500,
            duel_mod: DuelModifier::default(),
            fragile: true,
        },
    ]
}

/// Finds a curio by its catalog ID.
#[must_use]
pub fn curio_by_id(id: &str) -> Option<CurioDef> {
    curio_catalog().into_iter().find(|c| c.id == id)
}

/// Lifecycle hook at which a Curio's risk/reward trade-off is evaluated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurioTriggerEvent {
    /// Curio acquired from a shop, vault, or occurrence.
    OnPickup,
    /// Combat node begins.
    OnCombatStart,
    /// Cosmic Fragments are awarded after clearing a node.
    OnRewardPayout,
    /// Player visits a Curio Shop.
    OnShopVisit,
    /// Checkpoint interest accrues at a vault or act boss.
    OnCheckpoint,
}

/// Deterministic boon-vs-downside audit produced when a Curio triggers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurioTriggerOutcome {
    /// Triggering curio catalog ID.
    pub curio_id: String,
    /// Triggering curio polarity.
    pub polarity: CurioPolarity,
    /// Event that evaluated this curio.
    pub event: CurioTriggerEvent,
    /// Net Cosmic Fragments yielded (negative only on pickup penalty).
    pub net_fragments: i64,
    /// Cosmic Fragments deducted as reward tax (integer bps, never negative).
    pub tax_fragments: u64,
    /// Interest rate bonus in basis points (checkpoint event).
    pub interest_bps: u32,
    /// Shop discount in basis points (shop visit event).
    pub shop_discount_bps: u32,
    /// Active duel modifier contributed on combat start.
    pub duel_modifier: DuelModifier,
    /// Whether this curio carries fragile loss risk.
    pub is_fragile: bool,
    /// Pure-ASCII boon summary.
    pub boon_summary: String,
    /// Pure-ASCII downside summary.
    pub downside_summary: String,
}

/// Evaluates a Curio's integer risk/reward trigger for `event` without mutating state.
#[must_use]
pub fn evaluate_curio_trigger(
    curio: &CurioDef,
    event: CurioTriggerEvent,
    gross_fragments: u64,
) -> CurioTriggerOutcome {
    let mut net_fragments = 0_i64;
    let mut tax_fragments = 0_u64;
    let mut interest_bps = 0_u32;
    let mut shop_discount_bps = 0_u32;
    let mut duel_modifier = DuelModifier::default();

    match event {
        CurioTriggerEvent::OnPickup => {
            net_fragments = curio.fragment_delta_on_pick;
        }
        CurioTriggerEvent::OnCombatStart => {
            duel_modifier = curio.duel_mod;
        }
        CurioTriggerEvent::OnRewardPayout => {
            let clamped_bps = u128::from(curio.tax_bps.min(9_000));
            let tax_u128 = (u128::from(gross_fragments) * clamped_bps) / 10_000;
            let tax = u64::try_from(tax_u128).unwrap_or(gross_fragments);
            tax_fragments = tax;
            let net = gross_fragments.saturating_sub(tax);
            net_fragments = i64::try_from(net).unwrap_or(i64::MAX);
        }
        CurioTriggerEvent::OnShopVisit => {
            shop_discount_bps = curio.shop_discount_bps.min(5_000);
        }
        CurioTriggerEvent::OnCheckpoint => {
            interest_bps = curio.interest_bps;
        }
    }

    let boon_summary = match curio.polarity {
        CurioPolarity::Positive => format!(
            "Boon: +{} frags on pick, +{} bps interest, {} bps shop discount.",
            curio.fragment_delta_on_pick.max(0),
            curio.interest_bps,
            curio.shop_discount_bps
        ),
        CurioPolarity::Negative => {
            if curio.duel_mod.damage_bonus > 0 {
                format!(
                    "Boon: +{} desperate damage bonus.",
                    curio.duel_mod.damage_bonus
                )
            } else {
                "Boon: unlocks chaotic event risk path.".to_owned()
            }
        }
        CurioPolarity::Weighted => format!(
            "Weighted Boon: +{} frags on pick, +{} DMG, +{} SHD, +{} HEL.",
            curio.fragment_delta_on_pick.max(0),
            curio.duel_mod.damage_bonus,
            curio.duel_mod.shield_bonus,
            curio.duel_mod.heal_bonus
        ),
    };

    let downside_summary = if curio.tax_bps > 0 || curio.fragment_delta_on_pick < 0 || curio.fragile
    {
        format!(
            "Risk: {} bps reward tax, {} pickup penalty, fragile={}.",
            curio.tax_bps,
            curio.fragment_delta_on_pick.min(0),
            curio.fragile
        )
    } else {
        format!("Cost: {} fragments in shop.", curio.price)
    };

    CurioTriggerOutcome {
        curio_id: curio.id.clone(),
        polarity: curio.polarity,
        event,
        net_fragments,
        tax_fragments,
        interest_bps,
        shop_discount_bps,
        duel_modifier,
        is_fragile: curio.fragile,
        boon_summary,
        downside_summary,
    }
}

/// A draftable, upgradeable, and removable card inside a player's roguelike run decklist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunCard {
    /// Stable card identifier.
    pub card_id: String,
    /// Display name.
    pub name: String,
    /// Mana cost value.
    pub mana_value: u8,
    /// Abstract combat power rating used to blend deck strength into node resolution.
    pub power_rating: u16,
    /// Whether this copy has been upgraded at a Shop or Respite node.
    pub upgraded: bool,
    /// Associated HSR Path flavor/synergy tag.
    pub path_affinity: HsrPath,
    /// Purchase price when offered inside a Curio Shop card pack.
    pub shop_price: u64,
}

impl RunCard {
    /// Upgrades this card in place, increasing its power rating and prefixing `+`.
    pub fn upgrade(&mut self) -> Result<(), RunError> {
        if self.upgraded {
            return Err(RunError::CardAlreadyUpgraded {
                card_name: self.name.clone(),
            });
        }
        self.upgraded = true;
        if !self.name.ends_with('+') {
            self.name.push('+');
        }
        self.power_rating = self.power_rating.saturating_add(4);
        Ok(())
    }
}

/// Returns the starter catalog of 16 run cards across all 8 Paths.
#[must_use]
pub fn card_catalog() -> Vec<RunCard> {
    vec![
        mk_card(
            "hsr_shield_line",
            "Silvermane Shieldline",
            2,
            6,
            HsrPath::Preservation,
            50,
        ),
        mk_card(
            "hsr_amber_bulwark",
            "Amber Bulwark",
            4,
            10,
            HsrPath::Preservation,
            75,
        ),
        mk_card(
            "hsr_stellaron_flare",
            "Stellaron Flare",
            3,
            9,
            HsrPath::Destruction,
            65,
        ),
        mk_card(
            "hsr_scorched_lance",
            "Scorched Lance",
            2,
            7,
            HsrPath::Destruction,
            55,
        ),
        mk_card(
            "hsr_starfall_arrow",
            "Starfall Arrow",
            2,
            8,
            HsrPath::Hunt,
            60,
        ),
        mk_card(
            "hsr_rain_of_blades",
            "Rain of Cloud Blades",
            3,
            10,
            HsrPath::Hunt,
            75,
        ),
        mk_card(
            "hsr_orbital_proof",
            "Orbital Proof",
            3,
            8,
            HsrPath::Erudition,
            60,
        ),
        mk_card(
            "hsr_matrix_sweep",
            "Omniscia Matrix Sweep",
            5,
            13,
            HsrPath::Erudition,
            90,
        ),
        mk_card(
            "hsr_express_cadence",
            "Express Cadence",
            2,
            7,
            HsrPath::Harmony,
            55,
        ),
        mk_card(
            "hsr_festival_hymn",
            "Festival Hymn",
            3,
            9,
            HsrPath::Harmony,
            70,
        ),
        mk_card(
            "hsr_entropy_veil",
            "Entropy Veil",
            2,
            7,
            HsrPath::Nihility,
            55,
        ),
        mk_card(
            "hsr_horizon_decay",
            "Horizon Decay",
            4,
            11,
            HsrPath::Nihility,
            80,
        ),
        mk_card("hsr_lotus_mend", "Lotus Mend", 2, 6, HsrPath::Abundance, 50),
        mk_card(
            "hsr_verdant_bloom",
            "Verdant Bloom",
            3,
            9,
            HsrPath::Abundance,
            65,
        ),
        mk_card(
            "hsr_masquerade_die",
            "Masquerade Die",
            1,
            5,
            HsrPath::Elation,
            45,
        ),
        mk_card(
            "hsr_encore_roulette",
            "Encore Roulette",
            4,
            12,
            HsrPath::Elation,
            85,
        ),
    ]
}

fn mk_card(
    id: &str,
    name: &str,
    mana_value: u8,
    power_rating: u16,
    path_affinity: HsrPath,
    shop_price: u64,
) -> RunCard {
    RunCard {
        card_id: id.to_owned(),
        name: name.to_owned(),
        mana_value,
        power_rating,
        upgraded: false,
        path_affinity,
        shop_price,
    }
}

/// Builds a deterministic 10-card starter run deck for a player seat.
#[must_use]
pub fn starter_deck_for_seat(seat_index: usize) -> Vec<RunCard> {
    let catalog = card_catalog();
    let offset = (seat_index * 2) % catalog.len();
    (0..10)
        .map(|i| catalog[(offset + i) % catalog.len()].clone())
        .collect()
}

/// Card pack offered in a Curio Shop (3 selectable cards).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardPackOffer {
    /// Pack title.
    pub label: String,
    /// Selectable cards in the pack.
    pub cards: Vec<RunCard>,
    /// Whether this pack has already been drafted from.
    pub opened: bool,
}

/// Curio Shop inventory generated for a `CurioShop` node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShopInventory {
    /// Curios available for purchase.
    pub curios: Vec<CurioDef>,
    /// Card packs available for purchase and drafting.
    pub card_packs: Vec<CardPackOffer>,
    /// Current upgrade service price before discounts.
    pub upgrade_price: u64,
    /// Current base card removal price before escalation & discounts.
    pub base_removal_price: u64,
}

impl ShopInventory {
    /// Deterministically generates a shop offering from `rng`.
    pub fn generate(rng: &mut RunRng, act: u8) -> Self {
        let mut pool: Vec<CurioDef> = curio_catalog()
            .into_iter()
            .filter(|c| c.polarity != CurioPolarity::Negative)
            .collect();
        rng.shuffle(&mut pool);
        pool.truncate(3);

        let mut cards = card_catalog();
        rng.shuffle(&mut cards);
        let pack_a = CardPackOffer {
            label: format!("Act {act} Curated Pack"),
            cards: cards.iter().take(3).cloned().collect(),
            opened: false,
        };
        let pack_b = CardPackOffer {
            label: format!("Act {act} Astral Booster"),
            cards: cards.iter().skip(3).take(3).cloned().collect(),
            opened: false,
        };

        Self {
            curios: pool,
            card_packs: vec![pack_a, pack_b],
            upgrade_price: BASE_UPGRADE_PRICE + u64::from(act.saturating_sub(1)) * 10,
            base_removal_price: BASE_REMOVAL_PRICE + u64::from(act.saturating_sub(1)) * 15,
        }
    }
}

/// Controls whether players share one Cosmic Fragment pool or carry individual wallets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WalletMode {
    /// All players spend from and earn into one shared pool.
    SharedPool,
    /// Each player seat maintains its own wallet (tradable at Respite nodes).
    Individual,
}

/// Strict integer-only (`u64`) Cosmic Fragment ledger enforcing conservation and no negative balances.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrencyLedger {
    /// Shared vs individual wallet policy.
    pub mode: WalletMode,
    /// Shared pool balance when `mode == SharedPool`.
    pub shared_balance: u64,
    /// Individual balances when `mode == Individual`.
    pub player_balances: BTreeMap<PlayerId, u64>,
    /// Cumulative fragments minted (starting pool + rewards + interest + positive events).
    pub total_minted: u64,
    /// Cumulative fragments spent on purchases, upgrades, removals, and rerolls.
    pub total_spent: u64,
    /// Cumulative fragments taxed by chaotic curios or negative events.
    pub total_taxed: u64,
    /// Cumulative interest accrued across checkpoints.
    pub total_interest: u64,
}

impl CurrencyLedger {
    /// Initializes a new ledger and mints starting Cosmic Fragments.
    #[must_use]
    pub fn new(mode: WalletMode, players: &[PlayerId], starting_fragments: u64) -> Self {
        let mut player_balances = BTreeMap::new();
        let (shared_balance, total_minted) = match mode {
            WalletMode::SharedPool => {
                for &p in players {
                    player_balances.insert(p, 0);
                }
                (starting_fragments, starting_fragments)
            }
            WalletMode::Individual => {
                let mut total = 0_u64;
                for &p in players {
                    player_balances.insert(p, starting_fragments);
                    total = total.saturating_add(starting_fragments);
                }
                (0, total)
            }
        };
        Self {
            mode,
            shared_balance,
            player_balances,
            total_minted,
            total_spent: 0,
            total_taxed: 0,
            total_interest: 0,
        }
    }

    /// Returns the spendable balance accessible to `player`.
    #[must_use]
    pub fn balance_for(&self, player: PlayerId) -> u64 {
        match self.mode {
            WalletMode::SharedPool => self.shared_balance,
            WalletMode::Individual => self.player_balances.get(&player).copied().unwrap_or(0),
        }
    }

    /// Sum of all active wallet balances.
    #[must_use]
    pub fn total_wallet_balance(&self) -> u64 {
        match self.mode {
            WalletMode::SharedPool => self.shared_balance,
            WalletMode::Individual => self
                .player_balances
                .values()
                .copied()
                .fold(0_u64, u64::saturating_add),
        }
    }

    /// Credits newly minted fragments with checked overflow protection.
    pub fn mint(&mut self, player: PlayerId, amount: u64) -> Result<(), RunError> {
        let new_minted = self
            .total_minted
            .checked_add(amount)
            .ok_or(RunError::FragmentOverflow { amount })?;
        match self.mode {
            WalletMode::SharedPool => {
                let next = self
                    .shared_balance
                    .checked_add(amount)
                    .ok_or(RunError::FragmentOverflow { amount })?;
                self.shared_balance = next;
            }
            WalletMode::Individual => {
                let entry = self
                    .player_balances
                    .get_mut(&player)
                    .ok_or(RunError::UnknownPlayer { player })?;
                let next = entry
                    .checked_add(amount)
                    .ok_or(RunError::FragmentOverflow { amount })?;
                *entry = next;
            }
        }
        self.total_minted = new_minted;
        Ok(())
    }

    /// Credits a gross reward after deducting integer basis-point tax. Returns `(net, tax)`.
    pub fn mint_with_tax(
        &mut self,
        player: PlayerId,
        gross_amount: u64,
        tax_bps: u32,
    ) -> Result<(u64, u64), RunError> {
        let clamped_bps = u128::from(tax_bps.min(9_000));
        let tax_u128 = (u128::from(gross_amount) * clamped_bps) / 10_000;
        let tax = u64::try_from(tax_u128).unwrap_or(gross_amount);
        let net = gross_amount.saturating_sub(tax);
        let new_minted =
            self.total_minted
                .checked_add(gross_amount)
                .ok_or(RunError::FragmentOverflow {
                    amount: gross_amount,
                })?;
        let new_taxed = self
            .total_taxed
            .checked_add(tax)
            .ok_or(RunError::FragmentOverflow { amount: tax })?;
        match self.mode {
            WalletMode::SharedPool => {
                let next = self
                    .shared_balance
                    .checked_add(net)
                    .ok_or(RunError::FragmentOverflow { amount: net })?;
                self.shared_balance = next;
            }
            WalletMode::Individual => {
                let entry = self
                    .player_balances
                    .get_mut(&player)
                    .ok_or(RunError::UnknownPlayer { player })?;
                let next = entry
                    .checked_add(net)
                    .ok_or(RunError::FragmentOverflow { amount: net })?;
                *entry = next;
            }
        }
        self.total_minted = new_minted;
        self.total_taxed = new_taxed;
        Ok((net, tax))
    }

    /// Spends `amount` fragments from the player's accessible wallet; rejects negative balances.
    pub fn spend(&mut self, player: PlayerId, amount: u64) -> Result<(), RunError> {
        let new_spent = self
            .total_spent
            .checked_add(amount)
            .ok_or(RunError::FragmentOverflow { amount })?;
        match self.mode {
            WalletMode::SharedPool => {
                let next = self.shared_balance.checked_sub(amount).ok_or(
                    RunError::InsufficientFragments {
                        needed: amount,
                        available: self.shared_balance,
                    },
                )?;
                self.shared_balance = next;
            }
            WalletMode::Individual => {
                let entry = self
                    .player_balances
                    .get_mut(&player)
                    .ok_or(RunError::UnknownPlayer { player })?;
                let next = entry
                    .checked_sub(amount)
                    .ok_or(RunError::InsufficientFragments {
                        needed: amount,
                        available: *entry,
                    })?;
                *entry = next;
            }
        }
        self.total_spent = new_spent;
        Ok(())
    }

    /// Levies a direct tax/penalty up to available balance (clamped to balance so it never goes negative).
    pub fn deduct_tax_clamped(&mut self, player: PlayerId, amount: u64) -> Result<u64, RunError> {
        let available = self.balance_for(player);
        let actual = amount.min(available);
        let new_taxed = self
            .total_taxed
            .checked_add(actual)
            .ok_or(RunError::FragmentOverflow { amount: actual })?;
        match self.mode {
            WalletMode::SharedPool => {
                self.shared_balance -= actual;
            }
            WalletMode::Individual => {
                let entry = self
                    .player_balances
                    .get_mut(&player)
                    .ok_or(RunError::UnknownPlayer { player })?;
                *entry -= actual;
            }
        }
        self.total_taxed = new_taxed;
        Ok(actual)
    }

    /// Transfers fragments between two seats when in [`WalletMode::Individual`].
    pub fn transfer(&mut self, from: PlayerId, to: PlayerId, amount: u64) -> Result<(), RunError> {
        if self.mode != WalletMode::Individual {
            return Err(RunError::SharedWalletTransferDisallowed);
        }
        if from == to {
            return Err(RunError::SelfTransfer { player: from });
        }
        let from_balance = *self
            .player_balances
            .get(&from)
            .ok_or(RunError::UnknownPlayer { player: from })?;
        if !self.player_balances.contains_key(&to) {
            return Err(RunError::UnknownPlayer { player: to });
        }
        let next_from =
            from_balance
                .checked_sub(amount)
                .ok_or(RunError::InsufficientFragments {
                    needed: amount,
                    available: from_balance,
                })?;
        let to_balance = *self
            .player_balances
            .get(&to)
            .ok_or(RunError::UnknownPlayer { player: to })?;
        let next_to = to_balance
            .checked_add(amount)
            .ok_or(RunError::FragmentOverflow { amount })?;
        self.player_balances.insert(from, next_from);
        self.player_balances.insert(to, next_to);
        Ok(())
    }

    /// Accrues checkpoint interest (10% base + curio bonus bps, capped safely).
    pub fn accrue_interest(
        &mut self,
        player: PlayerId,
        bonus_interest_bps: u32,
    ) -> Result<u64, RunError> {
        let balance = self.balance_for(player);
        let rate_bps = 1000_u128 + u128::from(bonus_interest_bps);
        let raw_interest_u128 = (u128::from(balance) * rate_bps) / 10_000;
        let raw_interest = u64::try_from(raw_interest_u128).unwrap_or(u64::MAX);
        let max_interest = BASE_MAX_INTEREST.saturating_add(u64::from(bonus_interest_bps) / 25);
        let interest = raw_interest.min(max_interest);
        if interest > 0 {
            self.mint(player, interest)?;
            self.total_interest = self.total_interest.saturating_add(interest);
        }
        Ok(interest)
    }

    /// Verifies exact ledger conservation: `wallets + spent + taxed == minted`.
    pub fn verify_conservation(&self) -> Result<(), RunError> {
        let wallets = self.total_wallet_balance();
        let Some(accounted) = wallets
            .checked_add(self.total_spent)
            .and_then(|v| v.checked_add(self.total_taxed))
        else {
            return Err(RunError::ConservationViolated {
                wallets,
                spent: self.total_spent,
                taxed: self.total_taxed,
                minted: self.total_minted,
            });
        };
        if accounted != self.total_minted {
            return Err(RunError::ConservationViolated {
                wallets,
                spent: self.total_spent,
                taxed: self.total_taxed,
                minted: self.total_minted,
            });
        }
        Ok(())
    }
}

/// Applies basis-point shop discounts safely (capped at 50% off, minimum price 1).
#[must_use]
pub fn discounted_price(base_price: u64, discount_bps: u32) -> u64 {
    if base_price == 0 {
        return 0;
    }
    let clamped = u128::from(discount_bps.min(5_000));
    let discount_u128 = (u128::from(base_price) * clamped) / 10_000;
    let discount = u64::try_from(discount_u128).unwrap_or(base_price);
    base_price.saturating_sub(discount).max(1)
}
