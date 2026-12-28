//! Pure serializable view models and AccessKit node builders derived from
//! `ef-roguelike-core`, `ef-currency-wars`, and `ef-roguelike-pvpve`.

use std::collections::{BTreeMap, BTreeSet};

use accesskit::{Live, Node as AccessKitNode, Role};
use ef_currency_wars::{
    BondBreakpoint, BondStatus, BondTrait, CoOpRaidLedger, CoOpSeatState, CurrencyBoard,
    EconomyWallet, EquipmentComponent, OfferState, ShopLockState, StarRank, StreakState,
    SynthesizedEquipment, UnitPosition, evaluate_bonds, level_odds, streak_bonus_for, synthesize,
    xp_to_next_level,
};
use ef_mtg_tutorial::GuidanceLevel;
use ef_roguelike_core::{
    CurioKind, DayNightPhase, DomainKind, EquationStatus, EquationTier, HsrPath, MapVoteTally,
    NodeId, ProtocolModifiers, RoguelikeRunState, VisitState, add_blessing_counts,
};
use ef_roguelike_pvpve::{
    BetrayalLobbyRule, BetrayalMode, PvPvERaidState, RedactedAllegianceView, RedactedPvPvEView,
    SuspicionTier, redact_pvpve_for_seat,
};
use ef_vfx_summon::BETRAYAL_STINGER_CUE_ID;
use serde::{Deserialize, Serialize};

/// Canonical Currency Wars gold thresholds yielding `+1g` interest each.
pub const INTEREST_THRESHOLDS: [u32; 5] = [10, 20, 30, 40, 50];

/// Interest step size in gold.
const INTEREST_STEP_GOLD: u32 = 10;

/// Reachability state displayed on a plane DAG node card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeReachability {
    /// Node currently occupied by the expedition.
    Current,
    /// Unvisited node reachable via one forward edge from the current node.
    ReachableNext,
    /// Node already cleared by the expedition.
    Cleared,
    /// Unvisited node not directly reachable on the next step.
    Locked,
}

impl NodeReachability {
    /// Human-readable status label for UI badges and screen readers.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Current => "Current",
            Self::ReachableNext => "Reachable",
            Self::Cleared => "Cleared",
            Self::Locked => "Locked",
        }
    }
}

/// Co-op vote standing for a plane DAG node card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoteLeaderState {
    /// Node does not hold the highest vote tally (or no votes are cast).
    None,
    /// Node holds the sole highest vote tally.
    Leading,
    /// Node is tied for the highest vote tally.
    Tied,
}

/// Display card representing a single node inside a 3-plane DAG map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneNodeCard {
    /// Authoritative node identifier.
    pub node_id: NodeId,
    /// 1-based plane number (`1..=3`).
    pub plane: u8,
    /// Zero-based row depth within the plane.
    pub row: usize,
    /// Column index within the row.
    pub column: usize,
    /// Encounter domain type.
    pub kind: DomainKind,
    /// Authoritative traversal state.
    pub visit_state: VisitState,
    /// Derived reachability badge relative to the current expedition node.
    pub reachability: NodeReachability,
    /// Legal outgoing node IDs.
    pub next_nodes: Vec<NodeId>,
    /// Number of co-op votes currently assigned to this node.
    pub vote_count: usize,
    /// Vote standing relative to other voted nodes.
    pub vote_leader: VoteLeaderState,
}

/// Three-plane Divergent Universe DAG view model with reachability and co-op vote tallies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneMapViewModel {
    /// Run seed backing this map.
    pub seed: u64,
    /// Currently occupied node ID.
    pub current_node: NodeId,
    /// 1-based plane index containing `current_node`.
    pub current_plane: u8,
    /// Total co-op votes recorded on the active tally.
    pub total_votes_cast: usize,
    /// Deterministic winning node resolved using the expedition leader for tie-breaks.
    pub winning_vote_node: Option<NodeId>,
    /// Cards grouped into the 3 planes (`planes[0]` is plane 1, `planes[2]` is plane 3).
    pub planes: Vec<Vec<PlaneNodeCard>>,
}

impl PlaneMapViewModel {
    /// Derives a plane map view model from an authoritative run and optional vote tally.
    #[must_use]
    pub fn from_run(run: &RoguelikeRunState, vote_tally: Option<&MapVoteTally>) -> Self {
        let current_node = run.current_node;
        let current_plane = run
            .map
            .node(current_node)
            .map_or(1, |node| node.plane.get());
        let reachable_next: BTreeSet<NodeId> = run
            .map
            .node(current_node)
            .map(|node| node.next.iter().copied().collect())
            .unwrap_or_default();

        let mut vote_counts: BTreeMap<NodeId, usize> = BTreeMap::new();
        let mut total_votes_cast = 0usize;
        let mut winning_vote_node = None;

        if let Some(tally) = vote_tally {
            for &target in tally.votes().values() {
                let count = vote_counts.entry(target).or_insert(0);
                *count = count.saturating_add(1);
                total_votes_cast = total_votes_cast.saturating_add(1);
            }
            winning_vote_node = tally.resolve_in_mode(&run.mode);
        }

        let max_votes = vote_counts.values().copied().max().unwrap_or(0);
        let leaders_count = if max_votes == 0 {
            0
        } else {
            vote_counts.values().filter(|&&c| c == max_votes).count()
        };

        let planes = run
            .map
            .planes
            .iter()
            .map(|plane_nodes| {
                plane_nodes
                    .iter()
                    .map(|node| {
                        let reachability = match node.visited {
                            VisitState::Current => NodeReachability::Current,
                            VisitState::Cleared => NodeReachability::Cleared,
                            VisitState::Unvisited if reachable_next.contains(&node.id) => {
                                NodeReachability::ReachableNext
                            }
                            VisitState::Unvisited => NodeReachability::Locked,
                        };
                        let vote_count = vote_counts.get(&node.id).copied().unwrap_or(0);
                        let vote_leader = if vote_count > 0 && vote_count == max_votes {
                            if leaders_count == 1 {
                                VoteLeaderState::Leading
                            } else {
                                VoteLeaderState::Tied
                            }
                        } else {
                            VoteLeaderState::None
                        };
                        PlaneNodeCard {
                            node_id: node.id,
                            plane: node.plane.get(),
                            row: node.row,
                            column: node.column,
                            kind: node.kind,
                            visit_state: node.visited,
                            reachability,
                            next_nodes: node.next.clone(),
                            vote_count,
                            vote_leader,
                        }
                    })
                    .collect()
            })
            .collect();

        Self {
            seed: run.map.seed,
            current_node,
            current_plane,
            total_votes_cast,
            winning_vote_node,
            planes,
        }
    }

    /// Returns the number of nodes currently marked [`NodeReachability::ReachableNext`].
    #[must_use]
    pub fn reachable_count(&self) -> usize {
        self.planes
            .iter()
            .flat_map(|plane| plane.iter())
            .filter(|card| card.reachability == NodeReachability::ReachableNext)
            .count()
    }

