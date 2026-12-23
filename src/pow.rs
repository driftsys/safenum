//! Integer powers: an exact path when the result is a fraction of two
//! 63-bit integers, and otherwise `2^(n log2 x)` with a base-2 logarithm
//! accurate to 2^-110, through the kernel of the exponentials. See
//! `docs/math/pow.md` for the derivation of the bound.

use crate::Rounding;
use crate::convert::{at, div_round_pos, isqrt_rem, to_i32};
use crate::exp::{exp2_magnitude, exp2_round};
use crate::log::LOG2_INV;
use crate::wide::U128;

/// `-log2(LOG2_INV[i] / 2^32) * 2^124`, rounded: the first reduction.
const WIDE_TABLE1: [U128; 32] = [
    U128 {
        hi: 0x005b9e5a187c9d1c,
        lo: 0x7c7c5a0d7017787e,
    },
    U128 {
        hi: 0x010eb389ee9f55f8,
        lo: 0xaa18758c8223be8d,
    },
    U128 {
        hi: 0x01bc842405ce1408,
        lo: 0x1a35152e7af7d78d,
    },
    U128 {
        hi: 0x02655d3c51f86c30,
        lo: 0x8fdce2606e3e73a2,
    },
    U128 {
        hi: 0x0309857a0751cad6,
        lo: 0x0d084c621688777b,
    },
    U128 {
        hi: 0x03a93dc98d257f2b,
        lo: 0x2885f81cac591c28,
    },
    U128 {
        hi: 0x0444c1f6bdc72d56,
        lo: 0x491e1979f1d08a7a,
    },
    U128 {
        hi: 0x04dc49339b2283b4,
        lo: 0xc21233b8b3f6a638,
    },
    U128 {
        hi: 0x0570068e76a9fc3f,
        lo: 0x8ddd48f652afb09e,
    },
    U128 {
        hi: 0x06002958d0b563a1,
        lo: 0xaf762c98ad0a7db5,
    },
    U128 {
        hi: 0x068cdd82984518ba,
        lo: 0x2e0757c61e5ae764,
    },
    U128 {
        hi: 0x07164beb43202f50,
        lo: 0x0340ed50d7beaa04,
    },
    U128 {
        hi: 0x079c9aa8855fd835,
        lo: 0xad0bacb57e93e4d5,
    },
    U128 {
        hi: 0x081fed45cd3e1410,
        lo: 0x1cddec87dde9dc2f,
    },
    U128 {
        hi: 0x08a064fd48a6fc26,
        lo: 0xb0ad198c8131f14c,
    },
    U128 {
        hi: 0x091e20ea1505387a,
        lo: 0x5a29eb59ee1d2a2a,
    },
    U128 {
        hi: 0x09993e355d8d516e,
        lo: 0x7021dc952605126e,
    },
    U128 {
        hi: 0x0a11d83f3d6bb2f6,
        lo: 0xb88d93acc5f4b877,
    },
    U128 {
        hi: 0x0a8808c387937a79,
        lo: 0x2efd755d962990ef,
    },
    U128 {
        hi: 0x0afbe7fa146dd418,
        lo: 0x1c626159e638965e,
    },
    U128 {
        hi: 0x0b6d8cb53c7df963,
        lo: 0x11bbf99fdf2658ce,
    },
    U128 {
        hi: 0x0bdd0c7ca7d9bf4b,
        lo: 0x765f00ccc12e53cd,
    },
    U128 {
        hi: 0x0c4a7ba584e91a16,
        lo: 0x8a151e71b76970c8,
    },
    U128 {
        hi: 0x0cb5ed6957cc4f6e,
        lo: 0x48e8451dcd82ce0d,
    },
    U128 {
        hi: 0x0d1f73f9c9926337,
        lo: 0x4dac39b0ef523b65,
    },
    U128 {
        hi: 0x0d87209361a333f6,
        lo: 0x0dcf80a5898fe958,
    },
    U128 {
        hi: 0x0ded038e64b08b50,
        lo: 0xde32be8edd7cf765,
    },
    U128 {
        hi: 0x0e512c6e46e4e8b6,
        lo: 0xf1ada1b81a0edfe7,
    },
    U128 {
        hi: 0x0eb3a9f022795762,
        lo: 0xa6210fa3c5e77d61,
    },
    U128 {
        hi: 0x0f148a17122eeea4,
        lo: 0xe11dde0d5355777f,
    },
    U128 {
        hi: 0x0f73da38c5a209c6,
        lo: 0x39a4803fa6ed9419,
    },
    U128 {
        hi: 0x0fd1a708bec3c29d,
        lo: 0xeee459bd609247f7,
    },
];
/// `round(2^32 / (1 + j / 2048))` for `j` in `-32..=32`: the second reduction.
const WIDE_INV2: [u64; 65] = [
    0x104104104,
    0x103ef3f14,
    0x103ce4585,
    0x103ad5452,
    0x1038c6b78,
    0x1036b8af5,
    0x1034ab2c5,
    0x10329e2e5,
    0x103091b52,
    0x102e85c09,
    0x102c7a506,
    0x102a6f646,
    0x102864fc7,
    0x10265b186,
    0x102451b7e,
    0x102248dad,
    0x102040810,
    0x101e38aa4,
    0x101c31565,
    0x101a2a852,
    0x101824365,
    0x10161e69d,
    0x1014191f6,
    0x10121456e,
    0x101010101,
    0x100e0c4ac,
    0x100c0906c,
    0x100a0643f,
    0x100804020,
    0x10060240e,
    0x100401004,
    0x100200401,
    0x100000000,
    0x0ffe00400,
    0x0ffc00ffc,
    0x0ffa023f3,
    0x0ff803fe0,
    0x0ff6063c2,
    0x0ff408f94,
    0x0ff20c355,
    0x0ff00ff01,
    0x0fee14295,
    0x0fec18e0e,
    0x0fea1e16a,
    0x0fe823ca5,
    0x0fe629fbc,
    0x0fe430aad,
    0x0fe237d75,
    0x0fe03f810,
    0x0fde47a7c,
    0x0fdc504b5,
    0x0fda596ba,
    0x0fd863087,
    0x0fd66d218,
    0x0fd477b6d,
    0x0fd282c80,
    0x0fd08e550,
    0x0fce9a5da,
    0x0fcca6e1a,
    0x0fcab3e0f,
    0x0fc8c15b4,
    0x0fc6cf508,
    0x0fc4ddc07,
    0x0fc2ecaaf,
    0x0fc0fc0fc,
];
/// `-log2(WIDE_INV2[j] / 2^32) * 2^124`, rounded, in two's complement.
const WIDE_TABLE2: [U128; 65] = [
    U128 {
        hi: 0xffa2f045e8f47f1d,
        lo: 0x7971ad00ac231cd7,
    },
    U128 {
        hi: 0xffa5de78c7300639,
        lo: 0x38e9d5bad2a4600f,
    },
    U128 {
        hi: 0xffa8cc4c5adfa9bc,
        lo: 0x2a29aa823fbb4831,
    },
    U128 {
        hi: 0xffabb9c0e5694c4d,
        lo: 0xd185c99907f77042,
    },
    U128 {
        hi: 0xffaea6d67ada5d38,
        lo: 0xc148731d699587c2,
    },
    U128 {
        hi: 0xffb1938d1892620c,
        lo: 0xf927c2fd04a5e5fd,
    },
    U128 {
        hi: 0xffb47fe4e99354af,
        lo: 0x10b2f14fe9b82d73,
    },
    U128 {
        hi: 0xffb76bde023713e0,
        lo: 0xc456eb0c0ccc68cc,
    },
    U128 {
        hi: 0xffba577876f10221,
        lo: 0xdd2c93eccd98759f,
    },
    U128 {
        hi: 0xffbd42b45c4e0a4b,
        lo: 0xd273534749f86cbb,
    },
    U128 {
        hi: 0xffc02d91ddca710b,
        lo: 0x4c4028a5175ca6d6,
    },
    U128 {
        hi: 0xffc31811102ee7af,
        lo: 0x20af54a03a212fc0,
    },
    U128 {
        hi: 0xffc60231f182236e,
        lo: 0x85eb519ce74460d3,
    },
    U128 {
        hi: 0xffc8ebf496b75e63,
        lo: 0xc5495735dbaf7d1d,
    },
    U128 {
        hi: 0xffcbd559429e20ea,
        lo: 0x7e3812993e929dfd,
    },
    U128 {
        hi: 0xffcebe5ff389fddf,
        lo: 0xeb3f42267d0c2f96,
    },
    U128 {
        hi: 0xffd1a708bec3c29d,
        lo: 0xeee459bd609247f7,
    },
    U128 {
        hi: 0xffd48f53b9ade94c,
        lo: 0xf9de189c034346fc,
    },
    U128 {
        hi: 0xffd7774110b17f8e,
        lo: 0x01ef03c9bab9fab5,
    },
    U128 {
        hi: 0xffda5ed0ab8d8501,
        lo: 0x5e289d74a603d590,
    },
    U128 {
        hi: 0xffdd4602e4c0e3ad,
        lo: 0xa0eb6b55de05d8f6,
    },
    U128 {
        hi: 0xffe02cd7a43b3199,
        lo: 0xf1fecea919359807,
    },
    U128 {
        hi: 0xffe3134f16d7f924,
        lo: 0xbd099c7b6791d5f6,
    },
    U128 {
        hi: 0xffe5f9693ba17814,
        lo: 0xefaba08df272c358,
    },
    U128 {
        hi: 0xffe8df263fac91e8,
        lo: 0xbe3c758f43448e26,
    },
    U128 {
        hi: 0xffebc48639327088,
        lo: 0xc0b6076ad65946ee,
    },
    U128 {
        hi: 0xffeea9893e8612d6,
        lo: 0x44221e2e80a9bdb5,
    },
    U128 {
        hi: 0xfff18e2f4f0d76fb,
        lo: 0x3a3864edbdcfa2c5,
    },
    U128 {
        hi: 0xfff47278af5a2489,
        lo: 0x3fb4dc9c57c6d1ff,
    },
    U128 {
        hi: 0xfff7566547fc1cd9,
        lo: 0xb596b6d71bb99f49,
    },
    U128 {
        hi: 0xfffa39f55dc43ad5,
        lo: 0xffadaa0580a4e057,
    },
    U128 {
        hi: 0xfffd1d28d96ac6a5,
        lo: 0xaf5857252d3129cb,
    },
    U128 {
        hi: 0x0000000000000000,
        lo: 0x0000000000000000,
    },
    U128 {
        hi: 0x0002e27aba648745,
        lo: 0xce7fd13b5d7097b0,
    },
    U128 {
        hi: 0x0005c4994de8125c,
        lo: 0x6d160cd99fc34580,
    },
    U128 {
        hi: 0x0008a65ba393ab33,
        lo: 0x6672ea51434feb9f,
    },
    U128 {
        hi: 0x000b87c200f68f28,
        lo: 0xb5e100fbfbeb63ee,
    },
    U128 {
        hi: 0x000e68cc4f4242fa,
        lo: 0x59723dc0053f8c66,
    },
    U128 {
        hi: 0x0011497ad4459cb3,
        lo: 0xffa6bb80c5ab60b7,
    },
    U128 {
        hi: 0x001429cd795aad0c,
        lo: 0x5f50d9797a34bb5d,
    },
    U128 {
        hi: 0x001709c46d63972f,
        lo: 0xe5ae45b11f330868,
    },
    U128 {
        hi: 0x0019e95fc838df93,
        lo: 0x2e43a72f0e5ee230,
    },
    U128 {
        hi: 0x001cc89fa1cd24e4,
        lo: 0xbf74e9d2ca9135e4,
    },
    U128 {
        hi: 0x001fa783faf81fa2,
        lo: 0xf1ac2bf718908e3e,
    },
    U128 {
        hi: 0x0022860d030feefa,
        lo: 0xd3cd793eb4bd8adf,
    },
    U128 {
        hi: 0x0025643ad25599ad,
        lo: 0xcc869b1c613adbc8,
    },
    U128 {
        hi: 0x0028420d69e6a4fa,
        lo: 0x626ff268abb81bdb,
    },
    U128 {
        hi: 0x002b1f84e22fca18,
        lo: 0x8754d4d6b177355f,
    },
    U128 {
        hi: 0x002dfca16afb67b6,
        lo: 0x59da3a2bde4baba8,
    },
    U128 {
        hi: 0x0030d96305acf59b,
        lo: 0xb8fc9a7ee16bb4f6,
    },
    U128 {
        hi: 0x0033b5c9e2490b53,
        lo: 0x3e7844653a2d9ac2,
    },
    U128 {
        hi: 0x003691d5eb15bd42,
        lo: 0x3c7c285d688259fa,
    },
    U128 {
        hi: 0x00396d8750494476,
        lo: 0xb60a9d5bdb924117,
    },
    U128 {
        hi: 0x003c48de423facee,
        lo: 0xb2353e493a0e89d3,
    },
    U128 {
        hi: 0x003f23da9427d212,
        lo: 0xf4731518ff82187c,
    },
    U128 {
        hi: 0x0041fe7ca5361b5a,
        lo: 0xff305186a8075787,
    },
    U128 {
        hi: 0x0044d8c4601740a7,
        lo: 0x819424376e586db4,
    },
    U128 {
        hi: 0x0047b2b1de36111a,
        lo: 0x408ead1020a25a68,
    },
    U128 {
        hi: 0x004a8c4550780538,
        lo: 0xb19ca741af7ef5e1,
    },
    U128 {
        hi: 0x004d657ea1bef374,
        lo: 0x25f8524418d46afa,
    },
    U128 {
        hi: 0x00503e5e1a88496e,
        lo: 0xbec389fd81348ca9,
    },
    U128 {
        hi: 0x005316e3a5df20fd,
        lo: 0x3312bb3d7069cea8,
    },
    U128 {
        hi: 0x0055ef0f75157157,
        lo: 0x0bd34146a3ec90b5,
    },
    U128 {
        hi: 0x0058c6e18ac5b9c5,
        lo: 0x7638bd45594b6c28,
    },
    U128 {
        hi: 0x005b9e5a187c9d1c,
        lo: 0x7c7c5a0d7017787e,
    },
];
/// `1 / (n ln 2) * 2^124`, rounded, for `n` in `1..=8`.
const WIDE_POLY: [U128; 8] = [
    U128 {
        hi: 0x171547652b82fe17,
        lo: 0x77d0ffda0d23a7d1,
    },
    U128 {
        hi: 0x0b8aa3b295c17f0b,
        lo: 0xbbe87fed0691d3e9,
    },
    U128 {
        hi: 0x07b1c2770e80ff5d,
        lo: 0x27f05548af0be29b,
    },
    U128 {
        hi: 0x05c551d94ae0bf85,
        lo: 0xddf43ff68348e9f4,
    },
    U128 {
        hi: 0x049ddb143be6ff9e,
        lo: 0x4b29ccc535d3ee5d,
    },
    U128 {
        hi: 0x03d8e13b87407fae,
        lo: 0x93f82aa45785f14e,
    },
    U128 {
        hi: 0x034c2ec54f5bdb27,
        lo: 0xec8b9243b8bbf367,
    },
    U128 {
        hi: 0x02e2a8eca5705fc2,
        lo: 0xeefa1ffb41a474fa,
    },
];
/// `floor(log2(10^d))`, for `d` in `0..=9`.
const BITS_POW10: [u32; 10] = [0, 3, 6, 9, 13, 16, 19, 23, 26, 29];
/// `2^(127 + bits) / 10^d`, rounded down, with `bits` from the table
/// above: the inverse of the scale, in `(2^126, 2^127]`.
const WIDE_RECIP_POW10: [U128; 10] = [
    U128 {
        hi: 0x8000000000000000,
        lo: 0x0000000000000000,
    },
    U128 {
        hi: 0x6666666666666666,
        lo: 0x6666666666666666,
    },
    U128 {
        hi: 0x51eb851eb851eb85,
        lo: 0x1eb851eb851eb851,
    },
    U128 {
        hi: 0x4189374bc6a7ef9d,
        lo: 0xb22d0e5604189374,
    },
    U128 {
        hi: 0x68db8bac710cb295,
        lo: 0xe9e1b089a0275254,
    },
    U128 {
        hi: 0x53e2d6238da3c211,
        lo: 0x87e7c06e19b90ea9,
    },
    U128 {
        hi: 0x431bde82d7b634da,
        lo: 0xd31fcd24e160d887,
    },
    U128 {
        hi: 0x6b5fca6af2bd215e,
        lo: 0x1e99483b02348da6,
    },
    U128 {
        hi: 0x55e63b88c230e77e,
        lo: 0x7ee106959b5d3e1e,
    },
    U128 {
        hi: 0x44b82fa09b5a52cb,
        lo: 0x98b405447c4a9818,
    },
];
/// `d * log2(10) * 2^120`, rounded, for `d` in `0..=9`.
const WIDE_LOG2_POW10: [U128; 10] = [
    U128 {
        hi: 0x0000000000000000,
        lo: 0x0000000000000000,
    },
    U128 {
        hi: 0x035269e12f346e2b,
        lo: 0xf924afdbfd36bf6d,
    },
    U128 {
        hi: 0x06a4d3c25e68dc57,
        lo: 0xf2495fb7fa6d7eda,
    },
    U128 {
        hi: 0x09f73da38d9d4a83,
        lo: 0xeb6e0f93f7a43e48,
    },
    U128 {
        hi: 0x0d49a784bcd1b8af,
        lo: 0xe492bf6ff4dafdb5,
    },
    U128 {
        hi: 0x109c1165ec0626db,
        lo: 0xddb76f4bf211bd22,
    },
    U128 {
        hi: 0x13ee7b471b3a9507,
        lo: 0xd6dc1f27ef487c8f,
    },
    U128 {
        hi: 0x1740e5284a6f0333,
        lo: 0xd000cf03ec7f3bfc,
    },
    U128 {
        hi: 0x1a934f0979a3715f,
        lo: 0xc9257edfe9b5fb6a,
    },
    U128 {
        hi: 0x1de5b8eaa8d7df8b,
        lo: 0xc24a2ebbe6ecbad7,
    },
];

