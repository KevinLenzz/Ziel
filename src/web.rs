use wasm_bindgen::{JsCast as _, JsValue};
use web_sys::{Blob, BlobPropertyBag, Document, HtmlAnchorElement, HtmlCanvasElement, Url};

use crate::Harness;

pub(super) fn launch() {
    wasm_bindgen_futures::spawn_local(async {
        let Ok(document) = document() else {
            return;
        };
        let result = start(&document).await;
        if let Some(status) = document.get_element_by_id("startup") {
            match result {
                Ok(()) => {
                    let _ = status.set_attribute("hidden", "");
                }
                Err(error) => status.set_text_content(Some(&format!(
                    "无法启动 Ziel，请确认浏览器已启用 WebGL。{error:?}"
                ))),
            }
        }
    });
}

async fn start(document: &Document) -> Result<(), JsValue> {
    let canvas = document
        .get_element_by_id("ziel-canvas")
        .and_then(|element| element.dyn_into::<HtmlCanvasElement>().ok())
        .ok_or_else(|| JsValue::from_str("找不到 Ziel 画布"))?;
    start_canvas(&eframe::WebRunner::new(), canvas).await
}

async fn start_canvas(
    runner: &eframe::WebRunner,
    canvas: HtmlCanvasElement,
) -> Result<(), JsValue> {
    runner
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(|cc| Ok(Box::new(Harness::open(&cc.egui_ctx)))),
        )
        .await
}

fn document() -> Result<Document, JsValue> {
    web_sys::window()
        .and_then(|window| window.document())
        .ok_or_else(|| JsValue::from_str("浏览器文档不可用"))
}

// Call from a user click, rather than from the asynchronous screenshot callback.
pub(super) fn download_png(filename: &str, bytes: &[u8]) -> Result<(), JsValue> {
    let document = document()?;
    let body = document
        .body()
        .ok_or_else(|| JsValue::from_str("网页主体不可用"))?;
    let anchor = document
        .create_element("a")?
        .dyn_into::<HtmlAnchorElement>()?;
    let parts = web_sys::js_sys::Array::of1(&web_sys::js_sys::Uint8Array::from(bytes));
    let options = BlobPropertyBag::new();
    options.set_type("image/png");
    let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &options)?;
    let url = Url::create_object_url_with_blob(&blob)?;
    anchor.set_href(&url);
    anchor.set_download(filename);
    let result = body.append_child(&anchor).map(|_| {
        anchor.click();
        anchor.remove();
    });
    // Let the browser resolve the object URL before releasing it.
    let revoke_url = url.clone();
    let revoke = wasm_bindgen::closure::Closure::once_into_js(move || {
        let _ = Url::revoke_object_url(&revoke_url);
    });
    if web_sys::window().is_none_or(|window| {
        window
            .set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 1000)
            .is_err()
    }) {
        let _ = Url::revoke_object_url(&url);
    }
    result
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use wasm_bindgen_futures::js_sys::Promise;
    use wasm_bindgen_test::wasm_bindgen_test;

    use super::*;
    use crate::{ANSWER, ImageKind, Palette, QUESTION, pair_export};

    async fn next_frame() {
        let frame = Promise::new(&mut |resolve, _| {
            web_sys::window()
                .unwrap()
                .request_animation_frame(resolve.unchecked_ref())
                .unwrap();
        });
        wasm_bindgen_futures::JsFuture::from(frame).await.unwrap();
    }

    #[wasm_bindgen_test]
    async fn web_runner_renders_and_prepares_pngs_for_download() {
        let document = document().unwrap();
        let canvas = document
            .create_element("canvas")
            .unwrap()
            .dyn_into::<HtmlCanvasElement>()
            .unwrap();
        canvas
            .set_attribute("style", "display:block;width:700px;height:500px")
            .unwrap();
        document.body().unwrap().append_child(&canvas).unwrap();
        let runner = eframe::WebRunner::new();
        let context = Rc::new(RefCell::new(None));
        let context_for_app = Rc::clone(&context);
        runner
            .start(
                canvas.clone(),
                eframe::WebOptions::default(),
                Box::new(move |cc| {
                    context_for_app.replace(Some(cc.egui_ctx.clone()));
                    Ok(Box::new(Harness::new(&cc.egui_ctx)))
                }),
            )
            .await
            .unwrap();
        let ctx = context.take().unwrap();
        for _ in 0..4 {
            next_frame().await;
        }
        {
            let mut app = runner.app_mut::<Harness>().unwrap();
            app.request_window_screenshot(&ctx);
        }
        let mut captured = None;
        for _ in 0..120 {
            next_frame().await;
            let mut app = runner.app_mut::<Harness>().expect("the web app is running");
            // `Harness::ui` flushes a finished image job into the composer's saved-image
            // action, so inspect that slot rather than the transient status text.
            if let Some((ImageKind::Screenshot, artifact)) = &mut app.saved_image {
                captured = Some(std::mem::take(&mut artifact.bytes));
                assert_eq!(artifact.filename, "ziel-screenshot.png");
                break;
            }
        }
        let bytes = captured.expect("WebGL screenshot completed");
        let screenshot = image::load_from_memory(&bytes).unwrap().into_rgba8();
        assert_eq!(screenshot.dimensions(), (canvas.width(), canvas.height()));
        assert!(screenshot.pixels().any(|pixel| pixel[0] < 100));
        assert!(screenshot.pixels().any(|pixel| pixel[0] > 220));

        let artifact =
            pair_export::export(&ctx, Palette::new(false), QUESTION.into(), ANSWER.into()).unwrap();
        assert_eq!(artifact.filename, "ziel-conversation.png");
        let pair = image::load_from_memory(&artifact.bytes).unwrap();
        assert_eq!(pair.width(), 1200);
        assert!(pair.height() > 250);
        assert!(!runner.has_panicked());
        runner.destroy();
        canvas.remove();
    }
}
