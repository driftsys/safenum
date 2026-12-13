//! Logarithms in base 2, e and 10 on the 64-bit types: the method of
//! `log.rs` on integers twice as wide. The base-2 logarithm of the raw
//! integer from two tables and a polynomial, the scale removed by a
//! subtraction, and one product by a constant that changes the base and
//! applies the scale of the result. See `docs/math/wide-log.md` for the
//! derivation of the bound.

use crate::Rounding;
use crate::convert::at;
use crate::int128::fit_i64;
use crate::wide::U128;

/// The value `hi * 2^64 + lo`.
const fn w(hi: u64, lo: u64) -> U128 {
    U128 { hi, lo }
}

const ZERO: U128 = w(0, 0);

/// `ceil(2^16 / (1 + i / 32))` for `i` in `0..32`.
pub(crate) const LOG2_INV1: [u32; 32] = [
    65536, 63551, 61681, 59919, 58255, 56680, 55189, 53774, 52429, 51151, 49933, 48771, 47663,
    46604, 45591, 44621, 43691, 42800, 41944, 41121, 40330, 39569, 38837, 38131, 37450, 36793,
    36158, 35545, 34953, 34380, 33826, 33289,
];

/// `round(-log2(LOG2_INV1[i] / 2^16) * 2^126)`.
pub(crate) const LOG2_TABLE1: [U128; 32] = [
    w(0x0000000000000000, 0x0000000000000000),
    w(0x02d700fc688afcd0, 0xcdfcdd1698c57b93),
    w(0x0598f7f96099a54b, 0x517581f1e60cd2eb),
    w(0x084606c3e0d70f16, 0xd82688b37edb1301),
    w(0x0adfbc52a761ac39, 0xf7c0d190cee021f7),
    w(0x0d67980195f3c6e6, 0x7bd7f22cb296bfad),
    w(0x0fddb4ccde0bf00a, 0x6335e137bcf38039),
    w(0x1243a590d2b726dd, 0x7a3a75175baf2833),
    w(0x149a6136889907ec, 0xd474834bf42b80a0),
    w(0x16e1b1462592291a, 0x00f401a5021d986f),
    w(0x191b586ee3c6f60f, 0xe7362ede9647bdfd),
    w(0x1b47e9148fa185d7, 0x29b3b93b564d51a2),
    w(0x1d671a2b1275ba7a, 0x391f2dd03b327071),
    w(0x1f7a349e747d3738, 0x40ecc8901c8ffd44),
    w(0x2181a7e771253a0c, 0x392fcea9d4672b21),
    w(0x237dfd404a7fbe76, 0xc003767cb9e9684f),
    w(0x256fd863fbb5eabb, 0xa1cb208e55bbf380),
    w(0x2756dd75fbc321ef, 0x983913be2ba2a90f),
    w(0x2934661855b76a52, 0x952c7feabd0f8b86),
    w(0x2b08cd7ab7f09a95, 0x9a01d1be31d99f78),
    w(0x2cd3ea074a8f1488, 0xe8ff136e70dc799a),
    w(0x2e96313f508ff63a, 0x4e659ec643483e9d),
    w(0x304f8ef181c0c12a, 0xa70b0055773e8f4a),
    w(0x3201333f85ab0c16, 0x9576658a45816501),
    w(0x33ab297b5ba1bb22, 0xcd86d2d526a93efe),
    w(0x354d8489171cd745, 0x3abdce5b019f36ae),
    w(0x36e9067ec5cbedc7, 0x0f6be8b0b71b81b0),
    w(0x387d309dc8e299d0, 0x7d15fd83ecded044),
    w(0x3a0a2e0ff5879550, 0x58ea040d9aed11cf),
    w(0x3b90e28c29614126, 0xf630be3451cbd7f6),
    w(0x3d10e047cfaaf21d, 0x43542b334672041f),
    w(0x3e8b2265db95bb85, 0x51a6fb2798653c77),
];

/// `ceil(2^16 / (1 + j / 2048))` for `j` in `0..=64`.
pub(crate) const LOG2_INV2: [u32; 65] = [
    65536, 65505, 65473, 65441, 65409, 65377, 65345, 65313, 65281, 65250, 65218, 65186, 65155,
    65123, 65092, 65060, 65028, 64997, 64966, 64934, 64903, 64871, 64840, 64809, 64777, 64746,
    64715, 64684, 64653, 64621, 64590, 64559, 64528, 64497, 64466, 64435, 64404, 64374, 64343,
    64312, 64281, 64250, 64220, 64189, 64158, 64127, 64097, 64066, 64036, 64005, 63975, 63944,
    63914, 63883, 63853, 63823, 63792, 63762, 63732, 63701, 63671, 63641, 63611, 63581, 63551,
];

