//! A porta da rede: todo pedido passa por aqui antes de sair.
//!
//! Ideia central: o modo offline é uma pergunta feita no lugar em que o pedido
//! sai, e não na tela. Assim nenhum botão some, nenhum caminho esquecido
//! escapa, e quem tentou recebe a explicação. O próprio computador não é a
//! rede: uma IA ou um Zotero em `localhost` continua respondendo.
//!
//! O programa só pede algo à rede quando a pessoa pede; não há telemetria nem
//! busca de versão. Os pontos de saída estão em `docs/privacidade.md` e, na
//! tela, em Configurações > Geral > Rede (`modules::LIST` diz o de cada módulo).
use std::{
    process::Command,
    sync::atomic::{AtomicU8, Ordering},
};

const OFFLINE: u8 = 1;
const BLOCKS_SESSION: u8 = 2;
static STATE: AtomicU8 = AtomicU8::new(0);

/// O que vale para o programa inteiro, a cada mudança das configurações.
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

/// Se um pedido pode sair para este endereço.
pub fn allow(address: &str) -> Result<(), String> {
    match is_offline() && !is_this_computer(address) {
        true => Err(REFUSED.into()),
        false => Ok(()),
    }
}

/// Se uma sessão pode abrir ou entrar em outra. Ela fica na rede local ou na
/// Tailscale, por isso há quem a queira mesmo com o resto fora da rede.
pub fn allow_session() -> Result<(), &'static str> {
    match STATE.load(Ordering::Relaxed) == OFFLINE + BLOCKS_SESSION {
        true => Err(REFUSED_SESSION),
        false => Ok(()),
    }
}

fn is_this_computer(address: &str) -> bool {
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

/// Um compilador baixa pacotes por conta própria (o Typst, os `@preview`; o
/// MiKTeX, os que faltam; o Pandoc, imagens). Offline, ele recebe um proxy em
/// uma porta fechada, e o pedido falha na hora em vez de sair.
pub fn confine(command: &mut Command) {
    if !is_offline() {
        return;
    }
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
