//! `bevy_a11y` / `accesskit 0.24.1` screen-reader node synchronization for interactive cards.

use accesskit::{Node, Role, Toggled};
use bevy::a11y::AccessibilityNode;
use bevy::ecs::query::Has;
use bevy::ecs::system::Query;

use crate::components::{
    CardEntity, CardFocusState, CardHoverState, CommanderTag, ManaSourceTag, TapState,
    TargetableTag,
};

/// Flags summarizing screen-reader-relevant traits on a card entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CardAccessibilityTraits {
    /// Tap orientation of the card.
    pub tap_state: TapState,
    /// Hover/drag state of the card.
    pub hover_state: CardHoverState,
    /// Keyboard/pointer focus state of the card.
    pub focus_state: CardFocusState,
    /// Whether the card carries [`CommanderTag`].
    pub is_commander: bool,
    /// Whether the card carries [`ManaSourceTag`].
    pub is_mana_source: bool,
    /// Whether the card carries [`TargetableTag`].
    pub is_targetable: bool,
}

/// Builds a deterministic [`accesskit::Node`] representing an interactive tabletop card.
#[must_use]
pub fn build_card_a11y_node(card: &CardEntity, traits: CardAccessibilityTraits) -> Node {
    let mut node = Node::new(Role::Button);

    let mut label = format!(
        "{} ({}, seat {})",
        card.oracle_name,
        card.zone.label(),
        card.seat.0
    );
    if traits.is_commander {
        label.push_str(" [commander]");
    }
    node.set_label(label);

    let mut state_parts = Vec::new();
    match traits.tap_state {
        TapState::Tapped => {
            node.set_toggled(Toggled::True);
            state_parts.push("tapped");
        }
        TapState::Untapped => {
            node.set_toggled(Toggled::False);
            state_parts.push("untapped");
        }
    }

    match traits.hover_state {
        CardHoverState::Idle => {}
        CardHoverState::Hovered => state_parts.push("hovered"),
        CardHoverState::Dragged => state_parts.push("dragging"),
    }

    match traits.focus_state {
        CardFocusState::Unfocused => {}
        CardFocusState::Focused => {
            node.set_selected(true);
            state_parts.push("focused");
        }
        CardFocusState::Inspected => {
            node.set_selected(true);
            state_parts.push("inspected");
        }
    }

    node.set_state_description(state_parts.join(", "));

    let mut desc_parts = Vec::new();
    if traits.is_mana_source {
        desc_parts.push("mana source");
    }
    if traits.is_targetable {
        desc_parts.push("legal target");
    }
    if !desc_parts.is_empty() {
        node.set_description(desc_parts.join(", "));
    }

    node
}

/// Synchronizes [`AccessibilityNode`] labels, roles, and states for every card entity.
#[allow(clippy::type_complexity)]
pub fn sync_card_accessibility_nodes(
    mut query: Query<(
        &CardEntity,
        &TapState,
        &CardHoverState,
        &CardFocusState,
        Has<CommanderTag>,
        Has<ManaSourceTag>,
        Has<TargetableTag>,
        &mut AccessibilityNode,
    )>,
) {
    for (card, tap, hover, focus, is_commander, is_mana_source, is_targetable, mut a11y) in
        &mut query
    {
        let traits = CardAccessibilityTraits {
            tap_state: *tap,
            hover_state: *hover,
            focus_state: *focus,
            is_commander,
            is_mana_source,
            is_targetable,
        };
        a11y.0 = build_card_a11y_node(card, traits);
    }
}
