//! Other names for the settings, for who does not know how the program calls them.
//!
//! The idea: a table of subjects. On the left, a piece of the name of the setting; on the
//! right, the words that lead to it, in the two languages and without accents. In: what
//! was searched and the name of a setting. Out: whether they are about the same.
use crate::ui::finder::plain;

const SUBJECTS: &[(&[&str], &str)] = &[
    (
        &[
            "column guide",
            "guide column",
            "guide width",
            "guia de coluna",
            "coluna da guia",
            "largura da guia",
        ],
        "line wrap fold ruler margin limit vertical 80 linha quebra dobra regua margem limite",
    ),
    (
        &[
            "word wrap",
            "quebrar linhas",
            "characters per line",
            "caracteres por linha",
        ],
        "fold break long overflow width dobra longa largura continuar",
    ),
    (
        &["line numbers", "numeros de linha"],
        "gutter counter count margin contagem margem lateral",
    ),
    (&["indent", "recuo"], "tab tabs spaces tabulacao espacos"),
    (
        &["font", "fonte"],
        "text letter size typeface zoom letra texto tamanho tipografia",
    ),
    (
        &["theme", "tema"],
        "dark light color colour palette escuro claro cor cores paleta",
    ),
    (
        &["interface style", "estilo da interface"],
        "skin look appearance layout visual aparencia",
    ),
    (
        &["opacity", "opacidade", "transparency", "transparencia"],
        "transparent glass blur see-through vidro transparente desfoque",
    ),
    (
        &[
            "spell check",
            "ortograf",
            "grammar check",
            "gramatic",
            "dictionary",
            "dicionario",
        ],
        "proofread typo mistake language revisao corretor erro idioma",
    ),
    (
        &[
            "auto-save",
            "salvar automaticamente",
            "on pause",
            "ao parar de digitar",
        ],
        "autosave backup automatic gravar automatico",
    ),
    (
        &["language", "idioma"],
        "translation locale english portuguese traducao lingua ingles portugues",
    ),
    (&["cursor"], "caret blink block bar piscar bloco barra"),
    (
        &["scrollbar", "barra de rolagem"],
        "scroll slider rolar rolagem",
    ),
    (
        &["editor mode", "modo do editor"],
        "vim vi modal keys keyboard teclas teclado",
    ),
    (
        &["offline mode", "modo offline"],
        "network internet privacy online rede privacidade",
    ),
    (
        &["inline completion", "sugestoes no texto"],
        "ghost copilot suggestion autocomplete tab ai ia completar",
    ),
    (
        &["recolor", "recolorir", "page colors", "cores da pagina"],
        "dark invert night escuro inverter noturno",
    ),
];

/// `query` is already in lower case and without accents.
pub(super) fn finds(query: &str, label: &str) -> bool {
    let label = plain(label);
    if label.contains(query) {
        return true;
    }
    let mut words = query.split_whitespace().peekable();
    // Two letters would lead everywhere.
    words.peek().is_some()
        && words.all(|word| {
            label.contains(word)
                || word.chars().count() > 2
                    && SUBJECTS.iter().any(|(names, others)| {
                        names.iter().any(|name| label.contains(name))
                            && others.split(' ').any(|other| other.starts_with(word))
                    })
        })
}

#[test]
fn a_setting_is_found_by_its_other_names() {
    for word in ["line", "wrap", "fold", "ruler", "regua", "line wrap"] {
        assert!(finds(word, "Guide Column"), "{word}");
        assert!(finds(word, "Mostrar guia de coluna"), "{word}");
    }
    assert!(finds("numeros", "Números de linha"));
    for (word, label) in [
        ("fo", "Guide Column"),
        ("vim", "Theme"),
        ("line zebra", "Guide Column"),
    ] {
        assert!(!finds(word, label), "{word}");
    }
}

/// A name here that no setting has leads nowhere.
#[test]
fn every_subject_is_about_a_setting() {
    use crate::{config::Config, i18n::Strings, modules::Modules};
    let config = Config {
        modules: Modules::ALL,
        ..Default::default()
    };
    let strings = Strings::default();
    let mut labels = super::labels(&config, &strings);
    // The palette does not list the page of the AI.
    labels.push(strings.ai_inline.clone());
    let labels: Vec<_> = labels.iter().map(|label| plain(label)).collect();
    for (names, _) in SUBJECTS {
        let is_known = |label: &String| names.iter().any(|name| label.contains(name));
        assert!(labels.iter().any(is_known), "{names:?} of {labels:#?}");
    }
}
