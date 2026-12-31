//! Where each panel stays and what the keys F1 to F4 hide.
//!
//! The idea: a single list, from the edge of the window to the middle, says the order and
//! the side of each panel that moves. The editor takes what is left. In `config.toml` it
//! is `panels = ["tree:left", "chat:auto", …]`.
//!
//! `auto` is for the panels of the core. The total of awake panels is counted, with the
//! editor: if even, the panel goes to the right; if odd, to the side with fewer panels,
//! and on a tie to the right. It counts the awake ones, and not the open ones, so that
//! opening a panel does not move another to the other side. The outline is the exception:
//! its `auto` is the lower part of the column of the tree.
//!
//! F1 to F4 follow the `hjkl` of Vim: left, down, up, right. Each key may hide a whole
//! side or a single panel (`Hide`). A whole side never takes the PDF nor the preview
//! strip: they and the editor are what is left.
use crate::modules::{Module, Modules};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Side {
    Left,
    Bottom,
    Top,
    Right,
}

/// The first `MOVABLE` can be moved; the others have a fixed place.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Panel {
    Tree,
    Chat,
    Pdf,
    Strip,
    Problems,
    Outline,
    Menu,
    Tabs,
    Status,
    LeftBar,
}

const SIDES: [(Side, &str); 4] = [
    (Side::Left, "left"),
    (Side::Bottom, "bottom"),
    (Side::Top, "top"),
    (Side::Right, "right"),
];

/// The name in the file and the factory place; `None` is `auto`.
const PANELS: [(Panel, &str, Option<Side>); 10] = [
    (Panel::Tree, "tree", Some(Side::Left)),
    (Panel::Chat, "chat", None),
    (Panel::Pdf, "pdf", None),
    (Panel::Strip, "strip", Some(Side::Bottom)),
    (Panel::Problems, "problems", Some(Side::Bottom)),
    (Panel::Outline, "outline", None),
    (Panel::Menu, "menu", Some(Side::Top)),
    (Panel::Tabs, "tabs", Some(Side::Top)),
    (Panel::Status, "status", Some(Side::Bottom)),
    (Panel::LeftBar, "left_bar", Some(Side::Left)),
];
pub const MOVABLE: usize = 6;

impl Panel {
    /// The module without which the panel does not exist.
    fn module(self) -> Option<Module> {
        match self {
            Self::Chat => Some(Module::Ai),
            Self::Pdf => Some(Module::Pdf),
            Self::Strip => Some(Module::Fast),
            Self::Outline => Some(Module::Outline),
            _ => None,
        }
    }
    pub fn is_awake(self, modules: Modules) -> bool {
        self.module().is_none_or(|module| modules.has(module))
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Tree => "Project tree",
            Self::Chat => "AI chat",
            Self::Pdf => "PDF viewer",
            Self::Strip => "Live preview strip",
            Self::Problems => "Problems and log",
            Self::Outline => "Outline",
            Self::Menu => "Menu or toolbar",
            Self::Tabs => "Tabs",
            Self::Status => "Status bar",
            Self::LeftBar => "Left button bar",
        }
    }
}

impl Side {
    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Bottom => "Bottom",
            Self::Top => "Top",
            Self::Right => "Right",
        }
    }
    /// Above or below the text, and not beside it.
    pub fn is_row(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
}

/// The panels that move, from the edge to the middle, and the side of each.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Places(pub Vec<(Panel, Option<Side>)>);

impl Default for Places {
    fn default() -> Self {
        Self(
            PANELS[..MOVABLE]
                .iter()
                .map(|(panel, _, side)| (*panel, *side))
                .collect(),
        )
    }
}

impl Places {
    /// Each awake panel with its side, in the order they are placed.
    pub fn sides(&self, modules: Modules) -> Vec<(Panel, Side)> {
        let awake = || self.0.iter().filter(|(panel, _)| panel.is_awake(modules));
        // The outline does not weigh where the others go.
        let counted = || awake().filter(|(panel, _)| *panel != Panel::Outline);
        let total = counted().count() + 1; // and the editor
        let count = |side| counted().filter(|(_, own)| *own == Some(side)).count();
        let (mut left, mut right) = (count(Side::Left), count(Side::Right));
        let place = |&(panel, side): &(Panel, Option<Side>)| {
            let side = side.unwrap_or_else(|| {
                if panel == Panel::Outline {
                    return Side::Left;
                }
                let goes_left = total % 2 == 1 && left < right;
                *(if goes_left { &mut left } else { &mut right }) += 1;
                if goes_left { Side::Left } else { Side::Right }
            });
            (panel, side)
        };
        let mut sides: Vec<_> = awake().map(place).collect();
        if self.is_outline_with_tree() {
            let tree = sides.iter().find(|(panel, _)| *panel == Panel::Tree);
            let side = tree.map_or(Side::Left, |(_, side)| *side);
            let own = sides.iter_mut().filter(|(own, _)| *own == Panel::Outline);
            own.for_each(|own| own.1 = side);
        }
        sides
    }

    /// The outline shares the column of the tree, below it.
    pub fn is_outline_with_tree(&self) -> bool {
        self.0.contains(&(Panel::Outline, None))
    }

    /// Trades places with the neighbor, to the edge or to the middle.
    pub fn shift(&mut self, panel: Panel, inward: bool) {
        let Some(at) = self.0.iter().position(|(own, _)| *own == panel) else {
            return;
        };
        let to = if inward { at + 1 } else { at.wrapping_sub(1) };
        if to < self.0.len() {
            self.0.swap(at, to);
        }
    }
}

impl Serialize for Places {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(|(panel, side)| {
            let side = side.map_or("auto", side_key);
            format!("{}:{side}", panel_key(*panel))
        }))
    }
}