/// `round(-log2(LOG2_INV2[j] / 2^16) * 2^126)`.
pub(crate) const LOG2_TABLE2: [U128; 65] = [
    w(0x0000000000000000, 0x0000000000000000),
    w(0x000b2efbf0c1fac0, 0x2cb795b8d12ab465),
    w(0x0016bbbe7eea20e2, 0x74303bced94d527e),
    w(0x002249f3179641b2, 0x4eaae9026e20e293),
    w(0x002dd99a17712c9b, 0x1e8df7774b08fe47),
    w(0x00396ab3db48848a, 0x62b326e16193cb29),
    w(0x0044fd40c00cd165, 0x6706b91c3b0b9e05),
    w(0x0050914122d19189, 0xe78f0aa014b31922),
    w(0x005c26b560cd4b59, 0xae1a26af3eebd97a),
    w(0x006760e0f05c669e, 0xbd940b90a21cbd69),
    w(0x0072f93256db16ac, 0x082f7c5fad6faef7),
    w(0x007e92f8ae19aac1, 0xb15d0bce2ede6776),
    w(0x0089d154cf2d715f, 0xf4a3c17f63987faf),
    w(0x00956dfa72866fc5, 0x7d80829e9f3957a5),
    w(0x00a0af1f95bc2cea, 0xfc0bf97d4a892a9d),
    w(0x00ac4ea5f1a5f0bb, 0x1af73290ed3a7d28),
    w(0x00b7efa30e9727bf, 0x11b67dbdd7f03d17),
    w(0x00c334fdfa93af99, 0x77398102dcf0bdc6),
    w(0x00ce7bb947d65bc1, 0x832dd71b2f58cfe1),
    w(0x00da21055e82bf35, 0xae3a2efeeecdd9b0),
    w(0x00e56a8dd5bff558, 0x0f771b1151eb267b),
    w(0x00f112bef0bfd79b, 0x0a69e60998a9489d),
    w(0x00fc5f15f6a66502, 0x4afe9096be9e8f7d),
    w(0x0107accf133582bb, 0xb9a55091f64b46e8),
    w(0x0113595480fc7990, 0xd7e0e057ab1a334b),
    w(0x011ea9de4255f4c9, 0x2bf40935f0697735),
    w(0x0129fbcb21bdccec, 0xc343d61c99079d46),
    w(0x01354f1b7651f31f, 0x565041b9f601ee9b),
    w(0x0140a3cf97506b14, 0x4606c823a4739407),
    w(0x014c578b7aaa07bb, 0x7cfb1c78bcea7e9c),
    w(0x0157af13bc060db6, 0xbb14dcc858532e16),
    w(0x01630800d31b98a5, 0xad7f1d7c7952fdaf),
    w(0x016e625317aa9f87, 0x322b0a6dbe8c54e7),
    w(0x0179be0ae1937b8f, 0xafcb3d4924639171),
    w(0x01851b2888d6f81a, 0x530e0180586d7b97),
    w(0x019079ac659662a4, 0x1c861926b73831ea),
    w(0x019bd996d0139ad0, 0xc68345b56115f38d),
    w(0x01a6dce8283eb8e7, 0xa14cc1e1c1861e94),
    w(0x01b23f951f735048, 0xb4b9e0864cbc0b12),
    w(0x01bda3a9ab12df21, 0xe08e531a642fb1ed),
    w(0x01c9092623e11f5a, 0x8e263db99b63e59f),
    w(0x01d4700ae2c2ad27, 0xf915266fcb0f5f62),
    w(0x01df7a1e938d40bb, 0x26fa2e695b16e12b),
    w(0x01eae3c94379414b, 0x48a8cb4b9f4a880c),
    w(0x01f64edd420a88e1, 0xc144146cd0164ccf),
    w(0x0201bb5ae8a8cde6, 0xdcaf35200402b6d9),
    w(0x020ccada99add686, 0xc4e65a752244376f),
    w(0x02183a20eb5e8f62, 0x8161ab4e976bbafa),
    w(0x02234c52f24ec92e, 0x6bea1b6b1d70ef2a),
    w(0x022ebe634abdad04, 0x58974ba320bfb786),
    w(0x0239d348f888d300, 0x19efc792abd70cd3),
    w(0x02454824b46040ee, 0x696195d0e3c2a6fd),
    w(0x02505fbf5aecf770, 0x52c5c6b72279294b),
    w(0x025bd767d7d6ef80, 0x4d76893f0d771e21),
    w(0x0266f1b8ca03b5ac, 0xfb971423e910520a),
    w(0x02720d5fadb9bb11, 0xa50d2c5edd681948),
    w(0x027d8937f84ef561, 0x970700433ed553a0),
    w(0x0288a79722fa70c2, 0x10b2a5a5aea28729),
    w(0x0293c74d393a04af, 0xbabbb27fb626a82c),
    w(0x029f47586139235d, 0x6bd1bf5d07c21db9),
    w(0x02aa69c8bbf07283, 0x69aa58d630d6269a),
    w(0x02b58d90fd595ac9, 0x5b6ec9a98a9dff5d),
    w(0x02c0b2b17879590b, 0xd9fb968bdb4aa977),
    w(0x02cbd92a8073fe04, 0x0b65226c6f3a6182),
    w(0x02d700fc688afcd0, 0xcdfcdd1698c57b93),
];

/// `round(2^126 / (n ln 2))` for `n` in `1..=4`: the magnitudes of the first
/// Taylor coefficients of `log2(1 + r)`, whose signs alternate.
const LOG2_HEAD: [U128; 4] = [
    w(0x5c551d94ae0bf85d, 0xdf43ff68348e9f44),
    w(0x2e2a8eca5705fc2e, 0xefa1ffb41a474fa2),
    w(0x1ec709dc3a03fd74, 0x9fc15522bc2f8a6c),
    w(0x171547652b82fe17, 0x77d0ffda0d23a7d1),
];

/// `round(2^62 / (n ln 2))` for `n` in `5..=8`: the next four.
const LOG2_TAIL: [u64; 4] = [
    0x12776c50ef9bfe79,
    0x0f6384ee1d01feba,
    0x0d30bb153d6f6ca0,
    0x0b8aa3b295c17f0c,
];

/// `round(d * log2(10) * 2^120)` for `d` in `0..=18`.
const LOG2_POW10: [U128; 19] = [
    w(0x0000000000000000, 0x0000000000000000),
    w(0x035269e12f346e2b, 0xf924afdbfd36bf6d),
    w(0x06a4d3c25e68dc57, 0xf2495fb7fa6d7eda),
    w(0x09f73da38d9d4a83, 0xeb6e0f93f7a43e48),
    w(0x0d49a784bcd1b8af, 0xe492bf6ff4dafdb5),
    w(0x109c1165ec0626db, 0xddb76f4bf211bd22),
    w(0x13ee7b471b3a9507, 0xd6dc1f27ef487c8f),
    w(0x1740e5284a6f0333, 0xd000cf03ec7f3bfc),
    w(0x1a934f0979a3715f, 0xc9257edfe9b5fb6a),
    w(0x1de5b8eaa8d7df8b, 0xc24a2ebbe6ecbad7),
    w(0x213822cbd80c4db7, 0xbb6ede97e4237a44),
    w(0x248a8cad0740bbe3, 0xb4938e73e15a39b1),
    w(0x27dcf68e36752a0f, 0xadb83e4fde90f91e),
    w(0x2b2f606f65a9983b, 0xa6dcee2bdbc7b88c),
    w(0x2e81ca5094de0667, 0xa0019e07d8fe77f9),
    w(0x31d43431c4127493, 0x99264de3d6353766),
    w(0x35269e12f346e2bf, 0x924afdbfd36bf6d3),
    w(0x387907f4227b50eb, 0x8b6fad9bd0a2b640),
    w(0x3bcb71d551afbf17, 0x84945d77cdd975ae),
];

/// `10^d` for `d` in `0..=18`, as `(mantissa, shift)`: the value is
/// `mantissa / 2^shift`, with `mantissa` in `[2^127, 2^128)` rounded to
/// nearest.
const POW10_SCALE: [(U128, u32); 19] = [
    (w(0x8000000000000000, 0x0000000000000000), 127),
    (w(0xa000000000000000, 0x0000000000000000), 124),
    (w(0xc800000000000000, 0x0000000000000000), 121),
    (w(0xfa00000000000000, 0x0000000000000000), 118),
    (w(0x9c40000000000000, 0x0000000000000000), 114),
    (w(0xc350000000000000, 0x0000000000000000), 111),
    (w(0xf424000000000000, 0x0000000000000000), 108),
    (w(0x9896800000000000, 0x0000000000000000), 104),
    (w(0xbebc200000000000, 0x0000000000000000), 101),
    (w(0xee6b280000000000, 0x0000000000000000), 98),
    (w(0x9502f90000000000, 0x0000000000000000), 94),
    (w(0xba43b74000000000, 0x0000000000000000), 91),
    (w(0xe8d4a51000000000, 0x0000000000000000), 88),
    (w(0x9184e72a00000000, 0x0000000000000000), 84),
    (w(0xb5e620f480000000, 0x0000000000000000), 81),
    (w(0xe35fa931a0000000, 0x0000000000000000), 78),
    (w(0x8e1bc9bf04000000, 0x0000000000000000), 74),
    (w(0xb1a2bc2ec5000000, 0x0000000000000000), 71),
    (w(0xde0b6b3a76400000, 0x0000000000000000), 68),
];

