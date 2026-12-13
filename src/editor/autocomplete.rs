use super::buffer::{BufferKind, DocumentBuffer};
use egui::{Event, Key};
const COMMANDS: &str = "section subsection subsubsection textbf textit textcolor frac sqrt sum int lim usepackage label ref cite includegraphics begin end documentclass title author date maketitle item chapter paragraph left right times cdot infty partial nabla sin cos tan log exp alpha beta gamma delta epsilon varepsilon zeta eta theta vartheta iota kappa lambda mu nu xi omicron pi varpi rho varrho sigma varsigma tau upsilon phi varphi chi psi omega Gamma Delta Theta Lambda Xi Pi Sigma Upsilon Phi Psi Omega";
const ENVS: &str = "equation equation* align align* gather gather* itemize enumerate tabular figure cases pmatrix bmatrix document table matrix array center";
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
            .rope
            .slice(b.line_range(b.line()).start..b.cursor)
            .to_string();
        let (before, suffix) = line.rsplit_once('\\')?;
        if before.ends_with('\\') || before.replace("\\%", "").contains('%') {
            return None;
        }
        let env = suffix.starts_with("begin{");
        let prefix = suffix.strip_prefix("begin{").unwrap_or(suffix);
        if prefix.is_empty() && !env {
            return None;
        }
        let items: Vec<_> = (if env { ENVS } else { COMMANDS })
            .split_whitespace()
            .filter(|v| v.starts_with(prefix))
            .collect();
        if items.is_empty() {
            return None;
        }
        Some(Self {
            start: b.cursor - prefix.chars().count(),
            end: b.cursor,
            items,
            env,
            index: 0,
        })
    }
    pub fn handle(&mut self, event: &Event, b: &mut DocumentBuffer, width: usize) -> Option<bool> {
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
                self.accept(b, width, self.index);
                return Some(true);
            }
            _ => return None,
        }
        Some(false)
    }
    pub fn accept(&self, b: &mut DocumentBuffer, width: usize, index: usize) {
        let item = self.items[index];
        if self.env {
            let indent: String = b
                .rope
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
            let end = self.end + usize::from(b.rope.get_char(self.end) == Some('}'));
            b.replace(
                self.start..end,
                &format!("{first}{nl}{indent}\\end{{{item}}}"),
            );
            b.move_to(self.start + first.chars().count(), false);
        } else {
            b.replace(self.start..self.end, item);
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
                        crate::ui::widgets::popup_width(
                            ui,
                            &labels.iter().map(String::as_str).collect::<Vec<_>>(),
                        );
                        for (offset, label) in labels.iter().enumerate() {
                            let i = start + offset;
                            if crate::ui::widgets::row(ui, label, "", Some(Some(i == self.index)))
                                .clicked()
                            {
                                chosen = Some(i);
                            }
                        }
                    });
            });
        chosen
    }
}
