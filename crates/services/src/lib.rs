//! What talks to the world outside: the session, Git, the AI, Zotero and the searches.
//!
//! It is the third crate. Everything here runs off the screen and answers through a
//! channel, and every request to the network goes through `network::allow`.
pub use texterm_editor::*;

pub mod collab;
pub mod integrations;
pub mod vault;

/// The promise of `NETWORK.md`, kept by reading the code: who reaches the network passes
/// by `core::network`, and every address and module that does is on that page.
#[test]
fn the_network_page_tells_everything() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let page = std::fs::read_to_string(root.join("../../NETWORK.md")).unwrap();
    for info in crate::modules::LIST
        .iter()
        .filter(|info| !info.network.is_empty())
    {
        assert!(page.contains(&format!("| {}", info.name)), "{}", info.name);
    }
    let mut reached = 0;
    let mut folders = vec![root.join("../../src"), root.join("..")];
    while let Some(folder) = folders.pop() {
        for file in std::fs::read_dir(folder).unwrap().flatten() {
            let path = file.path();
            let name = path.to_string_lossy().replace('\\', "/");
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            if !name.ends_with(".rs") || name.contains("tests") {
                continue;
            }
            let text = std::fs::read_to_string(path).unwrap();
            // The tests of a file are at its end, and a comment asks nothing.
            let code = text
                .split("\n#[test]")
                .next()
                .unwrap()
                .split("\n#[cfg(test)]\nmod ");
            let code = code.into_iter().next().unwrap().lines();
            let code: Vec<_> = code.filter(|line| !line.trim().starts_with("//")).collect();
            let code = code.join("\n");
            let ways = ["ureq::", "TcpStream::connect", "UdpSocket::"];
            if !ways.iter().any(|way| code.contains(way)) {
                continue;
            }
            reached += 1;
            // A session asks `allow_session` once, on the button that opens it.
            let asks = code.contains("network::allow") || name.contains("/collab/");
            assert!(asks, "{name} reaches the network without asking");
            for address in code.split("https://").skip(1) {
                let end = address.find(|c: char| !c.is_alphanumeric() && !".-".contains(c));
                let host = &address[..end.unwrap_or(address.len())];
                assert!(host.is_empty() || page.contains(host), "{name}: {host}");
            }
        }
    }
    assert!(reached >= 4, "{reached}");
}
