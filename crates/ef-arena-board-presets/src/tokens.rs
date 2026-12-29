//! Token-stack grouping and multi-counter badge formatting.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::digest::fnv1a_64;
use crate::zones::CardColor;

/// Supported permanent counter kinds with deterministic badge formatting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CounterKind {
    PlusOnePlusOne,
    MinusOneMinusOne,
    Loyalty,
    Shield,
    Stun,
    Charge,
    Rad,
    Oil,
    Time,
    Energy,
    Lore,
    Finality,
}

impl CounterKind {
    /// All 12 supported counter kinds in canonical display order.
    pub const ALL: [Self; 12] = [
        Self::PlusOnePlusOne,
        Self::MinusOneMinusOne,
        Self::Loyalty,
        Self::Shield,
        Self::Stun,
        Self::Charge,
        Self::Rad,
        Self::Oil,
        Self::Time,
        Self::Energy,
        Self::Lore,
        Self::Finality,
    ];

    /// Display label for this counter kind.
    #[must_use]
    pub const fn label(&self) -> &'static str {
        match self {
            Self::PlusOnePlusOne => "+1/+1",
            Self::MinusOneMinusOne => "-1/-1",
            Self::Loyalty => "Loyalty",
            Self::Shield => "Shield",
            Self::Stun => "Stun",
            Self::Charge => "Charge",
            Self::Rad => "Rad",
            Self::Oil => "Oil",
            Self::Time => "Time",
            Self::Energy => "Energy",
            Self::Lore => "Lore",
            Self::Finality => "Finality",
        }
    }

    /// Compact badge short code suitable for tight card corners.
    #[must_use]
    pub const fn short_code(&self) -> &'static str {
        match self {
            Self::PlusOnePlusOne => "+1/+1",
            Self::MinusOneMinusOne => "-1/-1",
            Self::Loyalty => "LOY",
            Self::Shield => "SHD",
            Self::Stun => "STN",
            Self::Charge => "CHG",
            Self::Rad => "RAD",
            Self::Oil => "OIL",
            Self::Time => "TIM",
            Self::Energy => "NRG",
            Self::Lore => "LOR",
            Self::Finality => "FIN",
        }
    }

    /// Visual tone bucket for UI theming.
    #[must_use]
    pub const fn tone(&self) -> BadgeTone {
        match self {
            Self::PlusOnePlusOne => BadgeTone::Positive,
            Self::MinusOneMinusOne => BadgeTone::Negative,
            Self::Loyalty => BadgeTone::Loyalty,
            Self::Shield => BadgeTone::Protection,
            Self::Stun | Self::Finality => BadgeTone::Control,
            Self::Charge | Self::Energy => BadgeTone::Resource,
            Self::Rad => BadgeTone::Hazard,
            Self::Oil | Self::Time | Self::Lore => BadgeTone::Progression,
        }
    }

    /// Canonical display ordering priority (lower renders first).
    #[must_use]
    pub const fn priority_rank(&self) -> u8 {
        match self {
            Self::PlusOnePlusOne => 0,
            Self::MinusOneMinusOne => 1,
            Self::Loyalty => 2,
            Self::Shield => 3,
            Self::Stun => 4,
            Self::Finality => 5,
            Self::Charge => 6,
            Self::Energy => 7,
            Self::Time => 8,
            Self::Lore => 9,
            Self::Oil => 10,
            Self::Rad => 11,
        }
    }

    /// Formats a single [`CounterBadge`] for the given count.
    #[must_use]
    pub fn format_badge(&self, count: u32) -> CounterBadge {
        let badge_text = match self {
            Self::PlusOnePlusOne => {
                if count == 1 {
                    "+1/+1".to_owned()
                } else {
                    format!("+1/+1 x{count}")
                }
            }
            Self::MinusOneMinusOne => {
                if count == 1 {
                    "-1/-1".to_owned()
                } else {
                    format!("-1/-1 x{count}")
                }
            }
            other => format!("{}: {count}", other.label()),
        };

        CounterBadge {
            kind: *self,
            count,
            label: self.label().to_owned(),
            short_code: self.short_code().to_owned(),
            badge_text,
            tone: self.tone(),
        }
    }
}

/// Visual tone classification for counter badges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BadgeTone {
    Positive,
    Negative,
    Loyalty,
    Protection,
    Control,
    Resource,
    Hazard,
    Progression,
}

