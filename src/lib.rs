//! Exact fixed-point and decimal arithmetic for safety-critical systems.
//!
//! Two kinds of number, no implicit change of base:
//!
//! * [`Dec32<D>`]: decimal, `value = raw * 10^-D`, `D <= 9`.
//! * [`Fx32<F>`]: binary, `value = raw * 2^-F`, `F <= 30`.
//!
//! and their 64-bit companions [`Dec64<D>`] (`D <= 18`) and [`Fx64<F>`]
//! (`F <= 62`), for quantities that need more range or more resolution.
//!
//! Every crossing is a named function ([`Dec32::saturating_to_fx`],
//! [`Fx32::saturating_to_dec`] and their `checked_` forms) with a documented
//! error bound and an explicit [`Rounding`] mode.
//!
//! Convention: the sign bit counts in the integer part (as in the `fixed`
//! crate), so `Fx32<24>` is "Q8.24" and `Fx32<16>` is "Q16.16". In ARM `Qm.n`
//! notation the sign is extra, so ARM Q15.16 equals `Fx32<16>`.
//!
//! ```
//! use safenum::{Dec32, Fx32, Rounding};
//!
//! // 12.34 as an exact decimal with two digits.
//! let speed = Dec32::<2>::from_raw(1234);
//! let limit = Dec32::<2>::from_raw(13000);
//! assert!(speed < limit);
//! assert_eq!(speed.round_to_int(Rounding::NearestTiesEven), 12);
//!
//! // Cross to binary Q8.24 for a computation, then come back.
//! let x: Fx32<24> = speed.saturating_to_fx(Rounding::NearestTiesEven);
//! let half = Fx32::<24>::from_raw(1 << 23);
//! let y = x.saturating_mul(half, Rounding::NearestTiesEven);
//! let out: Dec32<2> = y.saturating_to_dec(Rounding::NearestTiesEven);
//! assert_eq!(out.raw(), 617); // 6.17
//! ```
//!
//! Scope: `no_std`, no `unsafe`, no floating point, no allocation, no panic
//! in the public API, no dependency (the optional `defmt` feature adds
//! `defmt::Format`, and defmt with it; the optional `serde` feature adds
//! `Serialize` and `Deserialize`, and serde with them). Overflow is never
//! silent wrapping:
//! arithmetic and conversions are `checked_*` (return `None`) or
//! `saturating_*` (clamp). There are no `+`/`-` operators on purpose.
//!
//! `Debug` names the format and is exact: `Dec32<2>(12.34)` for a decimal,
//! `Fx32<24>(raw 8388608)` for a binary value. `Display` on [`Dec32`]
//! prints the value (`12.34`) and honours width, fill, alignment, `0` and
//! `+`; a precision never rounds. A binary value is printed through
//! [`Fx32::display`], which takes the number of digits and the mode.

#![no_std]
#![forbid(unsafe_code)]
#![deny(
    clippy::float_arithmetic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::allow_attributes_without_reason
)]
// A cast that can lose value needs its reason, in the library, and so does
// an operator that can overflow, divide by zero or negate the lowest
// value. The tests and the proof harnesses build their values with plain
// casts and plain operators.
#![cfg_attr(
    not(any(test, kani)),
    deny(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_possible_wrap,
        clippy::arithmetic_side_effects
    )
)]

mod angle;
mod atan;
mod atan64;
mod buffer;
mod consts;
mod convert;
mod debug;
mod dec;
mod dec64;
#[cfg(feature = "defmt")]
mod defmt;
mod exp;
mod exp64;
mod filter;
mod filter64;
// Kani always builds the conversions, so that its harness list does not
// depend on a feature flag (`just kani-shard`).
#[cfg(any(feature = "float", kani))]
mod float;
mod fx;
mod fx64;
mod int128;
mod log;
mod log64;
mod parse;
mod pow;
mod pow64;
mod rounding;
#[cfg(feature = "serde")]
mod serde;
mod signal;
mod signal64;
mod text;
mod trig;
mod trig64;
mod wide;

pub use convert::div_round;
pub use dec::Dec32;
pub use dec64::Dec64;
pub use filter::{Integrator, LowPass, MovingAverage};
pub use filter64::{Integrator64, LowPass64, MovingAverage64};
pub use fx::Fx32;
pub use fx64::{Fx64, FxDisplay64};
pub use rounding::Rounding;
pub use signal::{Linear, Signal, SignalDef};
pub use signal64::{Linear64, SignalDef64};
pub use text::{FxDisplay, ParseDecError};

#[cfg(kani)]
pub mod model;

#[cfg(kani)]
#[path = "../proofs/mod.rs"]
mod proofs;

#[cfg(test)]
extern crate std;

/// The high-precision reference of the integration tests, shared with the
/// unit tests of the kernels.
#[cfg(test)]
#[allow(
    clippy::indexing_slicing,
    reason = "test code: an index out of range fails the test"
)]
#[path = "../tests/common/big.rs"]
mod big;

/// The examples of the README and of the book, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
#[doc = include_str!("../docs/README.md")]
#[doc = include_str!("../docs/math/representation.md")]
#[doc = include_str!("../docs/math/rounding.md")]
#[doc = include_str!("../docs/math/division.md")]
#[doc = include_str!("../docs/math/decimal.md")]
#[doc = include_str!("../docs/math/binary.md")]
#[doc = include_str!("../docs/math/conversions.md")]
#[doc = include_str!("../docs/math/round-trip.md")]
#[doc = include_str!("../docs/math/errors.md")]
#[doc = include_str!("../docs/math/signals.md")]
#[doc = include_str!("../docs/math/functions.md")]
#[doc = include_str!("../docs/math/sqrt.md")]
#[doc = include_str!("../docs/math/interpolation.md")]
#[doc = include_str!("../docs/math/recip-hypot.md")]
#[doc = include_str!("../docs/math/angles.md")]
#[doc = include_str!("../docs/math/exp.md")]
#[doc = include_str!("../docs/math/log.md")]
#[doc = include_str!("../docs/math/pow.md")]
#[doc = include_str!("../docs/math/wide.md")]
#[doc = include_str!("../docs/math/filters.md")]
#[doc = include_str!("../docs/math/trig.md")]
#[doc = include_str!("../docs/math/atan.md")]
#[doc = include_str!("../docs/guide/choosing.md")]
#[doc = include_str!("../skills/safenum/SKILL.md")]
struct BookDoctests;
