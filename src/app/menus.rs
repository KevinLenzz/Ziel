use super::super::*;

pub(crate) fn screenshot_label() -> &'static str {
    if cfg!(target_arch = "wasm32") {
        "截取应用画布 PNG"
    } else {
        "截取窗口预览"
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn image_link(
    ui: &mut egui::Ui,
    kind: ImageKind,
    path: &std::path::Path,
) -> Option<String> {
    let prefix = match kind {
        ImageKind::Pair => "对话图已保存：",
        ImageKind::Screenshot => "截图完成，图片路径：",
    };
    let message = format!("{prefix}{}", path.display());
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
    let link = ui
        .link(egui::RichText::new(&message).small())
        .on_hover_text(format!("{message}\n在文件管理器中打开所在目录"));
    if link.clicked() {
        return image_output::show_in_file_manager(path)
            .err()
            .map(|error| format!("无法打开文件管理器：{error}"));
    }
    None
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn image_link(
    ui: &mut egui::Ui,
    kind: ImageKind,
    image: &image_output::Artifact,
) -> Option<String> {
    let label = match kind {
        ImageKind::Pair => "下载对话图 PNG",
        ImageKind::Screenshot => "截图完成，下载 PNG",
    };
    if ui.link(egui::RichText::new(label).small()).clicked() {
        return web::download_png(image.filename, &image.bytes)
            .err()
            .map(|error| format!("无法下载 PNG：{error:?}"));
    }
    None
}

pub(crate) fn share_menu(
    response: &egui::Response,
    scope: ShareScope,
    image_available: bool,
    scale: f32,
) -> Option<ShareAction> {
    let image_label = match scope {
        ShareScope::Pair => "生成该对话图",
        ShareScope::Session => screenshot_label(),
    };
    show_menu(response, scale, |ui| {
        let mut action = None;
        if ui.button("复制纯文本").clicked() {
            action = Some(ShareAction::Text);
        }
        if ui.button("复制 Markdown").clicked() {
            action = Some(ShareAction::Markdown);
        }
        if ui
            .add_enabled(image_available, egui::Button::new(image_label))
            .clicked()
        {
            action = Some(ShareAction::Image);
        }
        if action.is_some() {
            ui.close();
        }
        action
    })
    .and_then(|popup| popup.inner)
}