/// `ln(2) * 10^d` for `d` in `0..=18`, as `(mantissa, shift)`: the value is
/// `mantissa / 2^shift`, with `mantissa` in `[2^127, 2^128)` rounded to
/// nearest.
const LN_2_POW10: [(U128, u32); 19] = [
    (w(0xb17217f7d1cf79ab, 0xc9e3b39803f2f6af), 128),
    (w(0xddce9df5c6435816, 0xbc5ca07e04efb45b), 125),
    (w(0x8aa122b99bea170e, 0x35b9e44ec315d0b9), 121),
    (w(0xad496b6802e49cd1, 0xc3285d6273db44e7), 118),
    (w(0xd89bc642039dc406, 0x33f274bb10d21621), 115),
    (w(0x87615be942429a83, 0xe07788f4ea834dd5), 111),
    (w(0xa939b2e392d34124, 0xd8956b322524214a), 108),
    (w(0xd3881f9c7788116e, 0x0ebac5feae6d299c), 105),
    (w(0x843513c1cab50ae4, 0xc934bbbf2d043a02), 101),
    (w(0xa54258b23d624d9d, 0xfb81eaaef8454882), 98),
    (w(0xce92eedeccbae105, 0x7a62655ab6569aa3), 95),
    (w(0x811bd54b3ff4cca3, 0x6c7d7f58b1f620a6), 91),
    (w(0xa162ca9e0ff1ffcc, 0x479cdf2ede73a8cf), 88),
    (w(0xc9bb7d4593ee7fbf, 0x598416fa96109303), 85),
    (w(0xfc2a5c96f8ea1faf, 0x2fe51cb93b94b7c3), 82),
    (w(0x9d9a79de5b9253cd, 0x7def31f3c53cf2da), 78),
    (w(0xc5011855f276e8c0, 0xdd6afe70b68c2f91), 75),
    (w(0xf6415e6b6f14a2f1, 0x14c5be0ce42f3b75), 72),
    (w(0x99e8db03256ce5d6, 0xacfb96c80e9d8529), 68),
];

/// `log10(2) * 10^d` for `d` in `0..=18`, as `(mantissa, shift)`: the value is
/// `mantissa / 2^shift`, with `mantissa` in `[2^127, 2^128)` rounded to
/// nearest.
const LOG10_2_POW10: [(U128, u32); 19] = [
    (w(0x9a209a84fbcff798, 0x8f8959ac0b7c9178), 129),
    (w(0xc0a8c1263ac3f57e, 0xb36bb0170e5bb5d6), 126),
    (w(0xf0d2f16fc974f2de, 0x60469c1cd1f2a34c), 123),
    (w(0x9683d6e5dde917ca, 0xfc2c21920337a60f), 119),
    (w(0xbc24cc9f55635dbd, 0xbb3729f684058f93), 116),
    (w(0xeb2dffc72abc352d, 0x2a04f4742506f378), 113),
    (w(0x92fcbfdc7ab5a13c, 0x3a4318c89724582b), 109),
    (w(0xb7bbefd39963098b, 0x48d3defabced6e36), 106),
    (w(0xe5aaebc87fbbcbee, 0x1b08d6b96c28c9c3), 103),
    (w(0x8f8ad35d4fd55f74, 0xd0e58633e3997e1a), 99),
    (w(0xb36d8834a3cab752, 0x051ee7c0dc7fdda0), 96),
    (w(0xe048ea41ccbd6526, 0x8666a1b1139fd509), 93),
    (w(0x8c2d92691ff65f38, 0x1400250eac43e525), 89),
    (w(0xaf38f70367f3f706, 0x19002e525754de6f), 86),
    (w(0xdb0734c441f0f4c7, 0x9f4039e6ed2a160a), 83),
    (w(0x88e480faa93698fc, 0xc3882430543a4dc6), 79),
    (w(0xab1da13953843f3b, 0xf46a2d3c6948e138), 76),
    (w(0xd5e50987a8654f0a, 0xf184b88b839b1986), 73),
    (w(0x85af25f4c93f5166, 0xd6f2f3573240eff4), 69),
];

/// `10^n` for `n` in `0..=18`.
const POW10: [u64; 19] = [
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
    10_000_000_000,
    100_000_000_000,
    1_000_000_000_000,
    10_000_000_000_000,
    100_000_000_000_000,
    1_000_000_000_000_000,
    10_000_000_000_000_000,
    100_000_000_000_000_000,
    1_000_000_000_000_000_000,
];

/// Bound on the error of the wide value handed to the final rounding, in
/// its own units. Derived: below 2^19 units of 2^-120 for the logarithm,
/// one half for the offset, and four for the product by the constant; the
/// bound is about twice that.
const LOG_ERR: U128 = w(0, 1 << 20);

/// `log2(a) * 2^120` for `a` in `1..2^63`: within 2^19 of the true value,
/// and exact when `a` is a power of two. The early returns are
/// unreachable: every index is in range.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "a is below 2^63: e <= 62; p is below 2^80, so its high limb is below 2^16 and the product by d, below 2^17, fits; j is at most 64 by the choice of the first table; each difference of the series is a coefficient less a product at least 2000 times smaller; n > 0 in each loop"
)]
pub(crate) const fn log2_int(a: u64) -> U128 {
    // a = 2^e * m with m in [1, 2).
    // `a | 1` has the leading bit of `a` and is visibly not zero.
    let e = (a | 1).ilog2();
    if a.is_power_of_two() {
        return w((e as u64) << 56, 0);
    }
    // m * 2^62, and the five bits after its leading one.
    let m = a << (62 - e);
    let i = ((m >> 57) & 31) as usize;
    let (Some(c), Some(t1)) = (at(&LOG2_INV1, i), at(&LOG2_TABLE1, i)) else {
        return ZERO;
    };
    // m * c = (1 + r1) * 2^78, exactly, with 0 <= r1 < 1/32 + 2^-15.
    let p = U128::mul(m, c as u64);
    // The eleven bits after the leading one of 1 + r1, then one more
    // exact product: p * d = (1 + r) * 2^94, with 0 <= r < 2^-10.9.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "p is below 2^80: the difference is below 2^13"
    )]
    let j = (p.shr(67).lo - (1 << 11)) as usize;
    let (Some(d), Some(t2)) = (at(&LOG2_INV2, j), at(&LOG2_TABLE2, j)) else {
        return ZERO;
    };
    let x = w(p.hi * d as u64, 0).add(U128::mul(p.lo, d as u64));
    // r as a fraction of 2^128: the shift is modulo 2^128, and drops the
    // leading one of 1 + r.
    let r = x.shl(34);
    // log2(1 + r) = r * (q1 - r * (q2 - r * (q3 - ...))), by Horner's
    // rule. The terms of degree 5 to 8 are below 2^-54 together: their
    // factor is computed on 64 bits, in units of 2^-62.
    let mut q = 0u64;
    let mut n = LOG2_TAIL.len();
    while n > 0 {
        n -= 1;
        let Some(c) = at(&LOG2_TAIL, n) else {
            return ZERO;
        };
        q = c - U128::mul(q, r.hi).hi;
    }
    // The same factor in units of 2^-126, then the terms of degree 4 to 1.
    let mut h = w(q, 0);
    let mut n = LOG2_HEAD.len();
    while n > 0 {
        n -= 1;
        let Some(c) = at(&LOG2_HEAD, n) else {
            return ZERO;
        };
        h = c.sub(h.mul_high(r));
    }
    // log2(m) in units of 2^-126: three terms that are not negative, and a
    // sum below one.
    let frac = t1.add(t2).add(h.mul_high(r));
    w((e as u64) << 56, 0).add(frac.shr(6))
}

