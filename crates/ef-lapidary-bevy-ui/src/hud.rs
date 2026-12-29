//! Headless-safe ECS messages, resources, marker components, and `Update`
//! systems tying together the Lapidary Bench, Extraction Satchel HUD, Ante
//! Wager Modal, kinetic UI springs, and optional 3D mesh spawning guard.

use bevy::asset::{Assets, Handle};
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Res, ResMut};
use bevy::mesh::Mesh;
use bevy::time::Time;
use bevy_gemcut_core::PresetCut;
use bevy_kinetic_ui::{CameraChoreographer, KineticThemeStyle, MotionMode, UiSfxEvent};
use ef_lapidary_extraction::{
    BenchMintReceipt, LearnedDesignId, MasterIntaglioSchematicId, MineralSpecies, OwnedCard,
    PlayerVault, RaidLossReason, SeatId, WagerEnforcement,
};

use crate::ante::AnteWagerModalState;
use crate::bench::{
    BenchOpticsReadout, IntaglioTierPreview, LapidaryBenchState, build_bevy_gem_mesh,
    execute_bench_mint,
};
use crate::kinetic::{LapidaryKineticState, LapidarySfxCueKind, LapidaryUiSfxCue};
use crate::satchel::{ExtractionSatchelHudState, sync_satchel_hud_from_vault};

/// Marker component for a spawned Lapidary Bench UI overlay root node.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct LapidaryBenchRootNode;

/// Marker component for a spawned Extraction Satchel HUD root node.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SatchelHudRootNode;

/// Marker component for a spawned Ante Wager Modal root node.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct AnteModalRootNode;

/// Marker component for a live 3D faceted gemstone preview mesh entity.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct GemPreviewMeshEntity;

/// ECS resource wrapping the authoritative [`PlayerVault`] for headless or live play.
#[derive(Resource, Debug, Clone)]
pub struct LapidaryPlayerVault(pub PlayerVault);

impl Default for LapidaryPlayerVault {
    fn default() -> Self {
        Self(PlayerVault::new_with_starter_deck(
            "local-player",
            1,
            "Starter Anchor Deck",
            vec![(1, "starter:anchor:01".to_owned())],
        ))
    }
}

/// Optional preview mesh handle populated only when `Assets<Mesh>` is present in the app.
#[derive(Resource, Debug, Clone, Default)]
pub struct LapidaryMeshPreviewHandle {
    /// Handle to the active faceted gemstone preview mesh, if rendering assets exist.
    pub handle: Option<Handle<Mesh>>,
    /// Number of times the preview mesh has been generated or updated.
    pub rebuild_count: u64,
}

/// Action message driving the Lapidary Bench state bridge.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum BenchActionRequest {
    /// Switch the previewed mineral species (`Quartz`..=`Diamond`).
    SelectMineral(MineralSpecies),
    /// Switch the previewed facet cut preset (all 12 cuts).
    SelectCut(PresetCut),
    /// Switch the previewed intaglio carving tier.
    SelectIntaglioPreview(IntaglioTierPreview),
    /// Bind the learned design ID used when minting.
    SelectDesign(Option<LearnedDesignId>),
    /// Bind the mineral lot ID used when minting (must be secured).
    SelectLot(Option<u64>),
    /// Bind the optional Master Intaglio Schematic ID.
    SelectSchematic(Option<MasterIntaglioSchematicId>),
    /// Force a fresh `bevy-gemcut-core` optical readout update.
    RefreshPreview,
    /// Invoke the real `ef-lapidary-extraction::bench` mint button action.
    MintCard,
    /// Clear the last error banner.
    ClearError,
}

/// Outcome message emitted after processing a [`BenchActionRequest`].
#[derive(Message, Debug, Clone)]
pub enum BenchActionOutcome {
    /// Live optical readout refreshed successfully.
    PreviewUpdated(BenchOpticsReadout),
    /// Card forged and minted from a secured mineral lot.
    Minted(BenchMintReceipt),
    /// Bench validation or minting failed closed.
    Failed(String),
}

/// Action message driving Extraction Satchel transfers and raid resolution.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum SatchelActionRequest {
    /// Move an unsecured rough mineral lot into the protected safe pocket.
    MoveToSafePocket(u64),
    /// Move a protected safe-pocket lot back into the unsecured raid satchel.
    MoveToSatchel(u64),
    /// Safely extract all raid-satchel and safe-pocket lots into secured vault stash.
    ExtractAll,
    /// Trigger a raid wipe or raccoon betrayal drop.
    TriggerRaidWipe(RaidLossReason),
}

