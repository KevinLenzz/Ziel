<div align="center">

<img src="docs/assets/ziel-banner-animated.svg" alt="ziel" width="800">

</div>

**English** | [简体中文](README.zh-CN.md)

**Ziel is a local-first AI chat and coding workspace for Linux and the browser, built with egui.**

**Supports LaTeX and Markdown rendering**
![Ziel main window](docs/assets/screenshot1.png)

**Supports creating panes via conversation**
![Ziel Supports creating panes via conversation](docs/assets/screenshot2-en.png)

Ziel is one egui application with two entry points: a native Linux window through `eframe::run_native` and a Web canvas through `eframe::WebRunner`. The native build needs no browser or server; the Web build has no direct local filesystem, shell, Git, or process access, and attachments use the browser file picker.

**Status: alpha.** Configuration, metadata, and session formats may change before 1.0.

## Features

- **Chat and workspaces** — Chat sessions, named workspaces, hierarchy nodes with prompts and subfolders, Git worktrees, branch/fork, merge, archive/restore, User memory, and per-workspace memory.
- **Models** — OpenAI-compatible endpoints with `/models` discovery and per-endpoint caches, per-session model/thinking/permission settings, an optional review model, streaming replies with reasoning previews, cancellation, queued messages, regeneration, and local summary compaction. There is no built-in model catalog; without a connected model, only a clearly labeled local demo exists.
- **Workspace views** — `egui_dock` panes for conversation, Diff, Usage, Terminal, Files, Markdown/editor, adapter scripts, prompts, and guides. Terminal panes use a local PTY or a user-configured `wss://` gateway; once connected, the model can read the visible viewport and type or submit commands through `harness_pane`. Markdown, LaTeX/STIX math, Mermaid diagrams, code highlighting, local completion, and a file tree.
- **Attachments and providers** — Magic-number classification for text, images, and documents; provider document parsing, local PDF/DOCX/PPTX extraction, image understanding fallback, and editable Rhai adapters for web search, vision, voice, and documents. Networking stays in Rust.
- **Native tools** — Permission-tiered `read_file`/`write_file`/`glob`/`grep`/`apply_patch`/`shell` inside the workspace, plus an opt-in `agent-desktop` bridge. The Web build registers none of these.
- **Interface** — Six themes, UI font sizing, Chinese/English dictionaries with locale-based first-run language, AccessKit/AT-SPI semantics and a Web ARIA mirror, keyboard shortcuts, notifications, and a resizable sidebar.

## Platforms

| Target                           | Status    | Notes                                                                                                           |
| -------------------------------- | --------- | --------------------------------------------------------------------------------------------------------------- |
| Linux `x86_64-unknown-linux-gnu` | Supported | X11/Wayland; local files, shell, Git/worktrees, terminal, and desktop tool                                      |
| Web `wasm32-unknown-unknown`     | Supported | WebGL; no local filesystem, shell, Git, PTY, or desktop tool; current-tab `sessionStorage`; endpoints need CORS |
| Windows / macOS                  | Not built | No release artifacts or platform testing                                                                        |

Build with Rust **1.97.1+** (`rig 0.47.1` sets the floor; edition 2024 and let chains alone require 1.88).

## Known limitations

- Alpha quality; no compatibility guarantee for config, metadata, or session files before 1.0.
- Release binaries are not code-signed; verify `SHA256SUMS.txt`.
- API keys are not stored in TOML or metadata. Linux uses the system keyring (Secret Service/KWallet) with `keyring:` references; Web keeps keys only in page memory with `memory:` references and asks again after refresh.
- The native `shell` tool is not sandboxed; the opt-in desktop tool can read screenshots/window content and control applications.
- No hosted inference, built-in model catalog, telemetry, auto-update, or account system.
- The Web HTML embeds a large wasm payload; release builds use size optimization and gzip, but startup and download are still heavier than the native binary.
- Provider adapters, voice/image/document fallbacks, and desktop automation are experimental.
- When pane control is available and the session permission is Auto or Full control, the model can type into an already-connected terminal and press Enter; only connect trusted shells and gateways.

## Quick start

Prebuilt alpha artifacts are attached to [Releases](../../releases). Each release includes a Linux tarball, a self-contained Web HTML file, and `SHA256SUMS.txt`; verify the checksum before use.

### Linux

```sh
tar -xzf ziel-<version>-x86_64-unknown-linux-gnu.tar.gz
cd ziel-<version>-x86_64-unknown-linux-gnu
./Ziel
```

Keep `libexec/ziel-servo` next to `Ziel` in the unpacked directory for the
Browser pane. The Linux bundle includes this pinned Servo helper; it uses the
system's graphics libraries and needs an X11 or XWayland display. It does not
require a separate browser install.

### Web

Download `ziel-<version>-web.html` and open it in a browser. The file contains the JavaScript, wasm, and license notices, so no extra files, zip extraction, or server is required. Serving it over HTTP(S) also works.

### Build from source

```sh
cargo run --locked --target x86_64-unknown-linux-gnu
```

To add the Browser pane renderer to a local build, run
`bash scripts/build-servo.sh tmp/servo-v0.8.0 target/x86_64-unknown-linux-gnu/debug`.
This downloads the pinned Servo sources and builds the separate helper.

```sh
rustup target add wasm32-unknown-unknown
trunk serve --locked
```

## Documentation

- [Feature details](docs/features.md)
- [Platforms and builds](docs/platforms.md)
- [Development and release](docs/development.md)
- [Third-party projects](docs/third-party.md)
- [Security policy](SECURITY.md)
- [Changelog](CHANGELOG.md)

## License

Ziel is licensed under the Apache License, Version 2.0. See [LICENSE](LICENSE).

## Thanks

Ziel is built with [egui](https://github.com/emilk/egui), [eframe](https://github.com/emilk/egui/tree/main/crates/eframe), [egui_dock](https://github.com/anhosh/egui_dock), [rig](https://github.com/0xPlaygrounds/rig), [rhai](https://github.com/rhaiscript/rhai), [resvg](https://github.com/linebender/resvg), [tiny-skia](https://github.com/linebender/tiny-skia), [pulldown-cmark](https://github.com/raphlinus/pulldown-cmark), [lucide-static-svg](https://github.com/scottcg/lucide-svg-static), , [Servo](https://github.com/servo/servo) for the optional Linux browser pane, and many transitive dependencies. The full credited list is in [docs/third-party.md](docs/third-party.md); legal texts are in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
