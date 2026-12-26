//! Deterministic showcase helper for CLI / MCP inspection.

use serde::{Deserialize, Serialize};

use crate::controller::HandFanController;
use crate::drag::{DragOutcome, PlayZoneBounds, SnapTarget};
use crate::layout::{
    CardKind, CastTiming, HandCardInput, HandFanLayout, TargetingRequirement, TimingWindow,
    TurnContext, ViewportPoint,
};
use crate::mana::{
    ManaColor, ManaCost, ManaSource, ManaSourceKind, ManaSourceStatus, SourceUtilityFlag,
};

/// Summary report emitted by [`showcase_tabletop_hand_layout`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabletopHandLayoutShowcase {
    pub card_count: usize,
    pub command_zone_present: bool,
    pub hovered_card_id: Option<String>,
    pub glow_labels: Vec<String>,
    pub hovered_auto_tap_sources: Vec<String>,
    pub drag_commit_action: Option<String>,
    pub layout_digest: String,
    pub layout: HandFanLayout,
}

/// Builds a representative 7-card hand + commander + mixed mana base showcase.
#[must_use]
pub fn showcase_tabletop_hand_layout() -> TabletopHandLayoutShowcase {
    let ctx = TurnContext {
        timing_window: TimingWindow::SorceryMainEmptyStack,
        land_drops_remaining: 1,
        available_life: 40,
        mana_sources: vec![
            ManaSource::basic_land("land-plains-1", "Plains", ManaColor::White),
            ManaSource::basic_land("land-island-1", "Island", ManaColor::Blue),
            ManaSource::basic_land("land-mountain-1", "Mountain", ManaColor::Red),
            ManaSource {
                source_id: "land-steam-vents".to_owned(),
                name: "Steam Vents".to_owned(),
                kind: ManaSourceKind::DualLand,
                produced_colors: vec![ManaColor::Blue, ManaColor::Red],
                amount_per_tap: 1,
                status: ManaSourceStatus::Ready,
                utility: SourceUtilityFlag::ManaOnly,
                life_cost_per_tap: 0,
                tap_priority_override: None,
            },
            ManaSource {
                source_id: "land-utility".to_owned(),
                name: "Arcane Lighthouse".to_owned(),
                kind: ManaSourceKind::UtilityLand,
                produced_colors: vec![ManaColor::Colorless],
                amount_per_tap: 1,
                status: ManaSourceStatus::Ready,
                utility: SourceUtilityFlag::HasActivatedAbility,
                life_cost_per_tap: 0,
                tap_priority_override: None,
            },
        ],
    };

    let hand = vec![
        HandCardInput::land("c1", "Island"),
        HandCardInput::spell(
            "c2",
            "Opt",
            CardKind::Instant,
            ManaCost {
                blue: 1,
                ..ManaCost::zero()
            },
            CastTiming::InstantSpeed,
        ),
        HandCardInput {
            targeting: TargetingRequirement::RequiresTarget {
                has_legal_targets: true,
            },
            ..HandCardInput::spell(
                "c3",
                "Lightning Bolt",
                CardKind::Instant,
                ManaCost {
                    red: 1,
                    ..ManaCost::zero()
                },
                CastTiming::InstantSpeed,
            )
        },
        HandCardInput::spell(
            "c4",
            "Divination",
            CardKind::Sorcery,
            ManaCost {
                generic: 2,
                blue: 1,
                ..ManaCost::zero()
            },
            CastTiming::SorcerySpeed,
        ),
        HandCardInput::spell(
            "c5",
            "Sunblade Knight",
            CardKind::Creature,
            ManaCost {
                generic: 1,
                white: 1,
                ..ManaCost::zero()
            },
            CastTiming::SorcerySpeed,
        ),
        HandCardInput::spell(
            "c6",
            "Astral Ultimatum",
            CardKind::Sorcery,
            ManaCost {
                generic: 4,
                white: 2,
                blue: 1,
                ..ManaCost::zero()
            },
            CastTiming::SorcerySpeed,
        ),
        HandCardInput::spell(
            "c7",
            "Sol Ring",
            CardKind::Artifact,
            ManaCost {
                generic: 1,
                ..ManaCost::zero()
            },
            CastTiming::SorcerySpeed,
        ),
    ];

    let commander = HandCardInput::commander(
        "cmd-1",
        "Starlight Regent",
        ManaCost {
            generic: 1,
            white: 1,
            blue: 1,
            ..ManaCost::zero()
        },
        0,
    );

    let play_zone = PlayZoneBounds {
        snap_targets: vec![SnapTarget {
            target_id: "opp-1".to_owned(),
            label: "Opponent".to_owned(),
            anchor_bps: ViewportPoint {
                x_bps: 5_000,
                y_bps: 1_500,
            },
            radius_bps: 600,
        }],
        ..PlayZoneBounds::default()
    };

    let mut controller = HandFanController::new().with_play_zone(play_zone);
    controller.set_hover(Some("c4".to_owned()));
    let layout = controller.compute_layout(&hand, Some(&commander), &ctx);

    let glow_labels = layout
        .cards
        .iter()
        .map(|c| c.glow.label().to_owned())
        .collect();
    let hovered_auto_tap_sources = layout
        .cards
        .iter()
        .find(|c| c.hovered)
        .and_then(|c| c.auto_tap_preview.as_ref())
        .map(|p| {
            p.sources_to_tap
                .iter()
                .map(|s| s.source_id.clone())
                .collect()
        })
        .unwrap_or_default();

    let drag_commit_action = if controller
        .begin_drag(
            &hand[3],
            ViewportPoint {
                x_bps: 5_000,
                y_bps: 8_600,
            },
            &ctx,
        )
        .is_ok()
    {
        let _ = controller.update_drag(ViewportPoint {
            x_bps: 5_000,
            y_bps: 4_000,
        });
        match controller.release_drag(&hand[3], &ctx) {
            DragOutcome::Committed { action, .. } => Some(format!("{action:?}")),
            _ => None,
        }
    } else {
        None
    };

    TabletopHandLayoutShowcase {
        card_count: layout.cards.len(),
        command_zone_present: layout.command_zone_slot.is_some(),
        hovered_card_id: layout.hovered_card_id.clone(),
        glow_labels,
        hovered_auto_tap_sources,
        drag_commit_action,
        layout_digest: layout.digest.clone(),
        layout,
    }
}

/// Returns [`showcase_tabletop_hand_layout`] serialized as deterministic JSON.
#[must_use]
pub fn showcase_tabletop_hand_layout_json() -> String {
    serde_json::to_string_pretty(&showcase_tabletop_hand_layout()).unwrap_or_default()
}
