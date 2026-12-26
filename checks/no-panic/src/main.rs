//! Links only if no public operation of safenum can reach a panic.
//!
//! The panic handler calls a function that does not exist. In a release
//! build the linker drops the handler when nothing refers to it; if one
//! panic path survives in the code below, the handler stays, and the link
//! fails on the missing symbol `safenum_has_a_panic_path`.
//!
//! Every argument comes through `black_box`, so the compiler cannot fold a
//! call away, and every result goes back through it.
#![no_std]
#![no_main]

use core::fmt::Write;
use core::hint::black_box as bb;
use defmt::Format;
use safenum::{
    Dec32, Dec64, Fx32, Fx64, Integrator, Linear, LowPass, MovingAverage, ParseDecError, Rounding,
    Signal, SignalDef, div_round,
};

#[allow(dead_code, reason = "the check uses a part of the format")]
#[path = "../../../tests/common/wire.rs"]
mod wire;

unsafe extern "C" {
    fn safenum_has_a_panic_path() -> !;
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    // SAFETY: never executed; the symbol exists to fail the link.
    unsafe { safenum_has_a_panic_path() }
}

const MODES: [Rounding; 6] = [
    Rounding::Floor,
    Rounding::Ceil,
    Rounding::Trunc,
    Rounding::NearestTiesAway,
    Rounding::NearestTiesEven,
    Rounding::NearestTiesUp,
];

/// A rounding mode the compiler cannot know.
fn mode() -> Rounding {
    match MODES.get(bb(0usize)) {
        Some(&mode) => mode,
        None => Rounding::Floor,
    }
}

macro_rules! dec32 {
    ($($d:literal),*) => {$({
        type T = Dec32<$d>;
        let (a, b) = (T::from_raw(bb(1)), T::from_raw(bb(2)));
        let m = mode();
        bb(T::checked_from_int(bb(1)));
        bb(T::saturating_from_int(bb(1)));
        bb(a.checked_add(b));
        bb(a.checked_sub(b));
        bb(a.checked_neg());
        bb(a.checked_abs());
        bb(a.signum());
        bb(a.is_zero());
        bb(a.is_negative());
        bb(a.saturating_neg());
        bb(a.saturating_abs());
        bb(a.checked_abs_diff(b));
        bb(a.saturating_abs_diff(b));
        bb(a.midpoint(b, m));
        bb(a.saturating_add(b));
        bb(T::checked_sum(bb(&[a, b, a])));
        bb(T::saturating_sum(bb(&[a, b, a])));
        bb(T::checked_dot(bb(&[a, b]), bb(&[b, a]), m));
        bb(T::saturating_dot(bb(&[a, b]), bb(&[b, a]), m));
        bb(a.checked_mul_add(b, a, m));
        bb(a.saturating_mul_add(b, a, m));
        bb(a.saturating_sub(b));
        bb(a.checked_mul_int(bb(3)));
        bb(a.saturating_mul_int(bb(3)));
        bb(a.checked_div_int(bb(3), m));
        bb(a.saturating_div_int(bb(3), m));
        bb(T::checked_from_f64(bb(1.5f64), m));
        bb(T::checked_from_f32(bb(1.5f32), m));
        bb(a.to_f64(m));
        bb(a.to_f32(m));
        bb(a.checked_sqrt(m));
        bb(a.checked_recip(m));
        bb(a.saturating_recip(m));
        bb(a.checked_hypot(b, m));
        bb(a.saturating_hypot(b, m));
        bb(a.checked_exp(m));
        bb(a.saturating_exp(m));
        bb(a.saturating_exp2(m));
        bb(a.saturating_exp10(m));
        bb(a.checked_exp2(m));
        bb(a.checked_exp10(m));
        bb(a.checked_ln(m));
        bb(a.saturating_ln(m));
        bb(a.checked_log2(m));
        bb(a.saturating_log2(m));
        bb(a.checked_log10(m));
        bb(a.saturating_log10(m));
        bb(a.checked_powi(bb(3), m));
        bb(a.saturating_powi(bb(3), m));
        bb(a.checked_pow(b, m));
        bb(a.saturating_pow(b, m));
        bb(a.sin(m));
        bb(a.cos(m));
        bb(a.sin_cos(m));
        bb(a.sin_turns(m));
        bb(a.cos_turns(m));
        bb(a.sin_cos_turns(m));
        bb(a.checked_atan2(b, m));
        bb(a.saturating_atan2(b, m));
        bb(a.atan(m));
        bb(a.checked_atan2_turns(b, m));
        bb(a.atan_turns(m));
        bb(a.checked_to_degrees(m));
        bb(a.saturating_to_degrees(m));
        bb(a.to_radians(m));
        bb(a.checked_lerp(b, T::from_raw(bb(1)), m));
        bb(a.checked_interp(bb(&[a, b]), bb(&[b, a]), m));
        bb(a.saturating_interp(bb(&[a, b]), bb(&[b, a]), m));
        bb(a.round_to_int(m));
        bb(a.checked_div_euclid(b));
        bb(a.saturating_div_euclid(b));
        bb(a.checked_rem_euclid(b));
        bb(a.fract());
        bb(a.checked_rescale::<0>(m));
        bb(a.saturating_rescale::<0>(m));
        bb(a.checked_rescale::<9>(m));
        bb(a.saturating_rescale::<9>(m));
        bb(a.checked_mul(b, m));
        bb(a.saturating_mul(b, m));
        bb(a.checked_mul_to::<$d, $d>(b, m));
        bb(a.saturating_mul_to::<$d, $d>(b, m));
        bb(a.checked_mul_to::<0, 9>(Dec32::from_raw(bb(1)), m));
        bb(a.saturating_mul_to::<0, 9>(Dec32::from_raw(bb(1)), m));
        bb(a.checked_div_to::<$d, $d>(b, m));
        bb(a.saturating_div_to::<$d, $d>(b, m));
        bb(a.checked_div_to::<9, 0>(Dec32::from_raw(bb(1)), m));
        bb(a.saturating_div_to::<9, 0>(Dec32::from_raw(bb(1)), m));
        bb(a.checked_div(b, m));
        bb(a.saturating_div(b, m));
        bb(a.saturating_to_fx::<0>(m));
        bb(a.checked_to_fx::<24>(m));
        bb(a.checked_to_fx::<30>(m));
        bb(a.to_dec64());
        let _ = bb(T::parse(bb("1.5")));
    })*};
}

