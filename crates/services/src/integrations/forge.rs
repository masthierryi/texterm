//! Who has access to the repository, on GitHub, GitLab and Gitea (or Forgejo, Codeberg).
//!
//! The idea: the address of the remote says the server and the repository; each server has its
//! own words for the same four questions (who is in, who was invited, invite, remove), and
//! only this file knows them. Nothing is asked until the person opens the list, and
//! nothing changes without a click on a person. The token stays in the vault, one for each
//! server, and goes only to that server.
//!
//! In: the address of the remote. Out: `Person`s, or the reason why not in plain words.
//! - <https://docs.github.com/en/rest/collaborators>
//! - <https://docs.gitlab.com/api/project_members/> and `/api/invitations/`
//! - <https://docs.gitea.com/api/>, the `repository` part
use super::{background, references::encode};
use crate::vault;
use serde_json::{Value, json};
use std::{
    sync::{LazyLock, mpsc::Receiver},
    time::Duration,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    GitHub,
    GitLab,
    Gitea,
}

/// A repository in its server.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Forge {
    /// `None` until the server says what it is.
    pub kind: Option<Kind>,
    pub host: String,
    /// `owner/repository`, and in GitLab also the groups before.
    pub path: String,
    api: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Read,
    Write,
    Admin,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Person {
    pub name: String,
    /// In the words of the server.
    pub role: String,
    /// Invited, and did not answer yet.
    pub is_pending: bool,
    /// What removes this person, after the address of the repository.
    removal: String,
}

const PAGE: usize = 100;

impl Forge {
    /// `None` for a folder, or an address without a server.
    pub fn of(remote: &str) -> Option<Self> {
        let remote = remote.trim().trim_end_matches('/').trim_end_matches(".git");
        let (host, path) = match remote.split_once("://") {
            Some(("https" | "http" | "ssh", rest)) => rest.split_once('/')?,
            Some(_) => return None,
            // `git@host:owner/repository`
            None => remote
                .split_once(':')
                .filter(|(host, _)| host.contains('@'))?,
        };
        let host = host.rsplit('@').next()?.to_lowercase();
        // The port of SSH is not the one of the site.
        let host = match remote.starts_with("ssh://") {
            true => host.split(':').next()?.to_owned(),
            false => host,
        };
        let path = path.trim_matches('/');
        if host.is_empty() || !path.contains('/') {
            return None;
        }
        let kind = match host.as_str() {
            "github.com" => Some(Kind::GitHub),
            "codeberg.org" => Some(Kind::Gitea),
            _ if host.starts_with("gitlab.") => Some(Kind::GitLab),
            _ if host.starts_with("gitea.") => Some(Kind::Gitea),
            _ => None,
        };
        let api = match kind {
            Some(Kind::GitHub) => "https://api.github.com".into(),
            _ => format!("https://{host}"),
        };
        Some(Self {
            kind,
            host,
            path: path.into(),
            api,
        })
    }

    /// The name of its token in the vault.
    pub fn key_name(&self) -> String {
        vault::name_for("git", &self.host)
    }

    /// The page where the person creates a token, and what it has to allow.
    pub fn token_page(&self) -> (String, &'static str) {
        match self.kind {
            Some(Kind::GitHub) => (
                "https://github.com/settings/personal-access-tokens/new".into(),
                "Create a fine-grained token for this repository, with the permission Administration: read and write.",
            ),
            Some(Kind::GitLab) => (
                format!(
                    "https://{}/-/user_settings/personal_access_tokens",
                    self.host
                ),
                "Create a token with the scope api.",
            ),
            _ => (
                format!("https://{}/user/settings/applications", self.host),
                "Create a token with permission to read and write repositories.",
            ),
        }
    }

    /// A server with a name of its own answers which one it is.
    fn recognize(&mut self) -> Result<Kind, String> {
        if let Some(kind) = self.kind {
            return Ok(kind);
        }
        let is_gitea = self.send("GET", "/api/v1/version", None);
        let is_gitea = is_gitea.is_ok_and(|answer| answer["version"].is_string());
        let kind = if is_gitea { Kind::Gitea } else { Kind::GitLab };
        self.kind = Some(kind);
        Ok(kind)
    }

