//! Wave G141 QA integration tests for `ef-wiki-voice-catalog`.
//!
//! Covers `non_commercial_only` wiki `.ogg` voice licensing gates, Commercial
//! narrator fallback UUID (`00613a3b-6460-4b4c-81df-13b06418310e`), static host
//! allowlisting and URL-injection sanitization on harvest URLs, option-injection
//! guards, and deterministic SHA-256 and resolution digests.
#![forbid(unsafe_code)]

use ef_wiki_voice_catalog::{
    COMMERCIAL_FALLBACK_NARRATOR_UUID, DEFAULT_OMNIVOICE_DESIGN_PROMPT, DistributionProfile,
    HarvestPolicy, MAX_PER_CHAR_LIMIT, MIN_POLITE_DELAY_MS, NormalizationSpec, VoiceCastEntry,
    VoiceCatalogError, VoiceCatalogManifest, VoiceClipRecord, VoiceSourceKind, WikiFranchise,
    all_source_descriptors, audit_catalog, build_ffmpeg_command, build_harvest_url,
    deduplicate_byte_payloads, is_valid_sha256_hex, normalize_licensed_voice_entry, plan_harvest,
    resolve_licensed_voice_route, resolve_voice_for_profile,
    resolve_voice_with_commercial_fallback, sha256_hex, source_descriptor,
};
use ef_wiki_voice_catalog::{CloneClipQuality, scrub_voice_metadata_spoilers};

const COMMERCIAL_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

fn sample_ogg_entry(
    non_commercial_only: bool,
    fallback_uuid: &str,
    prompt: &str,
) -> VoiceCastEntry {
    VoiceCastEntry {
        speaker_id: "stelle".to_owned(),
        display_name: "Stelle".to_owned(),
        franchise: WikiFranchise::HonkaiStarRail,
        source_kind: VoiceSourceKind::WikiCloned,
        non_commercial_only,
        voice_id: Some("vb-stelle-clone".to_owned()),
        design_prompt: prompt.to_owned(),
        commercial_fallback_uuid: fallback_uuid.to_owned(),
        clips: vec![VoiceClipRecord {
            clip_id: "vo_en_01".to_owned(),
            source_url: "https://honkai-star-rail.fandom.com/wiki/File:VO_EN_Stelle_01.ogg"
                .to_owned(),
            local_path: None,
            sha256_hex: Some(sha256_hex(b"sample-ogg-bytes")),
            transcript: "Rules are made to be broken.".to_owned(),
            quality: CloneClipQuality::Accept,
            metrics: None,
            hydrated: true,
        }],
    }
}

