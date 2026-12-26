//! Deterministic showcase scenario demonstrating all broadcast spectator HUD subsystems.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::bookmarks::HighlightKind;
use crate::delay::BroadcastAccessMode;
use crate::odds::{DeckCardCategory, DecklistEntry, SeatZoneState};
use crate::win_prob::{SeatWinProbInput, TOTAL_WIN_PROB_BPS};
use crate::{BroadcastSpectatorHud, HudFrameView};

/// Complete verification summary emitted by [`showcase_live_match_spectator_hud`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectatorHudShowcase {
    /// Delay ticks configured on the showcase HUD.
    pub delay_ticks: u64,
    /// Latest frame visible to delayed public spectators (strictly redacted & delayed).
    pub public_delayed_view: HudFrameView,
    /// Latest frame visible to authorized casters with live feed enabled.
    pub caster_live_view: HudFrameView,
    /// Verified every win-probability sample sums strictly to `10_000` bps.
    pub win_prob_conservation_verified: bool,
    /// Verified public delayed frame never exposes private hand identities or live ticks.
    pub anti_snipe_redaction_verified: bool,
    /// Total highlight bookmarks pinned (covers all six highlight kinds).
    pub bookmark_count: usize,
    /// Number of sparkline timeline samples recorded.
    pub sparkline_len: usize,
    /// Lossless JSON round-trip digest verified identical.
    pub digest_fnv1a_64: u64,
    /// Canonical JSON snapshot of the showcase HUD.
    pub snapshot_json: String,
}

fn sample_decklist() -> Vec<DecklistEntry> {
    vec![
        DecklistEntry {
            card_name: "Command Tower".to_owned(),
            category: DeckCardCategory::Land,
            registered_count: 1,
        },
        DecklistEntry {
            card_name: "Basic Plains".to_owned(),
            category: DeckCardCategory::Land,
            registered_count: 12,
        },
        DecklistEntry {
            card_name: "Swords to Plowshares".to_owned(),
            category: DeckCardCategory::Removal,
            registered_count: 4,
        },
        DecklistEntry {
            card_name: "Farewell".to_owned(),
            category: DeckCardCategory::BoardWipe,
            registered_count: 2,
        },
        DecklistEntry {
            card_name: "Approach of the Second Sun".to_owned(),
            category: DeckCardCategory::Wincon,
            registered_count: 2,
        },
        DecklistEntry {
            card_name: "Sol Ring".to_owned(),
            category: DeckCardCategory::Other,
            registered_count: 1,
        },
    ]
}

#[allow(clippy::too_many_arguments)]
fn seat_input(
    seat_id: u8,
    name: &str,
    life: i32,
    power: u32,
    toughness: u32,
    hand: u32,
    mana: u32,
    cmdr: i32,
    poison: u32,
    monarch: bool,
    initiative: bool,
) -> SeatWinProbInput {
    SeatWinProbInput {
        seat_id,
        display_name: name.to_owned(),
        life,
        board_power: power,
        board_toughness: toughness,
        hand_count: hand,
        open_mana: mana,
        commander_damage_taken: cmdr,
        poison_counters: poison,
        is_monarch: monarch,
        has_initiative: initiative,
    }
}

