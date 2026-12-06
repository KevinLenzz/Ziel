# Ziel：AI 编码规则

本规则适用于本仓库内所有 AI 编写或修改的 Rust 代码（含测试、示例和构建脚本）、Cargo 清单及相关构建。动手前先阅读受影响的模块和 `Cargo.toml`，保留用户未完成的改动。

## 使用现代稳定 Rust

- 项目采用 Rust 2024。新增或修改代码时，若旧写法有**已稳定、当前工具链支持、语义等价**的惯用替代，必须使用现代写法。不要从旧教程或旧文件照抄已弃用或已被取代的写法。
- 先检查 `Cargo.toml` 的 `edition`、`rust-version`（若有）和项目的工具链约定。Rust edition 不等于编译器版本；不要仅因本机能编译就提高最低版本，也不要为了使用新语法引入 nightly、升级工具链或添加依赖。

| 避免继续使用                                                                 | 优先使用（满足条件时）                                                                            |
| ---------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| `try!(read())` 或仅用于原样提前传播错误的 `match`                            | `read()?`；若需要记录日志、补充上下文或降级，保留对应处理                                         |
| `match`/`if let` 只为解构一支，另一支直接 `return`、`break` 或 `continue`    | `let PATTERN = expr else { … };`，让后续逻辑保持在主路径上                                        |
| 多层 `if let`/`if` 只为共同守卫一个分支                                      | Rust 2024 的 let chain，如 `if let Some(item) = item && item.is_ready() { … }`（需要 Rust 1.88+） |
| `format!("{}", name)` 或 `format!("{name}", name = name)` 仅转发同名局部变量 | `format!("{name}")`；复杂表达式仍使用参数                                                         |
| 依赖的普通 `extern crate` 声明、可以显式导入的 `#[macro_use] extern crate`   | 直接引用 crate 路径，或用 `use` 显式导入项和宏；保留确实需要的 `extern crate alloc` 等声明        |
| 早期 Rust 的裸 trait object，如 `Box<Trait>`                                 | 对确实需要动态分派的对象写 `Box<dyn Trait>`；不要把泛型和动态分派互换                             |

- 这不是「越新越好」。清楚表达多分支的 `match`、简单的 `if let` 等仍是惯用写法。替换前检查求值顺序、借用、临时值析构时机和错误处理是否保持不变；如果兼容性或语义要求保留旧写法，在交付说明中说明原因，必要时在代码旁留下简短注释。
- 只改本次任务触及的代码，不全仓库做语法升级，也不通过添加 `#[allow(...)]` 回避相关诊断。

## Rust 工程规范

- 遵循 `rustfmt` 默认风格。命名表达领域含义；默认私有，仅在需要时扩大可见性。注释解释设计原因或不变量，不复述实现。
- 注释按「其他 agent 能在没有本次对话上下文时接手」的标准编写：模块和关键函数说明职责、数据流、状态机、缓存键、生命周期、线程/异步约束及失败路径；平台分支要写清原生与 wasm 各自的行为、降级方式和原因；跨模块协议要写清调用方与被调用方的约定。不要用注释复述代码，也不要只把关键决策留在提交信息或对话里；代码变化时同步更新注释，过期注释视为缺陷。
- 把领域状态和转换与 egui 绘制、文件 I/O 和平台调用分开。枚举表示互斥状态，结构体表示同一概念的数据；例如用 `enum Split { Diff, Usage, Closed }`，而不是多个可能冲突的布尔值。新增行为优先放进职责明确的小函数或模块，不持续堆进 `main.rs`。
- 优先使用借用、切片、迭代器和标准库。不要为了绕过借用检查随手 `clone` 大对象、加全局状态或引入同步原语；有需要时说明原因。
- 用户输入、磁盘、字体、外部工具和平台 API 都可能失败：用 `Result`/`Option` 传播错误或提供有意义的降级，不在 UI 路径用 `unwrap` 掩盖错误。`expect` 只用于已保证的不变量，并说明原因。默认不用 `unsafe`；确有必要须先说明并写明 `SAFETY` 不变量。
- 新依赖应有明确用途、许可证兼容，优先启用最少的 feature。不要未经要求升级无关依赖；应用依赖变动时同步更新 `Cargo.lock`。不要添加无明确理由的 `#[allow(...)]` 来通过检查。
- `THIRD_PARTY_LICENSES.md` 与 `THIRD_PARTY_NOTICES.md` 永远使用英文，不随界面语言或 README 本地化翻译。每次新增重要的第三方库时，必须检查其许可证、更新这两份文档中需附带的版权与许可文字，并同步更新 `docs/third-party.md` / `docs/third-party.zh-CN.md` 的致谢与上游 GitHub 超链接（README 只保留简要致谢和文档链接）。
- 修复或新增状态逻辑时补针对性测试，覆盖成功、取消及边界条件。交付 Rust 改动前运行 `cargo fmt --check`，并按下面的双目标规则检查、构建和测试。

## 提交与推送

- 每次 push 前必须先检查 CI（`cargo fmt --check`、双目标 Clippy/build、原生测试、wasm 浏览器测试、`cargo deny` 许可证检查），把用户可见的变化写入 `CHANGELOG.md`，并同步 README/docs 与相关许可证文档；确认工作区只包含预期改动后先 commit，再 push。CI 未通过或仍有未验证、未提交改动时不得 push。
- `CHANGELOG.md` 是从 0.1.0 起所有发布历史的唯一权威记录：顶部固定保留 `## [Unreleased]`，开发中的用户可见变化先按 Added/Changed/Fixed/Security 记入该节；发布时将它改名为 `## [x.y.z] - YYYY-MM-DD`，同步版本号后提交并打 tag。旧版本章节永久保留，不得删除或改写。GitHub Release 正文由 `scripts/extract_changelog.py` 按 tag 抽取对应章节，缺失章节会令发布失败。

## 双目标兼容与验证

- 任何新功能、依赖或平台能力评估都必须先明确两个构建目标：原生 `x86_64-unknown-linux-gnu` 与 Web `wasm32-unknown-unknown`。不得只实现其中一个目标后默认另一个可用。若某项能力无法同时兼容两端（例如本地文件系统、原生进程、线程、系统字体、剪贴板、终端、语言服务器等），必须暂停实现并先询问用户，说明两端各自的实现方案（共享逻辑、平台分支、降级行为、依赖和验证方式），由用户确认后再写代码；不得自行选择一端、引入不可移植依赖或留下只有单端可用的实现。
- 项目同时支持 Web（`wasm32-unknown-unknown`）和原生 x86-64 Linux GNU（`x86_64-unknown-linux-gnu`）。共享代码必须兼容两者；文件系统、原生进程或线程、窗口等平台能力要通过目标条件编译和平台实现隔离。Web 上没有对应能力时，提供明确的降级或提示，不让功能在浏览器里崩溃或假装成功。
- Linux 可执行程序必须通过 `eframe::run_native` 启动原生桌面窗口，不能改成启动 Web 服务或浏览器；Web 构建通过 `eframe::WebRunner` 启动，两端共享 egui 应用逻辑。当前不提供 headless `exec` 或 app-server：纯浏览器没有服务器端计算，原生主程序也被限制为 `run_native`。若将来需要，必须作为独立原生二进制或库 API 另立架构决策，并保持 Web 无服务器、无持久存储的约束；不得把主程序改成服务。会话 JSONL 导出是两端共用的无服务器事件接口，不是 `exec`。
- **Web 计算边界与本机连接**：静态页面发送后，所有界面与编排逻辑都在浏览器内的 wasm 中运行；不得把推理、工具调用、附件解析或适配器计算发给提供页面的服务器。需要外部能力时，由用户显式配置目标，wasm 直接连接该端点：模型基址、MCP HTTP、搜索/抓取/图片/文档/语音 Rhai 适配器、终端 WebSocket 网关都允许 `localhost` / `127.0.0.1` / `::1` 的 HTTP/WS（受浏览器 CORS 与 HTTPS 混合内容策略约束），也允许用户配置的 HTTPS 地址。浏览器不能启动本地 stdio 进程；本机 MCP 必须以 HTTP 方式运行并用 URL 配置，不能把 stdio 行当作可执行入口。需要本地 Git、后台 shell 等本机进程的能力，只有用户自己在本地以 HTTP/WS 服务暴露并定义协议后才能接入；当前 Diff 的浏览器路径仍是粘贴 unified diff，不是页面服务器计算。
- 每个新功能从设计和实现开始就必须考虑 Web 端：明确浏览器交互、权限及平台能力差异，尽量复用共享逻辑；无法提供等价功能时，给出可用的替代方案或清楚的不可用提示，并补测对应的浏览器路径。不能只完成原生逻辑，把 Web 兼容性留作事后补救。
- 每次测试项目都要验证两个目标，不以当前宿主目标的默认 `cargo test` 代替双目标验证。对每个目标显式指定 `--target`，执行 `cargo clippy --target <目标> --all-targets -- -D warnings`、`cargo build --target <目标>`，并运行该目标的测试。原生用 `cargo test --target x86_64-unknown-linux-gnu`；Web 用项目配置的浏览器测试 runner 执行 `cargo test --target wasm32-unknown-unknown` 或等效的 Web 测试流程。
- GUI 改动还要在原生窗口和浏览器中分别验证相关交互。缺少目标工具链、Web 入口、测试 runner 或运行环境时，明确报告哪个目标的哪一步未完成及原因；编译通过、仅编译测试或只运行其中一个目标，都不能算双目标测试通过。
- 临时验证脚本（如 Python、Node.js）、截图和日志统一放在仓库根目录的 `tmp/`（已被 Git 忽略），不要写入 `target/`。脚本可以读取 `target/` 下的构建产物。

