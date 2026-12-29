//! Dynamic Aeon Aha narrator and audio direction router.
//!
//! Translates live tabletop miracles (`< 8%` topdeck outs, `100K` token explosions,
//! commander tax `>= +6`, PvPvE betrayals) and mirrored persona directives into
//! pure-ASCII [`DirectedAudioCue`] records while enforcing the commercial narrator
//! UUID gate (`00613a3b-6460-4b4c-81df-13b06418310e`) and spoiler firewall.

use ef_core::spoiler_norm::{SPOILER_BOOK_5A_INDEX, contains_gated_spoiler};
use ef_stage3d_core::DistributionProfile;
use serde::{Deserialize, Serialize};

use crate::local_llm_persona::format_speaker_display_name;
use crate::types::{
    AHA_NARRATOR_SPEAKER_ID, BPS_SCALE, CuePriority, FALLBACK_VOICE_ID, VoiceCueDescriptor,
    VoiceEventKind, is_valid_omnivoice_tag,
};

/// Topdeck out threshold below which Aeon Aha fires a miracle cue (`< 8.00%`).
pub const MIRACLE_TOPDECK_OUTS_BPS: u16 = 800;

/// Token count threshold at which Aeon Aha fires a token-explosion cue.
pub const TOKEN_EXPLOSION_THRESHOLD: u32 = 100_000;

/// Commander tax threshold at which Aeon Aha comments on steep recast cost (`>= +6`).
pub const COMMANDER_TAX_SPIKE_THRESHOLD: u8 = 6;

/// Mirrors the persona directive payload from `ef-live-ai-director` without adding
/// a cross-crate dependency.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonaDirectiveMirror {
    /// Character speaker identifier (e.g., `aventurine`, `herta`, `stelle`).
    pub speaker_id: String,
    /// Pure-ASCII spoken character line.
    pub banter_line: String,
    /// Short pure-ASCII emotion label.
    pub emotion_tag: String,
    /// Bracketed OmniVoice cue (e.g., `[chuckle]`, `[sigh]`, `[sharp_inhale]`, `[calm]`).
    pub omnivoice_cue: String,
    /// Pure-ASCII Qwen-TTS prosody style directive.
    pub qwen_tts_style: String,
    /// Suggested HOYO-MiX stem intensity in basis points (`0..=10_000`).
    pub stem_intensity_hint: u16,
    /// `true` when produced by a deterministic fallback rather than a local LLM.
    #[serde(default)]
    pub used_fallback: bool,
}

/// High-priority trigger selected by [`route_dynamic_narration`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NarrationTriggerReason {
    /// PvPvE or multiplayer alliance betrayal.
    PvpveBetrayal,
    /// Token explosion of `>= 100_000` tokens.
    TokenExplosion100k,
    /// Topdeck miracle with strictly `< 8.00%` (`< 800` bps) outs.
    TopdeckMiracleUnder8Pct,
    /// Repeated commander cast with tax `>= +6`.
    CommanderTaxSpike,
    /// Validated character persona overlay routed directly (or commercial-wrapped).
    PersonaOverlay,
    /// Standard Aeon Aha frame-narrator cue.
    StandardNarrator,
}

impl NarrationTriggerReason {
    /// Canonical snake-case label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PvpveBetrayal => "pvpve_betrayal",
            Self::TokenExplosion100k => "token_explosion_100k",
            Self::TopdeckMiracleUnder8Pct => "topdeck_miracle_under_8pct",
            Self::CommanderTaxSpike => "commander_tax_spike",
            Self::PersonaOverlay => "persona_overlay",
            Self::StandardNarrator => "standard_narrator",
        }
    }
}

/// Live game-state snapshot supplied to [`route_dynamic_narration`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DynamicNarrationContext {
    /// Base tabletop event kind.
    pub base_event: VoiceEventKind,
    /// Optional draw odds in basis points (`0..=10_000`); `< 800` triggers miracle narration.
    pub topdeck_out_bps: Option<u16>,
    /// Current token count on the board; `>= 100_000` triggers explosion narration.
    pub token_count: u32,
    /// Current CR 903.8 commander tax; `>= 6` triggers tax-spike narration.
    pub commander_tax: u8,
    /// `true` when an alliance betrayal occurred this turn.
    pub pvpve_betrayal: bool,
    /// Active licensing distribution profile (`Commercial` fails closed on cloned voices).
    pub distribution_profile: DistributionProfile,
    /// Optional mirrored persona directive from the AI director.
    pub persona_directive: Option<PersonaDirectiveMirror>,
    /// Deterministic seed used for reproducible cue selection.
    pub seed: u64,
}

