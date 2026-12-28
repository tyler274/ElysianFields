//! Authoritative playable Solo & 2-4p Co-op Divergent Universe run session.

use std::collections::BTreeSet;

use ef_commander_live_session::{
    CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig, SessionPhase,
};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::blessings::{
    BlessingDef, BlessingDraftOffer, DivergentEquation, DuelModifier, HsrPath, PathResonance,
    blessing_catalog, evaluate_active_equations, evaluate_path_resonances,
};
use crate::economy::{
    BASE_BLESSING_REROLL_COST, CurioDef, CurioPolarity, CurrencyLedger, REMOVAL_PRICE_STEP,
    RunCard, ShopInventory, WalletMode, curio_by_id, curio_catalog, discounted_price,
    starter_deck_for_seat,
};
use crate::error::RunError;
use crate::occurrences::occurrence_by_id;
use crate::rng::{RunRng, derive_seed, digest_bytes};
use crate::star_map::{
    DEFAULT_REGULAR_FLOORS, NodeId, NodeKind, StarMap, StarMapGenerator, StarNode,
};

/// Minimum number of players in a Divergent Universe run.
pub const MIN_PLAYERS: usize = 1;

/// Maximum number of players in a Divergent Universe run.
pub const MAX_PLAYERS: usize = 4;

/// Minimum deck size retained when removing cards at a Shop, Respite, or Occurrence.
pub const MIN_DECK_SIZE: usize = 5;

/// Default starting Cosmic Fragments per run (or per player in `Individual` mode).
pub const DEFAULT_STARTING_FRAGMENTS: u64 = 120;

/// Default starting HP per player seat.
pub const DEFAULT_STARTING_HP: i32 = 40;

/// Default bot-step budget for node duel execution via `ef-commander-live-session`.
pub const DEFAULT_MAX_DUEL_BOT_STEPS: usize = 120;

/// Hard cap on retained action log entries to bound memory against repeated non-advancing calls.
const MAX_ACTION_LOG_ENTRIES: usize = 4_096;

/// Per-player state within a [`DivergentRunSession`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerSeat {
    /// Player identifier.
    pub seat: PlayerId,
    /// Display name.
    pub name: String,
    /// Preconstructed Commander deck blueprint paired with live duels.
    pub deck_id: DeckId,
    /// Mutable roguelike decklist (drafted, upgraded, and pruned across the run).
    pub deck: Vec<RunCard>,
    /// Current HP.
    pub hp: i32,
    /// Maximum HP.
    pub max_hp: i32,
    /// Collected Path Blessings.
    pub blessings: Vec<BlessingDef>,
    /// Collected Curios (positive, negative/chaotic, and weighted).
    pub curios: Vec<CurioDef>,
    /// Number of card removals completed by this player (scales shop removal pricing).
    pub removals_used: u32,
    /// Number of card upgrades completed by this player.
    pub upgrades_used: u32,
}

impl PlayerSeat {
    /// Aggregates passive modifiers from blessings, resonances, equations, and curios.
    #[must_use]
    pub fn aggregated_modifier(&self) -> DuelModifier {
        let mut total = DuelModifier::default();
        for b in &self.blessings {
            total = total.combine(b.modifier);
        }
        for r in evaluate_path_resonances(&self.blessings) {
            total = total.combine(r.modifier);
        }
        for eq in evaluate_active_equations(&self.blessings) {
            total = total.combine(eq.modifier);
        }
        for c in &self.curios {
            total = total.combine(c.duel_mod);
        }
        total
    }

    /// Total bonus interest rate in basis points granted by carried curios.
    #[must_use]
    pub fn bonus_interest_bps(&self) -> u32 {
        self.curios
            .iter()
            .fold(0_u32, |acc, c| acc.saturating_add(c.interest_bps))
    }

    /// Total shop discount in basis points granted by carried curios.
    #[must_use]
    pub fn shop_discount_bps(&self) -> u32 {
        self.curios
            .iter()
            .fold(0_u32, |acc, c| acc.saturating_add(c.shop_discount_bps))
            .min(5_000)
    }

    /// Total fragment tax rate in basis points imposed by chaotic/weighted curios.
    #[must_use]
    pub fn tax_bps(&self) -> u32 {
        self.curios
            .iter()
            .fold(0_u32, |acc, c| acc.saturating_add(c.tax_bps))
            .min(9_000)
    }

    /// Average power rating of cards currently in this seat's roguelike decklist.
    #[must_use]
    pub fn deck_power_score(&self) -> i32 {
        let sum: u32 = self.deck.iter().map(|c| u32::from(c.power_rating)).sum();
        let count = u32::try_from(self.deck.len().max(1)).unwrap_or(1);
        i32::try_from(sum / count).unwrap_or(i32::MAX)
    }
}

/// Configuration for launching a solo or 2-4 player co-op [`DivergentRunSession`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunConfig {
    /// Deterministic root seed.
    pub seed: u64,
    /// Participating player seats (`1..=4`).
    pub players: Vec<(PlayerId, String, DeckId)>,
    /// Shared pool or individual wallet mode.
    pub wallet_mode: WalletMode,
    /// Regular encounter floors per Act (`6..=8`).
    pub regular_floors_per_act: usize,
    /// Starting Cosmic Fragments (shared total or per player depending on `wallet_mode`).
    pub starting_fragments: u64,
    /// Starting and maximum HP per player seat.
    pub starting_hp: i32,
}

impl RunConfig {
    /// Builds a standard solo run configuration.
    #[must_use]
    pub fn solo(seed: u64, deck_id: DeckId) -> Self {
        Self {
            seed,
            players: vec![(PlayerId(1), "Trailblazer".to_owned(), deck_id)],
            wallet_mode: WalletMode::SharedPool,
            regular_floors_per_act: DEFAULT_REGULAR_FLOORS,
            starting_fragments: DEFAULT_STARTING_FRAGMENTS,
            starting_hp: DEFAULT_STARTING_HP,
        }
    }

    /// Builds a standard 2-4p co-op run configuration.
    #[must_use]
    pub fn coop(
        seed: u64,
        players: Vec<(PlayerId, String, DeckId)>,
        wallet_mode: WalletMode,
    ) -> Self {
        Self {
            seed,
            players,
            wallet_mode,
            regular_floors_per_act: DEFAULT_REGULAR_FLOORS,
            starting_fragments: DEFAULT_STARTING_FRAGMENTS,
            starting_hp: DEFAULT_STARTING_HP,
        }
    }
}

