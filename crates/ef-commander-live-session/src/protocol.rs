//! Typed client/server commands, explainable rejection reasons, and redacted table snapshots.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{
    AbilityEffectKind, AbilityId, ActionTarget, AttackerDeclaration, BlockerDeclaration, CardDefId,
    CardKind, Color, CommanderStatus, IllegalityReason, KeywordAbility, ManaCost, ManaPool,
    ObjectId, Phase, PlayerId, PlayerStatus, SpellTiming, SummoningSickness, TargetRequirement,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::decks::DeckId;

/// Whether a seated participant is controlled by a human client or the built-in AI driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatRole {
    /// Human-controlled client seat.
    Human,
    /// Built-in deterministic AI seat.
    Bot,
}

/// Static configuration for one seated player in a live Commander match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatConfig {
    /// Unique player identifier for this seat.
    pub seat: PlayerId,
    /// Display name shown on table plates and logs.
    pub display_name: String,
    /// Human or AI seat control mode.
    pub role: SeatRole,
    /// Chosen 100-card Commander deck blueprint.
    pub deck: DeckId,
}

/// Top-level lifecycle state of a [`crate::CommanderLiveSession`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionPhase {
    /// London Mulligan phase prior to Turn 1 main phase (CR 103.5, CR 903.11).
    Mulligan,
    /// Active rules-enforced Commander gameplay.
    ActiveGame,
    /// Terminal game-over state carrying the winning seat, if any.
    GameOver {
        /// Sole surviving player, or `None` if all seats were eliminated.
        winner: Option<PlayerId>,
    },
}

/// Typed commands submitted by a human client or AI driver to the authoritative session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientCommand {
    /// Keeps the current opening hand and places the specified cards on the bottom of the library.
    KeepHand {
        /// Cards moved to the bottom of the owner's library (exact count = paid mulligans taken).
        bottom_card_ids: Vec<ObjectId>,
    },
    /// Takes a London Mulligan (first mulligan in Commander is free, CR 903.11).
    Mulligan,
    /// Plays a land card from hand onto the battlefield (CR 305.2).
    PlayLand {
        /// Land object ID in the acting seat's hand.
        object_id: ObjectId,
    },
    /// Taps a controlled mana source for colored mana (CR 605.1).
    TapForMana {
        /// Controlled permanent object ID.
        object_id: ObjectId,
        /// Color of mana to produce.
        color: Color,
    },
    /// Casts a non-commander spell from hand (CR 601.2).
    CastSpell {
        /// Spell object ID in the acting seat's hand.
        object_id: ObjectId,
        /// Chosen targets matching the spell's target requirement.
        targets: Vec<ActionTarget>,
    },
    /// Casts a commander from the command zone, automatically applying `+2` tax per prior cast (CR 903.8).
    CastCommander {
        /// Commander object ID in the command zone.
        object_id: ObjectId,
        /// Chosen targets matching the commander's target requirement.
        targets: Vec<ActionTarget>,
    },
    /// Activates an ability on a controlled permanent (CR 602.2).
    ActivateAbility {
        /// Source permanent object ID.
        source: ObjectId,
        /// Activated ability identifier.
        ability_id: AbilityId,
        /// Chosen targets.
        targets: Vec<ActionTarget>,
    },
    /// Passes priority along APNAP order (CR 117.3d).
    PassPriority,
    /// Declares attackers during the Declare Attackers step (CR 508.1).
    DeclareAttackers {
        /// Attacker-to-defender declarations.
        declarations: Vec<AttackerDeclaration>,
    },
    /// Declares blockers during the Declare Blockers step (CR 509.1).
    DeclareBlockers {
        /// Blocker-to-attacker declarations.
        declarations: Vec<BlockerDeclaration>,
    },
    /// Concedes immediately (CR 104.3a).
    Concede,
    /// Convenience command: deterministically taps minimal lands/rocks and casts a spell or commander.
    AutoTapAndCast {
        /// Spell or commander object ID.
        object_id: ObjectId,
        /// Chosen targets.
        targets: Vec<ActionTarget>,
        /// `true` to cast from the command zone (includes commander tax).
        from_command_zone: bool,
    },
    /// Sends a table chat emote without affecting rules state or priority.
    ChatEmote {
        /// Short emote token (for example, `"gg"`, `"nice_play"`).
        emote_id: String,
        /// Display message text.
        message: String,
    },
    /// Lobby admin (seat 0 / host) request to update the active format and Rule-0 overrides.
    UpdateLobbyRuleset {
        /// Proposed format and Rule-0 policy configuration.
        ruleset: LobbyRulesetConfig,
    },
    /// Submits a custom decklist for format legality validation against the active ruleset.
    SubmitCustomDeck {
        /// Custom deck submission payload.
        deck: CustomDeckSubmission,
    },
}

