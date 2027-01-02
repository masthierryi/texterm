//! The settings window.
//!
//! The idea: the changes are made in a draft that the program already shows, and are only
//! written on saving. What almost nobody changes appears with the "advanced options" of
//! its tab; nothing is hidden from the search, which finds an option by its name or by what it
//! does. A page of a sleeping module does not appear.
//!
//! In: `Config`. Out: the draft and a `SettingsAction`.
mod layout_page;
mod modules_page;
mod packages;
mod synonyms;
#[cfg(test)]
mod tests;

pub(super) use modules_page::module_toggle;

use crate::i18n::{message, tr};
use crate::{
    config::{Config, GitMode, PageView, PinIndicator, WindowBackdrop},
    editor::keymap::Action,
    i18n::Strings,
    integrations::tex,
    modules::Module,
    theme,
    ui::collaboration::Collaboration,
};
use egui::{Context, Id, Ui};

const QUERY: &str = "settings_query";
/// The last page with advanced options.
const PENDING: &str = "settings_pending_heading";

fn query(ui: &Ui) -> String {
    ui.data(|d| d.get_temp::<String>(Id::new(QUERY)))
        .unwrap_or_default()
}

/// A search that finds nothing and notes the name of each setting it goes through.
const LISTING: &str = "\u{0}";

/// The name of all the settings, for the command palette. Goes through the pages without
/// a screen, with the same function that draws them: a new setting appears in the palette
/// without anybody registering it.
pub fn labels(c: &Config, s: &Strings) -> Vec<String> {
    let ctx = Context::default();
    let mut c = c.clone();
    ctx.data_mut(|d| d.insert_temp(Id::new(QUERY), LISTING.to_owned()));
    ctx.run_ui(Default::default(), |ui| {
        general(ui, &mut c, s, &mut None);
        editor(ui, &mut c, s, &mut None);
        appearance(ui, &mut c, s, &mut None);
        layout_page::show(ui, &mut c);
        if c.has(Module::Latex) {
            latex(ui, &mut c, s);
        }
        typst_and_markdown(ui, &mut c);
        if c.has(Module::Pdf) {
            pdf(ui, &mut c, s);
        }
    })
    .textures_delta
    .clear();
    let found = ctx.data_mut(|d| d.remove_temp::<Vec<String>>(Id::new(LISTING)));
    let mut names = found.unwrap_or_default();
    names.retain(|name| !name.starts_with('['));
    let mut known = std::collections::HashSet::new();
    names.retain(|name| known.insert(name.clone()));
    names
}

/// Opens the window with this setting already searched.
pub fn look_for(ctx: &Context, label: &str) {
    let id = Id::new("settings_search_text");
    ctx.data_mut(|d| d.insert_temp(id, label.to_owned()));
}

/// Whether an option called `label` passes the search. While searching, the first match
/// of a section prints its title.
fn visible(ui: &mut Ui, label: &str) -> bool {
    let q = query(ui);
    if q.is_empty() {
        return true;
    }
    if q == LISTING {
        let label = tr(label).to_owned();
        ui.data_mut(|d| {
            d.get_temp_mut_or_default::<Vec<String>>(Id::new(LISTING))
                .push(label)
        });
        return false;
    }
    let hit = [label, tr(label)]
        .iter()
        .any(|text| synonyms::finds(&q, text));
    if hit && let Some(title) = ui.data_mut(|d| d.remove_temp::<String>(Id::new(PENDING))) {
        heading(ui, &title);
    }
    hit
}

/// Whether the options few people need appear in this tab. A search always finds them.
fn advanced(ui: &Ui, c: &Config, tab: Tab) -> bool {
    c.advanced_tabs.contains(&tab.key()) || !query(ui).is_empty()
}

/// The switch beside the name of a tab, where it has something to show.
fn advanced_switch(ui: &mut Ui, c: &mut Config, tab: Tab) {
    // All that these have is common.
    if matches!(tab, Tab::Modules | Tab::Git) {
        return;
    }
    let mut on = advanced(ui, c, tab);
    super::widgets::toggle(ui, "Advanced options", &mut on);
    c.advanced_tabs.retain(|own| *own != tab.key());
    if on {
        c.advanced_tabs.push(tab.key());
    }
}

fn heading(ui: &mut Ui, title: &str) {
    ui.add_space(6.);
    ui.label(egui::RichText::new(tr(title)).small().weak());
    ui.add_space(2.);
}

/// A section with a title and a frame of one pixel. While searching, the sections become
/// a list of the matches.
fn card(ui: &mut Ui, c: &Config, title: &str, body: impl FnOnce(&mut Ui)) {
    if !query(ui).is_empty() {
        let matched = [title, tr(title)]
            .iter()
            .any(|text| super::finder::plain(text).contains(&query(ui)));
        if matched {
            // A section title that matches shows the whole section.
            heading(ui, title);
            let saved = query(ui);
            ui.data_mut(|d| d.remove_temp::<String>(Id::new(QUERY)));
            body(ui);
            ui.data_mut(|d| d.insert_temp(Id::new(QUERY), saved));
        } else {
            ui.data_mut(|d| d.insert_temp(Id::new(PENDING), title.to_owned()));
            body(ui);
            ui.data_mut(|d| d.remove_temp::<String>(Id::new(PENDING)));
        }
        return;
    }
    let mut body = Some(body);
    super::styles::active(c).section(ui, c, tr(title), &mut |ui| {
        if let Some(body) = body.take() {
            body(ui)
        }
    });
}

/// Draws `body` and tints its area with the pointer over it, when the style highlights
/// the lines of the settings.
fn hover_row(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    let (style, p) = super::widgets::active_style(ui);
    let behind = ui.painter().add(egui::Shape::Noop);
    let rect = ui.scope(body).response.rect;
    if let Some(fill) = style.setting_row_hover(p)
        && ui.rect_contains_pointer(rect)
    {
        let area = rect.expand2(egui::vec2(8., 3.));
        ui.painter()
            .set(behind, egui::Shape::rect_filled(area, 4., fill));
    }
}

fn row(ui: &mut Ui, label: &str, control: impl FnOnce(&mut Ui)) {
    if !visible(ui, label) {
        return;
    }
    hover_row(ui, |ui| row_body(ui, label, control));
}

fn row_body(ui: &mut Ui, label: &str, control: impl FnOnce(&mut Ui)) {
    let label = tr(label);
    let (style, _) = super::widgets::active_style(ui);
    let is_stacked = style.skin().look().settings.is_stacked;
    if is_stacked || ui.available_width() < 310. {
        let name = egui::RichText::new(label);
        ui.add(egui::Label::new(if is_stacked { name.strong() } else { name }).wrap());
        ui.set_width(ui.available_width().min(310.));
        ui.spacing_mut().text_edit_width = ui.available_width();
        measured(ui, |ui| {
            ui.set_width(ui.available_width());
            control(ui)
        });
        return;
    }
    let control_w = (ui.available_width() * 0.48).min(260.);
    let label_w = ui.available_width() - control_w - ui.spacing().item_spacing.x;
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(label_w, ui.spacing().interact_size.y),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_width(label_w);
                ui.add(egui::Label::new(label).wrap());
            },
        );
        ui.allocate_ui_with_layout(
            egui::vec2(control_w, ui.spacing().interact_size.y),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(control_w);
                ui.spacing_mut().text_edit_width = control_w;
                measured(ui, control);
            },
        );
    });
}

/// The control of a row, whose place the tests read.
fn measured(ui: &mut Ui, control: impl FnOnce(&mut Ui)) {
    let _rect = ui.scope(control).response.rect;
    #[cfg(any(test, feature = "testing"))]
    ui.data_mut(|d| {
        d.get_temp_mut_or_default::<Vec<egui::Rect>>("settings_controls".into())
            .push(_rect)
    });
}

fn toggle(ui: &mut Ui, label: &str, value: &mut bool) {
    if visible(ui, label) {
        hover_row(ui, |ui| super::widgets::toggle(ui, label, value));
    }
}

fn toggles(ui: &mut Ui, items: Vec<(&str, &mut bool)>) {
    for (label, value) in items {
        toggle(ui, label, value);
    }
}

fn slider<T: egui::emath::Numeric>(
    ui: &mut Ui,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
) -> egui::Rect {
    let control_w = ui.available_width();
    let (style, _) = super::widgets::active_style(ui);
    let letters = style.skin().look().detail.number_width;
    let numeric_w = ui.text_style_height(&egui::TextStyle::Button) * letters;
    let numeric_w = numeric_w.min(control_w * 0.55);
    let height = ui.spacing().interact_size.y;
    ui.horizontal(|ui| {
        let track_w = control_w - numeric_w - ui.spacing().item_spacing.x;
        let track = super::widgets::slider(ui, value, range.clone(), track_w);
        let number = ui.add_sized(
            [numeric_w, height],
            egui::DragValue::new(value)
                .range(range)
                .max_decimals(if T::INTEGRAL { 0 } else { 2 }),
        );
        track.rect.union(number.rect)
    })
    .inner
}

trait SettingOption: Clone + PartialEq + Default {
    fn description(&self) -> &'static str;
}
impl SettingOption for GitMode {
    fn description(&self) -> &'static str {
        match self {
            Self::Simple => "Use the simplified Git workflow.",
            Self::Advanced => "Show advanced Git controls.",
        }
    }
}
impl SettingOption for crate::config::CollabBindMode {
    fn description(&self) -> &'static str {
        match self {
            Self::Localhost => "Listen only on this computer.",
            Self::Tailscale => "Listen on the Tailscale network.",
            Self::Direct => "Invite people on any network, without a server.",
        }
    }
}
impl SettingOption for PageView {
    fn description(&self) -> &'static str {
        match self {
            Self::Off => "The text fills the editor.",
            Self::Single => "The text on a sheet, with page breaks and without line numbers.",
            Self::Beside => "The code on the left and the sheet on the right.",
        }
    }
}
impl SettingOption for crate::config::MathDelimiters {
    fn description(&self) -> &'static str {
        match self {
            Self::Smart => {
                "Around a selection, and around what was typed when it has a fraction, a sum or alike."
            }
            Self::Always => "Also as soon as the bracket is typed.",
            Self::Plain => "The brackets stay as typed.",
        }
    }
}
impl SettingOption for crate::config::UndoGrouping {
    fn description(&self) -> &'static str {
        match self {
            Self::Smart => "Undo related typing together.",
            Self::Character => "Undo one character at a time.",
        }
    }
}
impl SettingOption for WindowBackdrop {
    fn description(&self) -> &'static str {
        match self {
            Self::Solid => "Use an opaque window.",
            Self::PlainAlpha => "Use window opacity without blur.",
            Self::Mica => "Use the Windows Mica backdrop.",
            Self::Acrylic => "Blur the background with Windows Acrylic.",
        }
    }
}
impl SettingOption for PinIndicator {
    fn description(&self) -> &'static str {
        match self {
            Self::Glow => "Highlight the pinned window control with a glow.",
            Self::Circle => "Draw a circle behind the pinned window control.",
        }
    }
}
fn pick<T: SettingOption>(ui: &mut Ui, label: &str, value: &mut T, items: &[(T, &str)]) {
    picker(
        ui,
        label,
        value,
        items,
        items.iter().position(|(v, _)| v == &T::default()),
        |i| items[i].0.description().into(),
    );
}
fn picker<T: PartialEq + Clone>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    items: &[(T, &str)],
    default: Option<usize>,
    describe: impl Fn(usize) -> String,
) {
    row(ui, label, |ui| {
        let selected = items.iter().position(|(id, _)| id == value);
        let text = selected.map_or("", |i| items[i].1);
        let width = ui.available_width();
        let button = super::widgets::dropdown_button(ui, text, width);
        let names: Vec<&str> = items.iter().map(|(_, name)| *name).collect();
        if let Some(index) =
            super::widgets::options_popup(&button, &names, selected, default, describe)
        {
            *value = items[index].0.clone();
        }
    });
}