/// Raw counter count attached to a permanent or token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CounterEntry {
    pub kind: CounterKind,
    pub count: u32,
}

impl CounterEntry {
    /// Constructs a counter entry.
    #[must_use]
    pub const fn new(kind: CounterKind, count: u32) -> Self {
        Self { kind, count }
    }
}

/// Formatted counter badge ready for HUD or card-overlay rendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CounterBadge {
    pub kind: CounterKind,
    pub count: u32,
    pub label: String,
    pub short_code: String,
    pub badge_text: String,
    pub tone: BadgeTone,
}

/// Normalizes a slice of counter entries by summing duplicates, dropping zeroes,
/// and sorting by canonical [`CounterKind::priority_rank`].
#[must_use]
pub fn normalize_counters(counters: &[CounterEntry]) -> Vec<CounterEntry> {
    let mut merged: BTreeMap<CounterKind, u32> = BTreeMap::new();
    for entry in counters {
        if entry.count == 0 {
            continue;
        }
        let slot: &mut u32 = merged.entry(entry.kind).or_insert(0);
        *slot = slot.saturating_add(entry.count);
    }
    let mut out: Vec<CounterEntry> = merged
        .into_iter()
        .map(|(kind, count)| CounterEntry { kind, count })
        .collect();
    out.sort_by_key(|c| c.kind.priority_rank());
    out
}

/// Produces deterministically ordered formatted badges for a set of counters.
#[must_use]
pub fn format_counter_badges(counters: &[CounterEntry]) -> Vec<CounterBadge> {
    normalize_counters(counters)
        .into_iter()
        .map(|c| c.kind.format_badge(c.count))
        .collect()
}

/// Tap orientation of a token permanent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TapState {
    Untapped,
    Tapped,
}

/// Summoning-sickness status of a token creature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummoningState {
    Ready,
    SummoningSick,
}

/// Individual token instance on the battlefield.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenCard {
    pub instance_id: String,
    pub owner_seat: u8,
    pub name: String,
    pub power: i32,
    pub toughness: i32,
    pub colors: Vec<CardColor>,
    pub keywords: Vec<String>,
    pub tap_state: TapState,
    pub sick_state: SummoningState,
    pub counters: Vec<CounterEntry>,
}

impl TokenCard {
    /// Creates a clean untapped, non-sick token with no counters or keywords.
    #[must_use]
    pub fn simple(
        instance_id: impl Into<String>,
        owner_seat: u8,
        name: impl Into<String>,
        power: i32,
        toughness: i32,
        colors: Vec<CardColor>,
    ) -> Self {
        Self {
            instance_id: instance_id.into(),
            owner_seat,
            name: name.into(),
            power,
            toughness,
            colors,
            keywords: Vec::new(),
            tap_state: TapState::Untapped,
            sick_state: SummoningState::Ready,
            counters: Vec::new(),
        }
    }

    /// Computes the canonical grouping key for this token.
    #[must_use]
    pub fn group_key(&self) -> TokenGroupKey {
        let mut colors = self.colors.clone();
        colors.sort();
        colors.dedup();

        let mut keywords: Vec<String> = self
            .keywords
            .iter()
            .map(|k| k.trim().to_ascii_lowercase())
            .filter(|k| !k.is_empty())
            .collect();
        keywords.sort();
        keywords.dedup();

        TokenGroupKey {
            owner_seat: self.owner_seat,
            name: self.name.clone(),
            power: self.power,
            toughness: self.toughness,
            colors,
            keywords,
            tap_state: self.tap_state,
            sick_state: self.sick_state,
            counters: normalize_counters(&self.counters),
        }
    }
}

/// Canonical equality key defining when two tokens collapse into a single stack.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TokenGroupKey {
    pub owner_seat: u8,
    pub name: String,
    pub power: i32,
    pub toughness: i32,
    pub colors: Vec<CardColor>,
    pub keywords: Vec<String>,
    pub tap_state: TapState,
    pub sick_state: SummoningState,
    pub counters: Vec<CounterEntry>,
}

impl TokenGroupKey {
    /// Deterministic hex group identifier derived from the canonical JSON key.
    #[must_use]
    pub fn group_id(&self) -> String {
        let bytes = serde_json::to_vec(self).unwrap_or_default();
        format!("tokgrp-{:016x}", fnv1a_64(&bytes))
    }
}

