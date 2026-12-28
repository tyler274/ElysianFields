//! Rate-limited HSR voice-line emote wheel with per-viewer mute controls.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default minimum cooldown between emotes sent by the same player (milliseconds).
pub const DEFAULT_EMOTE_COOLDOWN_MS: u64 = 3000;

/// Maximum character length allowed for custom emote payloads.
pub const MAX_CUSTOM_EMOTE_LEN: usize = 64;

/// Built-in HSR-themed quick-chat emotes plus bounded custom voice-line cues.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmoteId {
    /// Friendly opening greeting.
    HelloTrailblazer,
    /// Post-play or end-of-game sportsmanship.
    GoodGame,
    /// Signaling active calculation during priority.
    Thinking,
    /// Acknowledging an impressive play.
    NicePlay,
    /// Warning the table about a threatening board state.
    WatchOut,
    /// Lighthearted reaction to a misplay or fizzled spell.
    Oops,
    /// Dramatic boss-phase transition cue.
    PhaseTwoCue,
    /// Bounded custom emote or voice-line tag.
    Custom(String),
}

impl EmoteId {
    /// Returns the short voice-line cue label associated with this emote.
    #[must_use]
    pub fn voice_line_cue(&self) -> &str {
        match self {
            Self::HelloTrailblazer => "Rules are made to be broken - hello, Trailblazer!",
            Self::GoodGame => "That was a trailblazing match. Good game!",
            Self::Thinking => "Divining the optimal line...",
            Self::NicePlay => "Impressive calculation. Nice play!",
            Self::WatchOut => "Anomaly detected on the stack - watch out!",
            Self::Oops => "Aha... slight miscalculation.",
            Self::PhaseTwoCue => "Phase two commences. Brace yourselves.",
            Self::Custom(text) => text.as_str(),
        }
    }
}

/// Directed delivery produced when an emote passes validation, cooldown, and mute checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmoteDelivery {
    /// Player who triggered the emote.
    pub sender: PlayerId,
    /// Unmuted recipient receiving the emote.
    pub recipient: PlayerId,
    /// Emote identifier delivered.
    pub emote: EmoteId,
    /// Authoritative timestamp (milliseconds) when the emote fired.
    pub timestamp_ms: u64,
}

/// Typed error returned when an emote cannot be dispatched.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EmoteError {
    /// Sender is not registered in this emote wheel.
    #[error("unknown emote sender: {0}")]
    UnknownSender(PlayerId),
    /// Sender is still inside the cooldown window.
    #[error("emote cooldown active for {sender}; retry after {retry_after_ms}ms")]
    CooldownActive {
        /// Rate-limited sender seat.
        sender: PlayerId,
        /// Milliseconds remaining until the next emote is permitted.
        retry_after_ms: u64,
    },
    /// Custom emote text was empty or whitespace-only.
    #[error("custom emote text must not be empty")]
    EmptyCustomEmote,
    /// Custom emote text exceeded [`MAX_CUSTOM_EMOTE_LEN`].
    #[error("custom emote text length {len} exceeds max {max}")]
    CustomEmoteTooLong {
        /// Observed length in Unicode scalar values.
        len: usize,
        /// Configured upper bound.
        max: usize,
    },
}

/// Per-room emote rate limiter and per-viewer mute table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmoteWheel {
    /// Minimum interval between emotes per sender, in milliseconds.
    pub cooldown_ms: u64,
    /// Registered participants eligible to send and receive emotes.
    participants: BTreeSet<PlayerId>,
    /// Last accepted emote timestamp per sender, in milliseconds.
    last_sent_ms: BTreeMap<PlayerId, u64>,
    /// Per-viewer set of individually muted senders.
    muted_by: BTreeMap<PlayerId, BTreeSet<PlayerId>>,
    /// Viewers who have muted every sender.
    muted_all: BTreeSet<PlayerId>,
}

fn has_control_or_invisible(text: &str) -> bool {
    text.chars().any(|ch| {
        ch.is_control()
            || matches!(
                ch,
                '\u{00AD}'
                    | '\u{061C}'
                    | '\u{180E}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2060}'..='\u{2069}'
                    | '\u{FEFF}'
            )
    })
}

