//! Offline Bevy `0.20.1` native WESL resolver, conditional feature translator,
//! `constants::` injector, and `naga 30.0.2` validation pipeline.
//!
//! Designed to stay `#![forbid(unsafe_code)]`, `wasm32`-clean (zero runtime filesystem
//! access), and dependency-free beyond existing workspace crates (`naga`, `serde`,
//! `thiserror`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::reflector::{
    ReflectedBinding, ShaderLabError, ShaderValidationReport, validate_and_reflect_wgsl,
};

/// Embedded WESL source for shared pure-math helpers.
pub const WESL_COMMON_MATH: &str = include_str!("../assets/shaders/wesl/common_math.wesl");

/// Embedded WESL source for anisotropic microcylinder sheen and Solari bounce gating.
pub const WESL_PBR_SHEEN: &str = include_str!("../assets/shaders/wesl/pbr_sheen.wesl");

/// Embedded WESL source for the tabletop iridescent foil card shader.
pub const WESL_CARD_FOIL_TABLETOP: &str =
    include_str!("../assets/shaders/wesl/card_foil_tabletop.wesl");

/// Embedded WESL source for the GPU-resident sub-ECS swarm step compute shader.
pub const WESL_GPU_ECS_SWARM_STEP: &str =
    include_str!("../assets/shaders/wesl/gpu_ecs_swarm_step.wesl");

/// Embedded WESL source for the anisotropic hosiery and diamond fishnet shader.
pub const WESL_HOSIERY_ANISOTROPIC: &str =
    include_str!("../../ef-cloth-hair-sim/assets/shaders/hosiery_anisotropic.wesl");

/// Embedded WESL source for the holographic avatar summon shader.
pub const WESL_HOLOGRAM_AVATAR: &str =
    include_str!("../../ef-vfx-summon/assets/shaders/hologram_avatar.wesl");

/// Canonical identifiers for all six Bevy `0.20.1` native `.wesl` shader modules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WeslModuleId {
    /// Shared arithmetic, Fresnel, GGX, iridescence, and lattice helpers.
    CommonMath,
    /// Anisotropic microcylinder sheen and Solari grazing-bounce helpers.
    PbrSheen,
    /// Holographic foil tabletop card graphics shader (`vs_main`, `fs_main`).
    CardFoilTabletop,
    /// GPU-resident sub-ECS swarm step compute shader (`cs_gpu_ecs_swarm_step`).
    GpuEcsSwarmStep,
    /// Strain-coupled anisotropic hosiery and fishnet graphics shader (`vs_main`, `fs_main`).
    HosieryAnisotropic,
    /// Holographic avatar summon graphics shader (`vs_main`, `fs_main`).
    HologramAvatar,
}

impl WeslModuleId {
    /// All six registered WESL modules in deterministic dependency order.
    pub const ALL: [Self; 6] = [
        Self::CommonMath,
        Self::PbrSheen,
        Self::CardFoilTabletop,
        Self::GpuEcsSwarmStep,
        Self::HosieryAnisotropic,
        Self::HologramAvatar,
    ];

    /// The four runnable entry-point WESL shaders validated through `naga`.
    pub const ENTRY_SHADERS: [Self; 4] = [
        Self::CardFoilTabletop,
        Self::GpuEcsSwarmStep,
        Self::HosieryAnisotropic,
        Self::HologramAvatar,
    ];

    /// Canonical WESL import path used in `import ...;` statements.
    #[must_use]
    pub const fn module_path(self) -> &'static str {
        match self {
            Self::CommonMath => "package::common_math",
            Self::PbrSheen => "package::pbr_sheen",
            Self::CardFoilTabletop => "package::card_foil_tabletop",
            Self::GpuEcsSwarmStep => "package::gpu_ecs_swarm_step",
            Self::HosieryAnisotropic => "package::hosiery_anisotropic",
            Self::HologramAvatar => "package::hologram_avatar",
        }
    }

    /// Workspace-relative file path for diagnostics and documentation.
    #[must_use]
    pub const fn file_path(self) -> &'static str {
        match self {
            Self::CommonMath => "crates/ef-shader-lab/assets/shaders/wesl/common_math.wesl",
            Self::PbrSheen => "crates/ef-shader-lab/assets/shaders/wesl/pbr_sheen.wesl",
            Self::CardFoilTabletop => {
                "crates/ef-shader-lab/assets/shaders/wesl/card_foil_tabletop.wesl"
            }
            Self::GpuEcsSwarmStep => {
                "crates/ef-shader-lab/assets/shaders/wesl/gpu_ecs_swarm_step.wesl"
            }
            Self::HosieryAnisotropic => {
                "crates/ef-cloth-hair-sim/assets/shaders/hosiery_anisotropic.wesl"
            }
            Self::HologramAvatar => "crates/ef-vfx-summon/assets/shaders/hologram_avatar.wesl",
        }
    }

    /// Embedded raw WESL source text.
    #[must_use]
    pub const fn source(self) -> &'static str {
        match self {
            Self::CommonMath => WESL_COMMON_MATH,
            Self::PbrSheen => WESL_PBR_SHEEN,
            Self::CardFoilTabletop => WESL_CARD_FOIL_TABLETOP,
            Self::GpuEcsSwarmStep => WESL_GPU_ECS_SWARM_STEP,
            Self::HosieryAnisotropic => WESL_HOSIERY_ANISOTROPIC,
            Self::HologramAvatar => WESL_HOLOGRAM_AVATAR,
        }
    }

    /// Returns `true` when this module defines pipeline entry points.
    #[must_use]
    pub const fn is_entry_module(self) -> bool {
        matches!(
            self,
            Self::CardFoilTabletop
                | Self::GpuEcsSwarmStep
                | Self::HosieryAnisotropic
                | Self::HologramAvatar
        )
    }

    /// Look up a built-in module by its canonical `package::...` path.
    #[must_use]
    pub fn from_module_path(path: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|id| id.module_path() == path)
    }
}

