//! Dual-format HSR-MD compiler turning `@dir` cues, OmniVoice tags, and boss phase markers
//! into deterministic Stage3D timelines with strict Chapter-Indexed Spoiler Firewall checks.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, deterministic, `serde`-serializable, and `wasm32`-clean.

#![forbid(unsafe_code)]

pub mod compile;
pub mod error;
pub mod parser;
pub mod report;
pub mod spoiler;

pub use compile::{
    CompiledBossTransitionCue, CompiledHsrmdStage, CompiledStagePreset, HsrmdCompileOptions,
    compile_document_to_stage, compile_hsrmd_to_stage, infer_world_album, lighting_preset_for_mood,
};
pub use error::HsrmdCompilerError;
pub use parser::{
    CANONICAL_OMNIVOICE_TAGS, FRAME_NARRATOR_PERSONA, FRAME_NARRATOR_SPEAKER,
    FRAME_NARRATOR_VOICE_ID, HsrmdBossPhaseMarker, HsrmdDirectionCue, HsrmdDocument,
    HsrmdFrontmatter, HsrmdScene, HsrmdSoundDirective, HsrmdTurn, OmniVoiceTag, OmniVoiceTagKind,
    STAGE_PERFORMANCE_TAGS, parse_hsrmd,
};
pub use report::{
    HsrmdStageCompilerReport, run_hsrmd_stage_compiler_showcase,
    run_hsrmd_stage_compiler_showcase_json, showcase_hsrmd_script,
};
pub use spoiler::{
    EARLY_FIREWALL_MAX_BOOK_ORDINAL, LATE_V4_FORBIDDEN_ALIAS_HASH, SpoilerScanReport,
    audit_compiled_act_spoiler_firewall, audit_document_spoiler_firewall,
    classify_volume_book_ordinal, contains_restricted_alias, is_early_spoiler_firewalled_volume,
};
