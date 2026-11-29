// Copyright (c) 2017-2023, Arm Limited.
// SPDX-License-Identifier: MIT
//
// Port of the scalar sinf/cosf/powf/expf kernels in Arm optimized-routines v24.01.
// Keep the non-intrinsic range reduction and the original arithmetic grouping.

use super::arm_tables::*;

pub(super) fn sin(x: f32) -> f32 {
    trig(x, false)
}

pub(super) fn cos(x: f32) -> f32 {
    trig(x, true)
}

fn trig(input: f32, cosine: bool) -> f32 {
    // The original dispatch compares only the most significant 11 magnitude bits.
    let magnitude = (input.to_bits() >> 20) & 0x7ff;
    if magnitude < (0x3f49_0fdb >> 20) {
        if magnitude < (0x3980_0000 >> 20) {
            return if cosine { 1.0 } else { input };
        }
        let x = f64::from(input);
        return trig_poly(x, x * x, cosine, false);
    }
    let (x, quadrant, sign_quadrant) = if magnitude < (120.0_f32.to_bits() >> 20) {
        let x = f64::from(input);
        let scaled = x * SCALED_INV_HALF_PI;
        let quadrant = ((scaled as i32) + 0x80_0000) >> 24;
        (x - f64::from(quadrant) * HALF_PI, quadrant, quadrant)
    } else if input.is_finite() {
        let (x, quadrant) = reduce_large(input.to_bits());
        (x, quadrant, quadrant + (input.to_bits() >> 31) as i32)
    } else {
        return f32::NAN;
    };

    let sign = [1.0, -1.0, -1.0, 1.0][(sign_quadrant & 3) as usize];
    trig_poly(
        x * sign,
        x * x,
        cosine ^ (quadrant & 1 != 0),
        sign_quadrant & 2 != 0,
    )
}

fn reduce_large(bits: u32) -> (f64, i32) {
    let table = &INVERSE_PI[((bits >> 26) & 15) as usize..];
    let significand = ((bits & 0xff_ffff) | 0x80_0000) << ((bits >> 23) & 7);
    let high = u64::from(significand.wrapping_mul(table[0]));
    let mid = u64::from(significand) * u64::from(table[4]);
    let low = u64::from(significand) * u64::from(table[8]);
    let fixed = ((low >> 32) | (high << 32)).wrapping_add(mid);
    let quadrant = fixed.wrapping_add(1 << 61) >> 62;
    let reduced = fixed.wrapping_sub(quadrant << 62) as i64;
    let radians = reduced as f64 * f64::from_bits(0x3c19_21fb_5444_2d18);
    (radians, quadrant as i32)
}

fn trig_poly(x: f64, x2: f64, cosine: bool, negate_cosine: bool) -> f32 {
    if cosine {
        let sign = if negate_cosine { -1.0 } else { 1.0 };
        let x4 = x2 * x2;
        let high = sign * C3 + x2 * (sign * C4);
        let low = sign * C0 + x2 * (sign * C1);
        let x6 = x4 * x2;
        let c = low + x4 * (sign * C2);
        (c + x6 * high) as f32
    } else {
        let x3 = x * x2;
        let high = S2 + x2 * S3;
        let x5 = x3 * x2;
        let s = x + x3 * S1;
        (s + x5 * high) as f32
    }
}

pub(super) fn pow(x: f32, y: f32) -> f32 {
    // These special values have no logarithmic range reduction. Use the
    // profile's Rust math library for their IEEE-754 results.
    if x == 0.0 || !x.is_finite() || y == 0.0 || !y.is_finite() {
        return fpmath::pow(x, y);
    }

    let mut bits = x.abs().to_bits();
    let negative = if x.is_sign_negative() {
        let exponent = ((y.to_bits() >> 23) & 0xff) as i32 - 127;
        if exponent < 0 {
            return f32::NAN;
        }
        if exponent < 24 {
            let places = 23 - exponent;
            if y.to_bits() & ((1 << places) - 1) != 0 {
                return f32::NAN;
            }
            (y.to_bits() >> places) & 1 != 0
        } else {
            false
        }
    } else {
        false
    };
    if x.is_subnormal() {
        bits = (x.abs() * 8_388_608.0).to_bits().wrapping_sub(23 << 23);
    }

    let exponent = f64::from(y) * log2_reduced(bits);
    let sign = u32::from(negative) << 31;
    if exponent > f64::from_bits(0x405f_ffff_ffd1_d571) {
        return f32::from_bits(sign | f32::INFINITY.to_bits());
    }
    if exponent <= -150.0 {
        return f32::from_bits(sign);
    }
    exp2_reduced(exponent, negative)
}

