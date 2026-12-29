//! Browser WASM tabletop status badges for live Modal spells (CR 700.2 /
//! Entwine / Escalate), Monarch/Initiative crowns (CR 724 / CR 725), and
//! Battle/Exiled-Counter tooltip badges (CR 310 / CR 702.126).
//!
//! Pure, deterministic, `#![forbid(unsafe_code)]`, `wasm32`-clean, pure ASCII,
//! and zero layout expansion (inline pill metadata only).

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// Modal casting mode variant surfaced on stack items and cast previews.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModalBadgeKind {
    /// Standard "Choose one / Choose two" modal selection.
    Standard,
    /// Entwine paid: all printed modes selected (CR 702.42).
    Entwine,
    /// Escalate paid: extra modes purchased beyond minimum (CR 702.120).
    Escalate,
}

impl ModalBadgeKind {
    /// Pure-ASCII prefix label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Standard => "Modal",
            Self::Entwine => "Entwine",
            Self::Escalate => "Escalate",
        }
    }
}

/// Compact inline pill view for a live modal spell on the stack or cast strip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalModeBadgeView {
    /// Number of selected modes (clamped to `0..=total_modes`).
    pub chosen_modes: u8,
    /// Total printed modes on the spell.
    pub total_modes: u8,
    /// Modal variant (`Standard`, `Entwine`, or `Escalate`).
    pub kind: ModalBadgeKind,
    /// Extra generic/colored mana value paid for Entwine or Escalate.
    pub extra_mana_value: u32,
    /// Compact pure-ASCII pill text (e.g. `"Entwine 3/3 (+2)"`).
    pub pill_label: String,
    /// Pure-ASCII accessible tooltip text.
    pub tooltip: String,
}

/// Builds a bounded, pure-ASCII [`ModalModeBadgeView`].
#[must_use]
pub fn build_modal_mode_badge(
    chosen_modes: u8,
    total_modes: u8,
    kind: ModalBadgeKind,
    extra_mana_value: u32,
) -> ModalModeBadgeView {
    let total = total_modes.max(1);
    let chosen = match kind {
        ModalBadgeKind::Entwine => total,
        ModalBadgeKind::Standard | ModalBadgeKind::Escalate => chosen_modes.min(total),
    };
    let pill_label = if extra_mana_value > 0 {
        format!("{} {chosen}/{total} (+{extra_mana_value})", kind.label())
    } else {
        format!("{} {chosen}/{total}", kind.label())
    };
    let tooltip = match kind {
        ModalBadgeKind::Standard => format!("Modal spell: {chosen} of {total} modes selected."),
        ModalBadgeKind::Entwine => {
            format!("Entwine paid (+{extra_mana_value}): all {total} modes selected.")
        }
        ModalBadgeKind::Escalate => {
            format!("Escalate paid (+{extra_mana_value}): {chosen} of {total} modes selected.")
        }
    };
    ModalModeBadgeView {
        chosen_modes: chosen,
        total_modes: total,
        kind,
        extra_mana_value,
        pill_label,
        tooltip,
    }
}

/// Compact Monarch / Initiative crown badge for a Commander seat status strip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrownIndicatorView {
    /// Zero-based seat index.
    pub seat_id: u8,
    /// True when this seat holds the Monarch designation (CR 724).
    pub is_monarch: bool,
    /// True when this seat holds the Initiative designation (CR 725).
    pub has_initiative: bool,
    /// Optional pure-ASCII Undercity room name.
    pub undercity_room: Option<String>,
    /// Compact inline pill label (empty string when holding neither crown).
    pub badge_label: String,
    /// Pure-ASCII hover tooltip.
    pub tooltip: String,
    /// Pure-ASCII CSS modifier class name.
    pub css_class: String,
}

