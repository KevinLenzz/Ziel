use super::context::excerpt;
use super::*;

/// Removes secret-bearing fields from the metadata JSON view. The live `Book`
/// keeps values in memory for requests; only the persisted snapshot is cleared.
fn clear_secret_fields(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            for key in ["api_key", "bearer"] {
                if map.contains_key(key) {
                    map.insert(key.into(), serde_json::Value::String(String::new()));
                }
            }
            for child in map.values_mut() {
                clear_secret_fields(child);
            }
        }
        serde_json::Value::Array(rows) => {
            for child in rows {
                clear_secret_fields(child);
            }
        }
        _ => {}
    }
}

/// The permanent Chat container. Index 0 is part of the book format; a fresh
/// profile has no named workspace, but this row always exists.
fn chat_workspace() -> Workspace {
    Workspace {
        title: "Chat".into(),
        root: None,
        default_config: None,
        auto_memory: false,
        archived: false,
        nodes: Vec::new(),
    }
}

/// Test-only sample workspace used by [`Book::demo`].
#[cfg(test)]
fn example_workspace() -> Workspace {
    Workspace {
        title: EXAMPLE_WORKSPACE.into(),
        root: None,
        default_config: None,
        auto_memory: true,
        archived: false,
        nodes: Vec::new(),
    }
}

impl Book {
    /// A fresh profile starts with the permanent Chat container and exactly one
    /// empty conversation. Release builds must not ship demo chats or a sample
    /// named workspace; those only exist in the `Book::demo` test fixture.
    pub fn new() -> Self {
        let mut book = Self::shell(Lang::detect());
        let title = crate::i18n::t(book.language, crate::i18n::Key::DefaultChatTitle).to_owned();
        book.next_id = 2;
        book.workspaces = vec![chat_workspace()];
        book.sessions = vec![Session::new(
            title,
            CHAT_CONTAINER,
            1,
            book.default_config.clone(),
        )];
        book
    }

    fn shell(language: Lang) -> Self {
        Self {
            version: 3,
            next_id: 0,
            workspaces: Vec::new(),
            sessions: Vec::new(),
            default_config: AiConfig::default(),
            last_session: None,
            model_cache: Vec::new(),
            user_memory: Vec::new(),
            archived_nodes: HashSet::new(),
            model_providers: Vec::new(),
            endpoint_base: String::new(),
            endpoint_bases: Vec::new(),
            language,
            theme: crate::theme::ThemeKind::default(),
            light_theme: crate::theme::ThemeKind::DefaultLight,
            dark_theme: crate::theme::ThemeKind::DefaultDark,
            font_size: default_ui_font_size(),
            code_theme: crate::theme::CodeTheme::default(),
            file_tree_default: crate::file_tree::FileTreeDefault::default(),
            editor_wrap: crate::editor::SoftWrap::default(),
            web_providers: crate::websearch::default_web_providers(),
            voice_providers: crate::voice::default_voice_providers(),
            image_providers: crate::vision::default_image_providers(),
            active_image_provider: None,
            doc_providers: Vec::new(),
            active_doc_provider: None,
            desktop: crate::desktop::DesktopConfig::default(),
            mcp_servers: Vec::new(),
            voice_language: String::new(),
            keybindings: Vec::new(),
            local_skills: Vec::new(),
            node_templates: Vec::new(),
            layouts: BTreeMap::new(),
            prompts: Default::default(),
        }
    }

    /// Test/demo fixture retained for layout and migration tests. It is not
    /// compiled into release builds and never seeds a user profile.
    #[cfg(test)]
    pub fn demo(chat_names: &[&str]) -> Self {
        let mut book = Self::shell(Lang::detect());
        let default_config = book.default_config.clone();
        book.next_id = chat_names.len() as u64 + 2;
        book.workspaces = vec![chat_workspace(), example_workspace()];
        book.sessions = chat_names
            .iter()
            .copied()
            .map(|title| (CHAT_CONTAINER, title))
            .chain([(1, "Programming an edi...")])
            .enumerate()
            .map(|(index, (workspace, title))| {
                Session::new(
                    title.into(),
                    workspace,
                    index as u64 + 1,
                    default_config.clone(),
                )
            })
            .collect();
        book
    }

