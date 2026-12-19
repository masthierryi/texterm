//! One binary WebSocket message per frame. The wire header is a kind byte,
//! a presence byte and, if present, a big-endian u64 transfer ID.
//! BundleMeta describes the total length. Within an ID chunks are ordered.
use super::auth::{Access, Denied, Grant};
use futures_util::{SinkExt, StreamExt};
use std::{fmt, future::Future, io, net::SocketAddr, time::Duration};
use tokio::net::TcpStream;
use tokio_tungstenite::{
    WebSocketStream, accept_hdr_async_with_config,
    tungstenite::{
        Message,
        handshake::server::{Request, Response},
        http::{
            StatusCode,
            header::{AUTHORIZATION, HOST, ORIGIN, SEC_WEBSOCKET_PROTOCOL},
        },
        protocol::{CloseFrame, WebSocketConfig},
    },
};

pub const CHUNK_SIZE: usize = 128 * 1024;
const MAX_MESSAGE: usize = CHUNK_SIZE + 10;

pub const AUTH_REVOKED: u16 = 4001;
pub const VERSION_MISMATCH: u16 = 4002;
pub const RATE_LIMIT: u16 = 4003;
pub const FRAME_TOO_LARGE: u16 = 4004;
pub const FORBIDDEN_ROLE: u16 = 4005;
pub const INVALID_FRAME: u16 = 4006;

fn limits() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_frame_size(Some(MAX_MESSAGE))
        .max_message_size(Some(MAX_MESSAGE))
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    Control = 0,
    Auth = 1,
    SyncText = 2,
    FileOp = 3,
    Awareness = 4,
    Comment = 5,
    BundleMeta = 6,
    BundleChunk = 7,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Frame {
    pub kind: FrameKind,
    pub transfer_id: Option<u64>,
    pub payload: Vec<u8>,
}

// Payloads may contain credentials, even on a malformed non-Auth frame.
impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Frame")
            .field("kind", &self.kind)
            .field("transfer_id", &self.transfer_id)
            .finish_non_exhaustive()
    }
}

impl Frame {
    fn validate(&self) -> io::Result<()> {
        if self.payload.len() > CHUNK_SIZE
            || (self.kind == FrameKind::BundleChunk && self.transfer_id.is_none())
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut bytes = Vec::with_capacity(10 + self.payload.len());
        bytes.extend([self.kind as u8, u8::from(self.transfer_id.is_some())]);
        if let Some(id) = self.transfer_id {
            bytes.extend(id.to_be_bytes());
        }
        bytes.extend(&self.payload);
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        use FrameKind::*;
        let [tag, flag, rest @ ..] = bytes else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        let kind = *[
            Control,
            Auth,
            SyncText,
            FileOp,
            Awareness,
            Comment,
            BundleMeta,
            BundleChunk,
        ]
        .get(usize::from(*tag))
        .ok_or(io::ErrorKind::InvalidData)?;
        let (transfer_id, payload) = match flag {
            0 => (None, rest),
            1 => {
                let (id, data) = rest
                    .split_first_chunk::<8>()
                    .ok_or(io::ErrorKind::InvalidData)?;
                (Some(u64::from_be_bytes(*id)), data)
            }
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        if bytes.len() > MAX_MESSAGE {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let frame = Self {
            kind,
            transfer_id,
            payload: payload.to_vec(),
        };
        frame.validate()?;
        Ok(frame)
    }
}

/// Lazy so the sender never queues a complete PDF ahead of interactive traffic.
pub fn chunks(id: u64, data: &[u8]) -> impl Iterator<Item = Frame> {
    data.chunks(CHUNK_SIZE).map(move |chunk| Frame {
        kind: FrameKind::BundleChunk,
        transfer_id: Some(id),
        payload: chunk.to_vec(),
    })
}

pub trait Transport: Send {
    fn send(&mut self, frame: Frame) -> impl Future<Output = io::Result<()>> + Send;
    fn receive(&mut self) -> impl Future<Output = io::Result<Option<Frame>>> + Send;
}

/// Poll the interactive queue again after every flushed chunk. Only one
/// chunk can be in flight before a newly queued edit gets a turn.
pub async fn send_bundle(
    transport: &mut impl Transport,
    id: u64,
    data: &[u8],
    interactive: &mut tokio::sync::mpsc::Receiver<Frame>,
) -> io::Result<()> {
    for chunk in chunks(id, data) {
        while let Ok(edit) = interactive.try_recv() {
            transport.send(edit).await?;
        }
        transport.send(chunk).await?;
        tokio::task::yield_now().await;
    }
    Ok(())
}

pub struct WebSocketTransport(WebSocketStream<TcpStream>);

const PROTOCOL: &str = "texterm.v1";
const AUTH_TIMEOUT: Duration = Duration::from_secs(5);

fn handshake<'a>(
    req: &'a Request,
    local: SocketAddr,
    project: &str,
) -> Result<Option<&'a [u8]>, StatusCode> {
    let headers = req.headers();
    if req.uri().query().is_some()
        || !(req.uri().path() == "/" || req.uri().path().strip_prefix('/') == Some(project))
        || [HOST, ORIGIN, AUTHORIZATION, SEC_WEBSOCKET_PROTOCOL]
            .into_iter()
            .any(|name| headers.get_all(name).iter().count() > 1)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    if let Some(origin) = headers.get(ORIGIN) {
        // The local endpoint, never a client-supplied Host or forwarded header,
        // determines the one browser origin this cleartext listener trusts.
        let authority = if local.port() == 80 {
            match local {
                SocketAddr::V4(a) => a.ip().to_string(),
                SocketAddr::V6(a) => format!("[{}]", a.ip()),
            }
        } else {
            local.to_string()
        };
        if origin.as_bytes() != format!("http://{authority}").as_bytes()
            || headers.get(HOST).map(|h| h.as_bytes()) != Some(authority.as_bytes())
        {
            return Err(StatusCode::FORBIDDEN);
        }
    }
    if headers.get(SEC_WEBSOCKET_PROTOCOL).map(|h| h.as_bytes()) != Some(PROTOCOL.as_bytes()) {
        return Err(StatusCode::UPGRADE_REQUIRED);
    }
    headers
        .get(AUTHORIZATION)
        .map(|h| {
            let (_, token) = h
                .to_str()
                .ok()
                .and_then(|v| v.split_once(' '))
                .filter(|(scheme, token)| {
                    scheme.eq_ignore_ascii_case("Bearer") && !token.is_empty()
                })
                .ok_or(StatusCode::UNAUTHORIZED)?;
            Ok(token.as_bytes())
        })
        .transpose()
}

