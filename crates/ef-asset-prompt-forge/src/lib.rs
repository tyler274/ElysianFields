#![forbid(unsafe_code)]
//! Pure-Rust clean-room replacement asset prompt forge.
//!
//! Manages the `TemporaryMirror -> GeneratedCandidate -> CleanRoomFinal` asset
//! replacement lifecycle, blends five trademark-free aesthetic style pillars,
//! emits deterministic JSON and Markdown prompt packs across six asset domains,
//! and enforces a built-in trademark/spoiler clean-room linter.

pub mod catalog;
pub mod generator;
pub mod lifecycle;
pub mod style_fusion;

pub use catalog::{
    starter_briefs_by_domain, starter_lifecycle_registry, starter_replacement_briefs,
};
pub use generator::{
    BoneChainSpec, COMMERCIAL_NARRATOR_FALLBACK_UUID, CardArtPromptSpec, CharacterRigPromptSpec,
    DomainPromptSpec, EmittedPromptPack, EnvironmentArenaPromptSpec, GarmentMaterialSpec,
    GeneratorError, LintReport, LintViolation, MusicStemPromptSpec, PROMPT_PACK_SCHEMA_VERSION,
    ReplacementBrief, StemLayerSpec, VoiceDesignPromptSpec, compute_pack_digest,
    generate_prompt_pack, lint_prompt_pack, lint_text_clean_room, render_prompt_pack_json,
    render_prompt_pack_markdown, sha256_hex,
};
pub use lifecycle::{
    AssetDomain, AssetLifecycleRecord, AssetLifecycleRegistry, AssetOriginState,
    BlockingAssetEntry, BuildDistributionMode, DomainReadinessCount, LifecycleError,
    ReleaseGateEvaluation, SwapReadinessReport, is_valid_sha256_hex,
};
pub use style_fusion::{
    BlendedStyleProfile, NormalizedStyleWeights, PillarContribution, StyleFusionEngine,
    StyleFusionError, StylePillar, StyleWeights,
};
