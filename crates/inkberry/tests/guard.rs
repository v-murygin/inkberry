use std::future::pending;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, HOST, ORIGIN};
use axum::http::{Request, StatusCode};
use axum::middleware::from_fn;
use axum::routing::{get, post};
use inkberry::web::{Limits, for_phones, is_own, serve, whole};
use tower::ServiceExt;

/// How long nothing may happen before a test gives up.
const PATIENCE: Duration = Duration::from_secs(5);

/// Short enough for a test.
fn limits() -> Limits {
    Limits {
        request: Duration::from_millis(400),
        answer: Duration::from_millis(1200),
        ..Limits::default()
    }
}

/// Where the router is served, on a computer that has a second address for the same server.
fn start(router: Router, limits: Limits) -> SocketAddr {
    let own = match cfg!(target_os = "linux") {
        true => "127.0.0.1:0",
        false => "[::1]:0",
    };
    let listener = TcpListener::bind(own).unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || serve(listener, router, limits));
    address
}

fn connect(to: SocketAddr) -> TcpStream {
    let stream = TcpStream::connect(to).unwrap();
    stream.set_read_timeout(Some(PATIENCE)).unwrap();
    stream
}

/// Everything until the server closes the connection.
fn rest(mut stream: &TcpStream) -> String {
    let mut answer = Vec::new();
    if let Err(error) = stream.read_to_end(&mut answer) {
        let closed = [ErrorKind::ConnectionReset, ErrorKind::BrokenPipe];
        assert!(closed.contains(&error.kind()), "still open: {error}");
    }
    String::from_utf8(answer).unwrap()
}

/// Sends as much as the server takes.
fn send(mut stream: &TcpStream, parts: impl IntoIterator<Item = String>) {
    for part in parts {
        if stream.write_all(part.as_bytes()).is_err() {
            return;
        }
    }
}

fn request(path: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: pi\r\nConnection: close\r\n\r\n")
}

fn ask(to: SocketAddr, path: &str) -> String {
    let stream = connect(to);
    send(&stream, [request(path)]);
    rest(&stream)
}

