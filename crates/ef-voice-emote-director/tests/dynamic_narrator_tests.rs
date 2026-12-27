//! Integration tests for the dynamic Aeon Aha narrator and audio direction router.

use ef_voice_emote_director::{
    AHA_NARRATOR_SPEAKER_ID, COMMANDER_TAX_SPIKE_THRESHOLD, CuePriority, DistributionProfile,
    DynamicNarrationContext, FALLBACK_VOICE_ID, MIRACLE_TOPDECK_OUTS_BPS, NarrationTriggerReason,
    PersonaDirectiveMirror, TOKEN_EXPLOSION_THRESHOLD, VoiceEventKind, contains_spoiler_leak,
    is_printable_ascii, route_dynamic_narration, validate_cue_catalog,
};

fn base_ctx(profile: DistributionProfile) -> DynamicNarrationContext {
    DynamicNarrationContext {
        base_event: VoiceEventKind::CommanderCast,
        topdeck_out_bps: None,
        token_count: 2,
        commander_tax: 0,
        pvpve_betrayal: false,
        distribution_profile: profile,
        persona_directive: None,
        seed: 7,
    }
}

fn sample_persona(speaker_id: &str, cue: &str, line: &str) -> PersonaDirectiveMirror {
    PersonaDirectiveMirror {
        speaker_id: speaker_id.to_owned(),
        banter_line: line.to_owned(),
        emotion_tag: "smug".to_owned(),
        omnivoice_cue: cue.to_owned(),
        qwen_tts_style: "silky_playful_high_stakes".to_owned(),
        stem_intensity_hint: 7_200,
        used_fallback: false,
    }
}

