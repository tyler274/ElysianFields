//! CR 601 spell casting cost computation and deterministic mana payment solver.
//!
//! Extends `ef_mtg_rules::{Color, ManaPool, ManaUnit}` with:
//! - Monocolored hybrid ("twobrid") symbols (`2/W`, `2/U`, `2/B`, `2/R`, `2/G`)
//! - Phyrexian symbols (`W/P`, etc.) payable with colored mana or 2 life
//! - Explicit `X` variable generic values chosen during CR 601.2b
//! - Commander tax (`+2` generic per prior cast from the command zone, CR 903.8)
//! - Cost modifiers (increases/taxes, reductions, affinity, convoke) with floor at 0
//! - Atomic payment planning and exact rollback when payment is infeasible

use std::collections::BTreeMap;

use ef_mtg_rules::{Color, ManaPool, ManaUnit};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Life cost paid per Phyrexian symbol when opting not to spend colored mana (CR 107.4f).
pub const PHYREXIAN_LIFE_COST: u32 = 2;

/// Global node-visit budget for the flexible mana backtracking solver.
pub const MAX_FLEX_SOLVER_BRANCHES: u32 = 10_000;

/// A single symbol in a bridge [`ManaCost`], supporting full Commander notation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaSymbol {
    /// Generic mana (`{1}`, `{2}`, ...).
    Generic(u32),
    /// Strictly colorless mana (`{C}`).
    Colorless,
    /// Colored mana (`{W}`, `{U}`, `{B}`, `{R}`, `{G}`).
    Colored(Color),
    /// Two-color hybrid mana (`{W/U}`, etc.).
    Hybrid(Color, Color),
    /// Monocolored hybrid mana (`{2/W}`, etc.) payable with 1 colored or 2 generic mana.
    Twobrid(Color),
    /// Phyrexian mana (`{W/P}`, etc.) payable with 1 colored mana or 2 life.
    Phyrexian(Color),
    /// Variable generic mana (`{X}`) resolved to a chosen non-negative value at cast time.
    VariableX,
}

impl ManaSymbol {
    /// Mana value contribution when the spell is not on the stack (`X = 0`, CR 202.3).
    #[must_use]
    pub const fn mana_value(self) -> u32 {
        match self {
            Self::Generic(n) => n,
            Self::Colorless | Self::Colored(_) | Self::Hybrid(_, _) | Self::Phyrexian(_) => 1,
            Self::Twobrid(_) => 2,
            Self::VariableX => 0,
        }
    }
}

/// Complete mana cost specification for a spell or activated ability.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct ManaCost {
    /// Ordered mana symbols.
    pub symbols: Vec<ManaSymbol>,
}

impl ManaCost {
    /// Constructs a new cost from a list of symbols.
    #[must_use]
    pub fn new(symbols: Vec<ManaSymbol>) -> Self {
        Self { symbols }
    }

    /// Parses compact brace-separated or shorthand mana cost strings (e.g. `"{2}{W/U}{B/P}{2/R}{X}{C}"`).
    pub fn parse(input: &str) -> Result<Self, ManaSolverError> {
        let trimmed = input.trim();
        if trimmed.is_empty() || trimmed == "0" {
            return Ok(Self::default());
        }
        let mut symbols = Vec::new();
        let chars: Vec<char> = trimmed.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '{' {
                let Some(end) = chars[i + 1..].iter().position(|&c| c == '}') else {
                    return Err(ManaSolverError::InvalidCostString {
                        input: input.to_owned(),
                        reason: "unclosed '{'".to_owned(),
                    });
                };
                let token: String = chars[i + 1..i + 1 + end].iter().collect();
                symbols.push(parse_symbol_token(&token, input)?);
                i += end + 2;
            } else if chars[i].is_whitespace() {
                i += 1;
            } else {
                let mut token = String::new();
                if chars[i].is_ascii_digit() {
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        token.push(chars[i]);
                        i += 1;
                    }
                } else {
                    token.push(chars[i]);
                    i += 1;
                }
                symbols.push(parse_symbol_token(&token, input)?);
            }
        }
        Ok(Self { symbols })
    }

    /// Computes base mana value (`X = 0`, CR 202.3).
    #[must_use]
    pub fn mana_value(&self) -> u32 {
        self.symbols
            .iter()
            .copied()
            .fold(0u32, |acc, s| acc.saturating_add(s.mana_value()))
    }

    /// Converts simple colored/generic/colorless symbols to `ef_mtg_rules::ManaCost`.
    /// Twobrid symbols convert to `Generic(2)` as a conservative static approximation.
    #[must_use]
    pub fn to_core_cost(&self) -> ef_mtg_rules::ManaCost {
        let symbols = self
            .symbols
            .iter()
            .map(|&sym| match sym {
                ManaSymbol::Generic(n) => ef_mtg_rules::ManaSymbol::Generic(n),
                ManaSymbol::Colorless => ef_mtg_rules::ManaSymbol::Colorless,
                ManaSymbol::Colored(c) => ef_mtg_rules::ManaSymbol::Colored(c),
                ManaSymbol::Hybrid(a, b) => ef_mtg_rules::ManaSymbol::Hybrid(a, b),
                ManaSymbol::Twobrid(_) => ef_mtg_rules::ManaSymbol::Generic(2),
                ManaSymbol::Phyrexian(c) => ef_mtg_rules::ManaSymbol::Phyrexian(c),
                ManaSymbol::VariableX => ef_mtg_rules::ManaSymbol::VariableX,
            })
            .collect();
        ef_mtg_rules::ManaCost::new(symbols)
    }
}

