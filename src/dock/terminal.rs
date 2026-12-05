//! Terminal pane contents backed by `egui_xterm`.
//!
//! Native desktops default to a local OS shell through a PTY, but a pane may be
//! switched to a remote WebSocket PTY gateway. The browser always uses a remote
//! gateway; without one it shows an explicit placeholder. Per-pane gateway
//! drafts live in `Harness`, so reopening the tab menu restores the last URL.
//!
//! The native remote transport is `ewebsock` (TLS enabled) plus
//! `egui_xterm_pty::WebPtySession`, which owns the protocol framing. The Web
//! build uses the crate's browser `WebPtyBackend` so WebSocket subprotocols
//! (notably ttyd's `"tty"`) keep working.

use eframe::egui;
use egui_xterm::pty::validate_ws_url;

use crate::i18n::{self, Key, Lang};

/// Wire framing understood by the remote PTY gateway.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum GatewayProtocol {
    #[default]
    TaggedBinary,
    Ttyd,
    JsonResize,
    Raw,
}

impl GatewayProtocol {
    pub(crate) const ALL: [Self; 4] = [Self::TaggedBinary, Self::Ttyd, Self::JsonResize, Self::Raw];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::TaggedBinary => "TaggedBinary",
            Self::Ttyd => "ttyd",
            Self::JsonResize => "JsonResize",
            Self::Raw => "Raw",
        }
    }
}

