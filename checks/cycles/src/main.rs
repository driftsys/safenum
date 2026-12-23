//! Counts the processor cycles of a few operations, for `just cycles`.
//!
//! The program is built for the bare-metal target of `checks/insn-count`, so
//! it measures the same code, and it makes its own Linux system calls, so an
//! ARM Linux kernel that runs 32-bit programs can run it. The inputs and the
//! expressions are those of `checks/insn-count`: the instructions counted
//! here must agree with its recorded table.
//!
//! Each operation runs in two ways. "Repeated" calls it many times on one
//! input, then on the next: the branches are predicted, and the figures
//! compare with the least, mean and most of the instruction table. "Sweep"
//! runs through the 64 inputs in order, many times: the branches change from
//! one call to the next.
#![no_std]
#![no_main]

use core::fmt::Write;
use core::hint::black_box as bb;
use safenum::Rounding::NearestTiesEven as MODE;
use safenum::{Dec32, Dec64, Fx32, Fx64};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    exit(101)
}

/// Makes a Linux system call of up to five arguments.
fn syscall(number: usize, args: [usize; 5]) -> isize {
    let result: isize;
    // SAFETY: the callers pass valid arguments. The call number goes in r7,
    // the frame pointer of Thumb code, which cannot be named as an operand:
    // it is saved and restored by hand.
    unsafe {
        core::arch::asm!(
            "mov {saved}, r7",
            "mov r7, {number}",
            "svc 0",
            "mov r7, {saved}",
            saved = out(reg) _,
            number = in(reg) number,
            inlateout("r0") args[0] => result,
            in("r1") args[1],
            in("r2") args[2],
            in("r3") args[3],
            in("r4") args[4],
        );
    }
    result
}

/// Ends the program.
fn exit(code: usize) -> ! {
    loop {
        syscall(1, [code, 0, 0, 0, 0]);
    }
}

/// Standard output or standard error.
struct Out(usize);

impl Write for Out {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        let mut rest = text.as_bytes();
        while !rest.is_empty() {
            let n = syscall(4, [self.0, rest.as_ptr() as usize, rest.len(), 0, 0]);
            match usize::try_from(n) {
                Ok(n) if n > 0 => rest = &rest[n..],
                _ => return Err(core::fmt::Error),
            }
        }
        Ok(())
    }
}

/// Prints a message on standard error and ends the program.
fn fail(what: &str, code: isize) -> ! {
    let _ = writeln!(Out(2), "cycles: {what} ({code})");
    exit(1)
}

/// The first version of `struct perf_event_attr` (64 bytes).
#[repr(C)]
struct Attr {
    kind: u32,
    size: u32,
    config: u64,
    sample_period: u64,
    sample_type: u64,
    read_format: u64,
    flags: u64,
    wakeup: u32,
    breakpoint: u32,
    address: u64,
}

/// Opens a hardware counter of this thread in user mode, in the group of
/// `leader` (-1 for a new group).
fn open(config: u64, leader: isize) -> isize {
    let attr = Attr {
        kind: 0, // PERF_TYPE_HARDWARE
        size: 64,
        config,
        sample_period: 0,
        sample_type: 0,
        // The two values of the group, with its enabled and running times.
        read_format: 1 | 2 | 8,
        // exclude_kernel and exclude_hv.
        flags: (1 << 5) | (1 << 6),
        wakeup: 0,
        breakpoint: 0,
        address: 0,
    };
    let any_cpu = usize::MAX;
    let fd = syscall(
        364,
        [
            &raw const attr as usize,
            0,
            any_cpu,
            leader.cast_unsigned(),
            0,
        ],
    );
    if fd < 0 {
        fail("perf_event_open failed", fd);
    }
    fd
}

/// Cycles and instructions.
#[derive(Clone, Copy, Default)]
struct Count {
    cycles: u64,
    insns: u64,
}

/// Reads the two counters. Ends the program if they did not run all the time.
fn read(fd: isize) -> Count {
    let mut data = [0u64; 5];
    let n = syscall(
        3,
        [fd.cast_unsigned(), data.as_mut_ptr() as usize, 40, 0, 0],
    );
    let [_, enabled, running, cycles, insns] = bb(data);
    if n != 40 {
        fail("the counters cannot be read", n);
    }
    if enabled != running {
        fail("the counters did not run all the time", 0);
    }
    Count { cycles, insns }
}