/// Compile-time WESL `@if(...)` feature flags controlling shader permutations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct WeslFeatureFlags {
    /// Enables live Solari lighting/rim bounce coupling (`SOLARI_LIVE`).
    pub solari_live: bool,
    /// Enables full anisotropic microcylinder sheen and knot bulge normal offset (`HOSIERY_ANISO`).
    pub hosiery_aniso: bool,
    /// Freezes high-frequency shader motion/flicker for accessibility (`REDUCED_MOTION`).
    pub reduced_motion: bool,
}

impl WeslFeatureFlags {
    /// Exhaustive list of all `2^3 = 8` feature-flag permutations.
    #[must_use]
    pub const fn all_permutations() -> [Self; 8] {
        [
            Self {
                solari_live: false,
                hosiery_aniso: false,
                reduced_motion: false,
            },
            Self {
                solari_live: true,
                hosiery_aniso: false,
                reduced_motion: false,
            },
            Self {
                solari_live: false,
                hosiery_aniso: true,
                reduced_motion: false,
            },
            Self {
                solari_live: true,
                hosiery_aniso: true,
                reduced_motion: false,
            },
            Self {
                solari_live: false,
                hosiery_aniso: false,
                reduced_motion: true,
            },
            Self {
                solari_live: true,
                hosiery_aniso: false,
                reduced_motion: true,
            },
            Self {
                solari_live: false,
                hosiery_aniso: true,
                reduced_motion: true,
            },
            Self {
                solari_live: true,
                hosiery_aniso: true,
                reduced_motion: true,
            },
        ]
    }

    /// Resolve a canonical WESL feature flag identifier.
    #[must_use]
    pub fn get(self, name: &str) -> Option<bool> {
        match name {
            "SOLARI_LIVE" => Some(self.solari_live),
            "HOSIERY_ANISO" => Some(self.hosiery_aniso),
            "REDUCED_MOTION" => Some(self.reduced_motion),
            _ => None,
        }
    }

    /// Deterministic compact permutation label suitable for diagnostics and caching.
    #[must_use]
    pub fn label(self) -> String {
        format!(
            "solari={}_aniso={}_reduced={}",
            u8::from(self.solari_live),
            u8::from(self.hosiery_aniso),
            u8::from(self.reduced_motion),
        )
    }
}

/// Deterministic compilation options feeding the offline WESL resolver.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeslCompileOptions {
    /// Core feature flags evaluated by `@if(...)` directives.
    pub features: WeslFeatureFlags,
    /// Optional extra custom feature flags for extensibility and unit testing.
    pub extra_flags: BTreeMap<String, bool>,
    /// Key-value map supplying `constants::NAME` compile-time shader constants.
    pub constants: BTreeMap<String, String>,
}

impl Default for WeslCompileOptions {
    fn default() -> Self {
        Self::with_features(WeslFeatureFlags::default())
    }
}

impl WeslCompileOptions {
    /// Construct compilation options using canonical default constants and the given flags.
    #[must_use]
    pub fn with_features(features: WeslFeatureFlags) -> Self {
        Self {
            features,
            extra_flags: BTreeMap::new(),
            constants: Self::default_constants(),
        }
    }

    /// Canonical `constants::...` values shared across the WESL shader suite.
    #[must_use]
    pub fn default_constants() -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        map.insert("MATH_PI".to_owned(), "3.1415926".to_owned());
        map.insert("MATH_TAU".to_owned(), "6.2831853".to_owned());
        map.insert("INV_SQRT2".to_owned(), "0.70710678".to_owned());
        map.insert("EPSILON_DENOM".to_owned(), "0.0001".to_owned());
        map.insert("SHEEN_EXPONENT_SCALE".to_owned(), "3.0".to_owned());
        map.insert("SOLARI_BOUNCE_GAIN".to_owned(), "1.18".to_owned());
        map.insert("KNOT_BULGE_OFFSET_SCALE".to_owned(), "0.22".to_owned());
        map.insert("FOIL_GRATING_FREQ_X".to_owned(), "180.0".to_owned());
        map.insert("FOIL_GRATING_FREQ_Y".to_owned(), "120.0".to_owned());
        map.insert("FOIL_DEFAULT_F0".to_owned(), "0.04".to_owned());
        map.insert("SWARM_WORKGROUP_X".to_owned(), "64".to_owned());
        map.insert("REDUCED_MOTION_SPEED_SCALE".to_owned(), "0.35".to_owned());
        map.insert("HOLOGRAM_SCANLINE_SPEED".to_owned(), "10.0".to_owned());
        map.insert("HOLOGRAM_SHIMMER_FREQ".to_owned(), "32.0".to_owned());
        map.insert("HOLOGRAM_SOLARI_RIM_BOOST".to_owned(), "1.85".to_owned());
        map
    }

    fn resolve_flag(&self, name: &str) -> Option<bool> {
        self.extra_flags
            .get(name)
            .copied()
            .or_else(|| self.features.get(name))
    }
}

