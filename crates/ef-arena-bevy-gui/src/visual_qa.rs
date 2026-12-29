//! Native GPU Desktop Visual QA screenshot tour driver for Bevy `0.20.1`.
//!
//! Opens the real `1440x900` window, walks all core Desktop screens and G73-G76
//! overlays via `ArenaUiInput` / `DesktopHubTab`, audits `ComputedNode` layout
//! bounds, captures swapchain PNGs via `bevy::render::view::screenshot`, writes
//! `desktop_qa_report.json`, and exits cleanly with `AppExit::Success`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use bevy::app::{App, AppExit, Plugin, PostUpdate};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::message::MessageWriter;
use bevy::ecs::observer::On;
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Commands, Query, ResMut};
use bevy::image::Image;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::ui::{ComputedNode, Display, Node, UiGlobalTransform};
use bevy::window::{PrimaryWindow, Window};
use ef_arena_gui_state::{ArenaScreen, ArenaUiInput};
use serde::Serialize;

use crate::desktop_hub::{DesktopHubTab, DesktopModeHubResource};
use crate::g76_ux::G76UxResource;
use crate::plugin::ArenaGuiSessionResource;

/// Default native Desktop Visual QA viewport resolution.
pub const VISUAL_QA_WIDTH: u32 = 1440;
/// Default native Desktop Visual QA viewport height.
pub const VISUAL_QA_HEIGHT: u32 = 900;
/// Rendered frames to wait on each stop so layout, text shaping, and swapchain settle.
const SETTLE_FRAMES_PER_STOP: u32 = 10;
/// Extra settle frames on the live 3D tabletop so PBR shadows, prisms, and arcs settle.
const TABLETOP_SETTLE_FRAMES: u32 = 18;
/// Extra warmup frames on the initial menu stop so async GPU shaders/swapchain finish.
const FIRST_STOP_SETTLE_FRAMES: u32 = 60;
/// Extra settle frames before retrying stop `0` after a blank/uniform cold-swapchain capture.
const FIRST_STOP_RETRY_SETTLE_FRAMES: u32 = 30;
/// Maximum number of blank-frame retries allowed on stop `0` (`main_menu`).
pub const MAX_BLANK_FRAME_RETRIES: u32 = 3;
/// Maximum per-channel RGB delta considered trivially uniform (e.g. flat clear color).
const BLANK_UNIFORM_MAX_SPREAD: u8 = 4;
/// Maximum RGB channel value considered near-black even with slight dithering/noise.
const BLANK_NEAR_BLACK_MAX_CHANNEL: u8 = 8;
/// Safety watchdog frames while waiting for a GPU screenshot readback.
const SCREENSHOT_TIMEOUT_FRAMES: u32 = 180;
/// Pixel tolerance before flagging a `ComputedNode` as extending past the viewport.
const VIEWPORT_OVERFLOW_TOLERANCE_PX: f32 = 2.0;
/// Safety cap while walking `ChildOf` ancestor chains during UI layout audits.
const MAX_ANCESTOR_DEPTH: usize = 256;

/// Summary counts and sample diagnostics returned by [`audit_ui_nodes`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UiNodeAuditResult {
    /// Total UI nodes queried (`Node` + `ComputedNode`).
    pub ui_node_count: usize,
    /// UI nodes whose own `display` is not `Display::None`, skipped because an
    /// ancestor in their `ChildOf` chain has `Display::None`.
    pub hidden_descendant_nodes_skipped: usize,
    /// Visible UI nodes (neither self nor any `ChildOf` ancestor has `Display::None`)
    /// whose computed width or height is `<= 0`.
    pub zero_size_count: usize,
    /// Visible non-empty UI nodes extending past the physical viewport bounds.
    pub out_of_viewport_count: usize,
    /// Up to 8 sample zero-size node diagnostics.
    pub sample_zero_size_nodes: Vec<String>,
    /// Up to 8 sample out-of-viewport node diagnostics.
    pub sample_overflow_nodes: Vec<String>,
}

