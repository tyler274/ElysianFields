//! Arena-grade stack/priority visualizer entries, active-player and hold-priority markers,
//! and contextual hand-holding action hints for new MTG players.

use std::collections::BTreeSet;

use ef_arena_table_ux::{
    FullControlMode, PhaseStripModel, StackOverlayLayout, StackVisualEntry, build_phase_strip,
    build_stack_overlay,
};
use ef_interactive_duel::{InteractiveSession, LegalAction, PlayMode};
use ef_mtg_rules::{ObjectId, PlayerId, StepOrPhase};
use serde::{Deserialize, Serialize};

use crate::error::TabletopHudError;
use crate::hash_digest;

/// Controls how verbose contextual action hints should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HintGuidanceMode {
    /// Emit hand-holding plain-language hints for every legal action plus stack/priority advice.
    #[default]
    NewPlayerHandHeld,
    /// Emit only urgent alerts (stack responses, combo loops, and held priority reminders).
    ExperiencedMinimal,
}

/// Active-player, priority-holder, and hold-priority marker for one seated player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriorityMarker {
    /// Seated player identifier.
    pub player_id: PlayerId,
    /// Whether this seat is the active turn player.
    pub is_active_player: bool,
    /// Whether this seat currently holds priority to act.
    pub has_priority: bool,
    /// Whether this seat explicitly enabled hold-priority.
    pub hold_priority: bool,
    /// Active full-control hotkey mode reflected on the seat badge.
    pub full_control: FullControlMode,
    /// Concise badge text displayed on the player frame.
    pub badge_text: String,
}

/// Flattened LIFO entry ready for stack HUD rendering (`rank == 1` resolves next).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackVisualizerEntry {
    /// 1-based LIFO resolution rank (`1` = top of stack / resolves first).
    pub rank: usize,
    /// Representative stack entry ID.
    pub stack_id: u64,
    /// Human-readable spell or ability label.
    pub label: String,
    /// Player controlling this stack entry.
    pub controller: PlayerId,
    /// Number of consecutive identical entries compressed into this slot.
    pub compressed_count: usize,
    /// Cumulative preview summary (for example `"x4 -> 4 dmg"`).
    pub cumulative_summary: String,
    /// Target signature string shown in inspector tooltips.
    pub target_signature: String,
    /// `true` iff this entry is on top of the stack and resolves next.
    pub resolves_next: bool,
}

/// Actionable contextual hint surfaced to help new players understand their options.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextualHint {
    /// Linked action ID (or synthetic HUD hint ID such as `"hud.stack.respond"`).
    pub action_id: String,
    /// Short headline shown in the hint pill.
    pub headline: String,
    /// Plain-language explanation describing what to do and why.
    pub explanation: String,
    /// Comprehensive Rules reference supporting the hint.
    pub cr_rule_ref: String,
    /// 1-based display priority (`1` = shown first).
    pub priority_rank: u8,
    /// Whether this hint is phrased as beginner-friendly hand-holding guidance.
    pub beginner_friendly: bool,
}

/// Configuration passed to [`build_stack_and_priority_hud`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriorityHudRequest {
    /// Currently active step/phase on the 12-step strip.
    pub active_step: StepOrPhase,
    /// Active turn player.
    pub active_player: PlayerId,
    /// Player currently holding priority.
    pub priority_player: PlayerId,
    /// Seated player identifiers in turn order.
    pub seat_ids: Vec<PlayerId>,
    /// Active full-control mode.
    pub full_control: FullControlMode,
    /// Seats with hold-priority enabled.
    pub hold_priority_players: BTreeSet<PlayerId>,
    /// Enabled phase-strip stop pips.
    pub enabled_stops: Vec<(PlayerId, StepOrPhase)>,
    /// Object IDs highlighted by the auto-tapper preview.
    pub auto_tap_preview_ids: Vec<ObjectId>,
    /// Hint verbosity profile.
    pub hint_mode: HintGuidanceMode,
}

