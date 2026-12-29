//! Currency Wars Shop & Respite view-model with escalating removal pricing and co-op trading.

use ef_divergent_roguelike_session::{
    CurioPolarity, DivergentRunSession, HsrPath, MIN_DECK_SIZE, REMOVAL_PRICE_STEP, RunPhase,
    WalletMode, discounted_price,
};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

/// Operating mode of the Currency Wars Shop & Respite screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShopRespiteMode {
    /// Neither a Shop nor a Respite node is currently open.
    Closed,
    /// Currency Wars Curio Shop (`RunPhase::Shop`).
    Shop,
    /// Safe Respite rest & co-op trading node (`RunPhase::Respite`).
    Respite,
}

/// Purchasable Curio row inside the Curio Shop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurioOfferView {
    /// Index inside the shop's curio list.
    pub curio_index: usize,
    /// Catalog ID.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Polarity classification.
    pub polarity: CurioPolarity,
    /// Short gameplay summary.
    pub summary: String,
    /// Base catalog price.
    pub base_price: u64,
    /// Effective price after player shop discounts.
    pub effective_price: u64,
    /// Whether the active player can currently afford this curio.
    pub affordable: bool,
}

/// Card inside a purchasable shop card pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShopCardOfferView {
    /// Card index within its pack.
    pub card_index: usize,
    /// Stable card ID.
    pub card_id: String,
    /// Display name.
    pub name: String,
    /// Path affinity tag.
    pub path_affinity: HsrPath,
    /// Power rating.
    pub power_rating: u16,
    /// Base shop price.
    pub base_price: u64,
    /// Effective price after player discounts.
    pub effective_price: u64,
    /// Whether the active player can afford this card.
    pub affordable: bool,
}

/// Purchasable card pack inside the Curio Shop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardPackOfferView {
    /// Index inside the shop's pack list.
    pub pack_index: usize,
    /// Pack display label.
    pub label: String,
    /// Whether at least one card was already drafted from this pack.
    pub opened: bool,
    /// Selectable cards remaining in this pack.
    pub cards: Vec<ShopCardOfferView>,
}

/// Deck card row exposed for Upgrade / Remove services.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckCardView {
    /// Index inside the player's decklist.
    pub deck_index: usize,
    /// Card identifier.
    pub card_id: String,
    /// Display name.
    pub name: String,
    /// Path affinity tag.
    pub path_affinity: HsrPath,
    /// Current power rating.
    pub power_rating: u16,
    /// Whether this card is already upgraded.
    pub upgraded: bool,
    /// Whether Upgrade action is valid on this card.
    pub can_upgrade: bool,
    /// Whether Remove action is valid (respects `MIN_DECK_SIZE`).
    pub can_remove: bool,
}

/// Co-op Respite blessing share option.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoopBlessingShareView {
    /// Index inside the active player's blessing list.
    pub blessing_index: usize,
    /// Blessing ID.
    pub id: String,
    /// Blessing name.
    pub name: String,
    /// Blessing Path.
    pub path: HsrPath,
    /// Eligible recipient seats.
    pub recipients: Vec<PlayerId>,
}

/// Compact teammate summary for co-op sharing buttons.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeammateSummaryView {
    /// Seat ID.
    pub seat: PlayerId,
    /// Display name.
    pub name: String,
    /// Current wallet balance.
    pub fragments: u64,
    /// Current blessing count.
    pub blessing_count: usize,
}

/// Unified view-model for the Currency Wars Shop & Respite screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShopRespiteView {
    /// Active screen mode (`Closed`, `Shop`, or `Respite`).
    pub mode: ShopRespiteMode,
    /// Active seat performing purchases or respite actions.
    pub actor_seat: PlayerId,
    /// Actor display name.
    pub actor_name: String,
    /// Current wallet mode (`SharedPool` or `Individual`).
    pub wallet_mode: WalletMode,
    /// Live spendable Cosmic Fragment balance for `actor_seat`.
    pub wallet_balance: u64,
    /// Active shop discount in basis points (`0..=5000`).
    pub discount_bps: u32,
    /// Curio offers (populated in `Shop` mode).
    pub curio_offers: Vec<CurioOfferView>,
    /// Card pack offers (populated in `Shop` mode).
    pub card_pack_offers: Vec<CardPackOfferView>,
    /// Effective card upgrade price (`0` in free `Respite` mode).
    pub upgrade_price: u64,
    /// Whether `actor_seat` can afford a card upgrade.
    pub upgrade_affordable: bool,
    /// Effective card removal price including escalating surcharge (`0` in free `Respite` mode).
    pub removal_price: u64,
    /// Price that the *next* removal after this one will cost (escalating cost preview).
    pub next_removal_price: u64,
    /// Number of prior removals performed by `actor_seat`.
    pub removals_used: u32,
    /// Whether `actor_seat` can afford removal AND deck size permits removing.
    pub removal_affordable: bool,
    /// Minimum retained deck size invariant.
    pub min_deck_size: usize,
    /// Current deck cards for upgrade/remove actions.
    pub deck_cards: Vec<DeckCardView>,
    /// Current HP / max HP for respite healing preview.
    pub actor_hp: i32,
    /// Maximum HP.
    pub actor_max_hp: i32,
    /// Default respite heal button amount.
    pub respite_heal_amount: i32,
    /// Co-op blessing share rows (populated in `Respite` mode with 2+ seats).
    pub blessing_shares: Vec<CoopBlessingShareView>,
    /// Whether co-op fragment transfer buttons are active (`Individual` wallet + 2+ seats).
    pub fragment_share_enabled: bool,
    /// Eligible teammate recipients.
    pub teammates: Vec<TeammateSummaryView>,
}

