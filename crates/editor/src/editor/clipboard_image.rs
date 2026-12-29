//! Writes in the project the image that is on the clipboard.
//!
//! The idea: the figures folder is the chosen one and never leaves the project, not even
//! through a link; if there is already a file with the name, it asks instead of
//! replacing. In: the pixels of the image. Out: a PNG and its path, for the figure in the
//! text.
use crate::{
    config::Config, editor::buffer::DocumentBuffer, i18n::Strings, snippets::engine::Figure,
};
use image::ImageEncoder;
use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

pub fn image_root(b: &DocumentBuffer, project: &crate::project::Project) -> Option<PathBuf> {
    let workspace = project.project_root.as_deref();
    let Some(path) = b.path.as_deref() else {
        return workspace.map(Path::to_owned);
    };
    let main = if !b.is_latex() {
        crate::project::main_document(path, project.manual_main_tex.as_deref())
    } else if b.dirty {
        crate::project::resolve_source(
            path,
            workspace,
            project.manual_main_tex.as_deref(),
            Some(&b.rope().to_string()),
        )
    } else {
        crate::project::resolve_main_tex(path, workspace, project.manual_main_tex.as_deref())
    };
    main.parent().map(Path::to_owned)
}

pub fn paste(b: &mut DocumentBuffer, root: &Path, c: &Config, s: &Strings) -> io::Result<Figure> {
    let data = arboard::Clipboard::new()
        .map_err(io::Error::other)?
        .get_image()
        .map_err(io::Error::other)?;
    Ok(Figure::insert(b, root, c, s, data))
}
pub struct Conflict {
    pub relative: String,
    pub filename: String,
    pub focus: bool,
}
impl Conflict {
    pub fn new(root: &Path, relative: String) -> io::Result<Self> {
        Self::suggest(root, relative, false)
    }
    pub fn suggest(root: &Path, relative: String, folder: bool) -> io::Result<Self> {
        let path = Path::new(&relative);
        let extension = if folder { None } else { path.extension() };
        let stem = path
            .file_name()
            .filter(|_| folder)
            .or_else(|| path.file_stem())
            .ok_or(io::ErrorKind::InvalidInput)?
            .to_string_lossy();
        for i in 1u64.. {
            let mut filename = format!("{stem}_{i}");
            if let Some(ext) = extension {
                filename.push('.');
                filename.push_str(&ext.to_string_lossy());
            }
            let candidate = root.join(path.with_file_name(&filename));
            if !candidate.try_exists()? && !candidate.is_symlink() {
                return Ok(Self {
                    relative,
                    filename,
                    focus: true,
                });
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }
}
pub enum Decision {
    Rename(String),
    Overwrite,
    Cancel,
}
pub fn save(
    root: &Path,
    name: &str,
    data: &arboard::ImageData<'_>,
    overwrite: bool,
) -> io::Result<Option<PathBuf>> {
    let path = Path::new(name);
    if name.contains([':', '\r', '\n', '{', '}'])
        || path
            .components()
            .any(|v| !matches!(v, Component::Normal(_)))
        || path.file_stem().is_none()
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let root = root.canonicalize()?;
    let _writer = crate::files::writer_lock::ProjectWriter::local(&root.join(path))?;
    let mut dir = root.clone();
    for part in path.parent().unwrap().components() {
        dir.push(part);
        if dir.is_symlink() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if !dir.try_exists()? {
            fs::create_dir(&dir)?;
        }
        if !dir.canonicalize()?.starts_with(&root) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
    }
    let target = dir.join(path.file_name().ok_or(io::ErrorKind::InvalidInput)?);
    if target.is_symlink() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let exists = target.try_exists()?;
    if exists && !target.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if exists && !overwrite {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let mut file = tempfile::NamedTempFile::new_in(&dir)?;
    image::codecs::png::PngEncoder::new(file.as_file_mut())
        .write_image(
            &data.bytes,
            data.width as u32,
            data.height as u32,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(io::Error::other)?;
    if overwrite && exists {
        file.persist(&target).map_err(|e| e.error)?;
        Ok(None)
    } else {
        file.persist_noclobber(&target).map_err(|e| e.error)?;
        Ok(Some(target))
    }
}
