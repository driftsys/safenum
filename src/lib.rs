//! Exact fixed-point and decimal arithmetic for safety-critical systems.
//!
//! Two types, no implicit change of base:
//!
//! * [`Dec32<D>`]: decimal, `value = raw * 10^-D`, `D <= 9`.
//! * [`Fx32<F>`]: binary, `value = raw * 2^-F`, `F <= 30`.
//!
//! Every crossing is a named function ([`Dec32::to_fx`], [`Fx32::to_dec`])
//! with a documented error bound and an explicit [`Rounding`] mode.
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
//! let x: Fx32<24> = speed.to_fx(Rounding::NearestTiesEven);
//! let half = Fx32::<24>::from_raw(1 << 23);
//! let y = x.saturating_mul(half, Rounding::NearestTiesEven);
//! let out: Dec32<2> = y.to_dec(Rounding::NearestTiesEven);
//! assert_eq!(out.raw(), 617); // 6.17
//! ```
//!
//! Scope: `no_std`, no `unsafe`, no floating point, no allocation, no panic
//! in the public API, no dependency. Overflow is never silent wrapping:
//! arithmetic is `checked_*` (returns `None`) or `saturating_*`, and the two
//! conversions [`Dec32::to_fx`] and [`Fx32::to_dec`] saturate, as their
//! documentation states. There are no `+`/`-` operators on purpose.
//!
//! `Debug` prints the raw integer (`Dec32(1234)`); `Display` on [`Dec32`]
//! prints the value (`12.34`).

#![no_std]
#![forbid(unsafe_code)]
#![deny(
    clippy::float_arithmetic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod convert;
mod dec;
mod fx;
mod rounding;

pub use convert::{div_round, sat_i32};
pub use dec::Dec32;
pub use fx::Fx32;
pub use rounding::Rounding;

#[cfg(kani)]
#[path = "../proofs/mod.rs"]
mod proofs;

/// The README example, compiled and run as a doctest.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
