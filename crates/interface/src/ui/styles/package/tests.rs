//! What a package may say, what is refused and what is only left out.
use super::*;

const STYLE: &str = "format = 1\nid = \"mine\"\nname = \"Mine\"\n";

fn package(files: &[(&str, &[u8])]) -> Files {
    let mut all = Files::from([("style.toml".to_owned(), STYLE.as_bytes().to_vec())]);
    all.extend(
        files
            .iter()
            .map(|(name, bytes)| ((*name).to_owned(), bytes.to_vec())),
    );
    all
}

fn read(files: &[(&str, &[u8])]) -> Result<Package, String> {
    Package::read(&package(files))
}

fn svg(inside: &str) -> Vec<u8> {
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\">{inside}</svg>")
        .into_bytes()
}

#[test]
fn code_and_an_empty_package_are_the_same() {
    let code = Package::code();
    assert_eq!(code.warnings, Vec::<String>::new());
    let mine = read(&[]).unwrap();
    assert_eq!(mine.warnings, Vec::<String>::new());
    assert_eq!((mine.look.id, mine.look.name), ("mine", "Mine"));
    assert_eq!(mine.look.bar, code.look.bar);
    assert_eq!(format!("{:?}", mine.pieces), format!("{:?}", code.pieces));
    // Every piece is known, and Code says all the ones it has.
    assert!(code.pieces.keys().all(|name| PIECES.contains(name)));
}

/// What is not understood is left as in Code, with a warning that says where it is.
#[test]
fn unknown_and_wrong_settings_are_only_warnings() {
    let mine = read(&[
        ("layout.toml", b"tools = \"ceiling\"\nfuture = 1\n[bar]\nend = [\"chat\", \"teleport\"]\n"),
        ("look.toml", b"themes = [\"No such theme\", \"Nord\"]\n[measures]\nbar = 9000\nrow = \"tall\"\n[colors]\na = \"b\"\nb = \"a\"\n"),
        ("paint.toml", "[button]\nrest = [{ fill = \"ação\", radius = 3 }, { fill = \"bg\" }, { hologram = 1 }]\n[portal]\nrest = []\n".as_bytes()),
    ])
    .unwrap();
    let said = mine.warnings.join("\n");
    for word in [
        "layout.toml tools",
        "future",
        "teleport",
        "look.toml measures row",
        "colors a",
        "no theme No such theme",
        "paint.toml button rest, layer 3",
        "portal",
    ] {
        assert!(said.contains(word), "{word}: {said}");
    }
    assert_eq!(mine.look.bar, 96.);
    assert_eq!(mine.look.row, Package::code().look.row);
    assert_eq!(mine.pieces["button"].states[0].len(), 1);
    assert_eq!(mine.look.place.end.len(), 1);
    // The way to the settings never goes away.
    let menu = &mine.look.place.start[0][0];
    assert_eq!(menu.piece, Part::Menu);
    let without = read(&[(
        "layout.toml",
        b"[bar]\nstart = [\"project\"]\ncenter = []\nend = []\n",
    )]);
    assert_eq!(without.unwrap().look.place.start[0][0].piece, Part::Menu);
}

#[test]
fn a_package_that_is_not_one_is_refused() {
    let style = |text: &str| {
        let files = [("style.toml".to_owned(), text.as_bytes().to_vec())];
        Package::read(&Files::from(files))
    };
    assert!(Package::read(&Files::new()).is_err());
    assert!(style("format = 2\nid = \"mine\"\n").is_err_and(|why| why.contains("newer")));
    for text in [
        "",
        "id = \"mine\"",
        "format = 0\nid = \"mine\"",
        "format = 1",
        "format = 1\nid = \"code\"",
        "format = 1\nid = \"tui\"",
        "format = 1\nid = \"../x\"",
        "format = 1\nid = \"Mine\"",
        "format = 1\nid = \"con\"",
        "format = 1\nid = \"ação\"",
        "not toml",
    ] {
        assert!(style(text).is_err(), "{text}");
    }
    assert!(read(&[("look.toml", b"\xff\xfe")]).is_err());
    assert!(read(&[("themes.toml", b"[[themes]]\nname = \"x\"")]).is_err());
}