/// `10^n` for `n` in `0..=9`.
pub(crate) const POW10: [u32; 10] = [
    1,
    10,
    100,
    1_000,
    10_000,
    100_000,
    1_000_000,
    10_000_000,
    100_000_000,
    1_000_000_000,
];

/// `log2(a) * 2^120` for `a` in `1..=2^31`: within 2^-110 of the true
/// logarithm, and exact when `a` is a power of two.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "a is at most 2^31 and not a power of two here: e <= 30; m < 2^31 and inv1 < 2^32, so p1 < 2^63; p1 is within 2^56 of 2^62; the table of coefficients is not empty, and n > 0 in the loop"
)]
pub(crate) const fn log2_wide(a: u32) -> U128 {
    // a = 2^e * m with m in [1, 2).
    // `a | 1` has the leading bit of `a` and is visibly not zero.
    let e = (a | 1).ilog2();
    let int = U128 {
        hi: (e as u64) << 56,
        lo: 0,
    };
    if a.is_power_of_two() {
        return int;
    }
    // m * 2^30, and the five bits after its leading one.
    let m = a << (30 - e);
    let i = ((m >> 25) & 31) as usize;
    let (Some(inv1), Some(t1)) = (at(&LOG2_INV, i), at(&WIDE_TABLE1, i)) else {
        return int;
    };
    // First reduction: m * inv1 = 1 + r1 exactly, |r1| < 1/64, in units
    // of 2^-62.
    let p1 = m as u64 * inv1 as u64;
    // Second reduction, by j = round(r1 * 2^11) in -32..=32.
    // p1 is (1 + r1) * 2^62, below 2^63.
    let j = ((p1.cast_signed() - (1 << 62) + (1 << 50)) >> 51) + 32;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "|r1| < 2^56 gives a rounded quotient in -32..=32: j is in 0..=64"
    )]
    let j = j as usize;
    let (Some(inv2), Some(t2)) = (at(&WIDE_INV2, j), at(&WIDE_TABLE2, j)) else {
        return int;
    };
    // (1 + r1) * inv2 = 1 + r2 exactly, |r2| < 2^-11.977, in units of
    // 2^-94.
    let p2 = U128::mul(p1, inv2);
    let one = U128 { hi: 1 << 30, lo: 0 };
    let neg = p2.lt(one);
    // |r2| in units of 2^-94, below 2^83: one word and nineteen bits.
    let r = if neg { one.sub(p2) } else { p2.sub(one) };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "|r2| < 2^-11.977 in units of 2^-94 is below 2^83: its high word is below 2^19"
    )]
    let (r_lo, r_hi) = (r.lo, r.hi as u32);
    // log2(1 + r2) = r2 * (q1 - r2 * (q2 - ...)): on magnitudes, each term
    // is subtracted for a positive r2 and added for a negative one. The
    // factor is in units of 2^-124 and stays below 2^126, so each product
    // by |r2|, brought back to those units, is a shift by 94 bits of a
    // product by a value of 96 bits. The sum starts at the last
    // coefficient: there is nothing to multiply before it.
    let mut n = WIDE_POLY.len() - 1;
    let Some(mut h) = at(&WIDE_POLY, n) else {
        return int;
    };
    while n > 0 {
        n -= 1;
        let Some(q) = at(&WIDE_POLY, n) else {
            return int;
        };
        let t = h.mul_shr94(r_lo, r_hi);
        h = if neg { q.add(t) } else { q.sub(t) };
    }
    let p = h.mul_shr94(r_lo, r_hi);
    // log2(m) = -log2(inv1) - log2(inv2) + log2(1 + r2), in (0, 1). The
    // second table is in two's complement: the sums wrap to the value.
    let sum = t1.add(t2);
    let frac = if neg { sum.sub(p) } else { sum.add(p) };
    int.add(frac.shr(4))
}

