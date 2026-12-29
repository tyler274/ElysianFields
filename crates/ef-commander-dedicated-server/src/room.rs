//! Isolated multi-seat Commander room state, Lobby Admin authority, Rule-0 enforcement,
//! chess-clock tracking, priority auto-yields (F6/F2), and deterministic replay integration.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use ef_commander_deck_compiler::{
    CardCatalogResolver, CompilerDeckInput, CompilerOptions, DeckCardInput, UnknownCardPolicy,
    compile_commander_deck, load_payload_into_session,
};
use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig,
    SessionLogEntry, SessionPhase, deck_by_id,
};
use ef_commander_tcp_net::validate_display_text;
use ef_format_ruleset_engine::{
    DecklistVisibility, EffectiveRuleset, FormatId, FormatRuleset, LobbyRulesetOverride,
    apply_ruleset_override, builtin_ruleset, normalize_card_name, validate_deck_against_ruleset,
};
use ef_mtg_deckbuilder::{CardCatalogSnapshot, DeckList};
use ef_mtg_rules::{
    CardKind, Color, CombatStep, EndingStep, GameAction, ManaCost, ManaPool, ManaUnit, ObjectId,
    Phase, PlayerId, PlayerStatus, SpellTiming, TapState, ZoneKind,
};

use crate::ante::{AnteEscrowState, AnteSettlementLedger, AnteStakeItem, RoomAnteState};
use crate::protocol::{
    AutoYieldMode, CreateRoomRequest, DedicatedServerMsg, RoomId, RoomLobbySnapshot, RoomSeatView,
    RoomStatus, RoomSummary, SeatDecklistView, SpectatorTableSnapshot, SpectatorView,
};
use crate::redaction::{
    apply_starting_life, blueprint_to_deck_list, build_spectator_snapshot,
    custom_deck_name_trimmed, deck_list_total_cards, project_seat_decklist_view,
};
use crate::replay::{REPLAY_FORMAT_VERSION, RecordedCommandInput, ReplayHeader, ReplayRecorder};

const MAX_FULL_LOG_ENTRIES: usize = 2048;
const MAX_AUTO_YIELD_STEPS_PER_TICK: usize = 64;
const MAX_FIELD_LEN: usize = 128;
const MAX_PASSWORD_LEN: usize = 128;
const MAX_SPECTATORS_PER_ROOM: usize = 32;
const PASSWORD_HASH_ROUNDS: u32 = 1024;

/// Internal seat state stored inside a [`RoomState`].
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone)]
pub struct RoomSeat {
    pub seat: u8,
    pub token: String,
    pub player_name: String,
    pub deck_id: DeckId,
    pub submitted_deck: Option<DeckList>,
    pub deck_validated: bool,
    pub deck_card_count: usize,
    pub is_bot: bool,
    pub connected: bool,
    pub ready: bool,
    pub conn_id: Option<u64>,
    pub remaining_clock_ms: u64,
    pub auto_yield: AutoYieldMode,
    pub auto_pass_no_moves: bool,
    pub last_seen_log_seq: u64,
}

impl RoomSeat {
    pub(crate) fn active_deck_list(&self) -> DeckList {
        self.submitted_deck
            .clone()
            .unwrap_or_else(|| blueprint_to_deck_list(&deck_by_id(self.deck_id)))
    }
}

/// Internal spectator state stored inside a [`RoomState`].
#[derive(Debug, Clone)]
pub struct SpectatorEntry {
    pub spectator_id: String,
    pub name: String,
    pub conn_id: u64,
}

/// Events produced by room mutations for the TCP reactor to fan out.
#[derive(Debug)]
pub struct RoomTickEvents {
    pub state_changed: bool,
    pub clock_expired_seats: Vec<u8>,
    pub auto_yields: Vec<(u8, AutoYieldMode, usize)>,
    pub auto_pass_applied: Vec<(u8, usize)>,
    pub ante_settled: bool,
}

/// Self-contained state for one isolated Commander room pod.
pub struct RoomState {
    pub room_id: RoomId,
    pub name: String,
    pub format: FormatId,
    pub max_seats: u8,
    password_salt: [u8; 32],
    password_hash: Option<[u8; 32]>,
    pub allow_spectators: bool,
    pub chess_clock_secs: u64,
    pub seed: u64,
    pub admin_seat: Option<u8>,
    base_ruleset: FormatRuleset,
    pub rule0_override: LobbyRulesetOverride,
    pub effective_ruleset: EffectiveRuleset,
    pub ante: RoomAnteState,
    ante_settlement_pending: bool,
    catalog: CardCatalogSnapshot,
    pub seats: [Option<RoomSeat>; 4],
    pub spectators: BTreeMap<String, SpectatorEntry>,
    pub session: Option<CommanderLiveSession>,
    pub replay: Option<ReplayRecorder>,
    pub seq: u64,
    full_action_log: Vec<SessionLogEntry>,
    last_recorded_log_seq: u64,
    token_nonce: u64,
    next_spectator_id: u64,
    last_clock_tick: Option<Instant>,
}

impl RoomState {
    /// Creates a new isolated room with seat `0` populated by the creator (Lobby Admin).
    pub fn new(
        room_id: RoomId,
        req: CreateRoomRequest,
        creator_conn_id: u64,
        fallback_seed: u64,
    ) -> Result<(Self, String), String> {
        let name = validate_display_text(&req.name, "room name", MAX_FIELD_LEN)?;
        let creator_name = validate_display_text(&req.creator_name, "creator name", MAX_FIELD_LEN)?;
        if !(2..=4).contains(&req.max_seats) {
            return Err(format!("max_seats must be 2..=4, got {}", req.max_seats));
        }
        if let Some(pw) = req.password.as_deref()
            && pw.len() > MAX_PASSWORD_LEN
        {
            return Err(format!("password must be <= {MAX_PASSWORD_LEN} bytes"));
        }

        let base_ruleset = builtin_ruleset(req.format);
        let rule0_override = LobbyRulesetOverride::none();
        let effective_ruleset = EffectiveRuleset::from_base(base_ruleset.clone());
        let catalog = CardCatalogResolver::default_offline().snapshot_with_extra(&[]);

        validate_deck_against_room_rules(
            req.deck_id,
            req.submitted_deck.as_ref(),
            &effective_ruleset,
            &catalog,
        )?;

        let salt = generate_salt(creator_conn_id, fallback_seed);
        let password_hash = req
            .password
            .as_deref()
            .filter(|p| !p.is_empty())
            .map(|p| hash_password(&salt, p));

        let mut room = Self {
            room_id,
            name: name.to_string(),
            format: req.format,
            max_seats: req.max_seats,
            password_salt: salt,
            password_hash,
            allow_spectators: req.allow_spectators,
            chess_clock_secs: req.chess_clock_secs,
            seed: req.seed.unwrap_or(fallback_seed),
            admin_seat: Some(0),
            base_ruleset,
            rule0_override,
            effective_ruleset,
            ante: RoomAnteState::new(),
            ante_settlement_pending: false,
            catalog,
            seats: [None, None, None, None],
            spectators: BTreeMap::new(),
            session: None,
            replay: None,
            seq: 0,
            full_action_log: Vec::new(),
            last_recorded_log_seq: 0,
            token_nonce: 0,
            next_spectator_id: 1,
            last_clock_tick: None,
        };

        let creator_deck_card_count = req.submitted_deck.as_ref().map_or_else(
            || deck_by_id(req.deck_id).total_cards(),
            deck_list_total_cards,
        );
        let token = room.generate_unique_token(0);
        let clock_ms = room.initial_clock_ms();
        room.seats[0] = Some(RoomSeat {
            seat: 0,
            token: token.clone(),
            player_name: creator_name.to_string(),
            deck_id: req.deck_id,
            submitted_deck: req.submitted_deck,
            deck_validated: true,
            deck_card_count: creator_deck_card_count,
            is_bot: false,
            connected: true,
            ready: false,
            conn_id: Some(creator_conn_id),
            remaining_clock_ms: clock_ms,
            auto_yield: AutoYieldMode::None,
            auto_pass_no_moves: true,
            last_seen_log_seq: 0,
        });

        Ok((room, token))
    }

