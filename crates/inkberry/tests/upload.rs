//! Photos on their way from a phone, and what the pages ask about them. With a real server where
//! it matters when an answer comes.

#[path = "common/site.rs"]
mod common;

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, LOCATION};
use inkberry::photos::{MOST_BYTES, MOST_PHOTOS, Refusal as PhotoRefusal};
use inkberry::run::Subject;
use inkberry::web::{Limits, serve};
use inkberry_core::change::Refusal;
use inkberry_core::data::Fit;
use inkberry_core::input::Entry;
use inkberry_core::job::JobError;
use serde_json::json;

use common::{Call, World, with_inputs};

const MB: usize = 1 << 20;
/// How long nothing may happen before a test gives up.
const PATIENCE: Duration = Duration::from_secs(10);

/// The pages of this world on a port of its own.
struct Server {
    world: World,
    address: SocketAddr,
}

impl Server {
    fn new(test: &str, limits: Limits) -> Server {
        let world = with_inputs(test);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let router = world.router.clone();
        thread::spawn(move || serve(listener, router, limits));
        Server { world, address }
    }

    fn token(&self) -> String {
        format!("inkberry={}", self.world.token)
    }

    /// Sends the head of a request with a body.
    fn begin(&self, path: &str, cookie: &str, origin: &str, length: Option<usize>) -> TcpStream {
        let mut stream = TcpStream::connect(self.address).unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        let address = self.address;
        let length = match length {
            Some(length) => format!("Content-Length: {length}"),
            None => "Transfer-Encoding: chunked".to_owned(),
        };
        let head = format!(
            "POST {path} HTTP/1.1\r\nHost: {address}\r\nOrigin: {origin}\r\n\
             Cookie: {cookie}\r\n{length}\r\n\r\n"
        );
        stream.write_all(head.as_bytes()).unwrap();
        stream
    }

    fn own(&self) -> String {
        format!("http://{}", self.address)
    }

    /// Begins an upload of a phone that is signed in.
    fn upload(&self, screen: &str, length: usize) -> TcpStream {
        let path = format!("/photos/{screen}");
        self.begin(&path, &self.token(), &self.own(), Some(length))
    }

    /// Sends all, as a browser does, and only then listens.
    fn send(&self, path: &str, length: usize, is_chunked: bool) -> (u16, String) {
        let declared = (!is_chunked).then_some(length);
        let mut stream = self.begin(path, &self.token(), &self.own(), declared);
        let piece = vec![b'a'; 64 * 1024];
        for start in (0..length).step_by(piece.len()) {
            let piece = &piece[..piece.len().min(length - start)];
            if is_chunked {
                write!(stream, "{:x}\r\n", piece.len()).unwrap();
            }
            stream.write_all(piece).unwrap();
            if is_chunked {
                stream.write_all(b"\r\n").unwrap();
            }
        }
        if is_chunked {
            stream.write_all(b"0\r\n\r\n").unwrap();
        }
        answer(stream)
    }

    fn folder(&self) -> PathBuf {
        self.world.state.lock().unwrap().data.join("photos")
    }

    /// All files on the card.
    fn files(&self) -> Vec<PathBuf> {
        let Ok(screens) = fs::read_dir(self.folder()) else {
            return Vec::new();
        };
        let files = screens.flat_map(|screen| fs::read_dir(screen.unwrap().path()).unwrap());
        files.map(|file| file.unwrap().path()).collect()
    }

    /// Asks until there is a place again.
    fn is_free(&self) -> bool {
        let start = Instant::now();
        while start.elapsed() < PATIENCE {
            if self.send("/photos/photos", 100, false).0 == 201 {
                return true;
            }
            thread::sleep(Duration::from_millis(20));
        }
        false
    }
}

/// Status and body.
fn answer(mut stream: TcpStream) -> (u16, String) {
    let mut answer = Vec::new();
    if let Err(error) = stream.read_to_end(&mut answer) {
        let closed = [ErrorKind::ConnectionReset, ErrorKind::BrokenPipe];
        assert!(closed.contains(&error.kind()), "still open: {error}");
    }
    let answer = String::from_utf8(answer).unwrap();
    let Some((head, body)) = answer.split_once("\r\n\r\n") else {
        return (0, answer);
    };
    (head[9..12].parse().unwrap(), body.to_owned())
}

fn key(status: u16, key: &str) -> (u16, String) {
    (status, key.to_owned())
}

/// Short enough for a test.
fn limits() -> Limits {
    Limits {
        request: Duration::from_millis(500),
        ..Limits::default()
    }
}