    /// Builds an accessible region node summarizing plane progress and co-op votes.
    #[must_use]
    pub fn to_accesskit_node(&self) -> AccessKitNode {
        let mut node = AccessKitNode::new(Role::Region);
        node.set_label(format!(
            "Divergent Universe Plane Map (Plane {} of {})",
            self.current_plane,
            self.planes.len()
        ));
        let reachable = self.reachable_count();
        let vote_summary = match self.winning_vote_node {
            Some(winner) => format!("{} vote(s) cast, leading {}", self.total_votes_cast, winner),
            None => "no votes cast".to_owned(),
        };
        node.set_description(format!(
            "Current node {}; {} next domain(s) reachable; {}.",
            self.current_node, reachable, vote_summary
        ));
        node.set_value(format!("seed-{}", self.seed));
        node
    }
}

/// Display card for a single Dual-Path Divergent Equation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquationCardModel {
    /// Stable equation identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Power tier.
    pub tier: EquationTier,
    /// Primary path.
    pub primary_path: HsrPath,
    /// Current pooled weighted blessing count for `primary_path`.
    pub primary_count: u32,
    /// Minimum count required in `primary_path`.
    pub primary_required: u32,
    /// Secondary path.
    pub secondary_path: HsrPath,
    /// Current pooled weighted blessing count for `secondary_path`.
    pub secondary_count: u32,
    /// Minimum count required in `secondary_path`.
    pub secondary_required: u32,
    /// Derived activation status (`Dormant`, `Active`, or `Expanded`).
    pub status: EquationStatus,
    /// Concise effect summary.
    pub effect_summary: String,
}

/// Display badge for a Golden Blood Boon under the current Day/Night phase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoonCardModel {
    /// Stable boon identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Currently active cycle phase.
    pub active_phase: DayNightPhase,
    /// Bonus text matching `active_phase`.
    pub active_bonus: String,
}

/// Display badge for a curio relic inside the HUD strip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurioBadgeModel {
    /// Stable curio identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Classification (standard, weighted path, or negative).
    pub kind: CurioKind,
    /// Concise rules summary.
    pub summary: String,
}

/// Badge summarizing the active Threshold Protocol difficulty tier (`0..=8`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolBadgeModel {
    /// Protocol level (`0..=8`).
    pub level: u8,
    /// Derived difficulty modifiers.
    pub modifiers: ProtocolModifiers,
    /// Concise badge label (e.g. `"Protocol 3"`).
    pub label: String,
}

/// Divergent Universe HUD view model covering Equations, Day/Night phase, Protocol, and Curios.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DivergentHudModel {
    /// Active ambient Day/Night phase.
    pub day_night_phase: DayNightPhase,
    /// Formatted phase badge label.
    pub phase_badge: String,
    /// Threshold Protocol badge.
    pub protocol: ProtocolBadgeModel,
    /// Current shared squad HP.
    pub squad_hp_current: u32,
    /// Maximum shared squad HP.
    pub squad_hp_max: u32,
    /// Dual-Path Equation cards evaluated from pooled blessings.
    pub equations: Vec<EquationCardModel>,
    /// Count of equations currently in [`EquationStatus::Dormant`].
    pub dormant_equation_count: usize,
    /// Count of equations currently in [`EquationStatus::Active`].
    pub active_equation_count: usize,
    /// Count of equations currently in [`EquationStatus::Expanded`].
    pub expanded_equation_count: usize,
    /// Golden Blood Boons with phase-selected active bonus text.
    pub boons: Vec<BoonCardModel>,
    /// Carried curios strip.
    pub curios: Vec<CurioBadgeModel>,
}

impl DivergentHudModel {
    /// Derives the HUD model directly from an authoritative [`RoguelikeRunState`].
    #[must_use]
    pub fn from_run(run: &RoguelikeRunState) -> Self {
        let mut counts = BTreeMap::new();
        for blessings in run.blessings_by_player.values() {
            add_blessing_counts(&mut counts, blessings);
        }

        let statuses: BTreeMap<String, EquationStatus> =
            run.evaluate_equations().into_iter().collect();

        let mut dormant_equation_count = 0usize;
        let mut active_equation_count = 0usize;
        let mut expanded_equation_count = 0usize;

        let equations = run
            .equation_catalog
            .iter()
            .map(|eq| {
                let status = statuses
                    .get(&eq.id)
                    .copied()
                    .unwrap_or(EquationStatus::Dormant);
                match status {
                    EquationStatus::Dormant => {
                        dormant_equation_count = dormant_equation_count.saturating_add(1);
                    }
                    EquationStatus::Active => {
                        active_equation_count = active_equation_count.saturating_add(1);
                    }
                    EquationStatus::Expanded => {
                        expanded_equation_count = expanded_equation_count.saturating_add(1);
                    }
                }
                EquationCardModel {
                    id: eq.id.clone(),
                    name: eq.name.clone(),
                    tier: eq.tier,
                    primary_path: eq.primary_path,
                    primary_count: counts.get(&eq.primary_path).copied().unwrap_or(0),
                    primary_required: eq.primary_required,
                    secondary_path: eq.secondary_path,
                    secondary_count: counts.get(&eq.secondary_path).copied().unwrap_or(0),
                    secondary_required: eq.secondary_required,
                    status,
                    effect_summary: eq.effect_summary.clone(),
                }
            })
            .collect();

        let boons = run
            .boons
            .iter()
            .map(|boon| BoonCardModel {
                id: boon.id.clone(),
                name: boon.name.clone(),
                active_phase: boon.active_phase,
                active_bonus: boon.active_bonus().to_owned(),
            })
            .collect();

        let curios = run
            .curios
            .iter()
            .map(|curio| CurioBadgeModel {
                id: curio.id.clone(),
                name: curio.name.clone(),
                kind: curio.kind,
                summary: curio.summary.clone(),
            })
            .collect();

        let level = run.protocol.level();
        let protocol = ProtocolBadgeModel {
            level,
            modifiers: run.protocol.modifiers(),
            label: format!("Protocol {level}"),
        };

        let phase_badge = format!("Golden Blood: {}", run.day_night_phase);

        Self {
            day_night_phase: run.day_night_phase,
            phase_badge,
            protocol,
            squad_hp_current: run.squad_hp.current,
            squad_hp_max: run.squad_hp.max,
            equations,
            dormant_equation_count,
            active_equation_count,
            expanded_equation_count,
            boons,
            curios,
        }
    }

    /// Builds an accessible region node summarizing equations, phase, protocol, and curios.
    #[must_use]
    pub fn to_accesskit_node(&self) -> AccessKitNode {
        let mut node = AccessKitNode::new(Role::Region);
        node.set_label(format!(
            "Divergent HUD - {} - {}",
            self.protocol.label, self.phase_badge
        ));
        node.set_description(format!(
            "Squad HP {}/{}. Equations: {} dormant, {} active, {} expanded. {} boon(s), {} curio(s).",
            self.squad_hp_current,
            self.squad_hp_max,
            self.dormant_equation_count,
            self.active_equation_count,
            self.expanded_equation_count,
            self.boons.len(),
            self.curios.len()
        ));
        node.set_value(self.phase_badge.clone());
        node
    }
}

/// Whether the player's current gold has hit the maximum interest cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterestCapState {
    /// Additional gold thresholds can still increase round interest.
    BelowCap,
    /// Interest payout is maxed out at `interest_cap`.
    AtCap,
}