    /// Node lookup restricted to the workspace that owns it. A session must
    /// never resolve a node from another workspace.
    pub fn node(&self, workspace: usize, id: Option<u64>) -> Option<&Node> {
        let id = id?;
        self.workspaces
            .get(workspace)?
            .nodes
            .iter()
            .find(|node| node.id == id)
    }

    pub fn session_node(&self, index: usize) -> Option<&Node> {
        let session = self.sessions.get(index)?;
        self.node(session.workspace, session.node)
    }

    /// Only nodes marked as repositories expose worktree, Diff and branch UI.
    pub fn is_repo_session(&self, index: usize) -> bool {
        self.session_node(index).is_some_and(|node| node.repo)
    }

    pub fn is_repo_node(&self, workspace: usize, id: Option<u64>) -> bool {
        self.node(workspace, id).is_some_and(|node| node.repo)
    }

    /// Validate the three required New Node fields without mutating the book.
    /// A node folder is always a relative path inside the workspace root; it
    /// may be `.` but never `..`, a root, or a drive prefix.
    pub fn validate_node(
        &self,
        workspace: usize,
        title: &str,
        folder: &str,
        prompt: &str,
    ) -> Result<(), NodeError> {
        let workspace = self
            .workspaces
            .get(workspace)
            .filter(|_| workspace != CHAT_CONTAINER)
            .ok_or(NodeError::UnknownWorkspace)?;
        let title = title.trim();
        if title.is_empty() {
            return Err(NodeError::MissingName);
        }
        if folder.trim().is_empty() {
            return Err(NodeError::MissingFolder);
        }
        if prompt.trim().is_empty() {
            return Err(NodeError::MissingPrompt);
        }
        validate_node_folder(folder)?;
        let title = title.to_lowercase();
        if workspace
            .nodes
            .iter()
            .any(|node| node.title.trim().to_lowercase() == title)
        {
            return Err(NodeError::Duplicate);
        }
        Ok(())
    }

    /// Adds a validated node and reserves its id from the same monotonic
    /// counter as threads. The caller persists the book afterwards; a crash in
    /// between loses both the node and the unused id, which is harmless.
    pub fn add_node(
        &mut self,
        workspace: usize,
        title: &str,
        folder: &str,
        prompt: &str,
        repo: bool,
    ) -> Result<u64, NodeError> {
        self.validate_node(workspace, title, folder, prompt)?;
        let folder = normalize_node_folder(folder)?;
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or(NodeError::IdExhausted)?;
        self.workspaces[workspace].nodes.push(Node {
            id,
            title: title.trim().into(),
            folder,
            prompt: prompt.trim().into(),
            repo,
        });
        Ok(id)
    }

    /// Old books only knew direct workspace sessions. A session that already
    /// owned a worktree keeps its Git tools by being attached to an implicit
    /// Repo Node; other sessions stay directly under the workspace.
    fn migrate_worktree_nodes(&mut self) -> Result<(), String> {
        let language = self.language;
        for workspace in 1..self.workspaces.len() {
            let targets = self
                .sessions
                .iter()
                .enumerate()
                .filter(|(_, session)| {
                    session.workspace == workspace
                        && session.node.is_none()
                        && session.worktree.is_some()
                })
                .map(|(index, _)| index)
                .collect::<Vec<_>>();
            if targets.is_empty() {
                continue;
            }
            let id = self.next_id;
            self.next_id = id.checked_add(1).ok_or("会话编号已用尽")?;
            let title =
                unique_node_title(&self.workspaces[workspace].nodes, REPO_NODE_TEMPLATE_NAME);
            self.workspaces[workspace].nodes.push(Node {
                id,
                title,
                folder: ".".into(),
                prompt: repo_node_prompt(language).into(),
                repo: true,
            });
            for index in targets {
                self.sessions[index].node = Some(id);
            }
        }
        Ok(())
    }