/// Directed pure-ASCII audio cue ready for OmniVoice / Qwen-TTS / HOYO-MiX routing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectedAudioCue {
    /// Stable deterministic cue identifier.
    pub cue_id: String,
    /// Event kind associated with this directed cue.
    pub event_kind: VoiceEventKind,
    /// Final resolved speaker (`aha_narrator` when narrator-owned or commercial-gated).
    pub speaker_id: String,
    /// Pure-ASCII spoken line (spoiler-firewall verified).
    pub line: String,
    /// Bracketed OmniVoice performance tag (e.g., `[laugh]`, `[chuckle]`, `[sigh]`, `[calm]`).
    pub omnivoice_tag: String,
    /// Pure-ASCII Qwen-TTS prosody style descriptor.
    pub qwen_tts_style: String,
    /// HOYO-MiX stem intensity target in basis points (`0..=10_000`).
    pub stem_intensity_bps: u16,
    /// Preemption and ducking priority tier.
    pub priority: CuePriority,
    /// Resolved voice identifier (`FALLBACK_VOICE_ID` for Aeon Aha and Commercial builds).
    pub voice_id: String,
    /// Always [`FALLBACK_VOICE_ID`] (`00613a3b-6460-4b4c-81df-13b06418310e`).
    pub fallback_voice_id: String,
    /// `true` when backed by a non-commercial cloned character voice.
    pub non_commercial_only: bool,
    /// `true` when commercial gating or spoiler sanitization rerouted to Aeon Aha.
    pub fallback_applied: bool,
    /// Reason this narration route was chosen.
    pub trigger_reason: NarrationTriggerReason,
}

impl DirectedAudioCue {
    /// Converts this directed cue into a catalog-compatible [`VoiceCueDescriptor`],
    /// normalizing extended persona cues (`[chuckle]`, `[sharp_inhale]`, `[calm]`) into
    /// tags accepted by [`is_valid_omnivoice_tag`].
    #[must_use]
    pub fn to_voice_cue_descriptor(&self) -> VoiceCueDescriptor {
        let normalized_tag = normalize_for_director_catalog(&self.omnivoice_tag);
        let original_speaker = if self.fallback_applied {
            Some("persona_fallback".to_owned())
        } else {
            None
        };
        VoiceCueDescriptor {
            cue_id: self.cue_id.clone(),
            event_kind: self.event_kind,
            speaker_id: self.speaker_id.clone(),
            display_line: self.line.clone(),
            omnivoice_tags: vec![normalized_tag],
            priority: self.priority,
            cooldown_ms: 3_000,
            estimated_duration_ms: 2_800,
            commercial_safe: !self.non_commercial_only,
            fallback_voice_id: FALLBACK_VOICE_ID.to_owned(),
            fallback_applied: self.fallback_applied,
            original_speaker_id: original_speaker,
        }
    }
}

