//! The mathematical constants of `std::f64::consts`, at every scale of the
//! four types, rounded to the nearest value and computed when the program
//! is compiled.
//!
//! Each constant is held once, as the integer nearest to `c * 2^shift` with
//! 127 significant bits. A format takes it from there by one more rounding:
//! a shift for the binary types, a product by `10^D` and a shift for the
//! decimal ones. Two roundings in a row give the nearest value unless the
//! constant lies within `2^-64` of the middle of two values of the format;
//! the unit tests check every constant at every scale (`D <= 18`,
//! `F <= 62`) against 37 decimal digits, and the closest of them stays a
//! thousandth of a step away from a middle.
//!
//! The numbers below come from `checks/consts/gen.py`, which computes each
//! constant with 250 digits; `just consts-check` compares this file with it.

use crate::{Dec32, Dec64, Fx32, Fx64};

/// A constant `c > 0` as `bits = round(c * 2^shift)`, with
/// `2^126 <= bits < 2^127`.
#[derive(Clone, Copy)]
struct Constant {
    bits: u128,
    shift: u32,
}

impl Constant {
    const fn new(bits: u128, shift: u32) -> Self {
        assert!(bits >> 126 == 1 && shift >= 124 && shift <= 128);
        Self { bits, shift }
    }

    /// `round(c * 2^f)`, for `f <= 62`.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "shift is in 124..=128 and f <= 62: s is in 62..=128, and the quotient is below 2^65"
    )]
    const fn binary(self, f: u32) -> u128 {
        assert!(f <= 62);
        let s = self.shift - f;
        // With s = 128 nothing is kept: a constant below one half and no
        // fraction bit.
        let kept = if s == 128 { 0 } else { self.bits >> s };
        // The bit below the last one kept says on which side of the middle
        // the constant lies.
        kept + ((self.bits >> (s - 1)) & 1)
    }

    /// `round(c * scale)`, for `scale <= 10^18`.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "bits < 2^127 and scale < 2^60: each half product is below 2^124, their sum below 2^125; shift - 64 is in 60..=64"
    )]
    const fn decimal(self, scale: u64) -> u128 {
        assert!(scale <= 1_000_000_000_000_000_000);
        const LOW: u128 = (1 << 64) - 1;
        // bits * scale has up to 187 bits: its top part, the product less
        // its 64 low bits, fits; the bits dropped lie below the middle bit.
        let top =
            (self.bits >> 64) * (scale as u128) + (((self.bits & LOW) * (scale as u128)) >> 64);
        let s = self.shift - 64;
        (top >> s) + ((top >> (s - 1)) & 1)
    }
}

