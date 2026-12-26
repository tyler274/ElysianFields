//! Live RTX 4090 path-traced tabletop and sheer/fishnet hosiery optics II compute pipelines (Scenes 9 and 10).

#![forbid(unsafe_code)]

pub mod error;
pub mod gpu_ctx;
pub mod report;
pub mod scene10_hosiery_ii;
pub mod scene9_tabletop;

pub use error::{MAX_PATHTRACE_DIMENSION, PathtraceTabletopError};
pub use gpu_ctx::{
    ARENA_ALIGNMENT_BYTES, GpuAdapterSummary, GpuContextHandle, GpuInitMode, LiveGpuContext,
    PathtraceBackendKind, init_gpu_context, validate_capture_dims, workgroup_dispatch_2d,
};
pub use report::{
    GpuPathtraceTabletopReport, run_gpu_pathtrace_tabletop_showcase,
    run_gpu_pathtrace_tabletop_showcase_json, run_gpu_pathtrace_tabletop_showcase_with_mode,
};
pub use scene9_tabletop::{
    SCENE9_DEFAULT_SIZE, SCENE9_ENTRY_POINT, SCENE9_MIN_PSNR_DB, Scene9TabletopResult,
    TABLETOP_UNIFORM_BYTES, TabletopPathtraceUniforms, render_scene9_cpu_reference,
    run_scene9_tabletop,
};
pub use scene10_hosiery_ii::{
    HOSIERY_II_UNIFORM_BYTES, HosieryOpticsIIUniforms, SCENE10_DEFAULT_SIZE, SCENE10_ENTRY_POINT,
    SCENE10_MIN_PSNR_DB, Scene10HosieryIIResult, render_scene10_cpu_reference,
    run_scene10_hosiery_ii,
};
