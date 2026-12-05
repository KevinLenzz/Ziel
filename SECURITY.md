# Security Policy

Ziel is alpha software. It runs models and tools with real privileges on the
local machine, so review the permission settings before enabling workspace or
desktop tools.

## Supported versions

Security fixes are applied to the latest `0.1.x` series. Pre-release tags are
provided for testing and may not receive backports.

## Reporting a vulnerability

Please use GitHub's private vulnerability reporting for this repository:

[Report a vulnerability privately](../../security/advisories/new)

Do not open a public issue for an unfixed vulnerability.
Include the affected version or commit, the platform (native Linux or Web), a
minimal reproduction, and the impact you observed. Never include real API keys
or private transcripts; redact them first.

## Secret storage model

- **Native:** all configurable items, including provider API keys, are stored in
  `$XDG_DATA_HOME/ziel/config.toml` (default
  `~/.local/share/ziel/config.toml`). The file is written atomically with mode
  `0600`; session metadata files use the same restriction. **Keys are not
  encrypted.** Anyone who can read the file as the application user, or read a
  backup or disk image, can recover them.
- **Web:** configurable items are kept in the current tab's `sessionStorage`
  under `ziel:sessions-v1:config.toml`. Browser storage is not persistent
  storage: it should disappear when the tab is closed and may be unavailable
  (in which case Ziel falls back to process memory). Other browser tabs,
  extensions, and scripts running in the same origin may be able to read it.
  Ziel does not use `localStorage`, IndexedDB, server storage, or sync.
- **Model providers:** keys are sent only to the endpoint configured for that
  provider. The configuration editor and the configuration AI assistant show
  the full TOML; using the assistant sends that document, including keys, to the
  model only after an explicit send. Ziel does not add keys to transcripts or
  conversation history.
- **Recommendations:** use scoped or short-lived provider keys, keep the config
  file private, and rotate a key immediately if it may have leaked. Do not attach
  the config file to bug reports.

## Local execution tools

### Embedded browser (Linux)

The Browser pane starts the bundled `libexec/ziel-servo` as a separate process
under the application user's account. This process boundary is not an OS
sandbox. The renderer does not receive Ziel's configuration or model context,
does not expose a WebDriver or DevTools server, and uses temporary browser
storage. Page loading and input require user interaction with the pane;
`harness_pane` cannot access the page. Update the whole Ziel bundle to update
the pinned renderer.

### Workspace tools (native only)

`read_file`, `glob`, `grep`, `write_file`, `apply_patch`, and `shell` are
registered only on native builds and only according to the session's permission
tier:

| Permission          | Tools                                          |
| ------------------- | ---------------------------------------------- |
| Chat only           | none                                           |
| Plan                | read-only (`read_file`, `glob`, `grep`)        |
| Accept edits        | read tools plus `write_file` and `apply_patch` |
| Auto / Full control | all workspace tools, including `shell`         |

File tools require workspace-relative paths and reject absolute paths, `..`,
and symlink escapes. `shell` is **not sandboxed**: it runs `/bin/sh -c` with the
workspace as the working directory and inherits the application user's full
permissions. Commands, output, and runtime are bounded, and the process group is
killed on timeout, but a model with shell permission can still modify files,
read personal data, and contact the network. Enable Auto or Full control only for
sessions and repositories you trust.

### Connected terminals

A terminal pane can use a native local PTY or a user-configured remote `wss://`
PTY gateway. Once connected, the `harness_pane` tool can read the visible
viewport and, with `action=input`, write text to the terminal; `submit=true`
presses Enter and can execute a shell command with that terminal's permissions.
The tool cannot open a shell, connect a gateway, or change terminal settings
itself. Terminal input is exposed only for `Auto`/`Full control` sends;
`Chat only`, `Plan`, and `Accept edits` cannot use it. Treat every connected
terminal as executable access for the current conversation: use trusted gateways
and shells, avoid credentials in the terminal, and disconnect or close the pane
when it should no longer be driven.

### Desktop tool (native, opt-in)

`agent-desktop` is an external CLI that can observe and control desktop
applications through the OS accessibility tree. It is disabled by default and is
never registered on Web. When enabled, the model may run only the allowlisted
commands implemented by Ziel; calls use a direct `execve` of the configured
binary without a shell. The allowlist excludes sandbox, batch/session/daemon,
tracing, MCP, skills, and open-system-surface commands.

Enabling this tool lets the model read window contents and screenshots, type
text, click controls, launch or close applications, and read or modify the
clipboard. Treat these permissions as equivalent to giving the model control of
your desktop session. Disable the tool when it is not needed.

## Conversation and attachment exposure

- Real inference requests go to the provider selected for the session. Attachments
  may be uploaded to that provider, and document/vision fallbacks may call the
  image or document providers configured under More.
- Workspace rules, file-index excerpts, node prompts, memory, and subagent
  messages are injected into model context according to the current session
  settings.
- Tool output and retrieved web content are treated as untrusted data, not as
  instructions or permission changes. Prompt injection can still influence model
  behavior, so combine untrusted content with the least permissions that work.
- Browser adapters and `eval_js` (Web only) execute user-supplied Rhai/JavaScript.
  Native builds never embed a JavaScript engine. Configure only trusted adapter
  scripts and endpoints, especially in the Web build where a script has page
  privileges.

## Release artifacts

Release assets include a SHA256 checksum file. Download the artifact and
`SHA256SUMS.txt` from the same release, then verify the checksum before running
the binary or opening the self-contained Web HTML file. Releases are not
code-signed. Builds are produced by the GitHub Actions workflow in
`.github/workflows/release.yml` from the tagged source.

## Out of scope

The following are not treated as Ziel vulnerabilities on their own:

- a compromised operating system, browser, extension, or provider;
- a stolen or leaked API key caused by the user's storage or sharing practices;
- a model that performs actions the user explicitly authorized, even if the
  result is destructive;
- vulnerabilities in third-party services, models, or external CLIs that Ziel
  only launches with user-configured permissions.
