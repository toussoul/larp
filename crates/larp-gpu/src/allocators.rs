//! The host's command allocators, shared by the lists a thread records one
//! after another in a frame.
//!
//! D3D12's rules: an allocator backs any number of lists, but only one of
//! them may be recording at a time; it may be reset only once the card
//! runs no list recorded from it; a list may be reset onto any allocator of
//! its type once it is closed, its earlier submission still running or
//! not. Its memory grows with what is recorded and is reused, not given
//! back, at its reset.
//!
//! So an allocator is taken by a thread for the frame (`crate::queue`'s
//! presents) it is taken in, and every list that thread opens in that frame
//! records from it while no other list is recording from it (a second list
//! the thread has open at the same time takes a second allocator). Each
//! list opened on it holds a [`Lease`] until its recording is done with:
//! the list is opened again (its submission has finished by then), given
//! back once its flight has landed, or dropped. When the frame has moved on
//! and every lease is back, the allocator is reset and kept for the next
//! thread that needs one; one that no list was opened on for about five
//! minutes is released, with the memory it grew to, and one used for about
//! five minutes is released at its reset and made again. The lists the
//! card may still run hold their leases, and only those: that is what keeps
//! an allocator from being reset under them, whichever thread recorded,
//! submitted or landed them.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use windows::Win32::Graphics::Direct3D12::*;

/// The kinds of allocator: for direct lists (both host queues run them,
/// `crate::queues::COMPUTE_TYPE`) and for the copy queue's.
pub(crate) const DIRECT: usize = 0;
pub(crate) const COPY: usize = 1;
const KINDS: [D3D12_COMMAND_LIST_TYPE; 2] = [D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_LIST_TYPE_COPY];

/// One allocator and what it is used for.
struct Pooled {
    allocator: ID3D12CommandAllocator,
    kind: usize,
    /// The frame it was made in, for its renewal ([`RENEW_FRAMES`]).
    born: u64,
    state: Mutex<State>,
}

// SAFETY: D3D12 allocators may be used from any thread; every use of this
// one (a list opened on it, its reset) is claimed under `state` first, so
// two threads never use it at once.
unsafe impl Send for Pooled {}
// SAFETY: as above.
unsafe impl Sync for Pooled {}

#[derive(Default)]
struct State {
    /// Leases out: lists recorded from it since its reset whose recording
    /// is not done with.
    leases: u32,
    /// One of those lists is recording.
    recording: bool,
    /// In a thread's allocators for the frame ([`Taken`]): lists may still
    /// be opened on it.
    taken: bool,
    /// The last frame a list was opened on it, for the counts.
    frame: u64,
    /// Lists opened on it since its reset (each one a command buffer the
    /// allocator keeps, under vkd3d-proton), for the counts.
    lists: u32,
    /// The most lists opened on it between two of its resets: about the
    /// command buffers it keeps.
    most: u32,
    /// The thread that took it last ([`thread_number`]; 0 for none).
    owner: u64,
}

/// A number for the calling thread, for [`State::owner`].
fn thread_number() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    thread_local! {
        static NUMBER: u64 = NEXT.fetch_add(1, Relaxed);
    }
    NUMBER.try_with(|n| *n).unwrap_or(0)
}

impl Drop for Pooled {
    fn drop(&mut self) {
        COUNTS[ALIVE].fetch_sub(1, Relaxed);
    }
}

/// What a list holds of the allocator it was opened on, until its recording
/// is done with: dropped, it gives the allocator back.
pub(crate) struct Lease {
    pooled: Arc<Pooled>,
    /// The list is recording (opened and not closed yet).
    recording: AtomicBool,
}

impl Lease {
    /// The list was closed: the allocator may take another list.
    pub(crate) fn closed(&self) {
        if self.recording.swap(false, Relaxed) {
            lock(&self.pooled).recording = false;
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        let mut state = lock(&self.pooled);
        if *self.recording.get_mut() {
            state.recording = false;
        }
        state.leases -= 1;
        if state.leases == 0 && !state.taken {
            drop(state);
            free(self.pooled.clone());
        }
    }
}

fn lock(pooled: &Pooled) -> std::sync::MutexGuard<'_, State> {
    pooled.state.lock().unwrap_or_else(|e| e.into_inner())
}

/// Allocators reset, with no list recorded from them, by kind.
static FREE: Mutex<[Vec<Arc<Pooled>>; 2]> = Mutex::new([Vec::new(), Vec::new()]);

