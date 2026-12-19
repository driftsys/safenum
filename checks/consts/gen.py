#!/usr/bin/env python3
"""The source of the numbers in src/consts.rs and in src/angle.rs.

Computes each constant with 250 digits and derives the two values that
src/consts.rs holds for it:

- `bits` and `shift`: the integer nearest to `c * 2^shift`, with
  `2^126 <= bits < 2^127` (the `Constant::new(...)` lines);
- `round(c * 10^37)`: the reference of the unit tests (the `REFERENCE` table).

It then replays, on integers, the two roundings of the library and the
independent one of the tests, at every scale (`D <= 18`, `F <= 62`), and
compares each with the correctly rounded value.

For src/angle.rs it derives the two factors, `180 / pi` and `pi / 180`, as
`round(c * 2^88)` and `round(c * 2^128)`, and checks that the error of each is
well below the distance from any product to a rounding boundary, which it finds
from the continued fraction of the factor.

    python3 checks/consts/gen.py          print the table
    python3 checks/consts/gen.py --check  compare it with src/consts.rs

Needs mpmath (`pip install mpmath`). `just consts-check` runs the comparison.
"""

import pathlib
import re
import sys

from mpmath import e, floor, log, mp, mpf, nint, pi, sqrt

mp.dps = 250

# Name, value, in the order of src/consts.rs.
CONSTANTS = [
    ("PI", pi),
    ("TAU", 2 * pi),
    ("E", e),
    ("SQRT_2", sqrt(2)),
    ("LN_2", log(2)),
    ("LN_10", log(10)),
    ("LOG2_E", 1 / log(2)),
    ("LOG2_10", log(10) / log(2)),
    ("LOG10_E", 1 / log(10)),
    ("LOG10_2", log(2) / log(10)),
    ("FRAC_PI_2", pi / 2),
    ("FRAC_PI_3", pi / 3),
    ("FRAC_PI_4", pi / 4),
    ("FRAC_PI_6", pi / 6),
    ("FRAC_PI_8", pi / 8),
    ("FRAC_1_PI", 1 / pi),
    ("FRAC_2_PI", 2 / pi),
    ("FRAC_2_SQRT_PI", 2 / sqrt(pi)),
    ("FRAC_1_SQRT_2", 1 / sqrt(2)),
]

MASK = (1 << 64) - 1


def nearest(x):
    return int(nint(x))


def lib_decimal(bits, shift, scale):
    """`Constant::decimal`, on integers."""
    top = (bits >> 64) * scale + (((bits & MASK) * scale) >> 64)
    assert top < 1 << 128
    s = shift - 64
    return (top >> s) + ((top >> (s - 1)) & 1)


def lib_binary(bits, shift, f):
    """`Constant::binary`, on integers."""
    s = shift - f
    return (bits >> s) + ((bits >> (s - 1)) & 1)


def test_decimal(n37, d):
    """The reference of the unit tests: `round(c * 10^37)` cut to `d` digits."""
    div = 10 ** (37 - d)
    q, r = divmod(n37, div)
    return q + (1 if 2 * r >= div else 0)


def test_binary(n37, f):
    """The same for `f` fraction bits, one bit at a time."""
    d = 10**37
    q, r = divmod(n37, d)
    for _ in range(f):
        r <<= 1
        q <<= 1
        if r >= d:
            q |= 1
            r -= d
    return q + (1 if 2 * r >= d else 0)


def compute():
    """Each constant as (name, bits, shift, n37, 40 digits); the closest ties."""
    rows = []
    margins = []
    for name, v in CONSTANTS:
        shift = 126 - int(floor(log(v, 2)))
        bits = nearest(v * mpf(2) ** shift)
        assert 1 << 126 <= bits < 1 << 127, name
        n37 = nearest(v * mpf(10) ** 37)
        assert n37 < 1 << 128, name
        for d in range(19):
            x = v * mpf(10) ** d
            margins.append((abs(float(x - floor(x) - 0.5)), f"{name} at D = {d}"))
            assert lib_decimal(bits, shift, 10**d) == nearest(x), (name, "D", d)
            assert test_decimal(n37, d) == nearest(x), (name, "test D", d)
        for f in range(63):
            x = v * mpf(2) ** f
            margins.append((abs(float(x - floor(x) - 0.5)), f"{name} at F = {f}"))
            assert lib_binary(bits, shift, f) == nearest(x), (name, "F", f)
            assert test_binary(n37, f) == nearest(x), (name, "test F", f)
        rows.append((name, bits, shift, n37, mp.nstr(v, 40)))
    return rows, sorted(margins)[:3]


def hex_groups(bits):
    h = f"{bits:032x}"
    return "0x" + "_".join(h[i : i + 8] for i in range(0, 32, 8))


def read_source(path):
    """What src/consts.rs holds: {name: (bits, shift)} and {name: n37}."""
    text = path.read_text(encoding="utf-8")
    held = {
        m[1]: (int(m[2].replace("_", ""), 16), int(m[3]))
        for m in re.finditer(
            r"const (\w+): Constant = Constant::new\(\s*(0x[0-9a-f_]+),\s*(\d+),?\s*\);",
            text,
        )
    }
    refs = {
        m[1]: int(m[2].replace("_", ""))
        for m in re.finditer(r'"(\w+)",\s*\1,\s*([0-9_]+),?\s*\)', text)
    }
    return held, refs


