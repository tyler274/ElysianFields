//! Pre-cast deterministic auto-tap mana preview engine.
//!
//! Computes the exact lands, mana rocks, creature dorks, and treasures to tap
//! before a player commits to casting a spell or commander, preferring basics
//! and mono-colored producers while preserving duals, utility lands, activated
//! abilities, pain lands, and sacrifice treasures.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Canonical mana color / symbol category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ManaColor {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}

impl ManaColor {
    /// Returns the single-letter mana symbol.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::White => "W",
            Self::Blue => "U",
            Self::Black => "B",
            Self::Red => "R",
            Self::Green => "G",
            Self::Colorless => "C",
        }
    }

    /// Fixed iteration order matching canonical WUBRGC ordering.
    pub const ALL: [Self; 6] = [
        Self::White,
        Self::Blue,
        Self::Black,
        Self::Red,
        Self::Green,
        Self::Colorless,
    ];
}

/// Structured mana cost supporting generic, colored, colorless, and Phyrexian pips.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaCost {
    pub generic: u16,
    pub white: u16,
    pub blue: u16,
    pub black: u16,
    pub red: u16,
    pub green: u16,
    pub colorless: u16,
    #[serde(default)]
    pub phyrexian: Vec<ManaColor>,
}

impl ManaCost {
    /// Creates an empty zero-mana cost.
    #[must_use]
    pub const fn zero() -> Self {
        Self {
            generic: 0,
            white: 0,
            blue: 0,
            black: 0,
            red: 0,
            green: 0,
            colorless: 0,
            phyrexian: Vec::new(),
        }
    }

    /// Returns the pip requirement for a specific color.
    #[must_use]
    pub const fn pip_count(&self, color: ManaColor) -> u16 {
        match color {
            ManaColor::White => self.white,
            ManaColor::Blue => self.blue,
            ManaColor::Black => self.black,
            ManaColor::Red => self.red,
            ManaColor::Green => self.green,
            ManaColor::Colorless => self.colorless,
        }
    }

    /// Returns total mana value including generic, colored, colorless, and Phyrexian pips.
    #[must_use]
    pub fn mana_value(&self) -> u16 {
        self.generic
            .saturating_add(self.white)
            .saturating_add(self.blue)
            .saturating_add(self.black)
            .saturating_add(self.red)
            .saturating_add(self.green)
            .saturating_add(self.colorless)
            .saturating_add(u16::try_from(self.phyrexian.len()).unwrap_or(u16::MAX))
    }

    /// Formats the mana cost in canonical notation, e.g. `{2}{U}{R}`.
    #[must_use]
    pub fn format_symbols(&self, extra_generic: u16) -> String {
        let mut out = String::new();
        let total_generic = self.generic.saturating_add(extra_generic);
        if total_generic > 0 || self.mana_value() == 0 {
            out.push('{');
            out.push_str(&total_generic.to_string());
            out.push('}');
        }
        for color in ManaColor::ALL {
            for _ in 0..self.pip_count(color) {
                out.push('{');
                out.push_str(color.symbol());
                out.push('}');
            }
        }
        for color in &self.phyrexian {
            out.push('{');
            out.push_str(color.symbol());
            out.push_str("/P}");
        }
        out
    }
}

/// Classification used by the auto-tapper to preserve high-utility mana sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ManaSourceKind {
    BasicLand,
    MonoLand,
    ManaRock,
    DualLand,
    CreatureDork,
    TriOrRainbowLand,
    UtilityLand,
    TreasureToken,
}

impl ManaSourceKind {
    /// Base preservation score (lower = tap earlier, higher = preserve longer).
    #[must_use]
    pub const fn base_preservation_score(self) -> u32 {
        match self {
            Self::BasicLand => 10,
            Self::MonoLand => 20,
            Self::ManaRock => 35,
            Self::DualLand => 50,
            Self::CreatureDork => 60,
            Self::TriOrRainbowLand => 75,
            Self::UtilityLand => 90,
            Self::TreasureToken => 130,
        }
    }
}

/// Availability status of a battlefield mana source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ManaSourceStatus {
    Ready,
    Tapped,
    SummoningSick,
}

/// Extra utility / activation characteristics for preservation scoring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SourceUtilityFlag {
    #[default]
    ManaOnly,
    HasActivatedAbility,
    SacrificesOnUse,
    ActivatedAndSacrifices,
}

