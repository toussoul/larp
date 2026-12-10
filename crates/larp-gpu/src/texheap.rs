//! Host textures for the textures the title places, cut from heaps that
//! stay.
//!
//! A committed texture is an allocation of the graphics kernel's on
//! Microsoft's runtime, and the title places textures by the thousand a
//! second while it streams: a capture of a drive had 171,774 of them in
//! 150 s at 0.31 ms each on the title's render thread, 72% of the time of
//! its long frames. A texture placed in a heap that
//! is there already asks the kernel for nothing.
//!
//! The heaps and their pieces are D3D12 Memory Allocator's (`d3d12ma/`,
//! built by `build.rs`), behind the functions here: heaps of [`BLOCK`]
//! bytes in two pools of the layer's, by what they may hold
//! (`d3d12ma/shim.cpp` has why the pools are the layer's and their heaps of
//! one size), and a piece taken back when the host destroys the texture
//! placed in it (the piece is the texture's private data).
//!
//! Whether a heap may be made for a texture is the budget's word
//! (`crate::cardmem::may_grow`): while the card's use with one more heap is
//! at or under the target, it may; from there a texture takes free space of
//! the heaps there are, which `crate::mips` holds free by dropping kept
//! textures. A texture that finds no room there has a heap made all the
//! same, counted: it is one the title shows. A texture larger than a heap
//! has a heap of its own, counted.
//!
//! A texture that takes 128 KiB or less at the default 64 KiB is placed
//! on 4 KiB instead where the host allows it and it then takes less
//! (`d3d12ma/shim.cpp` `on_4k`): the title streams tens of thousands of
//! textures smaller than 64 KiB, and at the default each takes that. They
//! have heaps of their own, so that their coming and going leaves the
//! larger textures' heaps whole spaces.
//! Counted with the budget's line (`crate::cardmem`).
//!
//! The layer lets a texture go only once the submissions that name
//! it have finished, so a piece is not taken again while the card may use
//! it. A piece holds what the texture before it held: the levels a
//! placement shows are uploaded before they are read
//! (`crate::texevents`).

use std::ffi::c_void;
use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_DESC, D3D12_RESOURCE_STATES, ID3D12Resource};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIAdapter, IDXGIFactory4};
use windows::core::{HRESULT, Interface};

unsafe extern "C" {
    fn larp_d3d12ma_create(device: *mut c_void, adapter: *mut c_void, block: u64, heaps: *mut *mut c_void) -> HRESULT;
    fn larp_d3d12ma_texture(
        heaps: *mut c_void,
        device: *mut c_void,
        desc: *const D3D12_RESOURCE_DESC,
        state: i32,
        grow: i32,
        texture: *mut *mut c_void,
        bytes: *mut u64,
        how: *mut u32,
        saved: *mut u64,
    ) -> HRESULT;
    fn larp_d3d12ma_texture_in_layout(
        heaps: *mut c_void,
        device: *mut c_void,
        device10: *mut c_void,
        desc: *const D3D12_RESOURCE_DESC,
        layout: i32,
        clear: *const c_void,
        most: u64,
        grow: i32,
        texture: *mut *mut c_void,
        bytes: *mut u64,
        how: *mut u32,
        saved: *mut u64,
    ) -> HRESULT;
    fn larp_d3d12ma_bytes(heaps: *mut c_void, all: *mut u64, taken: *mut u64);
    fn larp_d3d12ma_blocks(heaps: *mut c_void, count: *mut u64, bytes: *mut u64);
}

/// The size of a heap of the pools': textures of up to this are cut from
/// such heaps (the allocator's own default size for its heaps).
pub(crate) const BLOCK: u64 = 64 << 20;

/// The heap size of the title's texture objects' allocator
/// ([`texture_in_layout`]), apart from the streamed textures': a heap goes
/// back to the system only once empty, and a small heap empties sooner.
/// The objects are small and short-lived: in 90 minutes of a heist and
/// drives, 322,000 of them never held more than two heaps of 16 MB. One of
/// 32 MB holds them with fewer heaps made, each a wait
/// (`crate::host::born`).
pub(crate) const OBJECT_BLOCK: u64 = 32 << 20;

/// The allocator and its pools (the shim's `Heaps`), kept for the run.
struct Allocator(*mut c_void);
// SAFETY: D3D12 Memory Allocator's allocator is made for use from any
// thread (its own locks).
unsafe impl Send for Allocator {}
// SAFETY: as above.
unsafe impl Sync for Allocator {}

static ALLOCATOR: OnceLock<Option<Allocator>> = OnceLock::new();

/// The title's texture objects' allocator, of heaps of [`OBJECT_BLOCK`].
static OBJECT_ALLOCATOR: OnceLock<Option<Allocator>> = OnceLock::new();

fn allocator(host: &crate::host::Host) -> Option<&'static Allocator> {
    made(&ALLOCATOR, host, BLOCK, "placed textures: host textures cut from D3D12 Memory Allocator's heaps")
}

