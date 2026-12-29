#![forbid(unsafe_code)]
//! Strict fail-closed validation and deterministic argv/env parsing for desktop
//! and Wasm (`/elysianfields`) launch profiles.

use ef_interactive_duel::{PlayMode, default_script_for_mode};
use ef_live_window_bridge::TargetPlatform;
use ef_playable_shell::{AudioDistributionMode, ColorVisionPreference, ShellError};
use thiserror::Error;

use crate::profile::{
    DisplayBackendPreference, LaunchConfig, LaunchProfileKind, MAX_FRAME_CAP, MIN_FRAME_CAP,
    WindowResolution,
};

/// Canonical Wasm static deployment subpath.
pub const CANONICAL_WASM_SUBPATH: &str = "/elysianfields";
/// Maximum permitted CLI arguments accepted by [`parse_and_validate_args`].
pub const MAX_CLI_ARGS: usize = 64;
/// Maximum permitted environment entries inspected by [`parse_and_validate_args`].
pub const MAX_ENV_VARS: usize = 1_024;
/// Maximum permitted player identifier length in UTF-8 bytes.
pub const MAX_PLAYER_ID_LEN: usize = 64;
/// Maximum permitted scripted actions in a single `PlayModeScripted` invocation.
pub const MAX_SCRIPT_ACTIONS: usize = 256;

/// Typed fail-closed errors emitted by launch validation, parsing, and execution.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RunnerError {
    /// Unrecognized CLI flag or positional argument.
    #[error("unrecognized CLI argument `{arg}`")]
    UnknownFlag {
        /// Offending argument token.
        arg: String,
    },
    /// Unrecognized `EF_*` environment variable key.
    #[error("unrecognized runner environment variable `{key}`")]
    UnknownEnvVar {
        /// Offending environment variable name.
        key: String,
    },
    /// CLI argument exceeded [`MAX_CLI_ARGS`].
    #[error("CLI argument count {count} exceeds maximum {max}")]
    TooManyArgs {
        /// Observed argument count.
        count: usize,
        /// Hard limit.
        max: usize,
    },
    /// Flag requiring a value did not receive one.
    #[error("flag `{flag}` requires a value")]
    MissingFlagValue {
        /// Offending flag name.
        flag: String,
    },
    /// Flag or environment value failed strict parsing.
    #[error("invalid value `{value}` for `{flag}`: {reason}")]
    InvalidFlagValue {
        /// Offending flag or env key.
        flag: String,
        /// Raw value received.
        value: String,
        /// Human-readable reason.
        reason: String,
    },
    /// Mutually exclusive launch profile selectors were provided together.
    #[error("conflicting launch profile flags: `{first}` cannot be combined with `{second}`")]
    ConflictingProfileFlags {
        /// First selected profile flag.
        first: String,
        /// Second conflicting profile flag.
        second: String,
    },
    /// Unrecognized launch profile slug.
    #[error("unknown launch profile `{value}`")]
    InvalidProfile {
        /// Raw profile slug.
        value: String,
    },
    /// Unrecognized play mode slug.
    #[error("unknown play mode `{value}`")]
    InvalidPlayMode {
        /// Raw mode slug.
        value: String,
    },
    /// Unrecognized display backend slug.
    #[error("unknown display backend `{value}`")]
    InvalidDisplayBackend {
        /// Raw backend slug.
        value: String,
    },
    /// Display backend or subpath incompatible with chosen profile/platform.
    #[error("incompatible launch configuration: {reason}")]
    IncompatibleConfig {
        /// Explanation of the violated invariant.
        reason: String,
    },
    /// Unsafe or out-of-scope Wasm subpath rejected fail-closed.
    #[error("unsafe or invalid /elysianfields subpath `{path}`: {reason}")]
    UnsafeSubpath {
        /// Rejected subpath string.
        path: String,
        /// Reason the subpath failed validation.
        reason: String,
    },
    /// Resolution outside safe desktop/Wasm bounds.
    #[error(
        "resolution {width}x{height} outside bounds {min_width}..={max_width} x {min_height}..={max_height}"
    )]
    InvalidResolution {
        /// Requested width.
        width: u32,
        /// Requested height.
        height: u32,
        /// Minimum allowed width.
        min_width: u32,
        /// Maximum allowed width.
        max_width: u32,
        /// Minimum allowed height.
        min_height: u32,
        /// Maximum allowed height.
        max_height: u32,
    },
    /// Frame count cap outside `1..=3600`.
    #[error("max_frames {frames} outside allowed range {min}..={max}")]
    InvalidFrameCap {
        /// Requested frame count.
        frames: u32,
        /// Minimum allowed frame count.
        min: u32,
        /// Maximum allowed frame count.
        max: u32,
    },
    /// Streaming upload budget zero or exceeding platform tier cap.
    #[error("frame_upload_budget_bytes {requested} invalid for {tier} (must be 1..={max_allowed})")]
    FrameBudgetExceeded {
        /// Requested byte cap.
        requested: u64,
        /// Active tier label.
        tier: &'static str,
        /// Maximum allowed bytes for this tier.
        max_allowed: u64,
    },
    /// Instant skip violated the non-negotiable `0 ms` contract.
    #[error("instant skip violated 0ms contract (latency_ms={latency_ms})")]
    SkipLatencyViolation {
        /// Rejected non-zero latency.
        latency_ms: u64,
    },
    /// Player identifier failed length or empty check.
    #[error("invalid player_id `{player_id}`: {reason}")]
    InvalidPlayerId {
        /// Offending player ID.
        player_id: String,
        /// Reason rejected.
        reason: String,
    },
    /// Scripted action sequence empty or exceeding [`MAX_SCRIPT_ACTIONS`].
    #[error("invalid script action count {count}: expected 1..={max}")]
    InvalidScriptLength {
        /// Observed script length.
        count: usize,
        /// Maximum allowed script length.
        max: usize,
    },
    /// Upstream `ef-playable-shell` error.
    #[error("shell error: {0}")]
    Shell(String),
    /// Upstream `ef-interactive-duel` error.
    #[error("interactive duel error: {0}")]
    Duel(String),
    /// Serialization failure while emitting JSON report.
    #[error("serialization error: {0}")]
    Serialization(String),
}

