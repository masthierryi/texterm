//! Compares paths and makes sure that one of them stays inside a folder.
//!
//! The idea: the same file has many names (backslash, upper case, `\\?\`, short names,
//! links), and every comparison uses the same key. `confined_path` is the door of
//! everything that comes from outside, from a guest or a document: it refuses `..`, an
//! absolute path and a link that leads out.
//!
//! In: paths as they came. Out: the key, the relative path or a refusal.
use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};
use unicode_normalization::UnicodeNormalization;

/// Removes the `.` and resolves the `..` without going to the disk.
pub fn normalize(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if result.file_name().is_some() => {
                result.pop();
            }
            _ => result.push(part),
        }
    }
    result
}
/// Only to compare. A file name is never made from the key.
pub fn lookup_key(path: &Path) -> io::Result<String> {
    let name = path.to_str().ok_or(io::ErrorKind::InvalidData)?;
    let drive = name.as_bytes().get(1) == Some(&b':')
        && name.starts_with(|c: char| c.is_ascii_alphabetic());
    let mut key = if cfg!(windows) || drive {
        name.replace('\\', "/")
    } else {
        name.to_owned()
    };
    if cfg!(windows) {
        key = key.strip_prefix("//?/").unwrap_or(&key).to_lowercase();
    } else if drive {
        key.get_mut(..1).unwrap().make_ascii_lowercase();
    }
    Ok(key.nfc().collect())
}

/// Physically resolves the sources that exist, with the links. Being inside a folder is
/// decided by the parts of the path, never by an equal beginning of text.
pub fn canonical_source(root: &Path, path: &Path) -> io::Result<PathBuf> {
    let root = root.canonicalize()?;
    let resolved = root.join(path).canonicalize()?;
    if !resolved.starts_with(&root) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(resolved)
}

/// Collaboration never follows links, nor the junctions of Windows. The last part may not
/// exist, but its folder has to.
pub fn confined_path(root: &Path, relative: &Path) -> io::Result<PathBuf> {
    let mut path = root.to_owned();
    let mut parts = relative.components().peekable();
    while let Some(component) = parts.next() {
        let Component::Normal(name) = component else {
            return Err(io::ErrorKind::PermissionDenied.into());
        };
        path.push(name);
        match fs::symlink_metadata(&path) {
            Ok(meta) => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if meta.file_attributes() & 0x400 != 0 {
                        return Err(io::ErrorKind::PermissionDenied.into());
                    }
                }
                if meta.is_symlink() || !(meta.is_dir() || meta.is_file()) {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
            }
            Err(e) if parts.peek().is_none() && e.kind() == io::ErrorKind::NotFound => {
                return Ok(canonical_source(root, path.parent().unwrap())?.join(name));
            }
            Err(e) => return Err(e),
        }
    }
    canonical_source(root, &path)
}

pub fn same_source(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// The path seen from a folder, with `..` where needed.
pub fn relative_to(path: &Path, folder: &Path) -> PathBuf {
    let [path, folder] = [path, folder].map(|p| p.canonicalize().unwrap_or_else(|_| p.to_owned()));
    let shared = path
        .iter()
        .zip(folder.iter())
        .take_while(|(a, b)| a == b)
        .count();
    if shared == 0 {
        return path;
    }
    let up = folder
        .iter()
        .skip(shared)
        .map(|_| std::ffi::OsStr::new(".."));
    up.chain(path.iter().skip(shared)).collect()
}

/// The `C:/Users/JOHNDO~1` form of a folder that exists, if Windows keeps it.
#[cfg(windows)]
pub fn short_path(path: &Path) -> Option<PathBuf> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let long: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut short = vec![0u16; 1024];
    let length = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetShortPathNameW(
            long.as_ptr(),
            short.as_mut_ptr(),
            short.len() as u32,
        )
    } as usize;
    let short = std::ffi::OsString::from_wide(short.get(..length).filter(|s| !s.is_empty())?);
    (!short.to_string_lossy().contains(' ')).then(|| short.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_physical_paths() -> io::Result<()> {
        assert_eq!(
            lookup_key(Path::new(r"D:\a\é"))?,
            lookup_key(Path::new("d:/a/e\u{301}"))?
        );
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("projeto (ã)");
        fs::create_dir_all(root.join("sub"))?;
        let file = root.join("ç e\u{301} (😀).tex");
        fs::write(&file, "test")?;
        let resolved = canonical_source(&root, Path::new("./sub/./../ç e\u{301} (😀).tex"))?;
        assert_eq!(resolved, file.canonicalize()?);
        fs::File::open(&resolved)?;
        assert!(lookup_key(&resolved)?.contains("ç é"));
        fs::write(dir.path().join("outside.tex"), "")?;
        assert_eq!(
            canonical_source(&root, Path::new("../outside.tex"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        Ok(())
    }

    #[test]
    fn links_preserve_containment() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("project");
        fs::create_dir(&root)?;
        let inside = root.join("inside");
        let outside = dir.path().join("outside");
        #[cfg(unix)]
        use std::os::unix::fs::symlink;
        #[cfg(windows)]
        fn symlink(target: &Path, link: &Path) -> io::Result<()> {
            match std::os::windows::fs::symlink_dir(target, link) {
                // An ordinary account of Windows can only create junctions.
                Err(e) if e.raw_os_error() == Some(1314) => {
                    let output = std::process::Command::new("powershell.exe")
                        .args(["-NoProfile", "-NonInteractive", "-Command",
                            "New-Item -ItemType Junction -Path $env:LINK_PATH -Target $env:LINK_TARGET -ErrorAction Stop"])
                        .env("LINK_PATH", link)
                        .env("LINK_TARGET", target)
                        .output()?;
                    if !output.status.success() {
                        return Err(io::Error::other(
                            String::from_utf8_lossy(&output.stderr).into_owned(),
                        ));
                    }
                    Ok(())
                }
                result => result,
            }
        }
        for (target, name) in [(&inside, "ok"), (&outside, "escape")] {
            fs::create_dir(target)?;
            fs::write(target.join("file.tex"), "")?;
            symlink(target, root.join(name).as_path())?;
        }
        assert_eq!(
            canonical_source(&root, Path::new("ok/file.tex"))?,
            inside.join("file.tex").canonicalize()?
        );
        assert_eq!(
            canonical_source(&root, Path::new("escape/file.tex"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        Ok(())
    }
}
