//! Measures the error of a function against a correctly rounded reference,
//! for `just compare-accuracy`.
//!
//! Each row of the report is one function in one format. The program runs it
//! on every input of a set, in each of the six rounding modes, and takes the
//! reference value of the same input from CORE-MATH, whose binary64 functions
//! are correctly rounded. The error of a result is its distance to the
//! reference, in steps of the output format; the report gives the largest,
//! per mode, and the program fails when one exceeds what the precision
//! contract of the function allows.
//!
//! The reference has 53 bits. The inputs of the binary formats are exact in
//! it, and a result is below `2^31` steps, so the reference is within `2^-22`
//! of a step of the true value. An input of a decimal format is rounded once
//! more, and its product by the scale once more: within `2^-17` of a step in
//! all, which is the allowance `TOL` of every comparison here.
//!
//! The square root has no CORE-MATH function: IEEE 754 already requires the
//! correctly rounded one, and `f64::sqrt` is it.
//!
//! Usage: `accuracy [--bits 16|32] [name...]`. Without a name, every row.

use core_math as cr;
use safenum::{Dec32, Fx32, Rounding};
use std::process::ExitCode;
use std::thread;

/// What a comparison allows for the rounding of the reference itself.
const TOL: f64 = 1.0 / 131_072.0;

/// The largest error bound of a faithful kernel, in steps (`eta` of the
/// precision contract).
const ETA: f64 = 1.0 / 65_536.0;

/// The six modes, in the order of the columns.
const MODES: [Rounding; 6] = [
    Rounding::Floor,
    Rounding::Ceil,
    Rounding::Trunc,
    Rounding::NearestTiesAway,
    Rounding::NearestTiesEven,
    Rounding::NearestTiesUp,
];

/// What a row promises.
#[derive(Clone, Copy, PartialEq)]
enum Class {
    /// The result is the true value rounded once in the mode.
    Correct,
    /// The faithful contract: a directed mode is a true bound less than
    /// `1 + 2 eta` steps away, a nearest mode is within `1/2 + eta`.
    Faithful,
    /// A function of another library: measured, held to nothing.
    Measured,
}

/// One function in one format.
struct Row {
    name: &'static str,
    class: Class,
    /// The steps per unit of the input and of the output.
    scale_in: f64,
    scale_out: f64,
    /// The function, on raw values. `None`: outside its domain.
    run: fn(i32, Rounding) -> Option<i32>,
    /// The reference, on real values.
    reference: fn(f64) -> f64,
}

/// What the inputs of one row gave.
#[derive(Clone, Copy, Default)]
struct Outcome {
    /// Inputs with a result, and inputs refused.
    done: u64,
    refused: u64,
    /// The largest distance to the reference, in steps, per mode.
    worst: [f64; 6],
    /// Results that break the contract, and the first of them.
    broken: u64,
    first: Option<(i32, usize, i32, f64)>,
}

impl Outcome {
    fn merge(&mut self, other: &Outcome) {
        self.done += other.done;
        self.refused += other.refused;
        for (mine, theirs) in self.worst.iter_mut().zip(other.worst) {
            *mine = mine.max(theirs);
        }
        self.broken += other.broken;
        self.first = self.first.or(other.first);
    }
}

/// Whether the error `e = result - reference`, in steps, is allowed.
fn allowed(class: Class, mode: Rounding, e: f64, reference: f64) -> bool {
    let (near, far) = match class {
        Class::Correct => (0.5 + TOL, 1.0 + TOL),
        Class::Faithful => (0.5 + ETA + TOL, 1.0 + 2.0 * ETA + TOL),
        Class::Measured => return true,
    };
    match mode {
        Rounding::Floor => e <= TOL && e > -far,
        Rounding::Ceil => e >= -TOL && e < far,
        Rounding::Trunc if reference >= 0.0 => e <= TOL && e > -far,
        Rounding::Trunc => e >= -TOL && e < far,
        _ => e.abs() <= near,
    }
}

