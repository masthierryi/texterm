//! The fonts: the ones that come with the program and the ones of the system.
//!
//! The idea: reading the fonts of the system takes time, and that starts together with
//! the program, on another thread; the window opens with the built-in ones. A family that
//! does not exist falls back to the built-in one, without a notice. In: the chosen names.
//! Out: the fonts registered in egui.
use egui::{Context, FontData, FontFamily, FontId};
use std::sync::RwLock;

/// The letter of the interface: the average between Inter and Inter Display, made by fea
/// (`tools/fonte_tela.py`) for a dense screen at size 13.
pub const SCREEN: &str = "Tela";
/// The fonts that come in the program, so that it is equal on every machine. All of them
/// have the SIL OFL license, kept beside the files.
const SHIPPED: [(&str, &[u8]); 2] = [
    (SCREEN, include_bytes!("../../data/fonts/Tela-Normal.otf")),
    (
        "JetBrains Mono",
        include_bytes!("../../data/fonts/JetBrainsMono-Regular.ttf"),
    ),
];
/// The other weights of the letter of the interface. The other fonts have a single
/// weight, and then these names lead to it.
const WEIGHTS: [(&str, &[u8]); 2] = [
    (MEDIUM, include_bytes!("../../data/fonts/Tela-Media.otf")),
    (STRONG, include_bytes!("../../data/fonts/Tela-Forte.otf")),
];
/// The ones of the installed packages of styles.
static OF_PACKAGES: RwLock<Vec<(&str, &[u8])>> = RwLock::new(Vec::new());
const MEDIUM: &str = "ui_medium";
const STRONG: &str = "ui_strong";

/// The letter of buttons and of the chosen item.
pub fn medium(ctx: &Context, size: f32) -> FontId {
    weight(ctx, MEDIUM, size)
}
/// The letter of the titles.
pub fn strong(ctx: &Context, size: f32) -> FontId {
    weight(ctx, STRONG, size)
}
fn weight(ctx: &Context, name: &'static str, size: f32) -> FontId {
    if ctx.data(|d| d.get_temp::<bool>(STRONG.into())).is_some() {
        FontId::new(size, FontFamily::Name(name.into()))
    } else {
        FontId::proportional(size)
    }
}

pub fn set_packages(fonts: Vec<(&'static str, &'static [u8])>) {
    *OF_PACKAGES.write().unwrap() = fonts;
}

/// A font that needs no installation, from the program or from a package.
fn carried(family: &str) -> Option<FontData> {
    let is_it = |name: &str| name.eq_ignore_ascii_case(family);
    if let Some((_, bytes)) = SHIPPED.iter().find(|(name, _)| is_it(name)) {
        return Some(FontData::from_static(bytes));
    }
    let packages = OF_PACKAGES.read().unwrap();
    let (_, bytes) = packages.iter().find(|(name, _)| is_it(name))?;
    // The instructions of a font move its points, and it is not known where to.
    let tweak = egui::FontTweak {
        hinting: Some(false),
        ..Default::default()
    };
    Some(FontData::from_static(bytes).tweak(tweak))
}

fn family(
    definitions: &mut egui::FontDefinitions,
    database: &fontdb::Database,
    family: &str,
) -> FontFamily {
    family_or(definitions, database, family, FontFamily::Monospace)
}

/// Registers the installed `family`, or gives back `fallback` when it does not exist.
fn family_or(
    definitions: &mut egui::FontDefinitions,
    database: &fontdb::Database,
    family: &str,
    fallback: FontFamily,
) -> FontFamily {
    match family.to_ascii_lowercase().as_str() {
        "proportional" => FontFamily::Proportional,
        "monospace" => FontFamily::Monospace,
        _ => {
            let query = fontdb::Query {
                families: &[fontdb::Family::Name(family)],
                ..Default::default()
            };
            let installed = || {
                database.with_face_data(database.query(&query)?, |bytes, index| {
                    let mut data = egui::FontData::from_owned(bytes.to_vec());
                    data.index = index;
                    data
                })
            };
            if let Some(font) = carried(family).or_else(installed) {
                let named = FontFamily::Name(family.into());
                definitions.font_data.insert(family.into(), font.into());
                let mut chain = definitions.families[&fallback].clone();
                chain.insert(0, family.into());
                definitions.families.insert(named.clone(), chain);
                named
            } else {
                fallback
            }
        }
    }
}

pub fn cheatsheet_family() -> FontFamily {
    FontFamily::Name("cheatsheet_mono".into())
}

