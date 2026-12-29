#![forbid(unsafe_code)]
//! Pure-integer CR 613 layer/sublayer ordering keys, SBA iteration cap clamping,
//! and trigger-queue depth bounds with exact admission conservation.
//!
//! Reuses `ef_layer_dependency_solver` layer bounds and
//! `crate::schedule::MAX_SBA_FIXED_POINT_ITERATIONS` with zero floats, zero
//! unordered maps, zero wall-clock reads, and zero PRNG state.

use ef_layer_dependency_solver::{
    Layer, MAX_CR613_LAYER_INDEX, MIN_CR613_LAYER_INDEX, cr613_layer_index_of,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::schedule::MAX_SBA_FIXED_POINT_ITERATIONS;

/// Minimum allowed CR 613 sublayer ASCII byte (`b'a'`).
pub const MIN_CR613_SUBLAYER: u8 = b'a';

/// Maximum allowed CR 613 sublayer ASCII byte (`b'e'`).
pub const MAX_CR613_SUBLAYER: u8 = b'e';

/// Minimum allowed SBA fixed-point iteration cap.
pub const MIN_SBA_ITERATIONS: u32 = 1;

/// Maximum allowed SBA fixed-point iteration cap.
pub const MAX_SBA_ITERATIONS: u32 = 1_024;

/// Default SBA fixed-point iteration cap aligned with `MAX_SBA_FIXED_POINT_ITERATIONS`.
pub const DEFAULT_SBA_ITERATION_CAP: u32 = MAX_SBA_FIXED_POINT_ITERATIONS as u32;

/// Minimum allowed pending trigger-queue depth cap.
pub const MIN_TRIGGER_QUEUE_CAP: u32 = 1;

/// Maximum allowed pending trigger-queue depth cap.
pub const MAX_TRIGGER_QUEUE_CAP: u32 = 4_096;

/// Default pending trigger-queue depth cap.
pub const DEFAULT_TRIGGER_QUEUE_CAP: u32 = 256;

/// Exact count of unconditional zero-escape Kani harnesses defined in this module.
pub const RULES_ECS_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

const SUBLAYER_STRIDE: u16 = 8;

const _: () = {
    assert!(MIN_CR613_LAYER_INDEX == 1);
    assert!(MAX_CR613_LAYER_INDEX == 7);
    assert!(MIN_CR613_SUBLAYER == b'a');
    assert!(MAX_CR613_SUBLAYER == b'e');
    assert!(MIN_SBA_ITERATIONS == 1);
    assert!(DEFAULT_SBA_ITERATION_CAP >= MIN_SBA_ITERATIONS);
    assert!(DEFAULT_SBA_ITERATION_CAP <= MAX_SBA_ITERATIONS);
    assert!(MIN_TRIGGER_QUEUE_CAP == 1);
    assert!(DEFAULT_TRIGGER_QUEUE_CAP >= MIN_TRIGGER_QUEUE_CAP);
    assert!(DEFAULT_TRIGGER_QUEUE_CAP <= MAX_TRIGGER_QUEUE_CAP);
};

/// Fail-closed validation errors for CR 613 ordering and rules-loop bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RulesEcsBoundsError {
    /// Layer index fell outside `MIN_CR613_LAYER_INDEX..=MAX_CR613_LAYER_INDEX`.
    #[error("CR 613 layer {layer} out of bounds ({min}..={max})")]
    InvalidCr613Layer {
        /// Requested layer number.
        layer: u8,
        /// Inclusive minimum layer number.
        min: u8,
        /// Inclusive maximum layer number.
        max: u8,
    },
    /// Sublayer byte fell outside `b'a'..=b'e'`.
    #[error("CR 613 sublayer byte {sublayer} out of bounds ({min}..={max})")]
    InvalidCr613Sublayer {
        /// Requested sublayer ASCII byte.
        sublayer: u8,
        /// Inclusive minimum byte (`b'a'`).
        min: u8,
        /// Inclusive maximum byte (`b'e'`).
        max: u8,
    },
    /// SBA iteration cap fell outside `MIN_SBA_ITERATIONS..=MAX_SBA_ITERATIONS`.
    #[error("SBA iteration cap {cap} out of bounds ({min}..={max})")]
    InvalidSbaIterationCap {
        /// Requested iteration cap.
        cap: u32,
        /// Inclusive minimum cap.
        min: u32,
        /// Inclusive maximum cap.
        max: u32,
    },
}

