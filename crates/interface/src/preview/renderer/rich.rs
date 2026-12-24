//! O desenho dos blocos maiores: tabelas, figuras, algoritmos, teoremas e listas.
//!
//! Ideia central: cada bloco é uma função que empilha desenhos menores e devolve um
//! desenho, então um bloco cabe dentro de outro sem caso especial. Entra: o bloco e a
//! largura. Sai: `Drawing`, com o tamanho.
use super::*;
use crate::preview::parser::{EquationRow, split_math};

pub(super) fn theorem<'a>(kind: &'a str, s: &'a Strings) -> &'a str {
    let kind = kind.trim_end_matches('*');
    match kind.to_ascii_lowercase().as_str() {
        "abstract" => &s.block_abstract,
        "lemma" => &s.block_lemma,
        "definition" => &s.block_definition,
        "proposition" => &s.block_proposition,
        "corollary" => &s.block_corollary,
        "remark" => &s.block_remark,
        "proof" => &s.block_proof,
        "assumption" => &s.block_assumption,
        "hypothesis" => &s.block_hypothesis,
        "notation" => &s.block_notation,
        "example" => &s.block_example,
        "claim" => &s.block_claim,
        "problem" => &s.block_problem,
        "solution" => &s.block_solution,
        "theorem" => &s.block_theorem,
        // A name that the document declared.
        _ => kind,
    }
}
pub(super) fn numbered(name: &str, n: usize, s: &Strings) -> String {
    s.numbered_name
        .replace("{number}", &n.to_string())
        .replace("{name}", name)
}
pub(super) fn caption(
    name: &str,
    num: Option<usize>,
    caption: &Option<String>,
    s: &Strings,
) -> String {
    let Some(n) = num else {
        return caption.clone().unwrap_or_default();
    };
    if let Some(c) = caption {
        s.numbered_caption
            .replace("{name}", name)
            .replace("{number}", &n.to_string())
            .replace("{caption}", c)
    } else {
        numbered(name, n, s)
    }
}
pub fn reference(
    cmd: &str,
    keys: &str,
    labels: &HashMap<String, LabelTarget>,
    s: &Strings,
) -> String {
    if cmd == "cite" {
        return s.citation_pill.replace("{key}", keys);
    }
    keys.split(',')
        .map(|key| {
            let key = key.trim();
            let target = labels.get(key);
            let num = target.map_or(key, |t| t.number.as_str());
            if cmd == "eqref" {
                return s.equation_pill.replace("{key}", num);
            }
            let Some(target) = target else {
                return key.into();
            };
            if matches!(cmd, "ref" | "vref" | "labelcref" | "subref") {
                return num.into();
            }
            if matches!(cmd, "pageref" | "nameref") {
                return key.into();
            }
            let upper = cmd != "cref";
            let prefix = match &target.kind {
                LabelKind::Equation => {
                    if upper {
                        &s.eq_upper
                    } else {
                        &s.eq_short
                    }
                }
                LabelKind::Figure => {
                    if upper {
                        &s.fig_upper
                    } else {
                        &s.fig_short
                    }
                }
                LabelKind::Section => {
                    if upper {
                        &s.sec_upper
                    } else {
                        &s.sec_short
                    }
                }
                LabelKind::Table => &s.table_name,
                LabelKind::Algorithm => {
                    if upper {
                        &s.algorithm_name
                    } else {
                        &s.alg_short
                    }
                }
                LabelKind::Theorem(name) => theorem(name, s),
            };
            let prefix = if upper {
                prefix.to_owned()
            } else {
                prefix.to_lowercase()
            };
            let value = if target.kind == LabelKind::Equation {
                s.equation_pill.replace("{key}", num)
            } else {
                num.to_owned()
            };
            s.numbered_name
                .replace("{name}", &prefix)
                .replace("{number}", &value)
        })
        .collect::<Vec<_>>()
        .join(&s.ref_separator)
}