fn parse_color(ch: char) -> Option<Color> {
    match ch.to_ascii_uppercase() {
        'W' => Some(Color::White),
        'U' => Some(Color::Blue),
        'B' => Some(Color::Black),
        'R' => Some(Color::Red),
        'G' => Some(Color::Green),
        _ => None,
    }
}

fn parse_symbol_token(token: &str, full_input: &str) -> Result<ManaSymbol, ManaSolverError> {
    let t = token.trim().to_ascii_uppercase();
    if t == "X" {
        return Ok(ManaSymbol::VariableX);
    }
    if t == "C" {
        return Ok(ManaSymbol::Colorless);
    }
    if let Ok(n) = t.parse::<u32>() {
        return Ok(ManaSymbol::Generic(n));
    }
    if t.len() == 1
        && let Some(c) = t.chars().next().and_then(parse_color)
    {
        return Ok(ManaSymbol::Colored(c));
    }
    if let Some((left, right)) = t.split_once('/') {
        if right == "P"
            && left.len() == 1
            && let Some(c) = left.chars().next().and_then(parse_color)
        {
            return Ok(ManaSymbol::Phyrexian(c));
        }
        if left == "2"
            && right.len() == 1
            && let Some(c) = right.chars().next().and_then(parse_color)
        {
            return Ok(ManaSymbol::Twobrid(c));
        }
        if left.len() == 1
            && right.len() == 1
            && let (Some(a), Some(b)) = (
                left.chars().next().and_then(parse_color),
                right.chars().next().and_then(parse_color),
            )
        {
            return Ok(ManaSymbol::Hybrid(a, b));
        }
    }
    Err(ManaSolverError::InvalidCostString {
        input: full_input.to_owned(),
        reason: format!("unrecognized symbol '{token}'"),
    })
}

/// Kind of CR 601.2f cost modifier applied before locking total spell cost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CostModifier {
    /// Static generic mana increase (e.g. Thalia, Sphere of Resistance, commander tax).
    GenericIncrease {
        /// Rule or source label.
        label: String,
        /// Additional generic mana required.
        amount: u32,
    },
    /// Generic mana reduction (e.g. medallions,Helm of Awakening).
    GenericReduction {
        /// Rule or source label.
        label: String,
        /// Generic mana subtracted (floor at 0).
        amount: u32,
    },
    /// Affinity reduction subtracting generic mana equal to controlled matching permanents.
    Affinity {
        /// Permanent category label (e.g. "artifacts").
        permanent_kind: String,
        /// Number of matching permanents controlled.
        count: u32,
    },
    /// Convoke reduction: each tapped creature pays 1 generic or 1 colored mana of its color.
    Convoke {
        /// Colors contributed by tapped creatures (`None` pays generic).
        payments: Vec<Option<Color>>,
    },
}

/// Player preferences guiding how flexible symbols (Phyrexian, Twobrid) are resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PhyrexianPolicy {
    /// Prefer spending colored mana first; pay 2 life only when colored mana is insufficient.
    #[default]
    PreferMana,
    /// Always pay 2 life for Phyrexian symbols whenever life permits (`life > 2`).
    PreferLife,
}