    pub fn load(store: &dyn SessionStore) -> Result<Option<Self>, String> {
        let Some(json) = store.load_metadata()? else {
            return Ok(None);
        };
        let mut book: Self =
            serde_json::from_str(&json).map_err(|e| format!("无法读取会话目录：{e}"))?;
        let mut ids = HashSet::new();
        if !matches!(book.version, 1..=3)
            || book.workspaces.is_empty()
            || book.sessions.is_empty()
            || book.sessions.iter().any(|s| {
                s.workspace >= book.workspaces.len()
                    || s.active >= s.threads.len()
                    || s.threads
                        .iter()
                        .any(|t| t.id == 0 || t.id >= book.next_id || !ids.insert(t.id))
            })
            || book
                .sessions
                .iter()
                .any(|s| s.parent.is_some_and(|id| !ids.contains(&id)))
        {
            return Err("会话目录版本或索引无效，原数据未改动".into());
        }
        // Node ids share the monotonic id space with threads so a stale
        // `Session.node` can never accidentally resolve to a thread.
        let mut node_ids = HashSet::new();
        if book.workspaces.iter().any(|workspace| {
            workspace.nodes.iter().any(|node| {
                node.id == 0
                    || node.id >= book.next_id
                    || ids.contains(&node.id)
                    || !node_ids.insert(node.id)
            })
        }) {
            return Err("会话目录中的节点索引无效，原数据未改动".into());
        }
        // Normalize legal folder spellings from older configs so the UI and
        // worktree code agree on one representation. Invalid values are left for
        // the config validator to report instead of being silently rewritten.
        for workspace in &mut book.workspaces {
            for node in &mut workspace.nodes {
                if let Ok(folder) = normalize_node_folder(&node.folder) {
                    node.folder = folder;
                }
            }
        }
        book.migrate_worktree_nodes()?;
        // Drop references to missing nodes and Git state that would otherwise be
        // invisible or unusable. The transcripts themselves are never touched.
        let stale = book
            .sessions
            .iter()
            .enumerate()
            .filter(|(_, session)| {
                session.node.is_some() && book.node(session.workspace, session.node).is_none()
            })
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        for index in stale {
            book.sessions[index].node = None;
        }
        let orphaned = book
            .sessions
            .iter()
            .enumerate()
            .filter(|(index, session)| session.worktree.is_some() && !book.is_repo_session(*index))
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        for index in orphaned {
            book.sessions[index].worktree = None;
        }
        // The old built-in container shared the outer group's label. Keep its index and
        // transcripts but give it a separate display name now that it has its own header.
        // A book may legitimately have only the Chat container, so never index the
        // second workspace without checking.
        if let Some(workspace) = book.workspaces.get_mut(1)
            && workspace.title == "Workspace"
            && workspace.root.is_none()
        {
            workspace.title = EXAMPLE_WORKSPACE.into();
        }
        // Version 1 only stored one active theme. Seed the two toggle slots from
        // it so an existing Catppuccin choice remains the matching side instead
        // of being replaced by both defaults.
        if book.version == 1 {
            if book.theme.dark() {
                book.dark_theme = book.theme;
                book.light_theme = crate::theme::ThemeKind::DefaultLight;
            } else {
                book.light_theme = book.theme;
                book.dark_theme = crate::theme::ThemeKind::DefaultDark;
            }
        }
        // A toggle slot must always have the brightness its name promises.
        if book.light_theme.dark() {
            book.light_theme = crate::theme::ThemeKind::DefaultLight;
        }
        if !book.dark_theme.dark() {
            book.dark_theme = crate::theme::ThemeKind::DefaultDark;
        }
        book.version = 3;
        let mut legacy = std::mem::take(&mut book.endpoint_bases);
        let single = std::mem::take(&mut book.endpoint_base);
        if book.model_providers.is_empty() {
            if legacy.is_empty() && !single.is_empty() {
                legacy.push(single);
            }
            book.model_providers = legacy
                .into_iter()
                .map(|base| ModelProviderSettings {
                    base,
                    ..Default::default()
                })
                .collect();
        }
        for config in std::iter::once(&mut book.default_config)
            .chain(book.sessions.iter_mut().map(|session| &mut session.config))
            .chain(
                book.workspaces
                    .iter_mut()
                    .filter_map(|workspace| workspace.default_config.as_mut()),
            )
        {
            config.migrate_demo_model();
        }
        book.model_cache
            .retain(|key| key.provider != crate::provider::DEMO_PROVIDER_ID);
        book.font_size = book.font_size.clamp(
            crate::theme::MIN_UI_FONT_SIZE,
            crate::theme::MAX_UI_FONT_SIZE,
        );
        book.prune_layouts();
        Ok(Some(book))
    }

    /// Credentials and settings share one snapshot. The storage boundary is
    /// private files on Linux, or the tab's sessionStorage / memory on Web.
    /// API keys are cleared in this snapshot; the TOML document stores only
    /// keyring/memory references, and the live values stay in memory.
    pub fn save(&self, store: &mut dyn SessionStore) -> Result<(), String> {
        store.save_metadata(&self.metadata_json()?)
    }