/// How many inputs each operation runs on.
const INPUTS: usize = 64;
/// How many times each input runs between two reads of the counters.
const REPEATS: u32 = 500;
/// How many times each measurement is taken, after one that is dropped.
const TRIALS: usize = 11;

type Pair = (i32, i32);

/// The input pairs of `checks/insn-count`.
fn inputs() -> [Pair; INPUTS] {
    let mut pairs = [(0i32, 0i32); INPUTS];
    let edges = [
        (0, 1),
        (1, 1),
        (-1, 3),
        (65_536, 65_536),
        (i32::MAX, 1),
        (i32::MIN, -1),
        (i32::MAX, i32::MAX),
        (i32::MIN, i32::MAX),
    ];
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        // SplitMix64.
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    for (i, pair) in pairs.iter_mut().enumerate() {
        *pair = if i < edges.len() {
            edges[i]
        } else {
            // A random magnitude: a random value shifted by a random count.
            let (x, y) = (next(), next());
            ((x as i32) >> (x >> 59), (y as i32) >> (y >> 59))
        };
    }
    pairs
}

type Operation = fn(&[Pair], u32);

/// One measured function per operation, and the table of all of them.
macro_rules! operations {
    ($($name:ident: |$a:ident, $b:ident| $body:expr;)*) => {
        $(
            #[inline(never)]
            fn $name(pairs: &[Pair], passes: u32) {
                for _ in 0..passes {
                    for &($a, $b) in pairs {
                        let ($a, $b) = (bb($a), bb($b));
                        bb($body);
                    }
                }
            }
        )*

        const OPERATIONS: &[(&str, Operation)] = &[$((stringify!($name), $name),)*];
    };
}

type F = Fx32<16>;
type D = Dec32<4>;
type F64 = Fx64<32>;
type D64 = Dec64<4>;

/// A 64-bit raw value from two 32-bit ones.
fn wide(a: i32, b: i32) -> i64 {
    ((a as i64) << 20) ^ b as i64
}

/// A raw value inside the domain of the powers.
fn small(a: i32) -> i32 {
    a >> 11
}

/// A positive raw value.
fn positive(a: i32) -> i32 {
    (a & i32::MAX) | 1
}

/// The cost of the loop alone, to subtract.
#[inline(never)]
fn baseline(pairs: &[Pair], passes: u32) {
    for _ in 0..passes {
        for &(a, b) in pairs {
            let (a, b) = (bb(a), bb(b));
            bb((a, b));
        }
    }
}

operations! {
    fx32_sin: |a, b| (F::from_raw(a).sin(MODE), b);
    fx32_sin_fine: |a, b| (Fx32::<24>::from_raw(a).sin(MODE), b);
    dec32_sin: |a, b| (D::from_raw(a).sin(MODE), b);
    dec32_sin_fine: |a, b| (Dec32::<6>::from_raw(a).sin(MODE), b);
    fx64_sin: |a, b| (F64::from_raw(wide(a, b)).sin(MODE), b);
    dec64_sin: |a, b| (D64::from_raw(wide(a, b)).sin(MODE), b);

    fx32_ln: |a, b| (F::from_raw(positive(a)).checked_ln(MODE), b);
    fx32_ln_fine: |a, b| (Fx32::<24>::from_raw(positive(a)).checked_ln(MODE), b);
    dec32_ln: |a, b| (D::from_raw(positive(a)).checked_ln(MODE), b);
    dec32_ln_fine: |a, b| (Dec32::<6>::from_raw(positive(a)).checked_ln(MODE), b);
    fx64_ln: |a, b| F64::from_raw(wide(positive(a), positive(b))).checked_ln(MODE);
    dec64_ln: |a, b| D64::from_raw(wide(positive(a), positive(b))).checked_ln(MODE);

    fx32_atan2: |a, b| F::from_raw(a).checked_atan2(F::from_raw(b), MODE);
    fx32_atan2_fine: |a, b| Fx32::<24>::from_raw(a).checked_atan2(Fx32::from_raw(b), MODE);
    dec32_atan2: |a, b| D::from_raw(a).checked_atan2(D::from_raw(b), MODE);
    dec32_atan2_fine: |a, b| Dec32::<6>::from_raw(a).checked_atan2(Dec32::from_raw(b), MODE);
    fx64_atan2: |a, b| F64::from_raw(wide(a, b)).checked_atan2(F64::from_raw(wide(b, a)), MODE);
    dec64_atan2: |a, b| D64::from_raw(wide(a, b)).checked_atan2(D64::from_raw(wide(b, a)), MODE);

    fx32_pow: |a, b| F::from_raw(positive(small(a))).checked_pow(F::from_raw(small(b)), MODE);
    dec32_pow: |a, b| D::from_raw(positive(small(a))).checked_pow(D::from_raw(small(b)), MODE);
    fx64_pow: |a, b| F64::from_raw(wide(positive(a) >> 16, positive(b))).checked_pow(F64::from_raw(wide(b >> 16, a)), MODE);
    dec64_pow: |a, b| D64::from_raw(((positive(a) >> 14) | 1) as i64).checked_pow(D64::from_raw((b >> 14) as i64), MODE);
}

