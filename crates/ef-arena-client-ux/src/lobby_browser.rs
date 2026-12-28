//! Dedicated server lobby browser ViewModel: room filtering, password prompt modal,
//! create-room form validation, and refresh/join/spectate flows.

use ef_core::spoiler_norm::{is_control_or_invisible_char, strip_control_and_invisible};
use serde::{Deserialize, Serialize};

use crate::error::ArenaClientUxError;

/// Supported game formats shown in the dedicated server lobby browser filter and create form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LobbyRoomFormat {
    /// Four-player 100-card singleton Commander.
    #[default]
    Commander,
    /// Two- or four-player Brawl variant.
    Brawl,
    /// Oathbreaker 60-card planeswalker variant.
    Oathbreaker,
    /// Tiny Leaders MV <= 3 singleton variant.
    TinyLeaders,
    /// Pauper Commander variant.
    PauperCommander,
    /// Planar Commander custom format.
    PlanarCommander,
    /// 60-card Standard constructed.
    Standard,
    /// 60-card Modern constructed.
    Modern,
    /// Open Rule-0 sandbox room.
    Sandbox,
}

impl LobbyRoomFormat {
    /// Complete ordered list of selectable lobby formats.
    pub const ALL: [Self; 9] = [
        Self::Commander,
        Self::Brawl,
        Self::Oathbreaker,
        Self::TinyLeaders,
        Self::PauperCommander,
        Self::PlanarCommander,
        Self::Standard,
        Self::Modern,
        Self::Sandbox,
    ];

    /// Short display label rendered in format chips and table columns.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Commander => "Commander",
            Self::Brawl => "Brawl",
            Self::Oathbreaker => "Oathbreaker",
            Self::TinyLeaders => "Tiny Leaders",
            Self::PauperCommander => "Pauper Commander",
            Self::PlanarCommander => "Planar Commander",
            Self::Standard => "Standard",
            Self::Modern => "Modern",
            Self::Sandbox => "Sandbox",
        }
    }

    /// Default seat capacity for this format.
    #[must_use]
    pub const fn default_max_seats(self) -> u8 {
        match self {
            Self::Standard | Self::Modern | Self::TinyLeaders => 2,
            Self::Commander
            | Self::Brawl
            | Self::Oathbreaker
            | Self::PauperCommander
            | Self::PlanarCommander
            | Self::Sandbox => 4,
        }
    }
}

/// Lifecycle state of a room on the dedicated server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RoomLifecycleStatus {
    /// Waiting in lobby for players to join and ready up.
    #[default]
    Waiting,
    /// Match currently in progress.
    InProgress,
    /// Match concluded and awaiting cleanup or rematch.
    Finished,
}

/// Room privacy mode packed as an enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RoomPrivacy {
    /// Open to any player with an available seat.
    #[default]
    Public,
    /// Protected by a room password prompt before joining.
    PasswordProtected,
}

/// Spectator policy for a lobby room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SpectatorPolicy {
    /// Spectators may watch with strict hidden-hand redaction.
    #[default]
    Allowed,
    /// Spectators are disallowed for this room.
    Disabled,
}

/// Summary row displayed inside the Dedicated Server Lobby Browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomSummaryView {
    /// Stable server-assigned room identifier.
    pub room_id: String,
    /// Player-facing room title.
    pub name: String,
    /// Current lobby admin display name.
    pub host_name: String,
    /// Room format.
    pub format: LobbyRoomFormat,
    /// Rule-0 preset label (e.g. `"Exhibition"`, `"Core"`, `"Upgraded"`, `"cEDH"`).
    pub rule_zero_preset: String,
    /// Number of currently occupied player seats (human + bot).
    pub seated_count: u8,
    /// Maximum number of player seats allowed.
    pub max_seats: u8,
    /// Current active spectator count.
    pub spectator_count: u16,
    /// Whether spectators may join this room.
    pub spectator_policy: SpectatorPolicy,
    /// Whether joining requires a password.
    pub privacy: RoomPrivacy,
    /// Per-player chess clock budget in seconds (`0` = untimed).
    pub chess_clock_secs: u32,
    /// Room lifecycle status.
    pub status: RoomLifecycleStatus,
    /// Measured or estimated round-trip latency in milliseconds.
    pub latency_ms: u16,
}

impl RoomSummaryView {
    /// Returns true when at least one seat is open and the room is still waiting.
    #[must_use]
    pub const fn has_open_seat(&self) -> bool {
        matches!(self.status, RoomLifecycleStatus::Waiting) && self.seated_count < self.max_seats
    }