/// The first item is the factory one, as in `Config::parse`.
fn choice(ui: &mut Ui, label: &str, value: &mut String, items: &[(&str, &str)]) {
    let items: Vec<(String, &str)> = items.iter().map(|(id, n)| (id.to_string(), *n)).collect();
    picker(ui, label, value, &items, Some(0), |i| {
        let (id, name) = &items[i];
        match id.as_str() {
            "standard" => "Use standard text editing shortcuts.".into(),
            "vim" => "Use Vim Normal, Insert and Visual modes.".into(),
            "auto" | "match" => "Follow the active interface style.".into(),
            "dots" => "Draw compact colored window controls.".into(),
            "mac" => "Use traffic-light window controls.".into(),
            "symbols" => format!("Use symbols for {label}."),
            "ascii" => "Use text characters for icons.".into(),
            "vector" => "Draw scalable vector icons.".into(),
            "Auto" => "Use the TeX found on PATH and, without one, retex.".into(),
            "retex" => "Small and fast, but it is new.".into(),
            "Custom" => "Use the configured TeX binary directory.".into(),
            "MiKTeX" | "TeX Live" => format!("Use {name} compiler conventions."),
            "left" | "center" => format!("Align {label} to the {name}."),
            "single" => "Display one PDF page at a time.".into(),
            "continuous" => "Scroll through PDF pages continuously.".into(),
            "theme" | "canvas" | "page" => format!("Match the PDF status strip to the {id}."),
            "htbp" | "H" | "ht" | "hb" | "h!" | "tbp" | "p" => {
                format!("Insert [{id}] as the LaTeX figure placement specifier.")
            }
            _ => format!("Use {name} for {label}."),
        }
    });
}

/// A menu with a search field. `list` runs once on opening, and a slow source (reading
/// the disk) does not repeat on each frame. With `typefaces`, each entry appears in its
/// own font.
fn searchable(
    ui: &mut Ui,
    s: &Strings,
    label: &str,
    value: &mut String,
    typefaces: bool,
    list: impl FnOnce() -> Vec<String>,
) {
    searchable_with_default(ui, s, label, value, typefaces, None, list)
}

/// The `searchable` with an optional first entry that writes an empty value (`default` is
/// its text, such as "From the style (Segoe UI)").
fn searchable_with_default(
    ui: &mut Ui,
    s: &Strings,
    label: &str,
    value: &mut String,
    typefaces: bool,
    default: Option<&str>,
    list: impl FnOnce() -> Vec<String>,
) {
    row(ui, label, |ui| {
        let width = ui.available_width();
        let caption_value = match default {
            Some(caption) if value.is_empty() => caption,
            _ => value.as_str(),
        };
        let button = super::widgets::dropdown_button(ui, caption_value, width);
        let id = button.id.with("items");
        let filter_id = button.id.with("filter");
        if button.clicked() {
            let items = list();
            ui.data_mut(|d| {
                d.insert_temp(id, items);
                d.insert_temp(filter_id, String::new());
            });
        }
        let mut preview = caption_value.to_string();
        super::widgets::dropdown(&button).show(|ui| {
            super::widgets::dropdown_spacing(ui);
            let items = ui
                .data(|d| d.get_temp::<Vec<String>>(id))
                .unwrap_or_default();
            let longest = super::widgets::rows_width(ui, items.iter().map(String::as_str));
            let first = default.map_or(0., |label| super::widgets::row_width(ui, label, "default"));
            ui.set_width(super::widgets::list_width(ui, longest.max(first).max(148.)));
            let mut filter = ui
                .data(|d| d.get_temp::<String>(filter_id))
                .unwrap_or_default();
            let edit = ui.add(
                super::widgets::field(ui, &mut filter)
                    .id(filter_id.with("edit"))
                    .hint_text(&s.settings_search)
                    .desired_width(f32::INFINITY),
            );
            if button.clicked() {
                edit.request_focus();
            }

            let needle = filter.to_lowercase();
            let shown: Vec<_> = items
                .iter()
                .filter(|name| name.to_lowercase().contains(&needle))
                .collect();
            ui.add_space(4.);
            let height = super::widgets::row_height(ui);
            if let Some(caption) = default {
                let response =
                    super::widgets::described_row(ui, caption, true, value.is_empty(), None, None);
                if response.hovered() {
                    preview = caption.to_owned();
                }
                if response.clicked() {
                    value.clear();
                    ui.close();
                }
            }
            egui::ScrollArea::vertical()
                .max_height(super::widgets::list_height(ui, &button, 6.))
                .show_rows(ui, height, shown.len(), |ui, range| {
                    for name in &shown[range] {
                        let family = typefaces
                            .then(|| crate::ui::fonts::preview(ui.ctx(), name))
                            .flatten();
                        let selected = value.as_str() == name.as_str();
                        let response = super::widgets::described_row(
                            ui,
                            name,
                            default.is_none()
                                && name.as_str() == if typefaces { "Iosevka" } else { "en" },
                            selected,
                            None,
                            family,
                        );
                        if response.hovered() {
                            preview = name.to_string();
                        }
                        if response.clicked() {
                            *value = (*name).clone();
                            ui.close();
                        }
                    }
                });
            super::widgets::description(
                ui,
                if typefaces {
                    format!("Use {preview} for {label}.")
                } else {
                    format!("Display the interface in {preview}.")
                },
            );
            ui.data_mut(|d| d.insert_temp(filter_id, filter));
        });
    });
}

fn theme_color(
    ui: &mut Ui,
    s: &Strings,
    label: &str,
    value: &mut Option<[u8; 4]>,
    base: egui::Color32,
) {
    row(ui, label, |ui| {
        ui.horizontal_wrapped(|ui| {
            let mut follow = value.is_none();
            let mut rgba = value.unwrap_or_else(|| base.to_srgba_unmultiplied());
            if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
                *value = Some(rgba);
                follow = false;
            }
            let was = follow;
            super::widgets::toggle(ui, &s.follow_theme, &mut follow);
            if follow != was {
                *value = (!follow).then_some(rgba);
            }
        });
    });
}

fn buttons(ui: &mut Ui, c: &Config, labels: &[&str]) -> Option<usize> {
    let shown: Vec<_> = labels
        .iter()
        .enumerate()
        .filter(|(_, label)| visible(ui, label))
        .collect();
    let mut clicked = None;
    if !shown.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for (i, label) in shown {
                if super::widgets::tool_text(ui, c, label).clicked() {
                    clicked = Some(i);
                }
            }
        });
    }
    clicked
}

/// The languages to choose: the name of the file and the name shown.
fn languages() -> Vec<(String, String)> {
    use crate::i18n::{language_name, shipped_languages, system_language};
    let mut codes: Vec<String> = shipped_languages().map(str::to_owned).collect();
    if let Ok(entries) = std::fs::read_dir(crate::files::folders::config_dir().join("locales")) {
        codes.extend(entries.flatten().filter_map(|e| {
            let path = e.path();
            let name = path.file_stem()?.to_str()?;
            (path.extension()? == "toml" && name != crate::i18n::TEMPLATE_NAME)
                .then(|| name.to_owned())
        }));
    }
    codes.sort();
    codes.dedup();
    let system = format!("{} ({})", tr("System"), language_name(system_language()));
    let named = codes.into_iter().map(|code| {
        let name = language_name(&code).to_owned();
        (code, name)
    });
    std::iter::once(("auto".to_owned(), system))
        .chain(named)
        .collect()
}

fn style_label<'a>(s: &'a Strings, id: &'a str) -> &'a str {
    match id {
        super::styles::TUI => &s.style_tui,
        _ => super::styles::look(id).map_or(id, |look| look.name),
    }
}

fn git_settings(ui: &mut Ui, c: &mut Config, state: &Collaboration) {
    card(ui, &c.clone(), "Git", |ui| {
        let modes = [(GitMode::Simple, "Simple"), (GitMode::Advanced, "Advanced")];
        pick(ui, "Git mode", &mut c.git_mode, &modes);
        if !c.has(Module::Collab) {
            return;
        }
        ui.add_enabled_ui(state.git_available, |ui| {
            toggle(
                ui,
                "Git Sync on session end",
                &mut c.git_sync_on_session_end,
            )
        });
        if !state.git_available && visible(ui, "Git Sync on session end") {
            ui.weak(tr("Open a Git repository to enable sync."));
        }
    });
}

fn integrations(ui: &mut Ui, c: &mut Config, s: &Strings, models: &mut super::widgets::Models) {
    use super::widgets;
    use crate::integrations::ai::PROVIDERS;
    let p = c.clone();
    let width = ui.available_width();
    ui.set_width(width);
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
    card(ui, &p, &s.ai_assistant, |ui| {
        widgets::endpoint_badge(ui, c);
        toggle(ui, &s.ai_inline, &mut c.ghost_text_enabled);
        if c.ghost_text_enabled {
            ui.weak(tr(
                "Tab accepts the suggestion, Ctrl+Right accepts one word, Esc dismisses it",
            ));
        }
        toggle(ui, &s.ai_context, &mut c.ai_include_active_context);
        if !c.ai_include_active_context && c.ghost_text_enabled {
            ui.add(egui::Label::new(egui::RichText::new(&s.ai_privacy).weak()).wrap());
        } else if c.ghost_text_enabled {
            ui.weak(tr(
                "Suggestions also send the titles, the first paragraph and the repeated names of the document, up to about 2,000 characters.",
            ));
        }
        if visible(ui, &s.ai_url) {
            ui.add_space(4.);
            ui.horizontal_wrapped(|ui| {
                for (label, (url, model, _)) in
                    [&s.ai_openai, &s.ai_gemini, &s.ai_router, &s.ai_local]
                        .into_iter()
                        .zip(PROVIDERS)
                {
                    if widgets::tool_text(ui, c, label).clicked() {
                        c.ai_base_url = url.into();
                        c.ai_model = model.into();
                        models.refresh(ui.ctx(), c);
                    }
                }
            });
        }
        let is_known = PROVIDERS.iter().any(|known| known.0 == p.ai_base_url);
        if !is_known || advanced(ui, &p, Tab::Ai) {
            row(ui, &s.ai_url, |ui| {
                ui.add(
                    super::widgets::field(ui, &mut c.ai_base_url)
                        .id_salt("settings_ai_base_url")
                        .desired_width(ui.available_width()),
                );
            });
        }
        row(ui, &s.ai_model, |ui| {
            ui.horizontal_wrapped(|ui| {
                let dashboard = PROVIDERS
                    .iter()
                    .position(|p| p.0 == c.ai_base_url.trim().trim_end_matches('/'))
                    .and_then(|i| {
                        [
                            "https://platform.openai.com/usage",
                            "https://aistudio.google.com/rate-limit",
                            "https://openrouter.ai/activity",
                        ]
                        .get(i)
                        .copied()
                    });

                let reserve = if dashboard.is_some()
                    && ui.available_width()
                        >= 160.
                            + widgets::tool_width(ui, c, &s.ai_quota)
                            + ui.spacing().item_spacing.x
                {
                    widgets::tool_width(ui, c, &s.ai_quota) + ui.spacing().item_spacing.x
                } else {
                    0.
                };
                let mut model = std::mem::take(&mut c.ai_model);
                models.selector(
                    ui,
                    c,
                    s,
                    &mut model,
                    (ui.available_width() - reserve).max(0.),
                );
                c.ai_model = model;
                if dashboard.is_some() && reserve == 0. {
                    ui.end_row();
                }
                if let Some(url) = dashboard
                    && widgets::tool_text(ui, c, &s.ai_quota).clicked()
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
            });
        });
        row(ui, &s.ai_api_key, |ui| {
            let name = crate::integrations::ai::key_name(&c.ai_base_url);
            super::key_field::show(ui, &p, &name);
        });
        if visible(ui, &s.ai_api_key) {
            ui.add(egui::Label::new(egui::RichText::new(&s.ai_env).weak()).wrap());
        }
    });
}