#[test]
fn only_the_upload_may_be_long() {
    let server = Server::new("long", Limits::default());
    let added = json!({
        "name": "1767000000.png",
        "page": "/plugins/photos/photos/1767000000.png",
    });
    let added = (201, added.to_string());
    assert_eq!(server.send("/photos/photos", 5 * MB, false), added);
    assert_eq!(
        server.send("/photos/photos", MOST_BYTES as usize, true),
        added
    );
    let calls = server.world.calls();
    assert_eq!(calls, [(); 2].map(|()| Call::Upload("photos".to_owned())));
    for is_chunked in [false, true] {
        let answer = server.send("/photos/photos", 7 * MB, is_chunked);
        assert_eq!(answer, key(413, "too_large"), "{is_chunked}");
    }
    // The way to one photo is no way for a long body.
    for path in ["/change", "/photos/photos/1767000000.png"] {
        assert_eq!(server.send(path, 70_000, false).0, 413, "{path}");
        let mut stream = server.begin(path, &server.token(), &server.own(), Some(5 * MB));
        let piece = vec![b'a'; 64 * 1024];
        let sent = (0..80).take_while(|_| stream.write_all(&piece).is_ok());
        let sent = sent.count();
        assert!(sent < 80 || [0, 413].contains(&answer(stream).0), "{path}");
    }
    assert_eq!(server.world.calls(), []);
    assert_eq!(server.files(), [""; 0].map(PathBuf::from));
}

#[test]
fn a_stranger_uploads_nothing() {
    let server = Server::new("stranger", Limits::default());
    let (own, token) = (server.own(), server.token());
    for (cookie, origin, status) in [
        ("", &*own, 401),
        ("inkberry=0123", &own, 401),
        (&token, "http://evil.example", 403),
        (&token, "null", 403),
    ] {
        // No byte of the body comes, and the answer is there.
        let mut stream = server.begin("/photos/photos", cookie, origin, Some(5 * MB));
        let mut start = [0; 12];
        stream.read_exact(&mut start).unwrap();
        assert_eq!(start, *format!("HTTP/1.1 {status}").as_bytes());
    }
    assert_eq!(server.world.calls(), []);
    assert!(!server.folder().exists());
}

#[test]
fn a_refusal_arrives() {
    let server = Server::new("refusal", Limits::default());
    let full = server.folder().join("photos");
    fs::create_dir_all(&full).unwrap();
    for number in 0..MOST_PHOTOS {
        fs::write(full.join(format!("{number:06}.png")), "").unwrap();
    }
    for (screen, expected) in [
        ("gone", key(404, "gone")),
        ("weather", key(404, "gone")),
        ("photos", key(409, "too_many")),
    ] {
        let path = format!("/photos/{screen}");
        assert_eq!(server.send(&path, 5 * MB, false), expected, "{screen}");
    }
    assert_eq!(server.files().len(), MOST_PHOTOS);
    fs::remove_dir_all(&full).unwrap();

    let slow = [(); 2].map(|()| {
        let mut stream = server.upload("photos", 100);
        stream.write_all(&[b'a'; 50]).unwrap();
        stream
    });
    thread::sleep(Duration::from_millis(200)); // until both have a place
    let third = server.send("/photos/photos", 5 * MB, false);
    assert_eq!(third, key(503, "busy"));
    assert_eq!(server.files(), [""; 0].map(PathBuf::from));
    for mut stream in slow {
        stream.write_all(&[b'a'; 50]).unwrap();
        assert_eq!(answer(stream).0, 201);
    }
}

#[test]
fn a_place_is_taken_until_the_answer() {
    let server = Server::new("places", Limits::default());
    server.world.is_slow.store(true, Ordering::SeqCst);
    let late = || server.world.late.lock().unwrap();
    let mut streams = [1, 2].map(|count| {
        let mut stream = server.upload("photos", 100);
        stream.write_all(&[b'a'; 100]).unwrap();
        let start = Instant::now();
        while late().len() < count {
            assert!(start.elapsed() < PATIENCE);
            thread::sleep(Duration::from_millis(10));
        }
        Some(stream)
    });
    // One of the phones does not wait for the answer.
    drop(streams[0].take());
    thread::sleep(Duration::from_millis(200));
    let third = server.send("/photos/photos", 100, false);
    assert_eq!(third, key(503, "busy"));
    server.world.is_slow.store(false, Ordering::SeqCst);
    late().remove(0)();
    assert_eq!(server.send("/photos/photos", 100, false).0, 201);
    // Nobody answers the other one: the loop has ended.
    late().clear();
    assert_eq!(answer(streams[1].take().unwrap()), key(500, "failed"));
}

