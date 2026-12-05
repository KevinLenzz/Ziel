use super::*;

/// One microphone recording. Readiness is asynchronous on both targets: native
/// starts a child process, while wasm waits for the permission prompt. Callers
/// poll [`Self::poll_ready`] before treating the microphone as live.
pub(crate) struct Recording {
    platform: platform::Recorder,
    started_ms: i64,
    ready: Option<mpsc::Receiver<Result<(), String>>>,
}

impl Recording {
    pub(crate) fn start(ctx: &egui::Context) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            platform: platform::start(ctx.clone(), sender),
            started_ms: now_ms(),
            ready: Some(receiver),
        }
    }

    /// `None` means the permission prompt or process start is still pending.
    pub(crate) fn poll_ready(&mut self) -> Option<Result<(), String>> {
        let ready = self.ready.as_ref()?;
        match ready.try_recv() {
            Ok(result) => {
                self.ready = None;
                Some(result)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.ready = None;
                Some(Err("录音器已停止".into()))
            }
        }
    }

    pub(crate) fn elapsed(&self) -> Duration {
        Duration::from_millis((now_ms() - self.started_ms).max(0) as u64)
    }

    pub(crate) fn stop(self, ctx: &egui::Context) -> mpsc::Receiver<Result<AudioClip, String>> {
        platform::stop(self.platform, self.started_ms, ctx.clone())
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod platform {
    use std::io::Read as _;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};
    use std::thread::JoinHandle;

    use super::super::adapter::wav_from_pcm16;
    use super::super::*;

    const MAX_PCM_BYTES: usize = SAMPLE_RATE as usize * CHANNELS as usize * 2 * 120;

    pub(crate) struct Recorder {
        child: Option<Child>,
        buffer: Arc<Mutex<Vec<u8>>>,
        reader: Option<JoinHandle<()>>,
        _tool: &'static str,
    }

    pub(crate) fn start(ctx: egui::Context, ready: mpsc::Sender<Result<(), String>>) -> Recorder {
        match spawn_tool() {
            Ok((child, tool, stdout)) => {
                let buffer = Arc::new(Mutex::new(Vec::new()));
                let sink = Arc::clone(&buffer);
                let reader = std::thread::Builder::new()
                    .name("ziel-voice-capture".into())
                    .spawn(move || {
                        let mut stdout = stdout;
                        let mut chunk = [0u8; 8192];
                        loop {
                            match stdout.read(&mut chunk) {
                                Ok(0) | Err(_) => break,
                                Ok(read) => {
                                    let mut sink = sink
                                        .lock()
                                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                                    let room = MAX_PCM_BYTES.saturating_sub(sink.len());
                                    sink.extend_from_slice(&chunk[..read.min(room)]);
                                }
                            }
                        }
                    });
                match reader {
                    Ok(reader) => {
                        let _ = ready.send(Ok(()));
                        ctx.request_repaint();
                        Recorder {
                            child: Some(child),
                            buffer,
                            reader: Some(reader),
                            _tool: tool,
                        }
                    }
                    Err(error) => {
                        let _ = ready.send(Err(format!("无法启动录音线程：{error}")));
                        ctx.request_repaint();
                        Recorder {
                            child: Some(child),
                            buffer,
                            reader: None,
                            _tool: tool,
                        }
                    }
                }
            }
            Err(error) => {
                let _ = ready.send(Err(error));
                ctx.request_repaint();
                Recorder {
                    child: None,
                    buffer: Arc::new(Mutex::new(Vec::new())),
                    reader: None,
                    _tool: "",
                }
            }
        }
    }

    type Capture = (Child, &'static str, std::process::ChildStdout);

    fn spawn_tool() -> Result<Capture, String> {
        let attempts: [(&'static str, &[&str]); 3] = [
            (
                "parec",
                &[
                    "--format=s16le",
                    "--rate=16000",
                    "--channels=1",
                    "--raw",
                    "--latency-msec=50",
                ],
            ),
            (
                "arecord",
                &["-q", "-t", "raw", "-f", "S16_LE", "-r", "16000", "-c", "1"],
            ),
            (
                "pw-record",
                &["--format", "s16", "--rate", "16000", "--channels", "1", "-"],
            ),
        ];
        for (tool, args) in attempts {
            let child = Command::new(tool)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
            match child {
                Ok(mut child) => {
                    let Some(stdout) = child.stdout.take() else {
                        let _ = child.kill();
                        continue;
                    };
                    return Ok((child, tool, stdout));
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(format!("无法启动 {tool}：{error}")),
            }
        }
        Err("未找到录音工具（需要 parec、arecord 或 pw-record）".into())
    }

    pub(crate) fn stop(
        mut recorder: Recorder,
        _started_ms: i64,
        ctx: egui::Context,
    ) -> mpsc::Receiver<Result<AudioClip, String>> {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            if let Some(mut child) = recorder.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            if let Some(reader) = recorder.reader.take() {
                let _ = reader.join();
            }
            let samples = std::mem::take(
                &mut *recorder
                    .buffer
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
            let outcome = AudioClip::new(
                wav_from_pcm16(&samples, SAMPLE_RATE, CHANNELS),
                "audio/wav",
                "wav",
                (samples.len() as u64 * 1000) / (u64::from(SAMPLE_RATE) * u64::from(CHANNELS) * 2),
            )
            .ok_or_else(|| "没有录到音频，请检查系统麦克风权限".to_owned());
            let _ = sender.send(outcome);
            ctx.request_repaint();
        });
        receiver
    }

    impl Drop for Recorder {
        fn drop(&mut self) {
            if let Some(mut child) = self.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            if let Some(reader) = self.reader.take() {
                // The killed child closes stdout, so the reader exits promptly.
                let _ = reader.join();
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod platform {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::{JsFuture, spawn_local};

    use super::super::*;

    #[derive(Default)]
    struct State {
        recorder: Option<web_sys::MediaRecorder>,
        stream: Option<web_sys::MediaStream>,
        chunks: Rc<RefCell<Vec<web_sys::Blob>>>,
        on_data: Option<Closure<dyn FnMut(web_sys::BlobEvent)>>,
        on_error: Option<Closure<dyn FnMut(web_sys::Event)>>,
        error: Rc<RefCell<Option<String>>>,
    }

    pub(crate) struct Recorder {
        state: Option<Rc<RefCell<State>>>,
        cancelled: Rc<Cell<bool>>,
    }

    pub(crate) fn start(ctx: egui::Context, ready: mpsc::Sender<Result<(), String>>) -> Recorder {
        let state = Rc::new(RefCell::new(State::default()));
        let cancelled = Rc::new(Cell::new(false));
        let shared = Rc::clone(&state);
        let cancel = Rc::clone(&cancelled);
        spawn_local(async move {
            let outcome = start_async(&shared, &cancel).await;
            if outcome.is_err() {
                stop_stream(&shared);
            }
            let _ = ready.send(outcome);
            ctx.request_repaint();
        });
        Recorder {
            state: Some(state),
            cancelled,
        }
    }

    async fn start_async(
        state: &Rc<RefCell<State>>,
        cancelled: &Rc<Cell<bool>>,
    ) -> Result<(), String> {
        let window = web_sys::window().ok_or("浏览器窗口不可用")?;
        let devices = window
            .navigator()
            .media_devices()
            .map_err(|_| "浏览器不支持麦克风 API".to_owned())?;
        let constraints = web_sys::MediaStreamConstraints::new();
        constraints.set_audio_bool(true);
        let promise = devices
            .get_user_media_with_constraints(&constraints)
            .map_err(|_| "无法请求麦克风权限".to_owned())?;
        let stream: web_sys::MediaStream = JsFuture::from(promise)
            .await
            .map_err(|_| "麦克风权限被拒绝或不可用".to_owned())?
            .dyn_into()
            .map_err(|_| "麦克风返回了无效的音频流".to_owned())?;
        if cancelled.get() {
            stop_tracks(&stream);
            return Err("录音已取消".into());
        }
        // Publish the stream before constructing the recorder: every later
        // error path must be able to release the microphone through
        // `stop_stream`, not just drop the JS handle.
        state.borrow_mut().stream = Some(stream.clone());
        let recorder = web_sys::MediaRecorder::new_with_media_stream(&stream)
            .map_err(|_| "无法启动浏览器录音器".to_owned())?;
        let chunks = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&chunks);
        let on_data =
            Closure::<dyn FnMut(web_sys::BlobEvent)>::new(move |event: web_sys::BlobEvent| {
                if let Some(blob) = event.data() {
                    sink.borrow_mut().push(blob);
                }
            });
        recorder.set_ondataavailable(Some(on_data.as_ref().unchecked_ref()));
        let error = Rc::new(RefCell::new(None));
        let error_slot = Rc::clone(&error);
        let on_error = Closure::<dyn FnMut(web_sys::Event)>::new(move |_event| {
            *error_slot.borrow_mut() = Some("浏览器录音器报告错误".into());
        });
        recorder.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        recorder
            .start()
            .map_err(|_| "无法开始浏览器录音".to_owned())?;
        let mut slot = state.borrow_mut();
        slot.recorder = Some(recorder);
        slot.stream = Some(stream);
        slot.chunks = chunks;
        slot.on_data = Some(on_data);
        slot.on_error = Some(on_error);
        slot.error = error;
        Ok(())
    }

    pub(crate) fn stop(
        mut recorder: Recorder,
        started_ms: i64,
        ctx: egui::Context,
    ) -> mpsc::Receiver<Result<AudioClip, String>> {
        let (sender, receiver) = mpsc::channel();
        recorder.cancelled.set(true);
        let state = recorder
            .state
            .take()
            .unwrap_or_else(|| Rc::new(RefCell::new(State::default())));
        spawn_local(async move {
            let outcome = stop_async(&state, started_ms).await;
            let _ = sender.send(outcome);
            ctx.request_repaint();
        });
        receiver
    }

    async fn stop_async(state: &Rc<RefCell<State>>, started_ms: i64) -> Result<AudioClip, String> {
        let (recorder, stream, chunks, error) = {
            let mut slot = state.borrow_mut();
            (
                slot.recorder.take(),
                slot.stream.take(),
                Rc::clone(&slot.chunks),
                Rc::clone(&slot.error),
            )
        };
        let recorder = recorder.ok_or("录音器尚未开始")?;
        let stopped = js_sys::Promise::new(&mut |resolve, _reject| {
            let resolve = resolve.clone();
            let callback = Closure::once_into_js(move |_event: web_sys::Event| {
                let _ = resolve.call0(&JsValue::UNDEFINED);
            });
            recorder.set_onstop(Some(callback.unchecked_ref()));
        });
        if recorder.stop().is_err() {
            if let Some(stream) = &stream {
                stop_tracks(stream);
            }
            return Err("无法停止浏览器录音".into());
        }
        let _ = JsFuture::from(stopped).await;
        if let Some(stream) = &stream {
            stop_tracks(stream);
        }
        if let Some(message) = error.borrow_mut().take() {
            return Err(message);
        }
        let parts = js_sys::Array::new();
        for blob in chunks.borrow().iter() {
            parts.push(blob.as_ref());
        }
        if parts.length() == 0 {
            return Err("没有录到音频".into());
        }
        let blob: web_sys::Blob = web_sys::Blob::new_with_blob_sequence(&parts.into())
            .map_err(|_| "无法合并录音数据".to_owned())?;
        let mime = {
            let mime = recorder.mime_type();
            if mime.is_empty() {
                "audio/webm".to_owned()
            } else {
                mime
            }
        };
        let buffer = JsFuture::from(blob.array_buffer())
            .await
            .map_err(|_| "无法读取录音数据".to_owned())?;
        let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
        let format = match mime.as_str() {
            mime if mime.contains("ogg") => "ogg",
            mime if mime.contains("mp4") => "m4a",
            mime if mime.contains("wav") => "wav",
            _ => "webm",
        };
        AudioClip::new(bytes, &mime, format, (now_ms() - started_ms).max(0) as u64)
            .ok_or_else(|| "没有录到音频".into())
    }

    fn stop_stream(state: &Rc<RefCell<State>>) {
        let stream = state.borrow_mut().stream.take();
        if let Some(stream) = stream {
            stop_tracks(&stream);
        }
        if let Some(recorder) = state.borrow().recorder.as_ref() {
            let _ = recorder.stop();
        }
    }

    fn stop_tracks(stream: &web_sys::MediaStream) {
        let tracks = stream.get_tracks();
        for index in 0..tracks.length() {
            if let Ok(track) = tracks.get(index).dyn_into::<web_sys::MediaStreamTrack>() {
                track.stop();
            }
        }
    }

    impl Drop for Recorder {
        fn drop(&mut self) {
            self.cancelled.set(true);
            if let Some(state) = self.state.take() {
                stop_stream(&state);
            }
        }
    }
}