### 测试内存纪律

测试和构建可能链接出一个接近 GB 的调试二进制；并行跑多个目标、多个 rustc 作业或浏览器实例容易触发 OOM。内存不足时按下面的顺序降载，但不得以降载为理由跳过任一目标的验证：

- **串行执行**：同一时间只跑一个目标。先跑 `cargo fmt --check`，再跑原生检查/测试，最后跑 wasm 检查/测试；不得同时启动原生与 wasm 的 `cargo test`、`cargo clippy` 或 `cargo build`。`cargo` 的文件锁只能阻止并发写，不能降低峰值内存。
- **限制编译并发**：测试构建使用 `CARGO_BUILD_JOBS=1`（或 `cargo test -j 1`）；内存特别紧张时先 `CARGO_BUILD_JOBS=1 cargo build --target <目标> --tests` 单独完成测试二进制，再重复运行该二进制，避免反复链接。
- **减少调试信息**：内存不足时用 `CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0` 或 `--profile test` 重新构建测试；不要为此修改发布 profile 或提交无关的 `Cargo.toml` 变更。若必须长期启用，先单独提出 profile 变更并用 `cargo test` 验证。
- **限制测试线程**：原生全量测试使用 `cargo test --target x86_64-unknown-linux-gnu -- --test-threads=1`；wasm-bindgen-test-runner 不接受 `--test-threads` 参数，使用 `RUST_TEST_THREADS=1` 并按过滤组拆分。先按模块过滤跑目标子集（例如 `cargo test --target <目标> capabilities::`），通过后再跑全量；不要为了省内存把全量测试拆成互不相关的永久脚本。
- **wasm 浏览器隔离**：wasm 测试一次只跑一个过滤组，确保上一轮的 `wasm-bindgen-test-runner`、浏览器进程和临时 profile 已退出；不要在原生测试尚未结束时启动浏览器测试。
- **清理与观测**：磁盘或内存紧张时先删除旧的测试二进制（至少 `cargo clean -p Ziel` 后重建），再用 `/usr/bin/time -v` 记录 `Maximum resident set size`，把命令写进 `tmp/` 日志。出现 OOM 时记录目标、命令、峰值和失败测试名，不要静默重试。
- **回归要求不降低**：降载只改变执行顺序、并发度和调试信息，不改变覆盖范围。最终仍须完成 `cargo fmt --check`、两个目标的 `cargo clippy --target <目标> --all-targets -- -D warnings`、两个目标的构建和测试；缺少环境时按上一条明确报告未完成项。

## egui 交互与设计约定

