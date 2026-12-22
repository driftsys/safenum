//! Runs each operation on a fixed set of inputs, for `just insn-count`.
//!
//! The program is built for the bare-metal target and run by `qemu-arm`,
//! which logs one line per executed instruction. Each operation is a function
//! of its own, named after it, that calls `mark` before each input and once
//! at the end: the recipe counts the lines between two marks.
//!
//! The rounding mode is a constant, as it is in ordinary use. The operands
//! come through `black_box`, so nothing is computed at compile time.
#![no_std]
#![no_main]

use core::hint::black_box as bb;
use safenum::Rounding::NearestTiesEven as MODE;
use safenum::{Dec32, Dec64, Fx32, Fx64, Integrator, Linear, LowPass, MovingAverage};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    exit(1)
}

/// Ends the program with the Linux `exit` call, which `qemu-arm` serves.
fn exit(code: u32) -> ! {
    // SAFETY: the call does not return and touches no memory. Its number goes
    // in r7, the frame pointer of Thumb code, which cannot be named as an
    // operand and is set by hand; nothing runs after the call.
    unsafe { core::arch::asm!("movs r7, #1", "svc 0", in("r0") code, options(noreturn)) }
}

/// The boundary between two measured calls.
#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn mark() {
    bb(());
}

/// How many inputs each operation runs on.
const INPUTS: usize = 64;

/// The input pairs: the ends of the range and small values first, then a
/// fixed pseudo-random sequence over every magnitude.
fn inputs() -> [(i32, i32); INPUTS] {
    let mut pairs = [(0i32, 0i32); INPUTS];
    let edges = [
        (0, 1),
        (1, 1),
        (-1, 3),
        (65_536, 65_536),
        (i32::MAX, 1),
        (i32::MIN, -1),
        (i32::MAX, i32::MAX),
        (i32::MIN, i32::MAX),
    ];
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        // SplitMix64.
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    let mut i = 0;
    while i < INPUTS {
        pairs[i] = if i < edges.len() {
            edges[i]
        } else {
            // A random magnitude: a random value shifted by a random count.
            let (x, y) = (next(), next());
            ((x as i32) >> (x >> 59), (y as i32) >> (y >> 59))
        };
        i += 1;
    }
    pairs
}

/// One measured function per operation: `name: |a, b| expression;`, where
/// `a` and `b` are the two raw `i32` inputs.
macro_rules! operations {
    ($($name:ident: |$a:ident, $b:ident| $body:expr;)*) => {
        $(
            // Its own section: two operations that compile to the same
            // code are then not merged into one function, which would lose
            // a row of the table.
            #[unsafe(no_mangle)]
            #[unsafe(link_section = concat!(".text.op.", stringify!($name)))]
            #[inline(never)]
            pub extern "C" fn $name(pairs: &[(i32, i32); INPUTS]) {
                for &($a, $b) in pairs {
                    let ($a, $b) = (bb($a), bb($b));
                    mark();
                    bb($body);
                }
                mark();
            }
        )*

        fn run(pairs: &[(i32, i32); INPUTS]) {
            $($name(bb(pairs));)*
        }
    };
}

type F = Fx32<16>;
type D = Dec32<4>;
type F64 = Fx64<32>;
type D64 = Dec64<4>;

/// A 64-bit raw value from two 32-bit ones.
fn wide(a: i32, b: i32) -> i64 {
    ((a as i64) << 20) ^ b as i64
}

/// A raw value of magnitude below 16 in `Fx32<16>`, or below 105 in
/// `Dec32<4>`: inside the domain of the exponentials and of the powers.
fn small(a: i32) -> i32 {
    a >> 11
}

/// A positive raw value.
fn positive(a: i32) -> i32 {
    (a & i32::MAX) | 1
}

/// An integer exponent in `-64..=63`.
fn large(b: i32) -> i32 {
    b >> 25
}

