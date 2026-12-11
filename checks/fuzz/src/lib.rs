//! What the fuzz targets share: the reference model of the test suite, a
//! reader of the fuzzer's bytes, and the choice of a scale pair.

#[path = "../../../tests/common/mod.rs"]
pub mod common;

use safenum::Rounding;

/// Reads fixed-width values from the fuzzer's bytes; `None` when they run out.
pub struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self(data)
    }

    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }

    pub fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|b| b[0])
    }

    pub fn i32(&mut self) -> Option<i32> {
        self.take().map(i32::from_le_bytes)
    }

    pub fn i64(&mut self) -> Option<i64> {
        self.take().map(i64::from_le_bytes)
    }

    pub fn mode(&mut self) -> Option<Rounding> {
        let i = usize::from(self.u8()?) % common::MODES.len();
        Some(common::MODES[i])
    }

    /// The bytes not read yet.
    pub fn rest(&self) -> &'a [u8] {
        self.0
    }
}

/// Calls `$f::<D, F>($args)` for the pair of 32-bit scales that `$sel` picks:
/// the working pair, the extremes of both ranges, and pairs between them.
#[macro_export]
macro_rules! with_pair {
    ($sel:expr, $f:ident($($arg:expr),*)) => {
        match $sel % 10 {
            0 => $f::<2, 24>($($arg),*),
            1 => $f::<0, 0>($($arg),*),
            2 => $f::<9, 30>($($arg),*),
            3 => $f::<1, 1>($($arg),*),
            4 => $f::<4, 16>($($arg),*),
            5 => $f::<2, 16>($($arg),*),
            6 => $f::<3, 8>($($arg),*),
            7 => $f::<6, 20>($($arg),*),
            8 => $f::<9, 0>($($arg),*),
            _ => $f::<0, 30>($($arg),*),
        }
    };
}

/// The same for the 64-bit types: decimal digits up to 18, binary up to 62.
#[macro_export]
macro_rules! with_wide_pair {
    ($sel:expr, $f:ident($($arg:expr),*)) => {
        match $sel % 8 {
            0 => $f::<2, 32>($($arg),*),
            1 => $f::<0, 0>($($arg),*),
            2 => $f::<18, 62>($($arg),*),
            3 => $f::<18, 0>($($arg),*),
            4 => $f::<0, 62>($($arg),*),
            5 => $f::<9, 30>($($arg),*),
            6 => $f::<4, 48>($($arg),*),
            _ => $f::<12, 16>($($arg),*),
        }
    };
}
