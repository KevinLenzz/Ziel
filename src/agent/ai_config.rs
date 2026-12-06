//! Per-session AI settings and descriptor-driven configuration menus.

use std::collections::HashMap;

use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};

use crate::{
    capabilities::policy::{ApprovalPolicy, ExecRule, SandboxMode},
    i18n::{self, Key, Lang},
    provider::{DEMO_PROVIDER_ID, ModelDescriptor, ModelKey, ModelOption},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Permission {
    FullControl,
    #[default]
    ChatOnly,
    Plan,
    AcceptEdits,
    Auto,
}

impl Permission {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::FullControl => "完全控制",
            Self::ChatOnly => "仅聊天",
            Self::Plan => "计划（只读）",
            Self::AcceptEdits => "接受编辑",
            Self::Auto => "自动",
        }
    }

    /// Cap the requested scope by the parent's scope. Full control is the top and chat-only
    /// is the bottom. The other modes have distinct approval policies: only identical modes
    /// are preserved when neither side is full control; a mismatch falls back to chat-only.
    pub(crate) fn delegated(self, requested: Self) -> Self {
        match (self, requested) {
            (Self::FullControl, scope) | (scope, Self::FullControl) => scope,
            (parent, child) if parent == child => parent,
            _ => Self::ChatOnly,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AiConfig {
    pub(crate) model: ModelKey,
    /// This is a preference, not permission to send a second model request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) review_model: Option<ModelKey>,
    pub(crate) thinking_on: bool,
    pub(crate) web_search_enabled: bool,
    pub(crate) permission: Permission,
    /// Plan mode never grants write tools or shell, even when the permission
    /// tier itself would. It is a per-session request for a proposed plan.
    #[serde(default)]
    pub(crate) plan_mode: bool,
    /// Native shell confinement. The browser shares the setting for TOML
    /// round-trips and rule evaluation, but has no local process to confine.
    #[serde(default)]
    pub(crate) sandbox: SandboxMode,
    #[serde(default)]
    pub(crate) approval: ApprovalPolicy,
    /// Longest-prefix command rules applied before the sandbox.
    #[serde(default)]
    pub(crate) exec_rules: Vec<ExecRule>,
    thinking_id: Option<String>,
    effort_id: Option<String>,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            model: ModelKey::new(DEMO_PROVIDER_ID, ""),
            review_model: None,
            thinking_on: false,
            web_search_enabled: false,
            permission: Permission::default(),
            plan_mode: false,
            sandbox: SandboxMode::default(),
            approval: ApprovalPolicy::default(),
            exec_rules: Vec::new(),
            thinking_id: None,
            effort_id: None,
        }
    }
}

impl AiConfig {
    pub(crate) fn is_local_demo(&self) -> bool {
        self.model.provider == DEMO_PROVIDER_ID
    }

    /// Old books used named fake models. Keep the offline demo behavior, but
    /// remove model names and options that never belonged to a real endpoint.
    pub(crate) fn migrate_demo_model(&mut self) {
        if self.is_local_demo() && !self.model.model.is_empty() {
            self.model.model.clear();
            self.thinking_id = None;
            self.effort_id = None;
            self.thinking_on = false;
        }
    }

    /// Resolve only the saved identity; an absent model must not fall back to another endpoint.
    pub(crate) fn selected_model<'a>(
        &self,
        catalog: &'a [ModelDescriptor],
    ) -> Option<&'a ModelDescriptor> {
        catalog.iter().find(|model| model.key == self.model)
    }

    /// The saved reviewer is independent of the primary and has no fallback.
    pub(crate) fn selected_review_model<'a>(
        &self,
        catalog: &'a [ModelDescriptor],
    ) -> Option<&'a ModelDescriptor> {
        let key = self.review_model.as_ref()?;
        catalog.iter().find(|model| &model.key == key)
    }

    pub(crate) fn thinking_levels<'a>(
        &self,
        catalog: &'a [ModelDescriptor],
    ) -> Option<&'a [ModelOption]> {
        self.selected_model(catalog)?
            .capabilities
            .thinking_levels
            .as_deref()
    }

    /// The saved ID, which may no longer be advertised after a catalog refresh.
    pub(crate) fn thinking_level(&self) -> Option<&str> {
        self.thinking_id.as_deref()
    }

    /// The saved ID, which may no longer be advertised after a catalog refresh.
    pub(crate) fn effort_level(&self) -> Option<&str> {
        self.effort_id.as_deref()
    }

    /// Keep a still-valid ID even if options were reordered. Otherwise use the first advertised
    /// option, or clear the selection when the new model advertises no options.
    pub(crate) fn select_model(&mut self, model: &ModelDescriptor) {
        self.model.clone_from(&model.key);
        self.thinking_id = compatible_option(
            self.thinking_id.take(),
            model.capabilities.thinking_levels.as_deref(),
        );
        self.effort_id = compatible_option(
            self.effort_id.take(),
            model.capabilities.effort_levels.as_deref(),
        );
    }
}