/// Combined Arena-grade phase strip, priority markers, LIFO stack visualizer, and hints.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StackAndPriorityHud {
    /// Horizontal 12-step phase strip built via `ef-arena-table-ux`.
    pub phase_strip: PhaseStripModel,
    /// Ordered per-seat priority and active-player markers.
    pub priority_markers: Vec<PriorityMarker>,
    /// Compressed LIFO stack overlay built via `ef-arena-table-ux`.
    pub stack_overlay: StackOverlayLayout,
    /// Flattened stack visualizer entries in exact LIFO resolution order.
    pub visualizer_entries: Vec<StackVisualizerEntry>,
    /// Number of combo loop shortcut banners emitted on the stack.
    pub loop_banner_count: usize,
    /// Prioritized contextual action hints.
    pub contextual_hints: Vec<ContextualHint>,
    /// Deterministic FNV-1a 64-bit digest.
    pub digest: u64,
}

/// Builds a complete [`StackAndPriorityHud`] from current turn/priority state, LIFO stack
/// entries (`index 0` = top of stack), and legal actions.
pub fn build_stack_and_priority_hud(
    request: &PriorityHudRequest,
    entries_top_down: &[StackVisualEntry],
    legal_actions: &[LegalAction],
) -> Result<StackAndPriorityHud, TabletopHudError> {
    if request.seat_ids.is_empty() {
        return Err(TabletopHudError::EmptySeatList);
    }
    if !request.seat_ids.contains(&request.priority_player) {
        return Err(TabletopHudError::UnknownPriorityPlayer {
            player_id: u64::from(request.priority_player.0),
        });
    }

    let phase_strip = build_phase_strip(
        request.active_step,
        request.active_player,
        &request.enabled_stops,
        request.full_control,
        request.auto_tap_preview_ids.clone(),
        Vec::new(),
    );

    let priority_markers: Vec<PriorityMarker> = request
        .seat_ids
        .iter()
        .map(|&player_id| {
            let is_active_player = player_id == request.active_player;
            let has_priority = player_id == request.priority_player;
            let hold_priority = request.hold_priority_players.contains(&player_id)
                || (has_priority && request.full_control != FullControlMode::Off);
            let mut badge_parts = Vec::new();
            if is_active_player {
                badge_parts.push("ACTIVE");
            }
            if has_priority {
                badge_parts.push("PRIORITY");
            }
            if hold_priority {
                badge_parts.push("HOLD");
            }
            let badge_text = if badge_parts.is_empty() {
                "WAITING".to_owned()
            } else {
                badge_parts.join(" | ")
            };
            PriorityMarker {
                player_id,
                is_active_player,
                has_priority,
                hold_priority,
                full_control: if has_priority {
                    request.full_control
                } else {
                    FullControlMode::Off
                },
                badge_text,
            }
        })
        .collect();

    let stack_overlay = build_stack_overlay(entries_top_down);
    let visualizer_entries: Vec<StackVisualizerEntry> = stack_overlay
        .clusters
        .iter()
        .map(|cluster| StackVisualizerEntry {
            rank: cluster.resolves_rank,
            stack_id: cluster.representative_entry.stack_id,
            label: cluster.representative_entry.label.clone(),
            controller: cluster.representative_entry.controller,
            compressed_count: cluster.count,
            cumulative_summary: cluster.cumulative_summary.clone(),
            target_signature: cluster.representative_entry.target_signature.clone(),
            resolves_next: cluster.resolves_rank == 1,
        })
        .collect();
    let loop_banner_count = stack_overlay.loop_banners.len();

    let contextual_hints = build_contextual_hints(
        request,
        &visualizer_entries,
        loop_banner_count,
        legal_actions,
    );

    let mut digest_parts = vec![
        format!("step={}", format_step_key(request.active_step)),
        format!("active={}", request.active_player.0),
        format!("prio={}", request.priority_player.0),
        format!("raw_stack={}", stack_overlay.total_raw_entries),
        format!("clusters={}", visualizer_entries.len()),
        format!("loops={loop_banner_count}"),
        format!("hints={}", contextual_hints.len()),
    ];
    for entry in &visualizer_entries {
        digest_parts.push(format!(
            "ST:{}:{}:x{}",
            entry.rank, entry.stack_id, entry.compressed_count
        ));
    }
    for marker in &priority_markers {
        digest_parts.push(format!("PM:{}:{}", marker.player_id.0, marker.badge_text));
    }

    Ok(StackAndPriorityHud {
        phase_strip,
        priority_markers,
        stack_overlay,
        visualizer_entries,
        loop_banner_count,
        contextual_hints,
        digest: hash_digest(&digest_parts),
    })
}