/// `base^e` when it fits in 64 bits, for `e >= 1`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "e | 1 is a non-zero u32: at most 31 leading zeros"
)]
pub(crate) const fn pow_u64(base: u64, e: u32) -> Option<u64> {
    if base <= 1 {
        return Some(base);
    }
    // From the leading bit of e down: square, then multiply when the bit
    // is set.
    let mut result = 1u64;
    let mut mask = 1u32 << (31 - (e | 1).leading_zeros());
    while mask != 0 {
        result = match result.checked_mul(result) {
            Some(v) => v,
            None => return None,
        };
        if e & mask != 0 {
            result = match result.checked_mul(base) {
                Some(v) => v,
                None => return None,
            };
        }
        mask >>= 1;
    }
    Some(result)
}

/// The scale of a format: `2^f`, or `10^d` with its count of twos and
/// fives.
#[derive(Clone, Copy)]
pub(crate) struct Scale {
    /// The scale itself.
    pub(crate) value: u32,
    /// The power of two in the scale.
    pub(crate) twos: u32,
    /// The power of five in the scale.
    pub(crate) fives: u32,
    /// `log2(value) * 2^120`.
    pub(crate) log: U128,
    /// `floor(log2(value))`.
    pub(crate) bits: u32,
    /// `2^(127 + bits) / value`, rounded down.
    pub(crate) recip: U128,
}

/// The scale `2^f`.
pub(crate) const fn fx_scale(f: u32) -> Scale {
    Scale {
        value: 1 << f,
        twos: f,
        fives: 0,
        log: U128 {
            hi: (f as u64) << 56,
            lo: 0,
        },
        bits: f,
        recip: U128 { hi: 1 << 63, lo: 0 },
    }
}

/// The scale `10^d`, for `d` in `0..=9`.
pub(crate) const fn dec_scale(d: usize) -> Option<Scale> {
    let (Some(value), Some(log), Some(bits), Some(recip)) = (
        at(&POW10, d),
        at(&WIDE_LOG2_POW10, d),
        at(&BITS_POW10, d),
        at(&WIDE_RECIP_POW10, d),
    ) else {
        return None;
    };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "d has just indexed tables of ten entries"
    )]
    let digits = d as u32;
    Some(Scale {
        value,
        twos: digits,
        fives: digits,
        log,
        bits,
        recip,
    })
}

/// The inverse of five modulo 2^64: `5 * INV5 = 2^66 + 1`.
const INV5: u64 = 0xcccc_cccc_cccc_cccd;

/// `x / 5` when `x` is a multiple of five.
///
/// The product by the inverse of five modulo 2^64 is the quotient of a
/// multiple, at most `floor((2^64 - 1) / 5)`; the products of the other
/// values are the rest of the range, the multiplication being a bijection.
/// No division: a 32-bit target divides a `u64` in software, by a constant
/// too.
pub(crate) const fn fifth(x: u64) -> Option<u64> {
    let q = x.wrapping_mul(INV5);
    if q <= u64::MAX / 5 { Some(q) } else { None }
}

/// `v / scale` in lowest terms: `(v / g, scale / g)` for `g` their greatest
/// common divisor (`(0, 1)` for `v = 0`, which every factor of the scale
/// divides).
///
/// The scale is `2^twos * 5^fives`, so `g` takes from `v` its factors two
/// and five, each up to the exponent of the scale: a shift and exact
/// divisions by five, and the scale keeps the others. No division by `g`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the count of zeros is at most the power of two of the scale, itself at most 30; k > 0 where it is reduced; den divides the scale, a u32"
)]
pub(crate) const fn reduced(v: u64, scale: Scale) -> (u64, u64) {
    if v == 0 {
        // Every factor of the scale divides zero. Leaving here, each exact
        // division below makes the numerator smaller.
        return (0, 1);
    }
    // The lowest set bit of v, capped at the power of two of the scale.
    let twos = (v | (1u64 << scale.twos)).trailing_zeros();
    let mut num = v >> twos;
    let mut den = 1u64 << (scale.twos - twos);
    // The fives of the scale that v does not take.
    let mut k = scale.fives;
    while k > 0 {
        let Some(q) = fifth(num) else {
            break;
        };
        num = q;
        k -= 1;
    }
    while k > 0 {
        den *= 5;
        k -= 1;
    }
    (num, den)
}

/// The exponent `m * l` (or its opposite, with `negate`) as an integer and
/// a fraction in units of 2^-64, for a product in units of 2^-150. The
/// integer is within -257..=256: a product of 2^8 or more is out of range
/// on one side or the other.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the high half of a product is at most 2^64 - 2; top < 2^30 in that branch, where the two parts have no bit in common; 0 <= int <= 256"
)]
pub(crate) const fn exponent(l: U128, m: u64, negate: bool) -> (i64, u64) {
    // The product on three words: top, mid and the low word of `low`.
    let high = U128::mul(l.hi, m);
    let low = U128::mul(l.lo, m);
    let (mid, carry) = high.lo.overflowing_add(low.hi);
    let top = high.hi + carry as u64;
    let (int, frac) = if top >> 30 != 0 {
        (256, 0)
    } else {
        // top < 2^30 in this branch.
        ((top >> 22).cast_signed(), (top << 42) + (mid >> 22))
    };
    if negate {
        // -(int + frac) = -(int + 1) + (1 - frac), with 1 - frac taken one
        // unit of 2^-64 short (the bits dropped above make up for part of
        // it).
        (-int - 1, !frac)
    } else {
        (int, frac)
    }
}

/// `a / scale` in lowest terms, for `a` that is not zero: the numerator,
/// and the powers of two and of five that the scale keeps, whose product is
/// the denominator.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the count of zeros is at most the power of two of the scale, itself at most 30; k > 0 where it is reduced"
)]
pub(crate) const fn lowest(a: u32, scale: Scale) -> (u32, u32, u32) {
    // The lowest set bit of a, capped at the power of two of the scale.
    let twos = (a | (1u32 << scale.twos)).trailing_zeros();
    let mut num = a >> twos;
    // The fives of the scale that a does not take.
    let mut k = scale.fives;
    while k > 0 && num.is_multiple_of(5) {
        num /= 5;
        k -= 1;
    }
    (num, scale.twos - twos, k)
}

/// The integer `t` with `t^b = 2^twos * 5^fives`, if there is one, for
/// `b >= 2` and a product below 2^64: both exponents are multiples of `b`.
/// No search: the denominator of a value is such a product.
pub(crate) const fn scale_root(twos: u32, fives: u32, b: u64) -> Option<u64> {
    if b >= 64 {
        // Above both exponents: only one has such a root.
        return if twos == 0 && fives == 0 {
            Some(1)
        } else {
            None
        };
    }
    #[expect(clippy::cast_possible_truncation, reason = "b is below 64")]
    let b = b as u32;
    // The power of five fits: it is at most the product. The root is below
    // 2^32, so the shift loses no bit.
    if let (Some(0), Some(0), Some(i), Some(j)) = (
        twos.checked_rem(b),
        fives.checked_rem(b),
        twos.checked_div(b),
        fives.checked_div(b),
    ) && let Some(odd) = pow_u64(5, j)
    {
        odd.checked_shl(i)
    } else {
        None
    }
}

/// Whether an odd `n` is one modulo `2^(v + 2)`, for `v` in `1..=5`: the
/// power `2^v` of an odd integer always is (its square is one modulo 8, and
/// each further square doubles the modulus). A test that most values fail,
/// before any root is taken.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "v is at most 5: the shift keeps the bit, and the result is at least 8"
)]
pub(crate) const fn is_even_power_residue(n: u64, v: u32) -> bool {
    n & ((4u64 << v) - 1) == 1
}

/// The integer `r` with `r^c = n`, if there is one, for `n >= 1` and `c`
/// in `2..64`: its leading bit is known from the bit length of `n`, and
/// each bit below is kept when the power stays at or below `n`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "mask is below r, a power of two, and r holds only higher bits: r + mask < 2 r <= 2^32"
)]
const fn root_search(n: u64, c: u32) -> Option<u64> {
    // floor(log2(r)) = floor(floor(log2(n)) / c).
    // `n | 1` has the leading bit of `n` and is visibly not zero. The
    // early return is unreachable: `c` is not zero.
    let Some(top) = (n | 1).ilog2().checked_div(c) else {
        return None;
    };
    let mut r = 1u64 << top;
    // The loop ends on the bit of weight one, whatever `top` is.
    let mut mask = r;
    while mask > 1 {
        mask >>= 1;
        if let Some(v) = pow_u64(r + mask, c)
            && v <= n
        {
            r += mask;
        }
    }
    match pow_u64(r, c) {
        Some(v) if v == n => Some(r),
        _ => None,
    }
}

