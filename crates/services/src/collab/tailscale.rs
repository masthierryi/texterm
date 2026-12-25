//! Asks Tailscale for the address of this computer in its network.
//!
//! The idea: only what the `tailscale` program says now counts; an address that looks
//! like Tailscale without the service on is not encrypted, and that is told. In: nothing.
//! Out: the state and the address to listen on.
use serde::Deserialize;
use std::{
    io::{self, Read},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Connected(IpAddr),
    NeedsLogin,
    Stopped,
    NotInstalled,
}

impl Status {
    pub fn bind_address(self) -> io::Result<IpAddr> {
        let message = match self {
            Self::Connected(ip @ IpAddr::V4(_)) => return Ok(ip),
            Self::NotInstalled => {
                "Tailscale is not installed. Install it from https://tailscale.com/download and run 'tailscale up'."
            }
            Self::NeedsLogin => {
                "Tailscale needs login. Run 'tailscale login' and complete sign-in or device approval."
            }
            _ => {
                "Tailscale is stopped or has no active IPv4 address. Start the Tailscale service, run 'tailscale up', then check 'tailscale ip -4'."
            }
        };
        Err(io::Error::other(message))
    }
}

pub fn is_verified_tailscale_ip(ip: IpAddr, status: Status) -> bool {
    !ip.is_unspecified() && status == Status::Connected(ip)
}

pub fn warn_cleartext(ip: IpAddr, status: Status) -> bool {
    !ip.is_loopback() && !is_verified_tailscale_ip(ip, status)
}

pub trait CommandRunner {
    fn run(&self, program: &str, args: &[&str]) -> io::Result<String>;
}

pub struct SystemRunner;

impl CommandRunner for SystemRunner {
    fn run(&self, program: &str, args: &[&str]) -> io::Result<String> {
        let mut command = Command::new(program);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        let mut child = command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdout = child.stdout.take().unwrap();
        // Drains while waiting. The state of a large network may fill the channel.
        let reader = thread::spawn(move || io::read_to_string(stdout.take(16 * 1024 * 1024)));
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(exit)) if exit.success() => break,
                Ok(Some(_)) => return Err(io::Error::other("Tailscale command failed")),
                Ok(None) if start.elapsed() < Duration::from_secs(5) => {
                    thread::sleep(Duration::from_millis(20))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(io::ErrorKind::TimedOut.into());
                }
            }
        }
        reader
            .join()
            .map_err(|_| io::Error::other("Tailscale output unavailable"))?
    }
}

#[derive(Deserialize)]
struct Report {
    #[serde(rename = "BackendState")]
    state: String,
    #[serde(rename = "TailscaleIPs")]
    ips: Option<Vec<IpAddr>>,
}

fn usable(ip: Ipv4Addr) -> bool {
    !ip.is_unspecified() && !ip.is_loopback() && !ip.is_multicast() && !ip.is_broadcast()
}

/// Runs `tailscale` from the PATH, or from where its installer puts it on Windows.
fn ask(runner: &impl CommandRunner, args: &[&str]) -> io::Result<String> {
    let programs = [
        "tailscale",
        #[cfg(windows)]
        r"C:\Program Files\Tailscale\tailscale.exe",
    ];
    let mut answers = programs.iter().map(|program| runner.run(program, args));
    let is_there = |answer: &io::Result<String>| !matches!(answer, Err(error) if error.kind() == io::ErrorKind::NotFound);
    answers
        .find(is_there)
        .unwrap_or(Err(io::ErrorKind::NotFound.into()))
}

/// The account someone used to enter the tailnet: Google, Microsoft, GitHub, or the one of
/// the institution. It is the single sign-on of a session, and Tailscale is who verifies it.
/// `None` for a machine without a person, as a server with a tag.
pub fn login_of(runner: &impl CommandRunner, address: SocketAddr) -> Option<String> {
    let json = ask(runner, &["whois", "--json", &address.to_string()]).ok()?;
    let answer: serde_json::Value = serde_json::from_str(&json).ok()?;
    let login = answer["UserProfile"]["LoginName"]
        .as_str()?
        .trim()
        .to_lowercase();
    // What `whois` gives for a machine with a tag.
    (!login.is_empty() && login != "tagged-devices").then_some(login)
}

/// `ana@ufmg.br, *@ime.usp.br`: a whole account, or everyone of a domain.
pub fn is_listed(login: &str, list: &str) -> bool {
    let mut names = list.split(',').map(|name| name.trim().to_lowercase());
    names.any(|name| match name.strip_prefix('*') {
        Some(domain) => domain.len() > 1 && domain.starts_with('@') && login.ends_with(domain),
        None => !name.is_empty() && login == name,
    })
}

