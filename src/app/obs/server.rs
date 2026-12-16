use super::http::{self, Request, reply};
use super::style::{self, Style, Styles};
use super::{Event, Snapshot};
use crate::storage::Storage;
use futures::{SinkExt, StreamExt, channel::mpsc, stream::FuturesUnordered};
use reqwest::StatusCode as Status;
use serde::Serialize;
use std::io;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, watch};

const CLIENT_LIMIT: usize = 24;
const JSON: &str = "application/json";
const HTML: &str = "text/html; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";

fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    Some(match path {
        "/" | "/?preview" => (HTML, include_bytes!("../../../assets/obs/index.html")),
        "/widget.js" => (JS, include_bytes!("../../../assets/obs/widget.js")),
        "/template.js" => (JS, include_bytes!("../../../assets/obs/template.js")),
        "/widget.css" => (CSS, include_bytes!("../../../assets/obs/widget.css")),
        "/editor" => (HTML, include_bytes!("../../../assets/obs/editor.html")),
        "/editor.js" => (JS, include_bytes!("../../../assets/obs/editor.js")),
        "/editor.css" => (CSS, include_bytes!("../../../assets/obs/editor.css")),
        "/controls.js" => (JS, include_bytes!("../../../assets/obs/controls.js")),
        "/code.js" => (JS, include_bytes!("../../../assets/obs/code.js")),
        "/preview.js" => (JS, include_bytes!("../../../assets/obs/preview.js")),
        "/selection.js" => (JS, include_bytes!("../../../assets/obs/selection.js")),
        "/geometry.js" => (JS, include_bytes!("../../../assets/obs/geometry.js")),
        "/guides.js" => (JS, include_bytes!("../../../assets/obs/guides.js")),
        "/schema.json" => (JSON, style::SCHEMA.as_bytes()),
        "/icon.svg" => ("image/svg+xml", include_bytes!("../../../assets/icon.svg")),
        _ => return None,
    })
}

pub(super) async fn run(
    address: &str,
    storage: Storage,
    feed: watch::Receiver<Snapshot>,
    events: &mut mpsc::Sender<Event>,
) -> io::Result<()> {
    let listener = TcpListener::bind(address).await?;
    let (styles, style_error) = Styles::load(storage).await;
    if events.send(Event::Ready { style_error }).await.is_err() {
        return Ok(());
    }
    serve(listener, feed, styles).await
}

pub(super) async fn serve(
    listener: TcpListener,
    mut feed: watch::Receiver<Snapshot>,
    styles: Styles,
) -> io::Result<()> {
    let host = listener.local_addr()?.to_string();
    let streams = Semaphore::new(CLIENT_LIMIT / 2);
    let mut connections = FuturesUnordered::new();
    loop {
        tokio::select! {
            biased;
            changed = feed.changed() => {
                if changed.is_err() {
                    return Ok(());
                }
            }
            Some(_) = connections.next(), if !connections.is_empty() => {}
            incoming = listener.accept(), if connections.len() < CLIENT_LIMIT => {
                let (socket, peer) = match incoming {
                    Err(e) if e.kind() == io::ErrorKind::ConnectionAborted => continue,
                    other => other?,
                };
                if peer.ip() == Ipv4Addr::LOCALHOST {
                    connections.push(handle(socket, &host, feed.clone(), &styles, &streams));
                }
            }
        }
    }
}

async fn handle(
    mut socket: TcpStream,
    host: &str,
    mut feed: watch::Receiver<Snapshot>,
    styles: &Styles,
    streams: &Semaphore,
) -> io::Result<()> {
    let status = match http::receive(&mut socket, host).await {
        Err(status) => status,
        Ok(Request::Write(bytes)) => match style::parse(&bytes) {
            None => Status::BAD_REQUEST,
            Some(style) => match styles.save(style).await {
                Ok(()) => Status::NO_CONTENT,
                Err(()) => Status::INTERNAL_SERVER_ERROR,
            },
        },
        Ok(Request::Read(path)) => {
            if let Some((kind, data)) = asset(&path) {
                return reply(&mut socket, Status::OK, kind, data).await;
            }
            match path.as_str() {
                "/api/state" => {
                    let mut data = Vec::new();
                    let style = styles.subscribe().borrow().clone();
                    serialize(&mut data, &mut feed, Some(style))?;
                    return reply(&mut socket, Status::OK, JSON, &data).await;
                }
                "/events" => match streams.try_acquire() {
                    Ok(_slot) => return stream(socket, feed, styles.subscribe()).await,
                    Err(_) => Status::SERVICE_UNAVAILABLE,
                },
                _ => {
                    let cover = feed.borrow().cover(&path);
                    if let Some(cover) = cover
                        && let Some(data) = cover.png().await
                    {
                        return reply(&mut socket, Status::OK, "image/png", data).await;
                    }
                    Status::NOT_FOUND
                }
            }
        }
    };
    reply(&mut socket, status, "text/plain", &[]).await
}

fn serialize(
    output: &mut Vec<u8>,
    feed: &mut watch::Receiver<Snapshot>,
    style: Option<Arc<Style>>,
) -> io::Result<()> {
    #[derive(Serialize)]
    struct Data {
        #[serde(flatten)]
        snapshot: Snapshot,
        #[serde(skip_serializing_if = "Option::is_none")]
        style: Option<Arc<Style>>,
    }
    let data = Data {
        snapshot: feed.borrow_and_update().clone(),
        style,
    };
    serde_json::to_writer(output, &data).map_err(io::Error::other)
}

async fn stream(
    mut socket: TcpStream,
    mut feed: watch::Receiver<Snapshot>,
    mut styles: watch::Receiver<Arc<Style>>,
) -> io::Result<()> {
    http::start_events(&mut socket).await?;
    let mut buffer = Vec::with_capacity(2048);
    let mut byte = [0];
    // Send the HTML and CSS only on connect and save, never on a clock tick.
    let mut style = Some(styles.borrow_and_update().clone());
    loop {
        buffer.clear();
        buffer.extend_from_slice(b"data: ");
        serialize(&mut buffer, &mut feed, style.take())?;
        buffer.extend_from_slice(b"\n\n");
        http::write(&mut socket, &buffer).await?;
        loop {
            tokio::select! {
                _ = socket.read(&mut byte) => return Ok(()),
                result = feed.changed() => if result.is_ok() { break } else { return Ok(()) },
                result = styles.changed() => {
                    if result.is_err() {
                        return Ok(());
                    }
                    style = Some(styles.borrow_and_update().clone());
                    break;
                }
                _ = tokio::time::sleep(Duration::from_secs(15)) => {
                    http::write(&mut socket, b": keepalive\n\n").await?;
                }
            }
        }
    }
}