/// Fully specified cast-time cost request (CR 601.2b / 601.2f).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CastCostRequest {
    /// Base printed mana cost.
    pub base_cost: ManaCost,
    /// Chosen value for each `{X}` symbol.
    pub x_value: u32,
    /// Additional commander tax (`+2` per prior cast from the command zone, CR 903.8).
    pub commander_tax: u32,
    /// Active cost increases, reductions, affinity, and convoke contributions.
    pub modifiers: Vec<CostModifier>,
    /// Policy for resolving Phyrexian mana symbols.
    pub phyrexian_policy: PhyrexianPolicy,
}

impl CastCostRequest {
    /// Constructs a simple request with no modifiers and default Phyrexian policy.
    #[must_use]
    pub fn simple(base_cost: ManaCost) -> Self {
        Self {
            base_cost,
            x_value: 0,
            commander_tax: 0,
            modifiers: Vec::new(),
            phyrexian_policy: PhyrexianPolicy::PreferMana,
        }
    }
}

/// Itemized mana and life payment produced by [`solve_payment_plan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PaymentPlan {
    /// Exact mana spent per unit type.
    pub mana_spent: BTreeMap<String, u32>,
    /// Total mana spent across all types.
    pub total_mana_spent: u32,
    /// Life paid for Phyrexian mana symbols.
    pub life_paid: u32,
    /// Number of Phyrexian symbols paid with life.
    pub phyrexian_life_count: u32,
    /// Remaining mana pool after applying this payment.
    pub remaining_pool: ManaPool,
    /// Convoke colored payments consumed.
    pub convoke_colored_used: u32,
    /// Convoke generic payments consumed.
    pub convoke_generic_used: u32,
    /// Final locked generic cost component after all increases and reductions.
    pub final_generic_cost: u32,
    /// Ordered trace of applied cost modifiers for diagnostics/UI.
    pub applied_modifiers: Vec<String>,
}

/// Errors produced by mana cost parsing or payment solving.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ManaSolverError {
    /// Cost notation string could not be parsed.
    #[error("invalid mana cost '{input}': {reason}")]
    InvalidCostString {
        /// Original string.
        input: String,
        /// Parse failure reason.
        reason: String,
    },
    /// Player could not pay the locked total cost using any legal combination.
    #[error("cannot pay cost: {reason}")]
    InsufficientPayment {
        /// Detailed explanation of the shortfall.
        reason: String,
    },
    /// Arithmetic overflow while summing cost components.
    #[error("mana cost computation overflowed")]
    Overflow,
}

