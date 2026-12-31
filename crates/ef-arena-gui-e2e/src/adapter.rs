//! `PodCommandHandler` adapter wrapping an authoritative [`CommanderLiveSession`].

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig, SessionPhase,
};
use ef_commander_tcp_net::{LobbySeat, LobbySnapshot, PodCommandHandler};
use ef_mtg_rules::{CommanderStatus, ObjectId, PlayerId, ZoneKind};

/// Ground-truth hidden and public zone snapshot used strictly for E2E redaction auditing.
#[derive(Debug, Clone, Default)]
pub struct GroundTruthZones {
    /// Mapping from player seat to the exact set of `ObjectId`s currently in their hidden hand.
    pub hand_ids: BTreeMap<PlayerId, BTreeSet<ObjectId>>,
    /// Mapping from player seat to the exact card names currently in their hidden hand.
    pub hand_names: BTreeMap<PlayerId, BTreeSet<String>>,
    /// Mapping from player seat to the ordered `ObjectId`s currently in their hidden library.
    pub library_order: BTreeMap<PlayerId, Vec<ObjectId>>,
    /// `ObjectId`s visible in public zones (battlefield, graveyard, exile, command zone, stack).
    pub public_object_ids: BTreeSet<ObjectId>,
    /// Card names visible in public zones (battlefield, graveyard, exile, command zone, stack).
    pub public_card_names: BTreeSet<String>,
    /// Mapping from player seat to their commander object ID(s).
    pub commander_ids: BTreeMap<PlayerId, Vec<ObjectId>>,
}

/// Optional read-only audit handle mirroring the authoritative session inside the server thread.
#[derive(Debug, Clone, Default)]
pub struct SessionAuditHandle {
    inner: Arc<Mutex<Option<GroundTruthZones>>>,
}

impl SessionAuditHandle {
    /// Creates an empty audit handle populated when the match starts and after every mutation.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the most recently captured ground-truth zone snapshot, if the match has started.
    #[must_use]
    pub fn snapshot(&self) -> Option<GroundTruthZones> {
        self.inner.lock().ok().and_then(|guard| guard.clone())
    }

    fn update(&self, session: &CommanderLiveSession) {
        if let Ok(mut guard) = self.inner.lock() {
            *guard = Some(capture_ground_truth(session));
        }
    }
}

/// Optional one-shot hook executed immediately after `CommanderLiveSession::new` inside the server.
pub type SetupHook = Box<dyn FnOnce(&mut CommanderLiveSession) + Send + 'static>;

/// Converts a wire seat index (`0..=3`) to a [`PlayerId`] (`1..=4`).
#[must_use]
pub const fn wire_seat_to_player(seat: u8) -> PlayerId {
    PlayerId(seat as u32 + 1)
}

/// Converts a [`PlayerId`] (`1..=4`) back to a wire seat index (`0..=3`).
#[must_use]
pub const fn player_to_wire_seat(player: PlayerId) -> u8 {
    let raw = player.0.saturating_sub(1);
    if raw > u8::MAX as u32 {
        u8::MAX
    } else {
        raw as u8
    }
}

/// Parses a deck identifier string from either `ef-commander-live-session` (`snake_case`)
/// or `ef-arena-gui-state` (`kebab-case`) conventions.
#[must_use]
pub fn parse_deck_id(raw: &str) -> DeckId {
    match raw.trim().to_ascii_lowercase().as_str() {
        "astral_express" | "astral-express" => DeckId::AstralExpress,
        "belobog_citadel" | "belobog-bastion" | "belobog-citadel" => DeckId::BelobogCitadel,
        "xianzhou_luofu" | "xianzhou-vanguard" | "xianzhou-luofu" => DeckId::XianzhouLuofu,
        "penacony_reverie" | "penacony-velvet" | "penacony-reverie" => DeckId::PenaconyReverie,
        _ => DeckId::AstralExpress,
    }
}

/// Returns the canonical `snake_case` wire deck ID string for a [`DeckId`].
#[must_use]
pub const fn deck_wire_id(deck: DeckId) -> &'static str {
    match deck {
        DeckId::AstralExpress => "astral_express",
        DeckId::BelobogCitadel => "belobog_citadel",
        DeckId::XianzhouLuofu => "xianzhou_luofu",
        DeckId::PenaconyReverie => "penacony_reverie",
    }
}

/// Bridges [`CommanderLiveSession`] into `ef-commander-tcp-net`'s [`PodCommandHandler`].
pub struct SessionPodAdapter {
    pod_id: String,
    seed: u64,
    max_seats: u8,
    fill_bots_to: Option<u8>,
    seats: Vec<LobbySeat>,
    session: Option<CommanderLiveSession>,
    setup_hook: Option<SetupHook>,
    audit: Option<SessionAuditHandle>,
}