/// Serializable single card entry inside a [`CustomDeckSubmission`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomDeckCardEntry {
    /// Card display name.
    pub name: String,
    /// Number of copies in this deck section.
    pub quantity: u32,
}

/// Custom decklist submitted by a player for server-side format legality checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomDeckSubmission {
    /// Player-facing deck title.
    pub name: String,
    /// Primary commander card name, when playing a commander format.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commander_name: Option<String>,
    /// Optional partner commander card name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partner_name: Option<String>,
    /// Main deck card entries (excludes commander slot when present).
    #[serde(default)]
    pub main_deck: Vec<CustomDeckCardEntry>,
    /// Optional sideboard card entries.
    #[serde(default)]
    pub sideboard: Vec<CustomDeckCardEntry>,
    /// Optional raw MTGA-format decklist text for authoritative parsing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mtga_text: Option<String>,
}

impl CustomDeckSubmission {
    /// Counts total main-deck cards including any designated commander(s).
    #[must_use]
    pub fn total_main_cards(&self) -> u32 {
        let body: u32 = self
            .main_deck
            .iter()
            .map(|c| c.quantity)
            .fold(0_u32, u32::saturating_add);
        let cmdr =
            u32::from(self.commander_name.is_some()) + u32::from(self.partner_name.is_some());
        body.saturating_add(cmdr)
    }

    /// Counts total sideboard cards.
    #[must_use]
    pub fn total_sideboard_cards(&self) -> u32 {
        self.sideboard
            .iter()
            .map(|c| c.quantity)
            .fold(0_u32, u32::saturating_add)
    }
}

/// Wire-safe, cycle-free format and Rule-0 override policy synchronized across sessions and TCP.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyRulesetConfig {
    /// Format identifier slug (e.g. `"commander"`, `"modern"`, `"tiny_leaders"`, `"sandbox"`).
    pub format_id: String,
    /// Optional custom Rule-0 preset label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_label: Option<String>,
    /// Disable the base format's built-in banlist (explicit house bans still apply).
    #[serde(default)]
    pub disable_banlist: bool,
    /// Cards explicitly unbanned by the lobby admin.
    #[serde(default)]
    pub unbanned_cards: BTreeSet<String>,
    /// Cards explicitly banned by the lobby admin.
    #[serde(default)]
    pub house_banned_cards: BTreeSet<String>,
    /// Cards explicitly restricted to 1 copy by the lobby admin.
    #[serde(default)]
    pub house_restricted_cards: BTreeSet<String>,
    /// Whether strict commander color identity is enforced.
    pub enforce_color_identity: bool,
    /// Whether hybrid mana symbols count as either color for color identity.
    #[serde(default)]
    pub hybrid_counts_as_either_color: bool,
    /// Whether planeswalkers may serve as commanders.
    #[serde(default)]
    pub allow_planeswalker_commander: bool,
    /// Whether any creature may serve as a commander.
    #[serde(default)]
    pub allow_any_creature_commander: bool,
    /// Non-basic copy limit (`Some(1)` = singleton, `Some(4)` = playset, `None` = unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_limit_override: Option<u32>,
    /// Minimum total deck size (including commander slot when applicable).
    pub min_deck_size: u32,
    /// Optional maximum total deck size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_deck_size: Option<u32>,
    /// Starting life total for every seat.
    pub starting_life: i32,
    /// Optional maximum allowed mana value per card (e.g. `Some(3)` for Tiny Leaders).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_mana_value: Option<u32>,
    /// Whether accumulating commander tax is waived.
    #[serde(default)]
    pub free_commander_tax: bool,
    /// Whether players may inspect each other's full decklists (`false` = Closed / redacted).
    #[serde(default)]
    pub decklist_visibility_open: bool,
    /// Deterministic FNV-1a ruleset hash computed by the ruleset engine.
    #[serde(default)]
    pub effective_ruleset_hash: u64,
    /// Human-readable Rule-0 diff badges broadcast to all connected lobby clients.
    #[serde(default)]
    pub diff_badges: Vec<String>,
}

