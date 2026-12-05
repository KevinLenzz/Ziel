# Development and release

Local validation, CI, and release packaging are described here. UI changes still need to be exercised in both a native window and a `trunk serve` page.

## Dual-target validation

Install the `wasm-bindgen` CLI version matching `Cargo.lock` (currently `0.2.130`) and a `chromedriver` matching the installed browser, and make sure both are on `PATH`. Cargo is configured to run Web tests in a real browser through `wasm-bindgen-test-runner`. Use `WASM_BINDGEN_TEST_WEBDRIVER_JSON` to point at a non-default browser/WebDriver configuration; if a proxy is active, make sure `127.0.0.1` and `localhost` bypass it.

```sh
cargo install --locked wasm-bindgen-cli --version 0.2.130
cargo fmt --all --check
cargo clippy --locked --workspace --target x86_64-unknown-linux-gnu --all-targets -- -D warnings
cargo build --locked --workspace --target x86_64-unknown-linux-gnu
cargo test --locked --workspace --target x86_64-unknown-linux-gnu
cargo clippy --locked --workspace --target wasm32-unknown-unknown --all-targets -- -D warnings
cargo build --locked --workspace --target wasm32-unknown-unknown
bash scripts/run-wasm-tests.sh
```

GUI changes also need to be exercised in both the native window and a `trunk serve` page.

The GitHub Actions workflow (`.github/workflows/ci.yml`) runs these checks on both targets, adds `cargo deny check licenses`, and uses `scripts/run-wasm-tests.sh` to drive ChromeDriver for the browser suite. Tagged pushes (`v*`) run `.github/workflows/release.yml`, which builds the Linux tarball and a single-file Web HTML app, publishes SHA256 checksums, and uses the matching `CHANGELOG.md` section as the GitHub release body.

The full wasm test artifact contains all tests and debug information, and `wasm-bindgen-test-runner` may need several GB of memory to parse it. On a low-memory machine, strip dependency debug info first and run the runner directly:

```sh
CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0 cargo test --locked --workspace --target wasm32-unknown-unknown -j 1 --no-run
# Repeat these two commands for each test artifact printed by Cargo, serially.
llvm-objcopy --strip-debug --remove-section=name "$TEST_WASM" tmp/wasm-tests-stripped.wasm
wasm-bindgen-test-runner tmp/wasm-tests-stripped.wasm
```

For `--target web` bundles, it is likewise recommended to run `llvm-objcopy` first and emit the bundle as `--out-name Ziel`; the browser only loads the copy under `tmp/`.