impl SessionPodAdapter {
    /// Creates a new adapter with deterministic `seed` and pod metadata.
    #[must_use]
    pub fn new(pod_id: impl Into<String>, seed: u64, max_seats: u8) -> Self {
        Self {
            pod_id: pod_id.into(),
            seed,
            max_seats: max_seats.clamp(1, 4),
            fill_bots_to: None,
            seats: Vec::new(),
            session: None,
            setup_hook: None,
            audit: None,
        }
    }

    /// Configures automatic AI bot seat fill up to `target_seats` when the match starts.
    #[must_use]
    pub fn with_bot_fill(mut self, target_seats: u8) -> Self {
        self.fill_bots_to = Some(target_seats.clamp(2, self.max_seats));
        self
    }

    /// Attaches a one-shot setup hook run right after session creation (for deterministic scenarios).
    #[must_use]
    pub fn with_setup_hook(mut self, hook: SetupHook) -> Self {
        self.setup_hook = Some(hook);
        self
    }

    /// Attaches an audit handle updated after start, every accepted command, and every bot step.
    #[must_use]
    pub fn with_audit_handle(mut self, audit: SessionAuditHandle) -> Self {
        self.audit = Some(audit);
        self
    }

    fn sync_audit(&self) {
        if let (Some(audit), Some(session)) = (&self.audit, &self.session) {
            audit.update(session);
        }
    }

    fn fill_remaining_bot_seats(&mut self) {
        let Some(target) = self.fill_bots_to else {
            return;
        };
        let target_usize = usize::from(target.min(self.max_seats));
        let default_bot_decks = [
            DeckId::AstralExpress,
            DeckId::BelobogCitadel,
            DeckId::XianzhouLuofu,
            DeckId::PenaconyReverie,
        ];
        for seat in 0..target_usize as u8 {
            if self.seats.iter().any(|s| s.seat == seat) {
                continue;
            }
            let deck = default_bot_decks[usize::from(seat) % default_bot_decks.len()];
            self.seats.push(LobbySeat {
                seat,
                name: format!("AI Seat {}", seat + 1),
                deck_id: deck_wire_id(deck).to_owned(),
                connected: true,
                ready: true,
                is_bot: true,
            });
        }
        self.seats.sort_by_key(|s| s.seat);
    }

    fn build_session(&self) -> Result<CommanderLiveSession, String> {
        let seat_configs: Vec<SeatConfig> = self
            .seats
            .iter()
            .map(|s| SeatConfig {
                seat: wire_seat_to_player(s.seat),
                display_name: s.name.clone(),
                role: if s.is_bot {
                    SeatRole::Bot
                } else {
                    SeatRole::Human
                },
                deck: parse_deck_id(&s.deck_id),
            })
            .collect();

        let config = SessionConfig::new(self.seed, seat_configs);
        CommanderLiveSession::new(config).map_err(|err| format!("session init failed: {err}"))
    }
}

impl PodCommandHandler for SessionPodAdapter {
    fn on_join(&mut self, seat: u8, name: String, deck_id: String) -> Result<(), String> {
        if self.session.is_some() {
            return Err("match has already started".to_owned());
        }
        if seat >= self.max_seats {
            return Err(format!(
                "seat {seat} exceeds pod capacity {}",
                self.max_seats
            ));
        }
        if self.seats.iter().any(|s| s.seat == seat) {
            return Err(format!("seat {seat} is already occupied"));
        }
        let parsed = parse_deck_id(&deck_id);
        self.seats.push(LobbySeat {
            seat,
            name,
            deck_id: deck_wire_id(parsed).to_owned(),
            connected: true,
            ready: false,
            is_bot: false,
        });
        self.seats.sort_by_key(|s| s.seat);
        Ok(())
    }

    fn on_start_match(&mut self, requester_seat: u8) -> Result<(), String> {
        if self.session.is_some() {
            return Err("match has already started".to_owned());
        }
        let host_seat = self.seats.first().map(|s| s.seat);
        if host_seat != Some(requester_seat) {
            return Err(format!(
                "only host seat {} may start the match",
                host_seat.unwrap_or(0)
            ));
        }
        self.fill_remaining_bot_seats();
        if self.seats.len() < 2 {
            return Err("need at least 2 seats (humans or bots) to start a match".to_owned());
        }

        let mut session = self.build_session()?;
        if let Some(hook) = self.setup_hook.take() {
            hook(&mut session);
        }
        self.session = Some(session);
        self.sync_audit();
        Ok(())
    }

