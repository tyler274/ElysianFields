#![forbid(unsafe_code)]
//! Minimal headless Bevy UI, text, and accessibility probe.
//!
//! Exercises Bevy's `MinimalPlugins`, ECS state transitions, UI layout nodes,
//! text components, and AccessKit accessibility metadata on both native host
//! and `wasm32-unknown-unknown` targets without 3D, audio, or OS window bloat.

pub mod bevy_probe_tick_and_delta_bounds;

pub use bevy_probe_tick_and_delta_bounds::{
    BEVY_PROBE_BOUNDS_KANI_HARNESS_COUNT, BevyProbeBoundsError, DEFAULT_FRAME_DELTA_US,
    DEFAULT_PROBE_TICK_CAP, MAX_CUMULATIVE_RUNTIME_US, MAX_FRAME_DELTA_US, MAX_PROBE_TICKS,
    MIN_FRAME_DELTA_US, ProbeTickClockState, checked_accumulate_runtime_us_pure,
    clamp_frame_delta_us_pure, clamp_probe_tick_cap_pure, validate_frame_delta_us_pure,
    validate_probe_tick_count_pure,
};

use bevy::MinimalPlugins;
use bevy::a11y::AccessibilityNode;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use elysian_smoke::{BuildTarget, WEB_SUBPATH, strip_web_subpath};

/// Lifecycle phase of the headless Bevy UI probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, States)]
pub enum ProbeState {
    #[default]
    Booting,
    Streaming,
    Settled,
}

/// Maximum retained byte length for [`TranscriptModel::latest_line`] (`1 MiB`).
pub const MAX_TRANSCRIPT_BYTES: usize = 1024 * 1024;

/// Typed transcript streaming resource independent of ECS view entity IDs.
#[derive(Debug, Resource)]
pub struct TranscriptModel {
    mount_route: &'static str,
    target: BuildTarget,
    chunks_received: u32,
    latest_line: String,
}

impl TranscriptModel {
    /// Creates a new transcript model anchored under the `/elysianfields` mount.
    #[must_use]
    pub fn new(target: BuildTarget) -> Self {
        Self {
            mount_route: WEB_SUBPATH,
            target,
            chunks_received: 0,
            latest_line: String::new(),
        }
    }

    /// Appends a deterministic streamed chunk and advances the chunk counter.
    ///
    /// Retention is bounded to [`MAX_TRANSCRIPT_BYTES`] along UTF-8 character
    /// boundaries so unbounded streaming cannot exhaust memory.
    pub fn push_chunk(&mut self, chunk: &str) {
        self.chunks_received = self.chunks_received.saturating_add(1);
        let remaining = MAX_TRANSCRIPT_BYTES.saturating_sub(self.latest_line.len());
        if remaining == 0 || chunk.is_empty() {
            return;
        }
        let end = floor_char_boundary(chunk, remaining);
        if end > 0 {
            self.latest_line.push_str(&chunk[..end]);
        }
    }

    /// Returns the validated mount route for this session.
    #[must_use]
    pub const fn mount_route(&self) -> &'static str {
        self.mount_route
    }

    /// Returns the target classification for this probe session.
    #[must_use]
    pub const fn target(&self) -> BuildTarget {
        self.target
    }

    /// Returns the number of streamed chunks processed so far.
    #[must_use]
    pub const fn chunks_received(&self) -> u32 {
        self.chunks_received
    }

    /// Returns the accumulated transcript line.
    #[must_use]
    pub fn latest_line(&self) -> &str {
        &self.latest_line
    }
}

/// Marker component for the primary accessible transcript view node.
#[derive(Debug, Component)]
pub struct TranscriptViewNode;

/// Plugin registering headless UI, text, accessibility, and state systems.
pub struct ProbePlugin {
    pub target: BuildTarget,
}

impl Plugin for ProbePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(TranscriptModel::new(self.target))
            .init_state::<ProbeState>()
            .add_systems(Startup, spawn_transcript_surface)
            .add_systems(Update, sync_transcript_view);
    }
}

fn spawn_transcript_surface(mut commands: Commands, model: Res<TranscriptModel>) {
    let mut a11y = accesskit::Node::new(accesskit::Role::Document);
    a11y.set_label(format!(
        "Elysian Fields transcript ({})",
        model.mount_route()
    ));

    commands.spawn((
        TranscriptViewNode,
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        Text::new(model.latest_line().to_owned()),
        AccessibilityNode(a11y),
    ));
}

