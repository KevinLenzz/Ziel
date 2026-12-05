use super::render::{
    hash_key, math_font, paint_display, paint_inline, paint_pending_display, paint_pending_inline,
    prepare, quantize_ppp, rasterize,
};
use super::*;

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

    pub(super) fn formula(&self, key: &RasterKey) -> Result<Arc<formulary::Layout>, String> {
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

pub(super) fn render_raster(
    layout: &formulary::Layout,
    rgba: [u8; 4],
    ppp: f32,
) -> Result<MathRaster, String> {
    let font = math_font()?;
    rasterize(layout, font, rgba, ppp)
}