/// Archimedes' constant, π, as `round(c * 2^125)`.
const PI: Constant = Constant::new(0x6487ed51_10b4611a_62633145_c06e0e69, 125);
/// The full circle constant, τ = 2π, as `round(c * 2^124)`.
const TAU: Constant = Constant::new(0x6487ed51_10b4611a_62633145_c06e0e69, 124);
/// Euler's number, e, as `round(c * 2^125)`.
const E: Constant = Constant::new(0x56fc2a2c_515da54d_57ee2b10_139e9e79, 125);
/// The square root of 2, as `round(c * 2^126)`.
const SQRT_2: Constant = Constant::new(0x5a827999_fcef3242_2cbec4d9_baa55f50, 126);
/// The natural logarithm of 2, as `round(c * 2^127)`.
const LN_2: Constant = Constant::new(0x58b90bfb_e8e7bcd5_e4f1d9cc_01f97b58, 127);
/// The natural logarithm of 10, as `round(c * 2^125)`.
const LN_10: Constant = Constant::new(0x49aec6ee_d554560b_752b6b15_c1698514, 125);
/// The base-2 logarithm of e, as `round(c * 2^126)`.
const LOG2_E: Constant = Constant::new(0x5c551d94_ae0bf85d_df43ff68_348e9f44, 126);
/// The base-2 logarithm of 10, as `round(c * 2^125)`.
const LOG2_10: Constant = Constant::new(0x6a4d3c25_e68dc57f_2495fb7f_a6d7eda6, 125);
/// The base-10 logarithm of e, as `round(c * 2^128)`.
const LOG10_E: Constant = Constant::new(0x6f2dec54_9b9438ca_9aadd557_d699ee19, 128);
/// The base-10 logarithm of 2, as `round(c * 2^128)`.
const LOG10_2: Constant = Constant::new(0x4d104d42_7de7fbcc_47c4acd6_05be48bc, 128);
/// π/2, as `round(c * 2^126)`.
const FRAC_PI_2: Constant = Constant::new(0x6487ed51_10b4611a_62633145_c06e0e69, 126);
/// π/3, as `round(c * 2^126)`.
const FRAC_PI_3: Constant = Constant::new(0x430548e0_b5cd9611_96eccb83_d59eb446, 126);
/// π/4, as `round(c * 2^127)`.
const FRAC_PI_4: Constant = Constant::new(0x6487ed51_10b4611a_62633145_c06e0e69, 127);
/// π/6, as `round(c * 2^127)`.
const FRAC_PI_6: Constant = Constant::new(0x430548e0_b5cd9611_96eccb83_d59eb446, 127);
/// π/8, as `round(c * 2^128)`.
const FRAC_PI_8: Constant = Constant::new(0x6487ed51_10b4611a_62633145_c06e0e69, 128);
/// 1/π, as `round(c * 2^128)`.
const FRAC_1_PI: Constant = Constant::new(0x517cc1b7_27220a94_fe13abe8_fa9a6ee0, 128);
/// 2/π, as `round(c * 2^127)`.
const FRAC_2_PI: Constant = Constant::new(0x517cc1b7_27220a94_fe13abe8_fa9a6ee0, 127);
/// 2/√π, as `round(c * 2^126)`.
const FRAC_2_SQRT_PI: Constant = Constant::new(0x48375d41_0a6db446_b8ea453f_b5ff61a2, 126);
/// 1/√2, as `round(c * 2^127)`.
const FRAC_1_SQRT_2: Constant = Constant::new(0x5a827999_fcef3242_2cbec4d9_baa55f50, 127);

