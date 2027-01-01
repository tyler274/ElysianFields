//! Authoritative 2-4 player rules-enforced Commander live match session.
//!
//! Wraps [`ef_mtg_rules::GameEngine`] with deterministic deck shuffling,
//! London Mulligan with free first Commander mulligan (CR 103.5, CR 903.11),
//! auto-tap convenience casting, strict per-seat hidden-information redaction,
//! bounded action/emote logs, and deterministic replay digests.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{
    AbilityEffectKind, ActionLegality, ActionTarget, CardKind, Color, CommanderStatus,
    DeckValidationError, FormatRules, GameAction, GameEngine, IllegalityReason, ManaCost,
    ManaSymbol, ManaUnit, ObjectId, ObjectMetadata, Phase, PlayerId, PlayerStatus, StackItemKind,
    SummoningSickness, TapState, TargetRequirement, TurnOrderError, ZoneKind,
    validate_commander_deck,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::decks::{CommanderDeckBlueprint, deck_by_id};
use crate::protocol::{
    CardView, ClientCommand, CombatView, CommandOutcome, CommandRejectReason, CommanderDamageEntry,
    CustomDeckSubmission, EmoteLogEntry, LegalActionSummary, LobbyRulesetConfig, PublicSeatView,
    RedactedTableSnapshot, SeatConfig, SessionLogEntry, SessionPhase, StackItemView,
};

/// Minimum number of seated players in a live Commander session.
pub const MIN_SEATS: usize = 2;

/// Maximum number of seated players in a live Commander session.
pub const MAX_SEATS: usize = 4;

/// Standard opening hand size in Commander (CR 103.5).
pub const OPENING_HAND_SIZE: usize = 7;

/// Maximum number of cards that may be bottomed on London Mulligans.
const MAX_LONDON_BOTTOM: usize = OPENING_HAND_SIZE;

/// Default cap on retained action and emote log entries in session history.
const DEFAULT_MAX_LOG_ENTRIES: usize = 128;

/// Hard upper bound on retained action and emote log entries from deserialized configs.
const MAX_LOG_ENTRIES_CAP: usize = 10_000;

/// Maximum UTF-8 byte length retained for sanitized emote identifiers.
const MAX_EMOTE_ID_LEN: usize = 64;

/// Maximum UTF-8 byte length retained for sanitized emote messages.
const MAX_EMOTE_MESSAGE_LEN: usize = 280;

/// Errors returned when constructing a [`CommanderLiveSession`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SessionError {
    /// Seat count must be in `2..=4`.
    #[error("commander live session requires {MIN_SEATS}..={MAX_SEATS} seats, got {count}")]
    InvalidSeatCount {
        /// Supplied seat count.
        count: usize,
    },
    /// Duplicate player identifier in seat configuration.
    #[error("duplicate player seat id: {player}")]
    DuplicateSeat {
        /// Duplicate player ID.
        player: PlayerId,
    },
    /// Underlying turn-order initialization failed.
    #[error("turn order error: {0}")]
    TurnOrder(#[from] TurnOrderError),
    /// One of the selected Commander decks failed CR 903 validation.
    #[error("deck validation failed for seat {seat} ({deck}): {source}")]
    InvalidDeck {
        /// Seat whose deck failed validation.
        seat: PlayerId,
        /// Deck name.
        deck: String,
        /// Exact validation error.
        #[source]
        source: DeckValidationError,
    },
    /// Proposed lobby ruleset override failed validation.
    #[error("invalid ruleset configuration: {0}")]
    InvalidRuleset(String),
}

/// Configuration for initializing a [`CommanderLiveSession`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionConfig {
    /// Deterministic RNG seed used for deck shuffling and mulligans.
    pub seed: u64,
    /// Ordered list of `2..=4` participating seats.
    pub seats: Vec<SeatConfig>,
    /// Whether to automatically draw 1 card when entering a player's Draw step.
    pub auto_draw_on_turn: bool,
    /// Maximum recent action log entries returned in snapshots.
    pub max_log_entries: usize,
}

impl SessionConfig {
    /// Creates a standard configuration with automatic draw-for-turn and bounded logs.
    #[must_use]
    pub fn new(seed: u64, seats: Vec<SeatConfig>) -> Self {
        Self {
            seed,
            seats,
            auto_draw_on_turn: true,
            max_log_entries: DEFAULT_MAX_LOG_ENTRIES,
        }
    }
}

/// Per-seat London Mulligan tracking state (CR 103.5, CR 903.11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MulliganState {
    /// Total mulligans taken by this seat (including the free first Commander mulligan).
    pub mulligans_taken: usize,
    /// Number of paid mulligans taken (determines exact cards to bottom on keep).
    pub paid_mulligans: usize,
    /// Whether this seat has used its free first Commander mulligan.
    pub free_mulligan_used: bool,
    /// Whether this seat has locked in its opening hand.
    pub has_kept: bool,
}

impl MulliganState {
    const fn new() -> Self {
        Self {
            mulligans_taken: 0,
            paid_mulligans: 0,
            free_mulligan_used: false,
            has_kept: false,
        }
    }

    /// Number of cards this seat must place on the bottom of its library when keeping.
    #[must_use]
    pub fn awaiting_bottom_count(&self) -> usize {
        if self.has_kept {
            0
        } else {
            self.paid_mulligans.min(MAX_LONDON_BOTTOM)
        }
    }
}

/// Authoritative 2-4 player rules-enforced Commander live session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommanderLiveSession {
    config: SessionConfig,
    engine: GameEngine,
    session_phase: SessionPhase,
    mulligans: BTreeMap<PlayerId, MulliganState>,
    seat_lookup: BTreeMap<PlayerId, SeatConfig>,
    log: Vec<SessionLogEntry>,
    emotes: Vec<EmoteLogEntry>,
    next_log_seq: u64,
    next_emote_seq: u64,
    awaiting_blockers_from: BTreeSet<PlayerId>,
    attackers_declared_this_combat: bool,
    #[serde(default)]
    active_ruleset: LobbyRulesetConfig,
    #[serde(default)]
    custom_decks: BTreeMap<PlayerId, CustomDeckSubmission>,
}

impl CommanderLiveSession {
    /// Initializes a new authoritative session, validating all selected 100-card decks
    /// against [`validate_commander_deck`], shuffling deterministically, and dealing 7 cards.
    pub fn new(config: SessionConfig) -> Result<Self, SessionError> {
        Self::new_with_ruleset(config, LobbyRulesetConfig::default_commander())
    }

    /// Initializes a new authoritative session using an explicit [`LobbyRulesetConfig`].
    ///
    /// Preserves default Commander behavior when `ruleset` matches default Commander rules
    /// and applies starting life overrides to every seated player.
    pub fn new_with_ruleset(
        config: SessionConfig,
        ruleset: LobbyRulesetConfig,
    ) -> Result<Self, SessionError> {
        Self::new_with_ruleset_and_blueprints(config, ruleset, &BTreeMap::new())
    }

    /// Initializes a deterministic session with a Rule-0 [`LobbyRulesetConfig`] and optional
    /// per-seat [`CommanderDeckBlueprint`] overrides (supporting Partner commander pairs).
    pub fn new_with_ruleset_and_blueprints(
        config: SessionConfig,
        ruleset: LobbyRulesetConfig,
        blueprint_overrides: &BTreeMap<PlayerId, CommanderDeckBlueprint>,
    ) -> Result<Self, SessionError> {
        if ruleset.starting_life <= 0 {
            return Err(SessionError::InvalidRuleset(format!(
                "starting_life must be positive, got {}",
                ruleset.starting_life
            )));
        }
        if ruleset.min_deck_size == 0 {
            return Err(SessionError::InvalidRuleset(
                "min_deck_size must be at least 1".to_owned(),
            ));
        }
        if let Some(max_size) = ruleset.max_deck_size
            && ruleset.min_deck_size > max_size
        {
            return Err(SessionError::InvalidRuleset(format!(
                "min_deck_size {} exceeds max_deck_size {max_size}",
                ruleset.min_deck_size
            )));
        }
        if let Some(limit) = ruleset.copy_limit_override
            && limit == 0
        {
            return Err(SessionError::InvalidRuleset(
                "copy_limit_override must be at least 1".to_owned(),
            ));
        }
        if !(MIN_SEATS..=MAX_SEATS).contains(&config.seats.len()) {
            return Err(SessionError::InvalidSeatCount {
                count: config.seats.len(),
            });
        }

        let mut seat_lookup = BTreeMap::new();
        let mut player_ids = Vec::with_capacity(config.seats.len());
        let mut blueprints: Vec<(PlayerId, CommanderDeckBlueprint)> =
            Vec::with_capacity(config.seats.len());

        for seat_cfg in &config.seats {
            if seat_lookup.contains_key(&seat_cfg.seat) {
                return Err(SessionError::DuplicateSeat {
                    player: seat_cfg.seat,
                });
            }
            let blueprint = blueprint_overrides
                .get(&seat_cfg.seat)
                .cloned()
                .unwrap_or_else(|| deck_by_id(seat_cfg.deck));
            let spec = blueprint.to_commander_deck_spec();
            if let Err(source) = validate_commander_deck(&spec) {
                return Err(SessionError::InvalidDeck {
                    seat: seat_cfg.seat,
                    deck: blueprint.name,
                    source,
                });
            }
            let _ = seat_lookup.insert(seat_cfg.seat, seat_cfg.clone());
            player_ids.push(seat_cfg.seat);
            blueprints.push((seat_cfg.seat, blueprint));
        }

        let mut engine = GameEngine::new(FormatRules::Commander, player_ids.clone())?;
        // Apply Rule-0 starting life override (default Commander keeps 40 life).
        if ruleset.starting_life != 40 {
            for player_state in engine.state.game.players.values_mut() {
                player_state.life = ruleset.starting_life;
            }
        }
        let mut next_obj_id = 1u64;
        let mut mulligans = BTreeMap::new();

        for (seat_idx, (player_id, blueprint)) in blueprints.into_iter().enumerate() {
            // Register commander(s) in the shared command zone (registers CR 903.9a replacement).
            let cmd_meta = blueprint
                .commander
                .instantiate(ObjectId(next_obj_id), player_id);
            next_obj_id = next_obj_id.saturating_add(1);
            engine.register_card_in_zone(cmd_meta, ZoneKind::Command, None);
            if let Some(partner) = blueprint.partner_commander {
                let partner_meta = partner.instantiate(ObjectId(next_obj_id), player_id);
                next_obj_id = next_obj_id.saturating_add(1);
                engine.register_card_in_zone(partner_meta, ZoneKind::Command, None);
            }

            // Instantiate and deterministically shuffle the 99-card main deck.
            let mut library_cards: Vec<ObjectMetadata> = blueprint
                .main_deck
                .iter()
                .map(|tpl| {
                    let meta = tpl.instantiate(ObjectId(next_obj_id), player_id);
                    next_obj_id = next_obj_id.saturating_add(1);
                    meta
                })
                .collect();

            let shuffle_seed = config
                .seed
                .wrapping_add((seat_idx as u64 + 1).wrapping_mul(ef_core::prng::SPLITMIX_INCREMENT))
                .wrapping_add(u64::from(player_id.0).wrapping_mul(ef_core::prng::SPLITMIX_MIX_1));
            shuffle_deterministic(&mut library_cards, shuffle_seed);

            for meta in library_cards {
                engine.register_card_in_zone(meta, ZoneKind::Library, Some(player_id));
            }

            let _ = mulligans.insert(player_id, MulliganState::new());
        }

        let mut session = Self {
            config,
            engine,
            session_phase: SessionPhase::Mulligan,
            mulligans,
            seat_lookup,
            log: Vec::new(),
            emotes: Vec::new(),
            next_log_seq: 1,
            next_emote_seq: 1,
            awaiting_blockers_from: BTreeSet::new(),
            attackers_declared_this_combat: false,
            active_ruleset: ruleset,
            custom_decks: BTreeMap::new(),
        };

        for player_id in player_ids {
            let _ = session.draw_cards_internal(player_id, OPENING_HAND_SIZE);
        }

        session.push_log(
            PlayerId(0),
            format!(
                "Match initialized with {} seats [{}] (London Mulligan; first mulligan is free).",
                session.config.seats.len(),
                session.active_ruleset.display_badge()
            ),
        );

        Ok(session)
    }