/// Lifecycle phase of a [`DivergentRunSession`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunPhase {
    /// Party is choosing the next reachable node on the current Act's star-map.
    MapSelection,
    /// Party is engaged in a combat, elite, or act-boss node duel.
    InCombat {
        /// Active encounter node ID.
        node: NodeId,
    },
    /// Party must resolve a 3-pick Path Blessing draft (with optional reroll).
    BlessingDraft {
        /// Seat currently drafting (or primary seat in solo).
        player: PlayerId,
    },
    /// Party must select one branching risk/reward choice for an Occurrence.
    OccurrenceChoice {
        /// Active occurrence node ID.
        node: NodeId,
        /// Catalog ID of the active occurrence.
        occurrence_id: String,
    },
    /// Party is browsing a Currency Wars Curio Shop.
    Shop {
        /// Active shop node ID.
        node: NodeId,
    },
    /// Party is resting at a Respite node (heal/upgrade/remove/co-op trade).
    Respite {
        /// Active respite node ID.
        node: NodeId,
    },
    /// Party is claiming a Reward Vault.
    RewardVault {
        /// Active vault node ID.
        node: NodeId,
    },
    /// Act 3 boss cleared - complete run victory.
    Victory,
    /// Party wiped - run defeated.
    Defeat,
}

/// Structured outcome emitted by [`DivergentRunSession::resolve_node_duel`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuelResolution {
    /// Node that was fought.
    pub node: NodeId,
    /// Whether the party won the encounter.
    pub won: bool,
    /// Turns simulated inside `ef-commander-live-session`.
    pub turns_played: u32,
    /// Bot actions executed inside `ef-commander-live-session`.
    pub bot_steps: usize,
    /// Replay digest emitted by the live Commander session.
    pub duel_digest: u64,
    /// Winning seat inside the live Commander match, if decided within step budget.
    pub commander_winner: Option<PlayerId>,
    /// Co-op scaled enemy effective HP after applying Divergent modifiers.
    pub enemy_effective_hp: i32,
    /// Damage taken by party seats during this encounter.
    pub player_damage_taken: i32,
    /// Net Cosmic Fragments credited after taxes.
    pub fragments_earned: u64,
    /// Cosmic Fragments levied by chaotic/weighted Curio taxes.
    pub fragments_taxed: u64,
    /// Names of newly or currently unlocked Path Resonances.
    pub active_resonances: Vec<String>,
    /// Names of currently active Dual-Path Divergent Equations.
    pub active_equations: Vec<String>,
    /// Human-readable combat summary.
    pub summary: String,
}

/// Result of picking a Blessing from a 3-pick draft offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlessingPickOutcome {
    /// Blessing added to the player's collection.
    pub picked: BlessingDef,
    /// All active Path Resonances after the pick.
    pub resonances: Vec<PathResonance>,
    /// All active Dual-Path Divergent Equations after the pick.
    pub equations: Vec<DivergentEquation>,
}

/// Result of resolving an Occurrence branching choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OccurrenceOutcome {
    /// Occurrence ID resolved.
    pub occurrence_id: String,
    /// Chosen option ID.
    pub choice_id: String,
    /// Net Cosmic Fragments gained (0 if paid/taxed).
    pub fragments_gained: u64,
    /// Cosmic Fragments deducted/taxed.
    pub fragments_taxed: u64,
    /// HP change applied to the acting seat.
    pub hp_delta: i32,
    /// Optional Blessing granted.
    pub granted_blessing: Option<BlessingDef>,
    /// Optional Curio granted.
    pub granted_curio: Option<CurioDef>,
    /// Optional card upgraded.
    pub upgraded_card: Option<RunCard>,
    /// Optional card removed.
    pub removed_card: Option<RunCard>,
}

/// Result of claiming a Reward Vault node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultRewardOutcome {
    /// Net Cosmic Fragments credited.
    pub fragments_gained: u64,
    /// Tax deducted from vault payout.
    pub fragments_taxed: u64,
    /// Interest accrued at the vault checkpoint.
    pub interest_accrued: u64,
    /// Optional Curio discovered.
    pub curio: Option<CurioDef>,
    /// Transitions into a Blessing draft afterwards.
    pub draft_opened: bool,
}

/// Authoritative solo & 2-4p co-op Divergent Universe roguelike run engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DivergentRunSession {
    seed: u64,
    rng: RunRng,
    star_map: StarMap,
    current_act: u8,
    current_node: Option<NodeId>,
    phase: RunPhase,
    players: Vec<PlayerSeat>,
    ledger: CurrencyLedger,
    active_draft: Option<BlessingDraftOffer>,
    active_shop: Option<ShopInventory>,
    next_offer_id: u64,
    nodes_cleared: usize,
    duels_won: usize,
    action_log: Vec<String>,
}

impl DivergentRunSession {
    /// Starts a new deterministic solo or 2-4p co-op run session.
    pub fn new(config: RunConfig) -> Result<Self, RunError> {
        if !(MIN_PLAYERS..=MAX_PLAYERS).contains(&config.players.len()) {
            return Err(RunError::InvalidPlayerCount {
                count: config.players.len(),
            });
        }
        if config.starting_hp <= 0 {
            return Err(RunError::InvalidStartingHp {
                hp: config.starting_hp,
            });
        }
        if config.wallet_mode == WalletMode::Individual {
            let count = u64::try_from(config.players.len()).unwrap_or(u64::MAX);
            if config.starting_fragments.checked_mul(count).is_none() {
                return Err(RunError::FragmentOverflow {
                    amount: config.starting_fragments,
                });
            }
        }
        let mut seen = BTreeSet::new();
        let mut players = Vec::with_capacity(config.players.len());
        let mut player_ids = Vec::with_capacity(config.players.len());
        for (idx, (seat, name, deck_id)) in config.players.into_iter().enumerate() {
            if !seen.insert(seat) {
                return Err(RunError::DuplicatePlayer { player: seat });
            }
            player_ids.push(seat);
            players.push(PlayerSeat {
                seat,
                name,
                deck_id,
                deck: starter_deck_for_seat(idx),
                hp: config.starting_hp,
                max_hp: config.starting_hp,
                blessings: Vec::new(),
                curios: Vec::new(),
                removals_used: 0,
                upgrades_used: 0,
            });
        }

        let mut star_map = StarMapGenerator::generate(config.seed, config.regular_floors_per_act)?;
        let start = star_map.acts[0].start;
        if let Some(node) = star_map.acts[0].get_mut(start) {
            node.visited = true;
            node.cleared = true;
        }
        let ledger =
            CurrencyLedger::new(config.wallet_mode, &player_ids, config.starting_fragments);
        let mut action_log = Vec::new();
        action_log.push(format!(
            "new_run:seed={}:players={}:mode={:?}",
            config.seed,
            players.len(),
            config.wallet_mode
        ));

        Ok(Self {
            seed: config.seed,
            rng: RunRng::new(derive_seed(config.seed, 0xD1AE_2060, 1)),
            star_map,
            current_act: 1,
            current_node: Some(start),
            phase: RunPhase::MapSelection,
            players,
            ledger,
            active_draft: None,
            active_shop: None,
            next_offer_id: 1,
            nodes_cleared: 0,
            duels_won: 0,
            action_log,
        })
    }