fn register_cheatsheet(defs: &mut egui::FontDefinitions) {
    let mut faces = Vec::new();
    #[cfg(windows)]
    for name in ["Courier New", "Consolas"] {
        if let FontFamily::Name(key) = family(defs, database(), name) {
            faces.push(key.to_string());
        }
    }
    faces.extend(defs.families[&FontFamily::Monospace].iter().cloned());
    defs.families.insert(cheatsheet_family(), faces);
}

fn database() -> &'static fontdb::Database {
    // Going through the font folders is slow; it is done once for each process.
    static DB: std::sync::OnceLock<fontdb::Database> = std::sync::OnceLock::new();
    DB.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db
    })
}

/// Starts the reading early, to have finished when the window needs a font.
pub fn scan_in_background() {
    std::thread::spawn(database);
}

/// Whether text can be written with a family.
pub fn is_here(name: &str) -> bool {
    families()
        .iter()
        .any(|known| known.eq_ignore_ascii_case(name))
}

/// The names of the installed families, in order and without repetition.
pub fn families() -> Vec<String> {
    let mut names: Vec<String> = database()
        .faces()
        .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
        .collect();
    names.extend(SHIPPED.map(|(name, _)| name.to_owned()));
    let packages = OF_PACKAGES.read().unwrap();
    names.extend(packages.iter().map(|(name, _)| (*name).to_owned()));
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
}

/// A family that draws `name` in its own letter, or `None` until it is registered at the
/// beginning of the next frame.
pub fn preview(ctx: &Context, name: &str) -> Option<FontFamily> {
    let key = format!("preview:{name}");
    let named = FontFamily::Name(key.as_str().into());
    if ctx.fonts(|f| f.definitions().families.contains_key(&named)) {
        return Some(named);
    }
    let query = fontdb::Query {
        families: &[fontdb::Family::Name(name)],
        ..Default::default()
    };
    let db = database();
    let installed = db.query(&query).and_then(|id| {
        db.with_face_data(id, |bytes, index| {
            let mut data = egui::FontData::from_owned(bytes.to_vec());
            data.index = index;
            data
        })
    });
    if let Some(data) = carried(name).or(installed) {
        ctx.add_font(egui::epaint::text::FontInsert::new(
            &key,
            data,
            vec![egui::epaint::text::InsertFontFamily {
                family: named,
                priority: egui::epaint::text::FontPriority::Highest,
            }],
        ));
    }
    None
}

pub fn load(ctx: &Context, c: &crate::config::Config) -> (FontFamily, FontFamily) {
    let db = database();
    let mut defs = egui::FontDefinitions::default();
    let editor = family(&mut defs, db, &c.editor_font_family);
    let (name, fallback) = crate::ui::styles::active(c).default_ui_font();
    let of_style = family_or(&mut defs, db, name, fallback);
    let gui = if c.interface_font.trim().is_empty() {
        of_style
    } else {
        // A font that is not here, as the one of a package, leaves the one of the style.
        family_or(&mut defs, db, &c.interface_font, of_style)
    };
    for (name, bytes) in WEIGHTS {
        let mut chain = defs.families.get(&gui).cloned().unwrap_or_default();
        if gui == FontFamily::Name(SCREEN.into()) {
            let data = egui::FontData::from_static(bytes);
            defs.font_data.insert(name.into(), data.into());
            chain.insert(0, name.into());
        }
        defs.families.insert(FontFamily::Name(name.into()), chain);
    }
    ctx.data_mut(|d| d.insert_temp(STRONG.into(), true));
    register_cheatsheet(&mut defs);
    ctx.set_fonts(defs);
    (editor, gui)
}

#[test]
fn shipped_fonts_need_no_installation() {
    let ctx = Context::default();
    let config = crate::config::Config {
        ui_style: crate::ui::styles::MODERN.into(),
        editor_font_family: "JetBrains Mono".into(),
        ..Default::default()
    };
    let (editor, gui) = load(&ctx, &config);
    assert_eq!(gui, FontFamily::Name(SCREEN.into()));
    assert_eq!(editor, FontFamily::Name("JetBrains Mono".into()));
    let mut out = ctx.run_ui(Default::default(), |ui| {
        let title = strong(ui.ctx(), 14.);
        assert_eq!(title.family, FontFamily::Name(STRONG.into()));
        ui.fonts_mut(|f| {
            for family in [editor.clone(), gui.clone(), title.family.clone()] {
                assert!(f.has_glyphs(&FontId::new(14., family), "Ação ç ã é Ω ≤"));
            }
        });
    });
    out.textures_delta.clear();
}
