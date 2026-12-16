use egui::{Context, FontFamily};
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
            if let Some(font) = database.query(&query).and_then(|id| {
                database.with_face_data(id, |bytes, index| {
                    let mut data = egui::FontData::from_owned(bytes.to_vec());
                    data.index = index;
                    data
                })
            }) {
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
    {
        let windows = std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
        let fonts = std::path::PathBuf::from(windows).join("Fonts");
        for file in ["cour.ttf", "consola.ttf"] {
            if let Ok(bytes) = std::fs::read(fonts.join(file)) {
                let key = format!("cheatsheet_{file}");
                defs.font_data
                    .insert(key.clone(), egui::FontData::from_owned(bytes).into());
                faces.push(key);
            }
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
        #[cfg(windows)]
        {
            for (var, path) in [
                ("WINDIR", "Fonts"),
                ("LOCALAPPDATA", r"Microsoft\Windows\Fonts"),
            ] {
                if let Some(root) = std::env::var_os(var) {
                    db.load_fonts_dir(std::path::PathBuf::from(root).join(path));
                }
            }
        }
        #[cfg(not(windows))]
        db.load_system_fonts();
        db
    })
}

/// Installed family names, sorted and deduplicated.
pub fn families() -> Vec<String> {
    let mut names: Vec<String> = database()
        .faces()
        .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
        .collect();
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
    if let Some(data) = db.query(&query).and_then(|id| {
        db.with_face_data(id, |bytes, index| {
            let mut data = egui::FontData::from_owned(bytes.to_vec());
            data.index = index;
            data
        })
    }) {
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
        // No explicit choice: the interface style decides (Iosevka / Segoe UI).
        let (name, fallback) = crate::ui::styles::active(c).default_ui_font();
        family_or(&mut defs, db, name, fallback)
    } else {
        family(&mut defs, db, &c.interface_font)
    };
    register_cheatsheet(&mut defs);
    ctx.set_fonts(defs);
    (editor, gui)
}
