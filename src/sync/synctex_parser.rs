//! SyncTeX v1. Page numbers, input tags and source lines stay one-based here.
//! Each tree is a flat arena in wire order. Only boxes can be parents, and
//! forms are references, never recursively cloned into their calling pages.
use flate2::read::GzDecoder;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufRead, BufReader, Read},
    path::{Path, PathBuf},
};

const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_RECORDS: usize = 1_000_000;
const MAX_LINE: u64 = 64 * 1024;
const MAX_DEPTH: usize = 128;
const BP_PER_SP: f64 = 72.0 / (72.27 * 65536.0);

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[derive(Debug)]
pub struct Pair {
    pub pdf: PathBuf,
    pub output_dir: Option<PathBuf>,
    pub synctex: PathBuf,
}

impl Pair {
    /// Like synctex -d, consider both directories and prefer the newest map.
    /// Leave older files alone. Relative build directories are PDF-relative.
    pub fn locate(pdf: &Path, output_dir: Option<&Path>) -> io::Result<Self> {
        let base = pdf.parent().unwrap_or(Path::new("."));
        let name = pdf.file_name().ok_or_else(|| invalid("missing PDF name"))?;
        let output_dir = output_dir.map(|dir| base.join(dir));
        let mut newest = None;
        for dir in std::iter::once(base).chain(output_dir.as_deref()) {
            for ext in ["synctex.gz", "synctex"] {
                let path = dir.join(name).with_extension(ext);
                let metadata = match fs::metadata(&path) {
                    Ok(m) if m.is_file() => m,
                    Ok(_) => continue,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                    Err(e) => return Err(e),
                };
                let time = metadata.modified()?;
                if newest.as_ref().is_none_or(|(t, _)| *t < time) {
                    newest = Some((time, path));
                }
            }
        }
        let (_, synctex) = newest.ok_or(io::ErrorKind::NotFound)?;
        Ok(Self {
            pdf: pdf.into(),
            output_dir,
            synctex,
        })
    }
}

#[derive(Debug, Default)]
pub struct Index {
    /// False for an unfinished stream or an inconsistent trailer. Only closed
    /// sheets are published. A corrupt gzip stream is always an I/O error.
    pub complete: bool,
    pub inputs: BTreeMap<u32, PathBuf>,
    pub pages: BTreeMap<u32, Tree>,
    pub forms: BTreeMap<u32, Tree>,
}