macro_rules! constants {
    ($ty:ident, $param:ident, $example:literal) => {
        impl<const $param: u32> $ty<$param> {
            #[doc = "Archimedes' constant, π. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            #[doc = ""]
            #[doc = $example]
            pub const PI: Self = Self::from_constant(PI);
            #[doc = "The full circle constant, τ = 2π. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const TAU: Self = Self::from_constant(TAU);
            #[doc = "Euler's number, e. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const E: Self = Self::from_constant(E);
            #[doc = "The square root of 2. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const SQRT_2: Self = Self::from_constant(SQRT_2);
            #[doc = "The natural logarithm of 2. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const LN_2: Self = Self::from_constant(LN_2);
            #[doc = "The natural logarithm of 10. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const LN_10: Self = Self::from_constant(LN_10);
            #[doc = "The base-2 logarithm of e. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const LOG2_E: Self = Self::from_constant(LOG2_E);
            #[doc = "The base-2 logarithm of 10. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const LOG2_10: Self = Self::from_constant(LOG2_10);
            #[doc = "The base-10 logarithm of e. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const LOG10_E: Self = Self::from_constant(LOG10_E);
            #[doc = "The base-10 logarithm of 2. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const LOG10_2: Self = Self::from_constant(LOG10_2);
            #[doc = "π/2. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const FRAC_PI_2: Self = Self::from_constant(FRAC_PI_2);
            #[doc = "π/3. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const FRAC_PI_3: Self = Self::from_constant(FRAC_PI_3);
            #[doc = "π/4. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const FRAC_PI_4: Self = Self::from_constant(FRAC_PI_4);
            #[doc = "π/6. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const FRAC_PI_6: Self = Self::from_constant(FRAC_PI_6);
            #[doc = "π/8. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const FRAC_PI_8: Self = Self::from_constant(FRAC_PI_8);
            #[doc = "1/π. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const FRAC_1_PI: Self = Self::from_constant(FRAC_1_PI);
            #[doc = "2/π. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const FRAC_2_PI: Self = Self::from_constant(FRAC_2_PI);
            #[doc = "2/√π. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const FRAC_2_SQRT_PI: Self = Self::from_constant(FRAC_2_SQRT_PI);
            #[doc = "1/√2. Rounded to the nearest value of the format; a format too narrow to hold it does not compile."]
            pub const FRAC_1_SQRT_2: Self = Self::from_constant(FRAC_1_SQRT_2);
        }
    };
}
constants!(
    Dec32,
    D,
    "The constants of `std::f64::consts` exist at every scale, as the nearest value of the format.\n\n```\nuse safenum::Dec32;\n\nassert_eq!(Dec32::<2>::PI, Dec32::from_raw(314));\nassert_eq!(Dec32::<4>::TAU, Dec32::from_raw(62832));\n```\n\nA format too narrow for a constant is refused when the program is compiled:\n\n```compile_fail\n// 3.141592654 * 10^9 does not fit an i32.\nlet _ = safenum::Dec32::<9>::PI;\n```\n\n"
);
constants!(
    Fx32,
    F,
    "The constants of `std::f64::consts` exist at every scale, as the nearest value of the format.\n\n```\nuse safenum::Fx32;\n\nassert_eq!(Fx32::<16>::PI, Fx32::from_raw(205_887));\nassert_eq!(Fx32::<30>::SQRT_2, Fx32::from_raw(1_518_500_250));\n```\n\nA format too narrow for a constant is refused when the program is compiled:\n\n```compile_fail\n// Fx32<30> ends before 2.\nlet _ = safenum::Fx32::<30>::PI;\n```\n\n"
);
constants!(
    Dec64,
    D,
    "The constants of `std::f64::consts` exist at every scale, as the nearest value of the format.\n\n```\nuse safenum::Dec64;\n\nassert_eq!(Dec64::<18>::PI, Dec64::from_raw(3_141_592_653_589_793_238));\nassert_eq!(Dec64::<2>::E, Dec64::from_raw(272));\n```\n\n"
);
constants!(
    Fx64,
    F,
    "The constants of `std::f64::consts` exist at every scale, as the nearest value of the format.\n\n```\nuse safenum::Fx64;\n\nassert_eq!(Fx64::<61>::PI, Fx64::from_raw(7_244_019_458_077_122_842));\nassert_eq!(Fx64::<32>::LN_2, Fx64::from_raw(2_977_044_472));\n```\n\nA format too narrow for a constant is refused when the program is compiled:\n\n```compile_fail\n// Fx64<62> ends before 2.\nlet _ = safenum::Fx64::<62>::PI;\n```\n\n"
);

impl<const D: u32> Dec32<D> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "SCALE is positive, and the cast follows the test that the constant fits"
    )]
    const fn from_constant(c: Constant) -> Self {
        let raw = c.decimal(Self::SCALE as u64);
        assert!(
            raw <= i32::MAX as u128,
            "the constant does not fit this format"
        );
        Self(raw as i32)
    }
}

impl<const F: u32> Fx32<F> {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the cast follows the test that the constant fits"
    )]
    const fn from_constant(c: Constant) -> Self {
        let () = Self::SCALE_OK;
        let raw = c.binary(F);
        assert!(
            raw <= i32::MAX as u128,
            "the constant does not fit this format"
        );
        Self(raw as i32)
    }
}

impl<const D: u32> Dec64<D> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "SCALE is positive, and the cast follows the test that the constant fits"
    )]
    const fn from_constant(c: Constant) -> Self {
        let raw = c.decimal(Self::SCALE as u64);
        assert!(
            raw <= i64::MAX as u128,
            "the constant does not fit this format"
        );
        Self(raw as i64)
    }
}

