//! Desktop Bevy `0.20.1` Card Hover / Selection Keyword Inspector Strip.
//!
//! Recognizes all 20 core MTG/Commander keywords via pure Rust, zero-float,
//! case-insensitive ASCII word-boundary matching and renders a compact,
//! non-overlapping tooltip strip with strict `0` Bevy `B0004` hierarchy warnings.

use bevy::app::{App, Plugin, Startup, Update};
use bevy::ecs::change_detection::DetectChanges;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildSpawnerCommands, Children};
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::ui::{
    AlignItems, BackgroundColor, BorderColor, Display, FlexDirection, FlexWrap, JustifyContent,
    Node, Overflow, PositionType, UiRect, Val, ZIndex,
};

use crate::odds_persona_hud::scrub_pure_ascii_no_spoiler;
use crate::ui::{
    COLOR_CARD, COLOR_GLASS_DRAWER, COLOR_GOLD, COLOR_PANEL_ALT, COLOR_SAPPHIRE, COLOR_TEXT,
    COLOR_TEXT_MUTED, spawn_label,
};

/// Exact number of core MTG/Commander keywords tracked by the inspector strip.
pub const CORE_KEYWORD_COUNT: usize = 20;

/// Width (px) of the bottom-right keyword inspector strip.
pub const KEYWORD_INSPECTOR_WIDTH_PX: f32 = 320.0;

/// Bottom clearance (px) keeping the strip strictly above bottom hand controls.
pub const KEYWORD_INSPECTOR_BOTTOM_PX: f32 = 72.0;

/// Right margin (px) keeping the strip cleanly inside `1440x900` and `1280x720`.
pub const KEYWORD_INSPECTOR_RIGHT_PX: f32 = 16.0;

/// Maximum height (px) clamping long multi-keyword tooltips inside `1280x720` (`72 + 420 <= 720`).
pub const KEYWORD_INSPECTOR_MAX_HEIGHT_PX: f32 = 420.0;

/// Maximum pure-ASCII title length (bytes) before truncating with `"..."`.
pub const KEYWORD_INSPECTOR_MAX_TITLE_BYTES: usize = 64;

fn scrub_and_clamp_title(raw: &str) -> String {
    let scrubbed = scrub_pure_ascii_no_spoiler(raw);
    if scrubbed.len() <= KEYWORD_INSPECTOR_MAX_TITLE_BYTES {
        return scrubbed;
    }
    let keep = KEYWORD_INSPECTOR_MAX_TITLE_BYTES.saturating_sub(3);
    let mut out = String::with_capacity(KEYWORD_INSPECTOR_MAX_TITLE_BYTES);
    out.push_str(&scrubbed[..keep]);
    out.push_str("...");
    out
}

/// Canonical identifier for each of the 20 core MTG/Commander keywords.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CoreKeywordId {
    /// Can only be blocked by creatures with flying or reach.
    Flying,
    /// Excess combat damage carries over to the defending player or planeswalker.
    Trample,
    /// Can attack and tap the turn it enters the battlefield.
    Haste,
    /// Attacking does not cause this creature to tap.
    Vigilance,
    /// Damage dealt also causes its controller to gain that much life.
    Lifelink,
    /// Any amount of damage it deals to a creature is lethal.
    Deathtouch,
    /// May be cast any time you could cast an instant.
    Flash,
    /// Counter spells or abilities targeting it unless an opponent pays the ward cost.
    Ward,
    /// Cannot be targeted by spells or abilities opponents control.
    Hexproof,
    /// Cannot be destroyed by damage or destroy effects.
    Indestructible,
    /// Cannot be blocked except by two or more creatures.
    Menace,
    /// Deals combat damage before creatures without first strike.
    FirstStrike,
    /// Deals both first-strike and regular combat damage.
    DoubleStrike,
    /// Can block creatures with flying.
    Reach,
    /// Cannot attack.
    Defender,
    /// Look at top cards, placing any on bottom and the rest on top in any order.
    Scry,
    /// Look at top cards, placing any into graveyard and the rest on top in any order.
    Surveil,
    /// Put cards from the top of a library into its graveyard.
    Mill,
    /// Forces a creature to attack another opponent if able.
    Goad,
    /// Exclusive crown granting an end-step card draw to its single holder.
    Monarch,
}

