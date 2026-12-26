//! Opt-in Bevy `0.20.1` plugin integrating [`BindingMap`], [`GamepadRadialMenu`],
//! [`ColorblindPalette`], and [`ScreenReaderQueue`] with `bevy_input_focus` and `bevy_a11y`.

use accesskit::{Live, Node, Role};
use bevy::a11y::AccessibilityNode;
use bevy::app::{App, Plugin, Startup, Update};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode as BevyKeyCode;
use bevy::input_focus::{InputFocus, InputFocusVisible};

use crate::{
    Announcement, AnnouncementPriority, BindingMap, ColorblindMode, ColorblindPalette,
    EnqueueOutcome, GamepadRadialMenu, KeyChord, KeyCode, MOD_ALT, MOD_CTRL, MOD_META, MOD_NONE,
    MOD_SHIFT, RadialSector, ScreenReaderQueue, ShortcutAction, WcagLevel,
};

/// Marker component for the root ARIA live-region accessibility node.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct A11yLiveRegionMarker;

/// Marker component attached to each radial menu wedge accessibility node.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct A11yRadialMenuNode {
    /// Compass sector represented by this node.
    pub sector: RadialSector,
    /// Bound semantic tabletop action.
    pub action: ShortcutAction,
}

/// Marker component attached to each colorblind palette swatch accessibility node.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct A11yPaletteSwatchNode {
    /// Canonical mana color tag (`"W"`, `"U"`, `"B"`, `"R"`, `"G"`).
    pub mana_tag: String,
    /// Colorblind-safe shape glyph identifier.
    pub glyph_tag: String,
    /// Pure-integer WCAG contrast ratio scaled by 100.
    pub contrast_ratio_x100: u32,
}

/// Marker component linking a focusable Bevy UI/board entity to a [`ShortcutAction`].
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortcutFocusAnchor {
    /// Action associated with this focusable target.
    pub action: ShortcutAction,
    /// Monotonic tab order index.
    pub tab_order: i32,
}

/// ECS message emitted when a keyboard chord or gamepad radial sector triggers an action.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortcutTriggeredEvent {
    /// Resolved semantic tabletop action.
    pub action: ShortcutAction,
    /// Input chord if triggered via keyboard (`None` for gamepad radial).
    pub chord: Option<KeyChord>,
    /// Radial sector if triggered via analog stick (`None` for keyboard).
    pub radial_sector: Option<RadialSector>,
}

/// ECS message requesting live shortcut rebinding with duplicate-chord conflict checks.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RebindShortcutEvent {
    /// Action to rebind.
    pub action: ShortcutAction,
    /// Target key chord.
    pub chord: KeyChord,
}

/// ECS message feeding integer analog stick coordinates (`-1000..=1000`) to the radial menu.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RadialStickInputEvent {
    /// Horizontal stick deflection in milli-units.
    pub x_milli: i32,
    /// Vertical stick deflection in milli-units (`+y` up).
    pub y_milli: i32,
    /// Deadzone radius in milli-units.
    pub deadzone_milli: i32,
}

/// ECS message switching the active [`ColorblindMode`] preset.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwitchColorblindModeEvent {
    /// Target color-vision deficiency or contrast preset.
    pub mode: ColorblindMode,
}

/// ECS message enqueueing a screen-reader announcement into the bounded ARIA live queue.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct EnqueueAnnouncementEvent {
    /// Politeness level (`Polite` or `Assertive`).
    pub priority: AnnouncementPriority,
    /// Category tag used for deduplication.
    pub category: String,
    /// Announcement text.
    pub message: String,
    /// Deterministic timestamp in milliseconds.
    pub timestamp_ms: u64,
}

/// ECS message draining all queued screen-reader announcements immediately (`0 ms`).
#[derive(Message, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FlushAnnouncementsEvent;

/// ECS message emitted when a shortcut rebind or palette operation fails validation.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct ShortcutsA11yErrorEvent {
    /// Human-readable error message from [`ShortcutsA11yError`](crate::ShortcutsA11yError).
    pub message: String,
}

