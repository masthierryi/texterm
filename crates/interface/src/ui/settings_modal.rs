use crate::i18n::tr;
use crate::{
    config::{Config, F4Action, GitMode, PaneSide, PinIndicator, WindowBackdrop},
    i18n::Strings,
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

/// Whether a setting labelled `label` passes the search filter. While searching,
/// the first match of a section prints that section's heading.
fn visible(ui: &mut Ui, label: &str) -> bool {
    let q = query(ui);
    if q.is_empty() {
        return true;
    }
    let hit = [label, tr(label)]
        .iter()
        .any(|text| text.to_lowercase().contains(&q));
    if hit && let Some(title) = ui.data_mut(|d| d.remove_temp::<String>(Id::new(PENDING))) {
        heading(ui, &title);
    }
    hit
}

/// Whether options few people need are listed. A search always finds them.
fn advanced(ui: &Ui, c: &Config) -> bool {
    c.advanced_settings || !query(ui).is_empty()
}

fn heading(ui: &mut Ui, title: &str) {
    ui.add_space(6.);
    let color = ui.visuals().selection.stroke.color;
    ui.label(egui::RichText::new(tr(title)).strong().color(color));
    ui.add_space(2.);
}

/// A titled section framed by one `theme.border` pixel. While searching, sections
/// collapse into a flat list of matches.
fn card(ui: &mut Ui, c: &Config, title: &str, body: impl FnOnce(&mut Ui)) {
    if !query(ui).is_empty() {
        let matched = [title, tr(title)]
            .iter()
            .any(|text| text.to_lowercase().contains(&query(ui)));
        if matched {
            // A matching section title reveals the whole section.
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

/// Runs `body` and tints its area while the pointer is over it, when the
/// active style highlights Settings rows.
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
    if ui.available_width() < 310. {
        ui.add(egui::Label::new(label).wrap());
        ui.spacing_mut().text_edit_width = ui.available_width();
        control(ui);
        return;
    }
    let control_w = (ui.available_width() * 0.48).min(260.);
    let label_w = ui.available_width() - control_w - ui.spacing().item_spacing.x;
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(label_w, ui.spacing().interact_size.y),
            egui::Layout::top_down(egui::Align::Min),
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
                control(ui);
                #[cfg(any(test, feature = "testing"))]
                {
                    let rect = ui.min_rect();
                    ui.data_mut(|d| {
                        d.get_temp_mut_or_default::<Vec<egui::Rect>>("settings_controls".into())
                            .push(rect)
                    });
                }
            },
        );
    });
}

fn toggle(ui: &mut Ui, label: &str, value: &mut bool) {
    if visible(ui, label) {
        hover_row(ui, |ui| super::widgets::toggle(ui, label, value));
    }
}

/// Dense checkbox groups in two columns.
fn toggles(ui: &mut Ui, items: Vec<(&str, &mut bool)>) {
    let shown: Vec<_> = items
        .into_iter()
        .filter(|(label, _)| visible(ui, label))
        .collect();
    if shown.is_empty() {
        return;
    }
    if ui.available_width() < 460. {
        for (label, value) in shown {
            super::widgets::toggle(ui, label, value);
        }
        return;
    }
    let half = shown.len().div_ceil(2);
    let mut shown = shown;
    let right = shown.split_off(half);
    ui.columns(2, |cols| {
        for (label, value) in shown {
            super::widgets::toggle(&mut cols[0], label, value);
        }
        for (label, value) in right {
            super::widgets::toggle(&mut cols[1], label, value);
        }
    });
}

fn slider<T: egui::emath::Numeric>(
    ui: &mut Ui,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
) -> egui::Rect {
    let control_w = ui.available_width();
    let numeric_w = (ui.text_style_height(&egui::TextStyle::Button) * 3.).min(control_w * 0.55);
    let height = ui.spacing().interact_size.y;
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = control_w - numeric_w - ui.spacing().item_spacing.x;
        let track = ui.add(egui::Slider::new(value, range.clone()).show_value(false));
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

fn side_picker(
    ui: &mut Ui,
    label: &str,
    value: &mut crate::config::PaneSide,
    items: &[(crate::config::PaneSide, &str)],
) {
    row(ui, label, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            let w = ui.available_width() / 2.;
            for &(side, text) in items {
                if ui
                    .add_sized(
                        [w, ui.spacing().interact_size.y],
                        egui::Button::new(text).selected(*value == side),
                    )
                    .clicked()
                {
                    *value = side;
                }
            }
        });
    });
}
trait SettingOption: Clone + PartialEq + Default {
    fn description(&self) -> &'static str;
}
impl SettingOption for GitMode {
    fn description(&self) -> &'static str {
        match self {
            Self::Simple => "Use the simplified Git workflow.",
            Self::Advanced => "Show advanced Git controls.",
            Self::Disabled => "Disable Git integration.",
        }
    }
}
impl SettingOption for crate::config::CollabBindMode {
    fn description(&self) -> &'static str {
        match self {
            Self::Localhost => "Listen only on this computer.",
            Self::Tailscale => "Listen on the Tailscale network.",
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
impl SettingOption for F4Action {
    fn description(&self) -> &'static str {
        match self {
            Self::Default => "Toggle tab visibility.",
            Self::None => "Leave the key unassigned.",
            Self::ToggleProblems => "Show or hide the Problems panel.",
            Self::ToggleProjectTree => "Show or hide the project tree.",
            Self::CompileDraft => "Run a draft compilation.",
            Self::OpenAi => "Open the AI assistant.",
            Self::OpenGit => "Open the Git panel.",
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
            super::widgets::options_popup(&button, &names, selected, width, default, describe)
        {
            *value = items[index].0.clone();
        }
    });
}

/// The first item is the default, as in `Config::parse`.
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
            "Auto" => "Detect the TeX distribution from the compiler.".into(),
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

/// A dropdown with a filter box. `list` runs once when the popup opens, so a
/// slow source (a disk scan) is not repeated every frame. With `typefaces`,
/// each entry renders in its own font.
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

/// `searchable` with an optional first entry that stores an empty value
/// (`default` is its caption, e.g. "Style default (Segoe UI)").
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
        super::widgets::dropdown(&button)
            .width(width.max(220.))
            .show(|ui| {
                super::widgets::dropdown_spacing(ui);
                let mut filter = ui
                    .data(|d| d.get_temp::<String>(filter_id))
                    .unwrap_or_default();
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut filter)
                        .id(filter_id.with("edit"))
                        .hint_text(&s.settings_search)
                        .desired_width(f32::INFINITY),
                );
                if button.clicked() {
                    edit.request_focus();
                }
                let items = ui
                    .data(|d| d.get_temp::<Vec<String>>(id))
                    .unwrap_or_default();
                let needle = filter.to_lowercase();
                let shown: Vec<_> = items
                    .iter()
                    .filter(|name| name.to_lowercase().contains(&needle))
                    .collect();
                ui.add_space(4.);
                let height = super::widgets::row_height(ui);
                if let Some(caption) = default {
                    let response = super::widgets::described_row(
                        ui,
                        caption,
                        true,
                        value.is_empty(),
                        None,
                        None,
                    );
                    if response.hovered() {
                        preview = caption.to_owned();
                    }
                    if response.clicked() {
                        value.clear();
                        ui.close();
                    }
                }
                egui::ScrollArea::vertical().max_height(260.).show_rows(
                    ui,
                    height,
                    shown.len(),
                    |ui, range| {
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
                    },
                );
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
            if ui.checkbox(&mut follow, &s.follow_theme).changed() {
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

/// The languages to choose from: file name and name shown.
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
        super::styles::MODERN => &s.style_modern,
        _ => id,
    }
}

