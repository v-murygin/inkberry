//! Stops a runaway job before it takes the memory of the whole board.

#![allow(unsafe_code)] // An allocator cannot be written without it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

// Monty reads there how much a script takes. Its limit does nothing if nobody counts.
#[cfg(feature = "python")]
use monty_types::LIVE_MEMORY as LIVE;

#[global_allocator]
static ALLOCATOR: Limited = Limited;

#[cfg(not(feature = "python"))]
static LIVE: AtomicUsize = AtomicUsize::new(0);
static LIMIT: AtomicUsize = AtomicUsize::new(usize::MAX);
static HIT: AtomicBool = AtomicBool::new(false);

/// Allows this process to hold `bytes` of memory allocated by Rust. At first there is no limit.
/// QuickJS allocates past this and has a limit of its own.
pub fn set(bytes: usize) {
    LIMIT.store(bytes, Relaxed);
}

/// Whether an allocation was refused.
pub fn hit() -> bool {
    HIT.load(Relaxed)
}

/// The system's allocator, which returns null when the limit would be passed.
struct Limited;

// SAFETY: every call goes to `System` unchanged, or returns null, which means a failed allocation.
unsafe impl GlobalAlloc for Limited {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        grow(layout.size(), || unsafe { System.alloc(layout) })
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        grow(layout.size(), || unsafe { System.alloc_zeroed(layout) })
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) };
        LIVE.fetch_sub(layout.size(), Relaxed);
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let old = layout.size();
        let moved = grow(size.saturating_sub(old), || unsafe {
            System.realloc(pointer, layout, size)
        });
        if !moved.is_null() {
            LIVE.fetch_sub(old.saturating_sub(size), Relaxed);
        }
        moved
    }
}

/// Counts `bytes` more and calls `allocate`, if the limit allows it.
fn grow(bytes: usize, allocate: impl FnOnce() -> *mut u8) -> *mut u8 {
    let limit = LIMIT.load(Relaxed);
    let grown = |live: usize| live.checked_add(bytes).filter(|&live| live <= limit);
    if LIVE.try_update(Relaxed, Relaxed, grown).is_err() {
        HIT.store(true, Relaxed);
        return ptr::null_mut();
    }
    let pointer = allocate();
    if pointer.is_null() {
        LIVE.fetch_sub(bytes, Relaxed);
        HIT.store(true, Relaxed);
    }
    pointer
}