    pub(crate) fn metadata_json(&self) -> Result<String, String> {
        let mut value = serde_json::to_value(self).map_err(|error| error.to_string())?;
        clear_secret_fields(&mut value);
        serde_json::to_string(&value).map_err(|error| error.to_string())
    }

    /// Plain indices of the sessions that a permanent deletion would remove.
    /// Derived subagent sessions are cascaded even when they live in another
    /// workspace: deleting the parent transcript must not leave an orphan that
    /// still points at a thread that no longer exists.
    pub fn deletion_plan_session(&self, index: usize) -> Vec<usize> {
        if index >= self.sessions.len() {
            return Vec::new();
        }
        let mut set = BTreeSet::from([index]);
        self.add_descendants(&mut set);
        set.into_iter().collect()
    }

    /// Every session in `workspace`, plus any derived sessions elsewhere.
    pub fn deletion_plan_workspace(&self, workspace: usize) -> Vec<usize> {
        let mut set: BTreeSet<usize> = self
            .sessions
            .iter()
            .enumerate()
            .filter(|(_, session)| session.workspace == workspace)
            .map(|(index, _)| index)
            .collect();
        self.add_descendants(&mut set);
        set.into_iter().collect()
    }

    /// Sessions owned by a node, plus descendants in other workspaces.
    pub fn deletion_plan_node(&self, workspace: usize, node: u64) -> Vec<usize> {
        let mut set: BTreeSet<usize> = self
            .sessions
            .iter()
            .enumerate()
            .filter(|(_, session)| session.workspace == workspace && session.node == Some(node))
            .map(|(index, _)| index)
            .collect();
        self.add_descendants(&mut set);
        set.into_iter().collect()
    }

    /// Permanently removes one session and all of its branches. Transcript
    /// data is deleted through the store; failures are returned on the result
    /// but do not keep the session in the book, so the user never sees a
    /// half-deleted conversation that cannot be opened.
    pub fn delete_session(
        &mut self,
        index: usize,
        store: &mut dyn SessionStore,
    ) -> Result<Deletion, String> {
        if index >= self.sessions.len() {
            return Err("会话不存在".into());
        }
        let plan = self.deletion_plan_session(index);
        self.delete_sessions(plan, store, None)
    }

    /// Permanently removes a named workspace and every session in it. The Chat
    /// container is never deletable because it anchors the sidebar.
    pub fn delete_workspace(
        &mut self,
        workspace: usize,
        store: &mut dyn SessionStore,
    ) -> Result<Deletion, String> {
        if workspace == CHAT_CONTAINER {
            return Err("Chat 容器不能删除".into());
        }
        if workspace >= self.workspaces.len() {
            return Err("工作区不存在".into());
        }
        let plan = self.deletion_plan_workspace(workspace);
        self.delete_sessions(plan, store, Some(workspace))
    }

    /// Permanently removes one node and every session it owns. Sessions derived
    /// in other workspaces are cascaded through their parent transcript.
    pub fn delete_node(
        &mut self,
        workspace: usize,
        node: u64,
        store: &mut dyn SessionStore,
    ) -> Result<Deletion, String> {
        if workspace == CHAT_CONTAINER || workspace >= self.workspaces.len() {
            return Err("工作区不存在".into());
        }
        if !self.workspaces[workspace]
            .nodes
            .iter()
            .any(|row| row.id == node)
        {
            return Err("节点不存在".into());
        }
        let plan = self.deletion_plan_node(workspace, node);
        let deletion = self.delete_sessions(plan, store, None)?;
        self.workspaces[workspace]
            .nodes
            .retain(|row| row.id != node);
        self.archived_nodes.remove(&node);
        Ok(deletion)
    }

