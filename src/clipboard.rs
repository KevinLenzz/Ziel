//! Right-click edit menu (copy / cut / paste) for plain `egui` text fields.
//!
//! egui 0.37 has no built-in context menu for `TextEdit`, and reading the system
//! clipboard is platform specific. Actions are queued and delivered as `egui` events at
//! the start of the next frame so the focused field consumes them.

use std::cell::RefCell;

use eframe::egui;

enum Action {
    Copy,
    Cut,
    Paste(String),
}

thread_local! {
    static PENDING: RefCell<Option<Action>> = const { RefCell::new(None) };
}

fn queue(action: Action) {
    PENDING.with(|slot| *slot.borrow_mut() = Some(action));
}

/// Deliver a queued edit action to the focused field at the start of a frame.
pub fn drain(ctx: &egui::Context) {
    let action = PENDING.with(|slot| slot.borrow_mut().take());
    let Some(action) = action else {
        return;
    };
    ctx.input_mut(|input| match action {
        Action::Copy => input.events.push(egui::Event::Copy),
        Action::Cut => input.events.push(egui::Event::Cut),
        Action::Paste(text) => input.events.push(egui::Event::Paste(text)),
    });
    ctx.request_repaint();
}

#[cfg(not(target_arch = "wasm32"))]
fn read_clipboard(ctx: &egui::Context) {
    if let Ok(mut clipboard) = arboard::Clipboard::new()
        && let Ok(text) = clipboard.get_text()
    {
        queue(Action::Paste(text));
        ctx.request_repaint();
    }
}

#[cfg(target_arch = "wasm32")]
fn read_clipboard(ctx: &egui::Context) {
    let ctx = ctx.clone();
    wasm_bindgen_futures::spawn_local(async move {
        let Some(window) = web_sys::window() else {
            return;
        };
        let promise = window.navigator().clipboard().read_text();
        if let Ok(value) = wasm_bindgen_futures::JsFuture::from(promise).await
            && let Some(text) = value.as_string()
        {
            queue(Action::Paste(text));
            ctx.request_repaint();
        }
    });
}

/// Attach the app-styled edit menu to a text field's response.
pub fn edit_menu(response: &egui::Response, scale: f32) {
    if response.secondary_clicked() {
        response.request_focus();
    }
    egui::Popup::context_menu(response)
        .style(egui::style::StyleModifier::new(move |style| {
            crate::roomy_style(style, scale);
            style.spacing.button_padding = egui::vec2(10., 6.) * scale;
            style.spacing.item_spacing.y = 4. * scale;
        }))
        .show(|ui| {
            if ui.button("复制").clicked() {
                queue(Action::Copy);
                ui.close();
            }
            if ui.button("剪切").clicked() {
                queue(Action::Cut);
                ui.close();
            }
            if ui.button("粘贴").clicked() {
                read_clipboard(ui.ctx());
                ui.close();
            }
        });
}
