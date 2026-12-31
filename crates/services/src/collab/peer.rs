//! A session between two computers that are not on the same network, without a server.
//!
//! The idea: a tunnel, and nothing else of the session changes. iroh connects the two computers
//! by the public key of each, through the NAT of both, encrypted from end to end; when no
//! direct path exists, a relay passes the sealed packets on. Here each connection of the
//! guest to a port of its own computer becomes a stream of that tunnel, and the host gives
//! it to the session, which keeps listening only to itself. So the invite, the roles and the
//! limits are the ones of every session.
//!
//! In the invite go the key of the host, made for that session, its addresses and the relay.
//! Before anything else the guest says a name, and a person at the host allows it or not.
//!
//! What a relay sees: the addresses of both computers, when, and how much. Never the text.
//! Which relay, and how to run one, is in `docs/en/collaboration.md`.
use super::guest::invalid;
use crate::integrations::references::{decode, encode};
use iroh::{
    Endpoint, EndpointAddr, EndpointId, RelayMode, RelayUrl, TransportAddr,
    endpoint::{Connection, RecvStream, SendStream, presets},
};
use std::{
    collections::HashMap,
    io,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{copy_bidirectional, join},
    net::{TcpListener, TcpStream},
    sync::{mpsc, oneshot},
    task::JoinSet,
    time::timeout,
};

const PROTOCOL: &[u8] = b"texterm/1";
const START: &str = "texterm://p2p/";
/// How long the relay has to answer; without one, only a direct path is left.
const RELAY_WAIT: Duration = Duration::from_secs(8);
const CONNECT_WAIT: Duration = Duration::from_secs(if cfg!(test) { 4 } else { 40 });
/// How long a guest who was allowed keeps the place with nothing open. The tunnel of the
/// guest opens again by itself.
const IDLE_WAIT: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 60 });
/// How long a guest waits for the person at the host.
const PERSON_WAIT: Duration = Duration::from_secs(300);
const NAME: usize = 96;

/// Someone at the door.
pub struct Knock {
    pub name: String,
    /// The beginning of the key of the guest, which the guest also sees.
    pub code: String,
    pub answer: oneshot::Sender<bool>,
}

fn failed(error: impl std::fmt::Display) -> io::Error {
    // The addresses inside are of the two people.
    io::Error::other(crate::privacy::redact(&error.to_string()))
}

fn code(id: EndpointId) -> String {
    let id = id.to_string().to_uppercase();
    format!("{}-{}", &id[..4], &id[4..8])
}

async fn endpoint(relay: RelayMode) -> io::Result<Endpoint> {
    // The key is of this session: nobody recognizes the same person in another.
    let endpoint = Endpoint::builder(presets::Minimal)
        .alpns(vec![PROTOCOL.to_vec()])
        .relay_mode(relay)
        .bind();
    endpoint.await.map_err(failed)
}

/// `public`, `none`, or the address of a relay.
fn relay_mode(choice: &str) -> io::Result<RelayMode> {
    match choice.trim() {
        "public" => Ok(RelayMode::Default),
        "none" => Ok(RelayMode::Disabled),
        address => {
            let relay: RelayUrl = address.parse().map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "The address of the relay is not valid.",
                )
            })?;
            Ok(RelayMode::Custom(relay.into()))
        }
    }
}

/// The side of the host.
pub struct Door {
    endpoint: Endpoint,
    known: Arc<Mutex<HashMap<EndpointId, bool>>>,
}

impl Door {
    pub async fn open(relay: &str) -> io::Result<Self> {
        let mode = relay_mode(relay)?;
        let has_relay = mode != RelayMode::Disabled;
        let endpoint = endpoint(mode).await?;
        if has_relay {
            let _ = timeout(RELAY_WAIT, endpoint.online()).await;
        }
        Ok(Self {
            endpoint,
            known: Default::default(),
        })
    }

    /// `link` is the invite of the session on this computer.
    pub fn invite(&self, link: &str) -> io::Result<String> {
        let (_, project, token) = super::guest::parse_invite(link)?;
        let address = self.endpoint.addr();
        let places = address.addrs.iter().filter_map(|place| match place {
            TransportAddr::Relay(url) => Some(format!("relay={}", encode(url.as_str()))),
            TransportAddr::Ip(ip) => Some(format!("ip={ip}")),
            _ => None,
        });
        let places = places.collect::<Vec<_>>().join("&");
        Ok(format!("{START}{}/{project}?{places}#{token}", address.id))
    }