    /// Initializes a deterministic 4-player Commander session and plays genuine legal
    /// MTG turns through `submit_command` into seat 0's third turn (engine turn 9)
    /// Declare Blockers with active declared attackers, active declared blockers, and
    /// targeted instants on the stack targeting both permanents and a player.
    ///
    /// Uses seats `PlayerId(0..=3)` (Seat 0 is human) so the WASM client can mount it
    /// directly without seat remapping. Every card comes from the four validated 100-card
    /// starter decks; only each seat's opening 7-card hand order is staged from its own
    /// deck so the scenario succeeds deterministically for every `seed`.
    pub fn new_mid_combat_stack_showcase(seed: u64) -> Result<Self, SessionError> {
        use crate::decks::DeckId;
        use crate::protocol::SeatRole;
        use ef_mtg_rules::{AttackerDeclaration, BlockerDeclaration, CombatStep};

        let seats = vec![
            SeatConfig {
                seat: PlayerId(0),
                display_name: "Trailblazer".to_owned(),
                role: SeatRole::Human,
                deck: DeckId::AstralExpress,
            },
            SeatConfig {
                seat: PlayerId(1),
                display_name: "Dan Heng (AI)".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::BelobogCitadel,
            },
            SeatConfig {
                seat: PlayerId(2),
                display_name: "March 7th (AI)".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::XianzhouLuofu,
            },
            SeatConfig {
                seat: PlayerId(3),
                display_name: "Welt (AI)".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::PenaconyReverie,
            },
        ];

        let mut session = Self::new(SessionConfig::new(seed, seats))?;
        let [p0, p1, p2, p3] = [PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)];

        // Stage genuine cards from each seat's own validated deck into its opening hand.
        let p0_staged = session.stage_opening_hand_cards(
            p0,
            &[
                "ae_land_00", // Parlor Car Command Tower (W/U)
                "ae_land_01", // Astral Rail Sanctuary (W/U)
                "ae_land_02", // Herta Observation Deck (W/U)
                "ae_crea_01", // Data Bank Archivist ({U}, 1/2 ground)
                "ae_crea_03", // Skyward Herald ({1}{W}, 2/2 Flying)
                "ae_inst_04", // Gravity Snare ({1}{W}, destroy target creature)
            ],
        );
        let p1_staged = session.stage_opening_hand_cards(
            p1,
            &[
                "bl_land_00", // Qlipoth Fort Command Tower (W/R)
                "bl_land_01", // Snowplain Garrison (W/R)
                "bl_crea_00", // Silvermane Recruit ({W}, 2/1 ground)
                "bl_inst_00", // Geomarrow Bolt ({1}{W}, 4 dmg to opponent)
            ],
        );
        let p2_staged = session.stage_opening_hand_cards(
            p2,
            &[
                "xz_land_00", // Seat of Divine Foresight (B/G)
                "xz_land_01", // Ambrosial Arbor Grove (B/G)
                "xz_crea_01", // Arbor Sprout ({G}, 1/2 Reach)
                "xz_inst_00", // Ten-Lords Sentence ({1}{B}, destroy target creature)
            ],
        );
        let p3_staged = session.stage_opening_hand_cards(
            p3,
            &[
                "pn_land_00", // Reverie Hotel Command Tower (U/B)
                "pn_land_01", // Golden Hour Promenade (U/B)
                "pn_crea_00", // Dream Bubble Sprite ({U}, 1/1 Flying)
                "pn_inst_01", // Nightcap Drain ({1}{B}, 3 dmg to opponent)
            ],
        );

        let err = |msg: String| SessionError::InvalidRuleset(msg);
        let submit =
            |s: &mut Self, seat: PlayerId, cmd: ClientCommand| -> Result<(), SessionError> {
                s.submit_command(seat, cmd)
                    .map(|_| ())
                    .map_err(|r| err(format!("showcase command rejected for {seat}: {r}")))
            };

        for seat in [p0, p1, p2, p3] {
            submit(
                &mut session,
                seat,
                ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            )?;
        }

        // Turn 1: each seat plays a dual land and casts a 1-drop creature.
        let t1_plays = [
            (p0, p0_staged[0], p0_staged[3]),
            (p1, p1_staged[0], p1_staged[2]),
            (p2, p2_staged[0], p2_staged[2]),
            (p3, p3_staged[0], p3_staged[2]),
        ];
        for (seat, land, crea) in t1_plays {
            session.advance_to_precombat_main_of(seat)?;
            submit(
                &mut session,
                seat,
                ClientCommand::PlayLand { object_id: land },
            )?;
            submit(
                &mut session,
                seat,
                ClientCommand::AutoTapAndCast {
                    object_id: crea,
                    targets: Vec::new(),
                    from_command_zone: false,
                },
            )?;
            session.pass_until_turn_advances_from(seat)?;
        }

        // Turn 2: each seat plays a second dual land; p0 also casts a 2-drop flyer.
        session.advance_to_precombat_main_of(p0)?;
        submit(
            &mut session,
            p0,
            ClientCommand::PlayLand {
                object_id: p0_staged[1],
            },
        )?;
        submit(
            &mut session,
            p0,
            ClientCommand::AutoTapAndCast {
                object_id: p0_staged[4],
                targets: Vec::new(),
                from_command_zone: false,
            },
        )?;
        session.pass_until_turn_advances_from(p0)?;

        for (seat, land) in [(p1, p1_staged[1]), (p2, p2_staged[1]), (p3, p3_staged[1])] {
            session.advance_to_precombat_main_of(seat)?;
            submit(
                &mut session,
                seat,
                ClientCommand::PlayLand { object_id: land },
            )?;
            session.pass_until_turn_advances_from(seat)?;
        }

        // Turn 3 (p0): play 3rd dual land, declare 2 attackers (p1 & p2), declare 2 blockers.
        session.advance_to_precombat_main_of(p0)?;
        submit(
            &mut session,
            p0,
            ClientCommand::PlayLand {
                object_id: p0_staged[2],
            },
        )?;
        session.advance_to_phase_checked(Phase::Combat(CombatStep::DeclareAttackers))?;

        let atk_ground = p0_staged[3]; // Data Bank Archivist (1/2) -> p1
        let atk_flyer = p0_staged[4]; // Skyward Herald (2/2 Flying) -> p2
        let blk_p1 = p1_staged[2]; // Silvermane Recruit (2/1) blocks atk_ground
        let blk_p2 = p2_staged[2]; // Arbor Sprout (1/2 Reach) blocks atk_flyer

        submit(
            &mut session,
            p0,
            ClientCommand::DeclareAttackers {
                declarations: vec![
                    AttackerDeclaration {
                        attacker: atk_ground,
                        defender: p1,
                    },
                    AttackerDeclaration {
                        attacker: atk_flyer,
                        defender: p2,
                    },
                ],
            },
        )?;

        session.advance_to_phase_checked(Phase::Combat(CombatStep::DeclareBlockers))?;