impl From<ShellError> for RunnerError {
    fn from(err: ShellError) -> Self {
        Self::Shell(err.to_string())
    }
}

/// Strictly validates that a browser deployment subpath stays within `/elysianfields`.
///
/// Rejects empty values, missing leading slash, path traversal (`.` / `..`),
/// backslashes, query/fragment injection (`?`, `#`), percent encoding (`%`),
/// duplicate slashes (`//`), whitespace, control characters, and any prefix
/// outside `/elysianfields`.
pub fn validate_elysianfields_subpath(raw: &str) -> Result<String, RunnerError> {
    if raw.is_empty() {
        return Err(RunnerError::UnsafeSubpath {
            path: raw.to_owned(),
            reason: "subpath must not be empty".to_owned(),
        });
    }
    if !raw.starts_with('/') {
        return Err(RunnerError::UnsafeSubpath {
            path: raw.to_owned(),
            reason: "subpath must start with `/`".to_owned(),
        });
    }
    if raw
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control() || matches!(ch, '\\' | '?' | '#' | '%'))
    {
        return Err(RunnerError::UnsafeSubpath {
            path: raw.to_owned(),
            reason: "contains forbidden character (whitespace, control, `\\`, `?`, `#`, or `%`)"
                .to_owned(),
        });
    }
    if raw.contains("//") {
        return Err(RunnerError::UnsafeSubpath {
            path: raw.to_owned(),
            reason: "contains duplicate slash `//`".to_owned(),
        });
    }

    let trimmed = if raw.len() > 1 {
        raw.strip_suffix('/').unwrap_or(raw)
    } else {
        raw
    };

    if trimmed != CANONICAL_WASM_SUBPATH && !trimmed.starts_with("/elysianfields/") {
        return Err(RunnerError::UnsafeSubpath {
            path: raw.to_owned(),
            reason: format!("must equal `{CANONICAL_WASM_SUBPATH}` or reside beneath it"),
        });
    }

    for segment in trimmed.split('/').skip(1) {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(RunnerError::UnsafeSubpath {
                path: raw.to_owned(),
                reason: format!("contains unsafe path segment `{segment}`"),
            });
        }
        if !segment
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            return Err(RunnerError::UnsafeSubpath {
                path: raw.to_owned(),
                reason: format!("segment `{segment}` contains disallowed characters"),
            });
        }
    }

    Ok(trimmed.to_owned())
}