#[test]
fn non_commercial_only_and_commercial_narrator_fallback_uuid_hold() {
    assert_eq!(COMMERCIAL_FALLBACK_NARRATOR_UUID, COMMERCIAL_NARRATOR_UUID);

    // Unflagged WikiCloned entry must fail validation directly.
    let unflagged = sample_ogg_entry(false, COMMERCIAL_NARRATOR_UUID, "Dry alto delivery.");
    assert!(matches!(
        resolve_voice_for_profile(&unflagged, DistributionProfile::NonCommercial),
        Err(VoiceCatalogError::ClonedVoiceMissingFlag { .. })
    ));
    assert!(matches!(
        resolve_voice_for_profile(&unflagged, DistributionProfile::Commercial),
        Err(VoiceCatalogError::ClonedVoiceMissingFlag { .. })
    ));

    // Missing design_prompt and mismatched fallback UUID fail closed.
    let no_prompt = sample_ogg_entry(true, COMMERCIAL_NARRATOR_UUID, "   ");
    assert!(matches!(
        resolve_voice_for_profile(&no_prompt, DistributionProfile::Commercial),
        Err(VoiceCatalogError::MissingDesignPrompt { .. })
    ));
    let bad_fb = sample_ogg_entry(true, "00000000-0000-0000-0000-000000000000", "Dry alto.");
    assert!(matches!(
        resolve_voice_for_profile(&bad_fb, DistributionProfile::Commercial),
        Err(VoiceCatalogError::InvalidCommercialFallback { .. })
    ));

    // Valid flagged WikiCloned entry is blocked strictly under Commercial and
    // routed to the canonical UUID under fallback resolution.
    let flagged = sample_ogg_entry(true, COMMERCIAL_NARRATOR_UUID, "Dry alto delivery.");
    assert!(matches!(
        resolve_voice_for_profile(&flagged, DistributionProfile::Commercial),
        Err(VoiceCatalogError::CommercialClonedVoiceBlocked { fallback_uuid, .. })
            if fallback_uuid == COMMERCIAL_NARRATOR_UUID
    ));
    let fallback =
        resolve_voice_with_commercial_fallback(&flagged, DistributionProfile::Commercial)
            .expect("commercial fallback must succeed");
    assert!(fallback.fallback_applied);
    assert_eq!(fallback.resolved_voice_id, COMMERCIAL_NARRATOR_UUID);

    let non_comm = resolve_voice_for_profile(&flagged, DistributionProfile::NonCommercial)
        .expect("nc allowed");
    assert!(!non_comm.fallback_applied);
    assert_eq!(non_comm.resolved_voice_id, "vb-stelle-clone");

    // Normalization forces non_commercial_only=true for any .ogg clip, fills
    // missing prompt and fallback UUID, and scrubs Book 1-4B spoiler tokens.
    let mut tainted = sample_ogg_entry(false, "", "");
    tainted.source_kind = VoiceSourceKind::DesignedFallback;
    tainted.display_name = format!("Agent {}", concat!("ni", "hilux"));
    let norm_pre5a = normalize_licensed_voice_entry(&tainted, 4);
    assert!(norm_pre5a.non_commercial_only);
    assert_eq!(norm_pre5a.design_prompt, DEFAULT_OMNIVOICE_DESIGN_PROMPT);
    assert_eq!(norm_pre5a.fallback_narrator_uuid, COMMERCIAL_NARRATOR_UUID);
    assert_eq!(norm_pre5a.spoiler_redactions, 1);
    assert!(!norm_pre5a.display_name.contains(concat!("ni", "hilux")));

    let (_, hit_pre) = scrub_voice_metadata_spoilers(concat!("ni", "hilux"), 4);
    let (_, hit_5a) = scrub_voice_metadata_spoilers(concat!("ni", "hilux"), 5);
    assert!(hit_pre);
    assert!(!hit_5a);

    let route = resolve_licensed_voice_route(&norm_pre5a, DistributionProfile::Commercial);
    assert!(route.used_commercial_fallback);
    assert!(!route.active_is_non_commercial);
    assert_eq!(route.active_voice_uuid, COMMERCIAL_NARRATOR_UUID);
    assert_eq!(route.resolution_digest_hex.len(), 16);

    // Manifest audit flags Commercial violations clearly.
    let manifest = VoiceCatalogManifest {
        schema_version: 1,
        entries: vec![flagged],
    };
    let comm_audit = audit_catalog(&manifest, DistributionProfile::Commercial);
    assert!(!comm_audit.ok);
    assert_eq!(comm_audit.blocked_for_commercial_speakers, vec!["stelle"]);
    let nc_audit = audit_catalog(&manifest, DistributionProfile::NonCommercial);
    assert!(nc_audit.ok);
}

