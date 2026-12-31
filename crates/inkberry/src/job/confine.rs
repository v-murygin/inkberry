//! Shuts the process that makes a picture in: no files, no network, no other programs. A script can
//! find a hole in its engine, and then this is what still holds.

#![allow(unsafe_code)] // The kernel takes a filter only from calls of the C library.

/// Whether this build shuts pictures in.
pub const CONFINES: bool = cfg!(all(target_os = "linux", target_arch = "aarch64"));

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub use filter::confine;

/// Only once, before there is any thread. An error means that the kernel refuses.
#[cfg(not(all(target_os = "linux", target_arch = "aarch64")))]
pub fn confine() -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
mod filter {
    use std::ffi::{c_int, c_long, c_uint};
    use std::mem::offset_of;
    use std::{io, ptr};

    use libc::{
        BPF_ABS, BPF_JEQ, BPF_JMP, BPF_JSET, BPF_K, BPF_LD, BPF_RET, BPF_W, EPERM,
        SECCOMP_RET_ALLOW, SECCOMP_RET_ERRNO, SECCOMP_RET_KILL_PROCESS, seccomp_data, sock_filter,
    };

    /// Much more than a picture takes. It also stops code that goes around the limit of Rust's
    /// allocator, `job::limit`.
    const MOST_DATA: libc::rlim_t = 96 << 20;
    /// From linux/audit.h: 64 bits, the low byte first.
    const ARCH: u32 = 0xc000_0000 | libc::EM_AARCH64 as u32;

    /// What is open can be used, and nothing be opened. `tgkill` is not here, because it could end
    /// the main program. `abort` does without: it ends by a trap.
    const ALLOWED: [c_long; 24] = [
        libc::SYS_read,
        libc::SYS_write,
        libc::SYS_close,
        // Memory; `mmap` and `mprotect` have a condition of their own.
        libc::SYS_brk,
        libc::SYS_munmap,
        libc::SYS_mremap,
        libc::SYS_madvise,
        // Threads.
        libc::SYS_futex,
        libc::SYS_set_robust_list,
        libc::SYS_rseq,
        libc::SYS_sched_getaffinity,
        libc::SYS_sched_yield,
        libc::SYS_getpid,
        libc::SYS_gettid,
        // The clock, and the random numbers of Rust's maps.
        libc::SYS_clock_gettime,
        libc::SYS_clock_nanosleep,
        // By it the kernel goes on with a wait after the process was stopped for a while.
        libc::SYS_restart_syscall,
        libc::SYS_getrandom,
        // The message of a stack that is full.
        libc::SYS_sigaltstack,
        libc::SYS_rt_sigaction,
        libc::SYS_rt_sigprocmask,
        libc::SYS_rt_sigreturn,
        // The end.
        libc::SYS_exit,
        libc::SYS_exit_group,
    ];

    /// Only once, before there is any thread, because the filter holds for this one and those that
    /// it starts. An error means that the kernel refuses.
    pub fn confine() -> io::Result<()> {
        let mut filter = filter();
        let program = libc::sock_fprog {
            len: filter.len() as u16,
            filter: filter.as_mut_ptr(),
        };
        let most = libc::rlimit {
            rlim_cur: MOST_DATA,
            rlim_max: MOST_DATA,
        };
        // SAFETY: there is no other thread that `tzset` could disturb, and what the pointers lead to
        // lives longer than the calls.
        unsafe {
            // Reads the file of the time zone for scripts. Later nothing could: jiff then takes the
            // zones that are built in.
            libc::tzset();
            check(libc::setrlimit(libc::RLIMIT_DATA, &most))?;
            check(libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0))?;
            // Not by the call `seccomp`, for which systemd 252 would end the process.
            check(libc::prctl(
                libc::PR_SET_SECCOMP,
                libc::SECCOMP_MODE_FILTER,
                ptr::from_ref(&program),
            ))
        }
    }

    fn check(result: c_int) -> io::Result<()> {
        match result {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }

    /// Everything that it does not allow is answered "not permitted", so that the C library can go
    /// on.
    fn filter() -> Vec<sock_filter> {
        let refuse = answer(SECCOMP_RET_ERRNO | EPERM as u32);
        let allow = answer(SECCOMP_RET_ALLOW);
        let mut filter = vec![
            load(offset_of!(seccomp_data, arch)),
            jump(BPF_JEQ, ARCH, 1, 0),
            answer(SECCOMP_RET_KILL_PROCESS), // other numbers would mean other calls
            load(offset_of!(seccomp_data, nr)),
        ];
        for call in ALLOWED {
            filter.extend([jump(BPF_JEQ, call as u32, 0, 1), allow]);
        }
        filter.extend([
            // The C library then takes `clone`, whose flags can be seen from here.
            jump(BPF_JEQ, libc::SYS_clone3 as u32, 0, 1),
            answer(SECCOMP_RET_ERRNO | libc::ENOSYS as u32),
            // A new thread and no new process.
            jump(BPF_JEQ, libc::SYS_clone as u32, 0, 4),
            load(argument(0)),
            jump(BPF_JSET, libc::CLONE_THREAD as u32, 0, 1),
            allow,
            refuse,
            // No memory that can hold a program.
            jump(BPF_JEQ, libc::SYS_mmap as u32, 1, 0),
            jump(BPF_JEQ, libc::SYS_mprotect as u32, 0, 3),
            load(argument(2)),
            jump(BPF_JSET, libc::PROT_EXEC as u32, 1, 0),
            allow,
            refuse,
        ]);
        filter
    }

    /// The place of the low half of an argument, which holds all flags.
    fn argument(number: usize) -> usize {
        offset_of!(seccomp_data, args) + number * size_of::<u64>()
    }

    fn load(place: usize) -> sock_filter {
        step(BPF_LD | BPF_W | BPF_ABS, place as u32, 0, 0)
    }

    /// Passes over so many steps if it is so, and over so many if not.
    fn jump(test: c_uint, value: u32, yes: u8, no: u8) -> sock_filter {
        step(BPF_JMP | test | BPF_K, value, yes, no)
    }

    fn answer(answer: u32) -> sock_filter {
        step(BPF_RET | BPF_K, answer, 0, 0)
    }

    fn step(code: c_uint, k: u32, jt: u8, jf: u8) -> sock_filter {
        sock_filter {
            code: code as u16,
            jt,
            jf,
            k,
        }
    }
}
