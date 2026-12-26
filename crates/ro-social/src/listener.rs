//! The accept loop shared by every side-service listener: TCP accept, optional TLS, then HTTP/1.1
//! with upgrades (the Socket.IO WebSocket) served by the service's router.
//!
//! Each listener has a connection cap: a slot is taken at accept and travels inside the stream
//! ([`Held`]), so it is released only when the connection ends, also after the WebSocket upgrade
//! hands the stream to socketioxide. A connection over the cap is closed at once (ro-admin pattern).
//! Each client address has a share of the slots, so one address cannot take the chat from everybody
//! else (Phase 8 Task 4, `SocialConfig::players_per_address`).
//!
//! **The request head (Phase 2 Task 30, G-P2-14).** After a server restart the real client's
//! Socket.IO reconnects ended in hyper's `invalid URI` (`docs/phase-1/e2e-2.md`): the `http`
//! crate refused their request target. The official server is Node.js, whose parser accepts more
//! bytes in a target than the `http` crate. So the listener reads the first request line itself
//! ([`read_head`]), percent-encodes the origin-form target bytes Node accepts and the `http` crate
//! refuses ([`lenient_head`]; the decoded query is unchanged; an absolute-form target, its
//! authority included, is handed on as sent), and logs the form of a target it changed or that
//! hyper will still refuse ([`describe_request_line`]: method, a known path, query key names,
//! value lengths and byte classes, never a value, R-SEC-1). Which bytes the restarted client sent
//! is not known yet: the log line answers it at the next restart.
//!
//! - Only the first request of a connection is read ahead (the Socket.IO WebSocket upgrade is the
//!   first and only one); later keep-alive requests go to hyper as sent.
//! - A changed target is no violation: the official server accepts these bytes. Each one is
//!   counted in [`LENIENT_TARGETS_TOTAL`] (R-SEC-3), so a production log at `info` still shows them.
//! - The read-ahead and hyper share one [`HEADER_READ_TIMEOUT`]: hyper gets what is left of it.

use std::fmt::Write as _;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use axum::Router;
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use hyper_util::server::conn::auto;
use hyper_util::service::TowerToHyperService;
use ro_util::source_limit::SourceRate;
use ro_util::source_places::{NoPlaceReason, Place, SOURCE_REFUSED_TOTAL, SourcePlaces};
use ro_util::stream::WriteTimeout;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio_rustls::TlsAcceptor;

use crate::SocialError;

/// How long a client may take for the TLS handshake. Ours, not protocol.
const TLS_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a client may take to send its HTTP request head. Ours, not protocol.
const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(10);
/// How often the log repeats that a listener is full, or that an address is over its share. As the
/// other endpoints; guessed.
pub(crate) const REFUSED_LOG_INTERVAL: Duration = ro_util::source_places::REPEATED_LINE_INTERVAL;
/// A connection whose client takes nothing of what the server sends for this long is dropped: it would
/// hold its place for ever. The kernel's buffer is full by then, so an idle socket or a short stall is
/// not meant. 30 s, guessed.
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);
/// The most hyper buffers of a connection before the upgrade; four times the longest request line
/// ([`MAX_HEAD`]). Guessed.
const HTTP_BUFFER: usize = 64 * 1024;
/// The window of an address's new connections and of its session lookups. Ten seconds, guessed.
pub(crate) const RATE_WINDOW: Duration = Duration::from_secs(10);
/// Pause after a failed accept (typically descriptor exhaustion) instead of spinning.
const ACCEPT_BACKOFF: Duration = Duration::from_millis(50);
/// The longest first request line the listener reads ahead of hyper, in bytes. Ours: a longer
/// line is handed on as read, and hyper applies its own limit.
const MAX_HEAD: usize = 16 * 1024;
/// Request targets the listener percent-encoded ([`lenient_head`]).
pub const LENIENT_TARGETS_TOTAL: &str = "ro_social_lenient_targets_total";
/// The request paths the description logs as sent: the Socket.IO path and the root. Any other
/// path is logged by its length and byte classes (it can carry a value, R-SEC-1).
const KNOWN_PATHS: [&[u8]; 2] = [b"/socket.io/", b"/"];