/// Typed errors emitted by the offline WESL hygiene checker, resolver, or `naga` validator.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WeslError {
    /// Forbidden legacy preprocessor directive encountered in a `.wesl` file.
    #[error("legacy directive '{directive}' forbidden in WESL module '{module}' at line {line}")]
    LegacyDirective {
        /// Module identifier.
        module: String,
        /// 1-indexed line number.
        line: usize,
        /// Offending token or directive prefix.
        directive: String,
    },
    /// An `import` statement appeared after a shader declaration or attribute.
    #[error("import statement must precede declarations in WESL module '{module}' at line {line}")]
    ImportOrdering {
        /// Module identifier.
        module: String,
        /// 1-indexed line number.
        line: usize,
    },
    /// Malformed WESL `import` or `@if` syntax.
    #[error("WESL syntax error in '{module}' at line {line}: {message}")]
    Syntax {
        /// Module identifier.
        module: String,
        /// 1-indexed line number.
        line: usize,
        /// Human-readable error detail.
        message: String,
    },
    /// Referenced module path was not found in the registered package graph.
    #[error("unknown WESL module '{target}' imported by '{importer}'")]
    UnknownModule {
        /// Importing module path.
        importer: String,
        /// Missing module path.
        target: String,
    },
    /// Circular module import detected during topological resolution.
    #[error("cyclic WESL import detected: {cycle}")]
    CyclicImport {
        /// Formatted cycle path.
        cycle: String,
    },
    /// Explicitly imported symbol does not exist in the resolved dependency module.
    #[error("missing symbol '{symbol}' in WESL module '{target_module}' imported by '{importer}'")]
    MissingSymbol {
        /// Importing module path.
        importer: String,
        /// Target dependency module path.
        target_module: String,
        /// Missing symbol identifier.
        symbol: String,
    },
    /// An `@if(...)` condition referenced an unregistered feature flag.
    #[error("unknown WESL feature flag '{flag}' referenced in '{module}'")]
    UnknownFeatureFlag {
        /// Module identifier.
        module: String,
        /// Unknown flag identifier.
        flag: String,
    },
    /// A `constants::NAME` reference had no entry in [`WeslCompileOptions::constants`].
    #[error("unknown WESL constant 'constants::{name}' referenced in '{module}'")]
    UnknownConstant {
        /// Module identifier.
        module: String,
        /// Missing constant name.
        name: String,
    },
    /// Unresolved WESL syntax survived lowering before `naga` parsing.
    #[error("unresolved WESL token '{token}' survived lowering of '{module}'")]
    UnresolvedToken {
        /// Root module identifier.
        module: String,
        /// Surviving token snippet.
        token: String,
    },
    /// Downstream `naga 30.0.2` parsing, validation, or backend cross-compilation failure.
    #[error(transparent)]
    Naga(#[from] ShaderLabError),
}

/// Output produced by compiling and validating one WESL entry module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeslCompiledShader {
    /// Compiled entry module identifier.
    pub module_id: WeslModuleId,
    /// Feature-flag permutation used for compilation.
    pub features: WeslFeatureFlags,
    /// Flattened dependency modules emitted in topological order.
    pub resolved_modules: Vec<String>,
    /// Final resolved WGSL source handed to `naga`.
    pub wgsl_source: String,
    /// Strict `naga 30.0.2` validation, reflection, and multi-backend report.
    pub validation_report: ShaderValidationReport,
}

/// Validation summary for a single `(module, feature permutation)` pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeslPermutationReport {
    /// Entry module identifier.
    pub module_id: WeslModuleId,
    /// Feature flags applied for this permutation.
    pub features: WeslFeatureFlags,
    /// Compact label combining module and feature flags.
    pub label: String,
    /// Flattened dependency module paths.
    pub resolved_modules: Vec<String>,
    /// Entry-point function names.
    pub entry_points: Vec<String>,
    /// Reflected resource bindings.
    pub bindings: Vec<ReflectedBinding>,
    /// Emitted WGSL byte count.
    pub wgsl_out_bytes: usize,
    /// Emitted SPIR-V word count.
    pub spirv_words: usize,
    /// Emitted MSL byte count.
    pub msl_out_bytes: usize,
    /// Deterministic shader digest.
    pub digest: u64,
}

/// Consolidated validation report spanning all entry modules across all 8 `@if` permutations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeslSuiteReport {
    /// Total WESL modules registered (library + entry modules).
    pub total_modules: usize,
    /// Number of entry-point shaders validated.
    pub entry_modules: usize,
    /// Total `(entry module x feature permutation)` compilations checked.
    pub permutations_checked: usize,
    /// `true` when every hygiene check and `naga` validation succeeded.
    pub all_valid: bool,
    /// Ordered per-permutation validation reports.
    pub reports: Vec<WeslPermutationReport>,
    /// Deterministic FNV-1a 64-bit suite digest.
    pub suite_digest: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedImport {
    module_path: String,
    symbols: Vec<String>,
}

const LEGACY_PREFIXES: [&str; 6] = [
    "#import",
    "#ifdef",
    "#ifndef",
    "#else",
    "#endif",
    "#define_import_path",
];

fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

/// Strip `//` and nested `/* ... */` comments while preserving newlines for line diagnostics.
fn strip_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let bytes = source.as_bytes();
    let mut i = 0usize;
    let mut block_depth = 0usize;
    let mut in_line_comment = false;

    while i < bytes.len() {
        let b = bytes[i];
        let next = bytes.get(i + 1).copied();

        if in_line_comment {
            if b == b'\n' {
                in_line_comment = false;
                out.push('\n');
            }
            i += 1;
            continue;
        }

        if block_depth > 0 {
            if b == b'/' && next == Some(b'*') {
                block_depth += 1;
                i += 2;
                continue;
            }
            if b == b'*' && next == Some(b'/') {
                block_depth -= 1;
                i += 2;
                continue;
            }
            if b == b'\n' {
                out.push('\n');
            }
            i += 1;
            continue;
        }

        if b == b'/' && next == Some(b'/') {
            in_line_comment = true;
            i += 2;
            continue;
        }
        if b == b'/' && next == Some(b'*') {
            block_depth = 1;
            i += 2;
            continue;
        }

        out.push(source[i..].chars().next().unwrap_or(' '));
        let ch_len = source[i..].chars().next().map_or(1, char::len_utf8);
        i += ch_len;
    }

    out
}