macro_rules! fx32 {
    ($($f:literal),*) => {$({
        type T = Fx32<$f>;
        let (a, b) = (T::from_raw(bb(1)), T::from_raw(bb(2)));
        let m = mode();
        bb(T::checked_from_int(bb(1)));
        bb(T::saturating_from_int(bb(1)));
        bb(a.checked_add(b));
        bb(a.checked_sub(b));
        bb(a.checked_neg());
        bb(a.checked_abs());
        bb(a.signum());
        bb(a.is_zero());
        bb(a.is_negative());
        bb(a.saturating_neg());
        bb(a.saturating_abs());
        bb(a.checked_abs_diff(b));
        bb(a.saturating_abs_diff(b));
        bb(a.midpoint(b, m));
        bb(a.saturating_add(b));
        bb(T::checked_sum(bb(&[a, b, a])));
        bb(T::saturating_sum(bb(&[a, b, a])));
        bb(T::checked_dot(bb(&[a, b]), bb(&[b, a]), m));
        bb(T::saturating_dot(bb(&[a, b]), bb(&[b, a]), m));
        bb(a.checked_mul_add(b, a, m));
        bb(a.saturating_mul_add(b, a, m));
        bb(a.saturating_sub(b));
        bb(a.saturating_mul(b, m));
        bb(a.checked_mul(b, m));
        bb(a.checked_mul_int(bb(3)));
        bb(a.saturating_mul_int(bb(3)));
        bb(a.checked_div_int(bb(3), m));
        bb(a.saturating_div_int(bb(3), m));
        bb(a.saturating_mul_to::<$f, $f>(b, m));
        bb(a.checked_mul_to::<0, 30>(Fx32::from_raw(bb(1)), m));
        bb(a.checked_div_to::<$f, $f>(b, m));
        bb(a.saturating_div_to::<30, 0>(Fx32::from_raw(bb(1)), m));
        bb(a.checked_div(b, m));
        bb(a.saturating_div(b, m));
        bb(T::checked_from_f64(bb(1.5f64), m));
        bb(T::checked_from_f32(bb(1.5f32), m));
        bb(a.to_f64());
        bb(a.to_f32(m));
        bb(a.checked_sqrt(m));
        bb(a.checked_recip(m));
        bb(a.saturating_recip(m));
        bb(a.checked_hypot(b, m));
        bb(a.saturating_hypot(b, m));
        bb(a.checked_exp(m));
        bb(a.saturating_exp(m));
        bb(a.saturating_exp2(m));
        bb(a.saturating_exp10(m));
        bb(a.checked_exp2(m));
        bb(a.checked_exp10(m));
        bb(a.checked_ln(m));
        bb(a.saturating_ln(m));
        bb(a.checked_log2(m));
        bb(a.saturating_log2(m));
        bb(a.checked_log10(m));
        bb(a.saturating_log10(m));
        bb(a.checked_powi(bb(3), m));
        bb(a.saturating_powi(bb(3), m));
        bb(a.checked_pow(b, m));
        bb(a.saturating_pow(b, m));
        bb(a.sin(m));
        bb(a.cos(m));
        bb(a.sin_cos(m));
        bb(a.sin_turns(m));
        bb(a.cos_turns(m));
        bb(a.sin_cos_turns(m));
        bb(a.checked_atan2(b, m));
        bb(a.saturating_atan2(b, m));
        bb(a.atan(m));
        bb(a.checked_atan2_turns(b, m));
        bb(a.atan_turns(m));
        bb(a.checked_to_degrees(m));
        bb(a.saturating_to_degrees(m));
        bb(a.to_radians(m));
        bb(a.checked_lerp(b, T::from_raw(bb(1)), m));
        bb(a.checked_interp(bb(&[a, b]), bb(&[b, a]), m));
        bb(a.saturating_interp(bb(&[a, b]), bb(&[b, a]), m));
        bb(a.round_to_int(m));
        bb(a.checked_div_euclid(b));
        bb(a.saturating_div_euclid(b));
        bb(a.checked_rem_euclid(b));
        bb(a.fract());
        bb(a.checked_rescale::<0>(m));
        bb(a.saturating_rescale::<0>(m));
        bb(a.checked_rescale::<30>(m));
        bb(a.saturating_rescale::<30>(m));
        bb(a.saturating_to_dec::<0>(m));
        bb(a.checked_to_dec::<2>(m));
        bb(a.checked_to_dec::<9>(m));
        bb(a.display::<0>(m).scaled());
        bb(a.display::<9>(m).scaled());
        let _ = bb(T::parse(bb("1.5"), m));
        bb(a.to_fx64());

        // Debug, plain and pretty, into a sink that keeps nothing.
        let mut sink = Sink;
        let _ = write!(sink, "{a:?}{a:#?}{a:x?}");
        let shown = a.display::<9>(m);
        let _ = write!(sink, "{shown:?}{shown:#?}");
        if let Some(mut low_pass) = LowPass::<$f>::new(bb(3), a, m) {
            bb(low_pass.update(b));
            low_pass.reset(a);
            bb(low_pass.value());
            let _ = write!(sink, "{low_pass:?}{low_pass:#?}");
        }
        let mut average = MovingAverage::<$f, 4>::new();
        average.update(a);
        bb(average.value(m));
        bb(average.len());
        average.reset();
        let _ = write!(sink, "{average:?}{average:#?}");
        if let Some(mut integrator) = Integrator::<$f>::new(Fx32::<10>::from_raw(bb(1)), a, b) {
            integrator.saturating_update(a);
            bb(integrator.value(m));
            bb(integrator.is_saturated());
            integrator.reset();
            let _ = write!(sink, "{integrator:?}{integrator:#?}");
        }
    })*};
}

