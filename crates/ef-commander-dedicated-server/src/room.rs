//! Isolated multi-seat Commander room state, Lobby Admin authority, Rule-0 enforcement,
//! chess-clock tracking, priority auto-yields (F6/F2), and deterministic replay integration.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig,
    SessionLogEntry, SessionPhase, deck_by_id, fnv1a_64,
};
use ef_format_ruleset_engine::{
    EffectiveRuleset, FormatId, FormatRuleset, LobbyRulesetOverride, apply_ruleset_override,
    builtin_ruleset, default_extended_catalog, normalize_card_name, validate_deck_against_ruleset,
};
use ef_mtg_deckbuilder::{CardCatalogSnapshot, DeckList};
use ef_mtg_rules::{CardKind, EndingStep, Phase, PlayerId, PlayerStatus, ZoneKind};

use crate::protocol::{
    AutoYieldMode, CreateRoomRequest, RoomId, RoomLobbySnapshot, RoomSeatView, RoomStatus,
    RoomSummary, SpectatorTableSnapshot, SpectatorView,
};
use crate::redaction::{apply_starting_life, build_spectator_snapshot};
use crate::replay::{REPLAY_FORMAT_VERSION, RecordedCommandInput, ReplayHeader, ReplayRecorder};

const MAX_FULL_LOG_ENTRIES: usize = 2048;
const MAX_AUTO_YIELD_STEPS_PER_TICK: usize = 64;

/// Internal seat state stored inside a [`RoomState`].
#[derive(Debug, Clone)]
pub struct RoomSeat {
    pub seat: u8,
    pub token: String,
    pub player_name: String,
    pub deck_id: DeckId,
    pub submitted_deck: Option<DeckList>,
    pub is_bot: bool,
    pub connected: bool,
    pub ready: bool,
    pub conn_id: Option<u64>,
    pub remaining_clock_ms: u64,
    pub auto_yield: AutoYieldMode,
    pub last_seen_log_seq: u64,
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
}

/// Self-contained state for one isolated Commander room pod.
pub struct RoomState {
    pub room_id: RoomId,
    pub name: String,
    pub format: FormatId,
    pub max_seats: u8,
    password_salt: u64,
    password_hash: Option<u64>,
    pub allow_spectators: bool,
    pub chess_clock_secs: u64,
    pub seed: u64,
    pub admin_seat: Option<u8>,
    base_ruleset: FormatRuleset,
    pub rule0_override: LobbyRulesetOverride,
    pub effective_ruleset: EffectiveRuleset,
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
        let name = req.name.trim();
        if name.is_empty() || name.len() > 128 {
            return Err("room name must be 1..=128 bytes".to_string());
        }
        let creator_name = req.creator_name.trim();
        if creator_name.is_empty() || creator_name.len() > 128 {
            return Err("creator name must be 1..=128 bytes".to_string());
        }
        if !(2..=4).contains(&req.max_seats) {
            return Err(format!("max_seats must be 2..=4, got {}", req.max_seats));
        }

        let base_ruleset = builtin_ruleset(req.format);
        let rule0_override = LobbyRulesetOverride::none();
        let effective_ruleset = EffectiveRuleset::from_base(base_ruleset.clone());
        let catalog = default_extended_catalog();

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
            .map(|p| hash_password(salt, p));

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