/// Collapsed stack of identical battlefield tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupedTokenStack {
    pub group_id: String,
    pub owner_seat: u8,
    pub name: String,
    pub power: i32,
    pub toughness: i32,
    pub effective_power: i32,
    pub effective_toughness: i32,
    pub colors: Vec<CardColor>,
    pub keywords: Vec<String>,
    pub tap_state: TapState,
    pub sick_state: SummoningState,
    pub counters: Vec<CounterEntry>,
    pub counter_badges: Vec<CounterBadge>,
    pub count: usize,
    pub representative_id: String,
    pub member_ids: Vec<String>,
    pub expanded: bool,
    pub display_label: String,
}

/// Flattened render entry honoring each token stack's expand/collapse state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum TokenRenderEntry {
    /// Collapsed representative stack badge representing `count` identical tokens.
    CollapsedStack { stack: GroupedTokenStack },
    /// Individual token card exposed because its parent stack is expanded.
    ExpandedMember {
        group_id: String,
        instance_id: String,
        owner_seat: u8,
        name: String,
        effective_power: i32,
        effective_toughness: i32,
        tap_state: TapState,
        sick_state: SummoningState,
        counter_badges: Vec<CounterBadge>,
    },
}

/// Deterministically groups identical tokens into [`GroupedTokenStack`]s.
#[must_use]
pub fn group_tokens(
    tokens: &[TokenCard],
    expanded_groups: &BTreeSet<String>,
) -> Vec<GroupedTokenStack> {
    let mut buckets: BTreeMap<TokenGroupKey, Vec<String>> = BTreeMap::new();
    for token in tokens {
        buckets
            .entry(token.group_key())
            .or_default()
            .push(token.instance_id.clone());
    }

    buckets
        .into_iter()
        .map(|(key, mut member_ids)| {
            member_ids.sort();
            let group_id = key.group_id();
            let representative_id = member_ids[0].clone();
            let count = member_ids.len();
            let counter_badges = format_counter_badges(&key.counters);
            let plus = key
                .counters
                .iter()
                .find(|c| c.kind == CounterKind::PlusOnePlusOne)
                .map_or(0u32, |c| c.count);
            let minus = key
                .counters
                .iter()
                .find(|c| c.kind == CounterKind::MinusOneMinusOne)
                .map_or(0u32, |c| c.count);
            let delta = i64::from(plus) - i64::from(minus);
            let effective_power = i64::from(key.power)
                .saturating_add(delta)
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX))
                as i32;
            let effective_toughness = i64::from(key.toughness)
                .saturating_add(delta)
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX))
                as i32;
            let expanded = expanded_groups.contains(&group_id);
            let display_label = if count > 1 {
                format!(
                    "{} {}/{} x{}",
                    key.name, effective_power, effective_toughness, count
                )
            } else {
                format!("{} {}/{}", key.name, effective_power, effective_toughness)
            };

            GroupedTokenStack {
                group_id,
                owner_seat: key.owner_seat,
                name: key.name,
                power: key.power,
                toughness: key.toughness,
                effective_power,
                effective_toughness,
                colors: key.colors,
                keywords: key.keywords,
                tap_state: key.tap_state,
                sick_state: key.sick_state,
                counters: key.counters,
                counter_badges,
                count,
                representative_id,
                member_ids,
                expanded,
                display_label,
            }
        })
        .collect()
}

/// Flattens grouped stacks into render entries, keeping collapsed stacks single-slot
/// and expanding toggled stacks into individual member entries.
#[must_use]
pub fn render_token_entries(stacks: &[GroupedTokenStack]) -> Vec<TokenRenderEntry> {
    let mut entries = Vec::new();
    for stack in stacks {
        if stack.expanded && stack.count > 1 {
            for member_id in &stack.member_ids {
                entries.push(TokenRenderEntry::ExpandedMember {
                    group_id: stack.group_id.clone(),
                    instance_id: member_id.clone(),
                    owner_seat: stack.owner_seat,
                    name: stack.name.clone(),
                    effective_power: stack.effective_power,
                    effective_toughness: stack.effective_toughness,
                    tap_state: stack.tap_state,
                    sick_state: stack.sick_state,
                    counter_badges: stack.counter_badges.clone(),
                });
            }
        } else {
            entries.push(TokenRenderEntry::CollapsedStack {
                stack: stack.clone(),
            });
        }
    }
    entries
}