#[test]
fn hostile_pictures_and_fonts_are_refused() {
    let asset = |name: &str, bytes: &[u8]| read(&[(name, bytes)]);
    assert!(asset("assets/a.svg", &svg("<path d=\"M0 0h9v9z\"/>")).is_ok());
    for inside in [
        "<image href=\"C:/secret.png\"/>",
        "<image href=\"//server/share/a.png\"/>",
        "<x:image xmlns:x=\"http://www.w3.org/2000/svg\"/>",
        "<script>1</script>",
        "<use href=\"#a\"/>",
        "<filter id=\"a\"/>",
        "<text>a</text>",
    ] {
        assert!(asset("assets/a.svg", &svg(inside)).is_err(), "{inside}");
    }
    assert!(asset("assets/a.svg", b"<!DOCTYPE svg [<!ENTITY a \"b\">]><svg/>").is_err());
    assert!(asset("icons/tex.svg", &svg("<use/>")).is_err());
    assert!(asset("assets/a.svg", &svg(&" ".repeat(DRAWING))).is_err());
    assert!(asset("assets/a.png", b"not a png").is_err());

    // The size is known before the pixels are.
    let mut png = std::io::Cursor::new(vec![]);
    let image = image::GrayImage::new(SIDE + 1, 1);
    image.write_to(&mut png, image::ImageFormat::Png).unwrap();
    assert!(asset("assets/a.png", png.get_ref()).is_err());
    let look = b"[fonts]\nMine = \"assets/a.ttf\"\n";
    let font = |bytes: &[u8]| read(&[("look.toml", look), ("assets/a.ttf", bytes)]);
    let good = include_bytes!("../../../../../../styles/doll/assets/Nunito-SemiBold.ttf");
    assert_eq!(font(good).unwrap().fonts[0].0, "Mine");
    assert!(font(b"no font").is_err() && font(&good[..good.len() / 2]).is_err());
    assert!(read(&[("look.toml", look)]).is_err());
}

/// A missing picture leaves its layer out, and nothing else.
#[test]
fn a_layer_without_its_picture_is_left_out() {
    let paint = b"[row]\nrest = [{ fill = \"bg\" }, { image = \"assets/gone.png\" }]\n";
    let mine = read(&[("paint.toml", paint)]).unwrap();
    assert_eq!(mine.pieces["row"].states[0].len(), 1);
    assert!(
        mine.warnings[0].contains("assets/gone.png"),
        "{:?}",
        mine.warnings
    );
}

/// The package of `RICING.md` works as it is written there, and the page names every piece,
/// every item of the bar and every layer.
#[test]
fn the_guide_is_true() {
    let guide = include_str!("../../../../../../RICING.md").replace("\r\n", "\n");
    let mut files = Files::new();
    for name in ["style.toml", "look.toml", "paint.toml", "themes.toml"] {
        let (_, text) = guide
            .split_once(&format!("\n`{name}`\n\n```toml\n"))
            .unwrap();
        let (text, _) = text.split_once("```").unwrap();
        files.insert(name.into(), text.into());
    }
    let (_, bar) = guide.split_once("```toml\n[bar]").unwrap();
    let bar = format!("[bar]{}", bar.split_once("```").unwrap().0);
    files.insert("layout.toml".into(), bar.into());
    let paper = Package::read(&files).unwrap();
    assert_eq!(paper.warnings, Vec::<String>::new());
    assert_eq!((paper.look.id, paper.look.tab), ("paper_desk", 30.));
    assert_eq!((paper.themes.len(), paper.look.place.end.len()), (2, 4));
    let items = PARTS.iter().map(|(name, _)| *name);
    for name in PIECES.into_iter().chain(items) {
        assert!(guide.contains(&format!("`{name}`")), "{name}");
    }
    for keys in paint::KINDS {
        for key in keys {
            let is_said = [format!("`{key}"), format!("{key} = ")];
            assert!(is_said.iter().any(|said| guide.contains(said)), "{key}");
        }
    }
}

/// What the first version of the format said is understood by every later one. These files
/// are never written again.
#[test]
fn packages_of_version_1_still_open() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/styles-v1");
    for id in ["modern_gui", "orchard", "studio", "blocks", "doll"] {
        let style = install::Incoming::open(&folder.join(format!("{id}.zip"))).unwrap();
        assert_eq!(style.id(), id);
        assert_eq!(style.package.warnings, Vec::<String>::new());
    }
}

/// The files people download open without a warning, and draw what their folder says.
#[test]
fn the_styles_to_download_are_understood() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../styles");
    let mut count = 0;
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|kind| kind == "zip") {
            let style = install::Incoming::open(&path).unwrap();
            assert_eq!(Some(style.id()), path.file_stem().unwrap().to_str());
            assert_eq!(style.package.warnings, Vec::<String>::new());
            assert!(!style.package.version.is_empty() && !style.package.authors.is_empty());
            count += 1;
        }
    }
    assert!(count > 0);
}
