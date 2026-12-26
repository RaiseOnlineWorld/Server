//! The Socket.IO client of the social end-to-end test, after the `SioClient` of
//! `crates/ro-social/tests/support/mod.rs`: Engine.IO v4 and Socket.IO v5 on the WebSocket transport,
//! over TLS. Two things are its own:
//!
//! - it connects from a chosen local address: the chat binds a socket by the address of its player's zone
//!   login (K128), so three players need three addresses;
//! - a task of its own reads the socket all the time, answers the server's pings and hands every event on,
//!   so that no socket misses its pong while the test waits for another one; the server's Socket.IO
//!   disconnect of namespace `/` (`41`) or the end of the connection ends it ([`Sio::closed_within`]).

use std::collections::VecDeque;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use futures::{SinkExt, StreamExt};
use rustls::pki_types::{CertificateDer, ServerName};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use crate::common::WAIT;

/// One event: its name and its first argument.
pub type SioEvent = (String, Value);

type Ws = WebSocketStream<TlsStream<TcpStream>>;

/// A client configuration that trusts the certificate `cert_der` alone.
pub fn trusting(cert_der: &[u8]) -> Arc<rustls::ClientConfig> {
    let mut roots = rustls::RootCertStore::empty();
    roots.add(CertificateDer::from(cert_der.to_vec())).unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    Arc::new(config)
}

/// A Socket.IO client connected to namespace `/`.
pub struct Sio {
    /// Whose socket it is, for the failure messages.
    who: String,
    /// Engine.IO text frames to send.
    out: mpsc::UnboundedSender<String>,
    /// The events the reading task handed on.
    events: mpsc::UnboundedReceiver<SioEvent>,
    /// Events read and not taken yet.
    held: VecDeque<SioEvent>,
}

impl Sio {
    /// Connects from `local` to `addr` with the TLS name and `Host` `host` and the extra query `query`
    /// (`&k=v...`), and completes the Socket.IO connect of namespace `/`.
    pub async fn connect(
        who: &str,
        local: IpAddr,
        addr: SocketAddr,
        host: &str,
        tls: &Arc<rustls::ClientConfig>,
        query: &str,
    ) -> Self {
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.bind(SocketAddr::new(local, 0)).unwrap();
        let tcp = tokio::time::timeout(WAIT, socket.connect(addr))
            .await
            .unwrap()
            .unwrap();
        let name = ServerName::try_from(host.to_owned()).unwrap();
        let stream = TlsConnector::from(Arc::clone(tls))
            .connect(name, tcp)
            .await
            .unwrap();
        // The TLS session is ours, so the URL only feeds the request line and the Host header.
        let url = format!(
            "ws://{host}:{}/socket.io/?EIO=4&transport=websocket&t=1{query}",
            addr.port()
        );
        let request = url.into_client_request().unwrap();
        let (mut ws, _) = tokio_tungstenite::client_async(request, stream)
            .await
            .unwrap();
        let open = next_text(&mut ws).await;
        assert!(
            open.as_deref().is_some_and(|open| open.starts_with('0')),
            "{who}: not an Engine.IO open packet: {open:?}"
        );
        ws.send(Message::text("40".to_owned())).await.unwrap();
        let mut held = VecDeque::new();
        loop {
            let text = next_text(&mut ws)
                .await
                .unwrap_or_else(|| panic!("{who}: no Socket.IO connect answer"));
            if text.starts_with("40") {
                break;
            }
            if let Some(event) = parse_event(&text) {
                held.push_back(event);
            }
        }
        let (out, outgoing) = mpsc::unbounded_channel();
        let (handed, events) = mpsc::unbounded_channel();
        tokio::spawn(pump(ws, outgoing, handed));
        Self {
            who: who.to_owned(),
            out,
            events,
            held,
        }
    }

    /// Emits `event` with `data`.
    pub fn emit(&self, event: &str, data: Value) {
        let frame = format!("42{}", json!([event, data]));
        assert!(
            self.out.send(frame).is_ok(),
            "{}: the socket is closed",
            self.who
        );
    }

    /// The next event within `wait`; `None` when none came or the socket closed.
    pub async fn next_within(&mut self, wait: Duration) -> Option<SioEvent> {
        if let Some(event) = self.held.pop_front() {
            return Some(event);
        }
        tokio::time::timeout(wait, self.events.recv())
            .await
            .ok()
            .flatten()
    }

    /// Whether the server ends the socket within `wait`: its Socket.IO disconnect or the end of the connection
    /// (events on the way are dropped); `false` when it is still open then.
    pub async fn closed_within(&mut self, wait: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            match tokio::time::timeout_at(deadline, self.events.recv()).await {
                Err(_) => return false,
                Ok(None) => return true,
                Ok(Some(_)) => {}
            }
        }
    }

    /// The first event `wanted` accepts within [`WAIT`], with every event that came before it. Fails the
    /// test, naming `what`, when none comes.
    pub async fn until(
        &mut self,
        what: &str,
        wanted: impl Fn(&str, &Value) -> bool,
    ) -> (Value, Vec<SioEvent>) {
        let deadline = tokio::time::Instant::now() + WAIT;
        let mut before = Vec::new();
        loop {
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            let Some((name, data)) = self.next_within(left).await else {
                panic!(
                    "{}: no {what} within {WAIT:?}; came before: {before:?}",
                    self.who
                );
            };
            if wanted(&name, &data) {
                return (data, before);
            }
            before.push((name, data));
        }
    }
}

/// Sends what the test emits, answers the server's pings and hands every event on, until either side ends.
async fn pump(
    mut ws: Ws,
    mut outgoing: mpsc::UnboundedReceiver<String>,
    handed: mpsc::UnboundedSender<SioEvent>,
) {
    loop {
        tokio::select! {
            frame = outgoing.recv() => {
                let Some(text) = frame else {
                    let _ = ws.close(None).await;
                    return;
                };
                if ws.send(Message::text(text)).await.is_err() {
                    return;
                }
            }
            incoming = ws.next() => {
                let text = match incoming {
                    Some(Ok(Message::Text(text))) => text.as_str().to_owned(),
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                    Some(Ok(_)) => String::new(),
                };
                if text == "2" {
                    if ws.send(Message::text("3".to_owned())).await.is_err() {
                        return;
                    }
                } else if text.starts_with("41") {
                    // The server disconnected the socket from namespace `/`.
                    return;
                } else if let Some(event) = parse_event(&text)
                    && handed.send(event).is_err()
                {
                    return;
                }
            }
        }
    }
}

/// The next text frame within [`WAIT`], the server's pings answered; `None` on a close or a timeout.
async fn next_text(ws: &mut Ws) -> Option<String> {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let frame = tokio::time::timeout_at(deadline, ws.next()).await.ok()??;
        match frame.ok()? {
            Message::Text(text) => {
                let text = text.as_str().to_owned();
                if text == "2" {
                    ws.send(Message::text("3".to_owned())).await.ok()?;
                    continue;
                }
                return Some(text);
            }
            Message::Close(_) => return None,
            _ => {}
        }
    }
}

/// The name and the first argument of a Socket.IO event packet (`42[...]`).
fn parse_event(text: &str) -> Option<SioEvent> {
    let body = text.strip_prefix("42")?;
    let mut items: Vec<Value> = serde_json::from_str(body).ok()?;
    if items.is_empty() {
        return None;
    }
    let name = items.remove(0).as_str()?.to_owned();
    let data = items.into_iter().next().unwrap_or(Value::Null);
    Some((name, data))
}
