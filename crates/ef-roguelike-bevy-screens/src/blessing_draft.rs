//! 3-Card Path Blessing draft modal with real-time Resonance & Equation synergy hints.

use ef_divergent_roguelike_session::{
    BlessingRarity, DivergentRunSession, DuelModifier, HsrPath, PathResonanceTier,
    count_blessings_by_path, equation_catalog, evaluate_active_equations, evaluate_path_resonances,
};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

/// Badge describing an already-unlocked Path Resonance for the drafting seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveResonanceBadge {
    /// Governing Path.
    pub path: HsrPath,
    /// Blessing count on this Path.
    pub count: usize,
    /// Unlocked tier.
    pub tier: PathResonanceTier,
    /// Display name.
    pub name: String,
}

/// Badge describing an already-active Dual-Path Divergent Equation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveEquationBadge {
    /// Equation identifier.
    pub id: String,
    /// Display title.
    pub name: String,
    /// Summary effect.
    pub summary: String,
}

/// Selectable blessing card inside [`BlessingDraftModal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlessingCardView {
    /// Index in the 3-card draft offer (`0..3`).
    pub option_index: usize,
    /// Stable catalog identifier.
    pub id: String,
    /// Display title.
    pub name: String,
    /// Governing Path.
    pub path: HsrPath,
    /// Path badge text (e.g. `"Destruction"`).
    pub path_badge: String,
    /// Blessing rarity tier.
    pub rarity: BlessingRarity,
    /// Gameplay effect summary.
    pub summary: String,
    /// Combat/economy modifier preview.
    pub modifier: DuelModifier,
    /// Current blessing count owned for this Path before picking.
    pub owned_path_count: usize,
    /// Resonance tier unlocked immediately if this card is picked.
    pub unlocks_resonance_tier: Option<PathResonanceTier>,
    /// Dual-Path Equations activated immediately if this card is picked.
    pub activates_equations: Vec<String>,
    /// Player-facing synergy callout strings (e.g. `"Unlocks Tier 1 Resonance!"`).
    pub synergy_hints: Vec<String>,
}

/// View-model for the 3-card Path Blessing / Curio Draft modal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlessingDraftModal {
    /// Monotonic offer ID matching the underlying run session.
    pub offer_id: u64,
    /// Seat currently drafting.
    pub drafting_player: PlayerId,
    /// Whether the modal is currently visible (false if user clicked Skip).
    pub visible: bool,
    /// Three selectable Blessing cards.
    pub cards: Vec<BlessingCardView>,
    /// Cosmic Fragment cost to reroll this offer.
    pub reroll_cost: u64,
    /// Rerolls already spent on this offer.
    pub rerolls_used: u32,
    /// Spendable Cosmic Fragment balance for `drafting_player`.
    pub wallet_balance: u64,
    /// Whether `drafting_player` can afford a reroll right now.
    pub can_reroll: bool,
    /// Whether the Skip button is enabled.
    pub can_skip: bool,
    /// Already unlocked Path Resonances for context.
    pub active_resonances: Vec<ActiveResonanceBadge>,
    /// Already activated Equations for context.
    pub active_equations: Vec<ActiveEquationBadge>,
}

impl BlessingDraftModal {
    /// Projects the active Blessing draft offer from `session`, if one is open.
    #[must_use]
    pub fn from_session(
        session: &DivergentRunSession,
        drafting_player: PlayerId,
        dismissed: bool,
    ) -> Option<Self> {
        let offer = session.active_draft()?;
        let seat = session.player(drafting_player)?;
        let counts = count_blessings_by_path(&seat.blessings);
        let current_eqs = evaluate_active_equations(&seat.blessings);
        let current_eq_ids: Vec<&str> = current_eqs.iter().map(|e| e.id.as_str()).collect();
        let all_equations = equation_catalog();

        let cards = offer
            .options
            .iter()
            .enumerate()
            .map(|(option_index, b)| {
                let owned = counts.get(&b.path).copied().unwrap_or(0);
                let after = owned.saturating_add(1);
                let mut synergy_hints = Vec::new();
                let unlocks_resonance_tier = if after == 3 {
                    synergy_hints.push(format!(
                        "Unlocks Tier 1 Resonance! ({}: 3/3)",
                        b.path.display_name()
                    ));
                    Some(PathResonanceTier::Tier1)
                } else if after == 6 {
                    synergy_hints.push(format!(
                        "Unlocks Tier 2 Resonance Formation! ({}: 6/6)",
                        b.path.display_name()
                    ));
                    Some(PathResonanceTier::Tier2)
                } else {
                    None
                };

                let mut activates_equations = Vec::new();
                for eq in &all_equations {
                    if current_eq_ids.contains(&eq.id.as_str()) {
                        continue;
                    }
                    let mut p_count = counts.get(&eq.primary.0).copied().unwrap_or(0);
                    let mut s_count = counts.get(&eq.secondary.0).copied().unwrap_or(0);
                    if eq.primary.0 == b.path {
                        p_count = p_count.saturating_add(1);
                    }
                    if eq.secondary.0 == b.path {
                        s_count = s_count.saturating_add(1);
                    }
                    if p_count >= eq.primary.1 && s_count >= eq.secondary.1 {
                        activates_equations.push(eq.name.clone());
                        synergy_hints.push(format!("Activates Equation: {}!", eq.name));
                    }
                }

                if synergy_hints.is_empty() && owned < 3 {
                    synergy_hints.push(format!(
                        "{} Resonance progress: {after}/3",
                        b.path.display_name()
                    ));
                }

                BlessingCardView {
                    option_index,
                    id: b.id.clone(),
                    name: b.name.clone(),
                    path: b.path,
                    path_badge: b.path.display_name().to_owned(),
                    rarity: b.rarity,
                    summary: b.summary.clone(),
                    modifier: b.modifier,
                    owned_path_count: owned,
                    unlocks_resonance_tier,
                    activates_equations,
                    synergy_hints,
                }
            })
            .collect();

        let active_resonances = evaluate_path_resonances(&seat.blessings)
            .into_iter()
            .map(|r| ActiveResonanceBadge {
                path: r.path,
                count: r.count,
                tier: r.tier,
                name: r.name,
            })
            .collect();

        let active_equations = current_eqs
            .into_iter()
            .map(|e| ActiveEquationBadge {
                id: e.id,
                name: e.name,
                summary: e.summary,
            })
            .collect();

        let wallet_balance = session.ledger().balance_for(drafting_player);
        let can_reroll = wallet_balance >= offer.reroll_cost;

        Some(Self {
            offer_id: offer.offer_id,
            drafting_player,
            visible: !dismissed,
            cards,
            reroll_cost: offer.reroll_cost,
            rerolls_used: offer.rerolls_used,
            wallet_balance,
            can_reroll,
            can_skip: true,
            active_resonances,
            active_equations,
        })
    }
}