# The factors of src/angle.rs: name, value, in the order of that file.
ANGLES = [("DEGREES", 180 / pi), ("RADIANS", pi / 180)]


def closest_boundary(c, bound):
    """How close `raw * c` comes to a rounding boundary, for `0 < raw <= bound`.

    A boundary is an integer or the middle of two, so the distance is half
    that of `raw * 2c` to an integer. The raw values that set a record for
    it are the denominators of the convergents of `2c`: the last one not
    above `bound` gives the smallest distance. Returns it with that raw value.
    """
    theta = 2 * c
    x = theta
    h0, h1 = 1, int(floor(x))
    k0, k1 = 0, 1
    best = None
    while True:
        x = 1 / (x - floor(x))
        a = int(floor(x))
        h0, h1 = h1, a * h1 + h0
        k0, k1 = k1, a * k1 + k0
        if k1 > bound:
            return best
        best = (abs(k1 * theta - h1) / 2, k1)


def compute_angles():
    """Each factor as (name, hi, lo, words, notes): `round(c * 2^88)` in two
    words, `round(c * 2^128)` in three, and the margins that make the rounded
    product the correctly rounded one."""
    rows = []
    for name, c in ANGLES:
        notes = []
        factors = []
        for shift, bound, label in ((88, 1 << 31, "32 bits"), (128, 1 << 63, "64 bits")):
            exact = c * mpf(2) ** shift
            k = nearest(exact)
            # The product by the factor is off by at most this, at `bound`.
            error = abs(k - exact) * bound / mpf(2) ** shift
            distance, raw = closest_boundary(c, bound)
            assert 4 * error < distance, (name, label)
            notes.append(f"{name} on {label}: closest to a boundary at raw = {raw}, "
                         f"2^{float(log(distance, 2)):.2f} of a step away; the factor "
                         f"moves a product by at most 2^{float(log(error, 2)):.2f}")
            factors.append(k)
        k88, k128 = factors
        assert k88 >> 64 < 1 << 30 and k128 >> 128 < 1 << 6, name
        words = [k128 & MASK, (k128 >> 64) & MASK, k128 >> 128]
        rows.append((name, k88 >> 64, k88 & MASK, words, notes))
    return rows


def read_angles(path):
    """What src/angle.rs holds: {name: [hi, lo]} and {name_WIDE: [w0, w1, w2]}."""
    text = path.read_text(encoding="utf-8")
    return {
        m[1]: [int(w, 16) for w in re.findall(r"0x[0-9a-f]+|\b0\b", m[2])]
        for m in re.finditer(r"const (\w+): (?:Wide)?Factor = (?:Wide)?Factor \{(.*?)\};", text, re.S)
    }


def check_angles(root):
    held = read_angles(root / "src" / "angle.rs")
    rows = compute_angles()
    failed = False
    want = {}
    for name, hi, lo, words, _ in rows:
        want[name] = [hi, lo]
        want[name + "_WIDE"] = words
    for name in sorted(set(want) | set(held)):
        if held.get(name) != want.get(name):
            show = lambda ws: None if ws is None else [hex(w) for w in ws]
            print(f"consts-check: {name}: src/angle.rs holds {show(held.get(name))}, "
                  f"computed {show(want.get(name))}", file=sys.stderr)
            failed = True
    return failed, rows


def main():
    rows, closest = compute()
    if "--check" not in sys.argv[1:]:
        for name, bits, shift, n37, digits in rows:
            print(f"{name} | {hex_groups(bits)} | {shift} | {n37} | {digits}")
        print("closest to a tie (distance in steps):", file=sys.stderr)
        for margin, where in closest:
            print(f"  {margin:.6f}  {where}", file=sys.stderr)
        for name, hi, lo, words, notes in compute_angles():
            print(f"{name} | hi {hi:#x} | lo {lo:#018x}")
            print(f"{name}_WIDE | " + " | ".join(f"w{i} {w:#018x}" for i, w in enumerate(words)))
            for note in notes:
                print(f"  {note}", file=sys.stderr)
        return 0
    root = pathlib.Path(__file__).resolve().parents[2]
    held, refs = read_source(root / "src" / "consts.rs")
    failed, angles = check_angles(root)
    for name, bits, shift, n37, _ in rows:
        if held.get(name) != (bits, shift):
            print(f"consts-check: {name}: src/consts.rs holds {held.get(name)}, "
                  f"computed ({hex_groups(bits)}, {shift})", file=sys.stderr)
            failed = True
        if refs.get(name) != n37:
            print(f"consts-check: {name}: REFERENCE holds {refs.get(name)}, "
                  f"computed {n37}", file=sys.stderr)
            failed = True
    for name in sorted((set(held) | set(refs)) - {r[0] for r in rows}):
        print(f"consts-check: {name} is in src/consts.rs and not in this script",
              file=sys.stderr)
        failed = True
    if failed:
        return 1
    print(f"consts-check: {len(rows)} constants agree with src/consts.rs, at every "
          f"scale; the closest to a tie is {closest[0][0]:.4f} of a step away "
          f"({closest[0][1]})")
    print(f"consts-check: {2 * len(angles)} factors agree with src/angle.rs, and each "
          f"rounds every product correctly")
    return 0


if __name__ == "__main__":
    sys.exit(main())