const IP_VISIBLE: &str = "settings_tailscale_ip_visible";

fn connected_label(ip: std::net::IpAddr, reveal: bool) -> (String, &'static str) {
    if reveal {
        (format!("Connected ({ip})"), "Hide IP")
    } else {
        ("Connected (IP hidden)".into(), "Show IP")
    }
}

const PORT_INPUT: &str = "settings_port_input";
const PORT_ERROR: &str = "Enter a port from 1 to 65535.";

fn parse_port(text: &str) -> Option<u16> {
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.parse::<u16>().ok())
        .flatten()
        .filter(|port| *port != 0)
}

fn valid_port(ctx: &Context, c: &Config) -> bool {
    !c.has(Module::Collab)
        || ctx
            .data(|d| d.get_temp::<String>(Id::new(PORT_INPUT)))
            .map_or(c.collab_port != 0, |text| parse_port(&text).is_some())
}

fn collaboration(
    ui: &mut Ui,
    c: &mut Config,
    state: &mut Collaboration,
    result: &mut Option<SettingsAction>,
) {
    use crate::{collab::tailscale::Status, config::CollabBindMode};
    let p = c.clone();
    card(ui, &p, "Session", |ui| {
        row(ui, "Display name", |ui| {
            ui.add(
                super::widgets::field(ui, &mut c.display_name)
                    .id_salt("settings_display_name")
                    .char_limit(24)
                    .desired_width(f32::INFINITY),
            );
        });
        ui.add_enabled_ui(!state.running(), |ui| {
            pick(
                ui,
                "Network",
                &mut c.collab_bind_mode,
                &[
                    (CollabBindMode::Localhost, "This computer"),
                    (CollabBindMode::Tailscale, "Tailscale"),
                    (CollabBindMode::Direct, "Direct"),
                ],
            );
            let who = match c.collab_bind_mode {
                CollabBindMode::Localhost => {
                    "Only programs on this computer can join. To invite other people, choose Direct or Tailscale."
                }
                CollabBindMode::Tailscale => {
                    let hint = "ana@ufmg.br, *@ime.usp.br";
                    text_row(ui, "Only these accounts", &mut c.collab_logins, hint);
                    "Only devices of your Tailscale network can join, and Tailscale encrypts the traffic."
                }
                CollabBindMode::Direct => {
                    "Participants on any network join with the invite, and each one waits for approval. The text is encrypted from end to end."
                }
            };
            if query(ui).is_empty() {
                ui.add(egui::Label::new(egui::RichText::new(tr(who)).weak()).wrap());
            }
            if !advanced(ui, &p, Tab::Collaboration) {
                return;
            }
            if c.collab_bind_mode == CollabBindMode::Direct {
                relay(ui, &mut c.collab_relay);
            }
            row(ui, "Port", |ui| {
                let id = Id::new(PORT_INPUT);
                let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| c.collab_port.to_string());
                if ui.add(super::widgets::field(ui, &mut text).id_salt("collab_port").desired_width(f32::INFINITY)).changed() {
                    if let Some(port) = parse_port(&text) {
                        c.collab_port = port;
                    }
                    ui.data_mut(|d| d.insert_temp(id, text));
                }
            });
            if !valid_port(ui.ctx(), c) && visible(ui, "Port") {
                ui.colored_label(ui.visuals().error_fg_color, PORT_ERROR);
            }
            toggle(ui, "Compile for the guests", &mut c.collab_host_compile);
        });
        if c.collab_host_compile && visible(ui, "Compile for the guests") {
            super::dialogs::modal_callout(ui, c, true, |ui| {
                ui.label(tr(super::dialogs::HOST_WARNING));
            });
        }
        if query(ui).is_empty() {
            let what = "Guests receive the text, the bibliography, the styles and the figures of the project. Settings, recipes and the Git history are never shared.";
            ui.add(egui::Label::new(egui::RichText::new(tr(what)).weak()).wrap());
        }
        if let Some(error) = state.error
            && query(ui).is_empty()
        {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        if state.guest() {
            if query(ui).is_empty() {
                ui.weak(tr(
                    "You are a guest of this session. Tools > Exit Session leaves it.",
                ));
            }
        } else if state.running() {
            if let Some(invite) = state.invite() {
                if query(ui).is_empty() {
                    ui.weak(tr("The session is open and the invite was copied. The session writes the files: Save sends the text to it."));
                }
                match buttons(
                    ui,
                    c,
                    &["Copy Invite Link", "End session", "Replace the invite"],
                ) {
                    Some(0) => ui.ctx().copy_text(invite.to_owned()),
                    Some(1) => state.request_end(),
                    Some(2) => state.rotate(),
                    _ => {}
                }
            } else {
                if query(ui).is_empty() {
                    ui.label(tr("Starting the session…"));
                }
                if buttons(ui, c, &["End session"]).is_some() {
                    state.request_end();
                }
            }
            if let Some(id) = state.pending() {
                ui.label(crate::i18n::tr_message(&format!("Compile request {id}")));
                if let Some(choice) = buttons(ui, c, &["Allow compile", "Deny compile"]) {
                    state.confirm(choice == 0);
                }
            }
        } else if ui
            .add_enabled_ui(valid_port(ui.ctx(), c), |ui| {
                buttons(ui, c, &["Start session"])
            })
            .inner
            .is_some()
        {
            *result = Some(SettingsAction::StartServer);
        }
    });
    card(ui, &p, "Project in a cloud folder", |ui| {
        if visible(
            ui,
            "Use isolated copy cloud folder safety OneDrive Dropbox Google Drive iCloud target",
        ) {
            hover_row(ui, |ui| state.copy_setup(ui, c));
        }
    });
    if c.collab_bind_mode != CollabBindMode::Tailscale && query(ui).is_empty() {
        return;
    }
    card(ui, &p, "Tailscale setup", |ui| {
        if visible(ui, "Tailscale sharing") {
            ui.weak(tr(
                "Install Tailscale and join the same tailnet as your invitees.",
            ));
        }
        if visible(ui, "Tailscale status refresh show IP hide IP") {
            let id = Id::new(IP_VISIBLE);
            let mut reveal = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or_else(|| {
                state.detect();
                ui.ctx().request_repaint();
                false
            });
            let (label, toggle) = match state.status {
                None => ("Checking…".into(), ""),
                Some(Status::Connected(ip)) => connected_label(ip, reveal),
                Some(Status::NeedsLogin) => ("Needs Login".into(), ""),
                Some(Status::Stopped) => ("Stopped".into(), ""),
                Some(Status::NotInstalled) => ("Not Installed".into(), ""),
            };
            ui.label(format!("Tailscale · {label}"));
            ui.horizontal_wrapped(|ui| {
                if super::widgets::tool_text(ui, c, "Refresh").clicked() {
                    state.detect();
                    reveal = false;
                    ui.ctx().request_repaint();
                } else if !toggle.is_empty() && super::widgets::tool_text(ui, c, toggle).clicked() {
                    reveal = !reveal;
                }
            });
            ui.data_mut(|d| d.insert_temp(id, reveal && !toggle.is_empty()));
        }

        const COMMANDS: &str = "tailscale login\ntailscale status\ntailscale ip -4";
        if visible(ui, "Tailscale terminal commands") {
            ui.weak(tr("After installation, run these in your terminal."));
            ui.monospace(COMMANDS);
        }
        match buttons(
            ui,
            c,
            &[
                "Copy commands",
                "Download Tailscale",
                "Admin docs",
                "Invite external user",
            ],
        ) {
            Some(0) => ui.ctx().copy_text(COMMANDS.into()),
            Some(i) => {
                let url = match i {
                    1 => "https://tailscale.com/download",
                    2 => "https://tailscale.com/docs/features/sharing/how-to/invite-any-user",
                    _ => "https://login.tailscale.com/admin/users",
                };
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
            None => {}
        }
    });
}

pub enum SettingsAction {
    StartServer,
    Save,
    Cancel,
    ClearProject,
    /// Forgets the saved layout of the windows: `true` for all the projects.
    ClearState(bool),
    /// Saves and goes on to a file that is edited as text.
    Then(Action),
    Notice(String),
    /// The installed styles changed, and their fonts with them.
    StylesChanged,
}

/// The two switches of the network and, folded, the list of what uses it. The list comes
/// from the modules: a new module that uses the network appears here by itself.
fn network(ui: &mut Ui, c: &mut Config) {
    let p = c.clone();
    card(ui, &p, "Network", |ui| {
        toggle(ui, "Offline mode", &mut c.offline);
        if !advanced(ui, &p, Tab::General) {
            return;
        }
        ui.add_enabled_ui(c.offline, |ui| {
            let name = "Offline mode blocks sessions";
            toggle(ui, name, &mut c.offline_blocks_session);
        });
        if !visible(ui, "What uses the network") {
            return;
        }
        ui.collapsing(tr("What uses the network"), |ui| {
            ui.weak(tr("The program sends nothing by itself: no telemetry, no search for updates. Each item below only uses the network when requested."));
            ui.add_space(4.);
            for info in crate::modules::LIST.iter().filter(|info| !info.network.is_empty()) {
                ui.strong(tr(info.name));
                ui.label(egui::RichText::new(tr(info.network)).weak());
                ui.add_space(2.);
            }
        });
    });
}

fn general(ui: &mut Ui, c: &mut Config, s: &Strings, result: &mut Option<SettingsAction>) {
    let p = c.clone();
    card(ui, &p, &s.file_menu, |ui| {
        toggle(ui, &s.auto_save, &mut c.auto_save);
        if advanced(ui, &p, Tab::General) {
            ui.add_enabled_ui(c.auto_save, |ui| {
                toggle(ui, "On pause", &mut c.auto_save_on_pause);
                row(ui, "Idle delay", |ui| {
                    ui.add_enabled(
                        c.auto_save_on_pause,
                        egui::DragValue::new(&mut c.auto_save_delay_ms)
                            .range(100..=60000)
                            .suffix(" ms"),
                    );
                });
                toggle(ui, "On file switch", &mut c.auto_save_on_switch);
                toggle(ui, "On focus lost", &mut c.auto_save_on_focus_lost);
            });
        }
        toggle(ui, &s.remember, &mut c.remember_project_state);
    });
    card(ui, &p, &s.discovery, |ui| {
        toggles(
            ui,
            vec![
                (&s.hints, &mut c.show_hints_on_startup),
                ("Always open the last project", &mut c.open_last_project),
            ],
        );
        if advanced(ui, &p, Tab::General) {
            toggle(ui, &s.menu_hint, &mut c.show_menu_hint);
        }
        let languages = languages();
        let items: Vec<_> = languages
            .iter()
            .map(|(code, name)| (code.clone(), name.as_str()))
            .collect();
        picker(ui, &s.language, &mut c.language, &items, Some(0), |i| {
            items[i].1.into()
        });
    });
    card(ui, &p, "Privacy", |ui| {
        toggle(ui, "Hide my user name", &mut c.hide_user);
        if visible(ui, "Hide my user name") {
            ui.weak(tr(
                "Your folder appears as ~ in the interface, in the messages and in the log.",
            ));
        }
    });
    network(ui, c);
    if advanced(ui, &p, Tab::General) {
        card(ui, &p, &s.project_state, |ui| {
            match buttons(ui, &p, &[&s.clear_project_state, &s.clear_all_states]) {
                Some(0) => *result = Some(SettingsAction::ClearState(false)),
                Some(_) => *result = Some(SettingsAction::ClearState(true)),
                None => {}
            }
        });
    }
    card(ui, &p, &s.settings_file, |ui| {
        match buttons(ui, &p, &[&s.export_settings, &s.import_settings]) {
            Some(0) => {
                if let Some(dialog) = crate::desktop::file_dialog()
                    && let Some(path) = dialog
                        .add_filter("TOML", &["toml"])
                        .set_file_name("texterm-settings.toml")
                        .save_file()
                {
                    let written = toml::to_string_pretty(&*c)
                        .map_err(std::io::Error::other)
                        .and_then(|text| std::fs::write(&path, text));
                    if let Err(error) = written {
                        *result = Some(SettingsAction::Notice(crate::i18n::message(
                            &s.save_error,
                            "error",
                            &error.to_string(),
                        )));
                    }
                }
            }
            Some(_) => {
                if let Some(dialog) = crate::desktop::file_dialog()
                    && let Some(path) = dialog.add_filter("TOML", &["toml"]).pick_file()
                {
                    match std::fs::read_to_string(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|text| Config::parse(&text).map_err(|e| e.to_string()))
                    {
                        Ok(mut imported) => {
                            imported.recipes = std::mem::take(&mut c.recipes);
                            *c = imported;
                        }
                        Err(error) => {
                            *result = Some(SettingsAction::Notice(crate::i18n::message(
                                &s.config_error,
                                "error",
                                &error,
                            )))
                        }
                    }
                }
            }
            None => {}
        }
    });
}

/// The chosen dictionaries, and the ones still to download. The check: what is checked,
/// in which languages, and the words of the person. The languages serve both; the
/// dictionary, only the spelling.
fn spelling(ui: &mut Ui, c: &mut Config, result: &mut Option<SettingsAction>) {
    use crate::integrations::dictionaries::{Download, download, state};
    let p = c.clone();
    let has_words = c.has(Module::Spelling);
    card(ui, &p, "Proofreading", |ui| {
        if has_words {
            toggle(ui, "Spell check", &mut c.spell_check);
        }
        if c.has(Module::Grammar) {
            toggle(ui, "Grammar check", &mut c.grammar_check);
        }
        if has_words && visible(ui, "Edit dictionary") {
            row(ui, "Edit dictionary", |ui| {
                if super::widgets::tool_text(ui, &p, "Open").clicked() {
                    *result = Some(SettingsAction::Then(Action::Dictionary));
                }
            });
        }
    });
    card(ui, &p, "Languages of the text", |ui| {
        for (language, name) in crate::spelling::LANGUAGES {
            if !visible(ui, name) {
                continue;
            }
            let mut on = c.spell_languages.iter().any(|l| l == language);
            let was_on = on;
            super::widgets::toggle(ui, name, &mut on);
            if on != was_on {
                c.spell_languages.retain(|l| l != language);
                if on {
                    c.spell_languages.push((*language).to_owned());
                }
            }
            if !on || !has_words || crate::spelling::installed(language).is_some() {
                continue;
            }
            ui.horizontal_wrapped(|ui| match state(language) {
                Some(Download::Running) => {
                    ui.spinner();
                }
                other => {
                    ui.weak(tr("This dictionary is not installed."));
                    if super::widgets::tool_text(ui, &p, "Download").clicked() {
                        download(ui.ctx(), language);
                    }
                    if let Some(Download::Failed(reason)) = other {
                        ui.colored_label(
                            ui.visuals().error_fg_color,
                            crate::privacy::message(&reason),
                        );
                    }
                }
            });
        }
    });
}

fn editor(ui: &mut Ui, c: &mut Config, s: &Strings, result: &mut Option<SettingsAction>) {
    let p = c.clone();
    card(ui, &p, &s.behavior, |ui| {
        choice(
            ui,
            &s.mode,
            &mut c.editor_mode,
            &[("standard", &s.standard_editor), ("vim", &s.vim_editor)],
        );
        row(ui, &s.indent, |ui| {
            slider(ui, &mut c.indent_width, 1..=32);
        });
        toggles(
            ui,
            vec![
                (&s.wrap, &mut c.word_wrap),
                (&s.line_numbers, &mut c.line_numbers),
                (&s.relative, &mut c.relative_line_numbers),
            ],
        );
        if advanced(ui, &p, Tab::Editor) {
            use crate::config::UndoGrouping;
            toggle(ui, &s.show_column_guide, &mut c.show_column_guide);
            row(ui, &s.column_guide_position, |ui| {
                slider(ui, &mut c.column_guide_position, 1..=1000);
            });
            row(ui, &s.column_guide_width, |ui| {
                slider(ui, &mut c.column_guide_width, 0.5..=8.0);
            });
            pick(
                ui,
                "Undo grouping",
                &mut c.undo_grouping,
                &[
                    (UndoGrouping::Smart, "Smart"),
                    (UndoGrouping::Character, "Character"),
                ],
            );
            if c.has(Module::Latex) || c.has(Module::Markdown) {
                use crate::config::MathDelimiters;
                pick(
                    ui,
                    "Brackets of a formula",
                    &mut c.math_delimiters,
                    &[
                        (MathDelimiters::Smart, "Grow with the contents"),
                        (MathDelimiters::Always, "Always \\left and \\right"),
                        (MathDelimiters::Plain, "Plain"),
                    ],
                );
            }
        }
    });
    if c.has(Module::Spelling) || c.has(Module::Grammar) {
        spelling(ui, c, result);
    }
    if advanced(ui, &p, Tab::Editor) {
        card(ui, &p, &s.caret_settings, |ui| {
            toggle(ui, &s.cursor_blink, &mut c.cursor_blink);
            let cursor = theme::palette(c).cursor;
            theme_color(ui, s, &s.cursor_color, &mut c.cursor_color, cursor);
            row(ui, &s.cursor_width, |ui| {
                slider(ui, &mut c.cursor_width, 1.0..=8.0);
            });
            if visible(ui, &s.cursor_width) {
                ui.weak(&s.vim_block_note);
            }
        });
    }
    if advanced(ui, &p, Tab::Editor) && c.has(Module::Folding) {
        card(ui, &p, &s.folding_options, |ui| {
            toggles(
                ui,
                vec![
                    (&s.fold_part, &mut c.fold_part),
                    (&s.fold_chapter, &mut c.fold_chapter),
                    (&s.fold_section, &mut c.fold_section),
                    (&s.fold_subsection, &mut c.fold_subsection),
                    (&s.fold_subsubsection, &mut c.fold_subsubsection),
                    (&s.fold_subsubsubsection, &mut c.fold_subsubsubsection),
                    (&s.fold_subsubsubsubsection, &mut c.fold_subsubsubsubsection),
                    (&s.fold_comments, &mut c.fold_comments),
                    (&s.fold_listings, &mut c.fold_listings),
                    (&s.fold_tikz, &mut c.fold_tikz),
                    (&s.fold_math, &mut c.fold_math),
                    (&s.fold_figures, &mut c.fold_figures),
                ],
            );
        });
    }
    card(ui, &p, &s.typography, |ui| {
        searchable(
            ui,
            s,
            &s.editor_font,
            &mut c.editor_font_family,
            true,
            crate::ui::fonts::families,
        );
        row(ui, &s.font_size, |ui| {
            slider(ui, &mut c.editor_font_size, 8.0..=36.0);
        });
        if advanced(ui, &p, Tab::Editor) {
            row(ui, &s.gutter_width, |ui| {
                slider(ui, &mut c.line_number_min_width, 0.0..=160.0);
            });
        }
    });
}

fn appearance(ui: &mut Ui, c: &mut Config, s: &Strings, result: &mut Option<SettingsAction>) {
    let p = c.clone();
    if query(ui).is_empty() {
        heading(ui, &s.global_appearance);
    }
    card(ui, &p, &s.ui_style, |ui| {
        let mut names = super::styles::names();
        if !names.contains(&c.ui_style) {
            // The one that is not installed stays chosen.
            names.push(c.ui_style.clone());
        }
        let items: Vec<(String, &str)> = names
            .iter()
            .map(|id| (id.clone(), style_label(s, id)))
            .collect();
        let old = c.ui_style.clone();
        picker(
            ui,
            &s.ui_style,
            &mut c.ui_style,
            &items,
            items
                .iter()
                .position(|(v, _)| v == super::styles::package::CODE),
            |i| match super::styles::look(&items[i].0) {
                Some(look) => tr(look.about).into(),
                None if items[i].0 == super::styles::TUI => {
                    tr("Terminal grid with monospace text").into()
                }
                None => message("Apply the {style} interface style.", "style", items[i].1),
            },
        );
        if c.ui_style != old {
            // Each style keeps its own options; shows the ones of the new one.
            super::styles::switch(c, &old);
        }
        packages::show(ui, c, result);
        if !advanced(ui, &p, Tab::Appearance) {
            return;
        }
        toggle(
            ui,
            "Move and resize windows with Alt + mouse",
            &mut c.alt_mouse_window,
        );
        if visible(ui, &s.save_style) {
            let id = Id::new("new_style_name");
            let mut name = ui.data(|d| d.get_temp::<Option<String>>(id)).flatten();
            ui.horizontal_wrapped(|ui| match &mut name {
                None => {
                    if super::widgets::tool_text(ui, &p, &s.save_style).clicked() {
                        name = Some(String::new());
                        ui.memory_mut(|m| m.request_focus(id.with("edit")));
                    }
                    if super::widgets::tool_text(ui, &p, &s.export_style_spec).clicked() {
                        *result =
                            Some(SettingsAction::Notice(match super::styles::export_spec() {
                                Ok(path) => crate::i18n::message(
                                    &s.style_spec_saved,
                                    "path",
                                    &path.display().to_string(),
                                ),
                                Err(error) => {
                                    crate::i18n::message(&s.save_error, "error", &error.to_string())
                                }
                            }));
                    }
                }
                Some(text) => {
                    let edit = ui.add(
                        super::widgets::field(ui, text)
                            .id(id.with("edit"))
                            .hint_text(&s.style_name)
                            .desired_width(160_f32.min(ui.available_width())),
                    );
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if super::widgets::tool_text(ui, &p, &s.save).clicked() || enter {
                        match super::styles::save_as(text, c) {
                            Ok(()) => {
                                // The new style starts with the current options, without
                                // reading anything again.
                                c.ui_style = text.trim().to_owned();
                                name = None;
                            }
                            Err(error) => {
                                *result = Some(SettingsAction::Notice(crate::i18n::message(
                                    &s.save_error,
                                    "error",
                                    &error.to_string(),
                                )))
                            }
                        }
                    } else if super::widgets::tool_text(ui, &p, &s.cancel).clicked() {
                        name = None;
                    }
                }
            });
            ui.data_mut(|d| d.insert_temp(id, name));
        }
    });
    card(ui, &p, &s.theme, |ui| {
        if visible(ui, &s.theme) {
            super::themes::gallery(ui, c);
        }
        if !advanced(ui, &p, Tab::Appearance) {
            return;
        }
        let p = theme::palette(c);
        for (label, value, base) in [
            (&s.background, &mut c.bg_color, p.bg),
            (&s.foreground, &mut c.fg_color, p.fg),
            (&s.accent, &mut c.accent_color, p.accent),
            (
                &s.vim_showcmd,
                &mut c.vim_showcmd_color,
                p.fg.gamma_multiply(0.55),
            ),
        ] {
            theme_color(ui, s, label, value, base);
        }
    });
    card(ui, &p, "Transparency", |ui| {
        let mut modes = vec![(WindowBackdrop::Solid, "Off")];
        if super::styles::backdrop::supports_mica() {
            modes.push((WindowBackdrop::Mica, "Mica"));
        }
        if cfg!(windows) {
            modes.push((WindowBackdrop::Acrylic, "Acrylic"));
        }
        modes.push((WindowBackdrop::PlainAlpha, "Plain Alpha"));
        let mut mode = if c.window_backdrop == WindowBackdrop::Solid && c.window_opacity < 1. {
            WindowBackdrop::PlainAlpha
        } else {
            c.window_backdrop
        };
        if !modes.iter().any(|(v, _)| *v == mode) {
            modes.push((mode, "Unsupported on this OS"));
        }
        let old = mode;
        pick(ui, "Window Backdrop", &mut mode, &modes);
        if old != mode {
            c.window_backdrop = mode;
            if mode == WindowBackdrop::Solid {
                c.window_opacity = 1.;
            } else if matches!(mode, WindowBackdrop::PlainAlpha | WindowBackdrop::Acrylic)
                && c.window_opacity == 1.
            {
                // Turning it off takes the opacity back to 100%. Keeps the simple
                // transparency in sight if the glass of the system fails.
                c.window_opacity = 0.85;
            }
        }
        row(ui, "Window Opacity", |ui| {
            let was_opaque = !c.needs_alpha();
            slider(ui, &mut c.window_opacity, 0.0..=1.);
            if was_opaque && c.needs_alpha() {
                super::styles::backdrop::set_transparency(c, true);
            }
        });
        if !advanced(ui, &p, Tab::Appearance) {
            return;
        }
        row(ui, &s.backdrop_noise, |ui| {
            slider(ui, &mut c.backdrop_noise, 0.0..=1.);
        });
        toggle(ui, "PDF Transparency", &mut c.pdf_transparency);
        if c.pdf_transparency {
            toggle(
                ui,
                "PDF · Inherit Window Opacity",
                &mut c.pdf_match_interface_opacity,
            );
            if !c.pdf_match_interface_opacity {
                row(ui, "PDF Background Opacity", |ui| {
                    slider(ui, &mut c.pdf_opacity, 0.0..=1.);
                });
            }
        }
        toggle(
            ui,
            "Fast Mode Blocks · Inherit Window Opacity",
            &mut c.fast_blocks_inherit,
        );
        if !c.fast_blocks_inherit {
            row(ui, "Fast Mode Blocks Opacity", |ui| {
                slider(ui, &mut c.fast_blocks_opacity, 0.0..=1.);
            });
        }
    });
    if advanced(ui, &p, Tab::Appearance) {
        card(ui, &p, &s.window_card_title, |ui| {
            choice(
                ui,
                &s.controls,
                &mut c.window_controls_style,
                &[
                    ("auto", &s.match_style),
                    ("dots", &s.dots),
                    ("mac", &s.mac),
                    ("symbols", &s.symbols),
                ],
            );
            toggle(ui, &s.always_on_top, &mut c.always_on_top);
            pick(
                ui,
                &s.always_on_top_indicator,
                &mut c.always_on_top_indicator,
                &[
                    (PinIndicator::Glow, &s.pin_indicator_glow),
                    (PinIndicator::Circle, &s.pin_indicator_circle),
                ],
            );
        });
        card(ui, &p, &s.tabs_card, |ui| {
            toggles(
                ui,
                vec![
                    (&s.editor_tabs, &mut c.enable_editor_tabs),
                    (&s.viewer_tabs, &mut c.enable_viewer_tabs),
                ],
            );
        });
    }
    card(ui, &p, &s.typography, |ui| {
        let style_font = super::styles::active(c).default_ui_font().0;
        let default = crate::i18n::message(&s.style_default_font, "font", style_font);
        searchable_with_default(
            ui,
            s,
            &s.gui_font,
            &mut c.interface_font,
            true,
            Some(&default),
            crate::ui::fonts::families,
        );
        row(ui, &s.font_size, |ui| {
            slider(ui, &mut c.ui_font_size, 8.0..=96.0);
        });
        if !advanced(ui, &p, Tab::Appearance) {
            return;
        }
        let mut icons = vec![
            ("match", &*s.match_style),
            ("vector", &s.icons_vector),
            ("ascii", &s.icons_ascii),
            ("symbols", &s.icons_symbols),
        ];
        let packs = super::styles::icon_sets().into_iter();
        icons.extend(packs.map(|(style, pack)| (pack.name.as_str(), style)));
        choice(ui, &s.icon_style_label, &mut c.icon_style, &icons);
    });
    if !advanced(ui, &p, Tab::Appearance) {
        return;
    }
    if query(ui).is_empty() {
        heading(ui, &s.style_options);
    }
    let title = format!(
        "{} \u{2014} {}",
        s.style_options,
        style_label(s, &c.ui_style)
    );
    card(ui, &p, &title, |ui| style_options(ui, c, s));
}

/// The controls the active style declares in `schema()`; written in `styles/<id>.toml`.
fn style_options(ui: &mut Ui, c: &mut Config, s: &Strings) {
    use super::styles::{ParamKind, option_label, param_label, read, write};
    let style = super::styles::active(c);
    for spec in style.schema().iter().chain(super::styles::TAB_OPTIONS) {
        if let Some((key, value)) = spec.when
            && read(c, key).as_ref().and_then(|v| v.as_str()) != Some(value)
        {
            continue;
        }
        let label = param_label(s, spec.key);
        let Some(current) = read(c, spec.key) else {
            continue;
        };
        match spec.kind {
            ParamKind::Slider { min, max, integer } => {
                let mut value = current
                    .as_float()
                    .or_else(|| current.as_integer().map(|i| i as f64))
                    .unwrap_or(min);
                let before = value;
                row(ui, label, |ui| {
                    slider(ui, &mut value, min..=max);
                });
                if value != before {
                    let value = if integer {
                        toml::Value::Integer(value.round() as i64)
                    } else {
                        toml::Value::Float(value)
                    };
                    write(c, spec.key, &value);
                }
            }
            ParamKind::Toggle => {
                let mut value = current.as_bool().unwrap_or_default();
                toggle(ui, label, &mut value);
                if Some(value) != current.as_bool() {
                    write(c, spec.key, &toml::Value::Boolean(value));
                }
            }
            ParamKind::Select(options) => {
                let mut value = current.as_str().unwrap_or_default().to_owned();
                let items: Vec<(String, &str)> = options
                    .iter()
                    .map(|o| ((*o).to_owned(), option_label(s, o)))
                    .collect();
                let defaults = style.defaults();
                let default = defaults.get(spec.key).and_then(toml::Value::as_str);
                picker(
                    ui,
                    label,
                    &mut value,
                    &items,
                    options.iter().position(|v| Some(*v) == default),
                    |i| {
                        match options[i] {
                            "ascii" => "Use text characters for toolbar actions.",
                            "minimal" => "Use compact toolbar indicators.",
                            "fit_text" => "Size each tab to its title.",
                            "equal_width" => "Use the same configured width for all tabs.",
                            "always" => "Keep scrollbars visible.",
                            "hover" => "Reveal scrollbars on hover.",
                            "hidden" => "Hide scrollbars while keeping scrolling enabled.",
                            _ => items[i].1,
                        }
                        .into()
                    },
                );
                if Some(value.as_str()) != current.as_str() {
                    write(c, spec.key, &toml::Value::String(value));
                }
            }
        }
    }
}

/// What every format has: when to compile, the cache, the images and Fast Mode.
fn compilation(
    ui: &mut Ui,
    ctx: &Context,
    c: &mut Config,
    s: &Strings,
    result: &mut Option<SettingsAction>,
) {
    let p = c.clone();
    card(ui, &p, &s.latex_mode, |ui| {
        if visible(ui, &s.compile_on_save) {
            hover_row(ui, |ui| {
                super::widgets::auto_compile(ui, s, &mut c.auto_compile_on_save, c.auto_save)
            });
        }
        if c.has(Module::Fast) {
            toggle(ui, "Live preview strip", &mut c.live_preview_strip);
        }
        if c.has(Module::Fast) && visible(ui, &s.compiler_mode) {
            ui.horizontal(|ui| {
                for (mode, label) in [(false, &s.compiler_mode), (true, &s.toggle_preview)] {
                    if super::widgets::choice_button(ui, &p, label, c.inline_preview == mode)
                        .clicked()
                    {
                        c.inline_preview = mode;
                    }
                }
            });
        }
    });
    if advanced(ui, &p, Tab::Compilation) {
        card(ui, &p, &s.cache_options, |ui| {
            if visible(ui, &s.cache_options) {
                if super::widgets::info_badge(ui, &p, &s.cache_badge, &s.cache_info) {
                    ui.add(egui::Label::new(egui::RichText::new(&s.cache_info).weak()).wrap());
                }
                ui.horizontal_wrapped(|ui| {
                    use crate::compiler::runner;
                    if super::widgets::tool_text(ui, &p, &s.clean_build).clicked() {
                        *result = Some(SettingsAction::ClearProject);
                    }
                    let clear = super::widgets::tool_text(ui, &p, &s.clear_caches).clicked();
                    let id = Id::new("settings_cache_usage");
                    if super::widgets::tool_text(ui, &p, "Delete downloaded LaTeX packages")
                        .clicked()
                    {
                        let label = match runner::retex::clear() {
                            Ok(()) => tr("The LaTeX packages were deleted.").to_owned(),
                            Err(error) => format!("{}: {error}", s.cache_error),
                        };
                        ctx.data_mut(|data| data.insert_temp(id, label));
                    }
                    let cached = ctx.data(|data| data.get_temp::<String>(id));
                    let label = if !clear && let Some(label) = cached {
                        label
                    } else {
                        let result = if clear {
                            runner::clear_build_caches().and_then(|_| runner::cache_usage())
                        } else {
                            runner::cache_usage()
                        };
                        let label = match result {
                            Ok(bytes) => format!(
                                "{}: {:.1} {}",
                                s.cache_usage,
                                bytes as f64 / 1048576.,
                                s.cache_unit
                            ),
                            Err(error) => format!("{}: {}", s.cache_error, error),
                        };
                        ctx.data_mut(|data| data.insert_temp(id, label.clone()));
                        label
                    };
                    ui.weak(label);
                });
            }
            toggle(ui, &s.auto_prune_build_cache, &mut c.auto_prune_build_cache);
        });
    }
    if advanced(ui, &p, Tab::Compilation) && c.has(Module::Images) {
        images(ui, c, s);
    }
    if c.has(Module::Fast) {
        fast_mode(ui, c, s);
    }
}

fn images(ui: &mut Ui, c: &mut Config, s: &Strings) {
    let p = c.clone();
    card(ui, &p, &s.images, |ui| {
        if c.remember_project_state && visible(ui, &s.images) {
            ui.weak(&s.per_project_images);
        }
        row(ui, &s.image_default_dir, |ui| {
            ui.add(
                super::widgets::field(ui, &mut c.image_default_dir)
                    .id_salt("settings_image_default_dir")
                    .desired_width(ui.available_width()),
            );
        });
        row(ui, &s.image_default_width, |ui| {
            ui.add(
                super::widgets::field(ui, &mut c.image_default_width)
                    .id_salt("settings_image_default_width")
                    .desired_width(ui.available_width()),
            );
        });
        toggles(
            ui,
            vec![
                (
                    "Put a dropped image inside a figure",
                    &mut c.image_drop_figure,
                ),
                (&s.image_include_caption, &mut c.image_include_caption),
                (&s.image_include_label, &mut c.image_include_label),
            ],
        );
    });
}

fn fast_mode(ui: &mut Ui, c: &mut Config, s: &Strings) {
    let p = c.clone();
    card(ui, &p, &s.toggle_preview, |ui| {
        toggle(ui, &s.render, &mut c.fast_render_enabled);
        pick(
            ui,
            "Page view",
            &mut c.page_view,
            &[
                (PageView::Off, "Off"),
                (PageView::Single, "Single page"),
                (PageView::Beside, "Page beside the code"),
            ],
        );
        if !advanced(ui, &p, Tab::Compilation) {
            return;
        }
        if c.page_view != PageView::Off {
            row(ui, "Characters per line", |ui| {
                ui.add(egui::DragValue::new(&mut c.page_columns).range(40..=200));
            });
        }
        for (label, value) in [
            (&s.equation_alignment, &mut c.equation_alignment),
            (&s.title_alignment, &mut c.title_alignment),
            (&s.author_alignment, &mut c.author_alignment),
            (&s.date_alignment, &mut c.date_alignment),
            (&s.caption_alignment, &mut c.caption_alignment),
        ] {
            choice(
                ui,
                label,
                value,
                &[("center", &s.alignment_center), ("left", &s.alignment_left)],
            );
        }
        row(ui, &s.fast_comment_opacity, |ui| {
            slider(ui, &mut c.fast_comment_opacity, 0.15..=1.0);
        });
    });
}

/// The computer in the middle of a direct session: which one, when it is needed and what it
/// sees.
fn relay(ui: &mut Ui, relay: &mut String) {
    let kinds = [
        ("public", "Public"),
        ("none", "None"),
        ("https://", "Own address"),
    ];
    // Anything that is not one of the two words is an address.
    let kind = |relay: &str| match relay.trim() {
        "public" => "public",
        "none" => "none",
        _ => "https://",
    };
    let old = kind(relay);
    let mut now = old.to_owned();
    choice(
        ui,
        "Relay",
        &mut now,
        &kinds.map(|(id, name)| (id, tr(name))),
    );
    if now != old {
        *relay = now.clone();
    }
    let why = match now.as_str() {
        "public" => {
            "The relay of n0, the makers of iroh. Free, without an account and without a guarantee of service."
        }
        "none" => {
            "Only a direct connection. The most private choice; it may fail behind a firewall or a mobile network."
        }
        _ => {
            text_row(
                ui,
                "Address of the relay",
                relay,
                "https://relay.example.org",
            );
            "A relay on an own server. The invite carries the address, and the guests need no setting."
        }
    };
    if query(ui).is_empty() {
        let what = "A relay is a server that helps two computers find each other, and passes the encrypted traffic on when no direct path exists. It sees the network addresses, the times and the volume, never the text.";
        for text in [why, what] {
            ui.add(egui::Label::new(egui::RichText::new(tr(text)).weak()).wrap());
        }
    }
}

/// What only TeX has.
fn latex(ui: &mut Ui, c: &mut Config, s: &Strings) {
    let p = c.clone();
    card(ui, &p, &s.compile_tab, |ui| {
        toolchain_picker(ui, c, s);
        let mut items = vec![
            ("last_used", s.last_used.as_str()),
            (crate::recipes::AUTO_RECIPE, "Automatic"),
        ];
        items.extend(p.recipes.iter().map(|r| (r.name.as_str(), r.name.as_str())));
        let items: Vec<_> = items
            .into_iter()
            .map(|(id, label)| (id.to_owned(), label))
            .collect();
        picker(
            ui,
            &s.default_recipe,
            &mut c.active_recipe,
            &items,
            items
                .iter()
                .position(|(id, _)| id == crate::recipes::AUTO_RECIPE),
            |i| {
                if i == 0 {
                    "Reuse the last compilation recipe.".into()
                } else if i == 1 {
                    "Reads the document to choose the engine and the bibliography program.".into()
                } else {
                    format!("Compile with the {} recipe.", items[i].1)
                }
            },
        );
    });
    if !advanced(ui, &p, Tab::Latex) {
        return;
    }
    card(ui, &p, "Speed", |ui| {
        toggle(ui, &s.precompile_preamble, &mut c.precompile_preamble);
        if c.has(Module::Tikz) {
            toggle(ui, &s.tikz_externalize, &mut c.tikz_externalize);
        }
    });
    if c.has(Module::Tikz) {
        card(ui, &p, "Drawings", |ui| {
            let text = "Drawings are edited in another program, which does not come with texterm: TikZiT, KTikZ, TikzEdt or another.";
            ui.add(egui::Label::new(egui::RichText::new(tr(text)).weak()).wrap());
            if visible(ui, "Drawing program") {
                let find = || {
                    Some(crate::privacy::shown(crate::programs::drawing(
                        &c.drawing_program,
                    )?))
                };
                let key = ("drawing", &c.drawing_program);
                program_status(ui, c, key, "https://tikzit.github.io", find);
            }
            text_row(
                ui,
                "Drawing program",
                &mut c.drawing_program,
                "Detected automatically. Or paste the path of the program",
            );
        });
    }
    card(ui, &p, &s.draft_options, |ui| {
        toggles(
            ui,
            vec![
                (&s.draft_show_images, &mut c.draft_show_images),
                (&s.draft_show_tikz, &mut c.draft_show_tikz),
                (&s.draft_show_tables, &mut c.draft_show_tables),
                (&s.draft_show_listings, &mut c.draft_show_listings),
                (&s.draft_resolve_references, &mut c.draft_resolve_references),
            ],
        );
    });
    if !c.has(Module::Images) {
        return;
    }
    card(ui, &p, &s.images, |ui| {
        choice(
            ui,
            &s.image_placement,
            &mut c.image_placement,
            &["htbp", "H", "ht", "hb", "h!", "tbp", "p"].map(|v| (v, v)),
        );
    });
}

/// Where a program is, or how to get it. Looks again every few seconds.
pub(super) fn program_status(
    ui: &mut Ui,
    c: &Config,
    key: impl std::hash::Hash + std::fmt::Debug,
    site: &str,
    find: impl FnOnce() -> Option<String>,
) -> bool {
    let id = Id::new(("program_status", key, crate::privacy::hides_user()));
    let now = ui.input(|i| i.time);
    let known = ui.data(|d| d.get_temp::<(f64, Option<String>)>(id));
    let status = known.filter(|(at, _)| now - *at < 10.).unwrap_or_else(|| {
        let status = (now, find());
        ui.data_mut(|d| d.insert_temp(id, status.clone()));
        status
    });
    let p = theme::palette(c);
    let is_found = status.1.is_some();
    ui.horizontal_wrapped(|ui| match status.1 {
        Some(found) => {
            let text = egui::RichText::new(found)
                .monospace()
                .color(ui.visuals().hyperlink_color);
            ui.add(egui::Label::new(text).wrap().selectable(true));
        }
        None => {
            ui.colored_label(p.warning, tr("Not found on this computer"));
            if !site.is_empty() {
                ui.hyperlink_to(site.trim_start_matches("https://"), site);
            }
        }
    });
    is_found
}
/// A field for a path or an option, with what it stands for when empty.
fn text_row(ui: &mut Ui, label: &str, value: &mut String, empty: &str) {
    row(ui, label, |ui| {
        let width = ui.available_width();
        super::widgets::path_field(ui, label, value, |field| {
            field.hint_text(tr(empty)).desired_width(width)
        });
    });
}

pub(super) fn typst_program(ui: &mut Ui, c: &Config) {
    let find = || {
        Some(crate::privacy::shown(crate::programs::find(
            "typst",
            &c.typst_program,
        )?))
    };
    let key = ("typst", &c.typst_program);
    program_status(ui, c, key, "https://typst.app/open-source", find);
}
/// Pandoc and what it writes the PDF with.
pub(super) fn pandoc_program(ui: &mut Ui, c: &Config) {
    use crate::compiler::runner::markup;
    let pandoc = || {
        Some(crate::privacy::shown(crate::programs::find(
            "pandoc",
            &c.pandoc_program,
        )?))
    };
    let key = ("pandoc", &c.pandoc_program);
    program_status(ui, c, key, "https://pandoc.org", pandoc);
    let key = (
        "engine",
        &c.markdown_engine,
        &c.typst_program,
        c.distribution(),
    );
    program_status(ui, c, key, "", || {
        let (engine, path) = markup::pdf_engine(c)?;
        Some(format!("{engine} → PDF  ({})", crate::privacy::shown(path)))
    });
}

fn typst_and_markdown(ui: &mut Ui, c: &mut Config) {
    use crate::compiler::runner::markup::{self, Backend};
    let p = c.clone();
    if c.has(Module::Typst) {
        card(ui, &p, "Typst", |ui| {
            if visible(ui, "Typst program") {
                typst_program(ui, c);
            }
            text_row(
                ui,
                "Typst program",
                &mut c.typst_program,
                "Detected automatically",
            );
            if query(ui).is_empty() {
                ui.weak(tr("Fast Mode is not available for Typst; with compilation on save, its PDF serves as the preview."));
            }
            if !advanced(ui, &p, Tab::Markup) {
                return;
            }
            text_row(
                ui,
                "Fonts folder (--font-path)",
                &mut c.typst_font_path,
                "None",
            );
            text_row(
                ui,
                "Root folder (--root)",
                &mut c.typst_root,
                "The folder of the project",
            );
            choice(
                ui,
                "PDF standard (--pdf-standard)",
                &mut c.typst_pdf_standard,
                &[
                    ("", tr("None")),
                    ("1.7", "PDF 1.7"),
                    ("a-2b", "PDF/A-2b"),
                    ("a-3b", "PDF/A-3b"),
                    ("ua-1", "PDF/UA-1"),
                ],
            );
            text_row(ui, "Features (--features)", &mut c.typst_features, "None");
        });
    }
    if !c.has(Module::MarkdownPdf) {
        return;
    }
    card(ui, &p, "Markdown", |ui| {
        if visible(ui, "Pandoc program") {
            pandoc_program(ui, c);
        }
        text_row(
            ui,
            "Pandoc program",
            &mut c.pandoc_program,
            "Detected automatically",
        );
        let mut engines = vec![("auto", tr("Automatic"))];
        engines.extend(markup::ENGINES.map(|engine| (engine, engine)));
        choice(ui, "PDF engine", &mut c.markdown_engine, &engines);
        choice(
            ui,
            "PDF appearance",
            &mut c.markdown_style,
            &super::status_bar::MARKDOWN_STYLES.map(|(id, name)| (id, tr(name))),
        );
        if !advanced(ui, &p, Tab::Markup) {
            return;
        }
        text_row(
            ui,
            "Custom appearance file",
            &mut c.markdown_style_file,
            "None",
        );
        if visible(ui, "Custom appearance file") {
            let engine = match c.markdown_engine.as_str() {
                "auto" => markup::pdf_engine(c).map_or("lualatex", |(engine, _)| engine),
                engine => engine,
            };
            ui.weak(tr(match markup::backend(engine) {
                    Backend::Tex => "This engine is TeX: it reads a .tex file with commands for the preamble. CSS works only with weasyprint and wkhtmltopdf.",
                    Backend::Typst => "This engine is Typst: it reads a .typ file with set and show rules. CSS works only with weasyprint and wkhtmltopdf.",
                    Backend::Html => "This engine reads HTML: use a .css file.",
                }));
            ui.weak(tr("A .yaml file with Pandoc settings is accepted by every engine. The document header takes precedence."));
        }
    });
}

fn pdf(ui: &mut Ui, c: &mut Config, s: &Strings) {
    let p = c.clone();
    card(ui, &p, &s.pdf_display, |ui| {
        choice(
            ui,
            &s.pdf_layout,
            &mut c.pdf_view_mode,
            &[("single", &s.pdf_single), ("continuous", &s.pdf_continuous)],
        );
        if !advanced(ui, &p, Tab::Pdf) {
            return;
        }
        toggle(ui, &s.pdf_border, &mut c.pdf_show_border);
        choice(
            ui,
            "PDF scrollbar",
            &mut c.pdf_scrollbar,
            &[
                ("hover", tr("On hover")),
                ("always", tr("Always")),
                ("hidden", tr("Hidden")),
            ],
        );
        choice(
            ui,
            &s.pdf_strip,
            &mut c.pdf_status_mode,
            &[
                ("theme", &s.match_theme),
                ("canvas", &s.match_canvas),
                ("page", &s.pdf_match),
            ],
        );
    });
    card(ui, &p, "Jumps between text and PDF", |ui| {
        toggles(
            ui,
            vec![
                (
                    "Double click on the PDF: type right away in the editor",
                    &mut c.synctex_focus_editor,
                ),
                (
                    "Double click on the text: move the keyboard to the PDF",
                    &mut c.synctex_focus_pdf,
                ),
            ],
        );
        if advanced(ui, &p, Tab::Pdf) {
            row(ui, "Color that marks the word", |ui| {
                ui.color_edit_button_srgba_unmultiplied(&mut c.synctex_color);
            });
        }
    });
    card(ui, &p, &s.pdf_colors, |ui| {
        picker(
            ui,
            "Shader",
            &mut c.pdf_aged_paper,
            &[(false, "Off"), (true, "Aged paper")],
            Some(0),
            |_| String::new(),
        );
        toggles(
            ui,
            vec![
                (&s.recolor, &mut c.pdf_recolor_enabled),
                (&s.invert_colors, &mut c.pdf_invert_colors),
            ],
        );
        if !advanced(ui, &p, Tab::Pdf) {
            return;
        }
        for (label, color, follow) in [
            (
                &s.foreground,
                &mut c.pdf_fg_color,
                &mut c.pdf_fg_match_theme,
            ),
            (
                &s.background,
                &mut c.pdf_bg_color,
                &mut c.pdf_bg_match_theme,
            ),
        ] {
            if visible(ui, label) {
                ui.add_enabled_ui(c.pdf_recolor_enabled, |ui| {
                    hover_row(ui, |ui| {
                        row_body(ui, label, |ui| {
                            ui.horizontal(|ui| {
                                ui.add_enabled_ui(!*follow, |ui| {
                                    ui.color_edit_button_srgba_unmultiplied(color);
                                });
                                super::widgets::toggle(ui, &s.match_theme, follow);
                            });
                        })
                    });
                });
            }
        }

        row(ui, &s.pdf_selection_color, |ui| {
            ui.color_edit_button_srgba_unmultiplied(&mut c.pdf_selection_color);
        });
    });
    if advanced(ui, &p, Tab::Pdf) {
        card(ui, &p, &s.canvas, |ui| {
            toggle(ui, &s.match_theme, &mut c.pdf_canvas_match_theme);
            if !c.pdf_canvas_match_theme {
                toggle(ui, &s.pdf_match, &mut c.pdf_canvas_match_bg);
            }
            if !c.pdf_canvas_match_theme && !c.pdf_canvas_match_bg {
                row(ui, &s.background, |ui| {
                    ui.color_edit_button_srgba_unmultiplied(&mut c.pdf_canvas_color);
                });
            }
        });
    }
}

/// The search field at the top of the column. Gives back what is searched, in lower case
/// and without accents.
fn search_field(ui: &mut Ui, s: &Strings) -> String {
    let id = Id::new("settings_search_text");
    let mut search = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
    ui.add(
        super::widgets::field(ui, &mut search)
            .id("settings_search".into())
            .hint_text(&s.settings_search)
            .margin(egui::vec2(10., 6.))
            .desired_width(f32::INFINITY),
    );
    let q = super::finder::plain(search.trim());
    ui.data_mut(|d| {
        d.insert_temp(id, search);
        d.insert_temp(Id::new(QUERY), q.clone());
    });
    q
}

/// The tabs. The ones of a sleeping module do not appear.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Hash)]
pub enum Tab {
    #[default]
    General,
    Modules,
    Editor,
    Appearance,
    Layout,
    Compilation,
    Latex,
    Markup,
    Pdf,
    Git,
    Ai,
    Collaboration,
}

impl Tab {
    /// Its name in `config.toml`.
    fn key(self) -> String {
        format!("{self:?}").to_lowercase()
    }
}

/// Each tab: the icon, the name and whether its module is awake.
fn tabs<'a>(c: &Config, s: &'a Strings) -> Vec<(Tab, &'static str, &'a str)> {
    let has_markup = c.has(Module::Typst) || c.has(Module::MarkdownPdf);
    let markup_icon = match c.has(Module::MarkdownPdf) {
        true => "markdown",
        false => "typst",
    };
    let all = [
        (Tab::General, "sliders", s.general.as_str(), true),
        (Tab::Modules, "modules", "Modules", true),
        (Tab::Editor, "code", &s.editor_tab, true),
        (Tab::Appearance, "palette", &s.appearance_tab, true),
        (Tab::Layout, "panel_left", "Layout", true),
        (Tab::Compilation, "play", &s.compile_tab, true),
        (Tab::Latex, "tex", "LaTeX", c.has(Module::Latex)),
        (Tab::Markup, markup_icon, c.modules.markup_tab(), has_markup),
        (Tab::Pdf, "pdf", &s.pdf_viewer_tab, c.has(Module::Pdf)),
        (Tab::Git, "branch", "Git", c.has(Module::Git)),
        (Tab::Ai, "ai", &s.ai_assistant, c.has(Module::Ai)),
        (
            Tab::Collaboration,
            "people",
            "Collaboration",
            c.has(Module::Collab),
        ),
    ];
    all.into_iter()
        .filter(|(.., on)| *on)
        .map(|(tab, icon, name, _)| (tab, icon, name))
        .collect()
}

