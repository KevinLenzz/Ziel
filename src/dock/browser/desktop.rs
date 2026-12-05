//! The Linux browser surface translates focused egui input into renderer
//! commands. Each tab owns its renderer and texture; drawing a hidden tab is
//! unnecessary, so its polling and painting stop until it is visible again.

use std::{io, path::PathBuf, time::Duration};

use eframe::egui;

use crate::i18n::{Key, Lang, t};

use super::{
    address, address_field,
    protocol::{self, Command, Cursor, Modifiers, Page, Request, Viewport},
    renderer::Renderer,
};

const FRAME_INTERVAL: Duration = Duration::from_millis(33);
/// An idle page is still polled so deferred layout and script work can arrive,
/// without spinning Servo at animation frame rate forever.
const IDLE_INTERVAL: Duration = Duration::from_millis(500);

pub(super) struct Desktop {
    executable: Option<PathBuf>,
    runtime: Option<Runtime>,
    submitted: String,
    /// A new tab starts at the address field; there is no page to focus yet.
    focus_address: bool,
    /// Focus from the previous frame, read before the text edit consumes Enter.
    address_focused: bool,
}

impl Default for Desktop {
    fn default() -> Self {
        Self::with_executable_option(Renderer::bundled_executable())
    }
}

impl Desktop {
    fn with_executable_option(executable: Option<PathBuf>) -> Self {
        Self {
            executable,
            runtime: None,
            submitted: String::new(),
            focus_address: true,
            address_focused: false,
        }
    }
}

impl Desktop {
    #[cfg(test)]
    pub(super) fn with_executable(executable: PathBuf) -> Self {
        Self::with_executable_option(Some(executable))
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        scale: f32,
        lang: Lang,
        address: &mut String,
        error: &mut Option<Key>,
    ) {
        if self.executable.is_none() {
            ui.label(t(lang, Key::BrowserEngineUnavailable));
            return;
        }
        if let Some(runtime) = &mut self.runtime {
            match runtime.receive(ui.ctx()) {
                Ok(url_changed) => {
                    if url_changed
                        && let Some(url) = &runtime.page.url
                        && self.submitted != *url
                    {
                        // A link or redirect must not overwrite an address draft.
                        if address == &self.submitted {
                            address.clone_from(url);
                        }
                        self.submitted.clone_from(url);
                    }
                    if runtime.page.blocked {
                        *error = Some(Key::BrowserNavigationBlocked);
                    }
                }
                Err(error_cause) => self.fail(error, error_cause),
            }
        }

        // A single-line TextEdit removes Enter from the event list while it
        // surrenders focus, so decide before it gets a chance to consume it.
        let enter = self.address_focused && ui.input(|input| input.key_pressed(egui::Key::Enter));
        let field = address_field(ui, scale, lang, address);
        if std::mem::take(&mut self.focus_address) {
            field.request_focus();
        }
        self.address_focused = field.has_focus();
        if field.changed() {
            *error = None;
        }
        let toolbar = ui.horizontal_wrapped(|ui| {
            let page = self.runtime.as_ref().map(|runtime| &runtime.page);
            let go = ui.button(t(lang, Key::BrowserGo)).clicked() || enter;
            let back = toolbar_button(
                ui,
                page.is_some_and(|page| page.back),
                lang,
                Key::BrowserBack,
            );
            let forward = toolbar_button(
                ui,
                page.is_some_and(|page| page.forward),
                lang,
                Key::BrowserForward,
            );
            let reload = toolbar_button(
                ui,
                page.is_some_and(|page| page.url.is_some()),
                lang,
                Key::BrowserReload,
            );
            (go, back, forward, reload)
        });
        let (go, back, forward, reload) = toolbar.inner;
        if go && let Some(executable) = &self.executable {
            if let Some(url) = address::parse_http(address) {
                self.submitted = url.into();
                address.clone_from(&self.submitted);
                *error = None;
                // Surfman's default offscreen connection is X11, including
                // under XWayland. A Wayland-only session cannot start Servo.
                if self.runtime.is_none() && std::env::var_os("DISPLAY").is_none() {
                    *error = Some(Key::BrowserDisplayUnavailable);
                } else {
                    let runtime = self
                        .runtime
                        .take()
                        .map_or_else(|| Runtime::start(executable.clone(), ui.ctx()), Ok);
                    match runtime {
                        Ok(mut runtime) => {
                            runtime.queue(Command::Navigate(self.submitted.clone()));
                            runtime.focus_page = true;
                            self.runtime = Some(runtime);
                        }
                        Err(error_cause) => self.fail(error, error_cause),
                    }
                }
            } else {
                *error = Some(Key::BrowserInvalidAddress);
            }
        }
        if let Some(error) = *error {
            ui.colored_label(ui.visuals().error_fg_color, t(lang, error));
        }
        let Some(runtime) = &mut self.runtime else {
            return;
        };
        for (pressed, command) in [
            (back, Command::Back),
            (forward, Command::Forward),
            (reload, Command::Reload),
        ] {
            if pressed {
                runtime.queue(command);
            }
        }
        // Keep the viewport origin fixed while loading so a click at the
        // same coordinates always hits the same place in the page.
        if let Err(error_cause) = runtime.show(ui, lang) {
            self.fail(error, error_cause);
        }
    }