/// Validates every invariant of a [`LaunchConfig`], failing closed on any violation.
pub fn validate_launch_config(config: &LaunchConfig) -> Result<(), RunnerError> {
    config.resolution.validate()?;

    if !(MIN_FRAME_CAP..=MAX_FRAME_CAP).contains(&config.max_frames) {
        return Err(RunnerError::InvalidFrameCap {
            frames: config.max_frames,
            min: MIN_FRAME_CAP,
            max: MAX_FRAME_CAP,
        });
    }

    let tier = config.profile.render_budget_tier();
    let max_budget = tier.max_upload_bytes_per_frame();
    if config.frame_upload_budget_bytes == 0 || config.frame_upload_budget_bytes > max_budget {
        let tier_label = match tier {
            ef_playable_shell::RenderBudgetTier::Desktop => "desktop",
            ef_playable_shell::RenderBudgetTier::MobileWebGpu => "mobile_webgpu",
        };
        return Err(RunnerError::FrameBudgetExceeded {
            requested: config.frame_upload_budget_bytes,
            tier: tier_label,
            max_allowed: max_budget,
        });
    }

    if config.skip_latency_ms != 0 {
        return Err(RunnerError::SkipLatencyViolation {
            latency_ms: config.skip_latency_ms,
        });
    }

    // Reject control, zero-width, and BiDi characters on raw input before trimming
    // so leading/trailing CR/LF, NUL, or C1 controls (e.g. U+0085) cannot slip past.
    if config.player_id.chars().any(is_forbidden_player_id_char) {
        return Err(RunnerError::InvalidPlayerId {
            player_id: config.player_id.clone(),
            reason: "player_id must not contain control, zero-width, or BiDi formatting characters"
                .to_owned(),
        });
    }
    let pid_trimmed = config.player_id.trim();
    if pid_trimmed.is_empty() || pid_trimmed.len() > MAX_PLAYER_ID_LEN {
        return Err(RunnerError::InvalidPlayerId {
            player_id: config.player_id.clone(),
            reason: format!("length must be 1..={MAX_PLAYER_ID_LEN} non-whitespace bytes"),
        });
    }

    match (
        config.profile.requires_wasm_subpath(),
        config.subpath.as_deref(),
    ) {
        (true, Some(path)) => {
            let _ = validate_elysianfields_subpath(path)?;
        }
        (true, None) => {
            return Err(RunnerError::UnsafeSubpath {
                path: String::new(),
                reason: format!("Wasm profile requires `{CANONICAL_WASM_SUBPATH}` subpath"),
            });
        }
        (false, Some(path)) => {
            return Err(RunnerError::IncompatibleConfig {
                reason: format!(
                    "non-Wasm profile `{}` must not specify browser subpath `{path}`",
                    config.profile.slug()
                ),
            });
        }
        (false, None) => {}
    }

    validate_platform_and_backend(config)?;

    if matches!(config.profile, LaunchProfileKind::PlayModeScripted) {
        let len = config.script_actions.len();
        if len == 0 || len > MAX_SCRIPT_ACTIONS {
            return Err(RunnerError::InvalidScriptLength {
                count: len,
                max: MAX_SCRIPT_ACTIONS,
            });
        }
    } else if config.script_actions.len() > MAX_SCRIPT_ACTIONS {
        return Err(RunnerError::InvalidScriptLength {
            count: config.script_actions.len(),
            max: MAX_SCRIPT_ACTIONS,
        });
    }

    Ok(())
}