/// The counts of one run of an operation.
fn measure(fd: isize, operation: Operation, pairs: &[Pair]) -> Count {
    let before = read(fd);
    operation(bb(pairs), bb(REPEATS));
    let after = read(fd);
    Count {
        cycles: after.cycles - before.cycles,
        insns: after.insns - before.insns,
    }
}

/// The counts of `TRIALS` runs, each sorted: the middle is the median, the
/// ends are the spread. The first run fills the caches and is dropped.
fn trials(fd: isize, operation: Operation, pairs: &[Pair]) -> ([u64; TRIALS], [u64; TRIALS]) {
    measure(fd, operation, pairs);
    let (mut cycles, mut insns) = ([0; TRIALS], [0; TRIALS]);
    for i in 0..TRIALS {
        let count = measure(fd, operation, pairs);
        (cycles[i], insns[i]) = (count.cycles, count.insns);
    }
    cycles.sort_unstable();
    insns.sort_unstable();
    (cycles, insns)
}

/// `total` less the baseline, for one call out of `calls`, to the nearest.
fn per_call(total: u64, baseline: u64, calls: u64) -> u64 {
    (total.saturating_sub(baseline) + calls / 2) / calls
}

fn report(fd: isize) -> core::fmt::Result {
    const MID: usize = TRIALS / 2;
    let pairs = inputs();
    let one = u64::from(REPEATS);
    let all = one * INPUTS as u64;
    let (one_cycles, one_insns) = trials(fd, baseline, &pairs[..1]);
    let (all_cycles, _) = trials(fd, baseline, &pairs);

    let mut out = Out(1);
    writeln!(
        out,
        "{:<18}{:>7}{:>9}{:>23}",
        "operation", "insns", "repeated", "sweep"
    )?;
    writeln!(
        out,
        "{:<18}{:>7}{:>9}{:>7}{:>7}{:>9}{:>7}{:>7}",
        "", "mean", "least", "mean", "most", "median", "min", "max"
    )?;
    for &(name, operation) in OPERATIONS {
        let (mut least, mut most, mut cycles_sum, mut insns_sum) = (u64::MAX, 0, 0, 0);
        for pair in &pairs {
            let (cycles, insns) = trials(fd, operation, core::slice::from_ref(pair));
            let median = per_call(cycles[MID], one_cycles[MID], one);
            least = least.min(median);
            most = most.max(median);
            cycles_sum += cycles[MID];
            insns_sum += insns[MID];
        }
        let inputs = INPUTS as u64;
        let mean = per_call(cycles_sum, one_cycles[MID] * inputs, all);
        let insns = per_call(insns_sum, one_insns[MID] * inputs, all);
        let (sweep, _) = trials(fd, operation, &pairs);
        let [median, min, max] =
            [MID, 0, TRIALS - 1].map(|i| per_call(sweep[i], all_cycles[MID], all));
        writeln!(
            out,
            "{name:<18}{insns:>7}{least:>9}{mean:>7}{most:>7}{median:>9}{min:>7}{max:>7}"
        )?;
    }
    Ok(())
}

/// The entry point.
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    let cycles = open(0, -1);
    open(1, cycles);
    match report(cycles) {
        Ok(()) => exit(0),
        Err(_) => exit(1),
    }
}