/// Frames a reset allocator is kept with no list opened on it before it is
/// released (about five minutes at 60 frames a second). An allocator keeps
/// the memory its lists grew to (under RADV, each command buffer's own
/// blocks in the card's memory the processor reads, which no pool of ours
/// counts): one made for a busy moment (a cut scene, a new area) would hold
/// it for good.
const IDLE_FRAMES: u64 = 18_000;

/// The last frame [`trim`] ran in.
static TRIMMED_IN: AtomicU64 = AtomicU64::new(0);

/// Releases the reset allocators no list was opened on for
/// [`IDLE_FRAMES`], once a frame. They are taken from the top of
/// [`FREE`] (the last given back), so those left at its bottom are the
/// ones the frames no longer need.
fn trim(frame: u64) {
    if TRIMMED_IN.swap(frame, Relaxed) == frame {
        return;
    }
    let mut idle = Vec::new();
    {
        let mut free = FREE.lock().unwrap_or_else(|e| e.into_inner());
        for kept in free.iter_mut() {
            let (old, young): (Vec<_>, Vec<_>) =
                std::mem::take(kept).into_iter().partition(|p| lock(p).frame + IDLE_FRAMES < frame);
            *kept = young;
            idle.extend(old);
        }
    }
    COUNTS[TRIMMED].fetch_add(idle.len() as u64, Relaxed);
    // Released out of the lock: nothing else holds them (no thread takes
    // them, no list is on them).
    drop(idle);
}

/// Frames an allocator is used for before it is released at its reset and
/// a new one made in its place (about five minutes at 60 frames a second).
/// A reset allocator keeps its command buffers (under vkd3d-proton, about a
/// hundred to one of ours), each at the most it held, and under RADV each
/// with blocks of its own in the card's memory the processor reads: two
/// gigabytes after twenty minutes, which grew with the play and which no
/// pool of ours counts. Made again, it holds what the last five minutes
/// needed.
const RENEW_FRAMES: u64 = 18_000;

/// Frames between two renewals, so that allocators made together are not
/// all made again in one frame.
const RENEW_SPACING: u64 = 30;

/// Since the last report: the most lists opened on one allocator between
/// two of its resets.
static MOST_LISTS: AtomicU64 = AtomicU64::new(0);

/// The last frame an allocator was renewed in.
static RENEWED_IN: AtomicU64 = AtomicU64::new(0);

/// `pooled`, free to reset, is old enough to be released instead (and no
/// other was in the last [`RENEW_SPACING`] frames): it is, and the next
/// [`take`] makes a new one.
fn renewed(pooled: &Pooled) -> bool {
    let frame = crate::queue::presented();
    if frame < pooled.born + RENEW_FRAMES {
        return false;
    }
    let last = RENEWED_IN.load(Relaxed);
    if frame < last + RENEW_SPACING || RENEWED_IN.compare_exchange(last, frame, Relaxed, Relaxed).is_err() {
        return false;
    }
    COUNTS[RENEWED].fetch_add(1, Relaxed);
    true
}

/// Resets an allocator no lease and no thread holds and keeps it for reuse,
/// or releases it when it is due for renewal ([`renewed`]).
/// (Nothing else can reach it: no thread takes it, no list is on it.)
fn free(pooled: Arc<Pooled>) {
    let lists = {
        let mut state = lock(&pooled);
        let lists = std::mem::take(&mut state.lists);
        state.most = state.most.max(lists);
        lists
    };
    MOST_LISTS.fetch_max(u64::from(lists), Relaxed);
    if renewed(&pooled) {
        return;
    }
    // SAFETY: every list recorded from it since its reset gave its lease
    // back: none is recording, and none the card may still run.
    if let Err(e) = unsafe { pooled.allocator.Reset() } {
        crate::host::fail(format_args!("a command allocator did not reset ({e})"));
    }
    COUNTS[RESET].fetch_add(1, Relaxed);
    let kind = pooled.kind;
    FREE.lock().unwrap_or_else(|e| e.into_inner())[kind].push(pooled);
}

/// A thread's allocators for the frame, by kind.
struct Taken {
    frame: u64,
    by_kind: [Vec<Arc<Pooled>>; 2],
}

