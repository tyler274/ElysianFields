//! Core data types for the Co-op to PvPvE Trashy Raccoon Betrayal mode.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Minimum supported seats in a raccoon raid session.
pub const MIN_PLAYERS: usize = 2;
/// Maximum supported seats in a raccoon raid session.
pub const MAX_PLAYERS: usize = 4;

/// Default minimum turn before any player may trigger betrayal.
pub const DEFAULT_MIN_BETRAYAL_TURN: u32 = 2;
/// Default minimum vault fragments required before betrayal is allowed.
pub const DEFAULT_MIN_VAULT_FRAGMENTS: u64 = 1;
/// Default cooldown turns between consecutive betrayals.
pub const DEFAULT_DOUBLE_BETRAYAL_COOLDOWN_TURNS: u32 = 1;
/// Default percentage of vault fragments stolen by a traitor during a vault heist.
pub const DEFAULT_VAULT_HEIST_PCT: u64 = 50;
/// Percentage reduction applied per loyalist who chooses `FortifyStash`.
pub const FORTIFY_STASH_REDUCTION_PCT: u64 = 10;
/// Minimum vault heist percentage after loyalist fortifications.
pub const MIN_VAULT_HEIST_PCT: u64 = 20;
/// Percentage of remaining vault fragments placed into escrow bounty on a traitor.
pub const DEFAULT_BOUNTY_ESCROW_PCT: u64 = 25;
/// Default cards drawn by each loyalist when `BetrayedRally` fires.
pub const RALLY_CARDS_DRAWN: u32 = 2;
/// Default bonus mana granted to each loyalist when `BetrayedRally` fires.
pub const RALLY_BONUS_MANA: u32 = 2;
/// Default shield barrier granted to a loyalist choosing `FortifyStash`.
pub const FORTIFY_BARRIER_BONUS: u32 = 8;
/// Default boss HP percentage threshold for `BetrayWhenBossBelowHpPct`.
pub const DEFAULT_BETRAY_HP_THRESHOLD_PCT: u32 = 40;
/// Default bonus damage dealt when an Arch-Traitor backstabs a loyalist.
pub const BACKSTAB_BONUS_DAMAGE: u32 = 6;
/// Default total fragments (personal + stolen) a lone traitor needs to escape immediately.
pub const DEFAULT_ESCAPE_FRAGMENT_THRESHOLD: u64 = 120;

/// Unique player seat identifier within a session (`0..=3` by convention).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SeatId(pub u8);

/// Unique identifier assigned to every minted curio inside a raid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CurioId(pub u64);

/// A collectible Divergent Universe curio stored inside the vault, escrow, or a seat stash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurioItem {
    /// Session-unique identifier used to verify zero duplication or loss.
    pub id: CurioId,
    /// Display name of the curio.
    pub name: String,
    /// Flavor rarity label (e.g., `"Weighted"`, `"Negative"`, `"Stellar"`).
    pub rarity: String,
}

/// High-level phase of a [`crate::RaccoonRaidSession`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RaidPhase {
    /// Normal active turn loop.
    Active,
    /// A betrayal warning banner has been raised and loyalists may respond before fracture commits.
    BetrayalPending,
    /// Terminal victory/defeat state reached.
    Finished,
}

/// Dynamic table alliance state governing hostility and victory checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AllianceState {
    /// All raiders cooperate against the shared boss and share the vault.
    CoopRaiders,
    /// A single traitor has flipped the table into a 1vN hunt against loyal raiders.
    ArchTraitorVsLoyalists {
        /// Seat of the Arch-Traitor holding the Raccoon Emblem.
        traitor: SeatId,
    },
    /// Escalated free-for-all PvPvE mode where every surviving seat and the boss are hostile.
    AllAgainstAll,
}

