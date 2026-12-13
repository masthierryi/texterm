use egui::{Context, FontFamily};
fn family(
    definitions: &mut egui::FontDefinitions,
    database: &fontdb::Database,
    family: &str,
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
                let mut fallback = definitions.families[&FontFamily::Monospace].clone();
                fallback.insert(0, family.into());
                definitions.families.insert(named.clone(), fallback);
                named
            } else {
                FontFamily::Monospace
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

pub fn load(ctx: &Context, c: &crate::config::Config) -> (FontFamily, FontFamily) {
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
    let mut defs = egui::FontDefinitions::default();
    let editor = family(&mut defs, &db, &c.editor_font_family);
    let gui = family(&mut defs, &db, &c.ui_font_family);
    register_cheatsheet(&mut defs);
    ctx.set_fonts(defs);
    (editor, gui)
}