#[test]
fn harvest_urls_keep_static_allowlisted_hosts_and_guard_inputs() {
    let allowed_hosts = [
        "honkai-star-rail.fandom.com",
        "genshin-impact.fandom.com",
        "zenless-zone-zero.fandom.com",
        "wutheringwaves.fandom.com",
    ];
    let descriptors = all_source_descriptors();
    assert_eq!(descriptors.len(), 4);
    for (desc, host) in descriptors.iter().zip(allowed_hosts) {
        assert_eq!(desc.host, host);
        assert_eq!(desc.api_endpoint, format!("https://{host}/api.php"));
        assert!(!desc.api_endpoint.contains('@'));
    }

    // Attempted userinfo '@' and loopback/private IP injection in character name
    // is percent-encoded inside the query parameter; URL authority never changes.
    let hsr = source_descriptor(WikiFranchise::HonkaiStarRail);
    for tricky in [
        "127.0.0.1@evil.com",
        "http://169.254.169.254/latest/meta-data",
        "10.0.0.1:8080/admin?x=1#frag",
    ] {
        let url = build_harvest_url(&hsr, tricky, "{character}/Voice-Overs")
            .expect("encoded into query param");
        assert!(url.starts_with("https://honkai-star-rail.fandom.com/api.php?"));
        let authority = url
            .strip_prefix("https://")
            .expect("https scheme")
            .split('/')
            .next()
            .expect("authority");
        assert_eq!(authority, "honkai-star-rail.fandom.com");
        assert!(!authority.contains('@'));
        assert!(!url.split("page=").nth(1).expect("page query").contains('@'));
    }

    // Offline default, rate-limit floor, empty/oversized caps, traversal, control chars.
    assert!(matches!(
        plan_harvest(
            &HarvestPolicy::default(),
            &[WikiFranchise::HonkaiStarRail],
            "Stelle"
        ),
        Err(VoiceCatalogError::OfflinePolicyRejected)
    ));
    assert!(matches!(
        plan_harvest(
            &HarvestPolicy::online_with_delay(MIN_POLITE_DELAY_MS - 1, 10),
            &[WikiFranchise::HonkaiStarRail],
            "Stelle",
        ),
        Err(VoiceCatalogError::RateLimitTooLow { .. })
    ));
    assert!(matches!(
        plan_harvest(
            &HarvestPolicy::online_with_delay(MIN_POLITE_DELAY_MS, 0),
            &[WikiFranchise::HonkaiStarRail],
            "Stelle",
        ),
        Err(VoiceCatalogError::InvalidMaxPerChar { .. })
    ));
    assert!(matches!(
        plan_harvest(
            &HarvestPolicy::online_with_delay(MIN_POLITE_DELAY_MS, MAX_PER_CHAR_LIMIT + 1),
            &[WikiFranchise::HonkaiStarRail],
            "Stelle",
        ),
        Err(VoiceCatalogError::InvalidMaxPerChar { .. })
    ));
    let online = HarvestPolicy::online_with_delay(MIN_POLITE_DELAY_MS, 8);
    assert!(plan_harvest(&online, &[WikiFranchise::HonkaiStarRail], "../secret").is_err());
    assert!(plan_harvest(&online, &[WikiFranchise::HonkaiStarRail], "Stelle\nX").is_err());

    // Media path option-injection and control-char guards.
    let spec = NormalizationSpec::default();
    assert!(matches!(
        build_ffmpeg_command("-rf", "out.wav", &spec),
        Err(VoiceCatalogError::InvalidMediaPath { .. })
    ));
    assert!(matches!(
        build_ffmpeg_command("in.ogg", "out\0.wav", &spec),
        Err(VoiceCatalogError::InvalidMediaPath { .. })
    ));
}

#[test]
fn digest_sha_deduplication_and_resolution_digests_are_deterministic() {
    let payload_a = b"astral-express-voice-line";
    let payload_b = b"astral-express-voice-line";
    let payload_c = b"belobog-voice-line";

    let digest_a = sha256_hex(payload_a);
    let digest_b = sha256_hex(payload_b);
    let digest_c = sha256_hex(payload_c);
    assert!(is_valid_sha256_hex(&digest_a));
    assert_eq!(digest_a, digest_b);
    assert_ne!(digest_a, digest_c);
    assert!(!is_valid_sha256_hex("deadbeef"));

    let (unique, dupes) =
        deduplicate_byte_payloads(&[("c1", payload_a), ("c2", payload_c), ("c3", payload_b)]);
    assert_eq!(unique.len(), 2);
    assert_eq!(dupes.len(), 1);
    assert_eq!(dupes[0].sha256_hex, digest_a);
    assert_eq!(dupes[0].occurrences, vec!["c1", "c3"]);

    let entry = sample_ogg_entry(true, COMMERCIAL_NARRATOR_UUID, "Dry alto delivery.");
    let norm = normalize_licensed_voice_entry(&entry, 1);
    let r1 = resolve_licensed_voice_route(&norm, DistributionProfile::Commercial);
    let r2 = resolve_licensed_voice_route(&norm, DistributionProfile::Commercial);
    assert_eq!(r1.resolution_digest_hex, r2.resolution_digest_hex);
    assert_eq!(r1, r2);
}
