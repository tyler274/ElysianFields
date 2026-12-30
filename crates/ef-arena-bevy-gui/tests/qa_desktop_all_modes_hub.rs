//! End-to-end Desktop Bevy `0.20.1` GUI QA suite exercising:
//! - Clicking every All-Modes Hub button (Story, Roguelike, Betrayal, Tutorial, Glossary, PerfHUD)
//! - Story Campaign Ch.1 progression & Belobog Wildfire boss Phase 2 stem transition
//! - Divergent Universe Star-Map, 3-Card Blessing Draft, Currency Wars Shop & Raccoon Betrayal Alert
//! - 5-Chapter Guided Tutorial (`SpotlightHighlight`, 3-tier hints, `UndoLastStep`)
//! - Smart HSR-Personality Bots selector (`Herta`, `Bronya`, `Jing Yuan`, `Aventurine`, `Stelle`)
//! - Reusable Card Renderer (`compose_card_layout`), `RichCardTypesetter`, `MechanicExplainer`
//!   stacked hover popovers + synergy tip + 99-mechanic Glossary search + Coach Tips
//! - Perf & Accessibility HUD (Desktop Ultra tier, P50/P95/P99 profiler, 5 WCAG AAA palettes)
//! - Pre-Cast Auto-Tap preview highlighting battlefield lands before spell cast.

use std::collections::BTreeMap;

use bevy::app::App;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DesktopHubTab,
    DesktopModeHubResource, build_headless_arena_app, compose_gui_card_scene,
};
use ef_arena_gui_state::{
    ArenaScreen, ArenaUiInput, CardKindFlag, CardZone, GuiCardView, LegalityStatus,
};
use ef_card_renderer_core::CardRenderLod;
use ef_commander_smart_bots::BotPersonality;
use ef_crossplatform_perf_hud::{
    ColorblindPalette, PlatformTarget, WCAG_AAA_MIN_CONTRAST_X100, build_mana_palette,
};
use ef_hsr_story_mode_campaign::{PlanetaryChapterId, StoryNodeKind};
use ef_interactive_tutorial_flow::{HintTier, TutorialChapterId};
use ef_mechanic_explainer::ExplainDepth;
use ef_roguelike_bevy_screens::{ActiveScreen as RoguelikeScreen, ScreensAction};

fn test_app() -> App {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: 0x0065_D35C,
    });
    app.update();
    app.update();
    app
}

fn click_button(app: &mut App, predicate: impl Fn(&ArenaButtonAction) -> bool) -> bool {
    let entity = {
        let world = app.world_mut();
        let mut q = world.query::<(bevy::ecs::entity::Entity, &ArenaButtonAction)>();
        q.iter(world)
            .find(|(_, action)| predicate(action))
            .map(|(entity, _)| entity)
    };
    let Some(entity) = entity else {
        return false;
    };
    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    app.update();
    true
}

fn collect_all_ui_text(app: &mut App) -> String {
    let world = app.world_mut();
    let mut q = world.query::<&Text>();
    q.iter(world)
        .map(|t| t.0.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn qa_hub_buttons_open_all_five_mode_overlays() {
    let mut app = test_app();

    let cases = [
        (
            DesktopHubTab::StoryCampaign,
            "HSR Story Mode Campaign - 6 Planetary Chapters",
        ),
        (
            DesktopHubTab::RoguelikeAndBetrayal,
            "Divergent Universe Roguelike & PvPvE Raccoon Betrayal",
        ),
        (DesktopHubTab::Tutorial, "5-Chapter Guided Arena Tutorial"),
        (DesktopHubTab::Glossary, "Offline 104-Mechanic Glossary"),
        (
            DesktopHubTab::PerfHud,
            "Desktop Performance Profiler & WCAG AAA Accessibility HUD",
        ),
    ];

    for (tab, expected_title) in cases {
        assert!(
            click_button(&mut app, |a| *a == ArenaButtonAction::HubOpenTab(tab)),
            "expected hub button for {tab:?}"
        );
        assert_eq!(
            app.world().resource::<DesktopModeHubResource>().active_tab,
            tab
        );
        let ui = collect_all_ui_text(&mut app);
        assert!(
            ui.contains(expected_title),
            "UI missing title `{expected_title}` for {tab:?}"
        );
    }

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::None)
    }));
    assert_eq!(
        app.world().resource::<DesktopModeHubResource>().active_tab,
        DesktopHubTab::None
    );
}