pub fn show(
    ctx: &Context,
    c: &mut Config,
    s: &Strings,
    tab: &mut Tab,
    models: &mut super::widgets::Models,
    collab: &mut Collaboration,
) -> Option<SettingsAction> {
    let shortcut = ctx.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::S));
    let mut result = None;
    let p = theme::palette(c);
    let style = super::styles::active(c);
    let is_graphic = !style.is_terminal();
    let mut frame = style.modal_frame(&ctx.global_style(), p);
    let skin = style.skin();
    let look = skin.look().settings;
    let (mut margin, mut pad, mut wanted) = (0., 0., egui::vec2(760., f32::INFINITY));
    if is_graphic {
        let tall = (super::window_controls::free(ctx, c).y * 0.8).max(720.);
        let [width, height] = look.size;
        wanted = egui::vec2(width, if height > 0. { height } else { tall });
        (margin, pad) = (look.margin, look.pad);
        frame = skin.settings_frame(frame, p);
        // The column of the tabs goes to the edge of the window.
        frame.inner_margin = egui::Margin::ZERO;
    }
    let room = super::window_controls::free(ctx, c) - frame.total_margin().sum();
    let size = room.min(wanted).max(egui::Vec2::ZERO);
    let modal = egui::Modal::new("settings".into())
        .area(egui::Modal::default_area("settings".into()).fade_in(false))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_max_height(size.y);
            ui.set_width(size.x);
            ui.visuals_mut().weak_text_color = Some(if is_graphic { p.soft } else { p.muted });
            let tabs = tabs(c, s);
            if tabs.iter().all(|(own, ..)| own != tab) {
                *tab = Tab::Modules;
            }
            let (mut whole, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let inside = |rect: egui::Rect| egui::UiBuilder::new().max_rect(rect);
            let painter = ui.painter().clone();
            let b = super::styles::graphic::Brush {
                painter: &painter,
                p,
            };
            if is_graphic {
                skin.settings(b, whole);
                whole = whole.shrink(look.inset);
                skin.menu_visuals(ui.visuals_mut(), p);
            }
            let search = (is_graphic && look.has_search_bar).then(|| {
                let (title, rest) = whole.split_top_bottom_at_y(whole.top() + style.tab_height(c));
                ui.painter()
                    .rect_filled(title, frame.corner_radius, p.frame);
                ui.scope_builder(inside(title.shrink2(egui::vec2(8., 0.))), |ui| {
                    let (_, close) = super::shell::pane_title(ui, c, tr("Settings"), |ui| {
                        super::shell::title_button(ui, c, "close", &s.close, false)
                    });
                    if close.clicked() {
                        result = Some(SettingsAction::Cancel);
                    }
                });
                let under = rest.top() + style.row_height(c) + 28.;
                let (bar, content) = rest.split_top_bottom_at_y(under);
                whole = content;
                ui.scope_builder(inside(bar.shrink(10.)), |ui| search_field(ui, s))
                    .inner
            });
            let names = tabs.iter().map(|(.., name)| *name);
            let rail_width = (super::widgets::rows_width(ui, names) + 28.)
                .max(if is_graphic { 212. } else { 150. })
                .min(size.x * 0.4);
            let (rail, page) = whole.split_left_right_at_x(whole.left() + rail_width);
            if is_graphic {
                let corners = egui::CornerRadius {
                    ne: 0,
                    se: 0,
                    ..frame.corner_radius
                };
                skin.settings_rail(b, rail, corners);
                let text = page.with_max_y(page.bottom() - style.row_height(c) - 20.);
                skin.settings_page(b, text);
            }
            ui.painter()
                .vline(rail.right(), rail.y_range(), (1., p.border));
            let column = rail
                .shrink2(egui::vec2(pad, pad))
                .with_max_x(rail.right() - pad.max(6.));
            let q = ui
                .scope_builder(inside(column), |ui| {
                    let q = search.unwrap_or_else(|| {
                        let q = search_field(ui, s);
                        ui.add_space(8.);
                        q
                    });
                    egui::ScrollArea::vertical()
                        .id_salt("settings_rail")
                        .show(ui, |ui| {
                            let air = if is_graphic { look.gap } else { 0. };
                            ui.spacing_mut().item_spacing.y = air;
                            for (own, icon, name) in &tabs {
                                let is_on = own == tab && q.is_empty();
                                if super::shell::nav_row(ui, c, icon, name, is_on).clicked() {
                                    *tab = *own;
                                    let text = Id::new("settings_search_text");
                                    ui.data_mut(|d| d.remove_temp::<String>(text));
                                }
                            }
                        });
                    q
                })
                .inner;
            let searching = !q.is_empty();
            let left = if is_graphic { margin + 4. } else { 10. };
            let page = egui::Rect::from_min_max(
                page.min + egui::vec2(left, margin),
                page.max - egui::vec2(margin, margin * 0.75),
            );
            let row = style.row_height(c);
            let air = if is_graphic { look.footer } else { 6. };
            let footer = row.ceil() + air;
            let (body, foot) = page.split_top_bottom_at_y(page.bottom() - footer);
            ui.scope_builder(inside(body), |ui| {
                {
                    let name = tabs.iter().find(|(own, ..)| own == tab);
                    let name = name.map_or("", |(.., name)| *name);
                    let title = if searching { "Search results" } else { name };
                    let size = if is_graphic { 22. / 13. } else { 1. };
                    let font = super::fonts::strong(ui.ctx(), c.ui_font_size * size);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(tr(title)).font(font));
                        let right = egui::Layout::right_to_left(egui::Align::Center);
                        ui.with_layout(right, |ui| {
                            if !searching {
                                advanced_switch(ui, c, *tab);
                            }
                        });
                    });
                    ui.add_space(2.);
                }
                let width = ui.available_width();
                super::widgets::hover_scrollbar(ui, c.scrollbar_width);
                let scroll_id = Id::new(("settings_offset", *tab, searching));
                let offset = ui
                    .data(|d| d.get_temp::<f32>(scroll_id))
                    .unwrap_or_default();
                let scrolled = egui::ScrollArea::vertical()
                    .vertical_scroll_offset(offset)
                    .id_salt(("settings_body", *tab, searching))
                    .min_scrolled_height(0.)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width().min(width));
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        if !searching && *tab != Tab::Collaboration {
                            ui.data_mut(|d| d.remove::<bool>(Id::new(IP_VISIBLE)));
                        }
                        for (page, ..) in tabs.iter().filter(|(own, ..)| searching || own == tab) {
                            match page {
                                Tab::General => general(ui, c, s, &mut result),
                                Tab::Modules => modules_page::show(ui, c),
                                Tab::Editor => editor(ui, c, s, &mut result),
                                Tab::Appearance => appearance(ui, c, s, &mut result),
                                Tab::Layout => layout_page::show(ui, c),
                                Tab::Compilation => compilation(ui, ctx, c, s, &mut result),
                                Tab::Latex => latex(ui, c, s),
                                Tab::Markup => typst_and_markdown(ui, c),
                                Tab::Pdf => pdf(ui, c, s),
                                Tab::Git => git_settings(ui, c, collab),
                                Tab::Ai => integrations(ui, c, s, models),
                                Tab::Collaboration => collaboration(ui, c, collab, &mut result),
                            }
                        }
                    });
                ui.data_mut(|d| d.insert_temp(scroll_id, scrolled.state.offset.y));
            });
            let bottom = egui::Layout::right_to_left(egui::Align::Max);
            ui.scope_builder(inside(foot).layout(bottom), |ui| {
                let is_port_valid = valid_port(ctx, c);
                let can_save = c.valid_width() && is_port_valid;
                let save =
                    ui.add_enabled_ui(can_save, |ui| super::widgets::primary(ui, c, &s.save));
                if save.inner.clicked() || (shortcut && can_save) {
                    result = Some(SettingsAction::Save)
                }
                if super::widgets::tool_text(ui, c, &s.cancel).clicked() {
                    result = Some(SettingsAction::Cancel)
                }
                if !is_port_valid {
                    ui.colored_label(ui.visuals().error_fg_color, "Check Collaboration port");
                } else if !c.valid_width() {
                    ui.label(&s.width_error);
                }
            });
        });
    ctx.data_mut(|d| d.remove_temp::<String>(Id::new(QUERY)));
    let result = result.or_else(|| modal.should_close().then_some(SettingsAction::Cancel));
    if matches!(result, Some(SettingsAction::Save | SettingsAction::Cancel)) {
        ctx.data_mut(|d| {
            d.remove_temp::<String>(Id::new(PORT_INPUT));
            d.remove_temp::<String>(Id::new("settings_search_text"));
            d.remove_temp::<Option<String>>(Id::new("new_style_name"));
            d.remove::<bool>(Id::new(IP_VISIBLE));
        });
        packages::forget(ctx);
    }
    if result.is_some() || *tab != Tab::Ai {
        *models = Default::default();
        ctx.data_mut(|d| d.remove::<bool>("show_api_key".into()));
    }
    if result.is_some() || *tab != Tab::Compilation {
        ctx.data_mut(|data| data.remove::<String>(Id::new("settings_cache_usage")));
    }
    result
}