/// User-editable settings for one terminal pane. `token` is intentionally not
/// persisted anywhere: it exists only while this pane is alive.
#[derive(Clone, Debug, Default)]
pub(crate) struct Draft {
    /// Native local PTY vs. remote gateway. The Web build always treats a
    /// non-empty URL as remote, regardless of this flag.
    pub(crate) remote: bool,
    pub(crate) url: String,
    pub(crate) protocol: GatewayProtocol,
    pub(crate) token: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum GatewayError {
    Empty,
    Invalid(String),
    InsecureRemote,
    Credentials,
}

impl GatewayError {
    pub(crate) fn text(self, lang: Lang) -> String {
        match self {
            Self::Empty => i18n::t(lang, Key::TerminalGatewayEmpty).to_owned(),
            Self::Invalid(detail) => {
                format!("{}: {detail}", i18n::t(lang, Key::TerminalGatewayInvalid))
            }
            Self::InsecureRemote => i18n::t(lang, Key::TerminalGatewayInsecure).to_owned(),
            Self::Credentials => i18n::t(lang, Key::TerminalGatewayCredentials).to_owned(),
        }
    }
}

/// Validates a gateway URL before any connection or draft is committed.
///
/// `ws://` is only accepted for loopback hosts; any other cleartext endpoint
/// would expose the shell stream to the network. Credentials in the authority
/// are rejected because they tend to leak into logs and browser history.
pub(crate) fn validate_gateway_url(url: &str) -> Result<(), GatewayError> {
    let url = url.trim();
    if url.is_empty() {
        return Err(GatewayError::Empty);
    }
    validate_ws_url(url).map_err(|error| GatewayError::Invalid(error.to_string()))?;
    let lower = url.to_ascii_lowercase();
    let rest = url.split_once("://").map_or("", |(_, rest)| rest);
    let authority = rest.split(['/', '?']).next().unwrap_or("");
    if authority.contains('@') {
        return Err(GatewayError::Credentials);
    }
    if lower.starts_with("ws://") {
        let host = if let Some(end) = authority.find(']') {
            authority.get(1..end).unwrap_or("")
        } else {
            authority.split(':').next().unwrap_or("")
        };
        let loopback =
            host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1";
        if !loopback {
            return Err(GatewayError::InsecureRemote);
        }
    }
    Ok(())
}

/// Writes model-supplied text into an already-connected terminal. `format_paste`
/// respects the terminal's bracketed-paste mode; `submit` appends Enter so a
/// complete command runs. This never opens a PTY or configures a gateway.
fn write_terminal_input<I: egui_xterm::pty::TerminalInput>(
    runtime: &mut egui_xterm::TerminalRuntime<I>,
    text: &str,
    submit: bool,
) -> Result<(), String> {
    let mut bytes = runtime.terminal().format_paste(text);
    if submit {
        bytes.push(b'\r');
    }
    runtime
        .input_mut()
        .write_bytes(&bytes)
        .map_err(|error| error.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use egui_xterm::pty::{
        TerminalInput, TerminalIoError, TerminalSize, WebPtyConfig, WebPtyProtocol, WebPtySession,
        WireMessage,
    };
    use egui_xterm::{
        ScaleMode, TerminalConfig, TerminalRuntime, Theme,
        pty::{PtyBackend, PtyConfig},
    };
    use ewebsock::{Options, WsEvent, WsMessage, WsReceiver, WsSender};

    use super::*;

    enum Backend {
        Local(Box<TerminalRuntime<PtyBackend>>),
        Remote(Box<TerminalRuntime<EwebsockPty>>),
        Failed(String),
    }

    pub struct Session {
        backend: Backend,
        last_error: Option<String>,
    }

    impl Session {
        pub fn new(ctx: &egui::Context, dark: bool, draft: &Draft, lang: Lang) -> Self {
            let backend = if draft.remote {
                match EwebsockPty::connect(ctx, draft, lang) {
                    Ok(pty) => Backend::Remote(Box::new(TerminalRuntime::with_config(
                        pty,
                        terminal_config(dark),
                    ))),
                    Err(error) => Backend::Failed(error),
                }
            } else {
                match PtyBackend::spawn_with_repaint(PtyConfig::default(), {
                    let ctx = ctx.clone();
                    Box::new(move || ctx.request_repaint())
                }) {
                    Ok(pty) => Backend::Local(Box::new(TerminalRuntime::with_config(
                        pty,
                        terminal_config(dark),
                    ))),
                    Err(error) => Backend::Failed(format!("无法启动本地终端：{error:?}")),
                }
            };
            Self {
                backend,
                last_error: None,
            }
        }

        pub fn show(&mut self, ui: &mut egui::Ui, dark: bool, lang: Lang) {
            if let Some(error) = &self.last_error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            match &mut self.backend {
                Backend::Local(runtime) => {
                    runtime.config_mut().theme = theme(dark);
                    let _ = runtime.show(ui);
                    if let Some(error) = runtime.take_io_error() {
                        self.last_error = Some(error.to_string());
                    }
                }
                Backend::Remote(runtime) => {
                    runtime.config_mut().theme = theme(dark);
                    let _ = runtime.show(ui);
                    if let Some(error) = runtime.take_io_error() {
                        self.last_error = Some(error.to_string());
                    }
                }
                Backend::Failed(message) => {
                    ui.add_space(12.);
                    ui.colored_label(ui.visuals().error_fg_color, message);
                    ui.weak(i18n::t(lang, Key::TerminalSettingsHint));
                }
            }
        }

        pub fn paste(&mut self, ctx: &egui::Context) {
            match &mut self.backend {
                Backend::Local(runtime) => runtime.request_clipboard_paste(ctx),
                Backend::Remote(runtime) => runtime.request_clipboard_paste(ctx),
                Backend::Failed(_) => {}
            }
        }

        /// Text of the currently visible terminal viewport, used by the pane
        /// perception kernel. Scrollback stays out of the model context; the
        /// user and the model then refer to the same rows on screen.
        pub fn visible_text(&mut self) -> Result<String, String> {
            match &mut self.backend {
                Backend::Local(runtime) => {
                    Ok(runtime.terminal_mut().state().visible_lines().join("\n"))
                }
                Backend::Remote(runtime) => {
                    Ok(runtime.terminal_mut().state().visible_lines().join("\n"))
                }
                Backend::Failed(message) => Err(message.clone()),
            }
        }

        /// Types text into the live PTY/gateway and optionally presses Enter.
        /// The session must already be rendered and connected.
        pub fn send_input(&mut self, text: &str, submit: bool) -> Result<(), String> {
            match &mut self.backend {
                Backend::Local(runtime) => write_terminal_input(runtime, text, submit),
                Backend::Remote(runtime) => write_terminal_input(runtime, text, submit),
                Backend::Failed(message) => Err(message.clone()),
            }
        }
    }

    fn terminal_config(dark: bool) -> TerminalConfig {
        TerminalConfig {
            scale_mode: ScaleMode::ReflowGrid,
            theme: theme(dark),
            ..Default::default()
        }
    }

    fn theme(dark: bool) -> Theme {
        if dark { Theme::dark() } else { Theme::light() }
    }

    fn pty_protocol(protocol: GatewayProtocol) -> WebPtyProtocol {
        match protocol {
            GatewayProtocol::TaggedBinary => WebPtyProtocol::TaggedBinary,
            GatewayProtocol::Ttyd => WebPtyProtocol::Ttyd,
            GatewayProtocol::JsonResize => WebPtyProtocol::JsonResize,
            GatewayProtocol::Raw => WebPtyProtocol::Raw,
        }
    }

    /// Native WebSocket transport around the crate's transport-agnostic
    /// `WebPtySession`. `ewebsock` runs its reader on a background thread and
    /// wakes egui; terminal input/resize frames are drained into its sender.
    struct EwebsockPty {
        session: WebPtySession,
        sender: WsSender,
        receiver: WsReceiver,
        opened: bool,
    }

    impl EwebsockPty {
        fn connect(ctx: &egui::Context, draft: &Draft, lang: Lang) -> Result<Self, String> {
            validate_gateway_url(&draft.url).map_err(|error| error.text(lang))?;
            let protocol = pty_protocol(draft.protocol);
            let subprotocols = protocol
                .default_subprotocol()
                .map(|name| vec![name.to_owned()])
                .unwrap_or_default();
            let mut config = WebPtyConfig::new(draft.url.clone())
                .with_protocol(protocol)
                .with_initial_size(TerminalSize::new(80, 24));
            if !subprotocols.is_empty() {
                config = config.with_subprotocols(subprotocols.clone());
            }
            if !draft.token.is_empty() {
                config = config.with_auth_token(draft.token.clone());
            }
            let session = WebPtySession::new(config).map_err(|error| error.to_string())?;
            let options = Options {
                subprotocols,
                ..Default::default()
            };
            let ctx = ctx.clone();
            let (sender, receiver) =
                ewebsock::connect_with_wakeup(draft.url.clone(), options, move || {
                    ctx.request_repaint()
                })
                .map_err(|error| error.to_string())?;
            Ok(Self {
                session,
                sender,
                receiver,
                opened: false,
            })
        }

        fn drive(&mut self) {
            while let Some(event) = self.receiver.try_recv() {
                match event {
                    WsEvent::Opened => {
                        self.opened = true;
                        for frame in self.session.mark_open() {
                            self.send_wire(frame);
                        }
                    }
                    WsEvent::Message(message) => {
                        if let Some(message) = wire_message(message) {
                            self.session.push_incoming(message);
                        }
                    }
                    WsEvent::Error(error) => {
                        self.session.push_error(error);
                        self.session.mark_closed(1006, "", false);
                    }
                    WsEvent::Closed => {
                        self.session.mark_closed(1006, "", false);
                    }
                }
            }
            self.flush();
        }

        fn flush(&mut self) {
            if !self.opened {
                return;
            }
            for frame in self.session.drain_outgoing() {
                self.send_wire(frame);
            }
        }

        fn send_wire(&mut self, frame: WireMessage) {
            let message = match frame {
                WireMessage::Binary(bytes) => WsMessage::Binary(bytes),
                WireMessage::Text(text) => WsMessage::Text(text),
            };
            self.sender.send(message);
        }
    }

    impl TerminalInput for EwebsockPty {
        fn poll_read(&mut self, buf: &mut [u8]) -> Result<usize, TerminalIoError> {
            self.drive();
            self.session.poll_read(buf)
        }

        fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), TerminalIoError> {
            self.session.write_bytes(bytes)?;
            self.flush();
            Ok(())
        }

        fn resize(&mut self, size: TerminalSize) -> Result<(), TerminalIoError> {
            self.session.resize(size)?;
            self.flush();
            Ok(())
        }

        fn is_closed(&self) -> bool {
            self.session.is_closed()
        }
    }

    fn wire_message(message: WsMessage) -> Option<WireMessage> {
        match message {
            WsMessage::Binary(bytes) => Some(WireMessage::Binary(bytes)),
            WsMessage::Text(text) => Some(WireMessage::Text(text)),
            WsMessage::Unknown(_) | WsMessage::Ping(_) | WsMessage::Pong(_) => None,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::io::ErrorKind;
        use std::net::TcpListener;
        use std::time::{Duration, Instant};
        use tungstenite::Message;

        /// Exercises the real ewebsock transport against a local WebSocket
        /// gateway: handshake, a TaggedBinary server line decoded into
        /// `WebPtySession`, and a typed line encoded back to the server. This
        /// is the only test that runs the native remote path end to end; the
        /// browser path is covered by the wasm suite and the Playwright smoke.
        #[test]
        fn ewebsock_gateway_carries_tagged_binary_both_ways() {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
            let port = listener.local_addr().expect("local addr").port();
            let server = std::thread::spawn(move || {
                let (stream, _) = listener.accept().expect("accept client");
                let mut socket = tungstenite::accept(stream).expect("websocket handshake");
                socket
                    .get_ref()
                    .set_read_timeout(Some(Duration::from_millis(100)))
                    .expect("read timeout");
                socket
                    .send(Message::Binary(vec![0x00, b'h', b'i', b'\r', b'\n']))
                    .expect("send terminal output");
                let mut seen = Vec::new();
                let deadline = Instant::now() + Duration::from_secs(5);
                while Instant::now() < deadline && seen != b"ls\n" {
                    match socket.read() {
                        Ok(Message::Binary(bytes)) => {
                            if bytes.first() == Some(&0x00) {
                                seen.extend_from_slice(&bytes[1..]);
                            }
                        }
                        Ok(_) => {}
                        Err(tungstenite::Error::Io(error))
                            if matches!(
                                error.kind(),
                                ErrorKind::WouldBlock | ErrorKind::TimedOut
                            ) => {}
                        Err(_) => break,
                    }
                }
                seen
            });

            let ctx = egui::Context::default();
            let draft = Draft {
                remote: true,
                url: format!("ws://127.0.0.1:{port}/pty"),
                protocol: GatewayProtocol::TaggedBinary,
                token: String::new(),
            };
            let mut pty = EwebsockPty::connect(&ctx, &draft, Lang::Zh).expect("connect gateway");
            let mut buf = [0u8; 64];
            let mut received = Vec::new();
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline && received.len() < 4 {
                match pty.poll_read(&mut buf) {
                    Ok(n) => received.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(received, b"hi\r\n", "server output reaches the terminal");
            pty.write_bytes(b"ls\n").expect("send stdin");
            let seen = server.join().expect("gateway thread");
            assert_eq!(seen, b"ls\n", "typed bytes reach the gateway");
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use egui_xterm::{
        ScaleMode, TerminalConfig, TerminalRuntime, Theme,
        pty::{TerminalSize, WebPtyBackend, WebPtyConfig, WebPtyProtocol},
    };

    use super::*;

    enum Backend {
        Remote(Box<TerminalRuntime<WebPtyBackend>>),
        Placeholder,
        Failed(String),
    }

    pub struct Session {
        backend: Backend,
        last_error: Option<String>,
    }

    impl Session {
        pub fn new(ctx: &egui::Context, dark: bool, draft: &Draft, lang: Lang) -> Self {
            if !draft.remote || draft.url.trim().is_empty() {
                return Self {
                    backend: Backend::Placeholder,
                    last_error: None,
                };
            }
            let backend = match validate_gateway_url(&draft.url)
                .map_err(|error| error.text(lang))
                .and_then(|()| {
                    let protocol = pty_protocol(draft.protocol);
                    let subprotocols = protocol
                        .default_subprotocol()
                        .map(|name| vec![name.to_owned()])
                        .unwrap_or_default();
                    let mut config = WebPtyConfig::new(draft.url.clone())
                        .with_protocol(protocol)
                        .with_initial_size(TerminalSize::new(80, 24));
                    if !subprotocols.is_empty() {
                        config = config.with_subprotocols(subprotocols);
                    }
                    if !draft.token.is_empty() {
                        config = config.with_auth_token(draft.token.clone());
                    }
                    let ctx = ctx.clone();
                    WebPtyBackend::connect_with_repaint(
                        config,
                        Box::new(move || ctx.request_repaint()),
                    )
                    .map_err(|error| error.to_string())
                }) {
                Ok(backend) => Backend::Remote(Box::new(TerminalRuntime::with_config(
                    backend,
                    terminal_config(dark),
                ))),
                Err(error) => Backend::Failed(error),
            };
            Self {
                backend,
                last_error: None,
            }
        }

        pub fn show(&mut self, ui: &mut egui::Ui, dark: bool, lang: Lang) {
            if let Some(error) = &self.last_error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            match &mut self.backend {
                Backend::Remote(runtime) => {
                    runtime.config_mut().theme = theme(dark);
                    let _ = runtime.show(ui);
                    if let Some(error) = runtime.take_io_error() {
                        self.last_error = Some(error.to_string());
                    }
                }
                Backend::Placeholder => {
                    ui.add_space(12.);
                    ui.weak(i18n::t(lang, Key::TerminalWasmHint));
                }
                Backend::Failed(message) => {
                    ui.add_space(12.);
                    ui.colored_label(ui.visuals().error_fg_color, message);
                    ui.weak(i18n::t(lang, Key::TerminalSettingsHint));
                }
            }
        }

        pub fn paste(&mut self, ctx: &egui::Context) {
            if let Backend::Remote(runtime) = &mut self.backend {
                runtime.request_clipboard_paste(ctx);
            }
        }

        /// Visible viewport text for the pane perception kernel. The browser has
        /// no local PTY; a placeholder or failed gateway reports that instead of
        /// pretending there is output.
        pub fn visible_text(&mut self) -> Result<String, String> {
            match &mut self.backend {
                Backend::Remote(runtime) => {
                    Ok(runtime.terminal_mut().state().visible_lines().join("\n"))
                }
                Backend::Placeholder => Err("浏览器没有本地终端；请先连接远程终端网关".into()),
                Backend::Failed(message) => Err(message.clone()),
            }
        }

        /// Types text into the live remote gateway and optionally presses Enter.
        pub fn send_input(&mut self, text: &str, submit: bool) -> Result<(), String> {
            match &mut self.backend {
                Backend::Remote(runtime) => write_terminal_input(runtime, text, submit),
                Backend::Placeholder => {
                    Err("终端尚未连接远程网关；请先在终端设置中填写 wss 地址".into())
                }
                Backend::Failed(message) => Err(message.clone()),
            }
        }
    }

    fn terminal_config(dark: bool) -> TerminalConfig {
        TerminalConfig {
            scale_mode: ScaleMode::ReflowGrid,
            theme: theme(dark),
            ..Default::default()
        }
    }

    fn theme(dark: bool) -> Theme {
        if dark { Theme::dark() } else { Theme::light() }
    }

    fn pty_protocol(protocol: GatewayProtocol) -> WebPtyProtocol {
        match protocol {
            GatewayProtocol::TaggedBinary => WebPtyProtocol::TaggedBinary,
            GatewayProtocol::Ttyd => WebPtyProtocol::Ttyd,
            GatewayProtocol::JsonResize => WebPtyProtocol::JsonResize,
            GatewayProtocol::Raw => WebPtyProtocol::Raw,
        }
    }
}

pub(crate) use imp::Session;

#[cfg(test)]
mod tests {
    use super::*;
    use egui_xterm::TerminalRuntime;
    use egui_xterm::pty::{TerminalInput, TerminalIoError, TerminalSize};

    struct FakeInput {
        written: Vec<u8>,
    }

    impl TerminalInput for FakeInput {
        fn poll_read(&mut self, _buf: &mut [u8]) -> Result<usize, TerminalIoError> {
            Ok(0)
        }

        fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), TerminalIoError> {
            self.written.extend_from_slice(bytes);
            Ok(())
        }

        fn resize(&mut self, _size: TerminalSize) -> Result<(), TerminalIoError> {
            Ok(())
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn terminal_input_writes_text_and_optional_enter() {
        let mut runtime = TerminalRuntime::new(FakeInput {
            written: Vec::new(),
        });
        write_terminal_input(&mut runtime, "echo hi", true).expect("write command");
        assert_eq!(runtime.input().written, b"echo hi\r");

        let mut runtime = TerminalRuntime::new(FakeInput {
            written: Vec::new(),
        });
        write_terminal_input(&mut runtime, "partial", false).expect("write text");
        assert_eq!(runtime.input().written, b"partial");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gateway_urls_require_tls_off_loopback() {
        assert_eq!(validate_gateway_url(""), Err(GatewayError::Empty));
        assert!(matches!(
            validate_gateway_url("https://example.com/pty"),
            Err(GatewayError::Invalid(_))
        ));
        assert_eq!(
            validate_gateway_url("ws://example.com/pty"),
            Err(GatewayError::InsecureRemote)
        );
        assert_eq!(
            validate_gateway_url("wss://user:pass@example.com/pty"),
            Err(GatewayError::Credentials)
        );
        assert!(validate_gateway_url("ws://localhost:7681/ws").is_ok());
        assert!(validate_gateway_url("ws://127.0.0.1:7681/ws").is_ok());
        assert!(validate_gateway_url("wss://gateway.example.com/pty").is_ok());
    }
}
