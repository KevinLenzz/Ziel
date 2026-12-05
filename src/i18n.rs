//! UI string dictionary and language selection.
//!
//! Strings live here (not inline) so a new language is one extra column and every
//! surface that calls [`t`] follows it. Surfaces are migrated incrementally.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Lang {
    #[default]
    Zh,
    En,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    More,
    BackToChat,
    TabMemory,
    TabModels,
    TabArchive,
    TabShortcuts,
    TabConfig,
    ArchiveTitle,
    ArchiveHint,
    ArchiveWorkspaces,
    ArchiveNodes,
    ArchiveSessions,
    ArchiveRestore,
    ArchiveRestoreAll,
    ArchiveDelete,
    ArchiveDeleteWorkspaceTitle,
    ArchiveDeleteNodeTitle,
    ArchiveDeleteSessionTitle,
    ArchiveDeleteWarning,
    ArchiveDeleteWorktreeNote,
    ArchiveDeleteConfirm,
    ArchiveLastSession,
    DeleteIncomplete,
    ArchiveEmpty,
    ArchiveWorkspaceArchived,
    ArchiveSessionDone,
    ArchiveWorkspaceDone,
    ArchiveNodeDone,
    Language,
    Theme,
    ThemeToggleTitle,
    ThemeToggleHint,
    ThemeLight,
    ThemeDark,
    FontSize,
    FontSizeSmall,
    FontSizeStandard,
    FontSizeLarge,
    FontSizeExtraLarge,
    DefaultModel,
    LocalDemoNoModel,
    ModelsNotDiscovered,
    ModelsCached,
    SelectedModelUnavailable,
    ModelBaseUrl,
    ModelEndpointDuplicate,
    NativeSettingsStorage,
    SettingsNotSaved,
    Providers,
    ProvidersHelp,
    Provider,

    ConnectOrUpdate,
    Remove,
    AddProvider,
    WasmCors,
    ModelsFooter,
    NewSession,
    NewWorkspace,
    Merge,
    Manage,
    CreateChatSession,
    CreateWorkspace,
    CreateSession,
    NewNode,
    CreateNode,
    CreateNodeHint,
    NodeName,
    NodeNameHint,
    NodeFolder,
    NodeFolderHint,
    NodePrompt,
    NodePromptHint,
    NodeRepo,
    NodeRepoHint,
    NodeTemplateTitle,
    NodeTemplateHint,
    NodeTemplateBuiltinHint,
    NodeTemplateName,
    NodeTemplateNameHint,
    NodeTemplatePrompt,
    NodeTemplatePromptHint,
    NodeTemplateAdd,
    NodeTemplateAddTitle,
    NodeTemplateDelete,
    NodeTemplateDuplicate,
    NodeTemplateRequired,
    NodeErrorMissingName,
    NodeErrorMissingFolder,
    NodeErrorMissingPrompt,
    NodeErrorFolderAbsolute,
    NodeErrorFolderEscapes,
    NodeErrorFolderBackslash,
    NodeErrorDuplicate,
    NodeErrorUnavailable,
    NodeCreated,
    NodeLabel,
    NodeRepoTools,
    DiffRepoOnly,
    ConfigTitle,
    ConfigHint,
    ConfigStorage,
    ConfigReload,
    ConfigSave,
    ConfigLoadExternal,
    ConfigKeepMine,
    ConfigConflict,
    ConfigSaved,
    ConfigReloaded,
    ConfigLoaded,
    ConfigGenerated,
    ConfigMissing,
    ConfigAiTitle,
    ConfigAiHint,
    ConfigAiRequest,
    ConfigAiRequestHint,
    ConfigAiModel,
    ConfigAiNoModel,
    ConfigAiSend,
    ConfigAiStop,
    ConfigAiRunning,
    ConfigAiOutput,
    ConfigAiApply,
    ConfigAiLoaded,
    ConfigAiFailed,
    ConfigAiNeedRequest,
    ConfigAiTooLarge,
    Ownership,
    Cancel,
    Close,
    SplitLeft,
    SplitRight,
    SplitUp,
    SplitDown,
    PickView,
    PickViewHint,
    ViewDiff,
    ViewConversation,
    JumpLatestQuestion,
    JumpLatestAnswer,
    JumpConversationBottom,
    FollowLatestOutput,
    ReasoningInProgress,
    ReasoningDetails,
    ReasoningHidden,
    ReasoningSource,
    ReasoningTruncated,
    QueuedMessages,
    QueueClearAll,
    QueueEdit,
    QueueSaveEdit,
    QueueSteer,
    QueueSteerHint,
    QueueSendNow,
    QueueSendNowHint,
    QueuePaused,
    QueueFull,
    QueueEditInvalid,
    QueueInterrupted,
    QueueInsteadOfSend,
    ViewTerminal,
    ViewFiles,
    ViewUsage,
    PaneTooSmall,
    ChooseFolder,
    FolderPickUnavailable,
    FileTreeEmpty,
    FileTreeUnavailable,
    FileTreeExpandAll,
    FileTreeCollapseAll,
    FileTreeDefaultTitle,
    FileTreeDefaultHint,
    FileTreeDefaultExpanded,
    FileTreeDefaultCollapsed,
    OpenFile,
    ViewMarkdown,
    ViewEditor,
    EditorSave,
    EditorSaveHint,
    EditorSaved,
    EditorSaveFailed,
    EditorUnsaved,
    #[cfg(not(target_arch = "wasm32"))]
    EditorReadFailed,
    #[cfg(not(target_arch = "wasm32"))]
    EditorTooLarge,
    #[cfg(not(target_arch = "wasm32"))]
    EditorBinary,
    EditorUnavailable,
    TabPrompts,
    TabOrchestration,
    OrchestrationHint,
    OrchestrationAsk,
    OrchestrationExample,
    ReviewHeading,
    ReviewFailed,
    ReviewUnavailable,
    ConfigAskInProgress,
    ConfigProposalStale,
    PromptEditorSettingsHint,
    PromptEditorEdit,
    PromptEditorResetDraft,
    PromptEditorResetHint,
    PromptEditorConflict,
    PromptEditorReload,
    PromptEditorSaved,
    PromptEditorSaveFailed,
    WebProvidersTitle,
    WebProvidersHint,
    WebSearchTitle,
    WebFetchTitle,
    WebAddProvider,
    WebDelete,
    WebOpenScript,
    WebEndpoint,
    WebApiSecret,

    WebAdapterGuide,
    AdapterDocs,
    AdapterDocsHint,
    AdapterCrudHint,
    WebTest,
    WebTestRunning,
    WebTestDone,
    WebTestFailed,
    WebTestEmpty,
    WebTestUrl,
    WebTestUrlHint,
    WebTestUrlMissing,
    TabVoice,
    VoiceProvidersTitle,
    VoiceProvidersHint,
    TabImages,
    ImageProvidersTitle,
    ImageProvidersHint,
    TabDocs,
    DocProvidersTitle,
    DocProvidersHint,
    ActiveProvider,
    ProviderName,
    ProviderModel,
    DocExtensions,
    AdapterProviderMissing,
    ScriptSaved,
    ScriptInvalid,
    WasmSecretsHint,
    JsWasmOnly,
    JsWasmAvailable,
    VoiceLanguage,
    VoiceLanguageHint,
    VoiceLanguageAuto,
    VoiceAddProvider,

    VoiceAdapterGuide,
    ImageAdapterGuide,
    DocAdapterGuide,
    VoiceActive,
    VoiceTest,
    VoiceTestRunning,
    VoiceTestDone,
    VoiceTestEmpty,
    VoiceTestFailed,
    VoiceTestHint,
    VoiceMicIdle,
    VoiceMicStarting,
    VoiceMicRecording,
    VoiceMicStopping,
    VoiceMicTranscribing,
    VoiceMicStart,
    VoiceMicCancel,
    VoiceMicNoProvider,
    VoiceMicEmpty,
    VoiceMicTooLong,
    VoiceMicDone,
    VoiceMicFailed,
    VoiceMissingEndpoint,
    VoiceCredentialRequired,
    VoiceAuthFailed,
    VoiceRateLimited,
    VoiceHttpFailed,
    VoiceNetworkFailed,
    VoiceRequestInvalid,
    VoiceResponseInvalid,
    VoiceInterrupted,
    ConfigWebSearch,
    ConfigWebSearchHint,
    ConfigWorkspaceToolsHint,
    ConfigWorkspaceToolsUnavailable,
    ConfigOn,
    ConfigOff,
    MarkdownReadFailed,
    #[cfg(not(target_arch = "wasm32"))]
    MarkdownTooLarge,
    ShortcutHelp,
    ShortcutRebind,
    ShortcutReset,
    ShortcutPress,
    ShortcutConflict,
    ShortcutToggleSidebar,
    ShortcutOpenMore,
    ShortcutNewSession,
    ShortcutNewWorkspace,
    ShortcutClosePane,
    ShortcutSplitRight,
    ShortcutSplitDown,
    ShortcutOpenTerminal,
    ShortcutOpenFiles,
    ShortcutOpenDiff,
    ShortcutOpenUsage,
    ShortcutFocusComposer,
    ShortcutHelpAction,
    DismissSavedImage,
    MathRenderFailed,
    StreamingCode,
    StreamingMermaid,
    StreamingMath,
    TabCode,
    TabEditor,
    TabWeb,
    EditorWrapTitle,
    EditorWrapHint,
    EditorWrapSoft,
    EditorWrapPreferLine,
    TabFileTree,
    CodeThemeTitle,
    CodeThemeHint,
    CodePreview,
    CodePresetCustom,
    CodeColorBackground,
    CodeColorBorder,
    CodeColorSelection,
    CodeColorText,
    CodeColorKeyword,
    CodeColorFunction,
    CodeColorType,
    CodeColorVariable,
    CodeColorString,
    CodeColorNumber,
    CodeColorComment,
    CodeColorOperator,
    CodeColorDecorator,
    CopyCode,
    CodeCopied,
    CodeHighlightLexical,
    TerminalMenuPaste,
    TerminalMenuSettings,
    TerminalSettingsTitle,
    #[cfg(not(target_arch = "wasm32"))]
    TerminalSettingsLocal,
    #[cfg(not(target_arch = "wasm32"))]
    TerminalSettingsRemote,
    TerminalSettingsHint,
    #[cfg(target_arch = "wasm32")]
    TerminalSettingsWasmOnly,
    TerminalGatewayUrl,
    TerminalGatewayProtocol,
    TerminalGatewayToken,
    TerminalGatewayTokenHint,
    TerminalGatewaySecurity,
    TerminalGatewayApply,
    TerminalGatewayCancel,
    TerminalGatewayEmpty,
    TerminalGatewayInvalid,
    TerminalGatewayInsecure,
    TerminalGatewayCredentials,
    #[cfg(target_arch = "wasm32")]
    TerminalWasmHint,
    MermaidRendering,
    MermaidParseFailed,
    #[cfg(not(target_arch = "wasm32"))]
    MermaidSvgFailed,
    #[cfg(not(target_arch = "wasm32"))]
    MermaidImageAllocFailed,
    #[cfg(target_arch = "wasm32")]
    MermaidBrowserUnavailable,
    #[cfg(target_arch = "wasm32")]
    MermaidImageFailed,
    #[cfg(target_arch = "wasm32")]
    MermaidCanvasFailed,
    #[cfg(target_arch = "wasm32")]
    MermaidCanvasReadFailed,
    MermaidInterrupted,
    #[cfg(not(target_arch = "wasm32"))]
    FolderPickerFailed,
    AttachmentPickerTitle,
    AttachmentPickFailed,
    AttachmentAdd,
    AttachmentAddDemo,
    #[cfg(target_arch = "wasm32")]
    AttachmentUnavailable,
    AttachmentRemove,
    AttachmentTruncated,
    AttachmentDemoIgnored,
    AttachmentSummary,
    AttachmentTooMany,
    AttachmentTooLarge,
    AttachmentEmpty,
    #[cfg(not(target_arch = "wasm32"))]
    AttachmentReadFailed,
    ReplyNoticeImageUnsupported,
    ReplyNoticeImageFallback,
    ReplyNoticeImageFailed,
    ReplyNoticeImageMissing,
    ReplyNoticeDocNativeFailed,
    ReplyNoticeDocFallback,
    ReplyNoticeDocFailed,
    ReplyNoticeDocMissing,
    ReplyNoticeDocUploadFailed,
    ReplyNoticePdfRendered,
    ReplyNoticePdfRenderFailed,
    ReplyNoticeLocalExtraction,
    ReplyNoticeLegacy,
    ReplyNoticeUnsupported,
    ReplyFailed,
    Regenerate,
    Regenerating,
    RegenerateRealModel,
    RegenerateBusy,
    RegenerateMissingQuestion,
    RegenerateMissingAttachments,
    RegenerateTargetChanged,
    RegenerationInterrupted,
    ReplyAlternative,
    RegenerateEmptyReply,
    RegeneratedInBackground,
    RequestFailed,
    ReplyNotSaved,
    TabDesktop,
    DesktopTitle,
    DesktopHint,
    DesktopWarning,
    #[cfg(not(target_arch = "wasm32"))]
    DesktopEnable,
    #[cfg(not(target_arch = "wasm32"))]
    DesktopExecutable,
    #[cfg(not(target_arch = "wasm32"))]
    DesktopExecutableHint,
    #[cfg(not(target_arch = "wasm32"))]
    DesktopFound,
    #[cfg(not(target_arch = "wasm32"))]
    DesktopNotFound,
    #[cfg(target_arch = "wasm32")]
    DesktopUnavailable,
    A11ySearch,
    A11yComposer,
    A11yQuestion,
    A11yAnswer,
    A11yCodeBlock,
    A11yGenerating,
    A11yShowSidebar,
    #[cfg(target_arch = "wasm32")]
    A11yPaneTree,
    #[cfg(target_arch = "wasm32")]
    A11yPane,
}