/// Verify that a WESL source contains zero legacy preprocessor directives or `#{...}`
/// tokens and places all `import ...;` statements before declarations.
pub fn verify_wesl_syntax_hygiene(module_name: &str, source: &str) -> Result<(), WeslError> {
    let stripped = strip_comments(source);
    let mut seen_declaration = false;
    let mut in_multiline_import = false;

    for (idx, raw_line) in stripped.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }

        for prefix in LEGACY_PREFIXES {
            if trimmed.starts_with(prefix) {
                return Err(WeslError::LegacyDirective {
                    module: module_name.to_owned(),
                    line: line_no,
                    directive: prefix.to_owned(),
                });
            }
        }
        if trimmed.contains("#{") {
            return Err(WeslError::LegacyDirective {
                module: module_name.to_owned(),
                line: line_no,
                directive: "#{...}".to_owned(),
            });
        }

        if in_multiline_import {
            if trimmed.ends_with(';') {
                in_multiline_import = false;
            }
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("import")
            && rest.starts_with(char::is_whitespace)
        {
            if seen_declaration {
                return Err(WeslError::ImportOrdering {
                    module: module_name.to_owned(),
                    line: line_no,
                });
            }
            if !trimmed.ends_with(';') {
                if rest.contains('{') && !rest.contains('}') {
                    in_multiline_import = true;
                } else {
                    return Err(WeslError::Syntax {
                        module: module_name.to_owned(),
                        line: line_no,
                        message: "import statement must end with ';'".to_owned(),
                    });
                }
            }
            continue;
        }

        seen_declaration = true;
    }

    if in_multiline_import {
        return Err(WeslError::Syntax {
            module: module_name.to_owned(),
            line: stripped.lines().count().max(1),
            message: "unterminated multiline import statement".to_owned(),
        });
    }

    Ok(())
}

/// Maximum recursion depth for WESL boolean expressions, nested `@if` blocks, and imports.
const MAX_WESL_NESTING_DEPTH: usize = 64;

fn parse_import_statement(
    module_name: &str,
    line_no: usize,
    stmt: &str,
) -> Result<ParsedImport, WeslError> {
    let body = stmt
        .trim()
        .strip_prefix("import")
        .and_then(|s| s.strip_suffix(';'))
        .map(str::trim)
        .ok_or_else(|| WeslError::Syntax {
            module: module_name.to_owned(),
            line: line_no,
            message: format!("invalid import statement '{stmt}'"),
        })?;

    if body.is_empty() {
        return Err(WeslError::Syntax {
            module: module_name.to_owned(),
            line: line_no,
            message: "empty import path".to_owned(),
        });
    }

    if let Some(brace_start) = body.find('{') {
        let brace_end = body.rfind('}').ok_or_else(|| WeslError::Syntax {
            module: module_name.to_owned(),
            line: line_no,
            message: format!("unclosed '{{' in import '{stmt}'"),
        })?;
        if brace_end <= brace_start {
            return Err(WeslError::Syntax {
                module: module_name.to_owned(),
                line: line_no,
                message: format!("misordered '{{' and '}}' in import '{stmt}'"),
            });
        }
        let prefix = body[..brace_start].trim().trim_end_matches("::");
        if prefix.is_empty() {
            return Err(WeslError::Syntax {
                module: module_name.to_owned(),
                line: line_no,
                message: format!("missing module prefix in import '{stmt}'"),
            });
        }
        let inner = &body[brace_start + 1..brace_end];
        let mut symbols = Vec::new();
        for item in inner.split(',') {
            let trimmed = item.trim();
            if trimmed.is_empty() {
                continue;
            }
            let sym = trimmed.split_whitespace().next().unwrap_or(trimmed).trim();
            if sym.is_empty() || !sym.chars().all(is_ident_char) {
                return Err(WeslError::Syntax {
                    module: module_name.to_owned(),
                    line: line_no,
                    message: format!("invalid imported symbol '{trimmed}'"),
                });
            }
            symbols.push(sym.to_owned());
        }
        if symbols.is_empty() {
            return Err(WeslError::Syntax {
                module: module_name.to_owned(),
                line: line_no,
                message: format!("empty import list in '{stmt}'"),
            });
        }
        return Ok(ParsedImport {
            module_path: normalize_module_path(prefix),
            symbols,
        });
    }

    let path_only = body.split_whitespace().next().unwrap_or(body);
    let segments: Vec<&str> = path_only.split("::").collect();
    if segments
        .iter()
        .any(|s| s.is_empty() || !s.chars().all(is_ident_char))
    {
        return Err(WeslError::Syntax {
            module: module_name.to_owned(),
            line: line_no,
            message: format!("invalid module path '{path_only}'"),
        });
    }

    if segments.first() == Some(&"constants") && segments.len() == 2 {
        return Ok(ParsedImport {
            module_path: "constants".to_owned(),
            symbols: vec![segments[1].to_owned()],
        });
    }

    if segments.len() >= 3 {
        let mod_path = segments[..segments.len() - 1].join("::");
        let sym = segments[segments.len() - 1].to_owned();
        Ok(ParsedImport {
            module_path: normalize_module_path(&mod_path),
            symbols: vec![sym],
        })
    } else {
        Ok(ParsedImport {
            module_path: normalize_module_path(path_only),
            symbols: Vec::new(),
        })
    }
}