/// The integer `s` with `s^b = p`, if there is one, for `b >= 2`.
///
/// `p = 2^z * odd` has a root only when `b` divides `z`, and the root is
/// then `2^(z / b)` times the root of the odd part. With `b = 2^v * c`,
/// `c` odd, that root is taken by `v` exact square roots, which a residue
/// test precedes, and then a search for the `c`-th root when `c` is not
/// one. See `docs/math/pow.md`.
pub(crate) const fn root(p: u64, b: u64) -> Option<u64> {
    if p <= 1 {
        return Some(p);
    }
    if b >= 64 {
        // The power of two or more is at least 2^64.
        return None;
    }
    #[expect(clippy::cast_possible_truncation, reason = "b is below 64")]
    let b = b as u32;
    let z = p.trailing_zeros();
    let (Some(0), Some(shift)) = (z.checked_rem(b), z.checked_div(b)) else {
        return None;
    };
    let v = b.trailing_zeros();
    let c = b >> v;
    let mut s = p >> z;
    if v != 0 && !is_even_power_residue(s, v) {
        return None;
    }
    // One square root for each factor two of `b`.
    let mut even = b;
    while even > c {
        even >>= 1;
        let (q, rem) = isqrt_rem(s);
        if rem != 0 {
            return None;
        }
        s = q;
    }
    if c != 1 {
        s = match root_search(s, c) {
            Some(r) => r,
            None => return None,
        };
    }
    // s^b is the odd part of p: the root is below 2^32.
    s.checked_shl(shift)
}

/// `log2(a / scale)` as a magnitude in units of 2^-120, and whether it is
/// negative.
const fn log2_ratio(a: u32, scale: Scale) -> (U128, bool) {
    let log = log2_wide(a);
    if log.lt(scale.log) {
        (scale.log.sub(log), true)
    } else {
        (log.sub(scale.log), false)
    }
}

/// `x^y` in steps of the format, for `x = raw / scale` and
/// `y = exp / scale`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "e is a u32, widened; the bits of the scale are at most 30, the scale being at most 2^30 or 10^9"
)]
const fn pow(raw: i32, exp: i32, scale: Scale, mode: Rounding) -> Option<i32> {
    // |y| = e / b in lowest terms.
    let ya = exp.unsigned_abs() as u64;
    let (e, b) = reduced(ya, scale);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a divisor of |exp| <= 2^31 and a divisor of the scale, a u32"
    )]
    let (e, b) = (e as u32, b as u32);
    if b == 1 {
        // An integer exponent, zero included: |exp| = e * scale.
        let n = if exp.is_negative() {
            -(e as i64)
        } else {
            e as i64
        };
        // |n| <= |exp|, an i32: the conversion cannot fail.
        let Some(n) = to_i32(n) else {
            return None;
        };
        return powi(raw, n, scale, mode);
    }
    let positive = exp.is_positive();
    if raw == 0 {
        return if positive { Some(0) } else { None };
    }
    if raw.is_negative() {
        // No real power of a negative number for a fractional exponent.
        return None;
    }
    // x = p / q in lowest terms. x^y is rational only when p and q are
    // b-th powers, and is then (s / t)^(+-e). The root of q, a product of
    // powers of two and five, is read from its exponents; that of p is
    // looked for only when q has one.
    let a = raw.unsigned_abs();
    let (p, twos, fives) = lowest(a, scale);
    if let Some(t) = scale_root(twos, fives, b as u64)
        && let Some(s) = root(p as u64, b as u64)
    {
        let (u, v) = if positive { (s, t) } else { (t, s) };
        if let Some(r) = powi_exact(u, v, e, false, scale, mode) {
            return r;
        }
    }
    // Irrational, or a fraction in lowest terms that is neither a value of
    // the format nor halfway between two, or out of range.
    let (d, below_one) = log2_ratio(a, scale);
    // log2(x) / scale in units of 2^-(120 + bits), times |exp| * 2^(30 -
    // bits): the exponent in units of 2^-150.
    // The inverse of a binary scale is 2^127 exactly: the product by it,
    // shifted, is the logarithm itself.
    let l = if scale.fives == 0 {
        d
    } else {
        d.mul_shr(scale.recip, 127)
    };
    let (k, frac) = exponent(l, ya << (30 - scale.bits), below_one == positive);
    exp2_round(k, frac, scale.value, false, mode)
}

/// `x^n` in steps of the format, for `x = raw / scale`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "0 <= magnitude < 2^63: its opposite fits"
)]
const fn powi(raw: i32, n: i32, scale: Scale, mode: Rounding) -> Option<i32> {
    if n == 0 {
        // x^0 = 1, for zero too.
        // The scale is at most 10^9.
        return Some(scale.value.cast_signed());
    }
    let positive = n.is_positive();
    if raw == 0 {
        return if positive { Some(0) } else { None };
    }
    let a = raw.unsigned_abs();
    let e = n.unsigned_abs();
    let negative = raw.is_negative() && n & 1 == 1;
    // x = p / q in lowest terms, and |x|^n = (u / v)^e.
    let (p, q) = reduced(a as u64, scale);
    let (u, v) = if positive { (p, q) } else { (q, p) };
    if let Some(r) = powi_exact(u, v, e, negative, scale, mode) {
        return r;
    }
    // Not a fraction of two 63-bit integers: then the result is neither a
    // value of the format nor halfway between two, or it is out of range.
    let (d, below_one) = log2_ratio(a, scale);
    // The exponent e * d in units of 2^-150.
    let (k, frac) = exponent(d, (e as u64) << 30, below_one == positive);
    // The magnitude, rounded the other way for a negative result. (A tie
    // cannot reach this path, so the nearest modes need no mirror.)
    let mode = match (negative, mode) {
        (true, Rounding::Floor) => Rounding::Ceil,
        (true, Rounding::Ceil) => Rounding::Floor,
        (_, m) => m,
    };
    // The magnitude is below 2^32 times the scale, so below 2^63. A
    // negative result may reach 2^31, a positive one may not.
    let Some(magnitude) = exp2_magnitude(k, frac, scale.value, false, mode) else {
        return None;
    };
    let magnitude = magnitude.cast_signed();
    to_i32(if negative { -magnitude } else { magnitude })
}

/// `scale * (u / v)^e` rounded per `mode`, when it is a fraction of two
/// 63-bit integers: `Some(None)` if the rounded value does not fit, and
/// `None` if the fraction is not that small.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "0 <= num < 2^63 after the test above: its opposite fits"
)]
pub(crate) const fn powi_exact(
    u: u64,
    v: u64,
    e: u32,
    negative: bool,
    scale: Scale,
    mode: Rounding,
) -> Option<Option<i32>> {
    let Some(den) = pow_u64(v, e) else {
        return None;
    };
    let Some(num) = pow_u64(u, e) else {
        return None;
    };
    // u and v have no common factor: the fraction is reduced by the
    // common divisor of the scale and the denominator.
    let (den, rest) = reduced(den, scale);
    let Some(num) = num.checked_mul(rest) else {
        return None;
    };
    // Both below 2^63.
    if (num | den) >> 63 != 0 {
        return None;
    }
    let num = if negative {
        -num.cast_signed()
    } else {
        num.cast_signed()
    };
    Some(to_i32(div_round_pos(num, den.cast_signed(), mode)))
}

/// `x^n` for `x = raw / 2^f`, as a raw value of the same format.
pub(crate) const fn fx_powi(raw: i32, n: i32, f: u32, mode: Rounding) -> Option<i32> {
    powi(raw, n, fx_scale(f), mode)
}

/// `x^n` for `x = raw / 10^d`.
pub(crate) const fn dec_powi(raw: i32, n: i32, d: usize, mode: Rounding) -> Option<i32> {
    match dec_scale(d) {
        Some(scale) => powi(raw, n, scale, mode),
        None => None,
    }
}

/// `x^y` for `x = raw / 2^f` and `y = exp / 2^f`.
pub(crate) const fn fx_pow(raw: i32, exp: i32, f: u32, mode: Rounding) -> Option<i32> {
    pow(raw, exp, fx_scale(f), mode)
}

/// `x^y` for `x = raw / 10^d` and `y = exp / 10^d`.
pub(crate) const fn dec_pow(raw: i32, exp: i32, d: usize, mode: Rounding) -> Option<i32> {
    match dec_scale(d) {
        Some(scale) => pow(raw, exp, scale, mode),
        None => None,
    }
}

#[cfg(test)]
#[allow(
    clippy::indexing_slicing,
    reason = "test code: an index out of range fails the test"
)]
mod tests {
    use super::*;
    use crate::big::{Base, Big, FRAC, inv_ln, ln_int, ln10, round_at};
    use std::cmp::Ordering;

    const MODES: [Rounding; 6] = [
        Rounding::Floor,
        Rounding::Ceil,
        Rounding::Trunc,
        Rounding::NearestTiesAway,
        Rounding::NearestTiesEven,
        Rounding::NearestTiesUp,
    ];

    fn wide(v: u128) -> U128 {
        U128 {
            hi: (v >> 64) as u64,
            lo: v as u64,
        }
    }

    /// `log2(a)` as a fixed-point real.
    fn log2_real(a: u64) -> Big {
        ln_int(a).mul_real(&inv_ln(Base::Two))
    }

    #[test]
    fn tables_are_the_documented_values() {
        for i in 0..32usize {
            // -log2(inv / 2^32) = 32 - log2(inv), at 2^124.
            let t = Big::real(32).sub(&log2_real(LOG2_INV[i] as u64));
            assert_eq!(WIDE_TABLE1[i], wide(round_at(&t, 124)), "TABLE1 {i}");
        }
        for j in -32i64..=32 {
            let k = (j + 32) as usize;
            // round(2^32 / (1 + j / 2048)) = round(2^43 / (2048 + j)).
            let den = (2048 + j) as u64;
            let inv = ((1u64 << 44) / den).div_ceil(2);
            assert_eq!(WIDE_INV2[k], inv, "INV2 {j}");
            // 32 - log2(inv): positive for j > 0, negative for j < 0, zero
            // at j = 0, stored in two's complement.
            let (log, thirty_two) = (log2_real(inv), Big::real(32));
            let want = if log.cmp(&thirty_two) == Ordering::Greater {
                round_at(&log.sub(&thirty_two), 124).wrapping_neg()
            } else {
                round_at(&thirty_two.sub(&log), 124)
            };
            assert_eq!(WIDE_TABLE2[k], wide(want), "TABLE2 {j}");
        }
        assert_eq!(WIDE_TABLE2[32], wide(0));
        for n in 1..=8u64 {
            let q = round_at(&inv_ln(Base::Two).div_u64(n), 124);
            assert_eq!(WIDE_POLY[n as usize - 1], wide(q), "POLY {n}");
        }
        let log2_10 = ln10().mul_real(&inv_ln(Base::Two));
        for d in 0..10u64 {
            let want = round_at(&log2_10.mul_u64(d), 120);
            assert_eq!(WIDE_LOG2_POW10[d as usize], wide(want), "LOG2_POW10 {d}");
            assert_eq!(POW10[d as usize] as u64, 10u64.pow(d as u32));
            let ten = 10u128.pow(d as u32);
            let bits = ten.ilog2();
            assert_eq!(BITS_POW10[d as usize], bits);
            // 2^(127 + bits) / 10^d, by long division.
            let (q, r) = ((1u128 << 127) / ten, (1u128 << 127) % ten);
            let recip = (q << bits) + (r << bits) / ten;
            assert_eq!(WIDE_RECIP_POW10[d as usize], wide(recip), "RECIP {d}");
        }
    }