    /// Root seed for this run.
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Current 1-indexed Act (`1..=3`).
    #[must_use]
    pub const fn current_act(&self) -> u8 {
        self.current_act
    }

    /// Current run phase.
    #[must_use]
    pub const fn phase(&self) -> &RunPhase {
        &self.phase
    }

    /// Reference to the generated 3-Act [`StarMap`].
    #[must_use]
    pub const fn star_map(&self) -> &StarMap {
        &self.star_map
    }

    /// Reference to the integer-only [`CurrencyLedger`].
    #[must_use]
    pub const fn ledger(&self) -> &CurrencyLedger {
        &self.ledger
    }

    /// All player seats in seat order.
    #[must_use]
    pub fn players(&self) -> &[PlayerSeat] {
        &self.players
    }

    /// Looks up a player seat by ID.
    #[must_use]
    pub fn player(&self, player: PlayerId) -> Option<&PlayerSeat> {
        self.players.iter().find(|p| p.seat == player)
    }

    /// Currently active 3-pick Blessing draft offer, if any.
    #[must_use]
    pub const fn active_draft(&self) -> Option<&BlessingDraftOffer> {
        self.active_draft.as_ref()
    }

    /// Currently active Curio Shop inventory, if any.
    #[must_use]
    pub const fn active_shop(&self) -> Option<&ShopInventory> {
        self.active_shop.as_ref()
    }

    /// Current node the party stands on.
    #[must_use]
    pub fn current_node(&self) -> Option<&StarNode> {
        let id = self.current_node?;
        self.star_map.act(id.act)?.get(id)
    }

    /// Nodes cleared so far (excluding automatic Act start nodes).
    #[must_use]
    pub const fn nodes_cleared(&self) -> usize {
        self.nodes_cleared
    }

    /// Duels won so far.
    #[must_use]
    pub const fn duels_won(&self) -> usize {
        self.duels_won
    }

    /// Returns all nodes directly reachable from the party's current position.
    #[must_use]
    pub fn reachable_next_nodes(&self) -> Vec<NodeId> {
        if self.phase != RunPhase::MapSelection {
            return Vec::new();
        }
        let Some(id) = self.current_node else {
            return Vec::new();
        };
        let Some(act_map) = self.star_map.act(id.act) else {
            return Vec::new();
        };
        act_map.get(id).map(|n| n.next.clone()).unwrap_or_default()
    }

    /// Moves the party to a reachable node on the current Act's star-map and enters its phase.
    pub fn move_to_node(&mut self, target: NodeId) -> Result<&StarNode, RunError> {
        if self.phase != RunPhase::MapSelection {
            return Err(RunError::InvalidPhase {
                expected: "map_selection",
                actual: format!("{:?}", self.phase),
            });
        }
        let reachable = self.reachable_next_nodes();
        if !reachable.contains(&target) {
            return Err(RunError::NodeNotReachable { target });
        }
        let act_map = self
            .star_map
            .act_mut(self.current_act)
            .ok_or(RunError::NodeNotFound { node: target })?;
        let node = act_map
            .get_mut(target)
            .ok_or(RunError::NodeNotFound { node: target })?;
        node.visited = true;
        let kind = node.kind;
        let occ_id = node.occurrence_id.clone();

        self.current_node = Some(target);
        self.push_log(format!("move:{target}:{kind:?}"));
        self.phase = match kind {
            NodeKind::Combat | NodeKind::Elite | NodeKind::ActBoss => {
                RunPhase::InCombat { node: target }
            }
            NodeKind::Occurrence => RunPhase::OccurrenceChoice {
                node: target,
                occurrence_id: occ_id.unwrap_or_else(|| "occ_ruan_mei".to_owned()),
            },
            NodeKind::CurioShop => {
                self.active_shop = Some(ShopInventory::generate(&mut self.rng, self.current_act));
                RunPhase::Shop { node: target }
            }
            NodeKind::Respite => RunPhase::Respite { node: target },
            NodeKind::RewardVault => RunPhase::RewardVault { node: target },
            NodeKind::Start => RunPhase::MapSelection,
        };

        self.star_map
            .act(target.act)
            .and_then(|a| a.get(target))
            .ok_or(RunError::NodeNotFound { node: target })
    }