fn validate_platform_and_backend(config: &LaunchConfig) -> Result<(), RunnerError> {
    if config.profile == LaunchProfileKind::WasmBrowserElysianFields
        && config.platform != TargetPlatform::WebAssembly
    {
        return Err(RunnerError::IncompatibleConfig {
            reason: "WasmBrowserElysianFields requires TargetPlatform::WebAssembly".to_owned(),
        });
    }
    if config.profile == LaunchProfileKind::DesktopNativeWindow
        && config.platform == TargetPlatform::WebAssembly
    {
        return Err(RunnerError::IncompatibleConfig {
            reason: "DesktopNativeWindow cannot target TargetPlatform::WebAssembly".to_owned(),
        });
    }

    match config.display_backend {
        DisplayBackendPreference::Auto => Ok(()),
        DisplayBackendPreference::Headless => {
            if config.profile.expects_native_window() {
                Err(RunnerError::IncompatibleConfig {
                    reason: "DesktopNativeWindow cannot use DisplayBackendPreference::Headless"
                        .to_owned(),
                })
            } else {
                Ok(())
            }
        }
        DisplayBackendPreference::WebCanvas => {
            if config.platform == TargetPlatform::WebAssembly {
                Ok(())
            } else {
                Err(RunnerError::IncompatibleConfig {
                    reason: "WebCanvas display backend requires WebAssembly target".to_owned(),
                })
            }
        }
        DisplayBackendPreference::X11 | DisplayBackendPreference::Wayland => {
            if config.platform == TargetPlatform::Linux {
                Ok(())
            } else {
                Err(RunnerError::IncompatibleConfig {
                    reason: "X11/Wayland display backends require TargetPlatform::Linux".to_owned(),
                })
            }
        }
        DisplayBackendPreference::AppKit => {
            if config.platform == TargetPlatform::MacOs {
                Ok(())
            } else {
                Err(RunnerError::IncompatibleConfig {
                    reason: "AppKit display backend requires TargetPlatform::MacOs".to_owned(),
                })
            }
        }
        DisplayBackendPreference::Win32 => {
            if config.platform == TargetPlatform::Windows {
                Ok(())
            } else {
                Err(RunnerError::IncompatibleConfig {
                    reason: "Win32 display backend requires TargetPlatform::Windows".to_owned(),
                })
            }
        }
    }
}