/// Action message driving the opt-in unanimous Ante Wager modal.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum AnteModalAction {
    /// Open the modal for review.
    OpenModal,
    /// Decline and close the modal without locking escrow.
    DeclineCancel,
    /// Toggle match-level ante policy enabled/disabled.
    SetPolicyEnabled(bool),
    /// Select one of the 3 enforcement modes.
    SelectEnforcement(WagerEnforcement),
    /// Toggle a seat's unanimous opt-in consent checkbox.
    SetSeatConsent {
        /// Participating seat ID.
        seat: SeatId,
        /// Explicit opt-in state.
        opted_in: bool,
    },
    /// Attempt to add a card stake (blocks `SoulboundStarter` cards).
    AddCardStake {
        /// Participating seat ID.
        seat: SeatId,
        /// Candidate card instance.
        card: OwnedCard,
    },
    /// Remove a staged card stake from a seat.
    RemoveCardStake {
        /// Participating seat ID.
        seat: SeatId,
        /// Card instance ID to remove.
        card_instance_id: u64,
    },
    /// Atomically accept and lock escrow when unanimous consent passes.
    AcceptLock,
    /// Atomically settle locked escrow to `winner`.
    SettleWinner(SeatId),
    /// Atomically collect an `EnvironmentalEnforced` toll.
    SettleEnvironmentalToll,
    /// Atomically cancel and refund a locked escrow.
    RefundEscrow,
}

/// Action message controlling kinetic UI theme, motion accessibility, and hover/open springs.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum LapidaryKineticAction {
    /// Open or close the Lapidary Bench panel.
    SetPanelOpen(bool),
    /// Set or clear the hovered control name.
    SetHoveredControl(Option<String>),
    /// Switch motion accessibility mode (`Standard` or `ReducedMotion`).
    SetMotionMode(MotionMode),
    /// Switch kinetic theme preset style.
    SetThemeStyle(KineticThemeStyle),
}

/// Processes Lapidary Bench selector, preview, and mint button messages.
pub fn process_bench_actions(
    mut requests: MessageReader<BenchActionRequest>,
    mut vault: ResMut<LapidaryPlayerVault>,
    mut bench: ResMut<LapidaryBenchState>,
    mut kinetic: ResMut<LapidaryKineticState>,
    mut outcomes: MessageWriter<BenchActionOutcome>,
) {
    for request in requests.read() {
        match request {
            BenchActionRequest::SelectMineral(species) => {
                bench.select_mineral(*species);
                kinetic.push_cue(LapidaryUiSfxCue::new(
                    LapidarySfxCueKind::BenchMineralSelect,
                    -0.1,
                    0.55,
                    format!("mineral:{}", species.slug()),
                ));
                let has_essex = vault.0.grimoire().has_essex_capable_schematic();
                if let Ok(readout) = bench.refresh_live_readout(has_essex) {
                    outcomes.write(BenchActionOutcome::PreviewUpdated(readout));
                }
            }
            BenchActionRequest::SelectCut(cut) => {
                bench.select_cut(*cut);
                kinetic.push_cue(LapidaryUiSfxCue::new(
                    LapidarySfxCueKind::BenchCutSelect,
                    0.1,
                    0.55,
                    format!("cut:{}", cut.id()),
                ));
                let has_essex = vault.0.grimoire().has_essex_capable_schematic();
                if let Ok(readout) = bench.refresh_live_readout(has_essex) {
                    outcomes.write(BenchActionOutcome::PreviewUpdated(readout));
                }
            }
            BenchActionRequest::SelectIntaglioPreview(preview) => {
                bench.select_intaglio_preview(*preview);
                kinetic.push_cue(LapidaryUiSfxCue::new(
                    LapidarySfxCueKind::BenchIntaglioPreview,
                    0.2,
                    0.6,
                    format!("intaglio:{}", preview.to_tier().slug()),
                ));
                let has_essex = vault.0.grimoire().has_essex_capable_schematic();
                if let Ok(readout) = bench.refresh_live_readout(has_essex) {
                    outcomes.write(BenchActionOutcome::PreviewUpdated(readout));
                }
            }
            BenchActionRequest::SelectDesign(id) => {
                bench.selected_design_id = *id;
            }
            BenchActionRequest::SelectLot(id) => {
                bench.selected_lot_id = *id;
            }
            BenchActionRequest::SelectSchematic(id) => {
                bench.selected_schematic_id = *id;
            }
            BenchActionRequest::RefreshPreview => {
                let has_essex = vault.0.grimoire().has_essex_capable_schematic();
                match bench.refresh_live_readout(has_essex) {
                    Ok(readout) => {
                        outcomes.write(BenchActionOutcome::PreviewUpdated(readout));
                    }
                    Err(err) => {
                        let msg = crate::sanitize_ascii_bounded(&err.to_string());
                        bench.last_error_banner = Some(msg.clone());
                        bench.last_error = Some(err);
                        outcomes.write(BenchActionOutcome::Failed(msg));
                    }
                }
            }
            BenchActionRequest::MintCard => match execute_bench_mint(&mut vault.0, &mut bench) {
                Ok(receipt) => {
                    kinetic.push_cue(LapidaryUiSfxCue::new(
                        LapidarySfxCueKind::BenchMintSuccess,
                        0.0,
                        0.9,
                        format!("mint:{}", receipt.card.base_card_id),
                    ));
                    outcomes.write(BenchActionOutcome::Minted(receipt));
                }
                Err(err) => {
                    kinetic.push_cue(LapidaryUiSfxCue::new(
                        LapidarySfxCueKind::BenchMintBlocked,
                        0.0,
                        0.85,
                        "mint_blocked",
                    ));
                    outcomes.write(BenchActionOutcome::Failed(crate::sanitize_ascii_bounded(
                        &err.to_string(),
                    )));
                }
            },
            BenchActionRequest::ClearError => {
                bench.clear_error();
            }
        }
    }
}

