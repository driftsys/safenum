/// Rounding mode, passed explicitly to every operation that can round.
///
/// Each mode maps an exact rational `x` to an integer. The table shows the
/// result for five values.
///
/// | Mode              | -2.5 | -0.5 | 0.5 | 1.5 | 2.5 |
/// | ----------------- | ---- | ---- | --- | --- | --- |
/// | `Floor`           | -3   | -1   | 0   | 1   | 2   |
/// | `Ceil`            | -2   | 0    | 1   | 2   | 3   |
/// | `Trunc`           | -2   | 0    | 0   | 1   | 2   |
/// | `NearestTiesAway` | -3   | -1   | 1   | 2   | 3   |
/// | `NearestTiesEven` | -2   | 0    | 0   | 2   | 2   |
/// | `NearestTiesUp`   | -2   | 0    | 1   | 2   | 3   |
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rounding {
    /// Towards negative infinity: the largest integer `<= x` (what an
    /// arithmetic right shift does).
    Floor,
    /// Towards positive infinity: the smallest integer `>= x`.
    Ceil,
    /// Towards zero (what signed integer division does).
    Trunc,
    /// To nearest; an exact tie goes away from zero.
    NearestTiesAway,
    /// To nearest; an exact tie goes to the even neighbour.
    NearestTiesEven,
    /// To nearest; an exact tie goes towards positive infinity ("round half
    /// up", what `floor(x + 1/2)` does).
    NearestTiesUp,
}