/// Parses and validates explicit CLI arguments and `EF_*` environment pairs into a [`LaunchConfig`].
///
/// CLI arguments override environment values. Unknown flags, unknown `EF_*` keys,
/// conflicting profile flags, and out-of-range parameters fail closed.
pub fn parse_and_validate_args(
    args: &[String],
    env: &[(String, String)],
) -> Result<LaunchConfig, RunnerError> {
    if args.len() > MAX_CLI_ARGS {
        return Err(RunnerError::TooManyArgs {
            count: args.len(),
            max: MAX_CLI_ARGS,
        });
    }
    if env.len() > MAX_ENV_VARS {
        return Err(RunnerError::TooManyArgs {
            count: env.len(),
            max: MAX_ENV_VARS,
        });
    }

    let mut overrides = RawOverrides::default();
    let mut profile_flag: Option<String> = None;

    for (key, value) in env {
        if !key.starts_with("EF_") {
            continue;
        }
        apply_env_override(key, value, &mut overrides)?;
    }

    let mut idx = 0_usize;
    while idx < args.len() {
        let token = &args[idx];
        match token.as_str() {
            "--desktop-native-window" => {
                set_unique_profile(
                    &mut profile_flag,
                    &mut overrides.profile,
                    token,
                    LaunchProfileKind::DesktopNativeWindow,
                )?;
            }
            "--headless-vertical-slice" => {
                set_unique_profile(
                    &mut profile_flag,
                    &mut overrides.profile,
                    token,
                    LaunchProfileKind::DesktopHeadlessSlice,
                )?;
            }
            "--render-offscreen" => {
                set_unique_profile(
                    &mut profile_flag,
                    &mut overrides.profile,
                    token,
                    LaunchProfileKind::DesktopRenderOffscreen,
                )?;
            }
            "--wasm-elysianfields" => {
                set_unique_profile(
                    &mut profile_flag,
                    &mut overrides.profile,
                    token,
                    LaunchProfileKind::WasmBrowserElysianFields,
                )?;
            }
            "--flat-clarity" => {
                overrides.flat_tactical_clarity = Some(true);
            }
            "--profile" => {
                let val = next_flag_value(args, &mut idx, token)?;
                let parsed = LaunchProfileKind::parse_slug(&val)?;
                set_unique_profile(&mut profile_flag, &mut overrides.profile, token, parsed)?;
            }
            "--play-mode" => {
                let val = next_flag_value(args, &mut idx, token)?;
                overrides.play_mode = Some(parse_play_mode(&val)?);
                if profile_flag.is_none() && overrides.profile.is_none() {
                    overrides.profile = Some(LaunchProfileKind::PlayModeScripted);
                }
            }
            "--width" => {
                let val = next_flag_value(args, &mut idx, token)?;
                overrides.width = Some(parse_u32(token, &val)?);
            }
            "--height" => {
                let val = next_flag_value(args, &mut idx, token)?;
                overrides.height = Some(parse_u32(token, &val)?);
            }
            "--resolution" => {
                let val = next_flag_value(args, &mut idx, token)?;
                let res = WindowResolution::parse(&val)?;
                overrides.width = Some(res.width);
                overrides.height = Some(res.height);
            }
            "--max-frames" => {
                let val = next_flag_value(args, &mut idx, token)?;
                overrides.max_frames = Some(parse_u32(token, &val)?);
            }
            "--frame-budget-bytes" => {
                let val = next_flag_value(args, &mut idx, token)?;
                overrides.frame_upload_budget_bytes = Some(parse_u64(token, &val)?);
            }
            "--subpath" => {
                let val = next_flag_value(args, &mut idx, token)?;
                overrides.subpath = Some(val);
            }
            "--display-backend" => {
                let val = next_flag_value(args, &mut idx, token)?;
                overrides.display_backend = Some(DisplayBackendPreference::parse_slug(&val)?);
            }
            "--seed" => {
                let val = next_flag_value(args, &mut idx, token)?;
                overrides.seed = Some(parse_u64(token, &val)?);
            }
            "--audio-mode" => {
                let val = next_flag_value(args, &mut idx, token)?;
                overrides.audio_mode = Some(parse_audio_mode(token, &val)?);
            }
            "--color-vision" => {
                let val = next_flag_value(args, &mut idx, token)?;
                overrides.color_vision = Some(parse_color_vision(token, &val)?);
            }
            "--skip-latency-ms" => {
                let val = next_flag_value(args, &mut idx, token)?;
                overrides.skip_latency_ms = Some(parse_u64(token, &val)?);
            }
            "--player-id" => {
                let val = next_flag_value(args, &mut idx, token)?;
                overrides.player_id = Some(val);
            }
            _ => {
                return Err(RunnerError::UnknownFlag { arg: token.clone() });
            }
        }
        idx += 1;
    }

    let profile = overrides
        .profile
        .unwrap_or(LaunchProfileKind::DesktopHeadlessSlice);
    let mut config = LaunchConfig::default_for_profile(profile);

    if let Some(mode) = overrides.play_mode {
        config.play_mode = mode;
        if config.profile == LaunchProfileKind::PlayModeScripted {
            config.script_actions = default_script_for_mode(mode);
        }
    }
    if let Some(w) = overrides.width {
        config.resolution.width = w;
    }
    if let Some(h) = overrides.height {
        config.resolution.height = h;
    }
    if let Some(max_frames) = overrides.max_frames {
        config.max_frames = max_frames;
    }
    if let Some(budget) = overrides.frame_upload_budget_bytes {
        config.frame_upload_budget_bytes = budget;
    }
    if let Some(subpath) = overrides.subpath {
        config.subpath = Some(subpath);
    }
    if let Some(backend) = overrides.display_backend {
        config.display_backend = backend;
    }
    if let Some(seed) = overrides.seed {
        config.seed = seed;
    }
    if let Some(audio_mode) = overrides.audio_mode {
        config.audio_mode = audio_mode;
    }
    if let Some(cv) = overrides.color_vision {
        config.color_vision = cv;
    }
    if let Some(clarity) = overrides.flat_tactical_clarity {
        config.flat_tactical_clarity = clarity;
    }
    if let Some(latency) = overrides.skip_latency_ms {
        config.skip_latency_ms = latency;
    }
    if let Some(player_id) = overrides.player_id {
        config.player_id = player_id;
    }

    validate_launch_config(&config)?;
    if let Some(subpath) = config.subpath.as_deref() {
        config.subpath = Some(validate_elysianfields_subpath(subpath)?);
    }
    Ok(config)
}