macro_rules! dec64 {
    ($($d:literal),*) => {$({
        type T = Dec64<$d>;
        let (a, b) = (T::from_raw(bb(1)), T::from_raw(bb(2)));
        let m = mode();
        bb(T::checked_from_int(bb(1)));
        bb(T::saturating_from_int(bb(1)));
        bb(a.checked_add(b));
        bb(a.checked_sub(b));
        bb(a.checked_neg());
        bb(a.checked_abs());
        bb(a.signum());
        bb(a.is_zero());
        bb(a.is_negative());
        bb(a.saturating_neg());
        bb(a.saturating_abs());
        bb(a.checked_abs_diff(b));
        bb(a.saturating_abs_diff(b));
        bb(a.midpoint(b, m));
        bb(a.saturating_add(b));
        bb(T::checked_sum(bb(&[a, b, a])));
        bb(T::saturating_sum(bb(&[a, b, a])));
        bb(T::checked_dot(bb(&[a, b]), bb(&[b, a]), m));
        bb(T::saturating_dot(bb(&[a, b]), bb(&[b, a]), m));
        bb(a.checked_mul_add(b, a, m));
        bb(a.saturating_mul_add(b, a, m));
        bb(a.saturating_sub(b));
        bb(a.checked_mul(b, m));
        bb(a.saturating_mul(b, m));
        bb(a.checked_div(b, m));
        bb(a.saturating_div(b, m));
        bb(a.checked_mul_int(bb(3)));
        bb(a.saturating_mul_int(bb(3)));
        bb(a.checked_div_int(bb(3), m));
        bb(a.saturating_div_int(bb(3), m));
        bb(a.round_to_int(m));
        bb(a.checked_div_euclid(b));
        bb(a.saturating_div_euclid(b));
        bb(a.checked_rem_euclid(b));
        bb(a.fract());
        bb(a.checked_rescale::<0>(m));
        bb(a.saturating_rescale::<0>(m));
        bb(a.checked_rescale::<18>(m));
        bb(a.saturating_rescale::<18>(m));
        bb(a.checked_to_fx::<0>(m));
        bb(a.saturating_to_fx::<62>(m));
        bb(a.sin(m));
        bb(a.cos(m));
        bb(a.sin_cos(m));
        bb(a.sin_turns(m));
        bb(a.cos_turns(m));
        bb(a.sin_cos_turns(m));
        bb(a.checked_atan2(b, m));
        bb(a.atan(m));
        bb(a.checked_atan2_turns(b, m));
        bb(a.atan_turns(m));
        bb(a.checked_to_degrees(m));
        bb(a.saturating_to_degrees(m));
        bb(a.to_radians(m));
        bb(a.checked_sqrt(m));
        bb(a.checked_recip(m));
        bb(a.saturating_recip(m));
        bb(a.checked_hypot(b, m));
        bb(a.saturating_hypot(b, m));
        bb(a.checked_mul_to::<$d, 0>(b, m));
        bb(a.checked_mul_to::<$d, 18>(b, m));
        bb(a.saturating_mul_to::<$d, 0>(b, m));
        bb(a.saturating_mul_to::<$d, 18>(b, m));
        bb(a.checked_div_to::<$d, 0>(b, m));
        bb(a.checked_div_to::<$d, 18>(b, m));
        bb(a.saturating_div_to::<$d, 0>(b, m));
        bb(a.saturating_div_to::<$d, 18>(b, m));
        let _ = bb(T::parse(bb("1.5")));
        bb(a.checked_exp(m));
        bb(a.saturating_exp(m));
        bb(a.saturating_exp2(m));
        bb(a.saturating_exp10(m));
        bb(a.checked_exp2(m));
        bb(a.checked_exp10(m));
        bb(a.checked_ln(m));
        bb(a.saturating_ln(m));
        bb(a.checked_log2(m));
        bb(a.saturating_log2(m));
        bb(a.checked_log10(m));
        bb(a.saturating_log10(m));
        bb(a.checked_powi(bb(3), m));
        bb(a.saturating_powi(bb(3), m));
        bb(a.checked_pow(b, m));
        bb(a.saturating_pow(b, m));
        bb(a.checked_lerp(b, T::from_raw(bb(1)), m));
        bb(a.checked_interp(bb(&[a, b]), bb(&[b, a]), m));
        bb(a.saturating_interp(bb(&[a, b]), bb(&[b, a]), m));
    })*};
}

