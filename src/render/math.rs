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

mod cache;
mod jobs;
mod render;
#[cfg(test)]
mod tests;

const STIX: &[u8] = include_bytes!("../../assets/fonts/STIXTwoMath-Regular.otf");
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