/// Routes a [`DynamicNarrationContext`] to an Aeon Aha narrator cue or gated character cue.
///
/// Priority order:
/// 1. PvPvE betrayal
/// 2. `100K` token explosion
/// 3. Topdeck miracle with strictly `< 8%` (`< 800` bps) outs
/// 4. Commander tax spike (`>= +6`)
/// 5. Pure-ASCII, spoiler-safe mirrored persona directive (commercial-gated)
/// 6. Standard Aeon Aha frame-narrator quip
#[must_use]
pub fn route_dynamic_narration(ctx: &DynamicNarrationContext) -> DirectedAudioCue {
    if ctx.pvpve_betrayal {
        return build_aha_cue(
            "aha_dyn_betrayal",
            VoiceEventKind::Betrayal,
            pick_variant(
                ctx.seed,
                &[
                    "Oh, delicious! A sworn truce shattered right before combat damage!",
                    "Magnificent treachery! Handshake in the left hand, removal spell in the right!",
                ],
            ),
            "[laugh]",
            "theatrical_wry_crescendo",
            8_800,
            CuePriority::Dramatic,
            NarrationTriggerReason::PvpveBetrayal,
        );
    }

    if ctx.token_count >= TOKEN_EXPLOSION_THRESHOLD {
        return build_aha_cue(
            "aha_dyn_token_100k",
            VoiceEventKind::StackOverflowChain,
            pick_variant(
                ctx.seed,
                &[
                    "One hundred thousand tokens just hit the felt! Call a cosmic accountant!",
                    "The board math surrendered! A hundred thousand tiny sparks demand a ledger!",
                ],
            ),
            "[gasp]",
            "breathless_cosmic_delight",
            9_600,
            CuePriority::Critical,
            NarrationTriggerReason::TokenExplosion100k,
        );
    }

    if ctx
        .topdeck_out_bps
        .is_some_and(|outs| outs < MIRACLE_TOPDECK_OUTS_BPS)
    {
        let outs = ctx.topdeck_out_bps.unwrap_or(0);
        let pct_whole = outs / 100;
        let line = if pct_whole == 0 {
            "Less than one percent! Probability itself just threw up its hands and laughed!"
                .to_owned()
        } else {
            format!(
                "Under eight percent odds ({pct_whole}%), and the top card walked right in on cue!"
            )
        };
        return build_aha_cue(
            "aha_dyn_topdeck_miracle",
            VoiceEventKind::TopdeckMiracle,
            &line,
            "[laugh]",
            "wry_triumphant_punch",
            9_200,
            CuePriority::Dramatic,
            NarrationTriggerReason::TopdeckMiracleUnder8Pct,
        );
    }

    if ctx.commander_tax >= COMMANDER_TAX_SPIKE_THRESHOLD {
        let line = format!(
            "Plus {} commander tax! That is not a recast, that is a luxury mortgage.",
            ctx.commander_tax
        );
        return build_aha_cue(
            "aha_dyn_cmd_tax_spike",
            VoiceEventKind::CommanderCast,
            &line,
            "[sigh]",
            "dry_sardonic_deadpan",
            7_400,
            CuePriority::Standard,
            NarrationTriggerReason::CommanderTaxSpike,
        );
    }

    if let Some(ref directive) = ctx.persona_directive {
        return route_persona_directive(ctx.base_event, ctx.distribution_profile, directive);
    }

    build_aha_cue(
        "aha_dyn_standard",
        ctx.base_event,
        "The turn wheel spins on. Someone at this table thinks they are safe.",
        "[heh]",
        "wry_observant_warm",
        5_600,
        ctx.base_event.default_priority(),
        NarrationTriggerReason::StandardNarrator,
    )
}