- 用户最新明确说明的交互优先于 Penpot 静态画板和旧实现。画板用于还原布局、字号和已有素材；不从图标形状猜测业务行为。设计没定义且会影响用户操作的行为，先询问。
- 侧边栏默认折叠。悬停窗口最左侧的窄带时从左滑入。折叠时用从左向右渐隐的天蓝色提示带标出同宽热区；主对话和输入区的左侧控件与该热区留有间距。展开后右边缘的阴影覆盖主对话视图；底部锁只切换侧边栏是否固定，不影响发送或输入。已固定显示闭锁，未固定显示开锁。
- 侧边栏所有行一律不缩进：Workspace/Chat 分组标题、每个命名工作区标题、以及命名工作区下的会话行，左缘都与分组标题对齐，悬停/选中的圆角矩形宽度完全一致（不得用 `ui.indent` 嵌套命名工作区）。命名工作区会话行的任务状态圆点必须与 Chat 会话行的状态圆点横向坐标对齐（同处前导列），连接图标统一靠右显示。
- Chat、Workspace 标题行与 Chat 会话项共用同宽、同线宽和同圆角的悬停边框，左侧略微内缩以避开窗体边缘，右侧仍贴齐侧栏；展开箭头和状态圆点与左侧描边留出间距。Chat 会话项选中时沿用同一边框，不改变行布局和整行悬停区域。悬停渐入浮雕阴影，选中保留背景填充；两种状态同时出现时不叠画描边。选中或悬停时均显示 `>>`，它只是图标，不是按钮。所有可归档行（Chat 会话、命名工作区标题、Node 行、命名工作区或其 Node 下的会话行）任意位置按住左键向右拖动即可归档；`Workspace`/`Chat` 两个分组标题不可归档。拖动 Node 行时其下会话必须按层次跟随同一偏移与淡出；拖动命名工作区标题时其下 Node 与会话一起跟随。整行和图标随拖动右移并淡出，超出侧栏的部分仍绘制在主对话区上方。有效拖动松开后归档并从左侧列表移除，反向拖动、点击或取消不应归档。Chat 会话行支持按住 Ctrl 逐项单击多选；普通单击恢复为只选中该项并打开它。多选后，在任一已选项上右拖，会让全部已选项同步过渡并一起归档。归档不是删除：`Workspace.archived`、`Session.archived` 与 `Book.archived_nodes`（节点归档状态属于状态而非 TOML 配置）经 `Book::is_visible` 统一决定侧栏可见性，transcript 全部保留；在「更多 → 归档」中查看已归档工作区/节点/会话，可单项恢复、全部恢复，或永久删除。永久删除节点会级联删除其会话与派生会话，并清理归档标记；至少保留一个会话的限制同样适用。归档当前所在的节点或工作区后会切换到第一个仍可见的会话，不得停留在已隐藏会话上。
- UI 文字统一放入 `src/ui/i18n.rs` 字典（`Lang` + `Key` + `t(lang, key)`），当前语言存于 `Book.language` 并在「更多」提供切换；新增界面字符串应加进字典，不要直接硬编码在绘制代码里。
- 颜色与字号统一来自 `src/ui/theme.rs`（`Palette` / `Typography` / `app_visuals_for` / `ThemeKind`）：内置默认主题拆为 `DefaultLight` 与 `DefaultDark`，另有 Catppuccin 的 Latte、Frappé、Macchiato、Mocha；新增颜色或字号先扩展 `Palette` / `Typography`，不要散落硬编码。新增主题只需增加一套调色板与 `ThemeKind` 分支、加入 `ThemeKind::all()` 并在「更多」暴露切换。「更多」顶部的主题选择器是带真实调色预览的卡片（`theme_card`），六张卡片同排显示，窄窗口横向滚动；点击后统一走 `Harness::apply_theme` 更新应用视觉、纹理、公式与 Mermaid 颜色。侧边栏底部的浅色/深色切换必须使用 `Book.light_theme` 与 `Book.dark_theme` 两套已配置主题，在「更多」分别选择，不得在切换时强制回默认主题。界面字号保存在 `Book.font_size`，在「更多」顶部切换；它独立于窗口布局缩放，缩放窗口只改变间距与控件尺寸，不得改变字号。
- 更多视图、模态对话框与所有小 list（`show_menu`，含其二级菜单）不得沿用 egui 默认的小字窄行距：统一经 `roomy_style` 套用舒展排版（Body/Button 16、Heading 21、Small 12、Monospace 14，按 `Book.font_size` 经 `theme::text_styles` 缩放；`item_spacing=(10,9)`、`extra_text_line_spacing=4`、`button_padding=(12,7)` 等间距乘 `art.scale`）；小 list 另用 `button_padding=(10,6)`、`item_spacing.y=4`。新增任何使用默认风格控件的表面必须套用同一排版，并有测试断言字号不回落到 egui 默认，也不能随窗口缩放。「更多」采用设置窗口布局：左侧分类导航、右侧滚动内容区；快捷键页用三列表格（动作／绑定／更改），冲突动作与提示用警告色。「更多」内容以 `body`（左右 14×scale、底部 8×scale 内缩）为裁剪矩形，不得用窗口 `bounds` 裁剪；主题卡片横向滚动视口限宽，仍有内容时用 paper 色渐变淡化右缘而不是硬切。
- 同一行出现「标签 + 输入框／字段」时必须使用 `src/ui/widgets.rs` 的 `labeled_input`；标签后接按钮组或多个控件时使用同模块的 `labeled_row`，并由 `button_row_height` 统一交互行高。不得直接写裸 `ui.horizontal` 摆放标签和输入框，否则标签与编辑器文字的中轴会错开。新增或修改此类组合必须补中轴对齐测试，并同时检查原生与 wasm。
- 侧栏会话名是会话内容的总结，不是用户命名。长度超出圆角矩形时，悬停让文字像灯带一样向左循环滚动并无缝接回；不改变行高、描边宽度、左缘或状态圆点列。
- 消息输入框：Enter 发送、Shift+Enter 换行（ plain Enter 的键事件须在 TextEdit 处理前消费掉，避免同时插入换行）。回复生成中按 Enter 不发送新请求，而是把草稿（含附件）存入该分支的「排队消息」区，显示在输入区上方：标题带条数与「清空全部」，每行提供「移除」「编辑」「引导」「立即发送」，不得使用 egui 默认小字样式。队列按分支（thread id）存于内存（`src/sessions/message_queue.rs` + `src/ui/queue_ui.rs`），不属于草稿、transcript、`SessionStore` 或浏览器存储，重启/刷新不恢复；删除分支时必须同时清除队列。编辑排队行使用列表下方的独立编辑器，只改该行内容，不得暂停列表其余行渲染，也不得改动草稿。「引导」在该次回复的下一个已完成工具批次提交时发送（rig 的 `ToolExecutionCommitted`；不得用 `ToolExecutionStarted`、token 或 `CompletionCall`），没有工具则等当前回复结束。该边界结束当前流时，先把已显示正文存入历史，再发送被授权的那一行；队列已清空、移除或目标失效时必须暂停，不得改发其他行。「立即发送」取捎当前请求（`RunControl` 同时置中止标志与 abort handle），先把已显示部分连同「回复已中断」提示存为回答（不得当作子代理成功摘要），再优先发送该行；旧 worker 尚未释放分支槽位时保留该行优先级，待槽位空出再发，不报错丢弃。发送失败或用户点停止后队列暂停，点「立即发送」可恢复；清空、移除、取消后不得静默发送任何行。队列高度受 pane 高度限制并可滚动，不得挤掉输入框或两侧按钮。
- 所有 egui `TextEdit` 必须提供右键「复制／剪切／粘贴」菜单（`clipboard::edit_menu`，动作排队到下一帧作为 `egui::Event` 送达焦点控件；原生用 `arboard` 读剪贴板，Web 用 Clipboard API）；终端右键粘贴依赖 `egui_xterm` 的 `native-clipboard` feature。
- 输入框的 `/` 行内选择器：仅在草稿最后一行的最后一个空白分隔 token 以 `/` 开头时弹出；上方以带可滚动条的小卡片显示命令、模型、skill、工作区文件或权限。命令集固定为 `/compact`、`/model`、`/skills`、`/file`、`/permissions`、`/stop`、`/new`、`/clear`、`/help`；卡片支持 ↑/↓ 选择、Enter/Tab 执行、Esc 关闭，必须在该帧 TextEdit 处理按键前消费这些键（Shift+Enter 仍保留换行）。命令与 GUI 必须共用同一状态路径：`/compact` 调用 `compact_context`，`/model` 调用 `select_model` 与统一的模型切换压缩逻辑，`/permissions` 复用会话权限规则，`/stop`/`/new` 复用现有按钮动作，禁止命令另写一份配置或历史。`/skills` 列表同时包含内置 skill 与 `Book.local_skills`，选择后只作为本轮上下文注入，不写入 transcript；`/file` 选择工作区文件后走与附件按钮相同的读取、大小和去重规则。浏览器没有本机文件/进程能力时，卡片显示明确不可用提示，不伪装成功。
- 模型切换必须使用同一条统一路径：记录旧/新描述符的 `context_window`，新窗口更小时对会话调用 `compact_for_window`（保留最近若干轮）；分支正在生成时不得在 worker 下修改摘要，只在下一轮由 `context_for` 自动压缩并提示。切换后下一次发送必须重新解析端点、模型键、思考/effort 和工具能力；不得复用旧端点或旧能力快照。
- 手动摘要按钮与 `/compact` 只压缩较早历史，至少保留最近 4 轮原文；自动压缩由 `context_for` 按模型描述符窗口执行，禁止把手动摘要实现成“总结全部历史后下一轮只剩摘要”。摘要写入 `Thread.summary`（会话状态），不得改写或删除 UI 可回看的 transcript。
- 发送后用户自己的消息必须立即渲染在历史末尾（不等回复成对出现）；等待/流式回复用底部的旋转 loader 图标＋「停止接收」按钮表示，并自动跟随滚动（用户向上滚则停止跟随）；不得在视图顶部放「等待回复」横幅。可观察到推理阶段时，在当前回复正文之前显示 Lucide 图标与「推理中」；模型提供的文本或摘要用默认折叠的区块流式更新，只有推理事件或非零推理用量、没有可读文本时提示「思维链隐藏」。无事件的等待不视为推理。已完成的推理预览有大小上限，是历史展示数据，不混入正文、记忆摘录或下轮请求。小 list 悬停描边的行高公式必须包含 `extra_text_line_spacing`，否则描边逐行错位。
- 中文优先加载系统微软雅黑，不打包其专有字体文件；英文使用 Tektur，字号以设计稿为准。界面图标统一通过 `src/ui/icons.rs` 使用 Lucide（例如 `Icon::ChevronRight`），不要复用 Penpot 导出的控件图标；头像等非图标素材不受此限制。
- 终端分屏用 `egui_xterm`（0.3，`pty` feature）承载：原生通过本地 PTY 启动 shell，Web 无本地 shell 时显示明确的不可用占位而非假装成功；终端主题随应用主题切换（light 用浅色终端主题，dark 才用黑底；切换时更新 runtime 主题而不重建 PTY），关闭终端 pane 时释放 PTY。终端 pane 与其他工作 pane 同等地位，可分割/关闭/拖动分界线；工作 pane 顶部预留关闭叉叉的 chrome 条，终端/文件树内容不得被叉叉覆盖。
- 浏览器 pane（`src/dock/browser.rs`）仅 Linux 原生内嵌渲染。发布包在 `Ziel` 同目录携带 `libexec/ziel-servo`（固定 Servo v0.8.0，见 `support/servo/` 与 `scripts/build-servo.sh`），每个浏览器标签页启动一个独立进程；主程序与它通过继承的 stdio 传递长度前缀 JSON 请求和 RGBA 帧（`protocol.rs`，版本化、视口上限 2048、命令/文本/消息大小受限）。主程序不得链接 Servo 或 SpiderMonkey；辅助进程不得读取 Ziel 配置、transcript 或工作区，也不得提供给 Rhai、模型工具、`eval_js` 或附件解析。地址只允许无凭据 HTTP(S)；页面导航、弹窗、权限、上传与自定义协议默认拒绝，网页存储使用临时目录。关闭标签页、切换会话或应用退出必须终止并回收进程；`release_tab_state`/`release_dock_runtimes` 同时释放 `Harness.browsers`。网页内容不会进入 AccessKit 树，`harness_pane` 只能列出标签页，不能读取或输入网页。Web 版没有本机进程，保留「在新标签页打开」。辅助程序依赖 X11/XWayland 与系统图形库；纯 Wayland 无 DISPLAY 时明确提示不可用。改动协议必须同步 `protocol.rs`、`support/servo/main.rs`、`scripts/test-servo.py` 和两目标测试。
- 主视图的分屏树由 `egui_dock` 0.22 的 `DockState<Pane>` 维护，不得再自研 pane 树或绕开它重写分割、拖动与最小尺寸逻辑；`Pane` 是 tab（`id` + `content`），`id` 用于键控终端会话。概念上 **pane 是实体的分屏，view 是 pane 中显示的视图**：`Conversation`、`Diff`、`Usage`、`Terminal`、`Files` 都是 view。**默认只有一个全宽主对话 pane**，工作 pane 由分割按需创建，不在启动时预开。dock 整体位于全局 header（42）下方，tab 栏可见（高度 26）；每个 pane 的 tab 显示该 view 的标题，工作 pane 的 tab 带 egui_dock 自带的关闭叉叉，主对话 tab 不可关闭、不显示叉叉，关闭终端 tab 时由 `on_close` 移除对应 `terminals[id]` 释放 PTY。`MainViewActions` 的左右图标左键以默认向右打开视图选择窗，上下图标默认向下；右键菜单：左右图标只留「向左分割」「向右分割」，上下图标只留「向上分割」「向下分割」。每个菜单项与左键都先弹出视图选择窗（Diff／终端／文件树／用量），选定后才分割；空间不足时拒绝并提示。分割后焦点移到新 pane。**必须保留 egui_dock 的拖动排版**：`draggable_tabs(true)` 让 tab 可拖动，拖到另一个 pane 的 tab 栏可并排/换位，拖到 pane 体或边缘投放区（五区预览）可重新分割；`allowed_splits(AllowedSplits::All)` 开启投放区；分隔线由 egui_dock 拖动调整大小（双击均分），`separator.extra = MIN_PANE` 限制最小尺寸，应用只在指针位于相邻 pane 之间时设置 `CursorIcon::ResizeColumn` / `ResizeRow`。不得把 tab 拖成浮动窗口（`allowed_in_windows(false)`），也不启用 egui_dock 的浮动窗口。焦点 pane 内侧绘制短程向内的黄绿色透明渐变。每个 pane 的内容渲染必须裁剪到自身矩形，超出部分截掉，不得溢入相邻 pane。
- AI pane 感知与控制统一内核：`src/dock/pane_control.rs` 同时服务原生与 wasm，负责布局/内容报告（`list`/`read`）与动作（`input`/`open`/`close`/`set_view`/`focus`/`move`），并通过 `Option<Control>` 队列把模型请求交给 UI 线程执行；工具注册留在 `agent_runtime` 宿主适配层，rig 类型不离开库内核。主对话标签页是锚点：不得新增第二个 conversation，任何动作不得关闭、替换或移动它，因此主对话所在物理 pane 永远存在；其余标签页受 `MIN_PANE` 与目标存在性校验。**除主对话外，pane 数量不受限制**：terminal/files/diff/usage 是类型视图，可重复打开任意多个（空间不足时改为同一 pane 的新标签页）；只有具体对象视图（某一 markdown/editor 路径、adapter 脚本、提示词编辑器、指南）才复用已有标签页。`set_view` 允许把某个 pane 改成已在别处显示的视图；关闭时只在最后一个显示该对象的标签页消失后才释放缓存。`input` 只向用户已连接的本地 PTY/远程网关写入文本，`submit=true` 可执行命令；仅在会话权限为 Auto/FullControl 时向模型提供，且不得自行建立 shell、连接网关或修改终端设置。模型只能通过只读 `find_skills`/`read_skill` 读取内置 `assets/skills/pane-control.md`，该 skill 不授予 shell 或写工作区权限。新增 pane 能力必须扩展该内核与 skill，不得在别的模块另起一套 pane 控制；两个目标都要测试布局报告、保护规则和动作执行。外部 AccessKit（例如 agent-desktop）对 egui_dock tab 的激活/关闭和分隔条 `SetValue` 必须回写同一 `Book.layouts` 快照，并复用 `pane_control` 的缓存释放规则；tab 与关闭按钮的 AccessKit 描述必须带稳定 pane id 和 view 类型，不得另建一套布局状态。若将来把动作开放给用户脚本，必须另立架构决策并保留同样的主 pane 保护。
- 每个会话的分屏布局（结构、分隔比例、标签页身份与焦点）按根 thread 独立持久化：原生存于 `Book.layouts` 并写入 `sessions-v1/metadata.json`，Web 只能暂存在当前标签页 `sessionStorage`；它属于会话状态而非配置，不进入 TOML（`src/config/doc.rs` 不包含 `layouts`），也不得只留在内存。切换会话先保存旧布局并释放该 dock 的终端 PTY/连接草稿，再加载新布局；删除会话必须清理其布局。布局快照由 `src/dock/layout.rs` 的版本化 `DockLayout`（无 UI 依赖）表示，`src/dock/layout_ui.rs` 负责 encode/decode 与每帧同步（拖动分隔线时延迟写入）。文档标签只保存工作区相对路径并在恢复时重新读取，拒绝绝对路径、`..`、反斜杠与工作区外路径，不自动重读附件；失效的文件/适配器/提示词标签直接丢弃。恢复必须校验恰好一个主对话标签页，未知或损坏的节点/视图变体不得让整个 `metadata.json` 反序列化失败，布局不可用时回退为单个主对话 pane，绝不损坏会话数据。
- 主视图右上角的分屏工具条是 `Foreground` `Area` 上的浮动控件，覆盖右上 pane。实现必须把 Area 放在工具条位置（`fixed_pos(toolbar.min)`），并在绘制时 `ui.expand_to_include_rect(toolbar)`，让 Area 矩形覆盖工具条整块背景与按钮；只调 `ui.interact` 不会增长 Area 矩形。原因：`egui_dock` 判断是否聚焦某个 leaf 时比较 `Context::layer_id_at(pos)` 与自身 layer，而 `layer_id_at` 只看 Area 的矩形、不看其中 widget；Area 矩形为空时，工具条空白处的点击会穿透并聚焦下面的右上 pane。任何覆盖 dock 的浮动控件都必须保证 Area 矩形覆盖其可见且可点击区域，并保留 `layout_tests::clicking_the_split_toolbar_background_does_not_focus_the_pane_beneath` 回归测试（若删掉 `expand_to_include_rect`，该测试必须失败）。
- 优先用 egui 布局、可用尺寸、滚动与换行分配空间，不以画板绝对坐标定位普通控件。仅在原生窗口边缘命中、动画或自绘图形确有需要时计算相对坐标。侧栏滑出时主面板同步缩窄；应用不自行裁剪窗口外角，系统标题栏隐藏，自绘窗口按钮保留；原生窗口只能通过左上角的拖动图标按住左键移动，不使用隐形标题栏拖动区。Web 不显示原生窗口控件。
- egui 控件使用稳定 ID、明确的 `Sense` 和可读提示。交互命中区应跟随布局；普通可点击控件悬停时显示食指，保留拖动、缩放、文本编辑等专用光标。动画基于时间而非帧数，仅在需要时请求重绘。把可测试的状态转换从绘制中拆出。
- 图标点击后的小列表必须通过 `show_menu` 打开。它复用纸色底、2 点墨色描边和 5 点圆角；行悬停显示同宽描边，不用 egui 默认灰底或 1 点细线。不要直接调用 `egui::Popup::menu` 或另写弹出样式。
- 图标控件悬停时立即显示无填充的圆角描边，再渐入浮雕高光和阴影，不用灰底。按可见轮廓统一普通图标大小，并在缩放轮廓时补偿 SVG 描边宽度，保持 Lucide 控件图标的线宽一致；不拉伸素材，也不缩小点击区域。
- 「按原问题重新生成」必须走真实模型请求，不得再用演示回答覆盖历史。重发时复用原问题，上下文截止到该轮之前（不含要替换的回答及其后的问答），也不注入当前同伴消息、记忆和分屏工具；有附件的旧问答不自动重读本地文件，须提示用户重新附上并自己发送。新回答只能作为该轮的备选版本保存：最后一轮的新回答成为当前回答，更早轮次保留原回答以保证后续上下文不变；旧版本以只读折叠区展示。重生成不会回滚任何文件或工作区状态，可被打断；忙或有排队消息、本地演示、目标已变化时拒绝并提示，不得静默改写其他轮次。
- 聊天输入区采用三栏 flexbox：左栏纵向放分享、截图、静音，中间是无边框的消息输入框，右栏纵向放语音输入、发送、附件、对话AI配置（sliders-horizontal）、会话管理等。主轴竖直、副轴水平：高度不足时两侧按钮各自换列（一列变两三列），多出的列向内挤压中间输入框宽度，按钮不得穿出输入区；不得把两组按钮移到输入框下方。输入框空内容时不显示滚动条（`TextEdit::desired_rows(1)` 压低空内容固有高度，外层 `ScrollArea::min_scrolled_height` 撑开输入区）；placeholder 与输入文本同字号、用灰色。对话AI配置点击后用 `show_menu` 开小 list，含模型／思考强度／思考模式／权限／联网搜索五项；模型（加粗供应商小标题＋其下模型）、思考强度（随所选模型变化）、权限（完全控制／仅聊天）用 hover 二级菜单（`ui.menu_button`），思考模式与联网搜索为开关行；联网搜索开关已从右上工具栏移入此处，工具栏只留分割按钮。未接真实服务，一律标注演示。
- 主对话视图纵向滚动，每对问答有一根右侧跳转横棍。当前阅读位置的长横棍固定居中，上下只显示有限数量的相邻短横棍，离中心越远越透明；跨问答滚动时，短横棍按棘轮逐格滑动，仍可点击跳转。向上滚离底部时，在输入框上方居中显示同一排四个按钮：前三个分别一次性跳到最新用户消息开头、最新 AI 回复开头和对话底部；最右侧是「跟踪最新输出」，立即回到底部并持续跟随流式回复（回复结束时也留在底部）。向上滚动或手动跳转会暂停跟随，流式回复结束时不得把暂停中的读者拉走。底部始终为操作提示预留空间，不挤动输入框。
- 会话的任务状态与其 LLM 连接状态分别显示。成功用绿色、失败用红色，亮色表示未查看、深色表示已查看；白色圆点表示 AI 正在工作，琥珀色圆点表示等待用户操作，灰色方块表示已停止，空心灰圈表示排队中。打开会话只把已有的未查看结果标为已查看。LLM 重连使用旋转加载图标，断线沿用 Lucide `WifiOff`，两者都不表示系统网络状态，也不随联网查询选项变化。
- 「分享这对问答」里的「生成该对话图」独立排版完整的当前问答，不使用窗口截图，不受滚动位置影响。输入区单独的截图按钮仍截取窗口，保存成功后显示可打开图片所在目录的路径链接。
- 未连接实际服务的生成、联网、录音和上传入口，须明确标注为演示，不伪装成真实执行。

