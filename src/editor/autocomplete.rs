use super::buffer::{BufferKind, DocumentBuffer};
use super::snippets::Tabstops;
use egui::{Event, Key};
const COMMANDS: &str = "section{} subsection{} subsubsection{} textbf{} textit{} textcolor{}{} texttt{} underline{} emph{} frac{}{} sqrt{} sum int lim usepackage[]{} label{} ref{} eqref{} cite{} citep{} citet{} cref{} Cref{} includegraphics[]{} begin{} end{} documentclass[]{} title{} author{} date{} maketitle item chapter{} paragraph{} caption{} footnote{} href{}{} url{} input{} include{} newcommand{}{} part{} color{} SI{}{} qty{}{} left right times cdot infty partial nabla sin cos tan log exp alpha beta gamma delta epsilon varepsilon zeta eta theta vartheta iota kappa lambda mu nu xi omicron pi varpi rho varrho sigma varsigma tau upsilon phi varphi chi psi omega Gamma Delta Theta Lambda Xi Pi Sigma Upsilon Phi Psi Omega";
const ENVS: &str = "equation equation* align align* gather gather* itemize tabular figure cases pmatrix bmatrix document table matrix array center alignat alignat* flalign flalign* eqnarray eqnarray* multline multline* subequations tikzpicture lstlisting algorithm algorithmic theorem proof minipage tabularx longtable enumerate description";
pub struct Completion {
    start: usize,
    end: usize,
    env: bool,
    items: Vec<&'static str>,
    index: usize,
}
impl Completion {
    pub fn detect(b: &DocumentBuffer) -> Option<Self> {
        if b.kind != BufferKind::Tex || !b.selected().is_empty() {
            return None;
        }
        let line = b
            .rope()
            .slice(b.line_range(b.line()).start..b.cursor)
            .to_string();
        let (before, suffix) = line.rsplit_once('\\')?;
        if before.ends_with('\\') || before.replace("\\%", "").contains('%') {
            return None;
        }
        let environment = suffix.strip_prefix("begin{");
        let env = environment.is_some();
        // Typing '}' moves past the auto-paired brace. Include it in the
        // replacement range, but never in the environment name lookup.
        let fragment = environment.unwrap_or(suffix);
        let closed = environment.and_then(|name| name.strip_suffix('}'));
        let prefix = closed.unwrap_or(fragment);
        if prefix.is_empty() && (!env || closed.is_some()) {
            return None;
        }
        let items: Vec<_> = (if env { ENVS } else { COMMANDS })
            .split_whitespace()
            .filter(|v| {
                v.split(['{', '['])
                    .next()
                    .is_some_and(|name| name.starts_with(prefix))
            })
            .collect();
        if items.is_empty() || closed.is_some() && items.contains(&prefix) {
            return None;
        }
        Some(Self {
            start: b.cursor - fragment.chars().count(),
            end: b.cursor,
            items,
            env,
            index: 0,
        })
    }
    pub fn after_accept(b: &DocumentBuffer, event: &Event) -> Option<Self> {
        if matches!(
            event,
            Event::Key {
                key: Key::Escape,
                ..
            }
        ) {
            return None;
        }
        Self::environment(b)
    }
    pub fn environment(b: &DocumentBuffer) -> Option<Self> {
        Self::detect(b).filter(|c| c.env)
    }
    pub fn handle(
        &mut self,
        event: &Event,
        b: &mut DocumentBuffer,
        width: usize,
        stops: &mut Option<Tabstops>,
    ) -> Option<bool> {
        let Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } = event
        else {
            return None;
        };
        if modifiers.alt || b.cursor != self.end || !b.selected().is_empty() {
            return None;
        }
        let count = self.items.len();
        match (*key, modifiers.ctrl, modifiers.shift) {
            (Key::ArrowDown, false, false) | (Key::N, true, false) => {
                self.index = (self.index + 1) % count
            }
            (Key::ArrowUp, false, false) | (Key::P, true, false) => {
                self.index = (self.index + count - 1) % count
            }
            (Key::Escape, _, _) => return Some(true),
            (Key::Tab | Key::Enter, false, false) => {
                self.accept(b, width, self.index, stops);
                return Some(true);
            }
            _ => return None,
        }
        Some(false)
    }
    pub fn accept(
        &self,
        b: &mut DocumentBuffer,
        width: usize,
        index: usize,
        stops: &mut Option<Tabstops>,
    ) {
        let item = self.items[index];
        if self.env
            && let Some(fields) = stops
                .as_mut()
                .filter(|s| s.mirrors_active(self.start..self.end))
        {
            // The named-environment snippet already owns the body and \end.
            b.replace(self.start..self.end, item);
            if !fields.advance(b) || fields.finished() {
                *stops = None;
            }
            return;
        } else if self.env {
            let indent: String = b
                .rope()
                .line(b.line())
                .chars()
                .take_while(|c| matches!(c, ' ' | '\t'))
                .collect();
            let nl = b.newline();
            let body = if item == "document" {
                "".into()
            } else {
                " ".repeat(width)
            };
            let first = format!("{item}}}{nl}{indent}{body}");
            let paired = b.rope().get_char(self.end - 1) != Some('}')
                && b.rope().get_char(self.end) == Some('}');
            let end = self.end + usize::from(paired);
            b.replace(
                self.start..end,
                &format!("{first}{nl}{indent}\\end{{{item}}}"),
            );
            b.move_to(self.start + first.chars().count(), false);
        } else {
            if let Some(i) = item.find(['{', '[']) {
                let existing = matches!(b.rope().get_char(self.end), Some('{' | '['));
                b.replace(
                    self.start..self.end,
                    if existing { &item[..i] } else { item },
                );
                b.move_to(self.start + i + 1, false);
            } else {
                b.replace(self.start..self.end, item);
            }
        }
        if stops.as_mut().is_some_and(|s| !s.sync(b)) {
            *stops = None;
        }
    }
    pub fn layer() -> egui::LayerId {
        egui::LayerId::new(egui::Order::Foreground, "completion".into())
    }
    pub fn show(
        &self,
        ctx: &egui::Context,
        pos: egui::Pos2,
        p: crate::theme::Palette,
    ) -> Option<usize> {
        let mut chosen = None;
        egui::Area::new(Self::layer().id)
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .fade_in(false)
            .movable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(p.surface)
                    .inner_margin(4)
                    .show(ui, |ui| {
                        let start = self.index.saturating_sub(5);
                        let labels: Vec<_> = self
                            .items
                            .iter()
                            .skip(start)
                            .take(6)
                            .map(|name| {
                                if self.env {
                                    name.to_string()
                                } else {
                                    format!("\\{name}")
                                }
                            })
                            .collect();
                        let font =
                            egui::FontId::monospace(egui::TextStyle::Body.resolve(ui.style()).size);
                        let lines: Vec<_> = labels
                            .into_iter()
                            .map(|label| ui.painter().layout_no_wrap(label, font.clone(), p.fg))
                            .collect();
                        let width = lines.iter().map(|line| line.size().x).fold(0., f32::max) + 12.;
                        ui.spacing_mut().item_spacing.y = 0.;
                        for (offset, line) in lines.into_iter().enumerate() {
                            let i = start + offset;
                            let (rect, response) = ui.allocate_exact_size(
                                egui::vec2(width, line.size().y + 3.),
                                egui::Sense::click(),
                            );
                            if i == self.index || response.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    0.,
                                    p.accent.gamma_multiply(if i == self.index {
                                        0.32
                                    } else {
                                        0.14
                                    }),
                                );
                            }
                            ui.painter()
                                .galley(rect.min + egui::vec2(6., 1.), line, p.fg);
                            if response.clicked() {
                                chosen = Some(i);
                            }
                        }
                    });
            });
        chosen
    }
}