fn websocket_error(_: tokio_tungstenite::tungstenite::Error) -> io::Error {
    // Library errors may contain peer-controlled headers, URIs or close reasons.
    io::Error::new(io::ErrorKind::InvalidData, "WebSocket protocol error")
}

impl WebSocketTransport {
    pub(super) async fn reject<T>(&mut self, code: u16) -> io::Result<T> {
        let close = CloseFrame {
            code: code.into(),
            reason: "".into(),
        };
        // On Windows an unread oversized frame can turn an immediate drop
        // into a TCP reset, discarding our close code. Drain without decoding
        // or allocating another message, bounded even for a stalled sender.
        let _ = tokio::time::timeout(Duration::from_millis(500), async {
            if self.0.close(Some(close)).await.is_ok() {
                let stream = self.0.get_ref();
                let mut buf = [0; 8192];
                while stream.readable().await.is_ok() {
                    match stream.try_read(&mut buf) {
                        Ok(0) => break,
                        Ok(_) => tokio::task::yield_now().await,
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
                        Err(_) => break,
                    }
                }
            }
        })
        .await;
        Err(io::ErrorKind::ConnectionAborted.into())
    }

    pub async fn connect(address: SocketAddr, project: &str, token: &str) -> io::Result<Self> {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let mut request = format!("ws://{address}/{project}")
            .into_client_request()
            .map_err(websocket_error)?;
        request
            .headers_mut()
            .insert(SEC_WEBSOCKET_PROTOCOL, PROTOCOL.parse().unwrap());
        let stream = TcpStream::connect(address).await?;
        stream.set_nodelay(true)?;
        let (socket, _) =
            tokio_tungstenite::client_async_with_config(request, stream, Some(limits()))
                .await
                .map_err(websocket_error)?;
        let mut socket = Self(socket);
        for (kind, payload) in [
            (FrameKind::Auth, token.as_bytes()),
            (FrameKind::Control, b"PING".as_slice()),
        ] {
            socket
                .send(Frame {
                    kind,
                    transfer_id: None,
                    payload: payload.to_vec(),
                })
                .await?;
        }
        while let Some(frame) = socket.receive().await? {
            if frame.kind == FrameKind::Control && frame.payload == b"PONG" {
                return Ok(socket);
            }
        }
        Err(io::ErrorKind::PermissionDenied.into())
    }