impl ShopRespiteView {
    /// Projects the current Shop or Respite screen from `session`.
    #[must_use]
    pub fn from_session(session: &DivergentRunSession, actor_seat: PlayerId) -> Self {
        let mode = match session.phase() {
            RunPhase::Shop { .. } => ShopRespiteMode::Shop,
            RunPhase::Respite { .. } => ShopRespiteMode::Respite,
            _ => ShopRespiteMode::Closed,
        };
        let ledger = session.ledger();
        let wallet_balance = ledger.balance_for(actor_seat);
        let player = session.player(actor_seat);
        let (actor_name, discount_bps, removals_used, actor_hp, actor_max_hp, deck_len) =
            match player {
                Some(p) => (
                    p.name.clone(),
                    p.shop_discount_bps(),
                    p.removals_used,
                    p.hp,
                    p.max_hp,
                    p.deck.len(),
                ),
                None => (String::new(), 0, 0, 0, 0, 0),
            };
        let can_remove_any = deck_len > MIN_DECK_SIZE;

        let mut curio_offers = Vec::new();
        let mut card_pack_offers = Vec::new();
        let (upgrade_price, removal_price, next_removal_price) = match mode {
            ShopRespiteMode::Shop => {
                if let Some(shop) = session.active_shop() {
                    curio_offers = shop
                        .curios
                        .iter()
                        .enumerate()
                        .map(|(curio_index, c)| {
                            let effective_price = discounted_price(c.price, discount_bps);
                            CurioOfferView {
                                curio_index,
                                id: c.id.clone(),
                                name: c.name.clone(),
                                polarity: c.polarity,
                                summary: c.summary.clone(),
                                base_price: c.price,
                                effective_price,
                                affordable: wallet_balance >= effective_price,
                            }
                        })
                        .collect();
                    card_pack_offers = shop
                        .card_packs
                        .iter()
                        .enumerate()
                        .map(|(pack_index, pack)| CardPackOfferView {
                            pack_index,
                            label: pack.label.clone(),
                            opened: pack.opened,
                            cards: pack
                                .cards
                                .iter()
                                .enumerate()
                                .map(|(card_index, card)| {
                                    let effective_price =
                                        discounted_price(card.shop_price, discount_bps);
                                    ShopCardOfferView {
                                        card_index,
                                        card_id: card.card_id.clone(),
                                        name: card.name.clone(),
                                        path_affinity: card.path_affinity,
                                        power_rating: card.power_rating,
                                        base_price: card.shop_price,
                                        effective_price,
                                        affordable: wallet_balance >= effective_price,
                                    }
                                })
                                .collect(),
                        })
                        .collect();

                    let up = discounted_price(shop.upgrade_price, discount_bps);
                    let rem_base = shop.base_removal_price.saturating_add(
                        u64::from(removals_used).saturating_mul(REMOVAL_PRICE_STEP),
                    );
                    let next_rem_base = rem_base.saturating_add(REMOVAL_PRICE_STEP);
                    (
                        up,
                        discounted_price(rem_base, discount_bps),
                        discounted_price(next_rem_base, discount_bps),
                    )
                } else {
                    (0, 0, 0)
                }
            }
            ShopRespiteMode::Respite | ShopRespiteMode::Closed => (0, 0, 0),
        };

        let upgrade_affordable = wallet_balance >= upgrade_price;
        let removal_affordable = can_remove_any && wallet_balance >= removal_price;

        let deck_cards = player
            .map(|p| {
                p.deck
                    .iter()
                    .enumerate()
                    .map(|(deck_index, c)| DeckCardView {
                        deck_index,
                        card_id: c.card_id.clone(),
                        name: c.name.clone(),
                        path_affinity: c.path_affinity,
                        power_rating: c.power_rating,
                        upgraded: c.upgraded,
                        can_upgrade: !c.upgraded && upgrade_affordable,
                        can_remove: removal_affordable,
                    })
                    .collect()
            })
            .unwrap_or_default();

        let teammates: Vec<TeammateSummaryView> = session
            .players()
            .iter()
            .filter(|p| p.seat != actor_seat)
            .map(|p| TeammateSummaryView {
                seat: p.seat,
                name: p.name.clone(),
                fragments: ledger.balance_for(p.seat),
                blessing_count: p.blessings.len(),
            })
            .collect();
        let recipient_ids: Vec<PlayerId> = teammates.iter().map(|t| t.seat).collect();

        let blessing_shares = if mode == ShopRespiteMode::Respite && !recipient_ids.is_empty() {
            player
                .map(|p| {
                    p.blessings
                        .iter()
                        .enumerate()
                        .map(|(blessing_index, b)| CoopBlessingShareView {
                            blessing_index,
                            id: b.id.clone(),
                            name: b.name.clone(),
                            path: b.path,
                            recipients: recipient_ids.clone(),
                        })
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        let fragment_share_enabled = mode == ShopRespiteMode::Respite
            && ledger.mode == WalletMode::Individual
            && !teammates.is_empty();

        Self {
            mode,
            actor_seat,
            actor_name,
            wallet_mode: ledger.mode,
            wallet_balance,
            discount_bps,
            curio_offers,
            card_pack_offers,
            upgrade_price,
            upgrade_affordable,
            removal_price,
            next_removal_price,
            removals_used,
            removal_affordable,
            min_deck_size: MIN_DECK_SIZE,
            deck_cards,
            actor_hp,
            actor_max_hp,
            respite_heal_amount: (actor_max_hp / 3).max(8),
            blessing_shares,
            fragment_share_enabled,
            teammates,
        }
    }
}