    /// Executes the active Combat/Elite/ActBoss node via `ef-commander-live-session`,
    /// blending co-op boss HP scaling, deck power, Path Resonances, Divergent Equations,
    /// and chaotic Curio modifiers.
    pub fn resolve_node_duel(&mut self, max_bot_steps: usize) -> Result<DuelResolution, RunError> {
        let node_id = match self.phase {
            RunPhase::InCombat { node } => node,
            _ => {
                return Err(RunError::InvalidPhase {
                    expected: "in_combat",
                    actual: format!("{:?}", self.phase),
                });
            }
        };
        let kind = self
            .star_map
            .act(node_id.act)
            .and_then(|a| a.get(node_id))
            .ok_or(RunError::NodeNotFound { node: node_id })?
            .kind;

        // Build a real 2..=4 seat rules-enforced Commander live session.
        let duel_seed = derive_seed(
            self.seed,
            u64::from(node_id.act) << 16 | u64::from(node_id.floor),
            u64::from(node_id.lane),
        );
        let mut seat_configs = Vec::new();
        for p in &self.players {
            seat_configs.push(SeatConfig {
                seat: p.seat,
                display_name: p.name.clone(),
                role: SeatRole::Bot,
                deck: p.deck_id,
            });
        }
        // Solo runs pair the player seat against an AI encounter opponent seat (Commander requires 2..=4 seats).
        if seat_configs.len() == 1 {
            let opp_deck = match (node_id.act, kind) {
                (1, NodeKind::ActBoss) => DeckId::BelobogCitadel,
                (2, _) => DeckId::XianzhouLuofu,
                (3, _) => DeckId::PenaconyReverie,
                _ => DeckId::BelobogCitadel,
            };
            let opp_seat = if seat_configs[0].seat == PlayerId(99) {
                PlayerId(98)
            } else {
                PlayerId(99)
            };
            seat_configs.push(SeatConfig {
                seat: opp_seat,
                display_name: format!("Encounter {:?}", kind),
                role: SeatRole::Bot,
                deck: opp_deck,
            });
        }

        let mut live = CommanderLiveSession::new(SessionConfig::new(duel_seed, seat_configs))
            .map_err(|err| RunError::DuelError {
                detail: err.to_string(),
            })?;
        let bot_steps = live
            .run_bots_until_human_or_end(max_bot_steps)
            .map_err(|err| RunError::DuelError {
                detail: err.to_string(),
            })?;
        let turns_played = live.turn_number();
        let duel_digest = live.replay_digest();
        let commander_winner = match live.session_phase() {
            SessionPhase::GameOver { winner } => winner,
            _ => None,
        };

        // Aggregate party modifier, deck power, resonances, and active equations.
        let party_count = self.players.len();
        let mut combined_mod = DuelModifier::default();
        let mut total_deck_power = 0_i32;
        let mut active_resonances = Vec::new();
        let mut active_equations = Vec::new();
        let mut max_tax_bps = 0_u32;
        let mut max_interest_bps = 0_u32;
        for p in &self.players {
            combined_mod = combined_mod.combine(p.aggregated_modifier());
            total_deck_power = total_deck_power.saturating_add(p.deck_power_score());
            for r in evaluate_path_resonances(&p.blessings) {
                if !active_resonances.contains(&r.name) {
                    active_resonances.push(r.name);
                }
            }
            for eq in evaluate_active_equations(&p.blessings) {
                if !active_equations.contains(&eq.name) {
                    active_equations.push(eq.name);
                }
            }
            max_tax_bps = max_tax_bps.max(p.tax_bps());
            max_interest_bps = max_interest_bps.max(p.bonus_interest_bps());
        }
        let avg_deck_power = total_deck_power / i32::try_from(party_count).unwrap_or(1);

        // Co-op HP scaling: +65% enemy HP per additional player beyond solo.
        let base_hp = match kind {
            NodeKind::Combat => 22 + i32::from(node_id.act) * 8 + i32::from(node_id.floor) * 2,
            NodeKind::Elite => 38 + i32::from(node_id.act) * 14 + i32::from(node_id.floor) * 3,
            NodeKind::ActBoss => 58 + i32::from(node_id.act) * 22,
            _ => 20,
        };
        let scale_pct = 100 + 65 * (i32::try_from(party_count).unwrap_or(1) - 1);
        let scaled_hp = base_hp.saturating_mul(scale_pct) / 100;
        let reduction_pct = combined_mod.enemy_hp_reduction_pct.clamp(0, 60);
        let enemy_effective_hp = ((scaled_hp.saturating_mul(100 - reduction_pct)) / 100).max(10);

        let party_attack = avg_deck_power
            .saturating_add(combined_mod.damage_bonus)
            .saturating_add(combined_mod.draw_bonus)
            .saturating_add(i32::try_from(turns_played).unwrap_or(0).saturating_mul(2))
            .saturating_add(i32::try_from(party_count).unwrap_or(1).saturating_mul(14));
        let party_defense = combined_mod
            .shield_bonus
            .saturating_add(combined_mod.heal_bonus);
        let won = party_attack.saturating_add(party_defense) >= enemy_effective_hp / 2;

        let raw_damage = if won {
            match kind {
                NodeKind::Combat => 2 + i32::from(node_id.act),
                NodeKind::Elite => 5 + i32::from(node_id.act) * 2,
                NodeKind::ActBoss => 8 + i32::from(node_id.act) * 3,
                _ => 0,
            }
        } else {
            10 + i32::from(node_id.act) * 4
        };
        let damage_taken = raw_damage
            .saturating_sub(combined_mod.shield_bonus / 3)
            .max(0);
        let heal_after = if won {
            (combined_mod.heal_bonus / 2).max(0)
        } else {
            0
        };
        for p in &mut self.players {
            p.hp =
                p.hp.saturating_sub(damage_taken)
                    .saturating_add(heal_after)
                    .clamp(0, p.max_hp.max(0));
        }

        let mut fragments_earned = 0_u64;
        let mut fragments_taxed = 0_u64;
        let lead_seat = self
            .players
            .first()
            .ok_or(RunError::InvalidPlayerCount { count: 0 })?
            .seat;
        if won {
            self.duels_won = self.duels_won.saturating_add(1);
            self.nodes_cleared = self.nodes_cleared.saturating_add(1);
            if let Some(node) = self
                .star_map
                .act_mut(node_id.act)
                .and_then(|a| a.get_mut(node_id))
            {
                node.cleared = true;
            }
            let base_reward = match kind {
                NodeKind::Combat => 45 + u64::from(node_id.act) * 12,
                NodeKind::Elite => 85 + u64::from(node_id.act) * 20,
                NodeKind::ActBoss => 150 + u64::from(node_id.act) * 30,
                _ => 0,
            };
            let bonus_pct = combined_mod.fragment_bonus_pct.clamp(-50, 200);
            let gross_total =
                (base_reward.saturating_mul(u64::try_from(100 + bonus_pct).unwrap_or(100))) / 100;
            match self.ledger.mode {
                WalletMode::SharedPool => {
                    let (net, tax) =
                        self.ledger
                            .mint_with_tax(lead_seat, gross_total, max_tax_bps)?;
                    fragments_earned = net;
                    fragments_taxed = tax;
                }
                WalletMode::Individual => {
                    let seats: Vec<(PlayerId, u32)> =
                        self.players.iter().map(|p| (p.seat, p.tax_bps())).collect();
                    for (seat, tax_bps) in seats {
                        let (net, tax) = self.ledger.mint_with_tax(seat, gross_total, tax_bps)?;
                        fragments_earned = fragments_earned.saturating_add(net);
                        fragments_taxed = fragments_taxed.saturating_add(tax);
                    }
                }
            }

            let any_alive = self.players.iter().any(|p| p.hp > 0);
            if !any_alive {
                self.phase = RunPhase::Defeat;
            } else if kind == NodeKind::ActBoss {
                // Checkpoint interest when closing an Act.
                let _ = self.ledger.accrue_interest(lead_seat, max_interest_bps)?;
                if self.current_act >= 3 {
                    self.phase = RunPhase::Victory;
                } else {
                    self.current_act += 1;
                    let next_start = self.star_map.act_mut(self.current_act).map(|a| {
                        let s = a.start;
                        if let Some(n) = a.get_mut(s) {
                            n.visited = true;
                            n.cleared = true;
                        }
                        s
                    });
                    self.current_node = next_start;
                    self.phase = RunPhase::MapSelection;
                }
            } else {
                self.open_blessing_draft(lead_seat);
            }
        } else {
            let any_alive = self.players.iter().any(|p| p.hp > 0);
            self.phase = if !any_alive {
                RunPhase::Defeat
            } else if kind == NodeKind::ActBoss {
                // Keep surviving parties in combat on the ActBoss node so the run
                // never softlocks in MapSelection with zero outgoing edges.
                RunPhase::InCombat { node: node_id }
            } else {
                RunPhase::MapSelection
            };
        }

        let summary = format!(
            "{} on {node_id} (turns={turns_played}, steps={bot_steps}, enemy_hp={enemy_effective_hp}, dmg={damage_taken}, +{} frags)",
            if won { "Victory" } else { "Defeat" },
            fragments_earned
        );
        self.push_log(format!(
            "duel:{node_id}:won={won}:turns={turns_played}:digest={duel_digest:x}:+{fragments_earned}:tax={fragments_taxed}"
        ));

        Ok(DuelResolution {
            node: node_id,
            won,
            turns_played,
            bot_steps,
            duel_digest,
            commander_winner,
            enemy_effective_hp,
            player_damage_taken: damage_taken,
            fragments_earned,
            fragments_taxed,
            active_resonances,
            active_equations,
            summary,
        })
    }