    fn delete_sessions(
        &mut self,
        indices: Vec<usize>,
        store: &mut dyn SessionStore,
        workspace: Option<usize>,
    ) -> Result<Deletion, String> {
        let mut indices = indices;
        indices.sort_unstable();
        indices.dedup();
        if indices.iter().any(|&index| index >= self.sessions.len()) {
            return Err("会话不存在".into());
        }
        if self.sessions.len() <= indices.len() {
            return Err("至少要保留一个会话；请先新建会话再删除".into());
        }
        let mut threads = Vec::new();
        for &index in &indices {
            threads.extend(self.sessions[index].threads.iter().map(|thread| thread.id));
        }
        let mut failures = Vec::new();
        for &thread in &threads {
            if let Err(error) = store.remove(thread) {
                failures.push(error);
            }
        }
        for &index in indices.iter().rev() {
            self.sessions.remove(index);
        }
        if let Some(workspace) = workspace {
            let node_ids: HashSet<u64> = self.workspaces[workspace]
                .nodes
                .iter()
                .map(|node| node.id)
                .collect();
            self.archived_nodes.retain(|id| !node_ids.contains(id));
            self.workspaces.remove(workspace);
            for session in &mut self.sessions {
                if session.workspace > workspace {
                    session.workspace -= 1;
                }
            }
        }
        // The cascade above should already remove every child, but never leave
        // a surviving session pointing at a transcript that no longer exists.
        let removed_threads: HashSet<u64> = threads.iter().copied().collect();
        for session in &mut self.sessions {
            if session
                .parent
                .is_some_and(|parent| removed_threads.contains(&parent))
            {
                session.parent = None;
            }
        }
        let deletion = Deletion {
            sessions: indices,
            threads,
            workspace,
            failures,
        };
        self.last_session = self
            .last_session
            .and_then(|index| deletion.remap_session(index));
        self.prune_layouts();
        Ok(deletion)
    }

    /// Drops layouts whose session no longer exists, so a recycled root thread
    /// id can never inherit an unrelated pane arrangement.
    pub fn prune_layouts(&mut self) {
        let roots: HashSet<u64> = self
            .sessions
            .iter()
            .filter_map(|session| session.threads.first().map(|thread| thread.id))
            .collect();
        self.layouts.retain(|id, _| roots.contains(id));
    }

    fn add_descendants(&self, set: &mut BTreeSet<usize>) {
        loop {
            let parents: HashSet<u64> = set
                .iter()
                .flat_map(|&index| self.sessions[index].threads.iter().map(|thread| thread.id))
                .collect();
            let before = set.len();
            for (index, session) in self.sessions.iter().enumerate() {
                if !set.contains(&index)
                    && session
                        .parent
                        .is_some_and(|parent| parents.contains(&parent))
                {
                    set.insert(index);
                }
            }
            if set.len() == before {
                break;
            }
        }
    }

    /// Persist reservations before writing transcript files or creating worktrees. Failed
    /// operations must never let a later session accidentally adopt a partial transcript.
    pub fn reserve(&mut self, store: &mut dyn SessionStore) -> Result<u64, String> {
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or("会话编号已用尽")?;
        self.save(store)?;
        Ok(id)
    }

    pub fn create(
        &mut self,
        workspace: usize,
        node: Option<u64>,
        title: String,
        id: u64,
        worktree: Option<Worktree>,
    ) -> usize {
        let config = self.workspaces[workspace]
            .default_config
            .as_ref()
            .unwrap_or(&self.default_config)
            .clone();
        let mut session = Session::new(title, workspace, id, config);
        // A node is accepted only when it belongs to the target workspace.
        session.node = node.filter(|id| self.node(workspace, Some(*id)).is_some());
        session.worktree = worktree.filter(|_| self.is_repo_node(workspace, session.node));
        let index = self.sessions.len();
        self.sessions.push(session);
        index
    }

    pub fn fork(
        &mut self,
        session: usize,
        name: String,
        store: &mut dyn SessionStore,
    ) -> Result<(), String> {
        let parent = self.sessions[session].thread().id;
        let end = store.len(parent)?;
        let id = self.reserve(store)?;
        // Copy the visible lineage as it stands now. Future edits/compaction in the parent
        // must not mutate this branch. Bound memory even if the transcript is large.
        let mut offset = 0;
        while offset < end {
            let next = (offset + PAGE_SIZE).min(end);
            let page = store.page(parent, next, next - offset)?;
            if page.len() != next - offset {
                return Err("分支创建中止：父历史不完整".into());
            }
            for pair in page {
                store.append(id, &pair)?;
            }
            offset = next;
        }
        let s = &mut self.sessions[session];
        let mut branch = Thread::new(id, name, Some(parent));
        branch.inherited = end;
        branch.bookmarks.clone_from(&s.thread().bookmarks);
        s.active = s.threads.len();
        s.threads.push(branch);
        Ok(())
    }

