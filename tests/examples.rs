//! Runs the programs of `examples/`, each of which asserts its own
//! results, so that every test job runs them on its target.

#[path = "../examples/log_text.rs"]
mod log_text;
#[path = "../examples/ratio_budget.rs"]
mod ratio_budget;
#[path = "../examples/round_trip.rs"]
mod round_trip;
#[path = "../examples/signal_filter.rs"]
mod signal_filter;

#[test]
fn log_text() {
    log_text::main();
}

#[test]
fn ratio_budget() {
    ratio_budget::main();
}

#[test]
fn round_trip() {
    round_trip::main();
}

#[test]
fn signal_filter() {
    signal_filter::main();
}