impl EmoteWheel {
    /// Creates a new emote wheel with an explicit cooldown in milliseconds.
    #[must_use]
    pub fn new(participants: impl IntoIterator<Item = PlayerId>, cooldown_ms: u64) -> Self {
        Self {
            cooldown_ms,
            participants: participants.into_iter().collect(),
            last_sent_ms: BTreeMap::new(),
            muted_by: BTreeMap::new(),
            muted_all: BTreeSet::new(),
        }
    }

    /// Creates a new emote wheel using [`DEFAULT_EMOTE_COOLDOWN_MS`].
    #[must_use]
    pub fn default_for(participants: impl IntoIterator<Item = PlayerId>) -> Self {
        Self::new(participants, DEFAULT_EMOTE_COOLDOWN_MS)
    }

    /// Registers a player seat as an emote participant.
    pub fn add_participant(&mut self, player_id: PlayerId) {
        let _ = self.participants.insert(player_id);
    }

    /// Removes a player seat and clears its mute state.
    pub fn remove_participant(&mut self, player_id: PlayerId) {
        let _ = self.participants.remove(&player_id);
        let _ = self.last_sent_ms.remove(&player_id);
        let _ = self.muted_by.remove(&player_id);
        let _ = self.muted_all.remove(&player_id);
        for muted in self.muted_by.values_mut() {
            let _ = muted.remove(&player_id);
        }
    }

    /// Mutes `sender` exclusively for `viewer`.
    pub fn mute_sender(&mut self, viewer: PlayerId, sender: PlayerId) {
        let _ = self.muted_by.entry(viewer).or_default().insert(sender);
    }

    /// Removes `sender` from `viewer`'s mute set.
    pub fn unmute_sender(&mut self, viewer: PlayerId, sender: PlayerId) {
        if let Some(muted) = self.muted_by.get_mut(&viewer) {
            let _ = muted.remove(&sender);
        }
    }

    /// Toggles global mute-all state for `viewer`.
    pub fn set_mute_all(&mut self, viewer: PlayerId, muted: bool) {
        if muted {
            let _ = self.muted_all.insert(viewer);
        } else {
            let _ = self.muted_all.remove(&viewer);
        }
    }

    /// Returns `true` if `viewer` has muted `sender` (directly or via mute-all).
    #[must_use]
    pub fn is_muted(&self, viewer: PlayerId, sender: PlayerId) -> bool {
        self.muted_all.contains(&viewer)
            || self
                .muted_by
                .get(&viewer)
                .is_some_and(|set| set.contains(&sender))
    }

    /// Returns the remaining cooldown in milliseconds for `sender` at `now_ms`.
    #[must_use]
    pub fn cooldown_remaining_ms(&self, sender: PlayerId, now_ms: u64) -> u64 {
        let Some(&last) = self.last_sent_ms.get(&sender) else {
            return 0;
        };
        let elapsed = now_ms.saturating_sub(last);
        self.cooldown_ms.saturating_sub(elapsed)
    }

    /// Validates, rate-limits, and fans out an emote to every unmuted recipient.
    pub fn send_emote(
        &mut self,
        sender: PlayerId,
        emote: EmoteId,
        now_ms: u64,
    ) -> Result<Vec<EmoteDelivery>, EmoteError> {
        if !self.participants.contains(&sender) {
            return Err(EmoteError::UnknownSender(sender));
        }
        if let EmoteId::Custom(ref text) = emote {
            let trimmed_len = text.trim().chars().count();
            if trimmed_len == 0 || has_control_or_invisible(text) {
                return Err(EmoteError::EmptyCustomEmote);
            }
            if trimmed_len > MAX_CUSTOM_EMOTE_LEN {
                return Err(EmoteError::CustomEmoteTooLong {
                    len: trimmed_len,
                    max: MAX_CUSTOM_EMOTE_LEN,
                });
            }
        }

        let retry_after_ms = self.cooldown_remaining_ms(sender, now_ms);
        if retry_after_ms > 0 {
            return Err(EmoteError::CooldownActive {
                sender,
                retry_after_ms,
            });
        }

        let _ = self.last_sent_ms.insert(sender, now_ms);

        let deliveries = self
            .participants
            .iter()
            .copied()
            .filter(|&recipient| recipient != sender && !self.is_muted(recipient, sender))
            .map(|recipient| EmoteDelivery {
                sender,
                recipient,
                emote: emote.clone(),
                timestamp_ms: now_ms,
            })
            .collect();

        Ok(deliveries)
    }
}