#[test]
fn a_phone_goes_away() {
    let server = Server::new("away", limits());
    // All places, more than once.
    for _ in 0..3 {
        let mut stream = server.upload("photos", 1000);
        stream.write_all(&[b'a'; 500]).unwrap();
        stream.shutdown(Shutdown::Both).unwrap();
    }
    assert!(server.is_free());
    server.world.calls();

    let silent = [(); 2].map(|()| {
        let mut stream = server.upload("photos", 1000);
        stream.write_all(&[b'a'; 500]).unwrap();
        stream
    });
    thread::sleep(Duration::from_millis(100));
    assert_eq!(server.send("/photos/photos", 100, false).0, 503);
    let start = Instant::now();
    for stream in silent {
        assert_eq!(answer(stream), key(500, "failed"));
    }
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "it takes a minute"
    );
    assert_eq!(server.world.calls(), [], "half a photo is none");
    assert!(server.is_free());
    assert_eq!(server.files(), [""; 0].map(PathBuf::from));

    // Whoever goes on sending has more time than for any other request.
    let mut slow = server.upload("photos", 10);
    for _ in 0..10 {
        thread::sleep(Duration::from_millis(100));
        slow.write_all(b"a").unwrap();
    }
    assert_eq!(answer(slow).0, 201);
}

#[test]
fn the_site_still_answers() {
    let server = Server::new("answers", Limits::default());
    let mut slow = [(); 2].map(|()| server.upload("photos", 5 * MB));
    for stream in &mut slow {
        stream.write_all(&vec![b'a'; MB]).unwrap();
    }
    let start = Instant::now();
    let mut stream = TcpStream::connect(server.address).unwrap();
    stream.set_read_timeout(Some(PATIENCE)).unwrap();
    let (address, token) = (server.address, server.token());
    let head = format!("GET / HTTP/1.1\r\nHost: {address}\r\nCookie: {token}\r\n\r\n");
    stream.write_all(head.as_bytes()).unwrap();
    let (status, page) = answer(stream);
    assert_eq!(status, 200);
    assert!(page.contains("</html>"));
    assert!(start.elapsed() < Duration::from_secs(1), "{start:?}");
}

#[test]
fn refusals_have_a_status() {
    let world = with_inputs("status");
    let failed = PhotoRefusal::Failed(JobError::Failed("secret".to_owned()));
    for (refusal, status, key) in [
        (PhotoRefusal::TooManyBytes, 413, "too_large"),
        (PhotoRefusal::TooManyPixels, 413, "too_large"),
        (PhotoRefusal::NotAPicture, 415, "not_a_picture"),
        (PhotoRefusal::Damaged, 422, "damaged"),
        (PhotoRefusal::TooMany, 409, "too_many"),
        (PhotoRefusal::Gone, 404, "gone"),
        (PhotoRefusal::CardFull, 507, "card_full"),
        (failed, 500, "failed"),
    ] {
        *world.uploaded.lock().unwrap() = Err(refusal);
        let answer = world.post("/photos/photos", "a picture");
        assert_eq!((answer.status.as_u16(), &*answer.text()), (status, key));
    }
    // The other kind is in `a_tick_is_saved_at_once`.
}

const PHOTO: &str = "/photos/photos/1767000000.png";

#[test]
fn a_photo_is_changed() {
    let world = with_inputs("changed");
    let name = "1767000000.png".to_owned();
    let answer = world.post(PHOTO, "delete=1");
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert_eq!(answer.header(LOCATION), "/plugins/photos?deleted");
    let remove = Call::RemovePhoto("photos".to_owned(), name.clone());
    assert_eq!(world.calls(), [remove]);

    let place = Fit::Hand {
        x: 0.25,
        y: 1.0,
        size: 1.5,
    };
    for (form, fit, is_drawn, saved) in [
        ("fit=whole", Some(Fit::Whole), true, "draws"),
        // Without script a place comes with every choice.
        ("fit=fill&x=9&y=&size=a", Some(Fit::Fill), false, "still"),
        ("fit=auto&x=0.5&y=0.5&size=1", None, true, "draws"),
        ("fit=hand&x=0.25&y=1&size=1.5", Some(place), true, "draws"),
    ] {
        *world.entered.lock().unwrap() = Ok(is_drawn);
        let answer = world.post(PHOTO, form);
        assert_eq!(answer.status, StatusCode::SEE_OTHER);
        let page = format!("/plugins/photos/photos/{name}?saved={saved}");
        assert_eq!(answer.header(LOCATION), page);
        let photo = name.clone();
        let entry = Entry::Fit { photo, fit };
        assert_eq!(world.calls(), [Call::Enter("photos".to_owned(), entry)]);
    }

    for (path, form, status) in [
        (PHOTO, "fit=round", 422),
        (PHOTO, "fit=hand", 422),
        (PHOTO, "fit=hand&x=NaN&y=0.5&size=1", 422),
        (PHOTO, "fit=hand&x=0.5&y=0.5&size=inf", 422),
        (PHOTO, "fit=hand&x=0.5&y=1.1&size=1", 422),
        (PHOTO, "fit=hand&x=0.5&y=0.5&size=0", 422),
        (PHOTO, "", 422),
        ("/photos/photos/1767000009.png", "fit=whole", 404),
        ("/photos/gone/1767000000.png", "fit=whole", 404),
    ] {
        let answer = world.post(path, form);
        assert_eq!(answer.status.as_u16(), status, "{path} {form}");
        assert_eq!(world.calls(), []);
    }
    for (refusal, status) in [
        (Refusal::Gone, 404),
        (Refusal::NotSaved("secret".to_owned()), 500),
    ] {
        *world.entered.lock().unwrap() = Err(refusal);
        let answer = world.post(PHOTO, "fit=whole");
        assert_eq!(answer.status.as_u16(), status);
        assert!(!answer.text().contains("secret"));
    }
}