    /// Returns true when the room permits spectators to join.
    #[must_use]
    pub const fn is_spectatable(&self) -> bool {
        matches!(self.spectator_policy, SpectatorPolicy::Allowed)
            && !matches!(self.status, RoomLifecycleStatus::Finished)
    }

    /// Returns true when joining requires entering a room password.
    #[must_use]
    pub const fn requires_password(&self) -> bool {
        matches!(self.privacy, RoomPrivacy::PasswordProtected)
    }

    /// Returns formatted seat count label such as `"3/4"`.
    #[must_use]
    pub fn seat_label(&self) -> String {
        format!("{}/{}", self.seated_count, self.max_seats)
    }
}

/// Filter controls applied to the lobby browser room list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LobbyFilter {
    /// Case-insensitive search query matching room name, host name, room ID, or Rule-0 preset.
    pub search_query: String,
    /// Optional exact format filter (`None` shows all formats).
    pub format: Option<LobbyRoomFormat>,
    /// Show only rooms with an open seat in `Waiting` status.
    pub open_seats_only: bool,
    /// Show only rooms that allow spectators.
    pub spectatable_only: bool,
    /// Hide password-protected rooms when enabled.
    pub public_only: bool,
}

impl LobbyFilter {
    /// Evaluates whether `room` passes every active filter predicate.
    #[must_use]
    pub fn matches(&self, room: &RoomSummaryView) -> bool {
        if let Some(fmt) = self.format
            && room.format != fmt
        {
            return false;
        }
        if self.open_seats_only && !room.has_open_seat() {
            return false;
        }
        if self.spectatable_only && !room.is_spectatable() {
            return false;
        }
        if self.public_only && room.requires_password() {
            return false;
        }
        let query = strip_control_and_invisible(&self.search_query)
            .trim()
            .to_ascii_lowercase();
        if query.is_empty() {
            return true;
        }
        room.name.to_ascii_lowercase().contains(&query)
            || room.host_name.to_ascii_lowercase().contains(&query)
            || room.room_id.to_ascii_lowercase().contains(&query)
            || room.rule_zero_preset.to_ascii_lowercase().contains(&query)
            || room
                .format
                .display_name()
                .to_ascii_lowercase()
                .contains(&query)
    }
}

/// Modal state displayed when joining a password-protected room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasswordPromptModal {
    /// Target room identifier.
    pub room_id: String,
    /// Target room display name.
    pub room_name: String,
    /// Password input buffer.
    pub entered_password: String,
    /// Validation or server rejection error shown inside the modal.
    pub error_message: Option<String>,
    /// Number of failed attempts recorded for this modal session.
    pub attempt_count: u8,
}

/// Controlled form fields for creating a new room on the dedicated server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateRoomForm {
    /// Room title (trimmed, 3..=48 characters).
    pub name: String,
    /// Format ruleset.
    pub format: LobbyRoomFormat,
    /// Rule-0 preset label (e.g. `"Core"`, `"Upgraded"`, `"Exhibition"`).
    pub rule_zero_preset: String,
    /// Per-seat chess clock budget in seconds (`0` = untimed, or `60..=3600`).
    pub chess_clock_secs: u32,
    /// Maximum number of player seats (`2..=6`).
    pub max_seats: u8,
    /// Spectator policy toggle.
    pub spectator_policy: SpectatorPolicy,
    /// Optional password; empty string creates a public room.
    pub password: String,
}

impl Default for CreateRoomForm {
    fn default() -> Self {
        Self {
            name: "Casual Commander Pod".to_string(),
            format: LobbyRoomFormat::Commander,
            rule_zero_preset: "Core".to_string(),
            chess_clock_secs: 1_500,
            max_seats: 4,
            spectator_policy: SpectatorPolicy::Allowed,
            password: String::new(),
        }
    }
}

/// Normalized validated payload emitted when creating a room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateRoomRequest {
    /// Validated room title.
    pub name: String,
    /// Selected format.
    pub format: LobbyRoomFormat,
    /// Rule-0 preset label.
    pub rule_zero_preset: String,
    /// Chess clock seconds (`0` = untimed).
    pub chess_clock_secs: u32,
    /// Maximum player seats (`2..=6`).
    pub max_seats: u8,
    /// Whether spectators may watch.
    pub allow_spectators: bool,
    /// Optional password (`None` for public rooms).
    pub password: Option<String>,
}

