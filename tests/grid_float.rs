//! Parameter-grid sweep with a second, independent i128 reference.
//!
//! The oracle tests (`oracle_*.rs`) sample a few parameter pairs deeply; the grid tests (`grid_*.rs`) cover every
//! `D`, every `F`, and the extreme combinations of the two- and
//! three-parameter operations, on a grid of edge values (around every power
//! of two and of ten, and both ends of the range) plus pseudo-random values.
//! It also asserts the documented error bounds, saturation direction and
//! monotonicity for every sample.
//!
//! This file: the conversions from and to floats.

#![cfg(feature = "float")]

#[path = "common/big.rs"]
mod big;
#[path = "common/faithful.rs"]
mod faithful;
#[cfg(feature = "float")]
#[path = "common/float.rs"]
mod float;
#[macro_use]
#[path = "common/grid.rs"]
mod shared;
#[path = "common/wide.rs"]
mod wide;

use Rounding::*;
use safenum::{Dec32, Fx32, Rounding};
use shared::*;

#[cfg(feature = "float")]
mod float_grid {
    use super::*;

    use super::float::{check_to_float, from_float_ref};

    const SPECIAL: [f64; 16] = [
        0.0,
        -0.0,
        f64::MIN_POSITIVE,
        -f64::MIN_POSITIVE,
        5e-324,
        -5e-324,
        f64::MAX,
        f64::MIN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        2_147_483_647.5,
        2_147_483_648.0,
        -2_147_483_648.5,
        -2_147_483_649.0,
        0.5,
    ];

    /// The floats of the checks from a grid value `r` over `scale`: its
    /// nearest float, the midpoints on both sides, and their neighbours.
    fn around(r: i32, scale: f64) -> [f64; 9] {
        let x = r as f64 / scale;
        let (below, above) = ((r as f64 - 0.5) / scale, (r as f64 + 0.5) / scale);
        [
            x,
            x.next_up(),
            x.next_down(),
            below,
            below.next_up(),
            below.next_down(),
            above,
            above.next_up(),
            above.next_down(),
        ]
    }

    fn from_chk(
        x: f64,
        mult: i128,
        m: Rounding,
        got64: Option<i32>,
        got32: Option<i32>,
        what: &str,
    ) {
        assert_eq!(
            got64,
            from_float_ref(x, mult, m),
            "{what} from f64 {x:e} {m:?}"
        );
        let y = x as f32;
        assert_eq!(
            got32,
            from_float_ref(y as f64, mult, m),
            "{what} from f32 {y:e} {m:?}"
        );
    }

    fn dec_chk<const D: u32>() {
        let (g, ten) = (grid(), p10(D));
        let raw = |v: Option<Dec32<D>>| v.map(|x| x.raw());
        for m in MODES {
            for &r in &g {
                let x = Dec32::<D>::from_raw(r);
                check_to_float(x.to_f64(m), r as i128, ten, m, "Dec32 to f64");
                check_to_float(x.to_f32(m), r as i128, ten, m, "Dec32 to f32");
                // Floor is never above Ceil, and both keep the order of the grid.
                assert!(x.to_f64(Floor) <= x.to_f64(Ceil) && x.to_f32(Floor) <= x.to_f32(Ceil));
                for f in around(r, ten as f64) {
                    let (a, b) = (
                        Dec32::<D>::checked_from_f64(f, m),
                        Dec32::<D>::checked_from_f32(f as f32, m),
                    );
                    from_chk(f, ten, m, raw(a), raw(b), "Dec32");
                }
            }
            for f in SPECIAL {
                let (a, b) = (
                    Dec32::<D>::checked_from_f64(f, m),
                    Dec32::<D>::checked_from_f32(f as f32, m),
                );
                from_chk(f, ten, m, raw(a), raw(b), "Dec32");
            }
            let mut prev = f64::NEG_INFINITY;
            for &r in &g {
                let f = Dec32::<D>::from_raw(r).to_f64(m);
                assert!(f >= prev, "to_f64 is not monotonic at {r} {m:?}");
                prev = f;
            }
        }
    }

    fn fx_chk<const F: u32>() {
        let (g, two) = (grid(), p2(F));
        let raw = |v: Option<Fx32<F>>| v.map(|x| x.raw());
        for m in MODES {
            for &r in &g {
                let x = Fx32::<F>::from_raw(r);
                assert_eq!(x.to_f64().to_bits(), (r as f64 / two as f64).to_bits());
                check_to_float(x.to_f64(), r as i128, two, m, "Fx32 to f64");
                check_to_float(x.to_f32(m), r as i128, two, m, "Fx32 to f32");
                assert_eq!(Fx32::<F>::checked_from_f64(x.to_f64(), m), Some(x));
                for f in around(r, two as f64) {
                    let (a, b) = (
                        Fx32::<F>::checked_from_f64(f, m),
                        Fx32::<F>::checked_from_f32(f as f32, m),
                    );
                    from_chk(f, two, m, raw(a), raw(b), "Fx32");
                }
            }
            for f in SPECIAL {
                let (a, b) = (
                    Fx32::<F>::checked_from_f64(f, m),
                    Fx32::<F>::checked_from_f32(f as f32, m),
                );
                from_chk(f, two, m, raw(a), raw(b), "Fx32");
            }
        }
    }

    /// Every `D` of `Dec32`.
    #[test]
    fn grid_dec_float() {
        each!(dec_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    }

    /// Every `F` of `Fx32`.
    #[test]
    fn grid_fx_float() {
        each!(
            fx_chk,
            [
                0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22,
                23, 24, 25, 26, 27, 28, 29, 30
            ]
        );
    }
}