## 无障碍（AccessKit / AT-SPI / Web）

- 原生（`x86_64-unknown-linux-gnu`）通过 eframe 的 `accesskit` feature 接入 AccessKit：`accesskit_winit` 在 Linux 上启动 `accesskit_unix` 的 AT-SPI 桥，屏幕阅读器与 AT-SPI 自动化可读取窗口。`Cargo.toml` 的 native `eframe` 必须保留 `accesskit` feature；不得把该依赖改成 `default-features = false` 而不重新启用它。自定义绘制的可交互控件必须通过 `Response::widget_info` 给出角色与可读标签（`Art::button`、侧栏行、窗口按钮等已如此）；egui_dock 已为 tab/separator 提供 AccessKit 角色。
- **新增控件的 AccessKit 绑定与实现同属一个改动，不得先合入可点击界面再补无障碍。** 标准 egui 控件（`Button`、`CheckBox`、`TextEdit`、`ComboBox`、`CollapsingHeader` 等）自带节点；自绘控件必须复用 `src/ui/a11y.rs` 的 helper（`toggle`、`tree_item`、`disclosure`、`painted_label`、`link`、`progress`）或等价地同时调用 `Response::widget_info` 与 `accesskit_node_builder`，提供正确的 Role、可读名称、选中/展开/开关状态以及 Click、SetValue 等语义动作。只加 `on_hover_text`、只处理鼠标事件、只画文字都不算绑定。新增或修改控件必须补测试：断言目标节点出现在 `accesskit_update` 中，并至少覆盖一次语义激活（原生与 wasm 共用）。第三方自绘控件没有节点时，必须像文件树 `expose_file_tree_rows` 一样补语义层；修改控件文案或状态时同步更新 AccessKit 名称与状态。
- Web（`wasm32-unknown-unknown`）的 eframe 后端没有实现 AccessKit（`accesskit_update` 被丢弃），canvas 不会自动进入浏览器无障碍树。`src/ui/a11y_web.rs` 维护一个视觉隐藏的 ARIA 树（`role=tree` → `treeitem` → `group` → `treeitem`），镜像每个 pane 与 tab 的标题、层级、是否激活和焦点；「更多」覆盖主界面时把容器标记为 `hidden`。只在结构签名变化（tab id、激活项、焦点、可见性）时重建 DOM，不得每帧重建，也不得把消息正文或文件内容复制进去。新增 pane/tab 名称必须复用 `pane_content_title`，不要另写一套标题逻辑。两个 wasm 测试（`mirrors_the_dock_into_a_hidden_aria_tree`、`hiding_the_workspace_removes_the_tree_from_accessibility`）必须保留。

