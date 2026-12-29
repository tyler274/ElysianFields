#![forbid(unsafe_code)]
//! Bounded 4-player Commander table chat log with strict redaction projections.

use crate::error::TableChatError;
use crate::firewall::{SpoilerFirewall, validate_message_text};
use crate::rate_limit::SeatRateLimiter;
use crate::types::{
    COMMANDER_SEAT_COUNT, ChatChannel, ChatMessage, MAX_CHAT_JSON_BYTES, ProjectedChannel,
    ProjectedEntry, ProjectedFeed, QuickCallout, RedactedKind, SeatId, SeatModerationPrefs,
    TableChatConfig, WhisperPrivacyMode, fnv1a_hex,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Authoritative 4-player Commander chat log and redaction engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableChatLog {
    config: TableChatConfig,
    firewall: SpoilerFirewall,
    limiter: SeatRateLimiter,
    /// Bounded ring buffer of retained messages (`len() <= config.ring_capacity`).
    ring: VecDeque<ChatMessage>,
    /// Total messages evicted from the front of the ring buffer.
    evicted_count: u64,
    /// Next internal sequence number.
    next_message_id: u64,
    /// Highest observed integer tick.
    last_tick: u64,
    /// Viewer-side moderation preferences keyed by viewer seat.
    moderation: BTreeMap<SeatId, SeatModerationPrefs>,
    /// Host-level squelched seats barred from posting new messages.
    squelched_senders: BTreeSet<SeatId>,
}

impl TableChatLog {
    /// Creates a new chat log with validated configuration and default spoiler firewall.
    pub fn new(config: TableChatConfig) -> Result<Self, TableChatError> {
        Self::with_firewall(config, SpoilerFirewall::default())
    }

    /// Creates a new chat log with a custom spoiler firewall.
    pub fn with_firewall(
        config: TableChatConfig,
        firewall: SpoilerFirewall,
    ) -> Result<Self, TableChatError> {
        config.validate()?;
        let limiter = SeatRateLimiter::new(config.rate_limit.clone())?;
        let mut moderation = BTreeMap::new();
        for idx in 0..COMMANDER_SEAT_COUNT {
            let seat = SeatId::new(idx)?;
            let _prev = moderation.insert(seat, SeatModerationPrefs::default());
        }
        Ok(Self {
            config,
            firewall,
            limiter,
            ring: VecDeque::new(),
            evicted_count: 0,
            next_message_id: 0,
            last_tick: 0,
            moderation,
            squelched_senders: BTreeSet::new(),
        })
    }

    /// Returns the active chat configuration.
    #[must_use]
    pub const fn config(&self) -> &TableChatConfig {
        &self.config
    }

    /// Returns the configured spoiler firewall.
    #[must_use]
    pub const fn firewall(&self) -> &SpoilerFirewall {
        &self.firewall
    }

    /// Switches the whisper privacy mode (`StrictHidden` vs `RedactedStub`).
    pub fn set_privacy_mode(&mut self, mode: WhisperPrivacyMode) {
        self.config.privacy_mode = mode;
    }

    /// Current number of messages held inside the bounded ring buffer.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ring.len()
    }

    /// Whether the ring buffer is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ring.is_empty()
    }

    /// Maximum ring buffer capacity.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.config.ring_capacity
    }

    /// Total number of messages evicted due to ring buffer bounding.
    #[must_use]
    pub const fn evicted_count(&self) -> u64 {
        self.evicted_count
    }

    /// Highest tick processed so far.
    #[must_use]
    pub const fn last_tick(&self) -> u64 {
        self.last_tick
    }

    /// Viewer-side mute: `viewer` will no longer see messages authored by `target`.
    pub fn mute_seat(&mut self, viewer: SeatId, target: SeatId) -> Result<(), TableChatError> {
        if viewer == target {
            return Err(TableChatError::CannotMuteSelf { seat: viewer });
        }
        let prefs = self.moderation.entry(viewer).or_default();
        let _inserted = prefs.muted_seats.insert(target);
        Ok(())
    }

    /// Removes a viewer-side mute.
    pub fn unmute_seat(&mut self, viewer: SeatId, target: SeatId) {
        if let Some(prefs) = self.moderation.get_mut(&viewer) {
            let _removed = prefs.muted_seats.remove(&target);
        }
    }

    /// Returns whether `viewer` currently mutes `target`.
    #[must_use]
    pub fn is_muted(&self, viewer: SeatId, target: SeatId) -> bool {
        self.moderation
            .get(&viewer)
            .is_some_and(|prefs| prefs.muted_seats.contains(&target))
    }

    /// Toggles whether `viewer` squelches `QuickCallout` entries.
    pub fn set_squelch_callouts(&mut self, viewer: SeatId, enabled: bool) {
        let prefs = self.moderation.entry(viewer).or_default();
        prefs.squelch_callouts = enabled;
    }

    /// Toggles whether `viewer` squelches incoming whispers authored by other seats.
    pub fn set_squelch_incoming_whispers(&mut self, viewer: SeatId, enabled: bool) {
        let prefs = self.moderation.entry(viewer).or_default();
        prefs.squelch_incoming_whispers = enabled;
    }

    /// Host-level squelch: bars `target` from posting new messages.
    pub fn squelch_sender(&mut self, target: SeatId) {
        let _inserted = self.squelched_senders.insert(target);
    }

    /// Clears host-level squelch for `target`.
    pub fn unsquelch_sender(&mut self, target: SeatId) {
        let _removed = self.squelched_senders.remove(&target);
    }

    /// Returns whether `target` is host-squelched.
    #[must_use]
    pub fn is_sender_squelched(&self, target: SeatId) -> bool {
        self.squelched_senders.contains(&target)
    }

    /// Convenience helper for sending a `PublicTable` message.
    pub fn send_public(
        &mut self,
        sender: SeatId,
        tick: u64,
        text: &str,
    ) -> Result<u64, TableChatError> {
        self.send_message(sender, ChatChannel::PublicTable, tick, text)
    }

    /// Convenience helper for sending a private `Whisper { from, to }`.
    pub fn send_whisper(
        &mut self,
        from: SeatId,
        to: SeatId,
        tick: u64,
        text: &str,
    ) -> Result<u64, TableChatError> {
        self.send_message(from, ChatChannel::Whisper { from, to }, tick, text)
    }

    /// Convenience helper for sending a private `Alliance { members }` message.
    pub fn send_alliance(
        &mut self,
        sender: SeatId,
        members: &[SeatId],
        tick: u64,
        text: &str,
    ) -> Result<u64, TableChatError> {
        let channel = ChatChannel::alliance(sender, members)?;
        self.send_message(sender, channel, tick, text)
    }

    /// Convenience helper for sending one of the 8 political `QuickCallout`s.
    pub fn send_callout(
        &mut self,
        sender: SeatId,
        callout: QuickCallout,
        target: Option<SeatId>,
        tick: u64,
    ) -> Result<u64, TableChatError> {
        self.send_message(
            sender,
            ChatChannel::QuickCallout { callout, target },
            tick,
            callout.default_text(),
        )
    }

    /// Validates, rate-limits, spoiler-filters, and appends a message into the bounded ring buffer.
    pub fn send_message(
        &mut self,
        sender: SeatId,
        channel: ChatChannel,
        tick: u64,
        raw_text: &str,
    ) -> Result<u64, TableChatError> {
        if tick < self.last_tick {
            return Err(TableChatError::NonMonotonicTick {
                current: tick,
                previous: self.last_tick,
            });
        }
        if self.squelched_senders.contains(&sender) {
            return Err(TableChatError::SenderSquelched { seat: sender });
        }

        let canonical_channel = validate_channel(sender, channel)?;
        let clean_text = validate_message_text(
            raw_text,
            self.config.max_message_bytes,
            self.config.max_message_chars,
            &self.firewall,
        )?;
        self.limiter.check_and_consume(sender, tick)?;

        if self.ring.len() == self.config.ring_capacity {
            let _evicted = self.ring.pop_front();
            self.evicted_count = self.evicted_count.saturating_add(1);
        }

        let message_id = self.next_message_id;
        self.next_message_id = self.next_message_id.saturating_add(1);
        self.last_tick = tick;

        self.ring.push_back(ChatMessage {
            message_id,
            tick,
            sender,
            channel: canonical_channel,
            text: clean_text,
        });
        Ok(message_id)
    }

    /// Projects the chat log strictly for `viewer`.
    ///
    /// Guarantees:
    /// - Any `Whisper` where `viewer` is neither `from` nor `to` is excluded
    ///   (or replaced by an opaque stub in `RedactedStub` mode with zero leaked text/target).
    /// - Any `Alliance` where `viewer` is not in `members` is excluded
    ///   (or replaced by an opaque stub in `RedactedStub` mode with zero leaked text/members).
    /// - Viewer-local mutes and squelches suppress only otherwise-authorized messages.
    /// - No global `message_id` or hidden counts are leaked.
    #[must_use]
    pub fn project_for_seat(&self, viewer: SeatId) -> ProjectedFeed {
        self.project_internal(Some(viewer))
    }

    /// Projects the chat log strictly for a spectator.
    ///
    /// Guarantees zero leaked whisper/alliance text, zero leaked targets, zero leaked senders,
    /// and (in `StrictHidden` mode) zero leaked whisper/alliance existence.
    #[must_use]
    pub fn project_for_spectator(&self) -> ProjectedFeed {
        self.project_internal(None)
    }

    /// Returns whole tokens currently available to `seat` at `now_tick` without mutating state.
    #[must_use]
    pub fn peek_rate_tokens(&self, seat: SeatId, now_tick: u64) -> u64 {
        self.limiter.peek_available(seat, now_tick)
    }

    /// Computes a deterministic FNV-1a 64-bit digest over the full authoritative log state.
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut h = ef_core::digest::Fnv1a64Hasher::new();
        h.write_u64(self.config.ring_capacity as u64);
        h.write_u64(self.config.max_message_bytes as u64);
        h.write_u64(self.config.max_message_chars as u64);
        h.write_str(match self.config.privacy_mode {
            WhisperPrivacyMode::StrictHidden => "strict_hidden",
            WhisperPrivacyMode::RedactedStub => "redacted_stub",
        });
        h.write_u64(self.config.rate_limit.capacity_tokens);
        h.write_u64(self.config.rate_limit.refill_tokens);
        h.write_u64(self.config.rate_limit.window_ticks);

        h.write_u64(self.firewall.rules().len() as u64);
        for rule in self.firewall.rules() {
            h.write_str(&rule.rule_id);
            h.write_str(&rule.needle);
        }

        h.write_u64(self.evicted_count);
        h.write_u64(self.next_message_id);
        h.write_u64(self.last_tick);

        h.write_u64(self.ring.len() as u64);
        for msg in &self.ring {
            h.write_u64(msg.message_id);
            h.write_u64(msg.tick);
            h.write_u8(msg.sender.index());
            h.write_str(msg.channel.tag());
            match &msg.channel {
                ChatChannel::PublicTable => {}
                ChatChannel::Whisper { from, to } => {
                    h.write_u8(from.index());
                    h.write_u8(to.index());
                }
                ChatChannel::Alliance { members } => {
                    h.write_u64(members.len() as u64);
                    for member in members {
                        h.write_u8(member.index());
                    }
                }
                ChatChannel::QuickCallout { callout, target } => {
                    h.write_str(callout.as_str());
                    match target {
                        Some(seat) => {
                            h.write_u8(1);
                            h.write_u8(seat.index());
                        }
                        None => h.write_u8(0),
                    }
                }
            }
            h.write_str(&msg.text);
        }

        h.write_u64(self.moderation.len() as u64);
        for (seat, prefs) in &self.moderation {
            h.write_u8(seat.index());
            h.write_u64(prefs.muted_seats.len() as u64);
            for muted in &prefs.muted_seats {
                h.write_u8(muted.index());
            }
            h.write_bool(prefs.squelch_callouts);
            h.write_bool(prefs.squelch_incoming_whispers);
        }

        h.write_u64(self.squelched_senders.len() as u64);
        for seat in &self.squelched_senders {
            h.write_u8(seat.index());
        }

        h.write_u64(self.limiter.buckets().len() as u64);
        for (seat, bucket) in self.limiter.buckets() {
            h.write_u8(seat.index());
            h.write_u64(bucket.tokens_scaled);
            h.write_u64(bucket.last_tick);
        }

        h.finish()
    }

    /// Lowercase 16-char hexadecimal string representation of `digest()`.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        fnv1a_hex(self.digest())
    }

    /// Serializes the full chat log to JSON.
    pub fn to_json(&self) -> Result<String, TableChatError> {
        serde_json::to_string(self).map_err(|e| TableChatError::Json(e.to_string()))
    }

    /// Deserializes and validates a chat log from JSON.
    pub fn from_json(json: &str) -> Result<Self, TableChatError> {
        if json.len() > MAX_CHAT_JSON_BYTES {
            return Err(TableChatError::Json(format!(
                "chat log json length {} exceeds limit {MAX_CHAT_JSON_BYTES}",
                json.len()
            )));
        }
        let log: Self =
            serde_json::from_str(json).map_err(|e| TableChatError::Json(e.to_string()))?;
        log.config.validate()?;
        if log.ring.len() > log.config.ring_capacity {
            return Err(TableChatError::Json(format!(
                "ring buffer length {} exceeds capacity {}",
                log.ring.len(),
                log.config.ring_capacity
            )));
        }
        Ok(log)
    }

    fn project_internal(&self, viewer: Option<SeatId>) -> ProjectedFeed {
        let prefs = viewer.and_then(|seat| self.moderation.get(&seat));
        let mut entries = Vec::new();
        let mut suppressed_by_mute_count: u64 = 0;

        for msg in &self.ring {
            if !msg.channel.is_authorized(viewer) {
                if self.config.privacy_mode == WhisperPrivacyMode::RedactedStub {
                    let display_index = entries.len() as u64;
                    entries.push(ProjectedEntry::Redacted {
                        display_index,
                        tick: msg.tick,
                        redacted_kind: RedactedKind::PrivateMessage,
                    });
                }
                continue;
            }

            if let (Some(viewer_seat), Some(p)) = (viewer, prefs)
                && should_suppress_for_viewer(viewer_seat, p, msg)
            {
                suppressed_by_mute_count = suppressed_by_mute_count.saturating_add(1);
                continue;
            }

            let display_index = entries.len() as u64;
            entries.push(ProjectedEntry::Visible {
                display_index,
                tick: msg.tick,
                sender: msg.sender,
                channel: ProjectedChannel::from(&msg.channel),
                text: msg.text.clone(),
            });
        }

        let digest = ProjectedFeed::compute_digest(
            viewer,
            self.config.privacy_mode,
            &entries,
            suppressed_by_mute_count,
        );
        ProjectedFeed {
            viewer,
            privacy_mode: self.config.privacy_mode,
            entries,
            suppressed_by_mute_count,
            digest,
        }
    }
}

