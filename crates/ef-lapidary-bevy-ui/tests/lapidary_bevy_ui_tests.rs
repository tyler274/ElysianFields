//! Headless Bevy `0.20.1` integration tests for `ef-lapidary-bevy-ui`.

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::asset::Assets;
use bevy::ecs::message::Messages;
use bevy::mesh::Mesh;
use bevy_gemcut_core::PresetCut;
use bevy_kinetic_ui::{CameraChoreographer, KineticThemeStyle, MotionMode, UiSfxEvent};
use bevy_wesl_gemstone::{GemstonePermutation, IntaglioShaderMode};
use ef_lapidary_bevy_ui::{
    ALL_CUTS, ALL_MINERALS, AnteModalAction, AnteModalDecision, AnteWagerModalState,
    BenchActionOutcome, BenchActionRequest, BetrayalWarningLevel, ExtractionSatchelHudState,
    IntaglioTierPreview, LapidaryBenchState, LapidaryBevyUiPlugin, LapidaryKineticAction,
    LapidaryKineticState, LapidaryMeshPreviewHandle, LapidaryPlayerVault, LapidarySfxCueKind,
    LapidaryUiSfxCue, SatchelActionRequest, execute_bench_mint,
};
use ef_lapidary_extraction::{
    AnteError, AscendancyGrade, BenchMintError, EscrowState, IntaglioTier, LearnedDesignId,
    LearnedDesignRecord, MasterIntaglioSchematicId, MasterIntaglioSchematicRecord, MaterialTier,
    MineralGrade, MineralSpecies, OpticalMetricsBps, OwnedCard, RaidLossReason, RoughMineralLot,
    WagerEnforcement, WagerEnforcementKind,
};

fn build_headless_app(style: KineticThemeStyle, motion_mode: MotionMode) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(LapidaryBevyUiPlugin {
        style,
        motion_mode,
        initial_panel_open: true,
    });
    app
}

fn read_bench_outcomes(app: &mut App) -> Vec<BenchActionOutcome> {
    let messages = app
        .world_mut()
        .resource_mut::<Messages<BenchActionOutcome>>();
    let mut cursor = messages.get_cursor();
    cursor.read(&messages).cloned().collect()
}

fn read_sfx_cues(app: &mut App) -> Vec<LapidaryUiSfxCue> {
    let messages = app.world_mut().resource_mut::<Messages<LapidaryUiSfxCue>>();
    let mut cursor = messages.get_cursor();
    cursor.read(&messages).cloned().collect()
}

fn read_kinetic_sfx(app: &mut App) -> Vec<UiSfxEvent> {
    let messages = app.world_mut().resource_mut::<Messages<UiSfxEvent>>();
    let mut cursor = messages.get_cursor();
    cursor.read(&messages).copied().collect()
}

fn seed_design_and_secured_diamond(app: &mut App) -> (LearnedDesignId, u64) {
    let design_id = LearnedDesignId(42);
    let lot_id = 7001;
    let mut vault = app.world_mut().resource_mut::<LapidaryPlayerVault>();
    assert!(vault.0.learn_design(LearnedDesignRecord::new(
        design_id,
        "Round Brilliant",
        8,
        MaterialTier::Relic,
        1,
    )));
    vault.0.satchel.deposit_secured(RoughMineralLot::new(
        lot_id,
        MineralSpecies::Diamond,
        MineralGrade::Imperial,
        520,
        "prism-vault",
    ));
    (design_id, lot_id)
}

#[test]
fn plugin_registers_headless_without_mesh_assets_and_spawns_mesh_when_present() {
    let mut app = build_headless_app(KineticThemeStyle::StickerOrbit, MotionMode::Standard);
    assert!(app.world().contains_resource::<LapidaryBenchState>());
    assert!(app.world().contains_resource::<ExtractionSatchelHudState>());
    assert!(app.world().contains_resource::<AnteWagerModalState>());
    assert!(app.world().contains_resource::<LapidaryKineticState>());
    assert!(app.world().contains_resource::<LapidaryMeshPreviewHandle>());
    assert!(app.world().contains_resource::<CameraChoreographer>());
    assert!(!app.world().contains_resource::<Assets<Mesh>>());

    // Update cleanly under MinimalPlugins with no Assets<Mesh>.
    app.update();
    let preview = app.world().resource::<LapidaryMeshPreviewHandle>();
    assert!(preview.handle.is_none());
    assert_eq!(preview.rebuild_count, 0);

    // Optional mesh spawn guard activates once Assets<Mesh> is present.
    app.init_resource::<Assets<Mesh>>();
    app.update();
    let preview_handle = app
        .world()
        .resource::<LapidaryMeshPreviewHandle>()
        .handle
        .clone()
        .expect("mesh handle must be created once Assets<Mesh> exists");
    assert_eq!(
        app.world()
            .resource::<LapidaryMeshPreviewHandle>()
            .rebuild_count,
        1
    );
    let meshes = app.world().resource::<Assets<Mesh>>();
    let mesh = meshes.get(&preview_handle).expect("mesh asset must exist");
    assert!(mesh.count_vertices() > 0);
}

