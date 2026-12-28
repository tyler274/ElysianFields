//! Pure deterministic integer math helpers (square root, sine, cosine, atan2)
//! for cross-platform / `wasm32` reproducibility without floating-point ops.

/// Integer basis-point unit (`1.0 == 10_000 bps`).
pub const BPS_ONE: i32 = 10_000;

/// Full circle in decidegrees (`360.0 deg == 3600 ddeg`).
pub const FULL_CIRCLE_DDEG: i32 = 3_600;

/// Quarter-circle sine lookup table in basis points (`0..=90 deg`, step `5 deg`, 19 entries).
const SIN_LUT_5DEG: [i32; 19] = [
    0,      // 0 deg
    872,    // 5 deg
    1_736,  // 10 deg
    2_588,  // 15 deg
    3_420,  // 20 deg
    4_226,  // 25 deg
    5_000,  // 30 deg
    5_736,  // 35 deg
    6_428,  // 40 deg
    7_071,  // 45 deg
    7_660,  // 50 deg
    8_192,  // 55 deg
    8_660,  // 60 deg
    9_063,  // 65 deg
    9_397,  // 70 deg
    9_659,  // 75 deg
    9_848,  // 80 deg
    9_962,  // 85 deg
    10_000, // 90 deg
];

/// Integer floor square root using Newton's method on `u128`.
#[must_use]
pub fn isqrt_u128(n: u128) -> u64 {
    if n < 2 {
        return n as u64;
    }
    let mut x = 1u128 << (128u32 - n.leading_zeros()).div_ceil(2);
    loop {
        let next = (x + n / x) >> 1;
        if next >= x {
            return x as u64;
        }
        x = next;
    }
}

/// Computes Euclidean distance in integer pixels (rounded to nearest integer via `isqrt`).
#[must_use]
pub fn distance_px(ax: i32, ay: i32, bx: i32, by: i32) -> u32 {
    let dx = i64::from(bx) - i64::from(ax);
    let dy = i64::from(by) - i64::from(ay);
    let adx = u128::from(dx.unsigned_abs());
    let ady = u128::from(dy.unsigned_abs());
    let dist_sq = adx
        .saturating_mul(adx)
        .saturating_add(ady.saturating_mul(ady));
    let d = isqrt_u128(dist_sq);
    u32::try_from(d).unwrap_or(u32::MAX)
}

/// Normalizes an angle in decidegrees to `0..3600`.
#[must_use]
pub fn normalize_ddeg(ddeg: i32) -> u16 {
    ddeg.rem_euclid(FULL_CIRCLE_DDEG) as u16
}

/// Mirrors a screen-space decidegree angle horizontally across the vertical axis.
/// (`0 deg -> 180 deg`, `90 deg -> 90 deg`, `270 deg -> 270 deg`, `210 deg -> 330 deg`.)
#[must_use]
pub fn mirror_ddeg_horizontal(ddeg: u16) -> u16 {
    normalize_ddeg(1_800 - i32::from(ddeg))
}

/// First-quadrant sine (`0..=900` ddeg) via linear interpolation over `SIN_LUT_5DEG`.
#[must_use]
fn sin_q1_bps(ddeg: i32) -> i32 {
    let clamped = ddeg.clamp(0, 900);
    let idx = (clamped / 50) as usize;
    let rem = clamped % 50;
    if idx >= SIN_LUT_5DEG.len() - 1 {
        return SIN_LUT_5DEG[SIN_LUT_5DEG.len() - 1];
    }
    let a = SIN_LUT_5DEG[idx];
    let b = SIN_LUT_5DEG[idx + 1];
    a + (b - a) * rem / 50
}

/// Deterministic sine in basis points (`-10_000..=10_000`) for decidegree angle.
#[must_use]
pub fn sin_bps(ddeg: i32) -> i32 {
    let norm = ddeg.rem_euclid(FULL_CIRCLE_DDEG);
    match norm {
        0..=900 => sin_q1_bps(norm),
        901..=1_800 => sin_q1_bps(1_800 - norm),
        1_801..=2_700 => -sin_q1_bps(norm - 1_800),
        _ => -sin_q1_bps(3_600 - norm),
    }
}

/// Deterministic cosine in basis points (`-10_000..=10_000`) for decidegree angle.
#[must_use]
pub fn cos_bps(ddeg: i32) -> i32 {
    sin_bps(ddeg.rem_euclid(FULL_CIRCLE_DDEG) + 900)
}

/// Deterministic screen-space `atan2(dy, dx)` returning decidegrees in `0..3600`.
/// (`0` = +X right, `900` = +Y down, `1800` = -X left, `2700` = -Y up.)
#[must_use]
pub fn atan2_ddeg(dy: i32, dx: i32) -> u16 {
    if dx == 0 && dy == 0 {
        return 0;
    }
    let ax = i64::from(dx).unsigned_abs();
    let ay = i64::from(dy).unsigned_abs();

    // First-octant angle in decidegrees (0..=450) via binary search against
    // sin/cos ratios: tan(theta) = sin(theta)/cos(theta) vs ay/ax.
    let (minor, major, swapped) = if ay <= ax {
        (ay, ax, false)
    } else {
        (ax, ay, true)
    };

    let mut lo = 0i32;
    let mut hi = 450i32;
    let lhs_base = u128::from(minor);
    let rhs_base = u128::from(major);
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let s = sin_q1_bps(mid) as u128;
        let c = sin_q1_bps(900 - mid) as u128;
        // Check sin/cos <= minor/major  <=>  major * sin <= minor * cos
        if rhs_base.saturating_mul(s) <= lhs_base.saturating_mul(c) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }

    let q1 = if swapped { 900 - lo } else { lo };
    let angle = match (dx >= 0, dy >= 0) {
        (true, true) => q1,
        (false, true) => 1_800 - q1,
        (false, false) => 1_800 + q1,
        (true, false) => 3_600 - q1,
    };
    normalize_ddeg(angle)
}

/// Checks whether `angle_ddeg` lies within the clockwise arc `[start_ddeg, end_ddeg]`
/// wrapping cleanly across `3600 -> 0`.
#[must_use]
pub fn angle_in_arc(angle_ddeg: u16, start_ddeg: u16, end_ddeg: u16) -> bool {
    if start_ddeg <= end_ddeg {
        angle_ddeg >= start_ddeg && angle_ddeg <= end_ddeg
    } else {
        angle_ddeg >= start_ddeg || angle_ddeg <= end_ddeg
    }
}