/// Static pure-ASCII definition for a recognized keyword.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeywordSpec {
    /// Canonical keyword identifier.
    pub id: CoreKeywordId,
    /// Display name (pure ASCII).
    pub name: &'static str,
    /// Lowercase match pattern used for word-boundary scanning.
    pub pattern: &'static str,
    /// Concise pure-ASCII reminder text.
    pub summary: &'static str,
}

/// Complete ordered table of all 20 core MTG/Commander keywords.
pub const CORE_KEYWORDS: [KeywordSpec; CORE_KEYWORD_COUNT] = [
    KeywordSpec {
        id: CoreKeywordId::Flying,
        name: "Flying",
        pattern: "flying",
        summary: "Blocked only by creatures with flying or reach.",
    },
    KeywordSpec {
        id: CoreKeywordId::Trample,
        name: "Trample",
        pattern: "trample",
        summary: "Excess combat damage carries over to the defender.",
    },
    KeywordSpec {
        id: CoreKeywordId::Haste,
        name: "Haste",
        pattern: "haste",
        summary: "Can attack and tap the turn it enters play.",
    },
    KeywordSpec {
        id: CoreKeywordId::Vigilance,
        name: "Vigilance",
        pattern: "vigilance",
        summary: "Attacking does not cause this creature to tap.",
    },
    KeywordSpec {
        id: CoreKeywordId::Lifelink,
        name: "Lifelink",
        pattern: "lifelink",
        summary: "Damage dealt also gains its controller that much life.",
    },
    KeywordSpec {
        id: CoreKeywordId::Deathtouch,
        name: "Deathtouch",
        pattern: "deathtouch",
        summary: "Any nonzero damage to a creature is lethal.",
    },
    KeywordSpec {
        id: CoreKeywordId::Flash,
        name: "Flash",
        pattern: "flash",
        summary: "Cast any time you could cast an instant.",
    },
    KeywordSpec {
        id: CoreKeywordId::Ward,
        name: "Ward",
        pattern: "ward",
        summary: "Counter opponent target unless its ward cost is paid.",
    },
    KeywordSpec {
        id: CoreKeywordId::Hexproof,
        name: "Hexproof",
        pattern: "hexproof",
        summary: "Cannot be targeted by opponents' spells or abilities.",
    },
    KeywordSpec {
        id: CoreKeywordId::Indestructible,
        name: "Indestructible",
        pattern: "indestructible",
        summary: "Cannot be destroyed by damage or destroy effects.",
    },
    KeywordSpec {
        id: CoreKeywordId::Menace,
        name: "Menace",
        pattern: "menace",
        summary: "Must be blocked by two or more creatures.",
    },
    KeywordSpec {
        id: CoreKeywordId::FirstStrike,
        name: "First Strike",
        pattern: "first strike",
        summary: "Deals combat damage in the first damage step.",
    },
    KeywordSpec {
        id: CoreKeywordId::DoubleStrike,
        name: "Double Strike",
        pattern: "double strike",
        summary: "Deals both first-strike and regular combat damage.",
    },
    KeywordSpec {
        id: CoreKeywordId::Reach,
        name: "Reach",
        pattern: "reach",
        summary: "Can block creatures with flying.",
    },
    KeywordSpec {
        id: CoreKeywordId::Defender,
        name: "Defender",
        pattern: "defender",
        summary: "This creature cannot attack.",
    },
    KeywordSpec {
        id: CoreKeywordId::Scry,
        name: "Scry",
        pattern: "scry",
        summary: "Look at top cards; move any to bottom, rest on top.",
    },
    KeywordSpec {
        id: CoreKeywordId::Surveil,
        name: "Surveil",
        pattern: "surveil",
        summary: "Look at top cards; move any to graveyard, rest on top.",
    },
    KeywordSpec {
        id: CoreKeywordId::Mill,
        name: "Mill",
        pattern: "mill",
        summary: "Put top cards of a library into its graveyard.",
    },
    KeywordSpec {
        id: CoreKeywordId::Goad,
        name: "Goad",
        pattern: "goad",
        summary: "Must attack another opponent on its next turn if able.",
    },
    KeywordSpec {
        id: CoreKeywordId::Monarch,
        name: "Monarch",
        pattern: "monarch",
        summary: "Single crown holder draws a card at end step.",
    },
];

