//! O que não pode aparecer em um texto que a pessoa vai copiar e mandar.
//!
//! Um registro do compilador ou uma mensagem de erro é o que se cola ao pedir
//! ajuda, e leva junto o nome da pessoa (na pasta dela) e, às vezes, uma chave.
//! Ideia central: uma função só, aplicada onde o texto aparece e não onde ele
//! nasce, para que um erro novo já saia limpo. O texto original continua
//! intacto para quem precisa dele, como o leitor do registro.
//!
//! Entra: um texto qualquer. Sai: o mesmo, com `~` no lugar da pasta e
//! `[REDACTED]` no de chaves, senhas, convites e endereços de rede.
use regex::Regex;
use std::sync::LazyLock;

const HIDDEN: &str = "[REDACTED]";

pub fn redact(text: &str) -> String {
    let home = std::env::home_dir().unwrap_or_default();
    without_secrets(&without_home(text, &home.to_string_lossy()))
}

fn without_home(text: &str, home: &str) -> String {
    // Também as outras formas dela, como os nomes curtos do Windows.
    static FOLDER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(?:\b[a-z]:)?[\\/](?:users|home)[\\/][^\\/\s"'()]+"#).unwrap()
    });
    let mut text = text.to_owned();
    if home.len() > 3 {
        for form in [home.to_owned(), home.replace('\\', "/")] {
            text = text.replace(&form, "~");
        }
    }
    FOLDER.replace_all(&text, "~").into_owned()
}

fn without_secrets(text: &str) -> String {
    // Cada regra guarda no grupo 1, e no `end`, o que pode ficar.
    static RULES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        [
            r"(?i)()\bauthorization\b[^\r\n]*",
            r"(?i)(\bbearer\s+)\S+",
            // O usuário e a senha de um endereço: https://ana:senha@servidor
            r"(\b[a-z][a-z0-9+.-]*://)[^\s/@]+(?<end>@)",
            // O convite de uma sessão: servidor:porta/projeto#segredo
            r"(\S+:\d+/[^\s#]*#)\S+",
            // As chaves de quem as escreve com um começo próprio.
            r"()\b(?:sk|pk|rk|gsk|xai|ghp|gho|ghu|ghs|ghr|github_pat|glpat|hf)[-_][A-Za-z0-9_-]{12,}",
            r"()\bAIza[A-Za-z0-9_-]{20,}",
            r#"(?i)(\b(?:api[_-]?key|token|password|passwd|senha|secret)["']?\s*[=:]\s*["']?)[^\s"'&,;]+"#,
        ]
        .iter()
        .map(|rule| Regex::new(rule).unwrap())
        .collect()
    });
    // Um endereço de rede, reconhecido pela porta ou pelo `//` antes dele: sem
    // isso a versão 1.2.3.4 de um pacote também seria um.
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(//)?(\b(?:\d{1,3}\.){3}\d{1,3}\b|\[[0-9a-f:]{3,}\])(:\d+)?").unwrap()
    });
    let mut text = text.to_owned();
    for rule in RULES.iter() {
        if rule.is_match(&text) {
            text = rule
                .replace_all(&text, format!("${{1}}{HIDDEN}${{end}}"))
                .into_owned();
        }
    }
    let address = |found: &regex::Captures<'_>| {
        let is_address = found.get(1).is_some() || found.get(3).is_some();
        let is_here = found[2].starts_with("127.") || matches!(&found[2], "0.0.0.0" | "[::1]");
        match is_address && !is_here {
            true => format!("{}{HIDDEN}", found.get(1).map_or("", |m| m.as_str())),
            false => found[0].to_owned(),
        }
    };
    ADDRESS.replace_all(&text, address).into_owned()
}

#[test]
fn the_folder_of_the_user_becomes_a_tilde() {
    let log = "(C:/Users/José Ção/tese/main.tex \"C:\\Users\\José Ção\\a b.tex\" C:\\Users\\JOSÇÃ~1\\x /home/ana/y.tex)";
    assert_eq!(
        without_home(log, "C:\\Users\\José Ção"),
        "(~/tese/main.tex \"~\\a b.tex\" ~\\x ~/y.tex)"
    );
}

#[test]
fn secrets_go_and_the_rest_of_the_line_stays() {
    for (text, clean) in [
        ("ação 🌊 v1.2.3.4 (l.12) #1", "ação 🌊 v1.2.3.4 (l.12) #1"),
        ("Authorization: Basic abc\nfim", "[REDACTED]\nfim"),
        ("enviou Bearer abc.def", "enviou Bearer [REDACTED]"),
        (
            "fatal: https://ana:ghp_x@github.com/a/b.git",
            "fatal: https://[REDACTED]@github.com/a/b.git",
        ),
        (
            "ws://100.64.0.2:8420/tese#q1w2",
            "ws://[REDACTED]/tese#[REDACTED]",
        ),
        (
            "api_key = \"abc123\", senha: x",
            "api_key = \"[REDACTED]\", senha: [REDACTED]",
        ),
        ("a chave sk-proj-abcdefghijkl", "a chave [REDACTED]"),
        (
            "em 127.0.0.1:8420 e [::1]:80",
            "em 127.0.0.1:8420 e [::1]:80",
        ),
        ("de 192.168.0.7:52100", "de [REDACTED]"),
    ] {
        assert_eq!(without_secrets(text), clean);
    }
}
