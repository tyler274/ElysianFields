#![forbid(unsafe_code)]
//! Pure-Rust COOP/COEP/CORP cross-origin isolation header builder and fail-closed verifier.
//!
//! Required for `SharedArrayBuffer` and high-precision browser timers without weakening
//! strict CSP guarantees. Pure ASCII, zero extra dependencies, and `wasm32`-clean.

use std::fmt;

/// Canonical header name for Cross-Origin-Opener-Policy.
pub const COOP_HEADER_NAME: &str = "Cross-Origin-Opener-Policy";
/// Required value for strict same-origin opener isolation.
pub const COOP_SAME_ORIGIN: &str = "same-origin";

/// Canonical header name for Cross-Origin-Embedder-Policy.
pub const COEP_HEADER_NAME: &str = "Cross-Origin-Embedder-Policy";
/// Required value for strict embedder isolation.
pub const COEP_REQUIRE_CORP: &str = "require-corp";

/// Canonical header name for Cross-Origin-Resource-Policy.
pub const CORP_HEADER_NAME: &str = "Cross-Origin-Resource-Policy";
/// Recommended value restricting cross-origin reads to the owning origin.
pub const CORP_SAME_ORIGIN: &str = "same-origin";

/// Single policy defect reported by [`verify_isolation_headers`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CrossOriginIsolationViolation {
    /// Header name or value contained ASCII/Unicode control characters (CRLF/NUL injection guard).
    ControlCharacterInHeader { header: String },
    /// An isolation header had an empty or whitespace-only value.
    EmptyHeaderValue { header: String },
    /// The same isolation header appeared more than once.
    DuplicateHeader { header: String },
    /// A required isolation header was absent.
    MissingRequiredHeader { header: &'static str },
    /// An isolation header carried an unsafe or unexpected value.
    UnsafeOrUnexpectedValue {
        header: &'static str,
        value: String,
        expected: &'static str,
    },
}

impl fmt::Display for CrossOriginIsolationViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ControlCharacterInHeader { header } => {
                write!(f, "control character rejected in header '{header}'")
            }
            Self::EmptyHeaderValue { header } => {
                write!(f, "isolation header '{header}' must not be empty")
            }
            Self::DuplicateHeader { header } => {
                write!(f, "duplicate isolation header '{header}'")
            }
            Self::MissingRequiredHeader { header } => {
                write!(f, "missing required isolation header '{header}'")
            }
            Self::UnsafeOrUnexpectedValue {
                header,
                value,
                expected,
            } => write!(
                f,
                "isolation header '{header}' has unsafe value '{value}'; expected '{expected}'"
            ),
        }
    }
}

/// Aggregated failure returned when cross-origin isolation header verification fails closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossOriginIsolationError {
    pub violations: Vec<CrossOriginIsolationViolation>,
}

impl fmt::Display for CrossOriginIsolationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("cross-origin isolation validation failed: ")?;
        for (idx, violation) in self.violations.iter().enumerate() {
            if idx > 0 {
                f.write_str("; ")?;
            }
            write!(f, "{violation}")?;
        }
        Ok(())
    }
}

impl std::error::Error for CrossOriginIsolationError {}

/// Verified snapshot of canonical COOP/COEP (and optional CORP) isolation headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedIsolationHeaders {
    headers: Vec<(&'static str, &'static str)>,
    include_corp: bool,
}

impl VerifiedIsolationHeaders {
    /// Returns the verified canonical header pairs.
    #[must_use]
    pub fn headers(&self) -> &[(&'static str, &'static str)] {
        &self.headers
    }

    /// Returns `true` when `Cross-Origin-Resource-Policy: same-origin` was verified.
    #[must_use]
    pub const fn includes_corp(&self) -> bool {
        self.include_corp
    }

    /// Always `true` for a verified COOP+COEP header set.
    #[must_use]
    pub const fn is_cross_origin_isolated(&self) -> bool {
        true
    }
}

/// Builds the canonical COOP/COEP isolation headers, optionally including CORP.
#[must_use]
pub fn build_isolation_headers(include_corp: bool) -> Vec<(&'static str, &'static str)> {
    if include_corp {
        vec![
            (COOP_HEADER_NAME, COOP_SAME_ORIGIN),
            (COEP_HEADER_NAME, COEP_REQUIRE_CORP),
            (CORP_HEADER_NAME, CORP_SAME_ORIGIN),
        ]
    } else {
        vec![
            (COOP_HEADER_NAME, COOP_SAME_ORIGIN),
            (COEP_HEADER_NAME, COEP_REQUIRE_CORP),
        ]
    }
}

