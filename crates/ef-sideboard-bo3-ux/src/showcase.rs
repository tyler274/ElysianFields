//! Deterministic end-to-end showcase fixture for the Bo3 sideboarding UX controller.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::companion::CompanionKind;
use crate::controller::Bo3SideboardController;
use crate::digest::json_digest;
use crate::types::{
    CardMeta, CardType, DeckDiffReport, DeckPool, GameOutcomeKind, MatchScoreSnapshot,
    PlayDrawChoice, SeatId,
};

/// Deterministic showcase snapshot demonstrating a full Game 1 -> Sideboard -> Game 2 -> Revert flow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SideboardBo3Showcase {
    /// Banner after Game 1 finishes and Game 2 sideboarding completes.
    pub final_banner: String,
    /// Match scoreboard snapshot.
    pub match_score: MatchScoreSnapshot,
    /// Diff showing SeatA's Game-2 sideboard swaps relative to Game 1.
    pub seat_a_game2_diff: DeckDiffReport,
    /// Companion legality badge for Lurrus after SeatA's Game-2 swaps.
    pub lurrus_still_legal: bool,
    /// Whether SeatA's deck exactly matches Game 1 after post-match revert.
    pub reverted_cleanly: bool,
    /// FNV-1a 64-bit digest of the controller state after Game 2 Play/Draw lock.
    pub state_digest: String,
    /// Self-digest of this showcase payload.
    pub showcase_digest: String,
}

fn build_showcase_catalog() -> BTreeMap<String, CardMeta> {
    let entries = vec![
        CardMeta::basic_land("Swamp"),
        CardMeta::basic_land("Plains"),
        CardMeta::basic_land("Mountain"),
        CardMeta::basic_land("Island"),
        CardMeta::spell("Fatal Push", "{B}", 1, vec![CardType::Instant], vec![]),
        CardMeta::spell("Thoughtseize", "{B}", 1, vec![CardType::Sorcery], vec![]),
        CardMeta::spell(
            "Archfiend's Vessel",
            "{B}",
            1,
            vec![CardType::Creature],
            vec!["Human", "Cleric"],
        ),
        CardMeta::spell(
            "Stitcher's Supplier",
            "{B}",
            1,
            vec![CardType::Creature],
            vec!["Zombie"],
        ),
        CardMeta::spell(
            "Deadly Dispute",
            "{1}{B}",
            2,
            vec![CardType::Instant],
            vec![],
        ),
        CardMeta::spell(
            "Dusk Rose Reliquary",
            "{W}",
            1,
            vec![CardType::Artifact],
            vec![],
        ),
        CardMeta::spell(
            "Unlicensed Hearse",
            "{2}",
            2,
            vec![CardType::Artifact],
            vec!["Vehicle"],
        )
        .with_activated_ability(),
        CardMeta::spell(
            "Soul-Guide Lantern",
            "{1}",
            1,
            vec![CardType::Artifact],
            vec![],
        )
        .with_activated_ability(),
        CardMeta::spell(
            "Lurrus of the Dream-Den",
            "{1}{W/B}{W/B}",
            3,
            vec![CardType::Creature],
            vec!["Cat", "Nightmare"],
        )
        .with_legendary(),
        CardMeta::spell("Lightning Bolt", "{R}", 1, vec![CardType::Instant], vec![]),
        CardMeta::spell("Counterspell", "{U}{U}", 2, vec![CardType::Instant], vec![]),
        CardMeta::spell(
            "Monastery Swiftspear",
            "{R}",
            1,
            vec![CardType::Creature],
            vec!["Human", "Monk"],
        ),
        CardMeta::spell("Consider", "{U}", 1, vec![CardType::Instant], vec![]),
        CardMeta::spell("Negate", "{1}{U}", 2, vec![CardType::Instant], vec![]),
    ];

    entries.into_iter().map(|m| (m.name.clone(), m)).collect()
}

