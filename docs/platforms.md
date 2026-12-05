# Platforms and builds

Native Linux and Web builds share the same UI but differ in platform capabilities. See [Feature details](features.md) for storage and runtime behavior.

## Requirements

- Rust **1.97.1 or newer**. `Cargo.toml` sets `rust-version = "1.97.1"` because `rig 0.47.1` requires it. Edition 2024 and let chains alone only require Rust 1.88, but the dependency baseline is higher.
- Native Linux: an X11 or Wayland desktop session and a working GPU/driver for eframe's renderer.
- Web: a browser with WebGL; WebGPU is not required. Building from source also needs the `wasm32-unknown-unknown` target and `wasm-bindgen-cli` 0.2.130.

## Build from source

### Native Linux

```sh
cargo run --locked --target x86_64-unknown-linux-gnu
```

### Web

Follow [eframe's Web build instructions](https://docs.rs/eframe/0.37.0/eframe/#compiling-for-web): Rust is compiled to Wasm, `wasm-bindgen` generates the JavaScript bindings, and [Trunk](https://trunkrs.dev/) bundles them from `web/index.html`. The Web build uses WebGL and does not require WebGPU.

```sh
rustup target add wasm32-unknown-unknown
trunk serve --locked
trunk build --release --locked
```

The development page is served at `http://127.0.0.1:8080/`. A local `dist/` build needs the whole directory served over HTTP(S); do not open its `index.html` through `file://`. The release download is the single self-contained HTML file described below and can be opened directly.

The release workflow additionally sets `CARGO_PROFILE_RELEASE_OPT_LEVEL=z`, thin LTO, and one codegen unit, strips debug sections from the generated `*_bg.wasm`, and packages the JavaScript, wasm, and license notices into a single self-contained HTML file. The Web download is therefore directly usable without a separate asset directory or zip extraction.

The Web build has no desktop window controls and provides a clickable or touchable sidebar toggle in the top-left corner. A window screenshot captures only the application canvas. After a screenshot or generated conversation image is saved, the composer's reserved action row shows a download link; this is an action, not a notification. The browser does not access the local image directory. English text uses the bundled Tektur font; Chinese text falls back to installed system fonts, and Microsoft YaHei is not bundled.
