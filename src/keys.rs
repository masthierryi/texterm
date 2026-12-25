//! As teclas que a área de transferência engoliria.
//!
//! O egui responde a Ctrl com C, X ou V com "copiar", "recortar" e "colar" sem olhar o
//! Shift e o Alt, e não diz nada quando não há texto a colar: `Ctrl+Shift+V` colaria em
//! vez de abrir o Modo Rápido, e `Ctrl+Alt+V` não veria a imagem copiada. Ideia central:
//! ficar entre a janela e o egui, e pegar só essas teclas antes dele.
//!
//! Entra: os eventos da janela. Sai: `held()`, que o programa lê no começo do quadro.
use eframe::{EframeWinitApplication, UserEvent, egui};
use std::cell::{Cell, RefCell};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, StartCause, WindowEvent},
    event_loop::ActiveEventLoop,
    keyboard::{KeyCode, ModifiersState, PhysicalKey},
    window::WindowId,
};

thread_local! {
    static HELD: RefCell<Vec<egui::Event>> = const { RefCell::new(Vec::new()) };
    /// A árvore do projeto cola arquivos, e aí o Ctrl+V também é dela.
    pub static TREE_FOCUSED: Cell<bool> = const { Cell::new(false) };
}

pub fn held() -> Vec<egui::Event> {
    HELD.take()
}

pub struct Keys<'a> {
    pub app: EframeWinitApplication<'a>,
    pub modifiers: ModifiersState,
}

/// The key that copies and pastes: Command on a Mac, Ctrl elsewhere.
fn command_key(modifiers: ModifiersState) -> bool {
    match cfg!(target_os = "macos") {
        true => modifiers.super_key(),
        false => modifiers.control_key(),
    }
}

/// Qual das três teclas é, quando o egui a tomaria por outra coisa.
fn stolen(
    letter: &str,
    place: PhysicalKey,
    modifiers: ModifiersState,
    in_tree: bool,
) -> Option<egui::Key> {
    let is_latin = !letter.is_empty() && letter.is_ascii();
    // O lugar da tecla vale quando a letra dela não é latina, como o egui faz.
    let key = match (letter.to_ascii_lowercase().as_str(), place) {
        ("c", _) => egui::Key::C,
        ("x", _) => egui::Key::X,
        ("v", _) => egui::Key::V,
        (_, PhysicalKey::Code(KeyCode::KeyC)) if !is_latin => egui::Key::C,
        (_, PhysicalKey::Code(KeyCode::KeyX)) if !is_latin => egui::Key::X,
        (_, PhysicalKey::Code(KeyCode::KeyV)) if !is_latin => egui::Key::V,
        _ => return None,
    };
    let is_ours = modifiers.shift_key() || modifiers.alt_key() || in_tree && key == egui::Key::V;
    (command_key(modifiers) && is_ours).then_some(key)
}

impl ApplicationHandler<UserEvent> for Keys<'_> {
    fn window_event(&mut self, events: &ActiveEventLoop, window: WindowId, event: WindowEvent) {
        if let WindowEvent::ModifiersChanged(modifiers) = &event {
            self.modifiers = modifiers.state();
        }
        if let WindowEvent::KeyboardInput { event: pressed, .. } = &event
            && pressed.state == ElementState::Pressed
            && let letter = pressed.logical_key.to_text().unwrap_or_default()
            && let place = pressed.physical_key
            && let Some(key) = stolen(letter, place, self.modifiers, TREE_FOCUSED.get())
        {
            let modifiers = egui::Modifiers {
                alt: self.modifiers.alt_key(),
                shift: self.modifiers.shift_key(),
                ctrl: self.modifiers.control_key(),
                mac_cmd: cfg!(target_os = "macos"),
                command: true,
            };
            HELD.with_borrow_mut(|held| {
                held.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: pressed.repeat,
                    modifiers,
                })
            });
            // Um quadro já, para a tecla não esperar o próximo evento.
            self.app
                .window_event(events, window, WindowEvent::RedrawRequested);
            return;
        }
        self.app.window_event(events, window, event);
    }

    // O resto passa como veio.
    fn resumed(&mut self, events: &ActiveEventLoop) {
        self.app.resumed(events);
    }
    fn suspended(&mut self, events: &ActiveEventLoop) {
        self.app.suspended(events);
    }
    fn exiting(&mut self, events: &ActiveEventLoop) {
        self.app.exiting(events);
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        self.app.about_to_wait(events);
    }
    fn memory_warning(&mut self, events: &ActiveEventLoop) {
        self.app.memory_warning(events);
    }
    fn new_events(&mut self, events: &ActiveEventLoop, cause: StartCause) {
        self.app.new_events(events, cause);
    }
    fn user_event(&mut self, events: &ActiveEventLoop, event: UserEvent) {
        self.app.user_event(events, event);
    }
    fn device_event(&mut self, events: &ActiveEventLoop, device: DeviceId, event: DeviceEvent) {
        self.app.device_event(events, device, event);
    }
}

#[test]
fn only_what_the_clipboard_would_take_is_held() {
    use ModifiersState as M;
    const COMMAND: M = if cfg!(target_os = "macos") {
        M::SUPER
    } else {
        M::CONTROL
    };
    let place = |code| PhysicalKey::Code(code);
    let v = place(KeyCode::KeyV);
    let ask = |letter, modifiers| stolen(letter, v, modifiers, false);
    assert_eq!(ask("V", COMMAND | M::SHIFT), Some(egui::Key::V));
    assert_eq!(ask("v", COMMAND | M::ALT), Some(egui::Key::V));
    // No teclado russo, a tecla do V escreve outra letra.
    assert_eq!(ask("м", COMMAND | M::SHIFT), Some(egui::Key::V));
    // Colar continua sendo colar, e uma letra que caiu no lugar do V não é ele.
    assert_eq!(ask("v", COMMAND), None);
    assert_eq!(ask("v", M::SHIFT), None);
    assert_eq!(ask("k", COMMAND | M::SHIFT), None);
    let c = place(KeyCode::KeyC);
    assert_eq!(stolen("v", v, COMMAND, true), Some(egui::Key::V));
    assert_eq!(stolen("c", c, COMMAND, true), None);
}