#[test]
fn mineral_selector_diamond_scores_above_quartz_and_all_12_cuts_work() {
    assert_eq!(ALL_MINERALS.len(), 12);
    assert_eq!(ALL_MINERALS[0], MineralSpecies::Quartz);
    assert_eq!(ALL_MINERALS[11], MineralSpecies::Diamond);
    assert_eq!(ALL_CUTS.len(), 12);

    let mut app = build_headless_app(KineticThemeStyle::StickerOrbit, MotionMode::Standard);
    {
        let mut bench = app.world_mut().resource_mut::<LapidaryBenchState>();
        bench.preview_material_grade = MineralGrade::Fine;
        bench.preview_carat_centi = 300;
    }

    // Quartz preview via message channel.
    app.world_mut()
        .write_message(BenchActionRequest::SelectMineral(MineralSpecies::Quartz));
    app.update();
    let quartz_readout = app
        .world()
        .resource::<LapidaryBenchState>()
        .live_readout
        .clone()
        .expect("quartz readout should be populated");

    // Diamond preview via message channel.
    app.world_mut()
        .write_message(BenchActionRequest::SelectMineral(MineralSpecies::Diamond));
    app.update();
    let diamond_readout = app
        .world()
        .resource::<LapidaryBenchState>()
        .live_readout
        .clone()
        .expect("diamond readout should be populated");

    assert!(diamond_readout.rays_traced > 0);
    assert!(quartz_readout.rays_traced > 0);
    assert!(
        diamond_readout.fire_bps > quartz_readout.fire_bps,
        "diamond fire ({}) must exceed quartz fire ({})",
        diamond_readout.fire_bps,
        quartz_readout.fire_bps
    );
    assert!(
        diamond_readout.score_bps > quartz_readout.score_bps,
        "diamond UI score_bps ({}) must exceed quartz UI score_bps ({})",
        diamond_readout.score_bps,
        quartz_readout.score_bps
    );

    // Confirm all 12 cuts parse, build, and refresh readouts cleanly.
    for cut in ALL_CUTS {
        let mut bench = app.world_mut().resource_mut::<LapidaryBenchState>();
        bench.select_cut(cut);
        let readout = bench
            .refresh_live_readout(false)
            .expect("all 12 built-in cuts must evaluate cleanly");
        assert!(readout.facet_count > 0);
        assert!(readout.rays_traced > 0);
        assert!(readout.mesh_volume_mm3 > 0.0);
    }
}

