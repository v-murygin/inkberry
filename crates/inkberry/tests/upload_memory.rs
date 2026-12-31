//! Alone in its file, because it measures the whole process.
#![cfg(target_os = "linux")]

#[path = "common/site.rs"]
mod common;

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::thread;

use inkberry::photos::MOST_BYTES;
use inkberry::web::{Limits, serve};

use common::with_inputs;

/// The most memory that this process has had, in KB.
fn peak() -> usize {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|line| line.starts_with("VmHWM:"));
    let mut words = line.unwrap().split_whitespace();
    words.nth(1).unwrap().parse().unwrap()
}

/// Two uploads of this length at once.
fn upload(address: SocketAddr, token: &str, length: usize) {
    let one = || {
        let mut stream = TcpStream::connect(address).unwrap();
        let head = format!(
            "POST /photos/photos HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\n\
             Cookie: inkberry={token}\r\nContent-Length: {length}\r\n\r\n"
        );
        stream.write_all(head.as_bytes()).unwrap();
        for start in (0..length).step_by(4096) {
            let piece = &[b'a'; 4096][..4096.min(length - start)];
            stream.write_all(piece).unwrap();
        }
        let mut start = [0; 12];
        stream.read_exact(&mut start).unwrap();
        assert_eq!(start, *b"HTTP/1.1 201");
    };
    thread::scope(|scope| {
        scope.spawn(one);
        scope.spawn(one);
    });
}

#[test]
fn an_upload_is_never_whole_in_memory() {
    let world = with_inputs("memory");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let router = world.router.clone();
    thread::spawn(move || serve(listener, router, Limits::default()));
    for _ in 0..3 {
        upload(address, &world.token, 10_000);
    }
    let before = peak();
    upload(address, &world.token, MOST_BYTES as usize);
    let grown = peak() - before;
    assert!(grown < 1024, "{grown} KB");
}