/// Exact Currency Wars interest breakpoint indicator (`10 / 20 / 30 / 40 / 50g` and beyond).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterestBreakpoint {
    /// Liquid gold currently held.
    pub current_gold: u32,
    /// Interest earned at the end of the round with current gold.
    pub interest_earned: u32,
    /// Maximum interest gold earnable per round.
    pub interest_cap: u32,
    /// Highest interest gold threshold reached (`0`, `10`, `20`, ..., capped).
    pub active_threshold: u32,
    /// Standard breakpoint markers (`[10, 20, 30, 40, 50]`).
    pub standard_thresholds: [u32; 5],
    /// Next gold threshold that increases interest, or `None` when at cap.
    pub next_breakpoint_gold: Option<u32>,
    /// Additional gold needed to reach `next_breakpoint_gold`, or `None` when at cap.
    pub gold_to_next_breakpoint: Option<u32>,
    /// Whether the interest cap is reached.
    pub cap_state: InterestCapState,
}

impl InterestBreakpoint {
    /// Computes the exact interest payout and delta to the next breakpoint.
    #[must_use]
    pub fn compute(gold: u32, interest_cap: u32) -> Self {
        let raw_tier = gold / INTEREST_STEP_GOLD;
        let interest_earned = raw_tier.min(interest_cap);
        let active_threshold = interest_earned.saturating_mul(INTEREST_STEP_GOLD);

        let (next_breakpoint_gold, gold_to_next_breakpoint, cap_state) =
            if interest_earned >= interest_cap {
                (None, None, InterestCapState::AtCap)
            } else {
                let next_gold = interest_earned
                    .saturating_add(1)
                    .saturating_mul(INTEREST_STEP_GOLD);
                (
                    Some(next_gold),
                    Some(next_gold.saturating_sub(gold)),
                    InterestCapState::BelowCap,
                )
            };

        Self {
            current_gold: gold,
            interest_earned,
            interest_cap,
            active_threshold,
            standard_thresholds: INTEREST_THRESHOLDS,
            next_breakpoint_gold,
            gold_to_next_breakpoint,
            cap_state,
        }
    }
}

/// Active state of a single rung inside the win/loss streak ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreakStepState {
    /// Streak has not reached this rung (or is on a higher rung).
    Inactive,
    /// Rung currently granting the player's bonus gold.
    Active,
}

/// Single rung in the Currency Wars streak bonus ladder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreakLadderEntry {
    /// Short rung label (e.g. `"2-3"`, `"4"`, `"5+"`).
    pub label: String,
    /// Minimum consecutive wins or losses required.
    pub min_streak: u32,
    /// Bonus gold awarded at this rung.
    pub bonus_gold: u32,
    /// Whether this rung is currently active.
    pub state: StreakStepState,
}

/// Streak summary and tiered payout ladder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreakLadderView {
    /// Current streak state from the wallet.
    pub current: StreakState,
    /// Bonus gold currently awarded each round.
    pub active_bonus: u32,
    /// All ladder rungs in ascending order.
    pub ladder: Vec<StreakLadderEntry>,
}

impl StreakLadderView {
    /// Builds the streak ladder from an authoritative [`StreakState`].
    #[must_use]
    pub fn from_streak(current: StreakState) -> Self {
        let count = match current {
            StreakState::Neutral => 0,
            StreakState::WinStreak(n) | StreakState::LossStreak(n) => n,
        };
        let active_bonus = streak_bonus_for(current);
        let rungs = [
            ("2-3", 2u32, 1u32, (2..=3).contains(&count)),
            ("4", 4u32, 2u32, count == 4),
            ("5+", 5u32, 3u32, count >= 5),
        ];
        let ladder = rungs
            .into_iter()
            .map(
                |(label, min_streak, bonus_gold, is_active)| StreakLadderEntry {
                    label: label.to_owned(),
                    min_streak,
                    bonus_gold,
                    state: if is_active {
                        StreakStepState::Active
                    } else {
                        StreakStepState::Inactive
                    },
                },
            )
            .collect();
        Self {
            current,
            active_bonus,
            ladder,
        }
    }
}

/// Highlight badge surfaced on a shop offer based on owned unit copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StarMergeBadge {
    /// Zero matching `1*` copies owned.
    None,
    /// One matching `1*` copy owned.
    SingleOwned {
        /// Matching `1*` count on board/bench.
        owned_one_stars: usize,
    },
    /// Two matching `1*` copies owned - buying completes a `2*` merge!
    PairOwned {
        /// Matching `1*` count on board/bench.
        owned_one_stars: usize,
    },
    /// Two `1*` and at least two `2*` copies owned - buying cascades to `3*`!
    ReadyToCascade {
        /// Matching `1*` count on board/bench.
        owned_one_stars: usize,
        /// Matching `2*` count on board/bench.
        owned_two_stars: usize,
    },
}

impl StarMergeBadge {
    /// Computes the highlight badge for `unit_id` against the player's current roster.
    #[must_use]
    pub fn evaluate(unit_id: &str, board: &CurrencyBoard) -> Self {
        let mut owned_one_stars = 0usize;
        let mut owned_two_stars = 0usize;
        for unit in &board.units {
            if unit.unit_id == unit_id {
                match unit.star {
                    StarRank::One => owned_one_stars = owned_one_stars.saturating_add(1),
                    StarRank::Two => owned_two_stars = owned_two_stars.saturating_add(1),
                    StarRank::Three => {}
                }
            }
        }
        if owned_one_stars >= 2 && owned_two_stars >= 2 {
            Self::ReadyToCascade {
                owned_one_stars,
                owned_two_stars,
            }
        } else if owned_one_stars == 2 {
            Self::PairOwned { owned_one_stars }
        } else if owned_one_stars == 1 {
            Self::SingleOwned { owned_one_stars }
        } else {
            Self::None
        }
    }
}

/// Display card for a single Currency Wars shop slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShopOfferCard {
    /// Zero-based shop slot index.
    pub slot: usize,
    /// Unit template identifier.
    pub unit_id: String,
    /// Unit display name.
    pub name: String,
    /// Gold cost (`1..=5`).
    pub cost: u8,
    /// Faction bond traits carried by this unit.
    pub traits: Vec<BondTrait>,
    /// Availability state (`Available` or `Sold`).
    pub state: OfferState,
    /// Star-merge pair/cascade highlight badge.
    pub merge_badge: StarMergeBadge,
}

/// Bond breakpoint progress row separating `OnField` and `OffField` unique contributors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BondTrackerEntry {
    /// Faction trait tracked by this row.
    pub trait_kind: BondTrait,
    /// Total unique deployed (`OnField` + `OffField`) unit count from `evaluate_bonds`.
    pub count: usize,
    /// Active breakpoint tier (`Inactive`, `Bronze`, `Silver`, `Gold`).
    pub breakpoint: BondBreakpoint,
    /// Unique units carrying this trait positioned `OnField`.
    pub on_field_count: usize,
    /// Unique units carrying this trait positioned `OffField`.
    pub off_field_count: usize,
    /// Next breakpoint count (`2`, `4`, or `6`), or `None` at `Gold`.
    pub next_breakpoint: Option<usize>,
}