impl CreateRoomForm {
    /// Validates form fields and produces a normalized [`CreateRoomRequest`].
    pub fn build_request(&self) -> Result<CreateRoomRequest, ArenaClientUxError> {
        let cleaned_name = strip_control_and_invisible(&self.name);
        let name = cleaned_name.trim();
        let name_chars = name.chars().count();
        if !(3..=48).contains(&name_chars) {
            return Err(ArenaClientUxError::InvalidRoomConfig {
                reason: "Room name must be between 3 and 48 characters.".to_string(),
            });
        }
        let cleaned_preset = strip_control_and_invisible(&self.rule_zero_preset);
        let preset = cleaned_preset.trim();
        if preset.is_empty() {
            return Err(ArenaClientUxError::InvalidRoomConfig {
                reason: "Rule-0 preset cannot be empty.".to_string(),
            });
        }
        if !(2..=6).contains(&self.max_seats) {
            return Err(ArenaClientUxError::InvalidRoomConfig {
                reason: "Max seats must be between 2 and 6.".to_string(),
            });
        }
        if self.chess_clock_secs != 0 && !(60..=3_600).contains(&self.chess_clock_secs) {
            return Err(ArenaClientUxError::InvalidRoomConfig {
                reason: "Chess clock must be 0 (untimed) or between 60 and 3600 seconds."
                    .to_string(),
            });
        }
        if self.password.chars().any(is_control_or_invisible_char) {
            return Err(ArenaClientUxError::InvalidRoomConfig {
                reason: "Room password must not contain control or invisible characters."
                    .to_string(),
            });
        }
        let trimmed_password = self.password.trim();
        let password = if trimmed_password.is_empty() {
            None
        } else {
            let pw_chars = trimmed_password.chars().count();
            if pw_chars < 4 {
                return Err(ArenaClientUxError::InvalidRoomConfig {
                    reason: "Room password must be at least 4 characters when set.".to_string(),
                });
            }
            if pw_chars > 128 {
                return Err(ArenaClientUxError::InvalidRoomConfig {
                    reason: "Room password must not exceed 128 characters.".to_string(),
                });
            }
            Some(trimmed_password.to_string())
        };

        Ok(CreateRoomRequest {
            name: name.to_string(),
            format: self.format,
            rule_zero_preset: preset.to_string(),
            chess_clock_secs: self.chess_clock_secs,
            max_seats: self.max_seats,
            allow_spectators: matches!(self.spectator_policy, SpectatorPolicy::Allowed),
            password,
        })
    }
}

/// Complete state for the Dedicated Server Lobby Browser screen/panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LobbyBrowserState {
    /// Latest room summaries fetched from the dedicated server.
    pub rooms: Vec<RoomSummaryView>,
    /// Active search and toggle filters.
    pub filter: LobbyFilter,
    /// Currently highlighted room ID in the list.
    pub selected_room_id: Option<String>,
    /// Open password prompt modal, if joining a protected room.
    pub password_prompt: Option<PasswordPromptModal>,
    /// Controlled form backing the Create Room dialog.
    pub create_form: CreateRoomForm,
    /// Whether the Create Room modal is currently visible.
    pub create_modal_open: bool,
    /// Whether a server refresh request is currently in flight.
    pub refreshing: bool,
    /// Last user-facing lobby error banner.
    pub last_error: Option<String>,
    /// Tick of the most recent completed refresh.
    pub last_refresh_tick: u64,
}

impl LobbyBrowserState {
    /// Creates a new empty lobby browser view state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns rooms passing all active filters, sorted deterministically by status, open seats,
    /// latency, and room ID.
    #[must_use]
    pub fn filtered_rooms(&self) -> Vec<&RoomSummaryView> {
        let mut matches: Vec<&RoomSummaryView> = self
            .rooms
            .iter()
            .filter(|r| self.filter.matches(r))
            .collect();
        matches.sort_by(|a, b| {
            let status_rank = |s: RoomLifecycleStatus| match s {
                RoomLifecycleStatus::Waiting => 0_u8,
                RoomLifecycleStatus::InProgress => 1_u8,
                RoomLifecycleStatus::Finished => 2_u8,
            };
            status_rank(a.status)
                .cmp(&status_rank(b.status))
                .then_with(|| a.latency_ms.cmp(&b.latency_ms))
                .then_with(|| a.room_id.cmp(&b.room_id))
        });
        matches
    }

    /// Replaces the room list with a fresh server snapshot.
    pub fn apply_refresh(&mut self, rooms: Vec<RoomSummaryView>, tick: u64) {
        self.rooms = rooms;
        self.refreshing = false;
        self.last_refresh_tick = tick;
        self.last_error = None;
        if let Some(selected) = &self.selected_room_id
            && !self.rooms.iter().any(|r| r.room_id == *selected)
        {
            self.selected_room_id = None;
        }
    }

    /// Marks the browser as waiting for a server room-list response.
    pub fn begin_refresh(&mut self) {
        self.refreshing = true;
        self.last_error = None;
    }