/// One bound listener of a service.
pub(crate) struct Listener {
    /// The service name for log lines.
    pub service: &'static str,
    /// The bound socket.
    pub listener: TcpListener,
    /// `None` for the plaintext game events listener (K94 P11).
    pub tls: Option<TlsAcceptor>,
    /// The router of the service (HTTP routes plus the Socket.IO layer).
    pub app: Router,
    /// The connection slots of this listener (`SocialConfig::max_connections`).
    pub slots: Arc<SourcePlaces>,
    /// The new connections of each client address.
    pub new_connections: SourceRate,
}

/// A stream that holds its connection slot until it is dropped.
pub(crate) struct Held<S> {
    inner: S,
    _slot: Place,
}

impl<S: AsyncRead + Unpin> AsyncRead for Held<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Held<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write_vectored(cx, bufs)
    }

    fn is_write_vectored(&self) -> bool {
        self.inner.is_write_vectored()
    }
}

/// Binds `addr` for `service`; the error names both (Task 34 reports a taken port with them).
pub(crate) async fn bind(
    service: &'static str,
    addr: SocketAddr,
) -> Result<TcpListener, SocialError> {
    TcpListener::bind(addr)
        .await
        .map_err(|source| SocialError::Bind {
            service,
            addr,
            source,
        })
}

/// The address of the client of a connection, put into every request of the connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PeerAddr(pub(crate) SocketAddr);

/// Resolves when the stop flag is set or its sender is gone.
pub(crate) async fn stopped(stop: &mut watch::Receiver<bool>) {
    // An error means the sender is gone, which also means stop.
    let _ = stop.wait_for(|stop| *stop).await;
}

/// Accepts connections until `stop` is set. Every connection runs in its own task, which also ends
/// on `stop` (an upgraded WebSocket belongs to socketioxide and is closed by `SocketIo::close`).
pub(crate) async fn accept_loop(listener: Listener, stop: watch::Receiver<bool>) {
    let Listener {
        service,
        listener,
        tls,
        app,
        slots,
        mut new_connections,
    } = listener;
    let mut stop_accept = stop.clone();
    loop {
        let (stream, peer) = tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok(pair) => pair,
                Err(error) => {
                    tracing::warn!(service, %error, "accept failed");
                    tokio::time::sleep(ACCEPT_BACKOFF).await;
                    continue;
                }
            },
            () = stopped(&mut stop_accept) => return,
        };
        let now = tokio::time::Instant::now().into_std();
        if !new_connections.admit(peer.ip(), now) {
            metrics::counter!(SOURCE_REFUSED_TOTAL, "limit" => "social_new_connections")
                .increment(1);
            tracing::debug!(service, "too many new connections of an address, closed");
            continue;
        }
        let slot = match slots.enter(peer.ip(), now) {
            Ok(slot) => slot,
            // Dropping the stream closes it. Logged without the peer, once per interval.
            Err(no_place) => {
                let (limit, reason) = match no_place.reason {
                    NoPlaceReason::Full => ("social_places", "connection cap reached"),
                    NoPlaceReason::Source => ("social_connections", "address share reached"),
                };
                metrics::counter!(SOURCE_REFUSED_TOTAL, "limit" => limit).increment(1);
                if let Some(repeats) = no_place.log {
                    tracing::warn!(service, reason, repeats, "connection closed at accept");
                }
                continue;
            }
        };
        let stream = Held {
            // Below the TLS layer, where every byte that leaves counts as progress.
            inner: WriteTimeout::new(stream, WRITE_TIMEOUT),
            _slot: slot,
        };
        let app = app.clone();
        let tls = tls.clone();
        let mut stop_conn = stop.clone();
        tokio::spawn(async move {
            tokio::select! {
                () = connection(service, stream, peer, tls, app) => {}
                () = stopped(&mut stop_conn) => {}
            }
        });
    }
}