    fn open_blessing_draft(&mut self, player: PlayerId) {
        let mut pool = blessing_catalog();
        self.rng.shuffle(&mut pool);
        pool.truncate(3);
        let offer_id = self.next_offer_id;
        self.next_offer_id = self.next_offer_id.saturating_add(1);
        self.active_draft = Some(BlessingDraftOffer {
            offer_id,
            options: pool,
            reroll_cost: BASE_BLESSING_REROLL_COST,
            rerolls_used: 0,
        });
        self.phase = RunPhase::BlessingDraft { player };
    }

    /// Rerolls the active 3-pick Blessing draft by spending Cosmic Fragments.
    pub fn reroll_blessing_draft(
        &mut self,
        player: PlayerId,
    ) -> Result<BlessingDraftOffer, RunError> {
        self.ensure_player_exists(player)?;
        if !matches!(self.phase, RunPhase::BlessingDraft { .. }) {
            return Err(RunError::InvalidPhase {
                expected: "blessing_draft",
                actual: format!("{:?}", self.phase),
            });
        }
        let cost =
            self.active_draft
                .as_ref()
                .map(|d| d.reroll_cost)
                .ok_or(RunError::InvalidPhase {
                    expected: "active_draft",
                    actual: "none".to_owned(),
                })?;
        self.ledger.spend(player, cost)?;

        let mut pool = blessing_catalog();
        self.rng.shuffle(&mut pool);
        pool.truncate(3);
        let offer = self.active_draft.as_mut().ok_or(RunError::InvalidPhase {
            expected: "active_draft",
            actual: "none".to_owned(),
        })?;
        offer.options = pool;
        offer.rerolls_used = offer.rerolls_used.saturating_add(1);
        offer.reroll_cost = offer.reroll_cost.saturating_add(15);
        let cloned = offer.clone();
        self.push_log(format!("blessing_reroll:{player}:cost={cost}"));
        Ok(cloned)
    }

    /// Selects one Blessing from the active 3-pick draft offer and recomputes Resonance/Equations.
    pub fn pick_blessing(
        &mut self,
        player: PlayerId,
        option_index: usize,
    ) -> Result<BlessingPickOutcome, RunError> {
        if !matches!(self.phase, RunPhase::BlessingDraft { .. }) {
            return Err(RunError::InvalidPhase {
                expected: "blessing_draft",
                actual: format!("{:?}", self.phase),
            });
        }
        let offer = self.active_draft.as_ref().ok_or(RunError::InvalidPhase {
            expected: "active_draft",
            actual: "none".to_owned(),
        })?;
        let picked =
            offer
                .options
                .get(option_index)
                .cloned()
                .ok_or(RunError::IndexOutOfBounds {
                    kind: "blessing_draft",
                    index: option_index,
                    len: offer.options.len(),
                })?;
        let seat = self.player_mut(player)?;
        seat.blessings.push(picked.clone());
        let resonances = evaluate_path_resonances(&seat.blessings);
        let equations = evaluate_active_equations(&seat.blessings);

        self.active_draft = None;
        self.phase = RunPhase::MapSelection;
        self.push_log(format!("blessing_pick:{player}:{}", picked.id));
        Ok(BlessingPickOutcome {
            picked,
            resonances,
            equations,
        })
    }

    /// Resolves one branching choice on the active `Occurrence` node.
    pub fn choose_occurrence_option(
        &mut self,
        player: PlayerId,
        choice_index: usize,
    ) -> Result<OccurrenceOutcome, RunError> {
        let (node_id, occ_id) = match &self.phase {
            RunPhase::OccurrenceChoice {
                node,
                occurrence_id,
            } => (*node, occurrence_id.clone()),
            _ => {
                return Err(RunError::InvalidPhase {
                    expected: "occurrence_choice",
                    actual: format!("{:?}", self.phase),
                });
            }
        };
        let occ = occurrence_by_id(&occ_id).ok_or(RunError::NodeNotFound { node: node_id })?;
        let choice = occ
            .choices
            .get(choice_index)
            .ok_or(RunError::IndexOutOfBounds {
                kind: "occurrence_choices",
                index: choice_index,
                len: occ.choices.len(),
            })?;

        let tax_bps = self
            .player(player)
            .ok_or(RunError::UnknownPlayer { player })?
            .tax_bps();
        let mut fragments_gained = 0_u64;
        let mut fragments_taxed = 0_u64;
        if choice.fragment_delta > 0 {
            let gross = u64::try_from(choice.fragment_delta).unwrap_or(0);
            let (net, tax) = self.ledger.mint_with_tax(player, gross, tax_bps)?;
            fragments_gained = net;
            fragments_taxed = tax;
        } else if choice.fragment_delta < 0 {
            let cost = choice.fragment_delta.unsigned_abs();
            fragments_taxed = self.ledger.deduct_tax_clamped(player, cost)?;
        }

        let mut granted_blessing = None;
        if let Some(path) = choice.grants_blessing_path {
            let matching: Vec<BlessingDef> = blessing_catalog()
                .into_iter()
                .filter(|b| b.path == path)
                .collect();
            let idx = self.rng.next_usize(matching.len());
            if let Some(chosen) = matching.get(idx).cloned() {
                self.player_mut(player)?.blessings.push(chosen.clone());
                granted_blessing = Some(chosen);
            }
        }

        let mut granted_curio = None;
        if let Some(curio_id) = &choice.grants_curio_id
            && let Some(curio) = curio_by_id(curio_id)
        {
            self.apply_curio_to_player(player, curio.clone())?;
            granted_curio = Some(curio);
        } else if choice.grants_negative_curio {
            let neg: Vec<CurioDef> = curio_catalog()
                .into_iter()
                .filter(|c| c.polarity == CurioPolarity::Negative)
                .collect();
            let idx = self.rng.next_usize(neg.len());
            if let Some(chosen) = neg.get(idx).cloned() {
                self.apply_curio_to_player(player, chosen.clone())?;
                granted_curio = Some(chosen);
            }
        }

        let mut upgraded_card = None;
        let mut removed_card = None;
        {
            let seat = self.player_mut(player)?;
            seat.hp = seat
                .hp
                .saturating_add(choice.hp_delta)
                .clamp(1, seat.max_hp.max(1));
            if choice.upgrades_card
                && let Some(card) = seat.deck.iter_mut().find(|c| !c.upgraded)
            {
                card.upgrade()?;
                seat.upgrades_used = seat.upgrades_used.saturating_add(1);
                upgraded_card = Some(card.clone());
            }
            if choice.removes_card && seat.deck.len() > MIN_DECK_SIZE {
                let removed = seat.deck.pop();
                seat.removals_used = seat.removals_used.saturating_add(1);
                removed_card = removed;
            }
        }

        if let Some(node) = self
            .star_map
            .act_mut(node_id.act)
            .and_then(|a| a.get_mut(node_id))
        {
            node.cleared = true;
        }
        self.nodes_cleared = self.nodes_cleared.saturating_add(1);
        self.phase = RunPhase::MapSelection;
        self.push_log(format!("occurrence:{node_id}:{occ_id}:{}", choice.id));

        Ok(OccurrenceOutcome {
            occurrence_id: occ_id,
            choice_id: choice.id.clone(),
            fragments_gained,
            fragments_taxed,
            hp_delta: choice.hp_delta,
            granted_blessing,
            granted_curio,
            upgraded_card,
            removed_card,
        })
    }