/// Looks up the static [`KeywordSpec`] matching `id`.
#[must_use]
pub fn keyword_spec(id: CoreKeywordId) -> &'static KeywordSpec {
    CORE_KEYWORDS
        .iter()
        .find(|spec| spec.id == id)
        .expect("every CoreKeywordId exists in CORE_KEYWORDS")
}

/// Returns `true` if `pattern` (lowercase ASCII) appears inside `lower_haystack` on strict
/// ASCII alphanumeric word boundaries.
fn contains_ascii_word(lower_haystack: &[u8], pattern: &[u8]) -> bool {
    if pattern.is_empty() || pattern.len() > lower_haystack.len() {
        return false;
    }
    let last_start = lower_haystack.len() - pattern.len();
    for start in 0..=last_start {
        if &lower_haystack[start..start + pattern.len()] != pattern {
            continue;
        }
        let left_ok = start == 0 || !lower_haystack[start - 1].is_ascii_alphanumeric();
        let end = start + pattern.len();
        let right_ok = end == lower_haystack.len() || !lower_haystack[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
    }
    false
}

/// Extracts all matching core MTG/Commander keywords from `rules_text` in canonical order,
/// using pure-Rust, zero-float, case-insensitive ASCII word-boundary matching.
#[must_use]
pub fn extract_core_keywords(rules_text: &str) -> Vec<&'static KeywordSpec> {
    let lower = rules_text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    CORE_KEYWORDS
        .iter()
        .filter(|spec| contains_ascii_word(bytes, spec.pattern.as_bytes()))
        .collect()
}

/// Deterministic Bevy ECS resource storing the currently inspected card's recognized keywords.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Default)]
pub struct KeywordInspectorState {
    /// Scrubbed pure-ASCII name of the inspected card (`None` when hidden).
    pub card_name: Option<String>,
    /// Recognized core keywords in canonical order.
    pub matched_keywords: Vec<CoreKeywordId>,
    /// Whether the inspector strip is displayed.
    pub visible: bool,
}

impl KeywordInspectorState {
    /// Inspects `card_name` and `rules_text`, updating `matched_keywords` and `visible`.
    pub fn inspect_card(&mut self, card_name: &str, rules_text: &str) {
        let clean_name = scrub_and_clamp_title(card_name);
        let matches: Vec<CoreKeywordId> = extract_core_keywords(rules_text)
            .into_iter()
            .map(|spec| spec.id)
            .collect();
        self.visible = !matches.is_empty();
        self.card_name = if self.visible && !clean_name.is_empty() {
            Some(clean_name)
        } else {
            None
        };
        self.matched_keywords = matches;
    }

    /// Clears the active inspection and hides the strip.
    pub fn clear(&mut self) {
        self.card_name = None;
        self.matched_keywords.clear();
        self.visible = false;
    }
}

/// Deterministic Bevy `Message` updating [`KeywordInspectorState`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum KeywordInspectorAction {
    /// Inspect a hovered or selected card's rules text.
    InspectCard {
        /// Display name of the hovered/selected card.
        card_name: String,
        /// Oracle or reminder rules text to scan.
        rules_text: String,
    },
    /// Clear and hide the keyword inspector strip.
    Clear,
}

/// Marker on the root bottom-right keyword inspector strip container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeywordInspectorStripRootMarker;

/// Marker on the spawned inner content panel inside [`KeywordInspectorStripRootMarker`].
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeywordInspectorPanelMarker;

/// Marker on the active card title label inside the inspector strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeywordInspectorCardTitleMarker;

/// Marker on a single keyword pill + reminder row inside the inspector strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeywordInspectorEntryMarker(pub CoreKeywordId);