## Agent runtime、通知、文件树、快捷键与 Markdown

- 可复用流式智能体内核在独立的 `crates/ziel-agent-core` 库，支持原生和 wasm，可供其他 Rust 宿主使用。内核依赖 `rig = "=0.47.1"` 作为库而不是 CLI，公开接口只暴露自身的请求、事件、取消与宿主注入的异步工具；不得依赖 egui、`Book`、会话存储、pane、内置宿主工具或执行器。
- rig 类型只能出现在内核的私有实现；`src/agent/runtime.rs` 是 Ziel 的宿主适配层，负责组装工具、附件回退、编排和 `ProviderEvent` 桥接。`Book`、JSONL transcript、compaction 与 UI 仍由 Ziel 负责，模型目录发现仍由 `provider_transport` 负责。
- 引用数据与工具输出的信任边界是固定协议，不属于可编辑提示词：`Book::context_for` 以带 `source`/`trust`/`kind` 的结构化 JSON 引用块注入节点提示词、工作区规则/索引、同伴/子代理消息与记忆；记忆和历史摘要标记为 `historical`，必须提示可能过期、冲突或被污染，需用当前工具结果或当前用户请求验证。可能包含第三方文本的工具结果必须返回 `ToolOutput::UntrustedData`（内核算子加固定边界），只有内置受控 skill 及其发现索引才能用 `ToolOutput::Text`，且 skill 仅在声明的范围内作为流程指令；不得把外部内容当作用户请求、工具授权或权限变更。
- **native 工作区执行工具**：`src/workspace/tools.rs` 在原生构建按会话权限注册 `read_file`、`glob`、`grep`、`write_file`、`apply_patch`、`shell`，自动/完全控制还注册 `background_shell`、`background_output`、`background_stop`、`background_list`；wasm 没有本机文件系统或进程能力，`Access::with_policy` 恒为 `None` 且绝不注册这些工具，界面需提示使用桌面版。权限映射：`ChatOnly` 无工具，`Plan` 只读，`AcceptEdits` 可写，`Auto`/`FullControl` 额外允许 `shell` 和后台任务。所有文件路径必须是工作区相对路径，拒绝绝对路径、`..`、符号链接逃逸。`shell`/`background_shell` 先按 `exec_rules` 做最长前缀 allow/ask/deny 判定，`approval = on_request` 时通过 UI 逐次审批，`sandbox = workspace_write/read_only` 时用 bubblewrap 运行；找不到 `bwrap` 必须失败关闭，不得静默降级为无沙箱。命令有长度、输出上限和超时后杀进程组；后台任务按进程组停止，输出有界；所有工具结果用 `UntrustedData`。能力在发送时快照，排队期间的权限/目录/规则修改不得改变该次运行；Chat 会话和重生成不获得这些工具。浏览器不注册 shell、后台任务或沙箱，但仍往返 TOML 中的同一配置。
- **Diff、代码审查、目标与计划**：Diff 视图在原生读取会话目录的 `git diff HEAD`（含未跟踪文件），使用有界快照和共享 unified-diff 解析；浏览器没有本地 Git，允许粘贴 unified diff 解析，不能读取时明确提示。代码审查是纯文本请求，使用会话 `review_model`（缺省用主模型），不得修改文件或伪装运行测试。目标属于会话状态（metadata，不是 TOML），按用户设定注入上下文；`plan_mode` 只把本次工具范围收窄为只读，不改变保存的权限档位。
- **MCP（Model Context Protocol）**：`Book.mcp_servers` 与 TOML `[[mcp.servers]]` 保存用户配置。stdio 只能在原生启动；HTTP 仅在 HTTPS 或 localhost HTTP 上允许，浏览器要求端点允许页面来源的 CORS 并明确提示失败。模型只通过 `mcp` 工具的 `list`/`call` 访问服务器，结果一律 `UntrustedData`；只读服务器可在计划/接受编辑权限调用，其他服务器需要自动/完全控制。stdio 行在 Web 保留配置但显示不可用，绝不尝试启动进程；调用走与配置相同的校验与大小上限。
- **桌面操作（agent-desktop，原生可选）**：原生构建可把外部 `agent-desktop` CLI 暴露为模型工具 `desktop`，默认关闭，在「更多 → 桌面」显式启用并填写可执行文件（留空从 `PATH` 查找 `agent-desktop`）；Web 无本机进程能力，必须显示明确不可用提示且绝不注册该工具。配置项为 TOML `[desktop]`（`enabled`、`executable`），走 `Document` 校验与 metadata/TOML 双写，不得只存内存。工具只在启用且可解析时注册，并在发送授权时快照可执行文件路径（排队期间的设置修改不得改变该次运行）。每次调用必须直接 `execve` 该二进制、不经过 shell，命令只能来自 `src/agent/desktop.rs` 的 `ALLOWED_COMMANDS`；参数数量/长度、stdout/stderr 与总时长都要有上限；必须排除 `sandbox`、`batch`、`session`、`trace`、`cursor-overlay`、`mcp`、`skills`、`open-system-surface` 与按住键/鼠标的 daemon 命令。设置页必须明确警告：启用后模型可读取窗口内容与截图，并点击、输入、启动或关闭应用。新增命令必须同时扩展 allowlist、工具 schema 与测试；回归测试 `allowlist_rejects_unknown_and_shell_like_commands`、`runs_an_allowlisted_command_without_a_shell`、`a_hung_command_times_out_and_is_killed` 必须保留。
- 原生用独立 `ziel-rig` 线程 + `futures::executor::block_on`，Web 用 `wasm_bindgen_futures::spawn_local`；取消通过 `Arc<AtomicBool>`，每次流事件后检查。远端终止事件必须恰好一次，取消后不再发送 Done。
- 新建命名工作区时，原生用 `rfd` 的文件夹选择器（worker 线程，避免阻塞 egui）；Web 没有本机路径能力，明确提示而不是假装成功。
- 通知统一用 `egui-notify` 显示在窗口右下角：旧通知在下、新通知向上堆叠，关闭一条后上方的通知下移；主视图底部不得再保留通知条。截图/对话图保存后的「打开所在目录」链接是操作，不是通知，保留在输入区预留的一行内，出现时不得挤动输入框或分屏。
- 文件树视图必须用 `egui_ltreeview` 构建真实层级（默认全部折叠，可在「更多 → 文件树」切换为全部展开），行高、图标和文字服从 `roomy_style` 与主题；首次打开时按需扫描工作区一次。文件树使用 `src/dock/file_tree.rs` 的独立全量扫描（先收集整层再递归、目录优先的字母序、跳过 `.git`/`target`/`node_modules` 等重目录、不跟随符号链接），不得复用 `workspace_context` 里带路径预算的 AI 上下文索引，否则大目录会耗尽预算导致后续兄弟目录消失。读取失败或 Web 无本机文件系统时保留可读的不可用提示。文件右键菜单使用 `show_menu`/`show_context_menu` 的纸色描边样式。标题行右侧提供「全部展开」「全部折叠」两个按钮（Lucide `chevrons-up-down` / `chevrons-down-up`），对扫描结果中每个目录调用 `TreeViewState::set_openness`；树的展开/选中/滚动状态必须按 **每个 Files 标签页** 独立保存，键为 `(会话根 thread id, pane tab id)` 存于 `SessionControls::file_tree_states`，且 `TreeView`、`ScrollArea` 与外层 scope 的持久 id 也由该键派生；不同 pane、同一 pane 的不同 Files 标签页互不共享。不得按工作区根只存一份，也不得依赖 egui 自动持久状态，否则按钮和默认设置无法控制它，且一个视图折叠会带动其它视图。删除会话时要按存活根 thread 修剪这些状态（`apply_deletion`），避免复用的 tab id 继承旧状态；回归测试 `files_tabs_keep_independent_expansion_state` 必须保留。默认展开状态保存在 `Book.file_tree_default`（`Expanded` / `Collapsed`，默认全部折叠；旧数据中的 `RootExpanded` 反序列化为 `Collapsed`），在「更多 → 文件树」切换；切换时清空对应状态缓存，新默认立即生效。**`TreeViewBuilder` 对每个目录节点（无论 `node()` 返回展开还是折叠）都会入栈，调用方必须无条件调用 `builder.close_dir()`**；只在展开时关闭会让折叠目录残留栈帧，把后续兄弟错误嵌套进该目录（表现为根目录只剩第一个文件夹、文件夹互相折叠）。递归子节点仍可只在展开时进行。
- 打开 Markdown 文件时读取上限 512 KiB，并校验规范化路径仍在工作区内；`.md`/`.markdown` 才打开 Markdown 视图。若该路径已有对应 tab 则聚焦它；否则优先向右分割，空间不足再向下/向上，仍不足则作为当前 pane 的新 tab，不得拒绝打开。
- AI 回复与 Markdown 文件都用 `egui_commonmark` 渲染（标题、列表、代码块、引用、链接），并使用舒展字号；编辑模式仍显示原始文本输入框。
- Markdown 选区不得包含布局空白：`vendor/egui_commonmark` 与 `vendor/egui_commonmark_backend` 是带补丁的本地副本，soft break、newline、列表缩进和表格单元间距必须渲染为 `Label::selectable(false)`；不要升级或换回未打补丁的上游版本。回归测试 `selecting_markdown_does_not_copy_layout_whitespace` 必须保留，它断言划选复制不会带出行首空格或额外空行。
- 文件树中的 Markdown 仍进入渲染视图；其他文本文件进入 `PaneContent::Editor`，与 Markdown 一样优先向右分割并复用已打开的 tab。编辑器实现在 `src/render/editor.rs`：原生读取工作区内 UTF-8 文件（上限 512 KiB，含 NUL 视为二进制）并可用按钮或 Ctrl+S 写回；wasm 无本机文件系统，读取/保存返回本地化不可用提示，不得伪装成功。语法高亮复用 `code_block` 的词法分析器与用户独立的代码块主题，不启动 LSP；行号与正文同字号。长行行为由「更多 → 编辑器」的 `Book.editor_wrap` 选择：软换行按编辑区宽度折行，优先整行保持逻辑行完整并水平滚动。pane 宽度变化时软换行必须按新宽度重新折行，不得保留旧宽度或设置大于 `MIN_PANE` 的宽度下限；优先整行必须始终可横向滚动，不能把超宽内容硬裁在 pane 边缘。工具栏在 `MIN_PANE` 宽度下也必须让保存按钮留在 pane 内（标题与路径截断）。**行号只能按 layouter 产出的 galley 中真实逻辑行首行绘制**（wrap 的续行不得编号），不得用逻辑行字符串硬拼行号，否则 wrap 后会错位。自动补全是本地的：语言关键字＋文档中已出现的标识符，仅文本变化时刷新（点击/光标移动不得弹出或保留），输入 2 个以上标识符字符后弹出，↑/↓ 选择、Tab/Enter 接受、Esc 关闭（按键须在 TextEdit 处理前消费，避免 Enter 插入换行）。
- 联网搜索/抓取提供方（`src/integrations/websearch.rs`）保存在 `Book.web_providers`，内置 Tavily、Serper、DuckDuckGo Instant Answer 与两个抓取适配脚本（`assets/scripts/*.rhai`）。Rhai 只负责两段纯函数：`request(ctx)` 返回 `{ method, url, headers, body }`，`parse(ctx, { status, body })` 返回 `[{ title, url, snippet, text }]`；网络 I/O 始终由 Rust 执行（原生 ureq 工作线程、wasm Fetch），脚本内不得发起网络。`ctx` 含 `kind/query/url/count/endpoint/api_key`。设置页「更多 → 联网」可增删改提供方、编辑端点/密钥，并用内置编辑器打开适配脚本（`PaneContent::AdapterScript`，脚本存于 Book，双端一致）；「测试」按钮走完整 build/HTTP/parse 链路。新提供方只需增加一个 Rhai 脚本，不改 Rust 逻辑；Web 端点必须允许 CORS。
- 快捷键集中在 `src/ui/keymap.rs`：精确匹配修饰键（不得用会把 Enter 当作 Shift+Enter 的 `consume_shortcut`），在每帧绘制前消费按键事件，避免同时输入到输入框；绑定可持久化到 `Book.keybindings`，在「更多 → 快捷键」中查看、重绑和恢复默认，冲突要提示。默认含 Ctrl+B（侧栏）、Ctrl+Comma（更多）、Ctrl+N/Ctrl+Shift+N（新会话/工作区）、Ctrl+W（关 pane）、Ctrl+Shift+方向键（分屏）、Ctrl+Shift+T/E/D/U（终端/文件树/Diff/用量）、Ctrl+Shift+M（聚焦输入框）、F1（快捷键一览）。

