//! Alguém que nunca leu o manual: aperta tudo, em qualquer ordem.
//!
//! Ideia central: uma sequência sorteada de teclas, cliques, comandos e tamanhos de
//! janela sobre o programa inteiro, sem tela e sem rede. Nada pode derrubá-lo, e
//! depois de cada quadro o cursor está dentro do texto e o que se desfaz volta. O
//! sorteio sai de um número, dito quando algo quebra, então todo erro se repete.
//!
//! `MONKEY=20000 cargo test monkey` faz uma sessão longa; sem isso, uma curta.
use super::*;
use crate::config::PageView;
use crate::editor::keymap::{COMMANDS, Tool};

/// O xorshift de Marsaglia: três linhas, e o bastante para isto.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % sides
    }
    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.roll(items.len())]
    }
}

/// Diz como repetir, se o teste cair no meio.
struct Trail {
    seed: u64,
    step: usize,
    last: Vec<String>,
}

impl Drop for Trail {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("seed {} step {}: {:#?}", self.seed, self.step, self.last);
        }
    }
}

const DOCUMENT: &str = r"\documentclass{article}
\usepackage{amsmath}
\begin{document}
\section{Maré 🌊}\label{sec:mare}
A ação do mar, em \textbf{negrito} e \emph{ênfase}: $\frac{a}{b}$, veja \ref{sec:mare}.
\begin{equation}
  \sum_{i=1}^n x_i^2 = \left( \int_0^1 f(x)\,dx \right)
\end{equation}
\begin{itemize}
  \item um 👩🏽‍🔬 item
  \item outro
\end{itemize}
\newpage
\begin{table}\begin{tabular}{lr} a & 1 \\ ç & 2 \\ \end{tabular}\caption{T}\end{table}
% comentário
\end{document}
";
const MARKDOWN: &str = "# Maré 🌊\n\nTexto **forte** e `código`, $x^2$.\n\n- [ ] tarefa\n- item\n\n| a | b |\n|---|--:|\n| ç | 1 |\n\n```rust\nfn main() {}\n```\n\n\\newpage\n\n> citação\n";
const TYPST: &str = "= Maré 🌊\n\nTexto *forte*, $sum_(i=1)^n x_i$.\n\n#figure(table(columns: 2)[a][ç])\n\n- item\n";

fn action(dice: &mut Dice) -> Option<Action> {
    let action = match dice.roll(10) {
        0 => Action::Sheet(dice.pick(&[PageView::Single, PageView::Beside])),
        1 => {
            Action::Tool(dice.pick(&[Tool::Symbols, Tool::Equation, Tool::Table, Tool::References]))
        }
        2 => Action::SetVim(dice.roll(2) == 0),
        _ => dice.pick(COMMANDS),
    };
    // O que abre uma janela do sistema, fecha o programa ou roda o TeX.
    let is_outside = matches!(
        action,
        Action::Open
            | Action::Folder
            | Action::SaveAs
            | Action::NewProject
            | Action::Quit
            | Action::ForceQuit
            | Action::Compile
            | Action::DraftRun
            | Action::CleanAuxRebuild
            | Action::PasteImage
    );
    (!is_outside).then_some(action)
}

fn events(dice: &mut Dice, size: egui::Vec2) -> Vec<Event> {
    let at = pos2(
        dice.roll(size.x as usize) as f32,
        dice.roll(size.y as usize) as f32,
    );
    let modifiers = dice.pick(&[
        Modifiers::NONE,
        Modifiers::NONE,
        Modifiers::NONE,
        Modifiers::SHIFT,
        Modifiers::CTRL,
        Modifiers::ALT,
        Modifiers::CTRL | Modifiers::SHIFT,
    ]);
    let button = |button, pressed| Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers,
    };
    match dice.roll(12) {
        0..4 => vec![Event::Text(
            dice.pick(&[
                "a", "ç", " ", "\\", "{", "}", "$", "%", "(", ")", "[", "_", "^", "&", "🌊", "ff",
                "sq", "beg", "\\begin{", "\\cite{", "\\ref{", "#", "*", "`", "dd", "u", ":", "/",
                "ff ", "// ", "\"", "'", "@", "=",
            ])
            .into(),
        )],
        4..8 => {
            let key = dice.pick(&[
                Key::ArrowUp,
                Key::ArrowDown,
                Key::ArrowLeft,
                Key::ArrowRight,
                Key::Home,
                Key::End,
                Key::PageUp,
                Key::PageDown,
                Key::Enter,
                Key::Enter,
                Key::Tab,
                Key::Escape,
                Key::Escape,
                Key::Backspace,
                Key::Delete,
                Key::A,
                Key::B,
                Key::D,
                Key::F,
                Key::G,
                Key::H,
                Key::K,
                Key::V,
                Key::X,
                Key::Y,
                Key::Z,
                Key::Z,
                Key::F1,
                Key::F2,
                Key::F3,
                Key::F4,
                Key::F5,
                Key::F9,
                Key::F10,
                Key::F11,
            ]);
            let mut up = pressed(key, modifiers);
            if let Event::Key { pressed, .. } = &mut up {
                *pressed = false;
            }
            vec![pressed(key, modifiers), up]
        }
        8 => vec![
            Event::PointerMoved(at),
            button(PointerButton::Primary, true),
            button(PointerButton::Primary, false),
        ],
        9 => vec![
            Event::PointerMoved(at),
            button(PointerButton::Secondary, true),
            button(PointerButton::Secondary, false),
        ],
        // Aperta aqui e solta onde a próxima rodada cair.
        10 => vec![
            Event::PointerMoved(at),
            button(PointerButton::Primary, dice.roll(2) == 0),
        ],
        _ => vec![
            Event::PointerMoved(at),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: vec2(0., dice.roll(9) as f32 - 4.),
                modifiers,
                phase: egui::TouchPhase::Move,
            },
        ],
    }
}

