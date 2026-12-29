//! The Mendeley library: to search it and to copy it to the project.
//!
//! Mendeley has no program on this computer to ask, only its web API, and the API only
//! answers applications registered by someone. There is none of texterm, because its secret
//! would be public in this repository: the person registers one, free, at
//! <https://dev.mendeley.com/myapps.html>, and the secret goes to the vault.
//!
//! The idea: `connect` opens the page of Mendeley in the browser and waits for it to come back
//! to this computer with a code (OAuth 2.0, authorization code), which becomes a permission
//! kept in the vault. The API has no search in the library of a person, so the whole
//! library comes as BibTeX, stays in memory for some minutes, and the search is here.
//! <https://dev.mendeley.com/reference/topics/authorization_auth_code.html>
//!
//! In: the application and its secret. Out: entries of BibTeX, or `mendeley.bib`.
use super::references::{Asked, ask, encode, mirror};
use crate::{
    bibtex::{self, Entry},
    symbols::fold,
    vault::{self, Secret},
};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};

const API: &str = "https://api.mendeley.com";
/// Where the registered application has to send the browser back.
pub const RETURN: &str = "http://localhost:27182/mendeley";
const PORT: u16 = 27182;
/// The file of the copy, made again whole each time.
pub const MIRROR: &str = "mendeley.bib";
/// The names in the vault.
pub const APP_SECRET: &str = "mendeley application";
pub const PERMISSION: &str = "mendeley api.mendeley.com";
const PATIENCE: Duration = Duration::from_secs(300);
const FRESH: Duration = Duration::from_secs(600);

const NOT_CONNECTED: &str = "Connect a Mendeley account first.";
const REFUSED: &str = "Mendeley no longer accepts this connection. Connect the account again.";

/// The library and the hour it came.
static LIBRARY: Mutex<Option<(Instant, Vec<Entry>)>> = Mutex::new(None);

struct Account<'a> {
    api: &'a str,
    app: &'a str,
    secret: Secret,
}

impl<'a> Account<'a> {
    fn of(app: &'a str) -> Result<Self, String> {
        let app = app.trim();
        let secret = vault::read(APP_SECRET).filter(|_| !app.is_empty());
        let secret = secret.ok_or("Enter the ID and the secret of your Mendeley application.")?;
        Ok(Self {
            api: API,
            app,
            secret,
        })
    }

    /// Exchanges a code, or the permission of last time, for an access of one hour.
    fn access(&self, grant: &str, name: &str, value: &str) -> Result<Secret, String> {
        let address = format!("{}/oauth/token", self.api);
        crate::network::allow(&address)?;
        let answer = ureq::post(&address)
            .timeout(Duration::from_secs(20))
            .send_form(&[
                ("grant_type", grant),
                (name, value),
                ("redirect_uri", RETURN),
                ("client_id", self.app),
                ("client_secret", self.secret.expose()),
            ]);
        let answer: Value = match answer {
            Ok(answer) => answer.into_json().map_err(|_| REFUSED)?,
            Err(ureq::Error::Status(..)) => return Err(REFUSED.into()),
            Err(_) => return Err("Could not reach Mendeley. Check the connection.".into()),
        };
        // It may come with a new permission, and then the old one is over.
        if let Some(permission) = answer["refresh_token"].as_str() {
            vault::write(PERMISSION, permission);
        }
        let access = answer["access_token"].as_str().ok_or(REFUSED)?;
        Ok(Secret::new(access))
    }

    fn library(&self) -> Result<Vec<Entry>, String> {
        let permission = vault::read(PERMISSION).ok_or(NOT_CONNECTED)?;
        let access = self.access("refresh_token", "refresh_token", permission.expose())?;
        let bearer = format!("Bearer {}", access.expose());
        let headers = [
            ("Authorization", Some(bearer.as_str())),
            ("Accept", Some("application/x-bibtex")),
        ];
        let mut address = format!(
            "{}/documents?view=bib&limit=500&sort=created&order=asc",
            self.api
        );
        let mut entries = Vec::new();
        loop {
            let page = ask(&address, &[], &headers).map_err(|error| match error.status {
                Some(401 | 403) => REFUSED.into(),
                _ => error.text,
            })?;
            entries.extend(bibtex::parse(&page.text));
            match next(&page).filter(|next| next.starts_with(self.api)) {
                Some(next) => address = next,
                None => return Ok(entries),
            }
        }
    }
}