macro_rules! fx64 {
    ($($f:literal),*) => {$({
        type T = Fx64<$f>;
        let (a, b) = (T::from_raw(bb(1)), T::from_raw(bb(2)));
        let m = mode();
        bb(T::checked_from_int(bb(1)));
        bb(T::saturating_from_int(bb(1)));
        let _ = bb(T::parse(bb("1.5"), m));
        bb(a.checked_add(b));
        bb(a.checked_sub(b));
        bb(a.checked_neg());
        bb(a.checked_abs());
        bb(a.signum());
        bb(a.is_zero());
        bb(a.is_negative());
        bb(a.saturating_neg());
        bb(a.saturating_abs());
        bb(a.checked_abs_diff(b));
        bb(a.saturating_abs_diff(b));
        bb(a.midpoint(b, m));
        bb(a.saturating_add(b));
        bb(T::checked_sum(bb(&[a, b, a])));
        bb(T::saturating_sum(bb(&[a, b, a])));
        bb(T::checked_dot(bb(&[a, b]), bb(&[b, a]), m));
        bb(T::saturating_dot(bb(&[a, b]), bb(&[b, a]), m));
        bb(a.checked_mul_add(b, a, m));
        bb(a.saturating_mul_add(b, a, m));
        bb(a.saturating_sub(b));
        bb(a.checked_mul(b, m));
        bb(a.saturating_mul(b, m));
        bb(a.checked_div(b, m));
        bb(a.saturating_div(b, m));
        bb(a.checked_mul_int(bb(3)));
        bb(a.saturating_mul_int(bb(3)));
        bb(a.checked_div_int(bb(3), m));
        bb(a.saturating_div_int(bb(3), m));
        bb(a.round_to_int(m));
        bb(a.checked_div_euclid(b));
        bb(a.saturating_div_euclid(b));
        bb(a.checked_rem_euclid(b));
        bb(a.fract());
        bb(a.checked_rescale::<0>(m));
        bb(a.saturating_rescale::<0>(m));
        bb(a.checked_rescale::<62>(m));
        bb(a.saturating_rescale::<62>(m));
        bb(a.checked_to_dec::<0>(m));
        bb(a.saturating_to_dec::<18>(m));
        bb(a.sin(m));
        bb(a.cos(m));
        bb(a.sin_cos(m));
        bb(a.sin_turns(m));
        bb(a.cos_turns(m));
        bb(a.sin_cos_turns(m));
        bb(a.checked_atan2(b, m));
        bb(a.saturating_atan2(b, m));
        bb(a.atan(m));
        bb(a.checked_atan2_turns(b, m));
        bb(a.atan_turns(m));
        bb(a.checked_to_degrees(m));
        bb(a.saturating_to_degrees(m));
        bb(a.to_radians(m));
        bb(a.checked_lerp(b, T::from_raw(bb(1)), m));
        bb(a.checked_interp(bb(&[a, b]), bb(&[b, a]), m));
        bb(a.saturating_interp(bb(&[a, b]), bb(&[b, a]), m));
        bb(a.display::<0>(m).scaled());
        bb(a.display::<18>(m).scaled());
        // Debug, plain and pretty, into a sink that keeps nothing.
        let mut sink = Sink;
        let _ = write!(sink, "{a:?}{a:#?}{a:x?}");
        let shown = a.display::<18>(m);
        let _ = write!(sink, "{shown:?}{shown:#?}");
        bb(a.checked_exp(m));
        bb(a.saturating_exp(m));
        bb(a.saturating_exp2(m));
        bb(a.saturating_exp10(m));
        bb(a.checked_exp2(m));
        bb(a.checked_exp10(m));
        bb(a.checked_ln(m));
        bb(a.saturating_ln(m));
        bb(a.checked_log2(m));
        bb(a.saturating_log2(m));
        bb(a.checked_log10(m));
        bb(a.saturating_log10(m));
        bb(a.checked_sqrt(m));
        bb(a.checked_recip(m));
        bb(a.saturating_recip(m));
        bb(a.checked_hypot(b, m));
        bb(a.saturating_hypot(b, m));
        bb(a.checked_mul_to::<$f, 0>(b, m));
        bb(a.checked_mul_to::<$f, 62>(b, m));
        bb(a.saturating_mul_to::<$f, 0>(b, m));
        bb(a.saturating_mul_to::<$f, 62>(b, m));
        bb(a.checked_div_to::<$f, 0>(b, m));
        bb(a.checked_div_to::<$f, 62>(b, m));
        bb(a.saturating_div_to::<$f, 0>(b, m));
        bb(a.saturating_div_to::<$f, 62>(b, m));
        bb(a.checked_powi(bb(3), m));
        bb(a.saturating_powi(bb(3), m));
        bb(a.checked_pow(b, m));
        bb(a.saturating_pow(b, m));
    })*};
}