    /// The address of the repository in the API.
    fn base(&self, kind: Kind) -> String {
        match kind {
            Kind::GitHub => format!("/repos/{}", self.path),
            Kind::GitLab => {
                format!(
                    "/api/v4/projects/{}",
                    encode(&self.path).replace('/', "%2F")
                )
            }
            Kind::Gitea => format!("/api/v1/repos/{}", self.path),
        }
    }

    fn send(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
        static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
            ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(20))
                // The token does not follow the server to another.
                .redirects(0)
                .user_agent(concat!("texterm/", env!("CARGO_PKG_VERSION")))
                .build()
        });
        let address = format!("{}{path}", self.api);
        crate::network::allow(&address)?;
        let mut request = AGENT.request(method, &address);
        if let Some(token) = vault::read(&self.key_name()) {
            let token = token.expose();
            request = match self.kind {
                Some(Kind::GitLab) => request.set("PRIVATE-TOKEN", token),
                Some(Kind::Gitea) => request.set("Authorization", &format!("token {token}")),
                Some(Kind::GitHub) => request.set("Authorization", &format!("Bearer {token}")),
                None => request,
            };
        }
        if self.kind == Some(Kind::GitHub) {
            request = request
                .set("Accept", "application/vnd.github+json")
                .set("X-GitHub-Api-Version", "2026-03-10");
        }
        let answer = match body {
            Some(body) => request.send_json(body),
            None => request.call(),
        };
        match answer {
            Ok(answer) if (300..400).contains(&answer.status()) => {
                Err("The repository moved. Update the address of the remote.".into())
            }
            Ok(answer) => Ok(answer.into_json().unwrap_or_default()),
            Err(ureq::Error::Status(status, answer)) => Err(refusal(status, answer)),
            Err(_) => Err(format!(
                "Could not reach {}. Check the connection.",
                self.host
            )),
        }
    }

    /// All the pages of a list.
    fn list(&self, path: &str) -> Result<Vec<Value>, String> {
        let mut all = Vec::new();
        for page in 1.. {
            let sign = if path.contains('?') { '&' } else { '?' };
            let size = match self.kind {
                Some(Kind::Gitea) => "limit",
                _ => "per_page",
            };
            let path = format!("{path}{sign}{size}={PAGE}&page={page}");
            let items = self.send("GET", &path, None)?;
            let items = items.as_array().cloned().unwrap_or_default();
            // A server may give fewer than what was asked for each page.
            let is_last = items.is_empty() || self.kind != Some(Kind::Gitea) && items.len() < PAGE;
            all.extend(items);
            if is_last {
                break;
            }
        }
        Ok(all)
    }

    pub fn people(&mut self) -> Result<Vec<Person>, String> {
        let kind = self.recognize()?;
        let base = self.base(kind);
        let person = |name: &Value, role: String, is_pending, removal: String| Person {
            name: name.as_str().unwrap_or("?").into(),
            role,
            is_pending,
            removal,
        };
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let mut people = Vec::new();
        match kind {
            Kind::GitHub => {
                for user in self.list(&format!("{base}/collaborators"))? {
                    let removal = format!("/collaborators/{}", text(&user["login"]));
                    people.push(person(
                        &user["login"],
                        text(&user["role_name"]),
                        false,
                        removal,
                    ));
                }
                for invite in self.list(&format!("{base}/invitations"))? {
                    let removal = format!("/invitations/{}", invite["id"]);
                    let name = &invite["invitee"]["login"];
                    people.push(person(name, text(&invite["permissions"]), true, removal));
                }
            }
            Kind::GitLab => {
                for user in self.list(&format!("{base}/members/all"))? {
                    let removal = format!("/members/{}", user["id"]);
                    let role = level_name(&user["access_level"]);
                    people.push(person(&user["username"], role, false, removal));
                }
                for invite in self.list(&format!("{base}/invitations"))? {
                    let mail = text(&invite["invite_email"]);
                    let removal = format!("/invitations/{}", encode(&mail));
                    let role = level_name(&invite["access_level"]);
                    people.push(person(&invite["invite_email"], role, true, removal));
                }
            }
            // It has no invitations: who is added is in.
            Kind::Gitea => {
                for user in self.list(&format!("{base}/collaborators"))? {
                    let removal = format!("/collaborators/{}", text(&user["login"]));
                    let role = self.send("GET", &format!("{base}{removal}/permission"), None);
                    let role = role.map_or(String::new(), |role| text(&role["permission"]));
                    people.push(person(&user["login"], role, false, removal));
                }
            }
        }
        Ok(people)
    }

    /// GitHub and Gitea take the name of a user; GitLab, also an e-mail.
    pub fn invite(&mut self, who: &str, role: Role) -> Result<(), String> {
        let who = who.trim().trim_start_matches('@');
        let kind = self.recognize()?;
        let base = self.base(kind);
        let of_role = |names: [&'static str; 3]| names[role as usize];
        let (method, path, body) = match kind {
            Kind::GitHub => {
                let body = json!({"permission": of_role(["pull", "push", "admin"])});
                ("PUT", format!("/collaborators/{}", encode(who)), body)
            }
            Kind::Gitea => {
                let body = json!({"permission": of_role(["read", "write", "admin"])});
                ("PUT", format!("/collaborators/{}", encode(who)), body)
            }
            Kind::GitLab => {
                let level = [20, 30, 40][role as usize];
                let (path, field) = match who.contains('@') {
                    true => ("/invitations", "email"),
                    false => ("/members", "username"),
                };
                let body = json!({field: who, "access_level": level});
                ("POST", path.to_owned(), body)
            }
        };
        let answer = self.send(method, &format!("{base}{path}"), Some(body))?;
        // GitLab answers 201 also when it sent no e-mail.
        match answer["status"] == "error" {
            true => Err(said(&answer).unwrap_or("The invitation was not sent.".into())),
            false => Ok(()),
        }
    }

    pub fn remove(&mut self, person: &Person) -> Result<(), String> {
        let kind = self.recognize()?;
        let base = self.base(kind);
        self.send("DELETE", &format!("{base}{}", person.removal), None)
            .map(|_| ())
    }
}

