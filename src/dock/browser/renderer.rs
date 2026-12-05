//! Linux renderer process and frame transport. The worker owns the child and
//! the blocking end of the connection. Dropping a tab shuts down the socket
//! to interrupt even an in-progress read; the worker then kills and reaps the
//! single Servo process without waiting on the egui thread.

use std::{
    env,
    io::{self, Read},
    net::Shutdown,
    os::{fd::OwnedFd, unix::net::UnixStream},
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread,
    time::Duration,
};

use eframe::egui;

use super::protocol::{self, Page, Reply, Request, Viewport, read_json, write_json};

pub(super) struct Frame {
    pub page: Page,
    pub rgba: Option<egui::ColorImage>,
}

pub(super) struct Renderer {
    requests: SyncSender<Request>,
    frames: Receiver<io::Result<Frame>>,
    cancel: UnixStream,
}

impl Renderer {
    /// Only the helper in the release bundle is eligible. PATH can contain a
    /// standalone Servoshell or an executable from the opened workspace.
    pub fn bundled_executable() -> Option<PathBuf> {
        let current = env::current_exe().ok()?;
        let path = current.parent()?.join("libexec/ziel-servo");
        path.is_file().then_some(path)
    }

    pub fn start(path: PathBuf, ctx: egui::Context) -> io::Result<Self> {
        let (local, peer) = UnixStream::pair()?;
        let cancel = local.try_clone()?;
        // A hung renderer cannot keep a tab stuck in the startup/loading state.
        local.set_read_timeout(Some(Duration::from_secs(20)))?;
        local.set_write_timeout(Some(Duration::from_secs(20)))?;
        let (send_request, requests) = mpsc::sync_channel(1);
        let (frames, receive_frame) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("ziel-browser".into())
            .spawn(move || {
                if let Err(error) = run(path, local, peer, requests, &frames, &ctx) {
                    let _ = frames.try_send(Err(error));
                    ctx.request_repaint();
                }
            })?;
        Ok(Self {
            requests: send_request,
            frames: receive_frame,
            cancel,
        })
    }

    pub fn send(&self, request: Request) -> io::Result<()> {
        self.requests
            .try_send(request)
            .map_err(|_| io::Error::other("renderer request queue unavailable"))
    }

    pub fn receive(&self) -> io::Result<Option<Frame>> {
        match self.frames.try_recv() {
            Ok(frame) => frame.map(Some),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(io::Error::other("renderer disconnected")),
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        let _ = self.cancel.shutdown(Shutdown::Both);
    }
}

fn run(
    path: PathBuf,
    mut stream: UnixStream,
    peer: UnixStream,
    requests: Receiver<Request>,
    frames: &SyncSender<io::Result<Frame>>,
    ctx: &egui::Context,
) -> io::Result<()> {
    let input = OwnedFd::from(peer.try_clone()?);
    let output = OwnedFd::from(peer);
    let mut command = Command::new(path);
    command
        .current_dir("/")
        .stdin(Stdio::from(input))
        .stdout(Stdio::from(output))
        .stderr(Stdio::null())
        .env_clear();
    // Offscreen GL still needs the host graphics session. Do not pass model
    // credentials or environment from any workspace into the renderer.
    for name in [
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "XDG_RUNTIME_DIR",
        "XAUTHORITY",
        "LANG",
        "LC_ALL",
    ] {
        if let Some(value) = env::var_os(name) {
            command.env(name, value);
        }
    }
    let mut child = command.spawn()?;
    let result = (|| {
        for request in requests {
            write_json(&mut stream, &request)?;
            let frame = read_frame(&mut stream, request.viewport)?;
            if frames.try_send(Ok(frame)).is_err() {
                break;
            }
            ctx.request_repaint();
        }
        Ok(())
    })();
    let _ = child.kill();
    let _ = child.wait();
    result
}

fn read_frame(stream: &mut impl Read, viewport: Viewport) -> io::Result<Frame> {
    let bytes = viewport.frame_bytes()?;
    let reply: Reply = read_json(stream)?;
    if reply.version != protocol::VERSION {
        return Err(protocol::invalid("incompatible renderer protocol"));
    }
    let rgba = if reply.frame {
        let mut rgba = vec![0; bytes];
        stream.read_exact(&mut rgba)?;
        Some(egui::ColorImage::from_rgba_unmultiplied(
            [viewport.width as usize, viewport.height as usize],
            &rgba,
        ))
    } else {
        None
    };
    Ok(Frame {
        page: reply.page,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renderer_frames_are_bounded_and_cannot_omit_pixels() {
        let viewport = Viewport {
            width: 2,
            height: 1,
            scale: 1.,
        };
        let mut bytes = Vec::new();
        write_json(
            &mut bytes,
            &Reply {
                version: protocol::VERSION,
                frame: true,
                page: Page::default(),
            },
        )
        .unwrap();
        assert!(read_frame(&mut bytes.as_slice(), viewport).is_err());
        bytes.extend([31, 101, 189, 255, 200, 0, 0, 255]);
        let frame = read_frame(&mut bytes.as_slice(), viewport).unwrap();
        assert_eq!(frame.rgba.unwrap().size, [2, 1]);
        let oversized = Viewport {
            width: protocol::MAX_EDGE + 1,
            ..viewport
        };
        assert!(read_frame(&mut bytes.as_slice(), oversized).is_err());
    }
}