    /// Gives the streams of who is allowed to the session, until it is dropped. With nobody
    /// to ask, the invite is enough, as in a session on a local network.
    pub async fn watch(&self, inside: SocketAddr, person: Option<mpsc::Sender<Knock>>) {
        let mut guests = JoinSet::new();
        loop {
            tokio::select! {
                Some(_) = guests.join_next() => {}
                incoming = self.endpoint.accept(), if guests.len() < 32 => {
                    let Some(incoming) = incoming else { return };
                    let (known, person) = (self.known.clone(), person.clone());
                    guests.spawn(async move {
                        let Ok(accepting) = incoming.accept() else { return };
                        if let Ok(Ok(guest)) = timeout(CONNECT_WAIT, accepting).await {
                            let _ = receive(guest, inside, known, person).await;
                        }
                    });
                }
            }
        }
    }
}

async fn receive(
    guest: Connection,
    inside: SocketAddr,
    known: Arc<Mutex<HashMap<EndpointId, bool>>>,
    person: Option<mpsc::Sender<Knock>>,
) -> io::Result<()> {
    let id = guest.remote_id();
    let first = timeout(CONNECT_WAIT, guest.accept_bi()).await?;
    let (mut send, mut receive) = first.map_err(failed)?;
    let name = timeout(CONNECT_WAIT, receive.read_to_end(NAME)).await?;
    let name = String::from_utf8_lossy(&name.map_err(failed)?).into_owned();
    let name = crate::editor::buffer::replica::author_name(&name);
    let answered = known.lock().unwrap().get(&id).copied();
    let is_allowed = match (answered, person) {
        // Who fell and came back does not knock again, and who was refused does not insist.
        (Some(answer), _) => answer,
        (None, None) => true,
        (None, Some(person)) => {
            let (answer, wait) = oneshot::channel();
            let knock = Knock {
                name,
                code: code(id),
                answer,
            };
            person.send(knock).await.map_err(failed)?;
            let answer = tokio::select! {
                answer = timeout(PERSON_WAIT, wait) => answer,
                _ = guest.closed() => return Ok(()),
            };
            let answer = matches!(answer, Ok(Ok(true)));
            known.lock().unwrap().insert(id, answer);
            answer
        }
    };
    send.write_all(if is_allowed { b"1" } else { b"0" })
        .await
        .map_err(failed)?;
    send.finish().map_err(failed)?;
    if !is_allowed {
        let _ = timeout(Duration::from_secs(5), guest.closed()).await;
        return Ok(());
    }
    let mut streams = JoinSet::new();
    loop {
        tokio::select! {
            Some(_) = streams.join_next() => {}
            stream = guest.accept_bi() => {
                let (send, receive) = stream.map_err(failed)?;
                streams.spawn(async move {
                    let near = TcpStream::connect(inside).await?;
                    pass(near, send, receive).await
                });
            }
            () = tokio::time::sleep(IDLE_WAIT), if streams.is_empty() => return Ok(()),
        }
    }
}

async fn pass(mut near: TcpStream, send: SendStream, receive: RecvStream) -> io::Result<()> {
    near.set_nodelay(true)?;
    let mut far = join(receive, send);
    copy_bidirectional(&mut near, &mut far).await.map(|_| ())
}

struct Invite {
    host: EndpointAddr,
    project: String,
    token: String,
}

pub fn is_peer(link: &str) -> bool {
    link.trim().starts_with(START)
}

/// Whether an invite of this kind is well written.
pub fn check(link: &str) -> io::Result<()> {
    parse(link).map(|_| ())
}

fn parse(link: &str) -> io::Result<Invite> {
    let rest = link.trim().strip_prefix(START).ok_or_else(invalid)?;
    let (rest, token) = rest.split_once('#').ok_or_else(invalid)?;
    let (rest, places) = rest.split_once('?').unwrap_or((rest, ""));
    let (id, project) = rest.split_once('/').ok_or_else(invalid)?;
    let is_hash = |text: &str| text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit());
    if ![project, token].into_iter().all(is_hash) {
        return Err(invalid());
    }
    let id: EndpointId = id.parse().map_err(|_| invalid())?;
    let places = places.split('&').filter(|place| !place.is_empty()).take(32);
    let places = places.map(|place| match place.split_once('=') {
        Some(("ip", ip)) => ip.parse().map(TransportAddr::Ip).map_err(|_| invalid()),
        Some(("relay", url)) => {
            let url: RelayUrl = decode(url).parse().map_err(|_| invalid())?;
            Ok(TransportAddr::Relay(url))
        }
        _ => Err(invalid()),
    });
    Ok(Invite {
        host: EndpointAddr::from_parts(id, places.collect::<io::Result<Vec<_>>>()?),
        project: project.into(),
        token: token.into(),
    })
}