pub(crate) fn t(lang: Lang, key: Key) -> &'static str {
    use Key::*;
    use Lang::{En, Zh};
    match (key, lang) {
        (More, Zh) => "更多",
        (More, En) => "More",
        (BackToChat, Zh) => "返回主对话",
        (BackToChat, En) => "Back to chat",
        (TabMemory, Zh) => "记忆",
        (TabMemory, En) => "Memory",
        (TabModels, Zh) => "模型",
        (TabModels, En) => "Models",
        (TabArchive, Zh) => "归档",
        (TabArchive, En) => "Archive",
        (ArchiveTitle, Zh) => "归档管理",
        (ArchiveTitle, En) => "Archive management",
        (ArchiveHint, Zh) => {
            "归档的会话、节点和工作区保留历史与文件，恢复后回到侧边栏；永远删除会移除全部对话记录。"
        }
        (ArchiveHint, En) => {
            "Archived sessions, nodes and workspaces keep their history and files and return to the sidebar when restored; deleting forever removes every transcript."
        }
        (ArchiveWorkspaces, Zh) => "已归档工作区",
        (ArchiveWorkspaces, En) => "Archived workspaces",
        (ArchiveNodes, Zh) => "已归档节点",
        (ArchiveNodes, En) => "Archived nodes",
        (ArchiveSessions, Zh) => "已归档会话",
        (ArchiveSessions, En) => "Archived sessions",
        (ArchiveRestore, Zh) => "恢复",
        (ArchiveRestore, En) => "Restore",
        (ArchiveRestoreAll, Zh) => "全部恢复",
        (ArchiveRestoreAll, En) => "Restore all",
        (ArchiveDelete, Zh) => "永远删除",
        (ArchiveDelete, En) => "Delete forever",
        (ArchiveDeleteWorkspaceTitle, Zh) => "永远删除工作区",
        (ArchiveDeleteWorkspaceTitle, En) => "Delete workspace forever",
        (ArchiveDeleteNodeTitle, Zh) => "永远删除节点",
        (ArchiveDeleteNodeTitle, En) => "Delete node forever",
        (ArchiveDeleteSessionTitle, Zh) => "永远删除会话",
        (ArchiveDeleteSessionTitle, En) => "Delete session forever",
        (ArchiveDeleteWarning, Zh) => "此操作会删除全部对话记录，无法撤销。",
        (ArchiveDeleteWarning, En) => {
            "This permanently deletes every transcript and cannot be undone."
        }
        (ArchiveDeleteWorktreeNote, Zh) => "Git worktree 文件仍保留在磁盘上。",
        (ArchiveDeleteWorktreeNote, En) => "Git worktree files remain on disk.",
        (ArchiveDeleteConfirm, Zh) => "确认永远删除",
        (ArchiveDeleteConfirm, En) => "Delete forever",
        (ArchiveLastSession, Zh) => "至少要保留一个会话；请先新建会话再删除",
        (ArchiveLastSession, En) => {
            "Keep at least one session; create a new one before deleting this"
        }
        (DeleteIncomplete, Zh) => "会话已移除，但部分对话记录未能删除：",
        (DeleteIncomplete, En) => {
            "Sessions were removed, but some transcript data could not be deleted: "
        }
        (ArchiveEmpty, Zh) => "暂无归档",
        (ArchiveEmpty, En) => "Nothing is archived",
        (ArchiveWorkspaceArchived, Zh) => "所在工作区已归档",
        (ArchiveWorkspaceArchived, En) => "Its workspace is archived",
        (ArchiveSessionDone, Zh) => "对话已归档",
        (ArchiveSessionDone, En) => "Session archived",
        (ArchiveWorkspaceDone, Zh) => "工作区已归档",
        (ArchiveWorkspaceDone, En) => "Workspace archived",
        (ArchiveNodeDone, Zh) => "节点已归档",
        (ArchiveNodeDone, En) => "Node archived",
        (TabShortcuts, Zh) => "快捷键",
        (TabShortcuts, En) => "Shortcuts",
        (TabConfig, Zh) => "配置文件",
        (TabConfig, En) => "Config",
        (Language, Zh) => "语言",
        (Language, En) => "Language",
        (Theme, Zh) => "主题",
        (Theme, En) => "Theme",
        (ThemeToggleTitle, Zh) => "侧边栏切换主题",
        (ThemeToggleTitle, En) => "Sidebar toggle themes",
        (ThemeToggleHint, Zh) => {
            "侧边栏底部的浅色／深色按钮会在下面两套主题之间切换；当前主题由上方卡片选择。"
        }
        (ThemeToggleHint, En) => {
            "The light/dark button below the sidebar switches between these two themes; the cards above choose the active theme."
        }
        (ThemeLight, Zh) => "浅色主题",
        (ThemeLight, En) => "Light theme",
        (ThemeDark, Zh) => "深色主题",
        (ThemeDark, En) => "Dark theme",
        (FontSize, Zh) => "界面字号",
        (FontSize, En) => "UI font size",
        (FontSizeSmall, Zh) => "小",
        (FontSizeSmall, En) => "Small",
        (FontSizeStandard, Zh) => "标准",
        (FontSizeStandard, En) => "Standard",
        (FontSizeLarge, Zh) => "大",
        (FontSizeLarge, En) => "Large",
        (FontSizeExtraLarge, Zh) => "特大",
        (FontSizeExtraLarge, En) => "Extra large",
        (DefaultModel, Zh) => "新会话默认模型",
        (DefaultModel, En) => "Default model for new sessions",
        (Providers, Zh) => "供应商（OpenAI 兼容端点）",
        (Providers, En) => "Providers (OpenAI-compatible endpoints)",
        (ProvidersHelp, Zh) => {
            "「连接／更新」只请求该端点的模型目录，不发送对话。基址和密钥分别保存；更换基址时请重新填写密钥。"
        }
        (ProvidersHelp, En) => {
            "Connect / update only fetches that endpoint's model list, not chat history. Each endpoint has its own saved key; re-enter it when the base URL changes."
        }
        (LocalDemoNoModel, Zh) => "未选择模型（本地演示）",
        (LocalDemoNoModel, En) => "No model selected (local demo)",
        (ModelsNotDiscovered, Zh) => "暂无模型，请到「更多 → 模型」连接供应商。",
        (ModelsNotDiscovered, En) => "No models discovered. Connect a provider in More → Models.",
        (ModelsCached, Zh) => "显示此端点上次发现的模型（未重新验证）",
        (ModelsCached, En) => {
            "Showing models previously discovered from this endpoint (not revalidated)"
        }
        (SelectedModelUnavailable, Zh) => {
            "所选模型不可用，请连接其原端点或选择其他模型；未发送对话。"
        }
        (SelectedModelUnavailable, En) => {
            "The selected model is unavailable. Connect its original endpoint or select another model. No chat data was sent."
        }
        (ModelBaseUrl, Zh) => "API 基址",
        (ModelBaseUrl, En) => "API base URL",
        (ModelEndpointDuplicate, Zh) => "API 基址重复，请只保留一条配置。",
        (ModelEndpointDuplicate, En) => {
            "Duplicate API base URL. Keep only one entry for this endpoint."
        }
        (NativeSettingsStorage, Zh) => {
            "设置（含 API 密钥）保存在本机用户专用的配置文件中，不加密。"
        }
        (NativeSettingsStorage, En) => {
            "Settings, including API keys, are saved locally in a user-private file. They are not encrypted."
        }
        (SettingsNotSaved, Zh) => "设置未保存",
        (SettingsNotSaved, En) => "Settings were not saved",
        (Provider, Zh) => "供应商",
        (Provider, En) => "Provider",

        (ConnectOrUpdate, Zh) => "连接/更新",
        (ConnectOrUpdate, En) => "Connect / update",
        (Remove, Zh) => "移除",
        (Remove, En) => "Remove",
        (AddProvider, Zh) => "添加供应商",
        (AddProvider, En) => "Add provider",
        (WasmCors, Zh) => "浏览器需要端点允许本页面来源的 CORS 请求。",
        (WasmCors, En) => "The browser needs the endpoint to allow CORS from this origin.",
        (ModelsFooter, Zh) => {
            "兼容端点提供文本生成；会话可向模型暴露联网搜索工具；其他工具及未声明的思考选项不执行。"
        }
        (ModelsFooter, En) => {
            "Compatible endpoints provide text generation; sessions can expose a web-search tool to the model. Other tools and undeclared thinking levels are not executed."
        }
        (NewSession, Zh) => "创建会话",
        (NewSession, En) => "New session",
        (NewWorkspace, Zh) => "创建命名工作区",
        (NewWorkspace, En) => "New workspace",
        (Merge, Zh) => "合并独立 worktree",
        (Merge, En) => "Merge worktree",
        (Manage, Zh) => "会话管理",
        (Manage, En) => "Session manager",
        (CreateChatSession, Zh) => "创建 Chat 会话",
        (CreateChatSession, En) => "Create Chat session",
        (CreateWorkspace, Zh) => "创建工作区",
        (CreateWorkspace, En) => "Create workspace",
        (CreateSession, Zh) => "创建会话",
        (CreateSession, En) => "Create session",
        (NewNode, Zh) => "新建节点",
        (NewNode, En) => "New node",
        (CreateNode, Zh) => "创建节点",
        (CreateNode, En) => "Create node",
        (CreateNodeHint, Zh) => "创建节点",
        (CreateNodeHint, En) => "Create a node",
        (NodeName, Zh) => "节点名",
        (NodeName, En) => "Node name",
        (NodeNameHint, Zh) => "必填，例如 编辑器内核",
        (NodeNameHint, En) => "Required, for example editor core",
        (NodeFolder, Zh) => "子文件夹",
        (NodeFolder, En) => "Subfolder",
        (NodeFolderHint, Zh) => "相对工作区根目录，例如 crates/core",
        (NodeFolderHint, En) => "Relative to the workspace root, e.g. crates/core",
        (NodePrompt, Zh) => "节点提示词",
        (NodePrompt, En) => "Node prompt",
        (NodePromptHint, Zh) => "必填，会加入该节点下所有会话的上下文",
        (NodePromptHint, En) => "Required; added to the context of every session in this node",
        (NodeRepo, Zh) => "Git 仓库节点",
        (NodeRepo, En) => "Git repository node",
        (NodeRepoHint, Zh) => "启用 worktree、Diff 和分支；普通节点与 Chat 不显示这些功能",
        (NodeRepoHint, En) => {
            "Enables worktrees, Diff and branches; plain nodes and Chat do not show them"
        }
        (NodeTemplateTitle, Zh) => "选择模板（可选）",
        (NodeTemplateTitle, En) => "Templates (optional)",
        (NodeTemplateHint, Zh) => "点击模板只填充节点提示词，不改动节点名和子文件夹",
        (NodeTemplateHint, En) => {
            "Choosing a template fills only the prompt; node name and folder stay yours"
        }
        (NodeTemplateBuiltinHint, Zh) => "Repo Node：Git 仓库节点的内置提示词",
        (NodeTemplateBuiltinHint, En) => "Repo Node: built-in prompt for Git repository nodes",
        (NodeTemplateName, Zh) => "模板名称",
        (NodeTemplateName, En) => "Template name",
        (NodeTemplateNameHint, Zh) => "例如 代码审查",
        (NodeTemplateNameHint, En) => "For example code review",
        (NodeTemplatePrompt, Zh) => "模板提示词",
        (NodeTemplatePrompt, En) => "Template prompt",
        (NodeTemplatePromptHint, Zh) => "点击该模板时填入节点提示词",
        (NodeTemplatePromptHint, En) => "Filled into the node prompt when the template is chosen",
        (NodeTemplateAdd, Zh) => "新增模板",
        (NodeTemplateAdd, En) => "Add template",
        (NodeTemplateAddTitle, Zh) => "自定义模板",
        (NodeTemplateAddTitle, En) => "Custom templates",
        (NodeTemplateDelete, Zh) => "删除模板",
        (NodeTemplateDelete, En) => "Delete template",
        (NodeTemplateDuplicate, Zh) => "模板名已存在",
        (NodeTemplateDuplicate, En) => "A template with this name already exists",
        (NodeTemplateRequired, Zh) => "模板名称和提示词均为必填",
        (NodeTemplateRequired, En) => "Template name and prompt are both required",
        (NodeErrorMissingName, Zh) => "请填写节点名",
        (NodeErrorMissingName, En) => "Enter a node name",
        (NodeErrorMissingFolder, Zh) => "请填写子文件夹",
        (NodeErrorMissingFolder, En) => "Enter a subfolder",
        (NodeErrorMissingPrompt, Zh) => "请填写节点提示词",
        (NodeErrorMissingPrompt, En) => "Enter a node prompt",
        (NodeErrorFolderAbsolute, Zh) => "子文件夹必须是相对路径",
        (NodeErrorFolderAbsolute, En) => "The subfolder must be a relative path",
        (NodeErrorFolderEscapes, Zh) => "子文件夹不能包含 .. 或跳出工作区",
        (NodeErrorFolderEscapes, En) => "The subfolder cannot contain .. or leave the workspace",
        (NodeErrorFolderBackslash, Zh) => "请用 / 分隔子文件夹",
        (NodeErrorFolderBackslash, En) => "Separate subfolders with /",
        (NodeErrorDuplicate, Zh) => "该工作区已有同名节点",
        (NodeErrorDuplicate, En) => "This workspace already has a node with that name",
        (NodeErrorUnavailable, Zh) => "无法创建节点",
        (NodeErrorUnavailable, En) => "Could not create the node",
        (NodeCreated, Zh) => "已创建节点",
        (NodeCreated, En) => "Node created",
        (NodeLabel, Zh) => "节点",
        (NodeLabel, En) => "Node",
        (NodeRepoTools, Zh) => "Git 仓库节点：启用 worktree、Diff 与分支",
        (NodeRepoTools, En) => "Git repository node: worktrees, Diff and branches are enabled",
        (ConfigTitle, Zh) => "编辑配置",
        (ConfigTitle, En) => "Edit configuration",
        (ConfigHint, Zh) => {
            "所有设置以层级 TOML 保存。桌面版直接编辑文件后会在保存时热重载；浏览器版保存在当前标签页的 sessionStorage。"
        }
        (ConfigHint, En) => {
            "All settings are stored as hierarchical TOML. Desktop edits hot-reload when saved; the browser keeps them in this tab's sessionStorage."
        }
        (ConfigStorage, Zh) => "存储位置",
        (ConfigStorage, En) => "Storage",
        (ConfigReload, Zh) => "从存储重新载入",
        (ConfigReload, En) => "Reload",
        (ConfigSave, Zh) => "保存并应用",
        (ConfigSave, En) => "Save and apply",
        (ConfigLoadExternal, Zh) => "载入外部文件",
        (ConfigLoadExternal, En) => "Load external file",
        (ConfigKeepMine, Zh) => "保留我的编辑并保存",
        (ConfigKeepMine, En) => "Keep my edits and save",
        (ConfigConflict, Zh) => "存储中的配置已在外部修改；你的编辑尚未保存。",
        (ConfigConflict, En) => {
            "The stored configuration changed externally; your edits are unsaved."
        }
        (ConfigSaved, Zh) => "配置已保存并应用",
        (ConfigSaved, En) => "Configuration saved and applied",
        (ConfigReloaded, Zh) => "配置已热重载",
        (ConfigReloaded, En) => "Configuration hot-reloaded",
        (ConfigLoaded, Zh) => "已从 TOML 载入配置",
        (ConfigLoaded, En) => "Configuration loaded from TOML",
        (ConfigGenerated, Zh) => "已生成配置文件",
        (ConfigGenerated, En) => "Configuration file created",
        (ConfigMissing, Zh) => "配置文件不存在；保存会重新创建",
        (ConfigMissing, En) => "The configuration file is missing; saving recreates it",
        (ConfigAiTitle, Zh) => "AI 配置助手",
        (ConfigAiTitle, En) => "AI configuration assistant",
        (ConfigAiHint, Zh) => {
            "使用当前会话所选模型修改配置；发送会将编辑器中的完整 TOML（含密钥）交给该提供方。结果先进入编辑器，校验通过后才能保存。"
        }
        (ConfigAiHint, En) => {
            "Uses the active session's model. Sending shares the full TOML in the editor (including keys) with that provider. Review the result in the editor before saving."
        }
        (ConfigAiRequest, Zh) => "修改要求",
        (ConfigAiRequest, En) => "Requested change",
        (ConfigAiRequestHint, Zh) => "例如：把字号改成 18，并给联网搜索加一个提供方",
        (ConfigAiRequestHint, En) => "e.g. set the font size to 18 and add a search provider",
        (ConfigAiModel, Zh) => "使用模型",
        (ConfigAiModel, En) => "Model",
        (ConfigAiNoModel, Zh) => {
            "当前会话没有可用的真实模型；请先在「更多 → 模型」或对话 AI 配置中选择。"
        }
        (ConfigAiNoModel, En) => {
            "The active session has no usable real model. Choose one in More → Models or the chat AI settings."
        }
        (ConfigAiSend, Zh) => "请 AI 修改",
        (ConfigAiSend, En) => "Ask AI",
        (ConfigAiStop, Zh) => "停止",
        (ConfigAiStop, En) => "Stop",
        (ConfigAiRunning, Zh) => "AI 正在生成配置…",
        (ConfigAiRunning, En) => "AI is generating configuration…",
        (ConfigAiOutput, Zh) => "AI 原始输出",
        (ConfigAiOutput, En) => "Raw AI output",
        (ConfigAiApply, Zh) => "应用 AI 结果",
        (ConfigAiApply, En) => "Apply AI result",
        (ConfigAiLoaded, Zh) => "AI 结果已载入编辑器；请检查后保存",
        (ConfigAiLoaded, En) => "The AI result is in the editor; review it before saving",
        (ConfigAiFailed, Zh) => "AI 配置请求失败",
        (ConfigAiFailed, En) => "AI configuration request failed",
        (ConfigAiNeedRequest, Zh) => "请先输入修改要求",
        (ConfigAiNeedRequest, En) => "Enter a change request first",
        (ConfigAiTooLarge, Zh) => "配置过大，暂不支持 AI 修改；请手动编辑或精简脚本",
        (ConfigAiTooLarge, En) => {
            "The configuration is too large for the AI assistant; edit it manually or trim scripts"
        }
        (DiffRepoOnly, Zh) => "Diff 视图仅用于 Git 仓库节点",
        (DiffRepoOnly, En) => "The Diff view is available only for Git repository nodes",
        (Ownership, Zh) => "归属",
        (Ownership, En) => "In",

        (Cancel, Zh) => "取消",
        (Cancel, En) => "Cancel",
        (Close, Zh) => "关闭",
        (Close, En) => "Close",
        (SplitLeft, Zh) => "向左分割",
        (SplitLeft, En) => "Split left",
        (SplitRight, Zh) => "向右分割",
        (SplitRight, En) => "Split right",
        (SplitUp, Zh) => "向上分割",
        (SplitUp, En) => "Split up",
        (SplitDown, Zh) => "向下分割",
        (SplitDown, En) => "Split down",
        (PickView, Zh) => "选择视图",
        (PickView, En) => "Choose view",
        (PickViewHint, Zh) => "选择该 pane 中显示的视图",
        (PickViewHint, En) => "Choose what this pane shows",
        (ViewDiff, Zh) => "Diff 视图",
        (ViewDiff, En) => "Diff",
        (ViewConversation, Zh) => "对话",
        (ViewConversation, En) => "Chat",
        (JumpLatestQuestion, Zh) => "跳到最新用户消息的开头",
        (JumpLatestQuestion, En) => "Jump to the start of the latest user message",
        (JumpLatestAnswer, Zh) => "跳到最新 AI 回复的开头",
        (JumpLatestAnswer, En) => "Jump to the start of the latest AI reply",
        (JumpConversationBottom, Zh) => "跳到对话底部",
        (JumpConversationBottom, En) => "Jump to the bottom of the conversation",
        (FollowLatestOutput, Zh) => "跟踪最新输出",
        (FollowLatestOutput, En) => "Follow latest output",
        (QueuedMessages, Zh) => "排队消息",
        (QueuedMessages, En) => "Queued Messages",
        (QueueClearAll, Zh) => "清空全部",
        (QueueClearAll, En) => "Clear All",
        (QueueEdit, Zh) => "编辑",
        (QueueEdit, En) => "Edit",
        (QueueSaveEdit, Zh) => "保存修改",
        (QueueSaveEdit, En) => "Save Edit",
        (QueueSteer, Zh) => "引导",
        (QueueSteer, En) => "Steer",
        (QueueSteerHint, Zh) => "在下一次工具批次完成后发送这条消息；没有工具时等当前回复结束。",
        (QueueSteerHint, En) => {
            "Send this at the next completed tool batch, or after the reply if no tool runs."
        }
        (QueueSendNow, Zh) => "立即发送",
        (QueueSendNow, En) => "Send Now",
        (QueueSendNowHint, Zh) => "停止接收当前回复并保留已收到的内容，然后优先发送这条消息。",
        (QueueSendNowHint, En) => {
            "Stop receiving and keep the partial reply, then send this message next."
        }
        (QueuePaused, Zh) => "队列已暂停；点「立即发送」继续。",
        (QueuePaused, En) => "Queue paused. Choose Send Now to resume.",
        (QueueFull, Zh) => "排队消息已达到数量或大小上限，草稿未清除。",
        (QueueFull, En) => "The queue reached its count or size limit. The draft was kept.",
        (QueueEditInvalid, Zh) => "消息为空或超过队列大小上限，修改未保存。",
        (QueueEditInvalid, En) => {
            "The message is empty or exceeds the queue size limit. Changes were not saved."
        }
        (QueueInterrupted, Zh) => "回复已中断",
        (QueueInterrupted, En) => "Reply interrupted",
        (QueueInsteadOfSend, Zh) => "加入消息队列",
        (QueueInsteadOfSend, En) => "Add to message queue",
        (ReasoningInProgress, Zh) => "推理中",
        (ReasoningInProgress, En) => "Reasoning",
        (ReasoningDetails, Zh) => "推理过程",
        (ReasoningDetails, En) => "Reasoning details",
        (ReasoningHidden, Zh) => "思维链隐藏",
        (ReasoningHidden, En) => "Reasoning hidden",
        (ReasoningSource, Zh) => "仅显示供应商返回的推理文本或摘要。",
        (ReasoningSource, En) => "Shows only reasoning text or summaries returned by the provider.",
        (ReasoningTruncated, Zh) => "推理文本过长，仅显示开头。",
        (ReasoningTruncated, En) => "Only the beginning of this long reasoning trace is shown.",
        (ViewTerminal, Zh) => "终端视图",
        (ViewTerminal, En) => "Terminal",
        (ViewFiles, Zh) => "文件树视图",
        (ViewFiles, En) => "File tree",
        (ViewUsage, Zh) => "用量视图",
        (ViewUsage, En) => "Usage",
        (PaneTooSmall, Zh) => "空间不足，无法再分割",
        (PaneTooSmall, En) => "Not enough space to split",
        (ChooseFolder, Zh) => "选择文件夹…",
        (ChooseFolder, En) => "Choose folder…",
        (FolderPickUnavailable, Zh) => "浏览器无法读取本机文件夹路径，请直接输入路径或使用桌面版。",
        (FolderPickUnavailable, En) => {
            "The browser cannot read local folder paths. Type one or use the desktop app."
        }
        (FileTreeEmpty, Zh) => "工作区没有可显示的文件。",
        (FileTreeEmpty, En) => "This workspace has no files to show.",
        (FileTreeUnavailable, Zh) => "浏览器无法扫描本机工作区文件；文件树仅在原生桌面可用。",
        (FileTreeUnavailable, En) => {
            "The browser cannot scan local workspace files; the file tree is desktop-only."
        }
        (OpenFile, Zh) => "打开",
        (OpenFile, En) => "Open",
        (ViewMarkdown, Zh) => "Markdown 视图",
        (ViewMarkdown, En) => "Markdown",
        (ViewEditor, Zh) => "文本编辑器",
        (ViewEditor, En) => "Editor",
        (EditorSave, Zh) => "保存",
        (EditorSave, En) => "Save",
        (EditorSaveHint, Zh) => "Ctrl+S",
        (EditorSaveHint, En) => "Ctrl+S",
        (EditorSaved, Zh) => "文件已保存",
        (EditorSaved, En) => "File saved",
        (EditorSaveFailed, Zh) => "无法保存文件",
        (EditorSaveFailed, En) => "Could not save the file",
        (EditorUnsaved, Zh) => "有未保存的修改",
        (EditorUnsaved, En) => "Unsaved changes",
        (TabPrompts, Zh) => "内置 AI 提示词",
        (TabPrompts, En) => "Built-in AI prompts",
        (TabOrchestration, Zh) => "模型编排",
        (TabOrchestration, En) => "Model orchestration",
        (OrchestrationHint, Zh) => {
            "主模型先回答；启用审阅后，指定模型再给出意见。审阅方只收到本次原始提问和最多 16 KiB 的主回答摘录，其中仍可能包含主回答引用的私密内容。不会附带历史、附件原件或工具权限；会产生额外调用。"
        }
        (OrchestrationHint, En) => {
            "The primary model answers first. If enabled, a second model receives the original question and up to 16 KiB of the answer for review. That excerpt can still contain sensitive material repeated by the primary model. No transcript, original attachments, or tools are passed. This makes an additional model call."
        }
        (OrchestrationAsk, Zh) => "与 AI 配置编排",
        (OrchestrationAsk, En) => "Configure orchestration with AI",
        (OrchestrationExample, Zh) => "请为当前会话配置第二模型审阅。先按目录填写我指定的模型：",
        (OrchestrationExample, En) => {
            "Enable second-model review for this session, using the exact discovered model I specify: "
        }
        (ReviewHeading, Zh) => "第二模型审阅",
        (ReviewHeading, En) => "Second-model review",
        (ReviewFailed, Zh) => "审阅模型未完成",
        (ReviewFailed, En) => "The review model did not finish",
        (ReviewUnavailable, Zh) => "审阅模型不在已配置端点的发现目录中，请更换或关闭审阅",
        (ReviewUnavailable, En) => {
            "The reviewer is not in the discovered catalog for a configured endpoint. Select another reviewer or turn review off."
        }
        (ConfigAskInProgress, Zh) => "配置助手正在运行；请先完成或取消当前请求。",
        (ConfigAskInProgress, En) => {
            "A configuration request is already running. Finish or cancel it first."
        }
        (ConfigProposalStale, Zh) => "生成期间配置或编辑器已变化；草稿未被覆盖，请重新请求 AI。",
        (ConfigProposalStale, En) => {
            "The configuration or editor changed during generation. Your draft was not overwritten; ask again against the current configuration."
        }
        (PromptEditorSettingsHint, Zh) => {
            "在主界面的编辑器中修改提示词。保存后，修改将写入配置文件并用于后续请求。"
        }
        (PromptEditorSettingsHint, En) => {
            "Edit prompts in the main workspace. Changes are saved to configuration and used for future requests."
        }
        (PromptEditorEdit, Zh) => "编辑",
        (PromptEditorEdit, En) => "Edit",
        (PromptEditorResetDraft, Zh) => "载入内置默认值",
        (PromptEditorResetDraft, En) => "Load built-in default",
        (PromptEditorResetHint, Zh) => "用内置默认值替换草稿；保存后才生效。",
        (PromptEditorResetHint, En) => {
            "Replace this draft with the built-in default. Save to apply it."
        }
        (PromptEditorConflict, Zh) => {
            "配置中的提示词已更改。草稿仍在，但须重新载入当前配置后才能保存。"
        }
        (PromptEditorConflict, En) => {
            "This prompt changed in configuration. Your draft is still here, but you must reload the current configuration before saving."
        }
        (PromptEditorReload, Zh) => "丢弃草稿并重新载入",
        (PromptEditorReload, En) => "Discard draft and reload",
        (PromptEditorSaved, Zh) => "提示词已保存",
        (PromptEditorSaved, En) => "Prompt saved",
        (PromptEditorSaveFailed, Zh) => "无法保存提示词",
        (PromptEditorSaveFailed, En) => "Could not save the prompt",
        #[cfg(not(target_arch = "wasm32"))]
        (EditorReadFailed, Zh) => "无法读取该文件",
        #[cfg(not(target_arch = "wasm32"))]
        (EditorReadFailed, En) => "Could not read this file",
        #[cfg(not(target_arch = "wasm32"))]
        (EditorTooLarge, Zh) => "文件过大，无法在编辑器中打开",
        #[cfg(not(target_arch = "wasm32"))]
        (EditorTooLarge, En) => "The file is too large for the editor",
        #[cfg(not(target_arch = "wasm32"))]
        (EditorBinary, Zh) => "该文件不是 UTF-8 文本",
        #[cfg(not(target_arch = "wasm32"))]
        (EditorBinary, En) => "This is not a UTF-8 text file",
        (EditorUnavailable, Zh) => "无法在本机打开该文件",
        (EditorUnavailable, En) => "This file cannot be opened locally",
        (MarkdownReadFailed, Zh) => "无法读取 Markdown 文件",
        (MarkdownReadFailed, En) => "Could not read the Markdown file",
        #[cfg(not(target_arch = "wasm32"))]
        (MarkdownTooLarge, Zh) => "Markdown 文件超过 512 KiB，未打开",
        #[cfg(not(target_arch = "wasm32"))]
        (MarkdownTooLarge, En) => "The Markdown file exceeds 512 KiB and was not opened",
        (ShortcutHelp, Zh) => "快捷键一览",
        (ShortcutHelp, En) => "Keyboard shortcuts",
        (ShortcutRebind, Zh) => "更改",
        (ShortcutRebind, En) => "Change",
        (ShortcutReset, Zh) => "恢复默认快捷键",
        (ShortcutReset, En) => "Reset shortcuts",
        (ShortcutPress, Zh) => "按下新的按键组合，Esc 取消",
        (ShortcutPress, En) => "Press the new key combination, Esc to cancel",
        (ShortcutConflict, Zh) => "该组合已被其他操作占用",
        (ShortcutConflict, En) => "That combination is already bound",
        (ShortcutToggleSidebar, Zh) => "展开或固定侧边栏",
        (ShortcutToggleSidebar, En) => "Toggle sidebar",
        (ShortcutOpenMore, Zh) => "打开「更多」",
        (ShortcutOpenMore, En) => "Open More",
        (ShortcutNewSession, Zh) => "新建会话",
        (ShortcutNewSession, En) => "New session",
        (ShortcutNewWorkspace, Zh) => "新建工作区",
        (ShortcutNewWorkspace, En) => "New workspace",
        (ShortcutClosePane, Zh) => "关闭当前 pane",
        (ShortcutClosePane, En) => "Close focused pane",
        (ShortcutSplitRight, Zh) => "向右分割",
        (ShortcutSplitRight, En) => "Split right",
        (ShortcutSplitDown, Zh) => "向下分割",
        (ShortcutSplitDown, En) => "Split down",
        (ShortcutOpenTerminal, Zh) => "在分割 pane 中打开终端",
        (ShortcutOpenTerminal, En) => "Open terminal in a split pane",
        (ShortcutOpenFiles, Zh) => "在分割 pane 中打开文件树",
        (ShortcutOpenFiles, En) => "Open file tree in a split pane",
        (ShortcutOpenDiff, Zh) => "在分割 pane 中打开 Diff",
        (ShortcutOpenDiff, En) => "Open Diff in a split pane",
        (ShortcutOpenUsage, Zh) => "在分割 pane 中打开用量",
        (ShortcutOpenUsage, En) => "Open Usage in a split pane",
        (ShortcutFocusComposer, Zh) => "聚焦消息输入框",
        (ShortcutFocusComposer, En) => "Focus the message box",
        (ShortcutHelpAction, Zh) => "显示本快捷键一览",
        (ShortcutHelpAction, En) => "Show this shortcut list",
        (DismissSavedImage, Zh) => "关闭保存提示",
        (DismissSavedImage, En) => "Dismiss saved-image notice",
        (MathRenderFailed, Zh) => "无法渲染该公式",
        (MathRenderFailed, En) => "Could not render this formula",
        (StreamingCode, Zh) => "正在生成代码块…",
        (StreamingCode, En) => "Generating code…",
        (StreamingMermaid, Zh) => "正在生成 Mermaid 图…",
        (StreamingMermaid, En) => "Generating Mermaid diagram…",
        (StreamingMath, Zh) => "正在生成公式…",
        (StreamingMath, En) => "Generating formula…",
        (TabCode, Zh) => "代码块",
        (TabCode, En) => "Code",
        (TabFileTree, Zh) => "文件树",
        (TabFileTree, En) => "File tree",
        (TabEditor, Zh) => "编辑器",
        (TabEditor, En) => "Editor",
        (TabWeb, Zh) => "联网",
        (TabWeb, En) => "Web",
        (WebProvidersTitle, Zh) => "Web 搜索与抓取提供方",
        (WebProvidersTitle, En) => "Web search and fetch providers",
        (WebProvidersHint, Zh) => {
            "每个提供方由一个可编辑的 Rhai 适配脚本控制：脚本构建请求并解析响应，网络请求由 Ziel 执行。脚本中的 ctx 包含 query/url/count/endpoint/api_key。浏览器端需要端点允许 CORS。会话开启「联网搜索」后，模型会得到 web_search 工具，并在需要时调用第一个已填写密钥的搜索提供方。"
        }
        (WebProvidersHint, En) => {
            "Each provider is driven by an editable Rhai adapter: the script builds the request and parses the response while Ziel performs the network call. ctx contains query/url/count/endpoint/api_key. Browser endpoints must allow CORS. When a session enables Web search, the model receives a web_search tool and calls the first search provider that has a key when it needs external facts."
        }
        (WebSearchTitle, Zh) => "搜索提供方",
        (WebSearchTitle, En) => "Search providers",
        (WebFetchTitle, Zh) => "网页抓取提供方",
        (WebFetchTitle, En) => "Fetch providers",
        (WebAddProvider, Zh) => "添加提供方",
        (WebAddProvider, En) => "Add provider",
        (WebDelete, Zh) => "删除",
        (WebDelete, En) => "Delete",
        (WebOpenScript, Zh) => "编辑 Rhai 适配脚本",
        (WebOpenScript, En) => "Edit Rhai adapter",
        (WebEndpoint, Zh) => "端点",
        (WebEndpoint, En) => "Endpoint",
        (WebApiSecret, Zh) => "API 密钥",
        (WebApiSecret, En) => "API key",

        (WebAdapterGuide, Zh) => "适配器编写规则",
        (WebAdapterGuide, En) => "Adapter authoring guide",
        (AdapterDocs, Zh) => "适配器文档",
        (AdapterDocs, En) => "Adapter docs",
        (AdapterDocsHint, Zh) => "查看宿主函数、ctx/response 字段与配置方法",
        (AdapterDocsHint, En) => "Host functions, ctx/response fields and configuration",
        (AdapterCrudHint, Zh) => {
            "每个提供方都是一段可新建、编辑、删除的 Rhai 适配脚本；保存前会校验，失败时保留编辑内容。"
        }
        (AdapterCrudHint, En) => {
            "Each provider is a Rhai adapter you can create, edit or delete; saving validates it and keeps your edits on failure."
        }
        (WebTest, Zh) => "测试",
        (WebTest, En) => "Test",
        (WebTestUrl, Zh) => "测试抓取 URL",
        (WebTestUrl, En) => "Test fetch URL",
        (WebTestUrlHint, Zh) => {
            "「测试」会用这个页面调用抓取提供方；Tavily Extract 的端点字段是 API 地址，不是要抓取的网页。浏览器端需要该页面允许 CORS。"
        }
        (WebTestUrlHint, En) => {
            "The Test button fetches this page. A fetch provider's endpoint field is the API address, not the target page. Browser tests need this page to allow CORS."
        }
        (WebTestUrlMissing, Zh) => "请先填写测试抓取 URL",
        (WebTestUrlMissing, En) => "Enter a test fetch URL first",
        (WebTestEmpty, Zh) => "请求成功，但没有返回结果；请检查测试 URL 或适配脚本",
        (WebTestEmpty, En) => {
            "The request succeeded but returned no results; check the test URL or adapter"
        }
        (WebTestRunning, Zh) => "正在请求…",
        (WebTestRunning, En) => "Requesting…",
        (WebTestDone, Zh) => "返回结果数",
        (WebTestDone, En) => "Results",
        (WebTestFailed, Zh) => "测试失败",
        (WebTestFailed, En) => "Test failed",
        (TabVoice, Zh) => "语音",
        (TabVoice, En) => "Voice",
        (VoiceProvidersTitle, Zh) => "语音输入提供方",
        (VoiceProvidersTitle, En) => "Speech input providers",
        (VoiceProvidersHint, Zh) => {
            "每个提供方由一个可编辑的 Rhai 适配脚本控制：脚本构建上传请求并解析识别结果，录音与网络请求由 Ziel 执行。原生用 parec／arecord／pw-record 录制 WAV，浏览器用 MediaRecorder（通常是 WebM/Opus）；脚本通过 ctx.mime／ctx.format 适配格式。麦克风识别出的文字会写入输入框，不会自动发送。"
        }
        (VoiceProvidersHint, En) => {
            "Each provider is driven by an editable Rhai adapter: the script builds the upload and parses the transcript while Ziel owns recording and networking. Native records WAV through parec/arecord/pw-record; browsers use MediaRecorder (usually WebM/Opus). Use ctx.mime/ctx.format instead of assuming WAV. Recognized text is inserted into the composer and never sent automatically."
        }
        (TabImages, Zh) => "图片",
        (TabImages, En) => "Images",
        (ImageProvidersTitle, Zh) => "图片识别提供方",
        (ImageProvidersTitle, En) => "Image recognition providers",
        (ImageProvidersHint, Zh) => {
            "主模型可以先直接看图；模型不支持或拒绝图片时，Ziel 会自动调用当前激活的提供方把图片转成文本。每个提供方由 Rhai 脚本驱动，内置脚本适配 OpenAI-compatible 的 base/key/model。"
        }
        (ImageProvidersHint, En) => {
            "The model is tried first. If it cannot accept images, Ziel transcribes them with the active provider. Each provider is driven by a Rhai script; the built-in adapter targets OpenAI-compatible base/key/model endpoints."
        }
        (TabDocs, Zh) => "文档",
        (TabDocs, En) => "Documents",
        (DocProvidersTitle, Zh) => "文档解析提供方",
        (DocProvidersTitle, En) => "Document parsing providers",
        (DocProvidersHint, Zh) => {
            "文档优先交给模型服务商自带的文件解析；不可用或被拒绝时才本地抽取，PDF 无文本层会渲染为图片识图，最后才使用这里按扩展名匹配的自定义 Rhai 解析脚本。"
        }
        (DocProvidersHint, En) => {
            "Documents go to the provider's own file parser first. If that is unavailable or rejected, Ziel extracts locally, renders PDF pages for vision when there is no text layer, and only then uses the matching custom Rhai parser below."
        }
        (ActiveProvider, Zh) => "当前激活",
        (ActiveProvider, En) => "Active",
        (ProviderName, Zh) => "名称",
        (ProviderName, En) => "Name",
        (ProviderModel, Zh) => "模型",
        (ProviderModel, En) => "Model",
        (DocExtensions, Zh) => "处理扩展名",
        (DocExtensions, En) => "File extensions",
        (AdapterProviderMissing, Zh) => "该适配器的提供方已不存在",
        (AdapterProviderMissing, En) => "This adapter's provider no longer exists",
        (ScriptSaved, Zh) => "适配脚本已保存",
        (ScriptSaved, En) => "Adapter script saved",
        (ScriptInvalid, Zh) => "适配脚本校验失败",
        (ScriptInvalid, En) => "Adapter script validation failed",
        (WasmSecretsHint, Zh) => {
            "设置、密钥和历史仅在当前标签页暂存。浏览器允许时刷新可恢复；关闭标签页后不应依赖恢复。不使用服务器存储。"
        }
        (WasmSecretsHint, En) => {
            "Settings, keys, and history are kept only for this tab. Reloading restores them if the browser permits. Do not rely on recovery after closing the tab. There is no server storage."
        }
        (JsWasmOnly, Zh) => "原生构建不内置 JS 引擎；eval_js 仅在 wasm 构建可用。",
        (JsWasmOnly, En) => {
            "Native builds contain no JS engine; eval_js is only available in the wasm build."
        }
        (JsWasmAvailable, Zh) => "wasm 构建可通过 eval_js 调用在线解析脚本。",
        (JsWasmAvailable, En) => "The wasm build can run online parser scripts through eval_js.",
        (VoiceLanguage, Zh) => "识别语言",
        (VoiceLanguage, En) => "Language",
        (VoiceLanguageHint, Zh) => "例如 zh、en；留空表示自动识别。脚本通过 ctx.language 读取。",
        (VoiceLanguageHint, En) => {
            "For example zh or en; empty means auto-detect. Adapters read ctx.language."
        }
        (VoiceLanguageAuto, Zh) => "自动",
        (VoiceLanguageAuto, En) => "Auto",
        (VoiceAddProvider, Zh) => "添加语音提供方",
        (VoiceAddProvider, En) => "Add speech provider",

        (VoiceAdapterGuide, Zh) => "语音适配器编写规则",
        (VoiceAdapterGuide, En) => "Speech adapter authoring guide",
        (ImageAdapterGuide, Zh) => "图片适配器编写规则",
        (ImageAdapterGuide, En) => "Image adapter authoring guide",
        (DocAdapterGuide, Zh) => "文档适配器编写规则",
        (DocAdapterGuide, En) => "Document adapter authoring guide",
        (VoiceActive, Zh) => "当前使用",
        (VoiceActive, En) => "Active",
        (VoiceTest, Zh) => "测试",
        (VoiceTest, En) => "Test",
        (VoiceTestRunning, Zh) => "正在发送测试音频…",
        (VoiceTestRunning, En) => "Sending test audio…",
        (VoiceTestDone, Zh) => "识别字符数",
        (VoiceTestDone, En) => "Characters",
        (VoiceTestEmpty, Zh) => {
            "请求成功，但静音样本没有返回文字；请检查端点与解析脚本，真实识别请用麦克风验证"
        }
        (VoiceTestEmpty, En) => {
            "The request succeeded but the silent sample produced no text; check the endpoint and parser, then verify with the microphone"
        }
        (VoiceTestFailed, Zh) => "语音测试失败",
        (VoiceTestFailed, En) => "Speech test failed",
        (VoiceTestHint, Zh) => {
            "「测试」发送 1 秒静音 WAV，只验证端点、密钥、CORS 与解析；真实识别效果请点输入框旁的麦克风。"
        }
        (VoiceTestHint, En) => {
            "Test sends a one-second silent WAV to validate the endpoint, key, CORS and parser. Use the composer microphone for real recognition."
        }
        (VoiceMicIdle, Zh) => "语音输入",
        (VoiceMicIdle, En) => "Voice input",
        (VoiceMicStarting, Zh) => "正在请求麦克风权限…",
        (VoiceMicStarting, En) => "Requesting microphone…",
        (VoiceMicRecording, Zh) => "停止录音并转写",
        (VoiceMicRecording, En) => "Stop and transcribe",
        (VoiceMicStopping, Zh) => "正在结束录音…",
        (VoiceMicStopping, En) => "Finishing recording…",
        (VoiceMicTranscribing, Zh) => "正在转写…",
        (VoiceMicTranscribing, En) => "Transcribing…",
        (VoiceMicStart, Zh) => "正在录音；再次点击麦克风按钮结束并转写",
        (VoiceMicStart, En) => "Recording; click the microphone again to stop and transcribe",
        (VoiceMicCancel, Zh) => "已取消语音输入",
        (VoiceMicCancel, En) => "Voice input cancelled",
        (VoiceMicNoProvider, Zh) => "未配置语音提供方，请在「更多 → 语音」中添加或填写密钥",
        (VoiceMicNoProvider, En) => {
            "No speech provider is configured; add one or enter a key in More → Voice"
        }
        (VoiceMicEmpty, Zh) => "没有识别到语音，请重试",
        (VoiceMicEmpty, En) => "No speech was recognized; try again",
        (VoiceMicTooLong, Zh) => "录音已达到 2 分钟上限，正在转写",
        (VoiceMicTooLong, En) => "Recording hit the two-minute limit; transcribing",
        (VoiceMicDone, Zh) => "语音已写入输入框",
        (VoiceMicDone, En) => "Speech inserted into the composer",
        (VoiceMicFailed, Zh) => "语音转写失败",
        (VoiceMicFailed, En) => "Speech transcription failed",
        (VoiceMissingEndpoint, Zh) => "请在「更多 → 语音」中填写语音服务端点。",
        (VoiceMissingEndpoint, En) => "Enter the speech service endpoint in More → Voice.",
        (VoiceCredentialRequired, Zh) => "语音服务尚未配置 API 密钥，请在「更多 → 语音」中填写。",
        (VoiceCredentialRequired, En) => {
            "The speech service needs an API key. Enter it in More → Voice."
        }
        (VoiceAuthFailed, Zh) => "语音服务拒绝了鉴权，请在「更多 → 语音」中检查 API 密钥和权限。",
        (VoiceAuthFailed, En) => {
            "The speech service rejected authentication. Check the API key and permissions in More → Voice."
        }
        (VoiceRateLimited, Zh) => "语音服务达到请求或配额限制，请稍后重试或检查服务配额。",
        (VoiceRateLimited, En) => {
            "The speech service rate or quota limit was reached. Try again later or check the service quota."
        }
        (VoiceHttpFailed, Zh) => "语音服务未接受请求，请检查端点和服务状态。",
        (VoiceHttpFailed, En) => {
            "The speech service did not accept the request. Check the endpoint and service status."
        }
        (VoiceNetworkFailed, Zh) => "无法连接语音服务，请检查网络和服务端点。",
        (VoiceNetworkFailed, En) => {
            "Could not reach the speech service. Check the network and endpoint."
        }
        (VoiceRequestInvalid, Zh) => "无法构造语音请求，请检查端点和 Rhai 适配脚本。",
        (VoiceRequestInvalid, En) => {
            "Could not build the speech request. Check the endpoint and Rhai adapter."
        }
        (VoiceResponseInvalid, Zh) => "语音服务响应解析失败，请检查 Rhai 适配脚本与服务响应格式。",
        (VoiceResponseInvalid, En) => {
            "Could not parse the speech response. Check the Rhai adapter and the service response format."
        }
        (VoiceInterrupted, Zh) => "录音或转写已中断",
        (VoiceInterrupted, En) => "Recording or transcription was interrupted",
        (ConfigWebSearch, Zh) => "联网搜索",
        (ConfigWebSearch, En) => "Web search",
        (ConfigWebSearchHint, Zh) => {
            "向模型暴露 web_search 工具（需模型支持工具调用）；模型需要外部事实时会调用「更多 → 联网」中的搜索提供方"
        }
        (ConfigWebSearchHint, En) => {
            "Expose a web_search tool to the model (the model must support tool calls); it calls a provider from More → Web when it needs external facts"
        }
        (ConfigWorkspaceToolsHint, Zh) => {
            "计划：只读文件工具；接受编辑：可写文件；自动/完全控制：额外允许本机 shell（未沙箱，继承应用权限）"
        }
        (ConfigWorkspaceToolsHint, En) => {
            "Plan: read-only file tools; Accept edits: file writes; Auto/Full control: also native shell (not sandboxed; inherits app permissions)"
        }
        (ConfigWorkspaceToolsUnavailable, Zh) => {
            "浏览器版不提供本机 shell 或文件工具；请使用桌面版。"
        }
        (ConfigWorkspaceToolsUnavailable, En) => {
            "The browser build has no local shell or file tools; use the desktop app."
        }
        (ConfigOn, Zh) => "开",
        (ConfigOn, En) => "On",
        (ConfigOff, Zh) => "关",
        (ConfigOff, En) => "Off",
        (EditorWrapTitle, Zh) => "长行显示",
        (EditorWrapTitle, En) => "Long lines",
        (EditorWrapHint, Zh) => {
            "软换行按编辑区宽度折行，折行部分不编号；优先整行保持逻辑行完整并水平滚动。"
        }
        (EditorWrapHint, En) => {
            "Soft wrap folds long lines at the editor width without numbering continuations; Prefer line keeps each logical line intact and scrolls horizontally."
        }
        (EditorWrapSoft, Zh) => "软换行（wrap）",
        (EditorWrapSoft, En) => "Soft wrap",
        (EditorWrapPreferLine, Zh) => "优先整行（prefer line）",
        (EditorWrapPreferLine, En) => "Prefer line",
        (FileTreeExpandAll, Zh) => "全部展开",
        (FileTreeExpandAll, En) => "Expand all",
        (FileTreeCollapseAll, Zh) => "全部折叠",
        (FileTreeCollapseAll, En) => "Collapse all",
        (FileTreeDefaultTitle, Zh) => "默认展开状态",
        (FileTreeDefaultTitle, En) => "Default expansion",
        (FileTreeDefaultHint, Zh) => "新建的文件树按此状态打开；视图顶部的按钮只影响当前文件树。",
        (FileTreeDefaultHint, En) => {
            "Newly opened trees start in this state; the toolbar buttons only change the current tree."
        }
        (FileTreeDefaultExpanded, Zh) => "全部展开",
        (FileTreeDefaultExpanded, En) => "Expand all",
        (FileTreeDefaultCollapsed, Zh) => "全部折叠",
        (FileTreeDefaultCollapsed, En) => "Collapse all",
        (CodeThemeTitle, Zh) => "代码块主题",
        (CodeThemeTitle, En) => "Code block theme",
        (CodeThemeHint, Zh) => "与应用主题分开设置，只控制代码块的高亮色、底色和边框。",
        (CodeThemeHint, En) => {
            "Independent of the app theme; controls code colors, background and border."
        }
        (CodePreview, Zh) => "预览",
        (CodePreview, En) => "Preview",
        (CodePresetCustom, Zh) => "自定义",
        (CodePresetCustom, En) => "Custom",
        (CodeColorBackground, Zh) => "底色",
        (CodeColorBackground, En) => "Background",
        (CodeColorBorder, Zh) => "边框",
        (CodeColorBorder, En) => "Border",
        (CodeColorSelection, Zh) => "选区",
        (CodeColorSelection, En) => "Selection",
        (CodeColorText, Zh) => "正文",
        (CodeColorText, En) => "Text",
        (CodeColorKeyword, Zh) => "关键字",
        (CodeColorKeyword, En) => "Keyword",
        (CodeColorFunction, Zh) => "函数",
        (CodeColorFunction, En) => "Function",
        (CodeColorType, Zh) => "类型",
        (CodeColorType, En) => "Type",
        (CodeColorVariable, Zh) => "变量",
        (CodeColorVariable, En) => "Variable",
        (CodeColorString, Zh) => "字符串",
        (CodeColorString, En) => "String",
        (CodeColorNumber, Zh) => "数字",
        (CodeColorNumber, En) => "Number",
        (CodeColorComment, Zh) => "注释",
        (CodeColorComment, En) => "Comment",
        (CodeColorOperator, Zh) => "运算符",
        (CodeColorOperator, En) => "Operator",
        (CodeColorDecorator, Zh) => "装饰器／属性",
        (CodeColorDecorator, En) => "Decorator / attribute",
        (CopyCode, Zh) => "复制代码",
        (CopyCode, En) => "Copy code",
        (CodeCopied, Zh) => "已复制",
        (CodeCopied, En) => "Copied",
        (CodeHighlightLexical, Zh) => {
            "代码块使用内置词法高亮（Rust / Python / Bash），不启动语言服务器。"
        }
        (CodeHighlightLexical, En) => {
            "Code blocks use the built-in lexer (Rust / Python / Bash); no language server is started."
        }
        (TerminalMenuPaste, Zh) => "粘贴",
        (TerminalMenuPaste, En) => "Paste",
        (TerminalMenuSettings, Zh) => "终端连接…",
        (TerminalMenuSettings, En) => "Terminal connection…",
        (TerminalSettingsTitle, Zh) => "终端连接",
        (TerminalSettingsTitle, En) => "Terminal connection",
        #[cfg(not(target_arch = "wasm32"))]
        (TerminalSettingsLocal, Zh) => "本地终端",
        #[cfg(not(target_arch = "wasm32"))]
        (TerminalSettingsLocal, En) => "Local terminal",
        #[cfg(not(target_arch = "wasm32"))]
        (TerminalSettingsRemote, Zh) => "远程 wss 网关",
        #[cfg(not(target_arch = "wasm32"))]
        (TerminalSettingsRemote, En) => "Remote wss gateway",
        (TerminalSettingsHint, Zh) => "可再次右键该终端标签页修改连接。",
        (TerminalSettingsHint, En) => {
            "Right-click this terminal tab again to change the connection."
        }
        #[cfg(target_arch = "wasm32")]
        (TerminalSettingsWasmOnly, Zh) => "浏览器端只能连接远程网关。",
        #[cfg(target_arch = "wasm32")]
        (TerminalSettingsWasmOnly, En) => "The Web build can only connect to a remote gateway.",
        (TerminalGatewayUrl, Zh) => "网关地址",
        (TerminalGatewayUrl, En) => "Gateway URL",
        (TerminalGatewayProtocol, Zh) => "协议",
        (TerminalGatewayProtocol, En) => "Protocol",
        (TerminalGatewayToken, Zh) => "认证令牌（可选，不保存）",
        (TerminalGatewayToken, En) => "Auth token (optional, not saved)",
        (TerminalGatewayTokenHint, Zh) => "仅用于 ttyd 等协议的握手；重新打开应用后需重新输入。",
        (TerminalGatewayTokenHint, En) => {
            "Used by ttyd-style handshakes; re-enter it after restarting the app."
        }
        (TerminalGatewaySecurity, Zh) => {
            "该网关可在其主机上执行命令，只连接你信任的地址。非本机地址必须使用 wss://。"
        }
        (TerminalGatewaySecurity, En) => {
            "This gateway can run commands on its host. Only connect to trusted endpoints; non-loopback hosts require wss://."
        }
        (TerminalGatewayApply, Zh) => "连接",
        (TerminalGatewayApply, En) => "Connect",
        (TerminalGatewayCancel, Zh) => "取消",
        (TerminalGatewayCancel, En) => "Cancel",
        (TerminalGatewayEmpty, Zh) => "请填写网关地址",
        (TerminalGatewayEmpty, En) => "Enter a gateway URL",
        (TerminalGatewayInvalid, Zh) => "网关地址无效",
        (TerminalGatewayInvalid, En) => "Invalid gateway URL",
        (TerminalGatewayInsecure, Zh) => "非本机网关必须使用 wss://",
        (TerminalGatewayInsecure, En) => "Non-loopback gateways must use wss://",
        (TerminalGatewayCredentials, Zh) => "网关地址不能包含用户名或密码",
        (TerminalGatewayCredentials, En) => "The gateway URL must not contain credentials",
        #[cfg(target_arch = "wasm32")]
        (TerminalWasmHint, Zh) => "wasm版需自己连接远程终端网关，请在本pane右键菜单设置",
        #[cfg(target_arch = "wasm32")]
        (TerminalWasmHint, En) => {
            "The Web build needs a remote terminal gateway; configure it from this pane's right-click menu."
        }
        (MermaidRendering, Zh) => "正在渲染 Mermaid 图…",
        (MermaidRendering, En) => "Rendering Mermaid diagram…",
        (MermaidParseFailed, Zh) => "Mermaid 语法解析失败：",
        (MermaidParseFailed, En) => "Could not parse the Mermaid source: ",
        #[cfg(not(target_arch = "wasm32"))]
        (MermaidSvgFailed, Zh) => "SVG 解析失败：",
        #[cfg(not(target_arch = "wasm32"))]
        (MermaidSvgFailed, En) => "Could not parse the generated SVG: ",
        #[cfg(not(target_arch = "wasm32"))]
        (MermaidImageAllocFailed, Zh) => "无法分配 Mermaid 图像",
        #[cfg(not(target_arch = "wasm32"))]
        (MermaidImageAllocFailed, En) => "Could not allocate the Mermaid image",
        #[cfg(target_arch = "wasm32")]
        (MermaidBrowserUnavailable, Zh) => "浏览器窗口不可用",
        #[cfg(target_arch = "wasm32")]
        (MermaidBrowserUnavailable, En) => "The browser window is unavailable",
        #[cfg(target_arch = "wasm32")]
        (MermaidImageFailed, Zh) => "无法在浏览器中加载 Mermaid SVG",
        #[cfg(target_arch = "wasm32")]
        (MermaidImageFailed, En) => "Could not load the Mermaid SVG in the browser",
        #[cfg(target_arch = "wasm32")]
        (MermaidCanvasFailed, Zh) => "浏览器不支持 2D 画布",
        #[cfg(target_arch = "wasm32")]
        (MermaidCanvasFailed, En) => "The browser does not support a 2D canvas",
        #[cfg(target_arch = "wasm32")]
        (MermaidCanvasReadFailed, Zh) => "无法读取 Mermaid 图像像素",
        #[cfg(target_arch = "wasm32")]
        (MermaidCanvasReadFailed, En) => "Could not read the Mermaid pixels",
        (MermaidInterrupted, Zh) => "Mermaid 渲染任务中断",
        (MermaidInterrupted, En) => "Mermaid rendering was interrupted",
        #[cfg(not(target_arch = "wasm32"))]
        (FolderPickerFailed, Zh) => "无法打开文件夹选择器",
        #[cfg(not(target_arch = "wasm32"))]
        (FolderPickerFailed, En) => "Could not open the folder picker",
        (AttachmentPickerTitle, Zh) => "选择要附加的文本文件",
        (AttachmentPickerTitle, En) => "Choose text files to attach",
        (AttachmentAdd, Zh) => "添加附件",
        (AttachmentAdd, En) => "Add attachment",
        (AttachmentAddDemo, Zh) => "添加附件（演示模型不读取内容）",
        (AttachmentAddDemo, En) => "Add attachment (the demo model does not read it)",
        (AttachmentPickFailed, Zh) => "无法打开文件选择器",
        (AttachmentPickFailed, En) => "Could not open the file picker",
        #[cfg(target_arch = "wasm32")]
        (AttachmentUnavailable, Zh) => "此环境无法读取所选文件",
        #[cfg(target_arch = "wasm32")]
        (AttachmentUnavailable, En) => "This environment cannot read the selected file",
        (AttachmentRemove, Zh) => "移除附件",
        (AttachmentRemove, En) => "Remove attachment",
        (AttachmentTruncated, Zh) => "内容已截断到 512 KiB",
        (AttachmentTruncated, En) => "Content truncated to 512 KiB",
        (AttachmentDemoIgnored, Zh) => "演示模型不会读取附件内容",
        (AttachmentDemoIgnored, En) => "The demo model does not read attachment contents",
        (AttachmentSummary, Zh) => "附件",
        (AttachmentSummary, En) => "Attachments",
        (AttachmentTooMany, Zh) => "附件数量超过上限",
        (AttachmentTooMany, En) => "Too many attachments",
        (AttachmentTooLarge, Zh) => "文件过大，未附加",
        (AttachmentTooLarge, En) => "File too large, not attached",
        (AttachmentEmpty, Zh) => "空文件，未附加",
        (AttachmentEmpty, En) => "Empty file, not attached",
        #[cfg(not(target_arch = "wasm32"))]
        (AttachmentReadFailed, Zh) => "读取附件失败",
        #[cfg(not(target_arch = "wasm32"))]
        (AttachmentReadFailed, En) => "Could not read the attachment",
        (ReplyNoticeImageUnsupported, Zh) => "主模型不支持图片输入，已切换到图片识别提供方",
        (ReplyNoticeImageUnsupported, En) => {
            "The model does not accept images; switched to the image provider"
        }
        (ReplyNoticeImageFallback, Zh) => "图片已由识别提供方转述",
        (ReplyNoticeImageFallback, En) => "The image was transcribed by the provider",
        (ReplyNoticeImageFailed, Zh) => "图片识别失败",
        (ReplyNoticeImageFailed, En) => "Image transcription failed",
        (ReplyNoticeImageMissing, Zh) => "没有可用的图片识别提供方",
        (ReplyNoticeImageMissing, En) => "No image provider is configured",
        (ReplyNoticeDocNativeFailed, Zh) => "主模型未能按文档解析，已切换回退解析",
        (ReplyNoticeDocNativeFailed, En) => {
            "The model could not parse the document; used a fallback parser"
        }
        (ReplyNoticeDocFallback, Zh) => "文档已由解析提供方处理",
        (ReplyNoticeDocFallback, En) => "The document was parsed by the provider",
        (ReplyNoticeDocFailed, Zh) => "文档解析失败",
        (ReplyNoticeDocFailed, En) => "Document parsing failed",
        (ReplyNoticeDocMissing, Zh) => "该文件没有可用解析器",
        (ReplyNoticeDocMissing, En) => "No parser is available for this file",
        (ReplyNoticeDocUploadFailed, Zh) => "文件上传给模型解析失败，改用本地回退",
        (ReplyNoticeDocUploadFailed, En) => {
            "The model's file upload failed; using the local fallback"
        }
        (ReplyNoticePdfRendered, Zh) => "PDF 没有可抽取文本，已渲染页面交给识图",
        (ReplyNoticePdfRendered, En) => {
            "The PDF has no text layer; pages were rendered for image recognition"
        }
        (ReplyNoticePdfRenderFailed, Zh) => "PDF 页面渲染失败，改用文档解析回退",
        (ReplyNoticePdfRenderFailed, En) => {
            "Could not render the PDF pages; using the document parser fallback"
        }
        (ReplyNoticeLocalExtraction, Zh) => "本地文档抽取失败",
        (ReplyNoticeLocalExtraction, En) => "Local document extraction failed",
        (ReplyNoticeLegacy, Zh) => "旧版 Office 文件使用兼容模式抽取，复杂排版可能丢失",
        (ReplyNoticeLegacy, En) => {
            "Legacy Office file extracted in compatibility mode; complex layout may be lost"
        }
        (ReplyNoticeUnsupported, Zh) => "该文件格式没有内置解析器",
        (ReplyNoticeUnsupported, En) => "This file format has no built-in parser",
        (ReplyFailed, Zh) => "请求失败，回复未完成",
        (ReplyFailed, En) => "Request failed; reply incomplete",
        (Regenerate, Zh) => "按原问题重新生成",
        (Regenerate, En) => "Regenerate from the original question",
        (Regenerating, Zh) => "正在重新生成；原回答会保留",
        (Regenerating, En) => "Regenerating; the original reply will be kept",
        (RegenerateRealModel, Zh) => "请先为当前会话选择真实模型，再重新生成。",
        (RegenerateRealModel, En) => "Select a real model for this session before regenerating.",
        (RegenerateBusy, Zh) => "请先完成当前分支的请求或处理掉排队消息，再重新生成。",
        (RegenerateBusy, En) => {
            "Finish this branch’s request or clear its queued messages before regenerating."
        }
        (RegenerateMissingQuestion, Zh) => "原问题为空，无法重新生成。",
        (RegenerateMissingQuestion, En) => {
            "The original question is empty and cannot be regenerated."
        }
        (RegenerateMissingAttachments, Zh) => {
            "历史不保存附件原件。请在输入框重新附上原文件，并发送原问题。"
        }
        (RegenerateMissingAttachments, En) => {
            "History does not keep the original attachments. Reattach them in the composer and send the original question again."
        }
        (RegenerateTargetChanged, Zh) => "原问答已变化，新回答未覆盖历史。",
        (RegenerateTargetChanged, En) => {
            "The original turn changed; the new reply did not overwrite it."
        }
        (RegenerationInterrupted, Zh) => "重新生成已中断；保留原回答",
        (RegenerationInterrupted, En) => "Regeneration interrupted; the original reply was kept",
        (ReplyAlternative, Zh) => "备选回答",
        (ReplyAlternative, En) => "Alternative reply",
        (RegenerateEmptyReply, Zh) => "模型未返回回复正文，已保留原回答。",
        (RegenerateEmptyReply, En) => {
            "The model returned no reply text. The original reply was kept."
        }
        (RegeneratedInBackground, Zh) => "后台重生成已完成",
        (RegeneratedInBackground, En) => " finished regenerating in the background",
        (RequestFailed, Zh) => "请求失败",
        (RequestFailed, En) => "Request failed",
        (ReplyNotSaved, Zh) => "回复未保存",
        (ReplyNotSaved, En) => "Reply not saved",
        (TabDesktop, Zh) => "桌面",
        (TabDesktop, En) => "Desktop",
        (DesktopTitle, Zh) => "桌面操作（agent-desktop）",
        (DesktopTitle, En) => "Desktop control (agent-desktop)",
        (DesktopHint, Zh) => {
            "通过本机的 agent-desktop CLI 让模型读取并操作桌面应用；未启用时模型不会获得该工具。"
        }
        (DesktopHint, En) => {
            "Let the model read and operate desktop apps through the local agent-desktop CLI. When disabled, the model never receives the tool."
        }
        (DesktopWarning, Zh) => {
            "启用后模型可以读取窗口内容和截图，并点击、输入、启动或关闭应用；这些内容可能包含隐私。请只在你信任当前会话时开启。"
        }
        (DesktopWarning, En) => {
            "When enabled, the model can read window contents and screenshots and click, type, launch or close apps. This may include private data; enable it only for sessions you trust."
        }
        #[cfg(not(target_arch = "wasm32"))]
        (DesktopEnable, Zh) => "允许模型使用桌面工具",
        #[cfg(not(target_arch = "wasm32"))]
        (DesktopEnable, En) => "Allow the model to use the desktop tool",
        #[cfg(not(target_arch = "wasm32"))]
        (DesktopExecutable, Zh) => "可执行文件",
        #[cfg(not(target_arch = "wasm32"))]
        (DesktopExecutable, En) => "Executable",
        #[cfg(not(target_arch = "wasm32"))]
        (DesktopExecutableHint, Zh) => "留空则从 PATH 查找 agent-desktop",
        #[cfg(not(target_arch = "wasm32"))]
        (DesktopExecutableHint, En) => "Leave empty to find agent-desktop on PATH",
        #[cfg(not(target_arch = "wasm32"))]
        (DesktopFound, Zh) => "已找到 agent-desktop",
        #[cfg(not(target_arch = "wasm32"))]
        (DesktopFound, En) => "agent-desktop found",
        #[cfg(not(target_arch = "wasm32"))]
        (DesktopNotFound, Zh) => "未找到 agent-desktop；请安装它，或填写可执行文件路径。",
        #[cfg(not(target_arch = "wasm32"))]
        (DesktopNotFound, En) => "agent-desktop not found; install it or set the executable path.",
        #[cfg(target_arch = "wasm32")]
        (DesktopUnavailable, Zh) => "浏览器版无法启动本机进程，桌面工具仅在原生应用可用。",
        #[cfg(target_arch = "wasm32")]
        (DesktopUnavailable, En) => {
            "The browser build cannot start local processes; the desktop tool is available only in the native app."
        }
        (A11ySearch, Zh) => "搜索会话",
        (A11ySearch, En) => "Search sessions",
        (A11yComposer, Zh) => "消息输入框",
        (A11yComposer, En) => "Message input",
        (A11yQuestion, Zh) => "用户问题",
        (A11yQuestion, En) => "User question",
        (A11yAnswer, Zh) => "AI 回复",
        (A11yAnswer, En) => "AI answer",
        (A11yCodeBlock, Zh) => "代码块",
        (A11yCodeBlock, En) => "Code block",
        (A11yGenerating, Zh) => "正在生成回复",
        (A11yGenerating, En) => "Generating reply",
        (A11yShowSidebar, Zh) => "展开侧边栏",
        (A11yShowSidebar, En) => "Show sidebar",
        // Browser accessibility landmark for the dock's ARIA tree.
        #[cfg(target_arch = "wasm32")]
        (A11yPaneTree, Zh) => "分屏与标签页",
        #[cfg(target_arch = "wasm32")]
        (A11yPaneTree, En) => "Panes and tabs",
        #[cfg(target_arch = "wasm32")]
        (A11yPane, Zh) => "窗格",
        #[cfg(target_arch = "wasm32")]
        (A11yPane, En) => "Pane",
    }
}