fn keyword<'a>(cmd: &str, s: &'a Strings) -> &'a str {
    match cmd {
        "state" => &s.algo_state,
        "return" => &s.algo_return,
        "require" => &s.algo_require,
        "ensure" => &s.algo_ensure,
        "function" => &s.algo_function,
        "endfunction" => &s.algo_endfunction,
        "if" => &s.algo_if,
        "elsif" => &s.algo_elsif,
        "else" => &s.algo_else,
        "endif" => &s.algo_endif,
        "for" => &s.algo_for,
        "endfor" => &s.algo_endfor,
        "while" => &s.algo_while,
        "endwhile" => &s.algo_endwhile,
        "repeat" => &s.algo_repeat,
        "until" => &s.algo_until,
        "procedure" => &s.algo_procedure,
        "endprocedure" => &s.algo_endprocedure,
        "forall" => &s.algo_forall,
        _ => "",
    }
}
fn normalize(latex: &str) -> String {
    let mut text = latex
        .replace(r"\begin{dcases}", r"\begin{cases}")
        .replace(r"\end{dcases}", r"\end{cases}")
        .replace(r"\begin{rcases}", r"\left.\begin{matrix}")
        .replace(r"\end{rcases}", r"\end{matrix}\right\}");
    for name in [
        "align", "align*", "split", "flalign", "flalign*", "gather", "gather*",
    ] {
        text = text
            .replace(&format!(r"\begin{{{name}}}"), r"\begin{aligned}")
            .replace(&format!(r"\end{{{name}}}"), r"\end{aligned}");
    }
    text
}
impl Builder<'_> {
    pub(super) fn equations(
        &mut self,
        env: &str,
        width: f32,
        rows: &[EquationRow],
    ) -> Option<Drawing> {
        let p = self.style.palette;
        let mut d = Drawing::default();
        let mut measured = vec![];
        let mut badge_width = 0f32;
        let mut widths = Vec::<f32>::new();
        let env = env.trim_end_matches('*');
        for row in rows {
            let badge = row.right_number.map(|n| {
                let label = self
                    .style
                    .strings
                    .equation_pill
                    .replace("{key}", &n.to_string());
                let draw = self.plain(&label, p.accent, false);
                badge_width = badge_width.max(draw.size.x + 8.);
                draw
            });
            let latex = match env {
                "cases" | "dcases" | "rcases" => {
                    format!(r"\begin{{{env}}}{}\end{{{env}}}", row.latex)
                }
                "multline" => format!(r"\begin{{gathered}}{}\end{{gathered}}", row.latex),
                _ => row.latex.clone(),
            };
            let source = normalize(&latex);
            let mut cells = vec![];
            let mut above = 0f32;
            let mut below = 0f32;
            for (i, cell) in split_math(&source, true).into_iter().enumerate() {
                if i >= widths.len() {
                    widths.push(0.);
                }
                if cell.trim().is_empty() {
                    cells.push(None);
                    continue;
                }
                let run = self.formula(cell.trim(), true, p.math, Vec2::INFINITY)?;
                widths[i] = widths[i].max(run.drawing.size.x);
                above = above.max(run.baseline);
                below = below.max(run.drawing.size.y - run.baseline);
                cells.push(Some(run));
            }
            measured.push((badge, cells, above, below));
        }
        let gap = 4.;
        let total = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
        let scale = if self.style.wrap {
            ((width - badge_width).max(1.) / total.max(1.)).min(1.)
        } else {
            1.
        };
        for (badge, cells, above, below) in measured {
            let y = d.size.y;
            let h = ((above + below) * scale).max(self.base);
            if let Some(badge) = badge {
                let offset = (h - badge.size.y) * 0.5;
                let right = width.max(total * scale + badge_width) - badge.size.x;
                d.place(badge, right, y + offset);
            }
            let mut x = if self.left(0) {
                0.
            } else {
                ((width - total * scale) * 0.5)
                    .min(width - badge_width - total * scale)
                    .max(0.)
            };
            let baseline = y + (h + (above - below) * scale) * 0.5;
            for (i, cell) in cells.into_iter().enumerate() {
                if let Some(mut run) = cell {
                    let factor = scale;
                    if let Some((_, Part::Math(_, size))) = run.drawing.parts.first_mut() {
                        *size *= factor;
                        run.drawing.size *= factor;
                    }
                    let spare = (widths[i] * scale - run.drawing.size.x).max(0.);
                    let offset = if widths.len() == 1 && self.left(0) {
                        0.
                    } else if widths.len() == 1 {
                        spare * 0.5
                    } else if i % 2 == 0 {
                        spare
                    } else {
                        0.
                    };
                    d.place(run.drawing, x + offset, baseline - run.baseline * factor);
                }
                x += (widths[i] + gap) * scale;
            }
            d.size.y = d.size.y.max(y + h) + gap;
        }
        d.size.y = (d.size.y - gap).max(0.);
        Some(d)
    }
    fn divider(&self, label: &str, width: f32) -> Drawing {
        let p = self.style.palette;
        let mut d = Drawing::default();
        let soft = p.comment.gamma_multiply(self.style.comment_opacity);
        let label = self.plain(label, soft, false);
        let margin = ((width - label.size.x) * 0.5 - 6.).max(0.);
        let y = self.base * 0.5;
        let mut x = 0.;
        while x < margin {
            for start in [x, width - x - 5.] {
                d.shape(Shape::line_segment(
                    [pos2(start, y), pos2(start + 5., y)],
                    (1. / self.ppp, p.border),
                ));
            }
            x += 9.;
        }
        d.centered(label, width);
        d.size.y = self.base;
        d
    }
    fn columns(&mut self, d: &mut Drawing, parts: &[ColumnPart], count: usize, width: f32) {
        for part in parts {
            let child = match part {
                ColumnPart::Line(line) => self.body(line, width),
                ColumnPart::Break(k) => {
                    let label = self
                        .style
                        .strings
                        .multi_break
                        .replace("{column}", &k.to_string())
                        .replace("{count}", &count.to_string());
                    self.divider(&label, width)
                }
            };
            d.place(child, 0., d.size.y);
        }
    }
    pub(super) fn rich_block(&mut self, kind: &Kind, width: f32, meta: &Metadata) -> Drawing {
        let mut d = Drawing::default();
        let s = self.style.strings;
        let p = self.style.palette;
        let px = 1. / self.ppp;
        let inner = (width - 16.).max(1.);
        match kind {
            // Na folha, a quebra é o vão entre duas delas.
            Kind::Divider(Cut::Page) if self.style.is_page => {
                d.size = vec2(width, super::super::sheet::BREAK);
            }
            Kind::Divider(Cut::Rule) => {
                let y = self.base * 0.5;
                let line = [pos2(0., y), pos2(width, y)];
                d.shape(Shape::line_segment(line, (px, p.border)));
                d.size = vec2(width, self.base);
            }
            Kind::Divider(cut) => {
                return self.divider(
                    match cut {
                        Cut::Column => &s.next_column,
                        _ => &s.page_break,
                    },
                    width,
                );
            }
            Kind::Minipages(pages) => {
                for (i, page) in pages.iter().enumerate() {
                    if i > 0 || meta.adjacent {
                        d.place(self.divider(&s.adjacent_column, width), 0., d.size.y);
                    }
                    let mut section = self.plain(
                        &s.mini_header.replace("{width}", &page.width),
                        p.comment,
                        false,
                    );
                    self.columns(&mut section, &page.content, 1, inner);
                    d.place(section.frame(width, 8., p, px), 0., d.size.y);
                }
            }
            Kind::Columns { count, content } => {
                d = self.plain(
                    &s.multi_header.replace("{count}", &count.to_string()),
                    p.accent,
                    false,
                );
                self.columns(&mut d, content, *count, width);
                d.place(self.plain(&s.multi_end, p.accent, false), 0., d.size.y);
            }
            Kind::TableBlock { grid, caption: cap } => {
                let title = caption(&s.table_name, meta.number, cap, s);
                d.aligned(self.body(&inline(&title), width), width, self.left(4));
                d.place(self.block(grid, width, meta, 0.), 0., d.size.y + 4.);
            }
            Kind::Algorithm {
                caption: cap,
                statements,
                ..
            } => {
                d.size.y = 5.;
                let title = caption(&s.algorithm_name, meta.number, cap, s);
                if !title.is_empty() {
                    d.place(
                        self.flow(&inline(&title), width, p.fg, true, false),
                        0.,
                        d.size.y,
                    );
                }
                for line in statements {
                    let x = (line.indent as f32 * self.style.font.size * 1.5).min(width * 0.6);
                    let mut spans = vec![InlineSpan::Styled(
                        "textbf".into(),
                        vec![InlineSpan::Text(format!("{} ", keyword(&line.command, s)))],
                    )];
                    spans.extend_from_slice(&line.body);
                    d.place(self.body(&spans, width - x), x, d.size.y);
                }
                d.size.y += 5.;
                for y in [px, d.size.y - px] {
                    d.shape(Shape::line_segment(
                        [pos2(0., y), pos2(width, y)],
                        (px, p.fg),
                    ));
                }
            }
            Kind::Boxed { quote, title, body } => {
                if let Some(title) = title {
                    d = self.flow(&inline(title), inner, p.accent, true, false);
                }
                d.place(
                    self.body(body, inner),
                    if *quote { 16. } else { 0. },
                    d.size.y,
                );
                if *quote {
                    d.shape(Shape::rect_filled(
                        Rect::from_min_size(pos2(5., 0.), vec2(2. * px, d.size.y)),
                        0.,
                        p.muted,
                    ));
                } else {
                    d = d.frame(width, 8., p, px);
                }
            }
            Kind::BibliographyBlock { title, files } => {
                let title = title.as_ref().map_or_else(
                    || s.references_header.clone(),
                    |t| format!("{}{t}", s.section_prefix),
                );
                d = self.plain(&title, p.accent, true);
                let entries = self
                    .bibliography
                    .entry(files.clone())
                    .or_insert_with(|| bibliography(files, self.style));
                for entry in entries.iter() {
                    let mut job = LayoutJob::default();
                    job.wrap.max_width = width;
                    job.append(entry, 0., TextFormat::simple(self.style.font.clone(), p.fg));
                    let galley = self.ui.painter().layout_job(job);
                    d.shape(Shape::galley(pos2(0., d.size.y), galley.clone(), p.fg));
                    d.size.y += galley.size().y;
                    d.size.x = d.size.x.max(galley.size().x);
                }
            }
            _ => unreachable!("Standard blocks are handled by the main layout pass"),
        }
        d
    }
}

