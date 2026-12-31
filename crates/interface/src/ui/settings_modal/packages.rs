//! The packages of styles in "Appearance": import, export and remove.
//!
//! The idea: a package that was picked is drawn in two small windows, dark and light, and
//! nothing goes to the disk before the person installs it. In: the draft. Out: the draft
//! with the new style, or a `SettingsAction`.
use super::*;
use crate::{
    theme::Palette,
    ui::styles::{
        self, ButtonKind,
        graphic::{Bar, Brush, Touch},
        package::{
            CODE, Package,
            install::{self, Incoming},
        },
    },
};
use egui::{Align2, Rect, pos2, vec2};
use std::{path::Path, sync::Arc};

const INCOMING: &str = "settings_incoming_style";
const REMOVING: &str = "settings_removing_style";
/// How many warnings are written; the others are counted.
const WARNINGS: usize = 6;

/// Closing the settings gives up what was not accepted.
pub(super) fn forget(ctx: &Context) {
    ctx.data_mut(|d| {
        d.remove::<Arc<Incoming>>(Id::new(INCOMING));
        d.remove::<String>(Id::new(REMOVING));
    });
}

pub(super) fn open(ctx: &Context, path: &Path) -> Result<(), String> {
    let incoming = Arc::new(Incoming::open(path)?);
    ctx.data_mut(|d| d.insert_temp(Id::new(INCOMING), incoming));
    Ok(())
}

pub(super) fn show(ui: &mut Ui, c: &mut Config, result: &mut Option<SettingsAction>) {
    let p = c.clone();
    let style = styles::active(c);
    let id = style.id().to_owned();
    let mut labels = vec![tr("Import Style…")];
    if style.is_package() {
        labels.extend([tr("Export Style…"), tr("Remove Style…")]);
    }
    let done = match buttons(ui, &p, &labels) {
        Some(0) => pick(ui.ctx()),
        Some(1) => save(&id),
        Some(_) => {
            ui.data_mut(|d| d.insert_temp(Id::new(REMOVING), id.clone()));
            Ok(())
        }
        None => Ok(()),
    };
    if let Err(error) = done {
        *result = Some(SettingsAction::Notice(error));
    }
    if !query(ui).is_empty() {
        return;
    }
    if let Some(why) = styles::problem(c) {
        ui.colored_label(ui.visuals().error_fg_color, why);
    }
    let removing = ui.data(|d| d.get_temp::<String>(Id::new(REMOVING)));
    if removing.is_some_and(|removing| removing == id) {
        confirm_removal(ui, c, &id, result);
    } else if let Some(package) = style.package() {
        describe(ui, package);
    }
    let incoming = ui.data(|d| d.get_temp::<Arc<Incoming>>(Id::new(INCOMING)));
    if let Some(incoming) = incoming {
        preview(ui, c, &incoming, result);
    }
}

fn pick(ctx: &Context) -> Result<(), String> {
    let dialog = crate::desktop::file_dialog();
    // The style.toml of a folder stands for the folder.
    let dialog = dialog.map(|d| d.add_filter(tr("Texterm style"), &["zip", "toml"]));
    match dialog.and_then(|dialog| dialog.pick_file()) {
        Some(path) => open(ctx, &path),
        None => Ok(()),
    }
}

fn save(id: &str) -> Result<(), String> {
    let dialog = crate::desktop::file_dialog();
    let dialog = dialog.map(|d| {
        d.add_filter("ZIP", &["zip"])
            .set_file_name(format!("{id}.zip"))
    });
    match dialog.and_then(|dialog| dialog.save_file()) {
        Some(path) => install::export(id, &path),
        None => Ok(()),
    }
}

fn confirm_removal(ui: &mut Ui, c: &mut Config, id: &str, result: &mut Option<SettingsAction>) {
    let look = c.clone();
    ui.label(tr(
        "Remove this style? Its folder is deleted, and its options are kept for a new installation.",
    ));
    let choice = buttons(ui, &look, &[tr("Remove"), tr("Cancel")]);
    if choice.is_some() {
        ui.data_mut(|d| d.remove::<String>(Id::new(REMOVING)));
    }
    if choice != Some(0) {
        return;
    }
    // The options are read while the style is still there.
    let old = std::mem::replace(&mut c.ui_style, CODE.into());
    styles::switch(c, &old);
    *result = Some(match install::remove(id) {
        Ok(()) => SettingsAction::StylesChanged,
        Err(error) => SettingsAction::Notice(error),
    });
}

/// The version, who made it, and what was not understood.
fn describe(ui: &mut Ui, package: &Package) {
    let mut facts = vec![];
    if !package.version.is_empty() {
        facts.push(message(
            tr("Version {version}"),
            "version",
            &package.version,
        ));
    }
    if !package.authors.is_empty() {
        facts.push(package.authors.join(", "));
    }
    if !facts.is_empty() {
        ui.weak(facts.join(" · "));
    }
    for warning in package.warnings.iter().take(WARNINGS) {
        ui.colored_label(ui.visuals().warn_fg_color, warning);
    }
    if let Some(more) = package.warnings.len().checked_sub(WARNINGS + 1) {
        let more = (more + 1).to_string();
        ui.weak(message(tr("More warnings: {count}"), "count", &more));
    }
}

