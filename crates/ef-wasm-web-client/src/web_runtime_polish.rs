//! Browser runtime polish helpers for COOP/COEP isolation checks,
//! `/elysianfields` subpath URL normalization, mobile/desktop DPR scaling,
//! WebGPU-to-WebGL2 fallback diagnostics, and gateway WebSocket URL hardening.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, and strictly ASCII.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

use crate::protocol::WasmError;

/// Default device pixel ratio fallback when input is non-finite or non-positive.
pub const DEFAULT_DEVICE_PIXEL_RATIO: f32 = 1.0;

/// Maximum DPR allowed on mobile viewports to prevent fillrate and VRAM spikes.
pub const MAX_MOBILE_DEVICE_PIXEL_RATIO: f32 = 2.0;

/// Maximum DPR allowed on desktop viewports.
pub const MAX_DESKTOP_DEVICE_PIXEL_RATIO: f32 = 2.5;

/// Cross-origin isolation capability snapshot derived from browser globals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebIsolationStatus {
    /// True when `window.crossOriginIsolated === true`.
    pub cross_origin_isolated: bool,
    /// True when `typeof SharedArrayBuffer !== "undefined"`.
    pub has_shared_array_buffer: bool,
    /// True when both COOP/COEP isolation and `SharedArrayBuffer` are ready.
    pub threads_ready: bool,
    /// Short ASCII status badge string.
    pub badge_label: &'static str,
    /// Concise ASCII diagnostic message (remediation included when degraded).
    pub diagnostic: &'static str,
}

/// Evaluates COOP/COEP cross-origin isolation readiness for browser WASM startup.
#[must_use]
pub const fn evaluate_isolation_status(
    cross_origin_isolated: bool,
    has_shared_array_buffer: bool,
) -> WebIsolationStatus {
    if cross_origin_isolated && has_shared_array_buffer {
        WebIsolationStatus {
            cross_origin_isolated: true,
            has_shared_array_buffer: true,
            threads_ready: true,
            badge_label: "COOP/COEP READY",
            diagnostic: "Cross-origin isolation active; SharedArrayBuffer available.",
        }
    } else if cross_origin_isolated {
        WebIsolationStatus {
            cross_origin_isolated: true,
            has_shared_array_buffer: false,
            threads_ready: false,
            badge_label: "ISOLATED (NO SAB)",
            diagnostic: "crossOriginIsolated is true, but SharedArrayBuffer is unavailable in this browser.",
        }
    } else {
        WebIsolationStatus {
            cross_origin_isolated: false,
            has_shared_array_buffer,
            threads_ready: false,
            badge_label: "COOP/COEP MISSING",
            diagnostic: "Serve with Cross-Origin-Opener-Policy: same-origin and Cross-Origin-Embedder-Policy: require-corp for full isolation.",
        }
    }
}

/// Selected graphics backend outcome from capability probing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphicsBackendChoice {
    /// Native WebGPU API present and adapter acquisition succeeded.
    WebGpu,
    /// WebGPU API present, but adapter acquisition failed; cleanly fell back to WebGL2.
    WebGl2FallbackFromWebGpu,
    /// WebGPU API absent; using WebGL2 directly.
    WebGl2Only,
    /// Neither WebGPU adapter nor WebGL2 context is available.
    Unavailable,
}

impl GraphicsBackendChoice {
    /// Returns true when a usable rendering backend was selected.
    #[must_use]
    pub const fn is_usable(self) -> bool {
        !matches!(self, Self::Unavailable)
    }

    /// Concise ASCII status message for the loading overlay or error banner.
    #[must_use]
    pub const fn diagnostic_message(self) -> &'static str {
        match self {
            Self::WebGpu => "WebGPU adapter ready -- loading Bevy runtime.",
            Self::WebGl2FallbackFromWebGpu => {
                "WebGPU adapter unavailable -- falling back cleanly to WebGL2."
            }
            Self::WebGl2Only => "WebGL2 context ready -- loading Bevy runtime.",
            Self::Unavailable => {
                "Neither WebGPU nor WebGL2 is available. Enable hardware acceleration or use a modern browser."
            }
        }
    }
}

/// Selects the safest graphics backend from probed WebGPU/WebGL2 capabilities.
#[must_use]
pub const fn select_graphics_backend(
    has_webgpu_api: bool,
    has_webgpu_adapter: bool,
    has_webgl2: bool,
) -> GraphicsBackendChoice {
    if has_webgpu_api && has_webgpu_adapter {
        GraphicsBackendChoice::WebGpu
    } else if has_webgl2 {
        if has_webgpu_api {
            GraphicsBackendChoice::WebGl2FallbackFromWebGpu
        } else {
            GraphicsBackendChoice::WebGl2Only
        }
    } else {
        GraphicsBackendChoice::Unavailable
    }
}