/// Maps ASCII sublayer byte `b'a'..=b'e'` to rank `0..=4`.
#[must_use]
pub const fn cr613_sublayer_rank_pure(sublayer: u8) -> Option<u8> {
    if sublayer >= MIN_CR613_SUBLAYER && sublayer <= MAX_CR613_SUBLAYER {
        Some(sublayer - MIN_CR613_SUBLAYER)
    } else {
        None
    }
}

/// Computes an injective, strictly order-preserving sort key for `(layer, sublayer)`.
///
/// Accepts `layer` in `1..=7` and `sublayer` in `b'a'..=b'e'`, returning
/// `layer * 8 + sublayer_rank` inside `8..=60`.
pub const fn cr613_layer_sort_key_pure(
    layer: u8,
    sublayer: u8,
) -> Result<u16, RulesEcsBoundsError> {
    if layer < MIN_CR613_LAYER_INDEX || layer > MAX_CR613_LAYER_INDEX {
        return Err(RulesEcsBoundsError::InvalidCr613Layer {
            layer,
            min: MIN_CR613_LAYER_INDEX,
            max: MAX_CR613_LAYER_INDEX,
        });
    }
    let Some(rank) = cr613_sublayer_rank_pure(sublayer) else {
        return Err(RulesEcsBoundsError::InvalidCr613Sublayer {
            sublayer,
            min: MIN_CR613_SUBLAYER,
            max: MAX_CR613_SUBLAYER,
        });
    };
    Ok((layer as u16) * SUBLAYER_STRIDE + (rank as u16))
}

/// Maps a solver [`Layer`] variant to its canonical CR 613 sort key, or `None`
/// for post-object CR 613.10/613.11 layers.
#[must_use]
pub const fn cr613_sort_key_of_solver_layer(layer: Layer) -> Option<u16> {
    let Some(layer_idx) = cr613_layer_index_of(layer) else {
        return None;
    };
    let sublayer = match layer {
        Layer::Layer1a | Layer::Layer7a => b'a',
        Layer::Layer1b | Layer::Layer7b => b'b',
        Layer::Layer7c => b'c',
        Layer::Layer7d => b'd',
        Layer::Layer7e => b'e',
        _ => b'a',
    };
    match cr613_layer_sort_key_pure(layer_idx, sublayer) {
        Ok(key) => Some(key),
        Err(_) => None,
    }
}

/// Clamps an SBA fixed-point iteration cap into `MIN_SBA_ITERATIONS..=MAX_SBA_ITERATIONS`.
#[must_use]
pub const fn clamp_sba_iteration_cap_pure(raw_cap: u32) -> u32 {
    if raw_cap < MIN_SBA_ITERATIONS {
        MIN_SBA_ITERATIONS
    } else if raw_cap > MAX_SBA_ITERATIONS {
        MAX_SBA_ITERATIONS
    } else {
        raw_cap
    }
}

/// Fail-closed validator for an SBA fixed-point iteration cap.
pub const fn validate_sba_iteration_cap(raw_cap: u32) -> Result<u32, RulesEcsBoundsError> {
    if raw_cap >= MIN_SBA_ITERATIONS && raw_cap <= MAX_SBA_ITERATIONS {
        Ok(raw_cap)
    } else {
        Err(RulesEcsBoundsError::InvalidSbaIterationCap {
            cap: raw_cap,
            min: MIN_SBA_ITERATIONS,
            max: MAX_SBA_ITERATIONS,
        })
    }
}

/// Advances an SBA iteration counter by at most one step under a clamped cap.
///
/// Returns `(next_iteration, capped)` where `next_iteration <= eff_cap` and
/// `capped == true` when the counter has reached or exceeded the effective cap.
#[must_use]
pub const fn step_sba_iteration_pure(current: u32, requested_cap: u32) -> (u32, bool) {
    let eff_cap = clamp_sba_iteration_cap_pure(requested_cap);
    if current >= eff_cap {
        (eff_cap, true)
    } else {
        let next = current + 1;
        (next, next >= eff_cap)
    }
}