#[test]
fn pictures_belong_to_the_signed_in() {
    let world = with_inputs("pictures");
    let stranger = world.ask("GET", &format!("{PHOTO}?v=1"), "", "");
    assert_eq!(stranger.status, StatusCode::UNAUTHORIZED);
    assert_eq!(stranger.header(CACHE_CONTROL), "no-store");
    for path in [
        "/photos/photos/1767000009.png",
        "/photos/photos/..%2F1767000000.png",
        "/photos/gone/1767000000.png",
        "/photos/photos",
    ] {
        let status = world.get(&format!("{path}?v=1")).status;
        let is_missing = [StatusCode::NOT_FOUND, StatusCode::METHOD_NOT_ALLOWED];
        assert!(is_missing.contains(&status), "{path}");
    }
    for wrong in ["round", "hand", "hand&x=0.5&y=-1&size=1"] {
        let answer = world.get(&format!("{PHOTO}?fit={wrong}"));
        assert_eq!(answer.status, 422, "{wrong}");
    }
    assert_eq!(world.calls(), []);

    let photo = "1767000000.png".to_owned();
    let entry = |fit| Entry::Fit {
        photo: photo.clone(),
        fit,
    };
    let place = Fit::Hand {
        x: 0.0,
        y: 0.5,
        size: 2.0,
    };
    for (query, entry, cache) in [
        ("", None, "no-store"),
        ("?v=77", None, "private, max-age=86400"),
        ("?fit=fill", Some(entry(Some(Fit::Fill))), "no-store"),
        ("?fit=auto", Some(entry(None)), "no-store"),
        (
            "?fit=hand&x=0&y=0.5&size=2",
            Some(entry(Some(place))),
            "no-store",
        ),
    ] {
        let answer = world.get(&format!("{PHOTO}{query}"));
        assert_eq!(answer.status, StatusCode::OK, "{query}");
        assert_eq!(answer.header(CONTENT_TYPE), "image/png");
        assert_eq!(answer.header(CACHE_CONTROL), cache, "{query}");
        let photo = Some(photo.clone());
        let draw = Call::Draw {
            settings: None,
            of: Subject::Screen("photos".to_owned()),
        };
        assert_eq!(world.calls(), [Call::With { photo, entry }, draw]);
    }
    // It went in this moment.
    world.drawn.lock().unwrap().clear();
    let answer = world.get(&format!("{PHOTO}?v=77"));
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert_eq!(answer.header(CACHE_CONTROL), "no-store");
}

#[test]
fn a_photo_can_be_had_as_it_was_added() {
    let world = with_inputs("plain");
    let address = format!("{PHOTO}/plain");
    let stranger = world.ask("GET", &address, "", "");
    assert_eq!(stranger.status, StatusCode::UNAUTHORIZED);
    for gone in [
        "/photos/photos/1767000009.png/plain",
        "/photos/gone/1767000000.png/plain",
    ] {
        assert_eq!(world.get(gone).status, StatusCode::NOT_FOUND, "{gone}");
    }
    // The pages know of it, but its file is gone from the card.
    assert_eq!(world.get(&address).status, StatusCode::NOT_FOUND);

    let folder = world.state.lock().unwrap().data.join("photos/photos");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("1767000000.png"), "a photo").unwrap();
    let answer = world.get(&address);
    assert_eq!(
        (answer.status, &*answer.text()),
        (StatusCode::OK, "a photo")
    );
    assert_eq!(answer.header(CONTENT_TYPE), "image/png");
    assert_eq!(answer.header(CACHE_CONTROL), "private, max-age=86400");
    assert_eq!(world.calls(), [], "the loop has nothing to do with it");
}