impl Default for LobbyRulesetConfig {
    fn default() -> Self {
        Self::default_commander()
    }
}

impl LobbyRulesetConfig {
    /// Returns the baseline Commander (EDH) ruleset configuration.
    #[must_use]
    pub fn default_commander() -> Self {
        Self {
            format_id: "commander".to_owned(),
            custom_label: None,
            disable_banlist: false,
            unbanned_cards: BTreeSet::new(),
            house_banned_cards: BTreeSet::new(),
            house_restricted_cards: BTreeSet::new(),
            enforce_color_identity: true,
            hybrid_counts_as_either_color: false,
            allow_planeswalker_commander: false,
            allow_any_creature_commander: false,
            copy_limit_override: Some(1),
            min_deck_size: 100,
            max_deck_size: Some(100),
            starting_life: 40,
            max_mana_value: None,
            free_commander_tax: false,
            decklist_visibility_open: false,
            effective_ruleset_hash: 0,
            diff_badges: Vec::new(),
        }
    }

    /// Returns a compact human-readable lobby badge summarizing format and active Rule-0 diffs.
    #[must_use]
    pub fn display_badge(&self) -> String {
        let label = self
            .custom_label
            .as_deref()
            .unwrap_or(self.format_id.as_str());
        if self.diff_badges.is_empty() {
            label.to_owned()
        } else {
            format!("{label} (Rule-0: {} changes)", self.diff_badges.len())
        }
    }
}

/// Structured, human-readable rejection reasons suitable for Arena-style error toasts.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandRejectReason {
    /// Session cannot execute the requested command because the match has ended.
    #[error("This match is already over, so no further game actions are allowed.")]
    GameAlreadyOver,
    /// Action is invalid during the current session phase (mulligan vs active game).
    #[error("Cannot perform that action during the {current:?} phase (expected {expected:?}).")]
    WrongSessionPhase {
        /// Phase currently active.
        current: SessionPhase,
        /// Phase required by the command.
        expected: SessionPhase,
    },
    /// Unknown player seat ID.
    #[error("Player seat {player} is not seated in this session.")]
    UnknownSeat {
        /// Unrecognized player ID.
        player: PlayerId,
    },
    /// Eliminated player tried to perform a game action.
    #[error("Player {player} has already been eliminated from this match.")]
    PlayerEliminated {
        /// Eliminated player ID.
        player: PlayerId,
    },
    /// Seat already locked in its opening hand for the mulligan phase.
    #[error("You have already kept your opening hand. Wait for the remaining seats.")]
    AlreadyKeptHand,
    /// London Mulligan bottom card count or card IDs did not match requirements.
    #[error(
        "Select exactly {expected} distinct card(s) from your hand to put on the bottom (got {actual})."
    )]
    InvalidMulliganBottomSelection {
        /// Required count of bottomed cards.
        expected: usize,
        /// Supplied count or valid subset size.
        actual: usize,
    },
    /// Referenced card could not be found in the expected zone.
    #[error("Card {object_id} is not in the expected zone for that command.")]
    UnknownCard {
        /// Missing object ID.
        object_id: ObjectId,
    },
    /// Chat emote payload was empty or malformed.
    #[error("Chat emote message and identifier must not be empty.")]
    EmptyEmote,
    /// A non-admin seat attempted to update the lobby format or Rule-0 overrides.
    #[error("Only lobby admin seat {admin_seat} may update the ruleset (got seat {actor_seat}).")]
    UnauthorizedRulesetAdmin {
        /// Lobby admin seat ID.
        admin_seat: PlayerId,
        /// Seat ID that attempted the mutation.
        actor_seat: PlayerId,
    },
    /// Submitted custom deck failed validation against the active lobby ruleset.
    #[error("Deck is not legal in {format}: {reasons:?}")]
    DeckFormatIllegal {
        /// Active format identifier.
        format: String,
        /// Human-readable legality violations.
        reasons: Vec<String>,
    },
    /// Underlying Magic: The Gathering rules violation forwarded from `ef-mtg-rules`.
    #[error("{detail} ({cr_rule_ref})")]
    RulesViolation {
        /// Stable machine-readable violation code.
        code: String,
        /// Plain-language Arena toast explanation.
        detail: String,
        /// Comprehensive Rules citation.
        cr_rule_ref: String,
    },
}

