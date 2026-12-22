//! TCP accept loops for HTTP and HTTPS.

use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context as TaskContext, Poll, ready};
use std::time::Duration;

use anyhow::{Context, Result};
use axum::Router;
use axum::body::Body;
use ferropost_api::ConnInfo;
use hyper::body::{Body as HttpBody, Frame, Incoming, SizeHint};
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use hyper_util::server::conn::auto::Builder;
use hyper_util::server::graceful::Watcher;
use hyper_util::service::TowerToHyperService;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::time::Sleep;
use tokio_rustls::LazyConfigAcceptor;
use tower::ServiceExt;

use crate::clients::Clients;
use crate::tls::CertStore;

const TLS_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a request body may stop arriving.
const BODY_IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// HTTP/2 connections are pinged, idle ones too; a peer that does not
/// answer is gone. Browsers answer, so long streams go on.
const HTTP2_PING_INTERVAL: Duration = Duration::from_secs(60);
const HTTP2_PING_TIMEOUT: Duration = Duration::from_secs(20);
/// Requests one HTTP/2 connection may have open; browsers queue the rest.
/// Each can hold a body in memory.
const HTTP2_STREAMS: u32 = 32;
const HTTP2_PREFACE: &[u8] = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n";

/// Binds dual-stack when IPv6 is available, IPv4 otherwise.
pub async fn bind(port: u16) -> Result<TcpListener> {
    match TcpListener::bind((Ipv6Addr::UNSPECIFIED, port)).await {
        Ok(listener) => Ok(listener),
        Err(err) => {
            tracing::debug!(port, %err, "IPv6 bind failed; falling back to IPv4");
            TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))
                .await
                .with_context(|| format!("bind port {port}"))
        }
    }
}

/// Accepts connections until `shutdown` flips. Each connection is registered
/// with the graceful-shutdown watcher produced by `watcher`.
pub async fn serve(
    listener: TcpListener,
    app: Router,
    certs: Option<Arc<CertStore>>,
    clients: Clients,
    watcher: impl Fn() -> Watcher,
    mut shutdown: watch::Receiver<bool>,
) {
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, peer)) => {
                    let Some(place) = clients.enter(peer.ip()) else {
                        tracing::debug!(%peer, "too many connections from this client");
                        continue;
                    };
                    let app = app.clone();
                    let certs = certs.clone();
                    let watcher = watcher();
                    tokio::spawn(async move {
                        handle(stream, peer, app, certs, watcher).await;
                        drop(place);
                    });
                }
                Err(err) => {
                    // Usually EMFILE; back off instead of spinning.
                    tracing::warn!(%err, "accept failed");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
            _ = shutdown.changed() => break,
        }
    }
}

async fn handle(
    stream: TcpStream,
    peer: SocketAddr,
    app: Router,
    certs: Option<Arc<CertStore>>,
    watcher: Watcher,
) {
    let _ = stream.set_nodelay(true);
    let info = ConnInfo {
        peer,
        tls: certs.is_some(),
    };
    let service =
        TowerToHyperService::new(tower::service_fn(move |req: hyper::Request<Incoming>| {
            let mut req = req.map(|body| Body::new(Arriving::new(body, BODY_IDLE_TIMEOUT)));
            req.extensions_mut().insert(info);
            app.clone().oneshot(req)
        }));

    let mut builder = Builder::new(TokioExecutor::new());
    builder
        .http1()
        .timer(TokioTimer::new())
        .header_read_timeout(HEADER_READ_TIMEOUT);
    builder
        .http2()
        .timer(TokioTimer::new())
        .max_concurrent_streams(HTTP2_STREAMS)
        .keep_alive_interval(HTTP2_PING_INTERVAL)
        .keep_alive_timeout(HTTP2_PING_TIMEOUT);

    let result = match certs {
        None => {
            let conn = builder.serve_connection_with_upgrades(opening(stream), service);
            watcher.watch(conn.into_owned()).await
        }
        Some(certs) => {
            let Some(tls) = handshake(stream, &certs).await else {
                return;
            };
            let conn = builder.serve_connection_with_upgrades(opening(tls), service);
            watcher.watch(conn.into_owned()).await
        }
    };
    if let Err(err) = result {
        tracing::debug!(%peer, error = %err, "connection closed with error");
    }
}

fn opening<S>(io: S) -> TokioIo<Opening<S>> {
    TokioIo::new(Opening::new(io, HEADER_READ_TIMEOUT))
}

/// Closes a connection that does not show in time whether it speaks HTTP/1
/// or HTTP/2. hyper-util waits for that without a limit; its own timeouts
/// (request headers, pings) only start afterwards. Once the version is
/// known this does nothing any more.
struct Opening<S> {
    io: S,
    /// Bytes read so far, all of them the start of the HTTP/2 preface.
    seen: usize,
    deadline: Option<Pin<Box<Sleep>>>,
}

impl<S> Opening<S> {
    fn new(io: S, limit: Duration) -> Self {
        Self {
            io,
            seen: 0,
            deadline: Some(Box::pin(tokio::time::sleep(limit))),
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Opening<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let before = buf.filled().len();
        let polled = Pin::new(&mut this.io).poll_read(cx, buf);
        let Some(deadline) = this.deadline.as_mut() else {
            return polled;
        };
        if polled.is_pending() {
            ready!(deadline.as_mut().poll(cx));
            return Poll::Ready(Err(io::ErrorKind::TimedOut.into()));
        }
        let new = &buf.filled()[before..];
        let maybe_http2 = !new.is_empty() && HTTP2_PREFACE[this.seen..].starts_with(new);
        this.seen += new.len();
        if !maybe_http2 || this.seen == HTTP2_PREFACE.len() {
            this.deadline = None;
        }
        polled
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Opening<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().io).poll_write(cx, buf)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().io).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().io).poll_shutdown(cx)
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().io).poll_write_vectored(cx, bufs)
    }

    fn is_write_vectored(&self) -> bool {
        self.io.is_write_vectored()
    }
}

