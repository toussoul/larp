//! `LARP_SUBMIT_AHEAD=1` (off unless asked): the title's queue submissions,
//! and the queue `Signal`s and `Wait`s behind them, are run on a thread of
//! their own (`larp-submit-ahead`), one after the other in the order of the
//! title's calls over all its queues; the title's `ExecuteCommandLists`
//! returns once the host sides of its lists are taken from them.
//!
//! Ported from upstream larpcity/larp PR #5706 by subbon (Ilya), itself
//! from `RicerBoy/DropItLikeItsHot` (`1.3 RC4`, GPL-3.0-or-later).
//!
//! What runs where:
//! - On the title's thread, at `ExecuteCommandLists`: what touches the
//!   title's lists (`crate::list::detach`, `detach_parts` from the first
//!   list cut at a memory-value wait, frame generation's note of an
//!   upscaler dispatch). The title may reset its lists once the call
//!   returns.
//! - On `larp-submit-ahead`: the preparation of the submission and the
//!   host's `ExecuteCommandLists` (`crate::queue::Ahead::run`), and the
//!   queue `Signal`s and `Wait`s.
//!
//! Where the title's thread waits until everything given so far has run
//! ([`drain`]): its present, the last release of a queue, a queue's
//! `Suspend`, a blocking `SetEventOnCompletion` (no event) whose value is
//! not reached, and an `ExecuteCommandLists` on no queue. A fence the title
//! waits for with an event, or reads, moves once the worker has sent what
//! signals it, as it moves once the card has run it.
//!
//! Off when `LARP_GPU_TIMING` turns late submission off (each submission is
//! waited for, there is nothing to send ahead). A line on the frame-rate
//! line's beat says what it did ([`line`]).

use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Instant;

/// The most calls waiting for the worker; one more waits for room (counted).
const MOST_QUEUED: usize = 64;

/// Whether `value` asks for the switch: `1`, `on`, `true`, `yes`.
fn asks(value: Option<&str>) -> bool {
    value.map(str::trim).is_some_and(|v| {
        v == "1" || v.eq_ignore_ascii_case("on") || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("yes")
    })
}

/// Whether `LARP_SUBMIT_AHEAD` is on (read once, said once in the log).
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let asked = asks(std::env::var("LARP_SUBMIT_AHEAD").ok().as_deref());
        if asked && !crate::host::late() {
            tracing::warn!(
                "submit ahead (LARP_SUBMIT_AHEAD=1): off, late submission is off (LARP_GPU_TIMING)"
            );
            return false;
        }
        if asked {
            tracing::info!(
                "submit ahead (LARP_SUBMIT_AHEAD=1): on; the title's submissions, queue signals and waits are \
                 prepared and sent in order on larp-submit-ahead, ExecuteCommandLists returns once the lists are taken"
            );
        } else {
            tracing::info!("submit ahead (LARP_SUBMIT_AHEAD): off; submissions are prepared on the title's thread");
        }
        asked
    })
}

/// A call waiting for `larp-submit-ahead`.
enum Work {
    /// A title submission, its lists taken.
    Lists(crate::queue::Ahead),
    /// A queue `Signal` or `Wait`.
    Call(Box<dyn FnOnce() + Send>),
}

/// The calls waiting, in order, and how many were given and have run.
struct Line {
    queue: VecDeque<(Work, Instant)>,
    pushed: u64,
    done: u64,
}

static LINE: Mutex<Line> = Mutex::new(Line {
    queue: VecDeque::new(),
    pushed: 0,
    done: 0,
});
/// Told when a call is given to [`LINE`].
static GIVEN: Condvar = Condvar::new();
/// Told when the worker has run a call (drains, a full line).
static RAN: Condvar = Condvar::new();
/// The title's calls are given to [`LINE`] one at a time, their lists taken
/// under it: two threads' submissions keep the order of their calls.
static ADMISSION: Mutex<()> = Mutex::new(());

thread_local! {
    /// On `larp-submit-ahead`.
    static WORKER: Cell<bool> = const { Cell::new(false) };
}

fn lock<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Why the title's thread waited for the worker ([`drain`]).
#[derive(Clone, Copy)]
pub(crate) enum Drain {
    Present = 0,
    Fence = 1,
    Release = 2,
    Other = 3,
}

// The counts since the last line.
const CALLS: usize = 0;
const LISTS: usize = 1;
const OTHER: usize = 2;
const TAKE_US: usize = 3;
const RUN_US: usize = 4;
const DELAY_US: usize = 5;
const DELAY_MOST_US: usize = 6;
const QUEUED_MOST: usize = 7;
const FULL: usize = 8;
const FULL_US: usize = 9;
const RUNS: usize = 10;
/// Drains that waited and their microseconds, by [`Drain`] (two each).
const DRAINS: usize = 11;
/// Calls begun more than [`LATE_US`] after they were given.
const LATE: usize = DRAINS + 8;
const N: usize = LATE + 1;