    /// The error of `log2_wide`, in units of 2^-120, as a fixed-point real.
    fn kernel_error(a: u32) -> Big {
        let l = log2_wide(a);
        let got = Big(std::vec![l.lo, l.hi]).shl(FRAC - 120);
        got.abs_diff(&log2_real(a as u64)).shl(120)
    }

    #[test]
    fn kernel_is_within_its_derived_bound() {
        // Derived in docs/math/pow.md: below 760 units of 2^-120, that is
        // 2^-110.4.
        let bound = Big::real(760);
        let mut worst = Big::zero();
        let mut check = |a: u32| {
            let err = kernel_error(a);
            assert!(err.cmp(&bound) == Ordering::Less, "log2_wide({a})");
            if err.cmp(&worst) == Ordering::Greater {
                worst = err;
            }
        };
        for a in 1..=4096 {
            check(a);
        }
        // Both ends of each interval of the first table, at several
        // exponents.
        for e in [6, 7, 12, 20, 29, 30] {
            for i in 0..32u32 {
                let lo = (32 + i) << (e - 5);
                check(lo);
                check(lo + 1);
                check(lo + (1 << (e - 5)) - 1);
            }
        }
        // Both sides of each boundary of the second reduction, where r2 is
        // largest: m * inv1 = 1 + (2j + 1) / 4096.
        for inv1 in LOG2_INV {
            for j in -33i64..=32 {
                let edge = (((1i64 << 62) + (2 * j + 1) * (1 << 50)) / inv1 as i64) as u32;
                if (1 << 30..1 << 31).contains(&edge) {
                    for a in edge - 2..=edge + 2 {
                        check(a);
                    }
                }
            }
        }
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..20_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let a = (x >> 33) as u32;
            check(a.max(1) >> (x % 31) as u32 | 1);
        }
        check(i32::MAX as u32);
        // The measured worst case recorded in the book: 757.4 units.
        assert!(worst.cmp(&Big::real(757)) == Ordering::Greater);
        assert!(worst.cmp(&Big::real(758)) == Ordering::Less);
    }

    /// The logarithm divided by a decimal scale keeps the precision of the
    /// logarithm: within 762 units of 2^-(120 + bits) of the true
    /// quotient (760.5 for the logarithm, one for the truncation, a quarter
    /// for the inverse).
    #[test]
    fn scaled_logarithm_is_within_its_derived_bound() {
        let mut worst = Big::zero();
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for d in 1..=9usize {
            let s = dec_scale(d);
            let log_scale = ln_int(s.value as u64).mul_real(&inv_ln(Base::Two));
            let mut raws = std::vec![
                1u32,
                2,
                3,
                s.value - 1,
                s.value + 1,
                1_073_745_918,
                i32::MAX as u32
            ];
            for _ in 0..300 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                raws.push((x >> 33) as u32 >> (x % 31) as u32 | 1);
            }
            for a in raws {
                let (ratio, _) = log2_ratio(a, s);
                let l = ratio.mul_shr(s.recip, 127);
                let got = Big(std::vec![l.lo, l.hi]).shl(FRAC - 120);
                let want = log2_real(a as u64)
                    .abs_diff(&log_scale)
                    .shl(s.bits)
                    .div_u64(s.value as u64);
                let err = got.abs_diff(&want).shl(120);
                assert!(err.cmp(&Big::real(762)) == Ordering::Less, "{d} {a}");
                if err.cmp(&worst) == Ordering::Greater {
                    worst = err;
                }
            }
        }
        // The measured worst case recorded in the book.
        // The measured worst case recorded in the book: 635 units.
        assert!(worst.cmp(&Big::real(630)) == Ordering::Greater);
        assert!(worst.cmp(&Big::real(640)) == Ordering::Less);
    }

    /// The logarithm as it was before the products of its polynomial were
    /// narrowed: |r2| shifted to units of 2^-124, eight full products of
    /// 128 bits by 128 bits from a sum of zero, and one more.
    fn log2_wide_by_full_products(a: u32) -> U128 {
        let e = (a | 1).ilog2();
        let int = U128 {
            hi: (e as u64) << 56,
            lo: 0,
        };
        if a.is_power_of_two() {
            return int;
        }
        let m = a << (30 - e);
        let i = ((m >> 25) & 31) as usize;
        let p1 = m as u64 * LOG2_INV[i] as u64;
        let j = (((p1 as i64 - (1 << 62) + (1 << 50)) >> 51) + 32) as usize;
        let p2 = U128::mul(p1, WIDE_INV2[j]);
        let one = U128 { hi: 1 << 30, lo: 0 };
        let neg = p2.lt(one);
        let r = if neg { one.sub(p2) } else { p2.sub(one) }.shl(30);
        let mut h = U128 { hi: 0, lo: 0 };
        for q in WIDE_POLY.iter().rev() {
            let t = h.mul_shr(r, 124);
            h = if neg { q.add(t) } else { q.sub(t) };
        }
        let p = h.mul_shr(r, 124);
        let sum = WIDE_TABLE1[i].add(WIDE_TABLE2[j]);
        let frac = if neg { sum.sub(p) } else { sum.add(p) };
        int.add(frac.shr(4))
    }

    /// The narrow products change no bit of the logarithm: it is the one
    /// of the full products, for every small argument, both sides of every
    /// boundary of the two reductions, and arguments of every magnitude.
    #[test]
    fn kernel_is_the_one_of_the_full_products() {
        let check = |a: u32| {
            assert_eq!(
                log2_wide(a),
                log2_wide_by_full_products(a),
                "log2_wide({a})"
            );
        };
        for a in 1..=200_000 {
            check(a);
        }
        for e in 5..=30u32 {
            for i in 0..32u32 {
                let lo = (32 + i) << (e - 5);
                for a in [lo, lo + 1, lo + (1 << (e - 5)) - 1] {
                    check(a);
                }
            }
        }
        // Both sides of each boundary of the second reduction, where r2 is
        // largest and changes sign.
        for inv1 in LOG2_INV {
            for j in -33i64..=32 {
                for half in [0, 1] {
                    let edge = (((1i64 << 62) + (2 * j + half) * (1 << 50)) / inv1 as i64) as u32;
                    if (1 << 30..1 << 31).contains(&edge) {
                        for a in edge - 3..=edge + 3 {
                            check(a);
                        }
                    }
                }
            }
        }
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..2_000_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let a = (x >> 33) as u32;
            check((a >> (x % 31) as u32) | 1);
            check(a | 1 << 30);
        }
        check(i32::MAX as u32);
        check(1 << 31);
        check((1 << 31) - 2);
    }

    #[test]
    fn kernel_is_exact_on_powers_of_two() {
        for e in 0..=31u32 {
            assert_eq!(log2_wide(1 << e), wide((e as u128) << 120));
        }
    }

    #[test]
    fn exact_powers_fit_or_not() {
        assert_eq!(pow_u64(0, 5), Some(0));
        assert_eq!(pow_u64(1, u32::MAX), Some(1));
        assert_eq!(pow_u64(2, 1), Some(2));
        assert_eq!(pow_u64(2, 63), Some(1 << 63));
        assert_eq!(pow_u64(2, 64), None);
        assert_eq!(pow_u64(3, 40), Some(12_157_665_459_056_928_801));
        assert_eq!(pow_u64(3, 41), None);
        assert_eq!(pow_u64(10, 19), Some(10_000_000_000_000_000_000));
        assert_eq!(pow_u64(10, 20), None);
        assert_eq!(pow_u64(7, 13), Some(96_889_010_407));
        assert_eq!(
            pow_u64(u32::MAX as u64, 2),
            Some(18_446_744_065_119_617_025)
        );
        assert_eq!(pow_u64(1 << 32, 2), None);
        assert_eq!(pow_u64(u64::MAX, 1), Some(u64::MAX));
        assert_eq!(pow_u64(2, 1 << 31), None);
        for e in 1..=20u32 {
            assert_eq!(pow_u64(5, e), Some(5u64.pow(e)), "5^{e}");
            assert_eq!(pow_u64(6, e), Some(6u64.pow(e)), "6^{e}");
        }
    }

    fn dec_scale(d: usize) -> Scale {
        let scale = Scale {
            value: POW10[d],
            twos: d as u32,
            fives: d as u32,
            log: WIDE_LOG2_POW10[d],
            bits: BITS_POW10[d],
            recip: WIDE_RECIP_POW10[d],
        };
        // The same as the one the functions use.
        let used = super::dec_scale(d);
        assert!(used.is_some_and(|u| u.value == scale.value && u.recip == scale.recip));
        scale
    }

    #[test]
    fn fifth_is_the_exact_division() {
        assert_eq!(fifth(0), Some(0));
        assert_eq!(fifth(5), Some(1));
        assert_eq!(fifth(4), None);
        assert_eq!(fifth(6), None);
        // The largest multiple, and the end of the range.
        assert_eq!(fifth(u64::MAX), Some(u64::MAX / 5));
        assert_eq!(fifth(u64::MAX - 1), None);
        assert_eq!(fifth(u64::MAX - 5), Some(u64::MAX / 5 - 1));
        assert_eq!(INV5.wrapping_mul(5), 1);
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..2000 {
            let x = next(&mut state);
            let x = x >> (x % 64);
            assert_eq!(fifth(x), x.is_multiple_of(5).then_some(x / 5), "{x}");
            let m = (x / 5) * 5;
            assert_eq!(fifth(m), Some(x / 5), "{m}");
        }
    }

    #[test]
    fn common_divisor_with_the_scale() {
        fn gcd(a: u64, b: u64) -> u64 {
            if b == 0 { a } else { gcd(b, a % b) }
        }
        let values = [
            0u64,
            1,
            2,
            3,
            5,
            10,
            25,
            50,
            64,
            125,
            1000,
            1024,
            3125,
            5u64.pow(12),
            1 << 40,
            10u64.pow(15),
            3 * 10u64.pow(9),
            7 * 5u64.pow(9) * 4,
            u64::MAX,
            1 << 63,
        ];
        for v in values {
            for d in 0..10usize {
                let (ten, g) = (10u64.pow(d as u32), gcd(v, 10u64.pow(d as u32)));
                assert_eq!(reduced(v, dec_scale(d)), (v / g, ten / g), "{v} D={d}");
            }
            for f in 0..=30u32 {
                let g = gcd(v, 1 << f);
                assert_eq!(reduced(v, fx_scale(f)), (v / g, (1 << f) / g), "{v} F={f}");
            }
        }
    }

    /// The exact path: one column per mode, both signs.
    #[test]
    fn exponent_is_split_into_integer_and_fraction() {
        let d = |hi, lo| U128 { hi, lo };
        // A logarithm in units of 2^-120 times an integer.
        let exponent = |l, e: u64, negate| super::exponent(l, e << 30, negate);
        // 1 * 3 = 3, and -3 = -4 + (1 - 2^-64).
        assert_eq!(exponent(d(1 << 56, 0), 3, false), (3, 0));
        assert_eq!(exponent(d(1 << 56, 0), 3, true), (-4, u64::MAX));
        // 2^-57 * 2 = 2^-56, that is 2^8 units of 2^-64; bits below 2^-64
        // are dropped.
        assert_eq!(exponent(d(0, 1 << 63), 2, false), (0, 1 << 8));
        assert_eq!(exponent(d(0, 1 << 63), 2, true), (-1, !(1 << 8)));
        assert_eq!(exponent(d(0, (1 << 56) - 1), 1, false), (0, 0));
        assert_eq!(exponent(d(3 << 55, 5 << 56), 1, false), (1, (1 << 63) + 5));
        // The largest in range, and the first out of range: by the upper
        // word, and by the carry of the lower one into it.
        assert_eq!(exponent(d(u64::MAX, u64::MAX), 1, false), (255, u64::MAX));
        assert_eq!(exponent(d(1 << 63, 0), 2, false), (256, 0));
        assert_eq!(exponent(d(1 << 63, 0), 2, true), (-257, u64::MAX));
        assert_eq!(exponent(d(u64::MAX / 3, u64::MAX), 3, false), (256, 0));
        // The carry alone, without the factor 2^30: one unit of the top
        // word.
        assert_eq!(
            super::exponent(d(u64::MAX / 3, u64::MAX), 3, false),
            (0, 1 << 42)
        );
        assert_eq!(super::exponent(d(0, 0), u64::MAX, false), (0, 0));
        assert_eq!(super::exponent(d(0, 0), u64::MAX, true), (-1, u64::MAX));
        assert_eq!(
            exponent(d(u64::MAX / 3, 0), 3, false),
            (255, 0xffff_ffff_ffff_ff00)
        );
    }

    #[test]
    fn scales_are_consistent() {
        for f in 0..=30 {
            let s = fx_scale(f);
            assert_eq!((s.value, s.twos, s.fives, s.bits), (1 << f, f, 0, f));
            assert_eq!(s.log, wide((f as u128) << 120));
            // The inverse is exact: the scaled logarithm is the logarithm.
            let d = wide(0x1234_5678_9abc_def0_0fed_cba9_8765_4321);
            assert_eq!(d.mul_shr(s.recip, 127), d);
        }
        for d in 0..=9usize {
            let s = dec_scale(d);
            assert_eq!(
                (s.value, s.twos, s.fives),
                (10u32.pow(d as u32), d as u32, d as u32)
            );
            assert_eq!(s.bits, s.value.ilog2());
        }
        assert!(super::dec_scale(10).is_none());
    }

    #[test]
    fn exact_roots() {
        // One is its own root for every index.
        for b in [2, 3, 31, 32, 33, 1 << 30, 1 << 40] {
            assert_eq!(root(1, b), Some(1), "{b}");
            assert_eq!(root(2, b), None, "{b}");
        }
        assert_eq!(root(4, 2), Some(2));
        assert_eq!(root(8, 3), Some(2));
        assert_eq!(root(9, 2), Some(3));
        assert_eq!(root(1 << 31, 31), Some(2));
        assert_eq!(root(1 << 31, 32), None);
        assert_eq!(root(1 << 30, 30), Some(2));
        assert_eq!(root(1 << 30, 15), Some(4));
        assert_eq!(root(1 << 30, 10), Some(8));
        assert_eq!(root(1 << 30, 4), None);
        // The largest square, and its neighbours.
        let big = 65_535u64 * 65_535;
        assert_eq!(root(big, 2), Some(65_535));
        assert_eq!(root(big - 1, 2), None);
        assert_eq!(root(big + 1, 2), None);
        assert_eq!(root(big, 4), None);
        assert_eq!(root(u32::MAX as u64, 2), None);
        // Fifth powers: 73^5 is the largest below 2^31.
        assert_eq!(root(73u64.pow(5), 5), Some(73));
        assert_eq!(root(73u64.pow(5) - 1, 5), None);
        assert_eq!(root(3u64.pow(20), 5), Some(81));
        assert_eq!(root(3u64.pow(20), 4), Some(243));
        assert_eq!(root(3u64.pow(20), 10), Some(9));
        assert_eq!(root(3u64.pow(20), 20), Some(3));
        assert_eq!(root(3u64.pow(20), 3), None);
        for s in 1..=1_000u64 {
            assert_eq!(root(s * s, 2), Some(s));
            assert_eq!(root(s * s + 1, 2), None);
            assert_eq!(root(s * s * s, 3), Some(s));
        }
    }

    /// The search that `root` replaced: every bit of the root from the top
    /// of the word down, kept when the power stays at or below `p`.
    fn root_by_search(p: u64, b: u64) -> Option<u64> {
        if p == 1 {
            return Some(1);
        }
        if b >= 64 {
            return None;
        }
        let power = |s: u64| s.checked_pow(b as u32);
        let mut s = 0u64;
        let mut mask = 1u64 << (63 / b);
        while mask != 0 {
            if power(s + mask).is_some_and(|v| v <= p) {
                s += mask;
            }
            mask >>= 1;
        }
        (power(s) == Some(p)).then_some(s)
    }

    fn next(state: &mut u64) -> u64 {
        // SplitMix64.
        *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// The root is the one the bit-by-bit search finds, for every index:
    /// every small radicand, every power that fits with its neighbours,
    /// and values of every magnitude and every count of trailing zeros.
    #[test]
    fn root_is_the_one_of_the_search() {
        let indices = || (2..=70u64).chain([127, 128, 1 << 30, 1 << 62, u64::MAX]);
        for p in 1..=5_000u64 {
            for b in indices() {
                assert_eq!(root(p, b), root_by_search(p, b), "{p} {b}");
            }
        }
        for b in 2..=63u64 {
            for s in (1..=3_000u64).chain([65_535, 65_536, 65_537, (1 << 32) - 1]) {
                let Some(p) = s.checked_pow(b as u32) else {
                    break;
                };
                assert_eq!(root(p, b), Some(s), "{s}^{b}");
                for near in [p - 1, p.saturating_add(1), p ^ 2, p ^ 8, p ^ (1 << 40)] {
                    if near != 0 {
                        assert_eq!(root(near, b), root_by_search(near, b), "{near} {b}");
                    }
                }
                // A power under another index.
                for other in 2..=12u64 {
                    assert_eq!(root(p, other), root_by_search(p, other), "{p} {other}");
                }
            }
        }
        let mut state = 0x1234_5678_9abc_def0u64;
        for _ in 0..200_000 {
            let (x, y) = (next(&mut state), next(&mut state));
            // A random magnitude, then random trailing zeros.
            let p = ((x >> (y % 64)) << ((y >> 8) % 24)) | ((x >> (y % 64)) == 0) as u64;
            let b = 2 + (y >> 16) % 12;
            if p != 0 {
                assert_eq!(root(p, b), root_by_search(p, b), "{p} {b}");
            }
            // A square, a fourth power and a fifth power beside it.
            let s = (x >> 32) | 1;
            assert_eq!(root(s * s, 2), Some(s));
            assert_eq!(root(s * s, 4), root_by_search(s * s, 4), "{s}");
            assert_eq!(root(s * s - 1, 2), root_by_search(s * s - 1, 2), "{s}");
            let t = (x >> 52) + 1;
            assert_eq!(root(t.pow(5), 5), Some(t));
            assert_eq!(root(t.pow(5), 10), root_by_search(t.pow(5), 10), "{t}");
        }
        // Zero is its own root.
        assert_eq!(root(0, 2), Some(0));
        assert_eq!(root(0, 64), Some(0));
    }

    /// Each step that refuses a radicand, on its own.
    #[test]
    fn root_refuses_at_each_step() {
        // The count of trailing zeros is not a multiple of the index.
        assert_eq!(root(8, 2), None);
        assert_eq!(root(1 << 62, 4), None);
        // It is, and the root takes the quotient.
        assert_eq!(root(1 << 62, 2), Some(1 << 31));
        assert_eq!(root(9 << 4, 2), Some(12));
        assert_eq!(root(27 << 6, 3), Some(12));
        // The odd part fails the test of the residue: 3, 5 and 7 modulo 8.
        assert_eq!(root(3, 2), None);
        assert_eq!(root(5 << 2, 2), None);
        assert_eq!(root(7, 2), None);
        // It passes, and is not a square: 17.
        assert_eq!(root(17, 2), None);
        assert_eq!(root(17 << 2, 2), None);
        // A square that is one modulo 16, not a fourth power: 33^2 = 1089.
        assert_eq!(root(1089, 2), Some(33));
        assert_eq!(root(1089, 4), None);
        // The second square root is not exact: 49^2 = 2401 is 7^4, and
        // 17^2 = 289 is one modulo 32 without being a fourth power.
        assert_eq!(root(2401, 4), Some(7));
        assert_eq!(root(289, 4), None);
        // An odd index has no test: the search answers.
        assert_eq!(root(3, 3), None);
        assert_eq!(root(27, 3), Some(3));
        assert_eq!(root(243, 5), Some(3));
        // Square roots, then the search: 3^10 = 243^2, and 7^6 = 343^2.
        assert_eq!(root(59_049, 10), Some(3));
        assert_eq!(root(117_649, 6), Some(7));
        // 9^2 = 81 is a square whose root is not a cube: no sixth root.
        assert_eq!(root(81, 6), None);
        assert_eq!(root(225, 10), None);
    }

    #[test]
    fn residue_of_an_even_power() {
        for v in 1..=5u32 {
            let modulus = 8u64 << (v - 1);
            for n in (1..4_096u64).step_by(2) {
                assert_eq!(is_even_power_residue(n, v), n % modulus == 1, "{n} {v}");
            }
            // Every such power of an odd integer passes.
            for s in (1..2_000u64).step_by(2) {
                let mut p = s;
                for _ in 0..v {
                    p = p.wrapping_mul(p);
                }
                assert!(is_even_power_residue(p, v), "{s} {v}");
            }
            assert!(is_even_power_residue(u64::MAX - modulus + 2, v));
            assert!(!is_even_power_residue(u64::MAX, v));
        }
    }

    #[test]
    fn root_search_finds_the_root_from_its_leading_bit() {
        for c in 2..=63u32 {
            assert_eq!(root_search(1, c), Some(1), "{c}");
            for s in (2..=200u64).chain([1_625, 65_535, 2_642_245, (1 << 32) - 1]) {
                let Some(n) = s.checked_pow(c) else {
                    break;
                };
                assert_eq!(root_search(n, c), Some(s), "{s}^{c}");
                assert_eq!(root_search(n - 1, c), None, "{s}^{c} - 1");
                assert_eq!(root_search(n.saturating_add(1), c), None, "{s}^{c} + 1");
            }
        }
        // The largest radicand, and the largest cube and fifth power.
        assert_eq!(root_search(u64::MAX, 3), None);
        assert_eq!(root_search(u64::MAX, 63), None);
        assert_eq!(root_search(2_642_245u64.pow(3), 3), Some(2_642_245));
        assert_eq!(root_search(7_131u64.pow(5), 5), Some(7_131));
        assert_eq!(root_search(7_131u64.pow(5) + 2, 5), None);
        // A root whose bits are all set, and one with its leading bit only.
        assert_eq!(root_search(127u64.pow(9), 9), Some(127));
        assert_eq!(root_search(64u64.pow(9), 9), Some(64));
    }

    /// The root of a denominator, from its exponents, is the root of the
    /// product, for every pair of exponents whose product fits.
    #[test]
    fn root_of_a_product_of_twos_and_fives() {
        assert_eq!(scale_root(0, 0, 2), Some(1));
        assert_eq!(scale_root(0, 0, u64::MAX), Some(1));
        assert_eq!(scale_root(2, 0, 2), Some(2));
        assert_eq!(scale_root(1, 0, 2), None);
        assert_eq!(scale_root(2, 1, 2), None);
        assert_eq!(scale_root(0, 2, 2), Some(5));
        assert_eq!(scale_root(4, 2, 2), Some(20));
        assert_eq!(scale_root(6, 3, 3), Some(20));
        assert_eq!(scale_root(62, 0, 62), Some(2));
        assert_eq!(scale_root(62, 0, 63), None);
        assert_eq!(scale_root(62, 0, 64), None);
        assert_eq!(scale_root(0, 18, 64), None);
        assert_eq!(scale_root(1, 0, 1 << 40), None);
        assert_eq!(scale_root(0, 1, 1 << 40), None);
        assert_eq!(scale_root(62, 0, 2), Some(1 << 31));
        assert_eq!(scale_root(0, 18, 2), Some(1_953_125));
        assert_eq!(scale_root(18, 18, 18), Some(10));
        for twos in 0..=63u32 {
            for fives in 0..=27u32 {
                let Some(q) = 5u64
                    .checked_pow(fives)
                    .and_then(|x| x.checked_mul(1 << twos))
                else {
                    continue;
                };
                for b in (2..=70u64).chain([1 << 32, u64::MAX]) {
                    assert_eq!(
                        scale_root(twos, fives, b),
                        root_by_search(q, b),
                        "2^{twos} 5^{fives} {b}"
                    );
                }
            }
        }
    }

    #[test]
    fn lowest_terms_with_the_scale() {
        fn gcd(a: u64, b: u64) -> u64 {
            if b == 0 { a } else { gcd(b, a % b) }
        }
        // 250 / 1000 = 1 / 4, 48 / 16 = 3 / 1, 3 / 1000, and 5^4 / 100 = 25 / 4:
        // the scale gives two fives only.
        assert_eq!(lowest(250, dec_scale(3)), (1, 2, 0));
        assert_eq!(lowest(48, fx_scale(4)), (3, 0, 0));
        assert_eq!(lowest(3, dec_scale(3)), (3, 3, 3));
        assert_eq!(lowest(625, dec_scale(2)), (25, 2, 0));
        assert_eq!(lowest(1 << 31, fx_scale(30)), (2, 0, 0));
        assert_eq!(lowest(u32::MAX, fx_scale(30)), (u32::MAX, 30, 0));
        let mut scales = std::vec::Vec::new();
        for f in 0..=30u32 {
            scales.push(fx_scale(f));
        }
        for d in 0..10usize {
            scales.push(dec_scale(d));
        }
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        for s in scales {
            let mut values = std::vec![1u32, 2, 5, 10, s.value, 1 << 31, u32::MAX];
            values.extend([s.value / 2, s.value / 5, s.value.saturating_mul(2)]);
            for _ in 0..200 {
                let x = next(&mut state);
                values.push((x >> 32) as u32 >> (x % 32));
                // Multiples of many twos and fives.
                values
                    .push(((x % 1000) as u32).wrapping_mul(5u32.pow((x % 14) as u32)) << (x % 13));
            }
            for a in values {
                if a == 0 {
                    continue;
                }
                let g = gcd(a as u64, s.value as u64);
                let (num, twos, fives) = lowest(a, s);
                assert_eq!(num as u64, a as u64 / g, "{a} / {}", s.value);
                assert_eq!(
                    (1u64 << twos) * 5u64.pow(fives),
                    s.value as u64 / g,
                    "{a} / {}",
                    s.value
                );
                assert_eq!(reduced(a as u64, s), (a as u64 / g, s.value as u64 / g));
            }
        }
    }

    #[test]
    fn fractional_power_fixed_cases() {
        for mode in MODES {
            for s in [
                fx_scale(0),
                fx_scale(16),
                fx_scale(30),
                dec_scale(0),
                dec_scale(4),
                dec_scale(9),
            ] {
                let one = s.value as i32;
                // x^0 = 1, zero included; 1^y = 1.
                for raw in [0, 1, one, -one, i32::MAX, i32::MIN] {
                    assert_eq!(pow(raw, 0, s, mode), Some(one));
                }
                for exp in [1, -1, 3, one / 2 + 1, i32::MAX, i32::MIN] {
                    assert_eq!(pow(one, exp, s, mode), Some(one), "{exp}");
                }
            }
            // Zero: to a positive power zero, to a negative one None.
            let s = dec_scale(2);
            assert_eq!(pow(0, 1, s, mode), Some(0));
            assert_eq!(pow(0, 150, s, mode), Some(0));
            assert_eq!(pow(0, i32::MAX, s, mode), Some(0));
            assert_eq!(pow(0, -1, s, mode), None);
            assert_eq!(pow(0, -150, s, mode), None);
            assert_eq!(pow(0, i32::MIN, s, mode), None);
            // A negative base: an integer exponent only.
            assert_eq!(pow(-400, 50, s, mode), None);
            assert_eq!(pow(-400, -50, s, mode), None);
            assert_eq!(pow(-1, 1, s, mode), None);
            assert_eq!(pow(i32::MIN, 150, s, mode), None);
            assert_eq!(pow(-400, 200, s, mode), Some(1_600));
            assert_eq!(pow(-400, 300, s, mode), Some(-6_400));
            assert_eq!(pow(-400, -100, s, mode), Some(-25));
            // The exponent 1 is an integer: x itself, of either sign.
            assert_eq!(pow(-12_345, 100, s, mode), Some(-12_345));
            assert_eq!(pow(i32::MIN, 100, s, mode), Some(i32::MIN));
        }
    }

    #[test]
    fn fractional_power_of_exact_roots_rounds_once() {
        // Dec32<2>: (raw, exponent), then Floor, Ceil, Trunc, Away, Even,
        // Up.
        let cases = [
            // 0.25^0.5 = 0.5, 4^2.5 = 32, 0.25^-1.5 = 8, 0.01^0.5 = 0.1.
            ((25, 50), [50; 6]),
            ((400, 250), [3_200; 6]),
            ((25, -150), [800; 6]),
            ((1, 50), [10; 6]),
            // 32^0.2 = 2; 1024^0.1 = 2,
            // 1024^0.3 = 8, 10.24^0.5 = 3.2.
            ((3_200, 20), [200; 6]),
            ((102_400, 10), [200; 6]),
            ((102_400, 30), [800; 6]),
            ((1_024, 50), [320; 6]),
            // 2.25^-0.5 = 2/3: 66.66...
            ((225, -50), [66, 67, 66, 67, 67, 67]),
            // 0.25^1.5 = 0.125: a tie, 12.5.
            ((25, 150), [12, 13, 12, 13, 12, 13]),
            // 0.25^2.5 = 0.03125: 3.125; 2.25^1.5 = 3.375: a tie, 337.5.
            ((25, 250), [3, 4, 3, 3, 3, 3]),
            ((225, 150), [337, 338, 337, 338, 338, 338]),
            // 6.25^0.5 = 2.5.
            ((625, 50), [250; 6]),
        ];
        let s = dec_scale(2);
        for ((raw, exp), want) in cases {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(pow(raw, exp, s, mode), Some(w), "{raw}^{exp} {mode:?}");
            }
        }
        // Fx32<4>: 0.0625^0.25 = 0.5, 0.0625^-0.75 = 8, 2.25^0.5 = 1.5,
        // 0.25^0.5 = 0.5, 2.25^-0.5 = 2/3 (10.66...), 2.25^1.5 = 3.375.
        let cases = [
            ((1, 4), [8; 6]),
            ((1, -12), [128; 6]),
            ((36, 8), [24; 6]),
            ((4, 8), [8; 6]),
            ((36, -8), [10, 11, 10, 11, 11, 11]),
            ((36, 24), [54; 6]),
            // 2.25^2.5 = 7.59375: 121.5, a tie.
            ((36, 40), [121, 122, 121, 122, 122, 122]),
        ];
        let s = fx_scale(4);
        for ((raw, exp), want) in cases {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(pow(raw, exp, s, mode), Some(w), "{raw}^{exp} {mode:?}");
            }
        }
        // Out of range on the exact path: 4^15.5 = 2^31; 4^14.5 = 2^29.
        for mode in MODES {
            assert_eq!(pow(8, 31, fx_scale(1), mode), None);
            assert_eq!(pow(8, 29, fx_scale(1), mode), Some(1 << 30));
        }
    }

    /// The documented behaviour: the square root of 1 + 2k / S lies just
    /// below S + k, closer than the error allowance in the finest formats,
    /// and `Ceil` returns the next value. Floor, Ceil, Trunc, Away, Even,
    /// Up, as offsets from one.
    #[test]
    fn square_roots_beside_one_step_outward() {
        let cases = [
            (fx_scale(30), 2, [0, 2, 0, 1, 1, 1]),
            (fx_scale(30), -2, [-2, 0, -2, -1, -1, -1]),
            (fx_scale(30), 4, [1, 3, 1, 2, 2, 2]),
            (fx_scale(28), 2, [0, 2, 0, 1, 1, 1]),
            (dec_scale(9), 2, [0, 2, 0, 1, 1, 1]),
            (dec_scale(9), -2, [-2, 0, -2, -1, -1, -1]),
            // Not in a coarser format: the correctly rounded results.
            (dec_scale(8), 2, [0, 1, 0, 1, 1, 1]),
            (fx_scale(24), 2, [0, 1, 0, 1, 1, 1]),
        ];
        for (s, k, want) in cases {
            let one = s.value as i32;
            for (mode, w) in MODES.into_iter().zip(want) {
                let got = pow(one + k, one / 2, s, mode);
                assert_eq!(got, Some(one + w), "{} {k} {mode:?}", s.value);
            }
        }
    }

    #[test]
    fn exact_path_stops_at_63_bits() {
        let s = fx_scale(0);
        let floor = Rounding::Floor;
        // Numerator 2^62: decided, and out of range. Numerator 2^63: not
        // decided.
        assert_eq!(powi_exact(1 << 31, 1, 2, false, s, floor), Some(None));
        assert_eq!(powi_exact(1 << 63, 1, 1, false, s, floor), None);
        // Denominator 3^39 < 2^63 <= 3^40 < 2^64.
        assert_eq!(powi_exact(1, 3, 39, false, s, floor), Some(Some(0)));
        assert_eq!(powi_exact(1, 3, 39, true, s, floor), Some(Some(-1)));
        assert_eq!(powi_exact(1, 3, 40, false, s, floor), None);
        assert_eq!(powi_exact(1, 3, 41, false, s, floor), None);
        // Both at once (not in lowest terms: the function does not ask).
        assert_eq!(powi_exact(3, 3, 40, false, s, floor), None);
    }

    #[test]
    fn exact_path_rounds_once() {
        let s = dec_scale(2);
        // 100 * (1/3)^1 = 33.33..., 100 * (2/3)^1 = 66.66..., 100 * (1/8) =
        // 12.5, 100 * (3/8) = 37.5: Floor, Ceil, Trunc, Away, Even, Up.
        let cases = [
            (
                1,
                3,
                1,
                [33, 34, 33, 33, 33, 33],
                [-34, -33, -33, -33, -33, -33],
            ),
            (
                2,
                3,
                1,
                [66, 67, 66, 67, 67, 67],
                [-67, -66, -66, -67, -67, -67],
            ),
            (
                1,
                2,
                3,
                [12, 13, 12, 13, 12, 13],
                [-13, -12, -12, -13, -12, -12],
            ),
            (
                3,
                8,
                1,
                [37, 38, 37, 38, 38, 38],
                [-38, -37, -37, -38, -38, -37],
            ),
            (3, 1, 2, [900; 6], [-900; 6]),
        ];
        for (u, v, e, pos, neg) in cases {
            for (i, mode) in MODES.into_iter().enumerate() {
                assert_eq!(
                    powi_exact(u, v, e, false, s, mode),
                    Some(Some(pos[i])),
                    "{u}/{v}^{e} {mode:?}"
                );
                assert_eq!(
                    powi_exact(u, v, e, true, s, mode),
                    Some(Some(neg[i])),
                    "-{u}/{v}^{e} {mode:?}"
                );
            }
        }
        let m = Rounding::Floor;
        // Too large for the format: decided, as None.
        assert_eq!(powi_exact(10, 1, 9, false, s, m), Some(None));
        assert_eq!(powi_exact(2, 1, 24, false, s, m), Some(Some(1_677_721_600)));
        assert_eq!(powi_exact(2, 1, 25, false, s, m), Some(None));
        // -2^31 is a value, 2^31 is not.
        let one = fx_scale(0);
        assert_eq!(powi_exact(2, 1, 31, true, one, m), Some(Some(i32::MIN)));
        assert_eq!(powi_exact(2, 1, 31, false, one, m), Some(None));
        // Not a fraction of two 63-bit integers: undecided.
        assert_eq!(powi_exact(3, 1, 41, false, s, m), None);
        assert_eq!(powi_exact(1, 3, 41, false, s, m), None);
        // 100 * 3^36 is above 2^63, 100 * 3^35 below.
        assert_eq!(powi_exact(3, 1, 36, false, s, m), None);
        assert_eq!(powi_exact(3, 1, 35, false, s, m), Some(None));
        assert_eq!(powi_exact(1, 2, 63, false, one, m), None); // den = 2^63
        assert_eq!(powi_exact(1, 2, 62, false, one, m), Some(Some(0)));
        // The scale is reduced against the denominator.
        assert_eq!(powi_exact(3, 2, 2, false, s, m), Some(Some(225)));
        assert_eq!(powi_exact(1, 5, 2, false, s, m), Some(Some(4)));
        assert_eq!(powi_exact(1, 10, 2, false, s, m), Some(Some(1)));
    }

    #[test]
    fn trivial_cases() {
        for mode in MODES {
            for s in [
                fx_scale(0),
                fx_scale(16),
                fx_scale(30),
                dec_scale(0),
                dec_scale(9),
            ] {
                let one = s.value as i32;
                for raw in [0, 1, -1, 7, -7, one, -one, i32::MAX, i32::MIN] {
                    assert_eq!(powi(raw, 0, s, mode), Some(one), "x^0");
                    assert_eq!(powi(raw, 1, s, mode), Some(raw), "x^1");
                }
                for n in [1, 2, 3, 1000, i32::MAX] {
                    assert_eq!(powi(0, n, s, mode), Some(0), "0^n");
                    assert_eq!(powi(0, -n, s, mode), None, "0^-n");
                    assert_eq!(powi(one, n, s, mode), Some(one), "1^n");
                    assert_eq!(powi(one, -n, s, mode), Some(one), "1^-n");
                    let sign = if n % 2 == 1 { -one } else { one };
                    assert_eq!(powi(-one, n, s, mode), Some(sign), "(-1)^n");
                    assert_eq!(powi(-one, -n, s, mode), Some(sign), "(-1)^-n");
                }
                assert_eq!(powi(0, i32::MIN, s, mode), None);
                assert_eq!(powi(one, i32::MIN, s, mode), Some(one));
                assert_eq!(powi(-one, i32::MIN, s, mode), Some(one));
            }
        }
    }

    /// Documented behaviour: `(1 + k/S)^n` is `S + nk + n(n-1)k^2/(2S)`
    /// steps, closer to an integer than the allowance for small `n` and
    /// `k` in the three finest formats, once the exact path no longer
    /// applies. `Floor` and `Trunc` then return one step less than the best
    /// lower bound; `Ceil` and the nearest modes are not affected. The
    /// table is complete for `|k| <= 3` and `|n| <= 12`.
    #[test]
    fn small_powers_beside_one_step_outward_in_the_finest_formats() {
        use Rounding::*;
        // (scale, k, the exponents for which Floor is one step low)
        let table: [(Scale, i32, &[i32]); 20] = [
            (fx_scale(30), 1, &[-3, -2, 3, 4, 5, 6]),
            (fx_scale(30), 2, &[3]),
            (fx_scale(30), 3, &[]),
            (fx_scale(30), -1, &[-5, -4, -3, -2, 3, 4]),
            (fx_scale(30), -2, &[-2]),
            (fx_scale(30), -3, &[]),
            (fx_scale(29), 1, &[3]),
            (fx_scale(29), 2, &[]),
            (fx_scale(29), -1, &[-2]),
            (fx_scale(29), -2, &[]),
            (fx_scale(28), 1, &[]),
            (fx_scale(28), -1, &[]),
            (dec_scale(9), 1, &[-3, -2, 3, 4, 5]),
            (dec_scale(9), 2, &[3]),
            (dec_scale(9), 3, &[]),
            (dec_scale(9), -1, &[-4, -3, -2, 3, 4]),
            (dec_scale(9), -2, &[-2]),
            (dec_scale(9), -3, &[]),
            (dec_scale(8), 1, &[]),
            (dec_scale(8), -1, &[]),
        ];
        for (s, k, low) in table {
            let one = s.value as i32;
            for n in (-12..=12).filter(|&n| n != 0 && n != 1) {
                // The true value is just above the integer `best`.
                let best = one + n * k;
                let step = low.contains(&n) as i32;
                let what = std::format!("({one} {k:+})^{n}");
                assert_eq!(powi(one + k, n, s, Floor), Some(best - step), "{what}");
                assert_eq!(powi(one + k, n, s, Trunc), Some(best - step), "{what}");
                assert_eq!(powi(one + k, n, s, Ceil), Some(best + 1), "{what}");
                assert_eq!(powi(one + k, n, s, NearestTiesEven), Some(best), "{what}");
            }
        }
    }
}