fn normalize_module_path(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("super::") {
        format!("package::{rest}")
    } else {
        path.to_owned()
    }
}

fn split_imports_and_body(
    module_name: &str,
    stripped_source: &str,
) -> Result<(Vec<ParsedImport>, String), WeslError> {
    let mut imports = Vec::new();
    let mut body = String::new();
    let mut seen_body = false;
    let mut acc = String::new();
    let mut acc_line = 1usize;

    for (idx, raw_line) in stripped_source.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();

        if !acc.is_empty() {
            acc.push(' ');
            acc.push_str(trimmed);
            if trimmed.ends_with(';') {
                imports.push(parse_import_statement(module_name, acc_line, &acc)?);
                acc.clear();
            }
            continue;
        }

        if !seen_body && trimmed.is_empty() {
            continue;
        }

        if !seen_body
            && let Some(rest) = trimmed.strip_prefix("import")
            && rest.starts_with(char::is_whitespace)
        {
            if trimmed.ends_with(';') {
                imports.push(parse_import_statement(module_name, line_no, trimmed)?);
            } else {
                acc = trimmed.to_owned();
                acc_line = line_no;
            }
            continue;
        }

        seen_body = true;
        body.push_str(raw_line);
        body.push('\n');
    }

    if !acc.is_empty() {
        return Err(WeslError::Syntax {
            module: module_name.to_owned(),
            line: acc_line,
            message: "unterminated import statement".to_owned(),
        });
    }

    Ok((imports, body))
}

struct BoolExprParser<'a> {
    module: &'a str,
    line: usize,
    input: &'a str,
    pos: usize,
    depth: usize,
    options: &'a WeslCompileOptions,
}

impl<'a> BoolExprParser<'a> {
    fn new(module: &'a str, line: usize, input: &'a str, options: &'a WeslCompileOptions) -> Self {
        Self {
            module,
            line,
            input,
            pos: 0,
            depth: 0,
            options,
        }
    }

    fn enter_nested(&mut self) -> Result<(), WeslError> {
        if self.depth >= MAX_WESL_NESTING_DEPTH {
            return Err(WeslError::Syntax {
                module: self.module.to_owned(),
                line: self.line,
                message: format!(
                    "@if expression nesting exceeds limit of {MAX_WESL_NESTING_DEPTH}"
                ),
            });
        }
        self.depth += 1;
        Ok(())
    }