fn git_settings(ui: &mut Ui, c: &mut Config, collab_loaded: bool, state: &Collaboration) {
    card(ui, &c.clone(), "Git", |ui| {
        let enabled = c.git_mode != GitMode::Disabled;
        ui.add_enabled_ui(enabled, |ui| {
            let mut mode = if enabled {
                c.git_mode
            } else {
                GitMode::default()
            };
            pick(
                ui,
                "Git mode",
                &mut mode,
                &[(GitMode::Simple, "Simple"), (GitMode::Advanced, "Advanced")],
            );
            if enabled {
                c.git_mode = mode;
            }
        });
        let reason = if c.git_mode == GitMode::Disabled {
            Some("Git is disabled.")
        } else if !collab_loaded || !c.collab_enabled {
            Some("Enable Collaboration and restart to use session sync.")
        } else if !state.git_available {
            Some("Open a Git repository to enable sync.")
        } else {
            None
        };
        ui.add_enabled_ui(reason.is_none(), |ui| {
            toggle(
                ui,
                "Git Sync on session end",
                &mut c.git_sync_on_session_end,
            )
        });
        if let Some(reason) = reason
            && visible(ui, "Git Sync on session end")
        {
            ui.weak(tr(reason));
        }
    });
}

fn integrations(
    ui: &mut Ui,
    c: &mut Config,
    s: &Strings,
    models: &mut super::widgets::Models,
    loaded: bool,
) {
    use super::widgets;
    use crate::integrations::ai::PROVIDERS;
    let p = c.clone();
    let width = ui.available_width();
    ui.set_width(width);
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
    card(ui, &p, &s.ai_assistant, |ui| {
        widgets::endpoint_badge(ui, c);
        if !c.ai_enabled {
            return;
        }
        toggle(ui, &s.ai_inline, &mut c.ghost_text_enabled);
        if c.ghost_text_enabled {
            ui.weak(tr(
                "Tab takes the suggestion, Ctrl+Right takes one word and Esc closes it",
            ));
        }
        toggle(ui, &s.ai_context, &mut c.ai_include_active_context);
        if !c.ai_include_active_context && c.ghost_text_enabled {
            ui.add(egui::Label::new(egui::RichText::new(&s.ai_privacy).weak()).wrap());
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
                        if c.ai_base_url.trim_end_matches('/') != url {
                            c.ai_api_key.clear();
                        }
                        c.ai_base_url = url.into();
                        c.ai_model = model.into();
                        if loaded {
                            models.refresh(ui.ctx(), c);
                        }
                    }
                }
            });
        }
        row(ui, &s.ai_url, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut c.ai_base_url)
                    .id_salt("settings_ai_base_url")
                    .desired_width(ui.available_width()),
            );
        });
        row(ui, &s.ai_model, |ui| {
            if !loaded {
                ui.add(
                    egui::TextEdit::singleline(&mut c.ai_model)
                        .id_salt("settings_ai_model")
                        .desired_width(ui.available_width()),
                );
            } else {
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
            }
        });
        row(ui, &s.ai_api_key, |ui| {
            ui.horizontal(|ui| {
                let id = "show_api_key".into();
                let visible = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
                ui.add(
                    egui::TextEdit::singleline(&mut c.ai_api_key)
                        .id_salt("settings_ai_api_key")
                        .password(!visible)
                        .desired_width(
                            (ui.available_width()
                                - widgets::visibility_width(ui, &p, visible)
                                - ui.spacing().item_spacing.x)
                                .max(0.),
                        ),
                );
                let button = widgets::visibility_button(ui, c, visible);
                if button
                    .on_hover_text(if visible { &s.ai_mask } else { &s.ai_reveal })
                    .clicked()
                {
                    ui.data_mut(|d| d.insert_temp(id, !visible));
                }
            });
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
    !c.collab_enabled
        || ctx
            .data(|d| d.get_temp::<String>(Id::new(PORT_INPUT)))
            .map_or(c.collab_port != 0, |text| parse_port(&text).is_some())
}

#[test]
fn port_accepts_only_nonzero_decimal_u16() {
    for port in [1, 8420, 65535] {
        assert_eq!(parse_port(&port.to_string()), Some(port));
    }
    for input in ["", "0", "65536", "-1", "+1", "12x", "ç ã é 😀"] {
        assert_eq!(parse_port(input), None);
    }
}

fn collaboration(
    ui: &mut Ui,
    c: &mut Config,
    loaded: bool,
    state: &mut Collaboration,
    result: &mut Option<SettingsAction>,
) {
    use crate::{collab::tailscale::Status, config::CollabBindMode};
    let p = c.clone();
    card(ui, &p, "Online session · host & security", |ui| {
        row(ui, "Display name", |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut c.display_name)
                    .id_salt("settings_display_name")
                    .char_limit(24)
                    .desired_width(f32::INFINITY),
            );
        });
        if !loaded || !c.collab_enabled {
            if visible(ui, "Enable Collaboration") {
                ui.weak(tr(
                    "Enable Collaboration in General → Components, save and restart.",
                ));
            }
            if state.running() && !state.guest() && buttons(ui, c, &["Stop Server"]).is_some() {
                state.request_end();
            }
            return;
        }
        ui.add_enabled_ui(!state.running(), |ui| {
            pick(
                ui,
                "Bind mode",
                &mut c.collab_bind_mode,
                &[
                    (CollabBindMode::Localhost, "Localhost"),
                    (CollabBindMode::Tailscale, "Tailscale"),
                ],
            );
            row(ui, "Port", |ui| {
                let id = Id::new(PORT_INPUT);
                let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| c.collab_port.to_string());
                if ui.add(egui::TextEdit::singleline(&mut text).id_salt("collab_port").desired_width(f32::INFINITY)).changed() {
                    if let Some(port) = parse_port(&text) {
                        c.collab_port = port;
                    }
                    ui.data_mut(|d| d.insert_temp(id, text));
                }
            });
            if !valid_port(ui.ctx(), c) && visible(ui, "Port") {
                ui.colored_label(ui.visuals().error_fg_color, PORT_ERROR);
            }
            toggle(ui, "Host compile", &mut c.collab_host_compile);
            ui.horizontal(|ui| {
                super::widgets::toggle(ui, "Allow .latexmkrc", &mut c.allow_latexmkrc);
            let help = "Disabled by default: project latexmkrc files can execute arbitrary Perl code. Each project requires explicit local approval before its latexmkrc is used.";
            if super::widgets::info_badge(ui, c, "?", help) {
                ui.add(egui::Label::new(egui::RichText::new(help).weak()).wrap());
            }
            });
        });
        if visible(ui, "Start Server invite security and host compile") {
            super::dialogs::modal_callout(ui, c, true, |ui| {
                ui.label(tr(super::dialogs::HOST_WARNING));
                ui.label(tr(
                    "Shares eligible files in the open project. WebSocket traffic is unencrypted.",
                ));
                ui.label(tr("Share only with trusted people. WebSocket traffic is unencrypted. Host compilation can execute project code when .latexmkrc is allowed."));
            });
        }
        if let Some(error) = state.error
            && query(ui).is_empty()
        {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        if state.guest() {
            if query(ui).is_empty() {
                ui.weak(tr("Joined as guest. Use Tools → Exit Session to leave."));
            }
        } else if state.running() {
            if let Some(invite) = state.invite() {
                if query(ui).is_empty() {
                    ui.weak(tr("Connected as Host · Editor invite copied. Local Auto-Save paused. Use Save to write through the server."));
                }
                match buttons(ui, c, &["Copy Invite Link", "Stop Server", "Rotate Token"]) {
                    Some(0) => ui.ctx().copy_text(invite.to_owned()),
                    Some(1) => state.request_end(),
                    Some(2) => state.rotate(),
                    _ => {}
                }
            } else {
                if query(ui).is_empty() {
                    ui.label(tr("Connecting as Host…"));
                }
                if buttons(ui, c, &["Stop Server"]).is_some() {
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
                buttons(ui, c, &["Start Server"])
            })
            .inner
            .is_some()
        {
            *result = Some(SettingsAction::StartServer);
        }
    });
    card(ui, &p, "Cloud & folder safety", |ui| {
        if visible(
            ui,
            "Use isolated copy cloud folder safety OneDrive Dropbox Google Drive iCloud target",
        ) {
            hover_row(ui, |ui| state.copy_setup(ui, c));
        }
    });
    if !loaded || !c.collab_enabled {
        return;
    }
    card(ui, &p, "Tailscale setup", |ui| {
        if c.collab_bind_mode == CollabBindMode::Localhost && query(ui).is_empty() {
            ui.weak(tr(
                "Optional. Choose Tailscale as the bind mode to set up remote sharing.",
            ));
            return;
        }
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
    Restart,
    Cancel,
    ClearProject,
    /// Forget remembered workspace layouts: `true` for every project.
    ClearState(bool),
    Notice(String),
}

fn general(ui: &mut Ui, c: &mut Config, s: &Strings, result: &mut Option<SettingsAction>) {
    let p = c.clone();
    card(ui, &p, "Settings", |ui| {
        toggle(ui, "Show advanced settings", &mut c.advanced_settings);
        if visible(ui, "Show advanced settings") {
            ui.weak(tr("For every tab of this window."));
        }
    });
    card(ui, &p, "Components", |ui| {
        if query(ui).is_empty() {
            let help = "Enabled components can load resources on first use (lazy loading), so the first use may take longer. Disable unused components to reduce startup work and memory use. Save your changes and restart texterm to enable or disable components.";
            if super::widgets::info_badge(ui, &p, &s.cache_badge, help) {
                ui.add(egui::Label::new(egui::RichText::new(help).weak()).wrap());
            }
        }
        toggle(ui, "Fast Mode", &mut c.fast_mode_enabled);
        toggle(ui, "Built-in PDF viewer", &mut c.pdf_viewer_enabled);
        if !c.pdf_viewer_enabled && query(ui).is_empty() {
            ui.label(
                egui::RichText::new(tr("In-app SyncTeX jumps require the built-in PDF viewer."))
                    .small()
                    .weak(),
            );
        }
        toggle(ui, "AI features: chat and completion", &mut c.ai_enabled);
        let mut enabled = c.git_mode != GitMode::Disabled;
        toggle(ui, "Git source control", &mut enabled);
        if enabled != (c.git_mode != GitMode::Disabled) {
            c.git_mode = if enabled {
                GitMode::default()
            } else {
                GitMode::Disabled
            };
        }
        toggle(ui, "Collaboration", &mut c.collab_enabled);
    });
    card(ui, &p, &s.file_menu, |ui| {
        toggle(ui, &s.auto_save, &mut c.auto_save);
        if advanced(ui, &p) {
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
                (&s.menu_hint, &mut c.show_menu_hint),
            ],
        );
        let languages = languages();
        let items: Vec<_> = languages
            .iter()
            .map(|(code, name)| (code.clone(), name.as_str()))
            .collect();
        picker(ui, &s.language, &mut c.language, &items, Some(0), |i| {
            items[i].1.into()
        });
    });
    if advanced(ui, &p) {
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
                if let Some(path) = crate::desktop::file_dialog()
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
                if let Some(path) = crate::desktop::file_dialog()
                    .add_filter("TOML", &["toml"])
                    .pick_file()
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

fn editor(ui: &mut Ui, c: &mut Config, s: &Strings) {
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
                (&s.enable_snippets, &mut c.snippets_enabled),
                (&s.show_column_guide, &mut c.show_column_guide),
            ],
        );
        row(ui, &s.column_guide_position, |ui| {
            slider(ui, &mut c.column_guide_position, 1..=1000);
        });
        if advanced(ui, &p) {
            use crate::config::UndoGrouping;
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
        }
    });
    card(ui, &p, "Spelling", |ui| {
        use crate::integrations::dictionaries::{Download, download, state};
        toggle(ui, "Check spelling while typing", &mut c.spell_check);
        if !c.spell_check && query(ui).is_empty() {
            return;
        }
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
            if !on || crate::spelling::installed(language).is_some() {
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
                        ui.colored_label(ui.visuals().error_fg_color, tr(&reason));
                    }
                }
            });
        }
    });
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
    if advanced(ui, &p) {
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
        if advanced(ui, &p) {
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
        let names = super::styles::names();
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
            items.iter().position(|(v, _)| v == "tui"),
            |i| match items[i].0.as_str() {
                "tui" => "Square borders and compact monospace controls.".into(),
                "modern_gui" => "Rounded controls and spacious graphical panels.".into(),
                _ => format!("Apply the {} interface style.", items[i].1),
            },
        );
        if c.ui_style != old {
            // Each style keeps its own options; show the new style's set.
            super::styles::switch(c, &old);
        }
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
                        egui::TextEdit::singleline(text)
                            .id(id.with("edit"))
                            .hint_text(&s.style_name)
                            .desired_width(160_f32.min(ui.available_width())),
                    );
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if super::widgets::tool_text(ui, &p, &s.save).clicked() || enter {
                        match super::styles::save_as(text, c) {
                            Ok(()) => {
                                // The new style starts with the current options, so no reload.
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
        if !advanced(ui, &p) {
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
                // Off resets opacity to 100%. Keep the alpha fallback visible if native blur fails.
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
        if !advanced(ui, &p) {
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
        if !advanced(ui, &p) {
            return;
        }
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
    card(ui, &p, "Layout", |ui| {
        side_picker(
            ui,
            &s.project_tree_side,
            &mut c.project_tree_side,
            &[
                (PaneSide::Left, &s.side_left),
                (PaneSide::Right, &s.side_right),
            ],
        );
        side_picker(
            ui,
            &s.pdf_viewer_side,
            &mut c.pdf_viewer_side,
            &[
                (PaneSide::Left, &s.side_left),
                (PaneSide::Right, &s.side_right),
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
        if !c.enable_editor_tabs && !c.enable_viewer_tabs && advanced(ui, &p) {
            let mut actions: Vec<(F4Action, &str)> = vec![
                (F4Action::Default, &s.f4_toggle_tabs),
                (F4Action::None, &s.f4_nothing),
                (F4Action::ToggleProblems, &s.problems),
                (F4Action::ToggleProjectTree, &s.tree),
                (F4Action::CompileDraft, &s.draft_run),
                (F4Action::OpenAi, &s.ai_assistant),
            ];
            if c.modules().git {
                actions.push((F4Action::OpenGit, &s.git_title));
            }
            pick(ui, &s.f4_action, &mut c.f4_action, &actions);
        }
    });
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
        if !advanced(ui, &p) {
            return;
        }
        choice(
            ui,
            &s.icon_style_label,
            &mut c.icon_style,
            &[
                ("match", &s.match_style),
                ("vector", &s.icons_vector),
                ("ascii", &s.icons_ascii),
                ("symbols", &s.icons_symbols),
            ],
        );
    });
    if !advanced(ui, &p) {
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

/// Controls declared by the active style's `schema()`; saved to `styles/<id>.toml`.
fn style_options(ui: &mut Ui, c: &mut Config, s: &Strings) {
    use super::styles::{ParamKind, option_label, param_label, read, write};
    let style = super::styles::active(c);
    for spec in style.schema() {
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

/// What every format has: when to compile, the cache, images and fast mode.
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
        toggle(ui, "Live preview strip", &mut c.live_preview_strip);
        if visible(ui, &s.compiler_mode) {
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
    card(ui, &p, &s.images, |ui| {
        if c.remember_project_state && visible(ui, &s.images) {
            ui.weak(&s.per_project_images);
        }
        row(ui, &s.image_default_dir, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut c.image_default_dir)
                    .id_salt("settings_image_default_dir")
                    .desired_width(ui.available_width()),
            );
        });
        row(ui, &s.image_default_width, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut c.image_default_width)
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
    card(ui, &p, &s.toggle_preview, |ui| {
        toggle(ui, &s.render, &mut c.fast_render_enabled);
        if !advanced(ui, &p) {
            return;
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

/// What only TeX has.
fn latex(ui: &mut Ui, c: &mut Config, s: &Strings) {
    let p = c.clone();
    card(ui, &p, &s.compiler_mode, |ui| {
        toolchain_picker(ui, c, s);
        let mut items = vec![
            ("last_used", s.last_used.as_str()),
            (crate::config::AUTO_RECIPE, "Automatic"),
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
                .position(|(id, _)| id == crate::config::AUTO_RECIPE),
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
    card(ui, &p, "Speed", |ui| {
        toggles(
            ui,
            vec![
                (&s.precompile_preamble, &mut c.precompile_preamble),
                (&s.tikz_externalize, &mut c.tikz_externalize),
            ],
        );
    });
    if advanced(ui, &p) {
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
) {
    let id = Id::new(("program_status", key));
    let now = ui.input(|i| i.time);
    let known = ui.data(|d| d.get_temp::<(f64, Option<String>)>(id));
    let status = known.filter(|(at, _)| now - *at < 10.).unwrap_or_else(|| {
        let status = (now, find());
        ui.data_mut(|d| d.insert_temp(id, status.clone()));
        status
    });
    let p = theme::palette(c);
    ui.horizontal_wrapped(|ui| match status.1 {
        Some(found) => {
            let text = egui::RichText::new(found).monospace().color(p.accent);
            ui.add(egui::Label::new(text).wrap().selectable(true));
        }
        None => {
            ui.colored_label(p.warning, tr("Not found on this computer"));
            if !site.is_empty() {
                ui.hyperlink_to(site.trim_start_matches("https://"), site);
            }
        }
    });
}
/// A field for a path or a flag, with what it is when empty.
fn text_row(ui: &mut Ui, label: &str, value: &mut String, empty: &str) {
    row(ui, label, |ui| {
        ui.add(
            egui::TextEdit::singleline(value)
                .id_salt(label)
                .hint_text(tr(empty))
                .desired_width(ui.available_width()),
        );
    });
}

pub(super) fn typst_program(ui: &mut Ui, c: &Config) {
    let find = || {
        Some(
            crate::programs::find("typst", &c.typst_program)?
                .display()
                .to_string(),
        )
    };
    let key = ("typst", &c.typst_program);
    program_status(ui, c, key, "https://typst.app/open-source", find);
}
/// Pandoc and what it writes the PDF with.
pub(super) fn pandoc_program(ui: &mut Ui, c: &Config) {
    use crate::compiler::runner::markup;
    let pandoc = || {
        Some(
            crate::programs::find("pandoc", &c.pandoc_program)?
                .display()
                .to_string(),
        )
    };
    let key = ("pandoc", &c.pandoc_program);
    program_status(ui, c, key, "https://pandoc.org", pandoc);
    let key = (
        "engine",
        &c.markdown_engine,
        &c.typst_program,
        &c.tex_distribution,
    );
    program_status(ui, c, key, "", || {
        let (engine, path) = markup::pdf_engine(c)?;
        Some(format!("{engine} → PDF  ({})", path.display()))
    });
}

fn typst_and_markdown(ui: &mut Ui, c: &mut Config) {
    use crate::compiler::runner::markup::{self, Backend};
    let p = c.clone();
    card(ui, &p, "Typst", |ui| {
        toggle(ui, "Enable Typst", &mut c.enable_typst);
        ui.add_enabled_ui(c.enable_typst, |ui| {
            if visible(ui, "Typst program") {
                typst_program(ui, c);
            }
            text_row(ui, "Typst program", &mut c.typst_program, "Found by itself");
            text_row(ui, "Fonts folder (--font-path)", &mut c.typst_font_path, "None");
            text_row(ui, "Root folder (--root)", &mut c.typst_root, "The folder of the project");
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
            if query(ui).is_empty() {
                ui.weak(tr("Typst has no fast mode here: with compiling on save, its own PDF is the preview."));
            }
        });
    });
    card(ui, &p, "Markdown", |ui| {
        toggle(ui, "Enable Markdown", &mut c.enable_markdown);
        ui.add_enabled_ui(c.enable_markdown, |ui| {
            choice(
                ui,
                "Use Markdown for",
                &mut c.markdown_use,
                &[
                    ("both", tr("PDF and fast mode")),
                    ("pdf", tr("Only the PDF")),
                    ("fast", tr("Only the fast mode")),
                ],
            );
        });
        let has_pdf = c.enable_markdown && c.markdown_use != "fast";
        ui.add_enabled_ui(has_pdf, |ui| {
            if visible(ui, "Pandoc program") {
                pandoc_program(ui, c);
            }
            text_row(ui, "Pandoc program", &mut c.pandoc_program, "Found by itself");
            let mut engines = vec![("auto", tr("Automatic"))];
            engines.extend(markup::ENGINES.map(|engine| (engine, engine)));
            choice(ui, "What writes the PDF", &mut c.markdown_engine, &engines);
            choice(
                ui,
                "Style of the document",
                &mut c.markdown_style,
                &super::status_bar::MARKDOWN_STYLES.map(|(id, name)| (id, tr(name))),
            );
            text_row(
                ui,
                "Your own style file",
                &mut c.markdown_style_file,
                "None",
            );
            if visible(ui, "Your own style file") {
                let engine = match c.markdown_engine.as_str() {
                    "auto" => markup::pdf_engine(c).map_or("lualatex", |(engine, _)| engine),
                    engine => engine,
                };
                ui.weak(tr(match markup::backend(engine) {
                    Backend::Tex => "This engine is TeX: it reads a .tex file with commands for the preamble. CSS works only with weasyprint and wkhtmltopdf.",
                    Backend::Typst => "This engine is Typst: it reads a .typ file with set and show rules. CSS works only with weasyprint and wkhtmltopdf.",
                    Backend::Html => "This engine reads HTML: use a .css file.",
                }));
                ui.weak(tr("A .yaml file with settings of Pandoc works with all of them, and the header of the document wins over everything."));
            }
        });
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
        if !advanced(ui, &p) {
            return;
        }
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
        row(ui, "Color that marks the word", |ui| {
            ui.color_edit_button_srgba_unmultiplied(&mut c.synctex_color);
        });
    });
    card(ui, &p, &s.pdf_colors, |ui| {
        toggles(
            ui,
            vec![
                (&s.recolor, &mut c.pdf_recolor_enabled),
                (&s.invert_colors, &mut c.pdf_invert_colors),
            ],
        );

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
                                ui.checkbox(follow, &s.match_theme);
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
    if advanced(ui, &p) {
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

/// VS Code-style category rail; returns the clicked category.
fn rail(ui: &mut Ui, c: &Config, labels: &[&str], tab: usize, searching: bool) -> Option<usize> {
    let p = theme::palette(c);
    let mut clicked = None;
    for (index, label) in labels.iter().enumerate() {
        let active = index == tab && !searching;
        let response = super::widgets::row(ui, label, "", None);
        if active {
            let r = response.rect;
            let radius = super::styles::active(c).button_radius(c).min(4);
            ui.painter()
                .rect_filled(r, radius, p.accent.gamma_multiply(0.14));
            ui.painter()
                .vline(r.left() + 1., r.y_range(), (2., p.accent));
        }
        if response.clicked() {
            clicked = Some(index);
        }
    }
    clicked
}

pub fn show(
    ctx: &Context,
    c: &mut Config,
    s: &Strings,
    tab: &mut usize,
    loaded: crate::config::Modules,
    models: &mut super::widgets::Models,
    collab: &mut Collaboration,
) -> Option<SettingsAction> {
    let shortcut = ctx.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::S));
    let mut result = None;
    let available_rect = ctx.content_rect();
    let p = theme::palette(c);
    let frame = super::styles::active(c).modal_frame(&ctx.global_style(), p);
    let height = (available_rect.height() - 32. - frame.total_margin().sum().y).max(0.);
    let modal = egui::Modal::new("settings".into())
        .area(egui::Modal::default_area("settings".into()).fade_in(false))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_max_height(height);
            let width =
                (available_rect.width() - 32. - frame.total_margin().sum().x).clamp(0., 760.);
            ui.set_width(width);
            let has_shell = super::styles::active(c).has_shell();
            ui.visuals_mut().weak_text_color = Some(if has_shell { p.soft } else { p.muted });
            if let Some((rest, hover)) = super::styles::active(c).field_stroke(p) {
                // Search box, text inputs, number fields and dropdowns.
                let w = &mut ui.visuals_mut().widgets;
                w.inactive.bg_stroke = rest;
                w.hovered.bg_stroke = hover;
            }
            let mut search = ui
                .data(|d| d.get_temp::<String>(Id::new("settings_search_text")))
                .unwrap_or_default();
            ui.add(
                egui::TextEdit::singleline(&mut search)
                    .id_salt("settings_search")
                    .hint_text(&s.settings_search)
                    .margin(egui::vec2(8., 5.))
                    .desired_width(f32::INFINITY),
            );
            let q = search.trim().to_lowercase();
            ui.data_mut(|d| {
                d.insert_temp(Id::new("settings_search_text"), search);
                d.insert_temp(Id::new(QUERY), q.clone());
            });
            let searching = !q.is_empty();
            if c.modules() != loaded {
                egui::Frame::new()
                    .fill(p.bg.to_opaque())
                    .stroke((1., p.border))
                    .inner_margin(5.)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.weak(&s.restart_required);
                            ui.add_enabled_ui(c.valid_width() && valid_port(ctx, c), |ui| {
                                if super::widgets::tool_text(ui, c, &s.restart_now).clicked() {
                                    result = Some(SettingsAction::Restart);
                                }
                                if super::widgets::tool_text(ui, c, &s.later).clicked() {
                                    result = Some(SettingsAction::Save);
                                }
                            });
                        });
                    });
            }
            let row = super::styles::active(c).row_height(c);
            let footer = row.ceil() + ui.spacing().item_spacing.y;
            let body_height = (ui.available_height() - footer).max(0.);
            let labels = [
                s.general.as_str(),
                &s.editor_tab,
                &s.appearance_tab,
                &s.compile_tab,
                "LaTeX",
                "Typst and Markdown",
                &s.pdf_viewer_tab,
                &s.integrations,
                "Collaboration",
            ];
            // Sized from the widest rendered category so no name is clipped.
            let rail_width = (super::widgets::rows_width(ui, labels.iter().copied()) + 8.)
                .min(ui.available_width() * 0.45);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(rail_width, body_height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(rail_width);
                        egui::ScrollArea::vertical()
                            .id_salt("settings_rail")
                            .max_height(body_height)
                            .show(ui, |ui| {
                                if let Some(index) = rail(ui, c, &labels, *tab, searching) {
                                    *tab = index;
                                    ui.data_mut(|d| {
                                        d.remove_temp::<String>(Id::new("settings_search_text"))
                                    });
                                }
                            });
                    },
                );
                let x = ui.cursor().left() - ui.spacing().item_spacing.x * 0.5;
                ui.painter().vline(
                    x,
                    ui.min_rect().top()..=ui.min_rect().top() + body_height,
                    (1., p.border),
                );
                ui.vertical(|ui| {
                    let width = ui.available_width();
                    ui.set_width(width);
                    super::widgets::hover_scrollbar(ui, c.scrollbar_width);
                    let scroll_id = Id::new(("settings_offset", *tab, searching));
                    let offset = ui
                        .data(|d| d.get_temp::<f32>(scroll_id))
                        .unwrap_or_default();
                    let body = egui::ScrollArea::vertical()
                        .vertical_scroll_offset(offset)
                        .id_salt(("settings_body", *tab, searching))
                        .min_scrolled_height(0.)
                        .max_height(body_height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width().min(width));
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                            if !searching && *tab != COLLABORATION_TAB {
                                ui.data_mut(|d| d.remove::<bool>(Id::new(IP_VISIBLE)));
                            }
                            let pages: Vec<usize> = if searching {
                                (0..labels.len()).collect()
                            } else {
                                vec![*tab]
                            };
                            for page in pages {
                                match page {
                                    0 => general(ui, c, s, &mut result),
                                    1 => editor(ui, c, s),
                                    2 => appearance(ui, c, s, &mut result),
                                    3 => compilation(ui, ctx, c, s, &mut result),
                                    4 => latex(ui, c, s),
                                    5 => typst_and_markdown(ui, c),
                                    6 => pdf(ui, c, s),
                                    7 => {
                                        git_settings(ui, c, loaded.collab, collab);
                                        integrations(ui, c, s, models, loaded.ai);
                                    }
                                    _ => collaboration(ui, c, loaded.collab, collab, &mut result),
                                }
                            }
                        });
                    ui.data_mut(|d| d.insert_temp(scroll_id, body.state.offset.y));
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !valid_port(ctx, c) {
                    ui.colored_label(ui.visuals().error_fg_color, "Check Collaboration port");
                } else if !c.valid_width() {
                    ui.label(&s.width_error);
                }
                if ui
                    .add_enabled_ui(c.valid_width() && valid_port(ctx, c), |ui| {
                        super::widgets::primary(ui, c, &s.save)
                    })
                    .inner
                    .clicked()
                    || (shortcut && c.valid_width() && valid_port(ctx, c))
                {
                    result = Some(SettingsAction::Save)
                }
                if super::widgets::tool_text(ui, c, &s.cancel).clicked() {
                    result = Some(SettingsAction::Cancel)
                }
            });
        });
    ctx.data_mut(|d| d.remove_temp::<String>(Id::new(QUERY)));
    let result = result.or_else(|| modal.should_close().then_some(SettingsAction::Cancel));
    if matches!(
        result,
        Some(SettingsAction::Save | SettingsAction::Restart | SettingsAction::Cancel)
    ) {
        ctx.data_mut(|d| {
            d.remove_temp::<String>(Id::new(PORT_INPUT));
            d.remove_temp::<String>(Id::new("settings_search_text"));
            d.remove_temp::<Option<String>>(Id::new("new_style_name"));
            d.remove::<bool>(Id::new(IP_VISIBLE));
        });
    }
    if result.is_some() || *tab != 7 {
        *models = Default::default();
        ctx.data_mut(|d| d.remove::<bool>("show_api_key".into()));
    }
    if result.is_some() || *tab != 3 {
        ctx.data_mut(|data| data.remove::<String>(Id::new("settings_cache_usage")));
    }
    result
}

#[test]
fn tailscale_visibility_resets_on_settings_close() {
    let ip = "100.64.1.2".parse().unwrap();
    let ctx = Context::default();
    let id = Id::new(IP_VISIBLE);
    let label = || connected_label(ip, ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or_default());
    let hidden = ("Connected (IP hidden)".to_owned(), "Show IP");
    assert_eq!(label(), hidden);
    for reveal in [true, false, true] {
        ctx.data_mut(|d| d.insert_temp(id, reveal));
        let (text, button) = label();
        assert_eq!(text.contains("100.64.1.2"), reveal);
        assert_eq!(button, if reveal { "Hide IP" } else { "Show IP" });
    }
    let mut config = Config::default();
    let loaded = config.modules();
    let mut input = egui::RawInput::default();
    input.events.push(egui::Event::Key {
        key: egui::Key::S,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::CTRL,
    });
    ctx.run_ui(input, |_| {
        show(
            &ctx,
            &mut config,
            &Strings::default(),
            &mut 6,
            loaded,
            &mut Default::default(),
            &mut Default::default(),
        );
    })
    .textures_delta
    .clear();
    assert_eq!(label(), hidden);
}

#[test]
fn collaboration_shares_settings_edges() {
    for style in ["tui", "modern_gui"] {
        for (w, h) in [(800., 600.), (1280., 720.)] {
            let ctx = Context::default();
            let mut config = Config {
                ui_style: style.into(),
                collab_enabled: true,
                collab_bind_mode: if w > 800. {
                    crate::config::CollabBindMode::Tailscale
                } else {
                    crate::config::CollabBindMode::Localhost
                },
                collab_data_dir: Some("ç ã é 😀".repeat(100).into()),
                ..Default::default()
            };
            let mut state = Collaboration::default();
            state.status = Some(crate::collab::tailscale::Status::NotInstalled);
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(w, h),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let width = (w - 300.).min(560.);
                    let left = ui.cursor().left();
                    ui.set_width(width);
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    collaboration(ui, &mut config, true, &mut state, &mut None);
                    let rects = ui
                        .data(|d| d.get_temp::<Vec<egui::Rect>>("settings_controls".into()))
                        .unwrap();
                    assert!(rects.len() >= 3);
                    for r in &rects {
                        assert!(
                            (r.left() - rects[0].left()).abs() < 1.
                                && (r.right() - rects[0].right()).abs() < 1.
                                && r.right() <= left + width + 1.,
                            "{style} {rects:?}"
                        );
                    }
                    assert!(ui.min_rect().right() <= left + width + 1.);
                },
            )
            .textures_delta
            .clear();
        }
    }
}

#[test]
fn integrations_share_settings_edges() {
    for (w, h) in [(1280., 720.), (800., 600.)] {
        for style in ["tui", "modern_gui"] {
            let ctx = Context::default();
            let mut c = Config {
                ui_style: style.into(),
                ai_enabled: true,
                ai_api_key: "x".repeat(256),
                ai_model: "é🙂".repeat(100),
                ai_base_url: format!("https://localhost/{}", "a".repeat(256)),
                ..Default::default()
            };
            let width = (w - 300_f32).min(560.);
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(w, h),
                    )),
                    ..Default::default()
                },
                |ui| {
                    ui.set_width(width);
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    let left = ui.cursor().left();
                    integrations(
                        ui,
                        &mut c,
                        &Strings::default(),
                        &mut Default::default(),
                        true,
                    );
                    let rects = ui
                        .data(|d| d.get_temp::<Vec<egui::Rect>>("settings_controls".into()))
                        .unwrap();
                    assert!(rects.len() >= 3);
                    for r in &rects {
                        assert!(
                            (r.left() - rects[0].left()).abs() < 1.
                                && (r.right() - rects[0].right()).abs() < 1.
                                && r.right() <= left + width + 1.,
                            "{rects:?}"
                        );
                    }
                },
            )
            .textures_delta
            .clear();
        }
    }
}
#[test]
fn component_help_opens_on_click() {
    let ctx = Context::default();
    let mut c = Config::default();
    let mut render = |events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                ui.set_width(480.);
                general(ui, &mut c, &Strings::default(), &mut None);
            },
        );
        out.textures_delta.clear();
        out.shapes
    };
    let pos = render(vec![])
        .iter()
        .find_map(|item| match &item.shape {
            egui::Shape::Circle(circle) => Some(circle.center),
            egui::Shape::Text(t) if t.galley.text().contains('?') => {
                Some(t.pos + egui::vec2(3., 4.))
            }
            _ => None,
        })
        .unwrap();
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    render(vec![
        egui::Event::PointerMoved(pos),
        button(true),
        button(false),
    ]);
    let expanded = render(vec![egui::Event::PointerGone]);
    assert!(
        expanded
            .iter()
            .any(|item| matches!(&item.shape, egui::Shape::Text(t)
        if t.galley.text().contains("lazy loading") && t.galley.text().contains("restart")))
    );
}