fn log2_reduced(bits: u32) -> f64 {
    let offset = bits.wrapping_sub(0x3f33_0000);
    let top = offset & 0xff80_0000;
    let z = f64::from(f32::from_bits(bits.wrapping_sub(top)));
    let (inverse, log_center) = LOG2[((offset >> 19) & 15) as usize];
    let exponent = (top as i32) >> 23;

    let r = z * inverse - 1.0;
    let y0 = log_center + f64::from(exponent);
    let r2 = r * r;
    let high = LOG2_POLY[0] * r + LOG2_POLY[1];
    let mid = LOG2_POLY[2] * r + LOG2_POLY[3];
    let r4 = r2 * r2;
    let low = LOG2_POLY[4] * r + y0;
    let low = mid * r2 + low;
    high * r4 + low
}

fn exp2_reduced(x: f64, negative: bool) -> f32 {
    // Adding the shift rounds onto the 1/32 grid. Its low bits pick a table
    // entry and adjust the scale's exponent without another rounding.
    const SHIFT: f64 = f64::from_bits(0x42e8_0000_0000_0000);
    let shifted = x + SHIFT;
    let bits = shifted.to_bits();
    let r = x - (shifted - SHIFT);
    exp2_polynomial(bits, r, negative, EXP2_POLY)
}

pub(super) fn exp(x: f32) -> f32 {
    const OVERFLOW_LIMIT: f32 = f32::from_bits(0x42b1_7217);
    const UNDERFLOW_LIMIT: f32 = f32::from_bits(0xc2cf_f1b4);
    const INV_LN2_X32: f64 = f64::from_bits(0x4047_1547_652b_82fe);
    const SHIFT: f64 = f64::from_bits(0x4338_0000_0000_0000);
    const SCALED_POLY: [f64; 3] = [
        EXP2_POLY[0] / (32.0 * 32.0 * 32.0),
        EXP2_POLY[1] / (32.0 * 32.0),
        EXP2_POLY[2] / 32.0,
    ];
    if x.is_nan() || x > OVERFLOW_LIMIT {
        return x + f32::INFINITY;
    }
    if x < UNDERFLOW_LIMIT {
        return 0.0;
    }

    // Use the shared exp2 scale table with a scaled remainder.
    let scaled = f64::from(x) * INV_LN2_X32;
    let rounded = scaled + SHIFT;
    let remainder = scaled - (rounded - SHIFT);
    exp2_polynomial(rounded.to_bits(), remainder, false, SCALED_POLY)
}

fn exp2_polynomial(bits: u64, r: f64, negative: bool, polynomial: [f64; 3]) -> f32 {
    let table = EXP2[(bits & 31) as usize];
    let scale_bits = table.wrapping_add(bits << 47) | (u64::from(negative) << 63);
    let scale = f64::from_bits(scale_bits);

    let high = polynomial[0] * r + polynomial[1];
    let r2 = r * r;
    let low = polynomial[2] * r + 1.0;
    ((high * r2 + low) * scale) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_kernels_preserve_reference_edges() {
        // Arm v24.01 scalar C outputs with contraction and fast paths disabled.
        for (input, sine, cosine) in [
            (0x42f0_0000, 0x3f14_a2ef, 0x3f50_6e2a),
            (0xe946_a792, 0xbe81_8505, 0xbf77_ac6b),
            (0x7f7f_ffff, 0xbf05_99b3, 0x3f5a_5f96),
            (0x8000_0000, 0x8000_0000, 0x3f80_0000),
        ] {
            let input = f32::from_bits(input);
            assert_eq!(sin(input).to_bits(), sine);
            assert_eq!(cos(input).to_bits(), cosine);
        }
        for (base, exponent, result) in [
            (0xff80_0000, 0xc040_0000, 0x8000_0000),
            (0x8000_0000, 0xc040_0000, 0xff80_0000),
            (0x8000_0001, 0x3f80_0000, 0x8000_0001),
            (0xc000_0000, 0x4040_0000, 0xc100_0000),
            (0x3f00_0000, 0x4315_0000, 0x0000_0001),
            (0x3f00_0000, 0x4316_0000, 0x0000_0000),
            (0x4000_0000, 0x4300_0000, 0x7f80_0000),
            (0x0000_0003, 0x3f00_0000, 0x1a9c_c471),
        ] {
            assert_eq!(
                pow(f32::from_bits(base), f32::from_bits(exponent)).to_bits(),
                result
            );
        }
        assert_eq!(exp(f32::from_bits(0xbd6b_e9a4)).to_bits(), 0x3f71_ac0b);
    }
}
