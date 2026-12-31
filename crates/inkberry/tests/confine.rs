//! What a picture process can no longer do, and what it still can. Every test starts itself again,
//! because nobody gets out of the filter.

#![cfg(all(target_os = "linux", target_arch = "aarch64"))]
#![allow(unsafe_code)] // Rust has no other way to make some of these calls.

use std::fs::{self, File};
use std::hint::black_box;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::os::unix::net::UnixStream;
use std::os::unix::process::{CommandExt, ExitStatusExt, parent_id};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;
use std::{env, ptr, thread};

use inkberry::job::confine::{CONFINES, confine};

const INSIDE: &str = "INKBERRY_TEST_INSIDE";

/// Starts the test `name` once more.
fn start(name: &str) -> Child {
    Command::new(env::current_exe().unwrap())
        .args([name, "--exact", "--nocapture"])
        .env(INSIDE, "")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Runs the test `name` once more and gives what became of it. None: this is that second run.
fn again(name: &str, input: &[u8]) -> Option<Output> {
    if env::var_os(INSIDE).is_some() {
        return None;
    }
    let mut test = start(name);
    test.stdin.take().unwrap().write_all(input).unwrap();
    Some(test.wait_with_output().unwrap())
}

fn assert_passed(output: &Output) {
    let text = String::from_utf8_lossy(&output.stdout);
    let is_passed = output.status.success() && text.contains("1 passed");
    assert!(is_passed, "{output:?}");
}

fn call(result: libc::c_long) -> io::Result<()> {
    match result {
        -1 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

/// Everything that a script could try after it has broken out of its engine.
fn attempts(to: SocketAddr) -> Vec<(&'static str, io::Result<()>)> {
    let file = env::temp_dir().join(format!("inkberry-confine-{}", std::process::id()));
    let parent = parent_id() as libc::pid_t;
    let exec = libc::PROT_READ | libc::PROT_EXEC;
    let private = libc::MAP_PRIVATE | libc::MAP_ANONYMOUS;
    // SAFETY: none of these calls touches memory of this process. The child of `fork` ends at once,
    // and signal 0 only asks whether a signal could be sent.
    let raw = unsafe {
        let page = libc::mmap(ptr::null_mut(), 4096, libc::PROT_READ, private, -1, 0);
        assert_ne!(
            page,
            libc::MAP_FAILED,
            "memory without a program is allowed"
        );
        let fork = match libc::fork() {
            0 => libc::_exit(0),
            child => call(child.into()),
        };
        let code = libc::mmap(ptr::null_mut(), 4096, exec, private, -1, 0);
        [
            ("fork", fork),
            (
                "ptrace",
                call(libc::ptrace(libc::PTRACE_CONT, parent, 0, 0)),
            ),
            ("kill", call(libc::kill(parent, 0).into())),
            (
                "tgkill",
                call(libc::syscall(libc::SYS_tgkill, parent, parent, 0)),
            ),
            (
                "io_uring",
                call(libc::syscall(libc::SYS_io_uring_setup, 8, 0)),
            ),
            ("new memory for a program", call(code as libc::c_long)),
            (
                "old memory for a program",
                call(libc::mprotect(page, 4096, exec).into()),
            ),
        ]
    };
    let safe = [
        ("read a file", File::open("/etc/passwd").map(drop)),
        ("write a file", fs::write(&file, "x")),
        ("list a folder", fs::read_dir("/").map(drop)),
        ("ask by TCP", TcpStream::connect(to).map(drop)),
        ("answer by TCP", TcpListener::bind("127.0.0.1:0").map(drop)),
        ("UDP", UdpSocket::bind("127.0.0.1:0").map(drop)),
        ("a Unix socket", UnixStream::pair().map(drop)),
        ("a program", Command::new("/bin/true").status().map(drop)),
    ];
    let _ = fs::remove_file(file); // there is none if all is well
    raw.into_iter().chain(safe).collect()
}

fn is_refused(result: &io::Result<()>) -> bool {
    let error = result.as_ref().err();
    error.is_some_and(|error| error.raw_os_error() == Some(libc::EPERM))
}

#[test]
fn nothing_outside_can_be_reached() {
    const { assert!(CONFINES) };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = listener.local_addr().unwrap();
    if let Some(output) = again("nothing_outside_can_be_reached", b"") {
        assert_passed(&output);
        // Without the filter they are not refused, so it was the filter. A container refuses
        // `io_uring` by itself.
        for (what, result) in attempts(to) {
            assert!(!is_refused(&result) || what == "io_uring", "{what}");
        }
        return;
    }
    confine().unwrap();
    for (what, result) in attempts(to) {
        assert!(is_refused(&result), "{what}: {result:?}");
    }
    let error = Command::new("/bin/true").exec();
    assert_eq!(error.raw_os_error(), Some(libc::EPERM), "another program");
    let large = Vec::<u8>::new().try_reserve_exact(200 << 20);
    assert!(large.is_err(), "too much memory");
}

#[test]
fn the_filter_holds_in_every_thread() {
    if let Some(output) = again("the_filter_holds_in_every_thread", b"") {
        return assert_passed(&output);
    }
    let open = || File::open("/etc/passwd").map(drop);
    assert!(open().is_ok());
    confine().unwrap();
    let inner = move || thread::spawn(open).join().unwrap();
    let results = [open(), inner(), thread::spawn(inner).join().unwrap()];
    assert!(results.iter().all(is_refused), "{results:?}");
}

#[test]
fn what_a_picture_needs_works() {
    let input = [7; 100_000];
    if let Some(output) = again("what_a_picture_needs_works", &input) {
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(errors.contains("a panic on purpose"), "{output:?}");
        let refused = "memory allocation of 209715200 bytes failed";
        assert!(errors.contains(refused), "{output:?}");
        assert!(output.status.signal().is_some(), "it aborts: {output:?}");
        return;
    }
    confine().unwrap();
    let work = || {
        let stack = black_box([1_u8; 6 << 20]);
        let data = black_box(vec![1_u8; 20 << 20]);
        let mut input = Vec::new();
        io::stdin().read_to_end(&mut input).unwrap();
        thread::sleep(Duration::from_millis(1));
        (stack[stack.len() - 1] + data[data.len() - 1], input.len())
    };
    let thread = thread::Builder::new().stack_size(8 << 20);
    assert_eq!(thread.spawn(work).unwrap().join().unwrap(), (2, 100_000));
    let panics = thread::spawn(|| panic!("a panic on purpose"));
    assert!(panics.join().is_err());
    black_box(Vec::<u8>::with_capacity(200 << 20));
}

/// A stopped process goes on by a call of its own, `restart_syscall`.
#[test]
fn a_stop_does_not_end_a_wait() {
    if env::var_os(INSIDE).is_none() {
        let mut test = start("a_stop_does_not_end_a_wait");
        let mut lines = BufReader::new(test.stdout.take().unwrap()).lines();
        assert!(lines.any(|line| line.unwrap().contains("waiting")));
        let id = test.id() as libc::pid_t;
        for signal in [libc::SIGSTOP, libc::SIGCONT] {
            thread::sleep(Duration::from_millis(200));
            // SAFETY: the process is ours and has not been waited for.
            call(unsafe { libc::kill(id, signal) }.into()).unwrap();
        }
        let is_passed = lines.any(|line| line.unwrap().contains("1 passed"));
        let output = test.wait_with_output().unwrap();
        assert!(is_passed && output.status.success(), "{output:?}");
        return;
    }
    confine().unwrap();
    let long = Duration::from_secs(1);
    let (_sender, receiver) = channel::<()>();
    let other = thread::spawn(move || receiver.recv_timeout(long));
    println!("waiting");
    thread::sleep(long);
    assert_eq!(other.join().unwrap(), Err(RecvTimeoutError::Timeout));
}

/// What the program has open, such as connections and the devices of the panel, stays with it.
#[test]
fn a_picture_process_inherits_nothing() {
    let _file = File::open("/etc/passwd").unwrap();
    let _listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut job = Command::new(env!("CARGO_BIN_EXE_inkberry"))
        .arg("job")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let open = fs::read_dir(format!("/proc/{}/fd", job.id())).unwrap();
    let open = open.filter_map(|file| fs::read_link(file.unwrap().path()).ok());
    let open: Vec<_> = open.map(|to| to.display().to_string()).collect();
    job.kill().unwrap();
    job.wait().unwrap();
    let is_ours = |to: &String| to == "/etc/passwd" || to.starts_with("socket:");
    assert!(!open.iter().any(is_ours), "{open:?}");
}