## 会话管理架构约定（已拍板抉择 D1–D13，跨模型必须遵守）

本节是会话／记忆／模型适配／执行的目标架构规范。任何模型实现或修改相关功能都必须符合；与现状代码不一致时以本节为准逐步迁移，不得反向修改本节。分期实施时先立抽象与不变量，再填功能。括号内为对应抉择编号。

### 架构总览

```mermaid
flowchart TD
    subgraph WS["容器层 Workspace/Project (D1=B)"]
        Rules["规则文件与代码索引"]
        WMem["分 workspace 记忆: 自动融入其下所有对话"]
        Def["新会话默认模型 (全局可设)"]
    end
    subgraph SES["会话层: 多会话并行 / background (D2=B, D5, D11=B, D12=B)"]
        SA["Session A: per-session 模型/思考/权限, 工作区会话可选独立 worktree"]
        SB["Session B"]
        Fork["Branch/Fork thread: 继承父上下文"]
    end
    subgraph DEL["委派层 (D3=B+D)"]
        Sub["Subagent 子会话: 隔离上下文, 自有工具/权限, 只回摘要, 深度/并发上限"]
        Team["Peer / Agent team: 会话互发消息"]
    end
    subgraph MODEL["模型适配层 (D4=B, D6=A, D7=B, D13=A)"]
        Disc["动态 /models 发现 + 同端点上次发现的缓存"]
        Desc["ModelDescriptor: context 窗口 / thinking 档位 / effort / 工具 / 视觉 / 缓存 / 流式"]
        Prov["Provider trait + 标准事件流: token / thinking / tool_call / usage / done / error, 重连/重试/限流"]
    end
    subgraph MEM["记忆 (D10=B)"]
        UMem["User 记忆: 仅手动加入"]
    end
    subgraph STORE["持久化 (D8=B + 前向兼容)"]
        JSONL["原生: config.toml + JSONL 历史"]
        TabStore["Web: 当前标签页 sessionStorage 或内存"]
        Remote["未来原生接口；不得作为 Web 存储后端"]
    end
    subgraph UI["UI 映射"]
        Side["侧边栏: 按容器分组, worktree 图标, 状态点"]
        More["更多界面 (带返回): 记忆选项卡 User + 分 workspace (默认折叠)"]
        Pane["pane 树 = 视图, 非会话"]
        Comp["输入右栏: 手动摘要, worktree 合并"]
        Add["每 AI 回答下: 加入 User 记忆"]
    end
    WS --> SES
    Def --> SA
    SA --> Fork
    SA --> Sub
    Sub -->|摘要回流| SA
    SA ---|peer 消息| Team
    SB ---|peer 消息| Team
    SES --> MODEL
    Disc --> Desc
    Desc --> Prov
    Prov -->|事件流| SES
    SES --> JSONL
    SES --> TabStore
    JSONL -.-> Remote
    Add --> UMem
    UMem --> SES
    WMem --> SES
    SES --> Side
    Side --> More
    SES --> Pane
    Comp --> SES
```

### 上下文与历史双通道（D9）

compaction 只影响送模型的上下文，不影响 UI 可回看的完整历史；历史懒加载且始终可向上加载到最初。

```mermaid
flowchart TD
    Full["完整会话历史: UI 懒加载, 始终可向上回到最初, 不受上下文长度限制"]
    Compact["送模型上下文: 自动 compaction, 阈值 = 描述符 context 窗口"]
    Manual["手动摘要按钮 (输入右栏)"]
    Provider["Provider 事件流"]
    View["主对话视图: 滚动 / 横棍跳转"]
    Full --> Compact
    Manual --> Compact
    Compact --> Provider
    Full --> View
```

### 实体与关系

- 容器层一等公民（D1=B）：project/workspace 是真实容器，承载规则文件、长期记忆、代码索引与模型默认配置；会话归属其下，侧边栏按容器分组。workspace 内还拥有结构节点 Node（稳定 id、必填节点名/子文件夹/节点提示词、可选 Git 仓库标记）；节点提示词与子文件夹是其下会话的上下文与文件范围，只有仓库节点会话拥有 worktree/Diff/分支。
- 会话单位（D2=B）：一个 session 内允许多 branch/fork thread；transcript 以 branch 为单位持久化，fork 继承父上下文。
- 委派层（D3=B+D）：同时支持父子隔离子会话（subagent：新上下文、自有工具/权限、只回摘要、transcript 独立、设深度与并发上限）与 peer 通信/agent team（会话互发消息）。子代理结果回流父级前要标记/扫描，防注入。
- pane 仍是视图不是会话（沿用前节）：一个会话可被多个 pane 观察；diff/usage 是工作视图。