    const fn initial_clock_ms(&self) -> u64 {
        self.chess_clock_secs.saturating_mul(1000)
    }

    /// Returns the high-level lifecycle status of this room.
    #[must_use]
    pub fn status(&self) -> RoomStatus {
        match &self.session {
            None => RoomStatus::Lobby,
            Some(s) if s.is_game_over() => RoomStatus::GameOver,
            Some(_) => RoomStatus::InProgress,
        }
    }

    /// Returns `true` once the match has started (even if it has since ended).
    #[must_use]
    pub const fn is_match_started(&self) -> bool {
        self.session.is_some()
    }

    /// Verifies an optional password using salted iterated SHA-256 and constant-time comparison.
    #[must_use]
    pub fn verify_password(&self, candidate: Option<&str>) -> bool {
        match self.password_hash {
            None => true,
            Some(expected) => {
                let Some(pw) = candidate else {
                    return false;
                };
                if pw.len() > MAX_PASSWORD_LEN {
                    return false;
                }
                let got = hash_password(&self.password_salt, pw);
                constant_time_eq(&expected, &got)
            }
        }
    }

    /// Builds a concise lobby browser summary row for this room.
    #[must_use]
    pub fn summary(&self) -> RoomSummary {
        RoomSummary {
            room_id: self.room_id.clone(),
            name: self.name.clone(),
            format: self.format,
            max_seats: self.max_seats,
            occupied_seats: self.seats.iter().filter(|s| s.is_some()).count(),
            spectator_count: self.spectators.len(),
            admin_seat: self.admin_seat,
            status: self.status(),
            has_password: self.password_hash.is_some(),
            allow_spectators: self.allow_spectators,
            chess_clock_secs: self.chess_clock_secs,
            rule0_summary: self
                .effective_ruleset
                .rule0_diffs
                .iter()
                .map(|d| d.summary.clone())
                .collect(),
            effective_ruleset_hash: self.effective_ruleset.effective_ruleset_hash,
            replay_recorded_commands: self
                .replay
                .as_ref()
                .map_or(0, ReplayRecorder::command_count),
        }
    }

    /// Builds a fail-closed lobby snapshot redacted for a non-owning viewer (`viewer_seat = None`).
    ///
    /// Prefer [`Self::lobby_snapshot_for_viewer`] when serializing for a specific seated player
    /// so owners retain visibility of their own `custom_deck_name`.
    #[must_use]
    pub fn lobby_snapshot(&self) -> RoomLobbySnapshot {
        self.lobby_snapshot_for_viewer(None)
    }

    /// Builds a per-viewer lobby snapshot respecting [`DecklistVisibility`].
    ///
    /// - **Owner (`viewer_seat == Some(seat)`)**: retains own `custom_deck_name`, `decklist_redacted: false`.
    /// - **Non-owning players & spectators**:
    ///   - Under `Closed`: `custom_deck_name: None`, `decklist_redacted: true`.
    ///   - Under `Open`: `custom_deck_name` visible, `decklist_redacted: false`.
    #[must_use]
    pub fn lobby_snapshot_for_viewer(&self, viewer_seat: Option<u8>) -> RoomLobbySnapshot {
        let allow_peer_inspect = self.effective_ruleset.allows_peer_decklist_inspection();
        let seats = self
            .seats
            .iter()
            .filter_map(Option::as_ref)
            .map(|s| {
                let is_owner = viewer_seat == Some(s.seat);
                let can_inspect = is_owner || allow_peer_inspect;
                RoomSeatView {
                    seat: s.seat,
                    player_name: s.player_name.clone(),
                    deck_id: s.deck_id,
                    custom_deck_name: if can_inspect {
                        custom_deck_name_trimmed(s.submitted_deck.as_ref())
                    } else {
                        None
                    },
                    deck_validated: s.deck_validated,
                    deck_card_count: s.deck_card_count,
                    decklist_redacted: !can_inspect,
                    is_bot: s.is_bot,
                    connected: s.connected,
                    ready: s.ready,
                    is_admin: self.admin_seat == Some(s.seat),
                    remaining_clock_ms: s.remaining_clock_ms,
                    auto_yield: s.auto_yield,
                    auto_pass_no_moves: s.auto_pass_no_moves,
                }
            })
            .collect();

        let spectators = self
            .spectators
            .values()
            .map(|sp| SpectatorView {
                spectator_id: sp.spectator_id.clone(),
                name: sp.name.clone(),
                connected: true,
            })
            .collect();

        RoomLobbySnapshot {
            room_id: self.room_id.clone(),
            name: self.name.clone(),
            format: self.format,
            max_seats: self.max_seats,
            status: self.status(),
            admin_seat: self.admin_seat,
            has_password: self.password_hash.is_some(),
            allow_spectators: self.allow_spectators,
            chess_clock_secs: self.chess_clock_secs,
            seed: self.seed,
            effective_ruleset_hash: self.effective_ruleset.effective_ruleset_hash,
            rule0_diffs: self.effective_ruleset.rule0_diffs.clone(),
            effective_ruleset: self.effective_ruleset.clone(),
            seats,
            spectators,
        }
    }

    /// Server-side host-only Rust API returning each occupied seat's authoritative decklist.
    ///
    /// **MUST NEVER** be broadcast to non-owning clients or spectators when
    /// [`DecklistVisibility::Closed`] is active. Use [`Self::seat_decklists_for_viewer`] for
    /// all outbound wire responses.
    #[must_use]
    pub fn host_validated_decklists(&self) -> Vec<(u8, DeckList)> {
        self.seats
            .iter()
            .filter_map(Option::as_ref)
            .map(|s| (s.seat, s.active_deck_list()))
            .collect()
    }

    /// Builds per-viewer redacted [`SeatDecklistView`] entries respecting [`DecklistVisibility`].
    #[must_use]
    pub fn seat_decklists_for_viewer(
        &self,
        viewer_seat: Option<u8>,
    ) -> (DecklistVisibility, Vec<SeatDecklistView>) {
        let visibility = self.effective_ruleset.decklist_visibility;
        let entries = self
            .seats
            .iter()
            .filter_map(Option::as_ref)
            .map(|s| project_seat_decklist_view(s, visibility, viewer_seat))
            .collect();
        (visibility, entries)
    }

    /// Current `(seat, remaining_clock_ms)` list for snapshots.
    #[must_use]
    pub fn clocks_ms(&self) -> Vec<(u8, u64)> {
        self.seats
            .iter()
            .filter_map(Option::as_ref)
            .map(|s| (s.seat, s.remaining_clock_ms))
            .collect()
    }

    /// Current `(seat, auto_yield)` list for snapshots.
    #[must_use]
    pub fn auto_yields(&self) -> Vec<(u8, AutoYieldMode)> {
        self.seats
            .iter()
            .filter_map(Option::as_ref)
            .map(|s| (s.seat, s.auto_yield))
            .collect()
    }

    /// Current `(seat, auto_pass_no_moves)` list for snapshots.
    #[must_use]
    pub fn auto_pass_no_moves(&self) -> Vec<(u8, bool)> {
        self.seats
            .iter()
            .filter_map(Option::as_ref)
            .map(|s| (s.seat, s.auto_pass_no_moves))
            .collect()
    }

