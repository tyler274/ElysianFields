//! G146.6 Bevy ECS integration QA tests:
//!
//! 1. Desktop Lobby Rule-0 banlist preset picker (`Official Commander`, `Casual No-Fast-Mana`,
//!    `Kitchen Unbanned`) updates `rule0_draft`, `rule0_draft_decklist_visibility`, preset readout,
//!    and live Rule-0 diff banner while staying `B0004`-safe and pure ASCII.
//! 2. Mulligan Coach keep/ship probability breakdown strip renders hypergeometric land-drop odds,
//!    keep score, early curve flags, ramp/interaction counts, and London bottom counts on
//!    `MulliganModal` with zero `B0004` warnings and pure ASCII.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, G143Rule0DiffBannerMarker,
    MulliganProbabilityReadoutMarker, MulliganProbabilityStripMarker, Rule0BanlistPreset,
    Rule0BanlistPresetBarMarker, Rule0BanlistPresetButtonMarker, Rule0BanlistPresetReadoutMarker,
    build_headless_arena_app, format_rule0_banlist_preset_readout,
};
use ef_arena_gui_state::{ArenaScreen, CardKindFlag, CardZone, GuiCardView, LegalityStatus};
use ef_format_ruleset_engine::DecklistVisibility;

fn collect_subtree_texts_checked(world: &bevy::ecs::world::World, root: Entity) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if let Some(text) = world.get::<Text>(entity) {
            out.push(text.0.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            assert!(
                world.get::<Node>(entity).is_some(),
                "parent entity {entity:?} missing Node (B0004 risk)"
            );
            for child in children.iter() {
                stack.push(*child);
            }
        }
    }
    out
}

fn click_action(app: &mut bevy::app::App, action: ArenaButtonAction) {
    let click_ent = app
        .world_mut()
        .spawn((
            action,
            #[allow(deprecated)]
            bevy::ui::Interaction::Pressed,
        ))
        .id();
    app.update();
    app.world_mut().despawn(click_ent);
    app.update();
}

fn sample_card(
    id: u64,
    name: &str,
    mana_cost: &str,
    mv: u8,
    type_line: &str,
    text: &str,
) -> GuiCardView {
    GuiCardView {
        object_id: id,
        name: name.to_owned(),
        mana_cost: mana_cost.to_owned(),
        mana_value: mv,
        type_line: type_line.to_owned(),
        oracle_text: text.to_owned(),
        power: None,
        toughness: None,
        controller_seat: 0,
        owner_seat: 0,
        zone: CardZone::Hand,
        legality: LegalityStatus::Playable,
        tapped: false,
        kind_flag: CardKindFlag::Standard,
        token_count: 1,
        commander_tax: 0,
        counters: BTreeMap::new(),
        badges: Vec::new(),
        art_key: String::new(),
        color_identity: "WU".to_owned(),
    }
}