fn bibliography(files: &[String], style: &Style) -> Vec<String> {
    let mut paths = vec![];
    if files.is_empty() {
        paths.extend(
            style
                .files
                .iter()
                .filter(|p| {
                    p.extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("bib"))
                })
                .cloned(),
        );
        if paths.is_empty()
            && let Some(dir) = style.parent.as_deref().or(style.root)
            && let Ok(entries) = std::fs::read_dir(dir)
        {
            paths.extend(entries.flatten().map(|e| e.path()).filter(|p| {
                p.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("bib"))
            }));
            paths.sort();
        }
    } else {
        for file in files {
            let mut path = PathBuf::from(file);
            if path.extension().is_none() {
                path.set_extension("bib");
            }
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("bib"))
            {
                continue;
            }
            if let Some(full) = [style.root, style.parent.as_deref()]
                .into_iter()
                .flatten()
                .map(|base| base.join(&path))
                .find(|p| p.is_file())
                && !paths.contains(&full)
            {
                paths.push(full);
            }
        }
    }
    let mut entries = vec![];
    for path in paths {
        if let Ok(text) = std::fs::read_to_string(path) {
            bib_entries(&text, style.strings, &mut entries);
        }
    }
    entries
}
fn bib_entries(text: &str, s: &Strings, out: &mut Vec<String>) {
    static START: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?im)^\s*@([a-z]+)\s*[\{\(]").unwrap());
    static FIELD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)(?:^|,)\s*(author|title|year|date)\s*=\s*").unwrap());
    let starts: Vec<_> = START.captures_iter(text).collect();
    for (i, c) in starts.iter().enumerate() {
        if matches!(
            c[1].to_ascii_lowercase().as_str(),
            "comment" | "string" | "preamble"
        ) {
            continue;
        }
        let entry = &text[c.get(0).unwrap().end()
            ..starts
                .get(i + 1)
                .map_or(text.len(), |c| c.get(0).unwrap().start())];
        let mut fields = HashMap::new();
        for field in FIELD.captures_iter(entry) {
            let rest = &entry[field.get(0).unwrap().end()..];
            let value = crate::preview::parser::arg(rest)
                .map(|a| a.0)
                .or_else(|| rest.strip_prefix('"')?.split_once('"').map(|a| a.0))
                .unwrap_or_else(|| rest.split([',', '}', ')']).next().unwrap_or(""));
            fields.insert(
                field[1].to_ascii_lowercase(),
                value
                    .replace(['{', '}'], "")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        if fields.is_empty() {
            continue;
        }
        let year = fields
            .get("year")
            .or_else(|| fields.get("date"))
            .and_then(|y| y.split('-').next())
            .unwrap_or("");
        out.push(
            s.bib_entry
                .replace("{number}", &(out.len() + 1).to_string())
                .replace("{author}", fields.get("author").map_or("", String::as_str))
                .replace("{title}", fields.get("title").map_or("", String::as_str))
                .replace("{year}", year),
        );
    }
}

#[test]
fn bibtex_handles_nested_titles_and_dates() {
    let mut entries = vec![];
    bib_entries(
        "@article{a,author={Ada},title={A {Nested} Title},year=2025}\n@book{b,author=\"Alan\",title={Machines},date={1936-01}}",
        &Strings::default(),
        &mut entries,
    );
    assert_eq!(
        entries,
        [
            "[1] Ada — A Nested Title (2025)",
            "[2] Alan — Machines (1936)"
        ]
    );
}