/// Count label for archive rows; kept here so both languages stay together.
pub(crate) fn archive_session_count(lang: Lang, count: usize) -> String {
    match lang {
        Lang::Zh => format!("{count} 个会话"),
        Lang::En => format!("{count} sessions"),
    }
}

/// Status text shown after archiving one or more sessions in the sidebar.
pub(crate) fn archived_sessions(lang: Lang, count: usize) -> String {
    if count == 1 {
        return t(lang, Key::ArchiveSessionDone).to_owned();
    }
    match lang {
        Lang::Zh => format!("已归档 {count} 个对话"),
        Lang::En => format!("{count} sessions archived"),
    }
}

/// Confirmation text for permanently deleting an archived session.
pub(crate) fn delete_session_prompt(
    lang: Lang,
    title: &str,
    branches: usize,
    total: usize,
) -> String {
    let derived = total.saturating_sub(1);
    match lang {
        Lang::Zh => {
            if derived == 0 {
                format!("永远删除会话「{title}」及其 {branches} 个分支？")
            } else {
                format!("永远删除会话「{title}」及其 {branches} 个分支和 {derived} 个派生会话？")
            }
        }
        Lang::En => {
            let branches = if branches == 1 {
                "its 1 branch".to_owned()
            } else {
                format!("its {branches} branches")
            };
            if derived == 0 {
                format!("Delete session \"{title}\" and {branches} forever?")
            } else {
                let derived = if derived == 1 {
                    "1 derived session".to_owned()
                } else {
                    format!("{derived} derived sessions")
                };
                format!("Delete session \"{title}\", {branches}, and {derived} forever?")
            }
        }
    }
}