/// Runs one row on one raw input, in every mode.
fn one(row: &Row, raw: i32, out: &mut Outcome) {
    let reference = (row.reference)(f64::from(raw) / row.scale_in) * row.scale_out;
    let mut refused = false;
    for (m, mode) in MODES.into_iter().enumerate() {
        match (row.run)(raw, mode) {
            Some(result) if reference.is_finite() => {
                // The two are within a few steps of each other, so their
                // difference is exact.
                let e = f64::from(result) - reference;
                out.worst[m] = out.worst[m].max(e.abs());
                if !allowed(row.class, mode, e, reference) {
                    out.broken += 1;
                    out.first = out.first.or(Some((raw, m, result, reference)));
                }
            }
            Some(result) => {
                out.broken += 1;
                out.first = out.first.or(Some((raw, m, result, reference)));
            }
            None => {
                refused = true;
                // A refusal is right when the true value does not exist or
                // does not fit. A function of another library may refuse
                // what it likes.
                let fits = reference.is_finite() && reference.abs() < 2_147_483_647.0;
                if fits && row.class != Class::Measured {
                    out.broken += 1;
                    out.first = out.first.or(Some((raw, m, 0, reference)));
                }
            }
        }
    }
    if refused {
        out.refused += 1;
    } else {
        out.done += 1;
    }
}

/// The inputs of the short run: the 65,536 raw values of 16 bits, and the
/// 65,536 values whose low half is zero, which span the whole range.
fn short_run(row: &Row) -> Outcome {
    let mut out = Outcome::default();
    for k in i16::MIN..=i16::MAX {
        one(row, i32::from(k), &mut out);
        if k != 0 {
            one(row, i32::from(k) << 16, &mut out);
        }
    }
    out
}

/// Every raw value of 32 bits, on all the processors.
fn full_run(row: &Row) -> Outcome {
    let threads = thread::available_parallelism().map_or(1, usize::from) as i64;
    let total = 1i64 << 32;
    let mut out = Outcome::default();
    thread::scope(|scope| {
        let parts: Vec<_> = (0..threads)
            .map(|t| {
                scope.spawn(move || {
                    let mut part = Outcome::default();
                    let first = i64::from(i32::MIN) + total * t / threads;
                    let end = i64::from(i32::MIN) + total * (t + 1) / threads;
                    for raw in first..end {
                        one(row, raw as i32, &mut part);
                    }
                    part
                })
            })
            .collect();
        for part in parts {
            out.merge(&part.join().expect("a worker panicked"));
        }
    });
    out
}