/// Secret objective dealt to each seat and redacted from rivals until betrayal or raid end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrashPandaAgenda {
    /// Hold at least `target` curios (personal + stolen) when the raid ends.
    HoardCurios { target: usize },
    /// Strike the killing blow against the raid boss.
    DealKillingBlowToBoss,
    /// Trigger betrayal while the boss is strictly below `hp_pct_threshold` percent HP.
    BetrayWhenBossBelowHpPct { hp_pct_threshold: u32 },
    /// Finish the raid alive without ever triggering betrayal.
    SurviveAsLoyalTrailblazer,
}

impl TrashPandaAgenda {
    /// Concise human-readable objective string for UI display to the owning seat.
    pub fn description(&self) -> String {
        match self {
            Self::HoardCurios { target } => format!("Hoard {target} Curios"),
            Self::DealKillingBlowToBoss => "Deal Killing Blow to Boss".to_owned(),
            Self::BetrayWhenBossBelowHpPct { hp_pct_threshold } => {
                format!("Betray When Boss < {hp_pct_threshold}% HP")
            }
            Self::SurviveAsLoyalTrailblazer => "Survive as Loyal Trailblazer".to_owned(),
        }
    }
}

/// Shared loot pool accrued during the raid before settlement or heist.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedLootVault {
    /// Shared Cosmic Fragments sitting in the central vault.
    pub fragments: u64,
    /// Shared curios awaiting distribution or theft.
    pub curios: Vec<CurioItem>,
}

/// Escrowed bounty pool carved out of the vault and attached to a traitor's head.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BountyPool {
    /// Escrowed Cosmic Fragments awarded when the targeted traitor is eliminated.
    pub fragments: u64,
    /// Escrowed curios awarded when the targeted traitor is eliminated.
    pub curios: Vec<CurioItem>,
}

/// Emblem bestowed upon any raider who flips the table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaccoonEmblem {
    /// Display title of the emblem.
    pub title: String,
    /// Turn number when the emblem was claimed.
    pub claimed_on_turn: u32,
    /// Fragments seized during the triggering heist.
    pub heist_fragments_claimed: u64,
}

/// Counterbalance buff granted to loyalists when an Arch-Traitor betrays the raid.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BetrayedRally {
    /// Number of rally events triggered against this seat.
    pub rally_stacks: u32,
    /// Total bonus card draws granted by loyalist rally triggers.
    pub bonus_cards_drawn: u32,
    /// Total bonus mana granted by loyalist rally triggers.
    pub bonus_mana: u32,
    /// Temporary barrier HP shielding against attacks.
    pub barrier: u32,
}

/// Shared Divergent Universe boss encountered by all raiders (remains hostile in FFA).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BossState {
    /// Display name of the boss encounter.
    pub name: String,
    /// Current HP.
    pub hp: u32,
    /// Maximum HP.
    pub max_hp: u32,
    /// Active co-op boss shield barrier absorbed before HP drops.
    #[serde(default)]
    pub shield: u32,
    /// Initial/maximum boss shield barrier.
    #[serde(default)]
    pub max_shield: u32,
    /// Seat that delivered the final killing blow to the boss, if defeated.
    pub killed_by: Option<SeatId>,
}

impl BossState {
    /// Whether the boss has been defeated.
    pub fn is_defeated(&self) -> bool {
        self.hp == 0
    }

    /// Whether the co-op boss shield barrier is still active.
    pub fn shield_active(&self) -> bool {
        self.shield > 0
    }

    /// Applies `damage` to the shield barrier first and spills the rest into HP.
    /// Returns `(shield_absorbed, hp_damage)`.
    pub fn apply_damage(&mut self, damage: u32) -> (u32, u32) {
        let absorbed = self.shield.min(damage);
        self.shield = self.shield.saturating_sub(absorbed);
        let remaining = damage.saturating_sub(absorbed);
        let hp_before = self.hp;
        self.hp = self.hp.saturating_sub(remaining);
        (absorbed, hp_before.saturating_sub(self.hp))
    }

