//! Files dropped on the editor, from the project tree or another program.
use super::*;

const PICTURES: &[&str] = &["png", "jpg", "jpeg", "pdf", "eps", "svg"];

fn has_extension(path: &Path, list: &[&str]) -> bool {
    let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
    list.iter().any(|e| extension == *e)
}

/// The LaTeX that uses a file. `path` is relative to the main document.
fn code_for(path: &str, c: &Config, s: &Strings) -> String {
    let file = Path::new(path);
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    if has_extension(file, &["tex"]) {
        return format!("\\input{{{}}}", path.trim_end_matches(".tex"));
    }
    if bibliography(file) {
        return format!("\\addbibresource{{{path}}}");
    }
    if !has_extension(file, PICTURES) {
        return path.to_owned();
    }
    let picture = format!(
        "\\includegraphics[width={}\\linewidth]{{{path}}}",
        c.image_default_width
    );
    if !c.image_drop_figure {
        return picture;
    }
    let indent = " ".repeat(c.indent_width);
    let mut code = format!(
        "\\begin{{figure}}[{}]\n{indent}\\centering\n{indent}{picture}",
        c.image_placement
    );
    if c.image_include_caption {
        code += &format!("\n{indent}\\caption{{{}}}", s.figure_caption);
    }
    if c.image_include_label {
        let label: String = stem
            .chars()
            .map(|c| if c.is_whitespace() { '-' } else { c })
            .collect();
        code += &format!("\n{indent}\\label{{fig:{label}}}");
    }
    code + "\n\\end{figure}"
}

impl Texterm {
    /// Uses the files at a position of the text. Pictures from outside the
    /// project are copied into its image folder.
    pub(super) fn drop_files(&mut self, paths: &[PathBuf], position: usize, ctx: &Context) {
        if let [path] = paths
            && !self.is_in_project(path)
            && (path.is_dir() || crate::project::tex(path))
        {
            if path.is_dir() {
                self.tools.new_project = Some(path.clone());
                self.request(Pending::Folder, ctx);
            } else {
                self.switch_file = Some(path.clone());
                self.request(Pending::Open, ctx);
            }
            return;
        }
        let root = crate::editor::clipboard_image::image_root(self.active(), &self.project);
        let Some(root) = root.filter(|_| self.active().kind == BufferKind::Document) else {
            self.notices = Some(self.strings.need_path.clone());
            return;
        };
        let mut pieces = Vec::new();
        for path in paths.iter().filter(|p| p.is_file()) {
            let used = if self.is_in_project(path) || path.starts_with(&root) {
                Ok(path.clone())
            } else {
                copy_picture(path, &root.join(&self.config.image_default_dir))
            };
            match used {
                Ok(path) => {
                    let short = crate::files::paths::relative_to(&path, &root);
                    let short = short.to_string_lossy().replace('\\', "/");
                    pieces.push(code_for(&short, &self.config, &self.strings));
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

    fn is_in_project(&self, path: &Path) -> bool {
        self.project
            .project_root
            .as_deref()
            .is_some_and(|root| path.starts_with(root))
    }
}

/// Copies under a free name: `mapa.png`, `mapa-2.png`…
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
    let code = |c: &Config| code_for("images/ação 🙂.png", c, &Strings::default());
    assert!(code(&c).contains("\\begin{figure}"));
    c.image_drop_figure = false;
    assert_eq!(
        code(&c),
        "\\includegraphics[width=0.5\\linewidth]{images/ação 🙂.png}"
    );
}

#[test]
fn dropped_files_become_latex() {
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