/// Per-stop visual QA audit entry written into `desktop_qa_report.json`.
#[derive(Debug, Clone, Serialize)]
pub struct DesktopQaScreenReport {
    /// Zero-based index within the tour.
    pub stop_index: usize,
    /// Short identifier for the stop.
    pub name: String,
    /// Output PNG filename relative to the report directory.
    pub png_file: String,
    /// Active [`ArenaScreen`] variant name.
    pub screen: String,
    /// Active [`DesktopHubTab`] variant name.
    pub hub_tab: String,
    /// Total UI nodes queried (`Node` + `ComputedNode`).
    pub ui_node_count: usize,
    /// UI nodes whose own `display` is not `Display::None`, skipped because an
    /// ancestor in their `ChildOf` chain has `Display::None`.
    pub hidden_descendant_nodes_skipped: usize,
    /// Visible UI nodes (neither self nor any `ChildOf` ancestor has `Display::None`)
    /// whose computed width or height is `<= 0`.
    pub zero_size_count: usize,
    /// Visible non-empty UI nodes extending past the physical viewport bounds.
    pub out_of_viewport_count: usize,
    /// Physical viewport width in pixels.
    pub viewport_width: f32,
    /// Physical viewport height in pixels.
    pub viewport_height: f32,
    /// Wall-clock milliseconds spent settling this stop before capture.
    pub elapsed_ms: u64,
    /// Frames waited before triggering capture.
    pub settle_frames: u32,
    /// Whether the screenshot observer timed out before firing.
    pub timed_out: bool,
    /// Up to 8 sample zero-size node diagnostics.
    pub sample_zero_size_nodes: Vec<String>,
    /// Up to 8 sample out-of-viewport node diagnostics.
    pub sample_overflow_nodes: Vec<String>,
}

