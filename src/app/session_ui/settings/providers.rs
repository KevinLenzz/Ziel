use super::*;

impl Harness {
    /// Image-recognition providers. The primary chat model is tried first; this
    /// list only runs when it cannot accept images.
    pub(crate) fn images_tab(&mut self, ui: &mut egui::Ui, scale: f32) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::ImageProvidersTitle));
        ui.label(i18n::t(lang, Key::ImageProvidersHint));
        ui.weak(i18n::t(lang, Key::AdapterCrudHint));
        let mut guide = false;
        if docs_button(ui, lang) {
            guide = true;
        }
        if cfg!(target_arch = "wasm32") {
            ui.weak(i18n::t(lang, Key::WasmSecretsHint));
        }
        let mut active = self.book.active_image_provider;
        let effective = active.or_else(|| self.book.image_providers.first().map(|p| p.id));
        let mut changed = false;
        let mut remove = None;
        let mut edit = None;
        for provider in &mut self.book.image_providers {
            ui.push_id(("image-provider", provider.id), |ui| {
                crate::widgets::settings_card(ui, |ui| {
                    let row_height = button_row_height(ui);
                    labeled_row(ui, row_height, |ui| {
                        if ui
                            .selectable_label(
                                effective == Some(provider.id),
                                i18n::t(lang, Key::ActiveProvider),
                            )
                            .clicked()
                        {
                            active = Some(provider.id);
                            changed = true;
                        }
                        let name = ui.add(
                            egui::TextEdit::singleline(&mut provider.name)
                                .desired_width(140.)
                                .hint_text(i18n::t(lang, Key::ProviderName)),
                        );
                        let name = name.accessible_name(i18n::t(lang, Key::ProviderName));
                        changed |= name.changed();
                        let actions = adapter_actions(ui, lang, AdapterScript::Image(provider.id));
                        edit = edit.or(actions.edit);
                        if actions.docs {
                            guide = true;
                        }
                        if actions.delete {
                            remove = Some(provider.id);
                        }
                    });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebEndpoint), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.endpoint)
                                    .desired_width(360.),
                            );
                            let field = field.labelled_by(label_id);
                            let endpoint_changed = field.changed();
                            if endpoint_changed {
                                provider.api_key.clear();
                            }
                            endpoint_changed
                        });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebApiSecret), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.api_key)
                                    .password(true)
                                    .desired_width(260.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::ProviderModel), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.model).desired_width(220.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                });
            });
        }
        let _ = scale;
        let mut add = false;
        if ui.button(i18n::t(lang, Key::AddProvider)).clicked() {
            add = true;
        }
        if add {
            let id = self
                .book
                .image_providers
                .iter()
                .map(|provider| provider.id)
                .max()
                .unwrap_or(0)
                + 1;
            self.book
                .image_providers
                .push(crate::vision::ImageProvider::new(id));
            active = Some(id);
            changed = true;
        }
        if let Some(id) = remove {
            if let Some(provider) = self
                .book
                .image_providers
                .iter()
                .find(|provider| provider.id == id)
            {
                crate::secrets::forget("image", &id.to_string(), &provider.endpoint);
            }
            self.book
                .image_providers
                .retain(|provider| provider.id != id);
            self.discard_adapter_script(AdapterScript::Image(id));
            if active == Some(id) {
                active = None;
            }
            changed = true;
        }
        if let Some(script) = edit {
            self.open_adapter_script(script);
        }
        if guide {
            self.request_view(crate::PaneContent::ImageGuide);
        }
        if changed {
            self.book.active_image_provider = active;
            self.persist_sessions();
        }
    }

    /// Custom document parsers. Provider-native file parsing and local
    /// extraction are tried first; this provider list is the last-resort parser.
    pub(crate) fn docs_tab(&mut self, ui: &mut egui::Ui, scale: f32) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::DocProvidersTitle));
        ui.label(i18n::t(lang, Key::DocProvidersHint));
        ui.weak(i18n::t(lang, Key::AdapterCrudHint));
        let mut guide = false;
        if docs_button(ui, lang) {
            guide = true;
        }
        if cfg!(target_arch = "wasm32") {
            ui.weak(i18n::t(lang, Key::WasmSecretsHint));
            ui.weak(i18n::t(lang, Key::JsWasmAvailable));
        } else {
            ui.weak(i18n::t(lang, Key::JsWasmOnly));
        }
        let mut active = self.book.active_doc_provider;
        let effective = active.or_else(|| self.book.doc_providers.first().map(|p| p.id));
        let mut changed = false;
        let mut remove = None;
        let mut edit = None;
        for provider in &mut self.book.doc_providers {
            ui.push_id(("doc-provider", provider.id), |ui| {
                crate::widgets::settings_card(ui, |ui| {
                    let row_height = button_row_height(ui);
                    labeled_row(ui, row_height, |ui| {
                        if ui
                            .selectable_label(
                                effective == Some(provider.id),
                                i18n::t(lang, Key::ActiveProvider),
                            )
                            .clicked()
                        {
                            active = Some(provider.id);
                            changed = true;
                        }
                        let name = ui.add(
                            egui::TextEdit::singleline(&mut provider.name)
                                .desired_width(140.)
                                .hint_text(i18n::t(lang, Key::ProviderName)),
                        );
                        let name = name.accessible_name(i18n::t(lang, Key::ProviderName));
                        changed |= name.changed();
                        let extensions = ui.add(
                            egui::TextEdit::singleline(&mut provider.extensions)
                                .desired_width(180.)
                                .hint_text(i18n::t(lang, Key::DocExtensions)),
                        );
                        let extensions =
                            extensions.accessible_name(i18n::t(lang, Key::DocExtensions));
                        changed |= extensions.changed();
                        let actions =
                            adapter_actions(ui, lang, AdapterScript::Document(provider.id));
                        edit = edit.or(actions.edit);
                        if actions.docs {
                            guide = true;
                        }
                        if actions.delete {
                            remove = Some(provider.id);
                        }
                    });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebEndpoint), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.endpoint)
                                    .desired_width(360.),
                            );
                            let field = field.labelled_by(label_id);
                            let endpoint_changed = field.changed();
                            if endpoint_changed {
                                provider.api_key.clear();
                            }
                            endpoint_changed
                        });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebApiSecret), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.api_key)
                                    .password(true)
                                    .desired_width(260.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::ProviderModel), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.model).desired_width(220.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                });
            });
        }
        let _ = scale;
        let mut add = false;
        if ui.button(i18n::t(lang, Key::AddProvider)).clicked() {
            add = true;
        }
        if add {
            let id = self
                .book
                .doc_providers
                .iter()
                .map(|provider| provider.id)
                .max()
                .unwrap_or(0)
                + 1;
            self.book
                .doc_providers
                .push(crate::documents::DocProvider::new(id));
            active = Some(id);
            changed = true;
        }
        if let Some(id) = remove {
            if let Some(provider) = self
                .book
                .doc_providers
                .iter()
                .find(|provider| provider.id == id)
            {
                crate::secrets::forget("document", &id.to_string(), &provider.endpoint);
            }
            self.book.doc_providers.retain(|provider| provider.id != id);
            self.discard_adapter_script(AdapterScript::Document(id));
            if active == Some(id) {
                active = None;
            }
            changed = true;
        }
        if let Some(script) = edit {
            self.open_adapter_script(script);
        }
        if guide {
            self.request_view(crate::PaneContent::DocGuide);
        }
        if changed {
            self.book.active_doc_provider = active;
            self.persist_sessions();
        }
    }

    /// MCP servers. The list lives in the book and the TOML mirror; stdio rows
    /// remain visible in the browser build but are explicitly unavailable there.
    pub(crate) fn mcp_tab(&mut self, ui: &mut egui::Ui, scale: f32) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::McpTitle));
        ui.label(i18n::t(lang, Key::McpHint));
        if cfg!(target_arch = "wasm32") {
            ui.colored_label(ui.visuals().warn_fg_color, i18n::t(lang, Key::McpStdioWasm));
        }
        let mut changed = false;
        let mut remove = None;
        for index in 0..self.book.mcp_servers.len() {
            let id = self.book.mcp_servers[index].id;
            let initial = self.book.mcp_servers[index].args.join("\n");
            let args = self.controls.mcp_args.entry(id).or_insert(initial);
            let server = &mut self.book.mcp_servers[index];
            ui.push_id(("mcp-server", id), |ui| {
                crate::widgets::settings_card(ui, |ui| {
                    let row_height = button_row_height(ui);
                    labeled_row(ui, row_height, |ui| {
                        changed |= ui
                            .checkbox(&mut server.enabled, i18n::t(lang, Key::McpEnabled))
                            .changed();
                        let name = ui.add(
                            egui::TextEdit::singleline(&mut server.name)
                                .desired_width(180.)
                                .hint_text(i18n::t(lang, Key::McpName)),
                        );
                        changed |= name.changed();
                        if ui.button(i18n::t(lang, Key::McpRemove)).clicked() {
                            remove = Some(index);
                        }
                    });
                    changed |= labeled_input(ui, i18n::t(lang, Key::McpCommand), |ui, label_id| {
                        let field = ui.add_enabled(
                            !cfg!(target_arch = "wasm32"),
                            egui::TextEdit::singleline(&mut server.command)
                                .desired_width(320.)
                                .hint_text("npx / path/to/server"),
                        );
                        field.labelled_by(label_id).changed()
                    });
                    changed |= labeled_input(ui, i18n::t(lang, Key::McpArgs), |ui, label_id| {
                        let field = ui.add(
                            egui::TextEdit::multiline(args)
                                .desired_rows(2)
                                .desired_width(f32::INFINITY)
                                .hint_text("一行一个参数"),
                        );
                        field.labelled_by(label_id).changed()
                    });
                    changed |= labeled_input(ui, i18n::t(lang, Key::McpUrl), |ui, label_id| {
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut server.url)
                                .desired_width(380.)
                                .hint_text("https://… 或 http://127.0.0.1:3000/mcp"),
                        );
                        let changed = field.labelled_by(label_id).changed();
                        if changed {
                            server.bearer.clear();
                        }
                        changed
                    });
                    changed |= labeled_input(ui, i18n::t(lang, Key::McpBearer), |ui, label_id| {
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut server.bearer)
                                .password(true)
                                .desired_width(260.),
                        );
                        field.labelled_by(label_id).changed()
                    });
                    changed |= ui
                        .checkbox(&mut server.read_only, i18n::t(lang, Key::McpReadOnly))
                        .changed();
                });
            });
        }
        let _ = scale;
        if ui.button(i18n::t(lang, Key::McpAdd)).clicked() {
            let id = self
                .book
                .mcp_servers
                .iter()
                .map(|server| server.id)
                .max()
                .unwrap_or(0)
                + 1;
            let server = crate::mcp::McpServer::new(id);
            self.controls.mcp_args.insert(id, String::new());
            self.book.mcp_servers.push(server);
            changed = true;
        }
        if let Some(index) = remove {
            let server = &self.book.mcp_servers[index];
            let (id, url) = (server.id, server.url.clone());
            crate::secrets::forget("mcp", &id.to_string(), &url);
            self.controls.mcp_args.remove(&id);
            self.book.mcp_servers.remove(index);
            changed = true;
        }
        if changed {
            for index in 0..self.book.mcp_servers.len() {
                let id = self.book.mcp_servers[index].id;
                if let Some(args) = self.controls.mcp_args.get(&id) {
                    self.book.mcp_servers[index].args = args
                        .lines()
                        .map(str::trim)
                        .filter(|line| !line.is_empty())
                        .map(str::to_owned)
                        .collect();
                }
            }
            self.persist_sessions();
        }
    }

    /// Built-in skills are read-only here; local skills are ordinary config
    /// rows. The same list is used by `find_skills` and the composer picker.
    pub(crate) fn skills_tab(&mut self, ui: &mut egui::Ui, scale: f32) {
        let lang = self.book.language;
        ui.heading(i18n::t(lang, Key::SkillsTitle));
        ui.label(i18n::t(lang, Key::SkillsHint));
        if ui.button(i18n::t(lang, Key::SkillsImport)).clicked() {
            self.pick_skill_files(ui.ctx());
        }
        ui.separator();
        ui.strong(i18n::t(lang, Key::SkillsBuiltin));
        for skill in crate::skills::all(&self.book.prompts, &[]) {
            ui.label(format!("{} · {}", skill.name, skill.summary));
        }
        ui.separator();
        ui.strong(i18n::t(lang, Key::SkillsLocal));
        let mut changed = false;
        let mut remove = None;
        for index in 0..self.book.local_skills.len() {
            let skill = &mut self.book.local_skills[index];
            ui.push_id(("local-skill", index), |ui| {
                crate::widgets::settings_card(ui, |ui| {
                    let row_height = button_row_height(ui);
                    labeled_row(ui, row_height, |ui| {
                        ui.label(i18n::t(lang, Key::SkillsName));
                        let name = ui.add(
                            egui::TextEdit::singleline(&mut skill.name)
                                .desired_width(220.)
                                .hint_text("my-skill"),
                        );
                        changed |= name.changed();
                        if ui.button(i18n::t(lang, Key::SkillsRemove)).clicked() {
                            remove = Some(index);
                        }
                    });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::SkillsSummary), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut skill.summary)
                                    .desired_width(420.)
                                    .hint_text("When to use this skill"),
                            );
                            field.labelled_by(label_id).changed()
                        });
                    changed |= labeled_input(ui, i18n::t(lang, Key::SkillsBody), |ui, label_id| {
                        let field = ui.add(
                            egui::TextEdit::multiline(&mut skill.body)
                                .desired_rows(5)
                                .desired_width(f32::INFINITY),
                        );
                        let field = field.labelled_by(label_id);
                        clipboard::edit_menu(&field, scale);
                        field.changed()
                    });
                });
            });
        }
        if ui.button(i18n::t(lang, Key::SkillsAdd)).clicked() {
            let mut index = self.book.local_skills.len() + 1;
            let mut name = format!("local-skill-{index}");
            while self
                .book
                .local_skills
                .iter()
                .any(|skill| skill.name.eq_ignore_ascii_case(&name))
            {
                index += 1;
                name = format!("local-skill-{index}");
            }
            self.book.local_skills.push(crate::sessions::LocalSkill {
                name,
                summary: String::new(),
                body: "描述这个 skill 的用途和使用流程。".into(),
            });
            changed = true;
        }
        if let Some(index) = remove {
            self.book.local_skills.remove(index);
            changed = true;
        }
        if changed {
            self.persist_sessions();
        }
    }

    pub(crate) fn web_tab(&mut self, ui: &mut egui::Ui) {
        let lang = self.book.language;
        // Finish a previous test before borrowing the provider list for editing.
        let mut finished = None;
        if let Some((id, receiver)) = &self.controls.web_test
            && let Ok(outcome) = receiver.try_recv()
        {
            finished = Some((*id, outcome));
        }
        if let Some((id, outcome)) = finished {
            self.controls.web_test_result = Some((id, outcome));
            self.controls.web_test = None;
        }
        ui.heading(i18n::t(lang, Key::WebProvidersTitle));
        ui.label(i18n::t(lang, Key::WebProvidersHint));
        ui.weak(i18n::t(lang, Key::AdapterCrudHint));
        let mut guide = false;
        if ui.button(i18n::t(lang, Key::WebAdapterGuide)).clicked() {
            guide = true;
        }
        let mut changed = false;
        let mut open_script = None;
        let mut remove = None;
        let mut test_request = None;
        let test_running = self.controls.web_test.as_ref().map(|(id, _)| *id);
        let test_result = self.controls.web_test_result.clone();
        for (kind, title) in [
            (crate::websearch::WebKind::Search, Key::WebSearchTitle),
            (crate::websearch::WebKind::Fetch, Key::WebFetchTitle),
        ] {
            ui.heading(i18n::t(lang, title));
            if kind == crate::websearch::WebKind::Fetch {
                labeled_input(ui, i18n::t(lang, Key::WebTestUrl), |ui, label_id| {
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut self.controls.web_test_url)
                            .desired_width(360.),
                    );
                    field.labelled_by(label_id);
                });
                ui.weak(i18n::t(lang, Key::WebTestUrlHint));
            }
            for provider in self
                .book
                .web_providers
                .iter_mut()
                .filter(|provider| provider.kind == kind)
            {
                crate::widgets::settings_card(ui, |ui| {
                    labeled_row(ui, button_row_height(ui), |ui| {
                        let name = ui.add(
                            egui::TextEdit::singleline(&mut provider.name).desired_width(180.),
                        );
                        let name = name.accessible_name(i18n::t(lang, Key::ProviderName));
                        changed |= name.changed();
                        if ui.button(i18n::t(lang, Key::WebTest)).clicked() {
                            test_request = Some(provider.clone());
                        }
                        let actions = adapter_actions(ui, lang, AdapterScript::Web(provider.id));
                        open_script = open_script.or(actions.edit);
                        if actions.docs {
                            guide = true;
                        }
                        if actions.delete {
                            remove = Some(provider.id);
                        }
                    });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebEndpoint), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.endpoint)
                                    .desired_width(360.),
                            );
                            let field = field.labelled_by(label_id);
                            let endpoint_changed = field.changed();
                            if endpoint_changed {
                                provider.api_key.clear();
                            }
                            endpoint_changed
                        });
                    changed |=
                        labeled_input(ui, i18n::t(lang, Key::WebApiSecret), |ui, label_id| {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut provider.api_key)
                                    .password(true)
                                    .desired_width(260.),
                            );
                            let field = field.labelled_by(label_id);
                            field.changed()
                        });
                    if test_running == Some(provider.id) {
                        ui.weak(i18n::t(lang, Key::WebTestRunning));
                    }
                    if let Some((result_id, outcome)) = &test_result
                        && *result_id == provider.id
                    {
                        match outcome {
                            Ok(results) if results.is_empty() => {
                                ui.colored_label(
                                    ui.visuals().warn_fg_color,
                                    i18n::t(lang, Key::WebTestEmpty),
                                );
                            }
                            Ok(results) => {
                                ui.weak(format!(
                                    "{}: {}",
                                    i18n::t(lang, Key::WebTestDone),
                                    results.len()
                                ));
                            }
                            Err(error) => {
                                ui.colored_label(
                                    ui.visuals().warn_fg_color,
                                    format!("{}: {error}", i18n::t(lang, Key::WebTestFailed)),
                                );
                            }
                        }
                    }
                });
            }
            if ui.button(i18n::t(lang, Key::WebAddProvider)).clicked() {
                let id = self
                    .book
                    .web_providers
                    .iter()
                    .map(|provider| provider.id)
                    .max()
                    .unwrap_or(0)
                    + 1;
                self.book
                    .web_providers
                    .push(crate::websearch::WebProvider::new(id, kind));
                changed = true;
            }
            ui.separator();
        }
        if let Some(provider) = test_request {
            let query = "Ziel harness".to_owned();
            // Fetch tests extract this page; the provider's endpoint field is
            // the API address and must not be posted as the target URL.
            let target = (provider.kind == crate::websearch::WebKind::Fetch)
                .then(|| self.controls.web_test_url.trim().to_owned());
            if target.as_deref().is_some_and(str::is_empty) {
                self.controls.web_test_result = Some((
                    provider.id,
                    Err(i18n::t(lang, Key::WebTestUrlMissing).into()),
                ));
            } else {
                self.controls.web_test = Some((
                    provider.id,
                    crate::websearch::spawn(
                        ui.ctx(),
                        provider,
                        query,
                        target,
                        crate::websearch::DEFAULT_SEARCH_COUNT,
                    ),
                ));
            }
        }
        if let Some(script) = open_script {
            self.open_adapter_script(script);
        }
        if guide {
            self.request_view(crate::PaneContent::WebGuide);
        }
        if let Some(id) = remove {
            if let Some(provider) = self
                .book
                .web_providers
                .iter()
                .find(|provider| provider.id == id)
            {
                crate::secrets::forget("web", &id.to_string(), &provider.endpoint);
            }
            self.book.web_providers.retain(|provider| provider.id != id);
            self.discard_adapter_script(AdapterScript::Web(id));
            changed = true;
        }
        if changed {
            self.persist_sessions();
        }
    }

    /// Speech-to-text providers. The adapter receives recorded audio through
    /// the shared Rhai HTTP layer; the test button uses a silent sample so it
    /// never opens the microphone from the settings page.
    pub(crate) fn voice_tab(&mut self, ui: &mut egui::Ui) {
        let lang = self.book.language;
        let mut finished = None;
        if let Some((id, receiver)) = &self.controls.voice_test
            && let Ok(outcome) = receiver.try_recv()
        {
            finished = Some((*id, outcome));
        }
        if let Some((id, outcome)) = finished {
            self.controls.voice_test_result = Some((id, outcome));
            self.controls.voice_test = None;
        }
        ui.heading(i18n::t(lang, Key::VoiceProvidersTitle));
        ui.label(i18n::t(lang, Key::VoiceProvidersHint));
        ui.weak(i18n::t(lang, Key::AdapterCrudHint));
        let mut guide = false;
        if ui.button(i18n::t(lang, Key::VoiceAdapterGuide)).clicked() {
            guide = true;
        }
        let mut changed = false;
        changed |= labeled_input(ui, i18n::t(lang, Key::VoiceLanguage), |ui, label_id| {
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.book.voice_language)
                    .hint_text(i18n::t(lang, Key::VoiceLanguageAuto))
                    .desired_width(120.),
            );
            let field = field.labelled_by(label_id);
            field.changed()
        });
        ui.weak(i18n::t(lang, Key::VoiceLanguageHint));
        ui.weak(i18n::t(lang, Key::VoiceTestHint));

        let language = self.book.voice_language.clone();
        let active_id =
            crate::voice::active_provider(&self.book.voice_providers).map(|provider| provider.id);
        let test_running = self.controls.voice_test.as_ref().map(|(id, _)| *id);
        let test_result = self.controls.voice_test_result.clone();
        let mut open_script = None;
        let mut remove = None;
        let mut test_request = None;
        for provider in self.book.voice_providers.iter_mut() {
            crate::widgets::settings_card(ui, |ui| {
                labeled_row(ui, button_row_height(ui), |ui| {
                    let name =
                        ui.add(egui::TextEdit::singleline(&mut provider.name).desired_width(180.));
                    let name = name.accessible_name(i18n::t(lang, Key::ProviderName));
                    changed |= name.changed();
                    if active_id == Some(provider.id) {
                        ui.weak(i18n::t(lang, Key::VoiceActive));
                    }
                    if ui.button(i18n::t(lang, Key::VoiceTest)).clicked() {
                        test_request = Some(provider.clone());
                    }
                    let actions = adapter_actions(ui, lang, AdapterScript::Voice(provider.id));
                    open_script = open_script.or(actions.edit);
                    if actions.docs {
                        guide = true;
                    }
                    if actions.delete {
                        remove = Some(provider.id);
                    }
                });
                changed |= labeled_input(ui, i18n::t(lang, Key::WebEndpoint), |ui, label_id| {
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut provider.endpoint).desired_width(360.),
                    );
                    let field = field.labelled_by(label_id);
                    let endpoint_changed = field.changed();
                    if endpoint_changed {
                        provider.api_key.clear();
                    }
                    endpoint_changed
                });
                changed |= labeled_input(ui, i18n::t(lang, Key::WebApiSecret), |ui, label_id| {
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut provider.api_key)
                            .password(true)
                            .desired_width(260.),
                    );
                    let field = field.labelled_by(label_id);
                    field.changed()
                });
                if test_running == Some(provider.id) {
                    ui.weak(i18n::t(lang, Key::VoiceTestRunning));
                }
                if let Some((result_id, outcome)) = &test_result
                    && *result_id == provider.id
                {
                    match outcome {
                        Ok(text) if text.is_empty() => {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                i18n::t(lang, Key::VoiceTestEmpty),
                            );
                        }
                        Ok(text) => {
                            ui.weak(format!(
                                "{}: {}",
                                i18n::t(lang, Key::VoiceTestDone),
                                text.chars().count()
                            ));
                        }
                        Err(error) => {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                format!(
                                    "{}: {}",
                                    i18n::t(lang, Key::VoiceTestFailed),
                                    i18n::transcription_error(lang, *error)
                                ),
                            );
                        }
                    }
                }
            });
        }
        if ui.button(i18n::t(lang, Key::VoiceAddProvider)).clicked() {
            let id = self
                .book
                .voice_providers
                .iter()
                .map(|provider| provider.id)
                .max()
                .unwrap_or(0)
                + 1;
            self.book
                .voice_providers
                .push(crate::voice::VoiceProvider::new(id));
            changed = true;
        }
        if let Some(provider) = test_request {
            self.controls.voice_test = Some((
                provider.id,
                crate::voice::spawn(ui.ctx(), provider, crate::voice::test_clip(), language),
            ));
        }
        if let Some(script) = open_script {
            self.open_adapter_script(script);
        }
        if guide {
            self.request_view(crate::PaneContent::VoiceGuide);
        }
        if let Some(id) = remove {
            if let Some(provider) = self
                .book
                .voice_providers
                .iter()
                .find(|provider| provider.id == id)
            {
                crate::secrets::forget("voice", &id.to_string(), &provider.endpoint);
            }
            self.book
                .voice_providers
                .retain(|provider| provider.id != id);
            self.discard_adapter_script(AdapterScript::Voice(id));
            changed = true;
        }
        if changed {
            self.persist_sessions();
        }
    }
}
