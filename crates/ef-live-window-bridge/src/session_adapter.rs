#![forbid(unsafe_code)]
//! Adapter converting [`ef_interactive_duel::InteractiveSession`] and [`PlayMode`]
//! into live window bridge DTOs ([`BridgeMode`], [`BridgeLegalAction`], and
//! [`BridgeFrameState`]) for Bevy `0.20.1` HUD and AccessKit `0.24.1` rendering.

use ef_interactive_duel::{DEFAULT_PLAYER_ID, InteractiveSession, LegalAction, PlayMode};

use crate::dto::{BridgeFrameState, BridgeLegalAction, BridgeMode};

/// Converts an `ef-interactive-duel` [`PlayMode`] into its matching [`BridgeMode`].
#[must_use]
pub const fn bridge_mode_from_play_mode(mode: PlayMode) -> BridgeMode {
    match mode {
        PlayMode::Tutorial => BridgeMode::Tutorial,
        PlayMode::Story => BridgeMode::Story,
        PlayMode::Commander => BridgeMode::Commander,
        PlayMode::Roguelike => BridgeMode::Roguelike,
        PlayMode::PvPvE => BridgeMode::PvPvE,
        PlayMode::Stage3d => BridgeMode::Stage3d,
    }
}

/// Converts a [`BridgeMode`] back into its matching `ef-interactive-duel` [`PlayMode`].
#[must_use]
pub const fn play_mode_from_bridge_mode(mode: BridgeMode) -> PlayMode {
    match mode {
        BridgeMode::Tutorial => PlayMode::Tutorial,
        BridgeMode::Story => PlayMode::Story,
        BridgeMode::Commander => PlayMode::Commander,
        BridgeMode::Roguelike => PlayMode::Roguelike,
        BridgeMode::PvPvE => PlayMode::PvPvE,
        BridgeMode::Stage3d => PlayMode::Stage3d,
    }
}

/// Derives a concise HUD/AccessKit category tag from an interactive action identifier.
#[must_use]
pub fn classify_action_category(action_id: &str) -> &'static str {
    if action_id.contains("skip") {
        "skip"
    } else if action_id.contains("land") || action_id.contains("mana") {
        "land"
    } else if action_id.contains("cast") || action_id.contains("spell") {
        "spell"
    } else if action_id.contains("strike")
        || action_id.contains("attack")
        || action_id.contains("damage")
    {
        "combat"
    } else if action_id.contains("priority") || action_id.contains("advance_turn") {
        "priority"
    } else if action_id.contains("node")
        || action_id.contains("draft")
        || action_id.contains("upgrade")
    {
        "roguelike"
    } else if action_id.contains("vault")
        || action_id.contains("betray")
        || action_id.contains("raid")
        || action_id.contains("boss")
    {
        "raid"
    } else if action_id.contains("replay")
        || action_id.contains("theater")
        || action_id.contains("spoiler")
    {
        "stage3d"
    } else if action_id.contains("clarity") || action_id.contains("color_vision") {
        "a11y"
    } else {
        "action"
    }
}

/// Converts a single [`LegalAction`] into a [`BridgeLegalAction`] with shortcut hint
/// and screen-reader description combining rules reference and active tutorial guidance.
#[must_use]
pub fn bridge_legal_action_from_duel(action: &LegalAction, index: usize) -> BridgeLegalAction {
    let category = classify_action_category(&action.action_id);
    let mut detail = format!("{} ({})", action.description, action.cr_rule_ref);
    if let Some(prompt) = &action.guidance_prompt {
        detail.push_str(" — ");
        detail.push_str(&prompt.headline);
    }

    let mut mapped =
        BridgeLegalAction::enabled(&action.action_id, &action.label, category).with_detail(detail);
    if index < 9 {
        mapped = mapped.with_shortcut((index + 1).to_string());
    }
    mapped
}

/// Synchronizes an existing [`BridgeFrameState`] from `session` in place, preserving
/// window-local presentation flags (`flat_tactical_clarity`, `paused`, `cutscene_active`,
/// `last_skip_latency_ms`, and `frame_index`) while marking AccessKit dirty.
pub fn sync_session_to_bridge_frame(session: &InteractiveSession, frame: &mut BridgeFrameState) {
    let mode = bridge_mode_from_play_mode(session.mode());
    let player_id = &session.profile().player_id;
    let active_player_label = if player_id == DEFAULT_PLAYER_ID {
        "Stelle".to_owned()
    } else {
        player_id.clone()
    };

    let legal_actions = session
        .legal_actions()
        .iter()
        .enumerate()
        .map(|(idx, action)| bridge_legal_action_from_duel(action, idx))
        .collect();

    frame.mode = mode;
    frame.turn = session.turn_number().max(1);
    frame.phase_label = session.phase_label();
    frame.active_player_label = active_player_label;
    frame.color_vision = session.profile().color_vision;
    frame.flags.tutorial_guidance_enabled = session.tutorial_guidance_enabled();
    frame.status_message = if session.is_complete() {
        format!(
            "{} complete ({} actions, phase: {}).",
            mode.label(),
            session.replay_log().len(),
            session.phase_label()
        )
    } else if let Some(last) = session.replay_log().last() {
        format!(
            "Step {} applied: {} (turn {}, {}).",
            last.step_index + 1,
            last.action_id,
            last.turn_number,
            last.phase_label
        )
    } else {
        format!("{} ready — awaiting player action.", mode.label())
    };
    frame.set_legal_actions(legal_actions);
}