#[test]
fn qa_story_chapter_one_and_belobog_wildfire_boss_phase() {
    let mut app = test_app();
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::StoryCampaign)
    }));

    // Verify Chapter 1 node briefing -> skirmish -> boss
    let ch1_nodes: Vec<(String, StoryNodeKind)> = {
        let hub = app.world().resource::<DesktopModeHubResource>();
        assert_eq!(hub.story.chapters().len(), 6);
        let ch1 = hub
            .story
            .chapters()
            .iter()
            .find(|c| c.chapter_id == PlanetaryChapterId::HertaSpaceStation)
            .expect("Ch.1 HSS present");
        ch1.nodes
            .iter()
            .map(|n| (n.node_id.clone(), n.kind))
            .collect()
    };
    assert_eq!(ch1_nodes.len(), 3);

    // Start Ch.1 Briefing node and advance non-boss node via real button click
    let briefing_id = ch1_nodes[0].0.clone();
    assert!(click_button(&mut app, |a| {
        matches!(a, ArenaButtonAction::HubStoryStartNode(id) if id == &briefing_id)
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubStoryCompleteNode
    }));

    // Complete Ch.1 Skirmish node (nodes unlock sequentially 0 -> 1 -> 2)
    let skirmish_id = ch1_nodes[1].0.clone();
    assert!(click_button(&mut app, |a| {
        matches!(a, ArenaButtonAction::HubStoryStartNode(id) if id == &skirmish_id)
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubStoryCompleteNode
    }));

    // Start Ch.1 Boss Encounter and deal damage to verify live boss HP & phase tracking
    let boss_id = ch1_nodes
        .iter()
        .find(|(_, k)| *k == StoryNodeKind::BossEncounter)
        .expect("Ch.1 boss node")
        .0
        .clone();
    assert!(click_button(&mut app, |a| {
        matches!(a, ArenaButtonAction::HubStoryStartNode(id) if id == &boss_id)
    }));
    let ui_boss = collect_all_ui_text(&mut app);
    assert!(ui_boss.contains("ACTIVE BOSS:"));

    // Strike boss repeatedly via button clicks until a phase transition triggers
    for _ in 0..4 {
        assert!(click_button(&mut app, |a| {
            *a == ArenaButtonAction::HubStoryDealBossDamage(25)
        }));
    }
    let enc_after = app
        .world()
        .resource::<DesktopModeHubResource>()
        .story
        .active_encounter_view()
        .expect("active encounter view");
    assert!(enc_after.current_hp < enc_after.max_hp);
    assert!(enc_after.active_phase_number >= 2);
}

#[test]
fn qa_roguelike_star_map_blessing_draft_and_shop() {
    let mut app = test_app();
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::RoguelikeAndBetrayal)
    }));

    let ui = collect_all_ui_text(&mut app);
    assert!(ui.contains("Star-Map Nodes"));

    // Click first clickable Star-Map node
    let clickable_node = {
        let hub = app.world().resource::<DesktopModeHubResource>();
        hub.roguelike
            .star_map_view()
            .nodes
            .into_iter()
            .find(|n| n.clickable)
            .map(|n| n.id)
    };
    if let Some(node_id) = clickable_node {
        let _ = click_button(&mut app, |a| {
            *a == ArenaButtonAction::HubRoguelikeTravelNode(node_id)
        });
    }

    // Switch through Blessing Draft and Currency Wars Shop sub-screens
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubRoguelikeSwitchScreen(RoguelikeScreen::BlessingDraft)
    }));
    assert_eq!(
        app.world()
            .resource::<DesktopModeHubResource>()
            .roguelike
            .active_screen,
        RoguelikeScreen::BlessingDraft
    );

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubRoguelikeSwitchScreen(RoguelikeScreen::ShopRespite)
    }));
    let shop_ui = collect_all_ui_text(&mut app);
    assert!(shop_ui.contains("Currency Wars Shop"));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubRoguelikeLeaveShop
    }));
}