/// Clamps a trigger-queue depth cap into `MIN_TRIGGER_QUEUE_CAP..=MAX_TRIGGER_QUEUE_CAP`.
#[must_use]
pub const fn clamp_trigger_queue_cap_pure(raw_cap: u32) -> u32 {
    if raw_cap < MIN_TRIGGER_QUEUE_CAP {
        MIN_TRIGGER_QUEUE_CAP
    } else if raw_cap > MAX_TRIGGER_QUEUE_CAP {
        MAX_TRIGGER_QUEUE_CAP
    } else {
        raw_cap
    }
}

/// Result of bounded trigger-queue admission preserving exact count conservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerQueueAdmission {
    /// Resulting queue depth (`<= eff_cap`).
    pub new_depth: u32,
    /// Incoming triggers admitted into the queue.
    pub admitted: u32,
    /// Incoming triggers dropped because the queue reached its cap.
    pub dropped: u32,
}

/// Admits incoming triggers into a bounded queue with exact conservation.
///
/// Guarantees:
/// - `new_depth <= clamp_trigger_queue_cap_pure(requested_cap)`.
/// - `admitted + dropped == incoming`.
/// - `min(current_depth, eff_cap) + admitted == new_depth`.
#[must_use]
pub const fn admit_triggers_bounded_pure(
    current_depth: u32,
    incoming: u32,
    requested_cap: u32,
) -> TriggerQueueAdmission {
    let eff_cap = clamp_trigger_queue_cap_pure(requested_cap);
    let eff_current = if current_depth <= eff_cap {
        current_depth
    } else {
        eff_cap
    };
    let headroom = eff_cap - eff_current;
    let admitted = if incoming <= headroom {
        incoming
    } else {
        headroom
    };
    let dropped = incoming - admitted;
    TriggerQueueAdmission {
        new_depth: eff_current + admitted,
        admitted,
        dropped,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_cr613_layer_sublayer_key_strict_order() {
        let l1: u8 = kani::any();
        let s1: u8 = kani::any();
        let l2: u8 = kani::any();
        let s2: u8 = kani::any();

        let r1 = cr613_layer_sort_key_pure(l1, s1);
        let r2 = cr613_layer_sort_key_pure(l2, s2);

        let v1 = l1 >= MIN_CR613_LAYER_INDEX
            && l1 <= MAX_CR613_LAYER_INDEX
            && s1 >= MIN_CR613_SUBLAYER
            && s1 <= MAX_CR613_SUBLAYER;
        let v2 = l2 >= MIN_CR613_LAYER_INDEX
            && l2 <= MAX_CR613_LAYER_INDEX
            && s2 >= MIN_CR613_SUBLAYER
            && s2 <= MAX_CR613_SUBLAYER;

        assert_eq!(r1.is_ok(), v1);
        assert_eq!(r2.is_ok(), v2);

        if let (Ok(k1), Ok(k2)) = (r1, r2) {
            assert!(k1 >= SUBLAYER_STRIDE && k1 <= 60);
            assert!(k2 >= SUBLAYER_STRIDE && k2 <= 60);
            let pair_lt = (l1, s1) < (l2, s2);
            let pair_eq = (l1, s1) == (l2, s2);
            assert_eq!(k1 < k2, pair_lt);
            assert_eq!(k1 == k2, pair_eq);
        }
    }

    #[kani::proof]
    fn kani_sba_cap_and_trigger_queue_bounds_conservation() {
        let raw_sba_cap: u32 = kani::any();
        let current_sba: u32 = kani::any();
        let current_q: u32 = kani::any();
        let incoming_q: u32 = kani::any();
        let raw_q_cap: u32 = kani::any();

        let eff_sba_cap = clamp_sba_iteration_cap_pure(raw_sba_cap);
        assert!(eff_sba_cap >= MIN_SBA_ITERATIONS && eff_sba_cap <= MAX_SBA_ITERATIONS);
        assert_eq!(clamp_sba_iteration_cap_pure(eff_sba_cap), eff_sba_cap);
        assert_eq!(
            validate_sba_iteration_cap(raw_sba_cap).is_ok(),
            eff_sba_cap == raw_sba_cap
        );

        let (next_sba, capped) = step_sba_iteration_pure(current_sba, raw_sba_cap);
        assert!(next_sba <= eff_sba_cap);
        assert_eq!(capped, next_sba >= eff_sba_cap);
        if current_sba < eff_sba_cap {
            assert_eq!(next_sba, current_sba + 1);
        } else {
            assert_eq!(next_sba, eff_sba_cap);
        }

        let eff_q_cap = clamp_trigger_queue_cap_pure(raw_q_cap);
        assert!(eff_q_cap >= MIN_TRIGGER_QUEUE_CAP && eff_q_cap <= MAX_TRIGGER_QUEUE_CAP);
        assert_eq!(clamp_trigger_queue_cap_pure(eff_q_cap), eff_q_cap);

        let admission = admit_triggers_bounded_pure(current_q, incoming_q, raw_q_cap);
        assert!(admission.new_depth <= eff_q_cap);
        assert_eq!(
            (admission.admitted as u64) + (admission.dropped as u64),
            incoming_q as u64
        );
        let eff_current = if current_q <= eff_q_cap {
            current_q
        } else {
            eff_q_cap
        };
        assert_eq!(
            (eff_current as u64) + (admission.admitted as u64),
            admission.new_depth as u64
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cr613_keys_strictly_order_layers_and_sublayers() {
        let k1a = cr613_layer_sort_key_pure(1, b'a').expect("1a");
        let k1b = cr613_layer_sort_key_pure(1, b'b').expect("1b");
        let k2a = cr613_layer_sort_key_pure(2, b'a').expect("2a");
        let k7a = cr613_layer_sort_key_pure(7, b'a').expect("7a");
        let k7e = cr613_layer_sort_key_pure(7, b'e').expect("7e");
        assert!(k1a < k1b && k1b < k2a && k2a < k7a && k7a < k7e);

        assert_eq!(
            cr613_layer_sort_key_pure(0, b'a'),
            Err(RulesEcsBoundsError::InvalidCr613Layer {
                layer: 0,
                min: MIN_CR613_LAYER_INDEX,
                max: MAX_CR613_LAYER_INDEX,
            })
        );
        assert_eq!(
            cr613_layer_sort_key_pure(4, b'f'),
            Err(RulesEcsBoundsError::InvalidCr613Sublayer {
                sublayer: b'f',
                min: MIN_CR613_SUBLAYER,
                max: MAX_CR613_SUBLAYER,
            })
        );
    }

    #[test]
    fn solver_layer_enum_keys_are_monotone() {
        let ordered = [
            Layer::Layer1a,
            Layer::Layer1b,
            Layer::Layer2,
            Layer::Layer3,
            Layer::Layer4,
            Layer::Layer5,
            Layer::Layer6,
            Layer::Layer7a,
            Layer::Layer7b,
            Layer::Layer7c,
            Layer::Layer7d,
            Layer::Layer7e,
        ];
        let mut prev = 0_u16;
        for layer in ordered {
            let key = cr613_sort_key_of_solver_layer(layer).expect("object layer key");
            assert!(key > prev, "{layer:?} key {key} must exceed {prev}");
            prev = key;
        }
    }

    #[test]
    fn sba_cap_and_trigger_queue_conservation_hold() {
        assert_eq!(clamp_sba_iteration_cap_pure(0), MIN_SBA_ITERATIONS);
        assert_eq!(
            clamp_sba_iteration_cap_pure(DEFAULT_SBA_ITERATION_CAP),
            MAX_SBA_FIXED_POINT_ITERATIONS as u32
        );
        assert_eq!(clamp_sba_iteration_cap_pure(u32::MAX), MAX_SBA_ITERATIONS);
        assert_eq!(step_sba_iteration_pure(0, 2), (1, false));
        assert_eq!(step_sba_iteration_pure(1, 2), (2, true));
        assert_eq!(step_sba_iteration_pure(99, 2), (2, true));

        let adm = admit_triggers_bounded_pure(250, 20, DEFAULT_TRIGGER_QUEUE_CAP);
        assert_eq!(adm.new_depth, 256);
        assert_eq!(adm.admitted, 6);
        assert_eq!(adm.dropped, 14);
    }
}