pub(super) fn theme_picker(ui: &mut Ui, c: &mut Config, s: &Strings) {
    let names: Vec<_> = theme::all().into_iter().map(|(name, _)| name).collect();
    let default = Config::default().theme;
    let mut chosen = theme::current(c).to_owned();
    let items: Vec<_> = names.iter().map(|n| (n.clone(), n.as_str())).collect();
    picker(
        ui,
        &s.theme,
        &mut chosen,
        &items,
        names.iter().position(|v| v == &default),
        |i| format!("Apply the {} color palette.", names[i]),
    );
    if chosen != theme::current(c) {
        theme::choose(c, &chosen);
    }
}
/// The folder of the first TeX engine found, according to the distribution.
pub(super) fn tex_folder(c: &Config) -> Option<std::path::PathBuf> {
    use crate::compiler::{detect, runner};
    if detect::uses_retex(c) {
        return runner::retex::program()?.parent().map(Into::into);
    }
    let folders = match c.distribution() {
        "Custom" => vec![c.tex_custom_bin_dir.trim().into()],
        "Auto" => std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect(),
        name => {
            let installed = runner::distribution::installed().into_iter();
            installed
                .filter(|(own, _)| *own == name || name == runner::retex::NAME)
                .map(|(_, folder)| folder)
                .collect()
        }
    };
    let is_program = |path: &std::path::Path| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let data = path.metadata();
            data.is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        }
        #[cfg(not(unix))]
        path.is_file()
    };
    folders.into_iter().find(|folder| {
        let engines = ["lualatex", "pdflatex", "xelatex", "tectonic"];
        !folder.as_os_str().is_empty()
            && engines.iter().any(|name| {
                is_program(&folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)))
            })
    })
}