#[test]
fn search_filters_rows_and_prints_section_headings_once() {
    let ctx = Context::default();
    let strings = Strings::default();
    let mut config = Config::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.set_width(480.);
        ui.data_mut(|d| d.insert_temp(Id::new(QUERY), "relative".to_owned()));
        editor(ui, &mut config, &strings);
        ui.data_mut(|d| d.insert_temp(Id::new(QUERY), "zzz-none".to_owned()));
        let before = ui.min_rect().height();
        pdf(ui, &mut config, &strings);
        assert_eq!(ui.min_rect().height(), before);
    });
    let texts: Vec<String> = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    output.textures_delta.clear();
    assert!(texts.contains(&strings.relative), "{texts:?}");
    assert_eq!(texts.iter().filter(|t| **t == strings.behavior).count(), 1);
    assert!(!texts.contains(&strings.wrap));
    assert!(!texts.contains(&strings.folding_options));
}
#[test]
fn settings_controls_share_horizontal_edges() {
    let ctx = Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.set_width(480.);
        let mut text = String::new();
        let mut bounds = [egui::Rect::NOTHING; 3];
        row(ui, "Dropdown", |ui| {
            bounds[0] = super::widgets::dropdown_button(ui, "Option", ui.available_width()).rect;
        });
        row(ui, "Name", |ui| {
            bounds[1] = ui
                .add(egui::TextEdit::singleline(&mut text).desired_width(ui.available_width()))
                .rect;
        });
        row(ui, "Numeric control", |ui| {
            bounds[2] = slider(ui, &mut 96., 8.0..=96.0);
        });
        for rect in &bounds[1..] {
            assert!((rect.left() - bounds[0].left()).abs() < 0.75, "{bounds:?}");
            assert!(
                (rect.right() - bounds[0].right()).abs() < 0.75,
                "{bounds:?}"
            );
        }
    });
    output.textures_delta.clear();
}