/// A panel missing from the list goes back to the factory place, at its end.
impl<'de> Deserialize<'de> for Places {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut places: Vec<(Panel, Option<Side>)> = Vec::new();
        for text in Vec::<String>::deserialize(deserializer)? {
            let (panel, side) = text.split_once(':').unwrap_or((&text, "auto"));
            let known = PANELS[..MOVABLE]
                .iter()
                .find(|(_, key, _)| *key == panel.trim());
            let Some(&(panel, ..)) = known else {
                return Err(D::Error::custom(format!("unknown panel {text:?}")));
            };
            let side = SIDES
                .iter()
                .find(|(_, key)| *key == side.trim())
                .map(|(side, _)| *side);
            if places.iter().all(|(own, _)| *own != panel) {
                places.push((panel, side));
            }
        }
        for place in Self::default().0 {
            if places.iter().all(|(own, _)| *own != place.0) {
                places.push(place);
            }
        }
        Ok(Self(places))
    }
}

fn side_key(side: Side) -> &'static str {
    SIDES[side as usize].1
}
fn panel_key(panel: Panel) -> &'static str {
    PANELS[panel as usize].1
}

/// What a key hides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hide {
    Side(Side),
    Panel(Panel),
}

impl Hide {
    pub fn all() -> impl Iterator<Item = Self> {
        let sides = SIDES.iter().map(|(side, _)| Self::Side(*side));
        sides.chain(PANELS.iter().map(|(panel, ..)| Self::Panel(*panel)))
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Side(side) => side_key(side),
            Self::Panel(panel) => panel_key(panel),
        }
    }
    /// Whether it hides this panel, which is on this side.
    pub fn covers(self, panel: Panel, side: Side) -> bool {
        match self {
            Self::Panel(own) => own == panel,
            Self::Side(own) => own == side && !matches!(panel, Panel::Pdf | Panel::Strip),
        }
    }
}

/// The side of a fixed panel.
pub fn fixed_side(panel: Panel) -> Side {
    PANELS[panel as usize].2.unwrap_or(Side::Right)
}

impl Serialize for Hide {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.key())
    }
}
impl<'de> Deserialize<'de> for Hide {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let found = Self::all().find(|hide| hide.key() == text);
        found.ok_or_else(|| D::Error::custom(format!("unknown panel or side {text:?}")))
    }
}

#[test]
fn the_middle_goes_right_when_even_and_balances_when_odd() {
    let all = Modules::ALL;
    let side = |places: &Places, modules, panel| {
        places
            .sides(modules)
            .into_iter()
            .find(|(own, _)| *own == panel)
            .map(|(_, side)| side)
    };
    let places = Places::default();
    // Six panels with the editor: the core goes to the right.
    assert_eq!(side(&places, all, Panel::Pdf), Some(Side::Right));
    assert_eq!(side(&places, all, Panel::Chat), Some(Side::Right));
    // Five, without the AI: the tree already takes the left.
    let without_ai = all.with(Module::Ai, false);
    assert_eq!(side(&places, without_ai, Panel::Pdf), Some(Side::Right));
    assert_eq!(side(&places, without_ai, Panel::Chat), None);
    // With the tree at the right, the PDF balances and the outline goes along.
    assert_eq!(side(&places, all, Panel::Outline), Some(Side::Left));
    let mut places = places;
    places.0[0].1 = Some(Side::Right);
    assert_eq!(side(&places, without_ai, Panel::Pdf), Some(Side::Left));
    assert_eq!(side(&places, all, Panel::Outline), Some(Side::Right));
    assert_eq!(side(&places, all, Panel::Pdf), Some(Side::Right));
}

#[test]
fn places_and_keys_go_to_the_file_and_back() {
    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct File {
        panels: Places,
        keys: [Hide; 4],
    }
    let mut file = File {
        panels: Places::default(),
        keys: SIDES.map(|(side, _)| Hide::Side(side)),
    };
    file.panels.shift(Panel::Pdf, false);
    file.panels.shift(Panel::Pdf, false);
    file.panels.shift(Panel::Pdf, false);
    file.keys[2] = Hide::Panel(Panel::Tabs);
    assert_eq!(file.panels.0[0].0, Panel::Pdf);
    let text = toml::to_string(&file).unwrap();
    assert!(
        text.contains(r#""pdf:auto""#) && text.contains(r#""tabs""#),
        "{text}"
    );
    assert_eq!(toml::from_str::<File>(&text).unwrap(), file);
    let few = r#"panels = ["problems:left", "problems:top"]
keys = ["left", "tree", "menu", "right"]"#;
    let few: File = toml::from_str(few).unwrap();
    assert_eq!(few.panels.0.len(), MOVABLE);
    assert_eq!(few.panels.0[0], (Panel::Problems, Some(Side::Left)));
    assert!(toml::from_str::<File>("panels = ['ação']\nkeys = ['left']").is_err());
    for (index, (panel, ..)) in PANELS.iter().enumerate() {
        assert_eq!(*panel as usize, index);
    }
}

#[test]
fn a_side_leaves_the_editor_the_pdf_and_the_strip() {
    let bottom = Hide::Side(Side::Bottom);
    assert!(
        bottom.covers(Panel::Problems, Side::Bottom) && bottom.covers(Panel::Status, Side::Bottom)
    );
    assert!(
        !bottom.covers(Panel::Strip, Side::Bottom) && !bottom.covers(Panel::Problems, Side::Left)
    );
    assert!(!Hide::Side(Side::Right).covers(Panel::Pdf, Side::Right));
    assert!(Hide::Panel(Panel::Pdf).covers(Panel::Pdf, Side::Right));
}