fn level_name(level: &Value) -> String {
    match level.as_u64().unwrap_or(0) {
        50.. => "owner",
        40.. => "maintainer",
        30.. => "developer",
        20.. => "reporter",
        _ => "guest",
    }
    .into()
}

/// The reason inside the answer of a server.
fn said(answer: &Value) -> Option<String> {
    let text = match &answer["message"] {
        Value::String(text) => text.clone(),
        Value::Object(fields) => {
            let of = |(name, reason): (&String, &Value)| {
                format!(
                    "{name}: {}",
                    reason.as_str().map_or(reason.to_string(), str::to_owned)
                )
            };
            fields.iter().map(of).collect::<Vec<_>>().join("; ")
        }
        _ => return None,
    };
    Some(crate::privacy::redact(&text))
}

fn refusal(status: u16, answer: ureq::Response) -> String {
    let number = |name: &str| {
        answer
            .header(name)
            .and_then(|value| value.parse::<u64>().ok())
    };
    let left = number("x-ratelimit-remaining").or(number("ratelimit-remaining"));
    let wait = number("retry-after").or_else(|| {
        let ends = number("x-ratelimit-reset").or(number("ratelimit-reset"))?;
        let now = std::time::SystemTime::UNIX_EPOCH.elapsed().ok()?.as_secs();
        Some(ends.saturating_sub(now))
    });
    if status == 429 || status == 403 && left == Some(0) {
        let minutes = wait.unwrap_or(60).div_ceil(60).max(1);
        return format!("The server limits the number of requests. Try again in {minutes} min.");
    }
    match status {
        401 => "The server refused the token. Create another and save it here.".into(),
        403 => "The token does not allow managing the people of this repository.".into(),
        404 => "The server did not find this repository or person, or the token cannot see them."
            .into(),
        _ => {
            let answer = answer.into_json().unwrap_or_default();
            let reason = said(&answer).unwrap_or_else(|| format!("error {status}"));
            format!("The server answered: {reason}")
        }
    }
}

/// The list on the screen, and the request it waits for.
#[derive(Default)]
pub struct People {
    pub forge: Option<Forge>,
    pub list: Option<Result<Vec<Person>, String>>,
    /// Who the person is inviting.
    pub name: String,
    pub role: usize,
    /// Which one waits for a second click to leave.
    pub leaving: Option<usize>,
    pub refused: Option<String>,
    waiting: Option<Receiver<Outcome>>,
}
/// What the last act said, and the list after it.
type Outcome = (Forge, Result<(), String>, Result<Vec<Person>, String>);

impl People {
    /// Forgets everything when the remote is another.
    pub fn follow(&mut self, remote: &str) {
        let forge = Forge::of(remote);
        let place = |forge: &Option<Forge>| {
            let forge = forge.as_ref()?;
            Some((forge.host.clone(), forge.path.clone()))
        };
        if place(&forge) != place(&self.forge) {
            *self = Self {
                forge,
                ..Self::default()
            };
        }
    }