fn object_allocator(host: &crate::host::Host) -> Option<&'static Allocator> {
    made(&OBJECT_ALLOCATOR, host, OBJECT_BLOCK, "texture objects in heaps: cut from D3D12 Memory Allocator's heaps")
}

fn made(
    cell: &'static OnceLock<Option<Allocator>>,
    host: &crate::host::Host,
    block: u64,
    what: &'static str,
) -> Option<&'static Allocator> {
    cell
        .get_or_init(|| {
            // SAFETY: plain queries and object creation; the allocator
            // holds the device and the adapter it is given.
            let made = unsafe {
                (|| -> windows::core::Result<Allocator> {
                    let adapter: IDXGIAdapter = CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0))?
                        .EnumAdapterByLuid(host.device.GetAdapterLuid())?;
                    let mut allocator = std::ptr::null_mut();
                    larp_d3d12ma_create(host.device.as_raw(), adapter.as_raw(), block, &mut allocator).ok()?;
                    Ok(Allocator(allocator))
                })()
            };
            match made {
                Ok(allocator) => {
                    tracing::info!(
                        "{what} of {} MB in the layer's pools, a heap made while the card's budget allows",
                        block >> 20
                    );
                    Some(allocator)
                }
                Err(e) => {
                    tracing::error!(error = %e, "{what}: no allocator: none is made");
                    None
                }
            }
        })
        .as_ref()
}

/// A host texture of `desc` (the host's layout) in `state`, placed in a
/// piece of a heap of the allocator's (module comment: whether one may be
/// made for it). `None`, said once, if the allocator or the host refuses
/// it.
#[track_caller]
pub(crate) fn texture(
    host: &crate::host::Host,
    desc: *const D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
) -> Option<ID3D12Resource> {
    let allocator = allocator(host)?;
    let mut texture = std::ptr::null_mut();
    let (mut bytes, mut how, mut saved) = (0u64, 0u32, 0u64);
    let grow = crate::cardmem::may_grow(BLOCK);
    // SAFETY: the allocator and the device are live; `desc` is a whole
    // description the caller holds; the out pointers are ours.
    let made = unsafe {
        larp_d3d12ma_texture(
            allocator.0,
            host.device.as_raw(),
            desc,
            state.0,
            grow.into(),
            &mut texture,
            &mut bytes,
            &mut how,
            &mut saved,
        )
    };
    if made.is_err() || texture.is_null() {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::error!(
                error = %windows::core::Error::from(made),
                bytes,
                "placed textures: a host texture could not be placed in a heap: none is made (said once)"
            );
        });
        return None;
    }
    // SAFETY: a texture the call made and handed us.
    Some(unsafe { placed(texture, bytes, how, saved) })
}

/// A host texture for a title's texture object, of `desc` (the host's
/// layout) made in host layout `layout` with `clear` (may be null), placed
/// in a piece of a heap as [`texture`] places one: a committed texture of
/// its own is memory at an address the card has not had, which a title slot
/// then waits for (`crate::host::born`), and the title makes them by the
/// thousand a minute while it streams (a heist or a drive: 30,000 in ten
/// minutes, waits 40% of the time). A heap is made for it only while the
/// card's use is under four fifths of its budget
/// (`crate::cardmem::may_grow_objects`); past it, one the heaps have no room
/// for, and one larger than [`OBJECT_MOST`], is `None`: a heap that stays
/// keeps its memory once the texture is gone, and the heaps had the card's
/// memory over its budget in 35 minutes of a heist. `None` too, said once,
/// if the allocator or the host refuses it. The caller makes it committed
/// then, and its memory goes back with it.
pub(crate) fn texture_in_layout(
    host: &crate::host::Host,
    device10: &windows::Win32::Graphics::Direct3D12::ID3D12Device10,
    desc: *const D3D12_RESOURCE_DESC,
    layout: i32,
    clear: *const c_void,
) -> Option<ID3D12Resource> {
    let allocator = object_allocator(host)?;
    let mut texture = std::ptr::null_mut();
    let (mut bytes, mut how, mut saved) = (0u64, 0u32, 0u64);
    let grow = crate::cardmem::may_grow_objects(OBJECT_BLOCK);
    // SAFETY: the allocator and the device are live, `device10` is the same
    // device; `desc` and `clear` (or null) are whole values the caller holds;
    // the out pointers are ours.
    let made = unsafe {
        larp_d3d12ma_texture_in_layout(
            allocator.0,
            host.device.as_raw(),
            device10.as_raw(),
            desc,
            layout,
            clear,
            OBJECT_MOST,
            grow.into(),
            &mut texture,
            &mut bytes,
            &mut how,
            &mut saved,
        )
    };
    if made.is_err() || texture.is_null() {
        OBJECTS_COMMITTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // Past the budget with no room in the heaps, or larger than a heap:
        // no heap made for it, as asked.
        if made == windows::Win32::Foundation::E_OUTOFMEMORY {
            return None;
        }
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::warn!(
                error = %windows::core::Error::from(made),
                bytes,
                "texture objects in heaps: a title's texture could not be placed in a heap: committed instead (said \
                 once)"
            );
        });
        return None;
    }
    OBJECTS_PLACED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // SAFETY: a texture the call made and handed us.
    Some(unsafe { placed(texture, bytes, how, saved) })
}

