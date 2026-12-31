//! A small server on this computer, for tests of fetching.

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// Answers each request, one after the other, with what `answer` makes of the path and the head. What
/// was sent with it stands behind an empty line.
pub struct Server {
    pub url: String,
    pub connections: Arc<AtomicUsize>,
}

pub fn serve(answer: impl Fn(&str, &str) -> Vec<u8> + Send + 'static) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = url_of(&listener);
    let connections = Arc::new(AtomicUsize::new(0));
    let counter = connections.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            counter.fetch_add(1, Ordering::SeqCst);
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(&stream);
            let mut head = read_head(&mut reader);
            let length = head.lines().find_map(|line| {
                let (name, length) = line.split_once(": ")?;
                name.eq_ignore_ascii_case("content-length")
                    .then_some(length)
            });
            if let Some(length) = length {
                let mut body = vec![0; length.parse().unwrap()];
                reader.read_exact(&mut body).unwrap();
                head = format!("{head}\n\n{}", String::from_utf8(body).unwrap());
            }
            let path = head.split(' ').nth(1).unwrap_or_default();
            // The other side may have gone, for example after its time limit.
            let _ = stream.write_all(&answer(path, &head));
        }
    });
    Server { url, connections }
}

pub fn read_head(from: &mut impl BufRead) -> String {
    let lines = from
        .lines()
        .map_while(Result::ok)
        .take_while(|line| !line.is_empty());
    lines.collect::<Vec<_>>().join("\n")
}

pub fn url_of(listener: &TcpListener) -> String {
    format!("http://{}", listener.local_addr().unwrap())
}

/// Nobody has connected, not even in vain.
pub fn untouched(listener: &TcpListener) -> bool {
    listener.set_nonblocking(true).unwrap();
    matches!(listener.accept(), Err(error) if error.kind() == ErrorKind::WouldBlock)
}

pub fn reply(head: &str, body: &str) -> Vec<u8> {
    format!("HTTP/1.1 {head}\r\nConnection: close\r\n\r\n{body}").into_bytes()
}

pub fn redirect(location: &str) -> Vec<u8> {
    reply(&format!("302 Found\r\nLocation: {location}"), "")
}
