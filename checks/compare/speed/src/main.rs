//! Runs a function of safenum and the matching function of CMSIS-DSP on the
//! same inputs, for `just compare-speed`.
//!
//! The method is that of `checks/insn-count`: the program is built for the
//! bare-metal target and run by `qemu-arm`, which logs one line per executed
//! instruction, and each measured function calls `mark` before each input
//! and once at the end. The same script counts the lines between two marks.
//!
//! CMSIS-DSP works in Q31, a fraction over `2^31`. The nearest format here
//! is `Fx32<30>`: the two functions of a pair get the same 32 bits.
#![no_std]
#![no_main]

use core::hint::black_box as bb;
use safenum::Fx32;
use safenum::Rounding::NearestTiesEven as MODE;

unsafe extern "C" {
    fn arm_sqrt_q31(input: i32, out: *mut i32) -> i32;
    fn arm_sin_q31(x: i32) -> i32;
    fn arm_cos_q31(x: i32) -> i32;
}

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

/// How many inputs each function runs on.
const INPUTS: usize = 64;

/// The inputs: the ends of the range and small values first, then a fixed
/// pseudo-random sequence over every magnitude.
fn inputs() -> [i32; INPUTS] {
    let mut values = [0i32; INPUTS];
    let edges = [0, 1, -1, 65_536, 1 << 30, i32::MAX, i32::MIN, i32::MIN + 1];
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
        values[i] = if i < edges.len() {
            edges[i]
        } else {
            // A random magnitude: a random value shifted by a random count.
            let x = next();
            (x as i32) >> (x >> 59)
        };
        i += 1;
    }
    values
}

/// One measured function per row: `name: |a| expression;`, where `a` is the
/// raw `i32` input.
macro_rules! operations {
    ($($name:ident: |$a:ident| $body:expr;)*) => {
        $(
            #[unsafe(no_mangle)]
            #[unsafe(link_section = concat!(".text.op.", stringify!($name)))]
            #[inline(never)]
            pub extern "C" fn $name(values: &[i32; INPUTS]) {
                for &$a in values {
                    let $a = bb($a);
                    mark();
                    bb($body);
                }
                mark();
            }
        )*

        fn run(values: &[i32; INPUTS]) {
            $($name(bb(values));)*
        }
    };
}

type F = Fx32<30>;

/// A positive raw value.
fn positive(a: i32) -> i32 {
    (a & i32::MAX) | 1
}

operations! {
    // The cost of the loop and of the marks alone, to subtract.
    baseline: |a| a;

    // The square root of a positive value.
    safenum_sqrt: |a| F::from_raw(positive(a)).checked_sqrt(MODE);
    cmsis_sqrt_q31: |a| {
        let mut out = 0;
        // SAFETY: the function writes one value through the pointer, which
        // is valid, and reads nothing else.
        let status = unsafe { arm_sqrt_q31(positive(a), &mut out) };
        (status, out)
    };

    // The sine and the cosine of an angle in turns.
    safenum_sin_turns: |a| F::from_raw(a).sin_turns(MODE);
    // SAFETY: a pure function of its argument.
    cmsis_sin_q31: |a| unsafe { arm_sin_q31(a) };
    safenum_cos_turns: |a| F::from_raw(a).cos_turns(MODE);
    // SAFETY: a pure function of its argument.
    cmsis_cos_q31: |a| unsafe { arm_cos_q31(a) };
}

/// The entry point.
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let values = inputs();
    run(&values);
    exit(0)
}
