#![forbid(unsafe_code)]

use ef_commander_live_session::DeckId;
use ef_divergent_roguelike_session::{DivergentRunSession, RunConfig};
use ef_pvpve_raccoon_mode::{
    BetrayalGuard, DEFAULT_BETRAY_HP_THRESHOLD_PCT, RaccoonRaidSession, SeatId, SeatSetup,
    TrashPandaAgenda,
};
use ef_roguelike_bevy_screens::{
    ActiveScreen, RoguelikeScreensState, ScreensAction, showcase_roguelike_bevy_screens,
};

fn assert_ascii_safe(label: &str, text: &str) {
    assert!(
        text.is_ascii(),
        "{label} must be pure ASCII for Bevy default_font (got {text:?})"
    );
}

fn build_screens_state(seed: u64) -> RoguelikeScreensState {
    let run = DivergentRunSession::new(RunConfig::solo(seed, DeckId::BelobogCitadel))
        .expect("valid solo run");
    let setups = vec![
        SeatSetup {
            seat: SeatId(0),
            name: "Stelle".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::BetrayWhenBossBelowHpPct {
                hp_pct_threshold: DEFAULT_BETRAY_HP_THRESHOLD_PCT,
            },
        },
        SeatSetup {
            seat: SeatId(1),
            name: "March 7th".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::SurviveAsLoyalTrailblazer,
        },
    ];
    let raid = RaccoonRaidSession::new(
        "ascii-snapshot-raid",
        setups,
        "Lordly Trashcan Prime",
        100,
        0,
        BetrayalGuard::default(),
    )
    .expect("valid raid");
    RoguelikeScreensState::new(run, Some(raid))
}

#[test]
fn screen_view_models_and_locked_vault_tooltip_are_ascii_safe_and_deterministic() {
    let mut state_a = build_screens_state(0xCAFE_0001);
    let mut state_b = build_screens_state(0xCAFE_0001);

    // Advance raid turns past the anti-griefing turn gate while keeping the vault empty
    // to exercise the "Locked - Fill the Shared Vault first:" tooltip path.
    for _ in 0..3 {
        state_a
            .apply(ScreensAction::RaidAdvanceTurn)
            .expect("advance raid turn");
        state_b
            .apply(ScreensAction::RaidAdvanceTurn)
            .expect("advance raid turn");
    }

    let star_map_a = state_a.star_map_view();
    let star_map_b = state_b.star_map_view();
    let star_map_json_a = serde_json::to_string_pretty(&star_map_a).expect("serialize star map");
    let star_map_json_b = serde_json::to_string_pretty(&star_map_b).expect("serialize star map");
    assert_eq!(star_map_json_a, star_map_json_b);
    assert_ascii_safe("star_map_view.json", &star_map_json_a);

    let shop_json_a =
        serde_json::to_string_pretty(&state_a.shop_respite_view()).expect("serialize shop");
    let shop_json_b =
        serde_json::to_string_pretty(&state_b.shop_respite_view()).expect("serialize shop");
    assert_eq!(shop_json_a, shop_json_b);
    assert_ascii_safe("shop_respite_view.json", &shop_json_a);

    let hud_a = state_a.raccoon_raid_hud().expect("raid hud attached");
    let hud_b = state_b.raccoon_raid_hud().expect("raid hud attached");
    let hud_json_a = serde_json::to_string_pretty(&hud_a).expect("serialize raid hud");
    let hud_json_b = serde_json::to_string_pretty(&hud_b).expect("serialize raid hud");
    assert_eq!(hud_json_a, hud_json_b);
    assert_ascii_safe("raccoon_raid_hud.json", &hud_json_a);

    let tooltip = hud_a
        .betray_button
        .lockout_tooltip
        .as_deref()
        .expect("empty vault should lock betrayal");
    assert_ascii_safe("betray_button.lockout_tooltip", tooltip);
    assert!(
        tooltip.starts_with("Locked - Fill the Shared Vault first: "),
        "unexpected tooltip snapshot: {tooltip:?}"
    );
    assert_eq!(
        hud_a.betray_button.label, "Flip the Table (Betray!)",
        "betray button label snapshot changed"
    );
    assert_eq!(
        hud_a.confirm_modal.title, "Flip the Table?",
        "confirm modal title snapshot changed"
    );

    assert_eq!(state_a.state_digest_hex(), state_b.state_digest_hex());
    assert_ascii_safe("state_digest_hex", &state_a.state_digest_hex());

    let showcase_a = showcase_roguelike_bevy_screens();
    let showcase_b = showcase_roguelike_bevy_screens();
    let showcase_json_a = serde_json::to_string_pretty(&showcase_a).expect("serialize showcase");
    let showcase_json_b = serde_json::to_string_pretty(&showcase_b).expect("serialize showcase");
    assert_eq!(showcase_json_a, showcase_json_b);
    assert_ascii_safe("showcase_roguelike_bevy_screens.json", &showcase_json_a);
}