/// Runs a deterministic 4-seat Commander showcase exercising win-probability curves, top-deck odds,
/// redacted decklist sidebar, anti-snipe ring buffer withholding, caster live toggle, all six
/// highlight bookmark kinds, JSON round-trip, and FNV-1a 64-bit digest.
///
/// # Panics
/// Panics only if internal showcase invariants fail to serialize or validate.
#[must_use]
pub fn showcase_live_match_spectator_hud() -> SpectatorHudShowcase {
    let delay_ticks = 120;
    let mut hud = BroadcastSpectatorHud::new("showcase-pod-4p", delay_ticks, 64)
        .expect("valid showcase delay and capacity");
    hud.set_draw_horizon(2);
    hud.set_caster_live_override(true);

    for seat_id in 1..=4 {
        hud.register_decklist(seat_id, sample_decklist());
    }
    hud.set_named_outs(1, vec!["Approach of the Second Sun".to_owned()]);
    hud.set_named_outs(2, vec!["Farewell".to_owned()]);

    // Build zones for early public state (tick 60) and late live state (tick 240).
    let mut p1_early = SeatZoneState {
        public_revealed: BTreeMap::from([
            ("Command Tower".to_owned(), 1),
            ("Basic Plains".to_owned(), 3),
        ]),
        private_hand: BTreeMap::from([("Swords to Plowshares".to_owned(), 1)]),
        hand_count: 5,
    };
    let p1_late = SeatZoneState {
        public_revealed: BTreeMap::from([
            ("Command Tower".to_owned(), 1),
            ("Basic Plains".to_owned(), 5),
            ("Swords to Plowshares".to_owned(), 1),
            ("Sol Ring".to_owned(), 1),
        ]),
        private_hand: BTreeMap::from([("Approach of the Second Sun".to_owned(), 1)]),
        hand_count: 4,
    };
    p1_early.private_hand.insert("Basic Plains".to_owned(), 1);

    let frames: Vec<(u64, u32, Vec<SeatWinProbInput>, Option<&str>)> = vec![
        (
            0,
            1,
            vec![
                seat_input(1, "Astra", 40, 0, 0, 7, 1, 0, 0, false, false),
                seat_input(2, "Boreal", 40, 0, 0, 7, 1, 0, 0, false, false),
                seat_input(3, "Cinder", 40, 0, 0, 7, 1, 0, 0, false, false),
                seat_input(4, "Dusk", 40, 0, 0, 7, 1, 0, 0, false, false),
            ],
            None,
        ),
        (
            60,
            3,
            vec![
                seat_input(1, "Astra", 38, 4, 5, 5, 3, 0, 0, true, false),
                seat_input(2, "Boreal", 37, 2, 3, 6, 4, 0, 0, false, false),
                seat_input(3, "Cinder", 35, 6, 4, 4, 1, 4, 0, false, false),
                seat_input(4, "Dusk", 39, 1, 2, 6, 2, 0, 1, false, true),
            ],
            Some("Commander deployed"),
        ),
        (
            120,
            5,
            vec![
                seat_input(1, "Astra", 31, 8, 9, 4, 2, 5, 0, true, false),
                seat_input(2, "Boreal", 28, 3, 4, 5, 5, 0, 0, false, false),
                seat_input(3, "Cinder", 29, 10, 8, 3, 2, 7, 2, false, false),
                seat_input(4, "Dusk", 34, 4, 6, 4, 3, 0, 1, false, true),
            ],
            Some("Three-spell counter war on stack"),
        ),
        (
            180,
            7,
            vec![
                seat_input(1, "Astra", 22, 0, 0, 3, 4, 5, 0, false, false),
                seat_input(2, "Boreal", 26, 2, 2, 4, 6, 0, 0, true, false),
                seat_input(3, "Cinder", 20, 0, 0, 2, 3, 12, 4, false, false),
                seat_input(4, "Dusk", 25, 0, 0, 3, 4, 0, 2, false, true),
            ],
            Some("Farewell sweeps all nonland permanents"),
        ),
        (
            240,
            9,
            vec![
                seat_input(1, "Astra", 18, 12, 10, 4, 6, 5, 0, false, true),
                seat_input(2, "Boreal", 11, 2, 3, 2, 4, 14, 3, true, false),
                seat_input(3, "Cinder", 6, 4, 2, 1, 1, 18, 7, false, false),
                seat_input(4, "Dusk", 15, 5, 5, 3, 2, 8, 2, false, false),
            ],
            Some("Lethal swing threatened after top-deck finisher"),
        ),
    ];

    for (tick, turn, seats, headline) in frames {
        let mut zones = BTreeMap::new();
        let z1 = if tick >= 180 {
            p1_late.clone()
        } else {
            p1_early.clone()
        };
        zones.insert(1, z1);
        for sid in 2..=4 {
            zones.insert(
                sid,
                SeatZoneState {
                    hand_count: 4,
                    ..SeatZoneState::default()
                },
            );
        }
        hud.ingest_frame(
            tick,
            turn,
            tick,
            ((turn - 1) % 4) as u8 + 1,
            seats,
            zones,
            headline.map(str::to_owned),
        )
        .expect("non-empty showcase frame");
    }

    hud.add_bookmark(
        "bm-1",
        60,
        3,
        60,
        HighlightKind::CommanderCast,
        "Astra deploys commander",
        1,
    );
    hud.add_bookmark(
        "bm-2",
        120,
        5,
        120,
        HighlightKind::CounterWar,
        "Triple counterspell stack battle",
        2,
    );
    hud.add_bookmark(
        "bm-3",
        180,
        7,
        180,
        HighlightKind::BoardWipe,
        "Farewell resets the table",
        2,
    );
    hud.add_bookmark(
        "bm-4",
        180,
        7,
        180,
        HighlightKind::Betrayal,
        "Dusk breaks the truce",
        4,
    );
    hud.add_bookmark(
        "bm-5",
        240,
        9,
        240,
        HighlightKind::TopdeckOut,
        "Approach drawn on turn 9",
        1,
    );
    hud.add_bookmark(
        "bm-6",
        240,
        9,
        240,
        HighlightKind::LethalThreat,
        "Cinder faces 18 commander damage",
        3,
    );

    let public_delayed_view = hud
        .latest_view(BroadcastAccessMode::PublicDelayed)
        .expect("tick 120 clears delay 120 at current tick 240");
    let caster_live_view = hud
        .latest_view(BroadcastAccessMode::CasterLive)
        .expect("caster live sees tick 240");

    let win_prob_conservation_verified = hud
        .visible_sparkline(BroadcastAccessMode::Replay)
        .iter()
        .all(|p| p.total_bps() == u32::from(TOTAL_WIN_PROB_BPS));

    let anti_snipe_redaction_verified = public_delayed_view.tick <= 120
        && caster_live_view.tick == 240
        && public_delayed_view
            .sidebars
            .values()
            .all(|s| !s.exposes_hand_identities())
        && public_delayed_view
            .odds_tickers
            .values()
            .all(|t| !t.includes_private_hand);

    let snapshot_json = hud.to_json().expect("serialize showcase HUD");
    let digest_fnv1a_64 = hud.fnv1a_64_digest().expect("digest showcase HUD");
    let roundtrip = BroadcastSpectatorHud::from_json(&snapshot_json).expect("deserialize showcase");
    assert_eq!(
        roundtrip.fnv1a_64_digest().expect("roundtrip digest"),
        digest_fnv1a_64
    );

    SpectatorHudShowcase {
        delay_ticks,
        public_delayed_view,
        caster_live_view,
        win_prob_conservation_verified,
        anti_snipe_redaction_verified,
        bookmark_count: hud.bookmarks().len(),
        sparkline_len: hud.visible_sparkline(BroadcastAccessMode::Replay).len(),
        digest_fnv1a_64,
        snapshot_json,
    }
}
