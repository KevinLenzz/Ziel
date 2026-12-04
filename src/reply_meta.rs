//! Per-answer metadata: local timestamp, web sources and their favicons.
//!
//! Timestamps are stored as Unix seconds; formatting uses the machine's local
//! timezone on native and the browser's timezone on wasm. Web sources are
//! persisted with the answer (URL and title). Native fetches a 32 px PNG from
//! Google's favicon service and decodes it with the existing `image` crate.
//! Browsers cannot read that cross-origin response through `fetch` without
//! CORS, so wasm overlays a real `<img>` (which is allowed cross-origin) above
//! the canvas while egui keeps the hover, Ctrl underline and click handling.

use std::collections::HashMap;

use eframe::egui;
use serde::{Deserialize, Serialize};

/// One web result used by a search-enabled answer. Only facts needed by the
/// transcript are stored; there is no ranking or snippet duplication.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SourceRef {
    pub url: String,
    #[serde(default)]
    pub title: String,
}

impl SourceRef {
    pub(crate) fn new(url: &str, title: &str) -> Self {
        Self {
            url: url.trim().to_owned(),
            title: title.trim().to_owned(),
        }
    }
}

/// Unix seconds for a newly completed answer.
pub(crate) fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

fn local(seconds: i64) -> Option<chrono::DateTime<chrono::Local>> {
    use chrono::TimeZone as _;
    chrono::Local.timestamp_opt(seconds, 0).single()
}

/// `HH:MM` in the current local timezone. Empty when the stored value is not a
/// valid instant, in which case the UI omits the line instead of showing junk.
pub(crate) fn format_time(seconds: i64) -> String {
    local(seconds)
        .map(|time| time.format("%H:%M").to_string())
        .unwrap_or_default()
}

