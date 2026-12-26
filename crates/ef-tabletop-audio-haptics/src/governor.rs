//! Priority-throttled polyphony and combo-coalescing voice governor.

use serde::{Deserialize, Serialize};

use crate::types::{
    BPS_SCALE, EventKind, ThrottleReason, VoiceOutcome, VoicePriority, VoiceState,
    transpose_millihz,
};

/// Request to schedule a single logical tabletop audio cue.
pub(crate) struct VoiceRequest<'a> {
    pub now_ms: u64,
    pub kind: EventKind,
    pub priority: VoicePriority,
    pub coalesce_window_ms: u32,
    pub max_crescendo_semitones: u8,
    pub duration_ms: u32,
    pub base_midi_note: u8,
    pub base_freq_millihz: u32,
    pub gain_bps: u16,
    pub cue_tag: &'a str,
}

/// Enforces a hard ceiling on simultaneous voices, coalesces combo bursts into rising
/// harmonic crescendos, and performs strict higher-over-lower priority preemption.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceCapGovernor {
    pub max_simultaneous_voices: usize,
    pub active_voices: Vec<VoiceState>,
    pub next_voice_id: u64,
    pub peak_active_voices: usize,
    pub total_played: u64,
    pub total_coalesced: u64,
    pub total_preempted: u64,
    pub total_throttled: u64,
}

impl VoiceCapGovernor {
    /// Creates a new governor with the specified hard voice cap.
    #[must_use]
    pub fn new(max_simultaneous_voices: usize) -> Self {
        Self {
            max_simultaneous_voices,
            active_voices: Vec::with_capacity(max_simultaneous_voices.min(64)),
            next_voice_id: 1,
            peak_active_voices: 0,
            total_played: 0,
            total_coalesced: 0,
            total_preempted: 0,
            total_throttled: 0,
        }
    }

    /// Expires all voices whose end timestamp is less than or equal to `now_ms`.
    pub fn expire_finished(&mut self, now_ms: u64) {
        self.active_voices.retain(|v| v.ends_ms > now_ms);
    }

    /// Schedules a voice request, coalescing combo bursts or strictly preempting a lower-priority
    /// voice if the polyphony cap is full.
    pub(crate) fn schedule(&mut self, req: VoiceRequest<'_>) -> VoiceOutcome {
        self.expire_finished(req.now_ms);

        // 1. Coalesce rapid repeated events of the same EventKind into a rising harmonic crescendo.
        if let Some(existing) = self.active_voices.iter_mut().find(|v| {
            v.kind == req.kind
                && req.now_ms.saturating_sub(v.last_trigger_ms) <= u64::from(req.coalesce_window_ms)
        }) {
            existing.coalesce_count = existing.coalesce_count.saturating_add(1);
            existing.last_trigger_ms = req.now_ms;
            existing.ends_ms = existing
                .ends_ms
                .max(req.now_ms.saturating_add(u64::from(req.duration_ms)));
            if req.priority > existing.priority {
                existing.priority = req.priority;
            }
            let next_semi = u8::try_from(
                existing
                    .coalesce_count
                    .saturating_sub(1)
                    .min(u32::from(req.max_crescendo_semitones)),
            )
            .unwrap_or(req.max_crescendo_semitones);
            existing.crescendo_semitones = next_semi;
            existing.pitch_freq_millihz = transpose_millihz(existing.base_freq_millihz, next_semi);
            let gain_boost = u16::try_from(existing.coalesce_count.saturating_mul(60).min(2_000))
                .unwrap_or(2_000);
            existing.gain_bps = existing
                .gain_bps
                .max(req.gain_bps)
                .saturating_add(gain_boost.min(80))
                .min(BPS_SCALE);

            self.total_coalesced = self.total_coalesced.saturating_add(1);
            return VoiceOutcome::Coalesced {
                voice_id: existing.voice_id,
                coalesce_count: existing.coalesce_count,
                crescendo_semitones: existing.crescendo_semitones,
            };
        }

        // 2. Allocate directly if under the hard cap.
        let mut preempted_voice_id = None;
        if self.active_voices.len() >= self.max_simultaneous_voices {
            // Find the lowest-priority active voice; break ties by oldest started_ms, then voice_id.
            let victim_idx = self
                .active_voices
                .iter()
                .enumerate()
                .min_by_key(|(_, v)| (v.priority, v.started_ms, v.voice_id))
                .map(|(idx, _)| idx);

            match victim_idx {
                Some(idx) if req.priority > self.active_voices[idx].priority => {
                    let removed = self.active_voices.swap_remove(idx);
                    preempted_voice_id = Some(removed.voice_id);
                    self.total_preempted = self.total_preempted.saturating_add(1);
                }
                _ => {
                    self.total_throttled = self.total_throttled.saturating_add(1);
                    return VoiceOutcome::Throttled {
                        reason: ThrottleReason::VoiceCapReached,
                    };
                }
            }
        }

        let voice_id = self.next_voice_id;
        self.next_voice_id = self.next_voice_id.saturating_add(1);

        let voice = VoiceState {
            voice_id,
            kind: req.kind,
            bus: req.kind.bus(),
            priority: req.priority,
            started_ms: req.now_ms,
            last_trigger_ms: req.now_ms,
            ends_ms: req.now_ms.saturating_add(u64::from(req.duration_ms)),
            base_midi_note: req.base_midi_note,
            base_freq_millihz: req.base_freq_millihz,
            pitch_freq_millihz: req.base_freq_millihz,
            crescendo_semitones: 0,
            gain_bps: req.gain_bps.min(BPS_SCALE),
            coalesce_count: 1,
            cue_tag: req.cue_tag.to_owned(),
        };

        self.active_voices.push(voice);
        self.total_played = self.total_played.saturating_add(1);
        self.peak_active_voices = self.peak_active_voices.max(self.active_voices.len());

        VoiceOutcome::Played {
            voice_id,
            preempted_voice_id,
        }
    }
}
