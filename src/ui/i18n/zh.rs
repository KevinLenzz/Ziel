use super::Key;

pub(crate) fn t(key: Key) -> &'static str {
    use Key::*;
    match key {
        More => "更多",
        BackToChat => "返回主对话",
        TabMemory => "记忆",
        TabModels => "模型",
        TabArchive => "归档",
        ArchiveTitle => "归档管理",
        ArchiveHint => {
            "归档的会话、节点和工作区保留历史与文件，恢复后回到侧边栏；永远删除会移除全部对话记录。"
        }
        ArchiveWorkspaces => "已归档工作区",
        ArchiveNodes => "已归档节点",
        ArchiveSessions => "已归档会话",
        ArchiveRestore => "恢复",
        ArchiveRestoreAll => "全部恢复",
        ArchiveDelete => "永远删除",
        ArchiveDeleteWorkspaceTitle => "永远删除工作区",
        ArchiveDeleteNodeTitle => "永远删除节点",
        ArchiveDeleteSessionTitle => "永远删除会话",
        ArchiveDeleteWarning => "此操作会删除全部对话记录，无法撤销。",
        ArchiveDeleteWorktreeNote => "Git worktree 文件仍保留在磁盘上。",
        ArchiveDeleteConfirm => "确认永远删除",
        ArchiveLastSession => "至少要保留一个会话；请先新建会话再删除",
        DeleteIncomplete => "会话已移除，但部分对话记录未能删除：",
        ArchiveEmpty => "暂无归档",
        ArchiveWorkspaceArchived => "所在工作区已归档",
        ArchiveSessionDone => "对话已归档",
        ArchiveWorkspaceDone => "工作区已归档",
        ArchiveNodeDone => "节点已归档",
        TabShortcuts => "快捷键",
        TabConfig => "配置文件",
        Language => "语言",
        Theme => "主题",
        ThemeToggleTitle => "侧边栏切换主题",
        ThemeToggleHint => {
            "侧边栏底部的浅色／深色按钮会在下面两套主题之间切换；当前主题由上方卡片选择。"
        }
        ThemeLight => "浅色主题",
        ThemeDark => "深色主题",
        FontSize => "界面字号",
        FontSizeSmall => "小",
        FontSizeStandard => "标准",
        FontSizeLarge => "大",
        FontSizeExtraLarge => "特大",
        DefaultModel => "新会话默认模型",
        Providers => "供应商（OpenAI 兼容端点）",
        ProvidersHelp => {
            "「连接／更新」只请求该端点的模型目录，不发送对话。可填写本机 OpenAI 兼容端点（如 http://127.0.0.1:11434/v1）；浏览器会直接连接它，不经过页面服务器。基址和密钥分别保存；更换基址时请重新填写密钥。"
        }
        LocalDemoNoModel => "未选择模型（本地演示）",
        ModelsNotDiscovered => "暂无模型，请到「更多 → 模型」连接供应商。",
        ModelsCached => "显示此端点上次发现的模型（未重新验证）",
        SelectedModelUnavailable => "所选模型不可用，请连接其原端点或选择其他模型；未发送对话。",
        ModelBaseUrl => "API 基址",
        ModelEndpointDuplicate => "API 基址重复，请只保留一条配置。",
        NativeSettingsStorage => "设置（含 API 密钥）保存在本机用户专用的配置文件中，不加密。",
        SettingsNotSaved => "设置未保存",
        Provider => "供应商",
        ConnectOrUpdate => "连接/更新",
        Remove => "移除",
        AddProvider => "添加供应商",
        WasmCors => {
            "浏览器直接连接用户配置的端点（包括本机 localhost）；端点需要允许本页面来源的 CORS 请求。"
        }
        ModelsFooter => {
            "兼容端点提供文本生成；会话可向模型暴露联网搜索工具；其他工具及未声明的思考选项不执行。"
        }
        NewSession => "创建会话",
        DefaultChatTitle => "新对话",
        StorageResetAction => "删除数据…",
        StorageResetTitle => "删除存储数据",
        StorageResetWarning => "警告：此操作删除数据后无法恢复",
        StorageResetNo => "否",
        StorageResetYes => "是",
        StorageResetDone => "存储数据已删除；请重启 Ziel",
        StorageResetFailed => "删除存储数据失败",
        NewWorkspace => "创建命名工作区",
        Merge => "合并独立 worktree",
        Manage => "会话管理",
        CreateChatSession => "创建 Chat 会话",
        CreateWorkspace => "创建工作区",
        CreateSession => "创建会话",
        NewNode => "新建节点",
        CreateNode => "创建节点",
        CreateNodeHint => "创建节点",
        NodeName => "节点名",
        NodeNameHint => "必填，例如 编辑器内核",
        NodeFolder => "子文件夹",
        NodeFolderHint => "相对工作区根目录，例如 crates/core；填 . 表示工作区根目录",
        NodePrompt => "节点提示词",
        NodePromptHint => "必填，会加入该节点下所有会话的上下文",
        NodeRepo => "Git 仓库节点",
        NodeRepoHint => "启用 worktree、Diff 和分支；普通节点与 Chat 不显示这些功能",
        NodeTemplateTitle => "选择模板（可选）",
        NodeTemplateHint => "点击模板只填充节点提示词，不改动节点名和子文件夹",
        NodeTemplateBuiltinHint => "Repo Node：Git 仓库节点的内置提示词",
        NodeTemplateName => "模板名称",
        NodeTemplateNameHint => "例如 代码审查",
        NodeTemplatePrompt => "模板提示词",
        NodeTemplatePromptHint => "点击该模板时填入节点提示词",
        NodeTemplateAdd => "新增模板",
        NodeTemplateAddTitle => "自定义模板",
        NodeTemplateDelete => "删除模板",
        NodeTemplateDuplicate => "模板名已存在",
        NodeTemplateRequired => "模板名称和提示词均为必填",
        NodeErrorMissingName => "请填写节点名",
        NodeErrorMissingFolder => "请填写子文件夹",
        NodeErrorMissingPrompt => "请填写节点提示词",
        NodeErrorFolderAbsolute => "子文件夹必须是相对路径",
        NodeErrorFolderEscapes => "子文件夹不能包含 .. 或跳出工作区",
        NodeErrorFolderBackslash => "请用 / 分隔子文件夹",
        NodeErrorDuplicate => "该工作区已有同名节点",
        NodeErrorUnavailable => "无法创建节点",
        NodeCreated => "已创建节点",
        NodeLabel => "节点",
        NodeRepoTools => "Git 仓库节点：启用 worktree、Diff 与分支",
        ConfigTitle => "编辑配置",
        ConfigHint => {
            "所有设置以层级 TOML 保存。桌面版直接编辑文件后会在保存时热重载；浏览器版保存在当前标签页的 sessionStorage。"
        }
        ConfigStorage => "存储位置",
        ConfigReload => "从存储重新载入",
        ConfigSave => "保存并应用",
        ConfigLoadExternal => "载入外部文件",
        ConfigKeepMine => "保留我的编辑并保存",
        ConfigConflict => "存储中的配置已在外部修改；你的编辑尚未保存。",
        ConfigSaved => "配置已保存并应用",
        ConfigReloaded => "配置已热重载",
        ConfigLoaded => "已从 TOML 载入配置",
        ConfigGenerated => "已生成配置文件",
        ConfigMissing => "配置文件不存在；保存会重新创建",
        ConfigAiTitle => "AI 配置助手",
        ConfigAiHint => {
            "使用当前会话所选模型修改配置；发送会将编辑器中的完整 TOML（含密钥）交给该提供方。结果先进入编辑器，校验通过后才能保存。"
        }
        ConfigAiRequest => "修改要求",
        ConfigAiRequestHint => "例如：把字号改成 18，并给联网搜索加一个提供方",
        ConfigAiModel => "使用模型",
        ConfigAiNoModel => {
            "当前会话没有可用的真实模型；请先在「更多 → 模型」或对话 AI 配置中选择。"
        }
        ConfigAiSend => "请 AI 修改",
        ConfigAiStop => "停止",
        ConfigAiRunning => "AI 正在生成配置…",
        ConfigAiOutput => "AI 原始输出",
        ConfigAiApply => "应用 AI 结果",
        ConfigAiLoaded => "AI 结果已载入编辑器；请检查后保存",
        ConfigAiFailed => "AI 配置请求失败",
        ConfigAiNeedRequest => "请先输入修改要求",
        ConfigAiTooLarge => "配置过大，暂不支持 AI 修改；请手动编辑或精简脚本",
        DiffRepoOnly => "Diff 视图仅用于 Git 仓库节点",
        ApprovalTitle => "命令审批",
        ApprovalHint => "模型请求运行一条本地 shell 命令。批准只对本次命令有效。",
        ApprovalCommand => "命令",
        ApprovalCwd => "工作目录",
        ApprovalAllow => "允许一次",
        ApprovalDeny => "拒绝",
        ExportJsonl => "复制会话 JSONL",
        ExportJsonlDone => "会话事件已复制到剪贴板",
        ExportJsonlFailed => "导出会话失败",
        ExportJsonlEmpty => "当前分支没有可导出的事件",
        Ownership => "归属",
        Cancel => "取消",
        Close => "关闭",
        SplitLeft => "向左分割",
        SplitRight => "向右分割",
        SplitUp => "向上分割",
        SplitDown => "向下分割",
        PickView => "选择视图",
        PickViewHint => "选择该 pane 中显示的视图",
        ViewDiff => "Diff 视图",
        ViewConversation => "对话",
        JumpLatestQuestion => "跳到最新用户消息的开头",
        JumpLatestAnswer => "跳到最新 AI 回复的开头",
        JumpConversationBottom => "跳到对话底部",
        FollowLatestOutput => "跟踪最新输出",
        QueuedMessages => "排队消息",
        QueueClearAll => "清空全部",
        QueueEdit => "编辑",
        QueueSaveEdit => "保存修改",
        QueueSteer => "引导",
        QueueSteerHint => "在下一次工具批次完成后发送这条消息；没有工具时等当前回复结束。",
        QueueSendNow => "立即发送",
        QueueSendNowHint => "停止接收当前回复并保留已收到的内容，然后优先发送这条消息。",
        QueuePaused => "队列已暂停；点「立即发送」继续。",
        QueueFull => "排队消息已达到数量或大小上限，草稿未清除。",
        QueueEditInvalid => "消息为空或超过队列大小上限，修改未保存。",
        QueueInterrupted => "回复已中断",
        QueueInsteadOfSend => "加入消息队列",
        ReasoningInProgress => "推理中",
        ReasoningDetails => "推理过程",
        ReasoningHidden => "思维链隐藏",
        ReasoningSource => "仅显示供应商返回的推理文本或摘要。",
        ReasoningTruncated => "推理文本过长，仅显示开头。",
        ViewTerminal => "终端视图",
        ViewFiles => "文件树视图",
        ViewUsage => "用量视图",
        ViewBrowser => "浏览器",
        #[cfg(any(target_os = "linux", target_arch = "wasm32"))]
        BrowserAddress => "地址",
        #[cfg(any(target_os = "linux", target_arch = "wasm32"))]
        BrowserInvalidAddress => "请输入有效且不含用户名或密码的 HTTP 或 HTTPS 地址。",
        #[cfg(target_os = "linux")]
        BrowserGo => "打开",
        #[cfg(target_os = "linux")]
        BrowserBack => "后退",
        #[cfg(target_os = "linux")]
        BrowserForward => "前进",
        #[cfg(target_os = "linux")]
        BrowserReload => "刷新",
        #[cfg(target_os = "linux")]
        BrowserPage => "网页。按 Esc 将焦点移出网页。",
        #[cfg(target_os = "linux")]
        BrowserRendererFailed => "浏览器已停止。重新打开该地址可重启浏览器。",
        #[cfg(target_os = "linux")]
        BrowserNavigationBlocked => "浏览器已阻止打开不支持的地址。",
        #[cfg(target_os = "linux")]
        BrowserDisplayUnavailable => "浏览器需要 X11 或 XWayland 显示服务。",
        #[cfg(target_arch = "wasm32")]
        BrowserNewTab => "在新标签页打开",
        #[cfg(target_arch = "wasm32")]
        BrowserOpenFailed => "浏览器无法打开新标签页。",
        #[cfg(target_arch = "wasm32")]
        BrowserWebFallback => "Ziel 网页版将在新的浏览器标签页中打开网页。",
        #[cfg(not(target_arch = "wasm32"))]
        BrowserEngineUnavailable => "此构建未附带 Servo 浏览器引擎。",
        PaneTooSmall => "空间不足，无法再分割",
        ChooseFolder => "选择文件夹…",
        FolderPickUnavailable => "浏览器无法读取本机文件夹路径，请直接输入路径或使用桌面版。",
        FileTreeEmpty => "工作区没有可显示的文件。",
        FileTreeUnavailable => "浏览器无法扫描本机工作区文件；文件树仅在原生桌面可用。",
        OpenFile => "打开",
        ViewMarkdown => "Markdown 视图",
        ViewEditor => "文本编辑器",
        EditorSave => "保存",
        EditorSaveHint => "Ctrl+S",
        EditorSaved => "文件已保存",
        EditorSaveFailed => "无法保存文件",
        EditorUnsaved => "有未保存的修改",
        TabPrompts => "内置 AI 提示词",
        TabSkills => "Skills",
        SkillsTitle => "Skills",
        SkillsHint => {
            "内置 skill 随应用编译；本地 skill 保存在共享配置中，原生和浏览器都可使用。输入框中的 /skills 可快速选择。"
        }
        SkillsBuiltin => "内置 skill",
        SkillsLocal => "本地 skill",
        SkillsAdd => "添加本地 skill",
        SkillsName => "名称",
        SkillsSummary => "摘要",
        SkillsBody => "正文（Markdown）",
        SkillsRemove => "删除",
        SkillsImport => "从文件导入",
        SkillsImportEmpty => "所选文件没有可用的 Markdown/文本内容",
        SkillsImportDone => "已导入本地 skill",
        TabOrchestration => "模型编排",
        OrchestrationHint => {
            "主模型先回答；启用审阅后，指定模型再给出意见。审阅方只收到本次原始提问和最多 16 KiB 的主回答摘录，其中仍可能包含主回答引用的私密内容。不会附带历史、附件原件或工具权限；会产生额外调用。"
        }
        OrchestrationAsk => "与 AI 配置编排",
        OrchestrationExample => "请为当前会话配置第二模型审阅。先按目录填写我指定的模型：",
        ReviewHeading => "第二模型审阅",
        ReviewFailed => "审阅模型未完成",
        ReviewUnavailable => "审阅模型不在已配置端点的发现目录中，请更换或关闭审阅",
        ConfigAskInProgress => "配置助手正在运行；请先完成或取消当前请求。",
        ConfigProposalStale => "生成期间配置或编辑器已变化；草稿未被覆盖，请重新请求 AI。",
        PromptEditorSettingsHint => {
            "在主界面的编辑器中修改提示词。保存后，修改将写入配置文件并用于后续请求。"
        }
        PromptEditorEdit => "编辑",
        PromptEditorResetDraft => "载入内置默认值",
        PromptEditorResetHint => "用内置默认值替换草稿；保存后才生效。",
        PromptEditorConflict => "配置中的提示词已更改。草稿仍在，但须重新载入当前配置后才能保存。",
        PromptEditorReload => "丢弃草稿并重新载入",
        PromptEditorSaved => "提示词已保存",
        PromptEditorSaveFailed => "无法保存提示词",
        #[cfg(not(target_arch = "wasm32"))]
        EditorReadFailed => "无法读取该文件",
        #[cfg(not(target_arch = "wasm32"))]
        EditorTooLarge => "文件过大，无法在编辑器中打开",
        #[cfg(not(target_arch = "wasm32"))]
        EditorBinary => "该文件不是 UTF-8 文本",
        EditorUnavailable => "无法在本机打开该文件",
        MarkdownReadFailed => "无法读取 Markdown 文件",
        #[cfg(not(target_arch = "wasm32"))]
        MarkdownTooLarge => "Markdown 文件超过 512 KiB，未打开",
        ShortcutHelp => "快捷键一览",
        ShortcutRebind => "更改",
        ShortcutReset => "恢复默认快捷键",
        ShortcutPress => "按下新的按键组合，Esc 取消",
        ShortcutConflict => "该组合已被其他操作占用",
        ShortcutToggleSidebar => "展开或固定侧边栏",
        ShortcutOpenMore => "打开「更多」",
        ShortcutNewSession => "新建会话",
        ShortcutNewWorkspace => "新建工作区",
        ShortcutClosePane => "关闭当前 pane",
        ShortcutSplitRight => "向右分割",
        ShortcutSplitDown => "向下分割",
        ShortcutOpenTerminal => "在分割 pane 中打开终端",
        ShortcutOpenFiles => "在分割 pane 中打开文件树",
        ShortcutOpenDiff => "在分割 pane 中打开 Diff",
        ShortcutOpenUsage => "在分割 pane 中打开用量",
        ShortcutFocusComposer => "聚焦消息输入框",
        ShortcutHelpAction => "显示本快捷键一览",
        DismissSavedImage => "关闭保存提示",
        MathRenderFailed => "无法渲染该公式",
        StreamingCode => "正在生成代码块…",
        StreamingMermaid => "正在生成 Mermaid 图…",
        StreamingMath => "正在生成公式…",
        TabCode => "代码块",
        TabFileTree => "文件树",
        TabEditor => "编辑器",
        TabWeb => "联网",
        WebProvidersTitle => "Web 搜索与抓取提供方",
        WebProvidersHint => {
            "每个提供方由一个可编辑的 Rhai 适配脚本控制：脚本构建请求并解析响应，网络请求由 Ziel 执行。脚本中的 ctx 包含 query/url/count/endpoint/api_key。浏览器端需要端点允许 CORS。会话开启「联网搜索」后，模型会得到 web_search 工具，并在需要时调用第一个已填写密钥的搜索提供方。"
        }
        WebSearchTitle => "搜索提供方",
        WebFetchTitle => "网页抓取提供方",
        WebAddProvider => "添加提供方",
        WebDelete => "删除",
        WebOpenScript => "编辑 Rhai 适配脚本",
        WebEndpoint => "端点",
        WebApiSecret => "API 密钥",
        WebAdapterGuide => "适配器编写规则",
        AdapterDocs => "适配器文档",
        AdapterDocsHint => "查看宿主函数、ctx/response 字段与配置方法",
        AdapterCrudHint => {
            "每个提供方都是一段可新建、编辑、删除的 Rhai 适配脚本；保存前会校验，失败时保留编辑内容。"
        }
        WebTest => "测试",
        WebTestUrl => "测试抓取 URL",
        WebTestUrlHint => {
            "「测试」会用这个页面调用抓取提供方；Tavily Extract 的端点字段是 API 地址，不是要抓取的网页。浏览器端需要该页面允许 CORS。"
        }
        WebTestUrlMissing => "请先填写测试抓取 URL",
        WebTestEmpty => "请求成功，但没有返回结果；请检查测试 URL 或适配脚本",
        WebTestRunning => "正在请求…",
        WebTestDone => "返回结果数",
        WebTestFailed => "测试失败",
        TabVoice => "语音",
        VoiceProvidersTitle => "语音输入提供方",
        VoiceProvidersHint => {
            "每个提供方由一个可编辑的 Rhai 适配脚本控制：脚本构建上传请求并解析识别结果，录音与网络请求由 Ziel 执行。原生用 parec／arecord／pw-record 录制 WAV，浏览器用 MediaRecorder（通常是 WebM/Opus）；脚本通过 ctx.mime／ctx.format 适配格式。麦克风识别出的文字会写入输入框，不会自动发送。"
        }
        TabImages => "图片",
        ImageProvidersTitle => "图片识别提供方",
        ImageProvidersHint => {
            "主模型可以先直接看图；模型不支持或拒绝图片时，Ziel 会自动调用当前激活的提供方把图片转成文本。每个提供方由 Rhai 脚本驱动，内置脚本适配 OpenAI-compatible 的 base/key/model。"
        }
        TabDocs => "文档",
        TabMcp => "MCP",
        McpTitle => "Model Context Protocol 服务器",
        McpHint => {
            "stdio 服务器仅桌面版可启动。本机 MCP 请以 HTTP 方式运行并填写 URL（如 http://127.0.0.1:3000/mcp）；浏览器会直接连接本机，不经过页面服务器，但需要端点允许 CORS；HTTPS 页面连接 http://localhost 还可能受混合内容策略影响。"
        }
        McpAdd => "添加 MCP 服务器",
        McpEnabled => "启用",
        McpName => "名称",
        McpCommand => "命令（stdio）",
        McpArgs => "参数（每行一个）",
        McpUrl => "HTTP 端点",
        McpBearer => "Bearer 令牌",
        McpReadOnly => "只读服务器（计划/接受编辑权限也可调用）",
        McpStdioWasm => {
            "浏览器版不能启动本地 stdio 进程；请在本地以 HTTP 方式运行该 MCP 服务器并填写其 URL（本机 HTTP 直连，不经过页面服务器）。"
        }
        McpRemove => "删除",
        DocProvidersTitle => "文档解析提供方",
        DocProvidersHint => {
            "文档优先交给模型服务商自带的文件解析；不可用或被拒绝时才本地抽取，PDF 无文本层会渲染为图片识图，最后才使用这里按扩展名匹配的自定义 Rhai 解析脚本。"
        }
        ActiveProvider => "当前激活",
        ProviderName => "名称",
        ProviderModel => "模型",
        DocExtensions => "处理扩展名",
        AdapterProviderMissing => "该适配器的提供方已不存在",
        ScriptSaved => "适配脚本已保存",
        ScriptInvalid => "适配脚本校验失败",
        #[cfg(not(target_arch = "wasm32"))]
        KeyringUnavailable => {
            "系统钥匙串不可用；API 密钥只在本次运行的内存中，重启后需要重新输入。请解锁 GNOME Keyring/KWallet 后重试。"
        }
        WasmSecretsHint => {
            "设置和历史仅在当前标签页暂存；API 密钥只保存在当前页面内存，刷新或关闭标签页后需要重新输入，不会写入配置或浏览器持久存储。浏览器直接连接你填写的端点（包括本机 localhost），端点需允许页面来源的 CORS。"
        }
        JsWasmOnly => "原生构建不内置 JS 引擎；eval_js 仅在 wasm 构建可用。",
        JsWasmAvailable => "wasm 构建可通过 eval_js 调用在线解析脚本。",
        VoiceLanguage => "识别语言",
        VoiceLanguageHint => "例如 zh、en；留空表示自动识别。脚本通过 ctx.language 读取。",
        VoiceLanguageAuto => "自动",
        VoiceAddProvider => "添加语音提供方",
        VoiceAdapterGuide => "语音适配器编写规则",
        ImageAdapterGuide => "图片适配器编写规则",
        DocAdapterGuide => "文档适配器编写规则",
        VoiceActive => "当前使用",
        VoiceTest => "测试",
        VoiceTestRunning => "正在发送测试音频…",
        VoiceTestDone => "识别字符数",
        VoiceTestEmpty => {
            "请求成功，但静音样本没有返回文字；请检查端点与解析脚本，真实识别请用麦克风验证"
        }
        VoiceTestFailed => "语音测试失败",
        VoiceTestHint => {
            "「测试」发送 1 秒静音 WAV，只验证端点、密钥、CORS 与解析；真实识别效果请点输入框旁的麦克风。"
        }
        VoiceMicIdle => "语音输入",
        VoiceMicStarting => "正在请求麦克风权限…",
        VoiceMicRecording => "停止录音并转写",
        VoiceMicStopping => "正在结束录音…",
        VoiceMicTranscribing => "正在转写…",
        VoiceMicStart => "正在录音；再次点击麦克风按钮结束并转写",
        VoiceMicCancel => "已取消语音输入",
        VoiceMicNoProvider => "未配置语音提供方，请在「更多 → 语音」中添加或填写密钥",
        VoiceMicEmpty => "没有识别到语音，请重试",
        VoiceMicTooLong => "录音已达到 2 分钟上限，正在转写",
        VoiceMicDone => "语音已写入输入框",
        VoiceMicFailed => "语音转写失败",
        VoiceMissingEndpoint => "请在「更多 → 语音」中填写语音服务端点。",
        VoiceCredentialRequired => "语音服务尚未配置 API 密钥，请在「更多 → 语音」中填写。",
        VoiceAuthFailed => "语音服务拒绝了鉴权，请在「更多 → 语音」中检查 API 密钥和权限。",
        VoiceRateLimited => "语音服务达到请求或配额限制，请稍后重试或检查服务配额。",
        VoiceHttpFailed => "语音服务未接受请求，请检查端点和服务状态。",
        VoiceNetworkFailed => "无法连接语音服务，请检查网络和服务端点。",
        VoiceRequestInvalid => "无法构造语音请求，请检查端点和 Rhai 适配脚本。",
        VoiceResponseInvalid => "语音服务响应解析失败，请检查 Rhai 适配脚本与服务响应格式。",
        VoiceInterrupted => "录音或转写已中断",
        ConfigWebSearch => "联网搜索",
        ConfigWebSearchHint => {
            "向模型暴露 web_search 工具（需模型支持工具调用）；模型需要外部事实时会调用「更多 → 联网」中的搜索提供方"
        }
        ConfigWorkspaceToolsHint => {
            "计划：只读文件工具；接受编辑：可写文件；自动/完全控制：额外允许本机 shell（未沙箱，继承应用权限）"
        }
        ConfigWorkspaceToolsUnavailable => "浏览器版不提供本机 shell 或文件工具；请使用桌面版。",
        ConfigOn => "开",
        ConfigOff => "关",
        EditorWrapTitle => "长行显示",
        EditorWrapHint => {
            "软换行按编辑区宽度折行，折行部分不编号；优先整行保持逻辑行完整并水平滚动。"
        }
        EditorWrapSoft => "软换行（wrap）",
        EditorWrapPreferLine => "优先整行（prefer line）",
        FileTreeExpandAll => "全部展开",
        FileTreeCollapseAll => "全部折叠",
        FileTreeDefaultTitle => "默认展开状态",
        FileTreeDefaultHint => "新建的文件树按此状态打开；视图顶部的按钮只影响当前文件树。",
        FileTreeDefaultExpanded => "全部展开",
        FileTreeDefaultCollapsed => "全部折叠",
        CodeThemeTitle => "代码块主题",
        CodeThemeHint => "与应用主题分开设置，只控制代码块的高亮色、底色和边框。",
        CodePreview => "预览",
        CodePresetCustom => "自定义",
        CodeColorBackground => "底色",
        CodeColorBorder => "边框",
        CodeColorSelection => "选区",
        CodeColorText => "正文",
        CodeColorKeyword => "关键字",
        CodeColorFunction => "函数",
        CodeColorType => "类型",
        CodeColorVariable => "变量",
        CodeColorString => "字符串",
        CodeColorNumber => "数字",
        CodeColorComment => "注释",
        CodeColorOperator => "运算符",
        CodeColorDecorator => "装饰器／属性",
        CopyCode => "复制代码",
        CodeCopied => "已复制",
        CodeHighlightLexical => {
            "代码块使用内置词法高亮（Rust / Python / Bash），不启动语言服务器。"
        }
        TerminalMenuPaste => "粘贴",
        TerminalMenuSettings => "终端连接…",
        TerminalSettingsTitle => "终端连接",
        #[cfg(not(target_arch = "wasm32"))]
        TerminalSettingsLocal => "本地终端",
        #[cfg(not(target_arch = "wasm32"))]
        TerminalSettingsRemote => "远程 wss 网关",
        TerminalSettingsHint => "可再次右键该终端标签页修改连接。",
        #[cfg(target_arch = "wasm32")]
        TerminalSettingsWasmOnly => "浏览器端只能连接远程网关。",
        TerminalGatewayUrl => "网关地址",
        TerminalGatewayProtocol => "协议",
        TerminalGatewayToken => "认证令牌（可选，不保存）",
        TerminalGatewayTokenHint => "仅用于 ttyd 等协议的握手；重新打开应用后需重新输入。",
        TerminalGatewaySecurity => {
            "该网关可在其主机上执行命令，只连接你信任的地址。非本机地址必须使用 wss://。"
        }
        TerminalGatewayApply => "连接",
        TerminalGatewayCancel => "取消",
        TerminalGatewayEmpty => "请填写网关地址",
        TerminalGatewayInvalid => "网关地址无效",
        TerminalGatewayInsecure => "非本机网关必须使用 wss://",
        TerminalGatewayCredentials => "网关地址不能包含用户名或密码",
        #[cfg(target_arch = "wasm32")]
        TerminalWasmHint => "wasm版需自己连接远程终端网关，请在本pane右键菜单设置",
        MermaidRendering => "正在渲染 Mermaid 图…",
        MermaidParseFailed => "Mermaid 语法解析失败：",
        #[cfg(not(target_arch = "wasm32"))]
        MermaidSvgFailed => "SVG 解析失败：",
        #[cfg(not(target_arch = "wasm32"))]
        MermaidImageAllocFailed => "无法分配 Mermaid 图像",
        #[cfg(target_arch = "wasm32")]
        MermaidBrowserUnavailable => "浏览器窗口不可用",
        #[cfg(target_arch = "wasm32")]
        MermaidImageFailed => "无法在浏览器中加载 Mermaid SVG",
        #[cfg(target_arch = "wasm32")]
        MermaidCanvasFailed => "浏览器不支持 2D 画布",
        #[cfg(target_arch = "wasm32")]
        MermaidCanvasReadFailed => "无法读取 Mermaid 图像像素",
        MermaidInterrupted => "Mermaid 渲染任务中断",
        #[cfg(not(target_arch = "wasm32"))]
        FolderPickerFailed => "无法打开文件夹选择器",
        AttachmentPickerTitle => "选择要附加的文本文件",
        AttachmentAdd => "添加附件",
        AttachmentAddDemo => "添加附件（演示模型不读取内容）",
        AttachmentPickFailed => "无法打开文件选择器",
        #[cfg(target_arch = "wasm32")]
        AttachmentUnavailable => "此环境无法读取所选文件",
        AttachmentRemove => "移除附件",
        AttachmentTruncated => "内容已截断到 512 KiB",
        AttachmentDemoIgnored => "演示模型不会读取附件内容",
        AttachmentSummary => "附件",
        AttachmentTooMany => "附件数量超过上限",
        AttachmentTooLarge => "文件过大，未附加",
        AttachmentEmpty => "空文件，未附加",
        #[cfg(not(target_arch = "wasm32"))]
        AttachmentReadFailed => "读取附件失败",
        ReplyNoticeImageUnsupported => "主模型不支持图片输入，已切换到图片识别提供方",
        ReplyNoticeImageFallback => "图片已由识别提供方转述",
        ReplyNoticeImageFailed => "图片识别失败",
        ReplyNoticeImageMissing => "没有可用的图片识别提供方",
        ReplyNoticeDocNativeFailed => "主模型未能按文档解析，已切换回退解析",
        ReplyNoticeDocFallback => "文档已由解析提供方处理",
        ReplyNoticeDocFailed => "文档解析失败",
        ReplyNoticeDocMissing => "该文件没有可用解析器",
        ReplyNoticeDocUploadFailed => "文件上传给模型解析失败，改用本地回退",
        ReplyNoticePdfRendered => "PDF 没有可抽取文本，已渲染页面交给识图",
        ReplyNoticePdfRenderFailed => "PDF 页面渲染失败，改用文档解析回退",
        ReplyNoticeLocalExtraction => "本地文档抽取失败",
        ReplyNoticeLegacy => "旧版 Office 文件使用兼容模式抽取，复杂排版可能丢失",
        ReplyNoticeUnsupported => "该文件格式没有内置解析器",
        ReplyFailed => "请求失败，回复未完成",
        Regenerate => "按原问题重新生成",
        Regenerating => "正在重新生成；原回答会保留",
        RegenerateRealModel => "请先为当前会话选择真实模型，再重新生成。",
        RegenerateBusy => "请先完成当前分支的请求或处理掉排队消息，再重新生成。",
        RegenerateMissingQuestion => "原问题为空，无法重新生成。",
        RegenerateMissingAttachments => {
            "历史不保存附件原件。请在输入框重新附上原文件，并发送原问题。"
        }
        RegenerateTargetChanged => "原问答已变化，新回答未覆盖历史。",
        RegenerationInterrupted => "重新生成已中断；保留原回答",
        ReplyAlternative => "备选回答",
        RegenerateEmptyReply => "模型未返回回复正文，已保留原回答。",
        RegeneratedInBackground => "后台重生成已完成",
        RequestFailed => "请求失败",
        ReplyNotSaved => "回复未保存",
        TabDesktop => "桌面",
        DesktopTitle => "桌面操作（agent-desktop）",
        DesktopHint => {
            "通过本机的 agent-desktop CLI 让模型读取并操作桌面应用；未启用时模型不会获得该工具。"
        }
        DesktopWarning => {
            "启用后模型可以读取窗口内容和截图，并点击、输入、启动或关闭应用；这些内容可能包含隐私。请只在你信任当前会话时开启。"
        }
        #[cfg(not(target_arch = "wasm32"))]
        DesktopEnable => "允许模型使用桌面工具",
        #[cfg(not(target_arch = "wasm32"))]
        DesktopExecutable => "可执行文件",
        #[cfg(not(target_arch = "wasm32"))]
        DesktopExecutableHint => "留空则从 PATH 查找 agent-desktop",
        #[cfg(not(target_arch = "wasm32"))]
        DesktopFound => "已找到 agent-desktop",
        #[cfg(not(target_arch = "wasm32"))]
        DesktopNotFound => "未找到 agent-desktop；请安装它，或填写可执行文件路径。",
        #[cfg(target_arch = "wasm32")]
        DesktopUnavailable => "浏览器版无法启动本机进程，桌面工具仅在原生应用可用。",
        A11ySearch => "搜索会话",
        A11yComposer => "消息输入框",
        A11yQuestion => "用户问题",
        A11yAnswer => "AI 回复",
        A11yCodeBlock => "代码块",
        A11yGenerating => "正在生成回复",
        A11yShowSidebar => "展开侧边栏",
        // Browser accessibility landmark for the dock's ARIA tree.
        #[cfg(target_arch = "wasm32")]
        A11yPaneTree => "分屏与标签页",
        #[cfg(target_arch = "wasm32")]
        A11yPane => "窗格",
    }
}