    fn fail(&mut self, error: &mut Option<Key>, cause: io::Error) {
        log::warn!("embedded browser stopped: {cause}");
        self.runtime = None;
        *error = Some(Key::BrowserRendererFailed);
    }
}

fn toolbar_button(ui: &mut egui::Ui, enabled: bool, lang: Lang, key: Key) -> bool {
    ui.add_enabled(enabled, egui::Button::new(t(lang, key)))
        .clicked()
}

struct Runtime {
    renderer: Renderer,
    pending: Vec<Command>,
    in_flight: bool,
    overflow: bool,
    next_frame: f64,
    /// Keep reacting at frame rate briefly after input even when Servo does
    /// not report an animation, so menus and focus rings can settle.
    after_input: f64,
    /// Give the page keyboard focus after an address-bar navigation.
    focus_page: bool,
    texture: Option<egui::TextureHandle>,
    page: Page,
    pointer: Pointer,
}

impl Runtime {
    fn start(path: PathBuf, ctx: &egui::Context) -> io::Result<Self> {
        Ok(Self {
            renderer: Renderer::start(path, ctx.clone())?,
            pending: Vec::new(),
            in_flight: false,
            overflow: false,
            next_frame: 0.,
            after_input: 0.,
            focus_page: false,
            texture: None,
            page: Page::default(),
            pointer: Pointer::default(),
        })
    }

    fn receive(&mut self, ctx: &egui::Context) -> io::Result<bool> {
        self.page.blocked = false;
        if let Some(frame) = self.renderer.receive()? {
            self.in_flight = false;
            let url_changed = self.page.url != frame.page.url;
            self.page = frame.page;
            if let Some(image) = frame.rgba {
                if let Some(texture) = &mut self.texture {
                    texture.set(image, egui::TextureOptions::LINEAR);
                } else {
                    self.texture =
                        Some(ctx.load_texture("servo-page", image, egui::TextureOptions::LINEAR));
                }
            }
            return Ok(url_changed);
        }
        Ok(false)
    }

    fn queue(&mut self, command: Command) {
        if let (Some(Command::Move(last)), Command::Move(point)) =
            (self.pending.last_mut(), &command)
        {
            *last = *point;
        } else if self.pending.len() == protocol::MAX_COMMANDS {
            // Restart rather than silently dropping a button or key release.
            self.overflow = true;
        } else {
            self.pending.push(command);
        }
    }

    fn show(&mut self, ui: &mut egui::Ui, lang: Lang) -> io::Result<()> {
        let size = ui.available_size();
        let Some(viewport) = viewport(size, ui.ctx().pixels_per_point()) else {
            return Ok(());
        };
        let (_, rect) = ui.allocate_space(size);
        let surface = ui.interact(
            rect,
            ui.make_persistent_id("browser-viewport"),
            egui::Sense::click_and_drag(),
        );
        if std::mem::take(&mut self.focus_page) {
            surface.request_focus();
        }
        surface.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Document, true, t(lang, Key::BrowserPage))
        });
        if let Some(texture) = &self.texture {
            ui.painter().image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                egui::Color32::WHITE,
            );
        }
        if (self.texture.is_none() || self.page.loading) && rect.width() >= 40. {
            let spinner = egui::Spinner::new().size(20.);
            ui.put(
                egui::Rect::from_min_size(rect.min + egui::vec2(4., 4.), egui::vec2(20., 20.)),
                spinner,
            );
        }
        if surface.hovered() {
            ui.ctx().set_cursor_icon(match self.page.cursor {
                Cursor::Pointer => egui::CursorIcon::PointingHand,
                Cursor::Text => egui::CursorIcon::Text,
                Cursor::Crosshair => egui::CursorIcon::Crosshair,
                Cursor::Default => egui::CursorIcon::Default,
            });
        }
        let focused = focus_surface(ui, &surface);
        for command in self.pointer.commands(ui, &surface, focused) {
            self.queue(command);
        }
        if self.overflow {
            return Err(io::Error::other("browser input queue is full"));
        }
        if !self.in_flight {
            let now = ui.input(|input| input.time);
            let active = self.page.loading || self.page.animating || now < self.after_input;
            let interval = if active {
                FRAME_INTERVAL
            } else {
                IDLE_INTERVAL
            };
            let had_commands = !self.pending.is_empty();
            if had_commands || now >= self.next_frame {
                if had_commands {
                    self.after_input = now + 0.75;
                }
                self.renderer.send(Request {
                    version: protocol::VERSION,
                    viewport,
                    focused,
                    commands: std::mem::take(&mut self.pending),
                })?;
                self.in_flight = true;
                self.next_frame = now + interval.as_secs_f64();
            } else {
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(self.next_frame - now));
            }
        }
        Ok(())
    }
}

