//! Dual-format HSR-MD compiler turning `@dir` cues, OmniVoice tags, and boss phase markers
//! into deterministic Stage3D timelines with strict Chapter-Indexed Spoiler Firewall checks.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, deterministic, `serde`-serializable, and `wasm32`-clean.

#![forbid(unsafe_code)]

pub mod act_scene_cue_and_line_bounds;
pub mod compile;
pub mod error;
pub mod parser;
pub mod report;
pub mod spoiler;

pub use act_scene_cue_and_line_bounds::{
    MAX_DIALOGUE_LINE_BYTES, MAX_MAIN_BOOK_ACTS, MAX_SCENES_PER_ACT, MIN_ACT_COUNT,
    NOVELLA_EXACT_ACTS, STAGE_BOUNDS_KANI_HARNESS_COUNT, StageCueBoundsError, StageCueCursor,
    StageGranularity, clamp_act_count_pure, effective_dialogue_max_bytes_pure,
    is_cue_strictly_after_pure, validate_act_count_pure, validate_cue_order_step_pure,
    validate_dialogue_line, validate_dialogue_line_bytes_pure,
};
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