impl CommandRejectReason {
    /// Converts an [`IllegalityReason`] from `ef-mtg-rules` into a toast-ready rejection.
    #[must_use]
    pub fn from_rules(reason: &IllegalityReason) -> Self {
        let code = match reason {
            IllegalityReason::GameOver => "game_over",
            IllegalityReason::NotYourPriority => "not_your_priority",
            IllegalityReason::WrongPhaseForSorcerySpeed => "wrong_phase_for_sorcery_speed",
            IllegalityReason::LandDropAlreadyUsed => "land_drop_already_used",
            IllegalityReason::InsufficientMana { .. } => "insufficient_mana",
            IllegalityReason::SummoningSickness => "summoning_sickness",
            IllegalityReason::AlreadyTapped => "already_tapped",
            IllegalityReason::HasDefender => "has_defender",
            IllegalityReason::InvalidTarget => "invalid_target",
            IllegalityReason::CommanderTaxRequired { .. } => "commander_tax_required",
            IllegalityReason::InvalidBlockerFlying => "invalid_blocker_flying",
            IllegalityReason::MenaceRequiresTwoBlockers => "menace_requires_two_blockers",
            IllegalityReason::EmptyStack => "empty_stack",
            IllegalityReason::ObjectNotInZone => "object_not_in_zone",
            IllegalityReason::NotController => "not_controller",
        };
        Self::RulesViolation {
            code: code.to_owned(),
            detail: reason.plain_language_hint(),
            cr_rule_ref: reason.cr_rule_ref().to_owned(),
        }
    }

    /// Plain-language message suitable for player-facing UI toasts.
    #[must_use]
    pub fn message(&self) -> String {
        self.to_string()
    }

    /// Comprehensive Rules citation associated with this rejection.
    #[must_use]
    pub fn cr_rule_ref(&self) -> &str {
        match self {
            Self::GameAlreadyOver => "CR 104.2",
            Self::WrongSessionPhase { .. } => "CR 103.5",
            Self::UnknownSeat { .. } | Self::PlayerEliminated { .. } => "CR 104.3",
            Self::AlreadyKeptHand | Self::InvalidMulliganBottomSelection { .. } => "CR 103.5",
            Self::UnknownCard { .. } => "CR 400.1",
            Self::EmptyEmote => "UI",
            Self::UnauthorizedRulesetAdmin { .. } => "RULE0",
            Self::DeckFormatIllegal { .. } => "DECK",
            Self::RulesViolation { cr_rule_ref, .. } => cr_rule_ref.as_str(),
        }
    }
}

