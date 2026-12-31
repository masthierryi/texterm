//! Where the person left the window and each project, to come back to the same place.
//!
//! The idea: only paths and viewport coordinates are stored. Documents always come from disk
//! or the separate unsaved-work recovery journal.
use crate::files::{folders::config_dir, write_data_file};
use serde::{Deserialize, Serialize};
use std::{io, path::PathBuf};

#[derive(Default, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Window {
    pub position: Option<[f32; 2]>,
    pub size: Option<[f32; 2]>,
    pub maximized: bool,
    pub project: Option<PathBuf>,
}

impl Window {
    pub fn load() -> Self {
        std::fs::read_to_string(config_dir().join("window.toml"))
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn update(&mut self, viewport: &egui::ViewportInfo) {
        if viewport.minimized == Some(true) || viewport.fullscreen == Some(true) {
            return;
        }
        self.maximized = viewport.maximized.unwrap_or(self.maximized);
        if !self.maximized
            && let Some(inner) = viewport.inner_rect
            && inner.is_finite()
            && inner.width() >= 360.
            && inner.height() >= 240.
        {
            self.size = Some(inner.size().into());
            if let Some(outer) = viewport.outer_rect.filter(|r| r.is_finite()) {
                self.position = Some(outer.min.into());
            }
        }
    }

    pub fn save(&self) -> io::Result<()> {
        let text = toml::to_string(self).map_err(io::Error::other)?;
        write_data_file(&config_dir().join("window.toml"), |file| {
            io::Write::write_all(file, text.as_bytes())
        })
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    pub documents: Vec<Document>,
    pub expanded: std::collections::HashSet<PathBuf>,
    pub show_hidden: bool,
    pub viewer: Vec<PathBuf>,
    pub selected: Option<PathBuf>,
    pub compiled_closed: bool,
    pub show_pdf: bool,
    pub pdf: Position,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub path: PathBuf,
    pub scroll: [f32; 2],
    pub cursor: usize,
}

#[derive(Default, PartialEq, Clone, Copy, Serialize, Deserialize)]
pub enum Fit {
    Width,
    #[default]
    Page,
    Manual,
}

#[derive(Default, PartialEq, Clone, Copy, Serialize, Deserialize)]
pub struct Position {
    pub page: usize,
    pub ratio: f32,
    pub pan: f32,
    pub zoom: f32,
    pub fit: Fit,
    /// A scroll or a jump releases the page from automatic centering.
    pub free: bool,
}