/// Processes Extraction Satchel transfer, extraction, and raid wipe messages.
pub fn process_satchel_actions(
    mut requests: MessageReader<SatchelActionRequest>,
    mut vault: ResMut<LapidaryPlayerVault>,
    mut hud: ResMut<ExtractionSatchelHudState>,
    mut kinetic: ResMut<LapidaryKineticState>,
) {
    for request in requests.read() {
        match request {
            SatchelActionRequest::MoveToSafePocket(lot_id) => {
                if vault.0.satchel.move_satchel_to_safe_pocket(*lot_id).is_ok() {
                    kinetic.push_cue(LapidaryUiSfxCue::new(
                        LapidarySfxCueKind::SatchelTransfer,
                        0.25,
                        0.6,
                        format!("safe_pocket_in:{lot_id}"),
                    ));
                }
            }
            SatchelActionRequest::MoveToSatchel(lot_id) => {
                if vault.0.satchel.move_safe_pocket_to_satchel(*lot_id).is_ok() {
                    kinetic.push_cue(LapidaryUiSfxCue::new(
                        LapidarySfxCueKind::SatchelTransfer,
                        -0.25,
                        0.55,
                        format!("safe_pocket_out:{lot_id}"),
                    ));
                }
            }
            SatchelActionRequest::ExtractAll => {
                let _ = vault.0.satchel.extract();
                kinetic.push_cue(LapidaryUiSfxCue::new(
                    LapidarySfxCueKind::SatchelExtract,
                    0.0,
                    0.85,
                    "extract_all",
                ));
            }
            SatchelActionRequest::TriggerRaidWipe(reason) => {
                let outcome = vault.0.handle_raid_wipe(*reason);
                hud.last_wipe_summary = Some(outcome);
                kinetic.push_cue(LapidaryUiSfxCue::new(
                    LapidarySfxCueKind::SatchelWipeAlert,
                    0.0,
                    0.95,
                    "raid_wipe",
                ));
            }
        }
    }
}