    pub(super) async fn accept(
        stream: TcpStream,
        access: &Access,
        project: &str,
    ) -> io::Result<(Self, Grant)> {
        let ip = stream.peer_addr()?.ip().to_canonical();
        let local = stream.local_addr()?;
        let config = limits();
        let authenticate = async {
            let mut grant = None;
            let socket = accept_hdr_async_with_config(
                stream,
                |req: &Request, mut response: Response| {
                    let check = || {
                        if access.limited(ip) {
                            return Err(StatusCode::TOO_MANY_REQUESTS);
                        }
                        let bearer =
                            handshake(req, local, project).inspect_err(|_| access.failed(ip))?;
                        bearer
                            .map(|token| {
                                access.authenticate(ip, token).map_err(|err| match err {
                                    Denied::Invalid => StatusCode::UNAUTHORIZED,
                                    Denied::Limited => StatusCode::TOO_MANY_REQUESTS,
                                })
                            })
                            .transpose()
                    };
                    grant = check().map_err(|status| {
                        let mut denied = tokio_tungstenite::tungstenite::http::Response::new(None);
                        *denied.status_mut() = status;
                        denied
                    })?;
                    response
                        .headers_mut()
                        .insert(SEC_WEBSOCKET_PROTOCOL, PROTOCOL.parse().unwrap());
                    Ok(response)
                },
                Some(config),
            )
            .await
            .map_err(websocket_error)?;
            let mut socket = Self(socket);
            let grant = match grant {
                Some(grant) => grant,
                None => {
                    let Ok(Some(Frame {
                        kind: FrameKind::Auth,
                        transfer_id: None,
                        payload,
                    })) = socket.receive().await
                    else {
                        access.failed(ip);
                        return socket.reject(AUTH_REVOKED).await;
                    };
                    match access.authenticate(ip, &payload) {
                        Ok(grant) => grant,
                        Err(_) => {
                            return socket.reject(AUTH_REVOKED).await;
                        }
                    }
                }
            };
            Ok((socket, grant))
        };
        tokio::time::timeout(AUTH_TIMEOUT, authenticate)
            .await
            .map_err(|_| {
                access.failed(ip);
                io::Error::from(io::ErrorKind::TimedOut)
            })?
    }
}

impl Transport for WebSocketTransport {
    async fn send(&mut self, frame: Frame) -> io::Result<()> {
        self.0
            .send(Message::binary(frame.encode()?))
            .await
            .map_err(websocket_error)
    }

    async fn receive(&mut self) -> io::Result<Option<Frame>> {
        while let Some(message) = self.0.next().await {
            let message = match message {
                Err(tokio_tungstenite::tungstenite::Error::Capacity(_)) => {
                    return self.reject(FRAME_TOO_LARGE).await;
                }
                other => other.map_err(websocket_error)?,
            };
            match message {
                Message::Binary(data) => {
                    let header = if data.get(1) == Some(&1) { 10 } else { 2 };
                    if data.len() > CHUNK_SIZE + header {
                        return self.reject(FRAME_TOO_LARGE).await;
                    }
                    return Frame::decode(&data).map(Some);
                }
                Message::Close(_) => break,
                Message::Ping(_) | Message::Pong(_) => continue,
                _ => return Err(io::ErrorKind::InvalidData.into()),
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_round_trip_and_bad_headers() {
        for tag in 0..8 {
            let bytes = [tag, 1, 0, 0, 0, 0, 0, 0, 0, 42, 255];
            let frame = Frame::decode(&bytes).unwrap();
            assert_eq!(frame.transfer_id, Some(42));
            assert_eq!(frame.encode().unwrap(), bytes);
        }
        for bad in [&[][..], &[8, 0], &[1, 2], &[1, 1, 0], &[7, 0]] {
            assert!(Frame::decode(bad).is_err());
        }
        assert!(Frame::decode(&vec![0; MAX_MESSAGE + 1]).is_err());
    }

    #[tokio::test]
    async fn interactive_frame_between_chunks() -> io::Result<()> {
        struct Mock(Vec<Frame>, tokio::sync::mpsc::Sender<Frame>);
        impl Transport for Mock {
            async fn send(&mut self, frame: Frame) -> io::Result<()> {
                self.0.push(Frame::decode(&frame.encode()?)?);
                if self.0.len() == 1 {
                    self.1
                        .try_send(Frame {
                            kind: FrameKind::SyncText,
                            transfer_id: None,
                            payload: "ç ã é 😀".as_bytes().to_vec(),
                        })
                        .unwrap();
                }
                Ok(())
            }
            async fn receive(&mut self) -> io::Result<Option<Frame>> {
                Ok(None)
            }
        }
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        let mut socket = Mock(vec![], tx);
        let data: Vec<_> = (0..=255).cycle().take(2 * CHUNK_SIZE + 1).collect();
        send_bundle(&mut socket, 42, &data, &mut rx).await?;
        assert_eq!(socket.0.len(), 4);
        assert_eq!(socket.0.remove(1).payload, "ç ã é 😀".as_bytes());
        assert!(
            socket
                .0
                .iter()
                .all(|f| f.transfer_id == Some(42) && f.payload.len() <= CHUNK_SIZE)
        );
        assert_eq!(
            socket
                .0
                .into_iter()
                .flat_map(|f| f.payload)
                .collect::<Vec<_>>(),
            data
        );
        Ok(())
    }
}