    /// Joins a human player into the first open seat, verifying password and Rule-0 rules.
    pub fn join_player(
        &mut self,
        conn_id: u64,
        player_name: String,
        password: Option<&str>,
        deck_id: DeckId,
        submitted_deck: Option<DeckList>,
    ) -> Result<(u8, String), String> {
        if self.is_match_started() {
            return Err("match has already started".to_string());
        }
        if !self.verify_password(password) {
            return Err("invalid room password".to_string());
        }
        let trimmed = validate_display_text(&player_name, "player name", MAX_FIELD_LEN)?;
        validate_deck_against_room_rules(
            deck_id,
            submitted_deck.as_ref(),
            &self.effective_ruleset,
            &self.catalog,
        )?;

        let max = usize::from(self.max_seats);
        let Some(seat_idx) = (0..max).find(|&idx| self.seats[idx].is_none()) else {
            return Err("room is full".to_string());
        };
        let seat = seat_idx as u8;
        let token = self.generate_unique_token(seat);
        let clock_ms = self.initial_clock_ms();

        let deck_card_count = submitted_deck
            .as_ref()
            .map_or_else(|| deck_by_id(deck_id).total_cards(), deck_list_total_cards);
        self.seats[seat_idx] = Some(RoomSeat {
            seat,
            token: token.clone(),
            player_name: trimmed.to_string(),
            deck_id,
            submitted_deck,
            deck_validated: true,
            deck_card_count,
            is_bot: false,
            connected: true,
            ready: false,
            conn_id: Some(conn_id),
            remaining_clock_ms: clock_ms,
            auto_yield: AutoYieldMode::None,
            auto_pass_no_moves: true,
            last_seen_log_seq: 0,
        });

        if self.admin_seat.is_none() {
            self.admin_seat = Some(seat);
        }

        Ok((seat, token))
    }

    /// Registers a spectator connection if allowed by room policy.
    pub fn join_spectator(&mut self, conn_id: u64, name: String) -> Result<String, String> {
        if !self.allow_spectators {
            return Err("spectators are disabled for this room".to_string());
        }
        if self.spectators.len() >= MAX_SPECTATORS_PER_ROOM {
            return Err(format!(
                "spectator limit ({MAX_SPECTATORS_PER_ROOM}) reached for this room"
            ));
        }
        let trimmed = validate_display_text(&name, "spectator name", MAX_FIELD_LEN)?;
        let id = format!("spec-{}", self.next_spectator_id);
        self.next_spectator_id = self.next_spectator_id.saturating_add(1);
        let _ = self.spectators.insert(
            id.clone(),
            SpectatorEntry {
                spectator_id: id.clone(),
                name: trimmed.to_string(),
                conn_id,
            },
        );
        Ok(id)
    }

    /// Removes a spectator by identifier.
    pub fn remove_spectator(&mut self, spectator_id: &str) -> bool {
        self.spectators.remove(spectator_id).is_some()
    }

    /// Verifies reconnect token and restores `conn_id` to `seat`.
    ///
    /// Returns `(evicted_old_conn_id, active_token, missed_log_entries)`.
    pub fn reconnect_player(
        &mut self,
        conn_id: u64,
        seat: u8,
        token: &str,
    ) -> Result<(Option<u64>, String, Vec<SessionLogEntry>), String> {
        let idx = usize::from(seat);
        if idx >= usize::from(self.max_seats) {
            return Err(format!("invalid seat index: {seat}"));
        }
        let Some(entry) = self.seats[idx].as_mut() else {
            return Err("invalid seat or reconnect token".to_string());
        };
        if entry.is_bot {
            return Err("cannot reconnect to a bot seat".to_string());
        }
        if !constant_time_eq(entry.token.as_bytes(), token.as_bytes()) {
            return Err("invalid seat or reconnect token".to_string());
        }

        let old_conn_id = entry.conn_id.filter(|&old| old != conn_id);
        entry.connected = true;
        entry.conn_id = Some(conn_id);
        let active_token = entry.token.clone();
        let last_seen = entry.last_seen_log_seq;

        let missed_log: Vec<SessionLogEntry> = self
            .full_action_log
            .iter()
            .filter(|item| item.sequence > last_seen)
            .cloned()
            .collect();

        Ok((old_conn_id, active_token, missed_log))
    }

    /// Handles a seated player disconnecting or explicitly leaving.
    ///
    /// Pre-start: frees the slot, clears any ante entry, and triggers automatic admin succession.
    /// Post-start: preserves the seat slot for game history; unintentional drops (`force_vacate == false`)
    /// preserve the reconnect token, while explicit leaves (`force_vacate == true`) rotate the token
    /// so the revoked token can no longer reconnect.
    pub fn disconnect_seat(&mut self, seat: u8, conn_id: u64, force_vacate: bool) -> bool {
        let idx = usize::from(seat);
        if idx >= self.seats.len() {
            return false;
        }
        let matches_conn = self.seats[idx]
            .as_ref()
            .is_some_and(|s| s.conn_id == Some(conn_id));
        if !matches_conn {
            return false;
        }

        if !self.is_match_started() {
            self.seats[idx] = None;
            self.ante.clear_seat(seat);
            if self.admin_seat == Some(seat) {
                self.reassign_admin_pre_start();
            }
            return true;
        }

        let rotated = if force_vacate {
            Some(self.generate_unique_token(seat))
        } else {
            None
        };
        if let Some(entry) = self.seats[idx].as_mut() {
            entry.conn_id = None;
            entry.connected = false;
            if let Some(new_token) = rotated {
                entry.token = new_token;
            }
        }
        true
    }

    /// Promotes the lowest occupied non-bot seat (fallback: lowest occupied seat) to Lobby Admin.
    fn reassign_admin_pre_start(&mut self) {
        let next_human = self
            .seats
            .iter()
            .filter_map(Option::as_ref)
            .find(|s| !s.is_bot)
            .map(|s| s.seat);
        let fallback = self
            .seats
            .iter()
            .filter_map(Option::as_ref)
            .next()
            .map(|s| s.seat);
        self.admin_seat = next_human.or(fallback);
    }

    /// Enforces that `actor_seat` is currently the Lobby Admin.
    pub fn ensure_admin(&self, actor_seat: u8) -> Result<(), String> {
        match self.admin_seat {
            Some(admin) if admin == actor_seat => Ok(()),
            Some(admin) => Err(format!(
                "unauthorized admin action: seat {actor_seat} is not Lobby Admin (admin is seat {admin})"
            )),
            None => Err("no Lobby Admin assigned for this room".to_string()),
        }
    }

    /// Lobby Admin action: kick a seated player before match start.
    ///
    /// Returns the kicked socket's `conn_id` (if connected) so the reactor can notify it.
    pub fn kick_seat(&mut self, actor_seat: u8, target_seat: u8) -> Result<Option<u64>, String> {
        self.ensure_admin(actor_seat)?;
        if self.is_match_started() {
            return Err("cannot kick seats after match has started".to_string());
        }
        let idx = usize::from(target_seat);
        if idx >= usize::from(self.max_seats) {
            return Err(format!("invalid target seat: {target_seat}"));
        }
        let Some(removed) = self.seats[idx].take() else {
            return Err(format!("seat {target_seat} is empty"));
        };
        self.ante.clear_seat(target_seat);
        if self.admin_seat == Some(target_seat) {
            self.reassign_admin_pre_start();
        }
        Ok(removed.conn_id)
    }