impl<const F: u32> Fx64<F> {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the cast follows the test that the constant fits"
    )]
    const fn from_constant(c: Constant) -> Self {
        let () = Self::SCALE_OK;
        let raw = c.binary(F);
        assert!(
            raw <= i64::MAX as u128,
            "the constant does not fit this format"
        );
        Self(raw as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each constant with `round(c * 10^37)`, from a computation with 250
    /// digits: 37 digits after the point, the most a `u128` holds for the
    /// largest of them.
    const REFERENCE: [(&str, Constant, u128); 19] = [
        ("PI", PI, 31415926535897932384626433832795028842), // 3.141592653589793238462643383279502884197
        ("TAU", TAU, 62831853071795864769252867665590057684), // 6.283185307179586476925286766559005768394
        ("E", E, 27182818284590452353602874713526624978), // 2.718281828459045235360287471352662497757
        ("SQRT_2", SQRT_2, 14142135623730950488016887242096980786), // 1.41421356237309504880168872420969807857
        ("LN_2", LN_2, 6931471805599453094172321214581765681), // 0.6931471805599453094172321214581765680755
        ("LN_10", LN_10, 23025850929940456840179914546843642076), // 2.302585092994045684017991454684364207601
        ("LOG2_E", LOG2_E, 14426950408889634073599246810018921374), // 1.442695040888963407359924681001892137427
        ("LOG2_10", LOG2_10, 33219280948873623478703194294893901759), // 3.321928094887362347870319429489390175865
        ("LOG10_E", LOG10_E, 4342944819032518276511289189166050823), // 0.4342944819032518276511289189166050822944
        ("LOG10_2", LOG10_2, 3010299956639811952137388947244930268), // 0.3010299956639811952137388947244930267682
        (
            "FRAC_PI_2",
            FRAC_PI_2,
            15707963267948966192313216916397514421,
        ), // 1.570796326794896619231321691639751442099
        (
            "FRAC_PI_3",
            FRAC_PI_3,
            10471975511965977461542144610931676281,
        ), // 1.047197551196597746154214461093167628066
        (
            "FRAC_PI_4",
            FRAC_PI_4,
            7853981633974483096156608458198757210,
        ), // 0.7853981633974483096156608458198757210493
        (
            "FRAC_PI_6",
            FRAC_PI_6,
            5235987755982988730771072305465838140,
        ), // 0.5235987755982988730771072305465838140329
        (
            "FRAC_PI_8",
            FRAC_PI_8,
            3926990816987241548078304229099378605,
        ), // 0.3926990816987241548078304229099378605246
        (
            "FRAC_1_PI",
            FRAC_1_PI,
            3183098861837906715377675267450287241,
        ), // 0.3183098861837906715377675267450287240689
        (
            "FRAC_2_PI",
            FRAC_2_PI,
            6366197723675813430755350534900574481,
        ), // 0.6366197723675813430755350534900574481378
        (
            "FRAC_2_SQRT_PI",
            FRAC_2_SQRT_PI,
            11283791670955125738961589031215451717,
        ), // 1.128379167095512573896158903121545171688
        (
            "FRAC_1_SQRT_2",
            FRAC_1_SQRT_2,
            7071067811865475244008443621048490393,
        ), // 0.7071067811865475244008443621048490392848
    ];

    const TEN_37: u128 = 10u128.pow(37);

    /// `round(n / 10^37 * 10^d)`.
    fn decimal_reference(n: u128, d: u32) -> u128 {
        let div = 10u128.pow(37 - d);
        n / div + u128::from(2 * (n % div) >= div)
    }

    /// `round(n / 10^37 * 2^f)`, by long division, one bit of the quotient
    /// per step: nothing wider than 128 bits is needed.
    fn binary_reference(n: u128, f: u32) -> u128 {
        let (mut q, mut r) = (n / TEN_37, n % TEN_37);
        for _ in 0..f {
            r *= 2;
            q *= 2;
            if r >= TEN_37 {
                q += 1;
                r -= TEN_37;
            }
        }
        q + u128::from(2 * r >= TEN_37)
    }

    #[test]
    fn every_constant_is_the_nearest_value_at_every_scale() {
        for (name, c, n) in REFERENCE {
            for d in 0..=18 {
                assert_eq!(
                    c.decimal(10u64.pow(d)),
                    decimal_reference(n, d),
                    "{name} with {d} digits"
                );
            }
            for f in 0..=62 {
                assert_eq!(c.binary(f), binary_reference(n, f), "{name} with {f} bits");
            }
        }
    }

    #[test]
    fn the_reference_is_the_published_value() {
        // The digits everyone knows, to guard the table against a slip.
        let known: [(&str, u128); 5] = [
            ("PI", 31_415_926_535_897_932_384_626_433_832_795_028_842),
            ("E", 27_182_818_284_590_452_353_602_874_713_526_624_978),
            ("SQRT_2", 14_142_135_623_730_950_488_016_887_242_096_980_786),
            ("LN_2", 6_931_471_805_599_453_094_172_321_214_581_765_681),
            ("LN_10", 23_025_850_929_940_456_840_179_914_546_843_642_076),
        ];
        for (name, digits) in known {
            let found = REFERENCE.iter().find(|r| r.0 == name).map(|r| r.2);
            assert_eq!(found, Some(digits), "{name}");
        }
    }

    #[test]
    fn the_constants_agree_with_each_other() {
        // Relations that hold exactly on the stored bits, or to one unit of
        // the last of 127 bits.
        assert_eq!(TAU.bits, PI.bits);
        assert_eq!(TAU.shift + 1, PI.shift);
        assert_eq!((FRAC_PI_2.bits, FRAC_PI_2.shift), (PI.bits, PI.shift + 1));
        assert_eq!((FRAC_PI_4.bits, FRAC_PI_4.shift), (PI.bits, PI.shift + 2));
        assert_eq!((FRAC_PI_8.bits, FRAC_PI_8.shift), (PI.bits, PI.shift + 3));
        assert_eq!(FRAC_PI_6.bits, FRAC_PI_3.bits);
        assert_eq!(FRAC_2_PI.bits, FRAC_1_PI.bits);
        assert_eq!(FRAC_1_SQRT_2.bits, SQRT_2.bits);
        assert_eq!(FRAC_1_SQRT_2.shift, SQRT_2.shift + 1);
    }

    #[test]
    fn the_types_take_the_rounded_constant() {
        assert_eq!(Dec32::<2>::PI.raw(), 314);
        assert_eq!(Dec32::<4>::E.raw(), 27183);
        assert_eq!(Dec32::<8>::PI.raw(), 314_159_265);
        assert_eq!(Dec64::<18>::PI.raw(), 3_141_592_653_589_793_238);
        assert_eq!(Dec64::<18>::TAU.raw(), 6_283_185_307_179_586_477);
        assert_eq!(Fx32::<16>::PI.raw(), 205_887);
        assert_eq!(Fx32::<29>::PI.raw(), 1_686_629_713);
        assert_eq!(Fx32::<30>::SQRT_2.raw(), 1_518_500_250);
        assert_eq!(Fx64::<61>::PI.raw(), 7_244_019_458_077_122_842);
        assert_eq!(Fx64::<62>::LN_2.raw(), 3_196_577_161_300_663_915);
        assert_eq!(Dec32::<0>::LN_2.raw(), 1);
        assert_eq!(Fx32::<0>::FRAC_1_PI.raw(), 0);
        // The same conversions when the program runs: the associated
        // constants are evaluated by the compiler only.
        let pi = core::hint::black_box(PI);
        let rebuilt = Constant::new(pi.bits, pi.shift);
        assert_eq!(Dec32::<2>::from_constant(rebuilt), Dec32::<2>::PI);
        assert_eq!(Fx32::<16>::from_constant(rebuilt), Fx32::<16>::PI);
        assert_eq!(Dec64::<18>::from_constant(rebuilt), Dec64::<18>::PI);
        assert_eq!(Fx64::<61>::from_constant(rebuilt), Fx64::<61>::PI);
    }
}
