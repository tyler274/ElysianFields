//! Integration tests for live HSR AI director weather reactions, `343 m/s`
//! thunder sync, privacy-safe threat scoring, Commercial fallback, and spoiler guard.

use ef_live_ai_director::{
    DIRECTOR_COMMERCIAL_FALLBACK_UUID, DIRECTOR_MAX_THREAT_BPS, DIRECTOR_SPOILER_MARKER,
    DirectorDistributionMode, DirectorThreatInput, DirectorWeatherKind, HsrPersonaId,
    build_director_reaction_cue, director_line_has_spoiler, director_thunder_propagation_ms,
    director_thunder_reaction_timestamp_ms, score_public_threat_bps,
};

#[test]
fn hidden_threat_inputs_have_zero_effect_when_decklists_closed() {
    let base = DirectorThreatInput {
        decklists_visible: false,
        public_board_score: 20,
        public_open_mana: 4,
        public_commander_casts: 1,
        hidden_hand_threat_bps: 0,
        private_decklist_threat_bps: 0,
    };
    let peeking = DirectorThreatInput {
        hidden_hand_threat_bps: 9_999,
        private_decklist_threat_bps: 9_999,
        ..base
    };
    assert_eq!(
        score_public_threat_bps(base),
        score_public_threat_bps(peeking)
    );
    assert!(score_public_threat_bps(base) <= DIRECTOR_MAX_THREAT_BPS);

    let open = DirectorThreatInput {
        decklists_visible: true,
        hidden_hand_threat_bps: 500,
        private_decklist_threat_bps: 700,
        ..base
    };
    assert!(score_public_threat_bps(open) > score_public_threat_bps(base));
}

#[test]
fn thunder_reaction_commercial_fallback_and_spoiler_guard() {
    let prop = director_thunder_propagation_ms(1_715);
    assert_eq!(prop, 5_000);
    let react = director_thunder_reaction_timestamp_ms(10_000, 1_715, 220);
    assert_eq!(react, 15_220);
    assert!(react >= 10_000 + u64::from(prop));

    let cyrillic = concat!("n\u{0456}hi", "lux");
    let bidi = format!("\u{202E}{}\u{202C}", concat!("xul", "ihin"));
    assert!(director_line_has_spoiler(cyrillic, 4));
    assert!(director_line_has_spoiler(&bidi, 4));
    assert!(!director_line_has_spoiler(cyrillic, 5));

    let input = DirectorThreatInput {
        decklists_visible: false,
        public_board_score: 12,
        public_open_mana: 3,
        public_commander_casts: 1,
        hidden_hand_threat_bps: 5_000,
        private_decklist_threat_bps: 5_000,
    };
    let c1 = build_director_reaction_cue(
        HsrPersonaId::Herta,
        DirectorWeatherKind::LightningStorm,
        10_000,
        1_715,
        220,
        input,
        DirectorDistributionMode::Commercial,
        true,
        4,
        Some(cyrillic),
    );
    let c2 = build_director_reaction_cue(
        HsrPersonaId::Herta,
        DirectorWeatherKind::LightningStorm,
        10_000,
        1_715,
        220,
        input,
        DirectorDistributionMode::Commercial,
        true,
        4,
        Some(cyrillic),
    );
    assert_eq!(c1.digest_u64, c2.digest_u64);
    assert_eq!(c1.digest_hex, c2.digest_hex);
    assert_eq!(c1.voice_uuid, DIRECTOR_COMMERCIAL_FALLBACK_UUID);
    assert!(c1.commercial_fallback_used);
    assert!(c1.line_redacted);
    assert_eq!(c1.line, DIRECTOR_SPOILER_MARKER);
    assert!(!c1.used_open_decklists);
}

#[test]
fn canonical_spoiler_norm_blocks_doubled_circled_math_digits_and_bidi() {
    let doubled = concat!("nnii", "hhiilluuxx");
    let circled = "\u{24DD}\u{24D8}\u{24D7}\u{24D8}\u{24DB}\u{24E4}\u{24E7}";
    let math_digits = concat!("n\u{1D7CF}h\u{1D7CF}", "lux");
    let bidi_rlo = format!("\u{202E}{}\u{202C}", concat!("xul", "ihin"));
    let bidi_rli = format!("\u{2067}{}\u{2069}", concat!("xxuull", "iihhiiinn"));

    for sample in [doubled, circled, math_digits, &bidi_rlo, &bidi_rli] {
        assert!(director_line_has_spoiler(sample, 4));
        assert!(!director_line_has_spoiler(sample, 5));
    }
}

#[test]
fn commercial_mode_reports_fallback_used_even_when_clone_flag_is_false() {
    let input = DirectorThreatInput {
        decklists_visible: false,
        public_board_score: 5,
        public_open_mana: 2,
        public_commander_casts: 0,
        hidden_hand_threat_bps: 0,
        private_decklist_threat_bps: 0,
    };
    let commercial = build_director_reaction_cue(
        HsrPersonaId::DanHeng,
        DirectorWeatherKind::Clear,
        1_000,
        0,
        0,
        input,
        DirectorDistributionMode::Commercial,
        false,
        2,
        Some("Clear skies."),
    );
    assert_eq!(commercial.voice_uuid, DIRECTOR_COMMERCIAL_FALLBACK_UUID);
    assert!(commercial.commercial_fallback_used);

    let non_commercial = build_director_reaction_cue(
        HsrPersonaId::DanHeng,
        DirectorWeatherKind::Clear,
        1_000,
        0,
        0,
        input,
        DirectorDistributionMode::NonCommercial,
        true,
        2,
        Some("Clear skies."),
    );
    assert!(!non_commercial.commercial_fallback_used);
    assert_ne!(non_commercial.voice_uuid, DIRECTOR_COMMERCIAL_FALLBACK_UUID);
}

#[test]
fn non_commercial_and_commercial_clone_flag_matrix_matches_fail_closed_contract() {
    let input = DirectorThreatInput {
        decklists_visible: false,
        public_board_score: 9,
        public_open_mana: 3,
        public_commander_casts: 1,
        hidden_hand_threat_bps: 0,
        private_decklist_threat_bps: 0,
    };

    for is_clone in [false, true] {
        let comm = build_director_reaction_cue(
            HsrPersonaId::Herta,
            DirectorWeatherKind::Rain,
            2_000,
            0,
            0,
            input,
            DirectorDistributionMode::Commercial,
            is_clone,
            3,
            Some("Hold priority."),
        );
        assert!(comm.commercial_fallback_used);
        assert_eq!(comm.voice_uuid, DIRECTOR_COMMERCIAL_FALLBACK_UUID);

        let nc = build_director_reaction_cue(
            HsrPersonaId::Herta,
            DirectorWeatherKind::Rain,
            2_000,
            0,
            0,
            input,
            DirectorDistributionMode::NonCommercial,
            is_clone,
            3,
            Some("Hold priority."),
        );
        assert!(!nc.commercial_fallback_used);
        assert_eq!(nc.voice_uuid, "local-clone-herta");
        assert_ne!(comm.digest_u64, nc.digest_u64);
    }
}
