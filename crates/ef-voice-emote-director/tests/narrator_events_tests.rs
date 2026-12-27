//! Integration tests for HSR character + Aeon Aha narrator event cues and the offline
//! local-LLM prompt/response JSON contract.

use ef_voice_emote_director::{
    AHA_NARRATOR_SPEAKER_ID, AnteEnforcementMode, AnteSettledEvent, AnteSettlementOutcome,
    AnteWagerLockedEvent, CuePriority, DecklistVisibilityMode, DecklistVisibilityRevealEvent,
    DistributionProfile, FALLBACK_VOICE_ID, GemAscendancyGrade, GemCutCompletedEvent,
    GemIntaglioTier, LOCAL_LLM_CUE_SCHEMA_VERSION, LocalLlmCueResponse, RaccoonBetrayalDropEvent,
    TableEventCueInput, build_local_llm_cue_prompt, contains_spoiler_leak, derive_intaglio_tier,
    is_printable_ascii, is_spoiler_safe_line, resolve_local_llm_cue_or_fallback,
    route_table_event_cue, try_parse_local_llm_response, validate_cue_catalog,
};

const EXPECTED_FALLBACK_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

fn assert_commercial_invariant(cue: &ef_voice_emote_director::DirectedAudioCue) {
    assert_eq!(cue.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(cue.voice_id, EXPECTED_FALLBACK_UUID);
    assert_eq!(cue.fallback_voice_id, EXPECTED_FALLBACK_UUID);
    assert_eq!(FALLBACK_VOICE_ID, EXPECTED_FALLBACK_UUID);
    assert!(!cue.non_commercial_only);
    assert!(is_spoiler_safe_line(&cue.line));
    assert!(is_printable_ascii(&cue.qwen_tts_style));
    assert!(!contains_spoiler_leak(&cue.cue_id));
}

#[test]
fn decklist_visibility_reveal_distinguishes_closed_surprise_vs_open_list() {
    let closed = TableEventCueInput::DecklistVisibilityReveal(DecklistVisibilityRevealEvent {
        visibility: DecklistVisibilityMode::Closed,
        player_seat: "Seat 2".to_owned(),
        card_name: Some("Starlight Reversal".to_owned()),
        surprise_power_bps: 8_400,
    });
    let open = TableEventCueInput::DecklistVisibilityReveal(DecklistVisibilityRevealEvent {
        visibility: DecklistVisibilityMode::Open,
        player_seat: "Seat 2".to_owned(),
        card_name: Some("Starlight Reversal".to_owned()),
        surprise_power_bps: 2_000,
    });

    let c_cue = route_table_event_cue(&closed, DistributionProfile::Commercial, Some("stelle"), 1);
    let o_cue = route_table_event_cue(&open, DistributionProfile::Commercial, Some("stelle"), 1);

    assert_commercial_invariant(&c_cue);
    assert_commercial_invariant(&o_cue);
    assert!(c_cue.fallback_applied);
    assert!(o_cue.fallback_applied);
    assert_eq!(c_cue.priority, CuePriority::Dramatic);
    assert_eq!(o_cue.priority, CuePriority::Standard);
    assert!(c_cue.line.contains("Surprise!"));
    assert!(o_cue.line.contains("Open ledger"));
}

#[test]
fn raccoon_betrayal_drop_fires_critical_cue_and_respects_soulbound_flag() {
    let evt = TableEventCueInput::RaccoonBetrayalDrop(RaccoonBetrayalDropEvent {
        thief_id: "sparkle".to_owned(),
        victim_id: "trailblazer".to_owned(),
        satchel_items_lost: 4,
        scrap_value_lost: 1_250,
        soulbound_spared: true,
    });

    let com = route_table_event_cue(&evt, DistributionProfile::Commercial, Some("aventurine"), 9);
    assert_commercial_invariant(&com);
    assert_eq!(com.priority, CuePriority::Critical);
    assert!(com.line.contains("1250 scrap"));
    assert!(com.line.contains("soulbound starter survived"));

    let nc = route_table_event_cue(
        &evt,
        DistributionProfile::NonCommercial,
        Some("aventurine"),
        9,
    );
    assert_eq!(nc.speaker_id, "aventurine");
    assert!(nc.non_commercial_only);
    assert!(!nc.fallback_applied);
    assert_eq!(nc.fallback_voice_id, EXPECTED_FALLBACK_UUID);
}

#[test]
fn ante_wager_locked_and_settled_cover_all_three_enforcement_modes() {
    let modes = [
        AnteEnforcementMode::PlayerNegotiated,
        AnteEnforcementMode::NpcEnforced,
        AnteEnforcementMode::EnvironmentalEnforced,
    ];
    for mode in modes {
        let locked = TableEventCueInput::AnteWagerLocked(AnteWagerLockedEvent {
            deal_id: "deal_42".to_owned(),
            enforcement: mode,
            stake_count: 2,
            participant_count: if mode == AnteEnforcementMode::EnvironmentalEnforced {
                1
            } else {
                2
            },
            broker_fee_bps: if mode == AnteEnforcementMode::NpcEnforced {
                500
            } else {
                0
            },
            hazard_label: (mode == AnteEnforcementMode::EnvironmentalEnforced)
                .then(|| "Frost Rift".to_owned()),
        });
        let l_cue = route_table_event_cue(&locked, DistributionProfile::Commercial, None, 3);
        assert_commercial_invariant(&l_cue);
        assert_eq!(l_cue.priority, CuePriority::Dramatic);

        let outcome = match mode {
            AnteEnforcementMode::PlayerNegotiated => AnteSettlementOutcome::BreachForfeited,
            AnteEnforcementMode::NpcEnforced => AnteSettlementOutcome::WinnerClaimed,
            AnteEnforcementMode::EnvironmentalEnforced => AnteSettlementOutcome::HazardClaimed,
        };
        let settled = TableEventCueInput::AnteSettled(AnteSettledEvent {
            deal_id: "deal_42".to_owned(),
            enforcement: mode,
            outcome,
            beneficiary_id: (mode != AnteEnforcementMode::EnvironmentalEnforced)
                .then(|| "himeko".to_owned()),
            broker_fee_bps: if mode == AnteEnforcementMode::NpcEnforced {
                500
            } else {
                0
            },
        });
        let s_cue = route_table_event_cue(&settled, DistributionProfile::Commercial, None, 3);
        assert_commercial_invariant(&s_cue);
    }
}

#[test]
fn gem_cut_completed_maps_all_grades_and_intaglio_tiers() {
    assert_eq!(
        derive_intaglio_tier(GemAscendancyGrade::Raw, true, 9_500, 9_500, 9_000, 100),
        GemIntaglioTier::None
    );
    assert_eq!(
        derive_intaglio_tier(GemAscendancyGrade::Radiant, true, 9_500, 9_500, 9_000, 100),
        GemIntaglioTier::None
    );
    assert_eq!(
        derive_intaglio_tier(
            GemAscendancyGrade::Prismatic,
            false,
            7_000,
            7_000,
            7_000,
            800
        ),
        GemIntaglioTier::FrontSignetIntaglio
    );
    assert_eq!(
        derive_intaglio_tier(
            GemAscendancyGrade::Flawless,
            false,
            9_500,
            9_500,
            9_000,
            100
        ),
        GemIntaglioTier::ReverseCharacterIntaglio
    );
    assert_eq!(
        derive_intaglio_tier(GemAscendancyGrade::Flawless, true, 9_000, 9_000, 8_500, 500),
        GemIntaglioTier::EssexCrystalMasterwork
    );
    assert_eq!(
        derive_intaglio_tier(GemAscendancyGrade::Flawless, true, 8_999, 9_000, 8_500, 500),
        GemIntaglioTier::ReverseCharacterIntaglio
    );

    let essex_evt = TableEventCueInput::GemCutCompleted(GemCutCompletedEvent {
        gem_name: "Astral Quartz".to_owned(),
        grade: GemAscendancyGrade::Flawless,
        intaglio_tier: GemIntaglioTier::EssexCrystalMasterwork,
        iso_bps: 9_400,
        cos_bps: 9_300,
        fire_bps: 8_900,
        windowing_penalty_bps: 250,
    });
    let cue = route_table_event_cue(&essex_evt, DistributionProfile::Commercial, None, 0);
    assert_commercial_invariant(&cue);
    assert_eq!(cue.priority, CuePriority::Critical);
    assert!(cue.line.contains("Essex Crystal Masterwork"));

    let descriptors: Vec<_> = GemIntaglioTier::ALL
        .into_iter()
        .map(|tier| {
            let grade = match tier {
                GemIntaglioTier::None => GemAscendancyGrade::Cut,
                GemIntaglioTier::FrontSignetIntaglio => GemAscendancyGrade::Prismatic,
                GemIntaglioTier::ReverseCharacterIntaglio
                | GemIntaglioTier::EssexCrystalMasterwork => GemAscendancyGrade::Flawless,
            };
            let e = TableEventCueInput::GemCutCompleted(GemCutCompletedEvent {
                gem_name: "Amber Shard".to_owned(),
                grade,
                intaglio_tier: tier,
                iso_bps: 9_200,
                cos_bps: 9_100,
                fire_bps: 8_700,
                windowing_penalty_bps: 300,
            });
            route_table_event_cue(&e, DistributionProfile::Commercial, None, 5)
                .to_voice_cue_descriptor()
        })
        .collect();
    validate_cue_catalog(&descriptors).expect("all gem cut descriptors must validate");
}

#[test]
fn local_llm_prompt_and_response_contract_fails_closed_offline() {
    let evt = TableEventCueInput::RaccoonBetrayalDrop(RaccoonBetrayalDropEvent {
        thief_id: "sampo".to_owned(),
        victim_id: "stelle".to_owned(),
        satchel_items_lost: 2,
        scrap_value_lost: 400,
        soulbound_spared: true,
    });

    let prompt = build_local_llm_cue_prompt(&evt, DistributionProfile::Commercial, Some("kafka"));
    assert_eq!(prompt.schema_version, LOCAL_LLM_CUE_SCHEMA_VERSION);
    assert_eq!(prompt.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(prompt.fallback_voice_id, EXPECTED_FALLBACK_UUID);
    assert!(prompt.require_pure_ascii);
    assert!(prompt.spoiler_firewall_enabled);
    assert!(is_spoiler_safe_line(&prompt.system_instruction));
    assert!(is_spoiler_safe_line(&prompt.user_prompt));

    let valid_resp = LocalLlmCueResponse {
        schema_version: LOCAL_LLM_CUE_SCHEMA_VERSION.to_owned(),
        speaker_id: "kafka".to_owned(),
        line: "Dropped your satchel right on cue.".to_owned(),
        omnivoice_tag: "[heh]".to_owned(),
        qwen_tts_style: "silky_deadpan".to_owned(),
        stem_intensity_bps: 8_100,
    };
    let valid_json = serde_json::to_string(&valid_resp).expect("serialize response");
    assert!(try_parse_local_llm_response(&valid_json).is_ok());

    let resolved_com = resolve_local_llm_cue_or_fallback(
        &valid_json,
        &evt,
        DistributionProfile::Commercial,
        Some("kafka"),
        11,
    );
    assert!(!resolved_com.used_offline_fallback);
    assert_commercial_invariant(&resolved_com.cue);
    assert!(resolved_com.cue.fallback_applied);

    let resolved_nc = resolve_local_llm_cue_or_fallback(
        &valid_json,
        &evt,
        DistributionProfile::NonCommercial,
        Some("kafka"),
        11,
    );
    assert!(!resolved_nc.used_offline_fallback);
    assert_eq!(resolved_nc.cue.speaker_id, "kafka");
    assert!(resolved_nc.cue.non_commercial_only);

    // Spoiler leak must fail closed to deterministic offline cue.
    let spoiler_token = ["Nihi", "lux"].concat();
    let bad_spoiler = LocalLlmCueResponse {
        line: format!("Whispered name: {spoiler_token}."),
        ..valid_resp.clone()
    };
    let bad_json = serde_json::to_string(&bad_spoiler).expect("serialize bad response");
    assert!(try_parse_local_llm_response(&bad_json).is_err());
    let fb = resolve_local_llm_cue_or_fallback(
        &bad_json,
        &evt,
        DistributionProfile::Commercial,
        Some("kafka"),
        11,
    );
    assert!(fb.used_offline_fallback);
    assert!(fb.rejection_reason.is_some());
    assert_commercial_invariant(&fb.cue);

    // Malformed JSON and non-ASCII text must also fail closed.
    let bad_syntax = resolve_local_llm_cue_or_fallback(
        "{not valid json",
        &evt,
        DistributionProfile::Commercial,
        None,
        11,
    );
    assert!(bad_syntax.used_offline_fallback);
    assert_commercial_invariant(&bad_syntax.cue);

    let non_ascii = LocalLlmCueResponse {
        line: "Shiny \u{2728} loot!".to_owned(),
        ..valid_resp
    };
    let non_ascii_json = serde_json::to_string(&non_ascii).expect("serialize non-ascii");
    let non_ascii_res = resolve_local_llm_cue_or_fallback(
        &non_ascii_json,
        &evt,
        DistributionProfile::NonCommercial,
        Some("kafka"),
        11,
    );
    assert!(non_ascii_res.used_offline_fallback);
    assert!(is_spoiler_safe_line(&non_ascii_res.cue.line));
}

#[test]
fn event_field_spoiler_is_scrubbed_before_emitting_cue() {
    let spoiler_token = ["nihi", "lux"].concat();
    let evt = TableEventCueInput::DecklistVisibilityReveal(DecklistVisibilityRevealEvent {
        visibility: DecklistVisibilityMode::Closed,
        player_seat: spoiler_token.clone(),
        card_name: Some(spoiler_token),
        surprise_power_bps: 9_000,
    });
    let cue = route_table_event_cue(&evt, DistributionProfile::Commercial, None, 0);
    assert_commercial_invariant(&cue);
    let prompt = build_local_llm_cue_prompt(&evt, DistributionProfile::Commercial, None);
    assert!(is_spoiler_safe_line(&prompt.user_prompt));
}