/// Consumes queued [`KeywordInspectorAction`] messages in FIFO order.
pub fn apply_keyword_inspector_actions(
    mut reader: MessageReader<KeywordInspectorAction>,
    mut state: ResMut<KeywordInspectorState>,
) {
    for action in reader.read() {
        match action {
            KeywordInspectorAction::InspectCard {
                card_name,
                rules_text,
            } => state.inspect_card(card_name, rules_text),
            KeywordInspectorAction::Clear => state.clear(),
        }
    }
}

/// Spawns the initially hidden bottom-right anchor node for the keyword inspector strip.
pub fn setup_keyword_inspector_strip_root(mut commands: Commands) {
    commands.spawn((
        KeywordInspectorStripRootMarker,
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(KEYWORD_INSPECTOR_RIGHT_PX),
            bottom: Val::Px(KEYWORD_INSPECTOR_BOTTOM_PX),
            width: Val::Px(KEYWORD_INSPECTOR_WIDTH_PX),
            max_width: Val::Percent(92.0),
            max_height: Val::Px(KEYWORD_INSPECTOR_MAX_HEIGHT_PX),
            display: Display::None,
            flex_direction: FlexDirection::Column,
            overflow: Overflow::clip(),
            ..Default::default()
        },
        ZIndex(62),
    ));
}

/// Synchronizes [`KeywordInspectorState`] into [`KeywordInspectorStripRootMarker`].
pub fn sync_keyword_inspector_strip_system(
    mut commands: Commands,
    state: Res<KeywordInspectorState>,
    mut root_q: Query<(Entity, &mut Node), With<KeywordInspectorStripRootMarker>>,
    children_q: Query<&Children>,
) {
    if !state.is_changed() {
        return;
    }
    let Ok((root_entity, mut node)) = root_q.single_mut() else {
        return;
    };
    if let Ok(children) = children_q.get(root_entity) {
        for child in children.iter() {
            commands.entity(*child).despawn();
        }
    }
    if state.visible && !state.matched_keywords.is_empty() {
        node.display = Display::Flex;
        commands.entity(root_entity).with_children(|root| {
            spawn_keyword_inspector_strip(root, &state);
        });
    } else {
        node.display = Display::None;
    }
}

/// Spawns the compact keyword inspector strip when visible and non-empty.
///
/// Every parent and child entity carries `Node` so zero Bevy `B0004` warnings are emitted.
pub fn spawn_keyword_inspector_strip(
    parent: &mut ChildSpawnerCommands,
    state: &KeywordInspectorState,
) {
    if !state.visible || state.matched_keywords.is_empty() {
        return;
    }
    parent
        .spawn((
            KeywordInspectorPanelMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.5)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_GLASS_DRAWER),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(6.0),
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .with_children(|hdr| {
                    let title = state.card_name.as_deref().unwrap_or("Keyword Inspector");
                    hdr.spawn((
                        KeywordInspectorCardTitleMarker,
                        Node {
                            flex_shrink: 1.0,
                            ..Default::default()
                        },
                        bevy::ui::widget::Text::new(scrub_and_clamp_title(title)),
                        bevy::text::TextFont {
                            font_size: bevy::text::FontSize::Px(10.5),
                            ..Default::default()
                        },
                        bevy::text::TextColor(COLOR_GOLD),
                    ));
                    spawn_label(
                        hdr,
                        format!("{} kw", state.matched_keywords.len()),
                        8.5,
                        COLOR_TEXT_MUTED,
                    );
                });

            panel
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(4.0),
                    row_gap: Val::Px(4.0),
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .with_children(|entries| {
                    for &kw_id in &state.matched_keywords {
                        let spec = keyword_spec(kw_id);
                        entries
                            .spawn((
                                KeywordInspectorEntryMarker(kw_id),
                                Node {
                                    width: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Column,
                                    padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                                    row_gap: Val::Px(1.0),
                                    border: UiRect::all(Val::Px(1.0)),
                                    flex_shrink: 0.0,
                                    ..Default::default()
                                },
                                BackgroundColor(COLOR_PANEL_ALT),
                                BorderColor::all(COLOR_SAPPHIRE),
                            ))
                            .with_children(|item| {
                                item.spawn((
                                    Node {
                                        flex_shrink: 0.0,
                                        padding: UiRect::right(Val::Px(2.0)),
                                        ..Default::default()
                                    },
                                    BackgroundColor(COLOR_CARD),
                                    bevy::ui::widget::Text::new(spec.name),
                                    bevy::text::TextFont {
                                        font_size: bevy::text::FontSize::Px(9.0),
                                        ..Default::default()
                                    },
                                    bevy::text::TextColor(COLOR_TEXT),
                                ));
                                spawn_label(item, spec.summary, 8.0, COLOR_TEXT_MUTED);
                            });
                    }
                });
        });
}

