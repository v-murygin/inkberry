//! Alone in its file, because it measures the whole process.
#![cfg(all(target_os = "linux", target_env = "gnu"))]

use std::sync::Barrier;
use std::{fs, thread};

use inkberry::memory::give_back;

/// The memory of this process that is of no file, in KB.
fn own() -> usize {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|line| line.starts_with("RssAnon:"));
    let mut words = line.unwrap().split_whitespace();
    words.nth(1).unwrap().parse().unwrap()
}

/// Every thread makes pictures, and keeps a little of what it has made after them.
#[test]
fn free_memory_goes_back_to_the_system() {
    const THREADS: usize = 8;
    const PICTURE: usize = 800 * 480;
    give_back();
    let all_there = Barrier::new(THREADS);
    let before = own();
    let kept = thread::scope(|scope| {
        let work = || {
            all_there.wait();
            drop(vec![1_u8; PICTURE]);
            let picture = vec![1_u8; PICTURE];
            let little = vec![1_u8; 2000];
            drop(picture);
            little
        };
        let threads = [(); THREADS].map(|()| scope.spawn(work));
        threads.map(|thread| thread.join().unwrap())
    });
    let grown = own().saturating_sub(before);
    assert!(grown < 1024, "{grown} KB for {} pieces", kept.len());
}