    /// Lobby Admin action: swap two seat slots pre-start.
    ///
    /// Returns `(seat_a_conn, seat_b_conn)` so the reactor updates bound seats on sockets.
    pub fn swap_seats(
        &mut self,
        actor_seat: u8,
        seat_a: u8,
        seat_b: u8,
    ) -> Result<(Option<u64>, Option<u64>), String> {
        self.ensure_admin(actor_seat)?;
        if self.is_match_started() {
            return Err("cannot swap seats after match has started".to_string());
        }
        let max = usize::from(self.max_seats);
        let idx_a = usize::from(seat_a);
        let idx_b = usize::from(seat_b);
        if idx_a >= max || idx_b >= max {
            return Err(format!("seat indices must be 0..{max}"));
        }
        if idx_a == idx_b {
            let conn = self.seats[idx_a].as_ref().and_then(|s| s.conn_id);
            return Ok((conn, conn));
        }

        self.seats.swap(idx_a, idx_b);
        if let Some(s) = self.seats[idx_a].as_mut() {
            s.seat = seat_a;
        }
        if let Some(s) = self.seats[idx_b].as_mut() {
            s.seat = seat_b;
        }
        // Fail closed: require swapped seats to re-confirm ante consent and stakes.
        self.ante.clear_seat(seat_a);
        self.ante.clear_seat(seat_b);
        if self.admin_seat == Some(seat_a) {
            self.admin_seat = Some(seat_b);
        } else if self.admin_seat == Some(seat_b) {
            self.admin_seat = Some(seat_a);
        }

        let conn_a = self.seats[idx_a].as_ref().and_then(|s| s.conn_id);
        let conn_b = self.seats[idx_b].as_ref().and_then(|s| s.conn_id);
        Ok((conn_a, conn_b))
    }

