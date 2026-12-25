//! Onde cada painel fica e o que as teclas F1 a F4 escondem.
//!
//! Ideia central: uma lista só, da borda da janela para o meio, diz a ordem e
//! o lado de cada painel que se move. O editor ocupa o que sobra. No
//! `config.toml` ela é `panels = ["tree:left", "chat:auto", …]`.
//!
//! `auto` é para os painéis do miolo. Conta-se o total de painéis acordados,
//! com o editor: se for par, o painel vai para a direita; se for ímpar, vai
//! para o lado com menos painéis, e no empate para a direita. Conta os
//! acordados, e não os abertos, para que abrir um painel não mude outro de lado.
//!
//! F1 a F4 seguem `hjkl` do Vim: esquerda, baixo, cima, direita. Cada tecla
//! pode esconder um lado inteiro ou um painel só (`Hide`). Um lado inteiro
//! nunca leva o PDF nem a faixa de prévia: sobram eles e o editor.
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

/// O nome no arquivo e o lugar de fábrica; `None` é `auto`.
const PANELS: [(Panel, &str, Option<Side>); 10] = [
    (Panel::Tree, "tree", Some(Side::Left)),
    (Panel::Chat, "chat", None),
    (Panel::Pdf, "pdf", None),
    (Panel::Strip, "strip", Some(Side::Bottom)),
    (Panel::Problems, "problems", Some(Side::Bottom)),
    (Panel::Outline, "outline", Some(Side::Left)),
    (Panel::Menu, "menu", Some(Side::Top)),
    (Panel::Tabs, "tabs", Some(Side::Top)),
    (Panel::Status, "status", Some(Side::Bottom)),
    (Panel::LeftBar, "left_bar", Some(Side::Left)),
];
pub const MOVABLE: usize = 6;

impl Panel {
    /// O módulo sem o qual o painel não existe.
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
    /// Acima ou abaixo do texto, e não ao lado.
    pub fn is_row(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
}

/// Os painéis que se movem, da borda para o meio, e o lado de cada um.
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
    /// Cada painel acordado com o seu lado, na ordem em que são postos.
    pub fn sides(&self, modules: Modules) -> Vec<(Panel, Side)> {
        let awake = || self.0.iter().filter(|(panel, _)| panel.is_awake(modules));
        // The outline goes with the tree: it does not weigh where the others go.
        let counted = || awake().filter(|(panel, _)| *panel != Panel::Outline);
        let total = counted().count() + 1; // e o editor
        let count = |side| counted().filter(|(_, own)| *own == Some(side)).count();
        let (mut left, mut right) = (count(Side::Left), count(Side::Right));
        let place = |&(panel, side): &(Panel, Option<Side>)| {
            let side = side.unwrap_or_else(|| {
                let goes_left = total % 2 == 1 && left < right;
                *(if goes_left { &mut left } else { &mut right }) += 1;
                if goes_left { Side::Left } else { Side::Right }
            });
            (panel, side)
        };
        awake().map(place).collect()
    }

    /// Troca de lugar com o vizinho, para a borda ou para o meio.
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

/// Um painel que falta na lista volta ao lugar de fábrica, no fim dela.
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

/// O que uma tecla esconde.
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
    /// Se esconde este painel, que está neste lado.
    pub fn covers(self, panel: Panel, side: Side) -> bool {
        match self {
            Self::Panel(own) => own == panel,
            Self::Side(own) => own == side && !matches!(panel, Panel::Pdf | Panel::Strip),
        }
    }
}

/// O lado de um painel fixo.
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
    // Seis painéis com o editor: o miolo vai para a direita.
    assert_eq!(side(&places, all, Panel::Pdf), Some(Side::Right));
    assert_eq!(side(&places, all, Panel::Chat), Some(Side::Right));
    // Cinco, sem a IA: a árvore já ocupa a esquerda.
    let without_ai = all.with(Module::Ai, false);
    assert_eq!(side(&places, without_ai, Panel::Pdf), Some(Side::Right));
    assert_eq!(side(&places, without_ai, Panel::Chat), None);
    // Com a árvore à direita, o PDF equilibra.
    let mut places = places;
    places.0[0].1 = Some(Side::Right);
    assert_eq!(side(&places, without_ai, Panel::Pdf), Some(Side::Left));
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
