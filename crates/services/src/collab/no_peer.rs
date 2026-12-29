//! `peer` in a build without the feature `p2p`: it says so, and nothing else.
//! The names are the ones of `peer`, so that no other file asks which of the two it has. In:
//! what `peer` receives. Out: always the same error.
use std::{io, net::SocketAddr};
use tokio::sync::{mpsc, oneshot};

const ABSENT: &str = "This build of texterm has no direct sessions.";

pub struct Knock {
    pub name: String,
    pub code: String,
    pub answer: oneshot::Sender<bool>,
}

pub struct Door;

impl Door {
    pub async fn open(_relay: &str) -> io::Result<Self> {
        Err(io::Error::other(ABSENT))
    }
    pub fn invite(&self, link: &str) -> io::Result<String> {
        Ok(link.into())
    }
    pub async fn watch(&self, _inside: SocketAddr, _person: Option<mpsc::Sender<Knock>>) {}
}

pub fn is_peer(link: &str) -> bool {
    link.trim().starts_with("texterm://p2p/")
}

pub fn check(_link: &str) -> io::Result<()> {
    Err(io::Error::other(ABSENT))
}

pub struct Tunnel {
    pub link: String,
}

impl Tunnel {
    pub async fn enter(_link: &str, _name: &str, _tell: impl FnOnce(String)) -> io::Result<Self> {
        Err(io::Error::other(ABSENT))
    }
}
