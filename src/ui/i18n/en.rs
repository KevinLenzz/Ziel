use super::Key;

pub(crate) fn t(key: Key) -> &'static str {
    use Key::*;
    match key {
        More => "More",
        BackToChat => "Back to chat",
        TabMemory => "Memory",
        TabModels => "Models",
        TabArchive => "Archive",
        ArchiveTitle => "Archive management",
        ArchiveHint => {
            "Archived sessions, nodes and workspaces keep their history and files and return to the sidebar when restored; deleting forever removes every transcript."
        }
        ArchiveWorkspaces => "Archived workspaces",
        ArchiveNodes => "Archived nodes",
        ArchiveSessions => "Archived sessions",
        ArchiveRestore => "Restore",
        ArchiveRestoreAll => "Restore all",
        ArchiveDelete => "Delete forever",
        ArchiveDeleteWorkspaceTitle => "Delete workspace forever",
        ArchiveDeleteNodeTitle => "Delete node forever",
        ArchiveDeleteSessionTitle => "Delete session forever",
        ArchiveDeleteWarning => "This permanently deletes every transcript and cannot be undone.",
        ArchiveDeleteWorktreeNote => "Git worktree files remain on disk.",
        ArchiveDeleteConfirm => "Delete forever",
        ArchiveLastSession => "Keep at least one session; create a new one before deleting this",
        DeleteIncomplete => {
            "Sessions were removed, but some transcript data could not be deleted: "
        }
        ArchiveEmpty => "Nothing is archived",
        ArchiveWorkspaceArchived => "Its workspace is archived",
        ArchiveSessionDone => "Session archived",
        ArchiveWorkspaceDone => "Workspace archived",
        ArchiveNodeDone => "Node archived",
        TabShortcuts => "Shortcuts",
        TabConfig => "Config",
        Language => "Language",
        Theme => "Theme",
        ThemeToggleTitle => "Sidebar toggle themes",
        ThemeToggleHint => {
            "The light/dark button below the sidebar switches between these two themes; the cards above choose the active theme."
        }
        ThemeLight => "Light theme",
        ThemeDark => "Dark theme",
        FontSize => "UI font size",
        FontSizeSmall => "Small",
        FontSizeStandard => "Standard",
        FontSizeLarge => "Large",
        FontSizeExtraLarge => "Extra large",
        DefaultModel => "Default model for new sessions",
        Providers => "Providers (OpenAI-compatible endpoints)",
        ProvidersHelp => {
            "Connect / update only fetches that endpoint's model list, not chat history. Each endpoint has its own saved key; re-enter it when the base URL changes."
        }
        LocalDemoNoModel => "No model selected (local demo)",
        ModelsNotDiscovered => "No models discovered. Connect a provider in More → Models.",
        ModelsCached => "Showing models previously discovered from this endpoint (not revalidated)",
        SelectedModelUnavailable => {
            "The selected model is unavailable. Connect its original endpoint or select another model. No chat data was sent."
        }
        ModelBaseUrl => "API base URL",
        ModelEndpointDuplicate => "Duplicate API base URL. Keep only one entry for this endpoint.",
        NativeSettingsStorage => {
            "Settings, including API keys, are saved locally in a user-private file. They are not encrypted."
        }
        SettingsNotSaved => "Settings were not saved",
        Provider => "Provider",
        ConnectOrUpdate => "Connect / update",
        Remove => "Remove",
        AddProvider => "Add provider",
        WasmCors => "The browser needs the endpoint to allow CORS from this origin.",
        ModelsFooter => {
            "Compatible endpoints provide text generation; sessions can expose a web-search tool to the model. Other tools and undeclared thinking levels are not executed."
        }
        NewSession => "New session",
        DefaultChatTitle => "New chat",
        StorageResetAction => "Delete data…",
        StorageResetTitle => "Delete storage data",
        StorageResetWarning => "Warning: deleting this data cannot be undone",
        StorageResetNo => "No",
        StorageResetYes => "Yes",
        StorageResetDone => "Storage data deleted; restart Ziel",
        StorageResetFailed => "Failed to delete storage data",
        NewWorkspace => "New workspace",
        Merge => "Merge worktree",
        Manage => "Session manager",
        CreateChatSession => "Create Chat session",
        CreateWorkspace => "Create workspace",
        CreateSession => "Create session",
        NewNode => "New node",
        CreateNode => "Create node",
        CreateNodeHint => "Create a node",
        NodeName => "Node name",
        NodeNameHint => "Required, for example editor core",
        NodeFolder => "Subfolder",
        NodeFolderHint => {
            "Relative to the workspace root, e.g. crates/core; use . for the root itself"
        }
        NodePrompt => "Node prompt",
        NodePromptHint => "Required; added to the context of every session in this node",
        NodeRepo => "Git repository node",
        NodeRepoHint => {
            "Enables worktrees, Diff and branches; plain nodes and Chat do not show them"
        }
        NodeTemplateTitle => "Templates (optional)",
        NodeTemplateHint => {
            "Choosing a template fills only the prompt; node name and folder stay yours"
        }
        NodeTemplateBuiltinHint => "Repo Node: built-in prompt for Git repository nodes",
        NodeTemplateName => "Template name",
        NodeTemplateNameHint => "For example code review",
        NodeTemplatePrompt => "Template prompt",
        NodeTemplatePromptHint => "Filled into the node prompt when the template is chosen",
        NodeTemplateAdd => "Add template",
        NodeTemplateAddTitle => "Custom templates",
        NodeTemplateDelete => "Delete template",
        NodeTemplateDuplicate => "A template with this name already exists",
        NodeTemplateRequired => "Template name and prompt are both required",
        NodeErrorMissingName => "Enter a node name",
        NodeErrorMissingFolder => "Enter a subfolder",
        NodeErrorMissingPrompt => "Enter a node prompt",
        NodeErrorFolderAbsolute => "The subfolder must be a relative path",
        NodeErrorFolderEscapes => "The subfolder cannot contain .. or leave the workspace",
        NodeErrorFolderBackslash => "Separate subfolders with /",
        NodeErrorDuplicate => "This workspace already has a node with that name",
        NodeErrorUnavailable => "Could not create the node",
        NodeCreated => "Node created",
        NodeLabel => "Node",
        NodeRepoTools => "Git repository node: worktrees, Diff and branches are enabled",
        ConfigTitle => "Edit configuration",
        ConfigHint => {
            "All settings are stored as hierarchical TOML. Desktop edits hot-reload when saved; the browser keeps them in this tab's sessionStorage."
        }
        ConfigStorage => "Storage",
        ConfigReload => "Reload",
        ConfigSave => "Save and apply",
        ConfigLoadExternal => "Load external file",
        ConfigKeepMine => "Keep my edits and save",
        ConfigConflict => "The stored configuration changed externally; your edits are unsaved.",
        ConfigSaved => "Configuration saved and applied",
        ConfigReloaded => "Configuration hot-reloaded",
        ConfigLoaded => "Configuration loaded from TOML",
        ConfigGenerated => "Configuration file created",
        ConfigMissing => "The configuration file is missing; saving recreates it",
        ConfigAiTitle => "AI configuration assistant",
        ConfigAiHint => {
            "Uses the active session's model. Sending shares the full TOML in the editor (including keys) with that provider. Review the result in the editor before saving."
        }
        ConfigAiRequest => "Requested change",
        ConfigAiRequestHint => "e.g. set the font size to 18 and add a search provider",
        ConfigAiModel => "Model",
        ConfigAiNoModel => {
            "The active session has no usable real model. Choose one in More → Models or the chat AI settings."
        }
        ConfigAiSend => "Ask AI",
        ConfigAiStop => "Stop",
        ConfigAiRunning => "AI is generating configuration…",
        ConfigAiOutput => "Raw AI output",
        ConfigAiApply => "Apply AI result",
        ConfigAiLoaded => "The AI result is in the editor; review it before saving",
        ConfigAiFailed => "AI configuration request failed",
        ConfigAiNeedRequest => "Enter a change request first",
        ConfigAiTooLarge => {
            "The configuration is too large for the AI assistant; edit it manually or trim scripts"
        }
        DiffRepoOnly => "The Diff view is available only for Git repository nodes",
        ApprovalTitle => "Command approval",
        ApprovalHint => {
            "The model asked to run a local shell command. Approval applies only to this command."
        }
        ApprovalCommand => "Command",
        ApprovalCwd => "Working directory",
        ApprovalAllow => "Allow once",
        ApprovalDeny => "Deny",
        ExportJsonl => "Copy session JSONL",
        ExportJsonlDone => "Session events copied to the clipboard",
        ExportJsonlFailed => "Could not export the session",
        ExportJsonlEmpty => "This branch has no events to export",
        Ownership => "In",
        Cancel => "Cancel",
        Close => "Close",
        SplitLeft => "Split left",
        SplitRight => "Split right",
        SplitUp => "Split up",
        SplitDown => "Split down",
        PickView => "Choose view",
        PickViewHint => "Choose what this pane shows",
        ViewDiff => "Diff",
        ViewConversation => "Chat",
        JumpLatestQuestion => "Jump to the start of the latest user message",
        JumpLatestAnswer => "Jump to the start of the latest AI reply",
        JumpConversationBottom => "Jump to the bottom of the conversation",
        FollowLatestOutput => "Follow latest output",
        QueuedMessages => "Queued Messages",
        QueueClearAll => "Clear All",
        QueueEdit => "Edit",
        QueueSaveEdit => "Save Edit",
        QueueSteer => "Steer",
        QueueSteerHint => {
            "Send this at the next completed tool batch, or after the reply if no tool runs."
        }
        QueueSendNow => "Send Now",
        QueueSendNowHint => {
            "Stop receiving and keep the partial reply, then send this message next."
        }
        QueuePaused => "Queue paused. Choose Send Now to resume.",
        QueueFull => "The queue reached its count or size limit. The draft was kept.",
        QueueEditInvalid => {
            "The message is empty or exceeds the queue size limit. Changes were not saved."
        }
        QueueInterrupted => "Reply interrupted",
        QueueInsteadOfSend => "Add to message queue",
        ReasoningInProgress => "Reasoning",
        ReasoningDetails => "Reasoning details",
        ReasoningHidden => "Reasoning hidden",
        ReasoningSource => "Shows only reasoning text or summaries returned by the provider.",
        ReasoningTruncated => "Only the beginning of this long reasoning trace is shown.",
        ViewTerminal => "Terminal",
        ViewFiles => "File tree",
        ViewUsage => "Usage",
        ViewBrowser => "Browser",
        #[cfg(any(target_os = "linux", target_arch = "wasm32"))]
        BrowserAddress => "Address",
        #[cfg(any(target_os = "linux", target_arch = "wasm32"))]
        BrowserInvalidAddress => "Enter a valid HTTP or HTTPS address without credentials.",
        #[cfg(target_os = "linux")]
        BrowserGo => "Go",
        #[cfg(target_os = "linux")]
        BrowserBack => "Back",
        #[cfg(target_os = "linux")]
        BrowserForward => "Forward",
        #[cfg(target_os = "linux")]
        BrowserReload => "Reload",
        #[cfg(target_os = "linux")]
        BrowserPage => "Web page. Press Escape to leave page focus.",
        #[cfg(target_os = "linux")]
        BrowserRendererFailed => "The browser stopped. Open the address again to restart it.",
        #[cfg(target_os = "linux")]
        BrowserNavigationBlocked => "The browser blocked an unsupported address.",
        #[cfg(target_os = "linux")]
        BrowserDisplayUnavailable => "The browser needs an X11 or XWayland display.",
        #[cfg(target_arch = "wasm32")]
        BrowserNewTab => "Open in new tab",
        #[cfg(target_arch = "wasm32")]
        BrowserOpenFailed => "The browser could not open a new tab.",
        #[cfg(target_arch = "wasm32")]
        BrowserWebFallback => "Ziel Web opens pages in a new browser tab.",
        #[cfg(not(target_arch = "wasm32"))]
        BrowserEngineUnavailable => "This build does not include the Servo browser engine.",
        PaneTooSmall => "Not enough space to split",
        ChooseFolder => "Choose folder…",
        FolderPickUnavailable => {
            "The browser cannot read local folder paths. Type one or use the desktop app."
        }
        FileTreeEmpty => "This workspace has no files to show.",
        FileTreeUnavailable => {
            "The browser cannot scan local workspace files; the file tree is desktop-only."
        }
        OpenFile => "Open",
        ViewMarkdown => "Markdown",
        ViewEditor => "Editor",
        EditorSave => "Save",
        EditorSaveHint => "Ctrl+S",
        EditorSaved => "File saved",
        EditorSaveFailed => "Could not save the file",
        EditorUnsaved => "Unsaved changes",
        TabPrompts => "Built-in AI prompts",
        TabSkills => "Skills",
        SkillsTitle => "Skills",
        SkillsHint => {
            "Built-in skills ship with the app. Local skills live in shared configuration and work on native and Web. Type /skills in the composer to pick one."
        }
        SkillsBuiltin => "Built-in skills",
        SkillsLocal => "Local skills",
        SkillsAdd => "Add local skill",
        SkillsName => "Name",
        SkillsSummary => "Summary",
        SkillsBody => "Body (Markdown)",
        SkillsRemove => "Remove",
        SkillsImport => "Import from file",
        SkillsImportEmpty => "The selected file has no usable Markdown/text content",
        SkillsImportDone => "Imported local skill",
        TabOrchestration => "Model orchestration",
        OrchestrationHint => {
            "The primary model answers first. If enabled, a second model receives the original question and up to 16 KiB of the answer for review. That excerpt can still contain sensitive material repeated by the primary model. No transcript, original attachments, or tools are passed. This makes an additional model call."
        }
        OrchestrationAsk => "Configure orchestration with AI",
        OrchestrationExample => {
            "Enable second-model review for this session, using the exact discovered model I specify: "
        }
        ReviewHeading => "Second-model review",
        ReviewFailed => "The review model did not finish",
        ReviewUnavailable => {
            "The reviewer is not in the discovered catalog for a configured endpoint. Select another reviewer or turn review off."
        }
        ConfigAskInProgress => {
            "A configuration request is already running. Finish or cancel it first."
        }
        ConfigProposalStale => {
            "The configuration or editor changed during generation. Your draft was not overwritten; ask again against the current configuration."
        }
        PromptEditorSettingsHint => {
            "Edit prompts in the main workspace. Changes are saved to configuration and used for future requests."
        }
        PromptEditorEdit => "Edit",
        PromptEditorResetDraft => "Load built-in default",
        PromptEditorResetHint => "Replace this draft with the built-in default. Save to apply it.",
        PromptEditorConflict => {
            "This prompt changed in configuration. Your draft is still here, but you must reload the current configuration before saving."
        }
        PromptEditorReload => "Discard draft and reload",
        PromptEditorSaved => "Prompt saved",
        PromptEditorSaveFailed => "Could not save the prompt",
        #[cfg(not(target_arch = "wasm32"))]
        EditorReadFailed => "Could not read this file",
        #[cfg(not(target_arch = "wasm32"))]
        EditorTooLarge => "The file is too large for the editor",
        #[cfg(not(target_arch = "wasm32"))]
        EditorBinary => "This is not a UTF-8 text file",
        EditorUnavailable => "This file cannot be opened locally",
        MarkdownReadFailed => "Could not read the Markdown file",
        #[cfg(not(target_arch = "wasm32"))]
        MarkdownTooLarge => "The Markdown file exceeds 512 KiB and was not opened",
        ShortcutHelp => "Keyboard shortcuts",
        ShortcutRebind => "Change",
        ShortcutReset => "Reset shortcuts",
        ShortcutPress => "Press the new key combination, Esc to cancel",
        ShortcutConflict => "That combination is already bound",
        ShortcutToggleSidebar => "Toggle sidebar",
        ShortcutOpenMore => "Open More",
        ShortcutNewSession => "New session",
        ShortcutNewWorkspace => "New workspace",
        ShortcutClosePane => "Close focused pane",
        ShortcutSplitRight => "Split right",
        ShortcutSplitDown => "Split down",
        ShortcutOpenTerminal => "Open terminal in a split pane",
        ShortcutOpenFiles => "Open file tree in a split pane",
        ShortcutOpenDiff => "Open Diff in a split pane",
        ShortcutOpenUsage => "Open Usage in a split pane",
        ShortcutFocusComposer => "Focus the message box",
        ShortcutHelpAction => "Show this shortcut list",
        DismissSavedImage => "Dismiss saved-image notice",
        MathRenderFailed => "Could not render this formula",
        StreamingCode => "Generating code…",
        StreamingMermaid => "Generating Mermaid diagram…",
        StreamingMath => "Generating formula…",
        TabCode => "Code",
        TabFileTree => "File tree",
        TabEditor => "Editor",
        TabWeb => "Web",
        WebProvidersTitle => "Web search and fetch providers",
        WebProvidersHint => {
            "Each provider is driven by an editable Rhai adapter: the script builds the request and parses the response while Ziel performs the network call. ctx contains query/url/count/endpoint/api_key. Browser endpoints must allow CORS. When a session enables Web search, the model receives a web_search tool and calls the first search provider that has a key when it needs external facts."
        }
        WebSearchTitle => "Search providers",
        WebFetchTitle => "Fetch providers",
        WebAddProvider => "Add provider",
        WebDelete => "Delete",
        WebOpenScript => "Edit Rhai adapter",
        WebEndpoint => "Endpoint",
        WebApiSecret => "API key",
        WebAdapterGuide => "Adapter authoring guide",
        AdapterDocs => "Adapter docs",
        AdapterDocsHint => "Host functions, ctx/response fields and configuration",
        AdapterCrudHint => {
            "Each provider is a Rhai adapter you can create, edit or delete; saving validates it and keeps your edits on failure."
        }
        WebTest => "Test",
        WebTestUrl => "Test fetch URL",
        WebTestUrlHint => {
            "The Test button fetches this page. A fetch provider's endpoint field is the API address, not the target page. Browser tests need this page to allow CORS."
        }
        WebTestUrlMissing => "Enter a test fetch URL first",
        WebTestEmpty => {
            "The request succeeded but returned no results; check the test URL or adapter"
        }
        WebTestRunning => "Requesting…",
        WebTestDone => "Results",
        WebTestFailed => "Test failed",
        TabVoice => "Voice",
        VoiceProvidersTitle => "Speech input providers",
        VoiceProvidersHint => {
            "Each provider is driven by an editable Rhai adapter: the script builds the upload and parses the transcript while Ziel owns recording and networking. Native records WAV through parec/arecord/pw-record; browsers use MediaRecorder (usually WebM/Opus). Use ctx.mime/ctx.format instead of assuming WAV. Recognized text is inserted into the composer and never sent automatically."
        }
        TabImages => "Images",
        ImageProvidersTitle => "Image recognition providers",
        ImageProvidersHint => {
            "The model is tried first. If it cannot accept images, Ziel transcribes them with the active provider. Each provider is driven by a Rhai script; the built-in adapter targets OpenAI-compatible base/key/model endpoints."
        }
        TabDocs => "Documents",
        TabMcp => "MCP",
        McpTitle => "Model Context Protocol servers",
        McpHint => {
            "stdio servers are desktop-only. For a local MCP server, run it over HTTP and enter its URL (for example http://127.0.0.1:3000/mcp). The browser connects to it directly, not through the page server, but the endpoint must allow CORS; an HTTPS page may also be subject to mixed-content rules for http://localhost."
        }
        McpAdd => "Add MCP server",
        McpEnabled => "Enabled",
        McpName => "Name",
        McpCommand => "Command (stdio)",
        McpArgs => "Arguments (one per line)",
        McpUrl => "HTTP endpoint",
        McpBearer => "Bearer token",
        McpReadOnly => "Read-only server (Plan/Accept edits may call it)",
        McpStdioWasm => {
            "The browser cannot start a local stdio process; run that MCP server over HTTP on the local machine and enter its URL. The browser connects directly, not through the page server."
        }
        McpRemove => "Remove",
        DocProvidersTitle => "Document parsing providers",
        DocProvidersHint => {
            "Documents go to the provider's own file parser first. If that is unavailable or rejected, Ziel extracts locally, renders PDF pages for vision when there is no text layer, and only then uses the matching custom Rhai parser below."
        }
        ActiveProvider => "Active",
        ProviderName => "Name",
        ProviderModel => "Model",
        DocExtensions => "File extensions",
        AdapterProviderMissing => "This adapter's provider no longer exists",
        ScriptSaved => "Adapter script saved",
        ScriptInvalid => "Adapter script validation failed",
        #[cfg(not(target_arch = "wasm32"))]
        KeyringUnavailable => {
            "The system keyring is unavailable; API keys are kept only in process memory for this run and must be re-entered after restart. Unlock GNOME Keyring/KWallet and retry."
        }
        WasmSecretsHint => {
            "Settings and history are kept only for this tab. API keys live only in this page's memory and must be re-entered after reload or close; they are never written to config or persistent browser storage. The browser connects directly to the endpoints you enter (including localhost); each endpoint must allow CORS from this page."
        }
        JsWasmOnly => {
            "Native builds contain no JS engine; eval_js is only available in the wasm build."
        }
        JsWasmAvailable => "The wasm build can run online parser scripts through eval_js.",
        VoiceLanguage => "Language",
        VoiceLanguageHint => {
            "For example zh or en; empty means auto-detect. Adapters read ctx.language."
        }
        VoiceLanguageAuto => "Auto",
        VoiceAddProvider => "Add speech provider",
        VoiceAdapterGuide => "Speech adapter authoring guide",
        ImageAdapterGuide => "Image adapter authoring guide",
        DocAdapterGuide => "Document adapter authoring guide",
        VoiceActive => "Active",
        VoiceTest => "Test",
        VoiceTestRunning => "Sending test audio…",
        VoiceTestDone => "Characters",
        VoiceTestEmpty => {
            "The request succeeded but the silent sample produced no text; check the endpoint and parser, then verify with the microphone"
        }
        VoiceTestFailed => "Speech test failed",
        VoiceTestHint => {
            "Test sends a one-second silent WAV to validate the endpoint, key, CORS and parser. Use the composer microphone for real recognition."
        }
        VoiceMicIdle => "Voice input",
        VoiceMicStarting => "Requesting microphone…",
        VoiceMicRecording => "Stop and transcribe",
        VoiceMicStopping => "Finishing recording…",
        VoiceMicTranscribing => "Transcribing…",
        VoiceMicStart => "Recording; click the microphone again to stop and transcribe",
        VoiceMicCancel => "Voice input cancelled",
        VoiceMicNoProvider => {
            "No speech provider is configured; add one or enter a key in More → Voice"
        }
        VoiceMicEmpty => "No speech was recognized; try again",
        VoiceMicTooLong => "Recording hit the two-minute limit; transcribing",
        VoiceMicDone => "Speech inserted into the composer",
        VoiceMicFailed => "Speech transcription failed",
        VoiceMissingEndpoint => "Enter the speech service endpoint in More → Voice.",
        VoiceCredentialRequired => "The speech service needs an API key. Enter it in More → Voice.",
        VoiceAuthFailed => {
            "The speech service rejected authentication. Check the API key and permissions in More → Voice."
        }
        VoiceRateLimited => {
            "The speech service rate or quota limit was reached. Try again later or check the service quota."
        }
        VoiceHttpFailed => {
            "The speech service did not accept the request. Check the endpoint and service status."
        }
        VoiceNetworkFailed => "Could not reach the speech service. Check the network and endpoint.",
        VoiceRequestInvalid => {
            "Could not build the speech request. Check the endpoint and Rhai adapter."
        }
        VoiceResponseInvalid => {
            "Could not parse the speech response. Check the Rhai adapter and the service response format."
        }
        VoiceInterrupted => "Recording or transcription was interrupted",
        ConfigWebSearch => "Web search",
        ConfigWebSearchHint => {
            "Expose a web_search tool to the model (the model must support tool calls); it calls a provider from More → Web when it needs external facts"
        }
        ConfigWorkspaceToolsHint => {
            "Plan: read-only file tools; Accept edits: file writes; Auto/Full control: also native shell (not sandboxed; inherits app permissions)"
        }
        ConfigWorkspaceToolsUnavailable => {
            "The browser build has no local shell or file tools; use the desktop app."
        }
        ConfigOn => "On",
        ConfigOff => "Off",
        EditorWrapTitle => "Long lines",
        EditorWrapHint => {
            "Soft wrap folds long lines at the editor width without numbering continuations; Prefer line keeps each logical line intact and scrolls horizontally."
        }
        EditorWrapSoft => "Soft wrap",
        EditorWrapPreferLine => "Prefer line",
        FileTreeExpandAll => "Expand all",
        FileTreeCollapseAll => "Collapse all",
        FileTreeDefaultTitle => "Default expansion",
        FileTreeDefaultHint => {
            "Newly opened trees start in this state; the toolbar buttons only change the current tree."
        }
        FileTreeDefaultExpanded => "Expand all",
        FileTreeDefaultCollapsed => "Collapse all",
        CodeThemeTitle => "Code block theme",
        CodeThemeHint => {
            "Independent of the app theme; controls code colors, background and border."
        }
        CodePreview => "Preview",
        CodePresetCustom => "Custom",
        CodeColorBackground => "Background",
        CodeColorBorder => "Border",
        CodeColorSelection => "Selection",
        CodeColorText => "Text",
        CodeColorKeyword => "Keyword",
        CodeColorFunction => "Function",
        CodeColorType => "Type",
        CodeColorVariable => "Variable",
        CodeColorString => "String",
        CodeColorNumber => "Number",
        CodeColorComment => "Comment",
        CodeColorOperator => "Operator",
        CodeColorDecorator => "Decorator / attribute",
        CopyCode => "Copy code",
        CodeCopied => "Copied",
        CodeHighlightLexical => {
            "Code blocks use the built-in lexer (Rust / Python / Bash); no language server is started."
        }
        TerminalMenuPaste => "Paste",
        TerminalMenuSettings => "Terminal connection…",
        TerminalSettingsTitle => "Terminal connection",
        #[cfg(not(target_arch = "wasm32"))]
        TerminalSettingsLocal => "Local terminal",
        #[cfg(not(target_arch = "wasm32"))]
        TerminalSettingsRemote => "Remote wss gateway",
        TerminalSettingsHint => "Right-click this terminal tab again to change the connection.",
        #[cfg(target_arch = "wasm32")]
        TerminalSettingsWasmOnly => "The Web build can only connect to a remote gateway.",
        TerminalGatewayUrl => "Gateway URL",
        TerminalGatewayProtocol => "Protocol",
        TerminalGatewayToken => "Auth token (optional, not saved)",
        TerminalGatewayTokenHint => {
            "Used by ttyd-style handshakes; re-enter it after restarting the app."
        }
        TerminalGatewaySecurity => {
            "This gateway can run commands on its host. Only connect to trusted endpoints; non-loopback hosts require wss://."
        }
        TerminalGatewayApply => "Connect",
        TerminalGatewayCancel => "Cancel",
        TerminalGatewayEmpty => "Enter a gateway URL",
        TerminalGatewayInvalid => "Invalid gateway URL",
        TerminalGatewayInsecure => "Non-loopback gateways must use wss://",
        TerminalGatewayCredentials => "The gateway URL must not contain credentials",
        #[cfg(target_arch = "wasm32")]
        TerminalWasmHint => {
            "The Web build needs a remote terminal gateway; configure it from this pane's right-click menu."
        }
        MermaidRendering => "Rendering Mermaid diagram…",
        MermaidParseFailed => "Could not parse the Mermaid source: ",
        #[cfg(not(target_arch = "wasm32"))]
        MermaidSvgFailed => "Could not parse the generated SVG: ",
        #[cfg(not(target_arch = "wasm32"))]
        MermaidImageAllocFailed => "Could not allocate the Mermaid image",
        #[cfg(target_arch = "wasm32")]
        MermaidBrowserUnavailable => "The browser window is unavailable",
        #[cfg(target_arch = "wasm32")]
        MermaidImageFailed => "Could not load the Mermaid SVG in the browser",
        #[cfg(target_arch = "wasm32")]
        MermaidCanvasFailed => "The browser does not support a 2D canvas",
        #[cfg(target_arch = "wasm32")]
        MermaidCanvasReadFailed => "Could not read the Mermaid pixels",
        MermaidInterrupted => "Mermaid rendering was interrupted",
        #[cfg(not(target_arch = "wasm32"))]
        FolderPickerFailed => "Could not open the folder picker",
        AttachmentPickerTitle => "Choose text files to attach",
        AttachmentAdd => "Add attachment",
        AttachmentAddDemo => "Add attachment (the demo model does not read it)",
        AttachmentPickFailed => "Could not open the file picker",
        #[cfg(target_arch = "wasm32")]
        AttachmentUnavailable => "This environment cannot read the selected file",
        AttachmentRemove => "Remove attachment",
        AttachmentTruncated => "Content truncated to 512 KiB",
        AttachmentDemoIgnored => "The demo model does not read attachment contents",
        AttachmentSummary => "Attachments",
        AttachmentTooMany => "Too many attachments",
        AttachmentTooLarge => "File too large, not attached",
        AttachmentEmpty => "Empty file, not attached",
        #[cfg(not(target_arch = "wasm32"))]
        AttachmentReadFailed => "Could not read the attachment",
        ReplyNoticeImageUnsupported => {
            "The model does not accept images; switched to the image provider"
        }
        ReplyNoticeImageFallback => "The image was transcribed by the provider",
        ReplyNoticeImageFailed => "Image transcription failed",
        ReplyNoticeImageMissing => "No image provider is configured",
        ReplyNoticeDocNativeFailed => {
            "The model could not parse the document; used a fallback parser"
        }
        ReplyNoticeDocFallback => "The document was parsed by the provider",
        ReplyNoticeDocFailed => "Document parsing failed",
        ReplyNoticeDocMissing => "No parser is available for this file",
        ReplyNoticeDocUploadFailed => "The model's file upload failed; using the local fallback",
        ReplyNoticePdfRendered => {
            "The PDF has no text layer; pages were rendered for image recognition"
        }
        ReplyNoticePdfRenderFailed => {
            "Could not render the PDF pages; using the document parser fallback"
        }
        ReplyNoticeLocalExtraction => "Local document extraction failed",
        ReplyNoticeLegacy => {
            "Legacy Office file extracted in compatibility mode; complex layout may be lost"
        }
        ReplyNoticeUnsupported => "This file format has no built-in parser",
        ReplyFailed => "Request failed; reply incomplete",
        Regenerate => "Regenerate from the original question",
        Regenerating => "Regenerating; the original reply will be kept",
        RegenerateRealModel => "Select a real model for this session before regenerating.",
        RegenerateBusy => {
            "Finish this branch’s request or clear its queued messages before regenerating."
        }
        RegenerateMissingQuestion => "The original question is empty and cannot be regenerated.",
        RegenerateMissingAttachments => {
            "History does not keep the original attachments. Reattach them in the composer and send the original question again."
        }
        RegenerateTargetChanged => "The original turn changed; the new reply did not overwrite it.",
        RegenerationInterrupted => "Regeneration interrupted; the original reply was kept",
        ReplyAlternative => "Alternative reply",
        RegenerateEmptyReply => "The model returned no reply text. The original reply was kept.",
        RegeneratedInBackground => " finished regenerating in the background",
        RequestFailed => "Request failed",
        ReplyNotSaved => "Reply not saved",
        TabDesktop => "Desktop",
        DesktopTitle => "Desktop control (agent-desktop)",
        DesktopHint => {
            "Let the model read and operate desktop apps through the local agent-desktop CLI. When disabled, the model never receives the tool."
        }
        DesktopWarning => {
            "When enabled, the model can read window contents and screenshots and click, type, launch or close apps. This may include private data; enable it only for sessions you trust."
        }
        #[cfg(not(target_arch = "wasm32"))]
        DesktopEnable => "Allow the model to use the desktop tool",
        #[cfg(not(target_arch = "wasm32"))]
        DesktopExecutable => "Executable",
        #[cfg(not(target_arch = "wasm32"))]
        DesktopExecutableHint => "Leave empty to find agent-desktop on PATH",
        #[cfg(not(target_arch = "wasm32"))]
        DesktopFound => "agent-desktop found",
        #[cfg(not(target_arch = "wasm32"))]
        DesktopNotFound => "agent-desktop not found; install it or set the executable path.",
        #[cfg(target_arch = "wasm32")]
        DesktopUnavailable => {
            "The browser build cannot start local processes; the desktop tool is available only in the native app."
        }
        A11ySearch => "Search sessions",
        A11yComposer => "Message input",
        A11yQuestion => "User question",
        A11yAnswer => "AI answer",
        A11yCodeBlock => "Code block",
        A11yGenerating => "Generating reply",
        A11yShowSidebar => "Show sidebar",
        #[cfg(target_arch = "wasm32")]
        A11yPaneTree => "Panes and tabs",
        #[cfg(target_arch = "wasm32")]
        A11yPane => "Pane",
    }
}