/// Solves an exact, atomic CR 601.2f-2h payment plan without mutating `pool` or `life`.
///
/// Follows CR 601.2f order:
/// 1. Base cost + chosen `X` values
/// 2. Additional costs (commander tax, static generic increases)
/// 3. Cost reductions (generic reductions, affinity), clamped at 0 for generic mana
/// 4. Convoke reductions (colored matches first, then generic)
/// 5. Exact colored & colorless checks
/// 6. Backtracking solver over hybrid, Phyrexian (mana vs. 2 life), and twobrid (1 colored vs. 2 generic)
/// 7. Generic mana drained colorless-first, then WUBRG
pub fn solve_payment_plan(
    request: &CastCostRequest,
    pool: ManaPool,
    current_life: i32,
) -> Result<PaymentPlan, ManaSolverError> {
    let mut required_colors = [0u32; 5];
    let mut required_colorless = 0u32;
    let mut required_generic = 0u32;
    let mut hybrids: Vec<(Color, Color)> = Vec::new();
    let mut phyrexians: Vec<Color> = Vec::new();
    let mut twobrids: Vec<Color> = Vec::new();
    let mut applied_modifiers = Vec::new();

    for &sym in &request.base_cost.symbols {
        match sym {
            ManaSymbol::Generic(n) => {
                required_generic = required_generic
                    .checked_add(n)
                    .ok_or(ManaSolverError::Overflow)?;
            }
            ManaSymbol::Colorless => {
                required_colorless = required_colorless
                    .checked_add(1)
                    .ok_or(ManaSolverError::Overflow)?;
            }
            ManaSymbol::Colored(c) => {
                let idx = color_idx(c);
                required_colors[idx] = required_colors[idx]
                    .checked_add(1)
                    .ok_or(ManaSolverError::Overflow)?;
            }
            ManaSymbol::Hybrid(a, b) => hybrids.push((a, b)),
            ManaSymbol::Twobrid(c) => twobrids.push(c),
            ManaSymbol::Phyrexian(c) => phyrexians.push(c),
            ManaSymbol::VariableX => {
                required_generic = required_generic
                    .checked_add(request.x_value)
                    .ok_or(ManaSolverError::Overflow)?;
            }
        }
    }

    if request.commander_tax > 0 {
        required_generic = required_generic
            .checked_add(request.commander_tax)
            .ok_or(ManaSolverError::Overflow)?;
        applied_modifiers.push(format!("commander_tax:+{}", request.commander_tax));
    }

    // CR 601.2f: Apply increases first, then reductions.
    let mut total_reduction = 0u32;
    let mut convoke_colors: Vec<Color> = Vec::new();
    let mut convoke_generic = 0u32;

    for modifier in &request.modifiers {
        match modifier {
            CostModifier::GenericIncrease { label, amount } => {
                required_generic = required_generic
                    .checked_add(*amount)
                    .ok_or(ManaSolverError::Overflow)?;
                applied_modifiers.push(format!("{label}:+{amount}"));
            }
            CostModifier::GenericReduction { label, amount } => {
                total_reduction = total_reduction.saturating_add(*amount);
                applied_modifiers.push(format!("{label}:-{amount}"));
            }
            CostModifier::Affinity {
                permanent_kind,
                count,
            } => {
                total_reduction = total_reduction.saturating_add(*count);
                applied_modifiers.push(format!("affinity({permanent_kind}):-{count}"));
            }
            CostModifier::Convoke { payments } => {
                for payment in payments {
                    match payment {
                        Some(color) => convoke_colors.push(*color),
                        None => convoke_generic = convoke_generic.saturating_add(1),
                    }
                }
                applied_modifiers.push(format!("convoke:{} creatures", payments.len()));
            }
        }
    }

    required_generic = required_generic.saturating_sub(total_reduction);

    // Apply convoke colored payments to exact colored, hybrid, Phyrexian, or twobrid symbols first.
    let mut convoke_colored_used = 0u32;
    let mut convoke_generic_used = 0u32;
    let mut remaining_convoke_colors = Vec::new();
    for color in convoke_colors {
        let idx = color_idx(color);
        if required_colors[idx] > 0 {
            required_colors[idx] -= 1;
            convoke_colored_used = convoke_colored_used.saturating_add(1);
        } else if let Some(pos) = hybrids.iter().position(|&(a, b)| a == color || b == color) {
            let _ = hybrids.remove(pos);
            convoke_colored_used = convoke_colored_used.saturating_add(1);
        } else if let Some(pos) = phyrexians.iter().position(|&c| c == color) {
            let _ = phyrexians.remove(pos);
            convoke_colored_used = convoke_colored_used.saturating_add(1);
        } else if let Some(pos) = twobrids.iter().position(|&c| c == color) {
            let _ = twobrids.remove(pos);
            convoke_colored_used = convoke_colored_used.saturating_add(1);
        } else {
            remaining_convoke_colors.push(color);
        }
    }
    let remaining_convoke_len = u32::try_from(remaining_convoke_colors.len()).unwrap_or(u32::MAX);
    let extra_convoke = convoke_generic.saturating_add(remaining_convoke_len);
    if extra_convoke > 0 {
        let used = extra_convoke.min(required_generic);
        required_generic -= used;
        convoke_generic_used = convoke_generic_used.saturating_add(used);
    }

    let mut working = pool;

    // Pay mandatory colored symbols.
    for color in Color::ALL {
        let need = required_colors[color_idx(color)];
        if need == 0 {
            continue;
        }
        let have = working.amount(ManaUnit::Colored(color));
        if have < need {
            return Err(ManaSolverError::InsufficientPayment {
                reason: format!("need {need} {color} mana, have {have}"),
            });
        }
        subtract_unit(&mut working, ManaUnit::Colored(color), need);
    }

    // Pay mandatory colorless symbols.
    if required_colorless > 0 {
        if working.colorless < required_colorless {
            return Err(ManaSolverError::InsufficientPayment {
                reason: format!(
                    "need {required_colorless} colorless mana, have {}",
                    working.colorless
                ),
            });
        }
        working.colorless -= required_colorless;
    }

    let final_generic_cost = required_generic;

    // Solve flexible symbols via deterministic backtracking search.
    let mut best_solution: Option<(ManaPool, u32, u32)> = None;
    let initial_life_available = current_life.max(0) as u32;
    let flex = FlexibleSymbols {
        hybrids: &hybrids,
        twobrids: &twobrids,
        phyrexians: &phyrexians,
        policy: request.phyrexian_policy,
    };

    let mut branch_count = 0u32;
    solve_flexible(
        &flex,
        0,
        0,
        0,
        working,
        required_generic,
        initial_life_available,
        0,
        &mut branch_count,
        &mut best_solution,
    );

    let Some((after_flex, extra_generic, life_paid)) = best_solution else {
        return Err(ManaSolverError::InsufficientPayment {
            reason: format!(
                "no feasible payment for remaining generic={required_generic}, hybrids={}, twobrids={}, phyrexians={}",
                hybrids.len(),
                twobrids.len(),
                phyrexians.len()
            ),
        });
    };

    let mut final_pool = after_flex;
    drain_generic(&mut final_pool, extra_generic)?;

    let mut mana_spent = BTreeMap::new();
    let mut total_mana_spent = 0u32;
    for (label, before, after) in [
        ("C", pool.colorless, final_pool.colorless),
        ("W", pool.white, final_pool.white),
        ("U", pool.blue, final_pool.blue),
        ("B", pool.black, final_pool.black),
        ("R", pool.red, final_pool.red),
        ("G", pool.green, final_pool.green),
    ] {
        let diff = before.saturating_sub(after);
        if diff > 0 {
            let _ = mana_spent.insert(label.to_owned(), diff);
            total_mana_spent = total_mana_spent.saturating_add(diff);
        }
    }

    Ok(PaymentPlan {
        mana_spent,
        total_mana_spent,
        life_paid,
        phyrexian_life_count: life_paid / PHYREXIAN_LIFE_COST,
        remaining_pool: final_pool,
        convoke_colored_used,
        convoke_generic_used,
        final_generic_cost,
        applied_modifiers,
    })
}