#[test]
fn lapidary_bench_mint_happy_path_and_fail_closed_guards() {
    let mut app = build_headless_app(KineticThemeStyle::PunkCutout, MotionMode::Standard);
    let (design_id, secured_lot_id) = seed_design_and_secured_diamond(&mut app);

    // 1. Fail-closed: unlearned design.
    {
        let mut bench = app.world_mut().resource_mut::<LapidaryBenchState>();
        bench.select_mineral(MineralSpecies::Diamond);
        bench.select_cut(PresetCut::RoundBrilliant);
        bench.selected_design_id = Some(LearnedDesignId(999));
        bench.selected_lot_id = Some(secured_lot_id);
    }
    app.world_mut().write_message(BenchActionRequest::MintCard);
    app.update();
    assert!(matches!(
        app.world().resource::<LapidaryBenchState>().last_error,
        Some(BenchMintError::DesignNotLearned { .. })
    ));
    assert!(
        app.world()
            .resource::<LapidaryBenchState>()
            .last_error_banner
            .is_some()
    );

    // 2. Fail-closed: unsecured mineral in raid satchel.
    let raid_lot_id = 8001;
    let pocket_lot_id = 8002;
    {
        let mut vault = app.world_mut().resource_mut::<LapidaryPlayerVault>();
        vault.0.satchel.loot_to_satchel(RoughMineralLot::new(
            raid_lot_id,
            MineralSpecies::Diamond,
            MineralGrade::Fine,
            250,
            "rift-zone",
        ));
        vault.0.satchel.loot_to_satchel(RoughMineralLot::new(
            pocket_lot_id,
            MineralSpecies::Diamond,
            MineralGrade::Fine,
            250,
            "rift-zone",
        ));
        vault
            .0
            .satchel
            .move_satchel_to_safe_pocket(pocket_lot_id)
            .expect("safe pocket accepts lot");
    }
    {
        let mut bench = app.world_mut().resource_mut::<LapidaryBenchState>();
        bench.selected_design_id = Some(design_id);
        bench.selected_lot_id = Some(raid_lot_id);
    }
    app.world_mut().write_message(BenchActionRequest::MintCard);
    app.update();
    assert!(matches!(
        app.world().resource::<LapidaryBenchState>().last_error,
        Some(BenchMintError::MineralUnsecured { lot_id }) if lot_id == raid_lot_id
    ));

    // 3. Fail-closed: mineral still in safe pocket (not extracted to secured stash).
    {
        let mut bench = app.world_mut().resource_mut::<LapidaryBenchState>();
        bench.selected_lot_id = Some(pocket_lot_id);
    }
    app.world_mut().write_message(BenchActionRequest::MintCard);
    app.update();
    assert!(matches!(
        app.world().resource::<LapidaryBenchState>().last_error,
        Some(BenchMintError::MineralUnsecured { lot_id }) if lot_id == pocket_lot_id
    ));

    // 4. Fail-closed: Essex Crystal Masterwork without master schematic.
    {
        let mut bench = app.world_mut().resource_mut::<LapidaryBenchState>();
        bench.selected_lot_id = Some(secured_lot_id);
        bench.select_intaglio_preview(IntaglioTierPreview::EssexCrystalMasterwork);
        bench.selected_schematic_id = None;
    }
    app.world_mut().write_message(BenchActionRequest::MintCard);
    app.update();
    assert!(matches!(
        app.world().resource::<LapidaryBenchState>().last_error,
        Some(BenchMintError::MasterSchematicRequired)
    ));

    // 5. Happy path: learn master schematic and mint secured diamond.
    let schematic_id = MasterIntaglioSchematicId(501);
    {
        let mut vault = app.world_mut().resource_mut::<LapidaryPlayerVault>();
        assert!(
            vault
                .0
                .learn_intaglio_schematic(MasterIntaglioSchematicRecord::new(
                    schematic_id,
                    "Sovereign Crest",
                    "sovereign",
                    AscendancyGrade::Flawless,
                    true,
                    2,
                ))
        );
    }
    {
        let mut bench = app.world_mut().resource_mut::<LapidaryBenchState>();
        bench.selected_schematic_id = Some(schematic_id);
    }
    app.world_mut().write_message(BenchActionRequest::MintCard);
    app.update();

    let outcomes = read_bench_outcomes(&mut app);
    let minted = outcomes.into_iter().find_map(|o| match o {
        BenchActionOutcome::Minted(receipt) => Some(receipt),
        BenchActionOutcome::PreviewUpdated(_) | BenchActionOutcome::Failed(_) => None,
    });
    let receipt = minted.expect("happy-path bench mint must succeed");
    assert!(receipt.mineral_consumed);
    assert!(receipt.design_preserved);
    assert!(receipt.intaglio_evaluation.is_some());
    assert!(
        app.world()
            .resource::<LapidaryPlayerVault>()
            .0
            .grimoire()
            .contains(design_id)
    );
    assert!(
        app.world()
            .resource::<LapidaryBenchState>()
            .last_error
            .is_none()
    );

    let cues = read_sfx_cues(&mut app);
    assert!(
        cues.iter()
            .any(|c| c.cue_kind == LapidarySfxCueKind::BenchMintSuccess)
    );
    assert!(
        cues.iter()
            .any(|c| c.cue_kind == LapidarySfxCueKind::BenchMintBlocked)
    );
}