        let token = room.generate_unique_token(0);
        let clock_ms = room.initial_clock_ms();
        room.seats[0] = Some(RoomSeat {
            seat: 0,
            token: token.clone(),
            player_name: creator_name.to_string(),
            deck_id: req.deck_id,
            submitted_deck: req.submitted_deck,
            is_bot: false,
            connected: true,
            ready: false,
            conn_id: Some(creator_conn_id),
            remaining_clock_ms: clock_ms,
            auto_yield: AutoYieldMode::None,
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

    /// Verifies an optional password using salted FNV-1a and constant-time comparison.
    #[must_use]
    pub fn verify_password(&self, candidate: Option<&str>) -> bool {
        match self.password_hash {
            None => true,
            Some(expected) => {
                let Some(pw) = candidate else {
                    return false;
                };
                let got = hash_password(self.password_salt, pw);
                constant_time_eq(&expected.to_le_bytes(), &got.to_le_bytes())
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

    /// Builds the full public lobby snapshot propagated to all room members and spectators.
    #[must_use]
    pub fn lobby_snapshot(&self) -> RoomLobbySnapshot {
        let seats = self
            .seats
            .iter()
            .filter_map(Option::as_ref)
            .map(|s| RoomSeatView {
                seat: s.seat,
                player_name: s.player_name.clone(),
                deck_id: s.deck_id,
                custom_deck_name: s
                    .submitted_deck
                    .as_ref()
                    .and_then(|d| d.name.as_deref())
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                    .map(str::to_owned),
                is_bot: s.is_bot,
                connected: s.connected,
                ready: s.ready,
                is_admin: self.admin_seat == Some(s.seat),
                remaining_clock_ms: s.remaining_clock_ms,
                auto_yield: s.auto_yield,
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
        let trimmed = player_name.trim();
        if trimmed.is_empty() || trimmed.len() > 128 {
            return Err("player name must be 1..=128 bytes".to_string());
        }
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

        self.seats[seat_idx] = Some(RoomSeat {
            seat,
            token: token.clone(),
            player_name: trimmed.to_string(),
            deck_id,
            submitted_deck,
            is_bot: false,
            connected: true,
            ready: false,
            conn_id: Some(conn_id),
            remaining_clock_ms: clock_ms,
            auto_yield: AutoYieldMode::None,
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
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.len() > 128 {
            return Err("spectator name must be 1..=128 bytes".to_string());
        }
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
    /// Pre-start: frees the slot and triggers automatic admin succession if needed.
    /// Post-start: preserves the seat and reconnect token so the player can rejoin mid-game.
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

        if self.is_match_started() && !force_vacate {
            if let Some(entry) = self.seats[idx].as_mut() {
                entry.conn_id = None;
                entry.connected = false;
            }
            return true;
        }

        if !self.is_match_started() {
            self.seats[idx] = None;
            if self.admin_seat == Some(seat) {
                self.reassign_admin_pre_start();
            }
            return true;
        }

        if let Some(entry) = self.seats[idx].as_mut() {
            entry.conn_id = None;
            entry.connected = false;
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
            let bot_name = name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map_or_else(|| format!("Bot Seat {target_seat}"), str::to_owned);
            let token = self.generate_unique_token(target_seat);
            let clock_ms = self.initial_clock_ms();
            self.seats[idx] = Some(RoomSeat {
                seat: target_seat,
                token,
                player_name: bot_name,
                deck_id: chosen_deck,
                submitted_deck: None,
                is_bot: true,
                connected: true,
                ready: true,
                conn_id: None,
                remaining_clock_ms: clock_ms,
                auto_yield: AutoYieldMode::None,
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
        let Some(entry) = self
            .seats
            .get_mut(usize::from(seat))
            .and_then(Option::as_mut)
        else {
            return Err(format!("seat {seat} not occupied"));
        };
        entry.deck_id = deck_id;
        entry.submitted_deck = submitted_deck;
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

        let mut session =
            CommanderLiveSession::new(SessionConfig::new(self.seed, seat_configs.clone()))
                .map_err(|err| err.to_string())?;
        apply_starting_life(&mut session, self.effective_ruleset.ruleset.starting_life);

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
        Ok(())
    }

    /// Advances chess clocks, priority auto-yields (F6/F2), and optional AI bot turns.
    pub fn tick(&mut self, now: Instant, step_bots: bool, max_bot_steps: usize) -> RoomTickEvents {
        let mut events = RoomTickEvents {
            state_changed: false,
            clock_expired_seats: Vec::new(),
            auto_yields: Vec::new(),
        };

        let Some(session) = self.session.as_ref() else {
            return events;
        };
        if session.is_game_over() {
            self.last_clock_tick = None;
            return events;
        }

        // 1. Chess-clock countdown for the active human seat expected to act.
        if self.chess_clock_secs > 0 && session.session_phase() == SessionPhase::ActiveGame {
            let elapsed_ms = self.last_clock_tick.map_or(0, |prev| {
                now.saturating_duration_since(prev).as_millis() as u64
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
                        break;
                    }
                    if self
                        .submit_command(seat, ClientCommand::PassPriority)
                        .is_ok()
                    {
                        events.state_changed = true;
                        *yield_counts.entry((seat, mode)).or_insert(0) += 1;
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
                        *yield_counts.entry((seat, mode)).or_insert(0) += 1;
                    } else {
                        break;
                    }
                }
            }
        }
        for ((seat, mode), passes) in yield_counts {
            events.auto_yields.push((seat, mode, passes));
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

fn generate_salt(conn_id: u64, seed: u64) -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut h = RandomState::new().build_hasher();
    h.write_u64(conn_id);
    h.write_u64(seed);
    h.write_u128(nanos);
    h.finish()
}

fn hash_password(salt: u64, password: &str) -> u64 {
    let mut buf = Vec::with_capacity(8 + password.len());
    buf.extend_from_slice(&salt.to_le_bytes());
    buf.extend_from_slice(password.as_bytes());
    fnv1a_64(&buf)
}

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