/// The side of the guest: the tunnel ends when this is dropped.
pub struct Tunnel {
    /// The invite of the session as if it were on this computer.
    pub link: String,
    _streams: JoinSet<()>,
}

impl Tunnel {
    /// Waits for the person at the host. `code` tells what that person sees.
    pub async fn enter(link: &str, name: &str, tell: impl FnOnce(String)) -> io::Result<Self> {
        let invite = parse(link)?;
        // Through the relay of the host, or none: this side chooses nothing.
        let relays: Vec<RelayUrl> = invite.host.relay_urls().cloned().collect();
        let relay = match relays.is_empty() {
            true => RelayMode::Disabled,
            false => RelayMode::Custom(relays.into_iter().collect()),
        };
        let endpoint = endpoint(relay).await?;
        tell(code(endpoint.id()));
        let mut guest = knock(&endpoint, &invite.host, name).await?;
        let near = TcpListener::bind("127.0.0.1:0").await?;
        let link = format!(
            "texterm://{}/{}#{}",
            near.local_addr()?,
            invite.project,
            invite.token
        );
        let (host, name) = (invite.host, name.to_owned());
        let mut streams = JoinSet::new();
        streams.spawn(async move {
            let mut passing = JoinSet::new();
            while let Ok((stream, _)) = near.accept().await {
                // The session tries again by itself, and a tunnel that fell opens again here.
                if guest.close_reason().is_some() {
                    match knock(&endpoint, &host, &name).await {
                        Ok(again) => guest = again,
                        Err(_) => continue,
                    }
                }
                let Ok((send, receive)) = guest.open_bi().await else {
                    continue;
                };
                passing.spawn(async move {
                    let _ = pass(stream, send, receive).await;
                });
                while passing.try_join_next().is_some() {}
            }
        });
        Ok(Self {
            link,
            _streams: streams,
        })
    }
}

