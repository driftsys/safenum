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

include!("operations.rs");

/// The entry point.
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let pairs = inputs();
    run(&pairs);
    exit(0)
}
