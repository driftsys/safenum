//! Filters on a sampled signal: a first-order low-pass, a moving average
//! and a saturating integrator. Each keeps its state exactly, so no error
//! accumulates from one sample to the next; the only rounding is the one
//! that produces an output, and it takes a [`Rounding`] mode.

use core::fmt;

use crate::{
    Fx32, Rounding,
    convert::{div_round_pos, sat_i32, shr_round},
    debug::TypeName,
};

/// A first-order low-pass filter with the coefficient `2^-shift`:
/// `y <- y + (x - y) / 2^shift`.
///
/// The state carries the fraction that a plain integer implementation
/// drops, so the output reaches a constant input exactly instead of
/// stopping short of it. The output never leaves the interval spanned by
/// the initial value and the inputs received.
///
/// ```
/// use safenum::{Fx32, LowPass, Rounding};
/// type Q16 = Fx32<16>;
/// let mut filter = LowPass::new(3, Q16::ZERO, Rounding::NearestTiesEven).unwrap();
/// let step = Q16::from_raw(100);
/// assert_eq!(filter.update(step).raw(), 12); // 100 / 8, rounded
/// assert_eq!(filter.update(step).raw(), 24); // 188 / 8 = 23.5, to even
/// for _ in 0..60 {
///     filter.update(step);
/// }
/// assert_eq!(filter.value(), step); // reached exactly
/// ```
///
/// Two filters are equal when their internal states are, which is more
/// than showing the same output.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct LowPass<const F: u32> {
    /// The output times `2^shift`, with its remainder.
    state: i64,
    shift: u32,
    mode: Rounding,
}

impl<const F: u32> LowPass<F> {
    /// A filter with the coefficient `2^-shift` that starts at `initial`
    /// and rounds its output per `mode`. `None` if `shift` is above 30.
    /// A shift of zero is no filter: the output is the input.
    ///
    /// (A constructor that can refuse is named `new`, as in the standard
    /// library: `checked_` is for arithmetic that can overflow.)
    ///
    /// The mode belongs to the filter, not to each reading, because the
    /// rounded output is fed back into the state.
    pub const fn new(shift: u32, initial: Fx32<F>, mode: Rounding) -> Option<Self> {
        if shift > 30 {
            return None;
        }
        // |initial * 2^shift| <= 2^61.
        Some(Self {
            state: (initial.raw() as i64) << shift,
            shift,
            mode,
        })
    }

    /// The current output: the state rounded per the mode of the filter.
    pub const fn value(&self) -> Fx32<F> {
        // The state stays within the inputs times 2^shift, so this fits.
        Fx32::from_raw(sat_i32(shr_round(self.state, self.shift, self.mode)))
    }

    /// Take one sample and return the new output.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "|state| <= 2^31 * 2^shift <= 2^61, shift being at most 30, and the two other terms are i32 values"
    )]
    pub const fn update(&mut self, x: Fx32<F>) -> Fx32<F> {
        // state <- state - y + x, with y the rounded output: exactly
        // state * (1 - 2^-shift) + x, up to the rounding of y, which is
        // kept in the state instead of being lost.
        self.state = self.state - self.value().raw() as i64 + x.raw() as i64;
        self.value()
    }

    /// Restart from `value`, as after [`Self::new`].
    pub const fn reset(&mut self, value: Fx32<F>) {
        self.state = (value.raw() as i64) << self.shift;
    }

    /// A filter in an arbitrary internal state, for the proofs.
    #[cfg(kani)]
    pub(crate) const fn with_state(state: i64, shift: u32, mode: Rounding) -> Self {
        Self { state, shift, mode }
    }

    /// The internal state, for the proofs.
    #[cfg(kani)]
    pub(crate) const fn state(&self) -> i64 {
        self.state
    }
}

