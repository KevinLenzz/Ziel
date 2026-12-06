<div align="center">

<img src="docs/assets/ziel-banner-animated.svg" alt="ziel" width="800">

</div>

[English](README.md) | **简体中文**

**Ziel 是一款本地优先的 AI 对话与编码工作区，面向 Linux 与浏览器，使用 egui 构建。**

**支持latex和markdown渲染**
![Ziel 主界面](docs/assets/screenshot1.png)

**支持通过对话创建面板**
![Ziel 通过对话创建面板](docs/assets/screenshot2-zh.png)

Ziel 是同一个 egui 应用的两个入口：Linux 通过 `eframe::run_native` 启动原生窗口，浏览器通过 `eframe::WebRunner` 绘制到 Web Canvas。原生版不依赖浏览器或服务器；Web 版没有直接的本机文件系统、shell、Git 或进程访问，附件通过浏览器文件选择器读取。

**状态：alpha。** 配置、元数据与会话格式在 1.0 前可能变化。

## 特性

- **会话与工作区** — Chat 会话、命名工作区、带提示词与子文件夹的 Node、Git worktree、分支/分叉、合并、归档/恢复、User 记忆与工作区记忆。
- **模型** — 通过 `/models` 发现 OpenAI 兼容端点并按端点缓存，支持会话级模型/思考强度/权限、可选审阅模型、流式回复与推理预览、取消、排队消息、重新生成，以及本地摘要压缩。没有内置模型目录；未连接模型时只提供明确标注的本地演示。
- **工作视图** — `egui_dock` 提供对话、Diff、用量、终端、文件树、Markdown/编辑器、适配脚本、提示词与指南等 pane；终端 pane 使用本地 PTY 或用户配置的 `wss://` 网关，连接后模型可通过 `harness_pane` 读取可见内容并输入或提交命令。支持 Markdown、LaTeX/STIX 公式、Mermaid、代码高亮、本地补全与文件树。
- **附件与提供方** — 按魔数分类文本、图片与文档；支持服务商文档解析、本地 PDF/DOCX/PPTX 抽取、图片识别回退，以及可编辑的 Rhai 联网/图片/语音/文档适配器。网络请求始终由 Rust 执行。
- **原生工具** — 按权限注册工作区内的 `read_file`/`write_file`/`glob`/`grep`/`apply_patch`/`shell`，另提供可选的 `agent-desktop` 桥；Web 版不注册这些工具。
- **界面** — 六套主题、界面字号、中文/英文词典与按区域设置的首次语言、AccessKit/AT-SPI 与 Web ARIA 镜像、快捷键、通知，以及可缩放侧栏。

## 可编译平台

| 目标                             | 状态   | 说明                                                                                            |
| -------------------------------- | ------ | ----------------------------------------------------------------------------------------------- |
| Linux `x86_64-unknown-linux-gnu` | 支持   | X11/Wayland；可用本机文件、shell、Git/worktree、终端与桌面工具                                  |
| Web `wasm32-unknown-unknown`     | 支持   | WebGL；无本机文件系统、shell、Git、PTY 或桌面工具；当前标签页 `sessionStorage`；端点需允许 CORS |
| Windows / macOS                  | 未构建 | 没有发布产物或平台测试                                                                          |

构建需要 Rust **1.97.1+**（`rig 0.47.1` 决定下限；edition 2024 与 let chains 本身只要求 1.88）。

## 缺失与已知限制

- Alpha 质量；1.0 前不保证配置、元数据或会话文件的兼容性。
- 发布二进制未签名；运行前请核对 `SHA256SUMS.txt`。
- API 密钥不写入 TOML 或 metadata。Linux 使用系统钥匙串（Secret Service/KWallet），配置中只有 `keyring:` 引用；Web 只在当前页面内存保存，配置中只有 `memory:` 引用，刷新后需重新输入。
- 原生 `shell` 工具不沙箱；可选的桌面工具可读取截图/窗口内容并控制应用。
- 没有托管推理、内置模型目录、遥测、自动更新或账号系统。
- Web 包体较大；发布构建会做体积优化与 gzip 压缩，但下载与启动仍比原生二进制更重。
- 各提供方适配器、语音/图片/文档回退与桌面自动化仍是实验性功能。
- 启用 pane 控制且会话权限为自动或完全控制时，模型可以向已连接的终端输入并按下 Enter；只应连接可信的 shell 与网关。

## 快速开始

预构建的 alpha 产物见 [Releases](../../releases)。每个 Release 包含 Linux tarball、自包含 Web HTML 文件与 `SHA256SUMS.txt`；使用前请校验。

### Linux

```sh
tar -xzf ziel-<version>-x86_64-unknown-linux-gnu.tar.gz
cd ziel-<version>-x86_64-unknown-linux-gnu
./Ziel
```

请保留解压目录中的 `libexec/ziel-servo`，以便在 Ziel 中使用浏览器 pane。
Linux 包已包含固定版本的 Servo 辅助程序，只需系统图形库和 X11/XWayland，无需另外安装浏览器。

### Web

下载 `ziel-<version>-web.html`，直接用浏览器打开。文件内包含 JavaScript、wasm 与许可证声明，不需要额外文件、解压 zip 或启动服务器；通过 HTTP(S) 提供也可以。

### 从源码构建

```sh
cargo run --locked --target x86_64-unknown-linux-gnu
```

若要让本地构建也带浏览器 pane，可运行
`bash scripts/build-servo.sh tmp/servo-v0.8.0 target/x86_64-unknown-linux-gnu/debug`。
它会下载固定版本的 Servo 源码并单独构建辅助程序。

```sh
rustup target add wasm32-unknown-unknown
trunk serve --locked
```

## 文档

- [功能细节](docs/features.zh-CN.md)
- [平台与构建](docs/platforms.zh-CN.md)
- [开发与发布](docs/development.zh-CN.md)
- [第三方项目](docs/third-party.zh-CN.md)
- [安全策略](SECURITY.md)
- [更新日志](CHANGELOG.md)

## 许可证

Ziel 采用 Apache License 2.0。见 [LICENSE](LICENSE)。

## 致谢

Ziel 建立在 [egui](https://github.com/emilk/egui)、[eframe](https://github.com/emilk/egui/tree/main/crates/eframe)、[egui_dock](https://github.com/anhosh/egui_dock)、[rig](https://github.com/0xPlaygrounds/rig)、[rhai](https://github.com/rhaiscript/rhai)、[resvg](https://github.com/linebender/resvg)、[tiny-skia](https://github.com/linebender/tiny-skia)、[pulldown-cmark](https://github.com/raphlinus/pulldown-cmark)、[lucide-static-svg](https://github.com/scottcg/lucide-svg-static) 、[Servo](https://github.com/servo/servo)（可选 Linux 浏览器 pane）以及许多传递依赖之上。完整致谢列表见 [docs/third-party.zh-CN.md](docs/third-party.zh-CN.md)；许可见 [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) 与 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
