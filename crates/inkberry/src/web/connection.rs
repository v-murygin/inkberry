//! What one computer can take from the server: connections, bytes and time.

use std::collections::BTreeMap;
use std::future::Future;
use std::io;
use std::net::{IpAddr, SocketAddr, TcpListener};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use axum::Router;
use axum::body::to_bytes;
use axum::extract::connect_info::{ConnectInfo, Connected};
use axum::extract::{Extension, Request};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::serve::{IncomingStream, Listener};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::time::{Instant, Sleep, sleep_until, timeout};

use super::pages::forget_unused;

/// Bytes that a request may have beside its body.
const HEAD: usize = 16 * 1024;
/// What is read at once. hyper gives more and more room as long as it is filled, up to 400 KB, and
/// so large would be each piece of a photo that waits for the card.
const PIECE: usize = 16 * 1024;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// How many there may be at once.
    pub connections: usize,
    /// How many of them from one address.
    pub each: usize,
    /// For the whole request to arrive.
    pub request: Duration,
    pub answer: Duration,
    /// In bytes.
    pub body: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            connections: 32,
            each: 12,
            request: Duration::from_secs(10),
            answer: Duration::from_secs(60),
            body: 64 * 1024,
        }
    }
}

/// Blocks, and needs no other thread.
pub fn serve(listener: TcpListener, router: Router, limits: Limits) -> io::Result<()> {
    listener.set_nonblocking(true)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        tokio::spawn(forget_unused());
        let limited = Limited {
            listener: tokio::net::TcpListener::from_std(listener)?,
            limits,
            open: Open::default(),
        };
        let service = router.into_make_service_with_connect_info::<Connection>();
        axum::serve(limited, service).await
    })
}

/// Goes below what looks at the cookie: reads the body of a request to its end, and only then
/// gives time for the answer. Without it everything has to be over within `Limits::request`.
pub async fn whole(
    connection: Option<Extension<ConnectInfo<Connection>>>,
    request: Request,
    next: Next,
) -> Response {
    let connection = connection.map(|Extension(ConnectInfo(connection))| connection);
    let limits = connection.as_ref().map(|connection| connection.limits);
    let limits = limits.unwrap_or_default();
    let (parts, body) = request.into_parts();
    // A little more than allowed is read too: an answer before the end of a request can get lost.
    let body = match to_bytes(body, limits.body + HEAD).await {
        Ok(body) if body.len() <= limits.body => body,
        _ => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
    };
    if let Some(connection) = connection {
        connection.wait_for_answer();
    }
    let answer = next.run(Request::from_parts(parts, body.into()));
    let answer = timeout(limits.answer, answer).await;
    answer.unwrap_or_else(|_| StatusCode::GATEWAY_TIMEOUT.into_response())
}

/// Handlers get it as `ConnectInfo`.
#[derive(Clone, Debug)]
pub struct Connection {
    /// The address of the phone.
    pub from: IpAddr,
    /// That of the board, as the phone has reached it.
    pub to: SocketAddr,
    pub(super) limits: Limits,
    left: Arc<Mutex<Left>>,
}

/// What a connection may still take.
#[derive(Debug)]
struct Left {
    bytes: usize,
    end: Instant,
}

impl Connection {
    pub fn new(from: IpAddr, to: SocketAddr, limits: Limits) -> Connection {
        let left = Left {
            bytes: HEAD + limits.body,
            end: Instant::now() + limits.request,
        };
        Connection {
            from: from.to_canonical(),
            to: SocketAddr::new(to.ip().to_canonical(), to.port()),
            limits,
            left: Arc::new(Mutex::new(left)),
        }
    }

    /// For the one kind of request with a long body. Only a phone that is signed in may send it.
    pub(super) fn expect(&self, body: usize) {
        self.left().bytes = HEAD + body;
        self.wait_for_answer();
    }

    /// From now on there is time for the answer.
    pub(super) fn wait_for_answer(&self) {
        self.left().end = Instant::now() + self.limits.answer;
    }

    fn left(&self) -> MutexGuard<'_, Left> {
        self.left.lock().expect("nobody fails while holding it")
    }
}

impl Connected<IncomingStream<'_, Limited>> for Connection {
    fn connect_info(stream: IncomingStream<'_, Limited>) -> Connection {
        stream.io().connection.clone()
    }
}

/// How many connections each address has.
type Open = Arc<Mutex<BTreeMap<IpAddr, usize>>>;

/// Drops connections that are too many.
struct Limited {
    listener: tokio::net::TcpListener,
    limits: Limits,
    open: Open,
}

impl Listener for Limited {
    type Io = Stream;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Stream, SocketAddr) {
        loop {
            let (stream, from) = Listener::accept(&mut self.listener).await;
            let Ok(to) = stream.local_addr() else {
                continue; // it has gone already
            };
            let connection = Connection::new(from.ip(), to, self.limits);
            if let Some(place) = Place::take(&self.open, connection.from, self.limits) {
                let end = connection.left().end;
                let stream = Stream {
                    stream,
                    alarm: Box::pin(sleep_until(end)),
                    connection,
                    _place: place,
                };
                return (stream, from);
            }
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }
}

/// One of the connections that there may be, until it is dropped.
struct Place {
    open: Open,
    from: IpAddr,
}

impl Place {
    fn take(open: &Open, from: IpAddr, limits: Limits) -> Option<Place> {
        let mut counts = open.lock().expect("nobody fails while holding it");
        let all: usize = counts.values().sum();
        let own = counts.get(&from).copied().unwrap_or_default();
        if all >= limits.connections || own >= limits.each {
            return None;
        }
        counts.insert(from, own + 1);
        let open = open.clone();
        Some(Place { open, from })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut counts = self.open.lock().expect("nobody fails while holding it");
        counts.entry(self.from).and_modify(|count| *count -= 1);
        counts.retain(|_, count| *count > 0);
    }
}

/// Fails when its time or its bytes are used up, which ends the connection.
struct Stream {
    stream: TcpStream,
    connection: Connection,
    /// Wakes up whoever waits for the stream.
    alarm: Pin<Box<Sleep>>,
    _place: Place,
}

impl Stream {
    fn check_time(&mut self, context: &mut Context) -> io::Result<()> {
        let end = self.connection.left().end;
        if self.alarm.deadline() != end {
            self.alarm.as_mut().reset(end);
        }
        match self.alarm.as_mut().poll(context) {
            Poll::Ready(()) => Err(io::ErrorKind::TimedOut.into()),
            Poll::Pending => Ok(()),
        }
    }
}

impl AsyncRead for Stream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context,
        buffer: &mut ReadBuf,
    ) -> Poll<io::Result<()>> {
        self.check_time(context)?;
        let room = buffer.remaining().min(PIECE);
        let mut piece = ReadBuf::new(buffer.initialize_unfilled_to(room));
        ready!(Pin::new(&mut self.stream).poll_read(context, &mut piece))?;
        let read = piece.filled().len();
        buffer.advance(read);
        let mut left = self.connection.left();
        let rest = left.bytes.checked_sub(read);
        left.bytes = rest.ok_or(io::ErrorKind::QuotaExceeded)?;
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for Stream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.check_time(context)?;
        Pin::new(&mut self.stream).poll_write(context, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(context)
    }
}