        submit(
            &mut session,
            p1,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: blk_p1,
                    attacker: atk_ground,
                }],
            },
        )?;
        submit(
            &mut session,
            p2,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: blk_p2,
                    attacker: atk_flyer,
                }],
            },
        )?;

        // Cast 4 genuine targeted instants onto the stack (Permanent & Player targets),
        // finishing with priority back on Seat 0 (the human player).
        submit(
            &mut session,
            p0,
            ClientCommand::AutoTapAndCast {
                object_id: p0_staged[5],
                targets: vec![ActionTarget::Permanent(blk_p1)],
                from_command_zone: false,
            },
        )?;
        submit(&mut session, p0, ClientCommand::PassPriority)?;

        submit(
            &mut session,
            p1,
            ClientCommand::AutoTapAndCast {
                object_id: p1_staged[3],
                targets: vec![ActionTarget::Player(p0)],
                from_command_zone: false,
            },
        )?;
        submit(&mut session, p1, ClientCommand::PassPriority)?;

        submit(
            &mut session,
            p2,
            ClientCommand::AutoTapAndCast {
                object_id: p2_staged[3],
                targets: vec![ActionTarget::Permanent(atk_flyer)],
                from_command_zone: false,
            },
        )?;
        submit(&mut session, p2, ClientCommand::PassPriority)?;

        submit(
            &mut session,
            p3,
            ClientCommand::AutoTapAndCast {
                object_id: p3_staged[3],
                targets: vec![ActionTarget::Player(p0)],
                from_command_zone: false,
            },
        )?;
        submit(&mut session, p3, ClientCommand::PassPriority)?;

        if session.priority_player() != Some(p0) {
            return Err(err(format!(
                "showcase expected priority on {p0}, got {:?}",
                session.priority_player()
            )));
        }

        Ok(session)
    }

    fn stage_opening_hand_cards(&mut self, seat: PlayerId, def_ids: &[&str]) -> Vec<ObjectId> {
        let mut pool = self.drain_zone_objects(ZoneKind::Hand, Some(seat));
        pool.extend(self.drain_zone_objects(ZoneKind::Library, Some(seat)));

        let mut hand = Vec::with_capacity(OPENING_HAND_SIZE);
        let mut chosen = Vec::with_capacity(def_ids.len());
        for wanted in def_ids {
            if let Some(pos) = pool.iter().position(|id| {
                self.engine
                    .state
                    .objects
                    .get(id)
                    .is_some_and(|m| m.card_def_id.as_str() == *wanted)
            }) {
                let id = pool.remove(pos);
                chosen.push(id);
                hand.push(id);
            }
        }
        while hand.len() < OPENING_HAND_SIZE && !pool.is_empty() {
            hand.push(pool.remove(0));
        }

        if let Some(library) = self.find_zone_mut(ZoneKind::Library, Some(seat)) {
            for id in pool.into_iter().rev() {
                library.push_top(id);
            }
        }
        if let Some(hand_zone) = self.find_zone_mut(ZoneKind::Hand, Some(seat)) {
            for id in hand.into_iter().rev() {
                hand_zone.push_top(id);
            }
        }

        chosen
    }

    fn advance_to_phase_checked(&mut self, target: Phase) -> Result<(), SessionError> {
        for _ in 0..64 {
            if self.phase() == target {
                return Ok(());
            }
            let holder = self.priority_player().ok_or_else(|| {
                SessionError::InvalidRuleset(format!(
                    "showcase lost priority while advancing to {target:?} (at {:?})",
                    self.phase()
                ))
            })?;
            self.submit_command(holder, ClientCommand::PassPriority)
                .map_err(|r| {
                    SessionError::InvalidRuleset(format!(
                        "showcase pass priority rejected for {holder}: {r}"
                    ))
                })?;
        }
        Err(SessionError::InvalidRuleset(format!(
            "showcase failed to reach phase {target:?} (stuck at {:?})",
            self.phase()
        )))
    }

    fn advance_to_precombat_main_of(&mut self, seat: PlayerId) -> Result<(), SessionError> {
        for _ in 0..160 {
            if self.active_player() == seat && self.phase() == Phase::PrecombatMain {
                return Ok(());
            }
            let holder = self.priority_player().ok_or_else(|| {
                SessionError::InvalidRuleset(format!(
                    "showcase lost priority while advancing to {seat} PrecombatMain"
                ))
            })?;
            self.submit_command(holder, ClientCommand::PassPriority)
                .map_err(|r| {
                    SessionError::InvalidRuleset(format!(
                        "showcase pass priority rejected for {holder}: {r}"
                    ))
                })?;
        }
        Err(SessionError::InvalidRuleset(format!(
            "showcase failed to reach {seat} PrecombatMain (at {} {:?})",
            self.active_player(),
            self.phase()
        )))
    }

    fn pass_until_turn_advances_from(&mut self, seat: PlayerId) -> Result<(), SessionError> {
        for _ in 0..160 {
            if self.active_player() != seat {
                return Ok(());
            }
            let holder = self.priority_player().ok_or_else(|| {
                SessionError::InvalidRuleset(format!(
                    "showcase lost priority while passing {seat}'s turn"
                ))
            })?;
            self.submit_command(holder, ClientCommand::PassPriority)
                .map_err(|r| {
                    SessionError::InvalidRuleset(format!(
                        "showcase pass priority rejected for {holder}: {r}"
                    ))
                })?;
        }
        Err(SessionError::InvalidRuleset(format!(
            "showcase failed to advance turn past {seat}"
        )))
    }

    /// Returns the active [`LobbyRulesetConfig`] governing this session.
    #[must_use]
    pub const fn active_ruleset(&self) -> &LobbyRulesetConfig {
        &self.active_ruleset
    }

    /// Returns the designated lobby admin seat (first configured seat, normally `PlayerId(1)` / wire seat `0`).
    #[must_use]
    pub fn admin_seat(&self) -> PlayerId {
        self.config.seats.first().map_or(PlayerId(1), |s| s.seat)
    }

    /// Returns the accepted custom deck submission for `seat`, if any.
    #[must_use]
    pub fn custom_deck_for_seat(&self, seat: PlayerId) -> Option<&CustomDeckSubmission> {
        self.custom_decks.get(&seat)
    }

    /// Returns a read-only reference to the session configuration.
    #[must_use]
    pub const fn config(&self) -> &SessionConfig {
        &self.config
    }

    /// Returns a read-only reference to the underlying [`GameEngine`].
    #[must_use]
    pub const fn engine(&self) -> &GameEngine {
        &self.engine
    }

    /// Returns a mutable reference to the underlying [`GameEngine`] for scenario setup/tests.
    pub const fn engine_mut(&mut self) -> &mut GameEngine {
        &mut self.engine
    }

    /// Returns the current lifecycle phase of the session.
    #[must_use]
    pub const fn session_phase(&self) -> SessionPhase {
        self.session_phase
    }

    /// Returns `true` when the session has ended.
    #[must_use]
    pub const fn is_game_over(&self) -> bool {
        matches!(self.session_phase, SessionPhase::GameOver { .. })
    }

    /// Returns the winning player if the game has concluded with a single survivor.
    #[must_use]
    pub fn winner(&self) -> Option<PlayerId> {
        self.engine.winner()
    }

    /// Returns the current 1-based turn number.
    #[must_use]
    pub fn turn_number(&self) -> u32 {
        self.engine.state.game.turn_order.turn_number()
    }

    /// Returns the current CR 500-514 step or phase.
    #[must_use]
    pub fn phase(&self) -> Phase {
        self.engine.state.game.phase
    }

    /// Returns the currently active player.
    #[must_use]
    pub fn active_player(&self) -> PlayerId {
        self.engine.state.game.turn_order.active_player()
    }

    /// Returns the player who currently holds priority, if any.
    #[must_use]
    pub fn priority_player(&self) -> Option<PlayerId> {
        self.engine.state.game.priority.holder()
    }

    /// Returns all seated player IDs in fixed seating order.
    #[must_use]
    pub fn seat_ids(&self) -> Vec<PlayerId> {
        self.config.seats.iter().map(|s| s.seat).collect()
    }

    /// Returns seat configuration metadata for `seat`, if present.
    #[must_use]
    pub fn seat_config(&self, seat: PlayerId) -> Option<&SeatConfig> {
        self.seat_lookup.get(&seat)
    }

    /// Returns the London Mulligan state for `seat`, if present.
    #[must_use]
    pub fn mulligan_state(&self, seat: PlayerId) -> Option<&MulliganState> {
        self.mulligans.get(&seat)
    }

    /// Returns defending seats that still need to declare blockers (or pass) this combat.
    #[must_use]
    pub fn awaiting_blockers_from(&self) -> Vec<PlayerId> {
        self.awaiting_blockers_from.iter().copied().collect()
    }

    /// Returns whether the active player already submitted an attacker declaration this combat.
    #[must_use]
    pub const fn attackers_declared_this_combat(&self) -> bool {
        self.attackers_declared_this_combat
    }

    /// Returns the full bounded session action log.
    #[must_use]
    pub fn action_log(&self) -> &[SessionLogEntry] {
        &self.log
    }

    /// Validates and executes a typed [`ClientCommand`] on behalf of `seat`.
    pub fn submit_command(
        &mut self,
        seat: PlayerId,
        command: ClientCommand,
    ) -> Result<CommandOutcome, CommandRejectReason> {
        if !self.seat_lookup.contains_key(&seat) {
            return Err(CommandRejectReason::UnknownSeat { player: seat });
        }

        // Chat emotes never alter rules state and are allowed even after elimination/game end.
        if let ClientCommand::ChatEmote { emote_id, message } = command {
            return self.handle_emote(seat, emote_id, message);
        }

        if self.is_game_over() || self.engine.winner().is_some() {
            return Err(CommandRejectReason::GameAlreadyOver);
        }

        let Some(player_state) = self.engine.state.game.players.get(&seat) else {
            return Err(CommandRejectReason::UnknownSeat { player: seat });
        };
        if player_state.status != PlayerStatus::Active {
            return Err(CommandRejectReason::PlayerEliminated { player: seat });
        }

        // Lobby admin ruleset update & custom deck validation (only before active game begins).
        if let ClientCommand::UpdateLobbyRuleset { ruleset } = command {
            if self.session_phase != SessionPhase::Mulligan {
                return Err(CommandRejectReason::WrongSessionPhase {
                    current: self.session_phase,
                    expected: SessionPhase::Mulligan,
                });
            }
            let admin_seat = self.admin_seat();
            validate_ruleset_update(admin_seat, seat, &ruleset)?;
            for player_state in self.engine.state.game.players.values_mut() {
                player_state.life = ruleset.starting_life;
            }
            let badge = ruleset.display_badge();
            self.active_ruleset = ruleset;
            let summary = format!("Ruleset updated to {badge}.");
            let seq = self.push_log(seat, summary.clone());
            return Ok(CommandOutcome {
                sequence: seq,
                actor: seat,
                summary,
                session_phase: self.session_phase,
                turn_number: self.turn_number(),
                winner: self.winner(),
            });
        }

        if let ClientCommand::SubmitCustomDeck { deck } = command {
            if self.session_phase != SessionPhase::Mulligan {
                return Err(CommandRejectReason::WrongSessionPhase {
                    current: self.session_phase,
                    expected: SessionPhase::Mulligan,
                });
            }
            validate_custom_deck_against_policy(&deck, &self.active_ruleset)?;
            let deck_name = deck.name.clone();
            let _ = self.custom_decks.insert(seat, deck);
            let summary = format!(
                "Custom deck '{deck_name}' accepted for {}.",
                self.active_ruleset.format_id
            );
            let seq = self.push_log(seat, summary.clone());
            return Ok(CommandOutcome {
                sequence: seq,
                actor: seat,
                summary,
                session_phase: self.session_phase,
                turn_number: self.turn_number(),
                winner: self.winner(),
            });
        }

        let summary = match command {
            ClientCommand::KeepHand { bottom_card_ids } => {
                self.handle_keep_hand(seat, bottom_card_ids)?
            }
            ClientCommand::Mulligan => self.handle_mulligan(seat)?,
            ClientCommand::Concede => self.handle_concede(seat)?,
            ClientCommand::PlayLand { object_id } => {
                self.ensure_active_game()?;
                self.apply_engine_action(seat, GameAction::PlayLand { object_id })?
            }
            ClientCommand::TapForMana { object_id, color } => {
                self.ensure_active_game()?;
                if let Some(perm) = self.engine.state.game.permanents.get(&object_id)
                    && perm.controller == seat
                    && perm.tapped_state == TapState::Untapped
                    && let Some(meta) = self.engine.state.objects.get(&object_id)
                    && !meta.mana_production.contains(&color)
                {
                    let detail = if meta.mana_production.is_empty() {
                        format!("{} cannot produce {} mana.", meta.name, color.code())
                    } else {
                        let produced = meta
                            .mana_production
                            .iter()
                            .map(|c| c.code().to_string())
                            .collect::<Vec<_>>()
                            .join("/");
                        format!(
                            "{} cannot produce {} mana (produces {produced}).",
                            meta.name,
                            color.code()
                        )
                    };
                    return Err(CommandRejectReason::RulesViolation {
                        code: "wrong_mana_color".to_owned(),
                        detail,
                        cr_rule_ref: "CR 605.1a".to_owned(),
                    });
                }
                self.apply_engine_action(seat, GameAction::TapForMana { object_id, color })?
            }
            ClientCommand::CastSpell { object_id, targets } => {
                self.ensure_active_game()?;
                self.apply_engine_action(
                    seat,
                    GameAction::CastSpell {
                        object_id,
                        targets,
                        from_command_zone: false,
                    },
                )?
            }
            ClientCommand::CastCommander { object_id, targets } => {
                self.ensure_active_game()?;
                self.apply_engine_action(
                    seat,
                    GameAction::CastSpell {
                        object_id,
                        targets,
                        from_command_zone: true,
                    },
                )?
            }
            ClientCommand::ActivateAbility {
                source,
                ability_id,
                targets,
            } => {
                self.ensure_active_game()?;
                self.apply_engine_action(
                    seat,
                    GameAction::ActivateAbility {
                        source,
                        ability_id,
                        targets,
                    },
                )?
            }
            ClientCommand::DeclareAttackers { declarations } => {
                self.ensure_active_game()?;
                if self.phase() == Phase::Combat(ef_mtg_rules::CombatStep::DeclareAttackers)
                    && self.active_player() == seat
                    && self.priority_player() == Some(seat)
                {
                    if self.attackers_declared_this_combat {
                        return Err(CommandRejectReason::RulesViolation {
                            code: "attackers_already_declared".to_owned(),
                            detail: "Attackers have already been declared for this combat step."
                                .to_owned(),
                            cr_rule_ref: "CR 508.1".to_owned(),
                        });
                    }
                    if let Some(non_creature) =
                        self.first_non_creature_name(declarations.iter().map(|d| d.attacker))
                    {
                        return Err(CommandRejectReason::RulesViolation {
                            code: "not_a_creature".to_owned(),
                            detail: format!("{non_creature} is not a creature and cannot attack."),
                            cr_rule_ref: "CR 508.1a".to_owned(),
                        });
                    }
                }
                let msg =
                    self.apply_engine_action(seat, GameAction::DeclareAttackers { declarations })?;
                self.attackers_declared_this_combat = true;
                msg
            }
            ClientCommand::DeclareBlockers { declarations } => {
                self.ensure_active_game()?;
                if self.phase() != Phase::Combat(ef_mtg_rules::CombatStep::DeclareBlockers) {
                    return Err(CommandRejectReason::from_rules(
                        &IllegalityReason::WrongPhaseForSorcerySpeed,
                    ));
                }
                if !self.awaiting_blockers_from.contains(&seat) {
                    return Err(CommandRejectReason::from_rules(
                        &IllegalityReason::NotYourPriority,
                    ));
                }
                if let Some(non_creature) =
                    self.first_non_creature_name(declarations.iter().map(|d| d.blocker))
                {
                    return Err(CommandRejectReason::RulesViolation {
                        code: "not_a_creature".to_owned(),
                        detail: format!("{non_creature} is not a creature and cannot block."),
                        cr_rule_ref: "CR 509.1a".to_owned(),
                    });
                }
                let msg =
                    self.apply_engine_action(seat, GameAction::DeclareBlockers { declarations })?;
                let _ = self.awaiting_blockers_from.remove(&seat);
                msg
            }
            ClientCommand::PassPriority => {
                self.ensure_active_game()?;
                self.handle_pass_priority(seat)?
            }
            ClientCommand::AutoTapAndCast {
                object_id,
                targets,
                from_command_zone,
            } => {
                self.ensure_active_game()?;
                self.handle_auto_tap_and_cast(seat, object_id, targets, from_command_zone)?
            }
            ClientCommand::ChatEmote { .. }
            | ClientCommand::UpdateLobbyRuleset { .. }
            | ClientCommand::SubmitCustomDeck { .. } => unreachable!("handled above"),
        };

        self.post_command_housekeeping();
        let seq = self.push_log(seat, summary.clone());

        Ok(CommandOutcome {
            sequence: seq,
            actor: seat,
            summary,
            session_phase: self.session_phase,
            turn_number: self.turn_number(),
            winner: self.winner(),
        })
    }

    /// Computes a deterministic FNV-1a 64-bit replay digest of the authoritative session state.
    #[must_use]
    pub fn replay_digest(&self) -> u64 {
        #[derive(Serialize)]
        struct DigestPayload<'a> {
            session_phase: SessionPhase,
            mulligans: &'a BTreeMap<PlayerId, MulliganState>,
            state: &'a ef_mtg_rules::SimulationState,
            attackers_declared: bool,
            awaiting_blockers: &'a BTreeSet<PlayerId>,
        }

        let payload = DigestPayload {
            session_phase: self.session_phase,
            mulligans: &self.mulligans,
            state: &self.engine.state,
            attackers_declared: self.attackers_declared_this_combat,
            awaiting_blockers: &self.awaiting_blockers_from,
        };
        let bytes = serde_json::to_vec(&payload).unwrap_or_default();
        fnv1a_64(&bytes)
    }

    /// Builds a strict per-seat [`RedactedTableSnapshot`] with ZERO hidden-info leaks.
    ///
    /// - `viewer_hand` contains only `viewer`'s own cards.
    /// - Other players' hands are exposed strictly as `hand_count`.
    /// - Every player's library (including `viewer`'s own) is exposed strictly as `library_count`.
    pub fn snapshot_for(
        &self,
        viewer: PlayerId,
    ) -> Result<RedactedTableSnapshot, CommandRejectReason> {
        if !self.seat_lookup.contains_key(&viewer) {
            return Err(CommandRejectReason::UnknownSeat { player: viewer });
        }

        let viewer_hand = self
            .zone_objects(ZoneKind::Hand, Some(viewer))
            .into_iter()
            .filter_map(|id| self.build_card_view(id))
            .collect();
        let viewer_library_count = self.zone_objects(ZoneKind::Library, Some(viewer)).len();

        let mut seats = Vec::with_capacity(self.config.seats.len());
        for seat_cfg in &self.config.seats {
            let pid = seat_cfg.seat;
            let pstate = self
                .engine
                .state
                .game
                .players
                .get(&pid)
                .ok_or(CommandRejectReason::UnknownSeat { player: pid })?;
            let mull = self
                .mulligans
                .get(&pid)
                .cloned()
                .unwrap_or_else(MulliganState::new);

            let battlefield = self
                .engine
                .state
                .game
                .permanents
                .iter()
                .filter(|(_, perm)| perm.controller == pid)
                .filter_map(|(&obj_id, _)| self.build_card_view(obj_id))
                .collect();

            let graveyard_ids = self.zone_objects(ZoneKind::Graveyard, Some(pid));
            let graveyard: Vec<CardView> = graveyard_ids
                .iter()
                .filter_map(|&id| self.build_card_view(id))
                .collect();

            let command_zone_ids: Vec<ObjectId> = self
                .zone_objects(ZoneKind::Command, None)
                .into_iter()
                .filter(|id| {
                    self.engine
                        .state
                        .objects
                        .get(id)
                        .is_some_and(|meta| meta.owner == pid)
                })
                .collect();
            let command_zone: Vec<CardView> = command_zone_ids
                .iter()
                .filter_map(|&id| self.build_card_view(id))
                .collect();

            let mut commander_tax = BTreeMap::new();
            for (&obj_id, meta) in &self.engine.state.objects {
                if meta.owner == pid && meta.commander_status == CommanderStatus::Commander {
                    let tax = self
                        .engine
                        .state
                        .game
                        .commander_tracker
                        .commander_tax(obj_id);
                    let _ = commander_tax.insert(obj_id.0.to_string(), tax);
                }
            }

            let hand_count = self.zone_objects(ZoneKind::Hand, Some(pid)).len();
            let library_count = self.zone_objects(ZoneKind::Library, Some(pid)).len();
            let land_drops_used = self
                .engine
                .state
                .land_drops_used
                .get(&pid)
                .copied()
                .unwrap_or(0);
            let max_land_drops = self
                .engine
                .state
                .max_land_drops
                .get(&pid)
                .copied()
                .unwrap_or(1);

            let clean_display_name = sanitize_display_text(&seat_cfg.display_name, 64);
            let display_name = if clean_display_name.is_empty() {
                format!("Player {}", pid.0)
            } else {
                clean_display_name
            };
            seats.push(PublicSeatView {
                player: pid,
                display_name,
                role: seat_cfg.role,
                deck_id: seat_cfg.deck,
                life: pstate.life,
                poison_counters: pstate.poison_counters,
                status: pstate.status,
                hand_count,
                library_count,
                graveyard_count: graveyard.len(),
                graveyard,
                battlefield,
                command_zone,
                commander_tax,
                mana_pool: pstate.mana_pool,
                land_drops_used,
                max_land_drops,
                mulligans_taken: mull.mulligans_taken,
                has_kept_hand: mull.has_kept,
                awaiting_bottom_count: mull.awaiting_bottom_count(),
            });
        }

        let stack_top_to_bottom = self
            .engine
            .state
            .game
            .stack
            .iter_top_down()
            .map(|item| {
                let payload = self.engine.state.stack_payloads.get(&item.id);
                let (source_object_id, is_spell) = match &item.kind {
                    StackItemKind::Spell { object_id, .. } => (*object_id, true),
                    StackItemKind::ActivatedAbility { source, .. }
                    | StackItemKind::TriggeredAbility { source, .. } => (*source, false),
                };
                let name =
                    payload.map_or_else(|| self.object_name(source_object_id), |p| p.name.clone());
                let targets = payload.map_or_else(Vec::new, |p| p.targets.clone());
                let effect_label = payload
                    .and_then(|p| p.effect.as_ref())
                    .map_or_else(|| "Resolve permanent".to_owned(), format_effect_label);
                StackItemView {
                    stack_item_id: item.id,
                    source_object_id,
                    name,
                    controller: item.controller(),
                    is_spell,
                    targets,
                    effect_label,
                }
            })
            .collect();

        let exile_zone = self
            .zone_objects(ZoneKind::Exile, None)
            .into_iter()
            .filter_map(|id| self.build_card_view(id))
            .collect();

        let mut commander_damage_matrix = BTreeMap::new();
        let mut commander_damage_entries = Vec::new();
        for (&(defender, commander_object_id), &damage) in
            &self.engine.state.game.commander_tracker.combat_damage
        {
            let key = format!("{}:{}", defender.0, commander_object_id.0);
            let _ = commander_damage_matrix.insert(key, damage);
            commander_damage_entries.push(CommanderDamageEntry {
                defender,
                commander_object_id,
                damage,
            });
        }

        let legal_actions = self.compute_legal_actions_for_viewer(viewer);

        Ok(RedactedTableSnapshot {
            viewer,
            session_phase: self.session_phase,
            turn_number: self.turn_number(),
            phase: self.phase(),
            active_player: self.active_player(),
            priority_player: self.priority_player(),
            winner: self.winner(),
            viewer_hand,
            viewer_library_count,
            seats,
            stack_top_to_bottom,
            exile_zone,
            combat: CombatView {
                attackers: self.engine.state.current_attackers.clone(),
                blockers: self.engine.state.current_blockers.clone(),
                awaiting_blockers_from: self.awaiting_blockers_from(),
            },
            commander_damage_matrix,
            commander_damage_entries,
            legal_actions,
            recent_log: self.log.clone(),
            recent_emotes: self.emotes.clone(),
            replay_digest: self.replay_digest(),
        })
    }

    fn ensure_active_game(&self) -> Result<(), CommandRejectReason> {
        if self.session_phase == SessionPhase::ActiveGame {
            Ok(())
        } else {
            Err(CommandRejectReason::WrongSessionPhase {
                current: self.session_phase,
                expected: SessionPhase::ActiveGame,
            })
        }
    }

    fn handle_emote(
        &mut self,
        seat: PlayerId,
        emote_id: String,
        message: String,
    ) -> Result<CommandOutcome, CommandRejectReason> {
        let clean_id = sanitize_display_text(&emote_id, MAX_EMOTE_ID_LEN);
        let clean_msg = sanitize_display_text(&message, MAX_EMOTE_MESSAGE_LEN);
        if clean_id.is_empty() || clean_msg.is_empty() {
            return Err(CommandRejectReason::EmptyEmote);
        }
        let seq = self.next_emote_seq;
        self.next_emote_seq = self.next_emote_seq.saturating_add(1);
        let summary = format!("{seat} emote [{clean_id}]: {clean_msg}");
        self.emotes.push(EmoteLogEntry {
            sequence: seq,
            seat,
            emote_id: clean_id,
            message: clean_msg,
        });
        let cap = self.config.max_log_entries.clamp(1, MAX_LOG_ENTRIES_CAP);
        if self.emotes.len() > cap {
            let drain = self.emotes.len() - cap;
            let _ = self.emotes.drain(0..drain);
        }
        Ok(CommandOutcome {
            sequence: seq,
            actor: seat,
            summary,
            session_phase: self.session_phase,
            turn_number: self.turn_number(),
            winner: self.winner(),
        })
    }

    fn handle_mulligan(&mut self, seat: PlayerId) -> Result<String, CommandRejectReason> {
        if self.session_phase != SessionPhase::Mulligan {
            return Err(CommandRejectReason::WrongSessionPhase {
                current: self.session_phase,
                expected: SessionPhase::Mulligan,
            });
        }
        let mull = self
            .mulligans
            .get(&seat)
            .cloned()
            .unwrap_or_else(MulliganState::new);
        if mull.has_kept {
            return Err(CommandRejectReason::AlreadyKeptHand);
        }

        // Return current hand to library and reshuffle deterministically.
        let returned_ids = self.drain_zone_objects(ZoneKind::Hand, Some(seat));
        if let Some(library) = self.find_zone_mut(ZoneKind::Library, Some(seat)) {
            for id in returned_ids {
                library.push_top(id);
            }
        }

        let next_mull_count = mull.mulligans_taken.saturating_add(1);
        let shuffle_seed = self
            .config
            .seed
            .wrapping_add(u64::from(seat.0).wrapping_mul(ef_core::prng::SPLITMIX_INCREMENT))
            .wrapping_add((next_mull_count as u64).wrapping_mul(0xd1b5_4a32_d192_ed03));

        let mut lib_cards = self.drain_zone_objects(ZoneKind::Library, Some(seat));
        shuffle_deterministic(&mut lib_cards, shuffle_seed);
        if let Some(library) = self.find_zone_mut(ZoneKind::Library, Some(seat)) {
            for id in lib_cards {
                library.push_top(id);
            }
        }

        let _ = self.draw_cards_internal(seat, OPENING_HAND_SIZE);

        let entry = self
            .mulligans
            .entry(seat)
            .or_insert_with(MulliganState::new);
        entry.mulligans_taken = next_mull_count;
        let is_free = !entry.free_mulligan_used;
        if is_free {
            entry.free_mulligan_used = true;
        } else {
            entry.paid_mulligans = entry.paid_mulligans.saturating_add(1);
        }
        let bottom_needed = entry.awaiting_bottom_count();

        if is_free {
            Ok(format!(
                "{seat} took free Commander mulligan (drew 7, bottom 0)"
            ))
        } else {
            Ok(format!(
                "{seat} took London Mulligan #{next_mull_count} (drew 7, bottom {bottom_needed} on keep)"
            ))
        }
    }

    fn handle_keep_hand(
        &mut self,
        seat: PlayerId,
        bottom_card_ids: Vec<ObjectId>,
    ) -> Result<String, CommandRejectReason> {
        if self.session_phase != SessionPhase::Mulligan {
            return Err(CommandRejectReason::WrongSessionPhase {
                current: self.session_phase,
                expected: SessionPhase::Mulligan,
            });
        }
        let required = {
            let mull = self
                .mulligans
                .get(&seat)
                .ok_or(CommandRejectReason::UnknownSeat { player: seat })?;
            if mull.has_kept {
                return Err(CommandRejectReason::AlreadyKeptHand);
            }
            mull.awaiting_bottom_count()
        };

        let unique: BTreeSet<ObjectId> = bottom_card_ids.iter().copied().collect();
        if bottom_card_ids.len() != required || unique.len() != required {
            return Err(CommandRejectReason::InvalidMulliganBottomSelection {
                expected: required,
                actual: bottom_card_ids.len(),
            });
        }

        let hand_set: BTreeSet<ObjectId> = self
            .zone_objects(ZoneKind::Hand, Some(seat))
            .into_iter()
            .collect();
        for &card_id in &bottom_card_ids {
            if !hand_set.contains(&card_id) {
                return Err(CommandRejectReason::InvalidMulliganBottomSelection {
                    expected: required,
                    actual: bottom_card_ids
                        .iter()
                        .filter(|id| hand_set.contains(id))
                        .count(),
                });
            }
        }

        for card_id in &bottom_card_ids {
            let removed = self
                .find_zone_mut(ZoneKind::Hand, Some(seat))
                .and_then(|hand| hand.remove(*card_id));
            if let Some(id) = removed
                && let Some(library) = self.find_zone_mut(ZoneKind::Library, Some(seat))
            {
                library.push_bottom(id);
            }
        }

        if let Some(mull) = self.mulligans.get_mut(&seat) {
            mull.has_kept = true;
        }

        let all_kept = self.engine.state.game.players.iter().all(|(&pid, pstate)| {
            pstate.status != PlayerStatus::Active
                || self.mulligans.get(&pid).is_some_and(|m| m.has_kept)
        });

        if all_kept {
            let active = self.begin_active_game_turn_one();
            Ok(format!(
                "{seat} kept hand (bottomed {required}); Turn 1 Precombat Main begins for {active}"
            ))
        } else {
            Ok(format!("{seat} kept opening hand (bottomed {required})"))
        }
    }

    fn begin_active_game_turn_one(&mut self) -> PlayerId {
        self.session_phase = SessionPhase::ActiveGame;
        // Advance Turn 1 cleanly into PrecombatMain so active player can act immediately.
        // CR 103.8a / CR 903.11: In multiplayer (3+ players), the starting player draws on Turn 1.
        let mut drew_turn_one = false;
        while self.engine.state.game.phase != Phase::PrecombatMain {
            let _ = self.engine.advance_phase();
            if self.engine.state.game.phase == Phase::Beginning(ef_mtg_rules::BeginningStep::Draw)
                && !drew_turn_one
                && self.config.auto_draw_on_turn
                && self.config.seats.len() >= 3
            {
                let active = self.active_player();
                let drew = self.draw_cards_internal(active, 1);
                if !drew && let Some(pstate) = self.engine.state.game.players.get_mut(&active) {
                    pstate.library_draw_state = ef_mtg_rules::LibraryDrawState::DrewFromEmpty;
                }
                let _ = self.engine.run_sba_with_replacements();
                drew_turn_one = true;
            }
        }
        let active = self.active_player();
        self.engine.state.game.priority.grant_to_active(active);
        active
    }

    fn handle_concede(&mut self, seat: PlayerId) -> Result<String, CommandRejectReason> {
        let msg = self.apply_engine_action(seat, GameAction::Concede)?;
        let _ = self.awaiting_blockers_from.remove(&seat);

        // If conceding during mulligan leaves all remaining active seats ready, start the game.
        if self.session_phase == SessionPhase::Mulligan && self.engine.winner().is_none() {
            let all_kept = self.engine.state.game.players.iter().all(|(&pid, pstate)| {
                pstate.status != PlayerStatus::Active
                    || self.mulligans.get(&pid).is_some_and(|m| m.has_kept)
            });
            if all_kept {
                let _ = self.begin_active_game_turn_one();
            }
        }

        Ok(msg)
    }

    fn handle_pass_priority(&mut self, seat: PlayerId) -> Result<String, CommandRejectReason> {
        let phase_before = self.engine.state.game.phase;
        let msg = self.apply_engine_action(seat, GameAction::PassPriority)?;
        let phase_after = self.engine.state.game.phase;

        if phase_after != phase_before && self.engine.winner().is_none() {
            self.on_phase_entered(phase_after);
        }

        Ok(msg)
    }

    fn on_phase_entered(&mut self, entered: Phase) {
        use ef_mtg_rules::{BeginningStep, CombatStep, EndingStep};

        let mut phase = entered;
        // Safety bound prevents any infinite loop across automatic phase steps.
        for _ in 0..16 {
            if self.engine.winner().is_some() {
                return;
            }
            match phase {
                Phase::Combat(CombatStep::DeclareAttackers) => {
                    self.attackers_declared_this_combat = false;
                    self.awaiting_blockers_from.clear();
                    return;
                }
                Phase::Combat(CombatStep::DeclareBlockers) => {
                    self.awaiting_blockers_from = self
                        .engine
                        .state
                        .current_attackers
                        .iter()
                        .map(|d| d.defender)
                        .filter(|pid| {
                            self.engine
                                .state
                                .game
                                .players
                                .get(pid)
                                .is_some_and(|p| p.status == PlayerStatus::Active)
                        })
                        .collect();
                    if self.engine.state.current_attackers.is_empty() {
                        let _ = self.engine.advance_phase();
                        phase = self.engine.state.game.phase;
                        continue;
                    }
                    return;
                }
                Phase::Combat(CombatStep::CombatDamage) => {
                    self.awaiting_blockers_from.clear();
                    return;
                }
                Phase::Combat(CombatStep::EndOfCombat) => {
                    self.attackers_declared_this_combat = false;
                    self.awaiting_blockers_from.clear();
                    return;
                }
                Phase::Beginning(BeginningStep::Untap) => {
                    let _ = self.engine.advance_phase();
                    phase = self.engine.state.game.phase;
                }
                Phase::Beginning(BeginningStep::Draw) => {
                    if self.config.auto_draw_on_turn {
                        let active = self.active_player();
                        let drew = self.draw_cards_internal(active, 1);
                        if !drew
                            && let Some(pstate) = self.engine.state.game.players.get_mut(&active)
                        {
                            pstate.library_draw_state =
                                ef_mtg_rules::LibraryDrawState::DrewFromEmpty;
                        }
                        let _ = self.engine.run_sba_with_replacements();
                    }
                    return;
                }
                Phase::Ending(EndingStep::Cleanup) => {
                    let _ = self.engine.advance_phase();
                    phase = self.engine.state.game.phase;
                }
                _ => return,
            }
        }
    }

    fn handle_auto_tap_and_cast(
        &mut self,
        seat: PlayerId,
        object_id: ObjectId,
        targets: Vec<ActionTarget>,
        from_command_zone: bool,
    ) -> Result<String, CommandRejectReason> {
        let meta = self
            .engine
            .state
            .objects
            .get(&object_id)
            .cloned()
            .ok_or(CommandRejectReason::UnknownCard { object_id })?;

        let cast_action = GameAction::CastSpell {
            object_id,
            targets: targets.clone(),
            from_command_zone,
        };

        // Check legality first: if already payable, cast immediately; if non-mana error, fail fast.
        match self.engine.explain_action_legality(seat, &cast_action) {
            ActionLegality::Legal => return self.apply_engine_action(seat, cast_action),
            ActionLegality::Illegal(
                IllegalityReason::InsufficientMana { .. }
                | IllegalityReason::CommanderTaxRequired { .. },
            ) => {}
            ActionLegality::Illegal(other) => return Err(CommandRejectReason::from_rules(&other)),
        }

        let tax = if from_command_zone {
            self.engine
                .state
                .game
                .commander_tracker
                .commander_tax(object_id)
        } else {
            0
        };
        let total_cost = meta.mana_cost.with_additional_generic(tax);
        let pool = self
            .engine
            .state
            .game
            .players
            .get(&seat)
            .ok_or(CommandRejectReason::UnknownSeat { player: seat })?
            .mana_pool;

        let plan = self.plan_auto_tap(seat, &pool, &total_cost);
        let Some(tap_steps) = plan else {
            // If the player can cover the base commander cost with untapped sources but not the tax,
            // surface CR 903.8 explicitly so Arena error toasts explain the commander tax clearly.
            if from_command_zone
                && tax > 0
                && self.plan_auto_tap(seat, &pool, &meta.mana_cost).is_some()
            {
                return Err(CommandRejectReason::from_rules(
                    &IllegalityReason::CommanderTaxRequired { tax },
                ));
            }
            // Otherwise re-evaluate against engine legality for the exact mana shortfall toast.
            return match self.engine.explain_action_legality(seat, &cast_action) {
                ActionLegality::Illegal(reason) => Err(CommandRejectReason::from_rules(&reason)),
                ActionLegality::Legal => self.apply_engine_action(seat, cast_action),
            };
        };

        // Verify simulated pool after tapping actually covers total cost before mutating state.
        let mut simulated = pool;
        for &(_, color) in &tap_steps {
            simulated.add(ManaUnit::Colored(color), 1);
        }
        if simulated.spend_cost(&total_cost).is_err() {
            return match self.engine.explain_action_legality(seat, &cast_action) {
                ActionLegality::Illegal(reason) => Err(CommandRejectReason::from_rules(&reason)),
                ActionLegality::Legal => self.apply_engine_action(seat, cast_action),
            };
        }

        let tapped_count = tap_steps.len();
        for (source_id, color) in tap_steps {
            let _ = self.apply_engine_action(
                seat,
                GameAction::TapForMana {
                    object_id: source_id,
                    color,
                },
            )?;
        }

        let cast_msg = self.apply_engine_action(seat, cast_action)?;
        Ok(format!("{cast_msg} (auto-tapped {tapped_count} source(s))"))
    }

    /// Deterministically picks a minimal set of untapped controlled sources to satisfy `cost`.
    fn plan_auto_tap(
        &self,
        seat: PlayerId,
        current_pool: &ef_mtg_rules::ManaPool,
        cost: &ManaCost,
    ) -> Option<Vec<(ObjectId, Color)>> {
        let mut required_colors = [0u32; 5];
        let mut required_generic = 0u32;

        for &sym in &cost.symbols {
            match sym {
                ManaSymbol::Generic(n) => required_generic = required_generic.saturating_add(n),
                ManaSymbol::Colorless => required_generic = required_generic.saturating_add(1),
                ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => {
                    required_colors[color_idx(c)] = required_colors[color_idx(c)].saturating_add(1);
                }
                ManaSymbol::Hybrid(a, b) => {
                    let choose = if current_pool.amount(ManaUnit::Colored(a)) > 0 {
                        a
                    } else {
                        b
                    };
                    required_colors[color_idx(choose)] =
                        required_colors[color_idx(choose)].saturating_add(1);
                }
                ManaSymbol::VariableX => {}
            }
        }

        // Gather eligible untapped mana sources, preferring single-color sources first.
        let mut sources: Vec<(ObjectId, Vec<Color>)> = self
            .engine
            .state
            .game
            .permanents
            .iter()
            .filter(|(_, perm)| perm.controller == seat && perm.tapped_state == TapState::Untapped)
            .filter_map(|(&obj_id, _)| {
                let meta = self.engine.state.objects.get(&obj_id)?;
                if meta.mana_production.is_empty() {
                    return None;
                }
                if meta.kind == CardKind::Creature
                    && meta.summoning_sickness == SummoningSickness::Sick
                    && !meta.keywords.contains(&ef_mtg_rules::KeywordAbility::Haste)
                {
                    return None;
                }
                Some((obj_id, meta.mana_production.clone()))
            })
            .collect();

        sources.sort_by_key(|(id, colors)| (colors.len(), id.0));

        let mut working_pool = *current_pool;
        let mut used_indices = BTreeSet::new();
        let mut plan = Vec::new();

        // Step 1: satisfy missing exact colored mana symbols.
        for color in Color::ALL {
            let need = required_colors[color_idx(color)];
            let have = working_pool.amount(ManaUnit::Colored(color));
            let deficit = need.saturating_sub(have);
            for _ in 0..deficit {
                let found = sources.iter().enumerate().find(|(idx, (_, colors))| {
                    !used_indices.contains(idx) && colors.contains(&color)
                });
                let (idx, (source_id, _)) = found?;
                let _ = used_indices.insert(idx);
                working_pool.add(ManaUnit::Colored(color), 1);
                plan.push((*source_id, color));
            }
        }

        // Subtract reserved colored mana from pool total to compute remaining generic coverage.
        let mut reserved = 0u32;
        for color in Color::ALL {
            let need = required_colors[color_idx(color)];
            let have = working_pool.amount(ManaUnit::Colored(color));
            reserved = reserved.saturating_add(have.min(need));
        }
        let available_for_generic = working_pool.total().saturating_sub(reserved);
        let generic_deficit = required_generic.saturating_sub(available_for_generic);

        // Step 2: tap remaining sources for generic / commander tax mana.
        for _ in 0..generic_deficit {
            let found = sources
                .iter()
                .enumerate()
                .find(|(idx, (_, colors))| !used_indices.contains(idx) && !colors.is_empty());
            let (idx, (source_id, colors)) = found?;
            let _ = used_indices.insert(idx);
            let chosen_color = colors[0];
            working_pool.add(ManaUnit::Colored(chosen_color), 1);
            plan.push((*source_id, chosen_color));
        }

        Some(plan)
    }

    fn apply_engine_action(
        &mut self,
        seat: PlayerId,
        action: GameAction,
    ) -> Result<String, CommandRejectReason> {
        self.engine
            .apply_action(seat, action)
            .map(|res| res.record.summary)
            .map_err(|reason| CommandRejectReason::from_rules(&reason))
    }

    fn post_command_housekeeping(&mut self) {
        if let Some(winner) = self.engine.winner() {
            self.session_phase = SessionPhase::GameOver {
                winner: Some(winner),
            };
            self.awaiting_blockers_from.clear();
            return;
        }

        let active_count = self
            .engine
            .state
            .game
            .players
            .values()
            .filter(|p| p.status == PlayerStatus::Active)
            .count();
        if active_count == 0 {
            self.session_phase = SessionPhase::GameOver { winner: None };
            self.awaiting_blockers_from.clear();
            return;
        }

        // If the active player died to SBAs (e.g., 21 commander damage or 0 life), advance turn cleanly.
        if self.session_phase == SessionPhase::ActiveGame {
            self.awaiting_blockers_from.retain(|pid| {
                self.engine
                    .state
                    .game
                    .players
                    .get(pid)
                    .is_some_and(|p| p.status == PlayerStatus::Active)
            });
            if !matches!(
                self.phase(),
                Phase::Combat(ef_mtg_rules::CombatStep::DeclareAttackers)
            ) {
                self.attackers_declared_this_combat = false;
            }
            if !matches!(
                self.phase(),
                Phase::Combat(ef_mtg_rules::CombatStep::DeclareBlockers)
            ) {
                self.awaiting_blockers_from.clear();
            }

            let active = self.active_player();
            let active_alive = self
                .engine
                .state
                .game
                .players
                .get(&active)
                .is_some_and(|p| p.status == PlayerStatus::Active);
            if !active_alive
                && let Some(next_active) = self.engine.state.game.turn_order.advance_turn()
            {
                self.engine.state.current_attackers.clear();
                self.engine.state.current_blockers.clear();
                self.attackers_declared_this_combat = false;
                self.awaiting_blockers_from.clear();
                for pstate in self.engine.state.game.players.values_mut() {
                    pstate.mana_pool.empty_on_step_end();
                }
                self.engine.state.game.phase = Phase::Beginning(ef_mtg_rules::BeginningStep::Untap);
                for (obj_id, perm) in &mut self.engine.state.game.permanents {
                    if perm.controller == next_active {
                        perm.tapped_state = TapState::Untapped;
                        if let Some(meta) = self.engine.state.objects.get_mut(obj_id) {
                            meta.summoning_sickness = SummoningSickness::Ready;
                        }
                    }
                }
                let _ = self.engine.state.land_drops_used.insert(next_active, 0);
                self.engine.state.game.priority.grant_to_active(next_active);
            }
            if self.phase() == Phase::Beginning(ef_mtg_rules::BeginningStep::Untap) {
                self.on_phase_entered(Phase::Beginning(ef_mtg_rules::BeginningStep::Untap));
            }
        }
    }

    fn compute_legal_actions_for_viewer(&self, viewer: PlayerId) -> Vec<LegalActionSummary> {
        if self.is_game_over() {
            return Vec::new();
        }
        let Some(pstate) = self.engine.state.game.players.get(&viewer) else {
            return Vec::new();
        };
        if pstate.status != PlayerStatus::Active {
            return Vec::new();
        }

        let mut actions = Vec::new();

        if self.session_phase == SessionPhase::Mulligan {
            let mull = self
                .mulligans
                .get(&viewer)
                .cloned()
                .unwrap_or_else(MulliganState::new);
            if !mull.has_kept {
                let needed = mull.awaiting_bottom_count();
                let hand = self.zone_objects(ZoneKind::Hand, Some(viewer));
                let default_bottom: Vec<ObjectId> = hand.into_iter().take(needed).collect();
                actions.push(LegalActionSummary {
                    action_kind: "keep_hand".to_owned(),
                    object_id: None,
                    label: if needed == 0 {
                        "Keep 7-card hand".to_owned()
                    } else {
                        format!("Keep hand (bottom {needed})")
                    },
                    cr_rule_ref: "CR 103.5".to_owned(),
                    command: ClientCommand::KeepHand {
                        bottom_card_ids: default_bottom,
                    },
                });
                let next_label = if !mull.free_mulligan_used {
                    "Free Commander Mulligan (draw 7, bottom 0)".to_owned()
                } else {
                    format!(
                        "London Mulligan (draw 7, bottom {})",
                        mull.paid_mulligans.saturating_add(1).min(MAX_LONDON_BOTTOM)
                    )
                };
                actions.push(LegalActionSummary {
                    action_kind: "mulligan".to_owned(),
                    object_id: None,
                    label: next_label,
                    cr_rule_ref: "CR 903.11".to_owned(),
                    command: ClientCommand::Mulligan,
                });
            }
            actions.push(LegalActionSummary {
                action_kind: "concede".to_owned(),
                object_id: None,
                label: "Concede".to_owned(),
                cr_rule_ref: "CR 104.3a".to_owned(),
                command: ClientCommand::Concede,
            });
            return actions;
        }

        for opt in self.engine.legal_actions(viewer) {
            let (action_kind, object_id, command) = match opt.action {
                GameAction::PlayLand { object_id } => (
                    "play_land",
                    Some(object_id),
                    ClientCommand::PlayLand { object_id },
                ),
                GameAction::TapForMana { object_id, color } => (
                    "tap_for_mana",
                    Some(object_id),
                    ClientCommand::TapForMana { object_id, color },
                ),
                GameAction::CastSpell {
                    object_id,
                    targets,
                    from_command_zone: true,
                } => (
                    "cast_commander",
                    Some(object_id),
                    ClientCommand::CastCommander { object_id, targets },
                ),
                GameAction::CastSpell {
                    object_id,
                    targets,
                    from_command_zone: false,
                } => (
                    "cast_spell",
                    Some(object_id),
                    ClientCommand::CastSpell { object_id, targets },
                ),
                GameAction::ActivateAbility {
                    source,
                    ability_id,
                    targets,
                } => (
                    "activate_ability",
                    Some(source),
                    ClientCommand::ActivateAbility {
                        source,
                        ability_id,
                        targets,
                    },
                ),
                GameAction::PassPriority => ("pass_priority", None, ClientCommand::PassPriority),
                GameAction::Concede => ("concede", None, ClientCommand::Concede),
                GameAction::ResolveTopOfStack
                | GameAction::DeclareAttackers { .. }
                | GameAction::DeclareBlockers { .. } => continue,
            };
            actions.push(LegalActionSummary {
                action_kind: action_kind.to_owned(),
                object_id,
                label: opt.label,
                cr_rule_ref: opt.cr_rule_ref.to_owned(),
                command,
            });
        }

        // Expose DeclareAttackers hint when active player holds priority in DeclareAttackers.
        if self.phase() == Phase::Combat(ef_mtg_rules::CombatStep::DeclareAttackers)
            && self.active_player() == viewer
            && self.priority_player() == Some(viewer)
            && !self.attackers_declared_this_combat
        {
            actions.push(LegalActionSummary {
                action_kind: "declare_attackers".to_owned(),
                object_id: None,
                label: "Declare attackers".to_owned(),
                cr_rule_ref: "CR 508.1".to_owned(),
                command: ClientCommand::DeclareAttackers {
                    declarations: Vec::new(),
                },
            });
        }

        // Expose DeclareBlockers hint when viewer is defending in DeclareBlockers.
        if self.phase() == Phase::Combat(ef_mtg_rules::CombatStep::DeclareBlockers)
            && self.awaiting_blockers_from.contains(&viewer)
        {
            actions.push(LegalActionSummary {
                action_kind: "declare_blockers".to_owned(),
                object_id: None,
                label: "Declare blockers".to_owned(),
                cr_rule_ref: "CR 509.1".to_owned(),
                command: ClientCommand::DeclareBlockers {
                    declarations: Vec::new(),
                },
            });
        }

        actions
    }

    fn build_card_view(&self, object_id: ObjectId) -> Option<CardView> {
        let meta = self.engine.state.objects.get(&object_id)?;
        let perm = self.engine.state.game.permanents.get(&object_id);
        let (power_toughness, keywords, controller, tapped, marked_damage, plus_one_counters) =
            if let Some(perm_state) = perm {
                let eff = self.engine.effective_characteristics(object_id);
                let pt = if meta.kind == CardKind::Creature {
                    Some(eff.as_ref().map_or_else(
                        || {
                            (
                                perm_state.effective_power(),
                                perm_state.effective_toughness(),
                            )
                        },
                        |e| (e.power, e.toughness),
                    ))
                } else {
                    None
                };
                let kws = eff.map_or_else(|| meta.keywords.clone(), |e| e.keywords);
                let counters = perm_state
                    .counters
                    .get(&ef_mtg_rules::CounterKind::PlusOnePlusOne)
                    .copied()
                    .unwrap_or(0);
                (
                    pt,
                    kws,
                    perm_state.controller,
                    perm_state.tapped_state == TapState::Tapped,
                    perm_state.marked_damage,
                    counters,
                )
            } else {
                (
                    meta.power_toughness,
                    meta.keywords.clone(),
                    meta.controller,
                    false,
                    0,
                    0,
                )
            };

        Some(CardView {
            object_id,
            card_def_id: meta.card_def_id.clone(),
            name: meta.name.clone(),
            kind: meta.kind,
            timing: meta.timing,
            mana_cost: meta.mana_cost.clone(),
            mana_production: meta.mana_production.clone(),
            power_toughness,
            keywords,
            commander_status: meta.commander_status,
            target_requirement: meta.target_requirement,
            spell_effect: meta.spell_effect.clone(),
            owner: meta.owner,
            controller,
            tapped,
            summoning_sickness: meta.summoning_sickness,
            marked_damage,
            plus_one_counters,
        })
    }

    fn draw_cards_internal(&mut self, player: PlayerId, count: usize) -> bool {
        let mut all_drawn = true;
        for _ in 0..count {
            let drawn = self
                .find_zone_mut(ZoneKind::Library, Some(player))
                .and_then(ef_mtg_rules::ZoneContents::pop_top);
            if let Some(card_id) = drawn {
                if let Some(hand) = self.find_zone_mut(ZoneKind::Hand, Some(player)) {
                    hand.push_top(card_id);
                }
            } else {
                all_drawn = false;
            }
        }
        all_drawn
    }

    fn zone_objects(&self, kind: ZoneKind, owner: Option<PlayerId>) -> Vec<ObjectId> {
        self.engine
            .state
            .game
            .zones
            .values()
            .find(|z| z.kind() == kind && z.owner() == owner)
            .map(|z| z.objects().to_vec())
            .unwrap_or_default()
    }

    fn drain_zone_objects(&mut self, kind: ZoneKind, owner: Option<PlayerId>) -> Vec<ObjectId> {
        let mut drained = Vec::new();
        if let Some(zone) = self.find_zone_mut(kind, owner) {
            while let Some(id) = zone.pop_top() {
                drained.push(id);
            }
        }
        drained
    }

    fn find_zone_mut(
        &mut self,
        kind: ZoneKind,
        owner: Option<PlayerId>,
    ) -> Option<&mut ef_mtg_rules::ZoneContents> {
        self.engine
            .state
            .game
            .zones
            .values_mut()
            .find(|z| z.kind() == kind && z.owner() == owner)
    }

    fn first_non_creature_name(&self, ids: impl IntoIterator<Item = ObjectId>) -> Option<String> {
        for id in ids {
            if self.engine.state.game.permanents.contains_key(&id)
                && !self.engine.is_effective_creature(id)
            {
                return Some(self.object_name(id));
            }
        }
        None
    }

    fn object_name(&self, object_id: ObjectId) -> String {
        self.engine
            .state
            .objects
            .get(&object_id)
            .map_or_else(|| object_id.to_string(), |m| m.name.clone())
    }

    fn push_log(&mut self, actor: PlayerId, summary: String) -> u64 {
        let seq = self.next_log_seq;
        self.next_log_seq = self.next_log_seq.saturating_add(1);
        self.log.push(SessionLogEntry {
            sequence: seq,
            turn_number: self.turn_number(),
            phase: self.phase(),
            actor,
            summary,
        });
        let cap = self.config.max_log_entries.clamp(1, MAX_LOG_ENTRIES_CAP);
        if self.log.len() > cap {
            let drain = self.log.len() - cap;
            let _ = self.log.drain(0..drain);
        }
        seq
    }

    /// Returns candidate targets currently legal for `requirement` from `caster`'s view.
    #[must_use]
    pub fn first_valid_target(
        &self,
        caster: PlayerId,
        requirement: TargetRequirement,
    ) -> Vec<ActionTarget> {
        match requirement {
            TargetRequirement::None => Vec::new(),
            TargetRequirement::AnyPlayer => vec![ActionTarget::Player(
                self.engine
                    .state
                    .game
                    .players
                    .iter()
                    .find(|(pid, p)| **pid != caster && p.status == PlayerStatus::Active)
                    .map_or(caster, |(&pid, _)| pid),
            )],
            TargetRequirement::Opponent => self
                .engine
                .state
                .game
                .players
                .iter()
                .find(|(pid, p)| **pid != caster && p.status == PlayerStatus::Active)
                .map_or_else(Vec::new, |(&pid, _)| vec![ActionTarget::Player(pid)]),
            TargetRequirement::AnyPermanent => self
                .engine
                .state
                .game
                .permanents
                .iter()
                .find(|(_, perm)| perm.controller != caster)
                .or_else(|| self.engine.state.game.permanents.iter().next())
                .map_or_else(Vec::new, |(&id, _)| vec![ActionTarget::Permanent(id)]),
            TargetRequirement::Creature => self
                .engine
                .state
                .game
                .permanents
                .iter()
                .find(|(id, perm)| {
                    perm.controller != caster
                        && self
                            .engine
                            .state
                            .objects
                            .get(id)
                            .is_some_and(|m| m.kind == CardKind::Creature)
                })
                .map_or_else(Vec::new, |(&id, _)| vec![ActionTarget::Permanent(id)]),
            TargetRequirement::StackItem => {
                if self.engine.state.game.stack.is_empty() {
                    Vec::new()
                } else {
                    vec![ActionTarget::StackItem(
                        self.engine.state.game.stack.len() - 1,
                    )]
                }
            }
        }
    }
}

