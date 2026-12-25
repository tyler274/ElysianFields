//! Recursive RFC 6901 JSON-pointer state diffing and canonical FNV-1a hashing.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(crate) const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
pub(crate) const FNV_PRIME: u64 = 0x0100_0000_01b3;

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
    diff_recursive(oracle, step, "", expected, actual, &mut out);
    out
}

fn diff_recursive(
    oracle: &str,
    step: usize,
    path: &str,
    expected: &Value,
    actual: &Value,
    out: &mut Vec<StateDivergence>,
) {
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
                    (Some(e), Some(a)) => diff_recursive(oracle, step, &child_path, e, a, out),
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
    hash_json_value(&mut hasher, value);
    hasher.finish()
}

fn hash_json_value(hasher: &mut Fnv1a, value: &Value) {
    match value {
        Value::Null => hasher.write_byte(0x00),
        Value::Bool(false) => hasher.write_byte(0x01),
        Value::Bool(true) => hasher.write_byte(0x02),
        Value::Number(num) => {
            hasher.write_byte(0x03);
            hasher.write_str(&num.to_string());
        }
        Value::String(text) => {
            hasher.write_byte(0x04);
            hasher.write_usize(text.len());
            hasher.write_bytes(text.as_bytes());
        }
        Value::Array(items) => {
            hasher.write_byte(0x05);
            hasher.write_usize(items.len());
            for item in items {
                hash_json_value(hasher, item);
            }
        }
        Value::Object(map) => {
            hasher.write_byte(0x06);
            hasher.write_usize(map.len());
            let mut keys: Vec<&str> = map.keys().map(String::as_str).collect();
            keys.sort_unstable();
            for key in keys {
                hasher.write_usize(key.len());
                hasher.write_bytes(key.as_bytes());
                if let Some(child) = map.get(key) {
                    hash_json_value(hasher, child);
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Fnv1a {
    state: u64,
}

impl Fnv1a {
    pub(crate) const fn new() -> Self {
        Self {
            state: FNV_OFFSET_BASIS,
        }
    }

    pub(crate) fn write_byte(&mut self, byte: u8) {
        self.state ^= u64::from(byte);
        self.state = self.state.wrapping_mul(FNV_PRIME);
    }

    pub(crate) fn write_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_byte(byte);
        }
    }

    pub(crate) fn write_str(&mut self, text: &str) {
        self.write_bytes(text.as_bytes());
    }

    pub(crate) fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    pub(crate) fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    pub(crate) const fn finish(self) -> u64 {
        self.state
    }
}

/// Deterministic SplitMix64 PRNG used across oracles and fuzzing campaigns.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    pub(crate) const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub(crate) const fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub(crate) fn next_usize(&mut self, upper_exclusive: usize) -> usize {
        if upper_exclusive == 0 {
            return 0;
        }
        usize::try_from(self.next_u64() % (upper_exclusive as u64)).unwrap_or(0)
    }
}