/// Full timestamp for the hover tooltip.
pub(crate) fn format_time_full(seconds: i64) -> String {
    local(seconds)
        .map(|time| time.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default()
}

fn host(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    parsed.host_str().map(|host| host.to_ascii_lowercase())
}

fn favicon_url(host: &str) -> Option<String> {
    let mut url = url::Url::parse("https://www.google.com/s2/favicons").ok()?;
    url.query_pairs_mut()
        .append_pair("domain", host)
        .append_pair("sz", "32");
    Some(url.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
enum Entry {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

#[cfg(not(target_arch = "wasm32"))]
type PendingFetch = (String, std::sync::mpsc::Receiver<Result<Vec<u8>, String>>);

/// Favicon textures/overlays keyed by host. A failed fetch keeps a `Failed`
/// entry so a broken site is not retried every frame; the caller draws a globe.
#[derive(Default)]
pub(crate) struct FaviconCache {
    #[cfg(not(target_arch = "wasm32"))]
    entries: HashMap<String, Entry>,
    #[cfg(not(target_arch = "wasm32"))]
    pending: Vec<PendingFetch>,
    #[cfg(target_arch = "wasm32")]
    overlays: Overlays,
}

impl FaviconCache {
    /// Native texture lookup. The first call starts a worker fetch and returns
    /// `None`; the caller paints the globe until `pump` uploads the texture.
    pub(crate) fn texture(
        &mut self,
        ctx: &egui::Context,
        url: &str,
    ) -> Option<egui::TextureHandle> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (ctx, url);
            None
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let host = host(url)?;
            match self.entries.get(&host) {
                Some(Entry::Ready(texture)) => return Some(texture.clone()),
                Some(Entry::Loading | Entry::Failed) => return None,
                None => {}
            }
            let icon = favicon_url(&host)?;
            let host_key = host.clone();
            self.entries.insert(host.clone(), Entry::Loading);
            let (sender, receiver) = std::sync::mpsc::channel();
            self.pending.push((host, receiver));
            let ctx = ctx.clone();
            let spawned = std::thread::Builder::new()
                .name("ziel-favicon".into())
                .spawn(move || {
                    let result = fetch(icon);
                    let _ = sender.send(result);
                    ctx.request_repaint();
                });
            if spawned.is_err() {
                // Remove the optimistic Loading entry; a later frame may retry.
                self.pending.pop();
                self.entries.remove(&host_key);
            }
            None
        }
    }

    /// Processes finished native fetches and uploads their textures. No-op on
    /// wasm, where the browser draws the favicon `<img>` overlay instead.
    pub(crate) fn pump(&mut self, ctx: &egui::Context) {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = ctx;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut index = 0;
            while index < self.pending.len() {
                match self.pending[index].1.try_recv() {
                    Ok(Ok(bytes)) => {
                        let (host, _) = self.pending.remove(index);
                        let entry = decode(ctx, &host, &bytes)
                            .map(Entry::Ready)
                            .unwrap_or(Entry::Failed);
                        self.entries.insert(host, entry);
                    }
                    Ok(Err(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        let (host, _) = self.pending.remove(index);
                        self.entries.insert(host, Entry::Failed);
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => index += 1,
                }
            }
            if !self.pending.is_empty() {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
    }

    /// Starts a UI frame for browser overlays. When disabled (More screen,
    /// modal, popup or toast) all overlay images are hidden so they cannot sit
    /// above egui content that is not the conversation.
    pub(crate) fn begin_frame(&mut self, enabled: bool) {
        #[cfg(target_arch = "wasm32")]
        {
            self.overlays.enabled = enabled;
            self.overlays.desired.clear();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = enabled;
        }
    }

    /// Records one visible source icon for the browser overlay. The rect is in
    /// egui points, which are CSS pixels for the full-window canvas.
    pub(crate) fn record_overlay(&mut self, slot: u64, url: &str, rect: egui::Rect) {
        #[cfg(target_arch = "wasm32")]
        {
            if !self.overlays.enabled {
                return;
            }
            let Some(host) = host(url) else {
                return;
            };
            self.overlays
                .desired
                .insert(slot, OverlaySlot { host, rect });
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (slot, url, rect);
        }
    }

    /// Updates/creates/hides the DOM `<img>` overlays after egui has finished
    /// laying out the frame.
    pub(crate) fn flush_overlays(&mut self, ctx: &egui::Context) {
        #[cfg(target_arch = "wasm32")]
        {
            self.overlays.flush(ctx);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = ctx;
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn fetch(url: String) -> Result<Vec<u8>, String> {
    use std::io::Read as _;

    let config = ureq::Agent::config_builder()
        .max_redirects(4)
        .http_status_as_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(12)))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut response = agent
        .get(url.as_str())
        .call()
        .map_err(|error| error.to_string())?;
    if !(200..300).contains(&response.status().as_u16()) {
        return Err(format!("favicon HTTP {}", response.status().as_u16()));
    }
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(256 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    Ok(bytes)
}

#[cfg(not(target_arch = "wasm32"))]
fn decode(ctx: &egui::Context, host: &str, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let image = image::load_from_memory(bytes).ok()?.into_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    if size[0] == 0 || size[1] == 0 || size[0] > 128 || size[1] > 128 {
        return None;
    }
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    Some(ctx.load_texture(
        format!("favicon-{host}"),
        pixels,
        egui::TextureOptions::LINEAR,
    ))
}

/// Opens a source URL in the user's browser. Only http(s) is accepted so a
/// malicious search result cannot pass a `file:` or command-like URL through.
pub(crate) fn open_url(url: &str) -> Result<(), String> {
    let parsed = url::Url::parse(url).map_err(|error| error.to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("只允许打开 http 或 https 链接".into());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let program = match std::env::consts::OS {
            "linux" | "freebsd" | "openbsd" | "netbsd" => "xdg-open",
            "macos" => "open",
            "windows" => "explorer.exe",
            _ => return Err("当前系统没有可用的浏览器打开方式".into()),
        };
        let mut child = std::process::Command::new(program)
            .arg(url)
            .spawn()
            .map_err(|error| error.to_string())?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast as _;
        let document = web_sys::window()
            .and_then(|window| window.document())
            .ok_or("浏览器文档不可用")?;
        let body = document.body().ok_or("网页主体不可用")?;
        let anchor = document
            .create_element("a")
            .map_err(|error| format!("{error:?}"))?
            .dyn_into::<web_sys::HtmlAnchorElement>()
            .map_err(|error| format!("{error:?}"))?;
        anchor.set_href(url);
        anchor.set_target("_blank");
        anchor.set_rel("noopener noreferrer");
        body.append_child(&anchor)
            .map_err(|error| format!("{error:?}"))?;
        anchor.click();
        anchor.remove();
        Ok(())
    }
}

#[cfg(target_arch = "wasm32")]
#[derive(Default)]
struct Overlays {
    desired: HashMap<u64, OverlaySlot>,
    elements: HashMap<u64, web_sys::HtmlImageElement>,
    enabled: bool,
}

#[cfg(target_arch = "wasm32")]
struct OverlaySlot {
    host: String,
    rect: egui::Rect,
}

#[cfg(target_arch = "wasm32")]
impl Overlays {
    fn flush(&mut self, ctx: &egui::Context) {
        use wasm_bindgen::JsCast as _;

        if !self.enabled {
            for element in self.elements.values() {
                let _ = element.set_attribute("style", "display:none");
            }
            return;
        }
        let Some(document) = web_sys::window().and_then(|window| window.document()) else {
            return;
        };
        let viewport = ctx.viewport_rect();
        for (&slot, desired) in &self.desired {
            let element = match self.elements.entry(slot) {
                std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let Ok(element) = document.create_element("img") else {
                        continue;
                    };
                    let Ok(element) = element.dyn_into::<web_sys::HtmlImageElement>() else {
                        continue;
                    };
                    let _ = element.set_attribute("alt", "");
                    let _ = element.set_attribute("aria-hidden", "true");
                    let _ = element.set_attribute("draggable", "false");
                    let _ = element.set_attribute("referrerpolicy", "no-referrer");
                    let _ = element.set_attribute("data-ziel-favicon", "1");
                    // The image is visual only. egui owns hover/click, so a
                    // failed image must reveal the globe painted underneath.
                    let _ = element.set_attribute("onerror", "this.style.display='none'");
                    if let Some(body) = document.body() {
                        let _ = body.append_child(&element);
                    }
                    entry.insert(element)
                }
            };
            let Some(icon) = favicon_url(&desired.host) else {
                let _ = element.set_attribute("style", "display:none");
                continue;
            };
            if element.get_attribute("data-src").as_deref() != Some(icon.as_str()) {
                element.set_src(&icon);
                let _ = element.set_attribute("data-src", &icon);
            }
            let rect = desired.rect.translate(-viewport.min.to_vec2());
            if rect.max.x <= viewport.left()
                || rect.max.y <= viewport.top()
                || rect.min.x >= viewport.right()
                || rect.min.y >= viewport.bottom()
            {
                let _ = element.set_attribute("style", "display:none");
                continue;
            }
            let style = format!(
                "position:fixed;left:{}px;top:{}px;width:{}px;height:{}px;display:block;\
                 pointer-events:none;object-fit:contain;z-index:2;border-radius:3px;",
                rect.left(),
                rect.top(),
                rect.width(),
                rect.height(),
            );
            let _ = element.set_attribute("style", &style);
        }
        for (&slot, element) in &self.elements {
            if !self.desired.contains_key(&slot) {
                let _ = element.set_attribute("style", "display:none");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn hosts_are_lowercase_and_limited_to_web_schemes() {
        assert_eq!(
            host("https://Example.COM/a").as_deref(),
            Some("example.com")
        );
        assert!(host("file:///tmp/a").is_none());
        assert!(host("not a url").is_none());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn timestamps_format_as_clock_time() {
        let value = format_time(0);
        assert!(!value.is_empty());
        assert!(value.contains(':'));
        assert!(!format_time_full(0).is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn favicon_service_url_encodes_the_host() {
        let url = favicon_url("example.com").expect("favicon URL");
        assert!(url.contains("domain=example.com"), "{url}");
        assert!(url.contains("sz=32"), "{url}");
    }
}