/// Bridges `ef-interactive-duel` directly by reading legal actions from a live
/// [`InteractiveSession`] and producing a [`StackAndPriorityHud`].
pub fn build_hud_from_interactive_session(
    mode: PlayMode,
    seed: u64,
    active_step: StepOrPhase,
    entries_top_down: &[StackVisualEntry],
) -> Result<StackAndPriorityHud, TabletopHudError> {
    let session = InteractiveSession::new(mode, seed)
        .map_err(|err| TabletopHudError::Interactive(err.to_string()))?;
    let legal_actions = session.legal_actions();

    let local_player = PlayerId(1);
    let opponent = PlayerId(2);
    let request = PriorityHudRequest {
        active_step,
        active_player: local_player,
        priority_player: local_player,
        seat_ids: vec![local_player, opponent],
        full_control: FullControlMode::Off,
        hold_priority_players: BTreeSet::new(),
        enabled_stops: vec![(local_player, active_step)],
        auto_tap_preview_ids: Vec::new(),
        hint_mode: if session.tutorial_guidance_enabled() {
            HintGuidanceMode::NewPlayerHandHeld
        } else {
            HintGuidanceMode::ExperiencedMinimal
        },
    };

    build_stack_and_priority_hud(&request, entries_top_down, &legal_actions)
}

fn build_contextual_hints(
    request: &PriorityHudRequest,
    visualizer_entries: &[StackVisualizerEntry],
    loop_banner_count: usize,
    legal_actions: &[LegalAction],
) -> Vec<ContextualHint> {
    let mut hints = Vec::new();

    if loop_banner_count > 0 {
        hints.push(ContextualHint {
            action_id: "hud.stack.loop_shortcut".to_owned(),
            headline: "Combo loop detected on the stack".to_owned(),
            explanation: "Multiple identical triggers are stacked consecutively. You may shortcut iterations or stop at the next distinct spell.".to_owned(),
            cr_rule_ref: "CR 727.2".to_owned(),
            priority_rank: 0,
            beginner_friendly: true,
        });
    }

    if let Some(top) = visualizer_entries.first() {
        let held = request
            .hold_priority_players
            .contains(&request.priority_player)
            || request.full_control != FullControlMode::Off;
        let explanation = if held {
            format!(
                "You are holding priority above `{}` ({}). Cast a response or release hold to let it resolve first.",
                top.label, top.cumulative_summary
            )
        } else {
            format!(
                "`{}` ({}) sits on top of the stack and resolves first (Last-In, First-Out). Pass priority to let it resolve or respond now.",
                top.label, top.cumulative_summary
            )
        };
        hints.push(ContextualHint {
            action_id: "hud.stack.respond".to_owned(),
            headline: format!("Top of stack resolves first: {}", top.label),
            explanation,
            cr_rule_ref: "CR 405.5".to_owned(),
            priority_rank: 0,
            beginner_friendly: true,
        });
    }

    if request.hint_mode == HintGuidanceMode::NewPlayerHandHeld {
        for action in legal_actions {
            let (headline, explanation, cr_rule_ref) = if let Some(prompt) = &action.guidance_prompt
            {
                (
                    prompt.headline.clone(),
                    prompt.plain_language_explanation.clone(),
                    prompt.cr_reference.clone(),
                )
            } else {
                (
                    format!("Option: {}", action.label),
                    action.description.clone(),
                    action.cr_rule_ref.clone(),
                )
            };
            hints.push(ContextualHint {
                action_id: action.action_id.clone(),
                headline,
                explanation,
                cr_rule_ref,
                priority_rank: 0,
                beginner_friendly: true,
            });
        }
    }

    // Reassign strictly monotonic 1-based priority ranks.
    for (idx, hint) in hints.iter_mut().enumerate() {
        hint.priority_rank = u8::try_from(idx + 1).unwrap_or(u8::MAX);
    }

    hints
}

fn format_step_key(step: StepOrPhase) -> &'static str {
    ef_arena_table_ux::step_short_label(step)
}