/// What to know before choosing: the name, the difference, the weight and the page.
const ENGINES: [(&str, &str, &str, &str); 3] = [
    ("retex", "Small and fast, but it is new.", "", ""),
    (
        tex::TEX_LIVE,
        "Complete, but the download and the installation take long.",
        "About 5.8 GB to download and 11 GB on the disk.",
        "https://tug.org/texlive",
    ),
    (
        tex::MIKTEX,
        "Also downloads packages on demand, but compiles more slowly.",
        "About 150 MB to download, and then each package on first use.",
        "https://miktex.org/download",
    ),
];

/// Says whether a folder is open, which can then have an engine of its own.
pub fn set_has_project(ctx: &Context, has_project: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::new("settings_has_project"), has_project));
}

/// Which programs of TeX compile, and where they are.
pub(super) fn toolchain_picker(ui: &mut Ui, c: &mut Config, s: &Strings) {
    let items = [
        ("retex", "retex"),
        (tex::TEX_LIVE, &s.tex_live),
        (tex::MIKTEX, &s.tex_miktex),
        ("Auto", &s.tex_auto),
        ("Custom", &s.tex_custom),
    ];
    choice(ui, &s.tex_distribution, &mut c.tex_distribution, &items);
    let has_project = ui.data(|d| d.get_temp::<bool>(Id::new("settings_has_project")));
    if has_project == Some(true) && c.remember_project_state {
        let mut own = c.project_tex_distribution.clone().unwrap_or_default();
        let inherited = [("", tr("The same as in the settings"))];
        let items: Vec<_> = inherited.into_iter().chain(items).collect();
        choice(ui, "TeX distribution of this project", &mut own, &items);
        c.project_tex_distribution = Some(own).filter(|own| !own.is_empty());
    }
    if c.distribution() == "Custom" {
        row(ui, &s.tex_bin, |ui| {
            let path = &mut c.tex_custom_bin_dir;
            super::widgets::path_field(ui, "tex_custom_bin_dir", path, |field| field);
        });
    }
    for engine in ENGINES {
        if visible(ui, engine.0) {
            tex_engine(ui, c, engine);
        }
    }
    choice(
        ui,
        "LaTeX packages that retex lacks",
        &mut c.latex_downloads,
        &[
            ("ask", tr("Ask before downloading")),
            ("always", tr("Download without asking")),
            ("never", tr("Never download")),
        ],
    );
}