fn compatible_option(current: Option<String>, options: Option<&[ModelOption]>) -> Option<String> {
    let options = options?;
    current
        .filter(|id| options.iter().any(|option| option.id == *id))
        .or_else(|| options.first().map(|option| option.id.clone()))
}

fn choice(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let label = if selected {
        format!("{label}  ✓").into()
    } else {
        std::borrow::Cow::Borrowed(label)
    };
    ui.button(label.as_ref())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn vendor_groups(catalog: &[ModelDescriptor]) -> Vec<(&str, Vec<&ModelDescriptor>)> {
    let mut indices = HashMap::new();
    let mut groups = Vec::new();
    for model in catalog {
        let vendor = model.vendor.as_str();
        let index = *indices.entry(vendor).or_insert_with(|| {
            let index = groups.len();
            groups.push((vendor, Vec::new()));
            index
        });
        groups[index].1.push(model);
    }
    groups
}

/// Hover submenu: bold vendor headings, each followed by its models in catalog order.
pub(crate) fn model_submenu(
    ui: &mut egui::Ui,
    config: &mut AiConfig,
    catalog: &[ModelDescriptor],
    lang: Lang,
) {
    if !config.is_local_demo() && config.selected_model(catalog).is_none() {
        let hint = i18n::t(lang, Key::SelectedModelUnavailable);
        ui.label(format!(
            "{hint}\n{} / {}",
            config.model.provider, config.model.model
        ));
    }
    if catalog.is_empty() {
        ui.label(i18n::t(lang, Key::ModelsNotDiscovered));
        return;
    }
    for (vendor, models) in vendor_groups(catalog) {
        ui.label(RichText::new(vendor).strong());
        for model in models {
            let clicked = ui
                .push_id(&model.key, |ui| {
                    let response = choice(ui, &model.label, model.key == config.model);
                    response
                        .on_hover_text(format!("{} / {}", model.key.provider, model.key.model))
                        .clicked()
                })
                .inner;
            if clicked {
                config.select_model(model);
                ui.close();
                return;
            }
        }
    }
}

/// Hover submenu: the selected model's own thinking and effort options.
pub(crate) fn thinking_submenu(
    ui: &mut egui::Ui,
    config: &mut AiConfig,
    catalog: &[ModelDescriptor],
) {
    let Some(model) = config.selected_model(catalog) else {
        ui.label("当前模型不在目录中，请先在「模型」中选择可用模型。");
        return;
    };
    ui.label(RichText::new(&model.label).strong());
    if let Some(id) = option_menu(
        ui,
        "思考强度",
        config.thinking_levels(catalog),
        config.thinking_level(),
    ) {
        config.thinking_id = Some(id.to_owned());
        ui.close();
        return;
    }

    let effort = model.capabilities.effort_levels.as_deref();
    if effort.is_some_and(|options| !options.is_empty()) || config.effort_level().is_some() {
        ui.label(RichText::new("推理力度").strong());
        if let Some(id) = option_menu(ui, "推理力度", effort, config.effort_level()) {
            config.effort_id = Some(id.to_owned());
            ui.close();
        }
    }
}

fn option_menu<'a>(
    ui: &mut egui::Ui,
    kind: &str,
    options: Option<&'a [ModelOption]>,
    current: Option<&str>,
) -> Option<&'a str> {
    let Some(options) = options else {
        ui.label(format!("当前模型的{kind}档位未知。"));
        return None;
    };
    if options.is_empty() {
        ui.label(format!("当前模型没有可选的{kind}档位。"));
        return None;
    }
    if let Some(id) = current
        && !options.iter().any(|option| option.id == id)
    {
        ui.label(format!("原{kind}档位已不可用，请重新选择。"));
    }
    ui.push_id(kind, |ui| {
        options.iter().find_map(|option| {
            let id = option.id.as_str();
            ui.push_id(id, |ui| {
                choice(ui, &option.label, current == Some(id)).clicked()
            })
            .inner
            .then_some(id)
        })
    })
    .inner
}