fn viewport(size: egui::Vec2, pixels_per_point: f32) -> Option<Viewport> {
    if size.x < 1. || size.y < 1. {
        return None;
    }
    // Uniformly cap physical dimensions. Servo's CSS viewport and pointer
    // positions still use the logical pane size on large/high-DPI displays.
    let scale = pixels_per_point.min(protocol::MAX_EDGE as f32 / size.max_elem());
    let pixels = size * scale;
    Some(Viewport {
        width: pixels.x.round().max(1.) as u32,
        height: pixels.y.round().max(1.) as u32,
        scale,
    })
}

fn focus_surface(ui: &egui::Ui, surface: &egui::Response) -> bool {
    if surface.clicked() || surface.is_pointer_button_down_on() {
        surface.request_focus();
    }
    let focused = surface.has_focus() && ui.input(|input| input.focused);
    if focused {
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                surface.id,
                egui::EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: false,
                },
            );
        });
    }
    focused
}

#[derive(Default)]
struct Pointer {
    inside: bool,
    pressed: [bool; 5],
}

impl Pointer {
    fn commands(&mut self, ui: &egui::Ui, surface: &egui::Response, focused: bool) -> Vec<Command> {
        let rect = surface.rect;
        // A container response includes the whole page rectangle; a child
        // widget such as the spinner must not disable page wheel/click input.
        let contains_pointer = surface.container_contains_pointer();
        let relative = |pos: egui::Pos2| {
            let offset = pos - rect.min;
            [offset.x / rect.width(), offset.y / rect.height()]
        };
        let mut commands = Vec::new();
        ui.input(|input| {
            for event in &input.events {
                let command = match event {
                    egui::Event::PointerMoved(pos)
                        if contains_pointer || self.pressed.iter().any(|pressed| *pressed) =>
                    {
                        Some(Command::Move(relative(*pos)))
                    }
                    egui::Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        ..
                    } => {
                        let button = button_number(*button);
                        let captured = &mut self.pressed[usize::from(button)];
                        if *pressed && contains_pointer && rect.contains(*pos)
                            || !*pressed && *captured
                        {
                            *captured = *pressed;
                            Some(Command::Button {
                                point: relative(*pos),
                                button,
                                pressed: *pressed,
                            })
                        } else {
                            None
                        }
                    }
                    egui::Event::MouseWheel { unit, delta, .. }
                        if contains_pointer && let Some(pos) = input.pointer.hover_pos() =>
                    {
                        let points = match unit {
                            egui::MouseWheelUnit::Point => *delta,
                            egui::MouseWheelUnit::Line => *delta * 40.,
                            egui::MouseWheelUnit::Page => *delta * rect.size(),
                        };
                        Some(Command::Wheel {
                            point: relative(pos),
                            delta: [points.x, points.y],
                        })
                    }
                    event if focused => keyboard(event),
                    _ => None,
                };
                commands.extend(command);
            }
            // A release that occurred while the tab was hidden must not leave
            // Servo's pointer capture stuck when the tab is shown again.
            for button in [
                egui::PointerButton::Primary,
                egui::PointerButton::Middle,
                egui::PointerButton::Secondary,
                egui::PointerButton::Extra1,
                egui::PointerButton::Extra2,
            ] {
                let number = button_number(button);
                let captured = &mut self.pressed[usize::from(number)];
                if *captured && !input.pointer.button_down(button) {
                    *captured = false;
                    commands.push(Command::Button {
                        point: [-1., -1.],
                        button: number,
                        pressed: false,
                    });
                }
            }
        });
        if self.inside && !contains_pointer {
            commands.push(Command::Leave);
        }
        self.inside = contains_pointer;
        commands
    }
}

fn button_number(button: egui::PointerButton) -> u8 {
    match button {
        egui::PointerButton::Primary => 0,
        egui::PointerButton::Middle => 1,
        egui::PointerButton::Secondary => 2,
        egui::PointerButton::Extra1 => 3,
        egui::PointerButton::Extra2 => 4,
    }
}