/// Half a frame at 60 frames a second.
const LATE_US: u64 = 8_000;

static STATS: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];

fn add(i: usize, n: u64) {
    STATS[i].fetch_add(n, Relaxed);
}

/// Starts `larp-submit-ahead` once; false if it could not be (calls then
/// run on the caller's thread).
fn started() -> bool {
    static STARTED: OnceLock<bool> = OnceLock::new();
    *STARTED.get_or_init(|| match std::thread::Builder::new().name("larp-submit-ahead".into()).spawn(worker) {
        Ok(_) => true,
        Err(e) => {
            tracing::warn!(error = %e, "submit ahead (LARP_SUBMIT_AHEAD): no worker thread; calls run in place");
            false
        }
    })
}

/// Gives `work` to the worker, behind what it was given before.
fn push(work: Work) {
    if !started() {
        run(work);
        return;
    }
    let mut line = lock(&LINE);
    if line.queue.len() >= MOST_QUEUED {
        let began = Instant::now();
        let _waiting = crate::stall::doing(crate::stall::Doing::LineWait, 0);
        add(FULL, 1);
        while line.queue.len() >= MOST_QUEUED {
            line = RAN.wait(line).unwrap_or_else(|e| e.into_inner());
        }
        add(FULL_US, began.elapsed().as_micros() as u64);
    }
    line.queue.push_back((work, Instant::now()));
    line.pushed += 1;
    STATS[QUEUED_MOST].fetch_max(line.queue.len() as u64, Relaxed);
    drop(line);
    GIVEN.notify_one();
}

/// `prepare` (which takes the title's lists) and the giving of what it
/// makes, under [`ADMISSION`].
fn push_prepared(prepare: impl FnOnce() -> Work) {
    let waiting = crate::stall::doing(crate::stall::Doing::LineWait, 0);
    let admission = lock(&ADMISSION);
    drop(waiting);
    push(prepare());
    drop(admission);
}

/// A title submission: `take` takes its lists on the caller's thread; the
/// rest is the worker's.
pub(crate) fn push_lists(take: impl FnOnce() -> crate::queue::Ahead) {
    let began = Instant::now();
    push_prepared(|| {
        let ahead = take();
        add(CALLS, 1);
        add(LISTS, ahead.lists() as u64);
        Work::Lists(ahead)
    });
    add(TAKE_US, began.elapsed().as_micros() as u64);
}

/// A queue call, run by the worker behind what it was given before.
pub(crate) fn push_call(call: impl FnOnce() + Send + 'static) {
    add(OTHER, 1);
    push_prepared(|| Work::Call(Box::new(call)));
}

/// Waits until every call given before this one has run. Nothing when the
/// switch is off, or on the worker itself.
pub(crate) fn drain(why: Drain) {
    if !on() || WORKER.get() {
        return;
    }
    wait_all(why);
}

fn wait_all(why: Drain) {
    let began = Instant::now();
    let _waiting = crate::stall::doing(crate::stall::Doing::LineWait, why as u64);
    // A call being given (its lists being taken) counts as given before.
    let admission = lock(&ADMISSION);
    let mut line = lock(&LINE);
    let target = line.pushed;
    drop(admission);
    if line.done >= target {
        return;
    }
    while line.done < target {
        line = RAN.wait(line).unwrap_or_else(|e| e.into_inner());
    }
    drop(line);
    add(DRAINS + 2 * why as usize, 1);
    add(DRAINS + 2 * why as usize + 1, began.elapsed().as_micros() as u64);
}

fn run(work: Work) {
    match work {
        Work::Lists(ahead) => ahead.run(),
        Work::Call(call) => call(),
    }
}

/// `larp-submit-ahead`: runs the calls in the order they were given.
fn worker() {
    WORKER.set(true);
    crate::host::frame_thread();
    loop {
        let (work, at) = {
            let mut line = lock(&LINE);
            loop {
                if let Some(next) = line.queue.pop_front() {
                    break next;
                }
                let _idle = crate::stall::doing(crate::stall::Doing::Idle, 0);
                line = GIVEN.wait(line).unwrap_or_else(|e| e.into_inner());
            }
        };
        // Room in the line for a title thread that waits for it.
        RAN.notify_all();
        let delay = at.elapsed().as_micros() as u64;
        add(RUNS, 1);
        add(DELAY_US, delay);
        STATS[DELAY_MOST_US].fetch_max(delay, Relaxed);
        if delay > LATE_US {
            add(LATE, 1);
        }
        let began = Instant::now();
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(work))).is_err() {
            // As at the title's calls, where a panic cannot unwind: the run ends.
            tracing::error!("submit ahead (LARP_SUBMIT_AHEAD): a title queue call panicked on larp-submit-ahead");
            std::process::abort();
        }
        add(RUN_US, began.elapsed().as_micros() as u64);
        lock(&LINE).done += 1;
        RAN.notify_all();
    }
}