async fn connection(
    service: &'static str,
    stream: Held<WriteTimeout<TcpStream>>,
    peer: SocketAddr,
    tls: Option<TlsAcceptor>,
    app: Router,
) {
    match tls {
        None => http(service, peer, stream, app).await,
        Some(acceptor) => {
            match tokio::time::timeout(TLS_HANDSHAKE_TIMEOUT, acceptor.accept(stream)).await {
                Ok(Ok(stream)) => http(service, peer, stream, app).await,
                Ok(Err(error)) => {
                    tracing::debug!(service, peer = %peer, %error, "TLS handshake failed");
                }
                Err(_) => tracing::debug!(service, peer = %peer, "TLS handshake timed out"),
            }
        }
    }
}

async fn http<S>(service: &'static str, peer: SocketAddr, mut stream: S, app: Router)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let started = tokio::time::Instant::now();
    let head = match tokio::time::timeout(HEADER_READ_TIMEOUT, read_head(&mut stream)).await {
        Ok(Ok(head)) => head,
        Ok(Err(error)) => {
            tracing::debug!(service, peer = %peer, %error, "request head not read");
            return;
        }
        Err(_) => {
            tracing::debug!(service, peer = %peer, "request head timed out");
            return;
        }
    };
    let head = match lenient_head(&head) {
        Some(lenient) => {
            metrics::counter!(LENIENT_TARGETS_TOTAL).increment(1);
            tracing::debug!(
                service,
                peer = %peer,
                request = %describe_request_line(&head),
                "request target bytes the http parser refuses were percent-encoded"
            );
            lenient
        }
        None => head,
    };
    if refused_target(&head) {
        tracing::debug!(
            service,
            peer = %peer,
            request = %describe_request_line(&head),
            "request target the http parser refuses"
        );
    }
    let stream = Rewind {
        prefix: head,
        at: 0,
        inner: stream,
    };
    // One header timeout for the read-ahead and hyper together (review M-3).
    let left = HEADER_READ_TIMEOUT.saturating_sub(started.elapsed());
    if left.is_zero() {
        tracing::debug!(service, peer = %peer, "request head timed out");
        return;
    }
    let mut builder = auto::Builder::new(TokioExecutor::new());
    builder
        .http1()
        .timer(TokioTimer::new())
        .header_read_timeout(left)
        .max_buf_size(HTTP_BUFFER);
    let builder = builder.http1_only();
    // The handlers read the client's address from the request (the chat binding, Phase 2 Task 18),
    // canonical so that an IPv4-mapped IPv6 address equals its IPv4 form.
    let canonical = SocketAddr::new(peer.ip().to_canonical(), peer.port());
    let app = app.layer(axum::Extension(PeerAddr(canonical)));
    if let Err(error) = builder
        .serve_connection_with_upgrades(TokioIo::new(stream), TowerToHyperService::new(app))
        .await
    {
        tracing::debug!(service, peer = %peer, %error, "connection ended with an error");
    }
}

/// A stream that yields `prefix` first (the request head the listener read ahead), then `inner`.
struct Rewind<S> {
    prefix: Vec<u8>,
    at: usize,
    inner: S,
}

impl<S: AsyncRead + Unpin> AsyncRead for Rewind<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = &mut *self;
        if let Some(rest) = this.prefix.get(this.at..)
            && !rest.is_empty()
        {
            let n = rest.len().min(buf.remaining());
            buf.put_slice(&rest[..n]);
            this.at += n;
            if this.at == this.prefix.len() {
                // Read through: the head's memory is not kept for the connection's lifetime.
                this.prefix = Vec::new();
                this.at = 0;
            }
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut this.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Rewind<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write_vectored(cx, bufs)
    }

    fn is_write_vectored(&self) -> bool {
        self.inner.is_write_vectored()
    }
}