async fn knock(endpoint: &Endpoint, host: &EndpointAddr, name: &str) -> io::Result<Connection> {
    let connection = timeout(CONNECT_WAIT, endpoint.connect(host.clone(), PROTOCOL)).await?;
    let connection = connection.map_err(failed)?;
    let (mut send, mut receive) = connection.open_bi().await.map_err(failed)?;
    let end = name
        .char_indices()
        .map(|(at, c)| at + c.len_utf8())
        .take_while(|end| *end <= NAME);
    let name = &name[..end.last().unwrap_or(0)];
    send.write_all(name.as_bytes()).await.map_err(failed)?;
    send.finish().map_err(failed)?;
    let answer = timeout(PERSON_WAIT + CONNECT_WAIT, receive.read_to_end(1)).await?;
    match answer.map_err(failed)?.as_slice() {
        b"1" => Ok(connection),
        _ => Err(io::ErrorKind::PermissionDenied.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    const LINK: &str = "texterm://127.0.0.1:1/0101010101010101010101010101010101010101010101010101010101010101#0202020202020202020202020202020202020202020202020202020202020202";

    #[test]
    fn an_invite_says_where_the_host_is() {
        let id = "ae58ff8833241ac82d6ff7611046ed67b5072d142c588d0063e942d9a75502b6";
        let (project, token) = ("01".repeat(32), "02".repeat(32));
        let link = format!(
            "{START}{id}/{project}?ip=192.0.2.7:4433&ip=[2001:db8::1]:9&relay=https%3A//r.example.org/#{token}"
        );
        let invite = parse(&format!("  {link}\n")).unwrap();
        assert_eq!(invite.host.ip_addrs().count(), 2);
        assert_eq!(
            invite.host.relay_urls().next().unwrap().as_str(),
            "https://r.example.org/"
        );
        assert!(is_peer(&link) && !is_peer(LINK));
        for wrong in [
            link.replace(&token, "02"),
            link.replace("ip=192", "at=192"),
            link.replace(":4433", ":port"),
            link.replace(id, "ae58"),
            link.replace(START, "texterm://"),
            LINK.into(),
        ] {
            assert!(check(&wrong).is_err(), "{wrong}");
        }
        assert!(relay_mode("not an address").is_err());
    }

    /// With no direct path, the relay carries the text: `RELAY=http://127.0.0.1:3340` and
    /// `iroh-relay --dev` running.
    #[tokio::test]
    #[ignore = "Requires a relay"]
    async fn a_relay_is_enough() {
        let session = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let inside = session.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut stream, _) = session.accept().await.unwrap();
            let _ = stream.read_u8().await;
            let _ = stream.write_all("ação 🙂".as_bytes()).await;
        });
        let relay = std::env::var("RELAY").expect("RELAY");
        let door = Door::open(&relay).await.unwrap();
        let link = door.invite(LINK).unwrap();
        let (start, rest) = link.split_once('?').unwrap();
        let (places, token) = rest.split_once('#').unwrap();
        let only = places.split('&').find(|place| place.starts_with("relay="));
        let link = format!(
            "{start}?{}#{token}",
            only.expect("the relay is in the invite")
        );
        tokio::spawn(async move { door.watch(inside, None).await });
        let tunnel = Tunnel::enter(&link, "Zé", |_| {}).await.unwrap();
        let (address, ..) = super::super::guest::parse_invite(&tunnel.link).unwrap();
        let mut text = String::new();
        let mut stream = TcpStream::connect(address).await.unwrap();
        // The guest always speaks first: a stream of QUIC only exists when it has bytes.
        stream.write_u8(1).await.unwrap();
        stream.read_to_string(&mut text).await.unwrap();
        assert_eq!(text, "ação 🙂");
    }

    /// Two computers in one: the text goes through the tunnel and back, someone refused does
    /// not get in, and who was allowed comes back without knocking.
    #[tokio::test]
    async fn the_host_opens_the_door_to_who_is_allowed() {
        let session = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let inside = session.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = session.accept().await {
                tokio::spawn(async move {
                    let (mut read, mut write) = stream.split();
                    let _ = tokio::io::copy(&mut read, &mut write).await;
                });
            }
        });
        let door = Arc::new(Door::open("none").await.unwrap());
        let link = door.invite(LINK).unwrap();
        let (person, mut knocks) = mpsc::channel::<Knock>(4);
        let watching = door.clone();
        tokio::spawn(async move { watching.watch(inside, Some(person)).await });
        let seen = Arc::new(Mutex::new(Vec::new()));
        let notes = seen.clone();
        tokio::spawn(async move {
            while let Some(knock) = knocks.recv().await {
                notes.lock().unwrap().push((knock.name.clone(), knock.code));
                let _ = knock.answer.send(knock.name.starts_with("Ana"));
            }
        });

        let refused = Tunnel::enter(&link, "Eva", |_| {}).await;
        assert_eq!(
            refused.err().unwrap().kind(),
            io::ErrorKind::PermissionDenied
        );
        let mut code = String::new();
        let long = format!("Ana {}", "ç🙂".repeat(60));
        let tunnel = Tunnel::enter(&link, &long, |own| code = own).await.unwrap();
        assert_eq!(seen.lock().unwrap()[1].1, code, "both see the same code");
        let (address, project, token) = super::super::guest::parse_invite(&tunnel.link).unwrap();
        assert!(address.ip().is_loopback() && LINK.contains(project) && LINK.contains(token));
        for _ in 0..2 {
            let mut stream = TcpStream::connect(address).await.unwrap();
            let text = "ação 🙂".repeat(50_000);
            let (mut read, mut write) = stream.split();
            let (sent, received) = tokio::join!(
                async {
                    write.write_all(text.as_bytes()).await?;
                    write.shutdown().await
                },
                async {
                    let mut back = String::new();
                    read.read_to_string(&mut back).await.map(|_| back)
                }
            );
            sent.unwrap();
            assert_eq!(received.unwrap(), text);
        }
        assert_eq!(seen.lock().unwrap().len(), 2);

        // Who connects and says nothing leaves the place, and so does who was allowed and
        // has nothing open. The second comes back by the same tunnel, without knocking.
        let host = parse(&link).unwrap().host;
        let other = endpoint(RelayMode::Disabled).await.unwrap();
        let silent = other.connect(host.clone(), PROTOCOL).await.unwrap();
        let idle = endpoint(RelayMode::Disabled).await.unwrap();
        let idle = knock(&idle, &host, "Ana").await.unwrap();
        let limit = CONNECT_WAIT + IDLE_WAIT + Duration::from_secs(5);
        let both = async { tokio::join!(silent.closed(), idle.closed()) };
        timeout(limit, both).await.expect("both places are free");
        assert_eq!(seen.lock().unwrap().len(), 3);
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream.write_all("ação".as_bytes()).await.unwrap();
        stream.shutdown().await.unwrap();
        let mut back = String::new();
        stream.read_to_string(&mut back).await.unwrap();
        assert_eq!(back, "ação");
        assert_eq!(seen.lock().unwrap().len(), 3);
    }
}