#[test]
fn interface_fits_constrained_width() {
    for style in [super::styles::TUI, super::styles::MODERN] {
        let ctx = Context::default();
        let mut config = Config {
            ui_style: style.into(),
            interface_font: "Very long font ".repeat(30),
            ..Default::default()
        };
        let loaded = config.modules();
        for width in [800., 640.] {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.));
            for _ in 0..3 {
                ctx.data_mut(|d| d.remove::<Vec<egui::Rect>>("settings_controls".into()));
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |_| {
                        show(
                            &ctx,
                            &mut config,
                            &Strings::default(),
                            &mut 2,
                            loaded,
                            &mut Default::default(),
                            &mut Default::default(),
                        );
                    },
                )
                .textures_delta
                .clear();
            }
            let modal = ctx.memory(|m| m.area_rect("settings")).unwrap();
            assert!(screen.contains_rect(modal), "{style} {modal:?}");
            let rects = ctx
                .data(|d| d.get_temp::<Vec<egui::Rect>>("settings_controls".into()))
                .unwrap();
            assert!(rects.len() > 3);
            for r in &rects {
                assert!(
                    (r.left() - rects[0].left()).abs() < 1.
                        && (r.right() - rects[0].right()).abs() < 1.
                        && r.right() <= modal.right(),
                    "{style} {rects:?}"
                );
            }
        }
    }
}
#[test]
fn settings_restores_scroll() {
    let ctx = Context::default();
    let mut tab = 2;
    let mut c = Config::default();
    let id = Id::new(("settings_offset", tab, false));
    let draw = |c: &mut Config, tab: &mut usize| {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700., 400.),
                )),
                ..Default::default()
            },
            |_| {
                show(
                    &ctx,
                    c,
                    &Strings::default(),
                    tab,
                    Config::default().modules(),
                    &mut Default::default(),
                    &mut Default::default(),
                );
            },
        )
        .textures_delta
        .clear();
    };
    draw(&mut c, &mut tab);
    ctx.data_mut(|d| d.insert_temp(id, 72f32));
    draw(&mut c, &mut tab);
    ctx.run_ui(Default::default(), |_| {})
        .textures_delta
        .clear();
    draw(&mut c, &mut tab);
    assert_eq!(ctx.data(|d| d.get_temp::<f32>(id)), Some(72.));
}
#[test]
fn settings_tabs_fit_short_windows() {
    for style in ["tui", "modern_gui"] {
        let ctx = Context::default();
        let mut config = Config {
            ui_style: style.into(),
            collab_enabled: true,
            ..Default::default()
        };
        let loaded = config.modules();
        let mut state = Collaboration::default();
        state.status = Some(crate::collab::tailscale::Status::Stopped);
        let strings = Strings::default();
        for mut tab in 0..=COLLABORATION_TAB {
            for (width, height) in [(800., 600.), (640., 640.), (640., 240.), (640., 240.)] {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, height),
                    )),
                    ..Default::default()
                };
                ctx.run_ui(input, |_| {
                    show(
                        &ctx,
                        &mut config,
                        &strings,
                        &mut tab,
                        loaded,
                        &mut Default::default(),
                        &mut state,
                    );
                })
                .textures_delta
                .clear();
                let rect = ctx.memory(|m| m.area_rect("settings")).unwrap();
                assert!(rect.height() <= height - 31., "{tab}: {rect:?}");
                if tab == COLLABORATION_TAB {
                    assert!(rect.width() <= width - 31., "{style} {rect:?}");
                }
            }
        }
    }
}