/// Asks again and again while the server refuses the connection.
fn ask_until_answered(to: SocketAddr, path: &str) -> String {
    let start = Instant::now();
    while start.elapsed() < PATIENCE {
        let answer = ask(to, path);
        if !answer.is_empty() {
            return answer;
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("no answer");
}

/// A page, a style and a form, and how often the form has arrived.
fn site() -> (Router, Arc<AtomicUsize>) {
    let count = Arc::new(AtomicUsize::new(0));
    let counter = count.clone();
    let change = async move || counter.fetch_add(1, Ordering::SeqCst).to_string();
    let style = async || {
        let headers = [(CONTENT_TYPE, "text/css"), (CACHE_CONTROL, "max-age=60")];
        (headers, "a { color: red }")
    };
    let router = Router::new()
        .route("/", get(async || "Weather"))
        .route("/site.css", get(style))
        .route("/change", post(change.clone()))
        .route("/plugins/again", post(change.clone()))
        .route("/problems/again", post(change));
    (for_phones(router, "pi", false), count)
}

#[test]
fn known_hosts() {
    for host in [
        "192.168.1.7:8080",
        "10.0.0.1",
        "[fd00::1]:8080",
        "[fd00::1]",
        "Pi:8080",
        "pi",
        "pi.local",
        "PI.LOCAL:80",
        "pi-2.local",
        "pi-13.local:8080",
        "pi.lan",
        "pi.home",
        "pi.home.arpa",
        "pi.internal:8080",
    ] {
        assert!(is_own(host, "pi"), "{host}");
        assert!(is_own(host, "Pi"), "{host}");
    }
    for host in [
        "",
        ":8080",
        "evil.example",
        "pi.evil.example",
        "192.168.1.7.evil.example",
        "192.168.1.7:evil.example",
        "pi.local.evil.example",
        "pi.router.example",
        "evil.example:192.168.1.7",
        "evil.pi.local",
        "epi.local",
        "pi-.local",
        "pi-2-evil.local",
        "pi-evil.local",
        "pi-2.lan",
        "pi-2",
        "[pi]:8080",
        "[fd00::1].evil.example",
        "fd00::1",
    ] {
        assert!(!is_own(host, "pi"), "{host}");
    }
    for host in ["", ":8080", ".local", "-2.local"] {
        assert!(!is_own(host, ""), "a board without a name: {host}");
    }
}

#[tokio::test]
async fn our_own_forms_are_let_in() {
    let (router, count) = site();
    for (host, path) in [
        ("192.168.1.7:8080", "/change"),
        ("[fd00::1]:8080", "/plugins/again"),
        ("pi.local", "/problems/again"),
    ] {
        let request = Request::post(path)
            .header(HOST, host)
            .header(ORIGIN, format!("http://{host}"));
        let request = request.body(Body::empty()).unwrap();
        let answer = router.clone().oneshot(request).await.unwrap();
        assert_eq!(answer.status(), StatusCode::OK, "{host}");
    }
    assert_eq!(count.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn localhost_is_for_a_program_without_a_board() {
    for (host, here, status) in [
        ("localhost:8090", true, StatusCode::OK),
        ("LOCALHOST", true, StatusCode::OK),
        ("localhost:8090", false, StatusCode::FORBIDDEN),
        ("localhost.evil.example", true, StatusCode::FORBIDDEN),
        ("evil.localhost:8090", true, StatusCode::FORBIDDEN),
        ("evil.example", true, StatusCode::FORBIDDEN),
    ] {
        let router = Router::new().route("/change", post(async || ()));
        let request = Request::post("/change")
            .header(HOST, host)
            .header(ORIGIN, format!("http://{host}"));
        let request = request.body(Body::empty()).unwrap();
        let answer = for_phones(router, "pi", here).oneshot(request).await;
        assert_eq!(answer.unwrap().status(), status, "{host}, {here}");
    }
}

#[tokio::test]
async fn foreign_pages_are_refused() {
    let (router, count) = site();
    for origin in [
        None,
        Some("null"),
        Some("http://evil.example"),
        Some("http://192.168.1.8:8080"),
        Some("http://192.168.1.7:8081"),
        Some("http://192.168.1.7"),
        Some("https://192.168.1.7:8080"),
    ] {
        let mut request = Request::post("/change").header(HOST, "192.168.1.7:8080");
        if let Some(origin) = origin {
            request = request.header(ORIGIN, origin);
        }
        let request = request.body(Body::empty()).unwrap();
        let answer = router.clone().oneshot(request).await.unwrap();
        assert_eq!(answer.status(), StatusCode::FORBIDDEN, "{origin:?}");
    }
    assert_eq!(count.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn answers_are_locked_down() {
    let policy = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; \
        img-src 'self' data: blob:; connect-src 'self'; form-action 'self'; base-uri 'none'; \
        frame-ancestors 'none'";
    let (router, _) = site();
    for (method, host, path, status, cache) in [
        ("GET", "pi", "/", StatusCode::OK, "no-store"),
        ("GET", "pi", "/site.css", StatusCode::OK, "max-age=60"),
        ("GET", "pi", "/none", StatusCode::NOT_FOUND, "no-store"),
        ("PUT", "pi", "/", StatusCode::FORBIDDEN, "no-store"),
        (
            "HEAD",
            "pi",
            "/change",
            StatusCode::METHOD_NOT_ALLOWED,
            "no-store",
        ),
        (
            "GET",
            "evil.example",
            "/",
            StatusCode::FORBIDDEN,
            "no-store",
        ),
    ] {
        let request = Request::builder().method(method).uri(path);
        let request = request.header(HOST, host).body(Body::empty()).unwrap();
        let answer = router.clone().oneshot(request).await.unwrap();
        assert_eq!(answer.status(), status, "{method} {host}{path}");
        for (name, expected) in [
            ("content-security-policy", policy),
            ("referrer-policy", "same-origin"),
            ("x-content-type-options", "nosniff"),
            ("cache-control", cache),
            ("connection", "close"),
        ] {
            let values: Vec<_> = answer.headers().get_all(name).iter().collect();
            assert_eq!(values, [expected], "{method} {host}{path}: {name}");
        }
    }
}

#[test]
fn a_wrong_name_leads_to_the_right_address() {
    let (router, _) = site();
    let to = start(router, limits());
    let stream = connect(to);
    send(
        &stream,
        ["GET / HTTP/1.1\r\nHost: pi.router.example\r\n\r\n".to_owned()],
    );
    let answer = rest(&stream);
    assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
    assert!(
        answer.contains(&format!("<a href=\"http://{to}/\">")),
        "{answer}"
    );
    assert!(!answer.contains("Weather"), "{answer}");
}

#[test]
fn a_silent_connection_ends() {
    let slow = async || {
        tokio::time::sleep(Duration::from_millis(800)).await;
        "at last"
    };
    let router = Router::new()
        .route("/slow", get(slow))
        .route("/never", get(async || pending::<()>().await))
        .route("/large", get(async || "a".repeat(20 << 20)))
        .route("/form", post(async |_: Bytes| ()))
        .layer(from_fn(whole));
    let limits = Limits {
        each: 1,
        ..limits()
    };
    let to = start(router, limits);

    let form = "POST /form HTTP/1.1\r\nHost: pi\r\n";
    for (sent, end) in [
        ("", limits.request),
        ("GET /slow HTTP/1.1\r\nHo", limits.request),
        (
            &*format!("{form}Content-Length: 9\r\n\r\nhalf"),
            limits.request,
        ),
        ("GET /never HTTP/1.1\r\nHost: pi\r\n\r\n", limits.answer),
    ] {
        let start = Instant::now();
        let stream = connect(to);
        send(&stream, [sent.to_owned()]);
        assert_eq!(rest(&stream), "", "{sent}");
        assert!(start.elapsed() >= end, "{:?}: {sent}", start.elapsed());
    }

    let deaf = connect(to);
    send(
        &deaf,
        ["GET /large HTTP/1.1\r\nHost: pi\r\n\r\n".to_owned()],
    );
    thread::sleep(limits.answer / 2);
    assert_eq!(ask(to, "/slow"), "", "it holds the only place");
    assert!(ask_until_answered(to, "/slow").ends_with("at last"));
}

/// Connects from another address than `connect` does.
fn connect_from_elsewhere(to: SocketAddr) -> TcpStream {
    let runtime = tokio::runtime::Builder::new_current_thread();
    let runtime = { runtime }.enable_all().build().unwrap();
    let stream = runtime.block_on(async {
        let (socket, from) = match to {
            SocketAddr::V4(_) => (tokio::net::TcpSocket::new_v4(), "127.0.0.2:0".parse()),
            // The other address of the loopback interface, which is always the first, on a Mac.
            SocketAddr::V6(_) => (tokio::net::TcpSocket::new_v6(), "[fe80::1%1]:0".parse()),
        };
        let socket = socket.unwrap();
        socket.bind(from.unwrap()).unwrap();
        socket.connect(to).await.unwrap().into_std().unwrap()
    });
    stream.set_nonblocking(false).unwrap();
    stream.set_read_timeout(Some(PATIENCE)).unwrap();
    stream
}

#[test]
fn one_computer_cannot_take_every_connection() {
    let limits = Limits {
        connections: 4,
        each: 3,
        request: PATIENCE,
        ..limits()
    };
    let to = start(Router::new().route("/", get(async || "Weather")), limits);
    let mut silent: Vec<_> = (0..3).map(|_| connect(to)).collect();
    assert_eq!(ask(to, "/"), "", "one more than allowed");

    let other = connect_from_elsewhere(to);
    assert_eq!(rest(&connect_from_elsewhere(to)), "", "all are taken");
    send(&other, [request("/")]);
    assert!(rest(&other).ends_with("Weather"));

    silent.pop();
    assert!(ask_until_answered(to, "/").ends_with("Weather"));
}

#[test]
fn a_request_has_a_size() {
    let form = post(async |body: Bytes| body.len().to_string());
    let router = Router::new().route("/", form).layer(from_fn(whole));
    let to = start(router, Limits::default());
    let post = |length: usize| {
        let head = format!("POST / HTTP/1.1\r\nHost: pi\r\nContent-Length: {length}\r\n");
        let stream = connect(to);
        send(
            &stream,
            [head + "Connection: close\r\n\r\n", "a".repeat(length)],
        );
        rest(&stream)
    };
    let answer = post(60_000);
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.ends_with("60000"), "{answer}");
    let answer = post(70_000);
    assert!(answer.starts_with("HTTP/1.1 413"), "{answer}");

    let start = Instant::now();
    let headers = (0..300).map(|number| format!("X-{number}: {}\r\n", "a".repeat(1000)));
    let head = "GET / HTTP/1.1\r\nHost: pi\r\n".to_owned();
    let stream = connect(to);
    send(&stream, [head].into_iter().chain(headers));
    assert_eq!(rest(&stream), "");

    let head = "POST / HTTP/1.1\r\nHost: pi\r\nTransfer-Encoding: chunked\r\n\r\n".to_owned();
    let chunks = (0..10_000).map(|_| format!("400\r\n{}\r\n", "a".repeat(1024)));
    let stream = connect(to);
    send(&stream, [head].into_iter().chain(chunks));
    let answer = rest(&stream);
    let refused = answer.is_empty() || answer.starts_with("HTTP/1.1 413");
    assert!(refused, "{answer}");
    assert!(start.elapsed() < PATIENCE, "closed only by the time limit");
}
