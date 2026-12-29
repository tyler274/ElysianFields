//! Extraction Satchel HUD view model exposing secured vault slots, unsecured
//! in-raid satchel slots, safe-pocket capacity, raccoon betrayal drop warnings,
//! permanent grimoire counts, and the soulbound unlosable starter floor badge.

use bevy::ecs::resource::Resource;
use ef_lapidary_extraction::{
    MineralGrade, MineralSpecies, PlayerVault, RoughMineralLot, WipeOutcome,
};
use serde::{Deserialize, Serialize};

/// Severity of the raccoon betrayal / wipe drop warning badge.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum BetrayalWarningLevel {
    /// Zero unsecured rough mineral lots are currently at risk.
    #[default]
    None,
    /// One or two unsecured rough mineral lots would drop on raid wipe.
    Elevated,
    /// Three or more unsecured rough lots (or a Specimen/Imperial lot) would drop.
    Critical,
}

/// UI row representing a single rough mineral lot inside the satchel HUD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SatchelSlotView {
    /// Unique mineral lot identifier.
    pub lot_id: u64,
    /// Mineral species.
    pub species: MineralSpecies,
    /// Rough mineral grade.
    pub grade: MineralGrade,
    /// Carat weight in hundredths of a carat (`100` = `1.00 ct`).
    pub carat_centi: u32,
    /// Raid or zone where the lot was recovered.
    pub origin_zone: String,
    /// Container classification (`"secured_vault"`, `"safe_pocket"`, or `"unsecured_satchel"`).
    pub container_label: String,
    /// `true` when this slot drops on raid wipe or raccoon betrayal.
    pub at_risk_on_wipe: bool,
    /// `true` when this slot may be consumed immediately at the Lapidary Bench.
    pub forge_eligible: bool,
}

impl SatchelSlotView {
    fn from_lot(
        lot: &RoughMineralLot,
        container_label: &'static str,
        at_risk: bool,
        forge_ok: bool,
    ) -> Self {
        Self {
            lot_id: lot.id,
            species: lot.species,
            grade: lot.grade,
            carat_centi: lot.carat_centi,
            origin_zone: lot.origin_zone.clone(),
            container_label: container_label.to_owned(),
            at_risk_on_wipe: at_risk,
            forge_eligible: forge_ok,
        }
    }
}

/// Headless-safe ECS resource representing the Extraction Satchel HUD snapshot.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractionSatchelHudState {
    /// Safely extracted lots eligible for forging at the Lapidary Bench.
    pub secured_vault_slots: Vec<SatchelSlotView>,
    /// Unsecured in-raid lots lost on raid wipe or raccoon betrayal.
    pub unsecured_satchel_slots: Vec<SatchelSlotView>,
    /// Protected safe-pocket lots that survive wipes until extracted.
    pub safe_pocket_slots: Vec<SatchelSlotView>,
    /// Occupied safe-pocket slot count.
    pub safe_pocket_used: usize,
    /// Configured safe-pocket slot capacity (`<= 4`).
    pub safe_pocket_capacity: usize,
    /// Remaining open safe-pocket slots.
    pub safe_pocket_remaining: usize,
    /// Short badge label summarizing safe-pocket usage.
    pub safe_pocket_badge: String,
    /// `true` when at least one unsecured rough mineral is at risk of betrayal drop.
    pub raccoon_betrayal_warning: bool,
    /// Risk tier for the betrayal warning badge.
    pub betrayal_warning_level: BetrayalWarningLevel,
    /// Explicit warning banner text emitted when unsecured loot is at risk.
    pub betrayal_warning_badge: Option<String>,
    /// Number of permanently learned lapidary designs (never lost on wipe).
    pub permanent_grimoire_design_count: usize,
    /// Number of permanently learned Master Intaglio Schematics (never lost on wipe).
    pub permanent_grimoire_schematic_count: usize,
    /// Short badge label for the permanent grimoire counter.
    pub grimoire_badge: String,
    /// Count of soulbound starter card instances protected from loss.
    pub soulbound_starter_card_count: usize,
    /// Count of complete legal starter decks (guaranteed `>= 1`).
    pub legal_starter_deck_count: usize,
    /// `true` when `legal_starter_deck_count >= 1`.
    pub soulbound_floor_intact: bool,
    /// Short badge label confirming the unlosable starter floor.
    pub soulbound_floor_badge: String,
    /// Summary of the most recent resolved raid wipe, if any.
    pub last_wipe_summary: Option<WipeOutcome>,
}

