//! Unified deterministic client screen state machine covering all playable modes.

use std::fmt;

use ef_match_controller::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum byte length retained for sanitized ASCII diagnostic strings.
pub const MAX_DIAG_BYTES: usize = 256;

/// Sanitizes diagnostic text to bounded printable ASCII, mapping non-ASCII or control
/// characters to `'?'` so diagnostics remain deterministic and log-safe.
#[must_use]
pub(crate) fn sanitize_ascii_bounded(raw: &str, max_bytes: usize) -> String {
    raw.chars()
        .take(max_bytes)
        .map(|ch| {
            if ch.is_ascii() && !ch.is_ascii_control() {
                ch
            } else {
                '?'
            }
        })
        .collect()
}

/// Top-level screens managed by the headless live client state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientScreen {
    /// Entry title screen and mode selector.
    Title,
    /// Deck construction, catalog filtering, legality validation, and analytics.
    Deckbuilder,
    /// Guided story campaign duel hub across the five playable worlds.
    StoryCampaign,
    /// Branching roguelike run map, drafts, curios, and equations.
    RoguelikeRun,
    /// Co-op raid and betrayal PvPvE session screen.
    PvPvERaid,
    /// Multi-seat Commander room, Rule 0 negotiation, timers, and emotes.
    CommanderLobby,
    /// Active interactive match table driven by `ef-match-controller`.
    MatchTable,
    /// Deterministic 3D stage theater playback screen.
    Stage3dTheater,
    /// Delayed spectator and caster broadcast overlay.
    SpectatorBroadcast,
    /// Ranked ladder, ascension progress, cosmetics, wildcards, and save envelope.
    MetaProgress,
}

impl ClientScreen {
    /// All ten screens in canonical client navigation order.
    pub const ALL: [Self; 10] = [
        Self::Title,
        Self::Deckbuilder,
        Self::StoryCampaign,
        Self::RoguelikeRun,
        Self::PvPvERaid,
        Self::CommanderLobby,
        Self::MatchTable,
        Self::Stage3dTheater,
        Self::SpectatorBroadcast,
        Self::MetaProgress,
    ];

    /// Stable snake-case identifier used for logging and deterministic digests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Deckbuilder => "deckbuilder",
            Self::StoryCampaign => "story_campaign",
            Self::RoguelikeRun => "roguelike_run",
            Self::PvPvERaid => "pvpve_raid",
            Self::CommanderLobby => "commander_lobby",
            Self::MatchTable => "match_table",
            Self::Stage3dTheater => "stage3d_theater",
            Self::SpectatorBroadcast => "spectator_broadcast",
            Self::MetaProgress => "meta_progress",
        }
    }

    /// Returns `true` for active gameplay screens that step match simulation state.
    #[must_use]
    pub const fn is_gameplay_screen(self) -> bool {
        matches!(
            self,
            Self::StoryCampaign
                | Self::RoguelikeRun
                | Self::PvPvERaid
                | Self::MatchTable
                | Self::Stage3dTheater
        )
    }

    /// Returns `true` when navigating directly to this screen requires an active
    /// match-capable session.
    #[must_use]
    pub const fn requires_active_session(self) -> bool {
        matches!(self, Self::MatchTable | Self::Stage3dTheater)
    }
}

