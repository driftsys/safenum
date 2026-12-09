//! Writes decimal text into a byte buffer, logs each type through `defmt`,
//! and nothing else.
//!
//! `checks/no-fmt/check.sh` builds this program for the bare-metal target
//! and searches its symbols: none may come from `core::fmt`. The panic
//! handler formats nothing, and no panic path is left to call it.
//!
//! Every value comes through `black_box`, so the compiler cannot write the
//! text at compile time.
#![no_std]
#![no_main]

use core::hint::black_box as bb;
use defmt::Format;
use safenum::{Dec32, Dec64, Fx32, Fx64, ParseDecError, Rounding, Signal};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

/// The entry point: the text of each type that has one, at both ends of the
/// number of digits.
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let mut buf = [0u8; 24];
    bb(Dec32::<0>::from_raw(bb(1))
        .checked_text(&mut buf)
        .map(<[u8]>::len));
    bb(Dec32::<2>::from_raw(bb(1))
        .checked_text(&mut buf)
        .map(<[u8]>::len));
    bb(Dec32::<9>::from_raw(bb(1))
        .checked_text(&mut buf)
        .map(<[u8]>::len));
    bb(Dec64::<0>::from_raw(bb(1))
        .checked_text(&mut buf)
        .map(<[u8]>::len));
    bb(Dec64::<18>::from_raw(bb(1))
        .checked_text(&mut buf)
        .map(<[u8]>::len));
    let x = Fx32::<16>::from_raw(bb(1));
    bb(x.display::<0>(Rounding::Floor)
        .checked_text(&mut buf)
        .map(<[u8]>::len));
    bb(x.display::<9>(Rounding::NearestTiesEven)
        .checked_text(&mut buf)
        .map(<[u8]>::len));
    bb(&buf);

    // The `defmt` feature: every type that logs.
    log(&Dec32::<0>::from_raw(bb(1)));
    log(&Dec32::<9>::from_raw(bb(1)));
    log(&Dec64::<0>::from_raw(bb(1)));
    log(&Dec64::<18>::from_raw(bb(1)));
    log(&Fx32::<24>::from_raw(bb(1)));
    log(&Fx64::<40>::from_raw(bb(1)));
    log(&x.display::<0>(Rounding::Floor));
    log(&x.display::<9>(Rounding::NearestTiesEven));
    log(&bb(Rounding::Floor));
    log(&bb(ParseDecError::Invalid));
    log(&bb(Signal::Valid(Dec32::<2>::from_raw(bb(1)))));
    log(&bb(Signal::<Fx32<16>>::NotAvailable));

    #[cfg(feature = "canary")]
    {
        use core::fmt::Write;
        let _ = write!(Sink, "{}", Dec32::<2>::from_raw(bb(1)));
    }

    loop {}
}

/// What a `defmt` log macro does with an argument.
fn log<T: Format>(value: &T) {
    value.format(defmt::export::make_formatter());
}

/// A `defmt` logger that discards its input.
#[defmt::global_logger]
struct Quiet;

// SAFETY: the logger keeps no state, so no call can break an invariant.
unsafe impl defmt::Logger for Quiet {
    fn acquire() {}
    unsafe fn flush() {}
    unsafe fn release() {}
    unsafe fn write(bytes: &[u8]) {
        bb(bytes);
    }
}

/// A writer that discards its input.
#[cfg(feature = "canary")]
struct Sink;

#[cfg(feature = "canary")]
impl core::fmt::Write for Sink {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        bb(text);
        Ok(())
    }
}