/// The rows of a binary format: each function with its reference.
macro_rules! fx_rows {
    ($f:literal) => {{
        type T = Fx32<$f>;
        const S: f64 = (1u64 << $f) as f64;
        [
            Row {
                name: concat!("fx32<", $f, ">_sqrt"),
                class: Class::Correct,
                scale_in: S,
                scale_out: S,
                run: |raw, mode| T::from_raw(raw).checked_sqrt(mode).map(T::raw),
                reference: f64::sqrt,
            },
            Row {
                name: concat!("fx32<", $f, ">_exp"),
                class: Class::Faithful,
                scale_in: S,
                scale_out: S,
                run: |raw, mode| T::from_raw(raw).checked_exp(mode).map(T::raw),
                reference: cr::exp,
            },
            Row {
                name: concat!("fx32<", $f, ">_ln"),
                class: Class::Faithful,
                scale_in: S,
                scale_out: S,
                run: |raw, mode| T::from_raw(raw).checked_ln(mode).map(T::raw),
                reference: cr::log,
            },
            Row {
                name: concat!("fx32<", $f, ">_sin"),
                class: Class::Faithful,
                scale_in: S,
                scale_out: S,
                run: |raw, mode| Some(T::from_raw(raw).sin(mode).raw()),
                reference: cr::sin,
            },
            Row {
                name: concat!("fx32<", $f, ">_cos"),
                class: Class::Faithful,
                scale_in: S,
                scale_out: S,
                run: |raw, mode| Some(T::from_raw(raw).cos(mode).raw()),
                reference: cr::cos,
            },
            Row {
                name: concat!("fx32<", $f, ">_atan"),
                class: Class::Faithful,
                scale_in: S,
                scale_out: S,
                run: |raw, mode| Some(T::from_raw(raw).atan(mode).raw()),
                reference: cr::atan,
            },
            // An angle in turns: twice the argument is exact, and so is half
            // of the reference.
            Row {
                name: concat!("fx32<", $f, ">_sin_turns"),
                class: Class::Faithful,
                scale_in: S,
                scale_out: S,
                run: |raw, mode| Some(T::from_raw(raw).sin_turns(mode).raw()),
                reference: |x| cr::sinpi(2.0 * x),
            },
            Row {
                name: concat!("fx32<", $f, ">_cos_turns"),
                class: Class::Faithful,
                scale_in: S,
                scale_out: S,
                run: |raw, mode| Some(T::from_raw(raw).cos_turns(mode).raw()),
                reference: |x| cr::cospi(2.0 * x),
            },
            Row {
                name: concat!("fx32<", $f, ">_atan_turns"),
                class: Class::Faithful,
                scale_in: S,
                scale_out: S,
                run: |raw, mode| Some(T::from_raw(raw).atan_turns(mode).raw()),
                reference: |x| cr::atanpi(x) / 2.0,
            },
        ]
    }};
}

/// The rows of a decimal format.
macro_rules! dec_rows {
    ($d:literal) => {{
        type T = Dec32<$d>;
        const S: f64 = 10u64.pow($d) as f64;
        [
            Row {
                name: concat!("dec32<", $d, ">_sqrt"),
                class: Class::Correct,
                scale_in: S,
                scale_out: S,
                run: |raw, mode| T::from_raw(raw).checked_sqrt(mode).map(T::raw),
                reference: f64::sqrt,
            },
            Row {
                name: concat!("dec32<", $d, ">_exp"),
                class: Class::Faithful,
                scale_in: S,
                scale_out: S,
                run: |raw, mode| T::from_raw(raw).checked_exp(mode).map(T::raw),
                reference: cr::exp,
            },
            Row {
                name: concat!("dec32<", $d, ">_ln"),
                class: Class::Faithful,
                scale_in: S,
                scale_out: S,
                run: |raw, mode| T::from_raw(raw).checked_ln(mode).map(T::raw),
                reference: cr::log,
            },
            Row {
                name: concat!("dec32<", $d, ">_sin"),
                class: Class::Faithful,
                scale_in: S,
                scale_out: S,
                run: |raw, mode| Some(T::from_raw(raw).sin(mode).raw()),
                reference: cr::sin,
            },
            Row {
                name: concat!("dec32<", $d, ">_cos"),
                class: Class::Faithful,
                scale_in: S,
                scale_out: S,
                run: |raw, mode| Some(T::from_raw(raw).cos(mode).raw()),
                reference: cr::cos,
            },
            Row {
                name: concat!("dec32<", $d, ">_atan"),
                class: Class::Faithful,
                scale_in: S,
                scale_out: S,
                run: |raw, mode| Some(T::from_raw(raw).atan(mode).raw()),
                reference: cr::atan,
            },
        ]
    }};
}

/// The functions of CMSIS-DSP that have a counterpart here, in their own
/// format: Q31, a fraction over `2^31`.
#[cfg(cmsis)]
mod cmsis {
    use super::{Class, Row, cr};

    unsafe extern "C" {
        fn arm_sqrt_q31(input: i32, out: *mut i32) -> i32;
        fn arm_sin_q31(x: i32) -> i32;
        fn arm_cos_q31(x: i32) -> i32;
    }

    const Q31: f64 = 2_147_483_648.0;

