#![forbid(unsafe_code)]

//! Audit regression tests for `ef-lapidary-bevy-ui`:
//! `u8::MAX` seat overflow safety, scrubbed pure-ASCII bounded diagnostics,
//! stale bench error clearing, finite gem mesh vertices/normals, kinetic `dt`
//! spike clamping, and bounded pending cue queues.

use bevy::mesh::{Mesh, VertexAttributeValues};
use bevy_gemcut_core::PresetCut;
use bevy_kinetic_ui::{KineticThemeStyle, MotionMode};
use ef_lapidary_bevy_ui::kinetic::{MAX_KINETIC_DT_SECS, MAX_PENDING_LAPIDARY_CUES};
use ef_lapidary_bevy_ui::{
    AnteWagerModalState, LapidaryBenchState, LapidaryKineticState, LapidarySfxCueKind,
    LapidaryUiSfxCue, build_bevy_gem_mesh,
};
use ef_lapidary_extraction::{MineralGrade, MineralSpecies, OwnedCard, RoughMineralLot};

fn is_printable_ascii(text: &str) -> bool {
    text.bytes().all(|b| (0x20..=0x7E).contains(&b))
}

#[test]
fn ante_modal_handles_u8_max_seat_and_scrubs_soulbound_banner_to_ascii() {
    let mut modal = AnteWagerModalState::default();
    let bad_soulbound = OwnedCard::soulbound_starter(77, "starter:\u{2014}bad\x07\nname", 1);
    assert!(modal.add_card_stake(u8::MAX, bad_soulbound).is_err());
    let banner = modal.error_banner.as_ref().expect("soulbound error banner");
    assert!(banner.blocks_soulbound);
    assert!(is_printable_ascii(&banner.code));
    assert!(is_printable_ascii(&banner.message));
    assert!(banner.message.len() <= 256);

    // Valid tradable card & mineral lot on u8::MAX must not overflow `seat + 1`.
    let tradable = OwnedCard::earned_tradable(99, "earned:blade:01");
    assert!(modal.add_card_stake(u8::MAX, tradable).is_ok());
    let lot = RoughMineralLot::new(12, MineralSpecies::Quartz, MineralGrade::Fine, 120, "mine");
    modal.add_mineral_stake(u8::MAX, lot);
    assert_eq!(modal.seats[&u8::MAX].label, "Seat 256");
}

#[test]
fn bench_refresh_clears_stale_error_and_gem_mesh_emits_finite_geometry() {
    let mut bench = LapidaryBenchState {
        last_error_banner: Some("stale error".to_owned()),
        ..Default::default()
    };

    let readout = bench
        .refresh_live_readout(false)
        .expect("live preview succeeds");
    assert!(bench.last_error.is_none());
    assert!(bench.last_error_banner.is_none());
    assert!(readout.iso_unit.is_finite());
    assert!(readout.cos_unit.is_finite());
    assert!(readout.fire_unit.is_finite());
    assert!(readout.scintillation_unit.is_finite());
    assert!(readout.windowing_unit.is_finite());
    assert!(readout.mesh_volume_mm3.is_finite());

    let mesh = build_bevy_gem_mesh(PresetCut::RoundBrilliant).expect("round brilliant mesh");
    if let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    {
        assert!(!positions.is_empty());
        for p in positions {
            assert!(p.iter().all(|c| c.is_finite()));
        }
    } else {
        panic!("missing ATTRIBUTE_POSITION");
    }
    if let Some(VertexAttributeValues::Float32x3(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    {
        assert!(!normals.is_empty());
        for n in normals {
            assert!(n.iter().all(|c| c.is_finite()));
        }
    } else {
        panic!("missing ATTRIBUTE_NORMAL");
    }
}

#[test]
fn kinetic_state_clamps_huge_dt_scrubs_labels_and_caps_pending_cues() {
    let mut kinetic =
        LapidaryKineticState::new(KineticThemeStyle::StickerOrbit, MotionMode::Standard, false);
    kinetic.set_panel_open(true);
    kinetic.tick(f32::NAN);
    assert_eq!(kinetic.last_step_ms, 0.0);
    kinetic.tick(1.0e9);
    assert!((kinetic.last_step_ms - MAX_KINETIC_DT_SECS * 1000.0).abs() < 1e-3);

    // Clear initial panel toggle cue, then overflow MAX_PENDING_LAPIDARY_CUES.
    let _ = kinetic.drain_cues();
    for i in 0..(MAX_PENDING_LAPIDARY_CUES + 15) {
        kinetic.push_cue(LapidaryUiSfxCue::new(
            LapidarySfxCueKind::KineticHover,
            f32::NAN,
            f32::INFINITY,
            format!("cue\u{2014}{i}\x07"),
        ));
    }
    let drained = kinetic.drain_cues();
    assert_eq!(drained.len(), MAX_PENDING_LAPIDARY_CUES);
    for cue in &drained {
        assert!(cue.pan.is_finite() && (-1.0..=1.0).contains(&cue.pan));
        assert!(cue.intensity.is_finite() && (0.0..=1.0).contains(&cue.intensity));
        assert!(is_printable_ascii(&cue.label));
        assert!(cue.label.len() <= 256);
    }
    assert_eq!(drained.first().expect("oldest").label, "cue?15?");
    assert_eq!(
        drained.last().expect("newest").label,
        format!("cue?{}?", MAX_PENDING_LAPIDARY_CUES + 14)
    );
}