impl fmt::Display for ClientScreen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Active mode session tracked alongside the current [`ClientScreen`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ActiveSessionKind {
    /// No active mode session (default on [`ClientScreen::Title`]).
    #[default]
    None,
    /// Deckbuilder workspace session.
    Deckbuilder,
    /// Story campaign encounter session.
    StoryCampaign,
    /// Roguelike run session.
    RoguelikeRun,
    /// PvPvE betrayal raid session.
    PvPvERaid,
    /// Commander lobby session.
    CommanderLobby,
    /// Interactive match table session.
    MatchTable,
    /// 3D stage theater playback session.
    Stage3dTheater,
    /// Spectator broadcast overlay session.
    SpectatorBroadcast,
    /// Meta progression profile session.
    MetaProgress,
}

impl ActiveSessionKind {
    /// Stable snake-case label for deterministic digests and reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Deckbuilder => "deckbuilder",
            Self::StoryCampaign => "story_campaign",
            Self::RoguelikeRun => "roguelike_run",
            Self::PvPvERaid => "pvpve_raid",
            Self::CommanderLobby => "commander_lobby",
            Self::MatchTable => "match_table",
            Self::Stage3dTheater => "stage3d_theater",
            Self::SpectatorBroadcast => "spectator_broadcast",
            Self::MetaProgress => "meta_progress",
        }
    }

    /// Returns `true` when any mode session is active.
    #[must_use]
    pub const fn is_active(self) -> bool {
        !matches!(self, Self::None)
    }

    /// Returns `true` when the active session can host [`ClientScreen::MatchTable`]
    /// or [`ClientScreen::Stage3dTheater`].
    #[must_use]
    pub const fn is_match_capable(self) -> bool {
        matches!(
            self,
            Self::StoryCampaign
                | Self::RoguelikeRun
                | Self::PvPvERaid
                | Self::CommanderLobby
                | Self::MatchTable
                | Self::Stage3dTheater
        )
    }

    /// Returns the canonical home screen associated with this session kind.
    #[must_use]
    pub const fn default_screen(self) -> ClientScreen {
        match self {
            Self::None => ClientScreen::Title,
            Self::Deckbuilder => ClientScreen::Deckbuilder,
            Self::StoryCampaign => ClientScreen::StoryCampaign,
            Self::RoguelikeRun => ClientScreen::RoguelikeRun,
            Self::PvPvERaid => ClientScreen::PvPvERaid,
            Self::CommanderLobby => ClientScreen::CommanderLobby,
            Self::MatchTable => ClientScreen::MatchTable,
            Self::Stage3dTheater => ClientScreen::Stage3dTheater,
            Self::SpectatorBroadcast => ClientScreen::SpectatorBroadcast,
            Self::MetaProgress => ClientScreen::MetaProgress,
        }
    }
}

impl fmt::Display for ActiveSessionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Typed events accepted by [`ClientSessionState::apply`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum ClientEvent {
    /// Navigates to `screen`, preserving the prior screen in the back-stack.
    NavigateTo {
        /// Destination screen.
        screen: ClientScreen,
    },
    /// Starts a new mode session and moves immediately to `target_screen`.
    StartSession {
        /// Session kind being started.
        kind: ActiveSessionKind,
        /// Initial screen shown for the session.
        target_screen: ClientScreen,
    },
    /// Returns to the canonical screen for the currently active session and clears pause.
    ResumeSession,
    /// Pauses simulation stepping without tearing down the active session.
    Pause,
    /// Resumes simulation stepping from a paused state.
    ResumeFromPause,
    /// Marks the client session disconnected with an operator/transport reason.
    Disconnect {
        /// Human-readable disconnect cause.
        reason: String,
    },
    /// Restores connectivity for a disconnected client session.
    Reconnect,
    /// Advances the deterministic frame counter by one frame and `delta_ticks`.
    StepFrame {
        /// Positive simulation ticks elapsed in this frame.
        delta_ticks: u32,
    },
    /// Pops back to the previous screen in the navigation history stack.
    PopBack,
    /// Tears down the active session, clears history and flags, and returns to `Title`.
    ExitToTitle,
}

/// Typed errors rejecting illegal client state transitions without mutating state.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ClientError {
    /// Attempted to enter a match or theater screen without an active match-capable session.
    #[error("screen `{screen}` requires an active match-capable session")]
    SessionRequired {
        /// Requested destination screen.
        screen: ClientScreen,
    },

    /// Attempted to start an invalid session/screen pairing.
    #[error("cannot start session `{kind}` on screen `{target_screen}`")]
    InvalidSessionStart {
        /// Requested session kind.
        kind: ActiveSessionKind,
        /// Requested initial screen.
        target_screen: ClientScreen,
    },

    /// Attempted to resume a session when none is active.
    #[error("no active session to resume")]
    NoActiveSession,

    /// Attempted to pause while already paused.
    #[error("client session is already paused")]
    AlreadyPaused,

    /// Attempted to resume from pause when not paused.
    #[error("client session is not paused")]
    NotPaused,

    /// Attempted to step a frame while paused.
    #[error("cannot step frame while paused at frame {frame_index}")]
    StepWhilePaused {
        /// Current monotonic frame index.
        frame_index: u64,
    },

    /// Attempted to step a frame while disconnected.
    #[error("cannot step frame while disconnected at frame {frame_index}")]
    StepWhileDisconnected {
        /// Current monotonic frame index.
        frame_index: u64,
    },

    /// Attempted to disconnect while already disconnected.
    #[error("client session is already disconnected")]
    AlreadyDisconnected,

    /// Attempted to reconnect when not disconnected.
    #[error("client session is not disconnected")]
    NotDisconnected,

    /// Attempted to navigate or start a session while disconnected.
    #[error("cannot navigate to `{screen}` while disconnected")]
    InvalidScreenWhileDisconnected {
        /// Requested destination screen.
        screen: ClientScreen,
    },

    /// Attempted to pop the navigation stack when no prior screen exists.
    #[error("cannot pop back from title screen with empty history")]
    CannotPopFromTitle,

    /// Attempted to step a frame with zero elapsed ticks.
    #[error("frame step delta_ticks must be greater than zero")]
    ZeroFrameDelta,

    /// JSON serialization or deserialization failure.
    #[error("client loop serialization error: {0}")]
    Serialization(String),
}

