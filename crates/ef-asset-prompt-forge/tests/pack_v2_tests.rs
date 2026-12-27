use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use ef_asset_prompt_forge::{
    AudioBriefKind, COMMERCIAL_NARRATOR_FALLBACK_UUID, IntaglioMotifKind, KineticThemeArchetype,
    PACK_V2_AUDIO_BRIEF_COUNT, PACK_V2_HAIR_COUNT, PACK_V2_ID, PACK_V2_INTAGLIO_BUST_COUNT,
    PACK_V2_INTAGLIO_COUNT, PACK_V2_INTAGLIO_CREST_COUNT, PACK_V2_SCHEMA_VERSION,
    PACK_V2_TOTAL_COUNT, PACK_V2_UI_PLATE_COUNT, PromptPackV2, build_prompt_pack_v2,
    compute_prompt_pack_v2_digests, is_valid_sha256_hex, render_prompt_pack_v2_json,
    render_prompt_pack_v2_markdown, validate_prompt_pack_v2,
};

fn doc_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/game/ASSET_PROMPT_PACK_V2.md")
}

#[test]
fn pack_v2_counts_and_coverage_match_specification() {
    let pack = build_prompt_pack_v2().expect("build pack v2");
    assert_eq!(pack.pack_id, PACK_V2_ID);
    assert_eq!(pack.schema_version, PACK_V2_SCHEMA_VERSION);
    assert_eq!(
        pack.commercial_narrator_fallback_uuid,
        COMMERCIAL_NARRATOR_FALLBACK_UUID
    );

    // 8 distinct AnyHair silhouettes
    assert_eq!(pack.hair_groom_prompts.len(), PACK_V2_HAIR_COUNT);
    assert_eq!(pack.hair_groom_prompts.len(), 8);
    let silhouettes: BTreeSet<&str> = pack
        .hair_groom_prompts
        .iter()
        .map(|h| h.silhouette.as_str())
        .collect();
    let expected_silhouettes: BTreeSet<&str> = [
        "layered_hime",
        "twin_drill",
        "asymmetric_bob",
        "flowing_astral_cascade",
        "braided_updo",
        "spiky_battle_crop",
        "swept_wolf_cut",
        "ribboned_ponytail",
    ]
    .into_iter()
    .collect();
    assert_eq!(silhouettes, expected_silhouettes);

    // 6 arcane/character busts + 6 signet crests = 12
    assert_eq!(pack.intaglio_relief_prompts.len(), PACK_V2_INTAGLIO_COUNT);
    let bust_count = pack
        .intaglio_relief_prompts
        .iter()
        .filter(|i| i.motif_kind == IntaglioMotifKind::ArcaneCharacterBust)
        .count();
    let crest_count = pack
        .intaglio_relief_prompts
        .iter()
        .filter(|i| i.motif_kind == IntaglioMotifKind::SignetCrestRelief)
        .count();
    assert_eq!(bust_count, PACK_V2_INTAGLIO_BUST_COUNT);
    assert_eq!(crest_count, PACK_V2_INTAGLIO_CREST_COUNT);

    // 9 kinetic menu UI plates: 3 per visual archetype
    assert_eq!(pack.kinetic_ui_plate_prompts.len(), PACK_V2_UI_PLATE_COUNT);
    for theme in [
        KineticThemeArchetype::PunkCutout,
        KineticThemeArchetype::PainterlySerif,
        KineticThemeArchetype::StickerOrbit,
    ] {
        let count = pack
            .kinetic_ui_plate_prompts
            .iter()
            .filter(|p| p.theme == theme)
            .count();
        assert_eq!(count, 3, "expected 3 UI plates for {theme}");
    }

    // 7 adaptive stereo audio & SFX briefs
    assert_eq!(pack.audio_sfx_briefs.len(), PACK_V2_AUDIO_BRIEF_COUNT);
    let audio_kinds: BTreeSet<AudioBriefKind> =
        pack.audio_sfx_briefs.iter().map(|a| a.kind).collect();
    for expected in [
        AudioBriefKind::LapidaryFoley,
        AudioBriefKind::AnteTension,
        AudioBriefKind::DecklistRevealSting,
        AudioBriefKind::KineticMenuSfx,
        AudioBriefKind::CombatStemTier1,
        AudioBriefKind::CombatStemTier2,
        AudioBriefKind::CombatStemTier3,
    ] {
        assert!(
            audio_kinds.contains(&expected),
            "missing audio brief kind {expected}"
        );
    }

    let report = validate_prompt_pack_v2(&pack);
    assert!(
        report.passed,
        "unexpected violations: {:?}",
        report.violations
    );
    assert_eq!(report.total_items, PACK_V2_TOTAL_COUNT);
    assert_eq!(report.counts.total, 36);
}

