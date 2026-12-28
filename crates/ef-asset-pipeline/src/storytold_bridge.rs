//! Typed Craft-suite CLI and MCP invocation planner.
//!
//! This module constructs structured argv lists and JSON-RPC payloads purely in memory.
//! It performs **zero** shell execution and **zero** shell string concatenation.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::art_material::CompressionFormat;
use crate::error::AssetPipelineError;

/// Supported external Craft-suite authoring and synthesis tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CraftTool {
    MaterialCraft,
    TextureCraft,
    FigCraft,
    VectorCraft,
    PhotoCraft,
    LightCraft,
    AniCraft,
    EffectCraft,
    SoundCraft,
    LoopCraft,
    CadCraft,
    FontCraft,
    BevyMocap,
}

impl CraftTool {
    /// Complete list of supported Craft-suite tools.
    pub const ALL: [Self; 13] = [
        Self::MaterialCraft,
        Self::TextureCraft,
        Self::FigCraft,
        Self::VectorCraft,
        Self::PhotoCraft,
        Self::LightCraft,
        Self::AniCraft,
        Self::EffectCraft,
        Self::SoundCraft,
        Self::LoopCraft,
        Self::CadCraft,
        Self::FontCraft,
        Self::BevyMocap,
    ];

    /// Canonical executable name for direct argv invocation.
    #[must_use]
    pub const fn program_name(self) -> &'static str {
        match self {
            Self::MaterialCraft => "material-craft",
            Self::TextureCraft => "texture-craft",
            Self::FigCraft => "fig-craft",
            Self::VectorCraft => "vector-craft",
            Self::PhotoCraft => "photo-craft",
            Self::LightCraft => "light-craft",
            Self::AniCraft => "ani-craft",
            Self::EffectCraft => "effect-craft",
            Self::SoundCraft => "sound-craft",
            Self::LoopCraft => "loop-craft",
            Self::CadCraft => "cad-craft",
            Self::FontCraft => "font-craft",
            Self::BevyMocap => "bevy-mocap",
        }
    }

    /// Canonical MCP tool name for structured stdio/JSON-RPC calls.
    #[must_use]
    pub const fn mcp_tool_name(self) -> &'static str {
        match self {
            Self::MaterialCraft => "craft.material.run",
            Self::TextureCraft => "craft.texture.run",
            Self::FigCraft => "craft.fig.run",
            Self::VectorCraft => "craft.vector.run",
            Self::PhotoCraft => "craft.photo.run",
            Self::LightCraft => "craft.light.run",
            Self::AniCraft => "craft.ani.run",
            Self::EffectCraft => "craft.effect.run",
            Self::SoundCraft => "craft.sound.run",
            Self::LoopCraft => "craft.loop.run",
            Self::CadCraft => "craft.cad.run",
            Self::FontCraft => "craft.font.run",
            Self::BevyMocap => "craft.bevy_mocap.run",
        }
    }
}

/// Transport mode preferred by the caller when consuming a [`ToolInvocationPlan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvocationMode {
    CliArgs,
    McpToolCall,
}

/// Expected output artifact emitted by a Craft-suite job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactOutputSpec {
    /// Safe logical relative path for the expected output artifact.
    pub logical_path: String,
    /// File or container format tag (e.g. `"ktx2"`, `"glb"`, `"wav"`).
    pub format: String,
    /// Optional target texture compression format for image outputs.
    #[serde(default)]
    pub expected_compression: Option<CompressionFormat>,
}

/// Input specification for constructing a deterministic [`ToolInvocationPlan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CraftJobRequest {
    /// Logical identifier for this job.
    pub job_id: String,
    /// Target Craft-suite tool.
    pub tool: CraftTool,
    /// Preferred invocation transport.
    pub mode: InvocationMode,
    /// Structured sub-action name passed to the tool (e.g. `"bake_atlas"`).
    pub action: String,
    /// Safe logical relative input asset keys.
    #[serde(default)]
    pub input_keys: Vec<String>,
    /// Expected output artifacts.
    #[serde(default)]
    pub output_specs: Vec<ArtifactOutputSpec>,
    /// Deterministic key-value parameters sorted via `BTreeMap`.
    #[serde(default)]
    pub parameters: BTreeMap<String, String>,
    /// Reproducibility seed forwarded to both CLI args and MCP params.
    pub deterministic_seed: u64,
}