/// Builds a fresh [`BridgeFrameState`] snapshot initialized from `session`.
#[must_use]
pub fn bridge_frame_from_session(session: &InteractiveSession) -> BridgeFrameState {
    let mut frame = BridgeFrameState::default();
    frame.life_totals.clear();
    sync_session_to_bridge_frame(session, &mut frame);
    frame
}

#[cfg(test)]
mod tests {
    use ef_interactive_duel::{
        DEFAULT_SESSION_SEED, InteractiveSession, PlayMode, default_script_for_mode,
    };

    use super::*;
    use crate::a11y::{HUD_STATUS_NODE_ID, action_node_id, build_accesskit_hud_snapshot};
    use crate::dto::{BridgeInputEvent, BridgeInputQueue, PointerHitboxTable};
    use crate::plugin::build_headless_window_bridge_app;
    use ef_playable_shell::RawKey;

    #[test]
    fn play_mode_and_bridge_mode_roundtrip_all_six_variants() {
        for mode in PlayMode::ALL {
            let bridge = bridge_mode_from_play_mode(mode);
            assert_eq!(bridge.slug(), mode.slug());
            assert_eq!(play_mode_from_bridge_mode(bridge), mode);
        }
    }

    #[test]
    fn bridge_frame_from_session_adapts_all_six_modes_and_rebuilds_accesskit() {
        for mode in PlayMode::ALL {
            let session = InteractiveSession::new(mode, DEFAULT_SESSION_SEED).expect("session");
            let frame = bridge_frame_from_session(&session);
            assert_eq!(frame.mode, bridge_mode_from_play_mode(mode));
            assert_eq!(frame.turn, session.turn_number().max(1));
            assert_eq!(frame.phase_label, session.phase_label());
            assert_eq!(frame.active_player_label, "Stelle");
            assert_eq!(
                frame.flags.tutorial_guidance_enabled,
                session.tutorial_guidance_enabled()
            );
            assert_eq!(frame.legal_actions.len(), session.legal_actions().len());
            assert!(frame.a11y_dirty);

            let snap = build_accesskit_hud_snapshot(&frame, 1);
            assert_eq!(snap.summary.mode_label, frame.mode.label());
            assert_eq!(snap.summary.legal_action_count, frame.legal_actions.len());
            if frame.legal_actions.is_empty() {
                assert_eq!(snap.summary.focus_node_id, HUD_STATUS_NODE_ID.0);
            } else {
                assert_eq!(snap.summary.focus_node_id, action_node_id(0).0);
            }
        }
    }

    #[test]
    fn sync_session_preserves_window_flags_and_mounts_in_bevy_app() {
        let mut session =
            InteractiveSession::new(PlayMode::Tutorial, DEFAULT_SESSION_SEED).expect("tutorial");
        let first_action = &default_script_for_mode(PlayMode::Tutorial)[0].action_id;
        let _ = session.apply_action(first_action).expect("apply action");
        session.toggle_tutorial_guidance(false);

        let mut app = build_headless_window_bridge_app();
        {
            let mut frame = app.world_mut().resource_mut::<BridgeFrameState>();
            frame.flags.flat_tactical_clarity = true;
            sync_session_to_bridge_frame(&session, &mut frame);
            let count = frame.legal_actions.len();
            *app.world_mut().resource_mut::<PointerHitboxTable>() =
                PointerHitboxTable::stacked_defaults(count);
        }
        app.world_mut()
            .resource_mut::<BridgeInputQueue>()
            .push(BridgeInputEvent::Keyboard(RawKey::Enter));
        app.update();

        let frame = app.world().resource::<BridgeFrameState>();
        assert!(frame.flags.flat_tactical_clarity);
        assert!(!frame.flags.tutorial_guidance_enabled);
        assert_eq!(frame.mode, BridgeMode::Tutorial);
        assert!(frame.status_message.contains(first_action));
    }

    #[test]
    fn completed_session_marks_status_complete_and_clears_or_keeps_legal_actions() {
        let mut session =
            InteractiveSession::new(PlayMode::Stage3d, DEFAULT_SESSION_SEED).expect("stage3d");
        for step in default_script_for_mode(PlayMode::Stage3d) {
            let _ = session.apply_action(&step.action_id).expect("step");
        }
        assert!(session.is_complete());
        let frame = bridge_frame_from_session(&session);
        assert!(frame.status_message.contains("complete"));
        assert_eq!(frame.mode, BridgeMode::Stage3d);
    }
}