    /// Lobby Admin action: assign or clear an AI bot seat pre-start.
    pub fn set_bot_seat(
        &mut self,
        actor_seat: u8,
        target_seat: u8,
        is_bot: bool,
        name: Option<String>,
        deck_id: Option<DeckId>,
    ) -> Result<(), String> {
        self.ensure_admin(actor_seat)?;
        if self.is_match_started() {
            return Err("cannot change bot seats after match has started".to_string());
        }
        let idx = usize::from(target_seat);
        if idx >= usize::from(self.max_seats) {
            return Err(format!("invalid bot seat: {target_seat}"));
        }

        if is_bot {
            if let Some(existing) = &self.seats[idx]
                && !existing.is_bot
            {
                return Err(format!(
                    "seat {target_seat} is occupied by human player {}; kick first",
                    existing.player_name
                ));
            }
            let chosen_deck = deck_id.unwrap_or_else(|| DeckId::ALL[idx % DeckId::ALL.len()]);
            validate_deck_against_room_rules(
                chosen_deck,
                None,
                &self.effective_ruleset,
                &self.catalog,
            )?;
            let bot_name = match name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(raw) => validate_display_text(raw, "bot name", MAX_FIELD_LEN)?.to_owned(),
                None => format!("Bot Seat {target_seat}"),
            };
            let token = self.generate_unique_token(target_seat);
            let clock_ms = self.initial_clock_ms();
            let deck_card_count = deck_by_id(chosen_deck).total_cards();
            self.seats[idx] = Some(RoomSeat {
                seat: target_seat,
                token,
                player_name: bot_name,
                deck_id: chosen_deck,
                submitted_deck: None,
                deck_validated: true,
                deck_card_count,
                is_bot: true,
                connected: true,
                ready: true,
                conn_id: None,
                remaining_clock_ms: clock_ms,
                auto_yield: AutoYieldMode::None,
                auto_pass_no_moves: true,
                last_seen_log_seq: 0,
            });
        } else {
            let Some(existing) = &self.seats[idx] else {
                return Ok(());
            };
            if !existing.is_bot {
                return Err(format!("seat {target_seat} is not a bot seat"));
            }
            self.seats[idx] = None;
            self.ante.clear_seat(target_seat);
        }
        Ok(())
    }

    /// Lobby Admin action: update Rule-0 overrides using `ef-format-ruleset-engine`.
    pub fn update_rule0_override(
        &mut self,
        actor_seat: u8,
        override_cfg: LobbyRulesetOverride,
    ) -> Result<EffectiveRuleset, String> {
        let admin_seat = self
            .admin_seat
            .ok_or_else(|| "no Lobby Admin assigned for this room".to_string())?;
        if self.is_match_started() {
            return Err("cannot modify Rule-0 overrides after match has started".to_string());
        }
        let effective =
            apply_ruleset_override(&self.base_ruleset, &override_cfg, admin_seat, actor_seat)
                .map_err(|err| err.to_string())?;
        self.rule0_override = override_cfg;
        self.effective_ruleset = effective.clone();
        if !self.effective_ruleset.is_ante_enabled() {
            self.ante.clear_unlocked();
        }
        for seat in self.seats.iter_mut().filter_map(Option::as_mut) {
            seat.deck_validated = validate_deck_against_room_rules(
                seat.deck_id,
                seat.submitted_deck.as_ref(),
                &self.effective_ruleset,
                &self.catalog,
            )
            .is_ok();
        }
        Ok(effective)
    }

    /// Updates readiness for a human seat pre-start.
    pub fn set_ready(&mut self, seat: u8, ready: bool) -> Result<(), String> {
        if self.is_match_started() {
            return Err("match already started".to_string());
        }
        let Some(entry) = self
            .seats
            .get_mut(usize::from(seat))
            .and_then(Option::as_mut)
        else {
            return Err(format!("seat {seat} not occupied"));
        };
        entry.ready = ready;
        Ok(())
    }

    /// Updates a seat's selected deck, enforcing active Rule-0 overrides.
    pub fn select_deck(
        &mut self,
        seat: u8,
        deck_id: DeckId,
        submitted_deck: Option<DeckList>,
    ) -> Result<(), String> {
        if self.is_match_started() {
            return Err("cannot change decks after match has started".to_string());
        }
        validate_deck_against_room_rules(
            deck_id,
            submitted_deck.as_ref(),
            &self.effective_ruleset,
            &self.catalog,
        )?;
        let deck_card_count = submitted_deck
            .as_ref()
            .map_or_else(|| deck_by_id(deck_id).total_cards(), deck_list_total_cards);
        let Some(entry) = self
            .seats
            .get_mut(usize::from(seat))
            .and_then(Option::as_mut)
        else {
            return Err(format!("seat {seat} not occupied"));
        };
        entry.deck_id = deck_id;
        entry.submitted_deck = submitted_deck;
        entry.deck_validated = true;
        entry.deck_card_count = deck_card_count;
        Ok(())
    }

    /// Updates a seat's server-side priority auto-yield mode (`None`, F6, F2).
    pub fn set_auto_yield(&mut self, seat: u8, mode: AutoYieldMode) -> Result<(), String> {
        let Some(entry) = self
            .seats
            .get_mut(usize::from(seat))
            .and_then(Option::as_mut)
        else {
            return Err(format!("seat {seat} not occupied"));
        };
        entry.auto_yield = mode;
        Ok(())
    }

    /// Updates a seat's Arena-style smart auto-pass-when-no-legal-moves option.
    pub fn set_auto_pass_no_moves(&mut self, seat: u8, enabled: bool) -> Result<(), String> {
        let Some(entry) = self
            .seats
            .get_mut(usize::from(seat))
            .and_then(Option::as_mut)
        else {
            return Err(format!("seat {seat} not occupied"));
        };
        entry.auto_pass_no_moves = enabled;
        Ok(())
    }

    /// Updates a seat's explicit ante opt-in consent pre-start.
    pub fn set_ante_consent(&mut self, seat: u8, opted_in: bool) -> Result<(), String> {
        if self.is_match_started() {
            return Err("cannot modify ante consent after match has started".to_string());
        }
        if !self.effective_ruleset.is_ante_enabled() {
            return Err("ante wagering is disabled by room ruleset".to_string());
        }
        let occupied = self
            .seats
            .get(usize::from(seat))
            .and_then(Option::as_ref)
            .is_some();
        if !occupied {
            return Err(format!("seat {seat} not occupied"));
        }
        self.ante.set_consent(seat, opted_in)
    }

    /// Validates and records a seat's non-soulbound ante stake pre-start.
    pub fn submit_ante_stake(
        &mut self,
        seat: u8,
        cards: Vec<AnteStakeItem>,
        legal_starter_deck_count: usize,
    ) -> Result<(), String> {
        if self.is_match_started() {
            return Err("cannot modify ante stakes after match has started".to_string());
        }
        let occupied = self
            .seats
            .get(usize::from(seat))
            .and_then(Option::as_ref)
            .is_some();
        if !occupied {
            return Err(format!("seat {seat} not occupied"));
        }
        self.ante.submit_stake(
            seat,
            cards,
            legal_starter_deck_count,
            self.effective_ruleset.ante_mode,
        )
    }

    /// Builds the room's public [`DedicatedServerMsg::AnteStatusUpdated`] payload
    /// with format-normalized stake stats and zero unplayed decklist leakage.
    #[must_use]
    pub fn ante_status_message(&self) -> DedicatedServerMsg {
        let occupied_seats: Vec<u8> = self
            .seats
            .iter()
            .filter_map(Option::as_ref)
            .map(|s| s.seat)
            .collect();
        DedicatedServerMsg::AnteStatusUpdated {
            room_id: self.room_id.clone(),
            ante_mode: self.effective_ruleset.ante_mode,
            forged_variant_policy: self.effective_ruleset.forged_variant_policy,
            escrow_state: self.ante.escrow_state,
            seats: self.ante.build_seat_statuses(
                &occupied_seats,
                self.effective_ruleset.forged_variant_policy,
            ),
            settlement_ledger: self.ante.settlement_ledger.clone(),
        }
    }

    /// Atomically settles locked ante escrow at most once when the match ends.
    pub fn try_settle_ante_if_game_over(&mut self) -> Option<AnteSettlementLedger> {
        if self.ante.escrow_state != AnteEscrowState::Locked {
            return None;
        }
        let session = self.session.as_ref()?;
        if !session.is_game_over() {
            return None;
        }
        let winner_seat = match session.session_phase() {
            SessionPhase::GameOver {
                winner: Some(pid), ..
            } => u8::try_from(pid.0).ok(),
            _ => None,
        };
        let ledger = self.ante.settle_once(&self.room_id, winner_seat).ok()?;
        self.ante_settlement_pending = true;
        Some(ledger)
    }

    /// Lobby Admin action: validates all decks against Rule-0 and starts the authoritative match.
    pub fn start_match(&mut self, actor_seat: u8) -> Result<(), String> {
        self.ensure_admin(actor_seat)?;
        if self.is_match_started() {
            return Err("match already started".to_string());
        }

        let occupied: Vec<&RoomSeat> = self.seats.iter().filter_map(Option::as_ref).collect();
        if occupied.len() < 2 {
            return Err("need at least 2 seated players or bots to start".to_string());
        }

        for seat in &occupied {
            validate_deck_against_room_rules(
                seat.deck_id,
                seat.submitted_deck.as_ref(),
                &self.effective_ruleset,
                &self.catalog,
            )
            .map_err(|err| {
                format!(
                    "seat {} ({}) deck rejected: {err}",
                    seat.seat, seat.player_name
                )
            })?;
        }

        // Fail-closed unanimous ante consent, soulbound immunity, and starter-deck floor gate.
        if self.effective_ruleset.is_ante_enabled() {
            let human_seats: Vec<u8> = occupied
                .iter()
                .filter(|s| !s.is_bot)
                .map(|s| s.seat)
                .collect();
            self.ante
                .validate_and_lock(self.effective_ruleset.ante_mode, &human_seats)?;
        }

        let seat_configs: Vec<SeatConfig> = occupied
            .iter()
            .map(|s| SeatConfig {
                seat: PlayerId(u32::from(s.seat)),
                display_name: s.player_name.clone(),
                role: if s.is_bot {
                    SeatRole::Bot
                } else {
                    SeatRole::Human
                },
                deck: s.deck_id,
            })
            .collect();

        let admin_seat = self.admin_seat.unwrap_or(0);
        let resolver = CardCatalogResolver::default_offline();
        let mut compiled_custom_decks: Vec<(u8, ef_commander_deck_compiler::CompiledPlayableDeck)> =
            Vec::new();
        for seat in &occupied {
            if let Some(custom_deck) = seat.submitted_deck.as_ref() {
                let compiled = compile_submitted_deck(
                    custom_deck,
                    self.format,
                    &self.rule0_override,
                    admin_seat,
                    &resolver,
                )
                .map_err(|err| {
                    format!(
                        "seat {} ({}) custom deck compile failed: {err}",
                        seat.seat, seat.player_name
                    )
                })?;
                compiled_custom_decks.push((seat.seat, compiled));
            }
        }

        let mut session =
            CommanderLiveSession::new(SessionConfig::new(self.seed, seat_configs.clone()))
                .map_err(|err| err.to_string())?;
        apply_starting_life(&mut session, self.effective_ruleset.ruleset.starting_life);

        let mut custom_decks_for_replay: Vec<(u8, DeckList)> = Vec::new();
        for (seat_idx, compiled) in compiled_custom_decks {
            let seat_seed = custom_deck_seat_seed(self.seed, seat_idx);
            let payload = compiled.to_deck_payload();
            let _commanders = load_payload_into_session(
                &payload,
                &mut session,
                PlayerId(u32::from(seat_idx)),
                seat_seed,
            )
            .map_err(|err| format!("seat {seat_idx} custom deck instantiation failed: {err}"))?;
            if let Some(deck_list) = self.seats[usize::from(seat_idx)]
                .as_ref()
                .and_then(|s| s.submitted_deck.clone())
            {
                custom_decks_for_replay.push((seat_idx, deck_list));
            }
        }

        let header = ReplayHeader {
            version: REPLAY_FORMAT_VERSION,
            room_id: self.room_id.0.clone(),
            room_name: self.name.clone(),
            format: self.format,
            seed: self.seed,
            seats: seat_configs,
            rule0_override: self.rule0_override.clone(),
            effective_ruleset_hash: self.effective_ruleset.effective_ruleset_hash,
            starting_life: self.effective_ruleset.ruleset.starting_life,
            chess_clock_secs: self.chess_clock_secs,
            custom_decks: custom_decks_for_replay,
        };
        let initial_digest = session.replay_digest();
        self.replay = Some(ReplayRecorder::start(header, initial_digest));
        self.session = Some(session);
        self.seq = 1;
        self.last_clock_tick = Some(Instant::now());
        self.sync_action_log();
        Ok(())
    }

    /// Executes a gameplay command for `seat`, records it in `.efreplay`, and updates logs.
    pub fn submit_command(&mut self, seat: u8, command: ClientCommand) -> Result<(), String> {
        let Some(session) = self.session.as_mut() else {
            return Err("match has not started".to_string());
        };
        let outcome = session
            .submit_command(PlayerId(u32::from(seat)), command.clone())
            .map_err(|err| err.to_string())?;
        let digest = session.replay_digest();
        let phase = session.phase();
        if let Some(recorder) = self.replay.as_mut() {
            let _ = recorder.record_command(RecordedCommandInput {
                seat,
                command,
                state_digest_after: digest,
                turn_number: outcome.turn_number,
                phase,
                summary: outcome.summary,
                winner: outcome.winner,
            });
        }
        self.seq = self.seq.saturating_add(1);
        self.sync_action_log();
        let _ = self.try_settle_ante_if_game_over();
        Ok(())
    }

    /// Advances chess clocks, priority auto-yields (F6/F2), and optional AI bot turns.
    pub fn tick(&mut self, now: Instant, step_bots: bool, max_bot_steps: usize) -> RoomTickEvents {
        let mut events = RoomTickEvents {
            state_changed: false,
            clock_expired_seats: Vec::new(),
            auto_yields: Vec::new(),
            auto_pass_applied: Vec::new(),
            ante_settled: false,
        };

        let Some(session) = self.session.as_ref() else {
            return events;
        };
        if session.is_game_over() {
            self.last_clock_tick = None;
            let _ = self.try_settle_ante_if_game_over();
            if self.ante_settlement_pending {
                self.ante_settlement_pending = false;
                events.ante_settled = true;
            }
            return events;
        }

        // 1. Chess-clock countdown for the active human seat expected to act.
        if self.chess_clock_secs > 0 && session.session_phase() == SessionPhase::ActiveGame {
            let elapsed_ms = self.last_clock_tick.map_or(0, |prev| {
                u64::try_from(now.saturating_duration_since(prev).as_millis()).unwrap_or(u64::MAX)
            });
            self.last_clock_tick = Some(now);
            if elapsed_ms > 0
                && let Some(actor_seat) = self.current_clock_target_seat()
            {
                let mut expired = false;
                if let Some(entry) = self.seats[usize::from(actor_seat)].as_mut()
                    && !entry.is_bot
                {
                    entry.remaining_clock_ms = entry.remaining_clock_ms.saturating_sub(elapsed_ms);
                    if entry.remaining_clock_ms == 0 {
                        expired = true;
                    }
                }
                if expired
                    && self
                        .submit_command(actor_seat, ClientCommand::Concede)
                        .is_ok()
                {
                    events.state_changed = true;
                    events.clock_expired_seats.push(actor_seat);
                }
            }
        } else {
            self.last_clock_tick = Some(now);
        }

        // 2. Server-side F6 / F2 priority auto-yields.
        let mut yield_counts: BTreeMap<(u8, AutoYieldMode), usize> = BTreeMap::new();
        let mut stopped_at_end_step_seats: Vec<u8> = Vec::new();
        for _ in 0..MAX_AUTO_YIELD_STEPS_PER_TICK {
            let Some((seat, mode)) = self.next_auto_yield_action() else {
                break;
            };
            match mode {
                AutoYieldMode::None => break,
                AutoYieldMode::PassUntilEndStep => {
                    let phase = self.session.as_ref().map(CommanderLiveSession::phase);
                    if phase == Some(Phase::Ending(EndingStep::End)) {
                        if let Some(entry) = self.seats[usize::from(seat)].as_mut() {
                            entry.auto_yield = AutoYieldMode::None;
                        }
                        stopped_at_end_step_seats.push(seat);
                        break;
                    }
                    if self
                        .submit_command(seat, ClientCommand::PassPriority)
                        .is_ok()
                    {
                        events.state_changed = true;
                        let count = yield_counts.entry((seat, mode)).or_insert(0);
                        *count = count.saturating_add(1);
                    } else {
                        break;
                    }
                }
                AutoYieldMode::PassUntilStackResolves => {
                    let stack_empty = self
                        .session
                        .as_ref()
                        .is_none_or(|s| s.engine().state.game.stack.is_empty());
                    if stack_empty {
                        if let Some(entry) = self.seats[usize::from(seat)].as_mut() {
                            entry.auto_yield = AutoYieldMode::None;
                        }
                        break;
                    }
                    if self
                        .submit_command(seat, ClientCommand::PassPriority)
                        .is_ok()
                    {
                        events.state_changed = true;
                        let count = yield_counts.entry((seat, mode)).or_insert(0);
                        *count = count.saturating_add(1);
                    } else {
                        break;
                    }
                }
            }
        }
        for ((seat, mode), passes) in yield_counts {
            events.auto_yields.push((seat, mode, passes));
        }

        // 2b. Per-seat Arena-style smart auto-pass when zero meaningful non-pass moves exist.
        // Skip seats whose F6 PassUntilEndStep just cleared at Ending(End) this tick so
        // the explicit End-step stop is honored before any further smart auto-pass runs.
        let mut auto_pass_counts: BTreeMap<u8, usize> = BTreeMap::new();
        for _ in 0..MAX_AUTO_YIELD_STEPS_PER_TICK {
            let Some(seat) = self.next_auto_pass_no_moves_seat() else {
                break;
            };
            if stopped_at_end_step_seats.contains(&seat) {
                break;
            }
            if self
                .submit_command(seat, ClientCommand::PassPriority)
                .is_ok()
            {
                events.state_changed = true;
                let count = auto_pass_counts.entry(seat).or_insert(0);
                *count = count.saturating_add(1);
            } else {
                break;
            }
        }
        for (seat, passes) in auto_pass_counts {
            events.auto_pass_applied.push((seat, passes));
        }

        // 3. Deterministic bot step (explicitly chooses & records ClientCommand!).
        if step_bots {
            for _ in 0..max_bot_steps {
                let Some((bot_seat, cmd)) = self.choose_bot_command() else {
                    break;
                };
                if self.submit_command(bot_seat, cmd).is_ok() {
                    events.state_changed = true;
                } else {
                    break;
                }
            }
        }

        let _ = self.try_settle_ante_if_game_over();
        if self.ante_settlement_pending {
            self.ante_settlement_pending = false;
            events.ante_settled = true;
        }

        events
    }

    fn current_clock_target_seat(&self) -> Option<u8> {
        let session = self.session.as_ref()?;
        if session.session_phase() != SessionPhase::ActiveGame {
            return None;
        }
        if let Some(holder) = session.priority_player() {
            return u8::try_from(holder.0).ok();
        }
        session
            .awaiting_blockers_from()
            .into_iter()
            .next()
            .and_then(|pid| u8::try_from(pid.0).ok())
    }

    fn next_auto_yield_action(&self) -> Option<(u8, AutoYieldMode)> {
        let session = self.session.as_ref()?;
        if session.session_phase() != SessionPhase::ActiveGame {
            return None;
        }
        let holder = session.priority_player()?;
        let seat = u8::try_from(holder.0).ok()?;
        let entry = self.seats.get(usize::from(seat))?.as_ref()?;
        if entry.auto_yield == AutoYieldMode::None {
            return None;
        }
        // Only auto-yield when the player actually holds priority and is alive.
        let active = session
            .engine()
            .state
            .game
            .players
            .get(&holder)
            .is_some_and(|p| p.status == PlayerStatus::Active);
        active.then_some((seat, entry.auto_yield))
    }

    fn next_auto_pass_no_moves_seat(&self) -> Option<u8> {
        let session = self.session.as_ref()?;
        if session.session_phase() != SessionPhase::ActiveGame {
            return None;
        }
        let holder = session.priority_player()?;
        let seat = u8::try_from(holder.0).ok()?;
        let entry = self.seats.get(usize::from(seat))?.as_ref()?;
        if entry.is_bot
            || !entry.connected
            || !entry.auto_pass_no_moves
            || entry.auto_yield != AutoYieldMode::None
        {
            return None;
        }
        let active = session
            .engine()
            .state
            .game
            .players
            .get(&holder)
            .is_some_and(|p| p.status == PlayerStatus::Active);
        if !active {
            return None;
        }
        if session.awaiting_blockers_from().contains(&holder) {
            return None;
        }
        if has_meaningful_non_pass_moves(session, holder) {
            return None;
        }
        Some(seat)
    }

    fn choose_bot_command(&self) -> Option<(u8, ClientCommand)> {
        let session = self.session.as_ref()?;
        match session.session_phase() {
            SessionPhase::GameOver { .. } => None,
            SessionPhase::Mulligan => {
                let bot_pid = session.seat_ids().into_iter().find(|&pid| {
                    let seat_idx = usize::try_from(pid.0).unwrap_or(usize::MAX);
                    let is_bot = self
                        .seats
                        .get(seat_idx)
                        .and_then(Option::as_ref)
                        .is_some_and(|s| s.is_bot);
                    let not_kept = session.mulligan_state(pid).is_some_and(|m| !m.has_kept);
                    let alive = session
                        .engine()
                        .state
                        .game
                        .players
                        .get(&pid)
                        .is_some_and(|p| p.status == PlayerStatus::Active);
                    is_bot && not_kept && alive
                })?;
                let mull = session.mulligan_state(bot_pid)?;
                let hand_ids: Vec<_> = session
                    .engine()
                    .state
                    .game
                    .zones
                    .values()
                    .find(|z| z.kind() == ZoneKind::Hand && z.owner() == Some(bot_pid))
                    .map(|z| z.objects().to_vec())
                    .unwrap_or_default();
                let land_count = hand_ids
                    .iter()
                    .filter(|id| {
                        session
                            .engine()
                            .state
                            .objects
                            .get(id)
                            .is_some_and(|m| m.kind == CardKind::Land)
                    })
                    .count();
                let cmd = if (2..=5).contains(&land_count) || mull.mulligans_taken >= 2 {
                    let mut ranked = hand_ids;
                    ranked.sort_by_key(|id| {
                        let meta = session.engine().state.objects.get(id);
                        let is_land = meta.is_some_and(|m| m.kind == CardKind::Land);
                        let mv = meta.map_or(0, |m| m.mana_cost.mana_value());
                        (is_land, std::cmp::Reverse(mv), id.0)
                    });
                    ranked.truncate(mull.awaiting_bottom_count());
                    ClientCommand::KeepHand {
                        bottom_card_ids: ranked,
                    }
                } else {
                    ClientCommand::Mulligan
                };
                Some((u8::try_from(bot_pid.0).ok()?, cmd))
            }
            SessionPhase::ActiveGame => {
                let bot_pid = if let Some(holder) = session.priority_player() {
                    holder
                } else {
                    session.awaiting_blockers_from().into_iter().next()?
                };
                let seat = u8::try_from(bot_pid.0).ok()?;
                let is_bot = self
                    .seats
                    .get(usize::from(seat))
                    .and_then(Option::as_ref)
                    .is_some_and(|s| s.is_bot);
                if !is_bot {
                    return None;
                }
                let snap = session.snapshot_for(bot_pid).ok()?;
                let chosen = snap
                    .legal_actions
                    .iter()
                    .find(|a| a.action_kind == "play_land")
                    .or_else(|| {
                        snap.legal_actions
                            .iter()
                            .find(|a| a.action_kind == "cast_commander")
                    })
                    .or_else(|| {
                        snap.legal_actions
                            .iter()
                            .find(|a| a.action_kind == "cast_spell")
                    })
                    .or_else(|| {
                        snap.legal_actions
                            .iter()
                            .find(|a| a.action_kind == "declare_attackers")
                    })
                    .or_else(|| {
                        snap.legal_actions
                            .iter()
                            .find(|a| a.action_kind == "declare_blockers")
                    })
                    .or_else(|| {
                        snap.legal_actions
                            .iter()
                            .find(|a| a.action_kind == "pass_priority")
                    })
                    .or_else(|| snap.legal_actions.first())?;
                Some((seat, chosen.command.clone()))
            }
        }
    }

    /// Produces a strictly per-seat redacted snapshot and advances `last_seen_log_seq`.
    pub fn snapshot_for_seat_and_mark_seen(
        &mut self,
        seat: u8,
    ) -> Option<ef_commander_live_session::RedactedTableSnapshot> {
        let session = self.session.as_ref()?;
        let snap = session.snapshot_for(PlayerId(u32::from(seat))).ok()?;
        let latest_seq = self.last_recorded_log_seq;
        if let Some(entry) = self
            .seats
            .get_mut(usize::from(seat))
            .and_then(Option::as_mut)
        {
            entry.last_seen_log_seq = latest_seq;
        }
        Some(snap)
    }

    /// Produces a strictly redacted public snapshot for spectators.
    #[must_use]
    pub fn spectator_snapshot(&self) -> Option<SpectatorTableSnapshot> {
        let session = self.session.as_ref()?;
        build_spectator_snapshot(
            session,
            self.effective_ruleset.effective_ruleset_hash,
            &self.clocks_ms(),
            &self.auto_yields(),
            &self.auto_pass_no_moves(),
        )
    }

    /// Exports the deterministic `.efreplay` JSONL transcript recorded so far.
    pub fn export_replay_jsonl(&self) -> Result<(String, usize, u64), String> {
        let Some(recorder) = self.replay.as_ref() else {
            return Err("no replay recorded yet (match has not started)".to_string());
        };
        let jsonl = recorder.export_jsonl().map_err(|err| err.to_string())?;
        Ok((jsonl, recorder.command_count(), recorder.final_digest()))
    }

    fn sync_action_log(&mut self) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        for entry in session.action_log() {
            if entry.sequence > self.last_recorded_log_seq {
                self.last_recorded_log_seq = entry.sequence;
                self.full_action_log.push(entry.clone());
            }
        }
        if self.full_action_log.len() > MAX_FULL_LOG_ENTRIES {
            let drain = self.full_action_log.len() - MAX_FULL_LOG_ENTRIES;
            let _ = self.full_action_log.drain(0..drain);
        }
    }

    fn generate_unique_token(&mut self, seat: u8) -> String {
        loop {
            self.token_nonce = self.token_nonce.saturating_add(1);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let mut h1 = RandomState::new().build_hasher();
            h1.write(self.room_id.0.as_bytes());
            h1.write_u8(seat);
            h1.write_u64(self.token_nonce);
            h1.write_u128(nanos);
            let mut h2 = RandomState::new().build_hasher();
            h2.write_u64(h1.finish());
            h2.write_u64(self.seed);
            let token = format!("{:016x}{:016x}", h1.finish(), h2.finish());
            let exists = self
                .seats
                .iter()
                .any(|entry| entry.as_ref().is_some_and(|s| s.token == token));
            if !exists {
                return token;
            }
        }
    }
}

