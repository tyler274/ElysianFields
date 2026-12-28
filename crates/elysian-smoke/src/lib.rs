#![no_std]
#![forbid(unsafe_code)]

//! Minimal `no_std` and Wasm-compatible smoke crate for Elysian Realm CI.
//!
//! Validates workspace lints, native unit tests, and `wasm32-unknown-unknown`
//! compilation without third-party dependencies.

pub mod smoke_probe_and_latency_bounds;

pub use smoke_probe_and_latency_bounds::{
    DEFAULT_PROBE_LATENCY_BUDGET_MS, DEFAULT_SMOKE_PROBE_CAP, MAX_PROBE_LATENCY_BUDGET_MS,
    MAX_SMOKE_PROBES, MIN_PROBE_LATENCY_BUDGET_MS, SMOKE_BOUNDS_KANI_HARNESS_COUNT,
    SmokeBoundsError, SmokeOutcomeAccounting, SmokeProbeOutcome, check_probe_latency_ms_pure,
    clamp_probe_latency_budget_ms_pure, clamp_smoke_probe_cap_pure,
    validate_smoke_outcome_conservation_pure, validate_smoke_probe_count_pure,
};

/// Canonical web deployment subpath for Elysian Fields.
pub const WEB_SUBPATH: &str = "/elysianfields";

/// Target platforms supported by the Elysian Fields workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildTarget {
    NativeLinux,
    NativeMacOs,
    NativeWindows,
    BrowserWasm,
    MobileAndroid,
    MobileIos,
}

impl BuildTarget {
    /// Returns the short target classification key used by CI scope rules.
    #[must_use]
    pub const fn scope_key(self) -> &'static str {
        match self {
            Self::NativeLinux | Self::NativeMacOs | Self::NativeWindows => "desktop",
            Self::BrowserWasm => "wasm",
            Self::MobileAndroid | Self::MobileIos => "mobile",
        }
    }

    /// Returns whether this target ships static browser assets under [`WEB_SUBPATH`].
    #[must_use]
    pub const fn uses_web_subpath(self) -> bool {
        matches!(self, Self::BrowserWasm)
    }
}

/// Errors produced when validating a subpath-relative route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubpathError {
    /// The input path did not begin with the required `/elysianfields` prefix.
    OutsideMountPrefix,
    /// The input path contained a parent-directory traversal segment (`..`).
    ParentTraversal,
}

fn contains_ascii_ci(bytes: &[u8], pattern: &[u8]) -> bool {
    if pattern.is_empty() || bytes.len() < pattern.len() {
        return false;
    }
    bytes.windows(pattern.len()).any(|window| {
        window
            .iter()
            .zip(pattern.iter())
            .all(|(&a, &b)| a.to_ascii_lowercase() == b)
    })
}

fn is_invisible_format_char(ch: char) -> bool {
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

fn has_encoded_traversal_or_separator(suffix: &str) -> bool {
    let bytes = suffix.as_bytes();
    contains_ascii_ci(bytes, b"%2e%2e")
        || contains_ascii_ci(bytes, b".%2e")
        || contains_ascii_ci(bytes, b"%2e.")
        || contains_ascii_ci(bytes, b"%2f")
        || contains_ascii_ci(bytes, b"%5c")
        || contains_ascii_ci(bytes, b"%00")
        || contains_ascii_ci(bytes, b"%252e")
        || contains_ascii_ci(bytes, b"%252f")
        || contains_ascii_ci(bytes, b"%255c")
        || contains_ascii_ci(bytes, b"%2500")
}

/// Validates that `route` sits under [`WEB_SUBPATH`] without path traversal,
/// separator smuggling, control characters, or whitespace, and returns the
/// normalized suffix after [`WEB_SUBPATH`].
///
/// # Errors
///
/// Returns [`SubpathError::OutsideMountPrefix`] if `route` does not start at
/// `/elysianfields` (exact match or followed by `/`) or contains control
/// characters or whitespace, or [`SubpathError::ParentTraversal`] if any
/// segment equals `..` or contains backslash or percent-encoded traversal /
/// separator sequences.
pub fn strip_web_subpath(route: &str) -> Result<&str, SubpathError> {
    if route
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace() || is_invisible_format_char(ch))
    {
        return Err(SubpathError::OutsideMountPrefix);
    }

    let suffix = if route == WEB_SUBPATH {
        ""
    } else if let Some(rest) = route.strip_prefix(WEB_SUBPATH) {
        if rest.starts_with('/') {
            rest
        } else {
            return Err(SubpathError::OutsideMountPrefix);
        }
    } else {
        return Err(SubpathError::OutsideMountPrefix);
    };

    if suffix.contains('\\')
        || suffix
            .split(['/', '\\', '?', '#', '=', '&'])
            .any(|segment| segment == "..")
        || has_encoded_traversal_or_separator(suffix)
    {
        return Err(SubpathError::ParentTraversal);
    }

    Ok(suffix)
}

#[cfg(test)]
mod tests {
    use super::{BuildTarget, SubpathError, WEB_SUBPATH, strip_web_subpath};

    #[test]
    fn subpath_accepts_mount_root_and_nested_assets() {
        assert_eq!(strip_web_subpath(WEB_SUBPATH), Ok(""));
        assert_eq!(strip_web_subpath("/elysianfields/"), Ok("/"));
        assert_eq!(
            strip_web_subpath("/elysianfields/assets/app.wasm"),
            Ok("/assets/app.wasm")
        );
    }

    #[test]
    fn subpath_rejects_sibling_prefix_and_traversal() {
        assert_eq!(
            strip_web_subpath("/elysianfields-other/app.wasm"),
            Err(SubpathError::OutsideMountPrefix)
        );
        assert_eq!(
            strip_web_subpath("/other"),
            Err(SubpathError::OutsideMountPrefix)
        );
        assert_eq!(
            strip_web_subpath("/elysianfields/../secret"),
            Err(SubpathError::ParentTraversal)
        );
    }

    #[test]
    fn target_classifications_are_exhaustive() {
        assert_eq!(BuildTarget::NativeLinux.scope_key(), "desktop");
        assert_eq!(BuildTarget::NativeMacOs.scope_key(), "desktop");
        assert_eq!(BuildTarget::NativeWindows.scope_key(), "desktop");
        assert_eq!(BuildTarget::BrowserWasm.scope_key(), "wasm");
        assert_eq!(BuildTarget::MobileAndroid.scope_key(), "mobile");
        assert_eq!(BuildTarget::MobileIos.scope_key(), "mobile");
        assert!(BuildTarget::BrowserWasm.uses_web_subpath());
        assert!(!BuildTarget::NativeLinux.uses_web_subpath());
    }
}