/// Top-level JSON summary written to `<dir>/desktop_qa_report.json`.
#[derive(Debug, Clone, Serialize)]
pub struct DesktopQaReport {
    /// Logical window resolution used for the tour (`[width, height]`).
    pub window_resolution: [u32; 2],
    /// Total stops scheduled in this tour.
    pub total_stops: usize,
    /// Sum of zero-size visible nodes across all stops.
    pub total_zero_size_nodes: usize,
    /// Sum of hidden-ancestor descendant UI nodes skipped across all stops.
    pub total_hidden_descendant_nodes_skipped: usize,
    /// Sum of out-of-viewport nodes across all stops.
    pub total_out_of_viewport_nodes: usize,
    /// Number of stops whose screenshot capture timed out.
    pub timed_out_stops: usize,
    /// Per-stop audit records.
    pub stops: Vec<DesktopQaScreenReport>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct QaStop {
    name: &'static str,
    png_file: &'static str,
}

const QA_STOPS: &[QaStop] = &[
    QaStop {
        name: "main_menu",
        png_file: "01_main_menu.png",
    },
    QaStop {
        name: "deckbuilder",
        png_file: "02_deckbuilder.png",
    },
    QaStop {
        name: "lobby_rule0",
        png_file: "03_lobby_rule0.png",
    },
    QaStop {
        name: "mulligan_coach",
        png_file: "04_mulligan_coach.png",
    },
    QaStop {
        name: "tabletop_live",
        png_file: "05_tabletop_live.png",
    },
    QaStop {
        name: "color_challenge",
        png_file: "06_color_challenge.png",
    },
    QaStop {
        name: "politics_draft",
        png_file: "07_politics_draft.png",
    },
    QaStop {
        name: "story_roguelike",
        png_file: "08_story_roguelike.png",
    },
    QaStop {
        name: "combat_stack_live",
        png_file: "09_combat_stack_live.png",
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QaPhase {
    Settle,
    WaitScreenshot,
    Done,
}

/// Decision returned after evaluating a captured screenshot for a QA stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureDisposition {
    /// Accept and save the frame, then advance to the next stop.
    Accept,
    /// Discard the blank frame and re-settle before retrying capture.
    Retry,
}

/// Returns `true` when a raw 8-bit RGB/RGBA/BGRA frame buffer is empty, near-black,
/// or trivially uniform across all pixels.
///
/// Channel checks inspect bytes `[0, 1, 2]` identically for both RGB(A) and BGR(A)
/// layouts (alpha is ignored because uninitialized swapchain frames often vary only
/// in alpha). Scanning exits early as soon as a pixel exceeds both the near-black
/// floor and the uniform channel-spread tolerance.
#[must_use]
pub fn is_blank_uniform_frame(pixels: &[u8], width: u32, height: u32) -> bool {
    let total_pixels = (width as usize).saturating_mul(height as usize);
    if total_pixels == 0 || pixels.is_empty() {
        return true;
    }

    let stride = if pixels.len() == total_pixels.saturating_mul(4) {
        4
    } else if pixels.len() == total_pixels.saturating_mul(3) {
        3
    } else {
        // Unrecognized layout (e.g. non-8-bit buffer): fail open instead of retrying blindly.
        return false;
    };

    let mut min_rgb = [pixels[0], pixels[1], pixels[2]];
    let mut max_rgb = min_rgb;
    let mut overall_max = min_rgb[0].max(min_rgb[1]).max(min_rgb[2]);

    for px in pixels.chunks_exact(stride).skip(1) {
        for i in 0..3 {
            let c = px[i];
            if c < min_rgb[i] {
                min_rgb[i] = c;
            }
            if c > max_rgb[i] {
                max_rgb[i] = c;
            }
            if c > overall_max {
                overall_max = c;
            }
        }
        let max_spread = max_rgb[0]
            .saturating_sub(min_rgb[0])
            .max(max_rgb[1].saturating_sub(min_rgb[1]))
            .max(max_rgb[2].saturating_sub(min_rgb[2]));
        if overall_max > BLANK_NEAR_BLACK_MAX_CHANNEL && max_spread > BLANK_UNIFORM_MAX_SPREAD {
            return false;
        }
    }

    true
}

/// Evaluates whether a captured frame should be retried due to being blank/uniform.
///
/// Only stop `0` (`main_menu`) retries on blank captures, and retries are strictly
/// capped by [`MAX_BLANK_FRAME_RETRIES`] so the QA runner can never loop indefinitely.
#[must_use]
pub fn decide_capture_disposition(
    stop_index: usize,
    blank_frame: bool,
    retries_used: u32,
) -> CaptureDisposition {
    if stop_index == 0 && blank_frame && retries_used < MAX_BLANK_FRAME_RETRIES {
        CaptureDisposition::Retry
    } else {
        CaptureDisposition::Accept
    }
}

fn screenshot_is_blank(image: &Image) -> bool {
    let width = image.width();
    let height = image.height();
    let Some(data) = image.data.as_deref() else {
        return true;
    };
    match image.texture_descriptor.format {
        TextureFormat::Rgba8UnormSrgb
        | TextureFormat::Rgba8Unorm
        | TextureFormat::Bgra8UnormSrgb
        | TextureFormat::Bgra8Unorm => is_blank_uniform_frame(data, width, height),
        _ => image
            .clone()
            .try_into_dynamic()
            .ok()
            .is_some_and(|dyn_img| {
                let rgb = dyn_img.to_rgb8();
                is_blank_uniform_frame(rgb.as_raw(), rgb.width(), rgb.height())
            }),
    }
}

#[derive(Resource)]
struct DesktopVisualQaRunner {
    output_dir: PathBuf,
    stop_index: usize,
    stop_initialized: bool,
    phase: QaPhase,
    settle_frames: u32,
    total_settle_frames: u32,
    wait_frames: u32,
    blank_retries: u32,
    stop_started_at: Instant,
    captured_flag: Arc<AtomicBool>,
    blank_detected_flag: Arc<AtomicBool>,
    reports: Vec<DesktopQaScreenReport>,
}

impl DesktopVisualQaRunner {
    fn new(output_dir: PathBuf) -> Self {
        Self {
            output_dir,
            stop_index: 0,
            stop_initialized: false,
            phase: QaPhase::Settle,
            settle_frames: 0,
            total_settle_frames: 0,
            wait_frames: 0,
            blank_retries: 0,
            stop_started_at: Instant::now(),
            captured_flag: Arc::new(AtomicBool::new(false)),
            blank_detected_flag: Arc::new(AtomicBool::new(false)),
            reports: Vec::with_capacity(QA_STOPS.len()),
        }
    }
}

/// Bevy plugin driving the automated GPU screenshot QA tour and exiting on completion.
pub struct DesktopVisualQaPlugin {
    /// Directory where PNG captures and `desktop_qa_report.json` are written.
    pub output_dir: PathBuf,
}

impl DesktopVisualQaPlugin {
    /// Creates a new screenshot tour plugin targeting `output_dir`.
    #[must_use]
    pub fn new(output_dir: PathBuf) -> Self {
        Self { output_dir }
    }
}

impl Plugin for DesktopVisualQaPlugin {
    fn build(&self, app: &mut App) {
        let _ = fs::create_dir_all(&self.output_dir);
        app.insert_resource(DesktopVisualQaRunner::new(self.output_dir.clone()))
            .add_systems(PostUpdate, desktop_visual_qa_step);
    }
}

fn apply_stop_transition(
    stop_index: usize,
    session: &mut ArenaGuiSessionResource,
    hub: &mut DesktopModeHubResource,
    g76: &mut G76UxResource,
) {
    match stop_index {
        0 => {
            // Main Menu
            hub.active_tab = DesktopHubTab::None;
            session.rule0_panel_open = false;
            session.gui.screen = ArenaScreen::MainMenu;
            session.ui_revision = session.ui_revision.saturating_add(1);
        }
        1 => {
            // Arena Deckbuilder + format legality + mana curve
            hub.active_tab = DesktopHubTab::None;
            session.process_input(ArenaUiInput::OpenDeckbuilder);
        }
        2 => {
            // 4p Commander Lobby + Rule-0 admin panel
            hub.active_tab = DesktopHubTab::None;
            session.process_input(ArenaUiInput::CloseDeckbuilder);
            let _ = session.host_pod("127.0.0.1:0", 4, 3, "Stelle", "astral-express");
            if session.gui.screen != ArenaScreen::MultiplayerLobby {
                session.gui.screen = ArenaScreen::MultiplayerLobby;
            }
            session.rule0_panel_open = true;
            session.ui_revision = session.ui_revision.saturating_add(1);
        }
        3 => {
            // Opening Hand Mulligan + MulliganKeepCoach
            hub.active_tab = DesktopHubTab::None;
            session.rule0_panel_open = false;
            session.disconnect_network();
            let _ = session.start_solo_match("astral-express");
            session.ui_revision = session.ui_revision.saturating_add(1);
        }
        4 => {
            // Live 4p Commander Tabletop + real played lands/spells + 3D Bezier arcs!
            hub.active_tab = DesktopHubTab::None;
            hub.tabletop_drawer_open = false;
            hub.tabletop_inspector_open = false;
            hub.tabletop_log_open = false;
            session.process_input(ArenaUiInput::ClickKeepHand);
            // Advance a couple of turns so real permanents, tapped lands, and bot boards appear on 3D table.
            for _ in 0..40 {
                let _ = session.step_solo_bots();
                let next_action = if let Some(table) = session.gui.table.as_ref() {
                    let total_bf: usize = table.local_player.battlefield.len()
                        + table
                            .opponents
                            .iter()
                            .map(|o| o.battlefield.len())
                            .sum::<usize>();
                    if total_bf >= 5 {
                        break;
                    }
                    if table.local_player.land_drops_remaining > 0
                        && let Some(land_id) = table
                            .local_player
                            .hand
                            .iter()
                            .find(|c| c.type_line.contains("Land"))
                            .map(|c| c.object_id)
                    {
                        ArenaUiInput::PlayLandFromHand { card_id: land_id }
                    } else if let Some(spell_id) = table
                        .local_player
                        .hand
                        .iter()
                        .find(|c| !c.type_line.contains("Land") && c.is_glow_playable())
                        .map(|c| c.object_id)
                    {
                        ArenaUiInput::PlayHandSpell {
                            card_id: spell_id,
                            required_targets: 0,
                            valid_target_ids: Vec::new(),
                        }
                    } else {
                        ArenaUiInput::PressSpace
                    }
                } else {
                    break;
                };
                session.process_input(next_action);
            }
            if let Some(table) = session.gui.table.as_ref() {
                hub.update_hand_fan_and_auto_tap(table);
            }
            session.gui.toasts.clear();
            if !g76.arrows_enabled {
                g76.toggle_targeting_arrows();
            }
            session.ui_revision = session.ui_revision.saturating_add(1);
        }
        5 => {
            // G76 Color Challenge (5 HSR Mentors, 0 ms skip)
            hub.active_tab = DesktopHubTab::ColorChallenge;
            session.ui_revision = session.ui_revision.saturating_add(1);
        }
        6 => {
            // Booster Draft / Sealed Pool overlay
            hub.active_tab = DesktopHubTab::DraftSealed;
            session.ui_revision = session.ui_revision.saturating_add(1);
        }
        7 => {
            // 6-Chapter HSR Story Campaign overlay
            hub.active_tab = DesktopHubTab::StoryCampaign;
            session.ui_revision = session.ui_revision.saturating_add(1);
        }
        8 => {
            // Live mid-combat + 4-spell-stack showcase with real MTG Arena arrows
            hub.active_tab = DesktopHubTab::None;
            hub.tabletop_drawer_open = false;
            hub.tabletop_inspector_open = false;
            hub.tabletop_log_open = false;
            let _ = session.start_combat_stack_showcase(42);
            g76.arrow_mode = crate::g76_ux::TargetingArrowMode::LiveTabletop;
            g76.arrows_enabled = true;
            if let Some(snap) = session.last_snapshot.as_ref() {
                g76.sync_live_targeting_overlay(
                    snap,
                    &session.gui.target_mode,
                    session.gui.inspector.hovered_card_id,
                );
            }
            session.ui_revision = session.ui_revision.saturating_add(1);
        }
        _ => {}
    }
}

/// Walks `ChildOf` links upward from `entity` and returns `true` if `entity`
/// itself or any ancestor has `Node::display == Display::None`.
///
/// Results are memoized in `cache` so auditing deep/wide UI trees stays O(N).
/// Intermediate entities without a [`Node`] component are traversed transparently.
///
/// This check deliberately ignores `Visibility::Hidden`: in Bevy UI,
/// `Visibility::Hidden` still participates in Taffy layout, so skipping those
/// subtrees could mask genuine zero-size or out-of-viewport layout bugs. Only
/// `Display::None` removes a subtree from layout and produces expected
/// `(0.0, 0.0)` `ComputedNode` sizes on descendants.
fn has_display_none_ancestor(
    entity: Entity,
    hierarchy_query: &Query<(Option<&ChildOf>, Option<&Node>)>,
    cache: &mut HashMap<Entity, bool>,
) -> bool {
    if let Some(&cached) = cache.get(&entity) {
        return cached;
    }

    let mut chain = Vec::new();
    let mut current = Some(entity);
    let mut hidden = false;

    while let Some(e) = current {
        if let Some(&cached) = cache.get(&e) {
            hidden = cached;
            break;
        }
        if chain.len() >= MAX_ANCESTOR_DEPTH || chain.contains(&e) {
            break;
        }
        chain.push(e);

        match hierarchy_query.get(e) {
            Ok((child_of, maybe_node)) => {
                if maybe_node.is_some_and(|n| n.display == Display::None) {
                    hidden = true;
                    break;
                }
                current = child_of.map(ChildOf::parent);
            }
            Err(_) => break,
        }
    }

    for e in chain {
        cache.insert(e, hidden);
    }

    hidden
}

/// Validates that a QA capture filename is a simple, traversal-safe ASCII `.png` basename.
#[must_use]
pub fn validate_qa_output_filename(name: &str) -> bool {
    if name.is_empty() || name.contains("..") || !name.ends_with(".png") {
        return false;
    }
    name.bytes()
        .all(|b| b.is_ascii() && (0x21..=0x7e).contains(&b) && b != b'/' && b != b'\\')
}

/// Sanitizes a QA viewport dimension pair, falling back to `VISUAL_QA_WIDTH x VISUAL_QA_HEIGHT`
/// when either value is non-finite or non-positive.
#[must_use]
pub fn sanitize_qa_viewport(width: f32, height: f32) -> (f32, f32) {
    let w = if width.is_finite() && width > 0.0 {
        width
    } else {
        VISUAL_QA_WIDTH as f32
    };
    let h = if height.is_finite() && height > 0.0 {
        height
    } else {
        VISUAL_QA_HEIGHT as f32
    };
    (w, h)
}

/// Audits all queried UI nodes against viewport bounds and zero-size regressions.
///
/// Any node with `Display::None` on itself is skipped without incrementing
/// [`UiNodeAuditResult::hidden_descendant_nodes_skipped`]. Any node whose own
/// `display` is not `Display::None` but that has a `Display::None` ancestor via
/// [`ChildOf`] is excluded from both zero-size and out-of-viewport counts and
/// increments [`UiNodeAuditResult::hidden_descendant_nodes_skipped`].
///
/// Non-finite sizes are counted under `zero_size_count` and non-finite transforms
/// are counted under `out_of_viewport_count` so invalid layout values never pass silently.
#[must_use]
pub fn audit_ui_nodes(
    node_query: &Query<(Entity, &Node, &ComputedNode, &UiGlobalTransform)>,
    hierarchy_query: &Query<(Option<&ChildOf>, Option<&Node>)>,
    viewport_width: f32,
    viewport_height: f32,
) -> UiNodeAuditResult {
    let (viewport_width, viewport_height) = sanitize_qa_viewport(viewport_width, viewport_height);
    let mut result = UiNodeAuditResult::default();
    let mut hidden_cache: HashMap<Entity, bool> = HashMap::new();

    for (idx, (entity, node, computed, global_tf)) in node_query.iter().enumerate() {
        result.ui_node_count += 1;
        if node.display == Display::None {
            hidden_cache.insert(entity, true);
            continue;
        }
        if has_display_none_ancestor(entity, hierarchy_query, &mut hidden_cache) {
            result.hidden_descendant_nodes_skipped += 1;
            continue;
        }
        let size = computed.size();
        if !size.x.is_finite() || !size.y.is_finite() || size.x <= 0.0 || size.y <= 0.0 {
            result.zero_size_count += 1;
            if result.sample_zero_size_nodes.len() < 8 {
                result.sample_zero_size_nodes.push(format!(
                    "node#{idx} ({entity}) size=({:.1},{:.1})",
                    size.x, size.y
                ));
            }
            continue;
        }

        let center = global_tf.translation;
        let half = size * 0.5;
        let left = center.x - half.x;
        let right = center.x + half.x;
        let top = center.y - half.y;
        let bottom = center.y + half.y;

        if !left.is_finite()
            || !top.is_finite()
            || !right.is_finite()
            || !bottom.is_finite()
            || left < -VIEWPORT_OVERFLOW_TOLERANCE_PX
            || top < -VIEWPORT_OVERFLOW_TOLERANCE_PX
            || right > viewport_width + VIEWPORT_OVERFLOW_TOLERANCE_PX
            || bottom > viewport_height + VIEWPORT_OVERFLOW_TOLERANCE_PX
        {
            result.out_of_viewport_count += 1;
            if result.sample_overflow_nodes.len() < 8 {
                result.sample_overflow_nodes.push(format!(
                    "node#{idx} ({entity}) rect=({:.1},{:.1})..({:.1},{:.1}) vp=({:.0},{:.0})",
                    left, top, right, bottom, viewport_width, viewport_height
                ));
            }
        }
    }

    result
}

fn write_report(output_dir: &Path, reports: &[DesktopQaScreenReport]) {
    let report = DesktopQaReport {
        window_resolution: [VISUAL_QA_WIDTH, VISUAL_QA_HEIGHT],
        total_stops: reports.len(),
        total_zero_size_nodes: reports
            .iter()
            .map(|r| r.zero_size_count)
            .fold(0usize, usize::saturating_add),
        total_hidden_descendant_nodes_skipped: reports
            .iter()
            .map(|r| r.hidden_descendant_nodes_skipped)
            .fold(0usize, usize::saturating_add),
        total_out_of_viewport_nodes: reports
            .iter()
            .map(|r| r.out_of_viewport_count)
            .fold(0usize, usize::saturating_add),
        timed_out_stops: reports.iter().filter(|r| r.timed_out).count(),
        stops: reports.to_vec(),
    };
    let path = output_dir.join("desktop_qa_report.json");
    if let Ok(json) = serde_json::to_string_pretty(&report) {
        let _ = fs::write(&path, json);
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "Bevy ECS system parameters are injected directly by the schedule"
)]
fn desktop_visual_qa_step(
    mut commands: Commands,
    mut runner: ResMut<DesktopVisualQaRunner>,
    mut session: ResMut<ArenaGuiSessionResource>,
    mut hub: ResMut<DesktopModeHubResource>,
    mut g76: ResMut<G76UxResource>,
    window_query: Query<&Window, With<PrimaryWindow>>,
    node_query: Query<(Entity, &Node, &ComputedNode, &UiGlobalTransform)>,
    hierarchy_query: Query<(Option<&ChildOf>, Option<&Node>)>,
    mut app_exit: MessageWriter<AppExit>,
) {
    if runner.phase == QaPhase::Done {
        return;
    }

    let Some(stop) = QA_STOPS.get(runner.stop_index).copied() else {
        write_report(&runner.output_dir, &runner.reports);
        session.disconnect_network();
        runner.phase = QaPhase::Done;
        app_exit.write(AppExit::Success);
        return;
    };

    if !runner.stop_initialized {
        apply_stop_transition(runner.stop_index, &mut session, &mut hub, &mut g76);
        runner.stop_initialized = true;
        runner.settle_frames = 0;
        runner.total_settle_frames = 0;
        runner.wait_frames = 0;
        runner.blank_retries = 0;
        runner.stop_started_at = Instant::now();
        runner.captured_flag.store(false, Ordering::Release);
        runner.blank_detected_flag.store(false, Ordering::Release);
        return;
    }

    match runner.phase {
        QaPhase::Settle => {
            runner.settle_frames = runner.settle_frames.saturating_add(1);
            let target_settle = match runner.stop_index {
                0 if runner.blank_retries > 0 => FIRST_STOP_RETRY_SETTLE_FRAMES,
                0 => FIRST_STOP_SETTLE_FRAMES,
                4 | 8 => TABLETOP_SETTLE_FRAMES,
                _ => SETTLE_FRAMES_PER_STOP,
            };
            if runner.settle_frames < target_settle {
                return;
            }
            runner.total_settle_frames = runner
                .total_settle_frames
                .saturating_add(runner.settle_frames);

            let (vp_w, vp_h) = window_query
                .iter()
                .next()
                .map_or((VISUAL_QA_WIDTH as f32, VISUAL_QA_HEIGHT as f32), |w| {
                    (w.physical_width() as f32, w.physical_height() as f32)
                });
            let audit = audit_ui_nodes(&node_query, &hierarchy_query, vp_w, vp_h);
            let elapsed_ms =
                u64::try_from(runner.stop_started_at.elapsed().as_millis()).unwrap_or(u64::MAX);

            let png_path = runner
                .output_dir
                .join(if validate_qa_output_filename(stop.png_file) {
                    stop.png_file
                } else {
                    "invalid_stop.png"
                });
            if let Some(parent) = png_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let stop_index = runner.stop_index;
            let retries_used = runner.blank_retries;
            let mut saver = save_to_disk(png_path);
            // Allocate fresh per-capture flags so a late observer from a timed-out
            // capture can never mark a subsequent stop or retry as captured.
            let flag = Arc::new(AtomicBool::new(false));
            let blank_flag = Arc::new(AtomicBool::new(false));
            runner.captured_flag = Arc::clone(&flag);
            runner.blank_detected_flag = Arc::clone(&blank_flag);
            commands.spawn(Screenshot::primary_window()).observe(
                move |event: On<ScreenshotCaptured>| {
                    let can_retry = decide_capture_disposition(stop_index, true, retries_used)
                        == CaptureDisposition::Retry;
                    if can_retry && screenshot_is_blank(&event.image) {
                        blank_flag.store(true, Ordering::Release);
                    } else {
                        saver(event);
                    }
                    flag.store(true, Ordering::Release);
                },
            );

            let settle_frames = runner.total_settle_frames;
            runner.reports.push(DesktopQaScreenReport {
                stop_index,
                name: stop.name.to_owned(),
                png_file: stop.png_file.to_owned(),
                screen: format!("{:?}", session.gui.screen),
                hub_tab: format!("{:?}", hub.active_tab),
                ui_node_count: audit.ui_node_count,
                hidden_descendant_nodes_skipped: audit.hidden_descendant_nodes_skipped,
                zero_size_count: audit.zero_size_count,
                out_of_viewport_count: audit.out_of_viewport_count,
                viewport_width: vp_w,
                viewport_height: vp_h,
                elapsed_ms,
                settle_frames,
                timed_out: false,
                sample_zero_size_nodes: audit.sample_zero_size_nodes,
                sample_overflow_nodes: audit.sample_overflow_nodes,
            });

            runner.phase = QaPhase::WaitScreenshot;
            runner.wait_frames = 0;
        }
        QaPhase::WaitScreenshot => {
            runner.wait_frames = runner.wait_frames.saturating_add(1);
            let captured = runner.captured_flag.load(Ordering::Acquire);
            if !captured && runner.wait_frames < SCREENSHOT_TIMEOUT_FRAMES {
                return;
            }
            let is_blank = captured && runner.blank_detected_flag.load(Ordering::Acquire);
            if decide_capture_disposition(runner.stop_index, is_blank, runner.blank_retries)
                == CaptureDisposition::Retry
            {
                runner.blank_retries = runner.blank_retries.saturating_add(1);
                runner.captured_flag.store(false, Ordering::Release);
                runner.blank_detected_flag.store(false, Ordering::Release);
                runner.reports.pop();
                runner.settle_frames = 0;
                runner.wait_frames = 0;
                runner.phase = QaPhase::Settle;
                return;
            }
            if !captured && let Some(last) = runner.reports.last_mut() {
                last.timed_out = true;
            }

            runner.stop_index += 1;
            runner.stop_initialized = false;
            runner.blank_retries = 0;
            runner.phase = QaPhase::Settle;

            if runner.stop_index >= QA_STOPS.len() {
                write_report(&runner.output_dir, &runner.reports);
                session.disconnect_network();
                runner.phase = QaPhase::Done;
                app_exit.write(AppExit::Success);
            }
        }
        QaPhase::Done => {}
    }
}
