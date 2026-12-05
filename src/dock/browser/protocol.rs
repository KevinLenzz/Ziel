//! Versioned IPC for the bundled Linux renderer.
//!
//! One request is in flight at a time. Both headers are length-prefixed JSON;
//! a reply with `frame == true` is followed by exactly width × height × 4 bytes
//! of top-down straight RGBA. Its dimensions are those of the request. The
//! renderer owns all web state. Pointer coordinates are fractions of the
//! viewport, so events remain aligned when a queued request includes a resize.
//! The protocol contains neither a script
//! execution command nor a means to read the DOM.

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub(super) const VERSION: u32 = 1;
pub(super) const MAX_EDGE: u32 = 2048;
pub(super) const MAX_COMMANDS: usize = 128;
pub(super) const MAX_TEXT_BYTES: usize = 16 * 1024;
const MAX_HEADER_BYTES: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Viewport {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

impl Viewport {
    pub fn frame_bytes(self) -> io::Result<usize> {
        if !(1..=MAX_EDGE).contains(&self.width)
            || !(1..=MAX_EDGE).contains(&self.height)
            || self.scale <= 0.
            || self.scale > 8.
            || !self.scale.is_finite()
        {
            return Err(invalid("invalid viewport"));
        }
        Ok((self.width * self.height * 4) as usize)
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Request {
    pub version: u32,
    pub viewport: Viewport,
    pub focused: bool,
    pub commands: Vec<Command>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Reply {
    pub version: u32,
    pub frame: bool,
    pub page: Page,
}

#[derive(Default, Debug, Serialize, Deserialize)]
pub(super) struct Page {
    pub url: Option<String>,
    pub back: bool,
    pub forward: bool,
    pub loading: bool,
    pub animating: bool,
    pub blocked: bool,
    pub cursor: Cursor,
}

#[derive(Default, Debug, Serialize, Deserialize)]
pub(super) enum Cursor {
    #[default]
    Default,
    Pointer,
    Text,
    Crosshair,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) enum Command {
    Navigate(String),
    Back,
    Forward,
    Reload,
    Move([f32; 2]),
    Leave,
    Button {
        point: [f32; 2],
        button: u8,
        pressed: bool,
    },
    Wheel {
        point: [f32; 2],
        delta: [f32; 2],
    },
    Key {
        name: String,
        pressed: bool,
        repeat: bool,
        modifiers: Modifiers,
    },
    Text(String),
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Modifiers {
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub meta: bool,
}

pub(super) fn read_json<T: DeserializeOwned>(stream: &mut impl Read) -> io::Result<T> {
    let mut size = [0; 4];
    stream.read_exact(&mut size)?;
    let size = u32::from_le_bytes(size) as usize;
    if !(1..=MAX_HEADER_BYTES).contains(&size) {
        return Err(invalid("invalid message length"));
    }
    let mut data = vec![0; size];
    stream.read_exact(&mut data)?;
    Ok(serde_json::from_slice(&data)?)
}

pub(super) fn write_json(stream: &mut impl Write, value: &impl Serialize) -> io::Result<()> {
    let data = serde_json::to_vec(value)?;
    if data.len() > MAX_HEADER_BYTES {
        return Err(invalid("message exceeds limit"));
    }
    stream.write_all(&(data.len() as u32).to_le_bytes())?;
    stream.write_all(&data)
}

pub(super) fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