/// Bevy ECS resource managing conflict-checked bindings, radial menu, palette, and ARIA queue.
#[derive(Resource, Debug, Clone)]
pub struct TabletopShortcutsA11yState {
    /// Conflict-checked keyboard shortcut mapping.
    pub bindings: BindingMap,
    /// Eight-wedge gamepad radial wheel.
    pub radial_menu: GamepadRadialMenu,
    /// Active colorblind-safe mana palette.
    pub palette: ColorblindPalette,
    /// Bounded, deduplicating ARIA live-region queue.
    pub announcements: ScreenReaderQueue,
    /// Most recent announcement popped or flushed to the live-region [`AccessibilityNode`].
    pub active_announcement: Option<Announcement>,
    /// Last action triggered via keyboard or radial stick.
    pub last_triggered_action: Option<ShortcutAction>,
    /// Minimum WCAG contrast level achieved across all 5 swatches.
    pub min_palette_wcag: WcagLevel,
    /// Last validation or conflict error.
    pub last_error: Option<String>,
    /// Monotonic revision bumped whenever accessibility nodes must re-sync.
    pub revision: u64,
    /// Revision last written to `AccessibilityNode` components.
    pub synced_revision: u64,
    /// Total `Update` ticks processed.
    pub update_ticks: u64,
}

impl Default for TabletopShortcutsA11yState {
    fn default() -> Self {
        let bindings = BindingMap::default_arena();
        let radial_menu = GamepadRadialMenu::default_arena();
        let palette = ColorblindPalette::preset(ColorblindMode::Default);
        let announcements =
            ScreenReaderQueue::new(16, 1500).expect("default queue capacity 16 must be valid");
        let min_palette_wcag = compute_min_wcag(&palette);
        Self {
            bindings,
            radial_menu,
            palette,
            announcements,
            active_announcement: None,
            last_triggered_action: None,
            min_palette_wcag,
            last_error: None,
            revision: 1,
            synced_revision: 0,
            update_ticks: 0,
        }
    }
}

fn compute_min_wcag(palette: &ColorblindPalette) -> WcagLevel {
    palette
        .contrast_report()
        .ok()
        .and_then(|rows| rows.into_iter().map(|(_, _, lvl)| lvl).min())
        .unwrap_or(WcagLevel::Fail)
}

/// Bevy `0.20.1` plugin integrating keyboard/gamepad shortcuts, `bevy_input_focus`,
/// and `bevy_a11y` / `accesskit` screen-reader nodes.
#[derive(Debug, Default, Clone, Copy)]
pub struct TabletopShortcutsA11yBevyPlugin;

impl Plugin for TabletopShortcutsA11yBevyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InputFocus>()
            .init_resource::<InputFocusVisible>()
            .init_resource::<TabletopShortcutsA11yState>()
            .add_message::<ShortcutTriggeredEvent>()
            .add_message::<RebindShortcutEvent>()
            .add_message::<RadialStickInputEvent>()
            .add_message::<SwitchColorblindModeEvent>()
            .add_message::<EnqueueAnnouncementEvent>()
            .add_message::<FlushAnnouncementsEvent>()
            .add_message::<ShortcutsA11yErrorEvent>()
            .add_systems(Startup, spawn_a11y_nodes)
            .add_systems(
                Update,
                (
                    process_keyboard_shortcuts,
                    process_shortcut_and_a11y_events,
                    sync_a11y_nodes,
                )
                    .chain(),
            );
    }
}

fn spawn_a11y_nodes(mut commands: Commands, state: Res<TabletopShortcutsA11yState>) {
    let mut live_node = Node::new(Role::Region);
    live_node.set_label("Tabletop Live Announcements");
    live_node.set_live(Live::Polite);
    commands.spawn((A11yLiveRegionMarker, AccessibilityNode(live_node)));

    for wedge in state.radial_menu.wedges() {
        let mut node = Node::new(Role::Button);
        node.set_label(wedge.label.clone());
        commands.spawn((
            A11yRadialMenuNode {
                sector: wedge.sector,
                action: wedge.action,
            },
            ShortcutFocusAnchor {
                action: wedge.action,
                tab_order: i32::try_from(wedge.sector.index()).unwrap_or(0),
            },
            AccessibilityNode(node),
        ));
    }

    let report = state.palette.contrast_report().unwrap_or_default();
    for (swatch, (_, ratio, _)) in state.palette.swatches.iter().zip(report) {
        let mut node = Node::new(Role::Label);
        node.set_label(format!("{} mana ({})", swatch.label, swatch.glyph_tag));
        commands.spawn((
            A11yPaletteSwatchNode {
                mana_tag: swatch.mana.tag().to_owned(),
                glyph_tag: swatch.glyph_tag.clone(),
                contrast_ratio_x100: ratio,
            },
            AccessibilityNode(node),
        ));
    }
}