/// Symmetric equipment synthesis anvil preview card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynthesisAnvilPreview {
    /// Selected component pair in user selection order.
    pub selected_pair: [EquipmentComponent; 2],
    /// Canonicalized synthesized equipment produced by `ef_currency_wars::synthesize`.
    pub result: SynthesizedEquipment,
}

impl SynthesisAnvilPreview {
    /// Previews the symmetric synthesis output for any pair `(a, b)`.
    #[must_use]
    pub fn preview(a: EquipmentComponent, b: EquipmentComponent) -> Self {
        Self {
            selected_pair: [a, b],
            result: synthesize(a, b),
        }
    }
}

/// Currency Wars shop, economy, interest, star-merge, bond, and anvil view model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrencyShopViewModel {
    /// Seat ID represented by this view model.
    pub seat_id: u32,
    /// Current liquid gold.
    pub gold: u32,
    /// Commander deployment level (`3..=10`).
    pub level: u8,
    /// Experience toward the next level.
    pub xp: u32,
    /// XP required to advance to `level + 1`, or `None` at max level.
    pub xp_to_next_level: Option<u32>,
    /// Shop tier odds `[t1, t2, t3, t4, t5]` summing to `100`.
    pub level_odds: [u8; 5],
    /// Remaining free shop refreshes.
    pub free_rolls: u32,
    /// Current shop lock state (`Unlocked` or `Locked`).
    pub shop_lock: ShopLockState,
    /// Exact interest breakpoint breakdown.
    pub interest: InterestBreakpoint,
    /// Win/loss streak bonus ladder.
    pub streak_ladder: StreakLadderView,
    /// Current shop offer cards with Star-Merge highlight badges.
    pub offers: Vec<ShopOfferCard>,
    /// Deployed bond tracker sorted by `BondTrait`.
    pub bonds: Vec<BondTrackerEntry>,
    /// Deployed unit count across `OnField` + `OffField`.
    pub deployed_count: usize,
    /// Maximum allowed deployed units.
    pub max_deployed: usize,
    /// Current bench occupancy.
    pub bench_count: usize,
    /// Total bench capacity including investment perks.
    pub bench_capacity: usize,
    /// Uncombined base crafting components available in stash.
    pub component_stash: Vec<EquipmentComponent>,
    /// Optional equipment synthesis anvil preview.
    pub synthesis_preview: Option<SynthesisAnvilPreview>,
}

impl CurrencyShopViewModel {
    /// Derives a shop view model from an authoritative wallet, board, and optional synthesis pair.
    #[must_use]
    pub fn from_wallet_and_board(
        seat_id: u32,
        wallet: &EconomyWallet,
        board: &CurrencyBoard,
        component_stash: &[EquipmentComponent],
        synthesis_pair: Option<[EquipmentComponent; 2]>,
    ) -> Self {
        let interest = InterestBreakpoint::compute(wallet.gold, wallet.interest_cap);
        let streak_ladder = StreakLadderView::from_streak(wallet.streak);
        let offers = board
            .shop
            .iter()
            .map(|offer| ShopOfferCard {
                slot: offer.slot,
                unit_id: offer.unit.unit_id.clone(),
                name: offer.unit.name.clone(),
                cost: offer.unit.cost,
                traits: offer.unit.traits.clone(),
                state: offer.purchased,
                merge_badge: match offer.purchased {
                    OfferState::Available => StarMergeBadge::evaluate(&offer.unit.unit_id, board),
                    OfferState::Sold => StarMergeBadge::None,
                },
            })
            .collect();

        let bond_statuses = evaluate_bonds(&board.units);
        let bonds = build_bond_tracker(&bond_statuses, &board.units);

        let synthesis_preview = synthesis_pair.map(|[a, b]| SynthesisAnvilPreview::preview(a, b));

        Self {
            seat_id,
            gold: wallet.gold,
            level: wallet.level,
            xp: wallet.xp,
            xp_to_next_level: xp_to_next_level(wallet.level),
            level_odds: level_odds(wallet.level),
            free_rolls: wallet.free_rolls,
            shop_lock: wallet.shop_locked,
            interest,
            streak_ladder,
            offers,
            bonds,
            deployed_count: board.deployed_count(),
            max_deployed: wallet.max_deployed(),
            bench_count: board.bench_count(),
            bench_capacity: board.bench_capacity(wallet),
            component_stash: component_stash.to_vec(),
            synthesis_preview,
        }
    }

    /// Derives a shop view model for one seat inside a [`CoOpRaidLedger`].
    #[must_use]
    pub fn from_coop_seat(
        seat: &CoOpSeatState,
        synthesis_pair: Option<[EquipmentComponent; 2]>,
    ) -> Self {
        Self::from_wallet_and_board(
            seat.player.0,
            &seat.wallet,
            &seat.board,
            &seat.component_stash,
            synthesis_pair,
        )
    }

    /// Builds a shop view model for `viewer_seat` with pooled co-op bonds from the entire ledger.
    #[must_use]
    pub fn from_coop_ledger_pooled(
        ledger: &CoOpRaidLedger,
        viewer_seat: u32,
        synthesis_pair: Option<[EquipmentComponent; 2]>,
    ) -> Option<Self> {
        let seat = ledger.seats().iter().find(|s| s.player.0 == viewer_seat)?;
        let mut model = Self::from_coop_seat(seat, synthesis_pair);
        let pooled_units: Vec<_> = ledger
            .seats()
            .iter()
            .flat_map(|s| s.board.units.iter().cloned())
            .collect();
        let pooled_statuses = ledger.evaluate_coop_bonds();
        model.bonds = build_bond_tracker(&pooled_statuses, &pooled_units);
        Some(model)
    }

    /// Builds an accessible region node summarizing gold, interest delta, lock state, and merges.
    #[must_use]
    pub fn to_accesskit_node(&self) -> AccessKitNode {
        let mut node = AccessKitNode::new(Role::Region);
        let lock_label = match self.shop_lock {
            ShopLockState::Unlocked => "Unlocked",
            ShopLockState::Locked => "Locked",
        };
        node.set_label(format!(
            "Currency Wars Shop - {}g - {}",
            self.gold, lock_label
        ));
        let interest_text = match (
            self.interest.next_breakpoint_gold,
            self.interest.gold_to_next_breakpoint,
        ) {
            (Some(next_gold), Some(delta)) => {
                format!(
                    "Interest {}g earned ({}g to {}g)",
                    self.interest.interest_earned, delta, next_gold
                )
            }
            _ => format!(
                "Interest {}g earned (cap reached)",
                self.interest.interest_earned
            ),
        };
        let pair_count = self
            .offers
            .iter()
            .filter(|offer| {
                matches!(
                    offer.merge_badge,
                    StarMergeBadge::PairOwned { .. } | StarMergeBadge::ReadyToCascade { .. }
                )
            })
            .count();
        node.set_description(format!(
            "Level {}. {}. Deployed {}/{}. {} merge-ready offer(s). {} bond(s) tracked.",
            self.level,
            interest_text,
            self.deployed_count,
            self.max_deployed,
            pair_count,
            self.bonds.len()
        ));
        node.set_value(format!("{}g", self.gold));
        node
    }
}