/// Validates a starter deck blueprint (and optional custom decklist) against active Rule-0 rules.
pub fn validate_deck_against_room_rules(
    deck_id: DeckId,
    submitted_deck: Option<&DeckList>,
    effective: &EffectiveRuleset,
    catalog: &CardCatalogSnapshot,
) -> Result<(), String> {
    if let Some(deck_list) = submitted_deck {
        let report = validate_deck_against_ruleset(deck_list, effective, catalog);
        if !report.is_legal {
            let mut reasons = Vec::new();
            for issue in &report.deck_issues {
                reasons.push(format!("{issue:?}"));
            }
            for issue in &report.card_issues {
                reasons.push(format!("{issue:?}"));
            }
            return Err(format!(
                "deck rejected by effective ruleset ({:#018x}): {}",
                effective.effective_ruleset_hash,
                reasons.join("; ")
            ));
        }
        // When a custom deck is submitted it replaces the fallback blueprint at match start.
        return Ok(());
    }

    // Always enforce Rule-0 house bans on the selected blueprint deck's cards too.
    let blueprint = deck_by_id(deck_id);
    if effective.is_house_banned(&blueprint.commander.name) {
        return Err(format!(
            "commander '{}' is house-banned by Rule-0",
            blueprint.commander.name
        ));
    }
    for card in &blueprint.main_deck {
        let normalized = normalize_card_name(&card.name);
        if effective
            .house_banned_cards
            .iter()
            .any(|banned| normalize_card_name(banned) == normalized)
        {
            return Err(format!(
                "card '{}' in deck '{}' is house-banned by Rule-0",
                card.name, blueprint.name
            ));
        }
    }

    Ok(())
}