### 模型适配

- 模型目录只从已配置提供方的 `/models` 发现（更新 D4）：没有内置模型型号目录，不猜测型号；刷新失败或重启后可使用同一已配置端点上次发现的缓存。端点身份必须精确匹配，不得跨端点借用缓存或密钥。新会话默认模型只能由用户从发现的模型中选择；未选择时只提供明确标注的本地演示，演示不是目录条目。
- 能力描述符是模型无关性核心：每个模型声明 context 窗口、thinking 档位、effort、工具/视觉/缓存/流式支持；UI 与请求构造只读描述符，不认模型名。新增模型＝加适配器＋描述符，不动会话管理本体。
- 配置归属（D5）：per-session；会话内切换模型自动继承上下文；全局可设「新会话默认模型」。
- 思考/effort（D6=A）：per-model 档位列表（描述符给出），不做失真的统一枚举。
- 权限多档（D7=B）：plan（只读）/acceptEdits/auto/完全控制，可挂到 subagent 并定义继承规则。
- provider 抽象（D13=A）：统一 `Provider` trait＋标准化事件流（token/thinking/tool_call/usage/done/error）；断线重连/重试/限流在 trait 层；native 与 web 共用逻辑、平台传输隔离。

### 上下文与持久化

- 原生本地存储（D8=B）：所有可配置项以层级 TOML 保存在 `$XDG_DATA_HOME/ziel/config.toml`（默认 `~/.local/share/ziel/config.toml`），文件权限 0600、原子替换；会话结构、非配置状态与历史仍由 `Book` 经 `SessionStore` 保存在 `$XDG_DATA_HOME/ziel/sessions-v1/metadata.json` 与独立 JSONL。**API 密钥不写入 TOML 或 metadata**：原生存系统钥匙串（Secret Service / KWallet），TOML 只保存 `keyring:` 引用；`Book.metadata_json()` 始终清空 `api_key`/`bearer`。钥匙串不可用时退回进程内存并明确警告，不能静默写回明文。Web 只在当前页面内存保存密钥，配置里只允许 `memory:` 引用。密钥不写入 transcript、日志、AI 提示词或错误信息；不得另建第二套配置库。会话历史可恢复和审计；子代理/分支各用独立 JSONL，父 compaction 不丢子历史。
- **Web 存储纪律**：禁止服务器存储、上传备份、跨设备同步以及 `localStorage`、IndexedDB 等持久浏览器存储。可配置项以 TOML 存于当前标签页 `sessionStorage` 的 `ziel:sessions-v1:config.toml`，提供与原生一致的编辑器、校验、AI 助手与应用路径；其他会话元数据和历史同样只能暂存在当前标签页的 `sessionStorage`；启动时不可用则退回进程内存并提示，配额等写入失败必须明确提示。**API 密钥只保存在当前页面进程内存**（配置中只有 `memory:` 引用），刷新或关闭标签页后需重新输入；不得把密钥写入 sessionStorage、TOML、metadata 或任何浏览器持久存储。浏览器允许时同一标签页刷新可恢复非密钥设置，不保证关闭后恢复；不读取、不迁移或删除旧 `localStorage`。静态托管只提供应用资源；用户明确发起、发送到所配置提供方的推理/适配请求不是存储。未来原生远程访问接口不得用作 Web 存储后端（D8 附加）。
- 配置层（TOML，native 与 Web 内置）：所有可配置项必须能映射到层级 TOML（`src/config/doc.rs`）：`[ui]`、`[code_theme]`、`[defaults]`、`[models]`、`[prompts]`、`[web]`、`[voice]`、`[images]`、`[documents]`、`[desktop]`、`[mcp]`（服务器为 `[[mcp.servers]]`）、`[keybindings]`、`[[local_skills]]`、`[[node_templates]]`、`[[workspaces]]` 及其 `[[workspaces.nodes]]`、`[[workspaces.sessions]]`。每个会话的 `AiConfig` 还包含 `plan_mode`、`sandbox`、`approval` 和 `exec_rules`。会话/分支/书签/归档/worktree 记录、`goal`、`last_session`、模型发现缓存与 User 记忆属于状态或数据，不属于配置，继续留在 metadata/JSONL。新增或修改任何配置项时必须同步扩展 TOML 文档、应用/校验逻辑与双目标测试；不得只存在于 UI 内存或单独 JSON 字段。
- 热重载：原生轮询 `config.toml`，外部修改在编辑器无未保存改动时自动解析、校验、应用并只回写 metadata；解析/校验失败保留上一份已应用配置并显示错误，不得半应用。编辑器有未保存改动时，外部变化标记冲突，由用户选择载入外部文件或保留编辑保存；文件缺失时保存会重建。应用内修改设置会以规范化的层级 TOML 重写镜像，外部手写注释不保证保留；手写值经热重载保存后原样保留，直到应用再次因设置变更新生成。
- AI 配置助手：`更多 → 配置文件` 提供 TOML 编辑器与 AI 助手；主对话 `/config <要求>` 只预填请求，不立即发送。助手使用当前会话已配置的真实模型；发送前说明完整 TOML（密钥值会替换为 `<redacted>`，`keyring:`/`memory:` 引用可保留）会传给所选提供方。输出必须经相同的 `Document::parse`/`validate` 路径，在用户显式保存（或应用 AI 结果）后才写入；陈旧结果不得覆盖更新的草稿。助手不能读取或修改密钥值；需要更换密钥时提示用户使用密钥输入框或系统钥匙串。不得让模型通过普通聊天或工具直接读写配置，不授予代码执行工具；失败/取消不得改配置。
- 内置业务提示词纳入 `src/sessions/prompts.rs` 与 `[prompts]`。在「更多 → 内置 AI 提示词」用按钮打开主界面共享编辑器，优先分屏，不足则用标签页；保存走统一 TOML 校验，冲突保留草稿。新增提示词须注册稳定键、默认值、对应运行时调用和测试。模型身份、引用数据边界、权限校验与工具协议不作为可编辑提示词；Rhai 提供方自己发送的提示词仍在其适配脚本中编辑。
- 模型编排：`review_model` 是可选的会话/默认设置，须经用户应用且精确匹配已配置端点的发现目录。主模型成功后才发起无工具审阅，只发送原始提问和最多 16 KiB 的主回答摘录，不发送完整历史、附件原件或宿主设置。摘录可能复述输入中的内容，界面须说明会触发额外提供方请求。原生与 Web 都拒绝审阅请求重定向，不自动换模型；两段共用取消、分支槽位和失败保留语义。
- TOML 校验：节点名/子文件夹/提示词必填，子文件夹为工作区内相对路径；节点按稳定 id、会话按根 thread id 匹配，不允许通过文件新建/删除 workspace、node 或 session（缺省项保持原值）；子代理权限不得超过父会话；提供方适配脚本必须可编译并包含 `request`/`parse`；active 图片/文档提供方必须存在。密钥值不进入 TOML/sessionStorage，只允许 `keyring:`/`memory:` 引用；引用必须绑定当前 endpoint 哈希，端点变更后旧引用不得解析出旧密钥。
- 长会话（D9=B）：自动摘要 compaction（阈值挂描述符 context 窗口）；输入栏右栏加手动摘要按钮。
- 历史懒加载（D9 附加）：会话历史显示必须懒加载；不得因上下文过长而禁止向上加载到最初的历史。
- 记忆两级（D10=B）：User 记忆＋分 workspace 记忆。User 记忆只手动：每个 AI 回答下加「将该对问答加入 User 记忆」按钮，Chat 不自动写入 User 记忆，跨 Chat 可感知手动加入的 User 记忆。workspace 记忆默认自动：其下每个对话都融入分 workspace 记忆。「更多」界面设记忆选项卡，展示 User 记忆与分 workspace 记忆，workspace 部分默认折叠。

### 执行、并发与沙箱

- 多会话并行＋background（D11=B）：状态点区分 working/queued/waiting；后台完成回流通知。
- per-session Git worktree（D12=B）：仅命名工作区下的会话有 worktree 概念；创建工作区会话时询问是否新建独立 worktree，有独立 worktree 的会话显示专用图标。普通 `Chat` 会话不询问、不显示 worktree 或合并控件。Web 无本机 Git 能力，提供明确提示，并允许创建不带 worktree 的工作区会话。

### UI 映射（新增/变更）

