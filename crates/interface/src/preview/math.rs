//! Desenha fórmulas de LaTeX, sem TeX.
//!
//! Ideia central: uma fórmula é a mesma até o texto dela mudar. O desenho fica guardado
//! pelo texto, com um limite, e uma tela cheia delas não custa nada para rolar. Uma
//! fórmula errada mostra o código, e não um erro. Entra: a fórmula, a cor e o tamanho.
//! Sai: as formas para a tela.
use egui::{Color32, Pos2, Shape, Vec2, emath::TSTransform};
use latex_rust::{Color, Dim, EguiOptions, MathFont, MathStyle};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Arc, OnceLock},
};

const CAPACITY: usize = 256;
type Key = (u64, u32, [u8; 4], u32);

pub struct Formula {
    pub shapes: Vec<Shape>,
    pub size: Vec2,
    pub baseline: f32,
}

#[derive(Default)]
pub struct MathCache {
    font: OnceLock<Option<MathFont>>,
    entries: HashMap<Key, (u64, Option<Arc<Formula>>)>,
    clock: u64,
}

// Só troca palavras de controle inteiras. Um comando desconhecido não pode esconder um
// argumento malformado nem mudar um comando mais longo com o mesmo começo.
fn parse_formula(source: &str) -> Option<latex_rust::MathNode> {
    static CONTROL: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"(?s)\\(?:[A-Za-z]+|.)?|[{}]").unwrap());
    let mut depth = 0usize;
    let mut latex = String::with_capacity(source.len());
    let mut tail = 0;
    for token in CONTROL.find_iter(source) {
        latex.push_str(&source[tail..token.start()]);
        let cmd = token.as_str();
        match cmd {
            "{" => depth += 1,
            "}" => depth = depth.checked_sub(1)?,
            "\\" => return None,
            _ => {}
        }
        latex.push_str(match cmd {
            r"\bm" => r"\mathbf",
            // Usa o leitor de texto para as palavras em pé, com os espaços entre elas.
            r"\textrm" => r"\text",
            _ => cmd,
        });
        tail = token.end();
    }
    if depth != 0 {
        return None;
    }
    latex.push_str(&source[tail..]);
    loop {
        match latex_rust::parse(&latex) {
            Ok(ast) => return Some(ast),
            Err(
                latex_rust::ParseError::Unknown(cmd) | latex_rust::ParseError::Unsupported(cmd),
            ) => {
                let name = cmd.strip_prefix('\\')?;
                if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphabetic()) {
                    return None;
                }
                // Também serve dentro de um trecho de texto, onde \backslash seria ele mesmo um
                // comando de matemática desconhecido.
                let literal = format!(r"\text{{\textbackslash{{}}{name}}}");
                let replaced = CONTROL.replace_all(&latex, |cap: &regex::Captures<'_>| {
                    if cap[0] == cmd {
                        literal.clone()
                    } else {
                        cap[0].to_owned()
                    }
                });
                if replaced == latex {
                    return None;
                }
                latex = replaced.into_owned();
            }
            Err(_) => return None,
        }
    }
}