/// Reads the connection's first request line: until its line end, the end of the stream,
/// [`MAX_HEAD`] bytes, or a first byte that cannot start an HTTP method (a TLS hello on the
/// plaintext listener, which waits for an answer: hyper refuses it at once, as before). Whatever
/// was read is returned (also bytes past the line).
async fn read_head<S: AsyncRead + Unpin>(stream: &mut S) -> io::Result<Vec<u8>> {
    let mut head = Vec::new();
    let mut chunk = [0_u8; 2048];
    // httparse accepts a bare LF line end too; only the new bytes are searched (review M-3).
    let mut line_end = false;
    while head.len() < MAX_HEAD && !line_end && head.first().is_none_or(u8::is_ascii_uppercase) {
        let n = stream.read(&mut chunk).await?;
        let Some(read) = chunk.get(..n).filter(|read| !read.is_empty()) else {
            break;
        };
        line_end = read.contains(&b'\n');
        head.extend_from_slice(read);
    }
    Ok(head)
}

/// The request line of `head` as (method, target, the bytes after the target), or `None` when it
/// has no two spaces before its end.
fn request_line(head: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
    let line = head.get(..line_len(head))?;
    let first = line.iter().position(|&b| b == b' ')?;
    let target_start = first.checked_add(1)?;
    let target_len = line.get(target_start..)?.iter().position(|&b| b == b' ')?;
    let target_end = target_start.checked_add(target_len)?;
    Some((
        head.get(..first)?,
        head.get(target_start..target_end)?,
        head.get(target_end..)?,
    ))
}

/// The length of the request line of `head`: up to its line end (CRLF or a bare LF), or all of it.
fn line_len(head: &[u8]) -> usize {
    match head.iter().position(|&b| b == b'\n') {
        Some(lf) if lf > 0 && head.get(lf - 1) == Some(&b'\r') => lf - 1,
        Some(lf) => lf,
        None => head.len(),
    }
}

/// Printable bytes Node's HTTP parser (llhttp, the official server's) accepts in a request target
/// and the `http` crate refuses in its path or query (`"`, `<`, `>`, `\`, `^`, `` ` ``, `{`, `|`,
/// `}`); every byte above 0x7F is treated the same (the `http` crate refuses invalid UTF-8).
fn is_lenient_byte(b: u8) -> bool {
    matches!(
        b,
        b'"' | b'<' | b'>' | b'\\' | b'^' | b'`' | b'{' | b'|' | b'}'
    ) || b >= 0x80
}

/// `head` with the origin-form request target's [`is_lenient_byte`] bytes percent-encoded, or
/// `None` when it has none, no request line, or another form (an absolute target is handed on as
/// sent, so what parses as its authority is not widened, review M-4). Percent-decoding gives the
/// same bytes, so the query the server reads is unchanged.
pub(crate) fn lenient_head(head: &[u8]) -> Option<Vec<u8>> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let (method, target, rest) = request_line(head)?;
    if target.first() != Some(&b'/') || !target.iter().any(|&b| is_lenient_byte(b)) {
        return None;
    }
    let mut out = Vec::with_capacity(head.len() + 2 * target.len());
    out.extend_from_slice(method);
    out.push(b' ');
    for &b in target {
        if is_lenient_byte(b) {
            out.extend_from_slice(&[b'%', HEX[usize::from(b >> 4)], HEX[usize::from(b & 0x0F)]]);
        } else {
            out.push(b);
        }
    }
    out.extend_from_slice(rest);
    Some(out)
}