/// Applies a computed [`PaymentPlan`] atomically to the player's mana pool and life total.
pub fn apply_payment_plan(pool: &mut ManaPool, life: &mut i32, plan: &PaymentPlan) {
    *pool = plan.remaining_pool;
    *life = life.saturating_sub(i32::try_from(plan.life_paid).unwrap_or(i32::MAX));
}

/// Convenience helper: solves and applies payment atomically; leaves `pool` and `life` untouched on error.
pub fn pay_spell_cost(
    request: &CastCostRequest,
    pool: &mut ManaPool,
    life: &mut i32,
) -> Result<PaymentPlan, ManaSolverError> {
    let plan = solve_payment_plan(request, *pool, *life)?;
    apply_payment_plan(pool, life, &plan);
    Ok(plan)
}

struct FlexibleSymbols<'a> {
    hybrids: &'a [(Color, Color)],
    twobrids: &'a [Color],
    phyrexians: &'a [Color],
    policy: PhyrexianPolicy,
}

#[allow(clippy::too_many_arguments)]
fn solve_flexible(
    flex: &FlexibleSymbols<'_>,
    hybrid_idx: usize,
    twobrid_idx: usize,
    phyrexian_idx: usize,
    pool: ManaPool,
    generic_needed: u32,
    life_available: u32,
    life_paid: u32,
    branch_count: &mut u32,
    best: &mut Option<(ManaPool, u32, u32)>,
) {
    if *branch_count >= MAX_FLEX_SOLVER_BRANCHES {
        return;
    }
    *branch_count = branch_count.saturating_add(1);

    // 1. Resolve hybrid symbols.
    if hybrid_idx < flex.hybrids.len() {
        let (a, b) = flex.hybrids[hybrid_idx];
        for choice in [a, b] {
            if pool.amount(ManaUnit::Colored(choice)) > 0 {
                let mut next = pool;
                subtract_unit(&mut next, ManaUnit::Colored(choice), 1);
                solve_flexible(
                    flex,
                    hybrid_idx + 1,
                    twobrid_idx,
                    phyrexian_idx,
                    next,
                    generic_needed,
                    life_available,
                    life_paid,
                    branch_count,
                    best,
                );
                if best.is_some() && flex.policy == PhyrexianPolicy::PreferLife {
                    return;
                }
            }
        }
        return;
    }

    // 2. Resolve Phyrexian symbols according to policy.
    if phyrexian_idx < flex.phyrexians.len() {
        let color = flex.phyrexians[phyrexian_idx];
        let can_mana = pool.amount(ManaUnit::Colored(color)) > 0;
        let can_life = life_available >= PHYREXIAN_LIFE_COST;
        let try_mana_first = flex.policy == PhyrexianPolicy::PreferMana;

        let order = if try_mana_first {
            [true, false]
        } else {
            [false, true]
        };

        for use_mana in order {
            if use_mana && can_mana {
                let mut next = pool;
                subtract_unit(&mut next, ManaUnit::Colored(color), 1);
                solve_flexible(
                    flex,
                    hybrid_idx,
                    twobrid_idx,
                    phyrexian_idx + 1,
                    next,
                    generic_needed,
                    life_available,
                    life_paid,
                    branch_count,
                    best,
                );
            } else if !use_mana && can_life {
                solve_flexible(
                    flex,
                    hybrid_idx,
                    twobrid_idx,
                    phyrexian_idx + 1,
                    pool,
                    generic_needed,
                    life_available - PHYREXIAN_LIFE_COST,
                    life_paid.saturating_add(PHYREXIAN_LIFE_COST),
                    branch_count,
                    best,
                );
            }
        }
        return;
    }

    // 3. Resolve twobrid symbols (`2/C`): prefer colored if it helps save total mana, else 2 generic.
    if twobrid_idx < flex.twobrids.len() {
        let color = flex.twobrids[twobrid_idx];
        if pool.amount(ManaUnit::Colored(color)) > 0 {
            let mut next = pool;
            subtract_unit(&mut next, ManaUnit::Colored(color), 1);
            solve_flexible(
                flex,
                hybrid_idx,
                twobrid_idx + 1,
                phyrexian_idx,
                next,
                generic_needed,
                life_available,
                life_paid,
                branch_count,
                best,
            );
        }
        if pool.total() >= generic_needed.saturating_add(2) {
            solve_flexible(
                flex,
                hybrid_idx,
                twobrid_idx + 1,
                phyrexian_idx,
                pool,
                generic_needed.saturating_add(2),
                life_available,
                life_paid,
                branch_count,
                best,
            );
        }
        return;
    }

    // 4. Feasibility check for generic mana.
    if pool.total() < generic_needed {
        return;
    }

    let replace = match best {
        None => true,
        Some((best_pool, best_generic, best_life)) => {
            let cand_remaining = pool.total().saturating_sub(generic_needed);
            let best_remaining = best_pool.total().saturating_sub(*best_generic);
            match flex.policy {
                PhyrexianPolicy::PreferMana => {
                    (life_paid < *best_life)
                        || (life_paid == *best_life && cand_remaining > best_remaining)
                }
                PhyrexianPolicy::PreferLife => {
                    (life_paid > *best_life)
                        || (life_paid == *best_life && cand_remaining > best_remaining)
                }
            }
        }
    };

    if replace {
        *best = Some((pool, generic_needed, life_paid));
    }
}

