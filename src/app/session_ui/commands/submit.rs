use super::*;

impl Harness {
    pub(crate) fn submit(
        &mut self,
        (index, id): (usize, u64),
        prompt: &str,
        attachments: &mut Vec<Attachment>,
        regenerates: Option<usize>,
        ctx: &egui::Context,
    ) -> Result<(), String> {
        let session = &self.book.sessions[index];
        // Plan mode is a request for a plan, not an approval mode. It may only
        // narrow the active tier to read-only tools.
        let permission = if session.config.plan_mode {
            Permission::Plan
        } else {
            session.config.permission
        };
        let workspace_policy = (
            session.config.sandbox,
            session.config.approval,
            session.config.exec_rules.clone(),
        );
        if self.controls.jobs.is_active(id) {
            return Err("此分支仍有请求在运行或排队".into());
        }
        let lang = self.book.language;
        let is_demo = session.config.is_local_demo();
        let key = session.config.model.clone();
        let (endpoint, model_label, vision, window) = if is_demo {
            (
                None,
                i18n::t(lang, Key::LocalDemoNoModel).to_owned(),
                None,
                None,
            )
        } else {
            let model = session
                .config
                .selected_model(&self.controls.catalog)
                .ok_or(i18n::t(lang, Key::SelectedModelUnavailable))?;
            let row = self
                .book
                .model_provider(&key.provider)
                .ok_or(i18n::t(lang, Key::SelectedModelUnavailable))?;
            (
                Some(row.endpoint()?),
                model.label.clone(),
                model.capabilities.vision,
                model.capabilities.context_window,
            )
        };
        // The toggle is per session. Only a real model request can call the
        // tool, so the demo provider keeps answering from its canned script.
        // A missing provider is an error rather than a silent no-op: the user
        // asked for search capability.
        let search = Self::conversation_search(
            session.config.web_search_enabled,
            is_demo,
            &self.book.web_providers,
        )?;
        let identity = (!is_demo).then(|| format!("{model_label}运行在一款名叫Ziel的harness"));
        let root = self.workspace_root(index);
        let workspace_root = root.clone();
        // Only native sessions with an explicitly configured directory can scan files.
        if session_worktree::available()
            && endpoint.is_some()
            && let Some(root) = root.as_ref()
            && !self.controls.workspace_context.contains_key(root)
        {
            self.refresh_workspace(root)?;
        }
        let workspace_data = root
            .as_ref()
            .and_then(|root| self.controls.workspace_context.get(root));
        // Attachment text rides inside the current User message, so the normal
        // context budget check sees it and recent history shrinks accordingly.
        // Only the typed prompt and file names are stored in the transcript.
        // A document sent to a file-capable provider is left out of this block
        // and only injected again if that provider rejects it.
        // Demo mode never reads the files; promising otherwise would make the
        // canned echo look like real retrieval.
        let native_files = if is_demo {
            crate::provider_files::NativeFiles::Unsupported
        } else {
            crate::provider_files::route(&key.provider)
        };
        let plan = if is_demo {
            RunAttachments::default()
        } else {
            attachment_flow::build(
                attachments,
                prompt,
                vision,
                attachment_flow::ProviderSettings {
                    image_providers: &self.book.image_providers,
                    active_image: self.book.active_image_provider,
                    doc_providers: &self.book.doc_providers,
                    active_doc: self.book.active_doc_provider,
                    native_files,
                },
            )
        };
        let native_documents = plan.native_document_names();
        let attachment_data = if is_demo {
            String::new()
        } else {
            attachments::context_data_skipping(
                attachments,
                attachments::context_budget(window),
                &native_documents,
            )
        };
        let prompt_for_context = attachments::prompt_with_context(
            &attachment_data,
            prompt,
            self.book.prompts.get(Prompt::FileOnly),
        );
        let manifest = attachments::multimodal_manifest(attachments);
        let prompt_for_context = if manifest.is_empty() {
            prompt_for_context
        } else {
            format!("{manifest}\n\n{prompt_for_context}")
        };
        // Skills picked from the inline `/skills` card are a one-shot context
        // annotation. They are not written into the transcript and are cleared
        // only after this send is accepted.
        let skill_names = if regenerates.is_none() {
            self.controls
                .selected_skills
                .get(&id)
                .cloned()
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut skill_context = crate::skills::selected_context(
            &skill_names,
            &self.book.prompts,
            &self.book.local_skills,
        );
        let skill_limit = crate::attachments::context_budget(window).min(8192);
        if skill_context.len() > skill_limit {
            skill_context.truncate(skill_context.floor_char_boundary(skill_limit));
            skill_context.push_str("\n[selected skill truncated]\n");
        }
        let prompt_for_context = if skill_context.is_empty() {
            prompt_for_context
        } else {
            format!("{skill_context}\n\n{prompt_for_context}")
        };
        // Images and unparsed documents travel with the job so a model that
        // cannot accept them can be retried through the configured providers.
        let history = regenerates.map_or(History::Latest, History::Before);
        let mut context = self.book.context_for(
            (index, id, history),
            &mut *self.store,
            &prompt_for_context,
            window,
            workspace_data,
            is_demo,
        )?;
        // Identity is exactly the versioned model name plus the harness it runs in.
        if let Some(identity) = identity {
            context.insert(0, (provider::Role::System, identity));
        }
        let review = self.review_request(index, prompt)?;
        let mcp = (permission != Permission::ChatOnly)
            .then(|| {
                crate::mcp::McpAccess::new(
                    self.book.mcp_servers.clone(),
                    matches!(permission, Permission::Auto | Permission::FullControl),
                )
            })
            .flatten();
        let mut prompts = self.book.prompts.runtime();
        prompts.local_skills = self.book.local_skills.clone();
        let runtime = RuntimeOptions {
            prompts,
            review,
            mcp,
        };
        // Snapshot the native workspace capability with the permission tier
        // that was active at send time. Chat sessions have no root; wasm has no
        // local filesystem; regenerations must not gain new side effects.
        let approval_tx = self.approval_tx.clone();
        let workspace = (!is_demo && regenerates.is_none() && session_worktree::available())
            .then_some(workspace_root)
            .flatten()
            .and_then(|root| {
                crate::workspace_tools::Access::with_policy(
                    root,
                    permission,
                    workspace_policy.0,
                    workspace_policy.1,
                    workspace_policy.2,
                    Some(approval_tx),
                    Some(self.background.clone()),
                )
            });
        // Terminal input is shell-equivalent: only the two high-trust modes get
        // it, even on wasm where workspace tools are unavailable.
        let terminal_input = !is_demo
            && regenerates.is_none()
            && matches!(
                permission,
                crate::ai_config::Permission::Auto | crate::ai_config::Permission::FullControl
            );
        let ctx = ctx.clone();
        self.controls.jobs.submit(
            id,
            endpoint,
            key,
            model_label,
            SendPlan {
                messages: context,
                search,
                attachments: plan,
                // The live conversation pane would expose the excluded suffix
                // (and other panes have live side effects). Regeneration is
                // a scoped replay, not a request to restore or manipulate panes.
                pane_control: (!is_demo && regenerates.is_none())
                    .then(|| self.pane_control.clone()),
                terminal_input,
                // Native-only CLI bridge; captured now so a queued send keeps the
                // binary that was enabled when it was authorized.
                desktop: (!is_demo && regenerates.is_none())
                    .then(|| crate::desktop::access(&self.book.desktop))
                    .flatten(),
                workspace,
                runtime,
            },
            move || ctx.request_repaint(),
        )?;
        self.controls.selected_skills.remove(&id);
        let demo_attachments = is_demo && !attachments.is_empty();
        self.controls.pending.insert(
            id,
            Pending {
                question: prompt.into(),
                regenerates,
                attachments: attachments
                    .iter()
                    .map(|attachment| attachment.name.clone())
                    .collect(),
                files: mem::take(attachments),
                sources: Vec::new(),
                notices: Vec::new(),
                progress: String::new(),
                reasoning: None,
            },
        );
        let view = if self.book.sessions[index].thread().id == id {
            &mut self.conversations[index]
        } else {
            self.controls.parked.entry(id).or_default()
        };
        if regenerates.is_none() {
            view.unsaved_failure = None;
            view.follow_bottom();
        }
        view.task_status = TaskStatus::Queued;
        view.llm_connection = (!is_demo
            && view.llm_connection == Some(LlmConnection::Disconnected))
        .then_some(LlmConnection::Reconnecting);
        if demo_attachments {
            self.status =
                Notice::Text(i18n::t(self.book.language, Key::AttachmentDemoIgnored).into());
        }
        self.persist_sessions();
        Ok(())
    }

    /// A reviewer is deliberately a saved, exact route, not a model guess or
    /// implicit fallback. Resolve it at send time, then snapshot its endpoint.
    pub(crate) fn review_request(
        &self,
        index: usize,
        question: &str,
    ) -> Result<Option<ReviewRequest>, String> {
        let config = &self.book.sessions[index].config;
        let Some(key) = &config.review_model else {
            return Ok(None);
        };
        let lang = self.book.language;
        let unavailable = || i18n::t(lang, Key::ReviewUnavailable).to_owned();
        if config.is_local_demo() {
            return Err(unavailable());
        }
        let model = config
            .selected_review_model(&self.controls.catalog)
            .ok_or_else(unavailable)?;
        let endpoint = self
            .book
            .model_provider(&key.provider)
            .ok_or_else(unavailable)?
            .endpoint()?;
        ReviewRequest::authorized(
            key,
            &endpoint,
            model,
            ReviewPresentation {
                guidance: self.book.prompts.get(Prompt::Review).to_owned(),
                heading: format!("{} · {}", i18n::t(lang, Key::ReviewHeading), model.label),
                question: question.to_owned(),
            },
        )
        .map(Some)
        .ok_or_else(unavailable)
    }

    pub(crate) fn restore_failed_prompt(&mut self, thread: u64, question: String) {
        if self.active_thread() == thread && self.draft.is_empty() {
            self.draft = question;
        } else if self.active_thread() != thread {
            self.controls.drafts.entry(thread).or_insert(question);
        }
    }

    /// Puts files from a stopped or failed request back into the composer.
    /// Appends instead of replacing: the user may have attached new files while
    /// the request was running, and those must survive the failure too.
    pub(crate) fn restore_attachment_files(&mut self, thread: u64, files: Vec<Attachment>) {
        let mut list = self
            .controls
            .attachments
            .remove(&thread)
            .unwrap_or_default();
        for file in files {
            if list.len() >= attachments::MAX_FILES {
                break;
            }
            if list
                .iter()
                .any(|item| item.name == file.name && item.bytes == file.bytes)
            {
                continue;
            }
            list.push(file);
        }
        if !list.is_empty() {
            self.controls.attachments.insert(thread, list);
        }
    }
}