    pub fn cache_models(&mut self, endpoint: &str, models: &[ModelDescriptor]) {
        self.model_cache.retain(|key| key.provider != endpoint);
        self.model_cache.extend(
            models
                .iter()
                .filter(|m| m.key.provider == endpoint)
                .map(|m| m.key.clone()),
        );
    }

    pub fn cached_models(&self, endpoint: &str) -> Vec<ModelDescriptor> {
        self.model_cache
            .iter()
            .filter(|key| key.provider == endpoint)
            .map(|key| ModelDescriptor {
                key: key.clone(),
                vendor: endpoint.into(),
                label: key.model.clone(),
                capabilities: Default::default(),
            })
            .collect()
    }

    /// Ignore stale catalog entries for removed, invalid or ambiguous endpoints.
    pub fn configured_models(&self) -> Vec<ModelDescriptor> {
        self.model_providers
            .iter()
            .filter_map(ModelProviderSettings::endpoint_id)
            .filter(|id| self.model_provider(id).is_some())
            .flat_map(|id| self.cached_models(&id))
            .collect()
    }

    pub fn model_provider(&self, id: &str) -> Option<&ModelProviderSettings> {
        let mut matches = self
            .model_providers
            .iter()
            .filter(|row| row.endpoint_id().as_deref() == Some(id));
        let row = matches.next()?;
        // Never guess which credentials to use for duplicate endpoint rows.
        matches.next().is_none().then_some(row)
    }

    pub fn starting_session(&self, default: usize) -> usize {
        self.last_session
            .into_iter()
            .chain([default])
            .find(|&i| self.is_visible(i))
            .or_else(|| {
                self.sessions
                    .iter()
                    .enumerate()
                    .find_map(|(i, _)| self.is_visible(i).then_some(i))
            })
            .unwrap_or(0)
    }

    /// A session is visible when neither it, its workspace container, nor its
    /// owning node is archived. The Chat container itself is never archivable.
    pub fn is_visible(&self, index: usize) -> bool {
        self.sessions.get(index).is_some_and(|session| {
            !session.archived
                && (session.workspace == CHAT_CONTAINER
                    || self
                        .workspaces
                        .get(session.workspace)
                        .is_some_and(|workspace| !workspace.archived))
                && session.node.is_none_or(|node| {
                    self.workspaces
                        .get(session.workspace)
                        .is_some_and(|workspace| {
                            workspace.nodes.iter().any(|row| row.id == node)
                                && !self.archived_nodes.contains(&node)
                        })
                })
        })
    }

    pub fn is_node_archived(&self, node: u64) -> bool {
        self.archived_nodes.contains(&node)
    }

    pub fn archive_node(&mut self, node: u64) {
        self.archived_nodes.insert(node);
    }

    pub fn restore_node(&mut self, node: u64) {
        self.archived_nodes.remove(&node);
    }

    pub fn owner(&self, id: u64) -> Option<usize> {
        self.sessions
            .iter()
            .position(|session| session.threads.iter().any(|thread| thread.id == id))
    }

    pub fn delegate(
        &mut self,
        parent: usize,
        title: String,
        requested: Permission,
        mut running: impl FnMut(u64) -> bool,
        store: &mut dyn SessionStore,
    ) -> Result<usize, String> {
        let source = &self.sessions[parent];
        let parent_id = source.thread().id;
        let workspace = source.workspace;
        let node = source.node;
        let mut config = source.config.clone();
        config.permission = config.permission.delegated(requested);
        let mut ancestor = source.parent;
        let mut depth = 1;
        let mut root = parent;
        while let Some(id) = ancestor {
            depth += 1;
            if depth > MAX_SUBAGENT_DEPTH {
                return Err("已达到委派深度上限".into());
            }
            root = self.owner(id).ok_or("找不到父会话")?;
            ancestor = self.sessions[root].parent;
        }
        let under_root = |session: &Session| {
            let mut parent = session.parent;
            for _ in 0..MAX_SUBAGENT_DEPTH {
                let Some(index) = parent.and_then(|id| self.owner(id)) else {
                    break;
                };
                if index == root {
                    return true;
                }
                parent = self.sessions[index].parent;
            }
            false
        };
        let active = self
            .sessions
            .iter()
            .filter(|session| {
                under_root(session) && session.threads.iter().any(|thread| running(thread.id))
            })
            .count();
        if active >= MAX_ACTIVE_CHILDREN {
            return Err("已达到并行子代理上限".into());
        }
        let id = self.reserve(store)?;
        let mut child = Session::new(title, workspace, id, config);
        child.node = node.filter(|id| self.node(workspace, Some(*id)).is_some());
        child.parent = Some(parent_id);
        let index = self.sessions.len();
        self.sessions.push(child);
        Ok(index)
    }