/// `(log2(a) - off) * mant / 2^shift` rounded per `mode`: the result of a
/// logarithm in steps of its format. Faithful: the directed modes round
/// the lower or the upper end of the error interval. `None` if the result
/// does not fit.
const fn log_scaled(a: u64, off: U128, mant: U128, shift: u32, mode: Rounding) -> Option<i64> {
    log_round(log2_int(a), off, mant, shift, mode)
}

/// `(log - off) * mant / 2^128` as a sign (`true` for negative) and a
/// magnitude, less at most 3: the product without its low 128 bits.
const fn log_wide(log: U128, off: U128, mant: U128) -> (bool, U128) {
    let neg = log.lt(off);
    let mag = if neg { off.sub(log) } else { log.sub(off) };
    (neg, mag.mul_high(mant))
}

/// The scaling and the rounding of `log_scaled`, for a logarithm `log` and
/// an offset in units of 2^-120, both below 2^127. `shift` is in
/// `65..=129`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the shift is at least 65, a bound of the tables less the F of an Fx64"
)]
pub(crate) const fn log_round(
    log: U128,
    off: U128,
    mant: U128,
    shift: u32,
    mode: Rounding,
) -> Option<i64> {
    // The result is wide / 2^n.
    let (neg, wide) = log_wide(log, off, mant);
    let err = LOG_ERR;
    let n = shift - 8;
    // The lower end of the interval, as a sign and a magnitude. (An
    // interval that contains zero cannot arise from the six entry points:
    // away from the exact points the magnitude is far above the allowance.
    // The cases are kept so that this function is right on its own.)
    let low = if neg {
        (true, wide.add(err))
    } else if wide.lt(err) {
        (true, err.sub(wide))
    } else {
        (false, wide.sub(err))
    };
    let high = if !neg {
        (false, wide.add(err))
    } else if wide.lt(err) {
        (false, err.sub(wide))
    } else {
        (true, wide.sub(err))
    };
    let (neg, mag) = match mode {
        // Down: a negative value by raising its magnitude.
        Rounding::Floor => (
            low.0,
            low.1.shr_round(
                n,
                if low.0 {
                    Rounding::Ceil
                } else {
                    Rounding::Floor
                },
            ),
        ),
        Rounding::Ceil => (
            high.0,
            high.1.shr_round(
                n,
                if high.0 {
                    Rounding::Floor
                } else {
                    Rounding::Ceil
                },
            ),
        ),
        // Towards zero: the end of the interval nearer to zero, or zero
        // when the interval contains it.
        Rounding::Trunc => {
            if wide.lt(err) {
                (false, ZERO)
            } else {
                (neg, wide.sub(err).shr_round(n, Rounding::Floor))
            }
        }
        // A tie of a negative value towards +infinity lowers the magnitude:
        // half-down of w is half-up of w - 1 (w is not zero here).
        Rounding::NearestTiesUp if neg => (
            neg,
            wide.sub(U128::ONE).shr_round(n, Rounding::NearestTiesAway),
        ),
        _ => (neg, wide.shr_round(n, mode)),
    };
    if mag.hi != 0 {
        return None;
    }
    if neg {
        0i64.checked_sub_unsigned(mag.lo)
    } else {
        0i64.checked_add_unsigned(mag.lo)
    }
}

/// `k` when `v = 10^k`.
///
/// `10^k = 2^k * 5^k` with `5^k` odd: `k` can only be the count of trailing
/// zeros of `v`, which the table then confirms. No division: on a 32-bit
/// target `ilog10` of a `u64` calls the software division.
#[inline(always)]
const fn power_of_ten(v: u64) -> Option<u32> {
    let k = v.trailing_zeros();
    match at(&POW10, k as usize) {
        Some(p) if p == v => Some(k),
        _ => None,
    }
}

/// [`power_of_ten`] as a call, for the binary format: it asks only for an
/// integer, and inlining the test there lengthens every other call.
#[inline(never)]
const fn integer_power_of_ten(v: u64) -> Option<u32> {
    power_of_ten(v)
}

/// The offset `f` of a binary format, in units of 2^-120.
const fn bits(f: u32) -> U128 {
    w((f as u64) << 56, 0)
}

/// `log2(x)` for `x = raw / 2^f`, as a raw value of the same format.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the count of zeros and f are at most 63: the product is below 2^69 in an i128; the constant shift is 127 and f <= 62"
)]
pub(crate) const fn fx_log2(raw: i64, f: u32, mode: Rounding) -> Option<i64> {
    if raw <= 0 {
        return None;
    }
    let a = raw.unsigned_abs();
    if a.is_power_of_two() {
        // 2^(e - f): the integer e - f.
        // The exponent of a power of two is its count of trailing zeros.
        return fit_i64((a.trailing_zeros() as i128 - f as i128) * (1 << f));
    }
    let (mant, shift) = POW10_SCALE[0];
    log_scaled(a, bits(f), mant, shift - f, mode)
}

/// `ln(x)` for `x = raw / 2^f`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the constant shift is 128 and f, the F of an Fx64, is at most 62"
)]
pub(crate) const fn fx_ln(raw: i64, f: u32, mode: Rounding) -> Option<i64> {
    if raw <= 0 {
        return None;
    }
    if raw == 1 << f {
        return Some(0);
    }
    let (mant, shift) = LN_2_POW10[0];
    log_scaled(raw.unsigned_abs(), bits(f), mant, shift - f, mode)
}

/// `log10(x)` for `x = raw / 2^f`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "f is the F of an Fx64, at most 62: 2^f - 1 fits an i64; k <= 18, so k * 2^f is below 2^67 in an i128; the constant shift is 129"
)]
pub(crate) const fn fx_log10(raw: i64, f: u32, mode: Rounding) -> Option<i64> {
    if raw <= 0 {
        return None;
    }
    if raw & ((1 << f) - 1) == 0 {
        // An integer: exact when it is a power of ten.
        if let Some(k) = integer_power_of_ten((raw >> f).unsigned_abs()) {
            return fit_i64((k as i128) << f);
        }
    }
    let (mant, shift) = LOG10_2_POW10[0];
    log_scaled(raw.unsigned_abs(), bits(f), mant, shift - f, mode)
}