    /// Integer percentage of remaining HP (`0..=100`).
    pub fn hp_percent(&self) -> u32 {
        if self.max_hp == 0 {
            return 0;
        }
        let pct = (u64::from(self.hp) * 100) / u64::from(self.max_hp);
        u32::try_from(pct.min(100)).unwrap_or(100)
    }
}

/// Per-seat runtime state inside a raid session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerState {
    /// Seat identifier.
    pub seat: SeatId,
    /// Display name of the player/raider.
    pub name: String,
    /// Current health points.
    pub hp: u32,
    /// Maximum health points.
    pub max_hp: u32,
    /// Honest personal Cosmic Fragments earned or distributed.
    pub fragments: u64,
    /// Fragments stolen during a heist (confiscated on elimination).
    pub stolen_fragments: u64,
    /// Honest personal curios.
    pub curios: Vec<CurioItem>,
    /// Curios stolen during a heist (confiscated on elimination).
    pub stolen_curios: Vec<CurioItem>,
    /// Secret agenda dealt to this seat.
    pub agenda: TrashPandaAgenda,
    /// Whether this seat has triggered a betrayal.
    pub is_traitor: bool,
    /// Boss HP percentage recorded at the moment this seat betrayed, if ever.
    pub betrayed_at_boss_hp_pct: Option<u32>,
    /// Raccoon emblem held by this seat after betraying.
    pub raccoon_emblem: Option<RaccoonEmblem>,
    /// Loyalist rally counterbalance accrued after being betrayed.
    pub rally: BetrayedRally,
    /// Number of boss killing blows (0 or 1).
    pub boss_killing_blow: bool,
    /// Number of rival raiders eliminated by this seat.
    pub eliminations: u32,
}

impl PlayerState {
    /// Whether this seat is still standing.
    pub fn is_alive(&self) -> bool {
        self.hp > 0
    }

    /// Combined honest and stolen Cosmic Fragments held by this seat.
    pub fn total_fragments(&self) -> u64 {
        self.fragments.saturating_add(self.stolen_fragments)
    }

    /// Combined honest and stolen curio count held by this seat.
    pub fn total_curio_count(&self) -> usize {
        self.curios.len().saturating_add(self.stolen_curios.len())
    }
}

/// Anti-griefing configuration gating when betrayal may be triggered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BetrayalGuard {
    /// Earliest turn on which betrayal is allowed (default `2`, blocking Turn 1).
    pub min_betrayal_turn: u32,
    /// Minimum vault fragments required before betrayal is allowed (default `1`).
    pub min_vault_fragments: u64,
    /// Cooldown turns required between consecutive betrayals.
    pub double_betrayal_cooldown_turns: u32,
    /// Base fraction of vault fragments seized on heist (`1..=90`).
    pub base_heist_pct: u64,
    /// Fraction of remaining vault fragments placed into traitor bounty escrow (`0..=80`).
    pub bounty_escrow_pct: u64,
    /// Minimum total fragments needed for a lone Arch-Traitor to escape immediately.
    pub escape_fragment_threshold: u64,
}

impl Default for BetrayalGuard {
    fn default() -> Self {
        Self {
            min_betrayal_turn: DEFAULT_MIN_BETRAYAL_TURN,
            min_vault_fragments: DEFAULT_MIN_VAULT_FRAGMENTS,
            double_betrayal_cooldown_turns: DEFAULT_DOUBLE_BETRAYAL_COOLDOWN_TURNS,
            base_heist_pct: DEFAULT_VAULT_HEIST_PCT,
            bounty_escrow_pct: DEFAULT_BOUNTY_ESCROW_PCT,
            escape_fragment_threshold: DEFAULT_ESCAPE_FRAGMENT_THRESHOLD,
        }
    }
}

/// Loyalist response choice during the betrayal warning priority window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BetrayalResponse {
    /// Acknowledge warning without spending defenses.
    Pass,
    /// Brace the vault and raise a personal barrier, reducing heist cut by 10%.
    FortifyStash,
    /// Prepare to strike back, drawing an extra rally card when fracture commits.
    BraceForCounterattack,
}