#[test]
fn intaglio_tier_preview_badges_and_wesl_modes_map_cleanly() {
    let cases = [
        (
            IntaglioTier::None,
            IntaglioTierPreview::None,
            "STANDARD FACETED",
            IntaglioShaderMode::None,
            GemstonePermutation::DesktopHdr,
            false,
            false,
        ),
        (
            IntaglioTier::FrontSignetIntaglio,
            IntaglioTierPreview::FrontSignet,
            "FRONT SIGNET INTAGLIO",
            IntaglioShaderMode::Front,
            GemstonePermutation::IntaglioFront,
            false,
            false,
        ),
        (
            IntaglioTier::ReverseCharacterIntaglio,
            IntaglioTierPreview::ReverseCharacter,
            "REVERSE CHARACTER INTAGLIO",
            IntaglioShaderMode::Reverse,
            GemstonePermutation::ReverseIntaglioHdr,
            true,
            false,
        ),
        (
            IntaglioTier::EssexCrystalMasterwork,
            IntaglioTierPreview::EssexCrystalMasterwork,
            "ESSEX CRYSTAL MASTERWORK",
            IntaglioShaderMode::EssexCrystal,
            GemstonePermutation::EssexCrystalFull,
            true,
            true,
        ),
    ];

    for (tier, preview, badge, shader_mode, perm, is_reverse, req_schematic) in cases {
        assert_eq!(IntaglioTierPreview::from_tier(tier), preview);
        assert_eq!(preview.to_tier(), tier);
        assert_eq!(preview.badge_label(), badge);
        assert_eq!(preview.to_shader_mode(), shader_mode);
        assert_eq!(preview.to_wesl_permutation(), perm);
        assert_eq!(preview.is_reverse_carved(), is_reverse);
        assert_eq!(preview.requires_master_schematic(), req_schematic);
    }

    // Check high-optics Flawless maps to Essex only when schematic is held.
    let peak = OpticalMetricsBps::new(9_400, 9_300, 9_000, 9_100, 200);
    assert_eq!(
        IntaglioTierPreview::from_tier(IntaglioTier::from_ascendancy(
            AscendancyGrade::Flawless,
            false,
            peak
        )),
        IntaglioTierPreview::ReverseCharacter
    );
    assert_eq!(
        IntaglioTierPreview::from_tier(IntaglioTier::from_ascendancy(
            AscendancyGrade::Flawless,
            true,
            peak
        )),
        IntaglioTierPreview::EssexCrystalMasterwork
    );
}

#[test]
fn extraction_satchel_hud_tracks_secured_unsecured_safe_pocket_and_wipe_survival() {
    let mut app = build_headless_app(KineticThemeStyle::PainterlySerif, MotionMode::Standard);
    let (design_id, _secured_lot) = seed_design_and_secured_diamond(&mut app);

    {
        let mut vault = app.world_mut().resource_mut::<LapidaryPlayerVault>();
        vault.0.satchel.loot_to_satchel(RoughMineralLot::new(
            201,
            MineralSpecies::Quartz,
            MineralGrade::Standard,
            150,
            "sector-alpha",
        ));
        vault.0.satchel.loot_to_satchel(RoughMineralLot::new(
            202,
            MineralSpecies::Emerald,
            MineralGrade::Specimen,
            310,
            "sector-beta",
        ));
    }
    app.update();

    let hud_before = app.world().resource::<ExtractionSatchelHudState>().clone();
    assert_eq!(hud_before.secured_vault_slots.len(), 1);
    assert_eq!(hud_before.unsecured_satchel_slots.len(), 2);
    assert_eq!(hud_before.safe_pocket_used, 0);
    assert_eq!(hud_before.safe_pocket_capacity, 2);
    assert!(hud_before.raccoon_betrayal_warning);
    assert_eq!(
        hud_before.betrayal_warning_level,
        BetrayalWarningLevel::Critical
    );
    assert!(hud_before.betrayal_warning_badge.is_some());
    assert_eq!(hud_before.permanent_grimoire_design_count, 1);
    assert!(hud_before.soulbound_floor_intact);
    assert!(hud_before.legal_starter_deck_count >= 1);

    // Move the Specimen emerald into the safe pocket.
    app.world_mut()
        .write_message(SatchelActionRequest::MoveToSafePocket(202));
    app.update();
    let hud_pocket = app.world().resource::<ExtractionSatchelHudState>().clone();
    assert_eq!(hud_pocket.safe_pocket_used, 1);
    assert_eq!(hud_pocket.safe_pocket_badge, "SAFE POCKET 1/2");
    assert_eq!(hud_pocket.unsecured_satchel_slots.len(), 1);
    assert_eq!(
        hud_pocket.betrayal_warning_level,
        BetrayalWarningLevel::Elevated
    );

    // Trigger raccoon betrayal wipe: drops ONLY unsecured lot 201.
    app.world_mut()
        .write_message(SatchelActionRequest::TriggerRaidWipe(
            RaidLossReason::RaccoonBetrayal,
        ));
    app.update();

    let hud_after = app.world().resource::<ExtractionSatchelHudState>().clone();
    assert_eq!(hud_after.unsecured_satchel_slots.len(), 0);
    assert!(!hud_after.raccoon_betrayal_warning);
    assert!(hud_after.betrayal_warning_badge.is_none());
    assert_eq!(hud_after.safe_pocket_used, 1);
    assert_eq!(hud_after.secured_vault_slots.len(), 1);
    assert_eq!(hud_after.permanent_grimoire_design_count, 1);
    assert!(hud_after.soulbound_floor_intact);
    assert!(hud_after.legal_starter_deck_count >= 1);

    let wipe = hud_after
        .last_wipe_summary
        .expect("wipe outcome should be recorded");
    assert_eq!(wipe.dropped_minerals.len(), 1);
    assert_eq!(wipe.dropped_minerals[0].id, 201);
    assert_eq!(wipe.preserved_safe_pocket_count, 1);
    assert_eq!(wipe.preserved_secured_count, 1);
    assert_eq!(wipe.preserved_design_count, 1);
    assert!(
        app.world()
            .resource::<LapidaryPlayerVault>()
            .0
            .grimoire()
            .contains(design_id)
    );
}