fn session(seed: u64, steps: usize) {
    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let folder = tempfile::tempdir().unwrap();
    for (name, text) in [
        ("main.tex", DOCUMENT),
        ("notas.md", MARKDOWN),
        ("nota.typ", TYPST),
        ("refs.bib", "@book{knuth,\n  title = {The TeXbook}\n}\n"),
    ] {
        fs::write(folder.path().join(name), text).unwrap();
    }
    let (ctx, mut app) = bare_app(Config {
        ui_style: dice.pick(&["modern", "tui"]).into(),
        offline: true,
        offline_blocks_session: true,
        word_wrap: dice.roll(2) == 0,
        inline_preview: dice.roll(2) == 0,
        ..Default::default()
    });
    app.open_folder(folder.path().to_owned(), false);
    let mut size = vec2(1100., 700.);
    let mut trail = Trail {
        seed,
        step: 0,
        last: Vec::new(),
    };
    for step in 0..steps {
        trail.step = step;
        let mut input = Vec::new();
        if dice.roll(12) == 0
            && let Some(action) = action(&mut dice)
        {
            trail.last.push(format!("{action:?}"));
            app.action(action, &ctx);
        } else {
            if dice.roll(60) == 0 {
                size = dice.pick(&[
                    vec2(360., 240.),
                    vec2(800., 600.),
                    vec2(1100., 700.),
                    vec2(1920., 1000.),
                ]);
            }
            if dice.roll(40) == 0 {
                let name = dice.pick(&["main.tex", "notas.md", "nota.typ", "refs.bib"]);
                trail.last.push(format!("open {name}"));
                app.open_project_file(folder.path().join(name));
            }
            input = events(&mut dice, size);
            trail.last.push(format!("{input:?}"));
        }
        if trail.last.len() > 12 {
            trail.last.remove(0);
        }
        draw(&ctx, &mut app, size, input);
        let buffer = app.active();
        assert!(buffer.cursor <= buffer.len());
        assert!(buffer.selection.is_none_or(|at| at <= buffer.len()));
    }
    // Desfazer tudo e refazer tudo dão os dois textos de antes.
    let buffer = &mut app.buffers[app.active];
    let last = buffer.rope().to_string();
    let mut redos = 0;
    loop {
        let before = buffer.rope().clone();
        buffer.undo();
        if buffer.rope() == &before {
            break;
        }
        redos += 1;
    }
    for _ in 0..redos {
        buffer.redo();
    }
    assert_eq!(buffer.rope().to_string(), last);
}

/// Em um processo à parte: o macaco liga e desliga módulos e troca o tema, e isso vale
/// para o programa inteiro, inclusive para os testes que correm ao lado.
#[test]
fn a_monkey_does_not_break_it() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "app::tests::monkey::the_monkey", "--ignored"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && said.contains("1 passed"),
        "{said}"
    );
}

#[test]
#[ignore = "a_monkey_does_not_break_it runs it"]
fn the_monkey() {
    let number = |name| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let steps = number("MONKEY").unwrap_or(300) as usize;
    match number("MONKEY_SEED") {
        Some(seed) => session(seed, steps),
        None => (1..4).for_each(|seed| session(seed, steps)),
    }
}