    fn skip_ws(&mut self) {
        while let Some(ch) = self.input[self.pos..].chars().next() {
            if ch.is_whitespace() {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
    }

    fn starts_with(&self, token: &str) -> bool {
        self.input[self.pos..].starts_with(token)
    }

    fn parse(&mut self) -> Result<bool, WeslError> {
        let val = self.parse_or()?;
        self.skip_ws();
        if self.pos != self.input.len() {
            return Err(WeslError::Syntax {
                module: self.module.to_owned(),
                line: self.line,
                message: format!(
                    "unexpected trailing tokens in @if expression: '{}'",
                    &self.input[self.pos..]
                ),
            });
        }
        Ok(val)
    }

    fn parse_or(&mut self) -> Result<bool, WeslError> {
        let mut lhs = self.parse_and()?;
        loop {
            self.skip_ws();
            if self.starts_with("||") {
                self.pos += 2;
                let rhs = self.parse_and()?;
                lhs = lhs || rhs;
            } else {
                break;
            }
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<bool, WeslError> {
        let mut lhs = self.parse_unary()?;
        loop {
            self.skip_ws();
            if self.starts_with("&&") {
                self.pos += 2;
                let rhs = self.parse_unary()?;
                lhs = lhs && rhs;
            } else {
                break;
            }
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<bool, WeslError> {
        self.skip_ws();
        if self.starts_with("!") {
            self.enter_nested()?;
            self.pos += 1;
            let res = self.parse_unary();
            self.depth -= 1;
            return Ok(!res?);
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<bool, WeslError> {
        self.skip_ws();
        if self.starts_with("(") {
            self.enter_nested()?;
            self.pos += 1;
            let val = self.parse_or();
            self.depth -= 1;
            let val = val?;
            self.skip_ws();
            if !self.starts_with(")") {
                return Err(WeslError::Syntax {
                    module: self.module.to_owned(),
                    line: self.line,
                    message: "missing ')' in @if expression".to_owned(),
                });
            }
            self.pos += 1;
            return Ok(val);
        }

        let start = self.pos;
        while let Some(ch) = self.input[self.pos..].chars().next() {
            if is_ident_char(ch) {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(WeslError::Syntax {
                module: self.module.to_owned(),
                line: self.line,
                message: format!("expected flag identifier in @if('{}')", self.input),
            });
        }
        let ident = &self.input[start..self.pos];
        match ident {
            "true" => Ok(true),
            "false" => Ok(false),
            flag => self
                .options
                .resolve_flag(flag)
                .ok_or_else(|| WeslError::UnknownFeatureFlag {
                    module: self.module.to_owned(),
                    flag: flag.to_owned(),
                }),
        }
    }
}

fn line_number_at(text: &str, byte_offset: usize) -> usize {
    text[..byte_offset.min(text.len())]
        .bytes()
        .filter(|&b| b == b'\n')
        .count()
        + 1
}

fn read_balanced_delim(
    module: &str,
    text: &str,
    start: usize,
    open: char,
    close: char,
) -> Result<(usize, usize), WeslError> {
    let bytes = text.as_bytes();
    if bytes.get(start).copied() != Some(open as u8) {
        return Err(WeslError::Syntax {
            module: module.to_owned(),
            line: line_number_at(text, start),
            message: format!("expected '{open}'"),
        });
    }
    let mut depth = 0usize;
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        if b == open as u8 {
            depth += 1;
        } else if b == close as u8 {
            depth -= 1;
            if depth == 0 {
                return Ok((start + 1, i));
            }
        }
        i += 1;
    }
    Err(WeslError::Syntax {
        module: module.to_owned(),
        line: line_number_at(text, start),
        message: format!("unclosed '{open}'"),
    })
}

fn skip_ws_idx(text: &str, mut idx: usize) -> usize {
    while let Some(ch) = text[idx..].chars().next() {
        if ch.is_whitespace() {
            idx += ch.len_utf8();
        } else {
            break;
        }
    }
    idx
}

/// Consume one WGSL item or statement attached to `@if(...)`, `@elif(...)`, or `@else`.
/// Returns `(slice_start, slice_end)` covering the attached item text.
fn read_attached_item(module: &str, text: &str, start: usize) -> Result<(usize, usize), WeslError> {
    let item_start = skip_ws_idx(text, start);
    if item_start >= text.len() {
        return Err(WeslError::Syntax {
            module: module.to_owned(),
            line: line_number_at(text, start),
            message: "expected declaration or statement after conditional attribute".to_owned(),
        });
    }

    if text[item_start..].starts_with('{') {
        let (_inner_s, close_idx) = read_balanced_delim(module, text, item_start, '{', '}')?;
        let mut end = close_idx + 1;
        let after_ws = skip_ws_idx(text, end);
        if text[after_ws..].starts_with(';') {
            end = after_ws + 1;
        }
        return Ok((item_start, end));
    }

    let bytes = text.as_bytes();
    let mut i = item_start;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;

    while i < bytes.len() {
        match bytes[i] {
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            b';' if paren_depth == 0 && bracket_depth == 0 => {
                return Ok((item_start, i + 1));
            }
            b'{' if paren_depth == 0 && bracket_depth == 0 => {
                let (_inner_s, close_idx) = read_balanced_delim(module, text, i, '{', '}')?;
                let mut end = close_idx + 1;
                let after_ws = skip_ws_idx(text, end);
                if text[after_ws..].starts_with(';') {
                    end = after_ws + 1;
                }
                return Ok((item_start, end));
            }
            _ => {}
        }
        i += 1;
    }

    Err(WeslError::Syntax {
        module: module.to_owned(),
        line: line_number_at(text, item_start),
        message: "unterminated item following conditional attribute".to_owned(),
    })
}

fn match_directive_keyword(text: &str, idx: usize, kw: &str) -> bool {
    let Some(rest) = text[idx..].strip_prefix(kw) else {
        return false;
    };
    !rest.chars().next().is_some_and(is_ident_char)
}

fn eval_conditionals(
    module: &str,
    text: &str,
    options: &WeslCompileOptions,
) -> Result<String, WeslError> {
    eval_conditionals_inner(module, text, options, 0)
}

fn eval_conditionals_inner(
    module: &str,
    text: &str,
    options: &WeslCompileOptions,
    depth: usize,
) -> Result<String, WeslError> {
    if depth >= MAX_WESL_NESTING_DEPTH {
        return Err(WeslError::Syntax {
            module: module.to_owned(),
            line: 1,
            message: format!("@if nesting exceeds limit of {MAX_WESL_NESTING_DEPTH}"),
        });
    }
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;

    while i < text.len() {
        if text[i..].starts_with('@')
            && (match_directive_keyword(text, i, "@if")
                || match_directive_keyword(text, i, "@elif")
                || match_directive_keyword(text, i, "@else"))
        {
            if match_directive_keyword(text, i, "@elif")
                || match_directive_keyword(text, i, "@else")
            {
                return Err(WeslError::Syntax {
                    module: module.to_owned(),
                    line: line_number_at(text, i),
                    message: "unexpected @elif or @else without matching @if".to_owned(),
                });
            }

            let mut selected: Option<String> = None;
            let mut matched = false;
            let mut cursor = i;

            loop {
                if match_directive_keyword(text, cursor, "@if")
                    || match_directive_keyword(text, cursor, "@elif")
                {
                    let kw_len = if match_directive_keyword(text, cursor, "@if") {
                        3
                    } else {
                        5
                    };
                    let paren_start = skip_ws_idx(text, cursor + kw_len);
                    let (expr_s, expr_e) =
                        read_balanced_delim(module, text, paren_start, '(', ')')?;
                    let expr = text[expr_s..expr_e].trim();
                    let line_no = line_number_at(text, cursor);
                    let cond = BoolExprParser::new(module, line_no, expr, options).parse()?;
                    let (item_s, item_e) = read_attached_item(module, text, expr_e + 1)?;
                    if !matched && cond {
                        selected = Some(text[item_s..item_e].to_owned());
                        matched = true;
                    }
                    cursor = item_e;
                } else if match_directive_keyword(text, cursor, "@else") {
                    let (item_s, item_e) = read_attached_item(module, text, cursor + 5)?;
                    if !matched {
                        selected = Some(text[item_s..item_e].to_owned());
                    }
                    cursor = item_e;
                    break;
                } else {
                    break;
                }

                let next_non_ws = skip_ws_idx(text, cursor);
                if match_directive_keyword(text, next_non_ws, "@elif")
                    || match_directive_keyword(text, next_non_ws, "@else")
                {
                    cursor = next_non_ws;
                } else {
                    break;
                }
            }

            if let Some(chosen) = selected {
                let resolved = eval_conditionals_inner(module, &chosen, options, depth + 1)?;
                out.push_str(&resolved);
                out.push('\n');
            }
            i = cursor;
            continue;
        }

        let ch = text[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }

    Ok(out)
}

fn substitute_constants(
    module: &str,
    text: &str,
    options: &WeslCompileOptions,
) -> Result<String, WeslError> {
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    let needle = "constants::";

    while i < text.len() {
        if text[i..].starts_with(needle) {
            let prev_is_ident = out.chars().next_back().is_some_and(is_ident_char);
            if !prev_is_ident {
                let name_start = i + needle.len();
                let mut name_end = name_start;
                while let Some(ch) = text[name_end..].chars().next() {
                    if is_ident_char(ch) {
                        name_end += ch.len_utf8();
                    } else {
                        break;
                    }
                }
                let name = &text[name_start..name_end];
                if name.is_empty() || !name.chars().next().is_some_and(is_ident_start) {
                    return Err(WeslError::Syntax {
                        module: module.to_owned(),
                        line: line_number_at(text, i),
                        message: "expected constant identifier after 'constants::'".to_owned(),
                    });
                }
                let val =
                    options
                        .constants
                        .get(name)
                        .ok_or_else(|| WeslError::UnknownConstant {
                            module: module.to_owned(),
                            name: name.to_owned(),
                        })?;
                out.push_str(val);
                i = name_end;
                continue;
            }
        }

        let ch = text[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }

    Ok(out)
}

/// Extract top-level WGSL symbol declarations for import verification.
fn extract_exported_symbols(wgsl_body: &str) -> BTreeSet<String> {
    let mut symbols = BTreeSet::new();
    let mut brace_depth = 0usize;

    for raw_line in wgsl_body.lines() {
        let trimmed = raw_line.trim();
        if brace_depth == 0 {
            for kw in ["fn ", "struct ", "const ", "override ", "alias "] {
                if let Some(rest) = trimmed.strip_prefix(kw) {
                    let ident: String = rest.chars().take_while(|&c| is_ident_char(c)).collect();
                    if !ident.is_empty() {
                        symbols.insert(ident);
                    }
                    break;
                }
            }
            if let Some(after_var_raw) = trimmed.strip_prefix("var") {
                let after_var = after_var_raw.trim_start();
                let ident_part = if let Some(after_generic) = after_var.strip_prefix('<') {
                    after_generic
                        .split_once('>')
                        .map_or("", |(_g, r)| r.trim_start())
                } else {
                    after_var
                };
                let ident: String = ident_part
                    .chars()
                    .take_while(|&c| is_ident_char(c))
                    .collect();
                if !ident.is_empty() {
                    symbols.insert(ident);
                }
            }
        }

        for ch in trimmed.chars() {
            if ch == '{' {
                brace_depth += 1;
            } else if ch == '}' {
                brace_depth = brace_depth.saturating_sub(1);
            }
        }
    }

    symbols
}

fn check_no_residual_wesl_tokens(root_name: &str, wgsl: &str) -> Result<(), WeslError> {
    for needle in ["constants::", "@if", "@elif", "@else"] {
        if wgsl.contains(needle) {
            return Err(WeslError::UnresolvedToken {
                module: root_name.to_owned(),
                token: needle.to_owned(),
            });
        }
    }
    for line in wgsl.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("import")
            && rest.starts_with(char::is_whitespace)
        {
            return Err(WeslError::UnresolvedToken {
                module: root_name.to_owned(),
                token: trimmed.to_owned(),
            });
        }
    }
    Ok(())
}

struct ModuleResolver<'a> {
    sources: &'a BTreeMap<String, String>,
    options: &'a WeslCompileOptions,
    visiting: Vec<String>,
    emitted: BTreeSet<String>,
    exports: BTreeMap<String, BTreeSet<String>>,
    order: Vec<String>,
    sections: Vec<String>,
}

impl<'a> ModuleResolver<'a> {
    fn resolve(&mut self, module_path: &str) -> Result<(), WeslError> {
        if self.emitted.contains(module_path) {
            return Ok(());
        }
        if let Some(pos) = self.visiting.iter().position(|m| m == module_path) {
            let mut cycle = self.visiting[pos..].to_vec();
            cycle.push(module_path.to_owned());
            return Err(WeslError::CyclicImport {
                cycle: cycle.join(" -> "),
            });
        }

        if self.visiting.len() >= MAX_WESL_NESTING_DEPTH {
            return Err(WeslError::Syntax {
                module: module_path.to_owned(),
                line: 1,
                message: format!("import nesting depth exceeds limit of {MAX_WESL_NESTING_DEPTH}"),
            });
        }
        let source = self
            .sources
            .get(module_path)
            .ok_or_else(|| WeslError::UnknownModule {
                importer: self.visiting.last().cloned().unwrap_or_default(),
                target: module_path.to_owned(),
            })?;

        verify_wesl_syntax_hygiene(module_path, source)?;
        let stripped = strip_comments(source);
        let (imports, raw_body) = split_imports_and_body(module_path, &stripped)?;

        self.visiting.push(module_path.to_owned());

        for imp in &imports {
            if imp.module_path == "constants" {
                for sym in &imp.symbols {
                    if !self.options.constants.contains_key(sym) {
                        return Err(WeslError::UnknownConstant {
                            module: module_path.to_owned(),
                            name: sym.clone(),
                        });
                    }
                }
                continue;
            }
            if !self.sources.contains_key(&imp.module_path) {
                return Err(WeslError::UnknownModule {
                    importer: module_path.to_owned(),
                    target: imp.module_path.clone(),
                });
            }
            self.resolve(&imp.module_path)?;
            if let Some(exported) = self.exports.get(&imp.module_path) {
                for sym in &imp.symbols {
                    if !exported.contains(sym) {
                        return Err(WeslError::MissingSymbol {
                            importer: module_path.to_owned(),
                            target_module: imp.module_path.clone(),
                            symbol: sym.clone(),
                        });
                    }
                }
            }
        }

        let after_cond = eval_conditionals(module_path, &raw_body, self.options)?;
        let resolved_body = substitute_constants(module_path, &after_cond, self.options)?;
        let exported = extract_exported_symbols(&resolved_body);

        let _ = self.visiting.pop();
        self.exports.insert(module_path.to_owned(), exported);
        self.emitted.insert(module_path.to_owned());
        self.order.push(module_path.to_owned());
        self.sections.push(format!(
            "// --- wesl module: {module_path} ---\n{}",
            resolved_body.trim()
        ));

        Ok(())
    }
}

fn builtin_module_map() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for id in WeslModuleId::ALL {
        map.insert(id.module_path().to_owned(), id.source().to_owned());
    }
    map
}

/// Resolve an arbitrary WESL root module against built-in and optional extra modules into
/// pure WGSL text (without running `naga`).
pub fn compile_wesl_source(
    root_name: &str,
    root_source: &str,
    extra_modules: &BTreeMap<String, String>,
    options: &WeslCompileOptions,
) -> Result<(String, Vec<String>), WeslError> {
    let mut sources = builtin_module_map();
    for (k, v) in extra_modules {
        sources.insert(k.clone(), v.clone());
    }
    sources.insert(root_name.to_owned(), root_source.to_owned());

    let mut resolver = ModuleResolver {
        sources: &sources,
        options,
        visiting: Vec::new(),
        emitted: BTreeSet::new(),
        exports: BTreeMap::new(),
        order: Vec::new(),
        sections: Vec::new(),
    };
    resolver.resolve(root_name)?;

    let wgsl = format!("{}\n", resolver.sections.join("\n\n"));
    check_no_residual_wesl_tokens(root_name, &wgsl)?;
    Ok((wgsl, resolver.order))
}

/// Compile a built-in [`WeslModuleId`] into WGSL and strictly validate it via `naga 30.0.2`.
pub fn compile_wesl_module(
    id: WeslModuleId,
    options: &WeslCompileOptions,
) -> Result<WeslCompiledShader, WeslError> {
    let sources = builtin_module_map();
    let mut resolver = ModuleResolver {
        sources: &sources,
        options,
        visiting: Vec::new(),
        emitted: BTreeSet::new(),
        exports: BTreeMap::new(),
        order: Vec::new(),
        sections: Vec::new(),
    };
    resolver.resolve(id.module_path())?;

    let wgsl_source = format!("{}\n", resolver.sections.join("\n\n"));
    check_no_residual_wesl_tokens(id.module_path(), &wgsl_source)?;

    let label = format!("{}[{}]", id.file_path(), options.features.label());
    let validation_report = validate_and_reflect_wgsl(&label, &wgsl_source)?;

    Ok(WeslCompiledShader {
        module_id: id,
        features: options.features,
        resolved_modules: resolver.order,
        wgsl_source,
        validation_report,
    })
}

fn compute_wesl_suite_digest(reports: &[WeslPermutationReport]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &byte in bytes {
            *h ^= u64::from(byte);
            *h = h.wrapping_mul(0x0100_0000_01b3_u64);
        }
    };
    for r in reports {
        mix(&mut hash, r.label.as_bytes());
        mix(&mut hash, &r.digest.to_le_bytes());
    }
    hash
}

/// Verify syntax hygiene across all 6 modules and compile + `naga`-validate every entry shader
/// across all 8 `(SOLARI_LIVE, HOSIERY_ANISO, REDUCED_MOTION)` feature permutations.
pub fn validate_all_wesl_permutations() -> Result<WeslSuiteReport, WeslError> {
    for id in WeslModuleId::ALL {
        verify_wesl_syntax_hygiene(id.module_path(), id.source())?;
    }

    let perms = WeslFeatureFlags::all_permutations();
    let mut reports = Vec::with_capacity(WeslModuleId::ENTRY_SHADERS.len() * perms.len());

    for id in WeslModuleId::ENTRY_SHADERS {
        for features in perms {
            let options = WeslCompileOptions::with_features(features);
            let compiled = compile_wesl_module(id, &options)?;
            let vr = compiled.validation_report;
            reports.push(WeslPermutationReport {
                module_id: id,
                features,
                label: vr.shader_name,
                resolved_modules: compiled.resolved_modules,
                entry_points: vr.entry_points,
                bindings: vr.bindings,
                wgsl_out_bytes: vr.wgsl_out_bytes,
                spirv_words: vr.spirv_words,
                msl_out_bytes: vr.msl_out_bytes,
                digest: vr.digest,
            });
        }
    }

    let suite_digest = compute_wesl_suite_digest(&reports);
    let permutations_checked = reports.len();

    Ok(WeslSuiteReport {
        total_modules: WeslModuleId::ALL.len(),
        entry_modules: WeslModuleId::ENTRY_SHADERS.len(),
        permutations_checked,
        all_valid: true,
        reports,
        suite_digest,
    })
}
