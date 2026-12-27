#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;

use ef_wiki_voice_catalog::{
    COMMERCIAL_FALLBACK_NARRATOR_UUID, DistributionProfile, HsrManifestParseError, audit_catalog,
    audit_hsr_cast_manifest, audit_hsr_cast_manifest_yaml, contains_spoiler_token,
    find_missing_onboarding_speakers, format_hsr_manifest_audit_text,
    generate_hydrated_onboarding_stubs, onboarding_stub_to_voice_entry,
    parse_hsr_cast_manifest_yaml, render_onboarding_stubs_yaml, resolve_voice_for_profile,
    resolve_voice_with_commercial_fallback, sanitize_text, to_voice_catalog_manifest,
};

fn forbidden_spoiler_token() -> String {
    let bytes = [0x6e_u8, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78];
    String::from_utf8(bytes.to_vec()).expect("valid ascii")
}

#[test]
fn synthetic_manifest_passes_with_folded_and_block_scalars() {
    let yaml = format!(
        "schema_version: '1.0'\n\
         default_narrator_id: narrator\n\
         default_fallback_voice_id: {COMMERCIAL_FALLBACK_NARRATOR_UUID}\n\
         default_fallback_voice_name: Aha - Calibre narrator\n\
         cast:\n\
         \x20\x20narrator:\n\
         \x20\x20\x20\x20id: narrator\n\
         \x20\x20\x20\x20canonical_name: Narrator\n\
         \x20\x20\x20\x20aliases:\n\
         \x20\x20\x20\x20- Storyteller\n\
         \x20\x20\x20\x20voice_id: {COMMERCIAL_FALLBACK_NARRATOR_UUID}\n\
         \x20\x20\x20\x20voice_type: preset\n\
         \x20\x20\x20\x20non_commercial_only: false\n\
         \x20\x20\x20\x20design_prompt: Warm resonant baritone\n\
         \x20\x20\x20\x20\x20\x20with unhurried dry poise.\n\
         \x20\x20\x20\x20fallback_voice_id: {COMMERCIAL_FALLBACK_NARRATOR_UUID}\n\
         \x20\x20stelle:\n\
         \x20\x20\x20\x20id: stelle\n\
         \x20\x20\x20\x20canonical_name: Stelle\n\
         \x20\x20\x20\x20voice_id: b2f15805-b1e9-5309-ad54-420fc275cb15\n\
         \x20\x20\x20\x20voice_type: cloned # wiki ref\n\
         \x20\x20\x20\x20non_commercial_only: true\n\
         \x20\x20\x20\x20design_prompt: |\n\
         \x20\x20\x20\x20\x20\x20Calm contralto-mezzo register,\n\
         \x20\x20\x20\x20\x20\x20measured understated delivery.\n\
         \x20\x20\x20\x20fallback_voice_id: {COMMERCIAL_FALLBACK_NARRATOR_UUID}\n\
         \x20\x20screwllum:\n\
         \x20\x20\x20\x20id: screwllum\n\
         \x20\x20\x20\x20canonical_name: Screwllum\n\
         \x20\x20\x20\x20voice_id: null\n\
         \x20\x20\x20\x20voice_type: design\n\
         \x20\x20\x20\x20non_commercial_only: true\n\
         \x20\x20\x20\x20design_prompt: 'Polite metallic baritone, crisp logic.'\n\
         \x20\x20\x20\x20fallback_voice_id: {COMMERCIAL_FALLBACK_NARRATOR_UUID}\n"
    );

    let parsed = parse_hsr_cast_manifest_yaml(&yaml).expect("valid yaml");
    assert_eq!(parsed.entries.len(), 3);
    assert_eq!(
        parsed.entries[0].design_prompt.as_deref(),
        Some("Warm resonant baritone with unhurried dry poise.")
    );
    assert_eq!(
        parsed.entries[1].design_prompt.as_deref(),
        Some("Calm contralto-mezzo register, measured understated delivery.")
    );
    assert_eq!(parsed.entries[2].voice_id, None);
    assert_eq!(
        parsed.entries[2].design_prompt.as_deref(),
        Some("Polite metallic baritone, crisp logic.")
    );

    let report = audit_hsr_cast_manifest(&parsed);
    assert!(report.ok);
    assert!(report.default_fallback_matches_lock);
    assert_eq!(report.total_entries, 3);
    assert_eq!(report.non_commercial_only_count, 2);
    assert_eq!(report.commercial_eligible_flag_count, 1);
    assert_eq!(report.cloned_count, 1);
    assert_eq!(report.design_count, 1);
    assert_eq!(report.preset_count, 1);
    assert_eq!(report.design_marked_non_commercial_count, 1);
    assert!(report.unflagged_cloned_speakers.is_empty());
    assert!(report.missing_fallback_uuid_speakers.is_empty());
    assert!(report.missing_design_prompt_speakers.is_empty());
    let text = format_hsr_manifest_audit_text(&report);
    assert!(text.is_ascii());
}