/// Active warning banner and response priority queue before alliance fracture finalizes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingBetrayalWindow {
    /// Seat attempting to flip the table.
    pub instigator: SeatId,
    /// Turn number when the warning banner was raised.
    pub turn_number: u32,
    /// Public warning banner presented to all seats.
    pub warning_banner: String,
    /// Loyalists expected to respond in priority order.
    pub priority_order: Vec<SeatId>,
    /// Responses recorded so far.
    pub responses: BTreeMap<SeatId, BetrayalResponse>,
}

impl PendingBetrayalWindow {
    /// Whether every seat in the priority queue has submitted a response.
    pub fn all_responded(&self) -> bool {
        self.priority_order
            .iter()
            .all(|seat| self.responses.contains_key(seat))
    }

    /// Next seat awaiting a response, if any.
    pub fn next_pending_seat(&self) -> Option<SeatId> {
        self.priority_order
            .iter()
            .copied()
            .find(|seat| !self.responses.contains_key(seat))
    }
}

/// Reason why an Arch-Traitor claimed heist victory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TraitorVictoryReason {
    /// Eliminated every loyalist seat.
    EliminatedAllLoyalists,
    /// Stole the killing blow on the raid boss while betraying.
    StoleBossKillingBlow,
    /// Escaped through the extraction gate with enough vault loot.
    ExtractedWithLoot,
}

/// Terminal outcome of a completed raccoon raid session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RaidOutcome {
    /// Boss defeated with zero traitors; surviving raiders split the vault.
    CoopJointVictory {
        /// Surviving co-op seats in ascending seat order.
        survivors: Vec<SeatId>,
        /// Seats that completed their hidden agenda.
        agendas_completed: Vec<SeatId>,
    },
    /// Arch-Traitor won the 1vN showdown.
    ArchTraitorHeistVictory {
        /// Winning traitor seat.
        traitor: SeatId,
        /// Condition that clinched traitor victory.
        reason: TraitorVictoryReason,
        /// Total fragments carried out by the traitor.
        loot_escaped: u64,
        /// Seats that completed their hidden agenda.
        agendas_completed: Vec<SeatId>,
    },
    /// Free-for-all PvPvE ended with a single triumphant raccoon.
    FfaLastRaccoonStanding {
        /// Winning seat.
        winner: SeatId,
        /// Seats that completed their hidden agenda.
        agendas_completed: Vec<SeatId>,
    },
    /// All raiders were defeated by the boss.
    BossWipe {
        /// Boss HP remaining when the last raider fell.
        boss_hp_remaining: u32,
    },
}

/// Report proving exact integer conservation of fragments and unique curios.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationReport {
    /// Total Cosmic Fragments minted into the session.
    pub expected_fragments: u64,
    /// Sum of fragments currently held in vault, bounties, and player stashes.
    pub actual_fragments: u64,
    /// Total unique curios minted into the session.
    pub expected_curios: usize,
    /// Sum of curios currently held in vault, bounties, and player stashes.
    pub actual_curios: usize,
    /// Whether every curio ID appears at most once across all locations.
    pub all_curios_unique: bool,
    /// True iff fragments match exactly, curio counts match, and no curio duplicated.
    pub conserved: bool,
}

/// Scriptable action enum supporting deterministic replay logging and fuzzing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RaidAction {
    /// Advance to the next turn.
    AdvanceTurn,
    /// Deposit shared loot into the vault.
    DepositLoot {
        fragments: u64,
        curio_name: Option<String>,
        curio_rarity: Option<String>,
    },
    /// A raider strikes the shared boss.
    AttackBoss { attacker: SeatId, damage: u32 },
    /// A raider strikes another raider (allowed only after betrayal fractures alliances).
    AttackPlayer {
        attacker: SeatId,
        target: SeatId,
        damage: u32,
    },
    /// The boss hits every surviving raider equally.
    BossAoeAttack { damage: u32 },
    /// The boss focuses a single surviving raider.
    BossStrikePlayer { target: SeatId, damage: u32 },
    /// Raise a betrayal warning banner and open the loyalist response priority window.
    TriggerBetrayal { seat: SeatId },
    /// Submit a loyalist response inside the open warning window.
    RespondToBetrayal {
        seat: SeatId,
        response: BetrayalResponse,
    },
    /// Commit the open betrayal warning window into alliance fracture.
    FinalizeBetrayalWindow,
    /// Active Arch-Traitor flips the table again into full Free-For-All PvPvE.
    ChaosFlip { traitor: SeatId },
    /// Active Arch-Traitor attempts to escape with stolen vault loot.
    AttemptTraitorEscape { traitor: SeatId },
}

