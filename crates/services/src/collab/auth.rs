//! The invites of a session.
//!
//! The idea: the secret only exists in full when the invite is created and when it is
//! checked; its digest is what is kept, and the comparison always takes the same time.
//! Each invite has a role and its own revocation signal. Missing spends tokens of a
//! bucket for each address, and who misses a lot waits.
//!
//! In: a secret and where it came from. Out: the role, or a refusal.
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::Instant,
};
use subtle::ConstantTimeEq;
use tokio::sync::watch;

type Hash = [u8; 32];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Viewer,
    Editor,
    Host,
}

pub struct Bucket {
    credits: f64,
    last: Instant,
}

impl Bucket {
    pub fn full(capacity: u32) -> Self {
        Self {
            credits: capacity.into(),
            last: Instant::now(),
        }
    }

    fn refill(&mut self, now: Instant, capacity: u32, per_second: f64) -> f64 {
        let elapsed = now.saturating_duration_since(self.last).as_secs_f64();
        self.last = now;
        self.credits = (self.credits + elapsed * per_second).min(capacity.into());
        self.credits
    }

    pub fn take(&mut self, now: Instant, capacity: u32, per_second: f64) -> bool {
        if self.refill(now, capacity, per_second) < 1.0 {
            return false;
        }
        self.credits -= 1.0;
        true
    }
}

pub const BURST: u32 = 6;
const REFILL: f64 = 0.1;
const MAX_KEYS: usize = 4096;

#[derive(Eq, Hash, PartialEq)]
enum Key {
    Peer(IpAddr),
    Attempt(Hash),
    Overflow,
}

#[derive(Default)]
struct Failures(HashMap<Key, Bucket>);

impl Failures {
    // Limits the keys an attacker controls. With all the buckets in use, new ones share a
    // single one until the old ones fill up again.
    fn key(&mut self, key: Key) -> Key {
        if self.0.len() < MAX_KEYS || self.0.contains_key(&key) {
            return key;
        }
        let now = Instant::now();
        if !self.0.contains_key(&Key::Overflow)
            || self
                .0
                .get_mut(&Key::Overflow)
                .is_some_and(|b| b.refill(now, BURST, REFILL) >= 1.0)
        {
            self.0
                .retain(|_, b| b.refill(now, BURST, REFILL) < f64::from(BURST));
        }
        if self.0.len() < MAX_KEYS {
            key
        } else {
            Key::Overflow
        }
    }

    fn limited(&mut self, key: Key) -> bool {
        let key = self.key(key);
        self.0
            .get_mut(&key)
            .is_some_and(|b| b.refill(Instant::now(), BURST, REFILL) < 1.0)
    }

    fn record(&mut self, key: Key) {
        let key = self.key(key);
        self.0
            .entry(key)
            .or_insert_with(|| Bucket::full(BURST))
            .take(Instant::now(), BURST, REFILL);
    }
}

struct Credential {
    hash: Hash,
    role: Role,
    revoke: watch::Sender<()>,
    cursors: Arc<Mutex<Bucket>>,
}

pub struct Grant {
    pub role: Role,
    pub revoked: watch::Receiver<()>,
    cursors: Arc<Mutex<Bucket>>,
}

impl Grant {
    pub fn allow_cursor(&self) -> bool {
        self.cursors.lock().unwrap().take(Instant::now(), 20, 20.0)
    }
}

struct Store {
    salt: Hash,
    credentials: Vec<Credential>,
    failures: Failures,
}

#[derive(Clone)]
pub struct Access(Arc<Mutex<Store>>);

#[derive(Debug, PartialEq, Eq)]
pub enum Denied {
    Invalid,
    Limited,
}

fn random() -> io::Result<Hash> {
    let mut value = [0; 32];
    getrandom::fill(&mut value).map_err(io::Error::other)?;
    Ok(value)
}

fn digest(salt: &Hash, secret: &[u8]) -> Hash {
    Sha256::new()
        .chain_update(salt)
        .chain_update(secret)
        .finalize()
        .into()
}

impl Access {
    pub fn new() -> io::Result<Self> {
        Ok(Self(Arc::new(Mutex::new(Store {
            salt: random()?,
            credentials: Vec::new(),
            failures: Failures::default(),
        }))))
    }

    // GET_INVITE creates a new credential. Earlier invites are valid until ROTATE_TOKEN.
    pub fn invite(&self, address: SocketAddr, project: &str, role: Role) -> io::Result<String> {
        use std::fmt::Write;
        let mut secret = String::with_capacity(64);
        for byte in random()? {
            write!(secret, "{byte:02x}").unwrap();
        }
        let mut store = self.0.lock().unwrap();
        let hash = digest(&store.salt, secret.as_bytes());
        store.credentials.push(Credential {
            hash,
            role,
            revoke: watch::channel(()).0,
            cursors: Arc::new(Mutex::new(Bucket::full(20))),
        });
        Ok(format!("texterm://{address}/{project}#{secret}"))
    }