fn build_bond_tracker(
    statuses: &BTreeMap<BondTrait, BondStatus>,
    units: &[ef_currency_wars::RosterUnit],
) -> Vec<BondTrackerEntry> {
    let mut on_field: BTreeMap<BondTrait, BTreeSet<&str>> = BTreeMap::new();
    let mut off_field: BTreeMap<BondTrait, BTreeSet<&str>> = BTreeMap::new();

    for unit in units {
        match unit.position {
            UnitPosition::OnField => {
                for &trait_kind in &unit.traits {
                    on_field
                        .entry(trait_kind)
                        .or_default()
                        .insert(unit.unit_id.as_str());
                }
            }
            UnitPosition::OffField => {
                for &trait_kind in &unit.traits {
                    off_field
                        .entry(trait_kind)
                        .or_default()
                        .insert(unit.unit_id.as_str());
                }
            }
            UnitPosition::Bench => {}
        }
    }

    statuses
        .iter()
        .map(|(&trait_kind, status)| {
            let next_breakpoint = match status.breakpoint {
                BondBreakpoint::Inactive => Some(2),
                BondBreakpoint::Bronze => Some(4),
                BondBreakpoint::Silver => Some(6),
                BondBreakpoint::Gold => None,
            };
            BondTrackerEntry {
                trait_kind,
                count: status.count,
                breakpoint: status.breakpoint,
                on_field_count: on_field.get(&trait_kind).map_or(0, BTreeSet::len),
                off_field_count: off_field.get(&trait_kind).map_or(0, BTreeSet::len),
                next_breakpoint,
            }
        })
        .collect()
}

/// Lobby opt-in rule badge rendered on the PvPvE HUD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LobbyRuleBadge {
    /// Strict co-op mode; betrayal actions fail closed.
    PureCoOpOnly {
        /// Human-readable status badge text.
        label: String,
    },
    /// Experimental PvPvE betrayal enabled with extraction threshold and syndicate cap.
    PvPvEBetrayalEnabled {
        /// Stash value required to extract via Dumpster Escape Pod.
        extraction_stash_target: u32,
        /// Maximum seats permitted per Trash Syndicate.
        max_syndicate_size: usize,
        /// Human-readable status badge text.
        label: String,
    },
}

impl LobbyRuleBadge {
    /// Maps an authoritative [`BetrayalLobbyRule`] into a display badge.
    #[must_use]
    pub fn from_rule(rule: BetrayalLobbyRule) -> Self {
        match rule {
            BetrayalLobbyRule::PureCoOpOnly => Self::PureCoOpOnly {
                label: "Pure Co-Op Only (Betrayal Disabled)".to_owned(),
            },
            BetrayalLobbyRule::PvPvEBetrayalEnabled {
                extraction_stash_target,
                max_syndicate_size,
            } => Self::PvPvEBetrayalEnabled {
                extraction_stash_target,
                max_syndicate_size,
                label: format!(
                    "PvPvE Betrayal Enabled (Extract {extraction_stash_target} stash, Syndicate cap {max_syndicate_size})"
                ),
            },
        }
    }
}

/// Status of the Dumpster Extraction progress bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractionBarStatus {
    /// Lobby is `PureCoOpOnly`; extraction is disabled.
    HiddenNoExtractionTarget,
    /// Stash is below the extraction target.
    Accumulating,
    /// Stash meets or exceeds target and extraction can trigger.
    ReadyToExtract,
    /// Extraction victory has already occurred.
    Extracted,
}

/// Dumpster Escape Pod extraction progress bar derived solely from viewer-visible stash data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractionProgressModel {
    /// Viewer-visible stash contributing to extraction (own covert stash, own overt/syndicate stash, or `0`).
    pub current_stash: u32,
    /// Target stash value set by the lobby rule (`0` when `PureCoOpOnly`).
    pub target_stash: u32,
    /// Clamped integer completion percentage (`0..=100`).
    pub percent_complete: u8,
    /// Semantic progress bar state.
    pub status: ExtractionBarStatus,
}

/// Relationship between the viewer seat and a displayed seat card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatViewerRelation {
    /// Card represents the local viewer's own seat.
    SelfSeat,
    /// Card represents another seat at the table.
    OtherSeat,
}

/// Redacted allegiance projection mirrored from [`RedactedAllegianceView`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatDisplayRole {
    /// Shown for true Loyalists and covert raccoons viewed by other seats (never leaks covert status).
    LoyalistOrUnproven {
        /// Coarse public suspicion tier only.
        suspicion_tier: SuspicionTier,
    },
    /// Shown strictly to the covert raccoon viewing its own seat.
    SelfCovertRaccoon {
        /// Exact hidden suspicion score.
        suspicion: u8,
        /// Coarse public suspicion tier.
        suspicion_tier: SuspicionTier,
        /// Exact stolen gold amassed covertly.
        stolen_gold: u32,
        /// Unplanted contraband curios held privately.
        contraband_curios: Vec<String>,
    },
    /// Public projection for an unmasked or self-declared overt raccoon.
    PublicOvertRaccoon {
        /// Detached personal HP pool.
        personal_hp: u32,
        /// Public bounty offered to Loyalists.
        bounty_gold: u32,
        /// Declared betrayal stance.
        mode: BetrayalMode,
        /// Public heist stash value.
        stash_value: u32,
    },
    /// Public projection for a Trash Syndicate member.
    PublicSyndicate {
        /// Shared syndicate identifier.
        syndicate_id: u8,
        /// Detached personal HP pool.
        personal_hp: u32,
        /// Public bounty offered to Loyalists.
        bounty_gold: u32,
        /// Public contribution to the syndicate's pooled stash.
        stash_value: u32,
    },
}

impl SeatDisplayRole {
    /// Converts an authoritative [`RedactedAllegianceView`] without adding any unredacted data.
    #[must_use]
    pub fn from_redacted(view: &RedactedAllegianceView) -> Self {
        match view {
            RedactedAllegianceView::LoyalistOrUnproven { suspicion_tier } => {
                Self::LoyalistOrUnproven {
                    suspicion_tier: *suspicion_tier,
                }
            }
            RedactedAllegianceView::SelfCovertRaccoon {
                suspicion,
                suspicion_tier,
                stolen_gold,
                contraband_curios,
            } => Self::SelfCovertRaccoon {
                suspicion: *suspicion,
                suspicion_tier: *suspicion_tier,
                stolen_gold: *stolen_gold,
                contraband_curios: contraband_curios.clone(),
            },
            RedactedAllegianceView::PublicOvertRaccoon {
                personal_hp,
                bounty_gold,
                mode,
                stash_value,
            } => Self::PublicOvertRaccoon {
                personal_hp: *personal_hp,
                bounty_gold: *bounty_gold,
                mode: *mode,
                stash_value: *stash_value,
            },
            RedactedAllegianceView::PublicSyndicate {
                syndicate_id,
                personal_hp,
                bounty_gold,
                stash_value,
            } => Self::PublicSyndicate {
                syndicate_id: *syndicate_id,
                personal_hp: *personal_hp,
                bounty_gold: *bounty_gold,
                stash_value: *stash_value,
            },
        }
    }
}