/// `<https://…>; rel="next"`: the address of the page after this one.
fn next(page: &Asked) -> Option<String> {
    page.texts("link")
        .flat_map(|links| links.split(','))
        .find_map(|link| {
            let (address, rest) = link.trim().strip_prefix('<')?.split_once('>')?;
            rest.replace('"', "")
                .contains("rel=next")
                .then(|| address.to_owned())
        })
}

/// Where the person says yes. `state` comes back with the answer, and proves that the
/// answer is to this question.
fn consent_page(api: &str, app: &str, state: &str) -> String {
    let (app, back) = (encode(app), encode(RETURN).replace('/', "%2F"));
    format!(
        "{api}/oauth/authorize?client_id={app}&redirect_uri={back}&response_type=code&scope=all&state={state}"
    )
}

/// Opens the page with `open` and waits for the browser to come back, for five minutes.
pub fn connect(app: &str, open: impl FnOnce(String)) -> Result<(), String> {
    let account = Account::of(app)?;
    let server = TcpListener::bind(("127.0.0.1", PORT));
    let server = server.map_err(|_| format!("Port {PORT} is in use by another program."))?;
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|error| error.to_string())?;
    let state: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let page = consent_page(account.api, account.app, &state);
    crate::network::allow(&page)?;
    open(page);
    let code = wait_for_code(&server, &state, PATIENCE)?;
    account.access("authorization_code", "code", &code)?;
    *LIBRARY.lock().unwrap() = None;
    Ok(())
}

fn wait_for_code(server: &TcpListener, state: &str, patience: Duration) -> Result<String, String> {
    server
        .set_nonblocking(true)
        .map_err(|error| error.to_string())?;
    let limit = Instant::now() + patience;
    while Instant::now() < limit {
        let Ok((stream, _)) = server.accept() else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        // Browsers also ask for an icon, and other pages may knock: only the answer counts.
        if let Some(answer) = read_return(stream, state) {
            return answer;
        }
    }
    Err("Mendeley did not answer in five minutes. Try again.".into())
}

fn read_return(mut stream: TcpStream, state: &str) -> Option<Result<String, String>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).ok()?;
    let query = line.split_whitespace().nth(1)?.strip_prefix("/mendeley?");
    let value = |name: &str| {
        let pairs = query?.split('&').filter_map(|pair| pair.split_once('='));
        pairs
            .into_iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value)
    };
    let is_ours = value("state") == Some(state);
    let text = match is_ours {
        true => crate::i18n::tr("You can close this page and return to texterm."),
        false => "?",
    };
    let status = if is_ours { "200 OK" } else { "404 Not Found" };
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    );
    is_ours.then(|| match value("code") {
        Some(code) => Ok(super::references::decode(code)),
        None => Err("Mendeley did not give the permission.".into()),
    })
}

/// The library of the account that is leaving.
pub fn forget() {
    *LIBRARY.lock().unwrap() = None;
}

pub fn search(query: &str, count: usize, app: &str) -> Result<Vec<Entry>, String> {
    let known = LIBRARY.lock().unwrap().clone();
    let library = match known.filter(|(when, _)| when.elapsed() < FRESH) {
        Some((_, library)) => library,
        None => {
            let library = Account::of(app)?.library()?;
            *LIBRARY.lock().unwrap() = Some((Instant::now(), library.clone()));
            library
        }
    };
    let words = fold(query);
    let is_match = |entry: &Entry| {
        let text = fold(&format!("{} {}", entry.key, entry.summary()));
        words.split_whitespace().all(|word| text.contains(word))
    };
    Ok(library.into_iter().filter(is_match).take(count).collect())
}

