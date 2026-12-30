//! The keys the clipboard would swallow.
//!
//! egui answers to Ctrl with C, X or V with "copy", "cut" and "paste" without looking at
//! Shift and Alt, and says nothing when there is no text to paste: `Ctrl+Shift+V` would
//! paste instead of opening Fast Mode, and `Ctrl+Alt+V` would not see the copied image.
//! The idea: to stay between the window and egui, and take only these keys before it.
//!
//! In: the events of the window. Out: `held()`, which the program reads at the beginning
//! of the frame.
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
    pub static VIM_KEYS: Cell<bool> = const {Cell::new(false)};
    static HELD: RefCell<Vec<egui::Event>> = const { RefCell::new(Vec::new()) };
    /// The project tree pastes files, and then Ctrl+V also belongs to it.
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

/// Which of the three keys it is, when egui would take it for something else.
fn stolen(
    letter: &str,
    place: PhysicalKey,
    modifiers: ModifiersState,
    in_tree: bool,
) -> Option<egui::Key> {
    let is_latin = !letter.is_empty() && letter.is_ascii();
    // The place of the key counts when its letter is not Latin, as egui does.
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

// US-International can report diaeresis or acute instead of the ASCII key.
fn dead_command(key: &winit::keyboard::Key, place: PhysicalKey, shift: bool) -> Option<char> {
    let winit::keyboard::Key::Dead(accent) = key else {
        return None;
    };
    match place {
        PhysicalKey::Code(KeyCode::Quote) => Some(if shift { '"' } else { '\'' }),
        PhysicalKey::Code(KeyCode::Backquote) => Some(if shift { '~' } else { '`' }),
        PhysicalKey::Code(KeyCode::Digit6) if shift => Some('^'),
        _ => accent.filter(|c| matches!(c, '^' | '"' | '\'' | '`' | '~')),
    }
}

#[cfg(windows)]
fn consume_accent() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MAPVK_VK_TO_VSC, MapVirtualKeyW, ToUnicode, VK_SPACE,
    };
    let space = u32::from(VK_SPACE);
    // Same operation as winit Window::reset_dead_keys. Both buffers live for the call.
    unsafe {
        ToUnicode(
            space,
            MapVirtualKeyW(space, MAPVK_VK_TO_VSC),
            [0; 256].as_ptr(),
            [0u16; 8].as_mut_ptr(),
            8,
            0,
        );
    }
}

impl ApplicationHandler<UserEvent> for Keys<'_> {
    fn window_event(&mut self, events: &ActiveEventLoop, window: WindowId, event: WindowEvent) {
        if let WindowEvent::ModifiersChanged(modifiers) = &event {
            self.modifiers = modifiers.state();
        }
        if VIM_KEYS.get()
            && let WindowEvent::KeyboardInput { event: key, .. } = &event
            && key.state == ElementState::Pressed
            && !self
                .modifiers
                .intersects(ModifiersState::CONTROL | ModifiersState::ALT)
            && let Some(c) = dead_command(
                &key.logical_key,
                key.physical_key,
                self.modifiers.shift_key(),
            )
        {
            #[cfg(windows)]
            consume_accent();
            HELD.with_borrow_mut(|held| held.push(egui::Event::Text(c.to_string())));
            self.app
                .window_event(events, window, WindowEvent::RedrawRequested);
            return;
        }
        if let WindowEvent::KeyboardInput { event: pressed, .. } = &event
            && pressed.state == ElementState::Pressed
            && let letter = pressed.logical_key.to_text().unwrap_or_default()
            && let place = pressed.physical_key
            && let Some(key) = stolen(
                letter,
                place,
                self.modifiers,
                TREE_FOCUSED.get() || VIM_KEYS.get(),
            )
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
            // A frame now, so that the key does not wait for the next event.
            self.app
                .window_event(events, window, WindowEvent::RedrawRequested);
            return;
        }
        self.app.window_event(events, window, event);
    }

    // The rest passes as it came.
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
fn international_vim_keys() {
    use winit::keyboard::Key;
    for (code, shift, c) in [
        (KeyCode::Digit6, true, '^'),
        (KeyCode::Quote, false, '\''),
        (KeyCode::Quote, true, '"'),
        (KeyCode::Backquote, false, '`'),
        (KeyCode::Backquote, true, '~'),
    ] {
        let place = PhysicalKey::Code(code);
        assert_eq!(dead_command(&Key::Dead(None), place, shift), Some(c));
        assert_eq!(
            dead_command(&Key::Character("é".into()), place, shift),
            None
        );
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
    // On the Russian keyboard, the V key writes another letter.
    assert_eq!(ask("м", COMMAND | M::SHIFT), Some(egui::Key::V));
    // Pasting is still pasting, and a letter that fell in the place of V is not it.
    assert_eq!(ask("v", COMMAND), None);
    assert_eq!(ask("v", M::SHIFT), None);
    assert_eq!(ask("k", COMMAND | M::SHIFT), None);
    let c = place(KeyCode::KeyC);
    assert_eq!(stolen("v", v, COMMAND, true), Some(egui::Key::V));
    assert_eq!(stolen("c", c, COMMAND, true), None);
}