    /// Buys a Curio from the active Currency Wars Curio Shop.
    pub fn shop_buy_curio(
        &mut self,
        player: PlayerId,
        curio_index: usize,
    ) -> Result<CurioDef, RunError> {
        if !matches!(self.phase, RunPhase::Shop { .. }) {
            return Err(RunError::InvalidPhase {
                expected: "shop",
                actual: format!("{:?}", self.phase),
            });
        }
        let discount = self
            .player(player)
            .ok_or(RunError::UnknownPlayer { player })?
            .shop_discount_bps();
        let shop = self.active_shop.as_ref().ok_or(RunError::InvalidPhase {
            expected: "active_shop",
            actual: "none".to_owned(),
        })?;
        let curio = shop
            .curios
            .get(curio_index)
            .cloned()
            .ok_or(RunError::IndexOutOfBounds {
                kind: "shop_curios",
                index: curio_index,
                len: shop.curios.len(),
            })?;
        let price = discounted_price(curio.price, discount);
        if curio.fragment_delta_on_pick > 0 {
            let bonus = u64::try_from(curio.fragment_delta_on_pick).unwrap_or(0);
            if self.ledger.total_minted.checked_add(bonus).is_none() {
                return Err(RunError::FragmentOverflow { amount: bonus });
            }
        }
        self.ledger.spend(player, price)?;
        if let Some(shop_mut) = self.active_shop.as_mut() {
            shop_mut.curios.remove(curio_index);
        }
        self.apply_curio_to_player(player, curio.clone())?;
        self.push_log(format!(
            "shop_buy_curio:{player}:{}:price={price}",
            curio.id
        ));
        Ok(curio)
    }

    /// Buys and drafts a card from a Curio Shop card pack.
    pub fn shop_buy_card(
        &mut self,
        player: PlayerId,
        pack_index: usize,
        card_index: usize,
    ) -> Result<RunCard, RunError> {
        if !matches!(self.phase, RunPhase::Shop { .. }) {
            return Err(RunError::InvalidPhase {
                expected: "shop",
                actual: format!("{:?}", self.phase),
            });
        }
        let discount = self
            .player(player)
            .ok_or(RunError::UnknownPlayer { player })?
            .shop_discount_bps();
        let shop = self.active_shop.as_ref().ok_or(RunError::InvalidPhase {
            expected: "active_shop",
            actual: "none".to_owned(),
        })?;
        let pack = shop
            .card_packs
            .get(pack_index)
            .ok_or(RunError::IndexOutOfBounds {
                kind: "shop_card_packs",
                index: pack_index,
                len: shop.card_packs.len(),
            })?;
        let card = pack
            .cards
            .get(card_index)
            .cloned()
            .ok_or(RunError::IndexOutOfBounds {
                kind: "pack_cards",
                index: card_index,
                len: pack.cards.len(),
            })?;
        let price = discounted_price(card.shop_price, discount);
        self.ledger.spend(player, price)?;
        if let Some(shop_mut) = self.active_shop.as_mut()
            && let Some(pack_mut) = shop_mut.card_packs.get_mut(pack_index)
        {
            pack_mut.cards.remove(card_index);
            pack_mut.opened = true;
        }
        self.player_mut(player)?.deck.push(card.clone());
        self.push_log(format!(
            "shop_buy_card:{player}:{}:price={price}",
            card.card_id
        ));
        Ok(card)
    }

    /// Purchases a card upgrade at the active Curio Shop.
    pub fn shop_upgrade_card(
        &mut self,
        player: PlayerId,
        card_index: usize,
    ) -> Result<RunCard, RunError> {
        if !matches!(self.phase, RunPhase::Shop { .. }) {
            return Err(RunError::InvalidPhase {
                expected: "shop",
                actual: format!("{:?}", self.phase),
            });
        }
        let (discount, already_upgraded, deck_len, card_name) = {
            let p = self
                .player(player)
                .ok_or(RunError::UnknownPlayer { player })?;
            let card = p.deck.get(card_index).ok_or(RunError::IndexOutOfBounds {
                kind: "deck",
                index: card_index,
                len: p.deck.len(),
            })?;
            (
                p.shop_discount_bps(),
                card.upgraded,
                p.deck.len(),
                card.name.clone(),
            )
        };
        let _ = deck_len;
        if already_upgraded {
            return Err(RunError::CardAlreadyUpgraded { card_name });
        }
        let base_price = self.active_shop.as_ref().map_or(60, |s| s.upgrade_price);
        let price = discounted_price(base_price, discount);
        self.ledger.spend(player, price)?;
        let seat = self.player_mut(player)?;
        let deck_len = seat.deck.len();
        let target_card = seat
            .deck
            .get_mut(card_index)
            .ok_or(RunError::IndexOutOfBounds {
                kind: "deck",
                index: card_index,
                len: deck_len,
            })?;
        target_card.upgrade()?;
        let upgraded = target_card.clone();
        seat.upgrades_used = seat.upgrades_used.saturating_add(1);
        self.push_log(format!(
            "shop_upgrade:{player}:{}:price={price}",
            upgraded.card_id
        ));
        Ok(upgraded)
    }