impl Taken {
    /// The frame moved on (or the thread ends): its allocators take no
    /// more lists, and those with no lease out are reset.
    fn let_go(&mut self) {
        for pooled in self.by_kind.iter_mut().flat_map(std::mem::take) {
            let mut state = lock(&pooled);
            state.taken = false;
            if state.leases == 0 {
                drop(state);
                free(pooled);
            }
        }
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        self.let_go();
    }
}

thread_local! {
    static TAKEN: RefCell<Taken> = const { RefCell::new(Taken { frame: 0, by_kind: [Vec::new(), Vec::new()] }) };
}

/// Opens a list on an allocator of `kind` of this thread's (`with` resets a
/// list onto it, or makes one on it): the lease it holds, and what `with`
/// gave.
fn open_with<T>(
    kind: usize,
    with: impl FnOnce(&ID3D12CommandAllocator) -> windows::core::Result<T>,
) -> windows::core::Result<(Lease, T)> {
    let frame = crate::queue::presented();
    let pooled = TAKEN
        .try_with(|taken| -> windows::core::Result<Arc<Pooled>> {
            let mut taken = taken.borrow_mut();
            if taken.frame != frame {
                taken.let_go();
                taken.frame = frame;
                trim(frame);
            }
            let found = taken.by_kind[kind].iter().find(|p| claim(p, frame)).cloned();
            match found {
                Some(p) => Ok(p),
                None => {
                    let p = take(kind, true)?;
                    claim(&p, frame);
                    taken.by_kind[kind].push(p.clone());
                    Ok(p)
                }
            }
        })
        .unwrap_or_else(|_| {
            // The thread is ending: one allocator for this list alone.
            let p = take(kind, false)?;
            claim(&p, frame);
            Ok(p)
        })?;
    let lease = Lease { pooled, recording: AtomicBool::new(true) };
    COUNTS[LISTS].fetch_add(1, Relaxed);
    let made = with(&lease.pooled.allocator)?;
    Ok((lease, made))
}

/// Claims `pooled` for a list to record on, if none is recording on it.
fn claim(pooled: &Pooled, frame: u64) -> bool {
    let mut state = lock(pooled);
    if state.recording {
        return false;
    }
    state.recording = true;
    state.leases += 1;
    state.lists += 1;
    if state.frame != frame {
        state.frame = frame;
        COUNTS[USED].fetch_add(1, Relaxed);
    }
    true
}

/// A reset allocator of `kind`, kept or made, taken by a thread (`taken`)
/// or by one list alone.
///
/// A kept one is the last this thread gave back, if it gave one back, else
/// the one that keeps the fewest command buffers. An allocator keeps as
/// many as the most lists ever opened on it between two resets, each at
/// the most it held: one thread of the title records about a hundred lists
/// a frame, most a few, and with kept allocators handed to any thread, each
/// of them came to keep a hundred (some four thousand command buffers, in
/// the card's memory the processor reads, under RADV, for some 225 lists a
/// frame).
fn take(kind: usize, taken: bool) -> windows::core::Result<Arc<Pooled>> {
    let kept = {
        let me = thread_number();
        let mut free = FREE.lock().unwrap_or_else(|e| e.into_inner());
        let free = &mut free[kind];
        let at = free.iter().rposition(|p| me != 0 && lock(p).owner == me).or_else(|| {
            (0..free.len()).min_by_key(|&i| lock(&free[i]).most)
        });
        at.map(|i| free.remove(i))
    };
    let pooled = match kept {
        Some(p) => p,
        None => {
            let Some(host) = crate::host::host() else {
                return Err(windows::core::Error::empty());
            };
            crate::made::at(if kind == COPY { "copy command allocator" } else { "command allocator" }, 0);
            // SAFETY: plain object creation.
            let allocator: ID3D12CommandAllocator = unsafe { host.device.CreateCommandAllocator(KINDS[kind]) }?;
            COUNTS[ALIVE].fetch_add(1, Relaxed);
            Arc::new(Pooled { allocator, kind, born: crate::queue::presented(), state: Mutex::default() })
        }
    };
    {
        let mut state = lock(&pooled);
        state.taken = taken;
        state.owner = thread_number();
    }
    Ok(pooled)
}

/// Opens the closed list `list`, of `kind`, for recording on one of this
/// thread's allocators: the lease it holds until its recording is done
/// with. The list's earlier submission need not have finished.
pub(crate) fn open(kind: usize, list: &ID3D12GraphicsCommandList) -> windows::core::Result<Lease> {
    // SAFETY: a closed list of ours, onto an allocator of its type no other
    // list is recording on.
    open_with(kind, |allocator| unsafe { list.Reset(allocator, None) }).map(|(lease, ())| lease)
}

