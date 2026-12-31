//! Keeps the program small between two pictures.

#![allow(unsafe_code)] // The C library has no other way to change its allocator.

/// Has the C library give what is free back to the system. By itself it keeps a store of memory for
/// each thread, and takes a picture from there as soon as another one of its size was freed. There
/// the picture stays, below some small thing that is still in use: 18 MB in place of 6 after the
/// pages have been used (`tools/memory`). With one store, and with large pieces always straight
/// from the system, nothing is left behind.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn give_back() {
    use std::ffi::c_int;

    unsafe extern "C" {
        fn mallopt(name: c_int, value: c_int) -> c_int;
    }
    // From malloc.h.
    const M_MMAP_THRESHOLD: c_int = -3;
    const M_ARENA_MAX: c_int = -8;
    // SAFETY: it takes two numbers and may be called at any time. If it refuses one, all stays as
    // it was.
    unsafe {
        mallopt(M_ARENA_MAX, 1);
        mallopt(M_MMAP_THRESHOLD, 128 * 1024);
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub fn give_back() {}

/// Gives back what is free now, also between small things that are still in use. Worth it after much
/// was dropped at once.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn trim() {
    use std::ffi::c_int;

    unsafe extern "C" {
        fn malloc_trim(pad: usize) -> c_int;
    }
    // SAFETY: it takes a number and may be called at any time.
    unsafe {
        malloc_trim(0);
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub fn trim() {}
