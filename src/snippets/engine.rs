use crate::{
    config::Config,
    editor::{buffer::DocumentBuffer, clipboard_image, snippets::Tabstops},
    i18n::Strings,
};
use std::{
    io,
    ops::Range,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

// The path precedes the ordinary tabstop session because leaving it commits a file.
pub struct Figure {
    original: DocumentBuffer,
    root: PathBuf,
    pixels: arboard::ImageData<'static>,
    path: Range<usize>,
    width: Range<usize>,
    caption: Option<Range<usize>>,
    label: Option<Range<usize>>,
    end: usize,
    length: usize,
}
impl Figure {
    pub fn insert(
        b: &mut DocumentBuffer,
        root: &Path,
        c: &Config,
        s: &Strings,
        pixels: arboard::ImageData<'static>,
    ) -> Self {
        let original = b.clone();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let stem = format!("img_{stamp}");
        let nl = b.newline();
        let indent = " ".repeat(c.indent_width);
        let mut block = format!(
            "\\begin{{figure}}[{}]{nl}{indent}\\centering{nl}{indent}\\includegraphics[width=",
            c.image_placement
        );
        let start = b.selected().start;
        let field = |block: &mut String, value: &str| {
            let offset = start + block.chars().count();
            block.push_str(value);
            offset..offset + value.chars().count()
        };
        let width = field(&mut block, &c.image_default_width);
        block.push_str(r"\linewidth]{");
        let dir = c.image_default_dir.replace('\\', "/");
        let dir = dir.trim_end_matches('/');
        let name = if dir.is_empty() {
            format!("{stem}.png")
        } else {
            format!("{dir}/{stem}.png")
        };
        let path = field(&mut block, &name);
        block.push('}');
        let caption = c.image_include_caption.then(|| {
            block.push_str(&format!("{nl}{indent}\\caption{{"));
            let range = field(&mut block, &s.figure_caption);
            block.push('}');
            range
        });
        let label = c.image_include_label.then(|| {
            block.push_str(&format!("{nl}{indent}\\label{{fig:"));
            let range = field(&mut block, &stem);
            block.push('}');
            range
        });
        block.push_str(&format!("{nl}\\end{{figure}}"));
        b.replace(b.selected(), &block);
        let end = b.cursor;
        b.move_to(path.end - 4 - stem.len(), false);
        b.move_to(path.end - 4, true);
        Self {
            original,
            root: root.into(),
            pixels,
            path,
            width,
            caption,
            label,
            end,
            length: b.len(),
        }
    }
    pub fn cancel(self, b: &mut DocumentBuffer) {
        *b = self.original;
    }
    pub fn contains(&self, b: &DocumentBuffer) -> bool {
        let r = b.selected();
        r.start >= self.path.start && r.end <= self.path.end
    }
    pub fn select(&self, b: &mut DocumentBuffer) {
        b.move_to(self.path.start, false);
        b.move_to(self.path.end, true);
    }
    pub fn sync(&mut self, b: &mut DocumentBuffer) -> bool {
        let delta = b.len() as isize - self.length as isize;
        let end = self.path.end.saturating_add_signed(delta);
        if end < self.path.start
            || end > b.len()
            || b.selected().start < self.path.start
            || b.selected().end > end
        {
            return false;
        }
        self.path.end = end;
        for span in self.caption.iter_mut().chain(self.label.iter_mut()) {
            span.start = span.start.saturating_add_signed(delta);
            span.end = span.end.saturating_add_signed(delta);
        }
        if let Some(span) = &mut self.label {
            let path = b
                .rope
                .slice(self.path.clone())
                .to_string()
                .replace('\\', "/");
            let stem = Path::new(&path)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy();
            if b.rope.slice(span.clone()) != stem.as_ref() {
                let cursor = (b.cursor, b.selection);
                b.edit(span.clone(), &stem);
                span.end = b.cursor;
                (b.cursor, b.selection) = cursor;
            }
        }
        self.end = self
            .end
            .saturating_add_signed(b.len() as isize - self.length as isize);
        self.length = b.len();
        true
    }
    fn name(&self, b: &DocumentBuffer) -> io::Result<String> {
        let raw = b.rope.slice(self.path.clone()).to_string();
        let mut name = raw.trim().replace('\\', "/");
        if name.is_empty()
            || name.ends_with('/')
            || name
                .rsplit('/')
                .next()
                .is_some_and(|v| matches!(v, "." | ".." | ".png"))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if !name.to_ascii_lowercase().ends_with(".png") {
            name.push_str(".png");
        }
        Ok(name)
    }
    pub fn conflict(&self, b: &DocumentBuffer) -> io::Result<clipboard_image::Conflict> {
        clipboard_image::Conflict::new(&self.root, self.name(b)?)
    }
    pub fn commit(&mut self, b: &mut DocumentBuffer) -> io::Result<Tabstops> {
        self.resolve(b, None, false)
    }
    pub fn resolve(
        &mut self,
        b: &mut DocumentBuffer,
        rename: Option<&str>,
        overwrite: bool,
    ) -> io::Result<Tabstops> {
        let raw = b.rope.slice(self.path.clone()).to_string();
        let mut name = self.name(b)?;
        if let Some(filename) = rename {
            let filename = filename.trim();
            if filename.contains(['\\', '/', ':'])
                || matches!(filename, "" | "." | "..")
                || filename.eq_ignore_ascii_case(".png")
            {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let dir = name.rsplit_once('/').map(|(dir, _)| dir);
            name = dir.map_or_else(|| filename.to_owned(), |dir| format!("{dir}/{filename}"));
            if !name.to_ascii_lowercase().ends_with(".png") {
                name.push_str(".png");
            }
        }
        if let Some(created) = clipboard_image::save(&self.root, &name, &self.pixels, overwrite)? {
            b.track_image(created);
        }
        if name != raw {
            b.edit(self.path.clone(), &name);
            self.sync(b);
        }
        let remaining = self
            .caption
            .iter()
            .chain(self.label.iter())
            .cloned()
            .chain([self.end..self.end])
            .collect();
        Ok(Tabstops::start(b, self.width.clone(), remaining))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::buffer::BufferKind;
    fn pixels() -> arboard::ImageData<'static> {
        arboard::ImageData {
            width: 1,
            height: 1,
            bytes: vec![1, 2, 3, 255].into(),
        }
    }
    #[test]
    fn deferred_image_and_mirrored_fields() {
        let root = tempfile::tempdir().unwrap();
        let mut b = DocumentBuffer::new(None, BufferKind::Tex, "a\r\nb");
        let mut f = Figure::insert(
            &mut b,
            root.path(),
            &Config::default(),
            &Strings::default(),
            pixels(),
        );
        assert!(b.rope.slice(b.selected()).to_string().starts_with("img_"));
        f.select(&mut b);
        b.replace(b.selected(), "figures/plot");
        assert!(f.sync(&mut b));
        assert!(b.rope.to_string().contains(r"\label{fig:plot}"));
        assert!(!root.path().join("figures").exists());
        let mut stops = f.commit(&mut b).unwrap();
        assert_eq!(
            image::open(root.path().join("figures/plot.png"))
                .unwrap()
                .to_rgba8()
                .as_raw(),
            &[1, 2, 3, 255]
        );
        assert_eq!(b.rope.slice(b.selected()), "0.8");
        assert!(
            b.rope
                .to_string()
                .contains(r"width=0.8\linewidth]{figures/plot.png}")
        );
        b.replace(b.selected(), "3cm");
        assert!(stops.advance(&mut b));
        assert_eq!(b.rope.slice(b.selected()), "Caption");
        assert!(stops.advance(&mut b));
        assert_eq!(b.rope.slice(b.selected()), "plot");
        assert!(stops.advance(&mut b));
        assert_eq!(b.rope.slice(b.cursor..), "a\r\nb");
    }
    #[test]
    fn cancel_restores_selection_and_writes_nothing() {
        let root = tempfile::tempdir().unwrap();
        let mut b = DocumentBuffer::new(None, BufferKind::Tex, "original");
        b.move_to(4, true);
        let f = Figure::insert(
            &mut b,
            root.path(),
            &Config::default(),
            &Strings::default(),
            pixels(),
        );
        f.cancel(&mut b);
        assert_eq!(b.rope.slice(b.selected()), "orig");
        assert!(!b.dirty);
        assert_eq!(root.path().read_dir().unwrap().count(), 0);
    }

    fn pending(b: &mut DocumentBuffer, root: &Path) -> Figure {
        let mut f = Figure::insert(b, root, &Config::default(), &Strings::default(), pixels());
        f.select(b);
        b.replace(b.selected(), "images/a.png");
        assert!(f.sync(b));
        f
    }
    #[test]
    fn conflict_rename_tracks_only_new_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir(root.join("images")).unwrap();
        for name in ["a.png", "a_1.png"] {
            std::fs::write(root.join("images").join(name), "original").unwrap();
        }
        let mut b = DocumentBuffer::new(None, BufferKind::Tex, "");
        let mut f = pending(&mut b, root);
        assert_eq!(
            f.commit(&mut b).err().unwrap().kind(),
            io::ErrorKind::AlreadyExists
        );
        let conflict = f.conflict(&b).unwrap();
        assert_eq!(conflict.filename, "a_2.png");
        assert!(f.resolve(&mut b, Some("a_1.png"), false).is_err());
        assert!(f.resolve(&mut b, Some("../unsafe"), false).is_err());
        f.resolve(&mut b, Some(&conflict.filename), false).unwrap();
        assert_eq!(b.rope.slice(b.selected()), "0.8");
        assert!(b.rope.to_string().contains(r"\label{fig:a_2}"));
        assert!(b.rope.to_string().contains("images/a_2.png"));
        assert_eq!(b.session_created_images.len(), 1);
        b.discard_images().unwrap();
        assert!(!root.join("images/a_2.png").exists());
        assert_eq!(
            std::fs::read(root.join("images/a.png")).unwrap(),
            b"original"
        );
        assert_eq!(
            std::fs::read(root.join("images/a_1.png")).unwrap(),
            b"original"
        );
    }
    #[test]
    fn overwrite_is_not_owned_by_the_buffer() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir(root.join("images")).unwrap();
        let path = root.join("images/a.png");
        std::fs::write(&path, "original").unwrap();
        let mut b = DocumentBuffer::new(None, BufferKind::Tex, "");
        let mut f = pending(&mut b, root);
        f.resolve(&mut b, None, true).unwrap();
        assert_eq!(b.rope.slice(b.selected()), "0.8");
        assert!(b.session_created_images.is_empty());
        b.discard_images().unwrap();
        assert_eq!(
            image::open(path).unwrap().to_rgba8().as_raw(),
            &[1, 2, 3, 255]
        );
    }
    #[test]
    fn save_promotes_references_and_removes_undone_images() {
        for keep in [true, false] {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            let mut b = DocumentBuffer::new(None, BufferKind::Tex, "");
            pending(&mut b, root).commit(&mut b).unwrap();
            if !keep {
                b.undo();
                b.undo();
            }
            assert!(b.save_to(root.join("missing/main.tex")).is_err());
            assert_eq!(b.session_created_images.len(), 1);
            b.save_to(root.join("main.tex")).unwrap();
            assert!(b.session_created_images.is_empty());
            b.discard_images().unwrap();
            assert_eq!(root.join("images/a.png").exists(), keep);
        }
    }
}