/// `k` when `a = 2^k * 10^d`, with `k` from -d to 63 - d: the sign and the
/// magnitude of `k`. `scale` is `10^d`, with `d <= 18`. `None` for zero.
///
/// `10^d = 2^d * 5^d` with `5^d` odd, so `a = 2^k * 10^d` has `d + k`
/// trailing zeros: `k` can only be that count less `d`, and one shift and
/// one comparison confirm it. No division.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "each difference is taken in the branch where it is not negative"
)]
const fn power_of_two_times(a: u64, scale: u64, d: u32) -> Option<(bool, u32)> {
    let zeros = a.trailing_zeros();
    if zeros >= d {
        // Upward: a / 2^k = 10^d, the shift being exact. A shift of 64 or
        // more is that of zero, which is no power.
        let k = zeros - d;
        match a.checked_shr(k) {
            Some(q) if q == scale => Some((false, k)),
            _ => None,
        }
    } else {
        // Downward: a = 10^d / 2^k, exact since k <= d.
        let k = d - zeros;
        match scale.checked_shr(k) {
            Some(q) if q == a => Some((true, k)),
            _ => None,
        }
    }
}

/// `log2(x)` for `x = raw / 10^d`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the count of zeros is at most 63 and the scale at most 10^18: the product is below 2^66 in an i128"
)]
pub(crate) const fn dec_log2(raw: i64, d: usize, mode: Rounding) -> Option<i64> {
    let (Some(scale), Some(off), Some((mant, shift))) =
        (at(&POW10, d), at(&LOG2_POW10, d), at(&POW10_SCALE, d))
    else {
        return None;
    };
    if raw <= 0 {
        return None;
    }
    let a = raw.unsigned_abs();
    // x = 2^k: exact. Upward, raw = 2^k * 10^d; downward, raw * 2^k =
    // 10^d (then k <= d, since 2^k divides 10^d).
    #[expect(
        clippy::cast_possible_truncation,
        reason = "d <= 18, an index of POW10"
    )]
    if let Some((negative, k)) = power_of_two_times(a, scale, d as u32) {
        let whole = k as i128 * scale as i128;
        return fit_i64(if negative { -whole } else { whole });
    }
    log_scaled(a, off, mant, shift, mode)
}

/// `ln(x)` for `x = raw / 10^d`.
pub(crate) const fn dec_ln(raw: i64, d: usize, mode: Rounding) -> Option<i64> {
    let (Some(scale), Some(off), Some((mant, shift))) =
        (at(&POW10, d), at(&LOG2_POW10, d), at(&LN_2_POW10, d))
    else {
        return None;
    };
    if raw <= 0 {
        return None;
    }
    if raw.unsigned_abs() == scale {
        return Some(0);
    }
    log_scaled(raw.unsigned_abs(), off, mant, shift, mode)
}

/// `log10(x)` for `x = raw / 10^d`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "k and d are at most 18 and the scale at most 10^18: the product is within 2^65 in an i128"
)]
pub(crate) const fn dec_log10(raw: i64, d: usize, mode: Rounding) -> Option<i64> {
    let (Some(scale), Some(off), Some((mant, shift))) =
        (at(&POW10, d), at(&LOG2_POW10, d), at(&LOG10_2_POW10, d))
    else {
        return None;
    };
    if raw <= 0 {
        return None;
    }
    // raw = 10^k: the integer k - d.
    if let Some(k) = power_of_ten(raw.unsigned_abs()) {
        // k and d are at most 18.
        return fit_i64((k as i128 - d as i128) * scale as i128);
    }
    log_scaled(raw.unsigned_abs(), off, mant, shift, mode)
}

#[cfg(test)]
#[allow(
    clippy::indexing_slicing,
    reason = "test code: an index out of range fails the test"
)]
mod tests {
    use super::*;

    /// The power-of-ten test against `ilog10`, at every power, beside each
    /// one, and on values with the same trailing zeros as a power.
    #[test]
    fn power_of_ten_is_the_logarithm() {
        let by_division = |v: u64| match v.checked_ilog10() {
            Some(k) if 10u64.pow(k) == v => Some(k),
            _ => None,
        };
        assert_eq!(power_of_ten(0), None);
        assert_eq!(power_of_ten(1), Some(0));
        assert_eq!(power_of_ten(10), Some(1));
        assert_eq!(power_of_ten(1_000_000_000_000_000_000), Some(18));
        assert_eq!(power_of_ten(u64::MAX), None);
        assert_eq!(power_of_ten(1 << 63), None);
        for k in 0..19u32 {
            let p = 10u64.pow(k);
            assert_eq!(power_of_ten(p), Some(k), "10^{k}");
            // The same trailing zeros, another odd part; and the neighbours.
            for v in [
                p - 1,
                p + 1,
                p * 3,
                p / 5 * 2,
                p << 1,
                p >> 1,
                1 << k,
                3 << k,
            ] {
                assert_eq!(power_of_ten(v), by_division(v), "{v}");
            }
        }
    }

    /// The test for `2^k * 10^d` against the two exact divisions it
    /// replaces, at every power of two in range and beside each one.
    #[test]
    fn power_of_two_times_is_the_exact_division() {
        let by_division = |a: u64, scale: u64| {
            if a.is_multiple_of(scale) {
                let q = a / scale;
                q.is_power_of_two().then(|| (false, q.trailing_zeros()))
            } else if scale.is_multiple_of(a) {
                let q = scale / a;
                q.is_power_of_two().then(|| (true, q.trailing_zeros()))
            } else {
                None
            }
        };
        // 2^3 * 10^2, 10^2 / 2^2, 10^2 itself, and 10^2 / 5.
        assert_eq!(power_of_two_times(800, 100, 2), Some((false, 3)));
        assert_eq!(power_of_two_times(25, 100, 2), Some((true, 2)));
        assert_eq!(power_of_two_times(100, 100, 2), Some((false, 0)));
        assert_eq!(power_of_two_times(20, 100, 2), None);
        assert_eq!(power_of_two_times(1 << 63, 1, 0), Some((false, 63)));
        assert_eq!(power_of_two_times(0, 1, 0), None);
        assert_eq!(power_of_two_times(0, 100, 2), None);
        for d in 0..19u32 {
            let scale = 10u64.pow(d);
            for k in 0..=d {
                let a = scale >> k;
                assert_eq!(
                    power_of_two_times(a, scale, d),
                    Some((k != 0, k)),
                    "10^{d} / 2^{k}"
                );
                for v in [a - 1, a + 1, a.wrapping_mul(3), a + (1 << k)] {
                    if v != 0 {
                        assert_eq!(
                            power_of_two_times(v, scale, d),
                            by_division(v, scale),
                            "{v}, 10^{d}"
                        );
                    }
                }
            }
            for k in 1..64 - scale.ilog2() {
                let a = scale << k;
                assert_eq!(
                    power_of_two_times(a, scale, d),
                    Some((false, k)),
                    "10^{d} * 2^{k}"
                );
                for v in [
                    a - 1,
                    a.wrapping_add(1),
                    a - scale,
                    a / 5,
                    (a >> 1).wrapping_mul(3),
                ] {
                    if v == 0 {
                        continue;
                    }
                    assert_eq!(
                        power_of_two_times(v, scale, d),
                        by_division(v, scale),
                        "{v}, 10^{d}"
                    );
                }
            }
            // Zeros to spare, and too few, around the scale.
            for v in [1u64, 2, 5, 1 << 20, 1 << 63, 5u64.pow(d), 5u64.pow(d) << 1] {
                assert_eq!(
                    power_of_two_times(v, scale, d),
                    by_division(v, scale),
                    "{v}, 10^{d}"
                );
            }
        }
    }