/// Clamps raw `window.devicePixelRatio` to a safe mobile or desktop ceiling.
///
/// Non-finite (`NaN`, `+-Infinity`) and non-positive values fail safe to `1.0`.
#[must_use]
pub fn clamp_device_pixel_ratio(raw_dpr: f32, is_mobile: bool) -> f32 {
    if !raw_dpr.is_finite() || raw_dpr <= 0.0 {
        return DEFAULT_DEVICE_PIXEL_RATIO;
    }
    let cap = if is_mobile {
        MAX_MOBILE_DEVICE_PIXEL_RATIO
    } else {
        MAX_DESKTOP_DEVICE_PIXEL_RATIO
    };
    raw_dpr.clamp(DEFAULT_DEVICE_PIXEL_RATIO, cap)
}

/// Normalizes a browser pathname into a canonical trailing-slash subpath base.
///
/// Examples:
/// - `""` or `"/"` -> `Some("/")`
/// - `"/elysianfields"` -> `Some("/elysianfields/")`
/// - `"//elysianfields//"` -> `Some("/elysianfields/")`
/// - `"/elysianfields/bevy_app.html"` -> `Some("/elysianfields/")`
/// - `"/elysianfields/index.html?x=1"` -> `Some("/elysianfields/")`
///
/// Returns `None` if the path contains non-ASCII bytes, ASCII control chars,
/// backslashes, or `..` traversal segments.
#[must_use]
pub fn normalize_subpath_base(raw_path: &str) -> Option<String> {
    if !raw_path.is_ascii() || raw_path.bytes().any(|b| b.is_ascii_control() || b == b'\\') {
        return None;
    }
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Some("/".to_owned());
    }
    let path_only = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    let lower_path = path_only.to_ascii_lowercase();
    if lower_path.contains("%2e")
        || lower_path.contains("%2f")
        || lower_path.contains("%5c")
        || lower_path.contains("%00")
        || lower_path.contains("%25")
    {
        return None;
    }

    let mut segments = Vec::new();
    for seg in path_only.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return None;
        }
        segments.push(seg);
    }

    // If the final segment looks like a file (contains '.'), strip it to keep the directory base.
    if !path_only.ends_with('/')
        && let Some(last) = segments.last()
        && last.contains('.')
    {
        segments.pop();
    }

    if segments.is_empty() {
        Some("/".to_owned())
    } else {
        Some(format!("/{}/", segments.join("/")))
    }
}

/// Validates and normalizes a WebSocket gateway URL (`ws://` or `wss://`).
///
/// Enforces:
/// - ASCII-only, no control characters, no embedded whitespace, no backslashes
/// - Non-empty host authority (minimum length 2, rejecting `ws://a` and `wss:///path`)
/// - No `..` traversal segments in the path component
/// - Collapses repeated slashes inside the path component (preserving `/elysianfields/ws`
///   and any query string verbatim)
pub fn normalize_ws_gateway_url(raw: &str) -> Result<String, WasmError> {
    if raw.bytes().any(|b| b.is_ascii_control()) {
        return Err(WasmError::InvalidWebSocketUrl(raw.trim().to_owned()));
    }
    let trimmed = raw.trim();
    if !trimmed.is_ascii()
        || trimmed
            .bytes()
            .any(|b| b.is_ascii_whitespace() || b == b'\\')
    {
        return Err(WasmError::InvalidWebSocketUrl(trimmed.to_owned()));
    }

    let (scheme, rest) = if let Some(after) = trimmed.strip_prefix("wss://") {
        ("wss://", after)
    } else if let Some(after) = trimmed.strip_prefix("ws://") {
        ("ws://", after)
    } else {
        return Err(WasmError::InvalidWebSocketUrl(trimmed.to_owned()));
    };

    let (authority_and_path, suffix) = match rest.find(['?', '#']) {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };

    // Strip any leading accidental slashes before authority is disallowed (fail closed).
    if authority_and_path.is_empty() || authority_and_path.starts_with('/') {
        return Err(WasmError::InvalidWebSocketUrl(trimmed.to_owned()));
    }

    let (authority, raw_path) = match authority_and_path.find('/') {
        Some(idx) => (&authority_and_path[..idx], &authority_and_path[idx..]),
        None => (authority_and_path, ""),
    };

    let host_part = if let Some(after_bracket) = authority.strip_prefix('[') {
        after_bracket.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };

    if host_part.len() < 2 {
        return Err(WasmError::InvalidWebSocketUrl(trimmed.to_owned()));
    }

    if raw_path.is_empty() {
        return Ok(format!("{scheme}{authority}{suffix}"));
    }

    let mut clean_segments = Vec::new();
    for seg in raw_path.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(WasmError::InvalidWebSocketUrl(trimmed.to_owned()));
        }
        clean_segments.push(seg);
    }

    let trailing_slash = raw_path.ends_with('/') && !clean_segments.is_empty();
    let normalized_path = if clean_segments.is_empty() {
        "/".to_owned()
    } else if trailing_slash {
        format!("/{}/", clean_segments.join("/"))
    } else {
        format!("/{}", clean_segments.join("/"))
    };

    Ok(format!("{scheme}{authority}{normalized_path}{suffix}"))
}
