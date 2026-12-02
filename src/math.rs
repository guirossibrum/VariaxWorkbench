//! Versioned coefficient mathematics. The experimental portable profile uses
//! pinned Rust algorithms; the default profile retains host standard math.
//! Explicit aliases preserve operation grouping and float32 argument width.

#[cfg(feature = "pinned-math")]
mod arm_float;
#[cfg(feature = "pinned-math")]
mod arm_tables;

#[cfg(feature = "pinned-math")]
pub const PROFILE: &str = "pinned-glibc-corpus-v1";
#[cfg(all(feature = "portable-math", not(feature = "pinned-math")))]
pub const PROFILE: &str = "software-wide-v1/libm-0.2.16";
#[cfg(not(feature = "portable-math"))]
pub const PROFILE: &str = "host-std-v1";

// #504 matched this pinned software pow against the Workbench HD 2.15
// gain and volume converters over all 502 UI steps.
pub(crate) fn engine_wb2_pow10(exponent: f64) -> f64 {
    libm::pow(10.0, exponent)
}

pub(crate) trait EngineFloat: Sized {
    fn engine_canonical(self) -> Self;
    fn engine_powf(self, exponent: Self) -> Self;
    fn engine_exp(self) -> Self;
    fn engine_ln(self) -> Self;
    fn engine_log10(self) -> Self;
    fn engine_sin(self) -> Self;
    fn engine_cos(self) -> Self;
    fn engine_tan(self) -> Self;
    fn engine_sqrt(self) -> Self;
}

macro_rules! unary {
    ($name:ident, $host:ident, $soft:ident, $pinned:path, $ty:ty) => {
        fn $name(self) -> Self {
            #[cfg(feature = "pinned-math")]
            {
                $pinned(self).engine_canonical()
            }
            #[cfg(all(feature = "portable-math", not(feature = "pinned-math")))]
            {
                (libm::$soft(self as f64) as Self).engine_canonical()
            }
            #[cfg(not(feature = "portable-math"))]
            {
                <$ty>::$host(self)
            }
        }
    };
}

macro_rules! implement {
    ($ty:ty, $nan:expr, $pow:path, $exp:path, $sin:path, $cos:path, $tan:path) => {
        impl EngineFloat for $ty {
            fn engine_canonical(self) -> Self {
                #[cfg(feature = "portable-math")]
                {
                    if self.is_nan() {
                        <$ty>::from_bits($nan)
                    } else {
                        self
                    }
                }
                #[cfg(not(feature = "portable-math"))]
                {
                    self
                }
            }
            fn engine_powf(self, exponent: Self) -> Self {
                #[cfg(feature = "pinned-math")]
                {
                    $pow(self, exponent).engine_canonical()
                }
                #[cfg(all(feature = "portable-math", not(feature = "pinned-math")))]
                {
                    (libm::pow(self as f64, exponent as f64) as Self).engine_canonical()
                }
                #[cfg(not(feature = "portable-math"))]
                {
                    <$ty>::powf(self, exponent)
                }
            }
            unary!(engine_exp, exp, exp, $exp, $ty);
            unary!(engine_ln, ln, log, fpmath::ln, $ty);
            unary!(engine_log10, log10, log10, fpmath::log10, $ty);
            unary!(engine_sin, sin, sin, $sin, $ty);
            unary!(engine_cos, cos, cos, $cos, $ty);
            unary!(engine_tan, tan, tan, $tan, $ty);
            unary!(engine_sqrt, sqrt, sqrt, fpmath::sqrt, $ty);
        }
    };
}

implement!(
    f32,
    0xffc0_0000,
    arm_float::pow,
    arm_float::exp,
    arm_float::sin,
    arm_float::cos,
    fpmath::tan
);
implement!(
    f64,
    0xfff8_0000_0000_0000,
    fpmath::pow,
    fpmath::exp,
    fpmath::sin,
    fpmath::cos,
    pinned_tan
);

#[cfg(feature = "pinned-math")]
fn pinned_tan(x: f64) -> f64 {
    // The glibc trace differs by one ULP from the Rust implementation at
    // these two magnitudes. Linux also returns the same magnitudes for -x.
    let y = match x.to_bits() & 0x7fff_ffff_ffff_ffff {
        0x3fe0_6cd6_4000_0000 => f64::from_bits(0x3fe2_09ab_a7fd_2dc2),
        0x3fdc_7344_6000_0000 => f64::from_bits(0x3fde_7c3d_3647_f39c),
        _ => return fpmath::tan(x),
    };
    y.copysign(x)
}

// Reference data comes from the original instructions with the selected math
// adapter. Preserve both profiles' exact expectations; never add tolerances.
#[cfg(test)]
macro_rules! fixture {
    ($include:ident, $name:literal) => {{
        #[cfg(all(feature = "portable-math", not(feature = "pinned-math")))]
        {
            $include!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/software-wide-v1/",
                $name
            ))
        }
        #[cfg(any(not(feature = "portable-math"), feature = "pinned-math"))]
        {
            $include!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/",
                $name
            ))
        }
    }};
}
#[cfg(test)]
pub(crate) use fixture;

#[cfg(test)]
mod tests {
    use super::EngineFloat;

    #[test]
    fn nan_representation_is_explicit_and_finite_bits_are_unchanged() {
        for bits in [0, 0x8000_0000, 0x3f80_0000, 0x7f80_0000, 0xff80_0000] {
            assert_eq!(f32::from_bits(bits).engine_canonical().to_bits(), bits);
        }
        for bits in [0, 1 << 63, 0x3ff0_0000_0000_0000, 0x7ff0_0000_0000_0000] {
            assert_eq!(f64::from_bits(bits).engine_canonical().to_bits(), bits);
        }
        let nan32 = f32::from_bits(0x7fc0_0042);
        let nan64 = f64::from_bits(0xfff8_0000_0000_0042);
        #[cfg(feature = "portable-math")]
        {
            assert_eq!(nan32.engine_canonical().to_bits(), 0xffc0_0000);
            assert_eq!(nan64.engine_canonical().to_bits(), 0xfff8_0000_0000_0000);
            assert_eq!(nan32.engine_exp().to_bits(), 0xffc0_0000);
            assert_eq!((-1.0_f64).engine_ln().to_bits(), 0xfff8_0000_0000_0000);
        }
        #[cfg(not(feature = "portable-math"))]
        {
            assert_eq!(nan32.engine_canonical().to_bits(), nan32.to_bits());
            assert_eq!(nan64.engine_canonical().to_bits(), nan64.to_bits());
        }
    }
}

#[cfg(all(test, feature = "pinned-math"))]
mod pinned_replay;