/// Whether hyper will refuse the request target of `head`: a byte its request-line parser refuses
/// (httparse: control bytes and DEL), or a target the `http` crate does not parse.
fn refused_target(head: &[u8]) -> bool {
    let Some((_, target, _)) = request_line(head) else {
        return false;
    };
    target.is_empty()
        || target.iter().any(|&b| b < 0x21 || b == 0x7F)
        || axum::http::Uri::try_from(target).is_err()
}

/// The classes of the unusual bytes of `bytes`, in a fixed order.
fn byte_classes(bytes: &[u8]) -> Vec<&'static str> {
    let mut classes = Vec::new();
    let mut note = |present: bool, class: &'static str| {
        if present {
            classes.push(class);
        }
    };
    note(bytes.iter().any(|&b| b < 0x20), "control");
    note(bytes.contains(&b' '), "space");
    note(bytes.contains(&0x7F), "del");
    note(
        bytes.iter().any(|&b| b < 0x80 && is_lenient_byte(b)),
        "printable-refused",
    );
    note(bytes.iter().any(|&b| b >= 0x80), "non-ascii");
    classes
}

/// A name that may be logged: printable ASCII of at most `max` bytes, else its length.
fn loggable(name: &[u8], max: usize) -> String {
    if name.len() <= max && name.iter().all(|&b| (0x21..0x7F).contains(&b)) {
        String::from_utf8_lossy(name).into_owned()
    } else {
        format!("<{} bytes>", name.len())
    }
}

