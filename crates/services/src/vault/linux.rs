//! The Secret Service of the desktop, over D-Bus: GNOME Keyring and KWallet answer to it.
//! <https://specifications.freedesktop.org/secret-service/latest/>
//!
//! The key crosses the bus of the session in the clear ("plain"): only programs of the same
//! person are on it, and any of them could ask the service for the key anyway.
use std::collections::HashMap;
use zbus::{
    blocking::{Connection, Proxy},
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
};

const SERVICE: &str = "org.freedesktop.secrets";
/// Where to keep: the one the desktop opens with the login.
const DEFAULT: &str = "/org/freedesktop/secrets/aliases/default";
type Raw = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

struct Service {
    bus: Connection,
    session: OwnedObjectPath,
}

impl Service {
    fn open() -> zbus::Result<Self> {
        let bus = Connection::session()?;
        let root = Self::at(&bus, "/org/freedesktop/secrets", "Service")?;
        let (_, session): (OwnedValue, _) =
            root.call("OpenSession", &("plain", Value::from("")))?;
        Ok(Self { bus, session })
    }

    fn at(bus: &Connection, path: &str, what: &str) -> zbus::Result<Proxy<'static>> {
        let interface = format!("org.freedesktop.Secret.{what}");
        Proxy::new(bus, SERVICE, path.to_owned(), interface)
    }

    /// Some answers come with a window of the desktop, which asks for the password.
    fn wait(&self, prompt: &OwnedObjectPath) -> zbus::Result<()> {
        if prompt.as_str() == "/" {
            return Ok(());
        }
        let prompt = Self::at(&self.bus, prompt.as_str(), "Prompt")?;
        let mut answers = prompt.receive_signal("Completed")?;
        prompt.call::<_, _, ()>("Prompt", &("",))?;
        let answer = answers.next().ok_or(zbus::Error::InvalidReply)?;
        let (dismissed, _): (bool, OwnedValue) = answer.body().deserialize()?;
        match dismissed {
            true => Err(zbus::Error::Failure("the keyring stayed closed".into())),
            false => Ok(()),
        }
    }

    fn unlock(&self, path: ObjectPath<'_>) -> zbus::Result<()> {
        let root = Self::at(&self.bus, "/org/freedesktop/secrets", "Service")?;
        let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) =
            root.call("Unlock", &(vec![path],))?;
        self.wait(&prompt)
    }

    fn find(&self, name: &str) -> zbus::Result<Option<OwnedObjectPath>> {
        let root = Self::at(&self.bus, "/org/freedesktop/secrets", "Service")?;
        let (open, locked): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) =
            root.call("SearchItems", &(attributes(name),))?;
        if let Some(item) = open.into_iter().next() {
            return Ok(Some(item));
        }
        let Some(item) = locked.into_iter().next() else {
            return Ok(None);
        };
        self.unlock(item.as_ref())?;
        Ok(Some(item))
    }
}

fn attributes(name: &str) -> HashMap<&str, &str> {
    HashMap::from([("application", "texterm"), ("key", name)])
}

pub fn read(name: &str) -> Result<Option<String>, String> {
    let get = || {
        let service = Service::open()?;
        let Some(item) = service.find(name)? else {
            return Ok(None);
        };
        let item = Service::at(&service.bus, item.as_str(), "Item")?;
        let (secret,): (Raw,) = item.call("GetSecret", &(&service.session,))?;
        Ok(String::from_utf8(secret.2).ok())
    };
    get().map_err(|error: zbus::Error| error.to_string())
}

pub fn write(name: &str, value: &str) -> Result<(), String> {
    let put = || {
        let service = Service::open()?;
        service.unlock(ObjectPath::try_from(DEFAULT)?)?;
        let label = format!("texterm: {name}");
        let properties = HashMap::from([
            ("org.freedesktop.Secret.Item.Label", Value::from(label)),
            (
                "org.freedesktop.Secret.Item.Attributes",
                Value::from(attributes(name)),
            ),
        ]);
        let secret = (
            &service.session,
            Vec::<u8>::new(),
            value.as_bytes(),
            "text/plain",
        );
        let keyring = Service::at(&service.bus, DEFAULT, "Collection")?;
        let replace = true;
        let (_, prompt): (OwnedObjectPath, OwnedObjectPath) =
            keyring.call("CreateItem", &(properties, secret, replace))?;
        service.wait(&prompt)
    };
    put().map_err(|error: zbus::Error| error.to_string())
}

pub fn remove(name: &str) -> Result<(), String> {
    let delete = || {
        let service = Service::open()?;
        let Some(item) = service.find(name)? else {
            return Ok(());
        };
        let item = Service::at(&service.bus, item.as_str(), "Item")?;
        let prompt: OwnedObjectPath = item.call("Delete", &())?;
        service.wait(&prompt)
    };
    delete().map_err(|error: zbus::Error| error.to_string())
}