#[test]
fn synthetic_manifest_rejects_unflagged_clone_bad_fallback_and_missing_prompt() {
    let yaml = format!(
        "schema_version: '1.0'\n\
         default_fallback_voice_id: 99999999-9999-9999-9999-999999999999\n\
         cast:\n\
         \x20\x20bad_clone:\n\
         \x20\x20\x20\x20id: bad_clone\n\
         \x20\x20\x20\x20canonical_name: Bad Clone\n\
         \x20\x20\x20\x20voice_type: cloned\n\
         \x20\x20\x20\x20non_commercial_only: false\n\
         \x20\x20\x20\x20design_prompt: Clear alto tone.\n\
         \x20\x20\x20\x20fallback_voice_id: 11111111-1111-1111-1111-111111111111\n\
         \x20\x20no_prompt:\n\
         \x20\x20\x20\x20id: no_prompt\n\
         \x20\x20\x20\x20canonical_name: No Prompt\n\
         \x20\x20\x20\x20voice_type: design\n\
         \x20\x20\x20\x20non_commercial_only: false\n\
         \x20\x20\x20\x20design_prompt: null\n\
         \x20\x20\x20\x20fallback_voice_id: {COMMERCIAL_FALLBACK_NARRATOR_UUID}\n"
    );

    let report = audit_hsr_cast_manifest_yaml(&yaml).expect("parse ok");
    assert!(!report.ok);
    assert!(!report.default_fallback_matches_lock);
    assert_eq!(report.unflagged_cloned_speakers, vec!["bad_clone"]);
    assert_eq!(report.missing_fallback_uuid_speakers, vec!["bad_clone"]);
    assert_eq!(report.missing_design_prompt_speakers, vec!["no_prompt"]);
}

#[test]
fn parser_rejects_missing_cast_and_invalid_boolean() {
    assert_eq!(
        parse_hsr_cast_manifest_yaml("schema_version: '1.0'\n"),
        Err(HsrManifestParseError::MissingCastSection)
    );
    let bad_bool = "cast:\n  alice:\n    non_commercial_only: maybe\n";
    assert!(matches!(
        parse_hsr_cast_manifest_yaml(bad_bool),
        Err(HsrManifestParseError::InvalidBoolean { line: 3, .. })
    ));
}

#[test]
fn runtime_spoiler_firewall_scrubs_entries_and_output() {
    let token = forbidden_spoiler_token();
    let token_upper = token.to_ascii_uppercase();
    assert!(contains_spoiler_token(&token));
    assert!(contains_spoiler_token(&format!(
        "prefix {token_upper} suffix"
    )));

    let (clean, scrubbed) = sanitize_text(&format!("Persona ({token_upper}) \u{00b7} test"));
    assert!(scrubbed);
    assert!(clean.is_ascii());
    assert!(!clean.to_ascii_lowercase().contains(&token));
    assert!(clean.contains("[REDACTED]"));

    let yaml = format!(
        "schema_version: '1.0'\n\
         default_fallback_voice_id: {COMMERCIAL_FALLBACK_NARRATOR_UUID}\n\
         cast:\n\
         \x20\x20{token}:\n\
         \x20\x20\x20\x20id: {token}\n\
         \x20\x20\x20\x20canonical_name: Hidden ({token})\n\
         \x20\x20\x20\x20aliases:\n\
         \x20\x20\x20\x20- {token}\n\
         \x20\x20\x20\x20voice_type: design\n\
         \x20\x20\x20\x20non_commercial_only: false\n\
         \x20\x20\x20\x20design_prompt: Calm cosmic timbre.\n\
         \x20\x20\x20\x20fallback_voice_id: {COMMERCIAL_FALLBACK_NARRATOR_UUID}\n"
    );

    let parsed = parse_hsr_cast_manifest_yaml(&yaml).expect("parse ok");
    assert_eq!(parsed.entries.len(), 1);
    assert!(parsed.entries[0].spoiler_scrubbed);
    let report = audit_hsr_cast_manifest(&parsed);
    assert!(report.ok);
    assert_eq!(report.spoiler_scrubbed_entries, 1);

    let text = format_hsr_manifest_audit_text(&report);
    let json = serde_json::to_string(&report).expect("json");
    assert!(text.is_ascii() && !text.to_ascii_lowercase().contains(&token));
    assert!(json.is_ascii() && !json.to_ascii_lowercase().contains(&token));
}