#[derive(Default)]
struct RawOverrides {
    profile: Option<LaunchProfileKind>,
    play_mode: Option<PlayMode>,
    width: Option<u32>,
    height: Option<u32>,
    max_frames: Option<u32>,
    frame_upload_budget_bytes: Option<u64>,
    subpath: Option<String>,
    display_backend: Option<DisplayBackendPreference>,
    seed: Option<u64>,
    audio_mode: Option<AudioDistributionMode>,
    color_vision: Option<ColorVisionPreference>,
    flat_tactical_clarity: Option<bool>,
    skip_latency_ms: Option<u64>,
    player_id: Option<String>,
}

fn apply_env_override(
    key: &str,
    value: &str,
    overrides: &mut RawOverrides,
) -> Result<(), RunnerError> {
    match key {
        "EF_LAUNCH_PROFILE" => overrides.profile = Some(LaunchProfileKind::parse_slug(value)?),
        "EF_PLAY_MODE" => overrides.play_mode = Some(parse_play_mode(value)?),
        "EF_WIDTH" => overrides.width = Some(parse_u32(key, value)?),
        "EF_HEIGHT" => overrides.height = Some(parse_u32(key, value)?),
        "EF_MAX_FRAMES" => overrides.max_frames = Some(parse_u32(key, value)?),
        "EF_FRAME_BUDGET_BYTES" => {
            overrides.frame_upload_budget_bytes = Some(parse_u64(key, value)?);
        }
        "EF_WASM_SUBPATH" => overrides.subpath = Some(value.to_owned()),
        "EF_DISPLAY_BACKEND" => {
            overrides.display_backend = Some(DisplayBackendPreference::parse_slug(value)?);
        }
        "EF_SEED" => overrides.seed = Some(parse_u64(key, value)?),
        "EF_AUDIO_MODE" => overrides.audio_mode = Some(parse_audio_mode(key, value)?),
        "EF_COLOR_VISION" => overrides.color_vision = Some(parse_color_vision(key, value)?),
        "EF_CLARITY" => overrides.flat_tactical_clarity = Some(parse_bool(key, value)?),
        "EF_SKIP_LATENCY_MS" => overrides.skip_latency_ms = Some(parse_u64(key, value)?),
        "EF_PLAYER_ID" => overrides.player_id = Some(value.to_owned()),
        _ => {
            return Err(RunnerError::UnknownEnvVar {
                key: key.to_owned(),
            });
        }
    }
    Ok(())
}