impl SourceUtilityFlag {
    #[must_use]
    pub const fn preservation_penalty(self) -> u32 {
        match self {
            Self::ManaOnly => 0,
            Self::HasActivatedAbility => 30,
            Self::SacrificesOnUse => 50,
            Self::ActivatedAndSacrifices => 80,
        }
    }
}

/// Battlefield permanent able to produce mana when tapped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaSource {
    pub source_id: String,
    pub name: String,
    pub kind: ManaSourceKind,
    pub produced_colors: Vec<ManaColor>,
    pub amount_per_tap: u8,
    pub status: ManaSourceStatus,
    #[serde(default)]
    pub utility: SourceUtilityFlag,
    #[serde(default)]
    pub life_cost_per_tap: u16,
    #[serde(default)]
    pub tap_priority_override: Option<u32>,
}

impl ManaSource {
    /// Convenience constructor for a ready basic land producing 1 mana of `color`.
    #[must_use]
    pub fn basic_land(
        source_id: impl Into<String>,
        name: impl Into<String>,
        color: ManaColor,
    ) -> Self {
        Self {
            source_id: source_id.into(),
            name: name.into(),
            kind: ManaSourceKind::BasicLand,
            produced_colors: vec![color],
            amount_per_tap: 1,
            status: ManaSourceStatus::Ready,
            utility: SourceUtilityFlag::ManaOnly,
            life_cost_per_tap: 0,
            tap_priority_override: None,
        }
    }

    /// Returns true if the source can legally tap for mana right now.
    #[must_use]
    pub fn is_available(&self) -> bool {
        self.status == ManaSourceStatus::Ready
            && self.amount_per_tap > 0
            && !self.produced_colors.is_empty()
    }

    /// Returns true if this source can produce `color`.
    #[must_use]
    pub fn can_produce(&self, color: ManaColor) -> bool {
        self.produced_colors.contains(&color)
    }

    /// Deterministic preservation score (lower = preferred to tap first).
    #[must_use]
    pub fn preservation_score(&self) -> u32 {
        if let Some(override_score) = self.tap_priority_override {
            return override_score;
        }
        let unique_color_penalty = u32::try_from(self.produced_colors.len().saturating_sub(1))
            .unwrap_or(0)
            .saturating_mul(18);
        let life_penalty = u32::from(self.life_cost_per_tap).saturating_mul(25);
        let multi_mana_penalty = u32::from(self.amount_per_tap.saturating_sub(1)).saturating_mul(8);
        self.kind
            .base_preservation_score()
            .saturating_add(self.utility.preservation_penalty())
            .saturating_add(unique_color_penalty)
            .saturating_add(life_penalty)
            .saturating_add(multi_mana_penalty)
    }
}

/// Assignment for a single battlefield source selected by the auto-tapper preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TappedSourceAssignment {
    pub source_id: String,
    pub name: String,
    pub chosen_color: ManaColor,
    pub amount_produced: u8,
    pub life_cost: u16,
    pub preservation_score: u32,
}

/// Complete pre-cast auto-tap mana preview surfaced to the tabletop UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoTapPreview {
    pub sources_to_tap: Vec<TappedSourceAssignment>,
    pub floating_remainder: BTreeMap<ManaColor, u16>,
    pub life_payment: u16,
    pub commander_tax_applied: u16,
    pub total_mana_required: u16,
    pub can_pay: bool,
    pub shortage_reason: Option<String>,
}