const fn color_idx(color: Color) -> usize {
    match color {
        Color::White => 0,
        Color::Blue => 1,
        Color::Black => 2,
        Color::Red => 3,
        Color::Green => 4,
    }
}

/// Canonical 64-bit FNV-1a digest re-exported from `ef-core`.
pub use ef_core::digest::fnv1a_64;

/// Deterministic SplitMix64 Fisher-Yates shuffle (`wasm32`-clean).
fn shuffle_deterministic<T>(items: &mut [T], seed: u64) {
    let mut rng = ef_core::prng::SplitMix64::new(seed);
    for i in (1..items.len()).rev() {
        let j = (rng.next_u64() as usize) % (i + 1);
        items.swap(i, j);
    }
}

const fn is_invisible_or_bidi_char(c: char) -> bool {
    ef_core::spoiler_norm::is_control_or_invisible_char(c)
}

fn sanitize_display_text(raw: &str, max_len: usize) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !is_invisible_or_bidi_char(*c))
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.len() <= max_len {
        return trimmed.to_owned();
    }
    let mut end = max_len;
    while !trimmed.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    trimmed[..end].trim_end().to_owned()
}

fn normalize_policy_card_name(raw: &str) -> String {
    raw.chars()
        .filter(|c| !is_invisible_or_bidi_char(*c))
        .collect::<String>()
        .trim()
        .to_ascii_lowercase()
}

