//! One offscreen Servo webview per process. The process only accepts framed
//! requests on inherited stdio; Servo and its webview live on this thread.
//! Compile in Servo's pinned workspace to reuse the upstream dependency lock.

mod address;
mod protocol;

use std::cell::Cell;
use std::io::{self, Read, Write};
use std::rc::Rc;

use dpi::PhysicalSize;
use euclid::Scale;
use protocol::{Command, Page, Reply, Request, Viewport, invalid, read_json, write_json};
use servo::{
    Code, CompositionEvent, CompositionState, Cursor, DeviceIntPoint, DeviceIntRect, DeviceIntSize,
    DevicePoint, ImeEvent, InputEvent, Key, KeyState, KeyboardEvent, LoadStatus, Location,
    Modifiers, MouseButtonAction, MouseButtonEvent, MouseMoveEvent, NavigationRequest, Opts,
    PermissionRequest, RenderingContext, Servo, ServoBuilder, SoftwareRenderingContext, WebView,
    WebViewBuilder, WebViewDelegate, WebViewPoint, WheelDelta, WheelEvent, WheelMode,
};

#[derive(Default)]
struct Delegate {
    frame_ready: Cell<bool>,
    blocked: Cell<bool>,
    crashed: Cell<bool>,
}

impl WebViewDelegate for Delegate {
    fn notify_new_frame_ready(&self, _: WebView) {
        self.frame_ready.set(true);
    }

    fn request_navigation(&self, _: WebView, request: NavigationRequest) {
        // Servo starts in about:blank. Prevent page-initiated navigation to
        // local files, custom OS schemes and credential-bearing addresses.
        if request.url.as_str() == "about:blank"
            || address::parse_http(request.url.as_str()).is_some()
        {
            request.allow();
        } else {
            self.blocked.set(true);
            request.deny();
        }
    }

    fn request_permission(&self, _: WebView, request: PermissionRequest) {
        request.deny();
    }

    fn notify_crashed(&self, _: WebView, _: String, _: Option<String>) {
        self.crashed.set(true);
    }
}

struct Browser {
    view: WebView,
    servo: Servo,
    surface: Rc<SoftwareRenderingContext>,
    delegate: Rc<Delegate>,
    viewport: Viewport,
}

impl Browser {
    fn new(viewport: Viewport, url: url::Url) -> io::Result<Self> {
        rustls::crypto::aws_lc_rs::default_provider()
            .install_default()
            .map_err(|_| io::Error::other("could not initialize TLS"))?;
        let servo = ServoBuilder::default()
            .opts(Opts {
                temporary_storage: true,
                ..Opts::default()
            })
            .build();
        servo.setup_logging();
        let surface = Rc::new(
            SoftwareRenderingContext::new(PhysicalSize::new(viewport.width, viewport.height))
                .map_err(|error| io::Error::other(format!("offscreen rendering: {error:?}")))?,
        );
        let delegate = Rc::new(Delegate::default());
        let view = WebViewBuilder::new(&servo, surface.clone())
            .delegate(delegate.clone())
            .hidpi_scale_factor(Scale::new(viewport.scale))
            .url(url)
            .build();
        view.show();
        Ok(Self {
            view,
            servo,
            surface,
            delegate,
            viewport,
        })
    }

    fn render(&mut self, request: Request, output: &mut impl Write) -> io::Result<()> {
        let viewport = request.viewport;
        if self.viewport != viewport {
            self.view
                .resize(PhysicalSize::new(viewport.width, viewport.height));
            self.view.set_hidpi_scale_factor(Scale::new(viewport.scale));
            self.viewport = viewport;
        }
        self.view.set_focused(request.focused);
        for command in request.commands {
            self.handle(command)?;
        }
        self.servo.spin_event_loop();
        if self.delegate.crashed.get() {
            return Err(io::Error::other("Servo page crashed"));
        }
        let image = if self.delegate.frame_ready.replace(false) {
            self.surface
                .make_current()
                .map_err(|error| io::Error::other(format!("offscreen context: {error:?}")))?;
            self.view.paint();
            let rect = DeviceIntRect::from_origin_and_size(
                DeviceIntPoint::zero(),
                DeviceIntSize::new(viewport.width as i32, viewport.height as i32),
            );
            let image = self.surface.read_to_image(rect);
            self.surface.present();
            image
        } else {
            None
        };
        let page = Page {
            url: self
                .view
                .url()
                .and_then(|url| address::parse_http(url.as_str()))
                .map(Into::into),
            back: self.view.can_go_back(),
            forward: self.view.can_go_forward(),
            loading: matches!(
                self.view.load_status(),
                LoadStatus::Started | LoadStatus::HeadParsed
            ),
            animating: self.view.animating(),
            blocked: self.delegate.blocked.replace(false),
            cursor: match self.view.cursor() {
                Cursor::Pointer => protocol::Cursor::Pointer,
                Cursor::Text => protocol::Cursor::Text,
                Cursor::Crosshair => protocol::Cursor::Crosshair,
                _ => protocol::Cursor::Default,
            },
        };
        write_json(
            output,
            &Reply {
                version: protocol::VERSION,
                frame: image.is_some(),
                page,
            },
        )?;
        if let Some(image) = image {
            output.write_all(image.as_raw())?;
        }
        output.flush()
    }

