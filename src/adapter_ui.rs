//! Reusable controls for every custom Rhai adapter list.
//!
//! Every API surface under More must expose the same edit-script, documentation
//! and delete actions. Keeping the row controls here makes a new surface pick
//! them up instead of inventing its own labels or forgetting the guide.

use eframe::egui;

use crate::{
    adapter_editor::AdapterScript,
    i18n::{self, Key, Lang},
};

/// Which adapter-row action the user clicked.
pub(crate) struct AdapterActions {
    pub edit: Option<AdapterScript>,
    pub docs: bool,
    pub delete: bool,
}

/// The standard per-adapter buttons: edit script, open the authoring guide,
/// delete. Callers keep their provider-specific fields and test buttons around
/// these actions so every API section reads the same.
pub(crate) fn adapter_actions(
    ui: &mut egui::Ui,
    lang: Lang,
    script: AdapterScript,
) -> AdapterActions {
    AdapterActions {
        edit: ui
            .button(i18n::t(lang, Key::WebOpenScript))
            .clicked()
            .then_some(script),
        docs: docs_button(ui, lang),
        delete: ui.button(i18n::t(lang, Key::WebDelete)).clicked(),
    }
}

/// The documentation button used both per row and at the top of a section.
/// The hover text names what the guide contains, because "Docs" alone does not
/// tell a new user that host bindings are listed there.
pub(crate) fn docs_button(ui: &mut egui::Ui, lang: Lang) -> bool {
    ui.button(i18n::t(lang, Key::AdapterDocs))
        .on_hover_text(i18n::t(lang, Key::AdapterDocsHint))
        .clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn adapter_actions_paint_the_three_standard_buttons() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(600., 100.),
                )),
                ..Default::default()
            },
            |ui| {
                crate::roomy_style(ui.style_mut(), 1.);
                let result = adapter_actions(ui, Lang::Zh, AdapterScript::Image(1));
                assert!(result.edit.is_none() && !result.docs && !result.delete);
            },
        );
        output.textures_delta.clear();
        for label in ["编辑 Rhai 适配脚本", "适配器文档", "删除"] {
            assert!(
                output.shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::Text(text) if text.galley.text() == label)),
                "missing adapter action {label:?}"
            );
        }
    }
}