/// Fully validated, side-effect-free invocation plan for CLI or MCP execution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolInvocationPlan {
    /// Logical job identifier copied from the request.
    pub job_id: String,
    /// Target Craft-suite tool.
    pub tool: CraftTool,
    /// Preferred invocation mode.
    pub mode: InvocationMode,
    /// Executable program name (no path traversal, no shell wrapper).
    pub program: String,
    /// Discrete argument vector passed directly to `execve`-style process spawning.
    pub args: Vec<String>,
    /// MCP method name (`"tools/call"`).
    pub mcp_method: String,
    /// Structured JSON-RPC `params` payload for MCP transport.
    pub mcp_params: Value,
    /// Expected artifact outputs verified safe as logical relative paths.
    pub expected_outputs: Vec<ArtifactOutputSpec>,
    /// Deterministic seed echoed into both CLI args and MCP params.
    pub deterministic_seed: u64,
    /// Always `true`: Craft plans remain offline-only by construction.
    pub offline_only: bool,
}

const SHELL_METACHARS: &[char] = &[
    ';', '|', '&', '`', '$', '(', ')', '<', '>', '{', '}', '*', '?', '\'', '"', '!', '\\',
];

const fn is_invisible_or_bidi(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// Validates a logical relative asset key, rejecting empty strings, control chars,
/// invisible/bidi chars, null bytes, newlines, absolute prefixes, shell metacharacters,
/// URI schemes, percent-encoded sequences, and `..` traversal.
pub fn validate_logical_asset_key(key: &str) -> Result<(), AssetPipelineError> {
    if key.is_empty() || key.trim().is_empty() {
        return Err(invalid_key(key, "key must not be empty"));
    }
    if key.trim() != key {
        return Err(invalid_key(
            key,
            "key must not contain leading or trailing whitespace",
        ));
    }
    if key.starts_with('/') || key.starts_with('\\') {
        return Err(invalid_key(key, "absolute paths are not permitted"));
    }
    if has_windows_drive_prefix(key) {
        return Err(invalid_key(key, "drive-qualified paths are not permitted"));
    }
    if key
        .chars()
        .any(|ch| ch.is_control() || is_invisible_or_bidi(ch))
    {
        return Err(invalid_key(
            key,
            "control or invisible/bidi characters are not permitted",
        ));
    }
    if key.chars().any(is_alt_path_separator) {
        return Err(invalid_key(
            key,
            "alternate Unicode path separators are not permitted",
        ));
    }
    let lower = key.to_ascii_lowercase();
    if lower.contains("://")
        || lower.starts_with("data:")
        || lower.starts_with("file:")
        || lower.starts_with("blob:")
        || lower.starts_with("javascript:")
        || lower.contains("%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
        || lower.contains("%00")
        || lower.contains("%3a")
        || lower.contains("%40")
        || lower.contains("%25")
    {
        return Err(invalid_key(
            key,
            "URI schemes and percent-encoded traversal or NUL sequences are not permitted",
        ));
    }
    if key.chars().any(|ch| SHELL_METACHARS.contains(&ch)) {
        return Err(invalid_key(key, "shell metacharacters are not permitted"));
    }

    for segment in key.split('/') {
        if segment.is_empty() {
            return Err(invalid_key(key, "empty path segment is not permitted"));
        }
        if segment == "." || segment == ".." {
            return Err(invalid_key(
                key,
                "path traversal segments ('.' or '..') are not permitted",
            ));
        }
    }

    Ok(())
}

/// Validates a [`CraftJobRequest`] and builds a typed [`ToolInvocationPlan`].
///
/// Never spawns a process and never constructs a shell command string.
pub fn build_craft_plan(req: &CraftJobRequest) -> Result<ToolInvocationPlan, AssetPipelineError> {
    validate_identifier(&req.job_id, &req.job_id, "job_id")?;
    validate_identifier(&req.job_id, &req.action, "action")?;

    for input_key in &req.input_keys {
        validate_logical_asset_key(input_key)?;
    }
    for output in &req.output_specs {
        validate_logical_asset_key(&output.logical_path)?;
        validate_identifier(&req.job_id, &output.format, "output format")?;
    }
    for (param_key, param_val) in &req.parameters {
        validate_identifier(&req.job_id, param_key, "parameter key")?;
        if param_val
            .chars()
            .any(|ch| ch.is_control() || is_invisible_or_bidi(ch))
        {
            return Err(AssetPipelineError::InvalidCraftRequest {
                job_id: req.job_id.clone(),
                reason: format!(
                    "parameter '{param_key}' value contains forbidden control or invisible characters"
                ),
            });
        }
    }

    let seed_text = req.deterministic_seed.to_string();
    let mut args = vec![
        "--offline".to_owned(),
        "--job-id".to_owned(),
        req.job_id.clone(),
        "--action".to_owned(),
        req.action.clone(),
        "--seed".to_owned(),
        seed_text,
    ];

    for input_key in &req.input_keys {
        args.push("--input".to_owned());
        args.push(input_key.clone());
    }
    for output in &req.output_specs {
        args.push("--output".to_owned());
        args.push(output.logical_path.clone());
        args.push("--format".to_owned());
        args.push(output.format.clone());
    }
    for (param_key, param_val) in &req.parameters {
        args.push("--param".to_owned());
        args.push(format!("{param_key}={param_val}"));
    }

    let mut arguments = Map::new();
    let _ = arguments.insert("job_id".to_owned(), Value::String(req.job_id.clone()));
    let _ = arguments.insert("action".to_owned(), Value::String(req.action.clone()));
    let _ = arguments.insert("offline_only".to_owned(), Value::Bool(true));
    let _ = arguments.insert(
        "deterministic_seed".to_owned(),
        Value::from(req.deterministic_seed),
    );
    let _ = arguments.insert(
        "inputs".to_owned(),
        Value::Array(
            req.input_keys
                .iter()
                .map(|k| Value::String(k.clone()))
                .collect(),
        ),
    );
    let outputs_json = serde_json::to_value(&req.output_specs).map_err(|err| {
        AssetPipelineError::InvalidCraftRequest {
            job_id: req.job_id.clone(),
            reason: format!("failed to serialize output_specs: {err}"),
        }
    })?;
    let _ = arguments.insert("outputs".to_owned(), outputs_json);
    let params_json = serde_json::to_value(&req.parameters).map_err(|err| {
        AssetPipelineError::InvalidCraftRequest {
            job_id: req.job_id.clone(),
            reason: format!("failed to serialize parameters: {err}"),
        }
    })?;
    let _ = arguments.insert("parameters".to_owned(), params_json);

    let mut mcp_params = Map::new();
    let _ = mcp_params.insert(
        "name".to_owned(),
        Value::String(req.tool.mcp_tool_name().to_owned()),
    );
    let _ = mcp_params.insert("arguments".to_owned(), Value::Object(arguments));

    Ok(ToolInvocationPlan {
        job_id: req.job_id.clone(),
        tool: req.tool,
        mode: req.mode,
        program: req.tool.program_name().to_owned(),
        args,
        mcp_method: "tools/call".to_owned(),
        mcp_params: Value::Object(mcp_params),
        expected_outputs: req.output_specs.clone(),
        deterministic_seed: req.deterministic_seed,
        offline_only: true,
    })
}

fn validate_identifier(job_id: &str, value: &str, field: &str) -> Result<(), AssetPipelineError> {
    if value.is_empty() || value.trim().is_empty() {
        return Err(AssetPipelineError::InvalidCraftRequest {
            job_id: job_id.to_owned(),
            reason: format!("{field} must not be empty"),
        });
    }
    if value.chars().any(char::is_control)
        || value
            .chars()
            .any(|ch| SHELL_METACHARS.contains(&ch) || ch.is_whitespace())
    {
        return Err(AssetPipelineError::InvalidCraftRequest {
            job_id: job_id.to_owned(),
            reason: format!("{field} '{value}' contains forbidden characters"),
        });
    }
    Ok(())
}

fn is_alt_path_separator(ch: char) -> bool {
    matches!(
        ch,
        '\u{2044}' | '\u{2215}' | '\u{2216}' | '\u{29F5}' | '\u{FE68}' | '\u{FF0F}' | '\u{FF3C}'
    )
}

fn has_windows_drive_prefix(key: &str) -> bool {
    let bytes = key.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn invalid_key(key: &str, reason: &str) -> AssetPipelineError {
    AssetPipelineError::InvalidAssetKey {
        key: key.to_owned(),
        reason: reason.to_owned(),
    }
}