impl MathCache {
    pub fn get(
        &mut self,
        latex: &str,
        display: bool,
        size: f32,
        color: Color32,
        ppp: f32,
    ) -> Option<Arc<Formula>> {
        let mut hash = DefaultHasher::new();
        (display, latex).hash(&mut hash);
        let key = (
            hash.finish(),
            size.to_bits(),
            color.to_array(),
            ppp.to_bits(),
        );
        self.clock += 1;
        if let Some((used, formula)) = self.entries.get_mut(&key) {
            *used = self.clock;
            return formula.clone();
        }
        let font = self
            .font
            .get_or_init(|| MathFont::stix_two_math().ok())
            .as_ref()?;
        // Guarda também as falhas, e uma fórmula pela metade é tentada uma vez só.
        let result = std::panic::catch_unwind(|| {
            let ast = parse_formula(latex)?;
            let options = EguiOptions {
                font_size_pt: Dim::from_ieee32_bits(size.to_bits()),
                color: Color::rgb(color.r(), color.g(), color.b()),
                display,
            };
            let style = if display {
                MathStyle::Display
            } else {
                MathStyle::Text
            };
            let tree = latex_rust::layout_with_em_size_pt(&ast, font, style, &options.font_size_pt)
                .ok()?;
            let (mut shapes, mut bounds) =
                latex_rust::shapes(&tree, font, &options, Pos2::ZERO, ppp).ok()?;
            if shapes.is_empty() {
                return None;
            }
            // Inclui o que as letras têm para fora, além do avanço e da profundidade do
            // TeX.
            for shape in &shapes {
                bounds |= shape.visual_bounding_rect();
            }
            if !bounds.is_finite() || !bounds.is_positive() {
                return None;
            }
            let offset = -bounds.min.to_vec2().floor();
            let baseline = f32::from_bits(tree.height.to_ieee32_bits()) * size + offset.y / ppp;
            let transform = TSTransform {
                scaling: 1. / ppp,
                translation: offset / ppp,
            };
            for shape in &mut shapes {
                shape.transform(transform);
            }
            Some(Arc::new(Formula {
                shapes,
                baseline,
                size: (bounds.max.to_vec2().ceil() + offset) / ppp,
            }))
        })
        .ok()
        .flatten();
        if self.entries.len() >= CAPACITY
            && let Some((&oldest, _)) = self.entries.iter().min_by_key(|(_, (stamp, _))| *stamp)
        {
            self.entries.remove(&oldest);
        }
        self.entries.insert(key, (self.clock, result.clone()));
        result
    }
}

#[test]
fn complete_math_preserves_upright_bold_and_literal_commands() {
    let mut cache = MathCache::default();
    let mut render = |s| cache.get(s, false, 16., Color32::WHITE, 1.);
    for broken in [
        r"x+\frac{1}",
        r"x+{",
        r"x}",
        r"x+\",
        r"\bm",
        r"x^{",
        r"\foo+\sqrt{",
    ] {
        assert!(render(broken).is_none(), "{broken}");
    }
    let x = render("x").unwrap();
    for s in [
        r"x\text{ if true }",
        r"x\mathrm{true}",
        r"x\textrm{true}",
        r"x\text{if \custom then}",
        r"x\custom{y}+\customize",
    ] {
        assert!(render(s).unwrap().size.x > x.size.x + 10., "{s}");
    }
    assert_eq!(
        parse_formula(r"\bm{x}").unwrap(),
        parse_formula(r"\mathbf{x}").unwrap()
    );
    assert!(render(r"\bm{x}").is_some());
    assert_eq!(
        parse_formula(r"x+\foo{y}").unwrap(),
        parse_formula(r"x+\text{\textbackslash{}foo}{y}").unwrap()
    );
}

#[test]
fn formula_cache_separates_scale_and_style_and_evicts_least_recently_used() {
    let mut cache = MathCache::default();
    let get = |cache: &mut MathCache, display, scale| {
        cache
            .get(r"\frac{x}{2}", display, 14., Color32::WHITE, scale)
            .unwrap()
    };
    let first = get(&mut cache, false, 1.);
    let high = get(&mut cache, false, 2.);
    assert!((high.size.y - first.size.y).abs() <= 1.);
    assert!(!Arc::ptr_eq(&first, &high));
    assert!(!Arc::ptr_eq(&first, &get(&mut cache, true, 1.)));
    assert!(
        cache
            .get(r"\frac{", false, 14., Color32::WHITE, 1.)
            .is_none()
    );
    for i in 0..CAPACITY - 4 {
        cache.get(&format!("{{{i}"), false, 14., Color32::WHITE, 1.);
    }
    assert!(Arc::ptr_eq(&first, &get(&mut cache, false, 1.)));
    cache.get("x", true, 14., Color32::WHITE, 1.);
    assert_eq!(cache.entries.len(), CAPACITY);
    assert!(Arc::ptr_eq(&first, &get(&mut cache, false, 1.)));
    assert!(!Arc::ptr_eq(&high, &get(&mut cache, false, 2.)));
}
