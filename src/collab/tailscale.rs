//! Synchronous probe for the CLI and GUI background workers. No runtime needed.
use serde::Deserialize;
use std::{
    io::{self, Read},
    net::{IpAddr, Ipv4Addr},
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
        // Drain while waiting. A large tailnet's status can fill a pipe.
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

#[derive(Deserialize, Default)]
struct Addresses {
    #[serde(rename = "TailscaleIPs")]
    ips: Option<Vec<IpAddr>>,
}

#[derive(Deserialize)]
struct Report {
    #[serde(rename = "BackendState")]
    state: String,
    #[serde(flatten)]
    local: Addresses,
    #[serde(rename = "Self")]
    node: Option<Addresses>,
}

fn usable(ip: Ipv4Addr) -> bool {
    !ip.is_unspecified() && !ip.is_loopback() && !ip.is_multicast() && !ip.is_broadcast()
}

pub fn detect(runner: &impl CommandRunner) -> Status {
    for program in [
        "tailscale",
        #[cfg(windows)]
        r"C:\Program Files\Tailscale\tailscale.exe",
    ] {
        let json = match runner.run(program, &["status", "--json"]) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => return Status::Stopped,
        };
        let Ok(report) = serde_json::from_str::<Report>(&json) else {
            return Status::Stopped;
        };
        match report.state.as_str() {
            "NeedsLogin" | "NeedsMachineAuth" | "NoState" => return Status::NeedsLogin,
            "Running" => {}
            _ => return Status::Stopped,
        }
        // An assigned IP can outlive a connection. Only consult ip -4
        // after the local daemon has positively reported Running.
        let ip = report
            .local
            .ips
            .into_iter()
            .flatten()
            .chain(report.node.and_then(|n| n.ips).into_iter().flatten())
            .find_map(|ip| match ip {
                IpAddr::V4(v4) if usable(v4) => Some(v4),
                _ => None,
            })
            .or_else(|| {
                runner
                    .run(program, &["ip", "-4"])
                    .ok()?
                    .lines()
                    .filter_map(|line| line.trim().parse().ok())
                    .find(|ip| usable(*ip))
            });
        return ip.map_or(Status::Stopped, |ip| Status::Connected(ip.into()));
    }
    Status::NotInstalled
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
    fn status_and_fallback() {
        for (json, expected) in [
            (
                r#"{"BackendState":"Running","TailscaleIPs":["::1","100.73.1.1"]}"#,
                "100.73.1.1",
            ),
            (
                r#"{"BackendState":"Running","Self":{"TailscaleIPs":["100.73.1.2"]}}"#,
                "100.73.1.2",
            ),
            (
                r#"{"BackendState":"Running","TailscaleIPs":null}"#,
                "100.73.1.5",
            ),
        ] {
            assert_eq!(
                detect(&Mock(Some(json))),
                Status::Connected(expected.parse().unwrap())
            );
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