/// Redacted seat card rendered inside the Trashy Raccoon HUD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatAllegianceCard {
    /// Seat identifier (`PlayerId.0`).
    pub seat_id: u32,
    /// Whether this card belongs to the local viewer or another seat.
    pub viewer_relation: SeatViewerRelation,
    /// Fog-of-war redacted role projection.
    pub role: SeatDisplayRole,
}

/// Availability status for a PvPvE action button label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionAvailability {
    /// Button can be triggered by the viewer in the current role.
    Available,
    /// Button is disabled because the lobby is `PureCoOpOnly`.
    DisabledPureCoOp,
    /// Button is not applicable to the viewer's current public/self role.
    UnavailableInRole,
}

/// Action button label presented on the Trashy Raccoon HUD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaccoonActionLabel {
    /// Stable action identifier.
    pub action_id: String,
    /// Player-facing action button label.
    pub label: String,
    /// Whether the action is available in the current lobby and viewer role.
    pub availability: ActionAvailability,
}

/// Whether the betrayal stinger cue from `ef-vfx-summon` has been emitted publicly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BetrayalStingerState {
    /// No betrayal or unmask stinger has fired yet.
    Silent,
    /// Public betrayal stinger fired.
    Triggered {
        /// Canonical stinger cue identifier.
        cue_id: String,
    },
}

/// Seat-redacted PvPvE Trashy Raccoon HUD view model.
///
/// Guarantees that a Loyalist viewer never receives covert raccoon allegiance,
/// exact suspicion scores, stolen gold totals, or contraband curio lists for
/// another seat - only the coarse public [`SuspicionTier`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashyRaccoonHudModel {
    /// Seat ID for which this HUD snapshot is redacted.
    pub viewer_seat: u32,
    /// Lobby opt-in rule badge.
    pub lobby_rule: LobbyRuleBadge,
    /// Public shared party gold pool.
    pub shared_loot_gold: u32,
    /// Public shared Loyalist squad HP.
    pub loyalist_squad_hp: u32,
    /// Public table chaos meter.
    pub chaos_meter: u32,
    /// Cumulative false-accusation compensation paid to the table.
    pub table_compensation_paid: u32,
    /// Seat cards in deterministic `seat_id` order.
    pub seats: Vec<SeatAllegianceCard>,
    /// Negative curios planted specifically on `viewer_seat`.
    pub own_planted_curios: Vec<String>,
    /// Dumpster Extraction progress bar derived solely from viewer-visible stash.
    pub extraction_progress: ExtractionProgressModel,
    /// Public betrayal stinger presentation state.
    pub stinger_state: BetrayalStingerState,
    /// Context-appropriate action button labels.
    pub available_actions: Vec<RaccoonActionLabel>,
}

impl TrashyRaccoonHudModel {
    /// Projects an authoritative [`PvPvERaidState`] through `redact_pvpve_for_seat`.
    ///
    /// Returns `None` if `viewer_seat` is not seated in `state` (fails closed).
    #[must_use]
    pub fn from_raid_state(state: &PvPvERaidState, viewer_seat: u32) -> Option<Self> {
        let viewer_id = state.seats.keys().copied().find(|p| p.0 == viewer_seat)?;
        let redacted = redact_pvpve_for_seat(state, viewer_id);
        let extracted = state
            .extraction_winners
            .as_ref()
            .is_some_and(|w| !w.is_empty());
        Some(Self::from_redacted_with_extraction(&redacted, extracted))
    }

    /// Builds a HUD model from an already-redacted [`RedactedPvPvEView`].
    #[must_use]
    pub fn from_redacted_view(view: &RedactedPvPvEView) -> Self {
        Self::from_redacted_with_extraction(view, false)
    }

    fn from_redacted_with_extraction(view: &RedactedPvPvEView, already_extracted: bool) -> Self {
        let viewer_seat = view.viewer.0;
        let seats: Vec<SeatAllegianceCard> =
            view.seats
                .iter()
                .map(|(&player, allegiance)| {
                    let is_self = player.0 == viewer_seat;
                    // Defense-in-depth fog-of-war guard: never surface another seat's
                    // covert allegiance, exact suspicion, stolen gold, or contraband curios
                    // even if given a tampered or misconstructed RedactedPvPvEView.
                    let role =
                        match allegiance {
                            RedactedAllegianceView::SelfCovertRaccoon {
                                suspicion_tier, ..
                            } if !is_self => SeatDisplayRole::LoyalistOrUnproven {
                                suspicion_tier: *suspicion_tier,
                            },
                            other => SeatDisplayRole::from_redacted(other),
                        };
                    SeatAllegianceCard {
                        seat_id: player.0,
                        viewer_relation: if is_self {
                            SeatViewerRelation::SelfSeat
                        } else {
                            SeatViewerRelation::OtherSeat
                        },
                        role,
                    }
                })
                .collect();

        let viewer_role = seats
            .iter()
            .find(|card| card.seat_id == viewer_seat)
            .map(|card| &card.role);

        let extraction_progress =
            compute_extraction_progress(view.lobby_rule, viewer_role, &seats, already_extracted);

        let stinger_state = if view
            .emitted_cues
            .iter()
            .any(|cue| cue == BETRAYAL_STINGER_CUE_ID)
        {
            BetrayalStingerState::Triggered {
                cue_id: BETRAYAL_STINGER_CUE_ID.to_owned(),
            }
        } else {
            BetrayalStingerState::Silent
        };

        let available_actions = build_action_labels(view.lobby_rule, viewer_role);

        Self {
            viewer_seat,
            lobby_rule: LobbyRuleBadge::from_rule(view.lobby_rule),
            shared_loot_gold: view.shared_loot_gold,
            loyalist_squad_hp: view.loyalist_squad_hp,
            chaos_meter: view.chaos_meter,
            table_compensation_paid: view.table_compensation_paid,
            seats,
            own_planted_curios: view.own_planted_curios.clone(),
            extraction_progress,
            stinger_state,
            available_actions,
        }
    }