fn drain_generic(pool: &mut ManaPool, amount: u32) -> Result<(), ManaSolverError> {
    if pool.total() < amount {
        return Err(ManaSolverError::InsufficientPayment {
            reason: format!("need {amount} generic mana, have {}", pool.total()),
        });
    }
    let mut rem = amount;
    let c_take = pool.colorless.min(rem);
    pool.colorless -= c_take;
    rem -= c_take;
    for color in Color::ALL {
        if rem == 0 {
            break;
        }
        let unit = ManaUnit::Colored(color);
        let have = pool.amount(unit);
        let take = have.min(rem);
        subtract_unit(pool, unit, take);
        rem -= take;
    }
    Ok(())
}

fn subtract_unit(pool: &mut ManaPool, unit: ManaUnit, amount: u32) {
    match unit {
        ManaUnit::Colorless => pool.colorless = pool.colorless.saturating_sub(amount),
        ManaUnit::Colored(Color::White) => pool.white = pool.white.saturating_sub(amount),
        ManaUnit::Colored(Color::Blue) => pool.blue = pool.blue.saturating_sub(amount),
        ManaUnit::Colored(Color::Black) => pool.black = pool.black.saturating_sub(amount),
        ManaUnit::Colored(Color::Red) => pool.red = pool.red.saturating_sub(amount),
        ManaUnit::Colored(Color::Green) => pool.green = pool.green.saturating_sub(amount),
    }
}

const fn color_idx(color: Color) -> usize {
    match color {
        Color::White => 0,
        Color::Blue => 1,
        Color::Black => 2,
        Color::Red => 3,
        Color::Green => 4,
    }
}