#[test]
fn command_templates_leave_the_cursor_in_the_first_argument() {
    for (input, expected, column) in [
        (r"\beg", r"\begin{}", 7),
        (r"\textc", r"\textcolor{}{}", 11),
        (r"\includegr", r"\includegraphics[]{}", 17),
    ] {
        let mut b = DocumentBuffer::new(None, BufferKind::Tex, input);
        b.move_to(b.len(), false);
        let changes = b.trace_mutations();
        Completion::detect(&b)
            .unwrap()
            .accept(&mut b, 4, 0, &mut None);
        assert_eq!(
            changes.try_recv().unwrap().0,
            super::buffer::MutationOrigin::LocalUser
        );
        assert_eq!(b.rope().to_string(), expected);
        assert_eq!(b.cursor, column);
        assert_eq!(Completion::environment(&b).is_some(), input == r"\beg");
    }
}

#[test]
fn environment_candidates_are_visible_in_local_and_shared_buffers() {
    for style in ["tui", "modern_gui"] {
        for shared in [false, true] {
            let ctx = egui::Context::default();
            let c = crate::config::Config {
                ui_style: style.into(),
                ..Default::default()
            };
            crate::ui::styles::apply(&ctx, &c, egui::FontFamily::Monospace);
            let mut b = DocumentBuffer::new(None, BufferKind::Tex, "ç ã é 😀\r\n\\begin{doc}");
            if shared {
                b.seed_shared_text("secondary").unwrap();
            }
            b.move_to(b.len(), false);
            let menu = Completion::detect(&b).unwrap();
            let render = || {
                ctx.run_ui(Default::default(), |_| {
                    menu.show(&ctx, egui::pos2(40., 40.), crate::theme::palette(&c));
                })
            };
            render().textures_delta.clear();
            let mut out = render();
            out.textures_delta.clear();
            assert!(out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="document" && s.clip_rect.intersects(egui::Rect::from_min_size(t.pos,t.galley.size())))));
            menu.accept(&mut b, 4, 0, &mut None);
            assert_eq!(
                b.rope().to_string(),
                "ç ã é 😀\r\n\\begin{document}\r\n\r\n\\end{document}"
            );
        }
    }
}