    /// Purchases a card removal at the active Curio Shop (escalating price per removal).
    pub fn shop_remove_card(
        &mut self,
        player: PlayerId,
        card_index: usize,
    ) -> Result<RunCard, RunError> {
        if !matches!(self.phase, RunPhase::Shop { .. }) {
            return Err(RunError::InvalidPhase {
                expected: "shop",
                actual: format!("{:?}", self.phase),
            });
        }
        let (discount, removals, deck_len) = {
            let p = self
                .player(player)
                .ok_or(RunError::UnknownPlayer { player })?;
            (p.shop_discount_bps(), p.removals_used, p.deck.len())
        };
        if deck_len <= MIN_DECK_SIZE {
            return Err(RunError::DeckTooSmall {
                player,
                min_size: MIN_DECK_SIZE,
            });
        }
        if card_index >= deck_len {
            return Err(RunError::IndexOutOfBounds {
                kind: "deck",
                index: card_index,
                len: deck_len,
            });
        }
        let base_price = self
            .active_shop
            .as_ref()
            .map_or(75, |s| s.base_removal_price)
            .saturating_add(u64::from(removals).saturating_mul(REMOVAL_PRICE_STEP));
        let price = discounted_price(base_price, discount);
        self.ledger.spend(player, price)?;
        let seat = self.player_mut(player)?;
        let removed = seat.deck.remove(card_index);
        seat.removals_used = seat.removals_used.saturating_add(1);
        self.push_log(format!(
            "shop_remove:{player}:{}:price={price}",
            removed.card_id
        ));
        Ok(removed)
    }

    /// Leaves the active Curio Shop and returns to map selection.
    pub fn leave_shop(&mut self) -> Result<(), RunError> {
        let node_id = match self.phase {
            RunPhase::Shop { node } => node,
            _ => {
                return Err(RunError::InvalidPhase {
                    expected: "shop",
                    actual: format!("{:?}", self.phase),
                });
            }
        };
        if let Some(node) = self
            .star_map
            .act_mut(node_id.act)
            .and_then(|a| a.get_mut(node_id))
        {
            node.cleared = true;
        }
        self.active_shop = None;
        self.nodes_cleared = self.nodes_cleared.saturating_add(1);
        self.phase = RunPhase::MapSelection;
        self.push_log(format!("leave_shop:{node_id}"));
        Ok(())
    }

    /// Heals a player seat at a Respite node (up to max HP).
    pub fn respite_heal(&mut self, player: PlayerId, amount: i32) -> Result<i32, RunError> {
        if !matches!(self.phase, RunPhase::Respite { .. }) {
            return Err(RunError::InvalidPhase {
                expected: "respite",
                actual: format!("{:?}", self.phase),
            });
        }
        let seat = self.player_mut(player)?;
        let before = seat.hp;
        let target = before.saturating_add(amount.max(0)).min(seat.max_hp);
        if target > before {
            seat.hp = target;
        }
        let healed = seat.hp.saturating_sub(before);
        self.push_log(format!("respite_heal:{player}:+{healed}"));
        Ok(healed)
    }

    /// Upgrades a card for free at a Respite node.
    pub fn respite_upgrade_card(
        &mut self,
        player: PlayerId,
        card_index: usize,
    ) -> Result<RunCard, RunError> {
        if !matches!(self.phase, RunPhase::Respite { .. }) {
            return Err(RunError::InvalidPhase {
                expected: "respite",
                actual: format!("{:?}", self.phase),
            });
        }
        let seat = self.player_mut(player)?;
        let deck_len = seat.deck.len();
        let card = seat
            .deck
            .get_mut(card_index)
            .ok_or(RunError::IndexOutOfBounds {
                kind: "deck",
                index: card_index,
                len: deck_len,
            })?;
        card.upgrade()?;
        let upgraded = card.clone();
        seat.upgrades_used = seat.upgrades_used.saturating_add(1);
        self.push_log(format!("respite_upgrade:{player}:{}", upgraded.card_id));
        Ok(upgraded)
    }

    /// Removes a card for free at a Respite node.
    pub fn respite_remove_card(
        &mut self,
        player: PlayerId,
        card_index: usize,
    ) -> Result<RunCard, RunError> {
        if !matches!(self.phase, RunPhase::Respite { .. }) {
            return Err(RunError::InvalidPhase {
                expected: "respite",
                actual: format!("{:?}", self.phase),
            });
        }
        let seat = self.player_mut(player)?;
        if seat.deck.len() <= MIN_DECK_SIZE {
            return Err(RunError::DeckTooSmall {
                player,
                min_size: MIN_DECK_SIZE,
            });
        }
        if card_index >= seat.deck.len() {
            return Err(RunError::IndexOutOfBounds {
                kind: "deck",
                index: card_index,
                len: seat.deck.len(),
            });
        }
        let removed = seat.deck.remove(card_index);
        seat.removals_used = seat.removals_used.saturating_add(1);
        self.push_log(format!("respite_remove:{player}:{}", removed.card_id));
        Ok(removed)
    }

    /// Co-op Respite trade: transfers one Path Blessing from one player seat to another.
    pub fn respite_trade_blessing(
        &mut self,
        from_player: PlayerId,
        to_player: PlayerId,
        blessing_index: usize,
    ) -> Result<BlessingDef, RunError> {
        if !matches!(self.phase, RunPhase::Respite { .. }) {
            return Err(RunError::InvalidPhase {
                expected: "respite",
                actual: format!("{:?}", self.phase),
            });
        }
        if from_player == to_player {
            return Err(RunError::SelfTransfer {
                player: from_player,
            });
        }
        self.ensure_player_exists(to_player)?;
        let traded = {
            let src = self.player_mut(from_player)?;
            if blessing_index >= src.blessings.len() {
                return Err(RunError::IndexOutOfBounds {
                    kind: "blessings",
                    index: blessing_index,
                    len: src.blessings.len(),
                });
            }
            src.blessings.remove(blessing_index)
        };
        self.player_mut(to_player)?.blessings.push(traded.clone());
        self.push_log(format!(
            "respite_trade:{from_player}->{to_player}:{}",
            traded.id
        ));
        Ok(traded)
    }

    /// Co-op Respite fragment transfer (available in [`WalletMode::Individual`]).
    pub fn respite_transfer_fragments(
        &mut self,
        from_player: PlayerId,
        to_player: PlayerId,
        amount: u64,
    ) -> Result<(), RunError> {
        if !matches!(self.phase, RunPhase::Respite { .. }) {
            return Err(RunError::InvalidPhase {
                expected: "respite",
                actual: format!("{:?}", self.phase),
            });
        }
        self.ledger.transfer(from_player, to_player, amount)?;
        self.push_log(format!(
            "respite_frag_transfer:{from_player}->{to_player}:{amount}"
        ));
        Ok(())
    }