#[test]
fn lobby_rule0_banlist_preset_picker_updates_draft_and_readout() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::MultiplayerLobby;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let bar_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<Rule0BanlistPresetBarMarker>, With<Node>)>();
        let bar = q.single(app.world()).expect("banlist preset bar");
        collect_subtree_texts_checked(app.world(), bar)
    };
    assert!(bar_texts.iter().all(|t| t.is_ascii()));
    assert!(bar_texts.iter().any(|t| t == "Banlist Presets:"));

    let mut btn_q = app
        .world_mut()
        .query_filtered::<(&Rule0BanlistPresetButtonMarker, &ArenaButtonAction), With<Node>>();
    let buttons: Vec<_> = btn_q
        .iter(app.world())
        .map(|(m, a)| (m.0, a.clone()))
        .collect();
    assert_eq!(buttons.len(), Rule0BanlistPreset::ALL.len());
    for preset in Rule0BanlistPreset::ALL {
        assert!(
            buttons
                .iter()
                .any(|(p, a)| *p == preset
                    && *a == ArenaButtonAction::Rule0ApplyBanlistPreset(preset))
        );
    }

    // 1. Casual No-Fast-Mana: bans 4 fast-mana staples, banlist ON, closed decklists.
    click_action(
        &mut app,
        ArenaButtonAction::Rule0ApplyBanlistPreset(Rule0BanlistPreset::CasualNoFastMana),
    );
    {
        let session = app.world().resource::<ArenaGuiSessionResource>();
        assert!(!session.rule0_draft.disable_banlist);
        assert_eq!(session.rule0_draft.house_banned_cards.len(), 4);
        assert!(session.rule0_draft.house_banned_cards.contains("Sol Ring"));
        assert!(
            session
                .rule0_draft
                .house_banned_cards
                .contains("Mana Crypt")
        );
        assert_eq!(
            session.rule0_draft_decklist_visibility,
            DecklistVisibility::Closed
        );
    }
    let casual_readout = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<Rule0BanlistPresetReadoutMarker>>();
        q.single(app.world()).expect("preset readout").0.clone()
    };
    assert!(casual_readout.is_ascii());
    assert!(casual_readout.contains("Preset: Casual No-Fast-Mana"));
    assert!(casual_readout.contains("Banlist: ON"));
    assert!(casual_readout.contains("House Bans: 4"));
    assert!(casual_readout.contains("Visibility: CLOSED"));
    assert!(casual_readout.contains("Starters: IMMUNE"));

    // 2. Kitchen Unbanned: banlist OFF, house bans cleared, open decklists.
    click_action(
        &mut app,
        ArenaButtonAction::Rule0ApplyBanlistPreset(Rule0BanlistPreset::KitchenUnbanned),
    );
    {
        let session = app.world().resource::<ArenaGuiSessionResource>();
        assert!(session.rule0_draft.disable_banlist);
        assert!(session.rule0_draft.house_banned_cards.is_empty());
        assert_eq!(
            session.rule0_draft_decklist_visibility,
            DecklistVisibility::Open
        );
    }
    let expected_kitchen =
        format_rule0_banlist_preset_readout(app.world().resource::<ArenaGuiSessionResource>());
    let kitchen_readout = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<Rule0BanlistPresetReadoutMarker>>();
        q.single(app.world())
            .expect("kitchen preset readout")
            .0
            .clone()
    };
    assert_eq!(kitchen_readout, expected_kitchen);
    assert!(kitchen_readout.contains("Preset: Kitchen Unbanned"));
    assert!(kitchen_readout.contains("Banlist: OFF"));
    assert!(kitchen_readout.contains("Visibility: OPEN"));

    // Live diff banner stays present and pure ASCII.
    let diff_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<G143Rule0DiffBannerMarker>, With<Node>)>();
        let banner = q.single(app.world()).expect("Rule-0 diff banner");
        collect_subtree_texts_checked(app.world(), banner)
    };
    assert!(diff_texts.iter().all(|t| t.is_ascii()));

    // 3. Official Commander: restores base banlist, clears house bans, closes decklists.
    click_action(
        &mut app,
        ArenaButtonAction::Rule0ApplyBanlistPreset(Rule0BanlistPreset::OfficialCommander),
    );
    let session = app.world().resource::<ArenaGuiSessionResource>();
    assert!(!session.rule0_draft.disable_banlist);
    assert!(session.rule0_draft.house_banned_cards.is_empty());
    assert_eq!(
        session.rule0_draft_decklist_visibility,
        DecklistVisibility::Closed
    );
}

#[test]
fn mulligan_coach_renders_probability_breakdown_strip_and_bottom_counts() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::MulliganModal;
        session.gui.mulligan.hand = vec![
            sample_card(1, "Plains", "", 0, "Basic Land -- Plains", "{T}: Add {W}."),
            sample_card(2, "Island", "", 0, "Basic Land -- Island", "{T}: Add {U}."),
            sample_card(3, "Command Tower", "", 0, "Land", "{T}: Add any color."),
            sample_card(4, "Sol Ring", "{1}", 1, "Artifact", "{T}: Add {C}{C}."),
            sample_card(
                5,
                "Swords to Plowshares",
                "{W}",
                1,
                "Instant",
                "Exile target creature.",
            ),
            sample_card(
                6,
                "Arcane Signet",
                "{2}",
                2,
                "Artifact",
                "{T}: Add one mana of any color.",
            ),
            sample_card(
                7,
                "Counterspell",
                "{U}{U}",
                2,
                "Instant",
                "Counter target spell.",
            ),
        ];
        session.gui.mulligan.mulligan_count = 1;
        session.gui.mulligan.free_first_mulligan_available = false;
        session.gui.mulligan.bottom_required = 1;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let strip_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<MulliganProbabilityStripMarker>, With<Node>)>();
        let strip = q.single(app.world()).expect("mulligan probability strip");
        collect_subtree_texts_checked(app.world(), strip)
    };
    assert!(strip_texts.iter().all(|t| t.is_ascii()));

    let readout = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<MulliganProbabilityReadoutMarker>>();
        q.single(app.world())
            .expect("mulligan probability readout")
            .0
            .clone()
    };
    assert!(readout.is_ascii());
    assert!(readout.contains("Keep Score: "));
    assert!(
        readout.contains("Land T3+: 100.0%"),
        "3-land hand should report 100.0% T3+ lands: {readout}"
    );
    assert!(readout.contains("Next2 Land: "));
    assert!(readout.contains("Curve: "));
    assert!(readout.contains("Ramp: "));
    assert!(readout.contains("Int: "));
    assert!(readout.contains("Bottom Now: 1 (Next Mull: 2)"));
}
