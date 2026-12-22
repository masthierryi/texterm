//! One-time copy of data left in the folders of earlier releases.
use crate::files::{
    copy_missing,
    folders::{cache_dir, config_dir, local_dir},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub fn run() -> io::Result<()> {
    migrate(&config_dir(), &local_dir(), &cache_dir(), dirs::home_dir())
}

fn migrate(config: &Path, local: &Path, cache: &Path, home: Option<PathBuf>) -> io::Result<()> {
    let marker = config.join(".migration-v2");
    if marker.try_exists()? {
        return Ok(());
    }
    fs::create_dir_all(config)?;
    copy_missing(&config.with_file_name("termtex"), config)?;
    if let Some(home) = home {
        for name in ["termtex", "texterm"] {
            let source = home.join(".config").join(name);
            if source != config {
                copy_missing(&source, config)?;
            }
        }
    }
    for name in ["chats", "ai_usage.json", "usage.json"] {
        let destination = local.join(name);
        copy_missing(&local.with_file_name("termtex").join(name), &destination)?;
        if local != config {
            copy_missing(&config.join(name), &destination)?;
        }
    }
    let legacy = cache.with_file_name("termtex");
    for source in [
        legacy.join("texterm/history"),
        legacy.join("history"),
        cache.join("texterm/history"),
    ] {
        crate::history::History::migrate_from(&source, &cache.join("history"))?;
    }
    fs::write(marker, [])
}

#[test]
fn migration_merges_legacy_locations_once() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("roaming/texterm");
    let local = root.path().join("local/texterm");
    let home = root.path().join("home");
    for (file, text) in [
        ("roaming/termtex/config.toml", "settings"),
        ("roaming/termtex/existing", "old"),
        ("roaming/termtex/themes.toml", "palette"),
        ("local/termtex/texterm/history/id/manifest.json", "[]"),
        ("home/.config/texterm/recipes.toml", "recipes"),
        ("local/termtex/chats/a/chat_1.json", "chat"),
        ("local/termtex/ai_usage.json", "usage"),
    ] {
        let path = root.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("existing"), "keep").unwrap();
    migrate(&config, &local, &local, Some(home)).unwrap();
    assert_eq!(
        fs::read_to_string(config.join("config.toml")).unwrap(),
        "settings"
    );
    assert_eq!(
        fs::read_to_string(config.join("recipes.toml")).unwrap(),
        "recipes"
    );
    assert_eq!(
        fs::read_to_string(local.join("chats/a/chat_1.json")).unwrap(),
        "chat"
    );
    assert_eq!(
        fs::read_to_string(local.join("ai_usage.json")).unwrap(),
        "usage"
    );
    assert_eq!(fs::read_to_string(config.join("existing")).unwrap(), "keep");
    assert_eq!(
        fs::read_to_string(config.join("themes.toml")).unwrap(),
        "palette"
    );
    assert!(local.join("history/id/manifest.json").exists());
    fs::write(config.join("config.toml"), "updated").unwrap();
    migrate(&config, &local, &local, None).unwrap();
    assert_eq!(
        fs::read_to_string(config.join("config.toml")).unwrap(),
        "updated"
    );
}