    /// Leaves a Respite node and returns to map selection.
    pub fn leave_respite(&mut self) -> Result<(), RunError> {
        let node_id = match self.phase {
            RunPhase::Respite { node } => node,
            _ => {
                return Err(RunError::InvalidPhase {
                    expected: "respite",
                    actual: format!("{:?}", self.phase),
                });
            }
        };
        if let Some(node) = self
            .star_map
            .act_mut(node_id.act)
            .and_then(|a| a.get_mut(node_id))
        {
            node.cleared = true;
        }
        self.nodes_cleared = self.nodes_cleared.saturating_add(1);
        self.phase = RunPhase::MapSelection;
        self.push_log(format!("leave_respite:{node_id}"));
        Ok(())
    }

    /// Claims a Reward Vault node, accruing checkpoint interest, awarding fragments + a Curio,
    /// and opening a 3-pick Blessing draft.
    pub fn claim_reward_vault(&mut self, player: PlayerId) -> Result<VaultRewardOutcome, RunError> {
        let node_id = match self.phase {
            RunPhase::RewardVault { node } => node,
            _ => {
                return Err(RunError::InvalidPhase {
                    expected: "reward_vault",
                    actual: format!("{:?}", self.phase),
                });
            }
        };
        let (tax_bps, interest_bps) = {
            let p = self
                .player(player)
                .ok_or(RunError::UnknownPlayer { player })?;
            (p.tax_bps(), p.bonus_interest_bps())
        };
        let gross = 90 + u64::from(node_id.act) * 25;
        let (fragments_gained, fragments_taxed) =
            self.ledger.mint_with_tax(player, gross, tax_bps)?;
        let interest_accrued = self.ledger.accrue_interest(player, interest_bps)?;

        let pos_curios: Vec<CurioDef> = curio_catalog()
            .into_iter()
            .filter(|c| c.polarity == CurioPolarity::Positive)
            .collect();
        let idx = self.rng.next_usize(pos_curios.len());
        let curio = pos_curios
            .get(idx)
            .cloned()
            .ok_or(RunError::MapInvariantViolated {
                detail: "positive curio catalog is empty".to_owned(),
            })?;
        self.apply_curio_to_player(player, curio.clone())?;

        if let Some(node) = self
            .star_map
            .act_mut(node_id.act)
            .and_then(|a| a.get_mut(node_id))
        {
            node.cleared = true;
        }
        self.nodes_cleared = self.nodes_cleared.saturating_add(1);
        self.open_blessing_draft(player);
        self.push_log(format!(
            "vault:{node_id}:+{fragments_gained}:interest={interest_accrued}:curio={}",
            curio.id
        ));

        Ok(VaultRewardOutcome {
            fragments_gained,
            fragments_taxed,
            interest_accrued,
            curio: Some(curio),
            draft_opened: true,
        })
    }

    /// Evaluates active Path Resonances for `player`.
    #[must_use]
    pub fn active_resonances(&self, player: PlayerId) -> Vec<PathResonance> {
        self.player(player)
            .map(|p| evaluate_path_resonances(&p.blessings))
            .unwrap_or_default()
    }

    /// Evaluates active Dual-Path Divergent Equations for `player`.
    #[must_use]
    pub fn active_equations(&self, player: PlayerId) -> Vec<DivergentEquation> {
        self.player(player)
            .map(|p| evaluate_active_equations(&p.blessings))
            .unwrap_or_default()
    }

    /// Returns the aggregated duel modifier for `player`.
    #[must_use]
    pub fn aggregated_modifier(&self, player: PlayerId) -> DuelModifier {
        self.player(player)
            .map(PlayerSeat::aggregated_modifier)
            .unwrap_or_default()
    }

    /// Returns the deterministic action log emitted by this session.
    #[must_use]
    pub fn action_log(&self) -> &[String] {
        &self.action_log
    }

    /// Computes a deterministic 64-bit FNV-1a replay digest over seed, state, ledger, and actions.
    #[must_use]
    pub fn replay_digest(&self) -> u64 {
        let mut buf = String::new();
        buf.push_str(&format!(
            "seed={}|act={}|cleared={}|won={}|minted={}|spent={}|taxed={}|",
            self.seed,
            self.current_act,
            self.nodes_cleared,
            self.duels_won,
            self.ledger.total_minted,
            self.ledger.total_spent,
            self.ledger.total_taxed,
        ));
        for p in &self.players {
            buf.push_str(&format!(
                "p{}hp={}d={}b={}c={}|",
                p.seat.0,
                p.hp,
                p.deck.len(),
                p.blessings.len(),
                p.curios.len()
            ));
        }
        for entry in &self.action_log {
            buf.push_str(entry);
            buf.push(';');
        }
        digest_bytes(buf.as_bytes())
    }

    /// Verifies both Star-Map DAG invariants and Currency Wars ledger conservation invariants.
    pub fn verify_invariants(&self) -> Result<(), RunError> {
        self.star_map.verify_invariants()?;
        self.ledger.verify_conservation()?;
        Ok(())
    }

    /// Grants a specific blessing directly from a given Path (test/event helper).
    pub fn grant_path_blessing(
        &mut self,
        player: PlayerId,
        path: HsrPath,
    ) -> Result<BlessingDef, RunError> {
        let matching: Vec<BlessingDef> = blessing_catalog()
            .into_iter()
            .filter(|b| b.path == path)
            .collect();
        let idx = self.rng.next_usize(matching.len());
        let chosen = matching
            .get(idx)
            .cloned()
            .ok_or(RunError::MapInvariantViolated {
                detail: format!("blessing catalog empty for path {:?}", path),
            })?;
        self.player_mut(player)?.blessings.push(chosen.clone());
        self.push_log(format!("grant_blessing:{player}:{}", chosen.id));
        Ok(chosen)
    }

    fn apply_curio_to_player(&mut self, player: PlayerId, curio: CurioDef) -> Result<(), RunError> {
        if curio.fragment_delta_on_pick > 0 {
            let amt = u64::try_from(curio.fragment_delta_on_pick).unwrap_or(0);
            self.ledger.mint(player, amt)?;
        } else if curio.fragment_delta_on_pick < 0 {
            let amt = curio.fragment_delta_on_pick.unsigned_abs();
            let _ = self.ledger.deduct_tax_clamped(player, amt)?;
        }
        self.player_mut(player)?.curios.push(curio);
        Ok(())
    }

    fn push_log(&mut self, entry: String) {
        if self.action_log.len() < MAX_ACTION_LOG_ENTRIES {
            self.action_log.push(entry);
        }
    }

    fn ensure_player_exists(&self, player: PlayerId) -> Result<(), RunError> {
        if self.players.iter().any(|p| p.seat == player) {
            Ok(())
        } else {
            Err(RunError::UnknownPlayer { player })
        }
    }

    fn player_mut(&mut self, player: PlayerId) -> Result<&mut PlayerSeat, RunError> {
        self.players
            .iter_mut()
            .find(|p| p.seat == player)
            .ok_or(RunError::UnknownPlayer { player })
    }
}