/// The mean of the last `N` samples.
///
/// The sum of the window is an exact integer, so the mean is the exact
/// mean rounded once; nothing drifts however long the filter runs. Until
/// `N` samples have been received the mean is over those received.
///
/// ```
/// use safenum::{Fx32, MovingAverage, Rounding};
/// type Q8 = Fx32<8>;
/// let mut mean = MovingAverage::<8, 4>::new();
/// assert_eq!(mean.value(Rounding::Floor), None);
/// for raw in [10, 20, 40] {
///     mean.update(Q8::from_raw(raw));
/// }
/// assert_eq!(mean.value(Rounding::Floor), Some(Q8::from_raw(23))); // 70 / 3
/// mean.update(Q8::from_raw(50));
/// mean.update(Q8::from_raw(90)); // the first sample leaves the window
/// assert_eq!(mean.value(Rounding::Floor), Some(Q8::from_raw(50))); // 200 / 4
/// ```
///
/// The window is stored in the value itself, `4 * N` bytes: the type is
/// not `Copy`, and a large window belongs in a `static` or behind a
/// reference.
#[derive(Clone)]
pub struct MovingAverage<const F: u32, const N: usize> {
    window: [i32; N],
    /// The exact sum of the samples in the window: below `N * 2^31`.
    sum: i64,
    /// How many samples the window holds, at most `N`.
    len: usize,
    /// Where the next sample goes.
    next: usize,
}

impl<const F: u32, const N: usize> MovingAverage<F, N> {
    const WINDOW_OK: () = assert!(
        N >= 1 && (N as u64) <= 1 << 30,
        "MovingAverage<F, N>: N must be between 1 and 2^30"
    );

    /// An empty window.
    ///
    /// ```compile_fail
    /// // A window of no sample has no mean.
    /// let _ = safenum::MovingAverage::<8, 0>::new();
    /// ```
    ///
    /// ```compile_fail
    /// // Beyond 2^30 samples the sum could leave 62 bits.
    /// let _ = safenum::MovingAverage::<8, { (1 << 30) + 1 }>::new();
    /// ```
    pub const fn new() -> Self {
        let () = Self::WINDOW_OK;
        Self {
            window: [0; N],
            sum: 0,
            len: 0,
            next: 0,
        }
    }

    /// How many samples the window holds: from 0 to `N`.
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Whether no sample was received since the start or the last reset.
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Take one sample; the oldest leaves the window once it is full.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "N is in 1..=2^30, checked when the window is built: |sum| <= N * 2^31 <= 2^61 with two i32 terms; len <= N and next < N; N is not zero"
    )]
    pub fn update(&mut self, x: Fx32<F>) {
        if let Some(slot) = self.window.get_mut(self.next) {
            // Until the window is full no sample leaves it: what the slot
            // holds then is left over from before a reset.
            let leaving = if self.len < N { 0 } else { *slot };
            self.sum = self.sum - leaving as i64 + x.raw() as i64;
            *slot = x.raw();
        }
        self.len = (self.len + 1).min(N);
        self.next = (self.next + 1) % N;
    }

    /// The mean of the window rounded per `mode`. `None` while it is
    /// empty.
    pub const fn value(&self, mode: Rounding) -> Option<Fx32<F>> {
        if self.len == 0 {
            return None;
        }
        // A mean lies between the smallest and the largest sample. The
        // length is at most N, a count of samples held in memory: far
        // below 2^63.
        let mean = div_round_pos(self.sum, self.len.cast_signed() as i64, mode);
        Some(Fx32::from_raw(sat_i32(mean)))
    }

    /// Empty the window, in constant time.
    pub const fn reset(&mut self) {
        self.sum = 0;
        self.len = 0;
        self.next = 0;
    }
}

impl<const F: u32, const N: usize> Default for MovingAverage<F, N> {
    fn default() -> Self {
        Self::new()
    }
}