/// Recorded entry inside a session's replay log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaidActionRecord {
    /// Zero-based sequential index.
    pub seq: u64,
    /// Turn number when the action executed.
    pub turn_number: u32,
    /// Executed action payload.
    pub action: RaidAction,
}

/// Typed errors returned by [`crate::RaccoonRaidSession`] operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RaidError {
    /// Player roster size outside `2..=4`.
    #[error("invalid player count {0}; expected 2..=4")]
    InvalidPlayerCount(usize),
    /// Duplicate seat ID supplied during construction.
    #[error("duplicate seat id {0:?}")]
    DuplicateSeat(SeatId),
    /// Requested seat does not belong to this session.
    #[error("unknown seat id {0:?}")]
    UnknownSeat(SeatId),
    /// Operation rejected because the raid is already finished.
    #[error("raid session is already finished")]
    SessionFinished,
    /// Operation rejected while a betrayal warning window awaits resolution.
    #[error("betrayal warning window is currently pending resolution")]
    BetrayalWindowPending,
    /// Attempted to respond or finalize when no warning window is open.
    #[error("no betrayal warning window is open")]
    NoBetrayalWindow,
    /// Seat is eliminated and cannot act or be targeted.
    #[error("seat {0:?} is eliminated")]
    SeatEliminated(SeatId),
    /// Seat has already betrayed.
    #[error("seat {0:?} is already a traitor")]
    AlreadyTraitor(SeatId),
    /// Anti-griefing guard blocked betrayal before minimum turn.
    #[error("betrayal blocked on turn {current_turn}; allowed starting turn {min_turn}")]
    BetrayalTooEarly { current_turn: u32, min_turn: u32 },
    /// Anti-griefing guard blocked betrayal while vault has insufficient loot.
    #[error("betrayal blocked: vault has no loot (minimum {min_fragments} fragments or 1 curio)")]
    VaultEmptyForBetrayal { min_fragments: u64 },
    /// Anti-griefing guard blocked double-betrayal during cooldown.
    #[error("double-betrayal cooldown active until turn {ready_on_turn}")]
    DoubleBetrayalCooldown { ready_on_turn: u32 },
    /// Seat is not eligible to respond to the pending betrayal warning.
    #[error("seat {0:?} is not in the active betrayal response priority queue")]
    NotInResponseQueue(SeatId),
    /// Player-vs-player attack rejected while co-op alliance still holds.
    #[error("cannot attack fellow raider while in co-op alliance")]
    PvpDisabledInCoop,
    /// Invalid self-target action.
    #[error("seat {0:?} cannot target itself")]
    SelfTargetNotAllowed(SeatId),
    /// ChaosFlip requires Arch-Traitor mode and matching traitor seat.
    #[error("chaos flip requires active Arch-Traitor in 1vN mode")]
    ChaosFlipNotAllowed,
    /// Escape attempt requires Arch-Traitor mode, matching traitor, and sufficient loot.
    #[error("traitor escape denied: {reason}")]
    EscapeNotAllowed { reason: String },
    /// Boss is already defeated.
    #[error("raid boss is already defeated")]
    BossAlreadyDefeated,
    /// Invalid guard configuration.
    #[error("invalid betrayal guard config: {0}")]
    InvalidGuardConfig(String),
}
