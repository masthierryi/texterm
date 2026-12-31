//! Installing, exporting and removing the packages of the folder of the styles.
//!
//! The idea: the file is read once, into memory. What the person sees before accepting is
//! what is written, even if the file changes in the meantime, and the folder of a style
//! only changes when the new one is already whole beside it. In: a ZIP, or the
//! `style.toml` of a folder. Out: a folder in `styles/`, or a ZIP.
use super::{
    super::{dir, named, read_file, refresh},
    Package,
    files::{self, Files},
};
use crate::i18n::{message, tr};
use std::{fs, io, path::Path};

/// A package that was read and accepted by the loader, and is not installed yet.
pub struct Incoming {
    files: Files,
    pub package: Package,
}

impl Incoming {
    pub fn open(path: &Path) -> Result<Self, String> {
        let is_folder = path.file_name().is_some_and(|name| name == "style.toml");
        let files = match path.parent() {
            Some(folder) if is_folder => files::read_folder(folder)?,
            _ => files::open_zip(path)?,
        };
        let package = Package::read(&files)?;
        Ok(Self { files, package })
    }

    pub fn id(&self) -> &'static str {
        self.package.look.id
    }

    /// The version that is installed, which this one replaces.
    pub fn replaces(&self) -> Option<String> {
        let style = named(self.id());
        let is_it = style.id() == self.id() && style.is_package();
        is_it.then(|| {
            style
                .package()
                .map_or_else(String::new, |old| old.version.clone())
        })
    }

    pub fn install(&self) -> Result<(), String> {
        self.install_in(&dir())?;
        refresh();
        Ok(())
    }

    fn install_in(&self, root: &Path) -> Result<(), String> {
        let id = self.id();
        let folder = root.join(id);
        // A style of one file may keep its pictures in a folder with the same name.
        let is_other = folder.exists() && !folder.join("style.toml").is_file();
        if is_other
            || read_file(root, id)
                .is_some_and(|file| file.base_style.is_some_and(|base| base != id))
        {
            return Err(message(
                tr("Another style already uses the name {name}"),
                "name",
                id,
            ));
        }
        replace(root, &folder, &self.files).map_err(|error| error.to_string())
    }
}

fn replace(root: &Path, folder: &Path, files: &Files) -> io::Result<()> {
    fs::create_dir_all(root)?;
    let work = tempfile::Builder::new()
        .prefix(".style-")
        .tempdir_in(root)?;
    let (new, old) = (work.path().join("new"), work.path().join("old"));
    files::write_folder(&new, files)?;
    let is_update = folder.exists();
    if is_update {
        fs::rename(folder, &old)?;
    }
    let moved = fs::rename(&new, folder);
    if moved.is_err() && is_update && fs::rename(&old, folder).is_err() {
        // The only copy of the old one is here: it is not deleted.
        let _ = work.keep();
    }
    moved
}

pub fn export(id: &str, path: &Path) -> Result<(), String> {
    export_in(&dir(), id, path)
}

fn export_in(root: &Path, id: &str, path: &Path) -> Result<(), String> {
    let files = files::read_folder(&root.join(id))?;
    let written = files::zip(&files).and_then(|bytes| {
        crate::files::write_data_file(path, |file| io::Write::write_all(file, &bytes))
    });
    written.map_err(|error| error.to_string())
}

/// Deletes a package. The options of the person stay in `styles/<id>.toml`, for when the
/// style is installed again.
pub fn remove(id: &str) -> Result<(), String> {
    if !super::is_valid_id(id) || !named(id).is_package() {
        return Err(tr("The style is not a package").into());
    }
    fs::remove_dir_all(dir().join(id)).map_err(|error| error.to_string())?;
    refresh();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn incoming(version: &str, extra: &str) -> Incoming {
        let style = format!("format = 1\nid = \"mine\"\nversion = \"{version}\"\n");
        let files = Files::from([
            ("style.toml".to_owned(), style.into_bytes()),
            (extra.to_owned(), b"notes".to_vec()),
        ]);
        let package = Package::read(&files).unwrap();
        Incoming { files, package }
    }

    #[test]
    fn a_package_is_installed_updated_and_exported() {
        let root = tempfile::tempdir().unwrap();
        let styles = root.path().join("styles");
        incoming("1", "old.txt").install_in(&styles).unwrap();
        fs::write(styles.join("mine.toml"), "corner_radius = 3").unwrap();
        incoming("2", "new.txt").install_in(&styles).unwrap();
        // Nothing of the old version stays, and the options of the person do.
        let folder = styles.join("mine");
        assert!(folder.join("new.txt").is_file() && !folder.join("old.txt").exists());
        assert!(styles.join("mine.toml").is_file());
        assert_eq!(fs::read_dir(&styles).unwrap().count(), 2);

        let zip = root.path().join("mine ação.zip");
        export_in(&styles, "mine", &zip).unwrap();
        for path in [zip, folder.join("style.toml")] {
            let again = Incoming::open(&path).unwrap();
            assert_eq!((again.id(), again.package.version.as_str()), ("mine", "2"));
            assert_eq!(again.files.len(), 2);
        }
        assert!(Incoming::open(&root.path().join("gone.zip")).is_err());
    }

    /// `styles/mine.toml` may be a style of the person, with its pictures in `mine/`.
    #[test]
    fn a_package_does_not_take_the_place_of_another_kind_of_style() {
        let root = tempfile::tempdir().unwrap();
        let picture = root.path().join("mine/button.png");
        fs::create_dir(root.path().join("mine")).unwrap();
        fs::write(&picture, "picture").unwrap();
        assert!(incoming("1", "a.txt").install_in(root.path()).is_err());
        assert!(picture.is_file());
        fs::remove_dir_all(root.path().join("mine")).unwrap();
        fs::write(root.path().join("mine.toml"), "base_style = \"code\"").unwrap();
        assert!(incoming("1", "a.txt").install_in(root.path()).is_err());
        assert!(!root.path().join("mine").exists());
    }
}
