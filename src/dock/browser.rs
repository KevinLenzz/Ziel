//! Browser tabs share dock placement and lifetime across targets. Page state
//! and URL drafts never enter the layout snapshot or the model-facing tools.

use eframe::egui;

use crate::i18n::{Key, Lang, t};

#[cfg(any(target_os = "linux", target_arch = "wasm32", test))]
mod address;
#[cfg(target_os = "linux")]
mod desktop;
#[cfg(target_os = "linux")]
mod protocol;
#[cfg(target_os = "linux")]
mod renderer;

#[derive(Default)]
pub(crate) struct Session {
    #[cfg(any(target_os = "linux", target_arch = "wasm32"))]
    address: String,
    #[cfg(any(target_os = "linux", target_arch = "wasm32"))]
    error: Option<Key>,
    #[cfg(target_os = "linux")]
    desktop: desktop::Desktop,
}

impl Session {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, scale: f32, lang: Lang) {
        ui.scope(|ui| {
            crate::roomy_style(ui.style_mut(), scale);
            egui::Frame::NONE
                .inner_margin(egui::Margin::same((10. * scale).round() as i8))
                .show(ui, |ui| {
                    #[cfg(all(not(target_os = "linux"), not(target_arch = "wasm32")))]
                    ui.label(t(lang, Key::BrowserEngineUnavailable));
                    #[cfg(target_os = "linux")]
                    self.desktop
                        .show(ui, scale, lang, &mut self.address, &mut self.error);
                    #[cfg(target_arch = "wasm32")]
                    self.show_web(ui, scale, lang);
                });
        });
    }

    #[cfg(target_arch = "wasm32")]
    fn show_web(&mut self, ui: &mut egui::Ui, scale: f32, lang: Lang) {
        ui.label(t(lang, Key::BrowserWebFallback));
        let address = address_field(ui, scale, lang, &mut self.address);
        if address.changed() {
            self.error = None;
        }
        let enter = address.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        if ui.button(t(lang, Key::BrowserNewTab)).clicked() || enter {
            self.error = open_new_tab(&self.address).err();
        }
        if let Some(error) = self.error {
            ui.colored_label(ui.visuals().error_fg_color, t(lang, error));
        }
    }
}

#[cfg(any(target_os = "linux", target_arch = "wasm32"))]
fn address_field(ui: &mut egui::Ui, scale: f32, lang: Lang, text: &mut String) -> egui::Response {
    let label = t(lang, Key::BrowserAddress);
    let width = crate::widgets::widest_label(ui, [label]);
    let response = crate::widgets::labeled_row_with_column(ui, label, width, |ui, label| {
        ui.add(
            egui::TextEdit::singleline(text)
                .id(ui.make_persistent_id("browser-address"))
                .hint_text("https://")
                .char_limit(address::MAX_ADDRESS_BYTES)
                .desired_width(f32::INFINITY),
        )
        .labelled_by(label)
    });
    crate::clipboard::edit_menu(&response, scale);
    response
}

#[cfg(target_arch = "wasm32")]
fn open_new_tab(address: &str) -> Result<(), Key> {
    let address = address::parse_http(address).ok_or(Key::BrowserInvalidAddress)?;
    let window = web_sys::window().ok_or(Key::BrowserOpenFailed)?;
    // With noopener a successful call may also return null. Only a thrown
    // error is observable; the target page must never be able to use opener.
    window
        .open_with_url_and_target_and_features(address.as_str(), "_blank", "noopener,noreferrer")
        .map(|_| ())
        .map_err(|_| Key::BrowserOpenFailed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn navigation_accepts_only_http_and_https_without_credentials() {
        assert_eq!(
            address::parse_http(" HTTPS://EXAMPLE.test/path?q=yes#section ")
                .unwrap()
                .as_str(),
            "https://example.test/path?q=yes#section"
        );
        assert!(address::parse_http("http://localhost:8080/").is_some());
        for address in [
            "",
            "example.test",
            "file:///etc/hosts",
            "javascript:alert(1)",
            "data:text/html,hello",
            "https://user@example.test",
            "https://:password@example.test",
            "https://exam\nple.test",
        ] {
            assert!(address::parse_http(address).is_none(), "{address:?}");
        }
    }

    #[cfg(any(target_os = "linux", target_arch = "wasm32"))]
    #[cfg_attr(target_os = "linux", test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn address_field_and_open_button_are_accessible() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        crate::theme::apply_ui_font_size(&ctx, 16.);
        let lang = Lang::En;
        let mut session = Session {
            address: "Invalid".into(),
            error: None,
            #[cfg(target_os = "linux")]
            desktop: desktop::Desktop::with_executable("unused-renderer".into()),
        };
        let mut draw = |events| {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(180., 220.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| session.show(ui, 0.75, lang),
            );
            frame.textures_delta.clear();
            frame
        };
        let frame = draw(vec![]);
        let update = frame.platform_output.accesskit_update.unwrap();
        let label = t(lang, Key::BrowserAddress);
        let address_label = update
            .nodes
            .iter()
            .find(|(_, node)| node.value() == Some(label) || node.label() == Some(label))
            .map(|(id, _)| *id)
            .expect("address label is accessible");
        assert!(update.nodes.iter().any(|(_, node)| {
            node.role() == egui::Role::TextInput && node.labelled_by().contains(&address_label)
        }));
        #[cfg(target_os = "linux")]
        let open_label = t(lang, Key::BrowserGo);
        #[cfg(target_arch = "wasm32")]
        let open_label = t(lang, Key::BrowserNewTab);
        let (open_id, open) = update
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some(open_label))
            .expect("open button is accessible");
        assert!(open.supports_action(egui::accesskit::Action::Click));
        let text = |value: &str| {
            frame
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == value => Some(text),
                    _ => None,
                })
                .unwrap()
        };
        let label_text = text(label);
        let address_text = text("Invalid");
        assert!(
            (label_text.visual_bounding_rect().center().y
                - address_text.visual_bounding_rect().center().y)
                .abs()
                < 1.
        );
        assert_eq!(address_text.galley.job.sections[0].format.font_id.size, 16.);
        draw(vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: *open_id,
                data: None,
            },
        )]);
        assert_eq!(session.error, Some(Key::BrowserInvalidAddress));
    }
}
