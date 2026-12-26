//! Deterministic showcase helper for CLI / MCP inspection.

use serde::{Deserialize, Serialize};

use crate::cascade::CascadeHitChoice;
use crate::controller::LibraryModalController;
use crate::digest::json_digest;
use crate::tutor::{TutorDestination, TutorPredicate};
use crate::types::{CardColor, CardType, LibraryCard};

/// Summary report emitted by [`showcase_library_scry_tutor_ux`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryScryTutorShowcase {
    pub scry_log: String,
    pub surveil_log: String,
    pub mulligan_log: String,
    pub tutor_log: String,
    pub cascade_log: String,
    pub public_log_count: usize,
    pub digest: String,
}

/// Executes one representative Scry, Surveil, London Mulligan, Tutor, and Cascade flow.
#[must_use]
pub fn showcase_library_scry_tutor_ux() -> LibraryScryTutorShowcase {
    let mut ctrl = LibraryModalController::new();

    // 1. Scry 3
    let _ = ctrl.open_scry(
        0,
        "Preordain",
        vec![
            LibraryCard::basic_land("s1", "Island", "Island"),
            LibraryCard::spell(
                "s2",
                "Counterspell",
                2,
                "{U}{U}",
                vec![CardType::Instant],
                vec![CardColor::Blue],
            ),
            LibraryCard::spell(
                "s3",
                "Brainstorm",
                1,
                "{U}",
                vec![CardType::Instant],
                vec![CardColor::Blue],
            ),
        ],
    );
    if let Ok(scry) = ctrl.scry_surveil_mut() {
        let _ = scry.move_to_secondary("s1", None);
        let _ = scry.move_to_secondary("s2", None);
    }
    let scry_log = ctrl
        .commit_scry_surveil()
        .map(|o| o.public_log.message)
        .unwrap_or_default();

    // 2. Surveil 2
    let _ = ctrl.open_surveil(
        0,
        "Consider",
        vec![
            LibraryCard::spell(
                "sv1",
                "Fatal Push",
                1,
                "{B}",
                vec![CardType::Instant],
                vec![CardColor::Black],
            ),
            LibraryCard::basic_land("sv2", "Swamp", "Swamp"),
        ],
    );
    if let Ok(surveil) = ctrl.scry_surveil_mut() {
        let _ = surveil.move_to_secondary("sv2", None);
    }
    let surveil_log = ctrl
        .commit_scry_surveil()
        .map(|o| o.public_log.message)
        .unwrap_or_default();

    // 3. London Mulligan bottom-2
    let hand: Vec<LibraryCard> = (1..=7)
        .map(|i| LibraryCard::basic_land(format!("h{i}"), format!("Land {i}"), "Forest"))
        .collect();
    let _ = ctrl.open_mulligan_bottom(0, hand, 2);
    if let Ok(mull) = ctrl.mulligan_mut() {
        let _ = mull.select_for_bottom("h6");
        let _ = mull.select_for_bottom("h7");
    }
    let mulligan_log = ctrl
        .commit_mulligan_bottom()
        .map(|o| o.public_log.message)
        .unwrap_or_default();

    // 4. Tutor basic land
    let _ = ctrl.open_tutor(
        0,
        "Evolving Wilds",
        vec![
            LibraryCard::basic_land("t1", "Plains", "Plains"),
            LibraryCard::spell(
                "t2",
                "Wrath of God",
                4,
                "{2}{W}{W}",
                vec![CardType::Sorcery],
                vec![CardColor::White],
            ),
        ],
        TutorPredicate::BasicLand,
        TutorDestination::BattlefieldTapped,
        true,
    );
    if let Ok(tutor) = ctrl.tutor_mut() {
        let _ = tutor.select_card("t1");
    }
    let tutor_log = ctrl
        .commit_tutor_pick()
        .map(|o| o.public_log.message)
        .unwrap_or_default();

    // 5. Cascade 4
    let _ = ctrl.open_cascade(
        0,
        "Bloodbraid Elf",
        4,
        vec![
            LibraryCard::basic_land("c1", "Mountain", "Mountain"),
            LibraryCard::spell(
                "c2",
                "Lightning Bolt",
                1,
                "{R}",
                vec![CardType::Instant],
                vec![CardColor::Red],
            ),
            LibraryCard::basic_land("c3", "Forest", "Forest"),
        ],
        0x51a0_c0de_cafe_babe,
    );
    if let Ok(cascade) = ctrl.cascade_mut() {
        let _ = cascade.reveal_until_hit();
    }
    let cascade_log = ctrl
        .resolve_cascade(CascadeHitChoice::CastWithoutPayingManaCost)
        .map(|o| o.public_log.message)
        .unwrap_or_default();

    let public_log_count = ctrl.public_log().len();
    let digest = json_digest(&ctrl.public_log());

    LibraryScryTutorShowcase {
        scry_log,
        surveil_log,
        mulligan_log,
        tutor_log,
        cascade_log,
        public_log_count,
        digest,
    }
}

/// Returns [`showcase_library_scry_tutor_ux`] serialized as pretty JSON.
#[must_use]
pub fn showcase_library_scry_tutor_ux_json() -> String {
    serde_json::to_string_pretty(&showcase_library_scry_tutor_ux()).unwrap_or_default()
}
