# Ziel

[English](README.md) | **简体中文**

同一个 egui 应用有两个入口：Linux 使用 `eframe::run_native` 启动原生窗口，浏览器使用 `eframe::WebRunner` 将界面绘制到 HTML Canvas。Linux 程序不依赖浏览器或 Web 服务。

## 原生 Linux

```sh
cargo run --locked --target x86_64-unknown-linux-gnu
```

## Web

按 [eframe 官方构建说明](https://docs.rs/eframe/0.37.0/eframe/#compiling-for-web)，Rust 编译为 Wasm，`wasm-bindgen` 生成 JavaScript 绑定；这里用 [Trunk](https://trunkrs.dev/) 把它们和 `index.html` 打包。Web 使用 WebGL，不要求浏览器支持 WebGPU。

```sh
rustup target add wasm32-unknown-unknown
trunk serve --locked
trunk build --release --locked
```

开发页面默认在 `http://127.0.0.1:8080/`。部署时通过 HTTP(S) 发布整个 `dist/`，不要用 `file://` 直接打开 HTML。

Web 不显示桌面窗口控制，左上角提供可点击或触摸的侧栏开关。窗口截图在 Web 中只截取应用画布；截图和独立生成的问答图保存后在输入区预留的一行显示下载链接（这是操作，不是通知），网页不访问本地图片目录。英文使用随应用打包的 Tektur，浏览器通过本机字体回退绘制中文；不打包微软雅黑。

## 会话、模型与记忆

- **会话**：侧栏 `Chat` 标题后的 `+` 创建普通聊天，不涉及 Git。`Workspace` 分组标题后的 `+` 创建命名工作区；每个命名工作区标题后的第一个 `+` 创建直属该工作区的会话，第二个 `+` 打开新建节点对话框。侧栏所有可归档行（Chat 会话、命名工作区标题、Node 行、节点/工作区会话）都支持按住左键向右拖动归档，拖动 Node 时其下会话按层次一起右移淡出；`Workspace`/`Chat` 两个分组标题不可归档。归档只是从侧栏隐藏，会话历史与工作区数据都保留，可在「更多 → 归档」中查看已归档工作区/节点/会话、单项或全部恢复；永久删除节点会级联删除其会话与派生会话，至少保留一个会话的限制同样适用。底部 `…` 打开「更多」，只含全局设置（记忆、模型），不随当前焦点会话变化；返回按钮回到原来的主视图。会话级操作由输入右栏的「会话管理」按钮（git-branch 图标）打开的模态提供，属于当前会话而非全局设置；分支/分叉只在 Git 仓库节点出现，委派与同伴消息对所有会话可用。输入框 Enter 发送、Shift+Enter 换行。发送后自己的消息立即出现在历史末尾，等待/流式回复用底部旋转加载图标＋「停止接收」表示，不在顶部放等待横幅。完整历史按页加载；滚到顶端继续向上滚，或点击「加载更早的历史」，可以回到第一条。
- **节点与模板**：命名工作区下可建 Node，节点名、子文件夹、节点提示词均必填，子文件夹必须是工作区根目录内的相对路径。新建对话框提供可选的模板列表：内置 `Repo Node` 模板（Git 仓库节点的提示词），也可新增/删除自定义模板；点击模板只填充节点提示词，不改动节点名和子文件夹，`Repo Node` 会同时建议勾选「Git 仓库节点」。节点提示词进入该节点下所有会话的上下文，子文件夹限定文件/上下文根目录以及 Repo Node 的 worktree 起点。Node 行可像工作区会话行一样右拖归档，归档后其下会话一并隐藏，可在「更多 → 归档」恢复或永久删除（删除会级联其会话）。**只有 Git 仓库节点的会话才有 worktree、Diff、分支（分叉）与合并入口**；直属工作区的会话、普通节点会话和 Chat 会话都不显示这些功能，Chat 也不显示工作区规则/索引。旧数据中已带 worktree 的会话会在加载时自动归入一个隐式 Repo Node，worktree 和历史不变。
- **模型**：没有内置型号目录。要接服务，在「更多 → 模型」添加 OpenAI 兼容端点（例如自有服务的 `https://…/v1`），填入 API 密钥后点「连接/更新」请求 `/models`。基址和密钥随设置保存，更换基址时需重新填密钥。重启或发现失败时可以使用同一端点上次发现的模型，不会借用其他端点的目录。可在对话 AI 配置选择已发现的模型，也可为新会话设默认模型；已有会话不随之改变。未选择模型时只有明确标注的本地演示。浏览器需要端点允许页面来源的 CORS。连接只请求目录，不发送对话；真实发送使用 `/chat/completions` 并共享当前分支上下文、适用记忆和显式配置的工作区规则/文件索引摘录。首条 system 消息仅为「{含版本号的模型名}运行在一款名叫Ziel的harness」；本地演示回复不发送给真实模型。
- **上下文与记忆**：自动／手动摘要是本地摘录压缩，不调用额外模型，不改写可回看的历史。「加入 User 记忆」只在手动点击后保存；普通 Chat 不自动写入记忆。工作区内已完成的问答进入各自的工作区记忆；可在「更多 → 记忆」展开查看。
- **重新生成**：每条回答工具栏的循环箭头会用原问题重新请求真实模型，不再写演示文案。它只回放该轮之前的问答，不把被替换的回答、后续对话、分屏工具或当前记忆送入请求；不会回滚文件；有附件的旧问答需重新附上文件。新回答不会删除旧版：最后一轮的新回答成为当前回答，旧版存为只读备选；更早轮次只新增备选，后续上下文保持原样。本地演示、分支忙或有排队消息时拒绝。
- **排队消息**：回复生成中按 Enter，消息进入输入框上方的「排队消息」区（显示条数、「清空全部」），不会打断当前回复，也不会混入草稿；附件随消息一起排队。每条排队消息提供「移除」「编辑」「引导」「立即发送」：编辑只改该条排队内容，草稿不受影响；「引导」在那次回复的下一个工具批次提交后发送，没有工具就等这条回复结束后再发；「立即发送」停止接收当前回复，先把已显示的部分作为中断回答存入历史（带「回复已中断」提示），再优先发送该条。发送失败或用户点「停止接收」后队列暂停，需再点「立即发送」恢复；清空、移除或被删分支的排队内容不会再被发送。队列只存在内存中，不写入 transcript、设置文件或浏览器存储，因此不会在重启或刷新后恢复。
- **独立 worktree**：只有 Git 仓库节点（`Node.repo`）会话才能选择独立 worktree；直属于工作区的会话与普通节点会话不提供该选项。worktree 从节点子文件夹（相对工作区根目录）对应的 Git 仓库创建，合并按钮需显式确认，只支持向创建时的目标分支做快进合并，且两边均需干净；不会自动提交、推送或删除 worktree。浏览器不访问本机 Git，允许创建不带 worktree 的仓库节点会话。
- **Linux 数据**：所有可配置项（包括「更多」设置与各提供方 API 密钥）以层级 TOML 保存在 `$XDG_DATA_HOME/ziel/config.toml`（默认 `~/.local/share/ziel/config.toml`），文件仅当前系统用户可读写；会话结构、非配置状态与历史（包括每个会话各自的分屏布局）仍在 `sessions-v1/metadata.json` 与独立 JSONL。配置可用任意编辑器修改，保存后应用自动热重载；有未保存编辑时会提示冲突。密钥不加密，不写入历史。
- **Web 数据**：可配置项以 TOML 暂存在当前标签页 `sessionStorage`（`ziel:sessions-v1:config.toml`），内置与桌面版相同的编辑器、校验和 AI 助手；其他设置、密钥、历史和每个会话的分屏布局同样只暂存在当前标签页。浏览器允许时刷新可恢复，存储不可用时退回内存。不要依赖关闭标签页后恢复。Ziel 不使用持久浏览器存储、服务器存储或同步；旧 `localStorage` 数据不再读取，也不会被自动迁移或删除。你明确发起的推理和适配器请求仍会发送到所配置的服务。
- **配置文件与 AI**：「更多 → 配置文件」以层级 TOML 展示每一个可配置项（UI/主题、默认模型、提供方、快捷键、节点模板、工作区/节点、每个会话的 AI 配置），可直接编辑并保存。桌面版监视 `config.toml`，外部保存后在编辑器无未保存改动时自动热重载；解析或校验失败会保留旧配置并报错，不会半应用。集成在软件内的 AI 助手使用当前会话所选真实模型，基于当前完整 TOML 返回修改后的完整 TOML；结果先进入编辑器，必须校验并显式保存后才生效。浏览器版内置同一套 TOML、编辑器与助手，只是把文件换成当前标签页存储。

- **内置提示词**：「更多 → 内置 AI 提示词」的编辑按钮会返回主界面并聚焦一个编辑器。对话指引、工具说明、技能正文、审阅和配置助手等设置写入 `[prompts]`；已发送任务使用原来的快照。模型身份、引用数据边界和工具权限不由提示词控制。图片等提供方在其 Rhai 脚本内生成的提示词，仍可从对应栏目编辑脚本。
- **对话式配置及模型编排**：在主对话输入 `/config 把界面改成英文`，或打开「更多 → 模型编排 → 与 AI 配置编排」。也可以要求「用我已连接的某提供方的某型号审阅当前会话的输出」。预填不会发送；明确点击发送才会把完整 TOML（含密钥）交给当前模型，审核结果并点击应用才生效。`review_model` 可以设置在现有会话的 `config` 或新会话默认配置中；设定后，主模型回答完毕，由指定的第二模型审阅，两个输出在同一轮显示。审阅只收到原始提问和最多 16 KiB 的主回答摘录（可能复述私密信息），不附带历史、附件原件或工具权限。关闭审阅时删除 `review_model` 字段。

模型只可使用宿主实际注册的工具；native 工作区工具由权限档位控制（计划只读、接受编辑可写、自动/完全控制可运行本机 shell），浏览器不注册这些工具。更换端点不会把旧会话历史主动上传到新端点。

流式对话会把供应商返回的推理文本或摘要放在当前回复前的默认折叠区，可以展开查看实时更新。没有可读文本、但供应商报告了推理事件或非零推理用量时，显示「思维链隐藏」；只报告用量的服务可能到回复结束时才出现该提示。普通等待不显示「推理中」。保留的推理预览与正文分开，不会加入下轮推理请求。

## 界面排版

侧边栏所有行（分组标题、命名工作区标题、节点行、会话行）平铺不缩进，悬停/选中的圆角边框同宽同左缘；节点行可展开/折叠，仓库节点带 Git 图标，命名工作区会话的状态圆点与 Chat 会话的状态圆点横向对齐，连接图标靠右。更多视图、创建/合并对话框和弹出小 list 使用统一的舒展排版（正文/按钮 16、标题 21、加宽行距与按钮内边距），不沿用 egui 默认的小字窄间距；「更多」顶部的「界面字号」可切换小/标准/大/特大，字号独立于窗口缩放。小 list 复用应用纸色底、2 点墨色描边、5 点圆角与同宽悬停描边，二级菜单继承同一风格。

聊天输入区两侧按钮是主轴竖直的 flexbox：高度不足时按钮换列（一列变两三列）并向内挤压输入框宽度，不会穿出输入区。主对话转录区严格裁剪在输入框上方；pane 矮到不足一行时整段隐藏转录，而不是把回复透到透明输入区后面。

## 主题与多语言

颜色与字号统一在 `src/ui/theme.rs`（`Palette` / `Typography` / `Theme` / `app_visuals`）集中管理，绘制代码不直接硬编码颜色或字号。内置默认主题与 Catppuccin 的 Latte、Frappé、Macchiato、Mocha 四套主题（`ThemeKind`），在「更多」顶部以带真实配色预览的卡片选择；新增主题只需增加一套 `Theme` 数据并加入 `ThemeKind::all()`。界面字号保存在 `Book.font_size`，在「更多」顶部切换，且独立于窗口缩放；缩放窗口只改变间距与控件尺寸，不改变字号。界面文字统一在 `src/ui/i18n.rs` 字典（`Lang` + `Key` + `t`），当前语言存入 `Book.language`；在「更多」顶部可在中文 / English 间切换（字典正逐步覆盖所有表面）。全新配置会按运行环境选择初始语言：Linux 读取 `LC_ALL` / `LC_MESSAGES` / `LANG` / `LANGUAGE`，浏览器读取 `navigator.language`；`zh*` 使用中文，其余（包括 `C` / `POSIX`）使用英文，之后与其它设置一起持久化。侧栏中超出圆角矩形宽度的会话名在悬停时像灯带一样向左循环滚动；会话名由会话内容总结而来，不是用户命名。

## 分屏与视图

分屏布局使用 [`egui_dock`](https://github.com/anhosh/egui_dock) 的 `DockState`（pane 树、拖动排版、分隔线拖动、双击均分、焦点都由它维护），不再自研 pane 树。概念上 **pane 是实体的分屏，view 是 pane 里显示的内容**：diff、终端、文件树、用量和主对话都是 view。默认只有一个全宽主对话 pane，工作 pane 按需创建。dock 位于全局 header 下方，显示 26 高 tab 栏：每个 tab 标出 view 标题，工作 pane 的 tab 带关闭叉叉，主对话 tab 不可关闭。

「左右分割」图标左键直接打开视图选择窗（默认向右分割）；右键菜单只保留「向左分割」「向右分割」。「上下分割」同理：左键默认向下，右键菜单只保留「向上分割」「向下分割」。每次选择方向后都会弹出视图选择窗，选择 Diff / 终端 / 文件树（或用量）视图后才真正分割；空间不足时拒绝并提示。新 pane 获得焦点。除主对话外，pane 数量不设上限：终端、文件树、Diff、用量可重复打开任意多个，空间不足时改为当前 pane 的新标签页；只有同一 Markdown/编辑器文件、适配器脚本或提示词编辑器复用已有标签页，不再因为“已有该视图”拒绝新建。**拖动排版**：拖 tab 到另一个 pane 的 tab 栏可并排/换位，拖到 pane 体或边缘五区预览可重新分割；拖动分隔线调整大小，双击均分，最小尺寸由 `MIN_PANE` 限制；悬停分隔线显示 OS 的 `ResizeColumn` / `ResizeRow` 光标。tab 不能被拖成浮动窗口。焦点 pane 内侧绘制黄绿色向内渐变。终端用 [`egui_xterm`](https://github.com/AnlangA/egui_xterm) 承载：原生默认在本地 PTY 启动系统 shell，浏览器默认显示“wasm版需自己连接远程终端网关，请在本pane右键菜单设置”。终端主题随应用主题切换（light 用浅色终端主题，dark 才用黑底），关闭终端 tab 时释放 PTY。终端内容区右键由应用接管并弹出「终端连接…」「粘贴」两项（拦截 `egui_xterm` 自带菜单；tab 右键保留同样入口）：“终端连接…”可为该 pane 选择本地 PTY 或远程 `wss://` WebSocket PTY 网关，并选择 `TaggedBinary` / `ttyd` / `JSON resize` / 裸字节协议与可选令牌；URL、协议和令牌按 pane 存在内存草稿中（关闭 pane 或重启应用清空），再次右键可复现上次输入。远程网关用 [`ewebsock`](https://github.com/rerun-io/ewebsock) 传输（原生与 wasm 共用 `WebPtySession`）：非本机地址必须使用 `wss://`，`ws://` 仅允许 `localhost` / `127.0.0.1` / `::1`，含 userinfo 的 URL 会被拒绝；网关需用户自建，连接失败会在 pane 内显示错误而不是假装成功。所有普通输入框也提供右键「复制／剪切／粘贴」。

**布局按会话保存**：每个会话（按根 thread 区分）分别记录自己的分屏结构、分隔比例、标签页与焦点，切换会话时加载各自的布局。原生写入 `sessions-v1/metadata.json` 的 `layouts`，Web 只暂存在当前标签页 `sessionStorage`；它属于会话状态而非配置，不写 TOML，也不用服务器存储或持久浏览器存储。拖动分隔线时写入会短暂延迟，避免频繁落盘。恢复时会校验布局：必须恰好一个主对话标签页；已失效的文件、适配器或提示词标签会被丢弃；文档标签只保存工作区相对路径并按需重新读取（不读取工作区外文件，也不重读附件）。布局不可用时回退为单个主对话 pane，且不会损坏会话数据；切换会话会释放该 dock 的终端 PTY 与连接草稿，因此终端标签恢复后需重新连接；删除会话会同时清理其布局。

## 无障碍与外部 agent

原生 Linux 通过 eframe 的 `accesskit` feature 接入 AccessKit，`accesskit_winit` 再启动 `accesskit_unix` 的 AT-SPI 桥，窗口会以 `window → tab / treeitem / button / textfield` 等角色出现在辅助功能树中。默认 egui 控件自动带角色；自绘控件（侧栏分组与会话行、节点行、文件树行、输入栏图标按钮、主题卡片、代码块复制、来源链接等）在 `src/ui/a11y.rs` 中补上名称、选中／展开状态和语义动作。侧栏分组与节点可语义点击展开／折叠；文件树行由语义层转成与鼠标相同的打开文件／展开目录动作；输入框支持 `SetValue`，因此外部工具可直接写入草稿；侧栏收起时还保留一个不可见的「展开侧边栏」按钮，激活后固定侧栏，让无法悬停的 agent 也能进入侧栏。`agent-desktop snapshot/click/set-value` 已验证可以展开侧栏、打开会话、展开文件树、打开文件并填写消息输入框。

外部 AccessKit 对 pane 的操作（激活 tab、关闭 tab、拖动分隔条）直接修改 egui_dock，但每帧绘制后由同一个 `PaneTree` 快照写回 `Book.layouts`；关闭 tab 的运行时/缓存清理复用 `harness_pane` 的共享规则（最后一个显示该视图的 tab 关闭时才释放共享缓冲区）。tab 与关闭按钮的 AccessKit 描述带稳定 pane id 和 view 类型，外部 agent 可据此与 `harness_pane list` 的 id 对齐。

Linux 桌面可能默认关闭辅助功能（KDE 下 `org.a11y.Status IsEnabled` 为 `false`）；此时 AccessKit 按平台策略不注册到 AT-SPI 总线。先启动屏幕阅读器（例如 Orca）或在系统设置中开启辅助功能，再启动或重新聚焦 Ziel，外部 agent 才能看到完整窗口树。Web 后端没有 AccessKit，仍使用 `src/ui/a11y_web.rs` 的视觉隐藏 ARIA 树，只镜像 pane 与标签页结构。

## Agent runtime、通知、文件树与 Markdown

- **Agent runtime**：独立的 [`ziel-agent-core`](crates/ziel-agent-core/README.md) 用 [`rig`](https://github.com/0xplaygrounds/rig) 驱动流式生成，原生和浏览器 Rust 宿主可直接依赖它。宿主提供端点、消息、异步工具和执行器；内核管理流、工具回合、提交边界以及取消信号，不依赖 Ziel 界面或存储。`src/agent/runtime.rs` 将内核接入 Ziel 的任务调度、附件回退、分屏和事件流。模型目录、`Book`、JSONL 和压缩仍由 Ziel 管理。编排借鉴了 Pi 的独立内核、Emdash 的任务与宿主隔离，以及 Hermes 的上下文指令和模型分工；本功能不需要外部 CLI 或常驻服务。
- **AI pane 感知与控制**：与已配置的真实模型对话时，模型可用 `harness_pane` 工具列出每个物理 pane 的位置、标签页和焦点，读取可见内容，或打开／关闭／切换视图／聚焦／移动标签页。请求经 `src/dock/pane_control.rs` 的统一队列交给 UI 线程执行，原生与 Web 共用同一内核和 `pane-control` 内置 skill；主对话标签页是锚点，不能新增第二个、关闭、替换或移动。浏览器没有本机文件系统和本地终端，相应视图会明确提示不可用；远程终端、适配器与指南仍可控制。
- **Native 工作区工具**：命名工作区会话在原生构建按权限档位获得 `read_file`、`glob`、`grep`、`write_file`、`apply_patch` 与 `shell`：计划只读，接受编辑可写文件，自动/完全控制额外允许本机 shell。所有文件路径必须是工作区相对路径，拒绝绝对路径、`..` 和符号链接逃逸；shell 以工作区为 cwd，输出按 64 KiB/流截断，超时后杀掉整个进程组。它不沙箱，继承应用用户权限，输入栏的权限菜单会明确提示。能力在发送时快照；Chat 会话、重生成和浏览器不获得这些工具。
- **桌面操作（agent-desktop，原生可选）**：在「更多 → 桌面」显式启用后，原生构建会把外部 [`agent-desktop`](https://github.com/vercel-labs/agent-desktop) CLI 注册为模型工具；可执行文件留空时从 `PATH` 查找。工具每次只运行一个白名单命令（快照、查找、读取、点击、输入、按键等），直接执行二进制而不经过 shell，参数、输出与总时长都有上限；`sandbox`、`batch`、`session`、`trace`、`mcp`、`skills`、`open-system-surface` 与按住键/鼠标的 daemon 命令被排除。启用后模型可读取窗口内容与截图，并点击、输入、启动或关闭应用；设置页会明确警告并默认关闭。配置保存在 TOML `[desktop]`；浏览器版无本机进程能力，显示不可用提示且不注册该工具。
- **文件夹选择**：原生创建命名工作区时可用 `rfd` 选择本机目录（worker 线程，不阻塞 egui）；浏览器没有本机路径能力，会明确提示而不假装成功。
- **通知**：状态与后台完成消息通过 [`egui-notify`](https://github.com/ItsEthra/egui-notify) 显示在窗口右下角。旧通知在下、新通知向上堆叠，关闭一条后上方通知下移；主视图底部不再有通知条。截图/对话图保存后的「打开所在目录」链接保留在输入区预留行内，不挤动输入框或分屏。
- **文件树**：文件树视图用 [`egui_ltreeview`](https://github.com/LennysLounge/egui_ltreeview) 构建真实层级，首次打开时按需完整扫描一次工作区。标题行右侧提供「全部展开」「全部折叠」按钮，对每个目录立即生效；默认状态（全部展开／全部折叠）在「更多 → 文件树」设置，保存在 `Book.file_tree_default`，默认全部折叠。扫描由 `src/dock/file_tree.rs` 独立完成：先收集整层再递归、目录优先且不区分大小写排序、跳过 `.git`/`target`/`node_modules` 等重目录、不跟随符号链接；它不复用 AI 上下文那份带路径预算的索引，因此大目录不会挤掉后续兄弟目录。右键文件打开应用统一纸色描边菜单；`.md`/`.markdown` 文件在 Markdown 视图中打开，其他文本文件在编辑器中打开：已在其他 tab 则聚焦，否则优先向右分割，空间不足再向下/向上，仍不足则加入当前 pane。文件读取上限 512 KiB，并校验规范化路径仍在工作区内；Web 无本机文件能力，显示明确占位。
- **Markdown**：AI 回复和 Markdown 文件都用 [`egui_commonmark`](https://github.com/lampsitter/egui_commonmark) 渲染标题、列表、代码块、引用和链接，并套用应用舒展字号；编辑模式仍显示原始文本输入框。流式回复在 token 到达后按帧重绘：已闭合的段落、列表、表格和代码块立即按结构显示，尚未闭合的围栏代码块、Mermaid 图和 `$$` 公式先显示本地化的生成占位，闭合后再整块出现，不会把围栏源码闪给用户。数学公式支持 `$...$` 行内与 `$$...$$` 独立居中，由 `pulldown-latex` → `formulary` → `skrifa` → `tiny-skia` 在本地排版并缓存；解析失败时回退原文并在悬停提示中给出原因。MathML 会修补 `pulldown-latex` 的上游缺陷（裸 `<`、`&nbsp;`，以及 `\Big` 系列生成的属性间缺失空格，例如 `stretchy="true"minsize=...`）。公式字体是随包分发的 STIX Two Math（SIL OFL 1.1，许可证见 `assets/fonts/STIX-Two-OFL.txt`）。
- **公式与图表划选**：公式和 Mermaid 图仍是光栅纹理，但会叠加透明可选文本层。按住左键可从周围 Markdown 文本连续拖入公式或图中标签，选择高亮与普通文本一致；跨行拖动时，位于选区中间的公式（即使指针采样点从未落入其矩形）按整块选中并逐字形高亮。复制公式得到带定界符的 LaTeX 源码（`$...$` / `$$...$$`），复制图表得到可见标签文本。该选择层不改变图内文字的外观，也不依赖浏览器 DOM。Mermaid 的旋转标签（如部分饼图）按未旋转锚点提供选择；仅光标经过的标签会进入选区。
- **代码块与高亮**：围栏代码块由 Ziel 自绘，顶部显示语言和复制按钮；配色来自 `更多 → 代码块` 中**独立于应用主题**的代码块主题（底色、边框、选区、关键字/函数/类型/变量/字符串/数字/注释/运算符/装饰器），切换应用主题不会改动它，反之亦然。高亮完全在进程内完成：内置 Rust/Python/Bash 词法分析器按关键字、函数、类型、变量、字符串、数字、注释、运算符和装饰器着色，结果按语言与代码内容做有界缓存，不启动语言服务器、不创建常驻子进程，也不增加后台线程。其他语言保持代码块主题的正文色。缩进在列表项内的围栏仍留在 Markdown 流中，以保持列表结构，并沿用代码块主题的底色和边框。
- **编辑器**：文件树中除 Markdown 外的文本文件会在可编辑的代码/文本视图中打开，像 Markdown 一样自动分屏并复用已有 tab。编辑器提供行号、语法高亮与保存（按钮或 Ctrl+S），配色复用「更多 → 代码块」的独立代码块主题，高亮复用内置词法器（Rust/Python/Bash），不启动 LSP。长行显示在「更多 → 编辑器」选择：软换行按编辑区宽度折行（折出的续行不编号），或优先整行保持逻辑行完整并水平滚动；行号始终对齐真实逻辑行开头。自动补全是本地的：语言关键字与文档中已出现的标识符，只在输入时出现，点击或移动光标不会弹出，输入至少两个标识符字符后显示候选，↑/↓ 选择、Tab/Enter 接受、Esc 关闭。原生读取/写入 UTF-8 文本（上限 512 KiB，二进制文件拒绝），Web 无本机文件系统时显示明确的不可用提示。
- **联网提供方**：「更多 → 联网」管理 Web 搜索与网页抓取提供方，可增删改、填写端点与 API 密钥、用内置编辑器打开 Rhai 适配脚本，并用「测试」执行一次真实请求。适配脚本只负责构建 HTTP 请求与解析响应（`request(ctx)` / `parse(ctx, response)`），网络由 Ziel 执行：原生用后台工作线程 + ureq，Web 用浏览器 Fetch（端点需允许 CORS）。内置 Tavily、Serper、DuckDuckGo Instant Answer 搜索脚本，以及 Tavily Extract 和通用 HTML 转文本抓取脚本；脚本保存在 `Book.web_providers` 中，原生写入统一配置文件，Web 仅在当前标签页暂存。
- **快捷键**：集中在 `src/ui/keymap.rs`，精确匹配修饰键并在每帧绘制前消费按键事件。默认包含 Ctrl+B（侧栏）、Ctrl+Comma（更多）、Ctrl+N / Ctrl+Shift+N（新会话/工作区）、Ctrl+W（关 pane）、Ctrl+Shift+方向键（分屏）、Ctrl+Shift+T/E/D/U（终端/文件树/Diff/用量）、Ctrl+Shift+M（聚焦输入框）和 F1（快捷键一览）。绑定持久化到 `Book.keybindings`，可在「更多 → 快捷键」的表格中查看、重绑、恢复默认并提示冲突。

## 第三方项目与许可

Ziel 直接使用以下开源项目（同一项目提供多种许可时，Ziel 依赖其中的宽松分支）。项目名链接到其 GitHub 仓库；完整的传递依赖、版本、版权声明、NOTICE 与许可证全文见 [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md) 和 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)，标准许可证文本位于 [`licenses/`](licenses/)。

- **MIT OR Apache-2.0**：[arboard](https://github.com/1Password/arboard)、[base64](https://github.com/marshallpierce/rust-base64)、[chrono](https://github.com/chronotope/chrono)、[eframe](https://github.com/emilk/egui/tree/main/crates/eframe)、[egui](https://github.com/emilk/egui)、[egui_commonmark](https://github.com/lampsitter/egui_commonmark)、[egui_xterm](https://github.com/AnlangA/egui_xterm)、[ewebsock](https://github.com/rerun-io/ewebsock)、[formulary](https://github.com/ophymx/formulary)、[futures](https://github.com/rust-lang/futures-rs)、[glob](https://github.com/rust-lang/glob)、[image](https://github.com/image-rs/image)、[js-sys](https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/js-sys)、[libc](https://github.com/rust-lang/libc)、[log](https://github.com/rust-lang/log)、[regex](https://github.com/rust-lang/regex)、[rhai](https://github.com/rhaiscript/rhai)、[roxmltree](https://github.com/RazrFalcon/roxmltree)、[serde](https://github.com/serde-rs/serde)、[serde_json](https://github.com/serde-rs/json)、[skrifa](https://github.com/googlefonts/fontations)、[toml](https://github.com/toml-rs/toml)、[tungstenite](https://github.com/snapview/tungstenite-rs)、[ureq](https://github.com/algesten/ureq)、[url](https://github.com/servo/rust-url)、[wasm-bindgen](https://github.com/wasm-bindgen/wasm-bindgen)、[wasm-bindgen-futures](https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/futures)、[wasm-bindgen-test](https://github.com/wasm-bindgen/wasm-bindgen)、[web-sys](https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/web-sys)
- **MIT**：[cfb](https://github.com/mdsteele/rust-cfb)、[egui-notify](https://github.com/ItsEthra/egui-notify)、[egui_dock](https://github.com/anhosh/egui_dock)、[egui_ltreeview](https://github.com/LennysLounge/egui_ltreeview)、[mermaid-svg](https://github.com/xmiksay/mermaid)、[pdf-extract](https://github.com/jrmuizel/pdf-extract)、[pulldown-cmark](https://github.com/raphlinus/pulldown-cmark)、[pulldown-latex](https://github.com/Carlosted/pulldown-latex)、[rfd](https://github.com/PolyMeilex/rfd)、[zip](https://github.com/zip-rs/zip2)
- **Apache-2.0 OR MIT**：[futures-lite](https://github.com/smol-rs/futures-lite)、[hayro](https://github.com/LaurenzV/hayro)、[resvg](https://github.com/linebender/resvg)
- **BSD-3-Clause**：[tiny-skia](https://github.com/linebender/tiny-skia)
- **MIT AND ISC**：[lucide-static-svg](https://github.com/scottcg/lucide-svg-static)
- **Unlicense/MIT**：[walkdir](https://github.com/BurntSushi/walkdir)
- **字体**：[STIX Two Math](https://github.com/stipub/stixfonts)（SIL OFL 1.1，`assets/fonts/STIX-Two-OFL.txt`）、[Tektur](https://github.com/hyvyys/Tektur)（SIL OFL 1.1，`assets/Tektur-OFL.txt`）
- **Lucide**：[lucide-static-svg](https://github.com/scottcg/lucide-svg-static)（图标 ISC，crate 代码 MIT），图标项目见 [lucide.dev](https://lucide.dev)。
- **egui 默认字体**：[epaint_default_fonts](https://github.com/emilk/egui/tree/main/crates/epaint_default_fonts) 中包含的字体分别遵循 SIL OFL 1.1、Ubuntu Font Licence 1.0 与 MIT；文本见 `licenses/`。

`ziel-agent-core` 是本仓库的 workspace crate；其依赖（包括 [rig](https://github.com/0xPlaygrounds/rig) 及传递依赖）同样列入完整清单。[`vendor/`](vendor) 下的 [egui-notify](https://github.com/ItsEthra/egui-notify)、[egui_commonmark](https://github.com/lampsitter/egui_commonmark) 与 [egui_commonmark_backend](https://github.com/lampsitter/egui_commonmark) 是带本地补丁的上游副本，原始许可证文件保留在各自目录。

感谢 egui/eframe 社区，以及 [egui](https://github.com/emilk/egui)、[eframe](https://github.com/emilk/egui/tree/main/crates/eframe)、[egui_dock](https://github.com/anhosh/egui_dock)、[egui_commonmark](https://github.com/lampsitter/egui_commonmark)、[egui_xterm](https://github.com/AnlangA/egui_xterm)、[egui_ltreeview](https://github.com/LennysLounge/egui_ltreeview)、[egui-notify](https://github.com/ItsEthra/egui-notify)、[rig](https://github.com/0xPlaygrounds/rig)、[rhai](https://github.com/rhaiscript/rhai)、[resvg](https://github.com/linebender/resvg)、[skrifa](https://github.com/googlefonts/fontations)、[tiny-skia](https://github.com/linebender/tiny-skia)、[pulldown-cmark](https://github.com/raphlinus/pulldown-cmark)、[pulldown-latex](https://github.com/Carlosted/pulldown-latex)、[formulary](https://github.com/ophymx/formulary)、[mermaid-svg](https://github.com/xmiksay/mermaid)、[lucide-static-svg](https://github.com/scottcg/lucide-svg-static)、[hayro](https://github.com/LaurenzV/hayro)、[pdf-extract](https://github.com/jrmuizel/pdf-extract) 和所有传递依赖的作者。没有这些开源项目，Ziel 无法以现在的形式存在。

## 双目标验证

安装与 `Cargo.lock` 中 `wasm-bindgen` 版本一致的 CLI（当前为 `0.2.130`），以及与浏览器版本匹配的 `chromedriver`，并确保都在 `PATH` 上。Cargo 已配置使用 `wasm-bindgen-test-runner` 在真实浏览器中执行 Web 测试。非默认浏览器路径可通过 `WASM_BINDGEN_TEST_WEBDRIVER_JSON` 指定自己的 WebDriver 配置；如果使用代理，确保 `127.0.0.1` 和 `localhost` 不走代理。

```sh
cargo install --locked wasm-bindgen-cli --version 0.2.130
cargo fmt --all --check
cargo clippy --locked --workspace --target x86_64-unknown-linux-gnu --all-targets -- -D warnings
cargo build --locked --workspace --target x86_64-unknown-linux-gnu
cargo test --locked --workspace --target x86_64-unknown-linux-gnu
cargo clippy --locked --workspace --target wasm32-unknown-unknown --all-targets -- -D warnings
cargo build --locked --workspace --target wasm32-unknown-unknown
cargo test --locked --workspace --target wasm32-unknown-unknown
```

GUI 变更还需分别用原生窗口和 `trunk serve` 的页面验证实际交互。

完整的 wasm 测试产物包含全部测试与调试信息，`wasm-bindgen-test-runner` 解析它可能占用数 GB 内存（曾与本机编辑器争抢内存）。低内存的等效流程是先去掉依赖调试信息再直接运行 runner：

```sh
CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0 cargo test --locked --workspace --target wasm32-unknown-unknown -j 1 --no-run
# 对 Cargo 输出的每个测试产物重复以下两条命令，串行执行。
llvm-objcopy --strip-debug --remove-section=name "$TEST_WASM" tmp/wasm-tests-stripped.wasm
wasm-bindgen-test-runner tmp/wasm-tests-stripped.wasm
```

`--target web` 打包的命令行工具同样建议先 `llvm-objcopy` 再以 `--out-name Ziel` 输出，浏览器只加载 `tmp/` 下的副本。
