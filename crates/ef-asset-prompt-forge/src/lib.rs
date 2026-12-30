#![forbid(unsafe_code)]
//! Pure-Rust clean-room replacement asset prompt forge.
//!
//! Manages the `TemporaryMirror -> GeneratedCandidate -> CleanRoomFinal` asset
//! replacement lifecycle, blends five trademark-free aesthetic style pillars,
//! emits deterministic JSON and Markdown prompt packs across six asset domains,
//! and enforces a built-in trademark/spoiler clean-room linter.

pub mod catalog;
pub mod commercial_replacement_pack;
pub mod commercial_replacement_parity_audit;
pub mod generator;
pub mod hsr_card_art_pipeline;
pub mod lifecycle;
pub mod pack_v1;
pub mod pack_v2;
pub mod style_fusion;

pub use catalog::{
    starter_briefs_by_domain, starter_lifecycle_registry, starter_replacement_briefs,
};
pub use commercial_replacement_pack::{
    CommercialReplacementEntry, CommercialReplacementFlags, CommercialReplacementPack,
    MAX_REPLACEMENT_PROMPT_CHARS, ReplacementAssetCategory, ReplacementPackError, bounded_char_len,
    build_commercial_replacement_pack, is_entry_commercial_permitted,
    verify_commercial_replacement_pack,
};
pub use commercial_replacement_parity_audit::{
    ClassParitySummary, CommercialParityAuditReport, CommercialParityError,
    MAX_PARITY_PROMPT_BYTES, PARITY_AUDIT_KANI_HARNESS_COUNT, PARITY_COVERAGE_FULL_BPS,
    ParityAssetClass, PlaceholderParityRecord, audit_commercial_replacement_parity,
    compute_coverage_bps_pure, is_commercial_parity_ready_pure, validate_printable_ascii_prompt,
};
pub use generator::{
    BoneChainSpec, COMMERCIAL_NARRATOR_FALLBACK_UUID, CardArtPromptSpec, CharacterRigPromptSpec,
    DomainPromptSpec, EmittedPromptPack, EnvironmentArenaPromptSpec, GarmentMaterialSpec,
    GeneratorError, LintReport, LintViolation, MusicStemPromptSpec, PROMPT_PACK_SCHEMA_VERSION,
    ReplacementBrief, StemLayerSpec, VoiceDesignPromptSpec, compute_pack_digest,
    generate_prompt_pack, lint_prompt_pack, lint_text_clean_room, render_prompt_pack_json,
    render_prompt_pack_markdown, sha256_hex,
};
pub use hsr_card_art_pipeline::{
    CardArtReferenceInput, CosmicPathMotif, DEFAULT_COMPOSITION_PRESERVATION_STRENGTH,
    HSR_AI_GENERATED_ORIGIN_TAG, HSR_CARD_ART_PLAN_SCHEMA_VERSION, HsrCardArtBatchPlan,
    HsrCardArtForgeError, HsrCardArtRegenJob, ManaColorTag, RegisteredHsrArtRecord,
    cosmic_motif_for_color, plan_hsr_card_art_batch, plan_hsr_card_art_regen_job,
};
pub use lifecycle::{
    AssetDomain, AssetLifecycleRecord, AssetLifecycleRegistry, AssetOriginState,
    BlockingAssetEntry, BuildDistributionMode, DomainReadinessCount, LifecycleError,
    ReleaseGateEvaluation, SwapReadinessReport, is_valid_sha256_hex,
};
pub use pack_v1::{
    WAVE1_DOMAIN_COUNTS, WAVE1_PACK_BRIEF_COUNT, WAVE1_PACK_ID, build_wave1_pack_markdown,
    compute_wave1_pack_digest, generate_wave1_prompt_packs, render_wave1_pack_markdown,
    wave1_briefs_by_domain, wave1_lifecycle_registry, wave1_replacement_briefs,
};
pub use pack_v2::{
    AdaptiveAudioSfxBrief, AudioBriefKind, HairGroomAtlasPrompt, IntaglioMotifKind,
    IntaglioReliefPrompt, KineticMenuUiPlatePrompt, KineticThemeArchetype,
    PACK_V2_AUDIO_BRIEF_COUNT, PACK_V2_EXPECTED_COUNTS, PACK_V2_HAIR_COUNT, PACK_V2_ID,
    PACK_V2_INTAGLIO_BUST_COUNT, PACK_V2_INTAGLIO_COUNT, PACK_V2_INTAGLIO_CREST_COUNT,
    PACK_V2_SCHEMA_VERSION, PACK_V2_TOTAL_COUNT, PACK_V2_UI_PLATE_COUNT, PackV2Counts, PackV2Error,
    PackV2ValidationReport, PackV2ValidationViolation, PromptPackV2, PromptV2Category,
    build_prompt_pack_v2, compute_prompt_pack_v2_digests, fnv1a_64_hex, render_prompt_pack_v2_json,
    render_prompt_pack_v2_markdown, validate_prompt_pack_v2,
};
pub use style_fusion::{
    BlendedStyleProfile, NormalizedStyleWeights, PillarContribution, StyleFusionEngine,
    StyleFusionError, StylePillar, StyleWeights,
};