/// Synchronizes `hud` deterministically from the authoritative [`PlayerVault`].
pub fn sync_satchel_hud_from_vault(vault: &PlayerVault, hud: &mut ExtractionSatchelHudState) {
    hud.secured_vault_slots = vault
        .satchel
        .secured_stash()
        .iter()
        .map(|lot| SatchelSlotView::from_lot(lot, "secured_vault", false, true))
        .collect();
    hud.unsecured_satchel_slots = vault
        .satchel
        .raid_satchel()
        .iter()
        .map(|lot| SatchelSlotView::from_lot(lot, "unsecured_satchel", true, false))
        .collect();
    hud.safe_pocket_slots = vault
        .satchel
        .safe_pocket()
        .iter()
        .map(|lot| SatchelSlotView::from_lot(lot, "safe_pocket", false, false))
        .collect();

    hud.safe_pocket_used = hud.safe_pocket_slots.len();
    hud.safe_pocket_capacity = vault.satchel.safe_pocket_capacity();
    hud.safe_pocket_remaining = vault.satchel.safe_pocket_remaining();
    hud.safe_pocket_badge = format!(
        "SAFE POCKET {}/{}",
        hud.safe_pocket_used, hud.safe_pocket_capacity
    );

    let unsecured_count = hud.unsecured_satchel_slots.len();
    let has_high_grade_unsecured = hud
        .unsecured_satchel_slots
        .iter()
        .any(|slot| matches!(slot.grade, MineralGrade::Specimen | MineralGrade::Imperial));

    if unsecured_count == 0 {
        hud.raccoon_betrayal_warning = false;
        hud.betrayal_warning_level = BetrayalWarningLevel::None;
        hud.betrayal_warning_badge = None;
    } else if unsecured_count >= 3 || has_high_grade_unsecured {
        hud.raccoon_betrayal_warning = true;
        hud.betrayal_warning_level = BetrayalWarningLevel::Critical;
        hud.betrayal_warning_badge = Some(format!(
            "RACCOON BETRAYAL RISK: {unsecured_count} UNSECURED LOT(S) WILL DROP ON WIPE"
        ));
    } else {
        hud.raccoon_betrayal_warning = true;
        hud.betrayal_warning_level = BetrayalWarningLevel::Elevated;
        hud.betrayal_warning_badge = Some(format!(
            "BETRAYAL WARNING: {unsecured_count} UNSECURED LOT(S) AT RISK"
        ));
    }

    hud.permanent_grimoire_design_count = vault.grimoire().len();
    hud.permanent_grimoire_schematic_count = vault.grimoire().intaglio_schematic_len();
    hud.grimoire_badge = format!(
        "GRIMOIRE {} DESIGN(S) / {} SCHEMATIC(S) (PERMANENT)",
        hud.permanent_grimoire_design_count, hud.permanent_grimoire_schematic_count
    );

    hud.soulbound_starter_card_count = vault.soulbound_card_count();
    hud.legal_starter_deck_count = vault.legal_starter_deck_count();
    hud.soulbound_floor_intact = hud.legal_starter_deck_count >= 1;
    hud.soulbound_floor_badge = if hud.soulbound_floor_intact {
        format!(
            "SOULBOUND FLOOR INTACT ({} DECK(S), {} CARD(S) UNLOSABLE)",
            hud.legal_starter_deck_count, hud.soulbound_starter_card_count
        )
    } else {
        "SOULBOUND FLOOR VIOLATION".to_owned()
    };
}
