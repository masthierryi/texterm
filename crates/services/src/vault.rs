//! API keys and tokens: in the vault of the system, never in a file of the program.
//!
//! The idea: a name, such as `ai api.openai.com`, and a text. The vault is the Credential
//! Manager on Windows, the Keychain on macOS and the Secret Service (GNOME Keyring,
//! KWallet) on Linux. What was read stays in memory, so that the vault is asked once.
//! Where there is no vault, the key lives until the program closes, and the screen says so:
//! there is no file to fall back to.
//!
//! In: `write`, from the field where the key was typed. Out: `read`, on the thread that
//! makes the request, as the vault may ask for a password and take its time.
//! A key belongs to one address: changing the provider never sends it to another.
use std::{collections::BTreeMap, fmt, path::Path, sync::Mutex};

#[cfg(any(test, not(feature = "testing")))]
#[cfg_attr(windows, path = "vault/windows.rs")]
#[cfg_attr(target_os = "macos", path = "vault/macos.rs")]
#[cfg_attr(not(any(windows, target_os = "macos")), path = "vault/linux.rs")]
mod system;

/// Has no way to be printed: `{:?}` shows only that there is one.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// For the header of the request, and nowhere else.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// Nobody asked the vault yet.
    Unknown,
    /// Asked, and the vault may be asking the person.
    Waiting,
    Missing,
    InVault,
    /// Only until the program closes.
    InMemory,
}

static KNOWN: Mutex<BTreeMap<String, (State, Option<Secret>)>> = Mutex::new(BTreeMap::new());

/// Never waits: for the screen.
pub fn state(name: &str) -> State {
    let known = KNOWN.lock().unwrap();
    known.get(name).map_or(State::Unknown, |(state, _)| *state)
}

/// Waits for the vault the first time, and the vault may wait for the person.
pub fn read(name: &str) -> Option<Secret> {
    match KNOWN.lock().unwrap().get(name) {
        Some((State::Waiting, _)) | None => {}
        Some((_, secret)) => return secret.clone(),
    }
    let secret = store::read(name).ok().flatten().map(Secret::new);
    let state = match secret {
        Some(_) => State::InVault,
        None => State::Missing,
    };
    keep(name, state, secret.clone());
    secret
}

/// An empty text removes the key. Says where it stayed.
pub fn write(name: &str, value: &str) -> State {
    let value = value.trim();
    let (stored, state) = match value.is_empty() {
        true => (store::remove(name), State::Missing),
        false => (store::write(name, value), State::InVault),
    };
    let state = match stored {
        Err(_) if state == State::InVault => State::InMemory,
        _ => state,
    };
    keep(name, state, (!value.is_empty()).then(|| Secret::new(value)));
    state
}

/// Asks, or writes the given text, without making the screen wait. It is drawn again when
/// `state` changes.
pub fn later(ctx: &egui::Context, name: &str, value: Option<String>) {
    keep(name, State::Waiting, None);
    let name = name.to_owned();
    crate::integrations::background(ctx, move || match value {
        Some(value) => write(&name, &value) != State::Missing,
        None => read(&name).is_some(),
    });
}

fn keep(name: &str, state: State, secret: Option<Secret>) {
    let mut known = KNOWN.lock().unwrap();
    known.insert(name.into(), (state, secret));
}

/// The name of the key of an address, without its path: `ai api.openai.com`.
pub fn name_for(service: &str, address: &str) -> String {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    format!("{service} {}", host.trim().to_lowercase())
}

/// Until 0.6.0 the keys were in `secrets.toml`, without encryption. They move to the vault
/// and the file goes away; with no vault the file stays as it is, so that no key is lost,
/// and nothing else is written to it.
pub fn adopt(file: &Path, ai_address: &str) {
    let Ok(text) = std::fs::read_to_string(file) else {
        return;
    };
    let old: toml::Table = text.parse().unwrap_or_default();
    let mut all_moved = true;
    for (key, name) in [
        ("ai_api_key", name_for("ai", ai_address)),
        ("zotero_key", ZOTERO.into()),
    ] {
        let value = old.get(key).and_then(|value| value.as_str());
        if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
            all_moved &= write(&name, value) == State::InVault;
        }
    }
    if all_moved {
        let _ = std::fs::remove_file(file);
    }
}

pub const ZOTERO: &str = "zotero api.zotero.org";

#[cfg(not(any(test, feature = "testing")))]
use system as store;

/// The tests never touch the vault of who runs them. `FULL` is a computer without one.
#[cfg(any(test, feature = "testing"))]
mod store {
    use std::{cell::RefCell, collections::BTreeMap};
    thread_local!(pub static VAULT: RefCell<Option<BTreeMap<String, String>>> =
        const { RefCell::new(Some(BTreeMap::new())) });

    pub fn read(name: &str) -> Result<Option<String>, String> {
        VAULT.with_borrow(|vault| Ok(vault.as_ref().ok_or("none")?.get(name).cloned()))
    }
    pub fn write(name: &str, value: &str) -> Result<(), String> {
        VAULT.with_borrow_mut(|vault| {
            let vault = vault.as_mut().ok_or("none")?;
            vault.insert(name.into(), value.into());
            Ok(())
        })
    }
    pub fn remove(name: &str) -> Result<(), String> {
        VAULT.with_borrow_mut(|vault| {
            vault.as_mut().ok_or("none")?.remove(name);
            Ok(())
        })
    }
}

#[test]
fn a_key_moves_from_the_old_file_to_the_vault() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("secrets.toml");
    let old = "ai_api_key = \"sk-ação\"\nzotero_key = \"\"\n";
    std::fs::write(&file, old).unwrap();
    let address = "https://moves.example.org/v1/";
    let name = name_for("ai", address);
    assert_eq!(name, "ai moves.example.org");

    // Without a vault the key works in this run, and the file is not lost.
    let vault = store::VAULT.take();
    adopt(&file, address);
    assert_eq!(state(&name), State::InMemory);
    assert_eq!(read(&name).unwrap().expose(), "sk-ação");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), old);

    store::VAULT.set(vault.or(Some(BTreeMap::new())));
    adopt(&file, address);
    assert_eq!(state(&name), State::InVault);
    assert!(!file.exists());
    assert_eq!(format!("{:?}", read(&name)), "Some([REDACTED])");

    assert_eq!(write(&name, " "), State::Missing);
    assert_eq!(read(&name), None);
    assert_eq!(state("never asked"), State::Unknown);
}

/// The vault of this computer, for real: `cargo test -p texterm-services system_vault --
/// --ignored`, on Linux inside `dbus-run-session` with a keyring open.
#[test]
#[ignore = "writes to the vault of the system"]
fn the_system_vault_keeps_a_key() {
    let name = "test texterm.invalid";
    system::write(name, "um segredo 🔑").unwrap();
    system::write(name, "another one").unwrap();
    assert_eq!(system::read(name).unwrap().unwrap(), "another one");
    system::remove(name).unwrap();
    assert_eq!(system::read(name).unwrap(), None);
    system::remove(name).unwrap();
}