#[derive(Debug, Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
    pub horizontal: Vec<usize>,
    pub vertical: Vec<usize>,
    pub leaves: Vec<usize>,
    pub by_line: BTreeMap<(u32, u32), Vec<usize>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    HBox,
    VBox,
    VoidHBox,
    VoidVBox,
    Rule,
    Kern,
    Glue,
    Math,
    Boundary,
    Form(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source {
    pub tag: u32,
    pub line: u32,
    pub column: Option<u32>,
}

/// PDF points from the top left. y is the recorded reference position.
/// Kerns retain their signed advance and their recorded endpoint.
#[derive(Debug)]
pub struct Node {
    pub kind: Kind,
    pub parent: Option<usize>,
    pub source: Option<Source>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    nesting: usize,
}

impl Index {
    pub fn read(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        if path.extension().is_some_and(|ext| ext == "gz") {
            Self::parse(GzDecoder::new(file))
        } else {
            Self::parse(file)
        }
    }

    /// Read an uncompressed stream, including EOF so gzip CRC/truncation
    /// errors after a perfectly formed postamble still reach the caller.
    pub fn parse(reader: impl Read) -> io::Result<Self> {
        parse_bounded(reader, MAX_BYTES, MAX_RECORDS)
    }
}

fn parse_bounded(reader: impl Read, bytes: u64, records: usize) -> io::Result<Index> {
    let mut reader = BufReader::new(reader.take(bytes + 1));
    let mut state = Parser::default();
    let mut line = String::new();
    let mut total = 0;
    for n in 0.. {
        line.clear();
        let len = reader.by_ref().take(MAX_LINE + 1).read_line(&mut line)? as u64;
        if len == 0 {
            break;
        }
        total += len;
        if total > bytes || len > MAX_LINE || n >= records {
            return Err(invalid("SyncTeX stream limit exceeded"));
        }
        state.record(line.trim_end_matches(['\r', '\n']))?;
    }
    state.index.complete = state.section == Section::Finished;
    state.index.validate_forms()?;
    Ok(state.index)
}

#[derive(Default, PartialEq, Eq)]
enum Section {
    #[default]
    Version,
    Header,
    Content,
    Postamble,
    Counted,
    Finished,
    Incomplete,
}

#[derive(Default)]
struct Parser {
    index: Index,
    section: Section,
    scale: Scale,
    count: usize,
    frames: Vec<Frame>,
}

#[derive(Default)]
struct Frame {
    id: u32,
    tree: Tree,
    boxes: Vec<usize>,
    last_y: Option<i32>,
}

fn number<T: std::str::FromStr>(s: &str) -> io::Result<T> {
    s.trim()
        .parse()
        .map_err(|_| invalid("invalid SyncTeX number"))
}

fn positive(s: &str) -> io::Result<u32> {
    match number(s)? {
        0 => Err(invalid("zero SyncTeX identifier or line")),
        n => Ok(n),
    }
}

fn split(s: &str, delimiter: char) -> io::Result<(&str, &str)> {
    s.split_once(delimiter)
        .ok_or_else(|| invalid("missing SyncTeX field"))
}

impl Parser {
    fn record(&mut self, line: &str) -> io::Result<()> {
        use Section::*;
        if line.is_empty() {
            return Ok(());
        }
        if matches!(self.section, Header | Content)
            && let Some(input) = line.strip_prefix("Input:")
        {
            let (tag, name) = split(input, ':')?;
            let name = name.trim_matches('"');
            if name.is_empty()
                || name.contains('\0')
                || self
                    .index
                    .inputs
                    .insert(positive(tag)?, PathBuf::from(name))
                    .is_some()
            {
                return Err(invalid("invalid or duplicate SyncTeX input"));
            }
            return Ok(());
        }
        match self.section {
            Version if line == "SyncTeX Version:1" => self.section = Header,
            Version => return Err(invalid("expected SyncTeX version 1")),
            Header if line == "Content:" => self.section = Content,
            Header => self.scale.header(line)?,
            Content if line == "Postamble:" => {
                self.section = if self.frames.is_empty() {
                    Postamble
                } else {
                    Incomplete
                };
            }
            Content => self.content(line)?,
            Postamble => {
                self.section = if line
                    .strip_prefix("Count:")
                    .and_then(|s| s.trim().parse().ok())
                    == Some(self.count)
                {
                    Counted
                } else {
                    Incomplete
                };
            }
            Counted if line == "Post scriptum:" => self.section = Finished,
            Counted if line.starts_with('!') => {
                number::<u64>(line.trim_start_matches('!'))?;
            }
            Counted | Finished => self.section = Incomplete,
            Incomplete => {}
        }
        Ok(())
    }

    fn content(&mut self, line: &str) -> io::Result<()> {
        let mut chars = line.chars();
        let kind = chars.next().ok_or_else(|| invalid("empty record"))?;
        let rest = chars.as_str();
        // TeX counts anchors and delimiters, but not x boundary records.
        if kind != 'x' {
            self.count += 1;
        }
        match kind {
            '!' => {
                number::<u64>(rest)?;
            }
            '{' | '<' => {
                if (kind == '{') != self.frames.is_empty() || self.frames.len() >= MAX_DEPTH {
                    return Err(invalid("invalid sheet/form nesting"));
                }
                self.frames.push(Frame {
                    id: positive(rest)?,
                    ..Frame::default()
                });
            }
            '}' | '>' => {
                let frame = self
                    .frames
                    .pop()
                    .ok_or_else(|| invalid("missing sheet/form"))?;
                let sheet = self.frames.is_empty();
                if sheet != (kind == '}')
                    || !frame.boxes.is_empty()
                    || (sheet && positive(rest)? != frame.id)
                    || (!sheet && !rest.is_empty())
                {
                    return Err(invalid("mismatched sheet/form"));
                }
                let trees = if sheet {
                    &mut self.index.pages
                } else {
                    &mut self.index.forms
                };
                if trees.insert(frame.id, frame.tree).is_some() {
                    return Err(invalid("duplicate sheet/form"));
                }
            }
            _ => {
                let frame = self
                    .frames
                    .last_mut()
                    .ok_or_else(|| invalid("node outside sheet"))?;
                frame.record(kind, rest, &self.scale, &self.index.inputs)?;
            }
        }
        Ok(())
    }
}

struct Scale {
    unit: f64,
    magnification: f64,
    x: f64,
    y: f64,
}

impl Default for Scale {
    fn default() -> Self {
        Self {
            unit: BP_PER_SP,
            magnification: 1.,
            x: 0.,
            y: 0.,
        }
    }
}

impl Scale {
    fn header(&mut self, line: &str) -> io::Result<()> {
        let (key, value) = split(line, ':')?;
        match key {
            "Unit" => self.unit = f64::from(positive(value)?) * BP_PER_SP,
            "Magnification" => self.magnification = f64::from(positive(value)?) / 1000.,
            "X Offset" => self.x = f64::from(number::<i32>(value)?),
            "Y Offset" => self.y = f64::from(number::<i32>(value)?),
            "Output" => {}
            _ => return Err(invalid("unknown SyncTeX header")),
        }
        Ok(())
    }
}

impl Frame {
    fn record(
        &mut self,
        code: char,
        rest: &str,
        scale: &Scale,
        inputs: &BTreeMap<u32, PathBuf>,
    ) -> io::Result<()> {
        use Kind::*;
        if matches!(code, ')' | ']') {
            let id = self
                .boxes
                .pop()
                .ok_or_else(|| invalid("unmatched box end"))?;
            let expected = if code == ')' { HBox } else { VBox };
            if self.tree.nodes[id].kind != expected || !rest.is_empty() {
                return Err(invalid("mismatched box end"));
            }
            return Ok(());
        }
        let (link, position) = split(rest, ':')?;
        let kind = match code {
            '(' => HBox,
            '[' => VBox,
            'h' => VoidHBox,
            'v' => VoidVBox,
            'k' => Kern,
            'r' => Rule,
            'g' => Glue,
            '$' => Math,
            'x' => Boundary,
            'f' => Form(positive(link)?),
            _ => return Err(invalid("unknown SyncTeX node")),
        };
        // Never infer a leaf's link from its box, its predecessor or the
        // nearest glyph. Even a right skip can carry the next line's tag.
        let source = if matches!(kind, Form(_)) {
            None
        } else {
            let (tag, location) = split(link, ',')?;
            let tag = positive(tag)?;
            if !inputs.contains_key(&tag) {
                return Err(invalid("unknown SyncTeX input tag"));
            }
            let (line, column) = match location.split_once(',') {
                Some((line, column)) => (line, Some(number(column)?)),
                None => (location, None),
            };
            Some(Source {
                tag,
                line: positive(line)?,
                column,
            })
        };
        let (pos, size) = position.split_once(':').unwrap_or((position, ""));
        let (x, y) = split(pos, ',')?;
        let x = number::<i32>(x)?;
        let y = if y == "=" {
            self.last_y
                .ok_or_else(|| invalid("missing previous ordinate"))?
        } else {
            number::<i32>(y)?
        };
        self.last_y = Some(y);
        let (w, h, d): (i32, i32, i32) = match kind {
            HBox | VBox | VoidHBox | VoidVBox | Rule => {
                let (w, hd) = split(size, ',')?;
                let (h, d) = split(hd, ',')?;
                (number(w)?, number(h)?, number(d)?)
            }
            Kern => (number(size)?, 0, 0),
            _ if size.is_empty() => (0, 0, 0),
            _ => return Err(invalid("unexpected node dimensions")),
        };
        let factor = scale.unit * scale.magnification;
        let node = Node {
            kind,
            source,
            parent: self.boxes.last().copied(),
            x: f64::from(x) * factor + scale.x * scale.unit,
            y: f64::from(y) * factor + scale.y * scale.unit,
            width: f64::from(w) * factor,
            height: f64::from(h) * factor,
            depth: f64::from(d) * factor,
            nesting: self.boxes.len() + 1,
        };
        let id = self.tree.insert(node)?;
        if matches!(kind, HBox | VBox) {
            self.boxes.push(id);
        }
        Ok(())
    }
}

impl Tree {
    fn insert(&mut self, node: Node) -> io::Result<usize> {
        let id = self.nodes.len();
        // The wire format has implicit parents. Requiring an already
        // inserted box makes forward references and cycles impossible.
        match node.parent {
            Some(p)
                if self
                    .nodes
                    .get(p)
                    .is_some_and(|n| matches!(n.kind, Kind::HBox | Kind::VBox)) => {}
            None if matches!(node.kind, Kind::HBox | Kind::VBox) => {}
            _ => return Err(invalid("null or invalid box parent")),
        }
        if node.nesting > MAX_DEPTH {
            return Err(invalid("SyncTeX nesting limit exceeded"));
        }
        match node.kind {
            Kind::HBox => self.horizontal.push(id),
            Kind::VBox => self.vertical.push(id),
            _ => self.leaves.push(id),
        }
        if let Some(s) = node.source {
            self.by_line.entry((s.tag, s.line)).or_default().push(id);
        }
        self.nodes.push(node);
        Ok(id)
    }
}

impl Index {
    fn validate_forms(&self) -> io::Result<()> {
        let mut heights = BTreeMap::new();
        for &id in self.forms.keys() {
            self.form_height(id, 0, &mut heights)?;
        }
        for page in self.pages.values() {
            for node in &page.nodes {
                if let Kind::Form(id) = node.kind {
                    self.form_height(id, node.nesting, &mut heights)?;
                }
            }
        }
        Ok(())
    }

    // None marks an active path. Cache completed heights so shared forms
    // cannot amplify the work, including when reached via a deeper path.
    fn form_height(
        &self,
        id: u32,
        base: usize,
        heights: &mut BTreeMap<u32, Option<usize>>,
    ) -> io::Result<usize> {
        if base >= MAX_DEPTH {
            return Err(invalid("form depth exceeded"));
        }
        let height = match heights.get(&id) {
            Some(None) => return Err(invalid("cyclic form reference")),
            Some(Some(h)) => *h,
            None => {
                let form = self.forms.get(&id).ok_or_else(|| invalid("missing form"))?;
                heights.insert(id, None);
                let mut height = 0;
                for node in &form.nodes {
                    let child = if let Kind::Form(target) = node.kind {
                        self.form_height(target, base + node.nesting, heights)?
                    } else {
                        0
                    };
                    height = height.max(node.nesting + child);
                }
                heights.insert(id, Some(height));
                height
            }
        };
        if base + height > MAX_DEPTH {
            return Err(invalid("form depth exceeded"));
        }
        Ok(height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use std::{io::Write, process::Command};

    const HEADER: &str = "SyncTeX Version:1\nInput:1:C:/ç ã é 🙂/main.tex\nInput:2:sub.tex\n\
        Output:pdf\nMagnification:1000\nUnit:1\nX Offset:0\nY Offset:0\nContent:\n";
    const BODY: &str = "!20\n{1\n[1,9:0,0:10,20,30\n(1,9:0,65536:100,40,8\n\
        x1,1,3:10,=\ng2,1:12,=\nk2,2:99,=:87\ng1,9:99,=\n)\n]\n!25\n}1\n!8\n";
    const END: &str = "Postamble:\nCount:12\n!25\nPost scriptum:\n";

    fn sample() -> String {
        format!("{HEADER}{BODY}{END}")
    }

    fn gzip(bytes: &[u8]) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn input_boundary_and_trailing_glue_keep_their_own_links() {
        let index = Index::parse(sample().as_bytes()).unwrap();
        assert!(index.complete);
        assert_eq!(index.inputs[&1], Path::new("C:/ç ã é 🙂/main.tex"));
        let page = &index.pages[&1];
        assert_eq!(page.vertical, [0]);
        assert_eq!(page.horizontal, [1]);
        assert_eq!(page.leaves, [2, 3, 4, 5]);
        assert_eq!(page.by_line[&(1, 1)], [2]);
        assert_eq!(page.by_line[&(2, 1)], [3]);
        assert_eq!(page.by_line[&(2, 2)], [4]);
        assert_eq!(page.by_line[&(1, 9)], [0, 1, 5]);
        assert_eq!(page.nodes[2].source.unwrap().column, Some(3));
        assert_eq!(page.nodes[1].parent, Some(0));
        for &i in &page.leaves {
            assert_eq!(page.nodes[i].parent, Some(1));
            assert!((page.nodes[i].y - 72. / 72.27).abs() < 1e-10);
        }
        assert_eq!(page.nodes[4].kind, Kind::Kern);
        assert_eq!(page.nodes[5].kind, Kind::Glue);
        assert_eq!(page.nodes[4].x, page.nodes[5].x);
        for bad in ["Input:1:other.tex", "Input:0:other.tex"] {
            assert!(Index::parse(sample().replace("Input:2:sub.tex", bad).as_bytes()).is_err());
        }
        for bad in ["g3,1", "g1,0", "g0,1"] {
            assert!(Index::parse(sample().replace("g2,1", bad).as_bytes()).is_err());
        }
    }

    #[test]
    fn scaled_points_offsets_and_signed_dimensions() {
        let text = sample()
            .replace("Unit:1", "Unit:2")
            .replace("Magnification:1000", "Magnification:1500")
            .replace("X Offset:0", "X Offset:65536")
            .replace(":87\n", ":-65536\n");
        let index = Index::parse(text.as_bytes()).unwrap();
        let kern = &index.pages[&1].nodes[4];
        assert!((kern.x - (2. + 297. / 65536.) * 72. / 72.27).abs() < 1e-10);
        assert!((kern.y - 3. * 72. / 72.27).abs() < 1e-10);
        assert_eq!(kern.y, -kern.width);
    }

    #[test]
    fn missing_or_inconsistent_postamble_is_incomplete() {
        for tail in [
            "",
            "Postamble:\n",
            "Postamble:\nCount:12\n",
            "Postamble:\nCount:11\nPost scriptum:\n",
            "Postamble:\nCount:abc\nPost scriptum:\n",
        ] {
            let index = Index::parse(format!("{HEADER}{BODY}{tail}").as_bytes()).unwrap();
            assert!(!index.complete);
            assert_eq!(index.pages.len(), 1);
        }
        let open = Index::parse(format!("{HEADER}{{1\n{END}").as_bytes()).unwrap();
        assert!(!open.complete && open.pages.is_empty());
    }

    #[test]
    fn pairing_plain_gzip_and_truncated_trailer() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let pdf = dir.path().join("draft.v1.pdf");
        let build = dir.path().join("out");
        fs::create_dir(&build)?;
        let map = build.join("draft.v1.synctex.gz");
        let bytes = gzip(sample().as_bytes());
        fs::write(&map, &bytes)?;
        let pair = Pair::locate(&pdf, Some(Path::new("out")))?;
        assert_eq!(pair.pdf, pdf);
        assert_eq!(pair.output_dir, Some(build));
        assert_eq!(pair.synctex, map);
        assert!(Index::read(&pair.synctex)?.complete);
        for cut in [0, 1, 10, bytes.len() / 2, bytes.len() - 8, bytes.len() - 1] {
            fs::write(&map, &bytes[..cut])?;
            assert!(Index::read(&map).is_err(), "accepted {cut} gzip bytes");
        }
        fs::write(pdf.with_extension("synctex"), sample())?;
        assert!(Index::read(&Pair::locate(&pdf, None)?.synctex)?.complete);
        Ok(())
    }

    #[test]
    fn bounded_even_for_gzip_and_unterminated_records() {
        let text = sample();
        let len = text.len() as u64;
        let records = text.lines().count();
        let compressed = gzip(text.as_bytes());
        let decode = || GzDecoder::new(compressed.as_slice());
        assert!(parse_bounded(decode(), len, records).unwrap().complete);
        assert!(parse_bounded(decode(), len - 1, records).is_err());
        assert!(parse_bounded(decode(), len, records - 1).is_err());
        let huge = format!(
            "SyncTeX Version:1\nInput:1:{}",
            "a".repeat(MAX_LINE as usize)
        );
        assert!(Index::parse(huge.as_bytes()).is_err());
    }

    fn sheet(content: &str) -> io::Result<Index> {
        Index::parse(format!("{HEADER}{{1\n{content}}}1\n").as_bytes())
    }

    #[test]
    fn rejects_null_and_cyclic_box_parents() {
        assert!(sheet("g1,1:0,0\n").is_err());
        assert!(sheet("(1,1:0,0:1,2,3\n]\n").is_err());
        let mut tree = sheet("(1,1:0,0:1,2,3\n)\n")
            .unwrap()
            .pages
            .remove(&1)
            .unwrap();
        let mut node = tree.nodes.pop().unwrap();
        node.parent = Some(0);
        assert!(Tree::default().insert(node).is_err());
    }

    #[test]
    fn form_graph_rejects_cycles_dangling_links_and_excess_depth() {
        let reference = |id| format!("(1,1:0,0:1,1,0\nf{id}:1,2\n)\n");
        let form = |id, target| format!("<{id}\n{}>\n", reference(target));
        assert!(sheet(&reference(1)).is_err());
        assert!(sheet(&form(1, 1)).is_err());
        assert!(sheet(&(form(1, 2) + &form(2, 1))).is_err());
        let end = "<1\n(1,1:0,0:1,1,0\n)\n>\n";
        assert!(sheet(&(reference(1) + end)).is_ok());
        let chain: String = (2..=MAX_DEPTH).map(|id| form(id, id - 1)).collect();
        assert!(sheet(&(chain + end)).is_err());
        let nested = |n| "(1,1:0,0:1,1,0\n".repeat(n) + &")\n".repeat(n);
        assert!(sheet(&nested(MAX_DEPTH)).is_ok());
        assert!(sheet(&nested(MAX_DEPTH + 1)).is_err());
    }

    #[test]
    fn deterministic_truncation_and_mutation_never_panic() {
        let text = sample().into_bytes();
        for i in 0..text.len() {
            let _ = Index::parse(&text[..i]);
            for b in [0, 255, b'\n', b':', b'0', b'(', b'>'] {
                let mut bytes = text.clone();
                bytes[i] = b;
                let _ = Index::parse(bytes.as_slice());
            }
        }
        let mut compressed = gzip(&text);
        for i in 0..compressed.len() {
            compressed[i] ^= 1;
            let _ = Index::parse(GzDecoder::new(compressed.as_slice()));
            compressed[i] ^= 1;
        }
    }

    fn run(cmd: &mut Command) -> String {
        let result = cmd.output().unwrap();
        let stdout = String::from_utf8_lossy(&result.stdout);
        assert!(
            result.status.success(),
            "{cmd:?}\n{stdout}\n{}",
            String::from_utf8_lossy(&result.stderr)
        );
        stdout.into_owned()
    }

    fn cli(dir: &Path, args: &[&str]) -> String {
        run(Command::new("synctex")
            .current_dir(dir)
            .env_remove("SYNCTEX_VIEWER")
            .env_remove("SYNCTEX_EDITOR")
            .args(args)
            .args(["-d", "out"]))
    }

    fn field<'a>(record: &'a str, key: &str) -> &'a str {
        record
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .unwrap()
            .trim()
    }

    fn tag(index: &Index, dir: &Path, input: &str) -> u32 {
        let path = dir.join(input).canonicalize().unwrap();
        *index
            .inputs
            .iter()
            .find(|(_, name)| dir.join(name).canonicalize().ok().as_ref() == Some(&path))
            .unwrap()
            .0
    }

    fn compare(dir: &Path, index: &Index, pdf: &str, input: &str, line: u32, edit_x: f64) {
        let key = (tag(index, dir, input), line);
        let view = cli(
            dir,
            &["view", "-i", &format!("{line}:0:{input}"), "-o", pdf],
        );
        let mut results = view.split("Output:").skip(1).peekable();
        let first = *results
            .peek()
            .unwrap_or_else(|| panic!("no view for {key:?}: {view}"));
        let page_num = |s: &str| field(s, "Page:").parse::<u32>().unwrap();
        let bp = |s: &str, k| field(s, k).parse::<f64>().unwrap();
        let close = |a: f64, b: f64| (a - b).abs() < 0.01;
        for hit in results {
            let page = &index.pages[&page_num(hit)];
            assert!(
                page.by_line[&key].iter().any(|&id| {
                    let n = &page.nodes[id];
                    let Some(parent) = n.parent else { return false };
                    let b = &page.nodes[parent];
                    b.kind == Kind::HBox
                        && close(n.x, bp(hit, "x:"))
                        && close(n.y, bp(hit, "y:"))
                        && close(b.x, bp(hit, "h:"))
                        && close(b.y + b.depth, bp(hit, "v:"))
                        && close(b.width, bp(hit, "W:"))
                        && close(b.height + b.depth, bp(hit, "H:"))
                }),
                "view mismatch {input}:{line} {hit}"
            );
        }

        // Probe inside words, away from the shared endpoint of adjacent
        // runs. Some engines also return a second link on the same row.
        let number = page_num(first);
        let y = bp(first, "y:");
        let edit = cli(
            dir,
            &["edit", "-o", &format!("{number}:{edit_x}:{y}:{pdf}")],
        );
        let page = &index.pages[&number];
        let mut matched = false;
        for hit in edit.split("Output:").skip(1) {
            let source = (
                tag(index, dir, field(hit, "Input:")),
                field(hit, "Line:").parse().unwrap(),
            );
            assert!(
                page.by_line[&source]
                    .iter()
                    .any(|&i| close(page.nodes[i].y, y)),
                "edit mismatch {hit}"
            );
            matched |= source == key;
        }
        assert!(matched, "edit mismatch {input}:{line} {edit}");
    }

    fn differential(engine: &str) -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/synctex_v2/dev");
        fs::create_dir(dir.join("out"))?;
        for name in ["main.tex", "sec_sync_sub.tex", "shift.tex"] {
            fs::copy(fixtures.join(name), dir.join(name))?;
        }
        for name in ["main", "shift"] {
            let cache = dir.to_string_lossy().replace('\\', "/");
            run(Command::new(engine)
                .current_dir(dir)
                .env("TEXMFCACHE", &cache)
                .env("TEXMFVAR", &cache)
                .args([
                    "-no-shell-escape",
                    "-halt-on-error",
                    "-interaction=nonstopmode",
                    "-synctex=1",
                    "-output-directory=out",
                ])
                .arg(format!("{name}.tex")));
            let pdf = format!("{name}.pdf");
            fs::copy(dir.join("out").join(&pdf), dir.join(&pdf))?;
            let pair = Pair::locate(&dir.join(&pdf), Some(Path::new("out")))?;
            let index = Index::read(&pair.synctex)?;
            assert!(index.complete, "{engine} {name} incomplete");
            if name == "main" {
                assert_eq!(index.pages.len(), 2);
                compare(dir, &index, &pdf, "main.tex", 5, 184.);
                compare(dir, &index, &pdf, "sec_sync_sub.tex", 1, 360.);
                compare(dir, &index, &pdf, "sec_sync_sub.tex", 2, 190.);
                compare(dir, &index, &pdf, "main.tex", 8, 215.);
            } else {
                compare(dir, &index, &pdf, "shift.tex", 7, 186.);
            }
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires TeX Live and synctex"]
    fn pdflatex_view_edit() -> io::Result<()> {
        differential("pdflatex")
    }
    #[test]
    #[ignore = "requires TeX Live and synctex"]
    fn xelatex_view_edit() -> io::Result<()> {
        differential("xelatex")
    }
    #[test]
    #[ignore = "requires TeX Live and synctex"]
    fn lualatex_view_edit() -> io::Result<()> {
        differential("lualatex")
    }
}