/// Confirmation text for permanently deleting an archived workspace. The
/// count includes derived sessions outside the workspace that cascade with it.
pub(crate) fn delete_workspace_prompt(lang: Lang, title: &str, sessions: usize) -> String {
    match lang {
        Lang::Zh => {
            if sessions == 0 {
                format!("永远删除工作区「{title}」？")
            } else {
                format!("永远删除工作区「{title}」及其全部 {sessions} 个会话？")
            }
        }
        Lang::En => {
            if sessions == 0 {
                format!("Delete workspace \"{title}\" forever?")
            } else if sessions == 1 {
                format!("Delete workspace \"{title}\" and its 1 session forever?")
            } else {
                format!("Delete workspace \"{title}\" and all {sessions} sessions forever?")
            }
        }
    }
}

/// Confirmation text for permanently deleting an archived node. Its sessions
/// and derived child sessions cascade with it.
pub(crate) fn delete_node_prompt(lang: Lang, title: &str, sessions: usize) -> String {
    match lang {
        Lang::Zh => {
            if sessions == 0 {
                format!("永远删除节点「{title}」？")
            } else {
                format!("永远删除节点「{title}」及其全部 {sessions} 个会话？")
            }
        }
        Lang::En => {
            if sessions == 0 {
                format!("Delete node \"{title}\" forever?")
            } else if sessions == 1 {
                format!("Delete node \"{title}\" and its 1 session forever?")
            } else {
                format!("Delete node \"{title}\" and all {sessions} sessions forever?")
            }
        }
    }
}