fn set_unique_profile(
    recorded_flag: &mut Option<String>,
    slot: &mut Option<LaunchProfileKind>,
    flag: &str,
    kind: LaunchProfileKind,
) -> Result<(), RunnerError> {
    if let Some(prev) = recorded_flag.as_deref() {
        return Err(RunnerError::ConflictingProfileFlags {
            first: prev.to_owned(),
            second: flag.to_owned(),
        });
    }
    *recorded_flag = Some(flag.to_owned());
    *slot = Some(kind);
    Ok(())
}

fn next_flag_value(args: &[String], idx: &mut usize, flag: &str) -> Result<String, RunnerError> {
    *idx += 1;
    args.get(*idx)
        .cloned()
        .ok_or_else(|| RunnerError::MissingFlagValue {
            flag: flag.to_owned(),
        })
}

fn is_forbidden_player_id_char(ch: char) -> bool {
    ef_core::spoiler_norm::is_control_or_invisible_char(ch)
}

fn parse_u32(flag: &str, raw: &str) -> Result<u32, RunnerError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return Err(RunnerError::InvalidFlagValue {
            flag: flag.to_owned(),
            value: raw.to_owned(),
            reason: "expected unsigned ASCII decimal 32-bit integer".to_owned(),
        });
    }
    trimmed
        .parse::<u32>()
        .map_err(|err| RunnerError::InvalidFlagValue {
            flag: flag.to_owned(),
            value: raw.to_owned(),
            reason: format!("expected unsigned 32-bit integer ({err})"),
        })
}

fn parse_u64(flag: &str, raw: &str) -> Result<u64, RunnerError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return Err(RunnerError::InvalidFlagValue {
            flag: flag.to_owned(),
            value: raw.to_owned(),
            reason: "expected unsigned ASCII decimal 64-bit integer".to_owned(),
        });
    }
    trimmed
        .parse::<u64>()
        .map_err(|err| RunnerError::InvalidFlagValue {
            flag: flag.to_owned(),
            value: raw.to_owned(),
            reason: format!("expected unsigned 64-bit integer ({err})"),
        })
}

fn parse_bool(flag: &str, raw: &str) -> Result<bool, RunnerError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        _ => Err(RunnerError::InvalidFlagValue {
            flag: flag.to_owned(),
            value: raw.to_owned(),
            reason: "expected `true`, `false`, `1`, or `0`".to_owned(),
        }),
    }
}

fn parse_play_mode(raw: &str) -> Result<PlayMode, RunnerError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "tutorial" => Ok(PlayMode::Tutorial),
        "story" => Ok(PlayMode::Story),
        "commander" => Ok(PlayMode::Commander),
        "roguelike" => Ok(PlayMode::Roguelike),
        "pvpve" => Ok(PlayMode::PvPvE),
        "stage3d" => Ok(PlayMode::Stage3d),
        _ => Err(RunnerError::InvalidPlayMode {
            value: raw.to_owned(),
        }),
    }
}

fn parse_audio_mode(flag: &str, raw: &str) -> Result<AudioDistributionMode, RunnerError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "commercial" => Ok(AudioDistributionMode::Commercial),
        "non_commercial" | "non-commercial" => Ok(AudioDistributionMode::NonCommercial),
        _ => Err(RunnerError::InvalidFlagValue {
            flag: flag.to_owned(),
            value: raw.to_owned(),
            reason: "expected `commercial` or `non_commercial`".to_owned(),
        }),
    }
}

fn parse_color_vision(flag: &str, raw: &str) -> Result<ColorVisionPreference, RunnerError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "standard" => Ok(ColorVisionPreference::Standard),
        "protanopia" => Ok(ColorVisionPreference::Protanopia),
        "deuteranopia" => Ok(ColorVisionPreference::Deuteranopia),
        "tritanopia" => Ok(ColorVisionPreference::Tritanopia),
        "high_contrast" | "high-contrast" => Ok(ColorVisionPreference::HighContrast),
        _ => Err(RunnerError::InvalidFlagValue {
            flag: flag.to_owned(),
            value: raw.to_owned(),
            reason: "expected standard|protanopia|deuteranopia|tritanopia|high_contrast".to_owned(),
        }),
    }
}