/// The most a title's texture object takes to be placed in a heap
/// ([`texture_in_layout`]): the title makes small ones by the thousand a
/// minute, and those are the waits; a large one gone leaves a hole the
/// small ones do not fill, and the heaps then hold memory no texture has
/// (a heist: the card's memory over its budget). A larger one is committed.
const OBJECT_MOST: u64 = 1 << 20;

/// Title texture objects placed in heaps ([`texture_in_layout`]).
pub(crate) static OBJECTS_PLACED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Title texture objects [`texture_in_layout`] left to be committed: no room
/// in the heaps past the budget, larger than a heap, or refused.
pub(crate) static OBJECTS_COMMITTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Whether a title's texture objects are placed in heaps
/// ([`texture_in_layout`]): `LARP_OBJECT_HEAPS`, on unless 0.
pub(crate) fn objects_in_heaps() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("LARP_OBJECT_HEAPS").map_or(true, |v| v.trim() != "0");
        tracing::info!(on, "texture objects in heaps: a title's plain textures are placed in heaps that stay, not committed (LARP_OBJECT_HEAPS)");
        on
    })
}

/// The accounting of a texture placed in a heap: `how`, `bytes` and
/// `saved` as `larp_d3d12ma_texture` gives them.
///
/// # Safety
/// `texture` is a reference to a live texture the caller owns.
unsafe fn placed(texture: *mut c_void, bytes: u64, how: u32, saved: u64) -> ID3D12Resource {
    // A heap was made for it (the pool grew, or it has a heap of its own): memory at an address the
    // card has not had (`crate::host::born`).
    if how & 8 != 0 || how & 3 == 2 {
        crate::host::born(crate::host::BORN_TEXTURE_HEAP);
    }
    match how & 3 {
        1 => crate::cardmem::add(crate::cardmem::PAST_TARGET, 1),
        2 => crate::cardmem::add(crate::cardmem::OWN_HEAP, 1),
        _ => {}
    }
    crate::cardmem::add(crate::cardmem::PLACED, 1);
    if how & 4 != 0 {
        crate::cardmem::add(crate::cardmem::PLACED_SMALL, 1);
        crate::cardmem::add(crate::cardmem::PLACED_SMALL_SAVED, saved);
    }
    crate::made::at("texture placed in a heap", bytes);
    // SAFETY: a reference the caller owns (the function's contract).
    unsafe { ID3D12Resource::from_raw(texture) }
}

/// The bytes of the heaps on the card and, of them, those in pieces taken
/// (the allocator's own counts); `None` before the first texture. A piece
/// given back is free space of its heap, for the next texture: the heap
/// itself goes back to the system only when it is empty, so letting
/// textures go lowers the second figure and, as a rule, not the card's
/// memory in use.
/// Both allocators': the streamed textures' and the texture objects'.
pub(crate) fn bytes() -> Option<[u64; 2]> {
    match (streamed_bytes(), object_bytes()) {
        (None, None) => None,
        (a, b) => {
            let [a, b] = [a.unwrap_or_default(), b.unwrap_or_default()];
            Some([a[0] + b[0], a[1] + b[1]])
        }
    }
}

/// [`bytes`] of the streamed textures' heaps alone: the free space they
/// have is theirs only (`crate::mips` holds it).
pub(crate) fn streamed_bytes() -> Option<[u64; 2]> {
    bytes_of(&ALLOCATOR)
}

/// [`bytes`] of the texture objects' heaps alone.
pub(crate) fn object_bytes() -> Option<[u64; 2]> {
    bytes_of(&OBJECT_ALLOCATOR)
}

fn bytes_of(cell: &OnceLock<Option<Allocator>>) -> Option<[u64; 2]> {
    let allocator = cell.get()?.as_ref()?;
    let (mut heaps, mut taken) = (0u64, 0u64);
    // SAFETY: the allocator is live for the run; the out pointers are ours.
    unsafe { larp_d3d12ma_bytes(allocator.0, &mut heaps, &mut taken) };
    Some([heaps, taken])
}

/// The pools' heaps, their count and bytes, and the bytes of all the
/// allocator's heaps (the rest are heaps of one texture); `None` before
/// the first texture. A pass over the heaps: for a line, not a frame.
pub(crate) fn blocks() -> Option<[u64; 3]> {
    let allocator = ALLOCATOR.get()?.as_ref()?;
    let (mut count, mut pooled, mut all, mut taken) = (0u64, 0u64, 0u64, 0u64);
    // SAFETY: the allocator is live for the run; the out pointers are ours.
    unsafe {
        larp_d3d12ma_blocks(allocator.0, &mut count, &mut pooled);
        larp_d3d12ma_bytes(allocator.0, &mut all, &mut taken);
    }
    Some([count, pooled, all])
}