/// Converts a validated [`DeckList`] into a [`CompilerDeckInput`] preserving printing provenance.
fn deck_list_to_compiler_input(
    deck: &DeckList,
    format: FormatId,
    rule0_override: &LobbyRulesetOverride,
) -> CompilerDeckInput {
    let map_entries = |entries: &[ef_mtg_deckbuilder::DeckEntry]| -> Vec<DeckCardInput> {
        entries
            .iter()
            .map(|entry| {
                DeckCardInput::new(entry.quantity, entry.name.clone())
                    .with_printing(entry.set_code.clone(), entry.collector_number.clone())
            })
            .collect()
    };

    let deck_name = deck
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("Custom Submitted Deck")
        .to_owned();

    CompilerDeckInput {
        deck_name,
        commanders: map_entries(&deck.commander),
        companions: map_entries(&deck.companion),
        mainboard: map_entries(&deck.deck),
        sideboard: map_entries(&deck.sideboard),
        format: Some(format),
        ruleset_override: Some(rule0_override.clone()),
    }
}

/// Derives the deterministic per-seat RNG seed used when instantiating a custom deck.
pub(crate) const fn custom_deck_seat_seed(match_seed: u64, seat_idx: u8) -> u64 {
    match_seed.wrapping_add(
        (seat_idx as u64)
            .wrapping_add(1)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15),
    )
}