fn route_persona_directive(
    event_kind: VoiceEventKind,
    profile: DistributionProfile,
    directive: &PersonaDirectiveMirror,
) -> DirectedAudioCue {
    let valid_speaker = !directive.speaker_id.trim().is_empty()
        && is_printable_ascii(&directive.speaker_id)
        && !contains_spoiler_leak(&directive.speaker_id);
    let valid_line = !directive.banter_line.trim().is_empty()
        && is_printable_ascii(&directive.banter_line)
        && !contains_spoiler_leak(&directive.banter_line);
    let valid_style = !directive.qwen_tts_style.trim().is_empty()
        && is_printable_ascii(&directive.qwen_tts_style)
        && !contains_spoiler_leak(&directive.qwen_tts_style);
    let cue = directive.omnivoice_cue.as_str();
    let valid_cue = is_printable_ascii(cue)
        && !contains_spoiler_leak(cue)
        && cue
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .is_some_and(|inner| {
                !inner.is_empty()
                    && !inner.contains(['[', ']'])
                    && (!inner.starts_with("pause:") || is_valid_omnivoice_tag(cue))
            });

    if !valid_speaker || !valid_line || !valid_style || !valid_cue {
        let mut fallback = build_aha_cue(
            "aha_dyn_persona_sanitized",
            event_kind,
            "The narrator stepped in before a stray line broke character.",
            "[sigh]",
            "wry_clean_recovery",
            5_800,
            event_kind.default_priority(),
            NarrationTriggerReason::StandardNarrator,
        );
        fallback.fallback_applied = true;
        return fallback;
    }

    let intensity = directive.stem_intensity_hint.min(BPS_SCALE);
    match profile {
        DistributionProfile::NonCommercial => DirectedAudioCue {
            cue_id: format!("persona_{}_{}", directive.speaker_id, event_kind.as_str()),
            event_kind,
            speaker_id: directive.speaker_id.clone(),
            line: directive.banter_line.clone(),
            omnivoice_tag: directive.omnivoice_cue.clone(),
            qwen_tts_style: directive.qwen_tts_style.clone(),
            stem_intensity_bps: intensity,
            priority: event_kind.default_priority(),
            voice_id: format!("clone:{}", directive.speaker_id),
            fallback_voice_id: FALLBACK_VOICE_ID.to_owned(),
            non_commercial_only: true,
            fallback_applied: false,
            trigger_reason: NarrationTriggerReason::PersonaOverlay,
        },
        DistributionProfile::Commercial
            if directive.speaker_id.trim() == AHA_NARRATOR_SPEAKER_ID =>
        {
            DirectedAudioCue {
                cue_id: format!("persona_{AHA_NARRATOR_SPEAKER_ID}_{}", event_kind.as_str()),
                event_kind,
                speaker_id: AHA_NARRATOR_SPEAKER_ID.to_owned(),
                line: directive.banter_line.clone(),
                omnivoice_tag: directive.omnivoice_cue.clone(),
                qwen_tts_style: directive.qwen_tts_style.clone(),
                stem_intensity_bps: intensity,
                priority: event_kind.default_priority(),
                voice_id: FALLBACK_VOICE_ID.to_owned(),
                fallback_voice_id: FALLBACK_VOICE_ID.to_owned(),
                non_commercial_only: false,
                fallback_applied: false,
                trigger_reason: NarrationTriggerReason::PersonaOverlay,
            }
        }
        DistributionProfile::Commercial => DirectedAudioCue {
            cue_id: format!(
                "persona_{}_{}.commercial_fallback",
                directive.speaker_id,
                event_kind.as_str()
            ),
            event_kind,
            speaker_id: AHA_NARRATOR_SPEAKER_ID.to_owned(),
            line: format!(
                "As {} puts it: {}",
                format_speaker_display_name(&directive.speaker_id),
                directive.banter_line
            ),
            omnivoice_tag: "[heh]".to_owned(),
            qwen_tts_style: "wry_narrator_commercial".to_owned(),
            stem_intensity_bps: intensity,
            priority: event_kind.default_priority(),
            voice_id: FALLBACK_VOICE_ID.to_owned(),
            fallback_voice_id: FALLBACK_VOICE_ID.to_owned(),
            non_commercial_only: false,
            fallback_applied: true,
            trigger_reason: NarrationTriggerReason::PersonaOverlay,
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn build_aha_cue(
    cue_id: &str,
    event_kind: VoiceEventKind,
    line: &str,
    omnivoice_tag: &str,
    qwen_tts_style: &str,
    stem_intensity_bps: u16,
    priority: CuePriority,
    trigger_reason: NarrationTriggerReason,
) -> DirectedAudioCue {
    DirectedAudioCue {
        cue_id: cue_id.to_owned(),
        event_kind,
        speaker_id: AHA_NARRATOR_SPEAKER_ID.to_owned(),
        line: line.to_owned(),
        omnivoice_tag: omnivoice_tag.to_owned(),
        qwen_tts_style: qwen_tts_style.to_owned(),
        stem_intensity_bps: stem_intensity_bps.min(BPS_SCALE),
        priority,
        voice_id: FALLBACK_VOICE_ID.to_owned(),
        fallback_voice_id: FALLBACK_VOICE_ID.to_owned(),
        non_commercial_only: false,
        fallback_applied: false,
        trigger_reason,
    }
}

fn pick_variant<'a>(seed: u64, variants: &[&'a str]) -> &'a str {
    if variants.is_empty() {
        return "";
    }
    let idx = usize::try_from(seed % (variants.len() as u64)).unwrap_or(0);
    variants[idx]
}

fn normalize_for_director_catalog(tag: &str) -> String {
    match tag {
        "[chuckle]" => "[heh]".to_owned(),
        "[sharp_inhale]" => "[gasp]".to_owned(),
        "[calm]" => "[tone:calm]".to_owned(),
        other if is_valid_omnivoice_tag(other) => other.to_owned(),
        _ => "[tone:wry]".to_owned(),
    }
}

/// Checks whether a string contains only printable ASCII bytes (`0x20..=0x7E`).
#[must_use]
pub fn is_printable_ascii(text: &str) -> bool {
    text.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

/// Returns `true` when `text` contains the restricted v4.x frame-narrator spoiler token
/// in any casing, separator, zero-width, or confusable form.
#[must_use]
pub fn contains_spoiler_leak(text: &str) -> bool {
    contains_gated_spoiler(text, SPOILER_BOOK_5A_INDEX - 1)
}
