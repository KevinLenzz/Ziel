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

impl Lang {
    /// Maps a system or browser locale to a supported UI language. Chinese
    /// locales (`zh_CN.UTF-8`, `zh-Hans-CN`, ...) select Chinese; every other
    /// locale, including the `C`/`POSIX` fallback, selects English.
    pub(crate) fn from_locale(locale: &str) -> Self {
        if locale.trim().to_ascii_lowercase().starts_with("zh") {
            Self::Zh
        } else {
            Self::En
        }
    }

    /// Default for a fresh profile. Existing `Book`/TOML language choices win;
    /// this is consulted only when no persisted language exists. Tests use a
    /// deterministic Chinese fallback so layout assertions do not depend on the
    /// developer machine's locale.
    pub(crate) fn detect() -> Self {
        #[cfg(test)]
        {
            Self::Zh
        }
        #[cfg(all(not(test), target_arch = "wasm32"))]
        {
            browser_locale().map_or(Self::En, |locale| Self::from_locale(&locale))
        }
        #[cfg(all(not(test), not(target_arch = "wasm32")))]
        {
            native_locale().map_or(Self::En, |locale| Self::from_locale(&locale))
        }
    }
}

#[cfg(all(not(test), not(target_arch = "wasm32")))]
fn native_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"]
        .into_iter()
        .find_map(|key| {
            std::env::var(key).ok().and_then(|value| {
                value
                    .split(':')
                    .map(str::trim)
                    .find(|part| !part.is_empty())
                    .map(str::to_owned)
            })
        })
}

#[cfg(all(not(test), target_arch = "wasm32"))]
fn browser_locale() -> Option<String> {
    let navigator = web_sys::window()?.navigator();
    navigator
        .language()
        .or_else(|| navigator.languages().get(0).as_string())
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
    DefaultChatTitle,
    StorageResetAction,
    StorageResetTitle,
    StorageResetWarning,
    StorageResetNo,
    StorageResetYes,
    StorageResetDone,
    StorageResetFailed,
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
    ApprovalTitle,
    ApprovalHint,
    ApprovalCommand,
    ApprovalCwd,
    ApprovalAllow,
    ApprovalDeny,
    ExportJsonl,
    ExportJsonlDone,
    ExportJsonlFailed,
    ExportJsonlEmpty,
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
    ViewBrowser,
    #[cfg(any(target_os = "linux", target_arch = "wasm32"))]
    BrowserAddress,
    #[cfg(any(target_os = "linux", target_arch = "wasm32"))]
    BrowserInvalidAddress,
    #[cfg(target_os = "linux")]
    BrowserGo,
    #[cfg(target_os = "linux")]
    BrowserBack,
    #[cfg(target_os = "linux")]
    BrowserForward,
    #[cfg(target_os = "linux")]
    BrowserReload,
    #[cfg(target_os = "linux")]
    BrowserPage,
    #[cfg(target_os = "linux")]
    BrowserRendererFailed,
    #[cfg(target_os = "linux")]
    BrowserNavigationBlocked,
    #[cfg(target_os = "linux")]
    BrowserDisplayUnavailable,
    #[cfg(target_arch = "wasm32")]
    BrowserNewTab,
    #[cfg(target_arch = "wasm32")]
    BrowserOpenFailed,
    #[cfg(target_arch = "wasm32")]
    BrowserWebFallback,
    #[cfg(not(target_arch = "wasm32"))]
    BrowserEngineUnavailable,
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
    TabSkills,
    SkillsTitle,
    SkillsHint,
    SkillsBuiltin,
    SkillsLocal,
    SkillsAdd,
    SkillsName,
    SkillsSummary,
    SkillsBody,
    SkillsRemove,
    SkillsImport,
    SkillsImportEmpty,
    SkillsImportDone,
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
    TabMcp,
    McpTitle,
    McpHint,
    McpAdd,
    McpEnabled,
    McpName,
    McpCommand,
    McpArgs,
    McpUrl,
    McpBearer,
    McpReadOnly,
    McpStdioWasm,
    McpRemove,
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
    #[cfg(not(target_arch = "wasm32"))]
    KeyringUnavailable,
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

mod en;
mod messages;
#[cfg(test)]
mod tests;
mod zh;

pub(crate) use messages::prompt_title;
pub(crate) use messages::{
    archive_session_count, archived_sessions, attachment_error, attachment_hover,
    attachment_summary, delete_incomplete, delete_node_prompt, delete_session_prompt,
    delete_workspace_prompt, deleted_node, deleted_session, deleted_workspace, reply_notice,
    transcription_error,
};

pub(crate) fn t(lang: Lang, key: Key) -> &'static str {
    match lang {
        Lang::Zh => zh::t(key),
        Lang::En => en::t(key),
    }
}