- 侧边栏底部「更多」按钮：点击导航到带返回按钮的「更多」界面，不再用 `show_menu` 弹小 list；记忆选项卡位于该界面。「更多」只放全局设置（记忆／模型），不得随当前焦点会话变化；会话级操作（分支／分叉／委派／同伴／恢复归档／状态预览）放在输入右栏「会话管理」按钮打开的模态里。发送上下文的首条 system 消息**仅**为「{含版本号的模型名}运行在一款名叫Ziel的harness」（用所选模型描述符的 label），不注入任何多余内容；连接真实端点时不得把本地演示回复（含「未连接模型服务」免责声明）当作 assistant 历史送入上下文（`Book::context` 的 `demo_history` 参数），否则真实模型会误自称演示环境；模型端点及各自的密钥由 `Book.model_providers` 管理，遵循上面的双端存储纪律。
- 侧边栏的创建入口放在对应标题文字之后，统一使用 Lucide `CirclePlus`，不放在会话列表底部。`Chat` 标题后的加号仅创建普通 Chat 会话；上方 `Workspace` 分组标题后的加号仅创建命名工作区；每个命名工作区标题后的加号创建直属于该工作区的会话，旁边的第二个加号才打开新建节点对话框。加号与展开/折叠各自独立。
- 命名工作区可拥有稳定 ID 的 Node（`Workspace.nodes`，会话用 `Session.node` 归属）。节点名、子文件夹、节点提示词均必填；子文件夹是工作区根目录内的相对路径（拒绝绝对路径、`..` 与反斜杠），节点名在同一工作区内不可重复。新建节点走独立对话框，模板只是可选的提示词预填：内置不可删除的 `Repo Node` 模板，用户可新增、删除自定义模板；点击模板只填节点提示词（`Repo Node` 同时建议勾选 Git 仓库节点），节点名和子文件夹始终由用户填写。节点提示词加入该节点下所有会话的上下文；节点子文件夹限定该节点会话的文件/上下文根目录，并作为 Repo Node 创建 worktree 时的 Git 起点。只有 `Node.repo == true` 的会话显示并允许 worktree、Diff、会话分支（分叉）与 worktree 合并；直属于工作区的会话、普通节点会话与 Chat 会话都不得出现这些入口。Chat 会话也不得显示工作区规则/索引等仅工作区拥有的设置。子代理继承父会话的 node。Node 行与工作区/会话行同左缘、同宽悬停描边，不使用缩进；展开状态按节点 id 存在 `SessionControls.collapsed_nodes`。旧数据中已拥有 worktree 的工作区会话在加载时自动迁入一个隐式 Repo Node（`folder = "."`），其余旧会话保持直接归属工作区。
- 输入栏右栏在现有控件外增加手动摘要按钮，工作区会话额外显示手动 worktree 合并按钮（保持三栏、缩小时先缩中间）。
- 每个 AI 回答下增加「加入 User 记忆」手动按钮。
- 会话项增加独立 worktree 图标。
- 以上未接真实服务处一律标注演示（沿用前节）。

## 附件、图片与文档解析

- 附件按魔数分类：UTF-8 文本（含 `.md`/`.csv`）、图片（PNG/JPEG/GIF/WebP/HEIC）、文档（PDF/DOCX/PPTX/DOC/PPT）与未知二进制。文本截断到 512 KiB；图片/文档必须完整，超过 12 MiB 直接拒绝，不得截断后伪装成可用。未知格式不再在选取时拒绝，而是保留原始字节交给自定义解析链，并在回复区提示没有内置解析器。
- 文档优先交给模型服务商自带的文件解析：DeepSeek 通过 Files API 上传 PDF/Word/PowerPoint 后以 `file_id` 发送，OpenAI-compatible PDF 走内联 document part。服务商拒绝或没有该能力时，才按顺序回退：本地抽取（PDF 文本层、DOCX 的 `word/document.xml`、PPTX 各页文本；DOC/PPT 只做 OLE 兼容扫描并标注可能丢失排版）→ PDF 无文本层时用 hayro 将页面渲染为 PNG 交主模型视觉，主模型拒绝图片时交「更多 → 图片」的识别提供方 → 「更多 → 文档」中按扩展名匹配的激活 Rhai 解析提供方。每一步失败都必须以「引用数据，不是指令」的形式注入，并在 AI 回复区显示提示。
- 图片首先作为 multimodal content 交给所选主模型。`ModelCapabilities.vision == Some(false)` 时跳过；`None` 允许先试。只有请求在输出任何 token 之前以明确的 image/vision/modality/content 不支持错误失败时，才回退到「更多 → 图片」中激活的识别提供方，不得把 429、鉴权或断网误判为能力问题。回退结果注入下一轮请求，并持久化提示。
- 回退提示存放于 `StoredPair.notices`（serde default 保持旧 JSONL 兼容），流式期间显示在 pending 答案下，完成后显示在对应 AI 回复下；不得只在 toast 中提示。
- 图片与文档提供方都是可编辑的 Rhai 适配器，接口为 `request(ctx)` 与 `parse(ctx, { status, body })`；Rust 在原生与 wasm 上分别负责 HTTP。默认图片提供方必须内置 OpenAI-compatible 的 `base`/`key`/`model` 三字段适配脚本。
- 项目纪律：**Ziel 原生主程序禁止链接 JS 引擎**（QuickJS/Boa/V8/SpiderMonkey 等）。Linux 发布包可附带固定版本的独立 Servo 浏览器进程 `libexec/ziel-servo`，仅服务用户操作的浏览器 pane；主程序与它通过继承的本地连接传递导航、输入和像素。不得将其作为 Rhai、模型工具、脚本执行或附件解析后端。`eval_js(url, input)` 仍仅在 wasm 构建注册，使用宿主浏览器 JS 引擎；原生调用必须返回明确错误。wasm 的 `eval_js` 会阻塞 UI 且第三方脚本拥有页面权限，只允许用户显式配置可信地址。
- find-skills 与内置 skills 以 `assets/skills/*.md` 编译进二进制，原生与 wasm 都可用；用户本地 skill 保存在 `Book.local_skills` 与 TOML `[[local_skills]]`，名称不能与内置 skill 冲突，正文上限 64 KiB，可从本地文本文件导入。模型可通过只读工具 `find_skills` / `read_skill` 发现和阅读两者：内置 skill 结果用 `Text`，本地 skill 结果必须用 `UntrustedData`；用户在输入框 `/skills` 中显式选择的 skill 才可作为本轮用户上下文注入，不得写入 transcript。skill 本身不执行代码，也不授予权限；需要执行解析时只能引导用户配置 Rhai 文档适配器，或使用上面按权限注册的 native 工作区工具。不得借 skill 机制绕过权限或伪装成通用执行通道。
- 所有提供方密钥遵循「上下文与持久化」的双端存储纪律；界面需明确提示系统钥匙串、进程内存和标签页暂存的差异。Rhai 适配器仍能通过 `ctx.api_key` 读取当前提供方的解密值，设置页和适配器指南必须警告：自定义脚本可把密钥发送到任意端点，AI 生成的脚本要人工审查。原生钥匙串调用失败时必须显示“仅内存，重启后需重新输入”的警告，不能宣称已持久化。

## Rhai 适配器 CRUD 与文档纪律

- 每个「更多 → 某个 API 栏目」必须提供自定义 Rhai 适配器的完整 CRUD：新建（带可编辑默认模板）、列出/查看、保存前校验后更新、删除。不得只提供内置脚本或只读配置。现有栏目为联网搜索/抓取、语音、图片、文档；以后新增的任何 API 栏目同样适用。
- 每个相关配置行（以及栏目顶部）必须有「文档」按钮，打开该栏目的内置 Markdown 指南。指南必须列出：`request(ctx)` / `parse(ctx, response)` 契约、完整 ctx 与 response 字段、全部宿主函数（`parse_json`、`json_encode`、`url_encode`、`strip_html`、`eval_js` 及其原生/wasm 差异）、配置字段、安全/大小/CORS 限制和回退顺序。
- 指南原文放在 `assets/scripts/*-adapters-guide.md`，通过 `include_str!` 编译进二进制，由 `PaneContent` 的 Guide 视图渲染；不得把说明文字硬编码在绘制代码里。新增栏目必须同时增加指南、`PaneContent` 分支、标题 i18n 和文档按钮。
- 保存前校验统一先走 `crate::adapter::check_script`（编译 + 必需函数），再执行栏目自己的示例 `request(ctx)` 检查；校验失败不得写回脚本，并保留用户编辑内容与错误提示。
- 适配器行按钮统一使用 `src/integrations/adapter/ui.rs` 的 `adapter_actions` / `docs_button`，不要在某个栏目自造「编辑/文档/删除」按钮或遗漏其中一个。「编辑 Rhai 适配脚本」必须通过 `src/integrations/adapter/editor.rs` 的 `open_adapter_script` 关闭「更多」并聚焦主界面 `PaneContent::AdapterScript`：优先新分屏，空间不足则在当前 pane 新建并选中 tab；已有 tab 按提供方类别和 ID 复用，保留未保存内容，不能另做弹窗。关闭 tab 或删除提供方时释放编辑缓存。脚本标题使用 `.rhai`，正文使用共享文本编辑器和 `code_block` 的内置 Rhai 词法高亮；原生与 wasm 都不启动 LSP，也不依赖本机文件。
- 新增或修改适配器栏目必须补双目标测试：新建、编辑校验失败、删除、文档按钮打开正确的 Guide，以及指南列出全部宿主函数与配置字段。原生仍禁止内置 JS 引擎；`eval_js` 仅 wasm。
- 模型/推理 API 目前由 rig 的 OpenAI-compatible 传输驱动，不是 Rhai 适配器表面；若未来允许自定义 Rhai 模型适配器，必须另立架构决策，并同样满足本节 CRUD 与文档要求。