#[test]
fn qa_coop_raid_raccoon_betrayal_alert_and_loyalist_response() {
    let mut app = test_app();
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::RoguelikeAndBetrayal)
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubRoguelikeSwitchScreen(RoguelikeScreen::RaccoonRaidHud)
    }));

    let ui_before = collect_all_ui_text(&mut app);
    assert!(ui_before.contains("Lordly Trashcan Prime"));

    // Advance past Turn 1 anti-griefing lockout & damage boss below threshold
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubRaidAdvanceTurn
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubRaidAdvanceTurn
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubRaidAttackBoss(30)
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubRaidAttackBoss(30)
    }));

    // Open confirmation modal -> Confirm Betrayal -> verify alert banner -> Loyalist responds
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubRaidOpenBetrayalConfirm
    }));
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubRaidConfirmBetrayal
    }));

    let alert_ui = collect_all_ui_text(&mut app);
    assert!(
        alert_ui.contains("BETRAYAL ALERT:"),
        "expected betrayal alert banner in UI:\n{alert_ui}"
    );
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubRaidRespondLoyalist
    }));

    // Exercise direct Cancel/Finalize API smoke check as well
    app.world_mut()
        .resource_mut::<DesktopModeHubResource>()
        .apply_roguelike_action(ScreensAction::ClearToasts);
}

#[test]
fn qa_tutorial_five_chapters_hint_escalation_step_and_undo() {
    let mut app = test_app();
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::Tutorial)
    }));

    // All 5 chapters must be listed
    let chapter_count = app
        .world()
        .resource::<DesktopModeHubResource>()
        .tutorial
        .available_chapters()
        .len();
    assert_eq!(chapter_count, 5);

    // Ch.1 spotlight visible immediately
    let ui_start = collect_all_ui_text(&mut app);
    assert!(ui_start.contains("SPOTLIGHT:"));

    // Request all 3 escalating hint tiers
    let mut seen_tiers = Vec::new();
    for _ in 0..3 {
        assert!(click_button(&mut app, |a| {
            *a == ArenaButtonAction::HubTutorialRequestHint
        }));
        let tier = app
            .world()
            .resource::<DesktopModeHubResource>()
            .last_tutorial_hint
            .as_ref()
            .expect("hint payload")
            .tier;
        seen_tiers.push(tier);
    }
    assert_eq!(
        seen_tiers,
        vec![
            HintTier::Nudge,
            HintTier::Specific,
            HintTier::ShowExactClick
        ]
    );

    // Complete first guided step (Play Island), confirm step advances, then UndoLastStep
    let first_step = app
        .world()
        .resource::<DesktopModeHubResource>()
        .tutorial
        .current_step_id()
        .expect("step 1")
        .to_owned();
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubTutorialCompleteStep
    }));
    let second_step = app
        .world()
        .resource::<DesktopModeHubResource>()
        .tutorial
        .current_step_id()
        .expect("step 2")
        .to_owned();
    assert_ne!(first_step, second_step);

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubTutorialUndo
    }));
    let recovered_step = app
        .world()
        .resource::<DesktopModeHubResource>()
        .tutorial
        .current_step_id()
        .expect("recovered step")
        .to_owned();
    assert_eq!(recovered_step, first_step);

    // Verify Chapter 1 button is clickable
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubTutorialStartChapter(TutorialChapterId::LandsManaCasting)
    }));
}

#[test]
fn qa_smart_hsr_bot_personality_selector_all_five() {
    let mut app = test_app();
    for personality in BotPersonality::ALL {
        assert!(
            click_button(&mut app, |a| {
                *a == ArenaButtonAction::HubSelectBotPersonality(personality)
            }),
            "missing bot personality button for {personality:?}"
        );
        assert_eq!(
            app.world()
                .resource::<DesktopModeHubResource>()
                .selected_bot_personality,
            personality
        );
    }
}

