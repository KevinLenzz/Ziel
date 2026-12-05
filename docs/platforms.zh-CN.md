# 平台与构建

原生 Linux 与 Web 共享同一套界面，但平台能力不同；存储与运行时行为见 [功能细节](features.zh-CN.md)。

## 环境要求

- Rust **1.97.1 或更新**。`Cargo.toml` 设置 `rust-version = "1.97.1"`，因为 `rig 0.47.1` 要求该版本。edition 2024 与 let chains 本身只要求 Rust 1.88，但依赖下限更高。
- 原生 Linux：X11 或 Wayland 桌面会话，以及可用的 GPU/驱动。
- Web：支持 WebGL 的浏览器，不要求 WebGPU。从源码构建还需要 `wasm32-unknown-unknown` target 与 `wasm-bindgen-cli` 0.2.130。

## 从源码构建

### 原生 Linux

```sh
cargo run --locked --target x86_64-unknown-linux-gnu
```

### Web

按 [eframe 官方构建说明](https://docs.rs/eframe/0.37.0/eframe/#compiling-for-web)，Rust 编译为 Wasm，`wasm-bindgen` 生成 JavaScript 绑定；这里用 [Trunk](https://trunkrs.dev/) 从 `web/index.html` 打包。Web 使用 WebGL，不要求浏览器支持 WebGPU。

```sh
rustup target add wasm32-unknown-unknown
trunk serve --locked
trunk build --release --locked
```

开发页面默认在 `http://127.0.0.1:8080/`。本地 `dist/` 构建需要通过 HTTP(S) 发布整个目录，不要用 `file://` 直接打开其中的 `index.html`；Release 下载的是下文所述的自包含单 HTML 文件，可直接打开。

发布工作流还会设置 `CARGO_PROFILE_RELEASE_OPT_LEVEL=z`、thin LTO 与单 codegen unit，去掉生成 wasm 的调试段，并把 JavaScript、wasm 与许可证声明打包进一个自包含 HTML 文件。因此 Web 产物无需额外资源目录，也无需解压 zip 即可直接打开。

Web 不显示桌面窗口控制，左上角提供可点击或触摸的侧栏开关。窗口截图在 Web 中只截取应用画布；截图和独立生成的问答图保存后在输入区预留的一行显示下载链接（这是操作，不是通知），网页不访问本地图片目录。英文使用随应用打包的 Tektur，浏览器通过本机字体回退绘制中文；不打包微软雅黑。