fn sync_transcript_view(
    model: Res<TranscriptModel>,
    mut query: Query<(&mut Text, &mut AccessibilityNode), With<TranscriptViewNode>>,
) {
    if !model.is_changed() {
        return;
    }

    for (mut text, mut a11y) in &mut query {
        text.0.clear();
        text.0.push_str(model.latest_line());
        a11y.0.set_value(model.latest_line().to_owned());
    }
}

/// Builds a headless Bevy application configured with [`MinimalPlugins`] and [`ProbePlugin`].
pub fn build_headless_probe_app(target: BuildTarget) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, ProbePlugin { target }));
    app
}

/// Validates a probe route against the `/elysianfields` web subpath contract.
///
/// In addition to [`strip_web_subpath`], rejects ASCII control, invisible/bidi
/// format characters, whitespace, backslashes, and percent-encoded
/// dot/separator/NUL/double-encoding traversal tokens.
#[must_use]
pub fn is_valid_probe_route(route: &str) -> bool {
    if route.chars().any(|c| {
        c.is_control()
            || c.is_whitespace()
            || c == '\\'
            || matches!(
                c,
                '\u{00AD}'
                    | '\u{061C}'
                    | '\u{180E}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2060}'..='\u{2069}'
                    | '\u{FEFF}'
            )
    }) {
        return false;
    }
    let Ok(suffix) = strip_web_subpath(route) else {
        return false;
    };
    let lower = suffix.to_ascii_lowercase();
    if lower.contains("%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
        || lower.contains("%00")
        || lower.contains("%25")
        || suffix.contains("..") && suffix.split(['/', '?', '#']).any(|segment| segment == "..")
    {
        return false;
    }
    true
}

fn floor_char_boundary(s: &str, max_bytes: usize) -> usize {
    if max_bytes >= s.len() {
        return s.len();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headless_probe_boots_and_syncs_text_and_a11y() {
        let mut app = build_headless_probe_app(BuildTarget::BrowserWasm);
        app.update();

        assert_eq!(
            *app.world().resource::<State<ProbeState>>().get(),
            ProbeState::Booting
        );
        assert!(is_valid_probe_route("/elysianfields/probe"));
        assert!(!is_valid_probe_route("/root-only/probe"));

        {
            let mut model = app.world_mut().resource_mut::<TranscriptModel>();
            assert_eq!(model.target(), BuildTarget::BrowserWasm);
            model.push_chunk("Clinical summary: ");
            model.push_chunk("citation [1] verified.");
        }
        app.world_mut()
            .resource_mut::<NextState<ProbeState>>()
            .set(ProbeState::Streaming);
        app.update();

        assert_eq!(
            *app.world().resource::<State<ProbeState>>().get(),
            ProbeState::Streaming
        );

        let mut query = app
            .world_mut()
            .query_filtered::<(&Text, &AccessibilityNode), With<TranscriptViewNode>>();
        let (text, a11y) = query.single(app.world()).expect("transcript node spawned");
        assert_eq!(text.0, "Clinical summary: citation [1] verified.");
        assert_eq!(
            a11y.0.value(),
            Some("Clinical summary: citation [1] verified.")
        );
        assert_eq!(a11y.0.role(), accesskit::Role::Document);
        assert_eq!(
            app.world().resource::<TranscriptModel>().chunks_received(),
            2
        );
    }

    #[test]
    fn headless_probe_transitions_to_settled_without_dropping_transcript() {
        let mut app = build_headless_probe_app(BuildTarget::NativeLinux);
        app.update();

        app.world_mut()
            .resource_mut::<TranscriptModel>()
            .push_chunk("Final assessment ready.");
        app.world_mut()
            .resource_mut::<NextState<ProbeState>>()
            .set(ProbeState::Settled);
        app.update();

        assert_eq!(
            *app.world().resource::<State<ProbeState>>().get(),
            ProbeState::Settled
        );
        assert_eq!(
            app.world().resource::<TranscriptModel>().latest_line(),
            "Final assessment ready."
        );
    }
}

// Warm-cache verification pass 1.