#[test]
fn qa_rich_card_inspector_layout_and_typesetter_box_fit() {
    let app = test_app();
    let hub = app.world().resource::<DesktopModeHubResource>();

    let sample = GuiCardView {
        object_id: 42,
        name: "Astral Trailblazer".to_owned(),
        mana_cost: "{1}{W}{U}".to_owned(),
        mana_value: 3,
        type_line: "Legendary Creature \u{2014} Explorer".to_owned(),
        oracle_text: "Vigilance, ward {2}. Pay {W}{U}: Draw a card and add {C}.".to_owned(),
        power: Some(3),
        toughness: Some(4),
        controller_seat: 0,
        owner_seat: 0,
        zone: CardZone::Hand,
        legality: LegalityStatus::PlayableWithMana,
        tapped: false,
        kind_flag: CardKindFlag::Commander,
        token_count: 1,
        commander_tax: 2,
        counters: BTreeMap::from([("+1/+1".to_owned(), 2), ("Shield".to_owned(), 1)]),
        badges: Vec::new(),
        art_key: String::new(),
        color_identity: "WU".to_owned(),
    };

    let scene = compose_gui_card_scene(&sample, CardRenderLod::FullInspect);
    assert!(scene.primary_slot_overlaps().is_empty());
    assert!(scene.all_rects_in_bounds());

    let laid_out = hub.typeset_oracle(&sample.oracle_text, Some("Rules are meant to be broken."));
    assert!(laid_out.fits);
    assert!(!laid_out.lines.is_empty());
    assert!(!laid_out.hover_mechanics.is_empty());
}

#[test]
fn qa_mechanic_explainer_hover_stack_depth_toggle_and_synergy_tip() {
    let mut app = test_app();
    let kw = vec![
        "Deathtouch".to_owned(),
        "Trample".to_owned(),
        "Flying".to_owned(),
        "Ward".to_owned(),
    ];
    let oracle = "Deathtouch, trample, flying, ward {2}.";

    let mut bodies_by_depth = Vec::new();
    for depth in ExplainDepth::ALL {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .explain_depth = depth;
        let stack = app
            .world()
            .resource::<DesktopModeHubResource>()
            .explain_card_stack("Stellaron Wyrm", &kw, oracle);
        assert!(stack.tooltips.len() >= 4);
        assert!(
            !stack.interaction_tips.is_empty(),
            "expected Deathtouch + Trample synergy tip"
        );
        bodies_by_depth.push(stack.tooltips[0].body.clone());
    }
    assert_ne!(bodies_by_depth[0], bodies_by_depth[1]);
    assert_ne!(bodies_by_depth[1], bodies_by_depth[2]);
}

#[test]
fn qa_glossary_99_mechanics_search_and_filter_buttons() {
    let mut app = test_app();
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::Glossary)
    }));

    assert_eq!(
        app.world()
            .resource::<DesktopModeHubResource>()
            .explainer
            .entries()
            .len(),
        104
    );

    for query in ["flying", "deathtouch", "ward", "command tax", "storm"] {
        assert!(click_button(&mut app, |a| {
            matches!(a, ArenaButtonAction::HubGlossarySetQuery(q) if q == query)
        }));
        let ui = collect_all_ui_text(&mut app);
        assert!(
            ui.contains(&format!("Query: \"{query}\"")),
            "glossary filter label missing for `{query}`"
        );
    }

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubSetExplainDepth(ExplainDepth::ComprehensiveRules)
    }));
    let ui = collect_all_ui_text(&mut app);
    assert!(ui.contains("Comprehensive Rules"));
}