fn process_keyboard_shortcuts(
    keys: Option<Res<ButtonInput<BevyKeyCode>>>,
    mut state: ResMut<TabletopShortcutsA11yState>,
    mut focus_visible: ResMut<InputFocusVisible>,
    mut triggered: MessageWriter<ShortcutTriggeredEvent>,
) {
    let Some(keys) = keys else {
        return;
    };

    let mut modifiers = MOD_NONE;
    if keys.pressed(BevyKeyCode::ShiftLeft) || keys.pressed(BevyKeyCode::ShiftRight) {
        modifiers |= MOD_SHIFT;
    }
    if keys.pressed(BevyKeyCode::ControlLeft) || keys.pressed(BevyKeyCode::ControlRight) {
        modifiers |= MOD_CTRL;
    }
    if keys.pressed(BevyKeyCode::AltLeft) || keys.pressed(BevyKeyCode::AltRight) {
        modifiers |= MOD_ALT;
    }
    if keys.pressed(BevyKeyCode::SuperLeft) || keys.pressed(BevyKeyCode::SuperRight) {
        modifiers |= MOD_META;
    }

    for &bevy_key in keys.get_just_pressed() {
        let Some(key) = map_bevy_keycode(bevy_key) else {
            continue;
        };
        if bevy_key == BevyKeyCode::Tab {
            focus_visible.0 = true;
        }
        let chord = KeyChord::with_modifiers(key, modifiers);
        if let Some(action) = state.bindings.action_for_chord(chord) {
            state.last_triggered_action = Some(action);
            triggered.write(ShortcutTriggeredEvent {
                action,
                chord: Some(chord),
                radial_sector: None,
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn process_shortcut_and_a11y_events(
    mut state: ResMut<TabletopShortcutsA11yState>,
    mut rebinds: MessageReader<RebindShortcutEvent>,
    mut sticks: MessageReader<RadialStickInputEvent>,
    mut modes: MessageReader<SwitchColorblindModeEvent>,
    mut enqueues: MessageReader<EnqueueAnnouncementEvent>,
    mut flushes: MessageReader<FlushAnnouncementsEvent>,
    mut triggered: MessageWriter<ShortcutTriggeredEvent>,
    mut errors: MessageWriter<ShortcutsA11yErrorEvent>,
) {
    state.update_ticks = state.update_ticks.saturating_add(1);
    let mut dirty = false;

    for ev in rebinds.read() {
        match state.bindings.rebind(ev.action, ev.chord) {
            Ok(_) => {
                state.last_error = None;
                dirty = true;
            }
            Err(err) => {
                let message = err.to_string();
                state.last_error = Some(message.clone());
                errors.write(ShortcutsA11yErrorEvent { message });
            }
        }
    }

    for ev in sticks.read() {
        if let Some(sector) =
            GamepadRadialMenu::sector_from_stick(ev.x_milli, ev.y_milli, ev.deadzone_milli)
            && let Some(action) =
                state
                    .radial_menu
                    .action_for_stick(ev.x_milli, ev.y_milli, ev.deadzone_milli)
        {
            state.last_triggered_action = Some(action);
            triggered.write(ShortcutTriggeredEvent {
                action,
                chord: None,
                radial_sector: Some(sector),
            });
        }
    }

    for ev in modes.read() {
        if state.palette.mode != ev.mode {
            state.palette = ColorblindPalette::preset(ev.mode);
            state.min_palette_wcag = compute_min_wcag(&state.palette);
            dirty = true;
        }
    }

    for ev in enqueues.read() {
        let outcome = state.announcements.enqueue(
            ev.priority,
            ev.category.clone(),
            ev.message.clone(),
            ev.timestamp_ms,
        );
        if matches!(
            outcome,
            EnqueueOutcome::Enqueued { .. } | EnqueueOutcome::EvictedOldest { .. }
        ) {
            dirty = true;
        }
    }

    for _ in flushes.read() {
        let drained = state.announcements.flush_immediate();
        if let Some(first) = drained.into_iter().next() {
            state.active_announcement = Some(first);
            dirty = true;
        }
    }

    if state.active_announcement.is_none()
        && let Some(next) = state.announcements.pop_next()
    {
        state.active_announcement = Some(next);
        dirty = true;
    }

    if dirty {
        state.revision = state.revision.saturating_add(1);
    }
}

/// Deterministically cycles keyboard/gamepad focus across `anchors` sorted by
/// `(tab_order, entity)` with wrap-around at both ends.
#[must_use]
pub fn cycle_focus_anchor(
    anchors: &[(Entity, ShortcutFocusAnchor)],
    current: Option<Entity>,
    forward: bool,
) -> Option<Entity> {
    if anchors.is_empty() {
        return None;
    }
    let mut ordered: Vec<(Entity, ShortcutFocusAnchor)> = anchors.to_vec();
    ordered.sort_by_key(|(entity, anchor)| (anchor.tab_order, *entity));
    let len = ordered.len();
    let Some(curr) = current else {
        return if forward {
            Some(ordered[0].0)
        } else {
            Some(ordered[len - 1].0)
        };
    };
    let Some(pos) = ordered.iter().position(|(entity, _)| *entity == curr) else {
        return if forward {
            Some(ordered[0].0)
        } else {
            Some(ordered[len - 1].0)
        };
    };
    let next_pos = if forward {
        (pos + 1) % len
    } else {
        (pos + len - 1) % len
    };
    Some(ordered[next_pos].0)
}

fn sync_a11y_nodes(
    mut state: ResMut<TabletopShortcutsA11yState>,
    mut live_nodes: Query<&mut AccessibilityNode, With<A11yLiveRegionMarker>>,
    mut swatch_nodes: Query<
        (&mut A11yPaletteSwatchNode, &mut AccessibilityNode),
        bevy::ecs::query::Without<A11yLiveRegionMarker>,
    >,
    focus: Res<InputFocus>,
    anchors: Query<(Entity, &ShortcutFocusAnchor)>,
) {
    if state.synced_revision == state.revision {
        return;
    }

    if let Some(mut live) = live_nodes.iter_mut().next() {
        let mut node = Node::new(Role::Region);
        if let Some(ann) = &state.active_announcement {
            node.set_live(match ann.priority {
                AnnouncementPriority::Assertive => Live::Assertive,
                AnnouncementPriority::Polite => Live::Polite,
            });
            node.set_label(ann.message.clone());
        } else {
            node.set_live(Live::Polite);
            node.set_label("Tabletop Live Announcements");
        }
        if let Some(focused) = focus.get()
            && let Ok((_, anchor)) = anchors.get(focused)
        {
            node.set_description(format!("Focused action: {}", anchor.action.tag()));
        }
        live.0 = node;
    }

    if let Ok(report) = state.palette.contrast_report() {
        for (mut swatch_meta, mut a11y) in &mut swatch_nodes {
            if let Some((swatch, (_, ratio, _))) = state
                .palette
                .swatches
                .iter()
                .zip(report.iter())
                .find(|(s, _)| s.mana.tag() == swatch_meta.mana_tag)
            {
                swatch_meta.contrast_ratio_x100 = *ratio;
                let mut node = Node::new(Role::Label);
                node.set_label(format!(
                    "{} mana ({}, {})",
                    swatch.label, swatch.glyph_tag, swatch.hex
                ));
                a11y.0 = node;
            }
        }
    }

    state.synced_revision = state.revision;
}

const fn map_bevy_keycode(key: BevyKeyCode) -> Option<KeyCode> {
    match key {
        BevyKeyCode::Space => Some(KeyCode::Space),
        BevyKeyCode::Enter => Some(KeyCode::Enter),
        BevyKeyCode::Escape => Some(KeyCode::Escape),
        BevyKeyCode::Tab => Some(KeyCode::Tab),
        BevyKeyCode::Backquote => Some(KeyCode::Backquote),
        BevyKeyCode::KeyA => Some(KeyCode::KeyA),
        BevyKeyCode::KeyB => Some(KeyCode::KeyB),
        BevyKeyCode::KeyC => Some(KeyCode::KeyC),
        BevyKeyCode::KeyD => Some(KeyCode::KeyD),
        BevyKeyCode::KeyE => Some(KeyCode::KeyE),
        BevyKeyCode::KeyF => Some(KeyCode::KeyF),
        BevyKeyCode::KeyG => Some(KeyCode::KeyG),
        BevyKeyCode::KeyH => Some(KeyCode::KeyH),
        BevyKeyCode::KeyI => Some(KeyCode::KeyI),
        BevyKeyCode::KeyJ => Some(KeyCode::KeyJ),
        BevyKeyCode::KeyK => Some(KeyCode::KeyK),
        BevyKeyCode::KeyL => Some(KeyCode::KeyL),
        BevyKeyCode::KeyM => Some(KeyCode::KeyM),
        BevyKeyCode::KeyN => Some(KeyCode::KeyN),
        BevyKeyCode::KeyO => Some(KeyCode::KeyO),
        BevyKeyCode::KeyP => Some(KeyCode::KeyP),
        BevyKeyCode::KeyQ => Some(KeyCode::KeyQ),
        BevyKeyCode::KeyR => Some(KeyCode::KeyR),
        BevyKeyCode::KeyS => Some(KeyCode::KeyS),
        BevyKeyCode::KeyT => Some(KeyCode::KeyT),
        BevyKeyCode::KeyU => Some(KeyCode::KeyU),
        BevyKeyCode::KeyV => Some(KeyCode::KeyV),
        BevyKeyCode::KeyW => Some(KeyCode::KeyW),
        BevyKeyCode::KeyX => Some(KeyCode::KeyX),
        BevyKeyCode::KeyY => Some(KeyCode::KeyY),
        BevyKeyCode::KeyZ => Some(KeyCode::KeyZ),
        BevyKeyCode::Digit0 => Some(KeyCode::Digit0),
        BevyKeyCode::Digit1 => Some(KeyCode::Digit1),
        BevyKeyCode::Digit2 => Some(KeyCode::Digit2),
        BevyKeyCode::Digit3 => Some(KeyCode::Digit3),
        BevyKeyCode::Digit4 => Some(KeyCode::Digit4),
        BevyKeyCode::Digit5 => Some(KeyCode::Digit5),
        BevyKeyCode::Digit6 => Some(KeyCode::Digit6),
        BevyKeyCode::Digit7 => Some(KeyCode::Digit7),
        BevyKeyCode::Digit8 => Some(KeyCode::Digit8),
        BevyKeyCode::Digit9 => Some(KeyCode::Digit9),
        BevyKeyCode::ArrowUp => Some(KeyCode::ArrowUp),
        BevyKeyCode::ArrowDown => Some(KeyCode::ArrowDown),
        BevyKeyCode::ArrowLeft => Some(KeyCode::ArrowLeft),
        BevyKeyCode::ArrowRight => Some(KeyCode::ArrowRight),
        BevyKeyCode::F1 => Some(KeyCode::F1),
        BevyKeyCode::F2 => Some(KeyCode::F2),
        BevyKeyCode::F3 => Some(KeyCode::F3),
        BevyKeyCode::F4 => Some(KeyCode::F4),
        BevyKeyCode::F5 => Some(KeyCode::F5),
        BevyKeyCode::F6 => Some(KeyCode::F6),
        BevyKeyCode::F7 => Some(KeyCode::F7),
        BevyKeyCode::F8 => Some(KeyCode::F8),
        BevyKeyCode::F9 => Some(KeyCode::F9),
        BevyKeyCode::F10 => Some(KeyCode::F10),
        BevyKeyCode::F11 => Some(KeyCode::F11),
        BevyKeyCode::F12 => Some(KeyCode::F12),
        _ => None,
    }
}