fn preview(ui: &mut Ui, c: &mut Config, incoming: &Incoming, result: &mut Option<SettingsAction>) {
    let look = c.clone();
    let package = &incoming.package;
    ui.add_space(8.);
    ui.strong(package.look().name);
    if !package.look().about.is_empty() {
        ui.label(package.look().about);
    }
    describe(ui, package);
    let gap = 12.;
    let size = vec2((ui.available_width() - gap) / 2., 176.);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for name in package.look().themes {
            let own = package.themes.iter().find(|(known, _)| known == name);
            let palette = own
                .map(|(_, palette)| *palette)
                .or_else(|| theme::find(name));
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            sample(ui, rect, package, palette.unwrap_or(theme::palette(&look)));
        }
    });
    let replaced = incoming.replaces();
    if let Some(version) = &replaced {
        let text = tr("The installed version is replaced: {version}");
        ui.label(message(text, "version", version));
    }
    let accept = if replaced.is_some() {
        tr("Update and use")
    } else {
        tr("Install and use")
    };
    let choice = buttons(ui, &look, &[accept, tr("Cancel")]);
    if choice.is_some() {
        ui.data_mut(|d| d.remove::<Arc<Incoming>>(Id::new(INCOMING)));
    }
    if choice != Some(0) {
        return;
    }
    let was_code = styles::active(c).problem().is_some();
    *result = Some(match incoming.install() {
        Ok(()) => {
            let old = std::mem::replace(&mut c.ui_style, incoming.id().into());
            if old != c.ui_style {
                styles::switch(c, &old);
            } else if was_code {
                // It was already chosen: its theme, icons and font were never put away.
                styles::load(c, true);
            }
            SettingsAction::StylesChanged
        }
        Err(error) => SettingsAction::Notice(error),
    });
}

/// A small window drawn by a package that is not installed.
fn sample(ui: &Ui, rect: Rect, package: &Package, p: Palette) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let (ctx, look) = (ui.ctx(), package.look());
    let b = Brush {
        painter: &painter,
        p,
    };
    painter.rect_filled(rect, 0., p.frame);
    painter.add(package.window(ctx, p, rect, rect, p.frame));
    let (top, rest) = rect.split_top_bottom_at_y(rect.top() + look.bar.min(40.));
    let (rest, status) = rest.split_top_bottom_at_y(rest.bottom() - look.status.min(28.));
    let (side, rest) = rest.split_left_right_at_x(rest.left() + look.side.min(44.));
    for (place, bar) in [(top, Bar::Top), (side, Bar::Left), (status, Bar::Status)] {
        package.bar(b, place, bar);
    }
    let tool = Rect::from_center_size(
        pos2(side.center().x, side.top() + 20.),
        egui::Vec2::splat(look.tool.min(32.)),
    );
    package.side_tool(b, tool, Touch::On);
    package.side_tool(b, tool.translate(vec2(0., tool.height() + 4.)), Touch::Rest);

    let pane = rest.shrink(look.gap / 2.);
    let radius = f32::from(look.radius);
    painter.add(package.pane_fill(ctx, p, pane, radius.into(), p.bg, false));
    let (tabs, page) = pane.split_top_bottom_at_y(pane.top() + look.tab.min(36.));
    painter.add(package.tab_track(ctx, tabs, p));
    let tab = tabs.with_max_x(tabs.left() + tabs.width() * 0.4);
    painter.add(package.tab(ctx, tab, p, Touch::On));
    let next = tab.translate(vec2(tab.width() + look.detail.tab_gap, 0.));
    painter.add(package.tab(ctx, next, p, Touch::Rest));
    package.pane(b, pane, radius);

    let font = egui::TextStyle::Button.resolve(ui.style());
    let write = |at, text: &str, ink| {
        painter.text(at, Align2::CENTER_CENTER, text, font.clone(), ink);
    };
    write(tab.center(), "main.tex", p.fg);
    let height = look.button.min(28.);
    let place = |x: f32, y: f32, width: f32| {
        Rect::from_min_size(page.min + vec2(x, y), vec2(width, height))
    };
    let radius = f32::from(package.button_radius(look.radius));
    for (x, kind, text) in [
        (10., ButtonKind::Primary, tr("Save")),
        (90., ButtonKind::Secondary, tr("Cancel")),
    ] {
        let button = place(x, 10., 72.);
        package.button(b, button, kind, Touch::Rest, radius);
        write(button.center(), text, package.button_text(p, kind));
    }
    let row = place(10., 18. + height, 152.);
    package.field(b, row, false);
    for (x, on) in [(0., 1.), (60., 0.)] {
        let at = page.min + vec2(10. + x, 28. + 2. * height);
        package.switch(b, Rect::from_min_size(at, package.switch_size()), on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(ctx: &Context, c: &mut Config, result: &mut Option<SettingsAction>) -> String {
        let mut out = ctx.run_ui(Default::default(), |ui| {
            ui.set_width(520.);
            show(ui, c, result);
        });
        out.textures_delta.clear();
        let text = |shape: &egui::epaint::ClippedShape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        };
        let words: Vec<_> = out.shapes.iter().filter_map(text).collect();
        words.join("\n")
    }

    /// The style that is not accepted leaves nothing on the disk.
    #[test]
    fn a_style_is_seen_before_it_is_installed() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("style.toml");
        let style =
            "format = 1\nid = \"seen-first\"\nname = \"Ação 😀\"\nversion = \"3.1\"\nfuture = 1";
        std::fs::write(&path, style).unwrap();
        let ctx = Context::default();
        let mut c = Config::default();
        let mut result = None;
        assert!(!words(&ctx, &mut c, &mut result).contains("Export"));
        open(&ctx, &path).unwrap();
        let said = words(&ctx, &mut c, &mut result);
        for word in [
            "Ação 😀",
            "Version 3.1",
            "future",
            "Install and use",
            "main.tex",
        ] {
            assert!(said.contains(word), "{word}: {said}");
        }
        assert!(result.is_none() && !styles::dir().join("seen-first").exists());
        forget(&ctx);
        assert!(!words(&ctx, &mut c, &mut result).contains("Install and use"));
        std::fs::write(&path, "format = 9").unwrap();
        assert!(open(&ctx, &path).is_err());
    }
}