/// Success toast after a permanent session deletion.
pub(crate) fn deleted_session(lang: Lang, title: &str, sessions: usize) -> String {
    let derived = sessions.saturating_sub(1);
    match lang {
        Lang::Zh => {
            if derived == 0 {
                format!("已永远删除会话「{title}」")
            } else {
                format!("已永远删除会话「{title}」及其 {derived} 个派生会话")
            }
        }
        Lang::En => {
            if derived == 0 {
                format!("Permanently deleted session \"{title}\"")
            } else if derived == 1 {
                format!("Permanently deleted session \"{title}\" and 1 derived session")
            } else {
                format!("Permanently deleted session \"{title}\" and {derived} derived sessions")
            }
        }
    }
}

/// Success toast after a permanent workspace deletion.
pub(crate) fn deleted_workspace(lang: Lang, title: &str, sessions: usize) -> String {
    match lang {
        Lang::Zh => {
            if sessions == 0 {
                format!("已永远删除工作区「{title}」")
            } else {
                format!("已永远删除工作区「{title}」及其 {sessions} 个会话")
            }
        }
        Lang::En => {
            if sessions == 0 {
                format!("Permanently deleted workspace \"{title}\"")
            } else if sessions == 1 {
                format!("Permanently deleted workspace \"{title}\" and its 1 session")
            } else {
                format!("Permanently deleted workspace \"{title}\" and its {sessions} sessions")
            }
        }
    }
}

