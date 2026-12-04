//! LaTeX math for Markdown previews.
//!
//! LaTeX -> MathML (`pulldown-latex`) -> display list (`formulary`)
//! -> glyph outlines (`skrifa`) -> pixels (`tiny-skia`) -> egui texture.
//!
//! `egui_commonmark` only enables pulldown-cmark's math syntax when a
//! `render_math_fn` is installed, so `$...$` never has to be scanned here.
//! The raster cache is keyed by source, display mode, body size, ink color
//! and quantized pixels-per-point; a theme or DPI change re-rasterizes.
//! Supersampling is transient: only the final coverage texture is cached,
//! at the same logical size regardless of the pane width.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::sync::{Arc, OnceLock};

use eframe::egui::{
    self, Align, Color32, ColorImage, Context, Layout, Rect, RichText, Sense, TextureHandle,
    TextureOptions, Ui,
};
use egui::emath::GuiRounding;
use formulary::{LayoutOptions, MathFont, layout};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId as SkrifaGlyphId, MetadataProvider};

use crate::i18n::{self, Key, Lang};
use crate::text_overlay;

const STIX: &[u8] = include_bytes!("../assets/fonts/STIXTwoMath-Regular.otf");
const MAX_PIXMAP_PX: u32 = 8192;
// Limit the temporary supersampling mask per job (4 MiB RGBA). Very large
// formulas fall back to tiny-skia's native AA, rather than multiplying memory.
const SUPERSAMPLE_PIXEL_BUDGET: u32 = 1024 * 1024;
const CACHE_CAP: usize = 256;
const FORMULA_CAP: usize = 1024;
const WARM_BATCH: usize = 4;
#[cfg(not(target_arch = "wasm32"))]
const NATIVE_WORKER_MAX: usize = 4;
const PAD_PX: f32 = 1.0;

/// Formula work priority. A visible formula always jumps ahead of background
/// warming; the session the reader just opened comes next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum MathPriority {
    Background,
    Selected,
    Visible,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct FormulaKey {
    tex: String,
    display: bool,
    font_size_bits: u32,
}