/// Brings the whole library to `mendeley.bib`. `None`: it was already equal.
pub fn sync(folder: &Path, app: &str) -> Result<Option<usize>, String> {
    let mut entries = Account::of(app)?.library()?;
    let text = mirror("% mendeley", "Mendeley", &mut entries);
    let path = folder.join(MIRROR);
    if std::fs::read_to_string(&path).is_ok_and(|old| old == text) {
        return Ok(None);
    }
    crate::files::write_file(&path, |file| file.write_all(text.as_bytes()))
        .map_err(|error| error.to_string())?;
    Ok(Some(entries.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Read, sync::mpsc};

    /// A Mendeley of two pages. Gives its address and tells what was asked.
    fn server() -> (String, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let here = address.clone();
        let (tell, asked) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut request = [0; 8192];
                let mut length = stream.read(&mut request).unwrap();
                let is_form = request.starts_with(b"POST");
                while is_form && !request[..length].windows(13).any(|w| w == b"client_secret") {
                    length += stream.read(&mut request[length..]).unwrap();
                }
                let request = String::from_utf8_lossy(&request[..length]).to_string();
                let link = format!("Link: <{here}/documents?marker=2>; rel=\"next\"\r\n");
                let (status, link, body) = if request.contains("refresh_token=over") {
                    ("400 Bad Request", "", "{}")
                } else if is_form {
                    let body = r#"{"access_token":"hour","refresh_token":"new","expires_in":3600}"#;
                    ("200 OK", "", body)
                } else if request.contains("marker=2") {
                    (
                        "200 OK",
                        "",
                        "@book{souza2020,\n title = {Ventos},\n author = {Souza, Zé}\n}\n",
                    )
                } else {
                    let body =
                        "@book{souza2020,\n title = {Marés e ação},\n author = {Souza, Zé}\n}\n";
                    ("200 OK", link.as_str(), body)
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\n{link}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = tell.send(request);
            }
        });
        (address, asked)
    }

    fn account(api: &str) -> Account<'_> {
        Account {
            api,
            app: "42",
            secret: Secret::new("shh"),
        }
    }

    #[test]
    fn the_library_comes_in_pages_and_the_permission_is_renewed() {
        let (address, asked) = server();
        let account = account(&address);
        assert_eq!(account.library(), Err(NOT_CONNECTED.into()));
        vault::write(PERMISSION, "old");
        let library = account.library().unwrap();
        let titles: Vec<_> = library.iter().map(|entry| entry.field("title")).collect();
        assert_eq!(titles, ["Marés e ação", "Ventos"]);
        assert_eq!(vault::read(PERMISSION), Some(Secret::new("new")));
        let form = asked.recv().unwrap();
        assert!(
            form.contains("grant_type=refresh_token&refresh_token=old"),
            "{form}"
        );
        let page = asked.recv().unwrap().to_lowercase();
        assert!(page.contains("authorization: bearer hour"), "{page}");
        assert!(page.contains("accept: application/x-bibtex"), "{page}");

        let text = mirror("% mendeley", "Mendeley", &mut library.clone());
        let keys: Vec<_> = bibtex::parse(&text).into_iter().map(|e| e.key).collect();
        assert_eq!(keys, ["souza2020", "souza2020b"]);

        vault::write(PERMISSION, "over");
        assert_eq!(account.library(), Err(REFUSED.into()));
    }

    #[test]
    fn only_the_answer_to_this_question_is_heard() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap();
        let knock = move |path: &str| {
            let mut stream = TcpStream::connect(address).unwrap();
            write!(stream, "GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).unwrap();
            answer
        };
        let browser = std::thread::spawn(move || {
            assert!(knock("/favicon.ico").contains("404"));
            assert!(knock("/mendeley?code=evil&state=guess").contains("404"));
            assert!(knock("/mendeley?code=a%2Fb&state=abc").contains("200"));
        });
        let patience = Duration::from_secs(20);
        assert_eq!(wait_for_code(&server, "abc", patience), Ok("a/b".into()));
        browser.join().unwrap();
        let page = consent_page(API, "42", "abc");
        assert!(
            page.contains("redirect_uri=http%3A%2F%2Flocalhost%3A27182%2Fmendeley&"),
            "{page}"
        );
        let none = wait_for_code(&server, "abc", Duration::from_millis(150));
        assert!(none.unwrap_err().contains("five minutes"));
    }
}
