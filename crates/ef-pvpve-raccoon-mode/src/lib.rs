//! Playable Co-op to PvPvE "Trashy Raccoon Betrayal" multiplayer raid mode.
//!
//! Provides [`RaccoonRaidSession`], a deterministic headless state machine supporting:
//! - 2-4 player co-op raids against a shared Divergent Universe boss with a [`SharedLootVault`]
//! - Secret [`TrashPandaAgenda`] objectives strictly redacted via [`RaccoonRaidSession::player_view`]
//! - Anti-griefing [`BetrayalGuard`] blocking Turn-1/empty-vault betrayal and enforcing cooldowns
//! - Fair warning banners with loyalist response priority windows
//! - Dynamic alliance fracture: Co-op -> 1v3 Arch-Traitor -> Free-For-All PvPvE Commander
//! - Exact integer loot & unique curio conservation across vault, bounty escrow, and player stashes

#![forbid(unsafe_code)]

pub mod betrayal_and_extraction_pool_bounds;
pub mod narrator;
pub mod session;
pub mod types;
pub mod view;

use serde::{Deserialize, Serialize};

pub use betrayal_and_extraction_pool_bounds::{
    ExtractionPoolState, MAX_BETRAYAL_COOLDOWN_TURNS, MAX_BETRAYAL_STACK_CAP,
    RACCOON_BOUNDS_KANI_HARNESS_COUNT, RaccoonBoundsError, can_forfeit_deck_item,
    can_forfeit_starter_deck, can_trigger_betrayal_pure, clamp_betrayal_cooldown_pure,
    clamp_betrayal_stacks_pure, tick_betrayal_cooldown_pure,
};

pub use narrator::{
    AHA_COMMERCIAL_NARRATOR_UUID, EscalationStage, FRAME_NARRATOR_SPEAKER, NarratorCallout,
    build_narrator_callout,
};
pub use session::{BetrayalResolution, RaccoonRaidSession, SeatSetup};
pub use types::{
    AllianceState, BACKSTAB_BONUS_DAMAGE, BetrayalGuard, BetrayalResponse, BetrayedRally,
    BossState, BountyPool, ConservationReport, CurioId, CurioItem, DEFAULT_BETRAY_HP_THRESHOLD_PCT,
    DEFAULT_BOUNTY_ESCROW_PCT, DEFAULT_DOUBLE_BETRAYAL_COOLDOWN_TURNS,
    DEFAULT_ESCAPE_FRAGMENT_THRESHOLD, DEFAULT_MIN_BETRAYAL_TURN, DEFAULT_MIN_VAULT_FRAGMENTS,
    DEFAULT_VAULT_HEIST_PCT, FORTIFY_BARRIER_BONUS, FORTIFY_STASH_REDUCTION_PCT, MAX_PLAYERS,
    MIN_PLAYERS, MIN_VAULT_HEIST_PCT, PendingBetrayalWindow, PlayerState, RALLY_BONUS_MANA,
    RALLY_CARDS_DRAWN, RaccoonEmblem, RaidAction, RaidActionRecord, RaidError, RaidOutcome,
    RaidPhase, SeatId, SharedLootVault, TraitorVictoryReason, TrashPandaAgenda,
};
pub use view::{OwnSecretView, PlayerRaidView, PublicPlayerView, SpectatorRaidView};

/// Deterministic MCP/CLI showcase summary demonstrating the full Trashy Raccoon arc.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaccoonModeShowcase {
    /// Session identifier of the showcase run.
    pub session_id: String,
    /// Number of raiders seated.
    pub player_count: usize,
    /// Confirms Turn-1 betrayal was blocked by anti-griefing guard.
    pub turn_one_betrayal_blocked: bool,
    /// Warning banner raised when the Arch-Traitor flipped the table.
    pub warning_banner: String,
    /// Resolution payload emitted on alliance fracture.
    pub betrayal_resolution: BetrayalResolution,
    /// Terminal outcome reached after loyalists collected the bounty and slew the boss.
    pub outcome: RaidOutcome,
    /// Conservation proof verifying zero fragments or curios were created or lost.
    pub conservation: ConservationReport,
    /// Deterministic FNV-1a replay digest.
    pub replay_digest: String,
}

/// Runs a deterministic 4-player showcase raid suitable for CLI/MCP presentation.
pub fn showcase_pvpve_raccoon_mode() -> RaccoonModeShowcase {
    let setups = vec![
        SeatSetup {
            seat: SeatId(0),
            name: "Stelle".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::BetrayWhenBossBelowHpPct {
                hp_pct_threshold: DEFAULT_BETRAY_HP_THRESHOLD_PCT,
            },
        },
        SeatSetup {
            seat: SeatId(1),
            name: "March 7th".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::SurviveAsLoyalTrailblazer,
        },
        SeatSetup {
            seat: SeatId(2),
            name: "Dan Heng".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::DealKillingBlowToBoss,
        },
        SeatSetup {
            seat: SeatId(3),
            name: "Silver Wolf".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::HoardCurios { target: 2 },
        },
    ];

    let mut session = RaccoonRaidSession::new(
        "showcase-trashy-raccoon-v1",
        setups,
        "Lordly Trashcan Prime",
        100,
        0,
        BetrayalGuard::default(),
    )
    .expect("valid 4-player showcase session");

    let turn_one_betrayal_blocked = session.trigger_betrayal(SeatId(0)).is_err();

    let _ = session
        .deposit_loot(
            60,
            Some(("Golden Trash Lid".to_owned(), "Stellar".to_owned())),
        )
        .expect("deposit loot 1");
    let _ = session
        .deposit_loot(
            40,
            Some(("Crumpled Receipt".to_owned(), "Weighted".to_owned())),
        )
        .expect("deposit loot 2");
    session.advance_turn().expect("advance to turn 2");
    let _ = session
        .attack_boss(SeatId(1), 65)
        .expect("bring boss below 40% HP");

    let warning = session
        .trigger_betrayal(SeatId(0))
        .expect("trigger betrayal on turn 2");
    session
        .respond_to_betrayal(SeatId(1), BetrayalResponse::FortifyStash)
        .expect("march fortifies stash");
    session
        .respond_to_betrayal(SeatId(2), BetrayalResponse::BraceForCounterattack)
        .expect("dan heng braces");
    session
        .respond_to_betrayal(SeatId(3), BetrayalResponse::Pass)
        .expect("silver wolf passes");

    let betrayal_resolution = session
        .finalize_betrayal_window()
        .expect("finalize betrayal fracture");

    let _ = session
        .attack_player(SeatId(1), SeatId(0), 25)
        .expect("loyalist strike");
    let _ = session
        .attack_player(SeatId(2), SeatId(0), 25)
        .expect("loyalist eliminates arch-traitor");
    let _ = session
        .attack_boss(SeatId(2), 35)
        .expect("dan heng finishes boss");

    let conservation = session.verify_loot_conservation();
    let outcome = session.outcome.clone().expect("showcase completes");
    let replay_digest = session.replay_digest();

    RaccoonModeShowcase {
        session_id: session.session_id,
        player_count: session.players.len(),
        turn_one_betrayal_blocked,
        warning_banner: warning.warning_banner,
        betrayal_resolution,
        outcome,
        conservation,
        replay_digest,
    }
}
