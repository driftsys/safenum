//! Exact fixed-point and decimal arithmetic for vehicle signals.
//!
//! Two types, no implicit change of base:
//!
//! * [`Dec32<D>`]: decimal, `value = raw * 10^-D`.
//! * [`Fx<F>`]: binary, `value = raw * 2^-F`.
//!
//! Every crossing is a named function ([`Dec32::to_fx`], [`Fx::to_dec`]) with a
//! documented error bound and an explicit [`Rounding`] mode.
//!
//! Convention: the sign bit counts in the integer part (as in the `fixed`
//! crate), so `Fx<24>` is "Q8.24" and `Fx<16>` is "Q16.16". In ARM `Qm.n`
//! notation the sign is extra, so ARM Q15.16 equals `Fx<16>`.
//!
//! ```
//! use safenum::{Dec32, Fx, Rounding};
//!
//! // 12.34 as an exact decimal with two digits.
//! let speed = Dec32::<2>::from_raw(1234);
//! let limit = Dec32::<2>::from_raw(13000);
//! assert!(speed < limit);
//! assert_eq!(speed.round_to_int(Rounding::NearestTiesEven), 12);
//!
//! // Cross to binary Q8.24 for a computation, then come back.
//! let x: Fx<24> = speed.to_fx(Rounding::NearestTiesEven);
//! let half = Fx::<24>::from_raw(1 << 23);
//! let y = x.saturating_mul(half, Rounding::NearestTiesEven);
//! let out: Dec32<2> = y.to_dec(Rounding::NearestTiesEven);
//! assert_eq!(out.raw(), 617); // 6.17
//! ```
//!
//! Scope: `no_std`, no `unsafe`, no floating point, no allocation, no panic
//! in the public API, no dependency. Overflow is always `checked_*` (returns
//! `None`) or `saturating_*`; there are no `+`/`-` operators on purpose.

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
pub use fx::Fx;
pub use rounding::Rounding;

#[cfg(kani)]
#[path = "../proofs/mod.rs"]
mod proofs;
