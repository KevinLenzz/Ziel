# Changelog

All notable changes to Ziel are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions use
[Semantic Versioning](https://semver.org/spec/v2.0.0.html). Ziel is currently in
the alpha stage; APIs, storage formats, and UI behavior may change before 1.0.

## [0.1.3] - 2026-12-06

A feature release adding session workflows, command safety, MCP, secret storage, and browser/local-endpoint documentation.

### Added

- The Diff pane now renders a bounded real `git diff HEAD` snapshot on native
  Linux, including untracked files, with file/hunk line numbers, Refresh, and a
  text-only Code review action. The browser build can parse a pasted unified
  diff; a missing repository shows an explicit error instead of a placeholder.
- Per-session command safety: `sandbox` (off, workspace-write, read-only),
  `approval` (never, on-request), and longest-prefix `exec_rules`. Native shell
  commands can ask for one-time approval and run through bubblewrap; a missing
  `bwrap` fails closed. The browser keeps the configuration but has no local
  process to confine.
- Model Context Protocol servers (`[[mcp.servers]]`) with native stdio and
  shared HTTP transports, a model-facing `mcp` list/call tool, and a settings
  page. HTTP works in the browser when the endpoint allows CORS; stdio rows are
  desktop-only and explicitly unavailable on Web.
- Session goals with pause/resume/clear, a read-only Plan mode, and native
  background jobs (`background_shell`, `background_output`, `background_stop`,
  `background_list`) with a job list in session management.
- Session management can copy the current branch as bounded JSONL events. This
  is the shared, server-free automation surface on both native and Web; it does
  not start a headless agent or server.
- Manual compaction (`/compact` or the composer button) now keeps the newest
  four turns in full and summarizes only older history. Switching to a model
  with a smaller context window compacts idle sessions immediately; generating
  sessions defer compaction to the next send and use the new endpoint/model
  snapshot.
- The composer has an inline `/` picker with scrollable cards for commands,
  models, skills, workspace files, and permissions. Commands and the existing
  GUI controls share the same state paths, so they cannot diverge.
- Built-in skills and user-local skills share the `/skills` list and the More →
  Skills page. Local skills are stored in `[[local_skills]]`, can be imported
  from a local text/Markdown file, and are returned to the model as untrusted
  data.

### Security

- API keys are no longer written to `config.toml` or `metadata.json`. The
  native build stores them in the system keyring and persists only
  `keyring:` references; Web keeps them in page memory and persists only
  `memory:` references, so a refresh requires re-entering them. Migrating an
  old plaintext file rewrites it once and clears the metadata copy.
- The AI configuration assistant receives `<redacted>` instead of key values.
  Provider/Rhai debug output redacts keys, and endpoint changes invalidate the
  old reference; a missing or locked keyring falls back to memory with an
  explicit warning instead of silently writing plaintext.

### Changed

- The Web build now documents and labels its direct local-endpoint model:
  the static wasm page performs all UI/orchestration work locally and connects
  directly to user-configured model bases, HTTP MCP servers, Rhai adapters, and
  terminal WebSocket gateways. A local MCP server must run over HTTP; stdio rows
  remain desktop-only. Browser CORS and mixed-content rules still apply.
- The Diff pane no longer paints a placeholder label; repository sessions show
  the actual working-tree diff, and switching back to Chat clears Git content
  while keeping the tab.
- `shell` now evaluates exec rules and can be sandboxed. The previous
  unconfined behavior remains available only when the session selects
  `sandbox = "off"` and the rule/approval policy allows the command.

## [0.1.2] - 2026-12-06

A feature release that adds an embedded Linux browser and safer first-run
storage behavior.

### Added

- The split picker includes a **Browser** view. Linux release bundles ship a
  fixed Servo 0.8.0 helper in `libexec/ziel-servo` and render HTTP(S) pages
  directly in the pane, with an address bar, Back, Forward, Reload, mouse
  clicks and wheel scrolling, and keyboard/text input. Each tab uses its own
  renderer process and temporary page storage; closing the tab, switching
  sessions, or exiting Ziel terminates and reaps it. The layout stores only the
  tab, never its URL or history.
- The Web build opens Browser addresses in a new browser tab with
  `noopener,noreferrer`.
- The storage-unavailable notification now offers a `Delete data` action. It
  opens a warning dialog with `No` and `Yes`; confirming permanently removes the
  invalid session metadata and transcripts before the next launch.

### Changed

- Fresh profiles contain only the `Chat` container and one empty session. Demo
  chats and the sample named workspace are no longer seeded into release builds.
- Node folders accept `.` and legal relative forms such as `./`, `./repo`, and
  `repo/./`; values are normalized to a stable path before saving.

### Fixed

- A book with only the `Chat` workspace now loads. Deleting the last named
  workspace no longer makes every following launch fall back to memory.
- Closing the focused pane with Ctrl+W immediately repaints the dock instead of
  leaving the removed tab visible until the next input event.

### Security

- The embedded browser accepts only credential-free HTTP(S) navigation; it
  denies page-initiated `file:`, `javascript:`, `data:`, and other unsupported
  schemes, site permissions, pop-ups, and file uploads. Its helper gets a
  cleared environment, does not expose DevTools or WebDriver, uses temporary
  storage, and is never available to model tools, Rhai, or attachment parsing.
  The helper is not an OS sandbox and requires X11 or XWayland.

## [0.1.1] - 2026-12-05

A patch release focused on terminal control and Web distribution.

### Added

- `harness_pane` action `input` lets the model type into an already-connected
  terminal tab, optionally pressing Enter, on native local PTYs and native/wasm
  `wss://` gateways. It is offered only when the session permission is Auto or
  Full control, is captured when the request is sent, and never opens a PTY,
  connects a gateway, or changes terminal settings.

### Changed

- Web releases are now one self-contained HTML file with inlined JavaScript and
  gzip+base64 wasm. It starts when opened directly and no longer needs a zip,
  extraction, or a static server; Trunk's entry point moved to `web/index.html`.
- Release wasm is stripped with `llvm-objcopy --strip-debug` instead of
  `wasm-opt`, which produced broken wasm-bindgen exports. The Linux tarball no
  longer includes `docs/`.

### Fixed

- GitHub release notes now use the matching `CHANGELOG.md` section instead of
  only the auto-generated commit list.

### Security

- Terminal input is shell-equivalent. Models can execute commands in any
  terminal the user has already connected when the session permission is Auto or
  Full control; connect only trusted shells and gateways.

## [0.1.0] - 2026-12-05

The first public alpha. It is intended for evaluation and feedback, not for
unattended or safety-critical use.

### Added

- One egui application with two entry points: a native Linux window through
  `eframe::run_native` and a Web canvas through `eframe::WebRunner`.
- Rust 1.97.1 MSRV (set by `rig 0.47.1`) with a pinned stable
  `rust-toolchain.toml` and edition 2024; no nightly is required.
- Chat sessions plus named workspaces, hierarchy nodes and templates, node
  prompts, workspace rules and indexes, archive/restore with cascading deletion,
  delegation and peer messaging, per-workspace memory, User memory, and
  transcript history.
- OpenAI-compatible provider discovery (`/models`) with per-endpoint model
  caches, per-session model/thinking/permission settings, optional review
  models, and a clearly labeled local demo when no provider is configured.
- Streaming replies with reasoning previews, cancellation, queued messages,
  regeneration with preserved alternate answers, and automatic/manual context
  compaction that leaves browsable history intact.
- Independent Git worktrees, Diff, branch/fork, and merge actions for sessions
  under Git repository nodes; the Web build creates repository-node sessions
  without a worktree.
- An `egui_dock` pane tree with conversation, Diff, Usage, Terminal, Files, and
  document/editor/adapter/prompt/guide views, per-session layout persistence, and
  an AI pane-control kernel exposed through read-only skills.
- Native workspace tools (`read_file`, `glob`, `grep`, `write_file`,
  `apply_patch`, `shell`) with permission tiers and workspace path confinement.
- Opt-in `agent-desktop` bridge for native desktop automation, with a fixed
  command allowlist, bounded arguments/output, timeouts, and no shell.
- Attachments by magic number (text, images, PDF/DOCX/PPTX/DOC/PPT, unknown
  bytes), provider document parsing, local extraction, PDF page rendering,
  image understanding, and Rhai fallback providers.
- Web search/fetch, voice, image, and document providers as editable Rhai
  adapters (CRUD plus built-in guides); networking stays in Rust while adapters
  build requests and parse responses.
- Markdown rendering and editing, LaTeX/STIX math typesetting, Mermaid diagrams, code-block
  highlighting, local completion, line-numbered editors, and a file tree.
- Shareable Q&A images and window screenshots, saved as private temporary files on
  native and as browser downloads on Web.
- Six themes (Default light/dark and Catppuccin Latte/Frappé/Macchiato/Mocha),
  configurable UI font size, Chinese/English dictionaries, and initial-language
  detection from the platform locale.
- Editable hierarchical TOML configuration with hot reload, an in-app AI config
  assistant, configurable keybindings, 0600 atomic writes on native, and
  current-tab `sessionStorage` on Web.
- Editable built-in prompts under `[prompts]`, node templates, and `/config`
  prefill for the configuration assistant.
- AccessKit/AT-SPI semantics on native and a hidden ARIA mirror on Web, plus
  keyboard shortcuts, clipboard copy/cut/paste menus, notifications, and a
  resizable sidebar.
- CI for formatting, dual-target Clippy/build, native tests, wasm browser tests,
  and cargo-deny license checks; a tagged release workflow produces Linux
  tarballs and Web bundles with SHA256 checksums.
- Concise bilingual READMEs with an animated SVG banner and native/Web
  screenshots, detailed feature, platform, development, and third-party docs
  under `docs/`, plus issue/PR templates, `SECURITY.md`, and `CHANGELOG.md`.

### Security

- Ziel itself is licensed under the Apache License, Version 2.0; see [LICENSE](LICENSE).
- Provider API keys are stored as plaintext TOML (0600 on native, current-tab
  `sessionStorage` on Web) and can be sent to the configured endpoint and to the
  config assistant after an explicit send. See [SECURITY.md](SECURITY.md).
- The native `shell` tool is not sandboxed and inherits the application user's
  permissions. The desktop tool can read screenshots/window content and control
  applications. Enable them only with least privilege and trusted workspaces.
- Third-party licenses, notices, and bundled font/icon terms are documented in
  `THIRD_PARTY_LICENSES.md` and `THIRD_PARTY_NOTICES.md`.

### Known limitations

- Alpha quality: no compatibility guarantee for configuration, metadata, or
  session files before 1.0.
- Linux and Web only. There are no Windows or macOS release artifacts.
- Release binaries are not code-signed; verify `SHA256SUMS.txt` before running.
- Web has no local filesystem, shell, Git/worktree, or local process access. It
  also relies on browser storage that may be unavailable or cleared.
- Provider API keys are not encrypted. There is no OS keychain integration yet.
- Models are discovered dynamically; Ziel ships no built-in model catalog and no
  hosted inference service.
- The wasm bundle is large and remains WebGL-oriented; GPU/driver variance can
  affect rendering.
- Some provider adapters, voice/image/document fallbacks, and desktop automation
  are experimental and depend on external services or binaries.
- No auto-update, crash reporting, telemetry, or account system is included.
- Auto-generated release notes describe changes at the GitHub level; detailed
  release-to-release notes will be added as the project matures.