    pub fn send_peer(&mut self, from: usize, to: usize, text: &str) -> Result<(), String> {
        if from == to || self.sessions[from].workspace != self.sessions[to].workspace {
            return Err("只能向同工作区的其他会话发送消息".into());
        }
        let sender = self.sessions[from].thread().id;
        self.sessions[to].thread_mut().receive(sender, false, text)
    }

    pub fn relay_summary(&mut self, from: u64, answer: &str) -> Result<bool, String> {
        let Some(parent) = self.owner(from).and_then(|i| self.sessions[i].parent) else {
            return Ok(false);
        };
        let index = self.owner(parent).ok_or("找不到父会话")?;
        let thread = self.sessions[index]
            .threads
            .iter_mut()
            .find(|t| t.id == parent)
            .ok_or("找不到委派来源分支")?;
        thread.receive(from, true, &excerpt(answer, 1800))?;
        Ok(true)
    }

    pub fn remember(&mut self, source: MemoryRef, pair: &StoredPair) -> bool {
        if pair.failed()
            || pair.answer.is_empty()
            || self.user_memory.iter().any(|entry| entry.source == source)
        {
            return false;
        }
        self.user_memory.push(UserMemory {
            source,
            pair: pair.clone(),
        });
        true
    }

    /// Workspace memory is a projection of completed turns, not another copy of the
    /// transcript. The general Chat container and inherited fork prefixes never add entries.
    pub fn workspace_memory(
        &self,
        workspace: usize,
        store: &mut dyn SessionStore,
        limit_per_thread: usize,
    ) -> Result<Vec<(String, Vec<StoredPair>)>, String> {
        let mut memory = Vec::new();
        if self.workspaces[workspace].auto_memory {
            for session in self.sessions.iter().filter(|s| s.workspace == workspace) {
                for thread in &session.threads {
                    let len = store.len(thread.id)?;
                    let available = len.saturating_sub(thread.inherited);
                    let mut page = store.page(thread.id, len, limit_per_thread.min(available))?;
                    page.retain(|pair| !pair.failed() && !pair.answer.is_empty());
                    if !page.is_empty() {
                        memory.push((format!("{} / {}", session.title, thread.name), page));
                    }
                }
            }
        }
        Ok(memory)
    }

    /// Manual compaction keeps the newest turns in full. Summarizing the entire
    /// transcript would make the next request lose the recent question/answer
    /// detail that is usually the most important part of the context.
    pub fn compact(&mut self, index: usize, store: &mut dyn SessionStore) -> Result<bool, String> {
        self.compact_with_keep(index, store, 4, 3000)
    }

    /// Compaction used after switching to a model with a smaller context
    /// window. The keep window and summary size scale down for small models.
    pub fn compact_for_window(
        &mut self,
        index: usize,
        store: &mut dyn SessionStore,
        window: Option<u32>,
    ) -> Result<bool, String> {
        let keep = window.map_or(4, |tokens| (tokens as usize / 1024).clamp(2, 6));
        let limit = window.map_or(3000, |tokens| {
            (tokens as usize * 3 / 4 / 4).clamp(512, 3000)
        });
        self.compact_with_keep(index, store, keep, limit)
    }

    fn compact_with_keep(
        &mut self,
        index: usize,
        store: &mut dyn SessionStore,
        keep: usize,
        limit: usize,
    ) -> Result<bool, String> {
        let thread = self.sessions[index].thread_mut();
        let len = store.len(thread.id)?;
        if len <= keep {
            return Ok(false);
        }
        let through = len - keep;
        if thread
            .summary
            .as_ref()
            .is_some_and(|summary| summary.through >= through)
        {
            return Ok(false);
        }
        thread.summarize(store, through, limit)?;
        Ok(true)
    }

    pub fn invalidate_summary(&mut self, index: usize, id: u64) {
        if let Some(thread) = self.sessions[index]
            .threads
            .iter_mut()
            .find(|thread| thread.id == id)
        {
            thread.summary = None;
        }
    }
}