/// Validates that `actor_seat` holds lobby admin authority and `ruleset` bounds are sane.
pub fn validate_ruleset_update(
    admin_seat: PlayerId,
    actor_seat: PlayerId,
    ruleset: &LobbyRulesetConfig,
) -> Result<(), CommandRejectReason> {
    if actor_seat != admin_seat {
        return Err(CommandRejectReason::UnauthorizedRulesetAdmin {
            admin_seat,
            actor_seat,
        });
    }
    let mut reasons = Vec::new();
    if normalize_policy_card_name(&ruleset.format_id).is_empty() {
        reasons.push("format_id must not be empty".to_owned());
    }
    if ruleset.starting_life <= 0 {
        reasons.push(format!(
            "starting_life must be positive (got {})",
            ruleset.starting_life
        ));
    }
    if ruleset.min_deck_size == 0 {
        reasons.push("min_deck_size must be at least 1".to_owned());
    }
    if let Some(max_size) = ruleset.max_deck_size
        && ruleset.min_deck_size > max_size
    {
        reasons.push(format!(
            "min_deck_size {} exceeds max_deck_size {max_size}",
            ruleset.min_deck_size
        ));
    }
    if let Some(limit) = ruleset.copy_limit_override
        && limit == 0
    {
        reasons.push("copy_limit_override must be at least 1".to_owned());
    }
    if reasons.is_empty() {
        Ok(())
    } else {
        Err(CommandRejectReason::DeckFormatIllegal {
            format: ruleset.format_id.clone(),
            reasons,
        })
    }
}