#[test]
fn raccoon_hud_alert_and_response_bar_labels_are_ascii_safe() {
    let mut state = build_screens_state(0xCAFE_0002);
    state
        .apply(ScreensAction::RaidDepositLoot {
            fragments: 50,
            curio: Some(("curio-trash".to_owned(), "Golden Lid".to_owned())),
        })
        .expect("deposit loot");
    for _ in 0..3 {
        state
            .apply(ScreensAction::RaidAdvanceTurn)
            .expect("advance raid turn");
    }
    state
        .apply(ScreensAction::OpenBetrayalConfirm)
        .expect("open confirm");
    state
        .apply(ScreensAction::ConfirmBetrayal)
        .expect("confirm betrayal");

    let hud = state.raccoon_raid_hud().expect("raid hud attached");
    let hud_json = serde_json::to_string_pretty(&hud).expect("serialize raid hud");
    assert_ascii_safe("betrayal_hud.json", &hud_json);
    assert!(hud.alert_banner.is_some());
    assert!(hud.response_bar.is_some());

    let toasts_json = serde_json::to_string_pretty(&state.toasts).expect("serialize toasts");
    assert_ascii_safe("toasts.json", &toasts_json);

    let _ = state.apply(ScreensAction::SwitchScreen {
        screen: ActiveScreen::RaccoonRaidHud,
    });
    assert_eq!(state.active_screen, ActiveScreen::RaccoonRaidHud);
}

#[cfg(feature = "bevy-plugin")]
mod bevy_plugin_snapshots {
    use bevy::app::App;
    use bevy::ui::widget::Text;
    use ef_roguelike_bevy_screens::{
        ActiveScreen, RoguelikeHeaderText, RoguelikeRaidHudPanel, RoguelikeScreenActionEvent,
        RoguelikeScreensBevyPlugin, RoguelikeScreensResource, RoguelikeStatusText,
        RoguelikeToastBanner, ScreensAction,
    };

    use super::{assert_ascii_safe, build_screens_state};

    #[test]
    fn bevy_plugin_hud_text_snapshots_are_pure_ascii_and_deterministic() {
        let mut detached = App::new();
        detached.add_plugins(RoguelikeScreensBevyPlugin);
        detached.update();

        let world = detached.world_mut();
        let header = world
            .query_filtered::<&Text, bevy::ecs::query::With<RoguelikeHeaderText>>()
            .single(world)
            .expect("detached header")
            .0
            .clone();
        let status = world
            .query_filtered::<&Text, bevy::ecs::query::With<RoguelikeStatusText>>()
            .single(world)
            .expect("detached status")
            .0
            .clone();
        let toast = world
            .query_filtered::<&Text, bevy::ecs::query::With<RoguelikeToastBanner>>()
            .single(world)
            .expect("detached toast")
            .0
            .clone();
        let raid = world
            .query_filtered::<&Text, bevy::ecs::query::With<RoguelikeRaidHudPanel>>()
            .single(world)
            .expect("detached raid")
            .0
            .clone();

        assert_ascii_safe("detached.header", &header);
        assert_ascii_safe("detached.status", &status);
        assert_ascii_safe("detached.toast", &toast);
        assert_ascii_safe("detached.raid", &raid);

        assert_eq!(header, "Divergent Universe | StarMap");
        assert_eq!(status, "No run session attached");
        assert_eq!(toast, "Ready");
        assert_eq!(raid, "Raccoon Raid HUD: Detached");

        let snapshot_hud = |seed: u64| {
            let mut app = App::new();
            app.add_plugins(RoguelikeScreensBevyPlugin);
            let mut state = build_screens_state(seed);
            let expected_act = state.star_map_view().act_title;
            let expected_nodes = state.star_map_view().nodes.len();
            let mut post_switch = state.clone();
            post_switch
                .apply(ScreensAction::SwitchScreen {
                    screen: ActiveScreen::RaccoonRaidHud,
                })
                .expect("switch to raid hud");
            let expected_digest = post_switch.state_digest_hex();
            let _ = &mut state;
            app.insert_resource(RoguelikeScreensResource::new(state));
            app.update();
            app.world_mut().write_message(RoguelikeScreenActionEvent(
                ScreensAction::SwitchScreen {
                    screen: ActiveScreen::RaccoonRaidHud,
                },
            ));
            app.update();
            app.update();

            let world = app.world_mut();
            let header = world
                .query_filtered::<&Text, bevy::ecs::query::With<RoguelikeHeaderText>>()
                .single(world)
                .expect("attached header")
                .0
                .clone();
            let status = world
                .query_filtered::<&Text, bevy::ecs::query::With<RoguelikeStatusText>>()
                .single(world)
                .expect("attached status")
                .0
                .clone();
            let toast = world
                .query_filtered::<&Text, bevy::ecs::query::With<RoguelikeToastBanner>>()
                .single(world)
                .expect("attached toast")
                .0
                .clone();
            let raid = world
                .query_filtered::<&Text, bevy::ecs::query::With<RoguelikeRaidHudPanel>>()
                .single(world)
                .expect("attached raid")
                .0
                .clone();

            assert_ascii_safe("attached.header", &header);
            assert_ascii_safe("attached.status", &status);
            assert_ascii_safe("attached.toast", &toast);
            assert_ascii_safe("attached.raid", &raid);

            assert_eq!(
                header,
                format!("Divergent Universe | {expected_act} | RaccoonRaidHud")
            );
            assert_eq!(
                status,
                format!("Nodes: {expected_nodes} | Actor: P1 | Digest: {expected_digest}")
            );
            assert_eq!(toast, "Ready");
            assert_eq!(
                raid,
                "Raccoon Raid HUD | Boss: Lordly Trashcan Prime | Bounty: 0 | Seats: 2"
            );

            (header, status, toast, raid)
        };

        assert_eq!(snapshot_hud(0xCAFE_0001), snapshot_hud(0xCAFE_0001));
    }
}