fn keyboard(event: &egui::Event) -> Option<Command> {
    match event {
        egui::Event::Text(text)
        | egui::Event::Paste(text)
        | egui::Event::Ime(egui::ImeEvent::Commit(text))
            if !text.is_empty() && text.len() <= protocol::MAX_TEXT_BYTES =>
        {
            Some(Command::Text(text.clone()))
        }
        egui::Event::Key {
            key,
            pressed,
            repeat,
            modifiers,
            ..
        } => {
            let name = match key {
                egui::Key::ArrowUp => "ArrowUp",
                egui::Key::ArrowDown => "ArrowDown",
                egui::Key::ArrowLeft => "ArrowLeft",
                egui::Key::ArrowRight => "ArrowRight",
                egui::Key::Backspace
                | egui::Key::Delete
                | egui::Key::Enter
                | egui::Key::Tab
                | egui::Key::Home
                | egui::Key::End
                | egui::Key::PageUp
                | egui::Key::PageDown => key.name(),
                // Printable characters arrive separately as Text, except for
                // shortcuts like Ctrl+A which only emit a Key.
                key if (modifiers.ctrl || modifiers.alt || modifiers.mac_cmd)
                    && key.symbol_or_name().len() == 1 =>
                {
                    key.symbol_or_name()
                }
                _ => return None,
            };
            Some(Command::Key {
                name: if modifiers.shift {
                    name.to_owned()
                } else if name.len() == 1 {
                    name.to_ascii_lowercase()
                } else {
                    name.to_owned()
                },
                pressed: *pressed,
                repeat: *repeat,
                modifiers: Modifiers {
                    alt: modifiers.alt,
                    ctrl: modifiers.ctrl,
                    shift: modifiers.shift,
                    meta: modifiers.mac_cmd,
                },
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: egui::Key, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn viewport_cap_keeps_aspect_ratio_and_never_becomes_empty() {
        let basic = viewport(egui::vec2(400., 200.), 2.).unwrap();
        assert_eq!((basic.width, basic.height, basic.scale), (800, 400, 2.));

        let capped = viewport(egui::vec2(4096., 2048.), 1.).unwrap();
        assert_eq!((capped.width, capped.height), (protocol::MAX_EDGE, 1024));
        assert!((capped.scale - 0.5).abs() < f32::EPSILON);

        assert!(viewport(egui::vec2(0., 20.), 1.).is_none());
    }

    #[test]
    fn pointer_maps_wheel_and_buttons_to_viewport_fractions() {
        let ctx = egui::Context::default();
        let mut pointer = Pointer::default();
        let mut commands = Vec::new();
        let mut frame = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800., 400.),
                )),
                events: vec![
                    egui::Event::PointerMoved(egui::pos2(600., 250.)),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Line,
                        delta: egui::vec2(0., -1.),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Wheel,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: egui::pos2(550., 250.),
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| {
                let response = ui.interact(
                    egui::Rect::from_min_size(egui::pos2(500., 200.), egui::vec2(200., 100.)),
                    ui.make_persistent_id("test-viewport"),
                    egui::Sense::click_and_drag(),
                );
                commands = pointer.commands(ui, &response, false);
            },
        );
        frame.textures_delta.clear();
        assert!(commands.iter().any(|command| matches!(
            command,
            Command::Wheel { point, delta }
                if (point[0] - 0.25).abs() < 1e-4
                    && (point[1] - 0.5).abs() < 1e-4
                    && delta[1] == -40.
        )));
        assert!(commands.iter().any(|command| matches!(
            command,
            Command::Button { point, button: 0, pressed: true }
                if (point[0] - 0.25).abs() < 1e-4 && (point[1] - 0.5).abs() < 1e-4
        )));
    }

    #[test]
    fn browser_keyboard_maps_named_keys_and_shortcuts_only() {
        let none = egui::Modifiers::NONE;
        let ctrl = egui::Modifiers { ctrl: true, ..none };
        let short = |event| match keyboard(&event) {
            Some(Command::Key {
                name, modifiers, ..
            }) => (name, modifiers.ctrl),
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(
            short(key(egui::Key::ArrowUp, true, egui::Modifiers::SHIFT)),
            ("ArrowUp".into(), false)
        );
        assert_eq!(short(key(egui::Key::A, true, ctrl)), ("a".into(), true));
        let text = keyboard(&egui::Event::Text("你好".into())).unwrap();
        assert!(matches!(text, Command::Text(ref text) if text == "你好"));
        assert!(keyboard(&key(egui::Key::F1, true, none)).is_none());
    }
}