/// Result emitted when a [`ClientCommand`] is accepted by the session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandOutcome {
    /// Monotonic session event sequence number.
    pub sequence: u64,
    /// Seat that issued the command.
    pub actor: PlayerId,
    /// Concise human-readable log summary.
    pub summary: String,
    /// Active session phase after executing the command.
    pub session_phase: SessionPhase,
    /// Current turn number after executing the command.
    pub turn_number: u32,
    /// Winning seat if this command ended the game.
    pub winner: Option<PlayerId>,
}

/// Redaction-safe card view for hands, battlefields, graveyards, command zone, and exile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardView {
    /// Unique object instance ID.
    pub object_id: ObjectId,
    /// Backing card definition ID.
    pub card_def_id: CardDefId,
    /// Display name.
    pub name: String,
    /// High-level card kind.
    pub kind: CardKind,
    /// Casting speed timing.
    pub timing: SpellTiming,
    /// Printed mana cost.
    pub mana_cost: ManaCost,
    /// Colors this card can tap to produce.
    pub mana_production: Vec<Color>,
    /// Effective or base `(power, toughness)` for creatures.
    pub power_toughness: Option<(i32, i32)>,
    /// Active keyword abilities.
    pub keywords: BTreeSet<KeywordAbility>,
    /// Commander designation status.
    pub commander_status: CommanderStatus,
    /// Target requirement when cast.
    pub target_requirement: TargetRequirement,
    /// Resolution effect for instants/sorceries.
    pub spell_effect: Option<AbilityEffectKind>,
    /// Owner seat.
    pub owner: PlayerId,
    /// Current controller seat.
    pub controller: PlayerId,
    /// Whether the permanent is currently tapped.
    pub tapped: bool,
    /// Summoning sickness state.
    pub summoning_sickness: SummoningSickness,
    /// Damage currently marked on the permanent.
    pub marked_damage: u32,
    /// Number of `+1/+1` counters currently on the permanent.
    pub plus_one_counters: u32,
}

/// Public entry on the LIFO stack (ordered top-to-bottom for rendering).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackItemView {
    /// Stack entry object ID.
    pub stack_item_id: ObjectId,
    /// Backing source card/permanent ID.
    pub source_object_id: ObjectId,
    /// Display name of the spell or ability.
    pub name: String,
    /// Controlling seat.
    pub controller: PlayerId,
    /// Whether the item is a spell (false = activated or triggered ability).
    pub is_spell: bool,
    /// Selected targets.
    pub targets: Vec<ActionTarget>,
    /// Short description of the effect on resolution.
    pub effect_label: String,
}

/// Public summary of a single seated player (never includes hand identities or library order).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicSeatView {
    /// Seat identifier.
    pub player: PlayerId,
    /// Display name.
    pub display_name: String,
    /// Human or AI role.
    pub role: SeatRole,
    /// Selected 100-card deck.
    pub deck_id: DeckId,
    /// Current life total.
    pub life: i32,
    /// Current poison counters.
    pub poison_counters: u32,
    /// Active or eliminated status.
    pub status: PlayerStatus,
    /// Number of hidden cards in hand (identities NEVER leaked here).
    pub hand_count: usize,
    /// Number of hidden cards in library (order NEVER leaked here).
    pub library_count: usize,
    /// Number of cards in graveyard.
    pub graveyard_count: usize,
    /// Public graveyard card views.
    pub graveyard: Vec<CardView>,
    /// Public battlefield permanents controlled by this seat.
    pub battlefield: Vec<CardView>,
    /// Public commander(s) currently in the command zone owned by this seat.
    pub command_zone: Vec<CardView>,
    /// Additional generic mana tax for casting each commander owned by this seat.
    pub commander_tax: BTreeMap<String, u32>,
    /// Current unspent mana pool.
    pub mana_pool: ManaPool,
    /// Land drops already used this turn.
    pub land_drops_used: u32,
    /// Maximum land drops allowed this turn.
    pub max_land_drops: u32,
    /// Total mulligans taken during setup.
    pub mulligans_taken: usize,
    /// Whether this seat has locked in its opening hand.
    pub has_kept_hand: bool,
    /// Number of cards this seat must place on the bottom when keeping.
    pub awaiting_bottom_count: usize,
}