fn tex_engine(ui: &mut Ui, c: &Config, (name, about, weight, site): (&str, &str, &str, &str)) {
    use crate::{
        compiler::runner::{distribution, retex},
        integrations::dictionaries::Download,
    };
    ui.add_space(4.);
    ui.strong(name);
    ui.add(egui::Label::new(egui::RichText::new(tr(about)).weak()).wrap());
    let is_found = program_status(ui, c, ("tex", name), site, || {
        let folder = match name {
            retex::NAME => retex::program(),
            _ => distribution::installed()
                .into_iter()
                .find_map(|(own, folder)| (own == name).then_some(folder)),
        };
        folder.map(crate::privacy::shown)
    });
    if name == retex::NAME {
        if is_found && !retex::has_packages() {
            ui.weak(tr(
                "The basic packages are not installed: the first document downloads what it needs.",
            ));
        }
        return;
    }
    if is_found {
        return;
    }
    ui.weak(tr(weight));
    if !tex::IS_AVAILABLE {
        return;
    }
    let name = match name {
        tex::TEX_LIVE => tex::TEX_LIVE,
        _ => tex::MIKTEX,
    };
    ui.push_id(name, |ui| {
        ui.horizontal_wrapped(|ui| match tex::state(name) {
            Some(Download::Running) => {
                ui.spinner();
                ui.weak(tr("The installer is being prepared."));
            }
            Some(Download::Done) => {
                ui.weak(tr("The installation continues in its own window."));
            }
            failed => {
                if super::widgets::tool_text(ui, c, "Install").clicked() {
                    tex::start(ui.ctx(), name);
                }
                if let Some(Download::Failed(reason)) = failed {
                    let reason = crate::privacy::message(&reason);
                    ui.colored_label(ui.visuals().error_fg_color, reason);
                }
            }
        });
    });
}