/// Validates a [`CustomDeckSubmission`] against the policy knobs of a [`LobbyRulesetConfig`].
///
/// Checks deck size bounds, copy limits (respecting basic lands), house bans, and house restrictions.
pub fn validate_custom_deck_against_policy(
    deck: &CustomDeckSubmission,
    ruleset: &LobbyRulesetConfig,
) -> Result<(), CommandRejectReason> {
    let mut reasons = Vec::new();
    let total = deck.total_main_cards();
    if total < ruleset.min_deck_size {
        reasons.push(format!(
            "deck has {total} cards, minimum for {} is {}",
            ruleset.format_id, ruleset.min_deck_size
        ));
    }
    if let Some(max_size) = ruleset.max_deck_size
        && total > max_size
    {
        reasons.push(format!(
            "deck has {total} cards, maximum for {} is {max_size}",
            ruleset.format_id
        ));
    }

    let house_banned: BTreeSet<String> = ruleset
        .house_banned_cards
        .iter()
        .map(|s| normalize_policy_card_name(s))
        .filter(|s| !s.is_empty())
        .collect();
    let house_restricted: BTreeSet<String> = ruleset
        .house_restricted_cards
        .iter()
        .map(|s| normalize_policy_card_name(s))
        .filter(|s| !s.is_empty())
        .collect();

    let mut counts: BTreeMap<String, (String, u32)> = BTreeMap::new();
    for name in [deck.commander_name.as_ref(), deck.partner_name.as_ref()]
        .into_iter()
        .flatten()
    {
        let key = normalize_policy_card_name(name);
        if key.is_empty() {
            reasons.push("commander name must not be empty".to_owned());
            continue;
        }
        let entry = counts.entry(key).or_insert_with(|| (name.clone(), 0));
        entry.1 = entry.1.saturating_add(1);
    }
    for card in &deck.main_deck {
        let key = normalize_policy_card_name(&card.name);
        if key.is_empty() {
            reasons.push("card name must not be empty".to_owned());
            continue;
        }
        if card.quantity == 0 {
            reasons.push(format!("{} must have quantity at least 1", card.name));
            continue;
        }
        let entry = counts.entry(key).or_insert_with(|| (card.name.clone(), 0));
        entry.1 = entry.1.saturating_add(card.quantity);
    }

    for (key, (display_name, qty)) in counts {
        if house_banned.contains(&key) {
            reasons.push(format!("{display_name} is house-banned by Rule-0"));
        }
        if is_basic_land_policy(&key) {
            continue;
        }
        if house_restricted.contains(&key) && qty > 1 {
            reasons.push(format!(
                "{display_name} is house-restricted to 1 copy (got {qty})"
            ));
        }
        if let Some(limit) = ruleset.copy_limit_override
            && qty > limit
        {
            reasons.push(format!(
                "{display_name} exceeds copy limit of {limit} (got {qty})"
            ));
        }
    }

    if reasons.is_empty() {
        Ok(())
    } else {
        Err(CommandRejectReason::DeckFormatIllegal {
            format: ruleset.format_id.clone(),
            reasons,
        })
    }
}

fn is_basic_land_policy(lower_name: &str) -> bool {
    matches!(
        lower_name,
        "plains"
            | "island"
            | "swamp"
            | "mountain"
            | "forest"
            | "wastes"
            | "snow-covered plains"
            | "snow-covered island"
            | "snow-covered swamp"
            | "snow-covered mountain"
            | "snow-covered forest"
            | "snow-covered wastes"
    )
}

fn format_effect_label(effect: &AbilityEffectKind) -> String {
    match effect {
        AbilityEffectKind::DrawCards(n) => format!("Draw {n} card(s)"),
        AbilityEffectKind::DealDamage(n) => format!("Deal {n} damage"),
        AbilityEffectKind::GainLife(n) => format!("Gain {n} life"),
        AbilityEffectKind::DestroyTarget => "Destroy target permanent".to_owned(),
        AbilityEffectKind::AddPlusOneCounter => "Put a +1/+1 counter on target".to_owned(),
        AbilityEffectKind::Custom(label) => label.clone(),
    }
}
