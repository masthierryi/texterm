use egui::{Context, FontFamily, FontId};

/// Fonts that come with the program, so it looks the same everywhere. All
/// are under the SIL Open Font License; the licenses are beside the files.
pub const INTER: &str = "Inter";
pub const PIXEL: &str = "Pixelify Sans";
pub const ROUND: &str = "Nunito";
const SHIPPED: [(&str, &[u8]); 4] = [
    (INTER, include_bytes!("../../data/fonts/Inter-Regular.ttf")),
    (
        PIXEL,
        include_bytes!("../../data/fonts/PixelifySans-Regular.ttf"),
    ),
    (
        ROUND,
        include_bytes!("../../data/fonts/Nunito-SemiBold.ttf"),
    ),
    (
        "JetBrains Mono",
        include_bytes!("../../data/fonts/JetBrainsMono-Regular.ttf"),
    ),
];
const SEMI_BOLD: &[u8] = include_bytes!("../../data/fonts/Inter-SemiBold.ttf");
const STRONG: &str = "ui_strong";

/// The interface font in semi bold, for titles.
pub fn strong(ctx: &Context, size: f32) -> FontId {
    if ctx.data(|d| d.get_temp::<bool>(STRONG.into())).is_some() {
        FontId::new(size, FontFamily::Name(STRONG.into()))
    } else {
        FontId::proportional(size)
    }
}

fn family(
    definitions: &mut egui::FontDefinitions,
    database: &fontdb::Database,
    family: &str,
) -> FontFamily {
    family_or(definitions, database, family, FontFamily::Monospace)
}

/// Registers installed `family`, or returns `fallback` when it is missing.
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
            let shipped = SHIPPED
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(family))
                .map(|(_, bytes)| egui::FontData::from_static(bytes));
            let installed = || {
                database.with_face_data(database.query(&query)?, |bytes, index| {
                    let mut data = egui::FontData::from_owned(bytes.to_vec());
                    data.index = index;
                    data
                })
            };
            if let Some(font) = shipped.or_else(installed) {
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
    // Scanning the font folders is slow; do it once per process.
    static DB: std::sync::OnceLock<fontdb::Database> = std::sync::OnceLock::new();
    DB.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db
    })
}

/// Starts the scan early, so it is over by the time the window needs a font.
pub fn scan_in_background() {
    std::thread::spawn(database);
}

/// Installed family names, sorted and deduplicated.
pub fn families() -> Vec<String> {
    let mut names: Vec<String> = database()
        .faces()
        .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
        .collect();
    names.extend(SHIPPED.map(|(name, _)| name.to_owned()));
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
}

/// A family that renders `name` in its own typeface, or `None` until the face is
/// registered at the start of the next pass.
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
    let shipped = SHIPPED.iter().find(|(shipped, _)| *shipped == name);
    let shipped = shipped.map(|(_, bytes)| egui::FontData::from_static(bytes));
    let installed = db.query(&query).and_then(|id| {
        db.with_face_data(id, |bytes, index| {
            let mut data = egui::FontData::from_owned(bytes.to_vec());
            data.index = index;
            data
        })
    });
    if let Some(data) = shipped.or(installed) {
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
    let gui = if c.interface_font.trim().is_empty() {
        let (name, fallback) = crate::ui::styles::active(c).default_ui_font();
        family_or(&mut defs, db, name, fallback)
    } else {
        family(&mut defs, db, &c.interface_font)
    };
    let mut titles = defs.families.get(&gui).cloned().unwrap_or_default();
    if gui == FontFamily::Name(INTER.into()) {
        let bold = egui::FontData::from_static(SEMI_BOLD);
        defs.font_data.insert(STRONG.into(), bold.into());
        titles.insert(0, STRONG.into());
    }
    defs.families
        .insert(FontFamily::Name(STRONG.into()), titles);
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
    assert_eq!(gui, FontFamily::Name(INTER.into()));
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
