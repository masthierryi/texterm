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
        // Cache failures as well, so partially typed input is tried just once.
        let result = std::panic::catch_unwind(|| {
            let ast = latex_rust::parse(latex).ok()?;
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
            // Include glyph overhangs as well as the TeX advance and depth.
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
