//! What is dropped in the editor: an image, a `.bib`, a file of the project.
//!
//! The idea: what the file is says what to write, and the format of the document says
//! how. An image from outside is copied to the figures folder; one from inside is only
//! cited. In: the files and the place. Out: the code in the place.
use super::*;

const PICTURES: &[&str] = &["png", "jpg", "jpeg", "pdf", "eps", "svg"];

fn has_extension(path: &Path, list: &[&str]) -> bool {
    let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
    list.iter().any(|e| extension == *e)
}

/// The code that uses a file. `path` starts from the main document.
fn code_for(format: Format, path: &str, c: &Config, s: &Strings) -> String {
    use crate::editor::pieces::{figure, include, picture};
    if !has_extension(Path::new(path), PICTURES) {
        return include(format, path).unwrap_or_else(|| path.to_owned());
    }
    match c.image_drop_figure {
        true => figure(format, path, c, s).text,
        false => picture(format, path, c),
    }
}

impl Texterm {
    /// Uses the files at a position of the text. The images from outside are copied to
    /// the figures folder of the project.
    pub(super) fn drop_files(&mut self, paths: &[PathBuf], position: usize, ctx: &Context) {
        if let [path] = paths
            && !self.is_in_project(path)
            && path.is_dir()
        {
            self.tools.new_project = Some(path.clone());
            self.request(Pending::Folder, ctx);
            return;
        }
        // Native drops reach the same editor response over the tree and the text.
        // Keep the insertion path for figures and internal project links.
        let (documents, links): (Vec<_>, Vec<_>) = paths.iter().partition(|p| {
            !self.is_in_project(p)
                && p.is_file()
                && !has_extension(p, PICTURES)
                && !ui::tabs::supported(p)
        });
        if !links.is_empty() {
            self.insert_links(links, position);
        }
        for path in documents {
            self.open_project_file(path.clone());
        }
    }

    fn insert_links(&mut self, paths: Vec<&PathBuf>, position: usize) {
        let root = crate::editor::clipboard_image::image_root(self.active(), &self.project);
        let Some(root) = root.filter(|_| self.active().kind == BufferKind::Document) else {
            self.notices = Some(self.strings.need_path.clone());
            return;
        };
        let format = self.active().format();
        let mut pieces = Vec::new();
        // With the images module sleeping, nothing is copied to the project.
        let copies = self.config.has(Module::Images);
        let is_used = |path: &&PathBuf| path.is_file() && (copies || self.is_in_project(path));
        for path in paths.into_iter().filter(is_used) {
            let used = if self.is_in_project(path) || path.starts_with(&root) {
                Ok(path.clone())
            } else {
                copy_picture(path, &root.join(&self.config.image_default_dir))
            };
            match used {
                Ok(path) => {
                    let short = crate::files::paths::relative_to(&path, &root);
                    let short = short.to_string_lossy().replace('\\', "/");
                    pieces.push(code_for(format, &short, &self.config, &self.strings));
                }
                Err(error) => {
                    self.report(&self.strings.project_error.clone(), &error.to_string());
                    return;
                }
            }
        }
        if pieces.is_empty() {
            return;
        }
        let buffer = &mut self.buffers[self.active];
        buffer.move_to(position.min(buffer.len()), false);
        let text = pieces.join("\n");
        let packages = if text.contains("\\includegraphics") {
            vec!["graphicx"]
        } else {
            Vec::new()
        };
        self.insert(ui::tools::Insertion {
            text,
            packages,
            ..Default::default()
        });
        self.focus_editor = true;
        let _ = self.project.refresh();
    }

    pub(super) fn is_in_project(&self, path: &Path) -> bool {
        self.project
            .project_root
            .as_deref()
            .is_some_and(|root| path.starts_with(root))
    }
}

/// Copies with a free name: `map.png`, `map-2.png`…
fn copy_picture(path: &Path, folder: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    let mut number = 1;
    loop {
        let name = if number == 1 {
            format!("{stem}.{extension}")
        } else {
            format!("{stem}-{number}.{extension}")
        };
        let target = folder.join(name);
        if !target.exists() {
            fs::copy(path, &target)?;
            return Ok(target);
        }
        if fs::read(&target)? == fs::read(path)? {
            return Ok(target);
        }
        number += 1;
    }
}

#[test]
fn a_dropped_picture_can_come_alone() {
    let mut c = Config::default();
    let code = |c: &Config| code_for(Format::Latex, "images/ação 🙂.png", c, &Strings::default());
    assert!(code(&c).contains("\\begin{figure}"));
    c.image_drop_figure = false;
    assert_eq!(
        code(&c),
        "\\includegraphics[width=0.5\\linewidth]{images/ação 🙂.png}"
    );
}

#[test]
fn dropped_files_become_code() {
    let outside = tempfile::tempdir().unwrap();
    let picture = outside.path().join("mapa ção.png");
    fs::write(&picture, b"picture").unwrap();
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    let main = root.join("main.tex");
    fs::write(
        &main,
        "\\documentclass{article}\n\\begin{document}\ninício\n\\end{document}",
    )
    .unwrap();
    fs::create_dir(root.join("caps")).unwrap();
    fs::write(root.join("caps/um.tex"), "Um").unwrap();
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config::default(),
        Strings::default(),
        None,
        false,
    );
    app.open_folder(root.clone(), false);
    app.open_project_file(main);
    let end = |app: &Texterm| {
        let text = app.active().rope().to_string();
        text[..text.find("início").unwrap()].chars().count() + 6
    };
    let at = end(&app);
    app.drop_files(std::slice::from_ref(&picture), at, &ctx);
    let text = app.active().rope().to_string();
    let copied = format!("{}/mapa ção.png", app.config.image_default_dir);
    assert!(
        text.contains(&format!("\\linewidth]{{{copied}}}")),
        "{text}"
    );
    assert!(text.contains("\\label{fig:mapa-ção}") && text.contains("\\usepackage{graphicx}"));
    assert_eq!(fs::read(root.join(&copied)).unwrap(), b"picture");
    fs::write(&picture, b"another").unwrap();
    let at = end(&app);
    app.drop_files(&[picture, root.join("caps/um.tex")], at, &ctx);
    let text = app.active().rope().to_string();
    assert!(text.contains("mapa ção-2.png") && text.contains("\\input{caps/um}"));
}