/// Verifies a response header list against strict COOP/COEP (and optional CORP) invariants.
///
/// Rejects empty, duplicate, control-character-bearing, missing, or unsafe/unexpected values
/// fail-closed. Unrelated response headers are ignored cleanly.
pub fn verify_isolation_headers(
    headers: &[(&str, &str)],
    require_corp: bool,
) -> Result<VerifiedIsolationHeaders, CrossOriginIsolationError> {
    let mut violations = Vec::new();
    let mut coop_seen = false;
    let mut coep_seen = false;
    let mut corp_seen = false;

    for &(raw_name, raw_value) in headers {
        let name_has_ctrl = raw_name.chars().any(char::is_control);
        let value_has_ctrl = raw_value.chars().any(char::is_control);

        let name_lower = raw_name.trim().to_ascii_lowercase();
        let canonical = if name_lower == COOP_HEADER_NAME.to_ascii_lowercase() {
            Some((COOP_HEADER_NAME, COOP_SAME_ORIGIN, &mut coop_seen))
        } else if name_lower == COEP_HEADER_NAME.to_ascii_lowercase() {
            Some((COEP_HEADER_NAME, COEP_REQUIRE_CORP, &mut coep_seen))
        } else if name_lower == CORP_HEADER_NAME.to_ascii_lowercase() {
            Some((CORP_HEADER_NAME, CORP_SAME_ORIGIN, &mut corp_seen))
        } else {
            None
        };

        let Some((canon_name, expected_val, seen_flag)) = canonical else {
            continue;
        };

        if name_has_ctrl || value_has_ctrl {
            violations.push(CrossOriginIsolationViolation::ControlCharacterInHeader {
                header: canon_name.to_owned(),
            });
            *seen_flag = true;
            continue;
        }

        if *seen_flag {
            violations.push(CrossOriginIsolationViolation::DuplicateHeader {
                header: canon_name.to_owned(),
            });
            continue;
        }
        *seen_flag = true;

        let value_trimmed = raw_value.trim();
        if value_trimmed.is_empty() {
            violations.push(CrossOriginIsolationViolation::EmptyHeaderValue {
                header: canon_name.to_owned(),
            });
            continue;
        }

        let value_lower = value_trimmed.to_ascii_lowercase();
        if value_lower != expected_val {
            violations.push(CrossOriginIsolationViolation::UnsafeOrUnexpectedValue {
                header: canon_name,
                value: value_lower,
                expected: expected_val,
            });
        }
    }

    if !coop_seen {
        violations.push(CrossOriginIsolationViolation::MissingRequiredHeader {
            header: COOP_HEADER_NAME,
        });
    }
    if !coep_seen {
        violations.push(CrossOriginIsolationViolation::MissingRequiredHeader {
            header: COEP_HEADER_NAME,
        });
    }
    if require_corp && !corp_seen {
        violations.push(CrossOriginIsolationViolation::MissingRequiredHeader {
            header: CORP_HEADER_NAME,
        });
    }

    if !violations.is_empty() {
        return Err(CrossOriginIsolationError { violations });
    }

    Ok(VerifiedIsolationHeaders {
        headers: build_isolation_headers(corp_seen),
        include_corp: corp_seen,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_builders_verify_cleanly_with_and_without_corp() {
        let with_corp = build_isolation_headers(true);
        let verified = verify_isolation_headers(&with_corp, true).expect("valid COOP/COEP/CORP");
        assert!(verified.is_cross_origin_isolated());
        assert!(verified.includes_corp());
        assert_eq!(verified.headers(), with_corp.as_slice());

        let without_corp = build_isolation_headers(false);
        let verified_no_corp =
            verify_isolation_headers(&without_corp, false).expect("valid COOP/COEP");
        assert!(verified_no_corp.is_cross_origin_isolated());
        assert!(!verified_no_corp.includes_corp());
        assert_eq!(verified_no_corp.headers(), without_corp.as_slice());

        let err = verify_isolation_headers(&without_corp, true).expect_err("CORP required");
        assert_eq!(
            err.violations,
            vec![CrossOriginIsolationViolation::MissingRequiredHeader {
                header: CORP_HEADER_NAME,
            }]
        );
    }

    #[test]
    fn rejects_empty_duplicate_control_and_unsafe_directives_fail_closed() {
        let empty = verify_isolation_headers(
            &[
                (COOP_HEADER_NAME, "   "),
                (COEP_HEADER_NAME, ""),
                (CORP_HEADER_NAME, " "),
            ],
            true,
        )
        .expect_err("empty header values");
        assert_eq!(empty.violations.len(), 3);
        assert!(
            empty
                .violations
                .iter()
                .all(|v| matches!(v, CrossOriginIsolationViolation::EmptyHeaderValue { .. }))
        );

        let dup = verify_isolation_headers(
            &[
                ("cross-origin-opener-policy", "same-origin"),
                ("Cross-Origin-Opener-Policy", "same-origin"),
                (COEP_HEADER_NAME, COEP_REQUIRE_CORP),
            ],
            false,
        )
        .expect_err("duplicate COOP");
        assert!(
            dup.violations
                .contains(&CrossOriginIsolationViolation::DuplicateHeader {
                    header: COOP_HEADER_NAME.to_owned(),
                })
        );

        let ctrl = verify_isolation_headers(
            &[
                (COOP_HEADER_NAME, "same-origin\r\nX-Injected: 1"),
                (COEP_HEADER_NAME, COEP_REQUIRE_CORP),
            ],
            false,
        )
        .expect_err("CRLF injection");
        assert!(ctrl.violations.contains(
            &CrossOriginIsolationViolation::ControlCharacterInHeader {
                header: COOP_HEADER_NAME.to_owned(),
            }
        ));

        let unsafe_vals = verify_isolation_headers(
            &[
                (COOP_HEADER_NAME, "unsafe-none"),
                (COEP_HEADER_NAME, "credentialless"),
                (CORP_HEADER_NAME, "cross-origin"),
            ],
            true,
        )
        .expect_err("unsafe values");
        assert_eq!(unsafe_vals.violations.len(), 3);
        assert!(unsafe_vals.violations.iter().all(|v| matches!(
            v,
            CrossOriginIsolationViolation::UnsafeOrUnexpectedValue { .. }
        )));
    }
}