pub fn detect(runner: &impl CommandRunner) -> Status {
    let json = match ask(runner, &["status", "--json"]) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Status::NotInstalled,
        Err(_) => return Status::Stopped,
    };
    let Ok(report) = serde_json::from_str::<Report>(&json) else {
        return Status::Stopped;
    };
    match report.state.as_str() {
        "NeedsLogin" | "NeedsMachineAuth" => return Status::NeedsLogin,
        "Running" => {}
        _ => return Status::Stopped,
    }
    // Self and `ip -4` may keep an old address after disconnecting.
    let ip = report.ips.into_iter().flatten().find_map(|ip| match ip {
        IpAddr::V4(v4) if usable(v4) => Some(v4),
        _ => None,
    });
    ip.map_or(Status::Stopped, |ip| Status::Connected(ip.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Mock(Option<&'static str>);
    impl CommandRunner for Mock {
        fn run(&self, _: &str, args: &[&str]) -> io::Result<String> {
            match args {
                ["status", "--json"] => self
                    .0
                    .map(String::from)
                    .ok_or(io::ErrorKind::NotFound.into()),
                ["ip", "-4"] => Ok("100.73.1.5\n".into()),
                _ => panic!("unexpected command"),
            }
        }
    }

    #[test]
    fn running_requires_current_addresses() {
        let running = detect(&Mock(Some(
            r#"{"BackendState":"Running","TailscaleIPs":["::1","100.73.1.1"]}"#,
        )));
        assert_eq!(running, Status::Connected("100.73.1.1".parse().unwrap()));
        for json in [
            r#"{"BackendState":"NoState","TailscaleIPs":[]}"#,
            r#"{"BackendState":"NoState","TailscaleIPs":["100.73.1.1"]}"#,
            r#"{"BackendState":"Running","Self":{"TailscaleIPs":["100.73.1.2"]}}"#,
            r#"{"BackendState":"Running","TailscaleIPs":null}"#,
            r#"{"BackendState":"Running","TailscaleIPs":[]}"#,
        ] {
            assert_eq!(detect(&Mock(Some(json))), Status::Stopped);
        }
        assert_eq!(
            detect(&Mock(Some(r#"{"BackendState":"NeedsLogin"}"#))),
            Status::NeedsLogin
        );
        assert_eq!(
            detect(&Mock(Some(
                r#"{"BackendState":"Stopped","TailscaleIPs":["100.73.1.2"]}"#
            ))),
            Status::Stopped
        );
        assert_eq!(detect(&Mock(Some("bad"))), Status::Stopped);
        assert_eq!(detect(&Mock(None)), Status::NotInstalled);
    }

    #[test]
    fn only_a_listed_account_is_listed() {
        struct WhoIs(&'static str);
        impl CommandRunner for WhoIs {
            fn run(&self, _: &str, args: &[&str]) -> io::Result<String> {
                assert_eq!(args, ["whois", "--json", "100.73.1.9:4000"]);
                Ok(self.0.into())
            }
        }
        let address = "100.73.1.9:4000".parse().unwrap();
        let login = |json| login_of(&WhoIs(json), address);
        let ana = r#"{"Node":{"Name":"pc"},"UserProfile":{"LoginName":"Ana@UFMG.br"}}"#;
        assert_eq!(login(ana).as_deref(), Some("ana@ufmg.br"));
        for none in [
            r#"{"UserProfile":{"LoginName":"tagged-devices"}}"#,
            r#"{"UserProfile":{"LoginName":""}}"#,
            "{}",
            "peer not found",
        ] {
            assert_eq!(login(none), None, "{none}");
        }
        assert!(is_listed("ana@ufmg.br", "ze@x.br, Ana@ufmg.br"));
        assert!(is_listed("ana@ufmg.br", "*@ufmg.br"));
        for list in [
            "",
            "*",
            "*ufmg.br",
            "*@",
            "ana",
            "*@mg.br",
            "ana@ufmg.br.evil.org",
        ] {
            assert!(!is_listed("ana@ufmg.br", list), "{list}");
        }
        assert!(!is_listed("ana@evil-ufmg.br", "*@ufmg.br"));
    }

    #[test]
    fn cleartext_requires_exact_active_address() {
        let active = Status::Connected("100.64.1.2".parse().unwrap());
        for address in ["127.0.0.1", "::1", "100.64.1.2"] {
            assert!(!warn_cleartext(address.parse().unwrap(), active));
        }
        for address in ["0.0.0.0", "::", "100.64.1.3", "192.168.1.1"] {
            assert!(warn_cleartext(address.parse().unwrap(), active));
        }
        assert!(warn_cleartext(
            "100.64.1.2".parse().unwrap(),
            Status::Stopped
        ));
    }
}