    pub fn rows() -> [Row; 3] {
        [
            Row {
                name: "arm_sqrt_q31",
                class: Class::Measured,
                scale_in: Q31,
                scale_out: Q31,
                run: |raw, _| {
                    let mut out = 0;
                    // SAFETY: the function writes one value through the
                    // pointer, which is valid, and reads nothing else.
                    let status = unsafe { arm_sqrt_q31(raw, &mut out) };
                    (status == 0).then_some(out)
                },
                reference: f64::sqrt,
            },
            // The argument is a fraction of a turn. A negative one is taken
            // by the function as the same angle one turn further.
            Row {
                name: "arm_sin_q31",
                class: Class::Measured,
                scale_in: Q31,
                scale_out: Q31,
                // SAFETY: a pure function of its argument.
                run: |raw, _| Some(unsafe { arm_sin_q31(raw) }),
                reference: |x| cr::sinpi(2.0 * x),
            },
            Row {
                name: "arm_cos_q31",
                class: Class::Measured,
                scale_in: Q31,
                scale_out: Q31,
                // SAFETY: a pure function of its argument.
                run: |raw, _| Some(unsafe { arm_cos_q31(raw) }),
                reference: |x| cr::cospi(2.0 * x),
            },
        ]
    }
}

fn rows() -> Vec<Row> {
    let mut rows = Vec::new();
    rows.extend(fx_rows!(16));
    rows.extend(fx_rows!(30));
    rows.extend(dec_rows!(4));
    #[cfg(cmsis)]
    rows.extend(cmsis::rows());
    rows
}

fn main() -> ExitCode {
    let mut bits = 16;
    let mut names = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--bits" {
            bits = match args.next().as_deref() {
                Some("16") => 16,
                Some("32") => 32,
                _ => {
                    eprintln!("accuracy: --bits takes 16 or 32");
                    return ExitCode::from(2);
                }
            };
        } else {
            names.push(arg);
        }
    }
    let rows = rows();
    if let Some(unknown) = names
        .iter()
        .find(|n| rows.iter().all(|r| r.name != n.as_str()))
    {
        eprintln!("accuracy: no row named {unknown}; the rows are:");
        for row in &rows {
            eprintln!("  {}", row.name);
        }
        return ExitCode::from(2);
    }

    let chosen = |r: &&Row| names.is_empty() || names.iter().any(|n| n == r.name);
    let run = |row: &Row| {
        if bits == 16 {
            short_run(row)
        } else {
            full_run(row)
        }
    };
    // Five decimals, cut and not rounded: a distance below one step never
    // prints as one.
    let cut = |e: f64| (e * 1e5).floor() / 1e5;

    println!(
        "{:<22} {:>10} {:>10}  {:>8} {:>8} {:>8} {:>8} {:>8} {:>8}",
        "function", "inputs", "refused", "floor", "ceil", "trunc", "away", "even", "up"
    );
    let mut failed = false;
    for row in rows
        .iter()
        .filter(|r| r.class != Class::Measured)
        .filter(chosen)
    {
        let out = run(row);
        print!("{:<22} {:>10} {:>10} ", row.name, out.done, out.refused);
        for worst in out.worst {
            print!(" {:>8.5}", cut(worst));
        }
        println!();
        if let Some((raw, m, result, reference)) = out.first {
            failed = true;
            eprintln!(
                "accuracy: {}: {} results outside the contract; the first: raw input {raw}, \
                 mode {:?}, result {result}, reference {reference:.6} steps",
                row.name, out.broken, MODES[m]
            );
        }
    }

    // The functions of the other library have no rounding mode: one figure.
    let mut header = false;
    for row in rows
        .iter()
        .filter(|r| r.class == Class::Measured)
        .filter(chosen)
    {
        if !header {
            println!(
                "\n{:<22} {:>10} {:>10}  {:>14}",
                "function", "inputs", "refused", "error"
            );
            header = true;
        }
        let out = run(row);
        println!(
            "{:<22} {:>10} {:>10}  {:>14.5}",
            row.name,
            out.done,
            out.refused,
            cut(out.worst[0])
        );
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
