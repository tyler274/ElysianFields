//! Deterministic showcase scenario for UI previews and smoke verification.

use serde::{Deserialize, Serialize};

use crate::coach::MulliganKeepCoach;
use crate::error::CoachError;
use crate::types::{
    CardRole, ColorMask, FormatKind, HandCard, HandContext, ManaColor, ManaPips,
    MulliganCoachSnapshot, SeatRole,
};

/// Bundle of showcase snapshots plus deterministic FNV-1a 64-bit digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MulliganKeepCoachShowcase {
    pub strong_keep: MulliganCoachSnapshot,
    pub commander_free_mulligan: MulliganCoachSnapshot,
    pub london_bottom_six: MulliganCoachSnapshot,
    pub digest: u64,
}

/// Builds a deterministic showcase bundle illustrating keep scoring, free Commander
/// mulligan coaching, and optimal London bottom selection.
pub fn showcase_mulligan_keep_coach() -> Result<MulliganKeepCoachShowcase, CoachError> {
    let coach = MulliganKeepCoach::new();

    let red = ColorMask::from_colors(&[ManaColor::Red]);
    let white = ColorMask::from_colors(&[ManaColor::White]);
    let boros = red.union(white);

    let strong_hand = vec![
        HandCard::land(1, "Solar Plains", white),
        HandCard::land(2, "Pyre Mountain", red),
        HandCard::land(3, "Sunridge Sanctuary", boros),
        HandCard::spell(
            4,
            "Dawn Scout",
            1,
            CardRole::Creature,
            ManaPips {
                white: 1,
                ..ManaPips::default()
            },
        ),
        HandCard::spell(5, "Aether Signet", 2, CardRole::Ramp, ManaPips::default())
            .with_mana_production(boros, 1),
        HandCard::spell(
            6,
            "Spark Lance",
            2,
            CardRole::Removal,
            ManaPips {
                red: 1,
                ..ManaPips::default()
            },
        ),
        HandCard::spell(
            7,
            "Radiant Captain",
            3,
            CardRole::Creature,
            ManaPips {
                white: 1,
                red: 1,
                ..ManaPips::default()
            },
        ),
    ];
    let strong_ctx = HandContext {
        format: FormatKind::Constructed60,
        seat: SeatRole::OnThePlay,
        mulligan_count: 0,
        deck_colors: boros,
    };
    let strong_keep = coach.build_snapshot(&strong_hand, &strong_ctx)?;

    let cmd_hand = vec![
        HandCard::land(10, "Solar Plains", white),
        HandCard::land(
            11,
            "Tide Island",
            ColorMask::from_colors(&[ManaColor::Blue]),
        ),
        HandCard::spell(
            12,
            "Sky Citadel",
            6,
            CardRole::Threat,
            ManaPips {
                white: 2,
                ..ManaPips::default()
            },
        ),
        HandCard::spell(
            13,
            "Tidal Leviathan",
            7,
            CardRole::Threat,
            ManaPips {
                blue: 2,
                ..ManaPips::default()
            },
        ),
        HandCard::spell(
            14,
            "Grove Titan",
            6,
            CardRole::Threat,
            ManaPips {
                green: 2,
                ..ManaPips::default()
            },
        ),
        HandCard::spell(
            15,
            "Veil Judgment",
            5,
            CardRole::BoardWipe,
            ManaPips {
                black: 2,
                ..ManaPips::default()
            },
        ),
        HandCard::spell(
            16,
            "Astrolabe Relic",
            3,
            CardRole::Draw,
            ManaPips::default(),
        ),
    ];
    let cmd_ctx = HandContext {
        format: FormatKind::Commander,
        seat: SeatRole::OnTheDraw,
        mulligan_count: 0,
        deck_colors: ColorMask::ALL,
    };
    let commander_free_mulligan = coach.build_snapshot(&cmd_hand, &cmd_ctx)?;

    let six_ctx = HandContext {
        format: FormatKind::Constructed60,
        seat: SeatRole::OnThePlay,
        mulligan_count: 1,
        deck_colors: boros,
    };
    let mut london_hand = strong_hand;
    london_hand[6] = HandCard::spell(
        7,
        "Starfall Dragon",
        6,
        CardRole::Threat,
        ManaPips {
            red: 2,
            ..ManaPips::default()
        },
    );
    let london_bottom_six = coach.build_snapshot(&london_hand, &six_ctx)?;

    let digest = coach.snapshot_digest(&strong_keep)?
        ^ coach.snapshot_digest(&commander_free_mulligan)?
        ^ coach.snapshot_digest(&london_bottom_six)?;

    Ok(MulliganKeepCoachShowcase {
        strong_keep,
        commander_free_mulligan,
        london_bottom_six,
        digest,
    })
}

/// Renders [`showcase_mulligan_keep_coach`] as canonical JSON.
pub fn showcase_mulligan_keep_coach_json() -> Result<String, CoachError> {
    let bundle = showcase_mulligan_keep_coach()?;
    Ok(serde_json::to_string_pretty(&bundle)?)
}
