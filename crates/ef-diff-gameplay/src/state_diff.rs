//! Recursive RFC 6901 JSON-pointer state diffing and canonical FNV-1a hashing.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Re-export canonical streaming FNV-1a 64-bit hasher from `ef_core::digest`.
pub(crate) use ef_core::digest::Fnv1a64Hasher as Fnv1a;
const MAX_JSON_DIFF_DEPTH: usize = 64;

/// Severity classification for a detected differential state divergence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DivergenceSeverity {
    /// Non-fatal diagnostic discrepancy (e.g. auxiliary trace annotation drift).
    Warning,
    /// Authoritative gameplay, rules, or redaction mismatch.
    Error,
}

/// Exact structured divergence pinpointed by an RFC 6901 JSON pointer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateDivergence {
    /// Name of the oracle or fuzzer pass that detected the mismatch.
    pub oracle: String,
    /// Zero-based step or check index within the oracle/fuzz run.
    pub step: usize,
    /// RFC 6901 JSON pointer identifying the exact diverging field.
    pub json_path: String,
    /// Canonical string representation of the expected value.
    pub expected: String,
    /// Canonical string representation of the actual value.
    pub actual: String,
    /// Divergence severity.
    pub severity: DivergenceSeverity,
}

/// Escapes a single RFC 6901 JSON pointer reference token (`~` -> `~0`, `/` -> `~1`).
#[must_use]
pub fn escape_json_pointer_token(token: &str) -> String {
    let mut out = String::with_capacity(token.len());
    for ch in token.chars() {
        match ch {
            '~' => out.push_str("~0"),
            '/' => out.push_str("~1"),
            _ => out.push(ch),
        }
    }
    out
}

/// Performs a recursive deterministic RFC 6901 JSON-pointer diff between `expected` and `actual`.
#[must_use]
pub fn diff_json_values(
    oracle: &str,
    step: usize,
    expected: &Value,
    actual: &Value,
) -> Vec<StateDivergence> {
    let mut out = Vec::new();
    diff_recursive(oracle, step, "", expected, actual, 0, &mut out);
    out
}

fn diff_recursive(
    oracle: &str,
    step: usize,
    path: &str,
    expected: &Value,
    actual: &Value,
    depth: usize,
    out: &mut Vec<StateDivergence>,
) {
    if depth > MAX_JSON_DIFF_DEPTH {
        if expected != actual {
            out.push(StateDivergence {
                oracle: oracle.to_owned(),
                step,
                json_path: path.to_owned(),
                expected: "<max_depth_exceeded>".to_owned(),
                actual: "<max_depth_exceeded>".to_owned(),
                severity: DivergenceSeverity::Error,
            });
        }
        return;
    }
    match (expected, actual) {
        (Value::Null, Value::Null) => {}
        (Value::Bool(e), Value::Bool(a)) if e == a => {}
        (Value::Number(e), Value::Number(a)) if e == a => {}
        (Value::String(e), Value::String(a)) if e == a => {}
        (Value::Array(exp_items), Value::Array(act_items)) => {
            if exp_items.len() != act_items.len() {
                out.push(StateDivergence {
                    oracle: oracle.to_owned(),
                    step,
                    json_path: path.to_owned(),
                    expected: format!("array(len={})", exp_items.len()),
                    actual: format!("array(len={})", act_items.len()),
                    severity: DivergenceSeverity::Error,
                });
            }
            let common = exp_items.len().min(act_items.len());
            for idx in 0..common {
                let child_path = format!("{path}/{idx}");
                diff_recursive(
                    oracle,
                    step,
                    &child_path,
                    &exp_items[idx],
                    &act_items[idx],
                    depth.saturating_add(1),
                    out,
                );
            }
        }
        (Value::Object(exp_map), Value::Object(act_map)) => {
            let mut all_keys: BTreeSet<&str> = BTreeSet::new();
            for key in exp_map.keys() {
                let _ = all_keys.insert(key.as_str());
            }
            for key in act_map.keys() {
                let _ = all_keys.insert(key.as_str());
            }
            for key in all_keys {
                let child_path = format!("{path}/{}", escape_json_pointer_token(key));
                match (exp_map.get(key), act_map.get(key)) {
                    (Some(e), Some(a)) => diff_recursive(
                        oracle,
                        step,
                        &child_path,
                        e,
                        a,
                        depth.saturating_add(1),
                        out,
                    ),
                    (Some(e), None) => out.push(StateDivergence {
                        oracle: oracle.to_owned(),
                        step,
                        json_path: child_path,
                        expected: format_compact(e),
                        actual: "<missing>".to_owned(),
                        severity: DivergenceSeverity::Error,
                    }),
                    (None, Some(a)) => out.push(StateDivergence {
                        oracle: oracle.to_owned(),
                        step,
                        json_path: child_path,
                        expected: "<missing>".to_owned(),
                        actual: format_compact(a),
                        severity: DivergenceSeverity::Error,
                    }),
                    (None, None) => {}
                }
            }
        }
        _ => out.push(StateDivergence {
            oracle: oracle.to_owned(),
            step,
            json_path: path.to_owned(),
            expected: format_compact(expected),
            actual: format_compact(actual),
            severity: DivergenceSeverity::Error,
        }),
    }
}

fn format_compact(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "<unserializable>".to_owned())
}

/// Computes a deterministic canonical FNV-1a 64-bit hash over a JSON value (object keys sorted).
#[must_use]
pub fn fnv1a_json_hash(value: &Value) -> u64 {
    let mut hasher = Fnv1a::new();
    hash_json_value(&mut hasher, value, 0);
    hasher.finish()
}

fn hash_json_value(hasher: &mut Fnv1a, value: &Value, depth: usize) {
    if depth > MAX_JSON_DIFF_DEPTH {
        hasher.write_u8(0xFE);
        return;
    }
    match value {
        Value::Null => hasher.write_u8(0x00),
        Value::Bool(false) => hasher.write_u8(0x01),
        Value::Bool(true) => hasher.write_u8(0x02),
        Value::Number(num) => {
            hasher.write_u8(0x03);
            hasher.write_bytes(num.to_string().as_bytes());
        }
        Value::String(text) => {
            hasher.write_u8(0x04);
            hasher.write_str(text);
        }
        Value::Array(items) => {
            hasher.write_u8(0x05);
            hasher.write_u64(items.len() as u64);
            for item in items {
                hash_json_value(hasher, item, depth.saturating_add(1));
            }
        }
        Value::Object(map) => {
            hasher.write_u8(0x06);
            hasher.write_u64(map.len() as u64);
            let mut keys: Vec<&str> = map.keys().map(String::as_str).collect();
            keys.sort_unstable();
            for key in keys {
                hasher.write_str(key);
                if let Some(child) = map.get(key) {
                    hash_json_value(hasher, child, depth.saturating_add(1));
                }
            }
        }
    }
}

/// Re-export canonical deterministic PRNG directly from `ef_core::prng`.
pub(crate) use ef_core::prng::SplitMix64;

/// Crate-local modulo helper preserving exact historical `next_u64() % upper` sampling.
pub(crate) trait SplitMixModExt {
    fn next_usize(&mut self, upper_exclusive: usize) -> usize;
}

impl SplitMixModExt for SplitMix64 {
    fn next_usize(&mut self, upper_exclusive: usize) -> usize {
        if upper_exclusive == 0 {
            return 0;
        }
        usize::try_from(self.next_u64() % (upper_exclusive as u64)).unwrap_or(0)
    }
}