    /// Builds an accessible region node strictly respecting seat fog-of-war redaction.
    #[must_use]
    pub fn to_accesskit_node(&self) -> AccessKitNode {
        let mut node = AccessKitNode::new(Role::Region);
        let rule_label = match &self.lobby_rule {
            LobbyRuleBadge::PureCoOpOnly { label }
            | LobbyRuleBadge::PvPvEBetrayalEnabled { label, .. } => label.as_str(),
        };
        node.set_label(format!("Trashy Raccoon Raid HUD - {rule_label}"));

        let seat_summaries: Vec<String> = self
            .seats
            .iter()
            .map(|seat| match &seat.role {
                SeatDisplayRole::LoyalistOrUnproven { suspicion_tier } => {
                    format!("Seat {}: {:?}", seat.seat_id, suspicion_tier)
                }
                SeatDisplayRole::SelfCovertRaccoon {
                    suspicion,
                    stolen_gold,
                    ..
                } => {
                    format!(
                        "Seat {} (you, covert): suspicion {}, stash {}g",
                        seat.seat_id, suspicion, stolen_gold
                    )
                }
                SeatDisplayRole::PublicOvertRaccoon {
                    bounty_gold,
                    stash_value,
                    ..
                } => {
                    format!(
                        "Seat {} (overt raccoon): stash {}, bounty {}g",
                        seat.seat_id, stash_value, bounty_gold
                    )
                }
                SeatDisplayRole::PublicSyndicate {
                    syndicate_id,
                    stash_value,
                    ..
                } => {
                    format!(
                        "Seat {} (syndicate #{}): stash {}",
                        seat.seat_id, syndicate_id, stash_value
                    )
                }
            })
            .collect();

        node.set_description(format!(
            "Shared loot {}g, Squad HP {}, Chaos {}. Extraction {}% ({}/{}). {}",
            self.shared_loot_gold,
            self.loyalist_squad_hp,
            self.chaos_meter,
            self.extraction_progress.percent_complete,
            self.extraction_progress.current_stash,
            self.extraction_progress.target_stash,
            seat_summaries.join("; ")
        ));
        if matches!(self.stinger_state, BetrayalStingerState::Triggered { .. }) {
            node.set_live(Live::Assertive);
        }
        node.set_value(format!("{}%", self.extraction_progress.percent_complete));
        node
    }
}

fn compute_extraction_progress(
    lobby_rule: BetrayalLobbyRule,
    viewer_role: Option<&SeatDisplayRole>,
    seats: &[SeatAllegianceCard],
    already_extracted: bool,
) -> ExtractionProgressModel {
    let BetrayalLobbyRule::PvPvEBetrayalEnabled {
        extraction_stash_target,
        ..
    } = lobby_rule
    else {
        return ExtractionProgressModel {
            current_stash: 0,
            target_stash: 0,
            percent_complete: 0,
            status: ExtractionBarStatus::HiddenNoExtractionTarget,
        };
    };

    // Only expose the viewer's own covert stash or publicly visible overt/syndicate stash.
    // Never aggregate another seat's hidden covert stash.
    let current_stash = match viewer_role {
        Some(SeatDisplayRole::SelfCovertRaccoon {
            stolen_gold,
            contraband_curios,
            ..
        }) => {
            let curio_bonus = u32::try_from(contraband_curios.len())
                .unwrap_or(u32::MAX)
                .saturating_mul(10);
            stolen_gold.saturating_add(curio_bonus)
        }
        Some(SeatDisplayRole::PublicOvertRaccoon { stash_value, .. }) => *stash_value,
        Some(SeatDisplayRole::PublicSyndicate { syndicate_id, .. }) => seats
            .iter()
            .filter_map(|seat| match &seat.role {
                SeatDisplayRole::PublicSyndicate {
                    syndicate_id: id,
                    stash_value,
                    ..
                } if id == syndicate_id => Some(*stash_value),
                _ => None,
            })
            .fold(0u32, u32::saturating_add),
        Some(SeatDisplayRole::LoyalistOrUnproven { .. }) | None => 0,
    };

    let percent_complete = if extraction_stash_target == 0 {
        100
    } else {
        let pct = u64::from(current_stash).saturating_mul(100) / u64::from(extraction_stash_target);
        u8::try_from(pct.min(100)).unwrap_or(100)
    };

    let status = if already_extracted {
        ExtractionBarStatus::Extracted
    } else if current_stash >= extraction_stash_target {
        ExtractionBarStatus::ReadyToExtract
    } else {
        ExtractionBarStatus::Accumulating
    };

    ExtractionProgressModel {
        current_stash,
        target_stash: extraction_stash_target,
        percent_complete,
        status,
    }
}

fn build_action_labels(
    lobby_rule: BetrayalLobbyRule,
    viewer_role: Option<&SeatDisplayRole>,
) -> Vec<RaccoonActionLabel> {
    if matches!(lobby_rule, BetrayalLobbyRule::PureCoOpOnly) {
        return vec![
            RaccoonActionLabel {
                action_id: "enter_covert".to_owned(),
                label: "Slip Into Covert Role (Disabled)".to_owned(),
                availability: ActionAvailability::DisabledPureCoOp,
            },
            RaccoonActionLabel {
                action_id: "accuse_seat".to_owned(),
                label: "Accuse Seat (Disabled)".to_owned(),
                availability: ActionAvailability::DisabledPureCoOp,
            },
            RaccoonActionLabel {
                action_id: "dumpster_extraction".to_owned(),
                label: "Dumpster Extraction (Disabled)".to_owned(),
                availability: ActionAvailability::DisabledPureCoOp,
            },
        ];
    }

    match viewer_role {
        Some(SeatDisplayRole::SelfCovertRaccoon { .. }) => vec![
            RaccoonActionLabel {
                action_id: "rummage_trashcan".to_owned(),
                label: "Rummage Trashcan".to_owned(),
                availability: ActionAvailability::Available,
            },
            RaccoonActionLabel {
                action_id: "skim_shared_loot".to_owned(),
                label: "Skim Shared Loot".to_owned(),
                availability: ActionAvailability::Available,
            },
            RaccoonActionLabel {
                action_id: "slip_negative_curio".to_owned(),
                label: "Slip Negative Curio".to_owned(),
                availability: ActionAvailability::Available,
            },
            RaccoonActionLabel {
                action_id: "trigger_overt_betrayal".to_owned(),
                label: "Declare Overt Betrayal".to_owned(),
                availability: ActionAvailability::Available,
            },
        ],
        Some(
            SeatDisplayRole::PublicOvertRaccoon { .. } | SeatDisplayRole::PublicSyndicate { .. },
        ) => {
            vec![
                RaccoonActionLabel {
                    action_id: "rummage_trashcan".to_owned(),
                    label: "Rummage Trashcan".to_owned(),
                    availability: ActionAvailability::Available,
                },
                RaccoonActionLabel {
                    action_id: "dumpster_extraction".to_owned(),
                    label: "Attempt Dumpster Extraction".to_owned(),
                    availability: ActionAvailability::Available,
                },
                RaccoonActionLabel {
                    action_id: "accuse_seat".to_owned(),
                    label: "Accuse Seat".to_owned(),
                    availability: ActionAvailability::UnavailableInRole,
                },
            ]
        }
        Some(SeatDisplayRole::LoyalistOrUnproven { .. }) | None => vec![
            RaccoonActionLabel {
                action_id: "accuse_seat".to_owned(),
                label: "Accuse Suspect Seat".to_owned(),
                availability: ActionAvailability::Available,
            },
            RaccoonActionLabel {
                action_id: "enter_covert".to_owned(),
                label: "Slip Into Covert Role".to_owned(),
                availability: ActionAvailability::Available,
            },
            RaccoonActionLabel {
                action_id: "trigger_overt_betrayal".to_owned(),
                label: "Declare Overt Betrayal".to_owned(),
                availability: ActionAvailability::Available,
            },
        ],
    }
}

/// Topic covered by an adaptive roguelike onboarding hint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HintTopic {
    /// Dual-path Equation activation and expansion rules.
    DualPathEquations,
    /// Currency Wars `10/20/30/40/50g` interest breakpoints.
    InterestBreakpoints,
    /// Automatic 3-copy Star-Merge and 2-copy pair highlight.
    StarMerge,
    /// Experimental PvPvE betrayal opt-in and redaction rules.
    PvPvEOptIn,
}