#[test]
fn onboarding_stubs_cover_seven_speakers_and_round_trip_cleanly() {
    let token = forbidden_spoiler_token();
    let stubs = generate_hydrated_onboarding_stubs();
    let names: Vec<&str> = stubs.iter().map(|s| s.display_name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "Aventurine Waveflair",
            "Fugue",
            "Luka",
            "Lukacs",
            "Lynx",
            "Robin Summeretto",
            "The Herta",
        ]
    );

    for stub in &stubs {
        assert!(stub.non_commercial_only);
        assert_eq!(stub.voice_type, "cloned");
        assert_eq!(
            stub.commercial_fallback_uuid,
            COMMERCIAL_FALLBACK_NARRATOR_UUID
        );
        assert!(stub.design_prompt.is_ascii());
        assert!(!stub.design_prompt.trim().is_empty());
        assert!(!stub.notes.to_ascii_lowercase().contains(&token));

        let entry = onboarding_stub_to_voice_entry(stub);
        assert!(resolve_voice_for_profile(&entry, DistributionProfile::NonCommercial).is_ok());
        assert!(resolve_voice_for_profile(&entry, DistributionProfile::Commercial).is_err());
        let fallback =
            resolve_voice_with_commercial_fallback(&entry, DistributionProfile::Commercial)
                .expect("fallback succeeds");
        assert!(fallback.fallback_applied);
        assert_eq!(
            fallback.resolved_voice_id,
            COMMERCIAL_FALLBACK_NARRATOR_UUID
        );
    }

    let rendered_yaml = render_onboarding_stubs_yaml(&stubs);
    assert!(rendered_yaml.is_ascii());
    assert!(!rendered_yaml.to_ascii_lowercase().contains(&token));

    let report = audit_hsr_cast_manifest_yaml(&rendered_yaml).expect("stub yaml parses");
    assert!(report.ok);
    assert_eq!(report.total_entries, 7);
    assert_eq!(report.non_commercial_only_count, 7);
    assert_eq!(report.cloned_count, 7);
    assert!(report.unflagged_cloned_speakers.is_empty());
    assert!(report.missing_fallback_uuid_speakers.is_empty());
    assert!(report.missing_design_prompt_speakers.is_empty());
}

#[test]
fn opportunistic_read_only_audit_against_live_hsr_cast_manifest() {
    let Some(root) = std::env::var_os("HSR_REPO") else {
        eprintln!("skipping live cast_manifest.yaml audit: HSR_REPO not set");
        return;
    };
    let path = std::path::PathBuf::from(root).join("audio/cast_manifest.yaml");
    if !path.exists() {
        eprintln!(
            "skipping live cast_manifest.yaml audit: {} not present",
            path.display()
        );
        return;
    }

    let token = forbidden_spoiler_token();
    let raw = fs::read_to_string(path).expect("read cast_manifest.yaml read-only");
    let parsed = parse_hsr_cast_manifest_yaml(&raw).expect("parse live cast_manifest.yaml");
    let report = audit_hsr_cast_manifest(&parsed);

    assert!(report.ok, "expected live cast_manifest.yaml audit ok");
    assert!(report.default_fallback_matches_lock);
    assert_eq!(report.total_entries, 150);
    assert_eq!(report.non_commercial_only_count, 113);
    assert_eq!(report.commercial_eligible_flag_count, 37);
    assert_eq!(report.missing_non_commercial_flag_count, 0);
    assert_eq!(report.cloned_count, 95);
    assert_eq!(report.design_count, 49);
    assert_eq!(report.preset_count, 6);
    assert_eq!(report.unknown_voice_type_count, 0);
    assert_eq!(report.design_marked_non_commercial_count, 18);
    assert_eq!(report.preset_marked_non_commercial_count, 0);
    assert!(report.unflagged_cloned_speakers.is_empty());
    assert!(report.missing_fallback_uuid_speakers.is_empty());
    assert!(report.missing_design_prompt_speakers.is_empty());
    assert_eq!(report.spoiler_scrubbed_entries, 3);

    let stubs = generate_hydrated_onboarding_stubs();
    let missing = find_missing_onboarding_speakers(&parsed, &stubs);
    assert_eq!(missing.len(), 7);

    let catalog = to_voice_catalog_manifest(&parsed);
    let nc = audit_catalog(&catalog, DistributionProfile::NonCommercial);
    assert!(nc.ok);
    assert_eq!(nc.cloned_speakers, 113);
    let comm = audit_catalog(&catalog, DistributionProfile::Commercial);
    assert!(!comm.ok);
    assert_eq!(comm.blocked_for_commercial_speakers.len(), 113);

    let text = format_hsr_manifest_audit_text(&report);
    let json = serde_json::to_string(&report).expect("json");
    assert!(text.is_ascii() && !text.to_ascii_lowercase().contains(&token));
    assert!(json.is_ascii() && !json.to_ascii_lowercase().contains(&token));
}

#[test]
fn bridge_files_and_audit_doc_are_pure_ascii_and_spoiler_free() {
    let token = forbidden_spoiler_token();
    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let doc_path = crate_root
        .join("../..")
        .join("docs/game/VOICE_CLONING_READINESS_AUDIT.md");

    let paths = [
        crate_root.join("src/lib.rs"),
        crate_root.join("src/main.rs"),
        crate_root.join("src/hsr_manifest_bridge.rs"),
        crate_root.join("tests/hsr_manifest_audit_tests.rs"),
        doc_path,
    ];

    for path in &paths {
        let content = fs::read_to_string(path).expect("file readable");
        assert!(
            content.is_ascii(),
            "non-ASCII character found in {}",
            path.display()
        );
        assert!(
            !content.to_ascii_lowercase().contains(&token),
            "spoiler firewall leak detected in {}",
            path.display()
        );
    }
}