#[test]
fn lucky_topdeck_under_8_percent_triggers_aeon_aha_miracle() {
    let mut miracle_ctx = base_ctx(DistributionProfile::Commercial);
    miracle_ctx.topdeck_out_bps = Some(MIRACLE_TOPDECK_OUTS_BPS - 1);
    let cue = route_dynamic_narration(&miracle_ctx);
    assert_eq!(
        cue.trigger_reason,
        NarrationTriggerReason::TopdeckMiracleUnder8Pct
    );
    assert_eq!(cue.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(cue.voice_id, FALLBACK_VOICE_ID);
    assert_eq!(cue.fallback_voice_id, FALLBACK_VOICE_ID);
    assert!(!cue.non_commercial_only);
    assert!(is_printable_ascii(&cue.line));
    assert!(!contains_spoiler_leak(&cue.line));

    let mut normal_ctx = base_ctx(DistributionProfile::Commercial);
    normal_ctx.topdeck_out_bps = Some(MIRACLE_TOPDECK_OUTS_BPS);
    let normal = route_dynamic_narration(&normal_ctx);
    assert_eq!(
        normal.trigger_reason,
        NarrationTriggerReason::StandardNarrator
    );
}

#[test]
fn token_explosion_100k_triggers_critical_narrator_cue() {
    let mut ctx = base_ctx(DistributionProfile::Commercial);
    ctx.token_count = TOKEN_EXPLOSION_THRESHOLD;
    let cue = route_dynamic_narration(&ctx);
    assert_eq!(
        cue.trigger_reason,
        NarrationTriggerReason::TokenExplosion100k
    );
    assert_eq!(cue.priority, CuePriority::Critical);
    assert_eq!(cue.voice_id, FALLBACK_VOICE_ID);
    assert!(!cue.non_commercial_only);
    assert!(cue.stem_intensity_bps >= 9_000);
    assert!(is_printable_ascii(&cue.line));
}

#[test]
fn commander_tax_spike_triggers_only_at_or_above_plus_six() {
    let mut low_ctx = base_ctx(DistributionProfile::NonCommercial);
    low_ctx.commander_tax = COMMANDER_TAX_SPIKE_THRESHOLD - 1;
    let low = route_dynamic_narration(&low_ctx);
    assert_eq!(low.trigger_reason, NarrationTriggerReason::StandardNarrator);

    let mut spike_ctx = base_ctx(DistributionProfile::NonCommercial);
    spike_ctx.commander_tax = COMMANDER_TAX_SPIKE_THRESHOLD;
    let spike = route_dynamic_narration(&spike_ctx);
    assert_eq!(
        spike.trigger_reason,
        NarrationTriggerReason::CommanderTaxSpike
    );
    assert_eq!(spike.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(spike.voice_id, FALLBACK_VOICE_ID);
    assert!(spike.line.contains("Plus 6"));
}

#[test]
fn pvpve_betrayal_outranks_all_other_triggers() {
    let mut ctx = base_ctx(DistributionProfile::Commercial);
    ctx.pvpve_betrayal = true;
    ctx.token_count = 250_000;
    ctx.topdeck_out_bps = Some(100);
    ctx.commander_tax = 10;
    let cue = route_dynamic_narration(&ctx);
    assert_eq!(cue.trigger_reason, NarrationTriggerReason::PvpveBetrayal);
    assert_eq!(cue.event_kind, VoiceEventKind::Betrayal);
    assert_eq!(cue.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(cue.voice_id, FALLBACK_VOICE_ID);
    assert!(!cue.non_commercial_only);
    assert!(is_printable_ascii(&cue.line));
}

#[test]
fn commercial_profile_enforces_narrator_uuid_on_persona_overlay() {
    let persona = sample_persona("aventurine", "[chuckle]", "All in on a clean topdeck.");

    let mut nc_ctx = base_ctx(DistributionProfile::NonCommercial);
    nc_ctx.persona_directive = Some(persona.clone());
    let nc_cue = route_dynamic_narration(&nc_ctx);
    assert_eq!(
        nc_cue.trigger_reason,
        NarrationTriggerReason::PersonaOverlay
    );
    assert_eq!(nc_cue.speaker_id, "aventurine");
    assert!(nc_cue.non_commercial_only);
    assert!(!nc_cue.fallback_applied);
    assert_eq!(nc_cue.fallback_voice_id, FALLBACK_VOICE_ID);

    let mut com_ctx = base_ctx(DistributionProfile::Commercial);
    com_ctx.persona_directive = Some(persona);
    let com_cue = route_dynamic_narration(&com_ctx);
    assert_eq!(
        com_cue.trigger_reason,
        NarrationTriggerReason::PersonaOverlay
    );
    assert_eq!(com_cue.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(com_cue.voice_id, FALLBACK_VOICE_ID);
    assert_eq!(com_cue.fallback_voice_id, FALLBACK_VOICE_ID);
    assert!(!com_cue.non_commercial_only);
    assert!(com_cue.fallback_applied);
    assert!(is_printable_ascii(&com_cue.line));
    assert_eq!(FALLBACK_VOICE_ID, "00613a3b-6460-4b4c-81df-13b06418310e");
}

#[test]
fn spoiler_leak_or_non_ascii_persona_fails_closed_to_narrator() {
    let spoiler_word = ["Nihi", "lux"].concat();
    let mut spoiler_ctx = base_ctx(DistributionProfile::NonCommercial);
    spoiler_ctx.persona_directive = Some(sample_persona(
        "kafka",
        "[calm]",
        &format!("Remember {spoiler_word} waits."),
    ));
    let cue = route_dynamic_narration(&spoiler_ctx);
    assert_eq!(cue.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(cue.voice_id, FALLBACK_VOICE_ID);
    assert!(cue.fallback_applied);
    assert!(!cue.non_commercial_only);
    assert!(!contains_spoiler_leak(&cue.line));
    assert!(is_printable_ascii(&cue.line));

    let mut non_ascii_ctx = base_ctx(DistributionProfile::NonCommercial);
    non_ascii_ctx.persona_directive = Some(sample_persona(
        "stelle",
        "[sigh]",
        "Trash can treasure \u{2728}",
    ));
    let cue_ascii = route_dynamic_narration(&non_ascii_ctx);
    assert_eq!(cue_ascii.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert!(cue_ascii.fallback_applied);
    assert!(is_printable_ascii(&cue_ascii.line));
}

#[test]
fn directed_cues_convert_to_catalog_valid_descriptors_deterministically() {
    let mut ctx = base_ctx(DistributionProfile::NonCommercial);
    ctx.persona_directive = Some(sample_persona(
        "firefly",
        "[sharp_inhale]",
        "Hold the line.",
    ));
    let a = route_dynamic_narration(&ctx);
    let b = route_dynamic_narration(&ctx);
    assert_eq!(a, b);

    let mut miracle = base_ctx(DistributionProfile::Commercial);
    miracle.topdeck_out_bps = Some(40);
    let descriptors = vec![
        a.to_voice_cue_descriptor(),
        route_dynamic_narration(&miracle).to_voice_cue_descriptor(),
    ];
    validate_cue_catalog(&descriptors).expect("converted descriptors must validate");
}