/// A new list of `kind`, open for recording on one of this thread's
/// allocators, and its lease.
pub(crate) fn create(kind: usize, device: &ID3D12Device) -> windows::core::Result<(Lease, ID3D12GraphicsCommandList)> {
    // SAFETY: plain object creation, on an allocator of its type no other
    // list is recording on.
    open_with(kind, |allocator| unsafe { device.CreateCommandList(0, KINDS[kind], allocator, None) })
}

/// A new list of `kind`, closed, on no allocator ([`open`] opens it).
pub(crate) fn closed_list(kind: usize, device: &ID3D12Device) -> windows::core::Result<ID3D12GraphicsCommandList> {
    use windows::core::Interface;
    // SAFETY: plain object creation.
    unsafe { device.cast::<ID3D12Device4>()?.CreateCommandList1(0, KINDS[kind], D3D12_COMMAND_LIST_FLAG_NONE) }
}

const USED: usize = 0;
const RESET: usize = 1;
const LISTS: usize = 2;
const SKIPPED: usize = 3;
const ALIVE: usize = 4;
const TRIMMED: usize = 5;
const RENEWED: usize = 6;
/// Since the last report: allocators a list was opened on in a frame
/// (counted once a frame each), allocator resets, lists opened on them,
/// host lists a submission did not send as they held nothing
/// ([`skipped`]); allocators alive; and allocators released unused
/// ([`trim`]) and renewed ([`renewed`]) since the start.
static COUNTS: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];

/// For the memory line: allocators alive, of them reset and free, and those
/// released as unused and renewed since the start.
pub(crate) fn figures() -> [u64; 4] {
    let free = FREE.lock().unwrap_or_else(|e| e.into_inner()).iter().map(Vec::len).sum::<usize>();
    [COUNTS[ALIVE].load(Relaxed), free as u64, COUNTS[TRIMMED].load(Relaxed), COUNTS[RENEWED].load(Relaxed)]
}

/// A submission did not send a host list: it was given back with nothing
/// recorded since (a title list submitted again with no reset).
pub(crate) fn skipped() {
    COUNTS[SKIPPED].fetch_add(1, Relaxed);
}

/// Since the last report (diagnostics): host lists sent that hold no work
/// by `crate::host::HostList::untouched` (no draw, dispatch, copy, clear,
/// texture state or bottom-of-pipe write; barriers on no texture and state
/// alone do not count).
#[cfg(feature = "diagnostics")]
static UNTOUCHED: AtomicU64 = AtomicU64::new(0);

/// A host list with no work by that measure was sent (diagnostics).
#[cfg(feature = "diagnostics")]
pub(crate) fn sent_untouched() {
    UNTOUCHED.fetch_add(1, Relaxed);
}

/// The report's line, per frame (every build, beside the host objects
/// made).
pub(crate) fn log(frames: f64) {
    let [used, reset, lists, skipped] = [USED, RESET, LISTS, SKIPPED].map(|i| COUNTS[i].swap(0, Relaxed));
    let free = FREE.lock().unwrap_or_else(|e| e.into_inner()).iter().map(Vec::len).sum::<usize>();
    #[cfg(feature = "diagnostics")]
    let untouched = format!(
        "; host lists sent that hold no work (no draw, dispatch, copy, clear, texture state or bottom-of-pipe write) {:.1}",
        UNTOUCHED.swap(0, Relaxed) as f64 / frames
    );
    #[cfg(not(feature = "diagnostics"))]
    let untouched = "";
    let most = MOST_LISTS.swap(0, Relaxed);
    let text = format!(
        "command allocators a frame: {:.1} recorded into, {:.1} lists opened on them ({:.1} an allocator, at most {most} \
         on one between two resets), {:.1} reset; {} alive, {free} of them reset and free; host lists not sent as \
         they held nothing {:.1}{untouched}",
        used as f64 / frames,
        lists as f64 / frames,
        lists as f64 / used.max(1) as f64,
        reset as f64 / frames,
        COUNTS[ALIVE].load(Relaxed),
        skipped as f64 / frames,
    );
    if crate::hostmem::memory_log() {
        tracing::info!("{text}");
    } else {
        tracing::debug!("{text}");
    }
}