    use crate::big::{Base, Big, FRAC, inv_ln, ln_int, ln2, ln10, round_at};
    use std::cmp::Ordering;

    const MODES: [Rounding; 6] = [
        Rounding::Floor,
        Rounding::Ceil,
        Rounding::Trunc,
        Rounding::NearestTiesAway,
        Rounding::NearestTiesEven,
        Rounding::NearestTiesUp,
    ];

    const fn wide(x: u128) -> U128 {
        w((x >> 64) as u64, x as u64)
    }

    const fn narrow(x: U128) -> u128 {
        ((x.hi as u128) << 64) | x.lo as u128
    }

    fn big(x: U128) -> Big {
        Big(std::vec![x.lo, x.hi]).shl(0)
    }

    /// `log2(a)` as a fixed-point real.
    fn log2_real(a: u64) -> Big {
        ln_int(a).mul_real(&inv_ln(Base::Two))
    }

    #[test]
    fn tables_are_the_documented_values() {
        for i in 0..32u64 {
            // ceil(2^16 / (1 + i / 32)), and 16 - log2 of it, at 2^126.
            let inv = (32u64 << 16).div_ceil(32 + i);
            assert_eq!(LOG2_INV1[i as usize] as u64, inv, "INV1 {i}");
            let table = Big::real(16).abs_diff(&log2_real(inv));
            assert_eq!(
                narrow(LOG2_TABLE1[i as usize]),
                round_at(&table, 126),
                "TABLE1 {i}"
            );
        }
        for j in 0..=64u64 {
            let inv = (2048u64 << 16).div_ceil(2048 + j);
            assert_eq!(LOG2_INV2[j as usize] as u64, inv, "INV2 {j}");
            let table = Big::real(16).abs_diff(&log2_real(inv));
            assert_eq!(
                narrow(LOG2_TABLE2[j as usize]),
                round_at(&table, 126),
                "TABLE2 {j}"
            );
        }
        for n in 1..=8u64 {
            let q = inv_ln(Base::Two).div_u64(n);
            if n <= 4 {
                assert_eq!(narrow(LOG2_HEAD[n as usize - 1]), round_at(&q, 126));
            } else {
                assert_eq!(LOG2_TAIL[n as usize - 5] as u128, round_at(&q, 62));
            }
        }
        let log2_10 = ln10().mul_real(&inv_ln(Base::Two));
        for d in 0..19u64 {
            assert_eq!(
                narrow(LOG2_POW10[d as usize]),
                round_at(&log2_10.mul_u64(d), 120),
                "LOG2_POW10 {d}"
            );
            assert_eq!(POW10[d as usize], 10u64.pow(d as u32));
        }
    }

    /// Each reduction constant is a normalised mantissa (top bit set) within
    /// half a unit of its value.
    #[test]
    fn reduction_constants_are_the_documented_values() {
        let log10_2 = ln2().mul_real(&inv_ln(Base::Ten));
        for d in 0..19usize {
            let scale = 10u64.pow(d as u32);
            for (name, table, value) in [
                ("POW10_SCALE", &POW10_SCALE, Big::real(scale)),
                ("LN_2_POW10", &LN_2_POW10, ln2().mul_u64(scale)),
                ("LOG10_2_POW10", &LOG10_2_POW10, log10_2.mul_u64(scale)),
            ] {
                let (mant, shift) = table[d];
                assert!(mant.hi >= 1 << 63, "{name}[{d}] is not normalised");
                // The entry for d = 0 serves Fx64<F> with a shift of
                // shift - F, which must stay at 65 or above.
                assert!((65..=129).contains(&shift), "{name}[{d}] shift");
                assert!(d > 0 || shift >= 127, "{name}[0] shift");
                assert_eq!(narrow(mant), round_at(&value, shift), "{name}[{d}]");
            }
        }
    }

    /// The error of `log2_int`, in units of 2^-120, rounded down.
    fn kernel_error(a: u64) -> u128 {
        let got = big(log2_int(a)).shl(FRAC - 120);
        got.abs_diff(&log2_real(a)).shr(FRAC - 120).low_u128()
    }

