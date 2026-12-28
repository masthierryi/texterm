//! The door of the network: every request goes through here before it leaves.
//!
//! The idea: the offline mode is a question asked where the request leaves, and not on
//! the screen. So no button disappears, no forgotten path escapes, and who tried gets the
//! explanation. This computer is not the network: an AI or a Zotero in `localhost` keeps
//! answering.
//!
//! The program only asks the network for something when the person asks; there is no
//! telemetry and no update check. The ways out are in `NETWORK.md` and, on the screen, in
//! Settings > General > Network (`modules::LIST` says the one of each module).
use std::{
    process::Command,
    sync::atomic::{AtomicU8, Ordering},
};

const OFFLINE: u8 = 1;
const BLOCKS_SESSION: u8 = 2;
static STATE: AtomicU8 = AtomicU8::new(0);

/// What is valid for the whole program, on each change of the settings.
pub fn publish(offline: bool, blocks_session: bool) {
    let state = u8::from(offline) * OFFLINE + u8::from(blocks_session) * BLOCKS_SESSION;
    STATE.store(state, Ordering::Relaxed);
}

pub fn is_offline() -> bool {
    STATE.load(Ordering::Relaxed) & OFFLINE != 0
}

pub const REFUSED: &str =
    "Offline mode is on. Turn it off in Settings > General to use the network.";
pub const REFUSED_SESSION: &str =
    "Offline mode also blocks sessions. Settings > General has an option for each.";

/// Whether a request may leave for this address.
pub fn allow(address: &str) -> Result<(), String> {
    match is_offline() && !is_this_computer(address) {
        true => Err(REFUSED.into()),
        false => Ok(()),
    }
}

/// Whether a session may open, or enter another. It stays on Tailscale or between the two
/// computers, so there are people who want it even with the rest offline.
pub fn allow_session() -> Result<(), &'static str> {
    match STATE.load(Ordering::Relaxed) == OFFLINE + BLOCKS_SESSION {
        true => Err(REFUSED_SESSION),
        false => Ok(()),
    }
}

pub fn is_this_computer(address: &str) -> bool {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default();
    let host = match host.strip_prefix('[') {
        Some(host) => host.split(']').next().unwrap_or_default(),
        None => host.split(':').next().unwrap_or_default(),
    };
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// A compiler downloads packages by itself (Typst, the `@preview` ones; MiKTeX, the
/// missing ones; Pandoc, images). Offline, it gets a proxy on a closed port, and the
/// request fails at once instead of leaving.
pub fn confine(command: &mut Command) {
    if is_offline() {
        cut(command);
    }
}

/// The same with the network on: for a program that has nothing to ask.
pub fn cut(command: &mut Command) {
    for name in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
        command.env(name, "http://127.0.0.1:9");
        command.env(name.to_lowercase(), "http://127.0.0.1:9");
    }
    command.env_remove("NO_PROXY").env_remove("no_proxy");
}

#[test]
fn only_this_computer_answers_offline() {
    for here in [
        "http://localhost:11434/v1",
        "http://127.0.0.1:23119/api",
        "http://[::1]:80/x",
        "http://user@LOCALHOST/",
    ] {
        assert!(is_this_computer(here), "{here}");
    }
    for away in [
        "https://api.crossref.org/works",
        "http://localhost.evil.org/",
        "http://127.0.0.1@evil.org/",
        "https://evil.org/127.0.0.1",
        "origin",
        "http://192.168.0.2",
    ] {
        assert!(!is_this_computer(away), "{away}");
    }
}

#[test]
fn the_two_options_are_apart() {
    let mut command = Command::new("typst");
    confine(&mut command);
    assert_eq!(command.get_envs().count(), 0);
    publish(true, true);
    assert_eq!(allow("https://typst.app"), Err(REFUSED.into()));
    assert_eq!(allow_session(), Err(REFUSED_SESSION));
    confine(&mut command);
    // O Windows preserva a primeira grafia da chave, sem distinguir caixa.
    let key = if cfg!(windows) {
        "HTTPS_PROXY"
    } else {
        "https_proxy"
    };
    assert!(
        command.get_envs().any(|(name, value)| name == key
            && value == Some(std::ffi::OsStr::new("http://127.0.0.1:9")))
    );
    publish(true, false);
    assert!(allow_session().is_ok() && allow("https://typst.app").is_err());
    publish(false, true);
    assert!(allow_session().is_ok() && allow("https://typst.app").is_ok());
}