/// The entry point: one call of every public operation, for the working
/// formats and for the two ends of each parameter range.
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    bb(div_round(bb(1), bb(2), mode()));

    dec32!(0, 2, 9);
    fx32!(0, 24, 30);
    dec64!(0, 4, 18);
    fx64!(0, 32, 62);
    // The ends of the three formats of a product and of a quotient: the
    // widest scaling down (a product in two divisions for the decimal, a
    // quotient by a divisor beyond 64 bits) and the widest scaling up.
    {
        let m = mode();
        let (a, b) = (Dec64::<18>::from_raw(bb(1)), Dec64::<18>::from_raw(bb(2)));
        let int = Dec64::<0>::from_raw(bb(3));
        bb(a.checked_mul_to::<18, 17>(b, m));
        bb(a.saturating_mul_to::<18, 0>(b, m));
        bb(a.checked_div_to::<0, 0>(int, m));
        bb(a.saturating_div_to::<0, 0>(int, m));
        bb(int.checked_div_to::<18, 18>(a, m));
        bb(int.saturating_div_to::<18, 18>(a, m));
        let (a, b) = (Fx64::<62>::from_raw(bb(1)), Fx64::<62>::from_raw(bb(2)));
        let int = Fx64::<0>::from_raw(bb(3));
        bb(a.checked_mul_to::<62, 0>(b, m));
        bb(a.saturating_mul_to::<62, 0>(b, m));
        bb(a.checked_div_to::<0, 0>(int, m));
        bb(a.saturating_div_to::<0, 0>(int, m));
        bb(int.checked_div_to::<62, 62>(a, m));
        bb(int.saturating_div_to::<62, 62>(a, m));
    }
    // Narrowing keeps the format, so it exists only where the 32-bit type does.
    bb(Dec64::<0>::from_raw(bb(1)).checked_to_dec32());
    bb(Dec64::<0>::from_raw(bb(1)).saturating_to_dec32());
    bb(Dec64::<9>::from_raw(bb(1)).checked_to_dec32());
    bb(Dec64::<9>::from_raw(bb(1)).saturating_to_dec32());
    bb(Fx64::<0>::from_raw(bb(1)).checked_to_fx32());
    bb(Fx64::<0>::from_raw(bb(1)).saturating_to_fx32());
    bb(Fx64::<30>::from_raw(bb(1)).checked_to_fx32());
    bb(Fx64::<30>::from_raw(bb(1)).saturating_to_fx32());

    if let Some(coding) = Linear::<2>::new(Dec32::from_raw(bb(1)), Dec32::from_raw(bb(2))) {
        bb(coding.factor());
        bb(coding.offset());
        bb(coding.checked_decode(bb(3)));
        bb(coding.encode(Dec32::from_raw(bb(4)), mode()));
        let def = bb(SignalDef {
            coding,
            raw_min: 0,
            raw_max: 250,
            not_available: Some(255),
            error: Some(254),
        });
        let signal = def.decode(bb(5));
        bb(signal.is_valid());
        bb(signal.valid());
        bb(def.checked_encode(Dec32::from_raw(bb(6)), mode()));
    }

    if let Some(coding) =
        safenum::Linear64::<4>::new(Dec64::from_raw(bb(1)), Dec64::from_raw(bb(2)))
    {
        bb(coding.factor());
        bb(coding.offset());
        bb(coding.checked_decode(bb(3)));
        bb(coding.checked_encode(Dec64::from_raw(bb(4)), mode()));
        let def = bb(safenum::SignalDef64 {
            coding,
            raw_min: 0,
            raw_max: 250,
            not_available: Some(255),
            error: Some(254),
        });
        let signal = def.decode(bb(5));
        bb(signal.is_valid());
        bb(signal.valid());
        bb(def.checked_encode(Dec64::from_raw(bb(6)), mode()));
    }
    {
        type T = Fx64<32>;
        let (a, b) = (T::from_raw(bb(1)), T::from_raw(bb(2)));
        let m = mode();
        if let Some(mut low_pass) = safenum::LowPass64::<32>::new(bb(3), a, m) {
            bb(low_pass.update(b));
            low_pass.reset(a);
            bb(low_pass.value());
            let _ = write!(Sink, "{low_pass:?}{low_pass:#?}");
        }
        let mut average = safenum::MovingAverage64::<32, 4>::new();
        let _ = write!(Sink, "{average:?}{average:#?}");
        average.update(a);
        bb(average.value(m));
        bb(average.len());
        bb(average.is_empty());
        average.reset();
        if let Some(mut integrator) =
            safenum::Integrator64::<32>::new(Fx64::<10>::from_raw(bb(1)), a, b)
        {
            integrator.saturating_update(a);
            bb(integrator.value(m));
            bb(integrator.is_saturated());
            let _ = write!(Sink, "{integrator:?}{integrator:#?}");
            integrator.reset();
        }
    }

    #[cfg(feature = "canary")]
    {
        // An index the compiler cannot bound: a panic path on purpose.
        let table = [1u8, 2];
        bb(table[bb(5usize)]);
    }

    // Text: the exact decimal form and the rounded decimal form of a binary
    // value, into a sink that keeps nothing.
    let mut sink = Sink;
    let _ = write!(sink, "{}", Dec32::<2>::from_raw(bb(1)));
    let _ = write!(sink, "{}", Dec64::<4>::from_raw(bb(1)));
    let _ = write!(sink, "{}", Fx32::<24>::from_raw(bb(1)).display::<3>(mode()));
    // The flags. The width and the precision are written in the format
    // string: one passed as an argument (`w$`) is converted by `core::fmt`
    // with a panic above `u16::MAX`, in the caller's code and not in this
    // library.
    let d32 = Dec32::<2>::from_raw(bb(-1));
    let _ = write!(
        sink,
        "{d32:>9}|{d32:<9}|{d32:*^9}|{d32:+09}|{d32:.4}|{d32:^+12.1}"
    );
    let d0 = Dec32::<0>::from_raw(bb(-1));
    let _ = write!(
        sink,
        "{d0:>9}|{d0:<9}|{d0:*^9}|{d0:+09}|{d0:.4}|{d0:^+12.1}"
    );
    let d64 = Dec64::<18>::from_raw(bb(-1));
    let _ = write!(
        sink,
        "{d64:>29}|{d64:<29}|{d64:*^29}|{d64:+029}|{d64:.24}|{d64:^+32.1}"
    );
    let fx = Fx32::<24>::from_raw(bb(1)).display::<9>(mode());
    let _ = write!(
        sink,
        "{fx:>19}|{fx:<19}|{fx:*^19}|{fx:+019}|{fx:.14}|{fx:^+22.1}"
    );

    // Debug of the decimal types and of what is built on them.
    let d = Dec32::<2>::from_raw(bb(1));
    let _ = write!(sink, "{d:?}{d:#?}");
    let d0 = Dec32::<0>::from_raw(bb(1));
    let _ = write!(sink, "{d0:?}{d0:#?}");
    if let Some(coding) = Linear::<2>::new(d, d) {
        let _ = write!(sink, "{coding:?}{coding:#?}");
        let def = SignalDef {
            coding,
            raw_min: bb(0),
            raw_max: bb(250),
            not_available: bb(Some(255)),
            error: bb(None),
        };
        let signal = def.decode(bb(5));
        let _ = write!(sink, "{def:?}{def:#?}{signal:?}{signal:#?}");
    }
    let d = Dec64::<4>::from_raw(bb(1));
    let _ = write!(sink, "{d:?}{d:#?}");
    let d0 = Dec64::<0>::from_raw(bb(1));
    let _ = write!(sink, "{d0:?}{d0:#?}");
    if let Some(coding) = safenum::Linear64::<4>::new(d, d) {
        let _ = write!(sink, "{coding:?}{coding:#?}");
        let def = safenum::SignalDef64 {
            coding,
            raw_min: bb(0),
            raw_max: bb(250),
            not_available: bb(Some(255)),
            error: bb(None),
        };
        let signal = def.decode(bb(5));
        let _ = write!(sink, "{def:?}{def:#?}{signal:?}{signal:#?}");
    }

    serde_entries();
    // Text into a byte buffer, of a length the compiler cannot know.
    let mut text = [0u8; 24];
    if let Some(buf) = text.get_mut(..bb(8usize)) {
        bb(Dec32::<0>::from_raw(bb(1))
            .checked_text(buf)
            .map(<[u8]>::len));
        bb(Dec32::<9>::from_raw(bb(1))
            .checked_text(buf)
            .map(<[u8]>::len));
        bb(Dec64::<0>::from_raw(bb(1))
            .checked_text(buf)
            .map(<[u8]>::len));
        bb(Dec64::<18>::from_raw(bb(1))
            .checked_text(buf)
            .map(<[u8]>::len));
        let shown = Fx32::<24>::from_raw(bb(1));
        bb(shown
            .display::<0>(mode())
            .checked_text(buf)
            .map(<[u8]>::len));
        bb(shown
            .display::<9>(mode())
            .checked_text(buf)
            .map(<[u8]>::len));
    }
    // The `defmt` feature: every type that logs, into a logger that keeps
    // nothing.
    log(&Dec32::<0>::from_raw(bb(1)));
    log(&Dec32::<9>::from_raw(bb(1)));
    log(&Dec64::<0>::from_raw(bb(1)));
    log(&Dec64::<18>::from_raw(bb(1)));
    log(&Fx32::<24>::from_raw(bb(1)));
    log(&Fx64::<40>::from_raw(bb(1)));
    log(&Fx32::<24>::from_raw(bb(1)).display::<0>(mode()));
    log(&Fx32::<24>::from_raw(bb(1)).display::<9>(mode()));
    log(&mode());
    log(&bb(ParseDecError::Invalid));
    log(&bb(Signal::Valid(Dec32::<2>::from_raw(bb(1)))));
    log(&bb(Signal::<Fx32<16>>::NotAvailable));

    // A signal in a field: its value, or the word of its state. The width
    // is written in the format string: one passed as an argument (`w$`) is
    // converted by `core::fmt` with a panic above `u16::MAX`, in the
    // caller's code and not in this library.
    let signal: Signal<Dec32<2>> = match bb(0u8) {
        0 => Signal::Valid(Dec32::from_raw(bb(1))),
        1 => Signal::NotAvailable,
        2 => Signal::Error,
        _ => Signal::OutOfRange,
    };
    let _ = write!(sink, "{:*^9}", signal);
    let _ = write!(sink, "{signal}");
    let _ = bb(bb("1.5").parse::<Dec32<2>>());
    let _ = bb(bb("1.5").parse::<Dec64<4>>());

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

