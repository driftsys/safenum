//! The constants of the four types, through the public API, against
//! `std::f64::consts`. A double has 53 bits: at a scale below `2^40` it
//! gives the nearest raw value to within one step, which is enough to catch
//! a constant wired to the wrong name or the wrong scale. The exact check,
//! at every scale, is the unit test of `src/consts.rs`.

use core::f64::consts;
use safenum::{Dec32, Dec64, Fx32, Fx64};

macro_rules! each_constant {
    ($check:ident, $ty:ty, $scale:expr) => {
        $check!(
            $ty, $scale, PI, TAU, E, SQRT_2, LN_2, LN_10, LOG2_E, LOG2_10, LOG10_E, LOG10_2
        );
        $check!(
            $ty, $scale, FRAC_PI_2, FRAC_PI_3, FRAC_PI_4, FRAC_PI_6, FRAC_PI_8, FRAC_1_PI
        );
        $check!($ty, $scale, FRAC_2_PI, FRAC_2_SQRT_PI, FRAC_1_SQRT_2);
    };
}

macro_rules! near_the_double {
    ($ty:ty, $scale:expr, $($name:ident),*) => {$(
        let want = (consts::$name * $scale as f64).round() as i64;
        let got = <$ty>::$name.raw() as i64;
        assert!((got - want).abs() <= 1, "{} of {}: {got}, the double gives {want}", stringify!($name), stringify!($ty));
    )*};
}

#[test]
fn decimal_constants_are_the_doubles_rounded() {
    each_constant!(near_the_double, Dec32<0>, 1e0);
    each_constant!(near_the_double, Dec32<2>, 1e2);
    each_constant!(near_the_double, Dec32<8>, 1e8);
    each_constant!(near_the_double, Dec64<0>, 1e0);
    each_constant!(near_the_double, Dec64<6>, 1e6);
    each_constant!(near_the_double, Dec64<12>, 1e12);
}

#[test]
fn binary_constants_are_the_doubles_rounded() {
    each_constant!(near_the_double, Fx32<0>, 1u64);
    each_constant!(near_the_double, Fx32<16>, 1u64 << 16);
    each_constant!(near_the_double, Fx32<28>, 1u64 << 28);
    each_constant!(near_the_double, Fx64<0>, 1u64);
    each_constant!(near_the_double, Fx64<24>, 1u64 << 24);
    each_constant!(near_the_double, Fx64<40>, 1u64 << 40);
}

#[test]
fn the_widest_formats_hold_each_constant() {
    // The scales that the doubles cannot check: the values are those of
    // the 37-digit reference, read off by hand for three constants.
    assert_eq!(Dec64::<18>::PI.raw(), 3_141_592_653_589_793_238);
    assert_eq!(Dec64::<18>::E.raw(), 2_718_281_828_459_045_235);
    assert_eq!(Dec64::<18>::LN_2.raw(), 693_147_180_559_945_309);
    // The largest constant still fits where the range ends at 8 and beyond.
    assert_eq!(Fx64::<60>::TAU.raw(), 7_244_019_458_077_122_842);
    assert_eq!(Fx32::<28>::TAU.raw(), 1_686_629_713);
    assert_eq!(Dec32::<8>::TAU.raw(), 628_318_531);
}

#[test]
fn a_constant_is_a_compile_time_value() {
    const HALF_TURN: Fx32<16> = Fx32::<16>::PI;
    const QUARTER: Dec64<9> = Dec64::<9>::FRAC_PI_2;
    assert_eq!(HALF_TURN.raw(), 205_887);
    assert_eq!(QUARTER.raw(), 1_570_796_327);
}