/// Public combat state snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CombatView {
    /// Active attacker declarations.
    pub attackers: Vec<AttackerDeclaration>,
    /// Active blocker declarations.
    pub blockers: Vec<BlockerDeclaration>,
    /// Defending seats still eligible to declare blockers this combat.
    pub awaiting_blockers_from: Vec<PlayerId>,
}

/// Structured commander combat damage ledger entry (CR 903.10a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDamageEntry {
    /// Defending player who received the combat damage.
    pub defender: PlayerId,
    /// Commander object ID that dealt the combat damage.
    pub commander_object_id: ObjectId,
    /// Cumulative combat damage dealt (21 is lethal).
    pub damage: u32,
}

/// Legal action hint tailored exclusively for the snapshot's viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegalActionSummary {
    /// Short action category tag.
    pub action_kind: String,
    /// Primary object ID associated with the action, if any.
    pub object_id: Option<ObjectId>,
    /// Player-facing label.
    pub label: String,
    /// Comprehensive Rules citation.
    pub cr_rule_ref: String,
    /// Concrete command payload that can be submitted directly.
    pub command: ClientCommand,
}

/// Concise action log entry emitted in snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionLogEntry {
    /// Monotonic sequence number.
    pub sequence: u64,
    /// Turn number when the entry occurred.
    pub turn_number: u32,
    /// Turn phase/step when the entry occurred.
    pub phase: Phase,
    /// Seat that produced the event.
    pub actor: PlayerId,
    /// Concise human-readable description.
    pub summary: String,
}

/// Public chat emote entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmoteLogEntry {
    /// Monotonic emote sequence number.
    pub sequence: u64,
    /// Sending seat.
    pub seat: PlayerId,
    /// Emote identifier.
    pub emote_id: String,
    /// Emote text.
    pub message: String,
}

/// Strict per-seat redacted view of the entire Commander table.
///
/// Guarantees zero hidden-information leaks:
/// - `viewer_hand` contains ONLY the viewing seat's own hand identities.
/// - `seats[*]` exposes only `hand_count` and `library_count` (never identities or order).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedTableSnapshot {
    /// Viewing seat for whom this snapshot was redacted.
    pub viewer: PlayerId,
    /// Overall session lifecycle state.
    pub session_phase: SessionPhase,
    /// Current 1-based turn number.
    pub turn_number: u32,
    /// Current CR 500-514 phase/step.
    pub phase: Phase,
    /// Current active player.
    pub active_player: PlayerId,
    /// Current priority holder, if any.
    pub priority_player: Option<PlayerId>,
    /// Winning player when the game ends.
    pub winner: Option<PlayerId>,
    /// Cards in the viewer's own hand (exclusively visible to `viewer`).
    pub viewer_hand: Vec<CardView>,
    /// Count of cards in the viewer's own library (order never revealed).
    pub viewer_library_count: usize,
    /// Public per-seat views for all seated players.
    pub seats: Vec<PublicSeatView>,
    /// LIFO stack ordered top-to-bottom (index 0 resolves next).
    pub stack_top_to_bottom: Vec<StackItemView>,
    /// Public exile zone cards.
    pub exile_zone: Vec<CardView>,
    /// Current combat declarations.
    pub combat: CombatView,
    /// Commander damage matrix keyed by `"<defender_id>:<commander_object_id>"`.
    pub commander_damage_matrix: BTreeMap<String, u32>,
    /// Structured commander combat damage entries.
    pub commander_damage_entries: Vec<CommanderDamageEntry>,
    /// Legal commands available to `viewer` right now.
    pub legal_actions: Vec<LegalActionSummary>,
    /// Bounded recent action log entries.
    pub recent_log: Vec<SessionLogEntry>,
    /// Bounded recent table chat emotes.
    pub recent_emotes: Vec<EmoteLogEntry>,
    /// Deterministic replay digest of the authoritative game state.
    pub replay_digest: u64,
}
