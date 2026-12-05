# 开发与发布

本地验证、CI 与发布打包说明如下。UI 变更仍需分别用原生窗口和 `trunk serve` 页面验证实际交互。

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
bash scripts/run-wasm-tests.sh
```

GUI 变更还需分别用原生窗口和 `trunk serve` 的页面验证实际交互。

GitHub Actions（`.github/workflows/ci.yml`）会在两个目标上执行上述检查，另加 `cargo deny check licenses`，并用 `scripts/run-wasm-tests.sh` 驱动 ChromeDriver 运行浏览器测试。推送 `v*` 标签会触发 `.github/workflows/release.yml`，构建 Linux tarball 与单文件 Web HTML，发布 SHA256 校验和，并用 `CHANGELOG.md` 中对应版本的章节作为 GitHub Release 正文。

完整的 wasm 测试产物包含全部测试与调试信息，`wasm-bindgen-test-runner` 解析它可能占用数 GB 内存（曾与本机编辑器争抢内存）。低内存的等效流程是先去掉依赖调试信息再直接运行 runner：

```sh
CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0 cargo test --locked --workspace --target wasm32-unknown-unknown -j 1 --no-run
# 对 Cargo 输出的每个测试产物重复以下两条命令，串行执行。
llvm-objcopy --strip-debug --remove-section=name "$TEST_WASM" tmp/wasm-tests-stripped.wasm
wasm-bindgen-test-runner tmp/wasm-tests-stripped.wasm
```

`--target web` 打包的命令行工具同样建议先 `llvm-objcopy` 再以 `--out-name Ziel` 输出，浏览器只加载 `tmp/` 下的副本。