impl FormulaKey {
    fn font_size(&self) -> f32 {
        f32::from_bits(self.font_size_bits)
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct RasterKey {
    formula: FormulaKey,
    rgba: u32,
    ppp_bits: u32,
}

impl RasterKey {
    fn new(tex: &str, display: bool, font_size: f32, color: Color32, ppp: f32) -> Self {
        Self {
            formula: FormulaKey {
                tex: tex.to_owned(),
                display,
                font_size_bits: font_size.to_bits(),
            },
            rgba: u32::from_be_bytes(color.to_array()),
            ppp_bits: ppp.to_bits(),
        }
    }

    fn ppp(&self) -> f32 {
        f32::from_bits(self.ppp_bits)
    }

    fn rgba(&self) -> [u8; 4] {
        let [r, g, b, a] = self.rgba.to_be_bytes();
        Color32::from_rgba_premultiplied(r, g, b, a).to_srgba_unmultiplied()
    }
}

struct QueuedJob {
    priority: MathPriority,
    seq: u64,
    key: RasterKey,
    layout: Arc<formulary::Layout>,
    rgba: [u8; 4],
    ppp: f32,
}

impl Ord for QueuedJob {
    fn cmp(&self, other: &Self) -> Ordering {
        self.priority
            .cmp(&other.priority)
            .then_with(|| other.seq.cmp(&self.seq))
    }
}

impl PartialOrd for QueuedJob {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for QueuedJob {
    fn eq(&self, other: &Self) -> bool {
        self.priority == other.priority && self.seq == other.seq
    }
}

impl Eq for QueuedJob {}

struct Finished {
    key: RasterKey,
    result: Result<MathRaster, String>,
}

struct WarmJob {
    priority: MathPriority,
    seq: u64,
    key: RasterKey,
}

impl Ord for WarmJob {
    fn cmp(&self, other: &Self) -> Ordering {
        self.priority
            .cmp(&other.priority)
            .then_with(|| other.seq.cmp(&self.seq))
    }
}

impl PartialOrd for WarmJob {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for WarmJob {
    fn eq(&self, other: &Self) -> bool {
        self.priority == other.priority && self.seq == other.seq
    }
}

impl Eq for WarmJob {}

enum FormulaState {
    Ready(Arc<formulary::Layout>),
    Failed(String),
}

enum ImageLookup {
    Ready(MathImage),
    Pending(egui::Vec2),
    Failed(String),
}

use jobs::Scheduler;

struct MathRaster {
    width: u32,
    height: u32,
    #[cfg(test)]
    baseline_from_top: f32,
    rgba: Vec<u8>,
    /// One mask per visible glyph, in raster pixels. Selection paints these
    /// individually instead of washing the whole formula image.
    cells: Vec<Rect>,
}

enum Entry {
    Ready(MathImage),
    Failed(String),
}

#[derive(Clone)]
pub(crate) struct MathImage {
    texture: TextureHandle,
    width: f32,
    height: f32,
    /// Glyph masks in image-local logical points, one per glyph.
    cells: Arc<[Rect]>,
}

struct Lru {
    map: HashMap<RasterKey, Entry>,
    order: VecDeque<RasterKey>,
}

impl Default for Lru {
    fn default() -> Self {
        Self::new()
    }
}

impl Lru {
    fn new() -> Self {
        Self {
            map: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    fn get(&mut self, key: &RasterKey) -> Option<&Entry> {
        if self.map.contains_key(key) {
            self.order.retain(|known| known != key);
            self.order.push_back(key.clone());
            self.map.get(key)
        } else {
            None
        }
    }

    fn insert(&mut self, key: RasterKey, value: Entry) {
        self.map.insert(key.clone(), value);
        self.order.retain(|known| known != &key);
        self.order.push_back(key);
        while self.order.len() > CACHE_CAP {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
    }
}

#[derive(Default)]
struct Inner {
    prepared: HashMap<(String, bool), Result<String, String>>,
    formulas: HashMap<FormulaKey, FormulaState>,
    /// Every formula seen through show or prefetch, even before its layout is
    /// ready. A theme change re-queues all of them for the new ink color.
    sources: HashSet<FormulaKey>,
    textures: Lru,
    /// Sources waiting for a layout before they can enter the raster queue.
    warm: BinaryHeap<WarmJob>,
    warming: HashSet<RasterKey>,
    pending: HashSet<RasterKey>,
    warm_seq: u64,
    /// True while the app is dragging a dock separator. Formula images already
    /// in the LRU still draw and scale, but no selection overlay, layout or
    /// texture upload runs; the drag must not look like a text selection and
    /// must not spend the UI thread on formula work.
    suppress_selection: bool,
    #[cfg(test)]
    layout_calls: u64,
}

pub(crate) struct MathCache {
    inner: RefCell<Inner>,
    scheduler: Scheduler,
    /// Unit tests keep the deterministic inline path; production and the
    /// dedicated async tests use the background scheduler.
    #[cfg(test)]
    synchronous: bool,
}

impl Default for MathCache {
    fn default() -> Self {
        Self {
            inner: RefCell::new(Inner::default()),
            scheduler: Scheduler::default(),
            #[cfg(test)]
            synchronous: true,
        }
    }
}

impl MathCache {
    /// Deterministic inline rendering for unit tests.
    #[cfg(test)]
    pub(crate) fn asynchronous() -> Self {
        Self {
            inner: RefCell::new(Inner::default()),
            scheduler: Scheduler::default(),
            synchronous: false,
        }
    }

    /// Draws inline or display math. Errors fall back to the `$...$` source
    /// with the parser's message in a tooltip.
    pub(crate) fn show(
        &self,
        ui: &mut Ui,
        color: Color32,
        muted: Color32,
        lang: Lang,
        tex: &str,
        inline: bool,
    ) {
        let font_size = ui
            .style()
            .text_styles
            .get(&egui::TextStyle::Body)
            .map_or(16.0, |font| font.size);
        let ppp = quantize_ppp(ui.ctx().pixels_per_point());
        let key = RasterKey::new(tex, !inline, font_size, color, ppp);
        let suppress_selection = self.inner.borrow().suppress_selection;

        match self.lookup(ui.ctx(), &key) {
            ImageLookup::Ready(image) if inline => {
                paint_inline(ui, &image, tex, font_size, suppress_selection);
            }
            ImageLookup::Ready(image) => {
                paint_display(ui, &image, tex, font_size, suppress_selection);
            }
            ImageLookup::Pending(size) if inline => {
                paint_pending_inline(ui, size, muted);
            }
            ImageLookup::Pending(size) => paint_pending_display(ui, size, muted),
            ImageLookup::Failed(error) => {
                let source = if inline {
                    format!("${tex}$")
                } else {
                    format!("$${tex}$$")
                };
                ui.label(RichText::new(source).color(muted))
                    .on_hover_text(format!("{}: {error}", i18n::t(lang, Key::MathRenderFailed)));
            }
        }
    }

    fn lookup(&self, _ctx: &Context, key: &RasterKey) -> ImageLookup {
        if let Some(entry) = self.inner.borrow_mut().textures.get(key) {
            return match entry {
                Entry::Ready(image) => ImageLookup::Ready(image.clone()),
                Entry::Failed(error) => ImageLookup::Failed(error.clone()),
            };
        }
        #[cfg(test)]
        if self.synchronous {
            return self.render_now(_ctx, key);
        }
        let ppp = key.ppp();
        let pending_size = if self.inner.borrow().pending.contains(key) {
            Some(
                self.inner
                    .borrow()
                    .formulas
                    .get(&key.formula)
                    .and_then(|state| match state {
                        FormulaState::Ready(layout) => Some(display_size(layout, ppp)),
                        FormulaState::Failed(_) => None,
                    })
                    .unwrap_or_else(|| egui::vec2(1., 1.)),
            )
        } else {
            None
        };
        if let Some(size) = pending_size {
            self.scheduler.promote(key, MathPriority::Visible);
            return ImageLookup::Pending(size);
        }
        // Never parse/layout MathML on the UI thread while a pane separator is
        // being dragged. The release frame resumes the normal queue; a minimal
        // placeholder keeps this frame cheap.
        if self.inner.borrow().suppress_selection
            && !self.inner.borrow().formulas.contains_key(&key.formula)
        {
            return ImageLookup::Pending(egui::vec2(1., 1.));
        }
        let layout = match self.formula(key) {
            Ok(layout) => layout,
            Err(error) => {
                self.inner
                    .borrow_mut()
                    .textures
                    .insert(key.clone(), Entry::Failed(error.clone()));
                return ImageLookup::Failed(error);
            }
        };
        let size = display_size(&layout, ppp);
        self.inner.borrow_mut().pending.insert(key.clone());
        self.scheduler
            .enqueue(key.clone(), layout, key.rgba(), ppp, MathPriority::Visible);
        ImageLookup::Pending(size)
    }

    #[cfg(test)]
    fn render_now(&self, ctx: &Context, key: &RasterKey) -> ImageLookup {
        let layout = match self.formula(key) {
            Ok(layout) => layout,
            Err(error) => {
                self.inner
                    .borrow_mut()
                    .textures
                    .insert(key.clone(), Entry::Failed(error.clone()));
                return ImageLookup::Failed(error);
            }
        };
        match render_raster(&layout, key.rgba(), key.ppp()) {
            Ok(raster) => ImageLookup::Ready(self.upload(ctx, key, raster)),
            Err(error) => {
                self.inner
                    .borrow_mut()
                    .textures
                    .insert(key.clone(), Entry::Failed(error.clone()));
                ImageLookup::Failed(error)
            }
        }
    }

    fn formula(&self, key: &RasterKey) -> Result<Arc<formulary::Layout>, String> {
        if let Some(state) = self.inner.borrow().formulas.get(&key.formula) {
            return match state {
                FormulaState::Ready(layout) => Ok(layout.clone()),
                FormulaState::Failed(error) => Err(error.clone()),
            };
        }
        let result = self.build_layout(&key.formula);
        let mut inner = self.inner.borrow_mut();
        inner.sources.insert(key.formula.clone());
        if inner.formulas.len() >= FORMULA_CAP {
            inner.formulas.clear();
        }
        match &result {
            Ok(layout) => {
                inner
                    .formulas
                    .insert(key.formula.clone(), FormulaState::Ready(layout.clone()));
            }
            Err(error) => {
                inner
                    .formulas
                    .insert(key.formula.clone(), FormulaState::Failed(error.clone()));
            }
        }
        result
    }

    fn build_layout(&self, key: &FormulaKey) -> Result<Arc<formulary::Layout>, String> {
        let mathml = self.prepare_cached(&key.tex, key.display)?;
        let font = math_font()?;
        let root = formulary::parse(&mathml).map_err(|error| error.to_string())?;
        let laid = layout(
            &root,
            font,
            &LayoutOptions {
                font_size: key.font_size(),
            },
        );
        #[cfg(test)]
        {
            self.inner.borrow_mut().layout_calls += 1;
        }
        Ok(Arc::new(laid))
    }

    fn prepare_cached(&self, tex: &str, display: bool) -> Result<String, String> {
        let key = (tex.to_string(), display);
        if let Some(hit) = self.inner.borrow().prepared.get(&key) {
            return hit.clone();
        }
        let result = prepare(tex, display);
        let mut inner = self.inner.borrow_mut();
        inner.prepared.insert(key, result.clone());
        if inner.prepared.len() > CACHE_CAP {
            inner.prepared.clear();
        }
        result
    }

    fn upload(&self, ctx: &Context, key: &RasterKey, raster: MathRaster) -> MathImage {
        let ppp = key.ppp();
        let pixels = ColorImage::from_rgba_unmultiplied(
            [raster.width as usize, raster.height as usize],
            &raster.rgba,
        );
        let texture = ctx.load_texture(
            format!("ziel-math-{}", hash_key(key)),
            pixels,
            // Fractional scaling must interpolate the coverage of fine strokes.
            // `paint` aligns near-1:1 images so linear filtering leaves them sharp.
            TextureOptions::LINEAR,
        );
        let cells: Arc<[Rect]> = raster
            .cells
            .iter()
            .map(|cell| {
                Rect::from_min_size(
                    egui::pos2(cell.min.x / ppp, cell.min.y / ppp),
                    cell.size() / ppp,
                )
            })
            .collect();
        let image = MathImage {
            texture,
            width: raster.width as f32 / ppp,
            height: raster.height as f32 / ppp,
            cells,
        };
        self.inner
            .borrow_mut()
            .textures
            .insert(key.clone(), Entry::Ready(image.clone()));
        image
    }

    fn request(&self, key: RasterKey, priority: MathPriority) {
        #[cfg(test)]
        if self.synchronous {
            return;
        }
        let mut inner = self.inner.borrow_mut();
        inner.sources.insert(key.formula.clone());
        if inner.textures.map.contains_key(&key) {
            return;
        }
        if inner.warming.contains(&key) {
            let mut jobs = std::mem::take(&mut inner.warm).into_vec();
            for job in &mut jobs {
                if job.key == key {
                    job.priority = job.priority.max(priority);
                }
            }
            inner.warm = jobs.into();
            return;
        }
        if inner.pending.contains(&key) {
            drop(inner);
            self.scheduler.promote(&key, priority);
            return;
        }
        let seq = inner.warm_seq;
        inner.warm_seq += 1;
        inner.warming.insert(key.clone());
        inner.warm.push(WarmJob { priority, seq, key });
    }

    /// Registers formulas found in Markdown for background layout/raster.
    /// Parsing is cheap; the actual layout and pixels are time-sliced by
    /// [`MathCache::pump`].
    pub(crate) fn prefetch_text(
        &self,
        text: &str,
        color: Color32,
        ppp: f32,
        font_size: f32,
        priority: MathPriority,
    ) {
        let ppp = quantize_ppp(ppp);
        for (tex, display) in math_sources(text) {
            self.request(
                RasterKey::new(&tex, display, font_size, color, ppp),
                priority,
            );
        }
    }

    /// Suppresses the selection overlay and all formula work while the app is
    /// dragging a dock separator. Existing textures stay readable and scale
    /// with the Markdown flow; nothing is re-rasterized for the new width.
    pub(crate) fn set_selection_suppressed(&self, suppress: bool) {
        self.inner.borrow_mut().suppress_selection = suppress;
    }

    /// Queues every remembered formula for a new ink color without blocking
    /// the UI. Used while the reader is still in “More” after a theme change.
    pub(crate) fn retheme(&self, color: Color32, ppp: f32) {
        let ppp = quantize_ppp(ppp);
        let sources: Vec<FormulaKey> = {
            let mut inner = self.inner.borrow_mut();
            // Old-color warm jobs are no longer interesting; keep only the
            // sources so the new palette can be rendered while “More” is open.
            inner.warm.clear();
            inner.warming.clear();
            inner.sources.iter().cloned().collect()
        };
        for formula in sources {
            self.request(
                RasterKey {
                    formula,
                    rgba: u32::from_be_bytes(color.to_array()),
                    ppp_bits: ppp.to_bits(),
                },
                MathPriority::Selected,
            );
        }
    }

    /// Uploads finished rasters and advances warm work. Call once per frame.
    pub(crate) fn pump(&self, ctx: &Context) {
        #[cfg(test)]
        if self.synchronous {
            return;
        }
        // A separator drag must not upload textures either: large uploads cause
        // visible hitches while the pointer is moving. Finished rasters wait in
        // the scheduler and are drained on the first idle frame.
        if self.inner.borrow().suppress_selection {
            return;
        }
        for Finished { key, result } in self.scheduler.take_finished() {
            let already = {
                let mut inner = self.inner.borrow_mut();
                inner.pending.remove(&key);
                inner.textures.map.contains_key(&key)
            };
            if already {
                continue;
            }
            match result {
                Ok(raster) => {
                    self.upload(ctx, &key, raster);
                }
                Err(error) => {
                    self.inner
                        .borrow_mut()
                        .textures
                        .insert(key, Entry::Failed(error));
                }
            }
        }
        // While the pointer is held (for example while dragging a dock
        // separator) the UI thread must stay free for relayout. Finished
        // textures are still uploaded above; new layout/raster work resumes on
        // the release frame. Existing formulas keep drawing from their cached
        // textures, so pane resizing never regenerates them.
        if ctx.input(|input| input.pointer.primary_down()) {
            return;
        }
        self.process_warm();
        self.scheduler.step();
        if self.has_pending() {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }

    fn process_warm(&self) {
        for _ in 0..WARM_BATCH {
            let job = {
                let mut inner = self.inner.borrow_mut();
                let Some(job) = inner.warm.pop() else {
                    break;
                };
                inner.warming.remove(&job.key);
                job
            };
            if self.inner.borrow().textures.map.contains_key(&job.key)
                || self.inner.borrow().pending.contains(&job.key)
            {
                continue;
            }
            let layout = match self.formula(&job.key) {
                Ok(layout) => layout,
                Err(error) => {
                    self.inner
                        .borrow_mut()
                        .textures
                        .insert(job.key, Entry::Failed(error));
                    continue;
                }
            };
            let rgba = job.key.rgba();
            let ppp = job.key.ppp();
            self.inner.borrow_mut().pending.insert(job.key.clone());
            self.scheduler
                .enqueue(job.key, layout, rgba, ppp, job.priority);
        }
    }

    pub(crate) fn has_pending(&self) -> bool {
        #[cfg(test)]
        if self.synchronous {
            return false;
        }
        let inner = self.inner.borrow();
        !inner.pending.is_empty() || !inner.warm.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn layout_call_count(&self) -> u64 {
        self.inner.borrow().layout_calls
    }
}

fn display_size(layout: &formulary::Layout, ppp: f32) -> egui::Vec2 {
    let width = (PAD_PX * 2.0 + layout.width * ppp).ceil().max(1.0) / ppp;
    let height = (PAD_PX * 2.0 + (layout.ascent + layout.descent) * ppp)
        .ceil()
        .max(1.0)
        / ppp;
    egui::vec2(width, height)
}

/// Extracts inline and display math from Markdown exactly like
/// `egui_commonmark` does, so warming never mistakes code for formulas.
pub(crate) fn math_sources(text: &str) -> Vec<(String, bool)> {
    let mut options = pulldown_cmark::Options::empty();
    options.insert(pulldown_cmark::Options::ENABLE_MATH);
    let mut seen = HashSet::new();
    let mut sources = Vec::new();
    for event in pulldown_cmark::Parser::new_ext(text, options) {
        let (tex, display) = match event {
            pulldown_cmark::Event::InlineMath(tex) => (tex.into_string(), false),
            pulldown_cmark::Event::DisplayMath(tex) => (tex.into_string(), true),
            _ => continue,
        };
        if !tex.trim().is_empty() && seen.insert((tex.clone(), display)) {
            sources.push((tex, display));
        }
    }
    sources
}

fn render_raster(
    layout: &formulary::Layout,
    rgba: [u8; 4],
    ppp: f32,
) -> Result<MathRaster, String> {
    let font = math_font()?;
    rasterize(layout, font, rgba, ppp)
}

#[cfg(not(target_arch = "wasm32"))]
mod jobs {
    use super::*;
    use std::cell::Cell;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering as AtomicOrdering};
    use std::sync::{Condvar, Mutex, MutexGuard};

    pub(super) struct Scheduler {
        shared: Arc<Shared>,
        started: Cell<bool>,
    }

    impl Default for Scheduler {
        fn default() -> Self {
            Self {
                shared: Arc::new(Shared::default()),
                started: Cell::new(false),
            }
        }
    }

    struct Shared {
        queue: Mutex<BinaryHeap<QueuedJob>>,
        wake: Condvar,
        results: Mutex<Vec<Finished>>,
        next_seq: AtomicU64,
        closed: AtomicBool,
    }

    impl Default for Shared {
        fn default() -> Self {
            Self {
                queue: Mutex::new(BinaryHeap::new()),
                wake: Condvar::new(),
                results: Mutex::new(Vec::new()),
                next_seq: AtomicU64::new(0),
                closed: AtomicBool::new(false),
            }
        }
    }

    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    impl Scheduler {
        pub(super) fn enqueue(
            &self,
            key: RasterKey,
            layout: Arc<formulary::Layout>,
            rgba: [u8; 4],
            ppp: f32,
            priority: MathPriority,
        ) {
            let seq = self.shared.next_seq.fetch_add(1, AtomicOrdering::Relaxed);
            lock(&self.shared.queue).push(QueuedJob {
                priority,
                seq,
                key,
                layout,
                rgba,
                ppp,
            });
            // Workers park on this condition variable after draining the queue;
            // without a notification every later formula would wait forever.
            self.shared.wake.notify_all();
            if !self.started.replace(true) {
                let workers = std::thread::available_parallelism()
                    .map_or(2, |count| (count.get() / 2).clamp(1, NATIVE_WORKER_MAX));
                for index in 0..workers {
                    let shared = Arc::clone(&self.shared);
                    let _ = std::thread::Builder::new()
                        .name(format!("ziel-math-{index}"))
                        .spawn(move || worker(shared));
                }
            }
        }

        pub(super) fn take_finished(&self) -> Vec<Finished> {
            std::mem::take(&mut *lock(&self.shared.results))
        }

        /// Raises a still-queued job to the caller's priority. Jobs already in
        /// a worker cannot be preempted, but they finish one formula at a time.
        pub(super) fn promote(&self, key: &RasterKey, priority: MathPriority) {
            let mut queue = lock(&self.shared.queue);
            if !queue
                .iter()
                .any(|job| job.key == *key && job.priority < priority)
            {
                return;
            }
            let mut jobs = std::mem::take(&mut *queue).into_vec();
            for job in &mut jobs {
                if job.key == *key {
                    job.priority = job.priority.max(priority);
                }
            }
            *queue = jobs.into();
        }

        pub(super) fn step(&self) {}
    }

    impl Drop for Scheduler {
        fn drop(&mut self) {
            self.shared.closed.store(true, AtomicOrdering::SeqCst);
            self.shared.wake.notify_all();
        }
    }

    fn worker(shared: Arc<Shared>) {
        loop {
            let job = {
                let mut queue = lock(&shared.queue);
                loop {
                    if shared.closed.load(AtomicOrdering::SeqCst) {
                        return;
                    }
                    if let Some(job) = queue.pop() {
                        break job;
                    }
                    queue = match shared.wake.wait(queue) {
                        Ok(queue) => queue,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                }
            };
            let result = render_raster(&job.layout, job.rgba, job.ppp);
            lock(&shared.results).push(Finished {
                key: job.key,
                result,
            });
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod jobs {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    pub(super) struct Scheduler {
        queue: RefCell<BinaryHeap<QueuedJob>>,
        results: RefCell<Vec<Finished>>,
        seq: Cell<u64>,
    }

    impl Scheduler {
        pub(super) fn enqueue(
            &self,
            key: RasterKey,
            layout: Arc<formulary::Layout>,
            rgba: [u8; 4],
            ppp: f32,
            priority: MathPriority,
        ) {
            let seq = self.seq.get();
            self.seq.set(seq + 1);
            self.queue.borrow_mut().push(QueuedJob {
                priority,
                seq,
                key,
                layout,
                rgba,
                ppp,
            });
        }

        pub(super) fn take_finished(&self) -> Vec<Finished> {
            self.results.borrow_mut().drain(..).collect()
        }

        pub(super) fn promote(&self, key: &RasterKey, priority: MathPriority) {
            let mut queue = self.queue.borrow_mut();
            if !queue
                .iter()
                .any(|job| job.key == *key && job.priority < priority)
            {
                return;
            }
            let mut jobs = std::mem::take(&mut *queue).into_vec();
            for job in &mut jobs {
                if job.key == *key {
                    job.priority = job.priority.max(priority);
                }
            }
            *queue = jobs.into();
        }

        /// The browser has no worker threads; render at most one formula per
        /// frame so a long session can never block the event loop.
        pub(super) fn step(&self) {
            let Some(job) = self.queue.borrow_mut().pop() else {
                return;
            };
            let result = render_raster(&job.layout, job.rgba, job.ppp);
            self.results.borrow_mut().push(Finished {
                key: job.key,
                result,
            });
        }
    }
}

fn paint_inline(
    ui: &mut Ui,
    image: &MathImage,
    tex: &str,
    font_size: f32,
    suppress_selection: bool,
) {
    let size = egui::vec2(image.width.max(1.0), image.height.max(1.0));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let rect = paint(ui, rect, image);
    if !suppress_selection {
        overlay_math(ui, rect, image, tex, true, font_size);
    }
}

fn paint_display(
    ui: &mut Ui,
    image: &MathImage,
    tex: &str,
    font_size: f32,
    suppress_selection: bool,
) {
    // Break out of the paragraph row first; a display formula owns a full line.
    ui.end_row();
    let available = ui.available_width().max(1.0);
    let scale = (available / image.width.max(1.0)).min(1.0);
    let size = egui::vec2(image.width * scale, image.height * scale);
    ui.allocate_ui_with_layout(
        egui::vec2(available, size.y),
        Layout::top_down(Align::Center),
        |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let rect = paint(ui, rect, image);
            if !suppress_selection {
                overlay_math(ui, rect, image, tex, false, font_size);
            }
        },
    );
    ui.end_row();
}

fn paint_pending_inline(ui: &mut Ui, size: egui::Vec2, muted: Color32) {
    let size = egui::vec2(size.x.max(1.0), size.y.max(1.0));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    placeholder(ui, rect, muted);
}

fn paint_pending_display(ui: &mut Ui, size: egui::Vec2, muted: Color32) {
    ui.end_row();
    let available = ui.available_width().max(1.0);
    let scale = (available / size.x.max(1.0)).min(1.0);
    let size = egui::vec2(size.x * scale, size.y * scale);
    ui.allocate_ui_with_layout(
        egui::vec2(available, size.y),
        Layout::top_down(Align::Center),
        |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            placeholder(ui, rect, muted);
        },
    );
    ui.end_row();
}

/// A formula keeps its exact slot while the background pass finishes, so the
/// surrounding Markdown never reflows when the texture arrives.
fn placeholder(ui: &Ui, rect: Rect, muted: Color32) {
    ui.painter().rect_filled(
        rect,
        egui::CornerRadius::same(2),
        muted.gamma_multiply(0.12),
    );
    ui.ctx().request_repaint();
}

/// Puts the original LaTeX (with delimiters) under the formula image as
/// invisible selectable text. A drag from surrounding Markdown text into the
/// formula therefore copies `$...$` in place, while the visible wash is
/// restricted to the glyph cells the pointer crossed.
fn overlay_math(
    ui: &mut Ui,
    rect: Rect,
    image: &MathImage,
    tex: &str,
    inline: bool,
    font_size: f32,
) {
    let text = if inline {
        format!("${tex}$")
    } else {
        format!("$${tex}$$")
    };
    let mut source_size = (font_size * 0.75).clamp(8.0, 14.0);
    let mut galley =
        text_overlay::transparent_galley(ui, &text, egui::FontId::proportional(source_size));
    if rect.width() > 1.0 && galley.size().x > rect.width() {
        source_size = (source_size * rect.width() / galley.size().x).clamp(5.0, source_size);
        galley =
            text_overlay::transparent_galley(ui, &text, egui::FontId::proportional(source_size));
    }
    let pos = if inline {
        rect.left_top()
    } else {
        egui::pos2(rect.center().x - galley.size().x / 2.0, rect.top())
    };
    let scale = if image.width > 1.0 {
        rect.width() / image.width
    } else {
        1.0
    };
    let cells: Vec<Rect> = image
        .cells
        .iter()
        .map(|cell| Rect::from_min_size(rect.min + cell.min.to_vec2() * scale, cell.size() * scale))
        .collect();
    text_overlay::overlay_galley(
        ui,
        rect.expand(1.0),
        rect.expand(1.0),
        text_overlay::SelectionVisual::Cells(&cells),
        pos,
        galley,
    );
}

/// Keep 1:1 texels aligned with physical pixels. Leave genuinely rescaled
/// images alone so they still respect the measured Markdown width and aspect.
fn formula_paint_rect(rect: Rect, texture_size: egui::Vec2, ppp: f32) -> Rect {
    if ((rect.size() * ppp) - texture_size).abs().max_elem() <= 0.5 {
        Rect::from_min_size(rect.min.round_to_pixels(ppp), texture_size / ppp)
    } else {
        rect
    }
}

fn paint(ui: &Ui, rect: Rect, image: &MathImage) -> Rect {
    let rect = formula_paint_rect(rect, image.texture.size_vec2(), ui.pixels_per_point());
    ui.painter().image(
        image.texture.id(),
        rect,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    rect
}

/// Rasterizes one formula without touching the cache. Used by tests; the
/// production path prepares the MathML once and reuses it across colors.
#[cfg(test)]
fn render_math(
    tex: &str,
    display: bool,
    font_size: f32,
    rgba: [u8; 4],
    ppp: f32,
) -> Result<MathRaster, String> {
    let mathml = prepare(tex, display)?;
    layout_and_raster(&mathml, font_size, rgba, ppp)
}

#[cfg(test)]
fn layout_and_raster(
    mathml: &str,
    font_size: f32,
    rgba: [u8; 4],
    ppp: f32,
) -> Result<MathRaster, String> {
    let font = math_font()?;
    let root = formulary::parse(mathml).map_err(|error| error.to_string())?;
    let laid = layout(&root, font, &LayoutOptions { font_size });
    rasterize(&laid, font, rgba, ppp)
}

fn math_font() -> Result<&'static MathFont<'static>, String> {
    static FONT: OnceLock<Result<MathFont<'static>, String>> = OnceLock::new();
    FONT.get_or_init(|| MathFont::new(STIX, 0).map_err(|error| error.to_string()))
        .as_ref()
        .map_err(|error| error.clone())
}

fn prepare(tex: &str, display: bool) -> Result<String, String> {
    let mathml = latex_to_mathml(tex, display)?;
    // Validate once now so a broken formula is cached as an error instead of
    // surfacing the same message from every layout attempt.
    formulary::parse(&mathml).map_err(|error| error.to_string())?;
    Ok(mathml)
}

fn latex_to_mathml(tex: &str, display: bool) -> Result<String, String> {
    let storage = pulldown_latex::Storage::new();
    let parser = pulldown_latex::Parser::new(tex, &storage);
    let events: Vec<_> = parser.collect();
    if let Some(error) = events.iter().find_map(|event| event.as_ref().err()) {
        return Err(error.to_string());
    }
    let mut mathml = String::new();
    let config = pulldown_latex::RenderConfig {
        display_mode: if display {
            pulldown_latex::config::DisplayMode::Block
        } else {
            pulldown_latex::config::DisplayMode::Inline
        },
        ..pulldown_latex::RenderConfig::default()
    };
    pulldown_latex::push_mathml(&mut mathml, events.into_iter(), config)
        .map_err(|error| error.to_string())?;
    let mathml = repair_pulldown_mathml(&mathml);
    if mathml.contains("<merror") {
        return Err("invalid math".to_string());
    }
    Ok(mathml)
}

/// pulldown-latex can emit bare `<` (invalid XML) and `&nbsp;`; formulary's XML
/// parser only accepts well-formed markup and the five predefined entities.
fn repair_pulldown_mathml(input: &str) -> String {
    let input = input
        .replace("&amp;nbsp;", "&#160;")
        .replace("&nbsp;", "&#160;");
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'<' => {
                let next = bytes.get(index + 1).copied();
                let is_tag = matches!(next, Some(b'/' | b'!' | b'?' | b'a'..=b'z' | b'A'..=b'Z'));
                if is_tag && let Some(end) = bytes[index..].iter().position(|byte| *byte == b'>') {
                    out.push_str(&repair_tag_spacing(&input[index..index + end + 1]));
                    index += end + 1;
                    continue;
                }
                out.push_str("&lt;");
                index += 1;
            }
            b'&' => {
                if let Some(end) = bytes[index..].iter().position(|byte| *byte == b';') {
                    let entity = &input[index..=index + end];
                    if is_xml_entity(entity) {
                        out.push_str(entity);
                        index += end + 1;
                        continue;
                    }
                }
                out.push_str("&amp;");
                index += 1;
            }
            _ => {
                let ch = input[index..].chars().next().unwrap_or('\u{FFFD}');
                out.push(ch);
                index += ch.len_utf8();
            }
        }
    }
    out
}

/// `pulldown-latex` can emit adjacent attributes without whitespace, e.g.
/// `<mo stretchy="true"minsize="1.8em">` for `\Big\lfloor`. XML parsers
/// reject that, so insert a space when a closing quote is directly followed by
/// another attribute name.
fn repair_tag_spacing(tag: &str) -> String {
    let mut out = String::with_capacity(tag.len() + 4);
    let mut in_quote = false;
    let mut closed_quote = false;
    for ch in tag.chars() {
        if closed_quote && (ch.is_ascii_alphabetic() || matches!(ch, '_' | ':')) {
            out.push(' ');
        }
        closed_quote = false;
        if ch == '"' {
            if in_quote {
                in_quote = false;
                closed_quote = true;
            } else {
                in_quote = true;
            }
        }
        out.push(ch);
    }
    out
}

fn is_xml_entity(entity: &str) -> bool {
    if matches!(entity, "&amp;" | "&lt;" | "&gt;" | "&quot;" | "&apos;") {
        return true;
    }
    let Some(body) = entity
        .strip_prefix("&#")
        .and_then(|body| body.strip_suffix(';'))
    else {
        return false;
    };
    let (hex, digits) = if let Some(rest) = body.strip_prefix(['x', 'X']) {
        (true, rest)
    } else {
        (false, body)
    };
    !digits.is_empty()
        && digits.chars().all(|ch| {
            if hex {
                ch.is_ascii_hexdigit()
            } else {
                ch.is_ascii_digit()
            }
        })
}

fn rasterize(
    laid: &formulary::Layout,
    font: &MathFont<'_>,
    rgba: [u8; 4],
    ppp: f32,
) -> Result<MathRaster, String> {
    let width_px = (PAD_PX * 2.0 + laid.width * ppp).ceil().max(1.0) as u32;
    let height_px = (PAD_PX * 2.0 + (laid.ascent + laid.descent) * ppp)
        .ceil()
        .max(1.0) as u32;
    if width_px > MAX_PIXMAP_PX || height_px > MAX_PIXMAP_PX {
        return Err("formula is too large to rasterize".to_string());
    }

    let factor = coverage_sample_factor(width_px, height_px);
    let transform = tiny_skia::Transform::from_scale(factor as f32, factor as f32);
    let mut pixmap = tiny_skia::Pixmap::new(width_px * factor, height_px * factor)
        .ok_or_else(|| "pixmap allocation failed".to_string())?;
    let mut paint = tiny_skia::Paint::default();
    // Every item uses the same ink. Rasterize only its coverage so averaging
    // transparent pixels cannot desaturate the ink or darken colored edges.
    paint.set_color(tiny_skia::Color::WHITE);
    paint.anti_alias = true;

    let face = FontRef::from_index(STIX, 0).map_err(|error| error.to_string())?;
    let outlines = face.outline_glyphs();
    let em = font.units_per_em().max(1.0);
    let mut cells = Vec::new();

    for item in &laid.items {
        match item {
            formulary::Item::Glyph {
                id,
                x,
                y,
                size,
                advance,
                mirrored,
                ..
            } => {
                let Some(glyph) = outlines.get(SkrifaGlyphId::new(u32::from(id.0))) else {
                    continue;
                };
                let scale = size / em;
                let (tx, sx) = if *mirrored {
                    (x + advance, -scale)
                } else {
                    (*x, scale)
                };
                // A selection cell follows the glyph's advance and script size;
                // this keeps superscripts and subscripts in their own smaller
                // boxes instead of washing the formula's full line height.
                let left = PAD_PX + x * ppp;
                let right = PAD_PX + (x + advance) * ppp;
                let baseline = PAD_PX + (laid.ascent + y) * ppp;
                let top = (baseline - size * 0.82 * ppp).max(PAD_PX);
                let bottom = (baseline + size * 0.2 * ppp).min(height_px as f32 - PAD_PX);
                if right - left >= 0.05 && bottom > top {
                    cells.push(Rect::from_min_max(
                        egui::pos2(left, top),
                        egui::pos2(right, bottom),
                    ));
                }
                let mut pen = GlyphPen {
                    path: tiny_skia::PathBuilder::new(),
                    tx,
                    sx,
                    scale,
                    glyph_y: *y,
                    ascent: laid.ascent,
                    ppp,
                };
                if glyph
                    .draw(
                        DrawSettings::unhinted(Size::unscaled(), LocationRef::default()),
                        &mut pen,
                    )
                    .is_err()
                {
                    continue;
                }
                if let Some(path) = pen.path.finish() {
                    pixmap.fill_path(&path, &paint, tiny_skia::FillRule::Winding, transform, None);
                }
            }
            formulary::Item::Rule { x, y, w, h, .. } => {
                let rx = PAD_PX + x * ppp;
                let ry = PAD_PX + (laid.ascent + y) * ppp;
                if let Some(rect) =
                    tiny_skia::Rect::from_xywh(rx, ry, (w * ppp).max(0.0), (h * ppp).max(0.0))
                {
                    pixmap.fill_rect(rect, &paint, transform, None);
                }
            }
            _ => {}
        }
    }

    Ok(MathRaster {
        width: width_px,
        height: height_px,
        #[cfg(test)]
        baseline_from_top: PAD_PX + laid.ascent * ppp,
        rgba: resolve_coverage(&pixmap, factor as usize, rgba),
        cells,
    })
}

fn coverage_sample_factor(width: u32, height: u32) -> u32 {
    [4, 2]
        .into_iter()
        .find(|&factor| {
            width * factor <= MAX_PIXMAP_PX
                && height * factor <= MAX_PIXMAP_PX
                && (width * height) <= SUPERSAMPLE_PIXEL_BUDGET / (factor * factor)
        })
        .unwrap_or(1)
}

/// Box-filter the high-resolution mask exactly once, using only samples inside
/// each destination pixel. Averaging coverage (not colors) preserves subpixel
/// strokes without blurring the adjacent pixels or creating a sharpening halo.
fn resolve_coverage(pixmap: &tiny_skia::Pixmap, factor: usize, ink: [u8; 4]) -> Vec<u8> {
    let [r, g, b, opacity] = ink;
    let pitch = pixmap.width() as usize;
    let denom = (factor * factor * 255) as u32;
    let mut rgba = Vec::with_capacity(pixmap.pixels().len() / (factor * factor) * 4);
    for rows in pixmap.pixels().chunks_exact(pitch * factor) {
        for x in (0..pitch).step_by(factor) {
            let coverage: u32 = rows
                .chunks_exact(pitch)
                .flat_map(|row| &row[x..x + factor])
                .map(|sample| u32::from(sample.alpha()))
                .sum();
            let alpha = ((coverage * u32::from(opacity) + denom / 2) / denom) as u8;
            rgba.extend_from_slice(&[r, g, b, alpha]);
        }
    }
    rgba
}

struct GlyphPen {
    path: tiny_skia::PathBuilder,
    tx: f32,
    sx: f32,
    scale: f32,
    glyph_y: f32,
    ascent: f32,
    ppp: f32,
}

impl GlyphPen {
    fn map(&self, fx: f32, fy: f32) -> (f32, f32) {
        let px = PAD_PX + (self.tx + fx * self.sx) * self.ppp;
        let py = PAD_PX + (self.ascent + self.glyph_y) * self.ppp - fy * self.scale * self.ppp;
        (px, py)
    }
}

impl OutlinePen for GlyphPen {
    fn move_to(&mut self, x: f32, y: f32) {
        let (px, py) = self.map(x, y);
        self.path.move_to(px, py);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (px, py) = self.map(x, y);
        self.path.line_to(px, py);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (cx, cy) = self.map(cx, cy);
        let (px, py) = self.map(x, y);
        self.path.quad_to(cx, cy, px, py);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let (c0x, c0y) = self.map(cx0, cy0);
        let (c1x, c1y) = self.map(cx1, cy1);
        let (px, py) = self.map(x, y);
        self.path.cubic_to(c0x, c0y, c1x, c1y, px, py);
    }

    fn close(&mut self) {
        self.path.close();
    }
}

fn quantize_ppp(ppp: f32) -> f32 {
    let ppp = if ppp.is_finite() { ppp } else { 1.0 };
    // Quarter-point buckets let a 1.2/1.3 style scale mismatch resample the
    // texture by several percent, which shows up as blurry glyph edges. A
    // 1/16 bucket keeps the cache bounded without visible scaling.
    let quantized = (ppp.max(0.25) * 16.0).round() / 16.0;
    if quantized.is_finite() && quantized > 0.0 {
        quantized
    } else {
        1.0
    }
}

fn hash_key(key: &RasterKey) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn inline_formula_renders_pixels() {
        let raster = render_math("E = mc^2", false, 16.0, [0, 0, 0, 255], 1.0)
            .expect("inline formula renders");
        assert!(raster.width > 0 && raster.height > 0);
        assert!(raster.rgba.iter().any(|alpha| *alpha > 0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn thin_rule_keeps_fractional_coverage_on_both_sides_of_a_pixel_boundary() {
        let font = math_font().expect("embedded math font");
        for ink in [[12, 34, 56, 255], [210, 224, 239, 144]] {
            let laid = formulary::Layout {
                width: 12.,
                ascent: 1.,
                descent: 3.,
                items: vec![formulary::Item::Rule {
                    x: 0.,
                    y: -0.2,
                    w: 12.,
                    h: 0.4,
                    color: None,
                }],
            };
            let raster = rasterize(&laid, font, ink, 1.).expect("thin rule");
            let stride = raster.width as usize * 4;
            let center: Vec<_> = raster
                .rgba
                .chunks_exact(stride)
                .map(|row| &row[20..24])
                .collect();
            for pixel in &center[1..=2] {
                assert_eq!(&pixel[..3], &ink[..3]);
                let expected = f32::from(ink[3]) * 0.2;
                assert!(
                    (f32::from(pixel[3]) - expected).abs() <= 6.,
                    "expected 20% coverage in both rows, got {center:?}"
                );
            }
            assert!(
                center
                    .iter()
                    .enumerate()
                    .all(|(i, pixel)| (1..=2).contains(&i) || pixel[3] == 0),
                "AA must not bleed into other rows"
            );
        }
        assert_eq!(coverage_sample_factor(255, 75), 4);
        assert_eq!(coverage_sample_factor(2048, 95), 2);
        assert_eq!(coverage_sample_factor(MAX_PIXMAP_PX, 1024), 1);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn gaussian_integral_uses_linear_sampling_and_aligns_only_at_native_size() {
        let ctx = Context::default();
        let cache = MathCache::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            cache.show(
                ui,
                Color32::BLACK,
                Color32::GRAY,
                Lang::Zh,
                r"\int_0^\infty e^{-x^2}\,\mathrm{d}x=\frac{\sqrt{\pi}}{2}",
                false,
            );
        });
        let formula = output
            .textures_delta
            .set
            .iter()
            .find(|(id, _)| **id != egui::TextureId::default())
            .and_then(|(_, images)| images.first())
            .expect("integral texture uploaded");
        assert_eq!(formula.options, TextureOptions::LINEAR);
        output.textures_delta.clear();

        let texture_size = egui::vec2(150., 54.);
        let ppp = 1.5;
        let rect = Rect::from_min_size(egui::pos2(10.2, 4.1), texture_size / ppp);
        let aligned = formula_paint_rect(rect, texture_size, ppp);
        assert_eq!(aligned.min * ppp, egui::pos2(15., 6.));
        assert_eq!(aligned.size(), rect.size());
        let narrow = Rect::from_min_size(rect.min, rect.size() * 0.6);
        assert_eq!(formula_paint_rect(narrow, texture_size, ppp), narrow);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn display_formula_is_taller_and_baseline_is_inside() {
        let inline = render_math("E = mc^2", false, 16.0, [0, 0, 0, 255], 1.0)
            .expect("inline formula renders");
        let display = render_math(
            r"\sum_{i=0}^{n} i = \frac{n(n+1)}{2}",
            true,
            16.0,
            [0, 0, 0, 255],
            1.0,
        )
        .expect("display formula renders");
        assert!(display.height > inline.height);
        assert!(display.baseline_from_top > 0.0);
        assert!(display.baseline_from_top < display.height as f32);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn broken_formula_is_an_error() {
        assert!(render_math(r"\frac{", false, 16.0, [0, 0, 0, 255], 1.0).is_err());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn less_than_and_control_space_survive_mathml_repair() {
        let cases = r"|x| = \begin{cases} x & x \ge 0 \\ -x & x < 0 \end{cases}";
        assert!(render_math(cases, true, 16.0, [0, 0, 0, 255], 1.0).is_ok());
        assert!(
            render_math(
                r"\forall x \in \mathbb{R},\ \hat{x}",
                false,
                16.0,
                [0, 0, 0, 255],
                1.0,
            )
            .is_ok()
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn big_delimiters_and_floor_render() {
        let cases = [
            r"\Big\lfloor\frac{t}{Q}[x]_Q\Big\rfloor=\frac{t[x]_Q-|tx|_Q}{Q},",
            r"\left\lfloor\frac{a}{b}\right\rfloor",
            r"\Bigl\lfloor x \Bigr\rfloor",
        ];
        for tex in cases {
            render_math(tex, true, 16.0, [0, 0, 0, 255], 1.0)
                .unwrap_or_else(|error| panic!("{tex}: {error}"));
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn failed_formula_shows_a_localized_tooltip() {
        let ctx = Context::default();
        let cache = MathCache::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(480., 200.));
        let show = |ctx: &Context| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(0.0),
                    ..Default::default()
                },
                |ui| {
                    cache.show(
                        ui,
                        Color32::BLACK,
                        Color32::GRAY,
                        Lang::Zh,
                        r"\frac{",
                        false,
                    )
                },
            );
            output.textures_delta.clear();
            output
        };
        let first = show(&ctx);
        let center = first
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text().contains(r"\frac{") => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .expect("the broken formula should fall back to its source");

        let mut hover = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(1.0),
                events: vec![egui::Event::PointerMoved(center)],
                ..Default::default()
            },
            |ui| {
                cache.show(
                    ui,
                    Color32::BLACK,
                    Color32::GRAY,
                    Lang::Zh,
                    r"\frac{",
                    false,
                )
            },
        );
        hover.textures_delta.clear();
        let mut shown = false;
        for time in [2.0, 2.5, 3.0] {
            let mut settled = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    cache.show(
                        ui,
                        Color32::BLACK,
                        Color32::GRAY,
                        Lang::Zh,
                        r"\frac{",
                        false,
                    )
                },
            );
            for shape in &settled.shapes {
                if let egui::Shape::Text(text) = &shape.shape {
                    shown |= text.galley.text().contains("无法渲染该公式");
                }
            }
            settled.textures_delta.clear();
            if shown {
                break;
            }
        }
        assert!(
            shown,
            "hovering the fallback should show the localized error"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_narrower_pane_reuses_the_formula_raster() {
        let ctx = Context::default();
        let cache = MathCache::default();
        let formula = [r"\frac{\sqrt{x^2+1}}{2}", r"\int_0^1 t^2\,\mathrm{d}t"]
            .repeat(6)
            .join(" + ");
        let render = |width: f32| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 200.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    cache.show(ui, Color32::BLACK, Color32::GRAY, Lang::Zh, &formula, false);
                },
            );
            let upload = output
                .textures_delta
                .set
                .keys()
                .any(|id| *id != egui::TextureId::default());
            output.textures_delta.clear();
            let mesh = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Mesh(mesh) => Some(mesh),
                    _ => None,
                })
                .expect("display formula image");
            (mesh.texture_id, mesh.calc_bounds().width(), upload)
        };
        let (wide_id, wide, uploaded) = render(640.);
        let layouts = cache.layout_call_count();
        assert!(uploaded && layouts > 0);
        let (narrow_id, narrow, uploaded) = render(320.);
        assert!(narrow < wide);
        assert!(
            !uploaded,
            "changing the available width must not upload a new texture"
        );
        assert_eq!(narrow_id, wide_id);
        assert_eq!(cache.layout_call_count(), layouts);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dragging_from_text_across_a_formula_copies_the_latex() {
        let ctx = Context::default();
        ctx.set_visuals(crate::app_visuals(false));
        let cache = MathCache::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 160.));
        let render = |events, time| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("before");
                        cache.show(ui, Color32::BLACK, Color32::GRAY, Lang::Zh, "E=mc^2", true);
                        ui.label("after");
                    });
                },
            );
            output.textures_delta.clear();
            output
        };
        let first = render(vec![], 0.0);
        let text_rect = |text: &str| {
            first.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(shape) if shape.galley.text() == text => {
                    Some(shape.visual_bounding_rect())
                }
                _ => None,
            })
        };
        let before = text_rect("before").expect("before label");
        let after = text_rect("after").expect("after label");
        let start = before.left_center() + egui::vec2(1.0, 0.0);
        let end = after.right_center() - egui::vec2(1.0, 0.0);
        let formula = first
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) => Some(mesh.calc_bounds()),
                egui::Shape::Rect(rect) if rect.brush.is_some() => Some(rect.rect),
                _ => None,
            })
            .expect("formula image");
        let press = egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        };
        let release = egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        };
        render(vec![egui::Event::PointerMoved(start), press], 1.0);
        let mid = render(vec![egui::Event::PointerMoved(formula.center())], 1.1);
        let selection = crate::app_visuals(false).selection.bg_fill;
        let highlights_of = |output: &egui::FullOutput| -> Vec<Rect> {
            output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect)
                        if rect.fill == selection && rect.rect.intersects(formula) =>
                    {
                        Some(rect.rect)
                    }
                    _ => None,
                })
                .collect()
        };
        let bounds = |cells: &[Rect]| {
            cells.iter().fold(Rect::NOTHING, |mut union, cell| {
                union = union.union(*cell);
                union
            })
        };
        let partial = highlights_of(&mid);
        assert!(!partial.is_empty(), "formula selection highlight");
        let partial_bounds = bounds(&partial);
        assert!(
            partial_bounds.left() <= formula.left() + 2.0,
            "the drag starts at the formula's left edge: {partial_bounds:?} vs {formula:?}"
        );
        assert!(
            partial_bounds.right() < formula.right() - 1.0,
            "a partial drag must not wash the whole formula: {partial_bounds:?} vs {formula:?}"
        );
        assert!(
            partial
                .iter()
                .all(|cell| cell.width() < formula.width() * 0.8),
            "selection is painted per glyph, not as one block: {partial:?}"
        );
        render(vec![egui::Event::PointerMoved(end)], 1.2);
        let released = render(vec![release], 1.3);
        let full = highlights_of(&released);
        assert!(full.len() >= 3, "expected one mask per glyph: {full:?}");
        let full_bounds = bounds(&full);
        assert!(
            full_bounds.left() <= formula.left() + 2.0
                && full_bounds.right() >= formula.right() - 4.0,
            "selecting past the formula covers every glyph cell: {full_bounds:?} vs {formula:?}"
        );
        assert!(
            full.iter().all(|cell| cell.width() < formula.width() * 0.8),
            "selection is painted per glyph, not as one block: {full:?}"
        );
        let copied = render(vec![egui::Event::Copy], 1.4)
            .platform_output
            .commands
            .iter()
            .find_map(|command| match command {
                egui::OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
            .expect("copy command");
        assert!(
            copied.contains("before"),
            "missing leading text: {copied:?}"
        );
        assert!(
            copied.contains("$E=mc^2$"),
            "missing formula source: {copied:?}"
        );
        assert!(
            copied.contains("after"),
            "missing trailing text: {copied:?}"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_suppressed_formula_overlay_paints_no_selection_cells() {
        let ctx = Context::default();
        ctx.set_visuals(crate::app_visuals(false));
        let cache = MathCache::default();
        cache.set_selection_suppressed(true);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 160.));
        let render = |events, time| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("before");
                        cache.show(ui, Color32::BLACK, Color32::GRAY, Lang::Zh, "E=mc^2", true);
                        ui.label("after");
                    });
                },
            );
            output.textures_delta.clear();
            output
        };
        let first = render(vec![], 0.0);
        let text_rect = |text: &str| {
            first.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(shape) if shape.galley.text() == text => {
                    Some(shape.visual_bounding_rect())
                }
                _ => None,
            })
        };
        let before = text_rect("before").expect("before label");
        let after = text_rect("after").expect("after label");
        let formula = first
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) => Some(mesh.calc_bounds()),
                _ => None,
            })
            .expect("formula image");
        let start = before.left_center() + egui::vec2(1.0, 0.0);
        let end = after.right_center() - egui::vec2(1.0, 0.0);
        let press = egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        };
        render(vec![egui::Event::PointerMoved(start), press], 1.0);
        let mid = render(vec![egui::Event::PointerMoved(end)], 1.1);
        let selection = crate::app_visuals(false).selection.bg_fill;
        let highlights = mid.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.fill == selection && rect.rect.intersects(formula))
        });
        assert!(
            !highlights,
            "a separator drag must not paint selection cells over a formula"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dragging_across_lines_includes_an_inline_formula() {
        let ctx = Context::default();
        ctx.set_visuals(crate::app_visuals(false));
        let cache = MathCache::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 240.));
        let render = |events, time| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label("before line");
                            cache.show(ui, Color32::BLACK, Color32::GRAY, Lang::Zh, "E=mc^2", true);
                            ui.label("tail");
                        });
                        ui.label("after line");
                    });
                },
            );
            output.textures_delta.clear();
            output
        };
        let first = render(vec![], 0.0);
        let text_rect = |text: &str| {
            first.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(shape) if shape.galley.text() == text => {
                    Some(shape.visual_bounding_rect())
                }
                _ => None,
            })
        };
        let before = text_rect("before line").expect("before line label");
        let after = text_rect("after line").expect("after line label");
        let formula = first
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) => Some(mesh.calc_bounds()),
                _ => None,
            })
            .expect("formula image");
        let start = before.left_center() + egui::vec2(1.0, 0.0);
        let end = after.right_center() - egui::vec2(1.0, 0.0);
        let press = egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        };
        let release = egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        };
        render(vec![egui::Event::PointerMoved(start), press], 1.0);
        // Quick cross-line drags can jump from the line above straight to the
        // line below without a pointer sample inside the formula rectangle.
        let mid = render(vec![egui::Event::PointerMoved(end)], 1.1);
        let selection = crate::app_visuals(false).selection.bg_fill;
        let highlights: Vec<Rect> = mid
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if rect.fill == selection && rect.rect.intersects(formula) =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .collect();
        assert!(
            !highlights.is_empty(),
            "an inline formula inside a cross-line drag must be highlighted"
        );
        render(vec![egui::Event::PointerMoved(end)], 1.2);
        render(vec![release], 1.3);
        let copied = render(vec![egui::Event::Copy], 1.4)
            .platform_output
            .commands
            .iter()
            .find_map(|command| match command {
                egui::OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
            .expect("copy command");
        assert!(copied.contains("before line"), "got {copied:?}");
        assert!(copied.contains("$E=mc^2$"), "got {copied:?}");
        assert!(copied.contains("after line"), "got {copied:?}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn clicking_a_formula_does_not_wash_the_image() {
        let ctx = Context::default();
        ctx.set_visuals(crate::app_visuals(false));
        let cache = MathCache::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 160.));
        let render = |events, time| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("before");
                        cache.show(ui, Color32::BLACK, Color32::GRAY, Lang::Zh, "E=mc^2", true);
                        ui.label("after");
                    });
                },
            );
            output.textures_delta.clear();
            output
        };
        let first = render(vec![], 0.0);
        let formula = first
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) => Some(mesh.calc_bounds()),
                egui::Shape::Rect(rect) if rect.brush.is_some() => Some(rect.rect),
                _ => None,
            })
            .expect("formula image");
        let center = formula.center();
        let button = |pressed| egui::Event::PointerButton {
            pos: center,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render(vec![egui::Event::PointerMoved(center), button(true)], 1.0);
        let after = render(vec![button(false)], 1.1);
        let selection = crate::app_visuals(false).selection.bg_fill;
        let washed = after.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.fill == selection && rect.rect.intersects(formula))
        });
        assert!(
            !washed,
            "a plain click must not paint a selection background over the formula"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn cache_hits_and_recolors_reuse_the_layout() {
        let cache = MathCache::default();
        let key = RasterKey::new("x^2", false, 16.0, Color32::BLACK, 1.0);
        cache.formula(&key).expect("first layout");
        assert_eq!(cache.layout_call_count(), 1);
        cache.formula(&key).expect("cached layout");
        assert_eq!(cache.layout_call_count(), 1);
        let other = RasterKey::new("x^2", false, 16.0, Color32::RED, 1.0);
        cache.formula(&other).expect("recolored raster");
        assert_eq!(cache.layout_call_count(), 1);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn math_sources_match_the_viewer_and_skip_code() {
        let text = "inline $x$ and $20 and $30\n\n```\n$no$\n```\n\n$$y$$";
        let sources = math_sources(text);
        assert!(
            sources.iter().any(|(tex, display)| tex == "x" && !display),
            "inline math: {sources:?}"
        );
        assert!(
            sources.iter().any(|(tex, display)| tex == "y" && *display),
            "display math: {sources:?}"
        );
        assert!(
            sources.iter().all(|(tex, _)| tex != "no"),
            "code fences are not formulas: {sources:?}"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn warm_jobs_follow_visible_then_selected_then_background() {
        let mut warm = BinaryHeap::new();
        for (seq, (tex, priority)) in [
            ("background", MathPriority::Background),
            ("visible", MathPriority::Visible),
            ("selected", MathPriority::Selected),
        ]
        .into_iter()
        .enumerate()
        {
            warm.push(WarmJob {
                priority,
                seq: seq as u64,
                key: RasterKey::new(tex, false, 16.0, Color32::BLACK, 1.0),
            });
        }
        assert_eq!(warm.pop().unwrap().priority, MathPriority::Visible);
        assert_eq!(warm.pop().unwrap().priority, MathPriority::Selected);
        assert_eq!(warm.pop().unwrap().priority, MathPriority::Background);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn background_render_uploads_a_texture_when_pumped() {
        let ctx = Context::default();
        ctx.set_visuals(crate::app_visuals(false));
        let cache = MathCache::asynchronous();
        let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320., 120.));
        let run = || {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(0.0),
                    ..Default::default()
                },
                |ui| {
                    cache.show(ui, Color32::BLACK, Color32::GRAY, Lang::Zh, "x^2", true);
                },
            );
            output.textures_delta.clear();
            output
        };
        let first = run();
        assert!(
            cache.has_pending(),
            "an unseen formula must enter the background queue"
        );
        assert!(
            !first
                .shapes
                .iter()
                .any(|shape| matches!(&shape.shape, egui::Shape::Mesh(_))),
            "the first frame shows a sized placeholder, not unrendered text"
        );
        for _ in 0..400 {
            cache.pump(&ctx);
            if !cache.has_pending() {
                break;
            }
            #[cfg(not(target_arch = "wasm32"))]
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!cache.has_pending(), "the background raster should finish");
        let second = run();
        assert!(
            second
                .shapes
                .iter()
                .any(|shape| matches!(&shape.shape, egui::Shape::Mesh(_))),
            "the next frame paints the uploaded formula texture"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn background_workers_wake_again_after_idling() {
        let ctx = Context::default();
        ctx.set_visuals(crate::app_visuals(false));
        let cache = MathCache::asynchronous();
        let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320., 120.));
        let show = |tex: &str| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(0.0),
                    ..Default::default()
                },
                |ui| {
                    cache.show(ui, Color32::BLACK, Color32::GRAY, Lang::Zh, tex, true);
                },
            );
            output.textures_delta.clear();
            output
        };
        let pump = || {
            for _ in 0..400 {
                cache.pump(&ctx);
                if !cache.has_pending() {
                    break;
                }
                #[cfg(not(target_arch = "wasm32"))]
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(!cache.has_pending(), "the background queue did not drain");
        };
        let _ = show("x^2");
        pump();
        // Give native workers enough time to park on the condition variable.
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::sleep(std::time::Duration::from_millis(30));
        let _ = show("y^2");
        pump();
        let ready = show("y^2");
        assert!(
            ready
                .shapes
                .iter()
                .any(|shape| matches!(&shape.shape, egui::Shape::Mesh(_))),
            "a second formula after an idle worker must wake and render"
        );
    }
}