    pub fn rotate(&self) -> io::Result<()> {
        let mut store = self.0.lock().unwrap();
        store.salt = random()?;
        // Dropping all the senders wakes all the sessions, even in the middle of a
        // stopped write.
        store.credentials.clear();
        Ok(())
    }

    pub fn limited(&self, ip: IpAddr) -> bool {
        self.0.lock().unwrap().failures.limited(Key::Peer(ip))
    }

    pub fn failed(&self, ip: IpAddr) {
        self.0.lock().unwrap().failures.record(Key::Peer(ip));
    }

    pub fn authenticate(&self, ip: IpAddr, secret: &[u8]) -> Result<Grant, Denied> {
        let mut store = self.0.lock().unwrap();
        let hash = digest(&store.salt, secret);
        if store.failures.limited(Key::Peer(ip)) {
            return Err(Denied::Limited);
        }
        if store.failures.limited(Key::Attempt(hash)) {
            store.failures.record(Key::Peer(ip));
            return Err(Denied::Limited);
        }
        // Compares digests of fixed size, never the secrets. Goes through all the
        // credentials even after finding one. The subscription is made under the same
        // lock as the rotation.
        let mut grant = None;
        for entry in &store.credentials {
            if bool::from(entry.hash.ct_eq(&hash)) {
                grant = Some(Grant {
                    role: entry.role,
                    revoked: entry.revoke.subscribe(),
                    cursors: entry.cursors.clone(),
                });
            }
        }
        if let Some(grant) = grant {
            return Ok(grant);
        }
        store.failures.record(Key::Peer(ip));
        store.failures.record(Key::Attempt(hash));
        Err(Denied::Invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn fresh_256_bit_links_only_leave_salted_verifiers() -> io::Result<()> {
        let access = Access::new()?;
        let addr = "127.0.0.1:8420".parse().unwrap();
        let first = access.invite(addr, "paper", Role::Editor)?;
        let second = access.invite(addr, "paper", Role::Viewer)?;
        assert!(first != second);
        let token = first
            .strip_prefix("texterm://127.0.0.1:8420/paper#")
            .unwrap();
        assert_eq!(token.len(), 64);
        assert!(token.bytes().all(|b| b.is_ascii_hexdigit()));
        let restart = Access::new()?;
        {
            let store = access.0.lock().unwrap();
            let hash = store.credentials[0].hash;
            assert!(bool::from(
                hash.ct_eq(&digest(&store.salt, token.as_bytes()))
            ));
            assert!(!bool::from(hash.ct_eq(&digest(
                &restart.0.lock().unwrap().salt,
                token.as_bytes()
            ))));
            assert_ne!(hash, Hash::from(Sha256::digest(token)));
        }
        assert!(restart.authenticate(addr.ip(), token.as_bytes()).is_err());
        assert_eq!(
            access
                .authenticate(addr.ip(), token.as_bytes())
                .unwrap()
                .role,
            Role::Editor
        );
        for i in [0, 31, 63] {
            let mut changed = token.as_bytes().to_vec();
            changed[i] ^= 1;
            assert!(matches!(
                access.authenticate(addr.ip(), &changed),
                Err(Denied::Invalid)
            ));
        }
        Ok(())
    }

    #[test]
    fn cursor_budget_is_shared_by_sessions_and_exhausts() -> io::Result<()> {
        let access = Access::new()?;
        let addr: SocketAddr = "127.0.0.1:8420".parse().unwrap();
        let link = access.invite(addr, "paper", Role::Viewer)?;
        let token = link.split_once('#').unwrap().1.as_bytes();
        let a = access.authenticate(addr.ip(), token).unwrap();
        let b = access.authenticate(addr.ip(), token).unwrap();
        assert!(Arc::ptr_eq(&a.cursors, &b.cursors));
        let mut bucket = a.cursors.lock().unwrap();
        let now = bucket.last;
        for _ in 0..20 {
            assert!(bucket.take(now, 20, 20.0));
        }
        assert!(!bucket.take(now, 20, 20.0));
        Ok(())
    }

    #[test]
    fn same_failed_token_across_addresses_and_bucket_refill() -> io::Result<()> {
        let access = Access::new()?;
        for i in 1..=BURST {
            let ip = IpAddr::from([127, 0, 0, i as u8]);
            assert!(matches!(
                access.authenticate(ip, b"wrong"),
                Err(Denied::Invalid)
            ));
        }
        let ip = IpAddr::from([127, 0, 0, 99]);
        assert!(matches!(
            access.authenticate(ip, b"wrong"),
            Err(Denied::Limited)
        ));
        assert!(matches!(
            access.authenticate(ip, b"other"),
            Err(Denied::Invalid)
        ));
        let mut bucket = Bucket::full(1);
        let now = bucket.last;
        assert!(bucket.take(now, 1, REFILL));
        assert!(!bucket.take(now + Duration::from_secs(9), 1, REFILL));
        assert!(bucket.take(now + Duration::from_secs(10), 1, REFILL));
        Ok(())
    }
}