/// An integrator with limits: the sum of `x * dt` over the samples,
/// clamped to `[min, max]`.
///
/// The samples are summed as exact integers and multiplied by the step
/// only when the value is read, so the integral is exact up to that one
/// rounding. The sum stops at the limits (it does not wind up beyond
/// them) and leaves a limit as soon as the input changes sign.
///
/// ```
/// use safenum::{Fx32, Integrator, Rounding};
/// type Q16 = Fx32<16>;
/// // A step of 0.01 s in Q2.30, limits of -1 and 2.
/// let dt = Fx32::<30>::from_raw(10_737_418); // 0.0099999998
/// let (min, max) = (Q16::from_raw(-1 << 16), Q16::from_raw(2 << 16));
/// let mut integral = Integrator::new(dt, min, max).unwrap();
/// for _ in 0..100 {
///     integral.saturating_update(Q16::from_raw(3 << 15)); // 1.5 per second
/// }
/// // 1.5 after one second, less the error of the step itself.
/// assert_eq!(integral.value(Rounding::NearestTiesEven).raw(), 98_304);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Integrator<const F: u32> {
    /// The exact sum of the raw samples, kept within `lo..=hi`.
    sum: i64,
    lo: i64,
    hi: i64,
    /// The raw step and its number of fractional bits.
    step: i64,
    step_bits: u32,
}

impl<const F: u32> Integrator<F> {
    /// An integrator at zero with the step `dt` and the limits `min` and
    /// `max`. `None` unless `dt > 0`, `min <= 0 <= max`, and the limits
    /// leave room for at least one sample of one step on one side
    /// (`max >= dt` or `min <= -dt` in raw terms): an integrator that could
    /// never leave zero is a mistake in the limits.
    pub const fn new<const G: u32>(dt: Fx32<G>, min: Fx32<F>, max: Fx32<F>) -> Option<Self> {
        if dt.raw() <= 0 || min.raw() > 0 || max.raw() < 0 {
            return None;
        }
        let step = dt.raw() as i64;
        // The sums whose integral stays within the limits. |limit << G| is
        // at most 2^61, and lo <= 0 <= hi.
        let lo = div_round_pos((min.raw() as i64) << G, step, Rounding::Ceil);
        let hi = div_round_pos((max.raw() as i64) << G, step, Rounding::Floor);
        if lo == hi {
            return None;
        }
        Some(Self {
            sum: 0,
            lo,
            hi,
            step,
            step_bits: G,
        })
    }

    /// Take one sample: add it to the sum, which stops at the limits.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "|sum| <= 2^61, since it stays within the limits, and |x| <= 2^31"
    )]
    pub fn saturating_update(&mut self, x: Fx32<F>) {
        // |sum| <= 2^61 and |x| <= 2^31: no overflow.
        self.sum = (self.sum + x.raw() as i64).min(self.hi).max(self.lo);
    }

    /// The integral, `sum * dt`, rounded per `mode`. Always within the
    /// limits.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "sum is within lo..=hi, so |sum * step| <= |limit << G| <= 2^61"
    )]
    pub const fn value(&self, mode: Rounding) -> Fx32<F> {
        // |sum * step| <= |limit << G| <= 2^61, and the quotient is
        // between the limits.
        Fx32::from_raw(sat_i32(shr_round(
            self.sum * self.step,
            self.step_bits,
            mode,
        )))
    }

    /// Whether the sum is held at a limit.
    pub const fn is_saturated(&self) -> bool {
        self.sum == self.lo || self.sum == self.hi
    }

    /// Back to zero.
    pub const fn reset(&mut self) {
        self.sum = 0;
    }

    /// The sum and its two limits, for the proofs.
    #[cfg(kani)]
    pub(crate) const fn sums(&self) -> (i64, i64, i64) {
        (self.sum, self.lo, self.hi)
    }

    /// Replaces the sum, for the proofs.
    #[cfg(kani)]
    pub(crate) const fn with_sum(mut self, sum: i64) -> Self {
        self.sum = sum;
        self
    }
}

/// The type with its number of fractional bits, then the fields of the
/// state as raw integers: `LowPass<24> { state: 0, shift: 3, mode: Floor }`.
/// The form is that of a struct, so `{:#?}` writes one field per line.
impl<const F: u32> fmt::Debug for LowPass<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(const { TypeName::new("LowPass", &[F as u64]) }.as_str())
            .field("state", &self.state)
            .field("shift", &self.shift)
            .field("mode", &self.mode)
            .finish()
    }
}