#[test]
fn ante_modal_defaults_disabled_blocks_soulbound_and_requires_unanimous_consent() {
    let mut app = build_headless_app(KineticThemeStyle::StickerOrbit, MotionMode::Standard);

    // Verify safe default state.
    {
        let modal = app.world().resource::<AnteWagerModalState>();
        assert!(!modal.open);
        assert!(!modal.policy.enabled);
        assert_eq!(modal.decision, AnteModalDecision::Idle);
        assert!(!modal.unanimous_ready);
        assert_eq!(AnteWagerModalState::ALL_ENFORCEMENT_KINDS.len(), 3);
    }

    // Open modal while disabled -> accept must fail closed with ANTE_DISABLED.
    app.world_mut().write_message(AnteModalAction::OpenModal);
    app.world_mut().write_message(AnteModalAction::AcceptLock);
    app.update();
    {
        let modal = app.world().resource::<AnteWagerModalState>();
        let banner = modal
            .error_banner
            .as_ref()
            .expect("disabled banner must appear");
        assert_eq!(banner.code, "ANTE_DISABLED");
        assert!(modal.escrow.is_none());
    }

    // Enable policy and test all 3 enforcement modes.
    app.world_mut()
        .write_message(AnteModalAction::SetPolicyEnabled(true));
    let soulbound_card = OwnedCard::soulbound_starter(10, "starter:anchor:01", 1);
    let tradable_a = OwnedCard::earned_tradable(50, "earned:blade:01");
    let tradable_b = OwnedCard::earned_tradable(51, "earned:shield:01");

    // Attempt to stake SoulboundStarter -> blocked with explicit error banner.
    app.world_mut()
        .write_message(AnteModalAction::AddCardStake {
            seat: 0,
            card: soulbound_card,
        });
    app.update();
    {
        let modal = app.world().resource::<AnteWagerModalState>();
        assert_eq!(modal.soulbound_blocked_count, 1);
        let banner = modal.error_banner.as_ref().expect("soulbound error banner");
        assert!(banner.blocks_soulbound);
        assert_eq!(banner.code, "SOULBOUND_STARTER_BLOCKED");
        assert!(modal.seats[&0].staked_cards.is_empty());
    }

    // Stage tradable cards and verify non-unanimous consent is rejected.
    app.world_mut()
        .write_message(AnteModalAction::AddCardStake {
            seat: 0,
            card: tradable_a,
        });
    app.world_mut()
        .write_message(AnteModalAction::AddCardStake {
            seat: 1,
            card: tradable_b,
        });
    app.world_mut()
        .write_message(AnteModalAction::SetSeatConsent {
            seat: 0,
            opted_in: true,
        });
    app.world_mut()
        .write_message(AnteModalAction::SetSeatConsent {
            seat: 1,
            opted_in: false,
        });
    app.world_mut().write_message(AnteModalAction::AcceptLock);
    app.update();
    {
        let modal = app.world().resource::<AnteWagerModalState>();
        assert!(!modal.unanimous_ready);
        let banner = modal.error_banner.as_ref().expect("consent error banner");
        assert_eq!(banner.code, "NON_UNANIMOUS_CONSENT");
        assert!(modal.escrow.is_none());
    }

    // Test NPC-enforced broker mode with unanimous consent -> atomic lock succeeds.
    app.world_mut()
        .write_message(AnteModalAction::SelectEnforcement(
            WagerEnforcement::NpcEnforced {
                broker_id: "merchant-guild".to_owned(),
                fee_bps: 250,
            },
        ));
    app.world_mut()
        .write_message(AnteModalAction::SetSeatConsent {
            seat: 1,
            opted_in: true,
        });
    app.world_mut().write_message(AnteModalAction::AcceptLock);
    app.update();
    {
        let modal = app.world().resource::<AnteWagerModalState>();
        assert!(!modal.open);
        assert_eq!(modal.decision, AnteModalDecision::AcceptedLocked);
        let escrow = modal.escrow.as_ref().expect("escrow must be locked");
        assert_eq!(escrow.state(), EscrowState::Locked);
        assert_eq!(
            escrow.enforcement().kind(),
            WagerEnforcementKind::NpcEnforced
        );
    }

    // Settle winner once; second settle must fail closed with AlreadySettled.
    {
        let mut modal = app.world_mut().resource_mut::<AnteWagerModalState>();
        let ledger = modal.settle_winner(0).expect("winner settle succeeds");
        assert_eq!(ledger.broker_fee_bps, 250);
        assert_eq!(ledger.total_cards_transferred, 1);
        assert_eq!(
            modal.settle_winner(1),
            Err(AnteError::AlreadySettled { proposal_id: 1 })
        );
    }

    // Verify EnvironmentalEnforced mode + decline transition on a fresh modal state.
    let mut env_modal = AnteWagerModalState::default();
    env_modal.open_modal();
    env_modal.set_policy_enabled(true);
    env_modal.select_enforcement(WagerEnforcement::EnvironmentalEnforced {
        hazard_id: "astral-rift".to_owned(),
        toll_label: "1 Earned Card".to_owned(),
    });
    assert_eq!(env_modal.min_wagering_seats, 1);
    env_modal.decline_and_close();
    assert!(!env_modal.open);
    assert_eq!(env_modal.decision, AnteModalDecision::DeclinedClosed);
    assert!(env_modal.escrow.is_none());
}

