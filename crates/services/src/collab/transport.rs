//! One binary WebSocket message for each frame. The header is a byte of type, one of
//! presence and, if there is one, the number of the transfer in u64 big-endian.
//! BundleMeta says the total size. The pieces of the same transfer arrive in order.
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
/// A text goes whole in one frame: a file of 16 MiB, with room for its history and comments.
const TEXT_SIZE: usize = 32 * 1024 * 1024;
const HEADER: usize = 10;

pub const AUTH_REVOKED: u16 = 4001;
pub const VERSION_MISMATCH: u16 = 4002;
pub const RATE_LIMIT: u16 = 4003;
pub const FRAME_TOO_LARGE: u16 = 4004;
pub const FORBIDDEN_ROLE: u16 = 4005;
pub const INVALID_FRAME: u16 = 4006;

/// The largest of the kinds: the library does not know them. `receive` checks each one.
fn limits() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_frame_size(Some(TEXT_SIZE + HEADER))
        .max_message_size(Some(TEXT_SIZE + HEADER))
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

impl FrameKind {
    /// The bytes that fit in the payload.
    pub fn limit(self) -> usize {
        match self {
            Self::SyncText => TEXT_SIZE,
            _ => CHUNK_SIZE,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Frame {
    pub kind: FrameKind,
    pub transfer_id: Option<u64>,
    pub payload: Vec<u8>,
}

// The content may have credentials, even in a malformed frame that is not Auth.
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
        if self.payload.len() > self.kind.limit()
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
        if payload.len() > kind.limit() {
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

/// Lazy, so that who sends never puts a whole PDF in front of what is typed.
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
        // It is the local address, and never a Host or header passed on by the client,
        // that says the only browser origin this server without encryption trusts.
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
    // The errors of the library may have headers, addresses or reasons written by the
    // other side.
    io::Error::new(io::ErrorKind::InvalidData, "WebSocket protocol error")
}

impl WebSocketTransport {
    pub async fn reject<T>(&mut self, code: u16) -> io::Result<T> {
        let close = CloseFrame {
            code: code.into(),
            reason: "".into(),
        };
        // On Windows, a frame that is too large and was not read may turn the closing
        // into a TCP reset, and our code is lost. Drains without decoding nor reserving
        // another message, with a limit even for who stopped sending.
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

    pub async fn accept(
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
                    let header = if data.get(1) == Some(&1) { HEADER } else { 2 };
                    let is_text = data.first() == Some(&(FrameKind::SyncText as u8));
                    let limit = if is_text { TEXT_SIZE } else { CHUNK_SIZE };
                    if data.len() > limit + header {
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
        for tag in 0..7 {
            let is_text = tag == FrameKind::SyncText as u8;
            let limit = if is_text { TEXT_SIZE } else { CHUNK_SIZE };
            let mut bytes = vec![0; limit + 2];
            bytes[0] = tag;
            assert!(Frame::decode(&bytes).is_ok());
            bytes.push(0);
            assert!(Frame::decode(&bytes).is_err());
        }
    }
}
