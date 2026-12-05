/// Rounding mode, passed explicitly to every operation that can round.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rounding {
    /// Towards negative infinity (what an arithmetic right shift does).
    Floor,
    /// Towards zero (what signed integer division does).
    Trunc,
    /// To nearest; exact ties go away from zero.
    NearestTiesAway,
    /// To nearest; exact ties go to the even neighbour.
    NearestTiesEven,
}