/// The `serde` feature: each type into the minimal format of
/// `tests/common/wire.rs` and back, in its human-readable form and in the
/// other, and from a form that it refuses.
fn serde_entries() {
    use wire::{Wire, from_wire_quiet, to_wire_quiet};
    for human in [bb(true), bb(false)] {
        let text = Wire::text(bb("1.5"));
        let wires = [Some(Wire::I32(bb(1))), Some(Wire::I64(bb(1))), text];
        for wire in wires.iter().flatten() {
            bb(from_wire_quiet::<Dec32<2>>(wire, human).is_ok());
            bb(from_wire_quiet::<Dec64<4>>(wire, human).is_ok());
            bb(from_wire_quiet::<Fx32<24>>(wire, human).is_ok());
            bb(from_wire_quiet::<Fx64<32>>(wire, human).is_ok());
        }
        bb(to_wire_quiet(&Dec32::<2>::from_raw(bb(1)), human).is_ok());
        bb(to_wire_quiet(&Dec64::<4>::from_raw(bb(1)), human).is_ok());
        bb(to_wire_quiet(&Fx32::<24>::from_raw(bb(1)), human).is_ok());
        bb(to_wire_quiet(&Fx64::<32>::from_raw(bb(1)), human).is_ok());
    }
}

/// A writer that discards its input.
struct Sink;

impl Write for Sink {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        bb(text);
        Ok(())
    }
}