/// Tracks the last inspected session card synced into [`KeywordInspectorState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncedInspectedCard {
    screen: ef_arena_gui_state::ArenaScreen,
    object_id: u64,
    name: String,
    oracle_text: String,
}

/// Reactively bridges [`crate::plugin::ArenaGuiSessionResource::gui.inspected_card()`] into
/// [`KeywordInspectorState`] on [`ef_arena_gui_state::ArenaScreen::LiveTabletop`] and
/// [`ef_arena_gui_state::ArenaScreen::Deckbuilder`].
///
/// Only mutates [`KeywordInspectorState`] when the active inspected card changes (avoiding
/// per-frame node churn), clears cleanly when inspection returns to `None` or leaves an
/// eligible screen, and leaves manual [`KeywordInspectorAction`] inspections untouched
/// when no session card is actively tracked.
pub fn sync_inspected_card_to_keyword_inspector(
    session: Option<Res<crate::plugin::ArenaGuiSessionResource>>,
    mut state: ResMut<KeywordInspectorState>,
    mut last_synced: bevy::ecs::system::Local<Option<SyncedInspectedCard>>,
) {
    let Some(session) = session else {
        return;
    };
    let screen = session.gui.screen;
    let active = matches!(
        screen,
        ef_arena_gui_state::ArenaScreen::LiveTabletop
            | ef_arena_gui_state::ArenaScreen::Deckbuilder
    )
    .then(|| session.gui.inspected_card())
    .flatten();

    if let Some(card) = active {
        let unchanged = last_synced.as_ref().is_some_and(|prev| {
            prev.screen == screen
                && prev.object_id == card.object_id
                && prev.name == card.name
                && prev.oracle_text == card.oracle_text
        });
        if unchanged {
            return;
        }
        state.inspect_card(&card.name, &card.oracle_text);
        *last_synced = Some(SyncedInspectedCard {
            screen,
            object_id: card.object_id,
            name: card.name.clone(),
            oracle_text: card.oracle_text.clone(),
        });
    } else if last_synced.take().is_some()
        && (state.visible || state.card_name.is_some() || !state.matched_keywords.is_empty())
    {
        state.clear();
    }
}

/// Auto-clears the active keyword inspection whenever the active [`ef_arena_gui_state::ArenaScreen`]
/// changes so stale card tooltips never bleed across screens.
pub fn clear_keyword_inspector_on_screen_change(
    session: Option<Res<crate::plugin::ArenaGuiSessionResource>>,
    mut state: ResMut<KeywordInspectorState>,
    mut last_screen: bevy::ecs::system::Local<Option<ef_arena_gui_state::ArenaScreen>>,
) {
    let Some(session) = session else {
        return;
    };
    let current = session.gui.screen;
    if let Some(prev) = *last_screen
        && prev != current
        && state.visible
    {
        state.clear();
    }
    *last_screen = Some(current);
}

/// Headless-safe Bevy plugin registering [`KeywordInspectorState`], [`KeywordInspectorAction`],
/// the anchor root node, and reactive strip synchronization.
#[derive(Debug, Default, Clone, Copy)]
pub struct KeywordInspectorPlugin;

impl Plugin for KeywordInspectorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<KeywordInspectorState>()
            .add_message::<KeywordInspectorAction>()
            .add_systems(Startup, setup_keyword_inspector_strip_root)
            .add_systems(
                Update,
                (
                    apply_keyword_inspector_actions,
                    sync_keyword_inspector_strip_system,
                ),
            );
    }
}