    /// Looks up a room summary by ID.
    #[must_use]
    pub fn find_room(&self, room_id: &str) -> Option<&RoomSummaryView> {
        self.rooms.iter().find(|r| r.room_id == room_id)
    }

    /// Selects a room row if it exists.
    pub fn select_room(&mut self, room_id: &str) -> bool {
        if self.find_room(room_id).is_some() {
            self.selected_room_id = Some(room_id.to_string());
            true
        } else {
            false
        }
    }

    /// Initiates joining a room; opens the password prompt if the room is protected.
    ///
    /// Returns `Ok(Some(room_id))` when ready to emit a direct public join, `Ok(None)` when the
    /// password modal was opened instead, or `Err` when the room is missing or full.
    pub fn request_join(&mut self, room_id: &str) -> Result<Option<String>, ArenaClientUxError> {
        let room = self
            .find_room(room_id)
            .ok_or_else(|| ArenaClientUxError::InvalidInteraction {
                reason: format!("Room '{room_id}' was not found."),
            })?
            .clone();
        if !room.has_open_seat() {
            let reason = format!("Room '{}' has no open seats.", room.name);
            self.last_error = Some(reason.clone());
            return Err(ArenaClientUxError::InvalidInteraction { reason });
        }
        self.selected_room_id = Some(room.room_id.clone());
        self.last_error = None;
        if room.requires_password() {
            self.password_prompt = Some(PasswordPromptModal {
                room_id: room.room_id,
                room_name: room.name,
                entered_password: String::new(),
                error_message: None,
                attempt_count: 0,
            });
            Ok(None)
        } else {
            Ok(Some(room.room_id))
        }
    }

    /// Submits the currently entered password from the password prompt modal.
    ///
    /// Returns `(room_id, password)` on non-empty submission; otherwise records an error inside
    /// the modal and increments `attempt_count`.
    pub fn submit_password(&mut self) -> Result<(String, String), ArenaClientUxError> {
        let Some(modal) = self.password_prompt.as_mut() else {
            return Err(ArenaClientUxError::InvalidInteraction {
                reason: "No password prompt is open.".to_string(),
            });
        };
        let password = modal.entered_password.trim().to_string();
        if password.is_empty() {
            modal.attempt_count = modal.attempt_count.saturating_add(1);
            modal.error_message = Some("Please enter the room password.".to_string());
            return Err(ArenaClientUxError::InvalidInteraction {
                reason: "Room password cannot be empty.".to_string(),
            });
        }
        let room_id = modal.room_id.clone();
        self.password_prompt = None;
        Ok((room_id, password))
    }

    /// Records a server-side wrong-password rejection and re-opens the prompt with feedback.
    pub fn reject_password(&mut self, room_id: &str, message: String) {
        let room_name = self
            .find_room(room_id)
            .map_or_else(|| room_id.to_string(), |r| r.name.clone());
        let attempts = self
            .password_prompt
            .as_ref()
            .filter(|m| m.room_id == room_id)
            .map_or(1, |m| m.attempt_count.saturating_add(1));
        self.password_prompt = Some(PasswordPromptModal {
            room_id: room_id.to_string(),
            room_name,
            entered_password: String::new(),
            error_message: Some(message),
            attempt_count: attempts,
        });
    }

    /// Validates a spectate request against room existence and spectator policy.
    pub fn request_spectate(&mut self, room_id: &str) -> Result<String, ArenaClientUxError> {
        let room =
            self.find_room(room_id)
                .ok_or_else(|| ArenaClientUxError::InvalidInteraction {
                    reason: format!("Room '{room_id}' was not found."),
                })?;
        let target_id = room.room_id.clone();
        if !room.is_spectatable() {
            let reason = format!("Room '{}' does not allow spectators.", room.name);
            self.last_error = Some(reason.clone());
            return Err(ArenaClientUxError::InvalidInteraction { reason });
        }
        self.selected_room_id = Some(target_id.clone());
        self.last_error = None;
        Ok(target_id)
    }

    /// Validates the create-room form and closes the modal on success.
    pub fn submit_create_room(&mut self) -> Result<CreateRoomRequest, ArenaClientUxError> {
        match self.create_form.build_request() {
            Ok(req) => {
                self.create_modal_open = false;
                self.last_error = None;
                Ok(req)
            }
            Err(err) => {
                self.last_error = Some(err.to_string());
                Err(err)
            }
        }
    }

    /// Clears all lobby browser filters back to defaults.
    pub fn clear_filters(&mut self) {
        self.filter = LobbyFilter::default();
    }
}