    #[test]
    fn kernel_is_within_its_derived_bound() {
        // Derived in docs/math/wide-log.md: below 2^19 units of 2^-120.
        let mut worst = 0;
        let mut check = |a: u64| {
            let err = kernel_error(a);
            assert!(err < 1 << 19, "log2_int({a}): {err}");
            worst = worst.max(err);
        };
        for a in 1..=4096 {
            check(a);
        }
        // Both ends of each interval of the first table, at several
        // exponents.
        for e in [6, 7, 12, 30, 31, 61, 62] {
            for i in 0..32u64 {
                let lo = (32 + i) << (e - 5);
                check(lo);
                check(lo + 1);
                check(lo + (1 << (e - 5)) - 1);
            }
        }
        // Both ends of each interval of the second table: 1 + j / 2048 and
        // the value just below the next one, at the first interval of the
        // first table and at 62 bits.
        for j in 0..64u64 {
            let lo = (2048 + j) << 51;
            check(lo);
            check(lo + (1 << 51) - 1);
        }
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..20_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            check(((x >> 1) >> (x % 63)) | 1);
        }
        check(i64::MAX as u64);
        std::println!(
            "worst kernel error: {worst} units of 2^-120 (2^{:.2})",
            (worst as f64).log2()
        );
    }

    /// The whole error before the final rounding, in units of the wide
    /// value: logarithm, offset, constant and product together.
    #[test]
    fn wide_value_is_within_its_derived_bound() {
        // Derived in docs/math/wide-log.md: below 2^19 + 5 units; the code
        // allows 2^20.
        let bound = (1 << 19) + 5;
        assert_eq!(narrow(LOG_ERR), 1 << 20);
        let mut worst = 0;
        let log10_2 = ln2().mul_real(&inv_ln(Base::Ten));
        let log2_10 = ln10().mul_real(&inv_ln(Base::Two));
        let mut x = 0x2545_f491_4f6c_dd1du64;
        // Every decimal scale, and the binary ones through the entry 0.
        let formats = (0..19usize)
            .map(|d| (d, 0u32))
            .chain([1, 31, 62].map(|f| (0usize, f)));
        for (d, f) in formats {
            let scale = 10u64.pow(d as u32) << f;
            let off_true = log2_10.mul_u64(d as u64).add(&Big::real(f as u64));
            let off = if f == 0 { LOG2_POW10[d] } else { bits(f) };
            for (table, c) in [
                (&POW10_SCALE, Big::real(scale)),
                (&LN_2_POW10, ln2().mul_u64(scale)),
                (&LOG10_2_POW10, log10_2.mul_u64(scale)),
            ] {
                let (mant, shift) = table[d];
                let n = shift - f - 8;
                for i in 0..300 {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    let a = match i {
                        0 => 1,
                        1 => i64::MAX as u64,
                        2 => 3,
                        _ => ((x >> 1) >> (x % 63)) | 1,
                    };
                    let (neg, wide) = log_wide(log2_int(a), off, mant);
                    // The true value of (log2(a) - offset) * c, in steps,
                    // then in units of the wide value, 2^-n of a step.
                    let log = log2_real(a);
                    assert_eq!(neg, log.cmp(&off_true) == Ordering::Less, "sign {a} {d}");
                    let want = log.abs_diff(&off_true).mul_real(&c).shl(n);
                    let units = big(wide).shl(FRAC).abs_diff(&want).shr(FRAC).low_u128();
                    assert!(units < bound, "{a} D={d} F={f}: {units}");
                    worst = worst.max(units);
                }
            }
        }
        std::println!(
            "worst error of the wide value: {worst} units (2^{:.2})",
            (worst as f64).log2()
        );
    }

    #[test]
    fn kernel_is_exact_on_powers_of_two() {
        for e in 0..63 {
            assert_eq!(narrow(log2_int(1 << e)), (e as u128) << 120);
        }
    }

    /// `log_round` with a chosen difference: the value is
    /// `±mag / 2^(n + 1)` steps for the mantissa 2^127 and `n = shift - 8`.
    fn scaled(neg: bool, mag: u128, shift: u32, mode: Rounding) -> Option<i64> {
        let log = 62u128 << 120;
        let off = if neg { log + mag } else { log - mag };
        log_round(wide(log), wide(off), w(1 << 63, 0), shift, mode)
    }

    #[test]
    fn rounding_follows_the_mode() {
        // shift = 68: one step is 2^61 units of the logarithm, far more
        // than the allowance. The value is ±eighths/8.
        let v = |neg, eighths: u128, mode| scaled(neg, eighths << 58, 68, mode);
        // eighths, then the results for + and - in MODES order: Floor,
        // Ceil, Trunc, TiesAway, TiesEven, TiesUp.
        let cases: [(u128, [i64; 6], [i64; 6]); 5] = [
            (20, [2, 3, 2, 3, 2, 3], [-3, -2, -2, -3, -2, -2]),
            (28, [3, 4, 3, 4, 4, 4], [-4, -3, -3, -4, -4, -3]),
            (19, [2, 3, 2, 2, 2, 2], [-3, -2, -2, -2, -2, -2]),
            (21, [2, 3, 2, 3, 3, 3], [-3, -2, -2, -3, -3, -3]),
            (3, [0, 1, 0, 0, 0, 0], [-1, 0, 0, 0, 0, 0]),
        ];
        for (eighths, pos, neg) in cases {
            for (i, mode) in MODES.into_iter().enumerate() {
                assert_eq!(
                    v(false, eighths, mode),
                    Some(pos[i]),
                    "+{eighths}/8 {mode:?}"
                );
                assert_eq!(
                    v(true, eighths, mode),
                    Some(neg[i]),
                    "-{eighths}/8 {mode:?}"
                );
            }
        }
        // One unit of the wide value either side of a tie decides it, in
        // every nearest mode.
        for mode in [
            Rounding::NearestTiesAway,
            Rounding::NearestTiesEven,
            Rounding::NearestTiesUp,
        ] {
            let tie = 5u128 << 60; // 2.5 steps
            assert_eq!(scaled(false, tie - 2, 68, mode), Some(2), "{mode:?}");
            assert_eq!(scaled(false, tie + 2, 68, mode), Some(3), "{mode:?}");
            assert_eq!(scaled(true, tie - 2, 68, mode), Some(-2), "{mode:?}");
            assert_eq!(scaled(true, tie + 2, 68, mode), Some(-3), "{mode:?}");
        }
    }

    /// The directed modes round an end of the error interval, `LOG_ERR`
    /// units wide on each side: a value closer than that to an integer is
    /// rounded outward, one further is not.
    #[test]
    fn directed_modes_round_the_interval() {
        use Rounding::*;
        // shift = 68: one step is 2^60 units of the wide value, which is
        // half the difference.
        let e = narrow(LOG_ERR) as i128;
        let k = 7i128 << 60;
        let v = |neg, wide: i128, mode| scaled(neg, 2 * wide as u128, 68, mode);
        for (j, floor, ceil) in [
            (0, 6, 8),
            (e - 1, 6, 8),
            (e, 7, 8),
            (e + 1, 7, 8),
            (1 - e, 6, 8),
            (-e, 6, 7),
            (-e - 1, 6, 7),
        ] {
            assert_eq!(v(false, k + j, Floor), Some(floor), "floor +7 {j:+}");
            assert_eq!(v(false, k + j, Ceil), Some(ceil), "ceil +7 {j:+}");
            assert_eq!(v(true, k + j, Ceil), Some(-floor), "ceil -7 {j:+}");
            assert_eq!(v(true, k + j, Floor), Some(-ceil), "floor -7 {j:+}");
            // Towards zero: the lower magnitude.
            assert_eq!(v(false, k + j, Trunc), Some(floor), "trunc +7 {j:+}");
            assert_eq!(v(true, k + j, Trunc), Some(-floor), "trunc -7 {j:+}");
        }
        // Around zero: the interval contains zero up to LOG_ERR units.
        for (wide, floor, ceil) in [(1, -1, 1), (e - 1, -1, 1), (e, 0, 1), (e + 1, 0, 1)] {
            assert_eq!(v(false, wide, Floor), Some(floor), "floor +{wide}");
            assert_eq!(v(false, wide, Ceil), Some(ceil), "ceil +{wide}");
            assert_eq!(v(false, wide, Trunc), Some(0), "trunc +{wide}");
            assert_eq!(v(true, wide, Ceil), Some(-floor), "ceil -{wide}");
            assert_eq!(v(true, wide, Floor), Some(-ceil), "floor -{wide}");
            assert_eq!(v(true, wide, Trunc), Some(0), "trunc -{wide}");
        }
    }

    #[test]
    fn results_outside_i64_are_none() {
        use Rounding::*;
        // shift = 68: one step is 2^61 units of the difference, and 2^124
        // units are 2^63 steps.
        let v = |neg, mag, mode| scaled(neg, mag, 68, mode);
        let top = 1u128 << 124;
        let e = 2 * narrow(LOG_ERR);
        for mode in MODES {
            assert_eq!(v(false, top + (5 << 61), mode), None, "{mode:?}");
            assert_eq!(v(true, top + (5 << 61), mode), None, "{mode:?}");
            // Far beyond 64 bits.
            assert_eq!(v(false, 60 << 120, mode), None, "{mode:?}");
            assert_eq!(v(true, 60 << 120, mode), None, "{mode:?}");
        }
        // 2^63 is not a value: only the modes that round below it answer.
        assert_eq!(v(false, top, Floor), Some(i64::MAX));
        assert_eq!(v(false, top, Trunc), Some(i64::MAX));
        assert_eq!(v(false, top, Ceil), None);
        assert_eq!(v(false, top, NearestTiesAway), None);
        assert_eq!(v(false, top, NearestTiesEven), None);
        assert_eq!(v(false, top, NearestTiesUp), None);
        // -2^63 is one.
        assert_eq!(v(true, top, NearestTiesAway), Some(i64::MIN));
        assert_eq!(v(true, top, NearestTiesEven), Some(i64::MIN));
        assert_eq!(v(true, top, NearestTiesUp), Some(i64::MIN));
        assert_eq!(v(true, top, Ceil), Some(i64::MIN + 1));
        assert_eq!(v(true, top, Trunc), Some(i64::MIN + 1));
        assert_eq!(v(true, top, Floor), None);
        assert_eq!(v(true, top - e, Floor), Some(i64::MIN));
        // Half a step below 2^63.
        let half = top - (1 << 60);
        assert_eq!(v(false, half, Floor), Some(i64::MAX));
        assert_eq!(v(false, half, NearestTiesAway), None);
        assert_eq!(v(false, half - 2, NearestTiesAway), Some(i64::MAX));
        assert_eq!(v(false, half, NearestTiesEven), None);
        // Half a step beyond -2^63.
        let past = top + (1 << 60);
        assert_eq!(v(true, past, NearestTiesUp), Some(i64::MIN));
        assert_eq!(v(true, past, NearestTiesAway), None);
        assert_eq!(v(true, past - 2, NearestTiesAway), Some(i64::MIN));
    }

    #[test]
    fn exact_points() {
        let exact = |v: i128| fit_i64(v);
        for mode in MODES {
            // log2 of powers of two, both formats, both directions.
            for f in 0..=62u32 {
                for e in 0..63u32 {
                    let want = (e as i128 - f as i128) << f;
                    assert_eq!(fx_log2(1 << e, f, mode), exact(want), "fx_log2 2^{e} F={f}");
                }
                assert_eq!(fx_ln(1 << f, f, mode), Some(0));
                assert_eq!(fx_log10(1 << f, f, mode), Some(0));
                for k in 0..19u32 {
                    let Some(raw) = 10i64.pow(k).checked_mul(1 << f) else {
                        continue;
                    };
                    assert_eq!(
                        fx_log10(raw, f, mode),
                        exact((k as i128) << f),
                        "fx_log10 10^{k} F={f}"
                    );
                }
            }
            for d in 0..=18usize {
                let scale = 10i128.pow(d as u32);
                assert_eq!(dec_ln(scale as i64, d, mode), Some(0));
                for k in 0..19u32 {
                    let want = (k as i128 - d as i128) * scale;
                    assert_eq!(
                        dec_log10(10i64.pow(k), d, mode),
                        exact(want),
                        "dec_log10 10^{k} D={d}"
                    );
                }
                for k in 0..63i128 {
                    let raw = scale << k;
                    if raw <= i64::MAX as i128 {
                        assert_eq!(
                            dec_log2(raw as i64, d, mode),
                            exact(k * scale),
                            "dec_log2 2^{k} D={d}"
                        );
                    }
                }
                for k in 1..=d as u32 {
                    // 2^-k = 5^k * 10^(d - k) / 10^d.
                    let raw = 5i128.pow(k) * 10i128.pow(d as u32 - k);
                    assert_eq!(
                        dec_log2(raw as i64, d, mode),
                        exact(-(k as i128) * scale),
                        "dec_log2 2^-{k} D={d}"
                    );
                }
            }
        }
        // Integers that the format does not hold.
        assert_eq!(fx_log2(1, 62, Rounding::Floor), None); // -62
        assert_eq!(fx_log2(1 << 61, 62, Rounding::Floor), Some(-1 << 62));
        assert_eq!(fx_log10(10 << 60, 60, Rounding::Floor), None);
        assert_eq!(dec_log10(1, 18, Rounding::Floor), None); // -18
        assert_eq!(dec_log2(5i64.pow(18), 18, Rounding::Floor), None); // -18
    }

    /// Documented behaviour: `ln(1 + k * step)` is `k - k^2 * step / 2`
    /// steps, closer to the integer `k` than the allowance for the
    /// smallest `k` in the finest formats. The directed modes then round
    /// outward (still within the bound); elsewhere they are exact.
    #[test]
    fn ln_beside_one_steps_outward_in_the_finest_formats() {
        use Rounding::*;
        let fx = |f: u32| move |raw: i64, m| fx_ln(raw, f, m);
        let dec = |d: usize| move |raw: i64, m| dec_ln(raw, d, m);
        let check = |one: i64, outward: bool, ln: &dyn Fn(i64, Rounding) -> Option<i64>| {
            for k in 1..=8 {
                // True values: k - tiny and -k - tiny.
                let (up, down) = (one + k, one - k);
                for m in [NearestTiesAway, NearestTiesEven, NearestTiesUp] {
                    assert_eq!(ln(up, m), Some(k), "{one} +{k} {m:?}");
                    assert_eq!(ln(down, m), Some(-k), "{one} -{k} {m:?}");
                }
                assert_eq!(ln(up, Floor), Some(k - 1), "{one} +{k}");
                assert_eq!(ln(up, Trunc), Some(k - 1), "{one} +{k}");
                assert_eq!(ln(down, Floor), Some(-k - 1), "{one} -{k}");
                let step = outward as i64;
                assert_eq!(ln(up, Ceil), Some(k + step), "{one} +{k}");
                assert_eq!(ln(down, Ceil), Some(-k + step), "{one} -{k}");
                assert_eq!(ln(down, Trunc), Some(-k + step), "{one} -{k}");
            }
        };
        check(1 << 62, true, &fx(62));
        check(1 << 56, true, &fx(56));
        check(1 << 48, false, &fx(48));
        check(10i64.pow(18), true, &dec(18));
        check(10i64.pow(12), false, &dec(12));
    }

    #[test]
    fn non_positive_arguments_have_no_logarithm() {
        for mode in MODES {
            for raw in [0, -1, -1000, i64::MIN] {
                for f in [0, 32, 62] {
                    assert_eq!(fx_ln(raw, f, mode), None);
                    assert_eq!(fx_log2(raw, f, mode), None);
                    assert_eq!(fx_log10(raw, f, mode), None);
                }
                for d in [0, 4, 18] {
                    assert_eq!(dec_ln(raw, d, mode), None);
                    assert_eq!(dec_log2(raw, d, mode), None);
                    assert_eq!(dec_log10(raw, d, mode), None);
                }
            }
            assert_eq!(dec_ln(5, 19, mode), None);
            assert_eq!(dec_log2(5, 19, mode), None);
            assert_eq!(dec_log10(5, 19, mode), None);
        }
    }
}
