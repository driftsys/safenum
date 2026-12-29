# Changelog

## [0.3.1] (2026-12-29)

### Features

- **dec:** hold a table at its ends, and clamp the product and quotient of
  decimals ([#174]) ([9095c2d]), closes [#171]
- **fx:** saturating forms that keep None for an operation without a value
  ([#173]) ([54ef19d]), refs [#171]
- **fx:** saturating forms of the operations that fail on an overflow only
  ([#172]) ([e8f7461]), refs [#171]

[0.3.1]: https://github.com/driftsys/safenum/compare/v0.3.0...v0.3.1
[9095c2d]: https://github.com/driftsys/safenum/commit/9095c2d
[#174]: https://github.com/driftsys/safenum/issues/174
[#171]: https://github.com/driftsys/safenum/issues/171
[54ef19d]: https://github.com/driftsys/safenum/commit/54ef19d
[#173]: https://github.com/driftsys/safenum/issues/173
[e8f7461]: https://github.com/driftsys/safenum/commit/e8f7461
[#172]: https://github.com/driftsys/safenum/issues/172

## [0.3.0] (2026-12-24)

### Performance

- **fx:** reduce a value against its scale without a division in the 32-bit
  powers ([#168]) ([e3ac34f])
- **fx:** take a shorter arctangent kernel up to Fx32<16> and Dec32<4> ([#165])
  ([368668a])
- **fx:** take a shorter logarithm kernel up to Fx32<16> and Dec32<4> ([#164])
  ([2d7c971])
- **fx:** take a shorter sine and cosine kernel up to Fx32<16> and Dec32<4>
  ([#163]) ([851367a])
- **convert:** round the wide shift from the half bit and the bits below it
  ([#158]) ([aee4807])
- **convert:** take the divisions of the 32-bit arctangent without the software
  routine ([#157]) ([6a2d64b])
- **convert:** narrow the products of the 32-bit power ([#156]) ([e537838])
- **convert:** take the exact root of a fractional power without a search
  ([#153]) ([f3fa23b])
- **convert:** take the 128-bit square root with two divisions ([#137])
  ([0b70b87]), refs [#80]
- **fx:** reduce the fractions of the 64-bit powers without a division ([#131])
  ([ef9bade]), refs [#80]
- **dec:** find the exact points of the 64-bit logarithms and exponentials
  without a division ([#130]) ([2bf6a1a]), refs [#80]
- **convert:** start the square root at the leading bit of the radicand ([#116])
  ([2ca40b2]), refs [#78], [#78], [#78]
- **convert:** divide 128 bits by a run-time value with a reciprocal ([#90])
  ([d330bc5]), refs [#76], closes [#33], [#76], [#77], refs [#21], [#76], [#75],
  [#75], [#75]
- **convert:** divide by a power of ten with a compile-time multiplier ([#89])
  ([2d3bdd4]), refs [#76], closes [#33], [#76], [#77], refs [#21], [#76], [#75],
  [#75]

### Documentation

- **docs:** keep the finished plan of the optimisation lane in the archive
  ([#170]) ([682755c])
- **docs:** remove the plan of the optimisation lane ([#167]) ([600895e])
- **docs:** add the plan of the optimisation lane ([#148]) ([a8fe04c])
- **dec:** say that checked_text writes the text of Display without flags
  ([#132]) ([59f9f8d])
- **repo:** say in AGENTS.md that the dependencies are optional ([#125])
  ([f7b5634])
- **docs:** add an agent skill for using the crate ([#100]) ([631b13a]), refs
  [#73], [#73]
- **docs:** add four example programs ([#99]) ([77ec01b]), refs [#85]
- **docs:** add a page on when to choose SafeNum ([#98]) ([2e9af27]), refs [#84]

### Features

- **dec:** write a readable Debug for the 64-bit types and their filters
  ([#160]) ([0ecd1f8]), closes [#67]
- **dec:** add atan_turns and checked_atan2_turns on the four types ([#154])
  ([e13908b]), closes [#18]
- **dec:** add sin_cos and the sine and cosine in turns, on the four types
  ([#152]) ([a587ddd]), closes [#17]
- **dec:** add to_degrees and to_radians, correctly rounded, on the four types
  ([#150]) ([75c1fb0]), closes [#20]
- **dec:** add the sign helpers, the distance and the mean on the four types
  ([#135]) ([5e29451]), closes [#10]
- **dec:** sum and dot product over slices, rounded once, on the four types
  ([#141]) ([c2a3cff])
- **dec:** mul_add, a product and an addend rounded once, on the four types
  ([#139]) ([4b3a754])
- **dec:** Euclidean quotient and remainder on the four types ([#138])
  ([ea33673])
- **dec:** fract, the exact fractional part, on the four types ([#136])
  ([12dc339])
- **dec:** the constants of std::f64::consts on the four types, at every scale
  ([#142]) ([cd791ac])
- **dec:** add the product of two decimals at one scale ([#133]) ([5333aaf]),
  closes [#61]
- **fx:** add the signals and the filters on 64 bits ([#115]) ([b35f214]), refs
  [#82]
- **fx:** add the decimal text of a 64-bit binary value ([#111]) ([a359d2d]),
  refs [#65]
- **fx:** add linear interpolation and table lookup on 64 bits ([#110])
  ([42155f4]), refs [#63], [#63]
- **fx:** add the sine, the cosine and the arctangent on 64 bits ([#107])
  ([825588b]), refs [#63]
- **proofs:** models of the expensive operations for Kani proofs of calling code
  ([#126]) ([a6e6cce])
- **fx:** add the powers on 64 bits ([#122]) ([6271109])
- **dec:** honour width, fill, alignment and + in Display ([#117]) ([26573f6]),
  refs [#72], closes [#64]
- **repo:** implement defmt::Format behind a defmt feature ([#120]) ([34bf319]),
  refs [#69]
- **dec:** write a readable Debug for the 32-bit types and the filters ([#113])
  ([8ec981c]), refs [#67], [#67]
- **repo:** implement serde for the numeric types behind a serde feature
  ([#109]) ([ca42dcf]), closes [#70]
- **dec:** implement Display for Signal<T> ([#102]) ([2370571]), closes [#68]
- **fx:** parse decimal text into Fx32 and Fx64, with a rounding mode ([#114])
  ([8d04a32]), refs [#66]
- **fx:** add the exponentials and the logarithms on 64 bits ([#105])
  ([33da43c]), refs [#63], [#63]
- **dec:** write decimal text into a byte buffer without core::fmt ([#112])
  ([6fded5c]), refs [#71], [#71]
- **fx:** add the square root, reciprocal, hypotenuse and mixed formats on 64
  bits ([#104]) ([7a46f5f]), refs [#63], [#63], [#63]
- **convert:** convert from and to f32 and f64 behind a float feature ([#96])
  ([0290d17]), refs [#76], closes [#33], [#76], [#77], refs [#21], [#76], [#75],
  [#75], [#75], [#29], [#29], [#29], [#6]

### Refactoring

- **repo:** place a signal's word and count digits with one helper each ([#128])
  ([d49e7bf])
- **dec:** move the text code into its own module ([#103]) ([ca61578]), refs
  [#72]
- **convert:** deny arithmetic without a stated bound in library code ([#95])
  ([d165c75]), refs [#76], closes [#33], [#76], [#77], refs [#21], [#76], [#75],
  [#75], [#75], [#29], [#29], [#29]
- **convert:** deny lossy casts in library code ([#92]) ([2891a31]), refs [#76],
  closes [#33], [#76], [#77], refs [#21], [#76], [#75], [#75], [#75], [#29],
  [#29]

### Bug Fixes

- **ci:** let a run on main finish when a newer merge arrives ([#151])
  ([3276a87])
- **repo:** measure the 64-bit powers on a positive base ([#147]) ([640d97c])
- **ci:** count the ranges of uncovered lines in the coverage check ([#143])
  ([5875c16])
- **convert:** leave no panic path in the compiled operations, and check it at
  link time ([#87]) ([5450a39]), refs [#76], closes [#33], [#76], refs [#76]
- **ci:** deploy the release docs from main ([#59]) ([f4572ce])

### BREAKING CHANGES

- for Fx32<F> with F <= 16 and Dec32<D> with D <= 4, the stated error bound of checked_ln, checked_log2 and checked_log10 is 2^-19 of a step in place of 2^-25.
- the stated bound of sin, cos, sin_cos, sin_turns,
cos_turns and sin_cos_turns is 2^-19 of a step, in place of 2^-25, in
Fx32<F> for F <= 16 and in Dec32<D> for D <= 4. Their results stay
faithful; about one argument in 500,000 of Fx32<16> gives the next value
outward in a directed mode, and one in ten million the other neighbour
in a nearest mode.
- the text written by `{:?}` for `Dec64`, `Fx64`,
`FxDisplay64`, `LowPass64`, `MovingAverage64` and `Integrator64`
changes. No signature changes, so `just semver` cannot see it.
- the text written by `{:?}` for `Dec32`, `Fx32`,
`FxDisplay`, `LowPass`, `MovingAverage` and `Integrator` changes. No
signature changes, so `just semver` cannot see it.

[0.3.0]: https://github.com/driftsys/safenum/compare/v0.2.0...v0.3.0
[e3ac34f]: https://github.com/driftsys/safenum/commit/e3ac34f
[#168]: https://github.com/driftsys/safenum/issues/168
[368668a]: https://github.com/driftsys/safenum/commit/368668a
[#165]: https://github.com/driftsys/safenum/issues/165
[2d7c971]: https://github.com/driftsys/safenum/commit/2d7c971
[#164]: https://github.com/driftsys/safenum/issues/164
[851367a]: https://github.com/driftsys/safenum/commit/851367a
[#163]: https://github.com/driftsys/safenum/issues/163
[aee4807]: https://github.com/driftsys/safenum/commit/aee4807
[#158]: https://github.com/driftsys/safenum/issues/158
[6a2d64b]: https://github.com/driftsys/safenum/commit/6a2d64b
[#157]: https://github.com/driftsys/safenum/issues/157
[e537838]: https://github.com/driftsys/safenum/commit/e537838
[#156]: https://github.com/driftsys/safenum/issues/156
[f3fa23b]: https://github.com/driftsys/safenum/commit/f3fa23b
[#153]: https://github.com/driftsys/safenum/issues/153
[0b70b87]: https://github.com/driftsys/safenum/commit/0b70b87
[#137]: https://github.com/driftsys/safenum/issues/137
[#80]: https://github.com/driftsys/safenum/issues/80
[ef9bade]: https://github.com/driftsys/safenum/commit/ef9bade
[#131]: https://github.com/driftsys/safenum/issues/131
[2bf6a1a]: https://github.com/driftsys/safenum/commit/2bf6a1a
[#130]: https://github.com/driftsys/safenum/issues/130
[2ca40b2]: https://github.com/driftsys/safenum/commit/2ca40b2
[#116]: https://github.com/driftsys/safenum/issues/116
[#78]: https://github.com/driftsys/safenum/issues/78
[d330bc5]: https://github.com/driftsys/safenum/commit/d330bc5
[#90]: https://github.com/driftsys/safenum/issues/90
[#76]: https://github.com/driftsys/safenum/issues/76
[#33]: https://github.com/driftsys/safenum/issues/33
[#77]: https://github.com/driftsys/safenum/issues/77
[#21]: https://github.com/driftsys/safenum/issues/21
[#75]: https://github.com/driftsys/safenum/issues/75
[2d3bdd4]: https://github.com/driftsys/safenum/commit/2d3bdd4
[#89]: https://github.com/driftsys/safenum/issues/89
[682755c]: https://github.com/driftsys/safenum/commit/682755c
[#170]: https://github.com/driftsys/safenum/issues/170
[600895e]: https://github.com/driftsys/safenum/commit/600895e
[#167]: https://github.com/driftsys/safenum/issues/167
[a8fe04c]: https://github.com/driftsys/safenum/commit/a8fe04c
[#148]: https://github.com/driftsys/safenum/issues/148
[59f9f8d]: https://github.com/driftsys/safenum/commit/59f9f8d
[#132]: https://github.com/driftsys/safenum/issues/132
[f7b5634]: https://github.com/driftsys/safenum/commit/f7b5634
[#125]: https://github.com/driftsys/safenum/issues/125
[631b13a]: https://github.com/driftsys/safenum/commit/631b13a
[#100]: https://github.com/driftsys/safenum/issues/100
[#73]: https://github.com/driftsys/safenum/issues/73
[77ec01b]: https://github.com/driftsys/safenum/commit/77ec01b
[#99]: https://github.com/driftsys/safenum/issues/99
[#85]: https://github.com/driftsys/safenum/issues/85
[2e9af27]: https://github.com/driftsys/safenum/commit/2e9af27
[#98]: https://github.com/driftsys/safenum/issues/98
[#84]: https://github.com/driftsys/safenum/issues/84
[0ecd1f8]: https://github.com/driftsys/safenum/commit/0ecd1f8
[#160]: https://github.com/driftsys/safenum/issues/160
[#67]: https://github.com/driftsys/safenum/issues/67
[e13908b]: https://github.com/driftsys/safenum/commit/e13908b
[#154]: https://github.com/driftsys/safenum/issues/154
[#18]: https://github.com/driftsys/safenum/issues/18
[a587ddd]: https://github.com/driftsys/safenum/commit/a587ddd
[#152]: https://github.com/driftsys/safenum/issues/152
[#17]: https://github.com/driftsys/safenum/issues/17
[75c1fb0]: https://github.com/driftsys/safenum/commit/75c1fb0
[#150]: https://github.com/driftsys/safenum/issues/150
[#20]: https://github.com/driftsys/safenum/issues/20
[5e29451]: https://github.com/driftsys/safenum/commit/5e29451
[#135]: https://github.com/driftsys/safenum/issues/135
[#10]: https://github.com/driftsys/safenum/issues/10
[c2a3cff]: https://github.com/driftsys/safenum/commit/c2a3cff
[#141]: https://github.com/driftsys/safenum/issues/141
[4b3a754]: https://github.com/driftsys/safenum/commit/4b3a754
[#139]: https://github.com/driftsys/safenum/issues/139
[ea33673]: https://github.com/driftsys/safenum/commit/ea33673
[#138]: https://github.com/driftsys/safenum/issues/138
[12dc339]: https://github.com/driftsys/safenum/commit/12dc339
[#136]: https://github.com/driftsys/safenum/issues/136
[cd791ac]: https://github.com/driftsys/safenum/commit/cd791ac
[#142]: https://github.com/driftsys/safenum/issues/142
[5333aaf]: https://github.com/driftsys/safenum/commit/5333aaf
[#133]: https://github.com/driftsys/safenum/issues/133
[#61]: https://github.com/driftsys/safenum/issues/61
[b35f214]: https://github.com/driftsys/safenum/commit/b35f214
[#115]: https://github.com/driftsys/safenum/issues/115
[#82]: https://github.com/driftsys/safenum/issues/82
[a359d2d]: https://github.com/driftsys/safenum/commit/a359d2d
[#111]: https://github.com/driftsys/safenum/issues/111
[#65]: https://github.com/driftsys/safenum/issues/65
[42155f4]: https://github.com/driftsys/safenum/commit/42155f4
[#110]: https://github.com/driftsys/safenum/issues/110
[#63]: https://github.com/driftsys/safenum/issues/63
[825588b]: https://github.com/driftsys/safenum/commit/825588b
[#107]: https://github.com/driftsys/safenum/issues/107
[a6e6cce]: https://github.com/driftsys/safenum/commit/a6e6cce
[#126]: https://github.com/driftsys/safenum/issues/126
[6271109]: https://github.com/driftsys/safenum/commit/6271109
[#122]: https://github.com/driftsys/safenum/issues/122
[26573f6]: https://github.com/driftsys/safenum/commit/26573f6
[#117]: https://github.com/driftsys/safenum/issues/117
[#72]: https://github.com/driftsys/safenum/issues/72
[#64]: https://github.com/driftsys/safenum/issues/64
[34bf319]: https://github.com/driftsys/safenum/commit/34bf319
[#120]: https://github.com/driftsys/safenum/issues/120
[#69]: https://github.com/driftsys/safenum/issues/69
[8ec981c]: https://github.com/driftsys/safenum/commit/8ec981c
[#113]: https://github.com/driftsys/safenum/issues/113
[ca42dcf]: https://github.com/driftsys/safenum/commit/ca42dcf
[#109]: https://github.com/driftsys/safenum/issues/109
[#70]: https://github.com/driftsys/safenum/issues/70
[2370571]: https://github.com/driftsys/safenum/commit/2370571
[#102]: https://github.com/driftsys/safenum/issues/102
[#68]: https://github.com/driftsys/safenum/issues/68
[8d04a32]: https://github.com/driftsys/safenum/commit/8d04a32
[#114]: https://github.com/driftsys/safenum/issues/114
[#66]: https://github.com/driftsys/safenum/issues/66
[33da43c]: https://github.com/driftsys/safenum/commit/33da43c
[#105]: https://github.com/driftsys/safenum/issues/105
[6fded5c]: https://github.com/driftsys/safenum/commit/6fded5c
[#112]: https://github.com/driftsys/safenum/issues/112
[#71]: https://github.com/driftsys/safenum/issues/71
[7a46f5f]: https://github.com/driftsys/safenum/commit/7a46f5f
[#104]: https://github.com/driftsys/safenum/issues/104
[0290d17]: https://github.com/driftsys/safenum/commit/0290d17
[#96]: https://github.com/driftsys/safenum/issues/96
[#29]: https://github.com/driftsys/safenum/issues/29
[#6]: https://github.com/driftsys/safenum/issues/6
[d49e7bf]: https://github.com/driftsys/safenum/commit/d49e7bf
[#128]: https://github.com/driftsys/safenum/issues/128
[ca61578]: https://github.com/driftsys/safenum/commit/ca61578
[#103]: https://github.com/driftsys/safenum/issues/103
[d165c75]: https://github.com/driftsys/safenum/commit/d165c75
[#95]: https://github.com/driftsys/safenum/issues/95
[2891a31]: https://github.com/driftsys/safenum/commit/2891a31
[#92]: https://github.com/driftsys/safenum/issues/92
[3276a87]: https://github.com/driftsys/safenum/commit/3276a87
[#151]: https://github.com/driftsys/safenum/issues/151
[640d97c]: https://github.com/driftsys/safenum/commit/640d97c
[#147]: https://github.com/driftsys/safenum/issues/147
[5875c16]: https://github.com/driftsys/safenum/commit/5875c16
[#143]: https://github.com/driftsys/safenum/issues/143
[5450a39]: https://github.com/driftsys/safenum/commit/5450a39
[#87]: https://github.com/driftsys/safenum/issues/87
[f4572ce]: https://github.com/driftsys/safenum/commit/f4572ce
[#59]: https://github.com/driftsys/safenum/issues/59

## [0.2.0] (2026-12-07)

### Documentation

- **docs:** add a page on the Kani proofs and their limits ([#42]) ([d50f47a])
- **docs:** state the precision contract for mathematical functions ([#40])
  ([ec2dbfc])

### Features

- **fx:** add the 64-bit types Fx64 and Dec64 ([#57]) ([3c2bd1f])
- **fx:** add filters with an exact state: low-pass, moving average, integrator
  ([#56]) ([2b77714])
- **convert:** add the linear coding of signals and their validity ([#54])
  ([704971d])
- **fx:** print a binary value in decimal with explicit digits and mode ([#53])
  ([859e9e0])
- **convert:** add the arctangent checked_atan2 and atan ([#55]) ([f211418])
- **convert:** add sine and cosine ([#51]) ([71a5a2b])
- **fx:** add the clamped quotient and the quotient of two decimals ([#52])
  ([077e66a])
- **convert:** add the power with a fractional exponent checked_pow ([#50])
  ([0ce241b])
- **convert:** add integer powers checked_powi ([#49]) ([ffa09e7])
- **convert:** add faithful logarithms ln, log2 and log10 ([#48]) ([d6b4320])
- **convert:** add faithful exponentials in base e, 2 and 10 ([#47]) ([04def59])
- **convert:** add a correctly rounded reciprocal and hypotenuse ([#44])
  ([24b144e])
- **convert:** add linear interpolation and table lookup to both types ([#43])
  ([26de2af])
- **convert:** add a correctly rounded square root to both types ([#41])
  ([62fb184])

[0.2.0]: https://github.com/driftsys/safenum/compare/v0.1.0...v0.2.0
[d50f47a]: https://github.com/driftsys/safenum/commit/d50f47a
[#42]: https://github.com/driftsys/safenum/issues/42
[ec2dbfc]: https://github.com/driftsys/safenum/commit/ec2dbfc
[#40]: https://github.com/driftsys/safenum/issues/40
[3c2bd1f]: https://github.com/driftsys/safenum/commit/3c2bd1f
[#57]: https://github.com/driftsys/safenum/issues/57
[2b77714]: https://github.com/driftsys/safenum/commit/2b77714
[#56]: https://github.com/driftsys/safenum/issues/56
[704971d]: https://github.com/driftsys/safenum/commit/704971d
[#54]: https://github.com/driftsys/safenum/issues/54
[859e9e0]: https://github.com/driftsys/safenum/commit/859e9e0
[#53]: https://github.com/driftsys/safenum/issues/53
[f211418]: https://github.com/driftsys/safenum/commit/f211418
[#55]: https://github.com/driftsys/safenum/issues/55
[71a5a2b]: https://github.com/driftsys/safenum/commit/71a5a2b
[#51]: https://github.com/driftsys/safenum/issues/51
[077e66a]: https://github.com/driftsys/safenum/commit/077e66a
[#52]: https://github.com/driftsys/safenum/issues/52
[0ce241b]: https://github.com/driftsys/safenum/commit/0ce241b
[#50]: https://github.com/driftsys/safenum/issues/50
[ffa09e7]: https://github.com/driftsys/safenum/commit/ffa09e7
[#49]: https://github.com/driftsys/safenum/issues/49
[d6b4320]: https://github.com/driftsys/safenum/commit/d6b4320
[#48]: https://github.com/driftsys/safenum/issues/48
[04def59]: https://github.com/driftsys/safenum/commit/04def59
[#47]: https://github.com/driftsys/safenum/issues/47
[24b144e]: https://github.com/driftsys/safenum/commit/24b144e
[#44]: https://github.com/driftsys/safenum/issues/44
[26de2af]: https://github.com/driftsys/safenum/commit/26de2af
[#43]: https://github.com/driftsys/safenum/issues/43
[62fb184]: https://github.com/driftsys/safenum/commit/62fb184
[#41]: https://github.com/driftsys/safenum/issues/41

## 0.1.0 (2026-12-05)

### Documentation

- **docs:** start the book: the mathematics, a guide and the reference ([#38])
  ([2fefd2b])

### Features

- **convert:** settle the public API before the first release ([#37])
  ([08a3df6])
- **convert:** add Dec32, Fx32 and bounded decimal-binary conversions ([#36])
  ([49fb53c])

### BREAKING CHANGES

- to_fx/to_dec are renamed; sat_i32 is no longer public;
Rounding has two new variants; div_round returns Some for negative
divisors at the edges of i64.

[2fefd2b]: https://github.com/driftsys/safenum/commit/2fefd2b
[#38]: https://github.com/driftsys/safenum/issues/38
[08a3df6]: https://github.com/driftsys/safenum/commit/08a3df6
[#37]: https://github.com/driftsys/safenum/issues/37
[49fb53c]: https://github.com/driftsys/safenum/commit/49fb53c
[#36]: https://github.com/driftsys/safenum/issues/36