/// Success toast after a permanent node deletion.
pub(crate) fn deleted_node(lang: Lang, title: &str, sessions: usize) -> String {
    match lang {
        Lang::Zh => {
            if sessions == 0 {
                format!("已永远删除节点「{title}」")
            } else {
                format!("已永远删除节点「{title}」及其 {sessions} 个会话")
            }
        }
        Lang::En => {
            if sessions == 0 {
                format!("Permanently deleted node \"{title}\"")
            } else if sessions == 1 {
                format!("Permanently deleted node \"{title}\" and its 1 session")
            } else {
                format!("Permanently deleted node \"{title}\" and its {sessions} sessions")
            }
        }
    }
}

/// Warning shown when transcript files could not be removed after the book
/// itself was updated. The sessions still disappear from the UI.
pub(crate) fn delete_incomplete(lang: Lang, failures: &[String]) -> String {
    format!("{}{}", t(lang, Key::DeleteIncomplete), failures.join("; "))
}

/// Turns an attachment read failure into a localized line for the toast.
pub(crate) fn transcription_error(lang: Lang, error: crate::voice::TranscriptionError) -> String {
    use crate::voice::TranscriptionError;
    let key = match error {
        TranscriptionError::MissingEndpoint => Key::VoiceMissingEndpoint,
        TranscriptionError::MissingKey => Key::VoiceCredentialRequired,
        TranscriptionError::Authentication(_) => Key::VoiceAuthFailed,
        TranscriptionError::RateLimited => Key::VoiceRateLimited,
        TranscriptionError::Http(_) => Key::VoiceHttpFailed,
        TranscriptionError::Network => Key::VoiceNetworkFailed,
        TranscriptionError::AdapterRequest => Key::VoiceRequestInvalid,
        TranscriptionError::AdapterResponse => Key::VoiceResponseInvalid,
    };
    let message = t(lang, key);
    match error {
        TranscriptionError::Authentication(status) | TranscriptionError::Http(status) => {
            format!("{message} (HTTP {status})")
        }
        _ => message.to_owned(),
    }
}