pub const COLLABORATION_TAB: usize = 8;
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
/// Git on or off and, when on, how much of it shows.
pub(super) fn git_picker(ui: &mut Ui, c: &mut Config) {
    let mut is_on = c.git_mode != GitMode::Disabled;
    toggle(ui, "Git source control", &mut is_on);
    if is_on != (c.git_mode != GitMode::Disabled) {
        c.git_mode = if is_on {
            GitMode::default()
        } else {
            GitMode::Disabled
        };
    }
    if is_on {
        pick(
            ui,
            "Git controls",
            &mut c.git_mode,
            &[(GitMode::Simple, "Simple"), (GitMode::Advanced, "Advanced")],
        );
    }
}

/// Which TeX programs compile, and where they are.
pub(super) fn toolchain_picker(ui: &mut Ui, c: &mut Config, s: &Strings) {
    choice(
        ui,
        &s.tex_distribution,
        &mut c.tex_distribution,
        &[
            ("Auto", &s.tex_auto),
            ("MiKTeX", &s.tex_miktex),
            ("TeX Live", &s.tex_live),
            ("Custom", &s.tex_custom),
        ],
    );
    if c.tex_distribution == "Custom" {
        row(ui, &s.tex_bin, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut c.tex_custom_bin_dir).id_salt("tex_custom_bin_dir"),
            );
        });
    }
}