/// The form of the request line of `head`, without any value (R-SEC-1): the method, the target's
/// form and path, each query key with its value's length and the classes of its unusual bytes
/// (Phase 2 Task 30: the evidence for G-P2-14 at the next restart).
pub(crate) fn describe_request_line(head: &[u8]) -> String {
    let Some((method, target, _)) = request_line(head) else {
        let line_end = line_len(head);
        return format!(
            "no request line ({line_end} bytes, classes {:?})",
            byte_classes(head.get(..line_end).unwrap_or_default())
        );
    };
    let (path, query) = match target.iter().position(|&b| b == b'?') {
        Some(at) => (target.get(..at).unwrap_or_default(), target.get(at + 1..)),
        None => (target, None),
    };
    let form = match target.first() {
        Some(b'/') => "origin",
        Some(_) if target.windows(3).any(|w| w == b"://") => "absolute",
        Some(_) => "other",
        None => "empty",
    };
    // Only a known path is logged as sent; any other path (of an absolute target: its scheme,
    // authority and userinfo too) by its length (review I-3).
    let path_text = if KNOWN_PATHS.contains(&path) {
        loggable(path, 16)
    } else {
        format!("<{} bytes>", path.len())
    };
    let mut text = format!(
        "method={} form={form} path={path_text} path_classes={:?}",
        loggable(method, 16),
        byte_classes(path)
    );
    if let Some(query) = query {
        let keys: Vec<String> = query
            .split(|&b| b == b'&')
            .map(|pair| {
                match pair.iter().position(|&b| b == b'=') {
                    Some(at) => {
                        let key = pair.get(..at).unwrap_or_default();
                        let value = pair.get(at + 1..).unwrap_or_default();
                        format!(
                            "{}:{}{:?}",
                            loggable(key, 32),
                            value.len(),
                            byte_classes(value)
                        )
                    }
                    // A pair without `=` may be a bare value (review I-3): its form only.
                    None => format!("<no '='>:{}{:?}", pair.len(), byte_classes(pair)),
                }
            })
            .collect();
        let _ = write!(text, " query=[{}]", keys.join(", "));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECONNECT: &[u8] = b"GET /socket.io/?EIO=4&transport=websocket&t=1765000000&GUID=ab%2Dcd&RND=249305&TKN=0123abcd HTTP/1.1\r\nHost: chat.riseonlineworld.com:8443\r\n\r\n";

    /// `GET <target> HTTP/1.1` and an empty line: the target's bytes as given (built from short
    /// literals, never a copied request).
    fn request(target: &[u8]) -> Vec<u8> {
        [b"GET ".as_slice(), target, b" HTTP/1.1\r\n\r\n"].concat()
    }

    #[test]
    fn a_plain_target_is_left_as_sent() {
        assert_eq!(lenient_head(RECONNECT), None);
        assert!(!refused_target(RECONNECT));
    }

    #[test]
    fn printable_bytes_node_accepts_are_percent_encoded_and_the_rest_kept() {
        let head = b"GET /socket.io/?EIO=4&GUID=a\"b<c>&TKN=x`y HTTP/1.1\r\nHost: h\r\n\r\nrest";
        // Vacuum guard: hyper would refuse it as sent.
        assert!(refused_target(head));
        let lenient = lenient_head(head).unwrap();
        assert_eq!(
            lenient,
            b"GET /socket.io/?EIO=4&GUID=a%22b%3Cc%3E&TKN=x%60y HTTP/1.1\r\nHost: h\r\n\r\nrest"
        );
        assert!(!refused_target(&lenient));
        // A byte above 0x7F (invalid UTF-8 here) is encoded too.
        let high = request(&[b"/?k=".as_slice(), &[0xFF]].concat());
        assert!(refused_target(&high));
        assert_eq!(lenient_head(&high).unwrap(), request(b"/?k=%FF"));
    }

    #[test]
    fn a_control_byte_or_a_target_without_a_slash_is_still_refused() {
        let control = request(&[b"/socket.io/?EIO=4&GUID=a".as_slice(), &[0x01], b"b"].concat());
        assert_eq!(lenient_head(&control), None);
        assert!(refused_target(&control));
        let relative = b"GET socket.io/?EIO=4 HTTP/1.1\r\n\r\n";
        assert!(refused_target(relative));
    }

    #[test]
    fn the_description_names_keys_and_lengths_never_values() {
        let text = describe_request_line(RECONNECT);
        assert_eq!(
            text,
            "method=GET form=origin path=/socket.io/ path_classes=[] query=[EIO:1[], \
             transport:9[], t:10[], GUID:7[], RND:6[], TKN:8[]]"
        );
        for value in ["websocket", "ab%2Dcd", "249305", "0123abcd", "1765000000"] {
            assert!(!text.contains(value), "{value} in {text}");
        }
        let odd = request(
            &[
                b"socket.io/?EIO=4&GUID=se".as_slice(),
                &[0x01],
                b"cret",
                &[0xC3],
            ]
            .concat(),
        );
        let text = describe_request_line(&odd);
        assert!(
            text.contains("form=other") && text.contains("GUID:8[\"control\", \"non-ascii\"]"),
            "{text}"
        );
        assert!(!text.contains("cret"), "{text}");
        assert_eq!(
            describe_request_line(b"\x16\x03\x01garbage"),
            "no request line (10 bytes, classes [\"control\"])"
        );
    }

    /// Review I-3 (R-SEC-1): a query pair without `=`, a path that is not a known one and an
    /// absolute-form target are logged by form only.
    #[test]
    fn a_pair_without_a_value_and_an_unknown_path_are_logged_by_form_only() {
        let text = describe_request_line(&request(b"/socket.io/?EIO=4&SECRETTOKEN42"));
        assert!(text.contains("<no '='>:13[]"), "{text}");
        assert!(!text.contains("SECRETTOKEN42"), "{text}");
        let text = describe_request_line(&request(b"/socket.io/&TKN=abc123"));
        assert!(text.contains("path=<22 bytes>"), "{text}");
        assert!(!text.contains("abc123"), "{text}");
        let text = describe_request_line(&request(
            b"http://user:pw@chat.example:8443/socket.io/?EIO=4",
        ));
        assert!(text.contains("form=absolute"), "{text}");
        assert!(!text.contains("user") && !text.contains("pw@"), "{text}");
    }

    /// Review M-4: only an origin-form target is rewritten; an absolute one (its authority
    /// included) is handed on as sent.
    #[test]
    fn an_absolute_target_is_left_as_sent() {
        assert_eq!(lenient_head(&request(br"http://a\@b/?k=<")), None);
    }

    /// Review M-3: httparse accepts a bare LF line end; the read-ahead does too.
    #[tokio::test]
    async fn a_bare_lf_request_line_is_read_and_rewritten() {
        let (mut client, mut server) = tokio::io::duplex(256);
        tokio::io::AsyncWriteExt::write_all(&mut client, b"GET /?k=< HTTP/1.1\nHost: h\n\n")
            .await
            .unwrap();
        let head = tokio::time::timeout(Duration::from_secs(1), read_head(&mut server))
            .await
            .expect("read_head waited for a CRLF")
            .unwrap();
        assert_eq!(
            lenient_head(&head).unwrap(),
            b"GET /?k=%3C HTTP/1.1\nHost: h\n\n"
        );
        drop(client);
    }

    #[tokio::test]
    async fn a_tls_hello_is_handed_on_without_waiting_for_a_line_end() {
        // The client waits for the server's hello: no line end ever comes.
        let (mut client, mut server) = tokio::io::duplex(64);
        tokio::io::AsyncWriteExt::write_all(&mut client, &[0x16, 0x03, 0x01, 0x00, 0x05])
            .await
            .unwrap();
        let head = tokio::time::timeout(Duration::from_secs(1), read_head(&mut server))
            .await
            .expect("read_head waited for a line end")
            .unwrap();
        assert_eq!(head, [0x16, 0x03, 0x01, 0x00, 0x05]);
        drop(client);
    }

    /// Phase 8 Task 4: a client that asks for a large answer and does not read it is cut off, and its slot
    /// is free again.
    #[tokio::test]
    async fn a_client_that_does_not_read_frees_its_slot() {
        let slots = SourcePlaces::new(
            ro_util::source_places::PlaceLimits::shared(1, 1, 1),
            ro_util::source_limit::Sources::default(),
            REFUSED_LOG_INTERVAL,
        );
        let peer: SocketAddr = "127.0.0.1:4000".parse().unwrap();
        let slot = slots
            .enter(peer.ip(), tokio::time::Instant::now().into_std())
            .unwrap();
        let (server_side, mut client) = tokio::io::duplex(1024);
        let stream = Held {
            inner: WriteTimeout::new(server_side, WRITE_TIMEOUT),
            _slot: slot,
        };
        tokio::time::pause();
        let app = Router::new().fallback(|| async { vec![b'x'; 1 << 20] });
        let served = tokio::spawn(http("test", peer, stream, app));
        tokio::io::AsyncWriteExt::write_all(&mut client, b"GET / HTTP/1.1\r\nHost: h\r\n\r\n")
            .await
            .unwrap();
        assert_eq!(slots.open(), 1, "vacuum guard");
        tokio::time::timeout(WRITE_TIMEOUT * 4, served)
            .await
            .expect("the connection is still held")
            .unwrap();
        assert_eq!(slots.open(), 0);
    }

    #[tokio::test]
    async fn the_head_is_replayed_before_the_rest_of_the_stream() {
        let (mut client, server) = tokio::io::duplex(64);
        tokio::io::AsyncWriteExt::write_all(&mut client, b"GET / HTTP/1.1\r\n\r\nafter")
            .await
            .unwrap();
        drop(client);
        let mut server = server;
        let head = read_head(&mut server).await.unwrap();
        assert!(head.starts_with(b"GET / HTTP/1.1\r\n\r\n"));
        let mut replay = Rewind {
            prefix: head,
            at: 0,
            inner: server,
        };
        let mut all = Vec::new();
        replay.read_to_end(&mut all).await.unwrap();
        assert_eq!(all, b"GET / HTTP/1.1\r\n\r\nafter");
    }
}