#[test]
fn reduced_motion_snaps_springs_instantly_and_emits_structured_sfx() {
    let mut app = build_headless_app(KineticThemeStyle::StickerOrbit, MotionMode::ReducedMotion);

    // Toggle panel closed, open ante modal, and hover a button.
    app.world_mut()
        .write_message(LapidaryKineticAction::SetPanelOpen(false));
    app.world_mut()
        .write_message(LapidaryKineticAction::SetHoveredControl(Some(
            "mint_button".to_owned(),
        )));
    app.world_mut().write_message(AnteModalAction::OpenModal);
    app.update();

    let kinetic = app.world().resource::<LapidaryKineticState>();
    assert_eq!(kinetic.last_step_ms, 0.0);
    assert_eq!(kinetic.open_spring.value, 0.0);
    assert_eq!(kinetic.hover_spring.value, 1.0);
    assert_eq!(kinetic.ante_modal_spring.value, 1.0);
    assert!(kinetic.all_springs_settled());
    assert_eq!(
        app.world().resource::<CameraChoreographer>().motion_mode,
        MotionMode::ReducedMotion
    );

    let cues = read_sfx_cues(&mut app);
    assert!(
        cues.iter()
            .any(|c| c.cue_kind == LapidarySfxCueKind::KineticPanelToggle)
    );
    assert!(
        cues.iter()
            .any(|c| c.cue_kind == LapidarySfxCueKind::KineticHover)
    );
    assert!(
        cues.iter()
            .any(|c| c.cue_kind == LapidarySfxCueKind::AnteModalOpen)
    );

    let upstream_sfx = read_kinetic_sfx(&mut app);
    assert!(!upstream_sfx.is_empty());
    assert!(upstream_sfx.iter().all(UiSfxEvent::is_valid));
}

#[test]
fn direct_execute_bench_mint_fails_cleanly_without_lot_or_design() {
    let app = build_headless_app(KineticThemeStyle::StickerOrbit, MotionMode::Standard);
    let mut vault = app.world().resource::<LapidaryPlayerVault>().0.clone();
    let mut bench = app.world().resource::<LapidaryBenchState>().clone();
    let err = execute_bench_mint(&mut vault, &mut bench).expect_err("must fail without design");
    assert!(matches!(err, BenchMintError::DesignNotLearned { .. }));
    assert!(bench.last_error_banner.is_some());
}