/// The type with its number of fractional bits and the length of its
/// window, then the fields of the state as raw integers:
/// `MovingAverage<24, 4> { window: [0, 0, 0, 0], sum: 0, len: 0, next: 0 }`.
impl<const F: u32, const N: usize> fmt::Debug for MovingAverage<F, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(const { TypeName::new("MovingAverage", &[F as u64, N as u64]) }.as_str())
            .field("window", &self.window)
            .field("sum", &self.sum)
            .field("len", &self.len)
            .field("next", &self.next)
            .finish()
    }
}

/// The type with its number of fractional bits, then the fields of the
/// state as raw integers:
/// `Integrator<16> { sum: 0, lo: .., hi: .., step: .., step_bits: 30 }`.
impl<const F: u32> fmt::Debug for Integrator<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(const { TypeName::new("Integrator", &[F as u64]) }.as_str())
            .field("sum", &self.sum)
            .field("lo", &self.lo)
            .field("hi", &self.hi)
            .field("step", &self.step)
            .field("step_bits", &self.step_bits)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rounding::{Ceil, Floor, NearestTiesAway, NearestTiesEven, NearestTiesUp, Trunc};

    const MODES: [Rounding; 6] = [
        Floor,
        Ceil,
        Trunc,
        NearestTiesAway,
        NearestTiesEven,
        NearestTiesUp,
    ];

    type Q16 = Fx32<16>;

    fn low_pass(shift: u32, initial: i32, mode: Rounding) -> LowPass<16> {
        match LowPass::new(shift, Q16::from_raw(initial), mode) {
            Some(filter) => filter,
            None => unreachable!("shift {shift}"),
        }
    }

    #[test]
    fn low_pass_shift_range() {
        for mode in MODES {
            assert!(LowPass::new(30, Q16::MAX, mode).is_some());
            assert_eq!(LowPass::new(31, Q16::ZERO, mode), None);
            assert_eq!(LowPass::new(u32::MAX, Q16::ZERO, mode), None);
            // A shift of zero is no filter.
            let mut plain = low_pass(0, 7, mode);
            assert_eq!(plain.value().raw(), 7);
            assert_eq!(plain.update(Q16::from_raw(-3)).raw(), -3);
            assert_eq!(plain.update(Q16::MIN), Q16::MIN);
            assert_eq!(plain.update(Q16::MAX), Q16::MAX);
        }
    }

    #[test]
    fn low_pass_step_response() {
        // Half of the difference at each sample, from 0 towards 5 and -5.
        // Rows as MODES.
        let up = [
            [2, 4, 4, 5, 5],
            [3, 4, 4, 5, 5],
            [2, 4, 4, 5, 5],
            [3, 4, 4, 5, 5],
            [2, 4, 4, 5, 5],
            [3, 4, 4, 5, 5],
        ];
        let down = [
            [-3, -4, -4, -5, -5],
            [-2, -4, -4, -5, -5],
            [-2, -4, -4, -5, -5],
            [-3, -4, -4, -5, -5],
            [-2, -4, -4, -5, -5],
            [-2, -4, -4, -5, -5],
        ];
        for ((mode, up), down) in MODES.into_iter().zip(up).zip(down) {
            for (x, want) in [(5, up), (-5, down)] {
                let mut filter = low_pass(1, 0, mode);
                assert_eq!(filter.value().raw(), 0);
                for w in want {
                    assert_eq!(filter.update(Q16::from_raw(x)).raw(), w, "{x} {mode:?}");
                    assert_eq!(filter.value().raw(), w);
                }
            }
        }
        // The first output alone, where the modes differ most: 3.5, -3.5
        // and 0.25. Columns as MODES.
        for (shift, x, want) in [
            (1, 7, [3, 4, 3, 4, 4, 4]),
            (1, -7, [-4, -3, -3, -4, -4, -3]),
            (2, 1, [0, 1, 0, 0, 0, 0]),
            (2, -1, [-1, 0, 0, 0, 0, 0]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                let mut filter = low_pass(shift, 0, mode);
                assert_eq!(filter.update(Q16::from_raw(x)).raw(), want, "{x} {mode:?}");
            }
        }
        // An eighth, rounded down: the states are 100, 188, 265 and 332.
        let mut filter = low_pass(3, 0, Floor);
        let got = [100; 4].map(|x| filter.update(Q16::from_raw(x)).raw());
        assert_eq!(got, [12, 23, 33, 41]);
    }

    #[test]
    fn low_pass_reaches_a_constant_input_and_stays() {
        for mode in MODES {
            for (initial, x, shift) in [
                (0, 1000, 4),
                // A long last step: about 2^shift samples.
                (0, 1, 16),
                (1, 0, 16),
                (-3, 3, 12),
                (1000, 0, 4),
                (-1000, 1000, 6),
                (5, 6, 10),
                (6, 5, 10),
                (i32::MIN, i32::MAX, 2),
                (i32::MAX, i32::MIN, 2),
                (i32::MAX, i32::MAX, 30),
                (i32::MIN, i32::MIN, 30),
            ] {
                let (lo, hi) = (initial.min(x), initial.max(x));
                let mut filter = low_pass(shift, initial, mode);
                let (mut last, mut steps) = (initial, 0);
                while filter.value().raw() != x {
                    let y = filter.update(Q16::from_raw(x)).raw();
                    // Between the start and the input, and never back.
                    assert!(lo <= y && y <= hi, "{initial} {x} {mode:?}");
                    assert!(
                        (i64::from(y) - i64::from(last)).signum()
                            * (i64::from(x) - i64::from(initial)).signum()
                            >= 0
                    );
                    last = y;
                    steps += 1;
                    // The bound of the book.
                    assert!(steps <= 45 << shift, "{initial} {x} {shift} {mode:?}");
                }
                for _ in 0..100 {
                    assert_eq!(filter.update(Q16::from_raw(x)).raw(), x);
                }
            }
        }
    }

    #[test]
    fn low_pass_stays_between_its_inputs() {
        for mode in MODES {
            for shift in [1, 7, 30] {
                // The widest swings there are: no overflow (the build of the
                // tests checks the arithmetic).
                let mut filter = low_pass(shift, i32::MAX, mode);
                let swings = [i32::MIN, i32::MAX, i32::MAX, i32::MIN, -1, 0, 1];
                for x in swings.into_iter().cycle().take(400) {
                    let _ = filter.update(Q16::from_raw(x));
                }
                // A narrow band: the output cannot leave it.
                let mut filter = low_pass(shift, 100, mode);
                for x in [100, 103, 101, 103, 100, 102].into_iter().cycle().take(400) {
                    let y = filter.update(Q16::from_raw(x)).raw();
                    assert!((100..=103).contains(&y), "{shift} {mode:?} {y}");
                }
            }
        }
    }

    #[test]
    fn low_pass_reset() {
        let mut filter = low_pass(4, 0, Floor);
        let _ = filter.update(Q16::from_raw(999));
        filter.reset(Q16::from_raw(-40));
        assert_eq!(filter, low_pass(4, -40, Floor));
        assert_eq!(filter.value().raw(), -40);
        // The shift and the mode are kept: 10 + 1/4 rounds up to 11 only
        // with a shift of two and `Ceil`.
        let mut filter = low_pass(2, 0, Ceil);
        let _ = filter.update(Q16::from_raw(999));
        filter.reset(Q16::from_raw(10));
        assert_eq!(filter.value().raw(), 10);
        assert_eq!(filter.update(Q16::from_raw(11)).raw(), 11);
        assert_ne!(filter, low_pass(2, 10, Ceil));
    }

    fn mean_of<const N: usize>(samples: &[i32], mode: Rounding) -> Option<i32> {
        let mut mean = MovingAverage::<16, N>::new();
        for &x in samples {
            mean.update(Q16::from_raw(x));
        }
        mean.value(mode).map(Fx32::raw)
    }

    #[test]
    fn moving_average_rounds_the_exact_mean() {
        // Halves are ties; thirds are not. Columns as MODES.
        for (samples, want) in [
            (&[1, 2][..], [1, 2, 1, 2, 2, 2]),
            (&[-1, -2], [-2, -1, -1, -2, -2, -1]),
            (&[0, 1], [0, 1, 0, 1, 0, 1]),
            (&[0, -1], [-1, 0, 0, -1, 0, 0]),
            (&[1, 1, 2], [1, 2, 1, 1, 1, 1]),
            (&[-1, -1, -2], [-2, -1, -1, -1, -1, -1]),
            (&[7, 7, 7, 7], [7; 6]),
            (&[5], [5; 6]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    mean_of::<4>(samples, mode),
                    Some(want),
                    "{samples:?} {mode:?}"
                );
            }
        }
    }

    #[test]
    fn moving_average_window() {
        let mut mean = MovingAverage::<16, 3>::new();
        assert!(mean.is_empty());
        assert_eq!(mean.len(), 0);
        assert!(MovingAverage::<16, 3>::default().is_empty());
        for mode in MODES {
            assert_eq!(mean.value(mode), None);
        }
        // The mean of what was received, then of the last three.
        let means = [10, 15, 20, 40, 70, 100, 80];
        for (k, (x, want)) in [10, 20, 30, 70, 110, 120, 10]
            .into_iter()
            .zip(means)
            .enumerate()
        {
            mean.update(Q16::from_raw(x));
            assert_eq!(mean.len(), (k + 1).min(3));
            assert!(!mean.is_empty());
            assert_eq!(mean.value(Floor), Some(Q16::from_raw(want)), "sample {k}");
        }
        // A reset forgets the samples, wherever the window was.
        for used in 0..7 {
            let mut mean = MovingAverage::<16, 3>::new();
            for k in 0..used {
                mean.update(Q16::from_raw(1000 + k));
            }
            mean.reset();
            assert!(mean.is_empty());
            assert_eq!(mean.len(), 0);
            assert_eq!(mean.value(Floor), None);
            for (k, (x, want)) in [-9, 3, 30, 60].into_iter().zip([-9, -3, 8, 31]).enumerate() {
                mean.update(Q16::from_raw(x));
                assert_eq!(mean.len(), (k + 1).min(3));
                assert_eq!(mean.value(Floor), Some(Q16::from_raw(want)), "{used} {k}");
            }
        }
        // A window of one sample is the last sample.
        for mode in MODES {
            assert_eq!(mean_of::<1>(&[4, -8, 15], mode), Some(15));
        }
    }

    #[test]
    fn moving_average_extremes() {
        for mode in MODES {
            assert_eq!(mean_of::<4>(&[i32::MAX; 9], mode), Some(i32::MAX));
            assert_eq!(mean_of::<4>(&[i32::MIN; 9], mode), Some(i32::MIN));
            assert_eq!(
                mean_of::<2>(&[i32::MAX, i32::MIN, i32::MIN], mode),
                Some(i32::MIN)
            );
        }
        // (MAX + MIN) / 2 = -1/2. Columns as MODES.
        for (mode, want) in MODES.into_iter().zip([-1, 0, 0, -1, 0, 0]) {
            assert_eq!(mean_of::<2>(&[i32::MAX, i32::MIN], mode), Some(want));
            assert_eq!(mean_of::<2>(&[7, i32::MIN, i32::MAX], mode), Some(want));
        }
    }

    fn integrator<const G: u32>(dt: i32, min: i32, max: i32) -> Integrator<16> {
        match Integrator::new(
            Fx32::<G>::from_raw(dt),
            Q16::from_raw(min),
            Q16::from_raw(max),
        ) {
            Some(integral) => integral,
            None => unreachable!("{dt} {min} {max}"),
        }
    }

    #[test]
    fn integrator_needs_a_step_and_limits_around_zero() {
        let new = |dt: i32, min: i32, max: i32| {
            Integrator::new(
                Fx32::<8>::from_raw(dt),
                Q16::from_raw(min),
                Q16::from_raw(max),
            )
        };
        assert_eq!(new(0, -5, 5), None);
        assert_eq!(new(-1, -5, 5), None);
        assert_eq!(new(i32::MIN, -5, 5), None);
        assert_eq!(new(1, 1, 5), None);
        assert_eq!(new(1, -5, -1), None);
        assert_eq!(new(1, 5, -5), None);
        assert!(new(1, 0, 5).is_some());
        assert!(new(1, -5, 0).is_some());
        // No room for one step on either side: it could never leave zero.
        assert_eq!(new(1, 0, 0), None);
        // A step of 10 (2560 / 2^8) against limits of 5 and 9, then 10.
        assert_eq!(new(2560, -5, 5), None);
        assert_eq!(new(2560, -9, 9), None);
        assert!(new(2560, -9, 10).is_some());
        assert!(new(2560, -10, 9).is_some());
        assert!(new(2560, 0, 10).is_some());
        assert!(new(2560, -10, 0).is_some());
        assert!(new(i32::MAX, i32::MIN, i32::MAX).is_some());
    }

    #[test]
    fn integrator_rounds_once_when_read() {
        // A step of one half: an odd sum is a tie. Columns as MODES.
        for (x, want) in [
            (1, [0, 1, 0, 1, 0, 1]),
            (-1, [-1, 0, 0, -1, 0, 0]),
            (3, [1, 2, 1, 2, 2, 2]),
            (-3, [-2, -1, -1, -2, -2, -1]),
            (4, [2; 6]),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                let mut integral = integrator::<1>(1, -100, 100);
                integral.saturating_update(Q16::from_raw(x));
                assert_eq!(integral.value(mode).raw(), want, "{x} {mode:?}");
            }
        }
        // The sum is exact: a thousand samples of 1 with a step of 1/1024
        // give 1000/1024, not a thousand rounded steps.
        let mut integral = integrator::<10>(1, -100, 100);
        for _ in 0..1000 {
            integral.saturating_update(Q16::from_raw(1));
        }
        assert_eq!(integral.value(Floor).raw(), 0);
        assert_eq!(integral.value(Ceil).raw(), 1);
        for _ in 0..24 {
            integral.saturating_update(Q16::from_raw(1));
        }
        assert_eq!(integral.value(Floor).raw(), 1);
        assert_eq!(integral.value(Ceil).raw(), 1);
    }

    #[test]
    fn integrator_stops_at_its_limits() {
        // A step of one: the sum is the value.
        let mut integral = integrator::<0>(1, -10, 10);
        assert!(!integral.is_saturated());
        integral.saturating_update(Q16::from_raw(7));
        assert_eq!(integral.value(Floor).raw(), 7);
        assert!(!integral.is_saturated());
        integral.saturating_update(Q16::from_raw(7));
        assert_eq!(integral.value(Floor).raw(), 10);
        assert!(integral.is_saturated());
        integral.saturating_update(Q16::MAX);
        assert_eq!(integral.value(Floor).raw(), 10);
        // It leaves the limit at once: nothing was wound up beyond it.
        integral.saturating_update(Q16::from_raw(-1));
        assert_eq!(integral.value(Floor).raw(), 9);
        assert!(!integral.is_saturated());
        integral.saturating_update(Q16::MIN);
        assert_eq!(integral.value(Floor).raw(), -10);
        assert!(integral.is_saturated());
        integral.saturating_update(Q16::from_raw(3));
        assert_eq!(integral.value(Floor).raw(), -7);
        integral.reset();
        assert_eq!(integral, integrator::<0>(1, -10, 10));
        assert_eq!(integral.value(Floor).raw(), 0);
        // A step of three: the largest sums within the limits are 3 and -3.
        let mut integral = integrator::<0>(3, -10, 10);
        integral.saturating_update(Q16::from_raw(100));
        assert_eq!(integral.value(Floor).raw(), 9);
        integral.saturating_update(Q16::from_raw(-100));
        assert_eq!(integral.value(Floor).raw(), -9);
        // A step of 0.75: thirteen steps are 9.75, fourteen would be 10.5.
        let mut integral = integrator::<2>(3, -10, 10);
        integral.saturating_update(Q16::from_raw(50));
        assert_eq!(integral.value(Floor).raw(), 9);
        assert_eq!(integral.value(Ceil).raw(), 10);
        integral.saturating_update(Q16::from_raw(-50));
        assert_eq!(integral.value(Floor).raw(), -10);
        assert_eq!(integral.value(Ceil).raw(), -9);
        // Limits at zero: nothing accumulates on that side.
        let mut integral = integrator::<0>(1, 0, 10);
        assert!(integral.is_saturated());
        integral.saturating_update(Q16::from_raw(-5));
        assert_eq!(integral.value(Floor).raw(), 0);
        integral.saturating_update(Q16::from_raw(5));
        assert_eq!(integral.value(Floor).raw(), 5);
        assert!(!integral.is_saturated());
        let mut integral = integrator::<0>(1, -10, 0);
        assert!(integral.is_saturated());
        integral.saturating_update(Q16::from_raw(5));
        assert_eq!(integral.value(Floor).raw(), 0);
        integral.saturating_update(Q16::from_raw(-5));
        assert_eq!(integral.value(Floor).raw(), -5);
        // A limit smaller than one step is a limit at zero for the sum.
        let mut integral = integrator::<0>(3, -1, 10);
        assert!(integral.is_saturated());
        integral.saturating_update(Q16::from_raw(-5));
        assert_eq!(integral.value(Floor).raw(), 0);
        assert!(integral.is_saturated());
        integral.saturating_update(Q16::from_raw(1));
        assert_eq!(integral.value(Floor).raw(), 3);
        assert!(!integral.is_saturated());
    }

    #[test]
    fn integrator_extremes() {
        // 3 (2^31 - 1) / 2^30 = 5.999... Columns as MODES.
        for (mode, small) in MODES.into_iter().zip([5, 6, 5, 6, 6, 6]) {
            // The smallest step with the widest limits.
            let mut integral = integrator::<30>(1, i32::MIN, i32::MAX);
            for _ in 0..3 {
                integral.saturating_update(Q16::MAX);
            }
            assert_eq!(integral.value(mode).raw(), small);
            // The largest step: one sample of 1 is already the whole range.
            let mut integral = integrator::<0>(i32::MAX, i32::MIN, i32::MAX);
            integral.saturating_update(Q16::MAX);
            assert_eq!(integral.value(mode), Q16::MAX);
            assert!(integral.is_saturated());
            integral.saturating_update(Q16::MIN);
            assert_eq!(integral.value(mode).raw(), -i32::MAX);
            assert!(integral.is_saturated());
        }
    }

    /// `Debug` names the format and shows the state as raw integers.
    #[test]
    fn debug_names_the_format_and_shows_the_state() {
        extern crate std;
        use std::format;
        let mut low = match LowPass::<16>::new(3, Fx32::from_raw(8), Floor) {
            Some(filter) => filter,
            None => unreachable!("a shift of 3 is accepted"),
        };
        assert_eq!(
            format!("{low:?}"),
            "LowPass<16> { state: 64, shift: 3, mode: Floor }"
        );
        low.update(Fx32::from_raw(16));
        assert_eq!(
            format!("{low:?}"),
            "LowPass<16> { state: 72, shift: 3, mode: Floor }"
        );
        assert_eq!(
            format!("{low:#?}"),
            "LowPass<16> {\n    state: 72,\n    shift: 3,\n    mode: Floor,\n}"
        );
        let mut mean = MovingAverage::<24, 3>::new();
        assert_eq!(
            format!("{mean:?}"),
            "MovingAverage<24, 3> { window: [0, 0, 0], sum: 0, len: 0, next: 0 }"
        );
        mean.update(Fx32::from_raw(-7));
        assert_eq!(
            format!("{mean:?}"),
            "MovingAverage<24, 3> { window: [-7, 0, 0], sum: -7, len: 1, next: 1 }"
        );
        let step = Fx32::<30>::from_raw(1 << 20);
        let sum = match Integrator::<16>::new(step, Fx32::from_raw(-4), Fx32::from_raw(9)) {
            Some(sum) => sum,
            None => unreachable!("the limits are in order"),
        };
        assert_eq!(
            format!("{sum:?}"),
            format!(
                "Integrator<16> {{ sum: 0, lo: {}, hi: {}, step: 1048576, step_bits: 30 }}",
                sum.lo, sum.hi
            )
        );
    }
}