/// Processes Ante Wager modal interactions and enforces unanimous consent + soulbound blocking.
pub fn process_ante_modal_actions(
    mut requests: MessageReader<AnteModalAction>,
    mut modal: ResMut<AnteWagerModalState>,
    mut kinetic: ResMut<LapidaryKineticState>,
) {
    for request in requests.read() {
        match request {
            AnteModalAction::OpenModal => {
                modal.open_modal();
                kinetic.set_ante_modal_open(true);
                kinetic.push_cue(LapidaryUiSfxCue::new(
                    LapidarySfxCueKind::AnteModalOpen,
                    0.0,
                    0.7,
                    "ante_open",
                ));
            }
            AnteModalAction::DeclineCancel => {
                modal.decline_and_close();
                kinetic.set_ante_modal_open(false);
                kinetic.push_cue(LapidaryUiSfxCue::new(
                    LapidarySfxCueKind::AnteDeclined,
                    -0.3,
                    0.6,
                    "ante_declined",
                ));
            }
            AnteModalAction::SetPolicyEnabled(enabled) => {
                modal.set_policy_enabled(*enabled);
            }
            AnteModalAction::SelectEnforcement(enforcement) => {
                modal.select_enforcement(enforcement.clone());
                kinetic.push_cue(LapidaryUiSfxCue::new(
                    LapidarySfxCueKind::AnteEnforcementChange,
                    0.0,
                    0.5,
                    format!("ante_mode:{:?}", enforcement.kind()),
                ));
            }
            AnteModalAction::SetSeatConsent { seat, opted_in } => {
                modal.set_seat_consent(*seat, *opted_in);
                kinetic.push_cue(LapidaryUiSfxCue::new(
                    LapidarySfxCueKind::AnteConsentToggle,
                    if *opted_in { 0.2 } else { -0.2 },
                    0.55,
                    format!("ante_consent:{seat}:{}", u8::from(*opted_in)),
                ));
            }
            AnteModalAction::AddCardStake { seat, card } => {
                if modal.add_card_stake(*seat, card.clone()).is_err() {
                    kinetic.push_cue(LapidaryUiSfxCue::new(
                        LapidarySfxCueKind::AnteSoulboundBlocked,
                        0.0,
                        0.9,
                        "ante_soulbound_blocked",
                    ));
                }
            }
            AnteModalAction::RemoveCardStake {
                seat,
                card_instance_id,
            } => {
                modal.remove_card_stake(*seat, *card_instance_id);
            }
            AnteModalAction::AcceptLock => match modal.accept_and_lock() {
                Ok(_) => {
                    kinetic.set_ante_modal_open(false);
                    kinetic.push_cue(LapidaryUiSfxCue::new(
                        LapidarySfxCueKind::AnteLocked,
                        0.0,
                        0.95,
                        "ante_locked",
                    ));
                }
                Err(_) => {
                    kinetic.push_cue(LapidaryUiSfxCue::new(
                        LapidarySfxCueKind::AnteSoulboundBlocked,
                        0.0,
                        0.8,
                        "ante_lock_rejected",
                    ));
                }
            },
            AnteModalAction::SettleWinner(winner) => {
                let _ = modal.settle_winner(*winner);
            }
            AnteModalAction::SettleEnvironmentalToll => {
                let _ = modal.settle_environmental_toll();
            }
            AnteModalAction::RefundEscrow => {
                let _ = modal.refund_escrow();
            }
        }
    }
}

/// Keeps [`ExtractionSatchelHudState`] strictly synchronized with [`LapidaryPlayerVault`].
pub fn sync_extraction_satchel_hud(
    vault: Res<LapidaryPlayerVault>,
    mut hud: ResMut<ExtractionSatchelHudState>,
) {
    sync_satchel_hud_from_vault(&vault.0, &mut hud);
}

/// Advances kinetic UI springs, applies `REDUCED_MOTION` instant settles, and
/// emits structured UI SFX cues onto both `LapidaryUiSfxCue` and `UiSfxEvent`.
pub fn advance_lapidary_kinetic_motion(
    time: Option<Res<Time>>,
    mut actions: MessageReader<LapidaryKineticAction>,
    mut kinetic: ResMut<LapidaryKineticState>,
    mut choreographer: Option<ResMut<CameraChoreographer>>,
    mut cue_writer: MessageWriter<LapidaryUiSfxCue>,
    mut sfx_writer: MessageWriter<UiSfxEvent>,
) {
    for action in actions.read() {
        match action {
            LapidaryKineticAction::SetPanelOpen(open) => {
                kinetic.set_panel_open(*open);
            }
            LapidaryKineticAction::SetHoveredControl(control) => {
                kinetic.set_hovered_control(control.clone());
            }
            LapidaryKineticAction::SetMotionMode(mode) => {
                kinetic.set_motion_mode(*mode);
                if let Some(ch) = choreographer.as_mut() {
                    ch.set_motion_mode(*mode);
                }
            }
            LapidaryKineticAction::SetThemeStyle(style) => {
                kinetic.set_style(*style);
                if let Some(ch) = choreographer.as_mut() {
                    ch.set_preset(style.preset());
                }
            }
        }
    }

    let dt = time.map_or(1.0 / 60.0, |t| t.delta_secs());
    kinetic.tick(dt);

    for cue in kinetic.drain_cues() {
        sfx_writer.write(cue.to_ui_sfx_event());
        cue_writer.write(cue);
    }
}

/// Optional UI/mesh spawn guard: builds or updates the 3D faceted preview mesh
/// only when `Assets<Mesh>` is present in the Bevy `App`.
pub fn sync_gem_preview_mesh_if_available(
    mut bench: ResMut<LapidaryBenchState>,
    mut preview_handle: ResMut<LapidaryMeshPreviewHandle>,
    meshes: Option<ResMut<Assets<Mesh>>>,
) {
    let Some(mut meshes) = meshes else {
        return;
    };
    if !bench.mesh_dirty {
        return;
    }
    if let Ok(mesh) = build_bevy_gem_mesh(bench.selected_cut) {
        let handle = meshes.add(mesh);
        preview_handle.handle = Some(handle);
        preview_handle.rebuild_count = preview_handle.rebuild_count.saturating_add(1);
        bench.mesh_dirty = false;
    }
}