#[test]
fn pack_v2_serialization_and_digests_are_deterministic() {
    let first = build_prompt_pack_v2().expect("first build");
    let second = build_prompt_pack_v2().expect("second build");

    assert_eq!(first, second);
    assert_eq!(first.fnv1a_64_digest.len(), 16);
    assert!(
        first
            .fnv1a_64_digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    assert!(is_valid_sha256_hex(&first.sha256_digest));

    let (recomputed_fnv, recomputed_sha) =
        compute_prompt_pack_v2_digests(&first).expect("recompute digests");
    assert_eq!(recomputed_fnv, first.fnv1a_64_digest);
    assert_eq!(recomputed_sha, first.sha256_digest);

    let first_json = render_prompt_pack_v2_json(&first).expect("first json");
    let second_json = render_prompt_pack_v2_json(&second).expect("second json");
    assert_eq!(first_json, second_json);
    assert!(first_json.is_ascii(), "pack v2 JSON must be pure ASCII");

    let decoded: PromptPackV2 = serde_json::from_str(&first_json).expect("decode json");
    assert_eq!(decoded, first);
    assert!(validate_prompt_pack_v2(&decoded).passed);
}

#[test]
fn pack_v2_clean_room_and_pure_ascii_hygiene_hold() {
    let pack = build_prompt_pack_v2().expect("build pack v2");
    let json = render_prompt_pack_v2_json(&pack).expect("json");
    let md = render_prompt_pack_v2_markdown(&pack);

    let spoiler_token = ["nih", "ilux"].concat();
    let local_home = ["/ho", "me/"].concat();
    let issue_prefix = ["DA", "B-"].concat();
    let em_dash = '\u{2014}';

    for (label, text) in [("json", json.as_str()), ("markdown", md.as_str())] {
        assert!(text.is_ascii(), "{label} must be pure ASCII");
        assert!(!text.contains(em_dash), "{label} must not contain em dash");
        assert!(
            !text.contains(&local_home),
            "{label} must not leak local home path"
        );
        assert!(
            !text.contains(&issue_prefix),
            "{label} must not contain issue key prefix"
        );
        assert!(
            !text.to_ascii_lowercase().contains(&spoiler_token),
            "{label} must not contain restricted spoiler literal"
        );
    }

    for brief in &pack.audio_sfx_briefs {
        assert_eq!(brief.channels, 2);
        assert_eq!(
            brief.commercial_narrator_fallback_uuid,
            COMMERCIAL_NARRATOR_FALLBACK_UUID
        );
        assert!(!brief.non_commercial_clone_allowed);
    }

    let path = doc_path();
    if path.exists() {
        let on_disk = fs::read_to_string(&path).expect("read doc");
        assert!(on_disk.is_ascii(), "doc must be pure ASCII");
        assert!(!on_disk.contains(em_dash), "doc must not contain em dash");
        assert!(
            !on_disk.contains(&local_home),
            "doc must not leak local home path"
        );
        assert!(
            !on_disk.to_ascii_lowercase().contains(&spoiler_token),
            "doc must not contain restricted spoiler literal"
        );
        assert!(
            on_disk.contains(&pack.sha256_digest),
            "doc must embed current pack v2 SHA-256 digest"
        );
        assert!(
            on_disk.contains(&pack.fnv1a_64_digest),
            "doc must embed current pack v2 FNV-1a digest"
        );
    }
}

#[test]
fn validate_prompt_pack_v2_rejects_ip_spoiler_empty_and_non_ascii() {
    let base = build_prompt_pack_v2().expect("build baseline");

    // 1. Forbidden franchise/IP leakage
    let mut with_ip = base.clone();
    with_ip.kinetic_ui_plate_prompts[0]
        .positive_prompt
        .push_str(" styled after Persona 5");
    let ip_report = validate_prompt_pack_v2(&with_ip);
    assert!(
        !ip_report.passed,
        "validator must reject franchise IP token"
    );

    // 2. Restricted spoiler token leakage (assembled dynamically)
    let mut with_spoiler = base.clone();
    let spoiler = ["nih", "ilux"].concat();
    with_spoiler.intaglio_relief_prompts[0]
        .positive_prompt
        .push_str(&format!(" carved for {spoiler}"));
    let spoiler_report = validate_prompt_pack_v2(&with_spoiler);
    assert!(
        !spoiler_report.passed,
        "validator must reject restricted spoiler token"
    );

    // 3. Empty required prompt field
    let mut with_empty = base.clone();
    with_empty.audio_sfx_briefs[0].mood_prompt = "   ".to_owned();
    let empty_report = validate_prompt_pack_v2(&with_empty);
    assert!(!empty_report.passed, "validator must reject empty prompt");

    // 4. Non-ASCII / Unicode em dash injection
    let mut with_non_ascii = base.clone();
    with_non_ascii.hair_groom_prompts[0]
        .positive_prompt
        .push('\u{2014}');
    let ascii_report = validate_prompt_pack_v2(&with_non_ascii);
    assert!(
        !ascii_report.passed,
        "validator must reject non-ASCII em dash"
    );

    // 5. Fallback UUID drift on audio brief
    let mut with_bad_uuid = base.clone();
    with_bad_uuid.audio_sfx_briefs[0].commercial_narrator_fallback_uuid =
        "11111111-1111-1111-1111-111111111111".to_owned();
    let uuid_report = validate_prompt_pack_v2(&with_bad_uuid);
    assert!(
        !uuid_report.passed,
        "validator must reject narrator fallback UUID drift"
    );

    // 6. Local home path leakage
    let mut with_home = base;
    let leaked_path = ["/ho", "me/user/assets"].concat();
    with_home.kinetic_ui_plate_prompts[1]
        .negative_prompt
        .push_str(&format!(" {leaked_path}"));
    let home_report = validate_prompt_pack_v2(&with_home);
    assert!(!home_report.passed, "validator must reject local home path");
}
