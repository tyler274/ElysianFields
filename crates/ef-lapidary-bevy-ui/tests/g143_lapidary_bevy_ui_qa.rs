//! G143.47 QA suite for `ef-lapidary-bevy-ui`.
//!
//! Covers kinetic UI non-finite dt / reduced-motion safety and SFX cue bounds,
//! Extraction Satchel betrayal escalation and permanent grimoire / soulbound
//! starter retention across raid wipes, and Ante modal unanimous consent + decline.

#![forbid(unsafe_code)]

use bevy_kinetic_ui::{KineticThemeStyle, MotionMode, UiSfxKind};
use ef_lapidary_bevy_ui::{
    AnteModalDecision, AnteWagerModalState, BetrayalWarningLevel, ExtractionSatchelHudState,
    LapidaryKineticState, LapidarySfxCueKind, LapidaryUiSfxCue, sync_satchel_hud_from_vault,
};
use ef_lapidary_extraction::{
    AnteError, LearnedDesignId, LearnedDesignRecord, MaterialTier, MineralGrade, MineralSpecies,
    OwnedCard, PlayerVault, RaidLossReason, RoughMineralLot,
};

#[test]
fn kinetic_springs_reduced_motion_and_non_finite_dt_safety() {
    let mut state =
        LapidaryKineticState::new(KineticThemeStyle::StickerOrbit, MotionMode::Standard, true);
    state.set_panel_open(false);
    state.set_hovered_control(Some("mint_btn".to_owned()));

    for bad_dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.0] {
        state.tick(bad_dt);
        assert!(state.open_spring.value.is_finite());
        assert!(state.hover_spring.value.is_finite());
        assert!(state.ante_modal_spring.value.is_finite());
    }

    state.tick(10.0);
    assert!((state.last_step_ms - 250.0).abs() <= 1e-3);

    state.set_motion_mode(MotionMode::ReducedMotion);
    assert_eq!(state.last_step_ms, 0.0);
    assert!(state.all_springs_settled());
    state.set_ante_modal_open(true);
    state.tick(0.016);
    assert_eq!(state.last_step_ms, 0.0);
    assert!(state.all_springs_settled());

    state.push_cue(LapidaryUiSfxCue::new(
        LapidarySfxCueKind::SatchelWipeAlert,
        0.0,
        1.0,
        "wipe_alert",
    ));
    let drained = state.drain_cues();
    let last = drained.last().expect("softened cue emitted");
    assert_eq!(last.kinetic_kind, UiSfxKind::HoverTick);
    assert!(last.intensity <= 0.45);
    assert!(last.label.is_ascii());

    for i in 0..80 {
        state.push_cue(LapidaryUiSfxCue::new(
            LapidarySfxCueKind::KineticHover,
            0.0,
            0.3,
            format!("cue_{i}"),
        ));
    }
    assert_eq!(state.drain_cues().len(), 64);
}

#[test]
fn satchel_hud_betrayal_escalation_and_starter_floor_retention() {
    let mut vault = PlayerVault::new_with_starter_deck(
        "g143-pilot",
        1,
        "Starter Anchor Deck",
        vec![(1, "starter:anchor:01".to_owned())],
    );
    assert!(vault.learn_design(LearnedDesignRecord::new(
        LearnedDesignId(1),
        "Round Brilliant Study",
        8,
        MaterialTier::Relic,
        1,
    )));

    let mut hud = ExtractionSatchelHudState::default();
    sync_satchel_hud_from_vault(&vault, &mut hud);
    assert!(!hud.raccoon_betrayal_warning);
    assert_eq!(hud.betrayal_warning_level, BetrayalWarningLevel::None);
    assert!(hud.soulbound_floor_intact);
    assert_eq!(hud.permanent_grimoire_design_count, 1);

    let lot1 = RoughMineralLot::new(1, MineralSpecies::Quartz, MineralGrade::Fine, 100, "Jarilo");
    vault.satchel.loot_to_satchel(lot1);
    sync_satchel_hud_from_vault(&vault, &mut hud);
    assert!(hud.raccoon_betrayal_warning);
    assert_eq!(hud.betrayal_warning_level, BetrayalWarningLevel::Elevated);

    let specimen = RoughMineralLot::new(
        2,
        MineralSpecies::Diamond,
        MineralGrade::Specimen,
        250,
        "Penacony",
    );
    vault.satchel.loot_to_satchel(specimen);
    sync_satchel_hud_from_vault(&vault, &mut hud);
    assert_eq!(hud.betrayal_warning_level, BetrayalWarningLevel::Critical);
    assert!(hud.safe_pocket_badge.is_ascii());
    assert!(hud.grimoire_badge.is_ascii());
    assert!(hud.soulbound_floor_badge.is_ascii());
    assert!(
        hud.betrayal_warning_badge
            .as_deref()
            .is_some_and(str::is_ascii)
    );

    let _ = vault.handle_raid_wipe(RaidLossReason::RaccoonBetrayal);
    sync_satchel_hud_from_vault(&vault, &mut hud);
    assert!(!hud.raccoon_betrayal_warning);
    assert_eq!(hud.unsecured_satchel_slots.len(), 0);
    assert_eq!(hud.permanent_grimoire_design_count, 1);
    assert!(hud.soulbound_floor_intact);
}

#[test]
fn ante_modal_enforces_unanimous_consent_decline_and_refund() {
    let mut modal = AnteWagerModalState::default();
    modal.open_modal();
    modal.set_policy_enabled(true);
    modal.set_seat_consent(0, true);
    let lot = RoughMineralLot::new(
        42,
        MineralSpecies::Garnet,
        MineralGrade::Fine,
        150,
        "Belobog",
    );
    modal.add_mineral_stake(0, lot);
    assert!(!modal.unanimous_ready);
    assert!(matches!(
        modal.accept_and_lock(),
        Err(AnteError::NonUnanimousConsent { .. })
    ));
    assert!(
        modal
            .error_banner
            .as_ref()
            .is_some_and(|b| b.code.is_ascii() && b.message.is_ascii())
    );

    modal.decline_and_close();
    assert!(!modal.open);
    assert_eq!(modal.decision, AnteModalDecision::DeclinedClosed);
    assert!(modal.escrow.is_none());

    modal.open_modal();
    modal.set_seat_consent(1, true);
    let extra_card = OwnedCard::earned_tradable(77, "card:gem:77");
    modal
        .add_card_stake(1, extra_card)
        .expect("non-soulbound card allowed");
    assert!(modal.unanimous_ready);
    assert!(modal.accept_and_lock().is_ok());
    assert_eq!(modal.decision, AnteModalDecision::AcceptedLocked);
    assert!(modal.refund_escrow().is_ok());
    assert_eq!(modal.decision, AnteModalDecision::Refunded);
}