    fn handle(&self, command: Command) -> io::Result<()> {
        let event = match command {
            Command::Navigate(address) => {
                let url = address::parse_http(&address).ok_or_else(|| invalid("invalid URL"))?;
                self.view.load(url);
                return Ok(());
            }
            Command::Back => {
                self.view.go_back(1);
                return Ok(());
            }
            Command::Forward => {
                self.view.go_forward(1);
                return Ok(());
            }
            Command::Reload => {
                self.view.reload();
                return Ok(());
            }
            Command::Move(point) => InputEvent::MouseMove(MouseMoveEvent::new(self.point(point))),
            Command::Leave => InputEvent::MouseLeftViewport(Default::default()),
            Command::Button {
                point,
                button,
                pressed,
            } => InputEvent::MouseButton(MouseButtonEvent::new(
                if pressed {
                    MouseButtonAction::Down
                } else {
                    MouseButtonAction::Up
                },
                button.into(),
                self.point(point),
            )),
            Command::Wheel { point, delta } => InputEvent::Wheel(WheelEvent::new(
                WheelDelta {
                    x: f64::from(delta[0] * self.viewport.scale),
                    y: f64::from(delta[1] * self.viewport.scale),
                    z: 0.,
                    mode: WheelMode::DeltaPixel,
                },
                self.point(point),
            )),
            Command::Key {
                name,
                pressed,
                repeat,
                modifiers,
            } => {
                let key = name.parse::<Key>().map_err(|_| invalid("invalid key"))?;
                let mut flags = Modifiers::empty();
                flags.set(Modifiers::ALT, modifiers.alt);
                flags.set(Modifiers::CONTROL, modifiers.ctrl);
                flags.set(Modifiers::SHIFT, modifiers.shift);
                flags.set(Modifiers::META, modifiers.meta);
                InputEvent::Keyboard(KeyboardEvent::new_without_event(
                    if pressed {
                        KeyState::Down
                    } else {
                        KeyState::Up
                    },
                    key,
                    Code::Unidentified,
                    Location::Standard,
                    flags,
                    repeat,
                    false,
                ))
            }
            Command::Text(text) => {
                if text.len() > protocol::MAX_TEXT_BYTES {
                    return Err(invalid("text exceeds limit"));
                }
                self.compose(CompositionState::Start, String::new());
                self.compose(CompositionState::Update, text.clone());
                self.compose(CompositionState::End, text);
                return Ok(());
            }
        };
        self.view.notify_input_event(event);
        Ok(())
    }

    fn compose(&self, state: CompositionState, data: String) {
        self.view
            .notify_input_event(InputEvent::Ime(ImeEvent::Composition(CompositionEvent {
                state,
                data,
            })));
    }

    fn point(&self, [x, y]: [f32; 2]) -> WebViewPoint {
        DevicePoint::new(
            x * self.viewport.width as f32,
            y * self.viewport.height as f32,
        )
        .into()
    }
}

fn run(mut input: impl Read, mut output: impl Write) -> io::Result<()> {
    let mut browser = None;
    loop {
        let mut request: Request = read_json(&mut input)?;
        request.viewport.frame_bytes()?;
        if request.version != protocol::VERSION || request.commands.len() > protocol::MAX_COMMANDS {
            return Err(invalid("incompatible renderer protocol"));
        }
        if browser.is_none() {
            // An immediate load() on a new about:blank view can race the
            // creation of its first document. Start with the requested URL.
            let Some(Command::Navigate(first)) = request.commands.first() else {
                return Err(invalid("first request must navigate"));
            };
            let url = address::parse_http(first).ok_or_else(|| invalid("invalid URL"))?;
            request.commands.remove(0);
            browser = Some(Browser::new(request.viewport, url)?);
        }
        if let Some(browser) = &mut browser {
            browser.render(request, &mut output)?;
        }
    }
}

fn main() -> io::Result<()> {
    match run(io::stdin().lock(), io::BufWriter::new(io::stdout().lock())) {
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::UnexpectedEof | io::ErrorKind::BrokenPipe
            ) =>
        {
            Ok(())
        }
        result => result,
    }
}
