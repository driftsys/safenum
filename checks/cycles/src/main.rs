//! Counts the processor cycles of each operation, for `just cycles`.
//!
//! The program is built for the bare-metal target of `checks/insn-count`, and
//! it makes its own Linux system calls, so an
//! ARM Linux kernel that runs 32-bit programs can run it. The inputs and the
//! operations are those of `checks/insn-count`, from the same file: the
//! mean instruction counts stay within 16 of its recorded table, which the
//! recipe checks.
//!
//! Each operation runs in two ways. "Repeated" calls it many times on one
//! input, then on the next: the branches are predicted, and the figures
//! compare with the least, mean and most of the instruction table. "Sweep"
//! runs through the 64 inputs in order, many times: the branches change from
//! one call to the next.
//!
//! In the repeated run each input has one figure, the median of its trials, and
//! the table gives the least, the mean and the most of these 64 figures. For
//! the sweep it gives the median, the least and the most of the trials.
#![no_std]
#![no_main]

use core::fmt::Write;
use core::hint::black_box as bb;
use safenum::Rounding::NearestTiesEven as MODE;
use safenum::{Dec32, Dec64, Fx32, Fx64, Integrator, Linear, LowPass, MovingAverage};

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

/// The operation that measures the loop alone.
const BASELINE: &str = "baseline";
/// How many times each input runs between two reads of the counters.
const REPEATS: u32 = 500;
/// How many times each measurement is taken, after one that is dropped.
const TRIALS: usize = 11;

type Pair = (i32, i32);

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

include!("../../insn-count/src/operations.rs");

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
    // The row that measures the loop alone, to subtract.
    let Some(&(_, baseline)) = OPERATIONS.iter().find(|row| row.0 == BASELINE) else {
        fail("the list has no baseline", 0);
    };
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
    for &(name, operation) in OPERATIONS.iter().filter(|row| row.0 != BASELINE) {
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