/// Deterministic state container for the unified client screen state machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientSessionState {
    current_screen: ClientScreen,
    history: Vec<ClientScreen>,
    active_session: ActiveSessionKind,
    paused: bool,
    disconnected: bool,
    disconnect_reason: Option<String>,
    frame_index: u64,
    total_ticks: u64,
    transition_count: u64,
    seed: u64,
    digest: u64,
}

impl ClientSessionState {
    /// Creates a new client session state rooted on [`ClientScreen::Title`].
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut state = Self {
            current_screen: ClientScreen::Title,
            history: Vec::new(),
            active_session: ActiveSessionKind::None,
            paused: false,
            disconnected: false,
            disconnect_reason: None,
            frame_index: 0,
            total_ticks: 0,
            transition_count: 0,
            seed,
            digest: 0,
        };
        state.recompute_digest();
        state
    }

    /// Returns the currently displayed screen.
    #[must_use]
    pub const fn current_screen(&self) -> ClientScreen {
        self.current_screen
    }

    /// Returns the ordered previous-screen navigation stack (oldest first).
    #[must_use]
    pub fn history(&self) -> &[ClientScreen] {
        &self.history
    }

    /// Returns the active mode session kind.
    #[must_use]
    pub const fn active_session(&self) -> ActiveSessionKind {
        self.active_session
    }

    /// Returns whether simulation stepping is currently paused.
    #[must_use]
    pub const fn is_paused(&self) -> bool {
        self.paused
    }

    /// Returns whether the client session is currently disconnected.
    #[must_use]
    pub const fn is_disconnected(&self) -> bool {
        self.disconnected
    }

    /// Returns the disconnect reason if currently disconnected.
    #[must_use]
    pub fn disconnect_reason(&self) -> Option<&str> {
        self.disconnect_reason.as_deref()
    }

    /// Returns the monotonic frame index counter.
    #[must_use]
    pub const fn frame_index(&self) -> u64 {
        self.frame_index
    }

    /// Returns cumulative simulation ticks stepped across all frames.
    #[must_use]
    pub const fn total_ticks(&self) -> u64 {
        self.total_ticks
    }

    /// Returns the number of accepted state transitions.
    #[must_use]
    pub const fn transition_count(&self) -> u64 {
        self.transition_count
    }

    /// Returns the deterministic root seed bound to this session.
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Returns the current deterministic FNV-1a digest of this state.
    #[must_use]
    pub const fn digest(&self) -> u64 {
        self.digest
    }

    /// Applies a single [`ClientEvent`], rejecting illegal transitions without mutating state.
    pub fn apply(&mut self, event: ClientEvent) -> Result<(), ClientError> {
        match event {
            ClientEvent::NavigateTo { screen } => {
                if self.disconnected {
                    return Err(ClientError::InvalidScreenWhileDisconnected { screen });
                }
                if screen.requires_active_session() && !self.active_session.is_match_capable() {
                    return Err(ClientError::SessionRequired { screen });
                }
                if screen != self.current_screen {
                    self.history.push(self.current_screen);
                    self.current_screen = screen;
                    self.transition_count = self.transition_count.saturating_add(1);
                }
            }
            ClientEvent::StartSession {
                kind,
                target_screen,
            } => {
                if self.disconnected {
                    return Err(ClientError::InvalidScreenWhileDisconnected {
                        screen: target_screen,
                    });
                }
                if kind == ActiveSessionKind::None
                    || target_screen == ClientScreen::Title
                    || (target_screen.requires_active_session() && !kind.is_match_capable())
                {
                    return Err(ClientError::InvalidSessionStart {
                        kind,
                        target_screen,
                    });
                }
                if target_screen != self.current_screen {
                    self.history.push(self.current_screen);
                }
                self.active_session = kind;
                self.current_screen = target_screen;
                self.paused = false;
                self.transition_count = self.transition_count.saturating_add(1);
            }
            ClientEvent::ResumeSession => {
                if self.disconnected {
                    return Err(ClientError::InvalidScreenWhileDisconnected {
                        screen: self.current_screen,
                    });
                }
                if !self.active_session.is_active() {
                    return Err(ClientError::NoActiveSession);
                }
                let target = self.active_session.default_screen();
                if target != self.current_screen {
                    self.history.push(self.current_screen);
                    self.current_screen = target;
                }
                self.paused = false;
                self.transition_count = self.transition_count.saturating_add(1);
            }
            ClientEvent::Pause => {
                if self.paused {
                    return Err(ClientError::AlreadyPaused);
                }
                self.paused = true;
                self.transition_count = self.transition_count.saturating_add(1);
            }
            ClientEvent::ResumeFromPause => {
                if !self.paused {
                    return Err(ClientError::NotPaused);
                }
                self.paused = false;
                self.transition_count = self.transition_count.saturating_add(1);
            }
            ClientEvent::Disconnect { reason } => {
                if self.disconnected {
                    return Err(ClientError::AlreadyDisconnected);
                }
                self.disconnected = true;
                self.disconnect_reason = Some(sanitize_ascii_bounded(&reason, MAX_DIAG_BYTES));
                self.transition_count = self.transition_count.saturating_add(1);
            }
            ClientEvent::Reconnect => {
                if !self.disconnected {
                    return Err(ClientError::NotDisconnected);
                }
                self.disconnected = false;
                self.disconnect_reason = None;
                self.transition_count = self.transition_count.saturating_add(1);
            }
            ClientEvent::StepFrame { delta_ticks } => {
                if delta_ticks == 0 {
                    return Err(ClientError::ZeroFrameDelta);
                }
                if self.disconnected {
                    return Err(ClientError::StepWhileDisconnected {
                        frame_index: self.frame_index,
                    });
                }
                if self.paused {
                    return Err(ClientError::StepWhilePaused {
                        frame_index: self.frame_index,
                    });
                }
                self.frame_index = self.frame_index.saturating_add(1);
                self.total_ticks = self.total_ticks.saturating_add(u64::from(delta_ticks));
            }
            ClientEvent::PopBack => {
                if self.disconnected {
                    return Err(ClientError::InvalidScreenWhileDisconnected {
                        screen: self.current_screen,
                    });
                }
                let Some(&prev) = self.history.last() else {
                    return Err(ClientError::CannotPopFromTitle);
                };
                if prev.requires_active_session() && !self.active_session.is_match_capable() {
                    return Err(ClientError::SessionRequired { screen: prev });
                }
                let _ = self.history.pop();
                self.current_screen = prev;
                self.transition_count = self.transition_count.saturating_add(1);
            }
            ClientEvent::ExitToTitle => {
                self.history.clear();
                self.current_screen = ClientScreen::Title;
                self.active_session = ActiveSessionKind::None;
                self.paused = false;
                self.disconnected = false;
                self.disconnect_reason = None;
                self.transition_count = self.transition_count.saturating_add(1);
            }
        }

        self.recompute_digest();
        Ok(())
    }

    /// Recomputes and stores the deterministic 64-bit FNV-1a digest of this state.
    pub fn recompute_digest(&mut self) {
        let mut buf = Vec::with_capacity(128);
        buf.extend_from_slice(&self.seed.to_le_bytes());
        buf.extend_from_slice(self.current_screen.as_str().as_bytes());
        buf.push(0x1f);
        for screen in &self.history {
            buf.extend_from_slice(screen.as_str().as_bytes());
            buf.push(b',');
        }
        buf.push(0x1f);
        buf.extend_from_slice(self.active_session.as_str().as_bytes());
        buf.push(u8::from(self.paused));
        buf.push(u8::from(self.disconnected));
        if let Some(reason) = &self.disconnect_reason {
            buf.push(1);
            buf.extend_from_slice(reason.as_bytes());
        } else {
            buf.push(0);
        }
        buf.extend_from_slice(&self.frame_index.to_le_bytes());
        buf.extend_from_slice(&self.total_ticks.to_le_bytes());
        buf.extend_from_slice(&self.transition_count.to_le_bytes());
        self.digest = fnv1a_64(&buf);
    }
}