operations! {
    // The cost of the loop and of the marks alone, to subtract.
    baseline: |a, b| (a, b);

    // A sum is the same code for the decimal and the binary type.
    add32: |a, b| F::from_raw(a).checked_add(F::from_raw(b));
    fx32_mul: |a, b| F::from_raw(a).checked_mul(F::from_raw(b), MODE);
    fx32_dot4: |a, b| {
        let (x, y) = (F::from_raw(a), F::from_raw(b));
        F::checked_dot(&[x, y, x, y], &[y, x, x, y], MODE)
    };
    fx32_mul_add: |a, b| F::from_raw(a).checked_mul_add(F::from_raw(b), F::from_raw(a ^ b), MODE);
    fx32_mul_to: |a, b| F::from_raw(a).checked_mul_to::<24, 12>(Fx32::from_raw(b), MODE);
    fx32_div: |a, b| F::from_raw(a).checked_div(F::from_raw(b), MODE);
    fx32_div_int: |a, b| F::from_raw(a).checked_div_int(b, MODE);
    fx32_rescale: |a, b| (F::from_raw(a).checked_rescale::<8>(MODE), b);
    fx32_to_dec: |a, b| (F::from_raw(a).checked_to_dec::<4>(MODE), b);
    fx32_sqrt: |a, b| (F::from_raw(positive(a)).checked_sqrt(MODE), b);
    fx32_recip: |a, b| (F::from_raw(a).checked_recip(MODE), b);
    fx32_hypot: |a, b| F::from_raw(a).checked_hypot(F::from_raw(b), MODE);
    fx32_exp: |a, b| (F::from_raw(small(a)).checked_exp(MODE), b);
    fx32_exp2: |a, b| (F::from_raw(small(a)).checked_exp2(MODE), b);
    fx32_ln: |a, b| (F::from_raw(positive(a)).checked_ln(MODE), b);
    fx32_log2: |a, b| (F::from_raw(positive(a)).checked_log2(MODE), b);
    // A format above `Fx32<16>`, which takes the full kernel of the logarithm.
    fx32_ln_fine: |a, b| (Fx32::<24>::from_raw(positive(a)).checked_ln(MODE), b);
    fx32_powi: |a, b| F::from_raw(small(a)).checked_powi(b & 7, MODE);
    fx32_powi_large: |a, b| F::from_raw(small(a)).checked_powi(large(b), MODE);
    fx32_pow: |a, b| F::from_raw(positive(small(a))).checked_pow(F::from_raw(small(b)), MODE);
    // The exponents 1/2 and 3/4, which look for an exact root before the
    // general method, and the nearest value to 1/10, which does not.
    fx32_pow_half: |a, b| (F::from_raw(positive(small(a))).checked_pow(F::from_raw(1 << 15), MODE), b);
    fx32_pow_3_4: |a, b| (F::from_raw(positive(small(a))).checked_pow(F::from_raw(3 << 14), MODE), b);
    fx32_pow_tenth: |a, b| (F::from_raw(positive(small(a))).checked_pow(F::from_raw(6554), MODE), b);
    fx32_sin: |a, b| (F::from_raw(a).sin(MODE), b);
    fx32_cos: |a, b| (F::from_raw(a).cos(MODE), b);
    fx32_sin_cos: |a, b| F::from_raw(a).sin_cos(MODE);
    fx32_sin_turns: |a, b| (F::from_raw(a).sin_turns(MODE), b);
    fx32_sin_cos_turns: |a, b| F::from_raw(a).sin_cos_turns(MODE);
    // A format above `Fx32<16>`, which takes the full kernel of the sine.
    fx32_sin_fine: |a, b| (Fx32::<24>::from_raw(a).sin(MODE), b);
    fx32_sin_cos_fine: |a, b| Fx32::<24>::from_raw(a).sin_cos(MODE);
    fx32_atan2: |a, b| F::from_raw(a).checked_atan2(F::from_raw(b), MODE);
    fx32_atan2_turns: |a, b| F::from_raw(a).checked_atan2_turns(F::from_raw(b), MODE);
    fx32_atan2_fine: |a, b| Fx32::<24>::from_raw(a).checked_atan2(Fx32::from_raw(b), MODE);
    fx32_to_degrees: |a, b| (F::from_raw(a).checked_to_degrees(MODE), b);
    fx32_to_radians: |a, b| (F::from_raw(a).to_radians(MODE), b);
    fx32_lerp: |a, b| F::from_raw(a).checked_lerp(F::from_raw(b), Fx32::<16>::from_raw(a & 0xffff), MODE);

    dec32_mul: |a, b| D::from_raw(a).checked_mul(D::from_raw(b), MODE);
    dec32_mul_to: |a, b| D::from_raw(a).checked_mul_to::<4, 4>(D::from_raw(b), MODE);
    dec32_dot4: |a, b| {
        let (x, y) = (D::from_raw(a), D::from_raw(b));
        D::checked_dot(&[x, y, x, y], &[y, x, x, y], MODE)
    };
    dec32_mul_add: |a, b| D::from_raw(a).checked_mul_add(D::from_raw(b), D::from_raw(a ^ b), MODE);
    dec32_div: |a, b| D::from_raw(a).checked_div(D::from_raw(b), MODE);
    dec32_midpoint: |a, b| D::from_raw(a).midpoint(D::from_raw(b), MODE);
    dec32_div_int: |a, b| D::from_raw(a).checked_div_int(b, MODE);
    dec32_rem_euclid: |a, b| D::from_raw(a).checked_rem_euclid(D::from_raw(b));
    dec32_rescale: |a, b| (D::from_raw(a).checked_rescale::<2>(MODE), b);
    dec32_round_to_int: |a, b| (D::from_raw(a).round_to_int(MODE), b);
    dec32_fract: |a, b| (D::from_raw(a).fract(), b);
    dec32_to_fx: |a, b| (D::from_raw(a).checked_to_fx::<16>(MODE), b);
    dec32_sqrt: |a, b| (D::from_raw(positive(a)).checked_sqrt(MODE), b);
    dec32_recip: |a, b| (D::from_raw(a).checked_recip(MODE), b);
    dec32_exp: |a, b| (D::from_raw(small(a)).checked_exp(MODE), b);
    dec32_ln: |a, b| (D::from_raw(positive(a)).checked_ln(MODE), b);
    // A format above `Dec32<4>`, which takes the full kernel of the logarithm.
    dec32_ln_fine: |a, b| (Dec32::<6>::from_raw(positive(a)).checked_ln(MODE), b);
    dec32_powi: |a, b| D::from_raw(small(a)).checked_powi(b & 7, MODE);
    dec32_powi_large: |a, b| D::from_raw(small(a)).checked_powi(large(b), MODE);
    dec32_pow: |a, b| D::from_raw(positive(small(a))).checked_pow(D::from_raw(small(b)), MODE);
    // The exponents 1/2, 3/4, 1/5 and 1/10: each looks for an exact root.
    dec32_pow_half: |a, b| (D::from_raw(positive(small(a))).checked_pow(D::from_raw(5000), MODE), b);
    dec32_pow_3_4: |a, b| (D::from_raw(positive(small(a))).checked_pow(D::from_raw(7500), MODE), b);
    dec32_pow_fifth: |a, b| (D::from_raw(positive(small(a))).checked_pow(D::from_raw(2000), MODE), b);
    dec32_pow_tenth: |a, b| (D::from_raw(positive(small(a))).checked_pow(D::from_raw(1000), MODE), b);
    dec32_sin: |a, b| (D::from_raw(a).sin(MODE), b);
    dec32_sin_cos: |a, b| D::from_raw(a).sin_cos(MODE);
    dec32_sin_turns: |a, b| (D::from_raw(a).sin_turns(MODE), b);
    dec32_sin_cos_turns: |a, b| D::from_raw(a).sin_cos_turns(MODE);
    // A format above `Dec32<4>`, which takes the full kernel of the sine.
    dec32_sin_fine: |a, b| (Dec32::<6>::from_raw(a).sin(MODE), b);
    dec32_sin_cos_fine: |a, b| Dec32::<6>::from_raw(a).sin_cos(MODE);
    dec32_atan2: |a, b| D::from_raw(a).checked_atan2(D::from_raw(b), MODE);
    dec32_atan2_turns: |a, b| D::from_raw(a).checked_atan2_turns(D::from_raw(b), MODE);
    dec32_atan2_fine: |a, b| Dec32::<6>::from_raw(a).checked_atan2(Dec32::from_raw(b), MODE);
    dec32_to_degrees: |a, b| (D::from_raw(a).checked_to_degrees(MODE), b);
    dec32_to_radians: |a, b| (D::from_raw(a).to_radians(MODE), b);

    fx64_midpoint: |a, b| F64::from_raw(wide(a, b)).midpoint(F64::from_raw(wide(b, a)), MODE);
    add64: |a, b| F64::from_raw(wide(a, b)).checked_add(F64::from_raw(wide(b, a)));
    fx64_mul: |a, b| F64::from_raw(wide(a, b)).checked_mul(F64::from_raw(wide(b, a)), MODE);
    fx64_div: |a, b| F64::from_raw(wide(a, b)).checked_div(F64::from_raw(wide(b, a)), MODE);
    fx64_to_dec: |a, b| F64::from_raw(wide(a, b)).checked_to_dec::<4>(MODE);
    fx64_sin: |a, b| (F64::from_raw(wide(a, b)).sin(MODE), b);
    fx64_cos: |a, b| (F64::from_raw(wide(a, b)).cos(MODE), b);
    fx64_sin_cos: |a, b| F64::from_raw(wide(a, b)).sin_cos(MODE);
    fx64_sin_turns: |a, b| (F64::from_raw(wide(a, b)).sin_turns(MODE), b);
    fx64_sin_cos_turns: |a, b| F64::from_raw(wide(a, b)).sin_cos_turns(MODE);
    fx64_atan2: |a, b| F64::from_raw(wide(a, b)).checked_atan2(F64::from_raw(wide(b, a)), MODE);
    fx64_atan2_turns: |a, b| F64::from_raw(wide(a, b)).checked_atan2_turns(F64::from_raw(wide(b, a)), MODE);
    fx64_to_degrees: |a, b| (F64::from_raw(wide(a, b)).checked_to_degrees(MODE), b);
    fx64_to_radians: |a, b| (F64::from_raw(wide(a, b)).to_radians(MODE), b);
    fx64_lerp: |a, b| F64::from_raw(wide(a, b)).checked_lerp(F64::from_raw(wide(b, a)), Fx64::<16>::from_raw((a & 0xffff) as i64), MODE);
    fx64_interp: |a, b| {
        let xs = [F64::from_raw(i64::MIN), F64::from_raw(wide(b, a) | 1), F64::from_raw(i64::MAX)];
        let ys = [F64::from_raw(wide(a, b)), F64::from_raw(wide(b, b)), F64::from_raw(wide(a, a))];
        F64::from_raw(wide(a, a)).checked_interp(&xs, &ys, MODE)
    };
    fx64_display: |a, b| F64::from_raw(wide(a, b)).display::<4>(MODE).scaled();
    fx64_exp: |a, b| F64::from_raw(wide(a >> 16, b)).checked_exp(MODE);
    fx64_exp2: |a, b| F64::from_raw(wide(a >> 16, b)).checked_exp2(MODE);
    fx64_exp10: |a, b| F64::from_raw(wide(a >> 16, b)).checked_exp10(MODE);
    fx64_ln: |a, b| F64::from_raw(wide(positive(a), positive(b))).checked_ln(MODE);
    fx64_log2: |a, b| F64::from_raw(wide(positive(a), positive(b))).checked_log2(MODE);
    fx64_log10: |a, b| F64::from_raw(wide(positive(a), positive(b))).checked_log10(MODE);
    fx64_powi: |a, b| F64::from_raw(wide(a >> 16, b)).checked_powi(b & 7, MODE);
    fx64_powi_large: |a, b| F64::from_raw(wide(a >> 16, b)).checked_powi(large(b), MODE);
    // The low part is positive too: `wide` joins its parts with an exclusive
    // or, so a negative one would make the base negative, which is refused
    // before any work.
    fx64_pow: |a, b| F64::from_raw(wide(positive(a) >> 16, positive(b))).checked_pow(F64::from_raw(wide(b >> 16, a)), MODE);
    fx64_pow_half: |a, b| F64::from_raw(wide(positive(a) >> 16, positive(b))).checked_pow(F64::from_raw(1 << 31), MODE);
    fx64_pow_3_4: |a, b| F64::from_raw(wide(positive(a) >> 16, positive(b))).checked_pow(F64::from_raw(3 << 30), MODE);
    fx64_pow_tenth: |a, b| F64::from_raw(wide(positive(a) >> 16, positive(b))).checked_pow(F64::from_raw(429_496_730), MODE);

    dec64_mul: |a, b| D64::from_raw(wide(a, b)).checked_mul(D64::from_raw(wide(b, a)), MODE);
    dec64_mul_add: |a, b| D64::from_raw(wide(a, b)).checked_mul_add(D64::from_raw(wide(b, a)), D64::from_raw(wide(a, a)), MODE);
    dec64_div: |a, b| D64::from_raw(wide(a, b)).checked_div(D64::from_raw(wide(b, a)), MODE);
    dec64_div_int: |a, b| D64::from_raw(wide(a, b)).checked_div_int(b as i64, MODE);
    dec64_rem_euclid: |a, b| D64::from_raw(wide(a, b)).checked_rem_euclid(D64::from_raw(wide(b, a)));
    dec64_to_fx: |a, b| D64::from_raw(wide(a, b)).checked_to_fx::<32>(MODE);
    dec64_round_to_int: |a, b| D64::from_raw(wide(a, b)).round_to_int(MODE);
    dec64_fract: |a, b| D64::from_raw(wide(a, b)).fract();
    dec64_rescale: |a, b| D64::from_raw(wide(a, b)).checked_rescale::<2>(MODE);
    dec64_sin: |a, b| (D64::from_raw(wide(a, b)).sin(MODE), b);
    dec64_sin_cos: |a, b| D64::from_raw(wide(a, b)).sin_cos(MODE);
    dec64_sin_turns: |a, b| (D64::from_raw(wide(a, b)).sin_turns(MODE), b);
    dec64_sin_cos_turns: |a, b| D64::from_raw(wide(a, b)).sin_cos_turns(MODE);
    dec64_atan2: |a, b| D64::from_raw(wide(a, b)).checked_atan2(D64::from_raw(wide(b, a)), MODE);
    dec64_atan2_turns: |a, b| D64::from_raw(wide(a, b)).checked_atan2_turns(D64::from_raw(wide(b, a)), MODE);
    dec64_to_degrees: |a, b| (D64::from_raw(wide(a, b)).checked_to_degrees(MODE), b);
    dec64_to_radians: |a, b| (D64::from_raw(wide(a, b)).to_radians(MODE), b);
    dec64_lerp: |a, b| D64::from_raw(wide(a, b)).checked_lerp(D64::from_raw(wide(b, a)), Dec64::<4>::from_raw((a & 0x1fff) as i64), MODE);
    dec64_exp: |a, b| (D64::from_raw((a >> 14) as i64).checked_exp(MODE), b);
    dec64_exp2: |a, b| (D64::from_raw((a >> 14) as i64).checked_exp2(MODE), b);
    dec64_exp10: |a, b| (D64::from_raw((a >> 14) as i64).checked_exp10(MODE), b);
    dec64_log2: |a, b| D64::from_raw(wide(positive(a), positive(b))).checked_log2(MODE);
    dec64_ln: |a, b| D64::from_raw(wide(positive(a), positive(b))).checked_ln(MODE);
    dec64_log10: |a, b| D64::from_raw(wide(positive(a), positive(b))).checked_log10(MODE);
    dec64_powi: |a, b| D64::from_raw((a >> 14) as i64).checked_powi(b & 7, MODE);
    dec64_powi_large: |a, b| D64::from_raw((a >> 14) as i64).checked_powi(large(b), MODE);
    // The last bit is set after the shift: a base of zero takes the short
    // path.
    dec64_pow: |a, b| D64::from_raw(((positive(a) >> 14) | 1) as i64).checked_pow(D64::from_raw((b >> 14) as i64), MODE);
    dec64_pow_half: |a, b| (D64::from_raw(((positive(a) >> 14) | 1) as i64).checked_pow(D64::from_raw(5000), MODE), b);
    dec64_pow_3_4: |a, b| (D64::from_raw(((positive(a) >> 14) | 1) as i64).checked_pow(D64::from_raw(7500), MODE), b);
    dec64_pow_fifth: |a, b| (D64::from_raw(((positive(a) >> 14) | 1) as i64).checked_pow(D64::from_raw(2000), MODE), b);
    dec64_pow_tenth: |a, b| (D64::from_raw(((positive(a) >> 14) | 1) as i64).checked_pow(D64::from_raw(1000), MODE), b);

    signal_decode: |a, b| match Linear::<2>::new(Dec32::from_raw(positive(b) >> 20), Dec32::from_raw(a >> 12)) {
        Some(coding) => coding.checked_decode((a >> 16) as i64),
        None => None,
    };
    signal_encode: |a, b| match Linear::<2>::new(Dec32::from_raw(positive(b) >> 20), Dec32::from_raw(a >> 12)) {
        Some(coding) => coding.encode(Dec32::from_raw(a), MODE),
        None => 0,
    };
    low_pass_update: |a, b| match LowPass::<16>::new(4, F::from_raw(b), MODE) {
        Some(mut filter) => filter.update(F::from_raw(a)).raw(),
        None => 0,
    };
    moving_average: |a, b| {
        let mut filter = MovingAverage::<16, 8>::new();
        filter.update(F::from_raw(a));
        filter.update(F::from_raw(b));
        filter.value(MODE)
    };
    integrator_update: |a, b| match Integrator::<16>::new(Fx32::<10>::from_raw(1), F::MIN, F::MAX) {
        Some(mut filter) => {
            filter.saturating_update(F::from_raw(a));
            filter.saturating_update(F::from_raw(b));
            filter.value(MODE).raw()
        }
        None => 0,
    };

    signal64_decode: |a, b| match safenum::Linear64::<4>::new(D64::from_raw(wide(positive(b) >> 20, a)), D64::from_raw(wide(a >> 12, b))) {
        Some(coding) => coding.checked_decode((a >> 16) as i64),
        None => None,
    };
    signal64_encode: |a, b| match safenum::Linear64::<4>::new(D64::from_raw(wide(positive(b) >> 20, a)), D64::from_raw(wide(a >> 12, b))) {
        Some(coding) => coding.checked_encode(D64::from_raw(wide(a, b)), MODE),
        None => None,
    };
    low_pass64_update: |a, b| match safenum::LowPass64::<32>::new(4, F64::from_raw(wide(b, a)), MODE) {
        Some(mut filter) => filter.update(F64::from_raw(wide(a, b))).raw(),
        None => 0,
    };
    moving_average64: |a, b| {
        let mut filter = safenum::MovingAverage64::<32, 8>::new();
        filter.update(F64::from_raw(wide(a, b)));
        filter.update(F64::from_raw(wide(b, a)));
        filter.value(MODE)
    };
    integrator64_update: |a, b| match safenum::Integrator64::<32>::new(Fx64::<10>::from_raw(1), F64::MIN, F64::MAX) {
        Some(mut filter) => {
            filter.saturating_update(F64::from_raw(wide(a, b)));
            filter.saturating_update(F64::from_raw(wide(b, a)));
            filter.value(MODE).raw()
        }
        None => 0,
    };
    // The functions of the 64-bit types.
    fx64_mul_to: |a, b| F64::from_raw(wide(a, b)).checked_mul_to::<40, 20>(Fx64::from_raw(wide(b, a)), MODE);
    fx64_div_to: |a, b| F64::from_raw(wide(a, b)).checked_div_to::<40, 20>(Fx64::from_raw(wide(b, a)), MODE);
    // A quotient scaled down: its divisor exceeds 64 bits.
    fx64_div_to_down: |a, b| F64::from_raw(wide(a, b)).checked_div_to::<8, 8>(Fx64::from_raw(wide(b, a)), MODE);
    fx64_sqrt: |a, b| (F64::from_raw(wide(positive(a), b & i32::MAX)).checked_sqrt(MODE), b);
    fx64_recip: |a, b| F64::from_raw(wide(a, b)).checked_recip(MODE);
    // A hypotenuse is the same code for the decimal and the binary type.
    hypot64: |a, b| F64::from_raw(wide(a, b)).checked_hypot(F64::from_raw(wide(b, a)), MODE);
    dec64_mul_to: |a, b| D64::from_raw(wide(a, b)).checked_mul_to::<6, 2>(Dec64::from_raw(wide(b, a)), MODE);
    // A product whose step exceeds 10^18: two divisions.
    dec64_mul_to_two: |a, b| Dec64::<18>::from_raw(wide(a, b)).checked_mul_to::<18, 12>(Dec64::from_raw(wide(b, a)), MODE);
    dec64_div_to: |a, b| D64::from_raw(wide(a, b)).checked_div_to::<6, 2>(Dec64::from_raw(wide(b, a)), MODE);
    // A quotient scaled down: its divisor exceeds 64 bits.
    dec64_div_to_down: |a, b| D64::from_raw(wide(a, b)).checked_div_to::<1, 1>(Dec64::from_raw(wide(b, a)), MODE);
    dec64_sqrt: |a, b| (D64::from_raw(wide(positive(a), b & i32::MAX)).checked_sqrt(MODE), b);
    dec64_recip: |a, b| D64::from_raw(wide(a, b)).checked_recip(MODE);

    // Decimal text into a byte buffer, without `core::fmt`. The buffer
    // goes through `black_box`, so that its bytes are written.
    dec32_text: |a, b| {
        let mut buf = [0u8; 12];
        let len = D::from_raw(a).checked_text(&mut buf).map(<[u8]>::len);
        (bb(buf), len, b)
    };
    dec64_text: |a, b| {
        let mut buf = [0u8; 21];
        let len = D64::from_raw(wide(a, b)).checked_text(&mut buf).map(<[u8]>::len);
        (bb(buf), len)
    };
    fx32_display_text: |a, b| {
        let mut buf = [0u8; 16];
        let len = F::from_raw(a).display::<4>(MODE).checked_text(&mut buf).map(<[u8]>::len);
        (bb(buf), len, b)
    };
}

/// The entry point.
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let pairs = inputs();
    run(&pairs);
    exit(0)
}