pub(crate) fn attachment_error(lang: Lang, error: &crate::attachments::AttachmentError) -> String {
    use crate::attachments::AttachmentError;
    let clean = |value: &str| value.trim().to_owned();
    let (sep, open, close) = match lang {
        Lang::Zh => ("：", "（", "）"),
        Lang::En => (": ", " (", ")"),
    };
    match error {
        AttachmentError::TooMany { max } => match lang {
            Lang::Zh => format!("{}（最多 {max} 个）", t(lang, Key::AttachmentTooMany)),
            Lang::En => format!("{} (max {max})", t(lang, Key::AttachmentTooMany)),
        },
        AttachmentError::TooLarge { name, bytes } => format!(
            "{}{sep}{}{open}{} KiB{close}",
            t(lang, Key::AttachmentTooLarge),
            clean(name),
            bytes / 1024
        ),
        AttachmentError::Empty { name } => {
            format!("{}{sep}{}", t(lang, Key::AttachmentEmpty), clean(name))
        }
        #[cfg(not(target_arch = "wasm32"))]
        AttachmentError::ReadFailed { name, detail } => {
            let label = t(lang, Key::AttachmentReadFailed);
            if name.trim().is_empty() {
                format!("{label}{sep}{detail}")
            } else {
                format!("{label}{sep}{}{open}{detail}{close}", clean(name))
            }
        }
        #[cfg(target_arch = "wasm32")]
        AttachmentError::Unavailable => t(lang, Key::AttachmentUnavailable).to_owned(),
    }
}