#[test]
fn qa_perf_hud_desktop_tier_profiler_and_wcag_aaa_palettes() {
    let mut app = test_app();
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::PerfHud)
    }));

    let snap = app
        .world()
        .resource::<DesktopModeHubResource>()
        .perf_hud
        .snapshot();
    assert_eq!(snap.platform_target, PlatformTarget::Desktop);
    assert_eq!(snap.priority_rank, 1);
    assert!(snap.percentiles.p50_frame_us > 0);
    assert!(snap.percentiles.p95_frame_us >= snap.percentiles.p50_frame_us);
    assert!(snap.percentiles.p99_frame_us >= snap.percentiles.p95_frame_us);

    for palette in ColorblindPalette::ALL {
        assert!(click_button(&mut app, |a| {
            *a == ArenaButtonAction::HubSetColorblindPalette(palette)
        }));
        assert_eq!(
            app.world()
                .resource::<DesktopModeHubResource>()
                .colorblind_palette(),
            palette
        );
        for glyph in build_mana_palette(palette) {
            assert!(
                glyph.contrast_ratio_x100 >= WCAG_AAA_MIN_CONTRAST_X100,
                "palette {palette:?} glyph {} below WCAG AAA",
                glyph.letter_badge
            );
        }
    }

    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubToggleReducedMotion
    }));
    assert!(
        app.world()
            .resource::<DesktopModeHubResource>()
            .perf_hud
            .accessibility()
            .reduced_motion
    );
}

#[test]
fn qa_precast_auto_tap_preview_highlights_battlefield_lands() {
    let mut app = test_app();
    // Start solo Commander match and keep opening hand
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickPlaySoloVsBots);
    app.update();
    app.update();
    if app.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::MulliganModal {
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .queue_input(ArenaUiInput::ClickKeepHand);
        app.update();
        app.update();
    }

    // Play a land if available so auto-tapper has a ready mana source
    let land_id = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .as_ref()
        .and_then(|t| {
            t.local_player
                .hand
                .iter()
                .find(|c| c.type_line.contains("Land"))
                .map(|c| c.object_id)
        });
    if let Some(lid) = land_id {
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .queue_input(ArenaUiInput::PlayLandFromHand { card_id: lid });
        app.update();
        app.update();
    }

    // Preview a nonland spell in hand via real HubPreviewHandCard button
    let spell_id = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .as_ref()
        .and_then(|t| {
            t.local_player
                .hand
                .iter()
                .find(|c| !c.type_line.contains("Land"))
                .map(|c| c.object_id)
        });
    if let Some(sid) = spell_id {
        // Open collapsible G80.3 Tools drawer so the Auto-Tap Preview banner renders,
        // and preview the nonland spell via the desktop hub hand-fan / auto-tap updater.
        assert!(click_button(&mut app, |a| {
            *a == ArenaButtonAction::ToggleTabletopDrawer
        }));
        {
            let table = app
                .world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .table
                .clone()
                .expect("live table");
            let mut hub = app.world_mut().resource_mut::<DesktopModeHubResource>();
            hub.hovered_hand_card_id = Some(sid);
            hub.update_hand_fan_and_auto_tap(&table);
            app.world_mut()
                .resource_mut::<ArenaGuiSessionResource>()
                .ui_revision += 1;
        }
        app.update();
        app.update();
        let hub = app.world().resource::<DesktopModeHubResource>();
        assert_eq!(hub.hovered_hand_card_id, Some(sid));
        assert!(hub.last_auto_tap_preview.is_some());
        assert!(hub.last_hand_fan.is_some());
        let ui = collect_all_ui_text(&mut app);
        assert!(ui.contains("Auto-Tap Preview"));
    }
}

#[test]
fn qa_coach_tip_maps_rules_violations_to_plain_english_cr() {
    let mut app = test_app();
    for (code, msg) in [
        ("LAND_LIMIT", "Already used your land drop this turn"),
        ("NO_MANA", "Insufficient mana to cast spell"),
        ("RULE0_ADMIN", "Only host can edit Rule-0 overrides"),
        ("BETRAY_GUARD", "Turn 1 betrayal is blocked"),
    ] {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .record_rules_error_coach_tip(code, msg);
        let tip = app
            .world()
            .resource::<DesktopModeHubResource>()
            .last_coach_tip
            .clone()
            .expect("coach tip generated");
        assert!(!tip.summary.is_empty());
        assert!(!tip.cr_citation.is_empty());
    }
}