/// The line of the frame-rate line's beat, over `frames` frames.
pub(crate) fn line(frames: f64) {
    if !on() || frames <= 0.0 {
        return;
    }
    let s: [u64; N] = std::array::from_fn(|i| STATS[i].swap(0, Relaxed));
    let per = |v: u64| v as f64 / frames;
    let ms = |us: u64| us as f64 / 1e3 / frames;
    let drain = |d: Drain| (per(s[DRAINS + 2 * d as usize]), ms(s[DRAINS + 2 * d as usize + 1]));
    let (present, fence, release, other) =
        (drain(Drain::Present), drain(Drain::Fence), drain(Drain::Release), drain(Drain::Other));
    tracing::info!(
        "submit ahead, a frame over {frames:.0} frames: {:.1} submissions ({:.1} lists) and {:.1} signals and waits; \
         on the title's threads {:.3} ms taking the lists, waiting {:.3} ms at present ({:.1}), {:.3} at a fence \
         ({:.1}), {:.3} at a queue's release ({:.1}), {:.3} elsewhere ({:.1}), {:.3} for room in a full line ({:.1}); \
         on larp-submit-ahead {:.3} ms running them, begun {:.3} ms after given on average and {:.3} at most, \
         {} over 8 ms late; at most {} waiting",
        per(s[CALLS]),
        per(s[LISTS]),
        per(s[OTHER]),
        ms(s[TAKE_US]),
        present.1,
        present.0,
        fence.1,
        fence.0,
        release.1,
        release.0,
        other.1,
        other.0,
        ms(s[FULL_US]),
        per(s[FULL]),
        ms(s[RUN_US]),
        s[DELAY_US] as f64 / 1e3 / s[RUNS].max(1) as f64,
        s[DELAY_MOST_US] as f64 / 1e3,
        s[LATE],
        s[QUEUED_MOST],
    );
}

#[cfg(test)]
pub(crate) fn test_guard() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    lock(&LOCK)
}

/// [`drain`] whatever the switch says (tests).
#[cfg(test)]
pub(crate) fn drain_always(why: Drain) {
    wait_all(why);
}

#[cfg(test)]
mod tests {
    use super::{Drain, Work, asks, push_call, push_prepared, wait_all};
    use std::sync::{Arc, Mutex, mpsc};

    #[test]
    fn the_switch_takes_on_words_only() {
        for v in ["1", " 1 ", "on", "ON", "true", "yes"] {
            assert!(asks(Some(v)), "{v}");
        }
        for v in ["0", "off", "", "2", "no"] {
            assert!(!asks(Some(v)), "{v}");
        }
        assert!(!asks(None));
    }

    #[test]
    fn a_call_given_while_lists_are_taken_runs_after_them() {
        let _serial = super::test_guard();
        wait_all(Drain::Other);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (entered_tx, entered_rx) = mpsc::channel();
        let (go_tx, go_rx) = mpsc::channel::<()>();
        let submit_seen = Arc::clone(&seen);
        let preparing = std::thread::spawn(move || {
            push_prepared(|| {
                let _ = entered_tx.send(());
                let _ = go_rx.recv();
                Work::Call(Box::new(move || submit_seen.lock().unwrap().push("submit")))
            });
        });
        entered_rx.recv().unwrap();
        assert!(super::ADMISSION.try_lock().is_err());
        let signal_seen = Arc::clone(&seen);
        let trailing = std::thread::spawn(move || push_call(move || signal_seen.lock().unwrap().push("signal")));
        drop(go_tx);
        preparing.join().unwrap();
        trailing.join().unwrap();
        wait_all(Drain::Other);
        assert_eq!(*seen.lock().unwrap(), vec!["submit", "signal"]);
    }

    #[test]
    fn calls_run_in_order_past_a_full_line_and_a_drain_waits_for_them() {
        let _serial = super::test_guard();
        wait_all(Drain::Other);
        let (entered_tx, entered_rx) = mpsc::channel();
        let (go_tx, go_rx) = mpsc::channel::<()>();
        push_call(move || {
            let _ = entered_tx.send(());
            let _ = go_rx.recv();
        });
        entered_rx.recv().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        for i in 0..super::MOST_QUEUED {
            let seen = Arc::clone(&seen);
            push_call(move || seen.lock().unwrap().push(i));
        }
        // One more than the line holds: its giver waits for room.
        let last_seen = Arc::clone(&seen);
        let giver = std::thread::spawn(move || push_call(move || last_seen.lock().unwrap().push(super::MOST_QUEUED)));
        drop(go_tx);
        giver.join().unwrap();
        wait_all(Drain::Other);
        assert_eq!(*seen.lock().unwrap(), (0..=super::MOST_QUEUED).collect::<Vec<_>>());
    }
}