/// A request body that fails when nothing of it arrives for `limit` while
/// it is read; a client could otherwise hold a request open for ever.
struct Arriving<B> {
    body: B,
    limit: Duration,
    /// Set while waiting for the next part.
    deadline: Option<Pin<Box<Sleep>>>,
}

impl<B> Arriving<B> {
    fn new(body: B, limit: Duration) -> Self {
        Self {
            body,
            limit,
            deadline: None,
        }
    }
}

impl<B> HttpBody for Arriving<B>
where
    B: HttpBody + Unpin,
    B::Error: Into<axum::BoxError>,
{
    type Data = B::Data;
    type Error = axum::BoxError;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
    ) -> Poll<Option<Result<Frame<B::Data>, axum::BoxError>>> {
        let this = self.get_mut();
        if let Poll::Ready(frame) = Pin::new(&mut this.body).poll_frame(cx) {
            this.deadline = None;
            return Poll::Ready(frame.map(|f| f.map_err(Into::into)));
        }
        let limit = this.limit;
        let deadline = this
            .deadline
            .get_or_insert_with(|| Box::pin(tokio::time::sleep(limit)));
        ready!(deadline.as_mut().poll(cx));
        Poll::Ready(Some(Err(io::Error::from(io::ErrorKind::TimedOut).into())))
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}

async fn handshake(
    stream: TcpStream,
    certs: &CertStore,
) -> Option<tokio_rustls::server::TlsStream<TcpStream>> {
    let accept = async {
        let start = LazyConfigAcceptor::new(rustls::server::Acceptor::default(), stream).await?;
        let sni = start.client_hello().server_name().map(str::to_owned);
        let config = certs.config_for(sni.as_deref()).await;
        start.into_stream(config).await
    };
    match tokio::time::timeout(TLS_HANDSHAKE_TIMEOUT, accept).await {
        Ok(Ok(tls)) => Some(tls),
        Ok(Err(err)) => {
            tracing::debug!(error = %err, "TLS handshake failed");
            None
        }
        Err(_) => {
            tracing::debug!("TLS handshake timed out");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    const LIMIT: Duration = Duration::from_millis(50);

    /// Sends `parts`, reads them back, then waits well past the limit for
    /// more: `Some` with the error that ended the wait, `None` when the
    /// connection was left alone.
    async fn wait_after(parts: &[&[u8]]) -> Option<io::ErrorKind> {
        let (mut client, server) = tokio::io::duplex(256);
        let mut server = Opening::new(server, LIMIT);
        for part in parts {
            client.write_all(part).await.expect("write");
            let mut got = vec![0; part.len()];
            server.read_exact(&mut got).await.expect("read");
            assert_eq!(got, *part);
        }
        let mut buf = [0; 16];
        match tokio::time::timeout(LIMIT * 6, server.read(&mut buf)).await {
            Ok(read) => Some(read.expect_err("nothing was sent").kind()),
            Err(_) => None,
        }
    }

    /// A body whose next part comes after `0`, or never.
    struct Slow(Option<Pin<Box<Sleep>>>);

    impl HttpBody for Slow {
        type Data = hyper::body::Bytes;
        type Error = std::convert::Infallible;

        fn poll_frame(
            mut self: Pin<&mut Self>,
            cx: &mut TaskContext<'_>,
        ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
            let Some(wait) = self.0.as_mut() else {
                return Poll::Pending;
            };
            ready!(wait.as_mut().poll(cx));
            self.0 = None;
            Poll::Ready(Some(Ok(Frame::data(Self::Data::from_static(b"x")))))
        }
    }

    #[tokio::test]
    async fn stalled_bodies_fail() {
        let part = Box::pin(tokio::time::sleep(LIMIT / 5));
        let mut body = Arriving::new(Slow(Some(part)), LIMIT);
        let first = std::future::poll_fn(|cx| Pin::new(&mut body).poll_frame(cx)).await;
        assert!(first.expect("a part").is_ok());
        let next = std::future::poll_fn(|cx| Pin::new(&mut body).poll_frame(cx)).await;
        assert!(next.expect("an end").is_err());
    }

    #[tokio::test]
    async fn silent_connections_are_closed() {
        assert_eq!(wait_after(&[]).await, Some(io::ErrorKind::TimedOut));
        assert_eq!(
            wait_after(&[b"PRI *"]).await,
            Some(io::ErrorKind::TimedOut),
            "part of the HTTP/2 preface says nothing yet"
        );
    }

    #[tokio::test]
    async fn open_connections_are_left_alone() {
        assert_eq!(wait_after(&[b"GET / HTTP/1.1\r\n"]).await, None);
        assert_eq!(wait_after(&[b"P", b"OST"]).await, None);
        assert_eq!(wait_after(&[HTTP2_PREFACE]).await, None);
        let (first, rest) = HTTP2_PREFACE.split_at(7);
        assert_eq!(wait_after(&[first, rest]).await, None);
    }
}