/// Compiles a submitted [`DeckList`] against the active room format and Rule-0 overrides.
pub(crate) fn compile_submitted_deck(
    deck: &DeckList,
    format: FormatId,
    rule0_override: &LobbyRulesetOverride,
    admin_seat: u8,
    resolver: &CardCatalogResolver,
) -> Result<ef_commander_deck_compiler::CompiledPlayableDeck, String> {
    let input = deck_list_to_compiler_input(deck, format, rule0_override);
    let options = CompilerOptions {
        unknown_card_policy: UnknownCardPolicy::Strict,
        admin_seat,
        actor_seat: admin_seat,
        ..CompilerOptions::default()
    };
    compile_commander_deck(&input, resolver, &options).map_err(|err| err.to_string())
}

fn generate_salt(conn_id: u64, seed: u64) -> [u8; 32] {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut salt = [0u8; 32];
    for (idx, chunk) in salt.as_chunks_mut::<8>().0.iter_mut().enumerate() {
        let mut h = RandomState::new().build_hasher();
        h.write_usize(idx);
        h.write_u64(conn_id);
        h.write_u64(seed);
        h.write_u128(nanos);
        chunk.copy_from_slice(&h.finish().to_le_bytes());
    }
    salt
}

fn hash_password(salt: &[u8; 32], password: &str) -> [u8; 32] {
    let mut buf = Vec::with_capacity(32 + password.len());
    buf.extend_from_slice(salt);
    buf.extend_from_slice(password.as_bytes());
    let mut digest = sha256(&buf);
    let mut round_input = [0u8; 64];
    round_input[..32].copy_from_slice(salt);
    for _ in 1..PASSWORD_HASH_ROUNDS {
        round_input[32..].copy_from_slice(&digest);
        digest = sha256(&round_input);
    }
    digest
}

use ef_core::digest::sha256;

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Returns `true` when `player` has at least one meaningful non-pass move available
/// (playable land, castable spell in hand/command/exile/graveyard including with untapped
/// mana sources, non-mana activated ability, legal attacker during `DeclareAttackers`,
/// or pending blocker declaration).
fn has_meaningful_non_pass_moves(session: &CommanderLiveSession, player: PlayerId) -> bool {
    if session.awaiting_blockers_from().contains(&player) {
        return true;
    }

    let engine = session.engine();
    let mut mana_sources: BTreeMap<ObjectId, Vec<Color>> = BTreeMap::new();
    for opt in engine.legal_actions(player) {
        match opt.action {
            GameAction::PlayLand { .. }
            | GameAction::CastSpell { .. }
            | GameAction::ActivateAbility { .. } => return true,
            GameAction::TapForMana { object_id, color } => {
                mana_sources.entry(object_id).or_default().push(color);
            }
            GameAction::PassPriority
            | GameAction::Concede
            | GameAction::ResolveTopOfStack
            | GameAction::DeclareAttackers { .. }
            | GameAction::DeclareBlockers { .. } => {}
        }
    }

    // Check whether the active player controls any untapped creature able to attack
    // during DeclareAttackers.
    if session.phase() == Phase::Combat(CombatStep::DeclareAttackers)
        && session.active_player() == player
        && engine.state.game.permanents.values().any(|perm| {
            perm.controller == player && perm.is_creature && perm.tapped_state == TapState::Untapped
        })
    {
        return true;
    }

    // Check whether any non-land card in hand or owned command zone is castable if
    // the player taps their currently available mana sources.
    let Some(pstate) = engine.state.game.players.get(&player) else {
        return false;
    };
    let mut base_pool = pstate.mana_pool;
    let mut flex_sources: Vec<Vec<Color>> = Vec::new();
    for colors in mana_sources.into_values() {
        if let [only] = colors.as_slice() {
            base_pool.add(ManaUnit::Colored(*only), 1);
        } else if !colors.is_empty() {
            flex_sources.push(colors);
        }
    }

    let sorcery_ok = engine.state.game.turn_order.active_player() == player
        && engine.state.game.stack.is_empty()
        && matches!(
            engine.state.game.phase,
            Phase::PrecombatMain | Phase::PostcombatMain
        );

    for (zone_kind, owner_filter, from_command_zone) in [
        (ZoneKind::Hand, Some(player), false),
        (ZoneKind::Command, None, true),
    ] {
        let Some(zone) = engine
            .state
            .game
            .zones
            .values()
            .find(|z| z.kind() == zone_kind && z.owner() == owner_filter)
        else {
            continue;
        };
        for &obj_id in zone.objects() {
            let Some(meta) = engine.state.objects.get(&obj_id) else {
                continue;
            };
            if from_command_zone && meta.owner != player {
                continue;
            }
            if meta.kind == CardKind::Land {
                continue;
            }
            if meta.timing == SpellTiming::Sorcery && !sorcery_ok {
                continue;
            }
            let tax = if from_command_zone {
                engine.state.game.commander_tracker.commander_tax(obj_id)
            } else {
                0
            };
            let total_cost = meta.mana_cost.with_additional_generic(tax);
            if can_pay_with_sources(base_pool, &flex_sources, &total_cost) {
                return true;
            }
        }
    }

    false
}

fn can_pay_with_sources(pool: ManaPool, flex_sources: &[Vec<Color>], cost: &ManaCost) -> bool {
    let mut working = pool;
    if working.spend_cost(cost).is_ok() {
        return true;
    }
    let Some((first, rest)) = flex_sources.split_first() else {
        return false;
    };
    if flex_sources.len() > 12 {
        return true;
    }
    for &color in first {
        let mut next_pool = pool;
        next_pool.add(ManaUnit::Colored(color), 1);
        if can_pay_with_sources(next_pool, rest, cost) {
            return true;
        }
    }
    false
}