fn build_lurrus_deck() -> DeckPool {
    let mut mainboard = BTreeMap::new();
    let _ = mainboard.insert("Swamp".to_owned(), 20);
    let _ = mainboard.insert("Plains".to_owned(), 16);
    let _ = mainboard.insert("Fatal Push".to_owned(), 4);
    let _ = mainboard.insert("Thoughtseize".to_owned(), 4);
    let _ = mainboard.insert("Archfiend's Vessel".to_owned(), 4);
    let _ = mainboard.insert("Stitcher's Supplier".to_owned(), 4);
    let _ = mainboard.insert("Deadly Dispute".to_owned(), 4);
    let _ = mainboard.insert("Dusk Rose Reliquary".to_owned(), 4);

    let mut sideboard = BTreeMap::new();
    let _ = sideboard.insert("Lurrus of the Dream-Den".to_owned(), 1);
    let _ = sideboard.insert("Unlicensed Hearse".to_owned(), 2);
    let _ = sideboard.insert("Soul-Guide Lantern".to_owned(), 2);

    DeckPool::new(
        mainboard,
        sideboard,
        Some("Lurrus of the Dream-Den".to_owned()),
    )
}

fn build_ur_tempo_deck() -> DeckPool {
    let mut mainboard = BTreeMap::new();
    let _ = mainboard.insert("Island".to_owned(), 18);
    let _ = mainboard.insert("Mountain".to_owned(), 18);
    let _ = mainboard.insert("Lightning Bolt".to_owned(), 4);
    let _ = mainboard.insert("Counterspell".to_owned(), 4);
    let _ = mainboard.insert("Monastery Swiftspear".to_owned(), 4);
    let _ = mainboard.insert("Consider".to_owned(), 4);
    let _ = mainboard.insert("Thoughtseize".to_owned(), 4);
    let _ = mainboard.insert("Deadly Dispute".to_owned(), 4);

    let mut sideboard = BTreeMap::new();
    let _ = sideboard.insert("Negate".to_owned(), 3);
    let _ = sideboard.insert("Soul-Guide Lantern".to_owned(), 2);

    DeckPool::new(mainboard, sideboard, None)
}

/// Runs a deterministic Game 1 -> Sideboard -> Game 2 Ready -> Revert showcase.
///
/// # Panics
/// Panics only if the curated static showcase fixture violates its own invariants.
#[must_use]
pub fn showcase_sideboard_bo3_ux() -> SideboardBo3Showcase {
    let catalog = build_showcase_catalog();
    let mut ctrl = Bo3SideboardController::new(
        build_lurrus_deck(),
        build_ur_tempo_deck(),
        catalog,
        SeatId::SeatA,
    );

    let _ = ctrl
        .choose_play_or_draw(SeatId::SeatA, PlayDrawChoice::Play)
        .expect("game 1 play/draw");
    let _ = ctrl
        .record_game_result(
            GameOutcomeKind::Win {
                winner: SeatId::SeatB,
            },
            7,
            "Tempo burn finish",
        )
        .expect("game 1 result");

    // SeatA swaps in graveyard hate while keeping Lurrus legal.
    let _ = ctrl
        .swap_pair(SeatId::SeatA, "Fatal Push", "Soul-Guide Lantern", 2)
        .expect("seat A swap pair");
    let _ = ctrl
        .swap_pair(SeatId::SeatB, "Deadly Dispute", "Negate", 2)
        .expect("seat B swap pair");
    let _ = ctrl.tick(15_000);

    let lurrus_still_legal = ctrl
        .preview_companion(SeatId::SeatA, CompanionKind::Lurrus)
        .is_legal;
    let seat_a_game2_diff = ctrl.verify_revert_to_game1(SeatId::SeatA);

    let _ = ctrl.submit(SeatId::SeatA).expect("seat A submit");
    let _ = ctrl.submit(SeatId::SeatB).expect("seat B submit");
    let _ = ctrl
        .choose_play_or_draw(SeatId::SeatA, PlayDrawChoice::Play)
        .expect("loser chooses play for game 2");

    let final_banner = ctrl.score_banner();
    let match_score = ctrl.match_score();
    let state_digest = ctrl.state_digest();

    ctrl.revert_all_to_registered();
    let reverted_cleanly = ctrl.verify_revert_to_game1(SeatId::SeatA).is_exact_match
        && ctrl.verify_revert_to_game1(SeatId::SeatB).is_exact_match;

    let mut showcase = SideboardBo3Showcase {
        final_banner,
        match_score,
        seat_a_game2_diff,
        lurrus_still_legal,
        reverted_cleanly,
        state_digest,
        showcase_digest: String::new(),
    };
    showcase.showcase_digest = json_digest(&showcase);
    showcase
}

/// Returns the deterministic JSON representation of [`showcase_sideboard_bo3_ux`].
#[must_use]
pub fn showcase_sideboard_bo3_ux_json() -> String {
    serde_json::to_string_pretty(&showcase_sideboard_bo3_ux()).unwrap_or_default()
}