pub(crate) fn permission_submenu(ui: &mut egui::Ui, config: &mut AiConfig, lang: Lang) {
    for permission in [
        Permission::ChatOnly,
        Permission::Plan,
        Permission::AcceptEdits,
        Permission::Auto,
        Permission::FullControl,
    ] {
        if choice(ui, permission.label(), permission == config.permission).clicked() {
            config.permission = permission;
            ui.close();
            return;
        }
    }
    ui.separator();
    let hint = if cfg!(target_arch = "wasm32") {
        Key::ConfigWorkspaceToolsUnavailable
    } else {
        Key::ConfigWorkspaceToolsHint
    };
    ui.weak(i18n::t(lang, hint));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::test_catalog;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn defaults_to_no_selected_model_and_chat_only() {
        let catalog = test_catalog();
        let config = AiConfig::default();
        assert!(config.selected_model(&catalog).is_none());
        assert!(config.is_local_demo());
        assert!(config.model.model.is_empty());
        assert_eq!(config.permission, Permission::ChatOnly);
        assert!(!config.thinking_on);
        assert!(!config.web_search_enabled);
        assert_eq!(config.thinking_level(), None);
        assert_eq!(config.effort_level(), None);
    }

    fn options(ids: &[&str]) -> Vec<ModelOption> {
        ids.iter()
            .map(|&id| ModelOption {
                id: id.into(),
                label: "档位".into(),
            })
            .collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn model_switches_preserve_advertised_ids_and_clear_unavailable_ones() {
        let mut catalog = test_catalog();
        catalog[0].capabilities.thinking_levels = Some(options(&["deep", "fast"]));
        catalog[0].capabilities.effort_levels = Some(options(&["minimal"]));
        catalog[1].capabilities.thinking_levels = Some(options(&["fast", "deep"]));
        catalog[1].capabilities.effort_levels = Some(options(&["balanced", "maximum"]));
        catalog[2].capabilities.thinking_levels = Some(Vec::new());
        catalog[2].capabilities.effort_levels = None;

        let mut config = AiConfig {
            thinking_on: true,
            web_search_enabled: true,
            permission: Permission::Plan,
            ..AiConfig::default()
        };
        config.select_model(&catalog[0]);
        assert_eq!(config.thinking_level(), Some("deep"));
        assert_eq!(config.effort_level(), Some("minimal"));
        config.select_model(&catalog[1]);
        assert_eq!(config.thinking_level(), Some("deep"));
        assert_eq!(config.effort_level(), Some("balanced"));
        assert_eq!(config.thinking_levels(&catalog).unwrap()[0].id, "fast");
        config.select_model(&catalog[2]);
        assert_eq!(config.thinking_level(), None);
        assert_eq!(config.effort_level(), None);
        assert_eq!(config.thinking_levels(&catalog), Some([].as_slice()));
        assert!(config.thinking_on && config.web_search_enabled);
        assert_eq!(config.permission, Permission::Plan);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn unavailable_model_is_not_replaced_by_same_model_id_at_another_endpoint() {
        let catalog = test_catalog();
        let mut model = catalog[0].clone();
        model.key.provider = "configured-provider".into();

        let mut config = AiConfig::default();
        config.select_model(&model);
        assert_eq!(config.selected_model(&catalog), None);
        assert_eq!(config.thinking_levels(&catalog), None);
        assert_eq!(config.model, model.key);
        config.select_model(&catalog[0]);
        assert_eq!(config.selected_model(&catalog), catalog.first());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn review_model_is_optional_and_bound_to_the_exact_provider() {
        let catalog = test_catalog();
        let mut config = AiConfig::default();
        let serialized = serde_json::to_value(&config).unwrap();
        assert!(serialized.get("review_model").is_none());
        assert_eq!(
            serde_json::from_value::<AiConfig>(serialized).unwrap(),
            config
        );

        let mut key = catalog[0].key.clone();
        config.review_model = Some(key.clone());
        config.select_model(&catalog[1]);
        assert_eq!(config.selected_review_model(&catalog), catalog.first());
        let serialized = serde_json::to_value(&config).unwrap();
        assert_eq!(
            serde_json::from_value::<AiConfig>(serialized).unwrap(),
            config
        );

        key.provider = "https://other.invalid/v1".into();
        config.review_model = Some(key);
        assert!(config.selected_review_model(&catalog).is_none());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn groups_interleaved_vendors_in_first_seen_order() {
        let mut catalog = test_catalog();
        catalog.swap(1, 2);
        let groups = vendor_groups(&catalog);
        assert_eq!(groups[0], ("OpenAI", vec![&catalog[0], &catalog[2]]));
        assert_eq!(groups[1], ("Anthropic", vec![&catalog[1], &catalog[3]]));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn serde_round_trips_model_and_independent_option_ids() {
        let mut model = test_catalog().remove(0);
        model.capabilities.thinking_levels = Some(options(&["deep"]));
        model.capabilities.effort_levels = Some(options(&["balanced"]));
        let mut config = AiConfig {
            thinking_on: true,
            web_search_enabled: true,
            permission: Permission::AcceptEdits,
            ..AiConfig::default()
        };
        config.select_model(&model);
        let saved = serde_json::to_value(&config).unwrap();
        assert_eq!(saved["thinking_id"], "deep");
        assert_eq!(saved["effort_id"], "balanced");
        assert_eq!(saved["permission"], "accept_edits");
        assert_eq!(serde_json::from_value::<AiConfig>(saved).unwrap(), config);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn delegation_caps_permissions_without_equating_approval_modes() {
        use Permission::{AcceptEdits, Auto, ChatOnly, FullControl, Plan};

        for permission in [ChatOnly, Plan, AcceptEdits, Auto, FullControl] {
            assert_eq!(FullControl.delegated(permission), permission);
            assert_eq!(permission.delegated(FullControl), permission);
            assert_eq!(ChatOnly.delegated(permission), ChatOnly);
            assert_eq!(permission.delegated(ChatOnly), ChatOnly);
            assert_eq!(permission.delegated(permission), permission);
        }
        for parent in [Plan, AcceptEdits, Auto] {
            for child in [Plan, AcceptEdits, Auto] {
                if parent != child {
                    assert_eq!(parent.delegated(child), ChatOnly);
                }
            }
        }
    }
}