    pub fn is_waiting(&mut self) -> bool {
        let Some(rx) = &self.waiting else {
            return false;
        };
        let Ok((forge, act, list)) = rx.try_recv() else {
            return true;
        };
        self.waiting = None;
        // Another remote may have come meanwhile.
        if self
            .forge
            .as_ref()
            .is_some_and(|now| now.path == forge.path && now.host == forge.host)
        {
            if act.is_ok() {
                self.name.clear();
            }
            self.forge = Some(forge);
            self.refused = act.err();
            self.list = Some(list);
        }
        false
    }

    /// Does something, or nothing, and reads the list again.
    pub fn act(
        &mut self,
        ctx: &egui::Context,
        work: impl FnOnce(&mut Forge) -> Result<(), String> + Send + 'static,
    ) {
        let Some(mut forge) = self.forge.clone() else {
            return;
        };
        self.leaving = None;
        self.waiting = Some(background(ctx, move || {
            let act = work(&mut forge);
            let list = forge.people();
            (forge, act, list)
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::mpsc,
    };

    /// Answers by the first line of each request, and tells the whole request.
    fn server(
        answers: &'static [(&'static str, &'static str, &'static str)],
    ) -> (String, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (tell, asked) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut request = [0; 4096];
                let mut length = stream.read(&mut request).unwrap();
                let text = String::from_utf8_lossy(&request[..length]).to_lowercase();
                if text.contains("content-length") && !text.contains('}') {
                    length += stream.read(&mut request[length..]).unwrap();
                }
                let request = String::from_utf8_lossy(&request[..length]).to_string();
                let found = answers
                    .iter()
                    .find(|(start, ..)| request.starts_with(start));
                let (_, head, body) = found.unwrap_or(&("", "404 Not Found", "{}"));
                let _ = write!(
                    stream,
                    "HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = tell.send(request);
            }
        });
        (address, asked)
    }

    fn forge(remote: &str, api: String) -> Forge {
        Forge {
            api,
            ..Forge::of(remote).unwrap()
        }
    }

    #[test]
    fn an_address_says_the_server_and_the_repository() {
        let read = |remote| Forge::of(remote).map(|f| (f.kind, f.host, f.path));
        let found = |kind, host: &str, path: &str| Some((kind, host.to_owned(), path.to_owned()));
        for same in [
            "https://github.com/ana/tese.git",
            "https://token@github.com/ana/tese/",
            "git@github.com:ana/tese.git",
            "ssh://git@github.com:22/ana/tese.git",
        ] {
            assert_eq!(
                read(same),
                found(Some(Kind::GitHub), "github.com", "ana/tese"),
                "{same}"
            );
        }
        let gitlab = read("https://gitlab.com/ufmg/fis/tese.git");
        assert_eq!(
            gitlab,
            found(Some(Kind::GitLab), "gitlab.com", "ufmg/fis/tese")
        );
        let own = read("https://git.ufmg.br:8443/ana/tese");
        assert_eq!(own, found(None, "git.ufmg.br:8443", "ana/tese"));
        for none in [
            "/home/ana/tese",
            "C:\\teses\\ana",
            "file:///srv/tese.git",
            "",
            "https://github.com/ana",
        ] {
            assert_eq!(read(none), None, "{none}");
        }
    }

    #[test]
    fn github_lists_who_is_in_and_who_was_invited() {
        let (api, asked) = server(&[
            (
                "GET /repos/ana/tese/collaborators?",
                "200 OK",
                r#"[{"login":"ana","role_name":"admin"},{"login":"zé","role_name":"write"}]"#,
            ),
            (
                "GET /repos/ana/tese/invitations?",
                "200 OK",
                r#"[{"id":7,"invitee":{"login":"bia"},"permissions":"read"}]"#,
            ),
            ("PUT /repos/ana/tese/collaborators/bia", "201 Created", "{}"),
            ("DELETE /repos/ana/tese/invitations/7", "204 No Content", ""),
        ]);
        let mut forge = forge("git@github.com:ana/tese.git", api);
        vault::write(&forge.key_name(), "tkn");
        let people = forge.people().unwrap();
        let short: Vec<_> = people
            .iter()
            .map(|p| (p.name.as_str(), p.role.as_str(), p.is_pending))
            .collect();
        assert_eq!(
            short,
            [
                ("ana", "admin", false),
                ("zé", "write", false),
                ("bia", "read", true)
            ]
        );
        assert!(
            asked
                .recv()
                .unwrap()
                .to_lowercase()
                .contains("authorization: bearer tkn")
        );
        asked.recv().unwrap();
        forge.invite("@bia ", Role::Write).unwrap();
        assert!(asked.recv().unwrap().contains(r#"{"permission":"push"}"#));
        forge.remove(&people[2]).unwrap();
        assert!(
            asked
                .recv()
                .unwrap()
                .starts_with("DELETE /repos/ana/tese/invitations/7 ")
        );
    }

    #[test]
    fn a_server_of_its_own_says_what_it_is() {
        let (api, asked) = server(&[
            ("GET /api/v1/version", "200 OK", r#"{"version":"1.24.0"}"#),
            (
                "GET /api/v1/repos/ana/tese/collaborators?limit=100&page=1",
                "200 OK",
                r#"[{"login":"zé"}]"#,
            ),
            ("GET /api/v1/repos/ana/tese/collaborators?", "200 OK", "[]"),
            (
                "GET /api/v1/repos/ana/tese/collaborators/z",
                "200 OK",
                r#"{"permission":"write"}"#,
            ),
        ]);
        let mut gitea = forge("https://git.ufmg.br/ana/tese", api);
        vault::write(&gitea.key_name(), "tkn");
        let people = gitea.people().unwrap();
        assert_eq!((people.len(), people[0].role.as_str()), (1, "write"));
        // Nobody sees the token before the server says what it is.
        assert!(!asked.recv().unwrap().contains("tkn"));
        assert!(asked.recv().unwrap().contains("token tkn"));

        let (api, asked) = server(&[
            (
                "GET /api/v4/projects/ufmg%2Ffis%2Ftese/members/all",
                "200 OK",
                r#"[{"id":3,"username":"ana","access_level":40}]"#,
            ),
            (
                "GET /api/v4/projects/ufmg%2Ffis%2Ftese/invitations",
                "200 OK",
                r#"[{"invite_email":"b@x.br","access_level":30}]"#,
            ),
            (
                "POST /api/v4/projects/ufmg%2Ffis%2Ftese/invitations",
                "201 Created",
                r#"{"status":"error","message":{"b@x.br":"Already invited"}}"#,
            ),
        ]);
        let mut gitlab = forge("https://git.fis.br/ufmg/fis/tese.git", api);
        let people = gitlab.people().unwrap();
        assert_eq!(gitlab.kind, Some(Kind::GitLab));
        assert_eq!(
            (people[0].role.as_str(), people[1].is_pending),
            ("maintainer", true)
        );
        let twice = gitlab.invite("b@x.br", Role::Read);
        assert_eq!(twice, Err("b@x.br: Already invited".into()));
        let sent = asked.try_iter().last().unwrap();
        assert!(
            sent.contains(r#""access_level":20"#) && sent.contains(r#""email":"b@x.br""#),
            "{sent}"
        );
    }

    #[test]
    fn every_refusal_says_what_to_do() {
        for (head, words) in [
            ("401 Unauthorized", "refused the token"),
            ("403 Forbidden", "does not allow"),
            (
                "403 Forbidden\r\nX-RateLimit-Remaining: 0\r\nRetry-After: 121",
                "in 3 min",
            ),
            ("429 Too Many Requests", "in 1 min"),
            ("404 Not Found", "did not find"),
            ("422 Unprocessable Entity", "answered: No such user"),
            (
                "301 Moved Permanently\r\nLocation: http://127.0.0.1:1/x",
                "moved",
            ),
        ] {
            let answers: &'static [_] = Box::leak(Box::new([(
                "GET",
                &*Box::leak(head.to_owned().into_boxed_str()),
                r#"{"message":"No such user"}"#,
            )]));
            let (api, _asked) = server(answers);
            let error = forge("https://github.com/ana/tese", api)
                .people()
                .unwrap_err();
            assert!(
                error.contains(words),
                "{head}: expected refusal text was not found"
            );
        }
        let gone = forge("https://github.com/ana/tese", "http://127.0.0.1:9".into()).people();
        assert!(gone.unwrap_err().contains("Could not reach github.com"));
    }
}