/// Visibility mode mapped directly from [`GuidanceLevel`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HintVisibility {
    /// Full plain-language onboarding cards displayed proactively (`HandHeld`).
    ProactiveExpanded,
    /// Concise single-sentence coaching cards (`ContextualHints`).
    ContextualCompact,
    /// Short on-demand quick reminders (`CoachOnDemand`).
    OnDemandCollapsed,
    /// Quiet HUD with no automatic onboarding cards (`Experienced`).
    MinimalHidden,
}

/// Plain-language onboarding tip tailored to a [`GuidanceLevel`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingHintCard {
    /// Topic covered by this hint.
    pub topic: HintTopic,
    /// Short scannable headline.
    pub headline: String,
    /// Guidance-scaled body copy.
    pub body: String,
    /// Action label for the companion UI button or badge.
    pub suggested_action_label: String,
}

/// `GuidanceLevel`-aware plain-language onboarding hints for roguelike systems.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoguelikeOnboardingHints {
    /// Current adaptive guidance level.
    pub guidance_level: GuidanceLevel,
    /// Visibility policy derived from `guidance_level`.
    pub visibility: HintVisibility,
    /// Active hint cards rendered automatically at this guidance level.
    pub hints: Vec<OnboardingHintCard>,
}

impl Default for RoguelikeOnboardingHints {
    fn default() -> Self {
        Self::for_level(GuidanceLevel::HandHeld)
    }
}

impl RoguelikeOnboardingHints {
    /// Produces onboarding hints calibrated for `level`.
    #[must_use]
    pub fn for_level(level: GuidanceLevel) -> Self {
        let (visibility, hints) = match level {
            GuidanceLevel::HandHeld => (
                HintVisibility::ProactiveExpanded,
                vec![
                    OnboardingHintCard {
                        topic: HintTopic::DualPathEquations,
                        headline: "Dual-Path Equations".to_owned(),
                        body: "Collect blessings from both paths listed on an Equation to turn it from Dormant to Active. Adding extra blessings or enhancing them pushes it to Expanded for a much stronger bonus.".to_owned(),
                        suggested_action_label: "View Equations".to_owned(),
                    },
                    OnboardingHintCard {
                        topic: HintTopic::InterestBreakpoints,
                        headline: "Save Gold For Interest Breakpoints".to_owned(),
                        body: "Every 10 gold you keep at the end of a round earns +1 bonus gold (10, 20, 30, 40, up to 50g by default). Pausing just above a breakpoint speeds up your whole run.".to_owned(),
                        suggested_action_label: "Check Interest Bar".to_owned(),
                    },
                    OnboardingHintCard {
                        topic: HintTopic::StarMerge,
                        headline: "Glowing Pairs Ready To Star-Merge".to_owned(),
                        body: "Buying three identical 1-star units automatically merges them into a stronger 2-star unit, and three 2-star units become 3-star. Shop offers glow whenever you already own a pair.".to_owned(),
                        suggested_action_label: "Spot Glowing Pair".to_owned(),
                    },
                    OnboardingHintCard {
                        topic: HintTopic::PvPvEOptIn,
                        headline: "Pure Co-Op Default & Trashy Raccoon Opt-In".to_owned(),
                        body: "Expeditions start strictly Pure Co-Op so betrayal actions stay disabled unless the lobby opts in. When enabled, Loyalists only see coarse suspicion tiers while covert raccoons hide their stash.".to_owned(),
                        suggested_action_label: "Review Lobby Rule".to_owned(),
                    },
                ],
            ),
            GuidanceLevel::ContextualHints => (
                HintVisibility::ContextualCompact,
                vec![
                    OnboardingHintCard {
                        topic: HintTopic::DualPathEquations,
                        headline: "Equations".to_owned(),
                        body: "Match both path counts to activate; exceed both (or enhance) to expand.".to_owned(),
                        suggested_action_label: "Equations".to_owned(),
                    },
                    OnboardingHintCard {
                        topic: HintTopic::InterestBreakpoints,
                        headline: "Interest".to_owned(),
                        body: "Hold gold in 10g steps (10/20/30/40/50g) for +1g interest per step.".to_owned(),
                        suggested_action_label: "Interest".to_owned(),
                    },
                    OnboardingHintCard {
                        topic: HintTopic::StarMerge,
                        headline: "Star-Merge".to_owned(),
                        body: "Highlighted shop slots complete a 3-copy Star-Merge upgrade.".to_owned(),
                        suggested_action_label: "Merge Pairs".to_owned(),
                    },
                    OnboardingHintCard {
                        topic: HintTopic::PvPvEOptIn,
                        headline: "PvPvE Opt-In".to_owned(),
                        body: "Betrayal is lobby-gated; other seats show suspicion tiers only.".to_owned(),
                        suggested_action_label: "Lobby Rule".to_owned(),
                    },
                ],
            ),
            GuidanceLevel::CoachOnDemand => (
                HintVisibility::OnDemandCollapsed,
                vec![
                    OnboardingHintCard {
                        topic: HintTopic::DualPathEquations,
                        headline: "Equations (Tip)".to_owned(),
                        body: "Enhanced blessings count double toward Equation activation.".to_owned(),
                        suggested_action_label: "Show Hint".to_owned(),
                    },
                    OnboardingHintCard {
                        topic: HintTopic::InterestBreakpoints,
                        headline: "Interest (Tip)".to_owned(),
                        body: "+1g per 10g held, capped at interest_cap.".to_owned(),
                        suggested_action_label: "Show Hint".to_owned(),
                    },
                    OnboardingHintCard {
                        topic: HintTopic::StarMerge,
                        headline: "Star-Merge (Tip)".to_owned(),
                        body: "3x 1-star -> 2-star; 3x 2-star -> 3-star.".to_owned(),
                        suggested_action_label: "Show Hint".to_owned(),
                    },
                    OnboardingHintCard {
                        topic: HintTopic::PvPvEOptIn,
                        headline: "PvPvE (Tip)".to_owned(),
                        body: "Opt-in lobby rule; Pure Co-Op by default.".to_owned(),
                        suggested_action_label: "Show Hint".to_owned(),
                    },
                ],
            ),
            GuidanceLevel::Experienced => (HintVisibility::MinimalHidden, Vec::new()),
        };

        Self {
            guidance_level: level,
            visibility,
            hints,
        }
    }

    /// Builds an accessible status node summarizing active onboarding guidance.
    #[must_use]
    pub fn to_accesskit_node(&self) -> AccessKitNode {
        let mut node = AccessKitNode::new(Role::Status);
        node.set_label(format!(
            "Roguelike Onboarding Hints ({})",
            self.guidance_level.label()
        ));
        if self.hints.is_empty() {
            node.set_description(
                "Experienced mode active: proactive onboarding hints hidden.".to_owned(),
            );
        } else {
            let joined = self
                .hints
                .iter()
                .map(|hint| hint.headline.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            node.set_description(format!("{} hint(s): {joined}.", self.hints.len()));
        }
        node.set_value(self.guidance_level.label().to_owned());
        node
    }
}