    fn on_request_rematch(&mut self, requester_seat: u8) -> Result<(), String> {
        let Some(existing) = self.session.as_ref() else {
            return Err("match has not started yet".to_owned());
        };
        if !matches!(existing.session_phase(), SessionPhase::GameOver { .. }) {
            return Err("cannot request rematch before the current match has finished".to_owned());
        }
        let host_seat = self.seats.first().map(|s| s.seat);
        if host_seat != Some(requester_seat) {
            return Err(format!(
                "only host seat {} may request a rematch",
                host_seat.unwrap_or(0)
            ));
        }
        self.seed = self.seed.wrapping_add(1);
        let session = self.build_session()?;
        self.session = Some(session);
        self.sync_audit();
        Ok(())
    }

    fn on_command(&mut self, seat: u8, payload_json: &str) -> Result<(), String> {
        let Some(session) = self.session.as_mut() else {
            return Err("match has not started yet".to_owned());
        };
        let command: ClientCommand = serde_json::from_str(payload_json)
            .map_err(|err| format!("invalid client command json: {err}"))?;
        let player = wire_seat_to_player(seat);
        session
            .submit_command(player, command)
            .map_err(|err| err.message())?;
        self.sync_audit();
        Ok(())
    }

    fn snapshot_json_for_seat(&self, seat: u8) -> String {
        let Some(session) = self.session.as_ref() else {
            return serde_json::json!({
                "status": "lobby",
                "viewer_seat": seat,
            })
            .to_string();
        };
        let player = wire_seat_to_player(seat);
        match session.snapshot_for(player) {
            Ok(snap) => serde_json::to_string(&snap).unwrap_or_else(|err| {
                serde_json::json!({ "error": format!("snapshot serialize error: {err}") })
                    .to_string()
            }),
            Err(err) => serde_json::json!({ "error": err.message() }).to_string(),
        }
    }

    fn lobby_snapshot(&self) -> LobbySnapshot {
        LobbySnapshot {
            pod_id: self.pod_id.clone(),
            max_seats: self.max_seats,
            host_seat: self.seats.first().map(|s| s.seat),
            match_started: self.session.is_some(),
            seats: self.seats.clone(),
        }
    }

    fn step_bots(&mut self) -> bool {
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        let changed = matches!(session.step_bot_if_priority(), Ok(Some(_)));
        if changed {
            self.sync_audit();
        }
        changed
    }

    fn is_match_started(&self) -> bool {
        self.session.is_some()
    }
}

fn capture_ground_truth(session: &CommanderLiveSession) -> GroundTruthZones {
    let mut truth = GroundTruthZones::default();
    let state = &session.engine().state;

    for zone in state.game.zones.values() {
        match zone.kind() {
            ZoneKind::Hand => {
                if let Some(owner) = zone.owner() {
                    let ids_entry = truth.hand_ids.entry(owner).or_default();
                    let names_entry = truth.hand_names.entry(owner).or_default();
                    for &oid in zone.objects() {
                        ids_entry.insert(oid);
                        if let Some(meta) = state.objects.get(&oid) {
                            names_entry.insert(meta.name.clone());
                        }
                    }
                }
            }
            ZoneKind::Library => {
                if let Some(owner) = zone.owner() {
                    truth.library_order.insert(owner, zone.objects().to_vec());
                }
            }
            ZoneKind::Battlefield | ZoneKind::Graveyard | ZoneKind::Exile | ZoneKind::Command => {
                for &oid in zone.objects() {
                    truth.public_object_ids.insert(oid);
                    if let Some(meta) = state.objects.get(&oid) {
                        truth.public_card_names.insert(meta.name.clone());
                    }
                }
            }
            ZoneKind::Stack => {
                for &oid in zone.objects() {
                    truth.public_object_ids.insert(oid);
                }
            }
        }
    }

    for &oid in state.game.permanents.keys() {
        truth.public_object_ids.insert(oid);
        if let Some(meta) = state.objects.get(&oid) {
            truth.public_card_names.insert(meta.name.clone());
        }
    }

    for item in state.game.stack.iter_top_down() {
        if let Some(payload) = state.stack_payloads.get(&item.id) {
            truth.public_card_names.insert(payload.name.clone());
        }
    }

    for (&oid, meta) in &state.objects {
        if meta.commander_status == CommanderStatus::Commander {
            truth.commander_ids.entry(meta.owner).or_default().push(oid);
        }
    }
    for ids in truth.commander_ids.values_mut() {
        ids.sort();
    }

    truth
}