/// Validates channel invariants relative to `sender`.
fn validate_channel(sender: SeatId, channel: ChatChannel) -> Result<ChatChannel, TableChatError> {
    match channel {
        ChatChannel::PublicTable => Ok(ChatChannel::PublicTable),
        ChatChannel::Whisper { from, to } => {
            if from != sender {
                return Err(TableChatError::WhisperSenderMismatch {
                    caller: sender,
                    channel_from: from,
                });
            }
            if from == to {
                return Err(TableChatError::SelfWhisper { seat: from });
            }
            Ok(ChatChannel::Whisper { from, to })
        }
        ChatChannel::Alliance { members } => ChatChannel::alliance(sender, &members),
        ChatChannel::QuickCallout { callout, target } => {
            Ok(ChatChannel::QuickCallout { callout, target })
        }
    }
}

/// Checks whether an *already authorized* message should be hidden by viewer mute/squelch settings.
fn should_suppress_for_viewer(
    viewer: SeatId,
    prefs: &SeatModerationPrefs,
    msg: &ChatMessage,
) -> bool {
    if msg.sender == viewer {
        return false;
    }
    if prefs.muted_seats.contains(&msg.sender) {
        return true;
    }
    match &msg.channel {
        ChatChannel::QuickCallout { .. } => prefs.squelch_callouts,
        ChatChannel::Whisper { .. } => prefs.squelch_incoming_whispers,
        ChatChannel::PublicTable | ChatChannel::Alliance { .. } => false,
    }
}

/// Audits a `ProjectedFeed` to confirm zero unauthorized whispers or alliance messages appear.
pub fn verify_no_leak(feed: &ProjectedFeed) -> Result<(), TableChatError> {
    for entry in &feed.entries {
        if let ProjectedEntry::Visible { channel, .. } = entry {
            match channel {
                ProjectedChannel::PublicTable | ProjectedChannel::QuickCallout { .. } => {}
                ProjectedChannel::Whisper { from, to } => {
                    let allowed = matches!(feed.viewer, Some(v) if v == *from || v == *to);
                    if !allowed {
                        return Err(TableChatError::RedactionViolation {
                            reason: format!(
                                "whisper from {from} to {to} leaked to viewer {:?}",
                                feed.viewer
                            ),
                        });
                    }
                }
                ProjectedChannel::Alliance { members } => {
                    let allowed = matches!(feed.viewer, Some(v) if members.contains(&v));
                    if !allowed {
                        return Err(TableChatError::RedactionViolation {
                            reason: format!(
                                "alliance {members:?} leaked to viewer {:?}",
                                feed.viewer
                            ),
                        });
                    }
                }
            }
        }
    }
    Ok(())
}