/// One-line list of attached file names shown under a sent message.
pub(crate) fn attachment_summary(lang: Lang, names: &[String]) -> String {
    let (separator, colon) = match lang {
        Lang::Zh => ("、", "："),
        Lang::En => (", ", ": "),
    };
    format!(
        "{}{colon}{}",
        t(lang, Key::AttachmentSummary),
        names.join(separator)
    )
}

/// Renders a stored attachment fallback notice.
pub(crate) fn reply_notice(lang: Lang, notice: &crate::attachment_flow::ReplyNotice) -> String {
    use crate::attachment_flow::NoticeKind;
    let (key, subject_first) = match notice.kind {
        NoticeKind::ImagePrimaryUnsupported => (Key::ReplyNoticeImageUnsupported, true),
        NoticeKind::ImageFallback => (Key::ReplyNoticeImageFallback, false),
        NoticeKind::ImageFallbackFailed => (Key::ReplyNoticeImageFailed, false),
        NoticeKind::ImageNoProvider => (Key::ReplyNoticeImageMissing, false),
        NoticeKind::DocumentNativeFailed => (Key::ReplyNoticeDocNativeFailed, true),
        NoticeKind::DocumentFallback => (Key::ReplyNoticeDocFallback, false),
        NoticeKind::DocumentFallbackFailed => (Key::ReplyNoticeDocFailed, false),
        NoticeKind::DocumentNoParser => (Key::ReplyNoticeDocMissing, false),
        NoticeKind::DocumentUploadFailed => (Key::ReplyNoticeDocUploadFailed, false),
        NoticeKind::PdfRenderedImages => (Key::ReplyNoticePdfRendered, false),
        NoticeKind::PdfRenderFailed => (Key::ReplyNoticePdfRenderFailed, false),
        NoticeKind::LocalExtractionFailed => (Key::ReplyNoticeLocalExtraction, false),
        NoticeKind::LegacyScan => (Key::ReplyNoticeLegacy, false),
        NoticeKind::UnsupportedFormat => (Key::ReplyNoticeUnsupported, false),
        NoticeKind::ReplyInterrupted => (Key::QueueInterrupted, false),
        NoticeKind::ReplyFailed => (Key::ReplyFailed, false),
        NoticeKind::RegenerationInterrupted => (Key::RegenerationInterrupted, false),
        NoticeKind::ReviewFailed => (Key::ReviewFailed, false),
    };
    let label = t(lang, key);
    let subject = notice.subject.trim();
    let detail = notice.detail.trim();
    let (colon, open, close) = match lang {
        Lang::Zh => ("：", "（", "）"),
        Lang::En => (": ", " (", ")"),
    };
    let mut out = if subject.is_empty() {
        label.to_owned()
    } else if subject_first {
        format!("{label}{colon}{subject}")
    } else {
        format!("{subject}{colon}{label}")
    };
    if !detail.is_empty() {
        out.push_str(open);
        out.push_str(detail);
        out.push_str(close);
    }
    out
}

pub(super) fn prompt_title(lang: Lang, prompt: crate::prompts::Prompt) -> &'static str {
    use crate::prompts::Prompt::*;
    let (zh, en) = match prompt {
        Conversation => ("对话补充指引", "Conversation guidance"),
        ConfigAssistant => ("配置助手指引", "Configuration assistant guidance"),
        Review => ("第二模型审阅指引", "Second-model review guidance"),
        ContextReference => ("会话参考资料附加指引", "Conversation reference guidance"),
        FileOnly => ("仅附件消息的默认提问", "Attachment-only default question"),
        ImageReference => ("图片回退识别附加指引", "Image fallback reference guidance"),
        DocumentReference => (
            "文档回退解析附加指引",
            "Document fallback reference guidance",
        ),
        WebSearch => ("搜索工具说明", "Search tool description"),
        WebEmptyQuery => ("空搜索词指引", "Empty search query guidance"),
        WebNoResults => ("无搜索结果指引", "No search results guidance"),
        WebFailure => ("搜索失败指引", "Search failure guidance"),
        WebEvidence => ("搜索结果引用指引", "Search citation guidance"),
        WebRetry => ("搜索工具名纠正", "Search tool name correction"),
        Pane => ("分屏工具说明", "Pane tool description"),
        Desktop => ("桌面操作工具说明", "Desktop tool description"),
        FindSkills => ("发现技能工具说明", "Skill discovery tool description"),
        ReadSkill => ("阅读技能工具说明", "Read skill tool description"),
        PaneSkill => ("分屏控制技能", "Pane control skill"),
        DocumentSkill => ("文档解析技能", "Document parsing skill"),
        VisionSkill => ("图片识别回退技能", "Vision fallback skill"),
        WasmParserSkill => ("Web 文档解析器技能", "Web document parser skill"),
        RepoNodeZh => ("Repo Node 模板（中文）", "Repo Node template (Chinese)"),
        RepoNodeEn => ("Repo Node 模板（英文）", "Repo Node template (English)"),
    };
    match lang {
        Lang::Zh => zh,
        Lang::En => en,
    }
}

/// Hover text for a composer attachment chip.
pub(crate) fn attachment_hover(lang: Lang, name: &str, bytes: u64, truncated: bool) -> String {
    let mut text = match lang {
        Lang::Zh => format!("{name}\n{bytes} 字节"),
        Lang::En => format!("{name}\n{bytes} bytes"),
    };
    if truncated {
        text.push('\n');
        text.push_str(t(lang, Key::AttachmentTruncated));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn languages_differ_for_key_labels() {
        for key in [Key::More, Key::AddProvider, Key::ConnectOrUpdate] {
            assert_ne!(t(Lang::Zh, key), t(Lang::En, key));
        }
    }
}