/// Computes a deterministic pre-cast auto-tap mana preview before the player commits.
///
/// Commander tax adds `{2}` generic mana per previous cast (`commander_casts * 2`).
/// Phyrexian pips consume matching mana first, falling back to `2` life per pip
/// when `available_life` permits leaving at least `1` life (or exact payment if needed).
#[must_use]
pub fn preview_auto_tap(
    cost: &ManaCost,
    commander_casts: u8,
    sources: &[ManaSource],
    available_life: u16,
) -> AutoTapPreview {
    let commander_tax = u16::from(commander_casts).saturating_mul(2);
    let total_mana_required = cost.mana_value().saturating_add(commander_tax);

    let mut remaining_colored: BTreeMap<ManaColor, u16> = BTreeMap::new();
    for color in ManaColor::ALL {
        let count = cost.pip_count(color);
        if count > 0 {
            remaining_colored.insert(color, count);
        }
    }
    let mut remaining_generic = cost.generic.saturating_add(commander_tax);
    let mut remaining_phyrexian = cost.phyrexian.clone();

    let mut eligible: Vec<usize> = sources
        .iter()
        .enumerate()
        .filter(|(_, src)| src.is_available())
        .map(|(idx, _)| idx)
        .collect();

    // Sort deterministically by (preservation_score, source_id).
    eligible.sort_by(|&a, &b| {
        sources[a]
            .preservation_score()
            .cmp(&sources[b].preservation_score())
            .then_with(|| sources[a].source_id.cmp(&sources[b].source_id))
    });

    let mut used = vec![false; sources.len()];
    let mut tapped: Vec<TappedSourceAssignment> = Vec::new();
    let mut floating: BTreeMap<ManaColor, u16> = BTreeMap::new();
    let mut life_payment: u16 = 0;

    // Helper: pick best unused source able to produce `color`, respecting remaining life.
    let pick_for_color =
        |color: ManaColor, used_flags: &[bool], current_life_paid: u16| -> Option<usize> {
            let mut best: Option<(u32, usize, &str)> = None;
            for &idx in &eligible {
                if used_flags[idx] {
                    continue;
                }
                let src = &sources[idx];
                if !src.can_produce(color) {
                    continue;
                }
                if src.life_cost_per_tap > 0
                    && current_life_paid.saturating_add(src.life_cost_per_tap) > available_life
                {
                    continue;
                }
                let key = (src.preservation_score(), idx, src.source_id.as_str());
                if let Some((best_score, _, best_id)) = best {
                    if key.0 < best_score || (key.0 == best_score && key.2 < best_id) {
                        best = Some(key);
                    }
                } else {
                    best = Some(key);
                }
            }
            best.map(|(_, idx, _)| idx)
        };

    // Phase 1: Satisfy colored & colorless pips, most-constrained color first.
    loop {
        let next_color = remaining_colored
            .iter()
            .filter(|(_, count)| **count > 0)
            .min_by_key(|(color, _)| {
                let candidates = eligible
                    .iter()
                    .filter(|&&idx| !used[idx] && sources[idx].can_produce(**color))
                    .count();
                (candidates, **color)
            })
            .map(|(color, _)| *color);

        let Some(color) = next_color else {
            break;
        };

        // First spend any floating mana of the same color from multi-mana sources.
        if let Some(pool) = floating.get_mut(&color)
            && *pool > 0
        {
            *pool -= 1;
            if *pool == 0 {
                let _ = floating.remove(&color);
            }
            if let Some(rem) = remaining_colored.get_mut(&color) {
                *rem = rem.saturating_sub(1);
            }
            continue;
        }

        let Some(idx) = pick_for_color(color, &used, life_payment) else {
            // Cannot satisfy this color; leave remaining pip and advance to another color.
            break;
        };

        used[idx] = true;
        let src = &sources[idx];
        let produced = u16::from(src.amount_per_tap);
        life_payment = life_payment.saturating_add(src.life_cost_per_tap);
        tapped.push(TappedSourceAssignment {
            source_id: src.source_id.clone(),
            name: src.name.clone(),
            chosen_color: color,
            amount_produced: src.amount_per_tap,
            life_cost: src.life_cost_per_tap,
            preservation_score: src.preservation_score(),
        });

        let rem_entry = remaining_colored.entry(color).or_insert(0);
        let used_for_pip = (*rem_entry).min(produced);
        *rem_entry -= used_for_pip;
        let leftover = produced.saturating_sub(used_for_pip);
        if leftover > 0 {
            *floating.entry(color).or_insert(0) += leftover;
        }
    }

    // Retry any remaining colors if earlier break happened while another color had producers.
    for color in ManaColor::ALL {
        while remaining_colored.get(&color).copied().unwrap_or(0) > 0 {
            let Some(idx) = pick_for_color(color, &used, life_payment) else {
                break;
            };
            used[idx] = true;
            let src = &sources[idx];
            let produced = u16::from(src.amount_per_tap);
            life_payment = life_payment.saturating_add(src.life_cost_per_tap);
            tapped.push(TappedSourceAssignment {
                source_id: src.source_id.clone(),
                name: src.name.clone(),
                chosen_color: color,
                amount_produced: src.amount_per_tap,
                life_cost: src.life_cost_per_tap,
                preservation_score: src.preservation_score(),
            });
            let rem_entry = remaining_colored.entry(color).or_insert(0);
            let used_for_pip = (*rem_entry).min(produced);
            *rem_entry -= used_for_pip;
            let leftover = produced.saturating_sub(used_for_pip);
            if leftover > 0 {
                *floating.entry(color).or_insert(0) += leftover;
            }
        }
    }

    // Phase 2: Try to pay Phyrexian pips with floating or untapped mana before falling back to life.
    let mut unpaid_phyrexian: Vec<ManaColor> = Vec::new();
    for color in remaining_phyrexian.drain(..) {
        if let Some(pool) = floating.get_mut(&color)
            && *pool > 0
        {
            *pool -= 1;
            if *pool == 0 {
                let _ = floating.remove(&color);
            }
            continue;
        }
        if let Some(idx) = pick_for_color(color, &used, life_payment) {
            used[idx] = true;
            let src = &sources[idx];
            let produced = u16::from(src.amount_per_tap);
            life_payment = life_payment.saturating_add(src.life_cost_per_tap);
            tapped.push(TappedSourceAssignment {
                source_id: src.source_id.clone(),
                name: src.name.clone(),
                chosen_color: color,
                amount_produced: src.amount_per_tap,
                life_cost: src.life_cost_per_tap,
                preservation_score: src.preservation_score(),
            });
            let leftover = produced.saturating_sub(1);
            if leftover > 0 {
                *floating.entry(color).or_insert(0) += leftover;
            }
            continue;
        }
        if life_payment.saturating_add(2) <= available_life {
            life_payment = life_payment.saturating_add(2);
        } else {
            unpaid_phyrexian.push(color);
        }
    }

    // Phase 3: Spend floating mana toward generic cost first.
    if remaining_generic > 0 {
        for color in ManaColor::ALL {
            if remaining_generic == 0 {
                break;
            }
            if let Some(pool) = floating.get_mut(&color) {
                let spend = (*pool).min(remaining_generic);
                *pool -= spend;
                remaining_generic -= spend;
                if *pool == 0 {
                    let _ = floating.remove(&color);
                }
            }
        }
    }

    // Phase 4: Tap remaining sources for generic cost, lowest preservation score first.
    while remaining_generic > 0 {
        let mut best_generic: Option<usize> = None;
        for &idx in &eligible {
            if used[idx] {
                continue;
            }
            let src = &sources[idx];
            if src.life_cost_per_tap > 0
                && life_payment.saturating_add(src.life_cost_per_tap) > available_life
            {
                continue;
            }
            best_generic = Some(idx);
            break;
        }
        let Some(idx) = best_generic else {
            break;
        };
        used[idx] = true;
        let src = &sources[idx];
        let chosen_color = src
            .produced_colors
            .iter()
            .copied()
            .min()
            .unwrap_or(ManaColor::Colorless);
        let produced = u16::from(src.amount_per_tap);
        life_payment = life_payment.saturating_add(src.life_cost_per_tap);
        tapped.push(TappedSourceAssignment {
            source_id: src.source_id.clone(),
            name: src.name.clone(),
            chosen_color,
            amount_produced: src.amount_per_tap,
            life_cost: src.life_cost_per_tap,
            preservation_score: src.preservation_score(),
        });
        let spend = produced.min(remaining_generic);
        remaining_generic -= spend;
        let leftover = produced.saturating_sub(spend);
        if leftover > 0 {
            *floating.entry(chosen_color).or_insert(0) += leftover;
        }
    }

    // Summarize shortage deterministically if anything remains unpaid.
    let mut shortages: Vec<String> = Vec::new();
    for color in ManaColor::ALL {
        let count = remaining_colored.get(&color).copied().unwrap_or(0);
        if count > 0 {
            shortages.push(format!("{count} {{{}}}", color.symbol()));
        }
    }
    if remaining_generic > 0 {
        shortages.push(format!("{remaining_generic} generic"));
    }
    if !unpaid_phyrexian.is_empty() {
        let syms: Vec<String> = unpaid_phyrexian
            .iter()
            .map(|c| format!("{{{}/P}}", c.symbol()))
            .collect();
        shortages.push(format!("{} (insufficient mana/life)", syms.join("")));
    }

    let can_pay = shortages.is_empty();
    let shortage_reason = if can_pay {
        None
    } else {
        Some(format!("short {}", shortages.join(", ")))
    };

    AutoTapPreview {
        sources_to_tap: tapped,
        floating_remainder: floating,
        life_payment,
        commander_tax_applied: commander_tax,
        total_mana_required,
        can_pay,
        shortage_reason,
    }
}
