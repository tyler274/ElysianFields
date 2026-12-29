//! Regression tests for the `g77_g78_ux` hardening audit in `ef-arena-bevy-gui`.

#![forbid(unsafe_code)]

use bevy::ecs::hierarchy::ChildOf;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::g77_g78_ux::MAX_G77_G78_STATUS_BYTES;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, DesktopHubTab, DesktopModeHubResource,
    G77G78UxResource, build_headless_arena_app,
};
use ef_deck_share_diff_ux::encode_share_code;
use ef_stem_mixer_hud::DistributionProfile;
use ef_table_chat_whispers::{ProjectedEntry, QuickCallout, SEAT_0, SEAT_1, verify_no_leak};

#[test]
fn g77_g78_verify_share_codes_sanitizes_and_bounds_diagnostics() {
    let mut res = G77G78UxResource::default();

    // Non-ASCII and control characters in a valid share code deck name must be scrubbed.
    let mut deck = ef_deck_share_diff_ux::decode_share_code(&res.share_diff.before_share_code)
        .expect("default before share code must decode");
    deck.name = format!("Arc\n\u{2014}Deck{}", "X".repeat(120));
    if let Ok(encoded) = encode_share_code(&deck) {
        res.share_diff.before_share_code = encoded;
        res.verify_active_share_codes();
        assert!(res.share_verify_status.is_ascii());
        assert!(res.share_verify_status.len() <= MAX_G77_G78_STATUS_BYTES);
        assert!(res.share_verify_status.starts_with("CRC-32 OK:"));
        assert!(!res.share_verify_status.contains('\n'));
    }

    // Oversized malformed non-ASCII input must fail cleanly with bounded pure-ASCII text.
    res.share_diff.before_share_code = format!("EFDECK1:{}\n\u{2014}", "Z".repeat(600));
    res.verify_active_share_codes();
    assert!(res.share_verify_status.is_ascii());
    assert!(res.share_verify_status.len() <= MAX_G77_G78_STATUS_BYTES);
    assert!(res.share_verify_status.starts_with("CRC-32 verify failed:"));
    assert_eq!(
        res.status_message.as_deref(),
        Some(res.share_verify_status.as_str())
    );
}

#[test]
fn g77_g78_reset_transient_state_fails_closed_to_spectator() {
    let mut res = G77G78UxResource::default();
    let orig_matches = res.profile.total_matches;
    let orig_edges = res.synergy_report.edges.len();
    let orig_chat_len = res.chat_log.len();

    res.cycle_profile_mode_filter();
    res.set_chat_viewer(Some(SEAT_1));
    assert!(res.profile_mode_filter.is_some());
    assert_eq!(res.chat_viewer, Some(SEAT_1));
    assert!(res.status_message.is_some());

    res.reset_transient_state();
    assert!(res.profile_mode_filter.is_none());
    assert_eq!(res.chat_viewer, None);
    assert!(res.status_message.is_none());

    // Persistent resources remain intact.
    assert_eq!(res.profile.total_matches, orig_matches);
    assert_eq!(res.synergy_report.edges.len(), orig_edges);
    assert_eq!(res.chat_log.len(), orig_chat_len);

    // Projected feed after reset is strictly spectator-redacted.
    let feed = res.projected_chat_feed();
    assert_eq!(feed.viewer, None);
    verify_no_leak(&feed).expect("post-reset spectator feed must pass leak check");
    for entry in &feed.entries {
        if let ProjectedEntry::Visible { text, .. } = entry {
            assert!(!text.contains("Secret whisper"));
            assert!(!text.contains("Secret alliance"));
        }
    }
}

#[test]
fn g77_g78_chat_panel_scrubs_non_ascii_and_preserves_ui_hierarchy() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut g77 = app.world_mut().resource_mut::<G77G78UxResource>();
        g77.chat_tick = g77.chat_tick.saturating_add(1);
        let tick = g77.chat_tick;
        assert!(
            g77.chat_log
                .send_public(SEAT_0, tick, "Hello\nWorld")
                .is_err(),
            "TableChatLog must reject control characters"
        );
        g77.chat_log
            .send_public(
                SEAT_0,
                tick,
                &format!("Hello\u{2014}World {}", "A".repeat(250)),
            )
            .expect("264-byte non-ASCII public message must be accepted");
        g77.set_chat_viewer(Some(SEAT_0));
        g77.send_chat_callout(QuickCallout::Ready);
        g77.toggle_mixer_distribution_profile();
        assert_eq!(
            g77.stem_mixer.distribution_profile(),
            DistributionProfile::NonCommercial
        );
        g77.toggle_mixer_distribution_profile();
        assert_eq!(
            g77.stem_mixer.distribution_profile(),
            DistributionProfile::Commercial
        );
    }

    for tab in [
        DesktopHubTab::SynergyAndCombos,
        DesktopHubTab::ProfileAndReplays,
        DesktopHubTab::ShortcutsAndA11y,
        DesktopHubTab::DeckShareAndDiff,
        DesktopHubTab::TableChatAndWhispers,
        DesktopHubTab::AudioStemMixer,
    ] {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .active_tab = tab;
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
        app.update();

        let world = app.world_mut();
        let mut text_q = world.query::<&Text>();
        let mut saw_scrubbed_chat = false;
        for text in text_q.iter(world) {
            if text.0.starts_with("Narrator Fallback:") {
                // Out-of-scope label owned by `odds_persona_hud.rs` uses U+00B7 middle dot.
                continue;
            }
            if tab == DesktopHubTab::TableChatAndWhispers && text.0.contains("Hello") {
                saw_scrubbed_chat = true;
                assert!(
                    text.0.contains("Hello?World"),
                    "expected scrubbed chat message, got: {:?}",
                    text.0
                );
                assert!(
                    text.0.len() <= MAX_G77_G78_STATUS_BYTES + 48,
                    "chat label exceeded bounded length: {}",
                    text.0.len()
                );
            }
            assert!(
                text.0.is_ascii(),
                "non-ASCII UI text on tab {tab:?}: {:?}",
                text.0
            );
            assert!(
                !text.0.contains('\n') || tab != DesktopHubTab::TableChatAndWhispers,
                "unexpected newline in chat panel text: {:?}",
                text.0
            );
        }
        if tab == DesktopHubTab::TableChatAndWhispers {
            assert!(
                saw_scrubbed_chat,
                "expected scrubbed chat message to render"
            );
        }

        // Verify every ChildOf parent of a Node is itself a Node (no B0004 hierarchy issues).
        let mut node_child_q = world.query::<(&Node, &ChildOf)>();
        let parent_entities: Vec<_> = node_child_q
            .iter(world)
            .map(|(_, child_of)| child_of.parent())
            .collect();
        for parent in parent_entities {
            assert!(
                world.get::<Node>(parent).is_some(),
                "Node parent {parent:?} on tab {tab:?} is missing Node component"
            );
        }
    }
}

#[test]
fn g77_g78_filter_and_colorblind_cycles_wrap_cleanly() {
    let mut res = G77G78UxResource::default();
    let initial_cb = res.colorblind_mode;
    for _ in 0..5 {
        res.cycle_colorblind_mode();
    }
    assert_eq!(res.colorblind_mode, initial_cb);

    assert!(res.profile_mode_filter.is_none());
    for _ in 0..4 {
        res.cycle_profile_mode_filter();
    }
    assert!(res.profile_mode_filter.is_none());
}