/// Builds a compact [`CrownIndicatorView`] for the seat status strip.
#[must_use]
pub fn build_seat_crown_indicator(
    seat_id: u8,
    is_monarch: bool,
    has_initiative: bool,
    undercity_room: Option<&str>,
) -> CrownIndicatorView {
    let clean_room = undercity_room
        .map(sanitize_badge_ascii)
        .filter(|s| !s.is_empty());

    let (badge_label, tooltip, css_class) = match (is_monarch, has_initiative) {
        (true, true) => {
            let room_note = clean_room
                .as_deref()
                .map(|r| format!(" Room: {r}."))
                .unwrap_or_default();
            (
                "Crown + Init".to_owned(),
                format!(
                    "Seat {}: Monarch (CR 724, end-step draw) and Initiative (CR 725, upkeep venture).{room_note}",
                    seat_id.saturating_add(1)
                ),
                "seat-crown-badge seat-crown-both".to_owned(),
            )
        }
        (true, false) => (
            "Monarch".to_owned(),
            format!(
                "Seat {}: Monarch (CR 724). Draw a card on end step; combat damage steals it.",
                seat_id.saturating_add(1)
            ),
            "seat-crown-badge seat-crown-monarch".to_owned(),
        ),
        (false, true) => {
            let room_note = clean_room
                .as_deref()
                .map(|r| format!(" Room: {r}."))
                .unwrap_or_default();
            (
                "Initiative".to_owned(),
                format!(
                    "Seat {}: Initiative (CR 725). Venture into Undercity on upkeep.{room_note}",
                    seat_id.saturating_add(1)
                ),
                "seat-crown-badge seat-crown-initiative".to_owned(),
            )
        }
        (false, false) => (String::new(), String::new(), "seat-crown-badge".to_owned()),
    };

    CrownIndicatorView {
        seat_id,
        is_monarch,
        has_initiative,
        undercity_room: clean_room,
        badge_label,
        tooltip,
        css_class,
    }
}

/// Compact tooltip badge for a Battle permanent (CR 310).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleCounterBadgeView {
    /// Current defense counter count (`0` means defeated / ready to transform).
    pub defense_counters: u32,
    /// Optional protecting opponent seat index.
    pub protector_seat: Option<u8>,
    /// Compact pure-ASCII pill label.
    pub badge_label: String,
    /// Pure-ASCII hover tooltip.
    pub tooltip: String,
}

/// Builds a pure-ASCII CR 310 Battle defense badge.
#[must_use]
pub fn build_battle_badge(
    defense_counters: u32,
    protector_seat: Option<u8>,
) -> BattleCounterBadgeView {
    let protector_note = protector_seat
        .map(|s| format!(" Protected by Seat {}.", s.saturating_add(1)))
        .unwrap_or_default();
    let (badge_label, tooltip) = if defense_counters == 0 {
        (
            "Def: 0 (Flip)".to_owned(),
            format!(
                "Battle - Siege (CR 310.12b): 0 defense; exile and cast transformed.{protector_note}"
            ),
        )
    } else {
        (
            format!("Def: {defense_counters}"),
            format!(
                "Battle - Siege (CR 310.12): {defense_counters} defense counters remaining.{protector_note}"
            ),
        )
    };
    BattleCounterBadgeView {
        defense_counters,
        protector_seat,
        badge_label,
        tooltip,
    }
}

/// Compact tooltip badge for counters placed on an exiled card (CR 702.126).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExiledCounterBadgeView {
    /// Sanitized counter kind label (e.g. `"time"`, `"void"`, `"hit"`).
    pub counter_label: String,
    /// Current counter count on the exiled card.
    pub counter_count: u32,
    /// Compact pure-ASCII pill label (empty when `counter_count == 0`).
    pub badge_label: String,
    /// Pure-ASCII hover tooltip.
    pub tooltip: String,
}

/// Builds a pure-ASCII CR 702.126 exiled-card counter tooltip badge.
#[must_use]
pub fn build_exiled_counter_badge(
    counter_label: &str,
    counter_count: u32,
) -> ExiledCounterBadgeView {
    let clean_label = {
        let s = sanitize_badge_ascii(counter_label);
        if s.is_empty() {
            "counter".to_owned()
        } else {
            s
        }
    };
    if counter_count == 0 {
        return ExiledCounterBadgeView {
            counter_label: clean_label,
            counter_count: 0,
            badge_label: String::new(),
            tooltip: String::new(),
        };
    }
    ExiledCounterBadgeView {
        badge_label: format!("Exile {clean_label}: {counter_count}"),
        tooltip: format!(
            "Exiled card carries {counter_count} {clean_label} counter(s) (CR 702.126)."
        ),
        counter_label: clean_label,
        counter_count,
    }
}

fn sanitize_badge_ascii(raw: &str) -> String {
    raw.chars()
        .filter(|ch| ch.is_ascii() && !ch.is_ascii_control())
        .collect::<String>()
        .trim()
        .to_owned()
}
