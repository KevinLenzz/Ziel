# Third-Party Licenses

The Rust dependency tree for Ziel 0.1.2 is pinned by `Cargo.lock`. This document lists direct dependencies, local vendored patches, bundled fonts and icons, and the license declarations for all transitive dependencies. It is generated from `cargo metadata --locked`; complete copyright notices are in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

> This file is not legal advice. Before publishing, retain `licenses/`, `assets/*-OFL.txt`, and Cargo dependency source information. If a vendored crate has been modified, keep the upstream license and a description of the changes in its directory.

## License selection

The optional Linux bundle component `libexec/ziel-servo` links [Servo
v0.8.0](https://github.com/servo/servo/tree/4e136d8ef31b7c4748fbfac606ca463f3efd7537)
under the MPL-2.0. Servo is built from the pinned upstream source with the
workspace addition in `support/servo/workspace.patch`. Its MPL-2.0 license,
upstream third-party license texts and pinned dependency lockfile accompany
the helper under `licenses/servo/`. These dependencies are outside Ziel's
main `Cargo.lock`.

When a dependency offers multiple license options, Ziel relies on the permissive branch (usually MIT or Apache-2.0). LGPL-2.1-or-later and GPL-2.0-only appear only as optional alternatives, and Ziel does not rely on those branches. Expressions using `AND` satisfy every obligation; the exception text for `Apache-2.0 WITH LLVM-exception` is included as well. MPL-2.0 components (`option-ext`, `smartstring`) remain unmodified upstream sources and can be obtained from crates.io at the versions pinned by `Cargo.lock`; their license text is in `licenses/MPL-2.0.txt`.

## Direct dependencies

| Project                | Version          | License                      | Kind   |
| ---------------------- | ---------------- | ---------------------------- | ------ |
| `arboard`              | 3.7.0            | MIT OR Apache-2.0            | normal |
| `base64`               | 0.23.1           | MIT OR Apache-2.0            | normal |
| `cfb`                  | 0.16.0           | MIT                          | normal |
| `chrono`               | 0.4.45           | MIT OR Apache-2.0            | normal |
| `eframe`               | 0.37.0           | MIT OR Apache-2.0            | normal |
| `egui`                 | 0.37.0           | MIT OR Apache-2.0            | normal |
| `egui-notify`          | 0.24.0           | MIT                          | normal |
| `egui_commonmark`      | 0.26.0           | MIT OR Apache-2.0            | normal |
| `egui_dock`            | 0.22.0           | MIT                          | normal |
| `egui_ltreeview`       | 0.10.0           | MIT                          | normal |
| `egui_xterm`           | 0.3.0            | MIT OR Apache-2.0            | normal |
| `ewebsock`             | 0.8.0            | MIT OR Apache-2.0            | normal |
| `formulary`            | 0.3.0            | MIT OR Apache-2.0            | normal |
| `futures`              | 0.3.34           | MIT OR Apache-2.0            | normal |
| `futures-lite`         | 2.6.1            | Apache-2.0 OR MIT            | normal |
| `glob`                 | 0.3.4            | MIT OR Apache-2.0            | normal |
| `hayro`                | 0.9.0            | Apache-2.0 OR MIT            | normal |
| `image`                | 0.25.10          | MIT OR Apache-2.0            | normal |
| `js-sys`               | 0.3.107          | MIT OR Apache-2.0            | normal |
| `keyring`              | 4.2.0            | MIT OR Apache-2.0            | normal |
| `libc`                 | 0.2.191          | MIT OR Apache-2.0            | normal |
| `log`                  | 0.4.35           | MIT OR Apache-2.0            | normal |
| `lucide-static-svg`    | 1.83.0           | MIT AND ISC                  | normal |
| `mermaid-svg`          | 0.7.0            | MIT                          | normal |
| `pdf-extract`          | 0.12.1           | MIT                          | normal |
| `pulldown-cmark`       | 0.13.6           | MIT                          | normal |
| `pulldown-latex`       | 0.8.0            | MIT                          | normal |
| `regex`                | 1.13.2           | MIT OR Apache-2.0            | normal |
| `resvg`                | 0.50.0           | Apache-2.0 OR MIT            | normal |
| `rfd`                  | 0.18.0           | MIT                          | normal |
| `rhai`                 | 1.27.0           | MIT OR Apache-2.0            | normal |
| `roxmltree`            | 0.21.2           | MIT OR Apache-2.0            | normal |
| `serde`                | 1.0.229          | MIT OR Apache-2.0            | normal |
| `serde_json`           | 1.0.154          | MIT OR Apache-2.0            | normal |
| `skrifa`               | 0.46.2           | MIT OR Apache-2.0            | normal |
| `tiny-skia`            | 0.11.4           | BSD-3-Clause                 | normal |
| `toml`                 | 1.2.3+spec-1.1.0 | MIT OR Apache-2.0            | normal |
| `tungstenite`          | 0.24.0           | MIT OR Apache-2.0            | dev    |
| `ureq`                 | 3.5.2            | MIT OR Apache-2.0            | normal |
| `url`                  | 2.5.9            | MIT OR Apache-2.0            | normal |
| `walkdir`              | 2.5.1            | Unlicense/MIT                | normal |
| `wasm-bindgen`         | 0.2.130          | MIT OR Apache-2.0            | normal |
| `wasm-bindgen-futures` | 0.4.80           | MIT OR Apache-2.0            | normal |
| `wasm-bindgen-test`    | 0.3.80           | MIT OR Apache-2.0            | dev    |
| `web-sys`              | 0.3.107          | MIT OR Apache-2.0            | normal |
| `ziel-agent-core`      | 0.1.0            | Apache-2.0 (workspace crate) | normal |
| `zip`                  | 9.9.0            | MIT                          | normal |

## Vendored / patched dependencies

The crates below live under `vendor/` and are minimally patched copies of upstream versions; the original license files remain in their directories.

| Project                   | Version | License           | Directory                        |
| ------------------------- | ------- | ----------------- | -------------------------------- |
| `egui-notify`             | 0.24.0  | MIT               | `vendor/egui-notify`             |
| `egui_commonmark`         | 0.26.0  | MIT OR Apache-2.0 | `vendor/egui_commonmark`         |
| `egui_commonmark_backend` | 0.26.0  | MIT OR Apache-2.0 | `vendor/egui_commonmark_backend` |

## Bundled fonts, icons, and assets

| Asset                                                  | License / copyright                                                                           | Notes                                                                                                                                                                                       |
| ------------------------------------------------------ | --------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| STIX Two Math (`assets/fonts/STIXTwoMath-Regular.otf`) | SIL OFL 1.1; Copyright 2001-2021 The STIX Fonts Project Authors, Reserved Font Name "TM Math" | Math typesetting font; license text in `assets/fonts/STIX-Two-OFL.txt` and `licenses/OFL-1.1.txt`.                                                                                          |
| Tektur (`assets/Tektur.ttf`)                           | SIL OFL 1.1; Copyright 2023 The Tektur Project Authors                                        | English UI font; license text in `assets/Tektur-OFL.txt` and `licenses/OFL-1.1.txt`.                                                                                                        |
| Lucide icons (`lucide-static-svg`)                     | ISC (upstream icons, Lucide Contributors / Feather); MIT (crate code)                         | Textures are generated at runtime from the crate by `src/ui/icons.rs`; ISC text is in `licenses/Lucide-ISC.txt`, MIT text in `licenses/MIT.txt`.                                            |
| `assets/*.png` icon assets                             | To be confirmed; names correspond to Lucide icons                                             | Current code generates icons through `lucide-static-svg` and does not reference these PNGs directly. Confirm their origin before release; if they come from Lucide, retain the ISC license. |
| `assets/avatar.png`                                    | Bundled with the project, no third-party license declared                                     | Confirm the copyright of this avatar asset before release; if it is not project-owned, replace it with an asset you own or one under a clear license.                                       |
| egui default fonts (`epaint_default_fonts`)            | OFL-1.1 / Ubuntu-font-1.0 / MIT; Noto/Ubuntu/Hack/Emoji Icon Font authors                     | Font licenses are in `licenses/OFL-1.1.txt`, `licenses/Ubuntu-font-1.0.txt`, `licenses/Hack-MIT.txt`, and `licenses/Emoji-Icon-Font-MIT.txt`.                                               |

## Transitive dependencies (grouped by declared license)

### MIT OR Apache-2.0 (399)

`accesskit 0.25.2`, `accesskit_atspi_common 0.21.1`, `accesskit_consumer 0.39.2`, `accesskit_ios 0.2.2`, `accesskit_macos 0.27.2`, `accesskit_unix 0.24.1`, `accesskit_windows 0.35.2`, `aes 0.8.4`, `ahash 0.8.15`, `aligned 0.4.3`, `allocator-api2 0.2.22`, `android-activity 0.6.1`, `android_system_properties 0.1.6`, `anyhow 1.0.105`, `arbitrary 1.5.0`, `arboard 3.7.0`, `arc-swap 1.9.5`, `arrayvec 0.7.8`, `as-raw-xcb-connection 1.0.1`, `as-slice 0.2.1`, `ash 0.38.0+1.3.281`, `async-broadcast 0.7.2`, `async-compression 0.4.54`, `async-recursion 1.2.0`, `async-trait 0.1.92`, `base64 0.22.1`, `base64 0.23.1`, `bit_field 0.10.4`, `bitflags 2.13.2`, `blake2 0.10.6`, `block-buffer 0.10.4`, `block-buffer 0.12.1`, `block-padding 0.3.3`, `bumpalo 3.20.4`, `cast 0.3.0`, `cbc 0.1.2`, `cc 1.12.0`, `cff-parser 0.2.0`, `cfg-if 1.0.5`, `chacha20 0.10.2`, `chrono 0.4.45`, `chrono-tz 0.10.4`, `cipher 0.4.4`, `cmake 0.1.58`, `compression-codecs 0.4.49`, `compression-core 0.4.34`, `const-random 0.1.20`, `const-random-macro 0.1.18`, `core-foundation 0.10.1`, `core-foundation 0.9.4`, `core-foundation-sys 0.8.7`, `core-graphics 0.23.2`, `core-graphics-types 0.1.3`, `cpufeatures 0.2.17`, `cpufeatures 0.3.1`, `crc32fast 1.5.6`, `crossbeam-channel 0.5.17`, `crossbeam-deque 0.8.8`, `crossbeam-epoch 0.9.21`, `crossbeam-queue 0.3.14`, `crossbeam-skiplist 0.1.3`, `crossbeam-utils 0.8.23`, `crypto-common 0.1.7`, `crypto-common 0.2.2`, `daachorse 2.1.1`, `dary_heap 0.3.9`, `data-url 0.3.2`, `deranged 0.5.9`, `derive_builder 0.20.2`, `derive_builder_core 0.20.2`, `derive_builder_macro 0.20.2`, `digest 0.10.7`, `digest 0.11.3`, `dirs 6.0.0`, `dirs-sys 0.5.0`, `displaydoc 0.2.7`, `document-features 0.2.12`, `duplicate 2.0.1`, `dyn-clone 1.0.20`, `ecolor 0.37.0`, `eframe 0.37.0`, `egui 0.37.0`, `egui-wgpu 0.37.0`, `egui-winit 0.37.0`, `egui_commonmark 0.26.0`, `egui_commonmark_backend 0.26.0`, `egui_extras 0.37.0`, `egui_glow 0.37.0`, `egui_system_font_provider 0.37.0`, `egui_xterm 0.3.0`, `egui_xterm_core 0.3.0`, `egui_xterm_pty 0.3.0`, `either 1.19.0`, `emath 0.37.0`, `encoding_rs_io 0.1.8`, `enum-map 3.1.0`, `enum-map-derive 1.0.1`, `enumflags2 0.7.12`, `enumflags2_derive 0.7.12`, `enumn 0.1.14`, `epaint 0.37.0`, `errno 0.3.15`, `ethnum 1.5.3`, `euclid 0.22.14`, `ewebsock 0.8.0`, `fast-float2 0.2.4`, `fdeflate 0.3.7`, `find-msvc-tools 0.1.16`, `fixedbitset 0.5.9`, `flate2 1.1.11`, `font-types 0.12.7`, `form_urlencoded 1.2.3`, `formulary 0.3.0`, `futures 0.3.34`, `futures-channel 0.3.34`, `futures-core 0.3.34`, `futures-executor 0.3.34`, `futures-io 0.3.34`, `futures-macro 0.3.34`, `futures-sink 0.3.34`, `futures-task 0.3.34`, `futures-util 0.3.34`, `getrandom 0.2.17`, `getrandom 0.3.4`, `getrandom 0.4.3`, `gif 0.14.2`, `glob 0.3.4`, `gloo-timers 0.4.1`, `gpu-allocator 0.28.0`, `half 2.7.1`, `hashbrown 0.12.3`, `hashbrown 0.14.5`, `hashbrown 0.15.5`, `hashbrown 0.16.1`, `hashbrown 0.17.2`, `heck 0.5.0`, `hermit-abi 0.5.3`, `hex 0.4.3`, `http 1.5.0`, `httparse 1.10.1`, `httpdate 1.0.3`, `humantime 2.4.0`, `hybrid-array 0.4.15`, `iana-time-zone 0.1.65`, `iana-time-zone-haiku 0.1.2`, `idna 1.1.0`, `image 0.25.10`, `image-webp 0.2.4`, `inout 0.1.4`, `io-uring 0.7.17`, `ipnet 2.12.3`, `itertools 0.13.0`, `itertools 0.14.0`, `itertools 0.15.0`, `itoa 1.0.19`, `jni 0.22.4`, `jni-macros 0.22.4`, `jni-sys 0.3.1`, `jni-sys 0.4.1`, `jni-sys-macros 0.4.1`, `jobserver 0.1.35`, `js-sys 0.3.107`, `keyring 4.2.0`, `keyring-core 1.1.0`, `lazy_static 1.5.1`, `libc 0.2.191`, `secret-service 5.2.0`, `zbus-secret-service-keyring-store 1.0.1`, `litrs 1.1.0`, `lock_api 0.4.14`, `log 0.4.35`, `md-5 0.10.6`, `memmap2 0.9.12`, `mime 0.3.18`, `monostate 0.1.18`, `monostate-impl 0.1.18`, `multimap 0.10.1`, `multiversion 0.8.1`, `multiversion-macros 0.8.1`, `naga 30.0.2`, `naga-types 30.0.2`, `ndarray 0.16.1`, `ndk 0.9.0`, `ndk-context 0.1.1`, `ndk-sys 0.6.0+11769913`, `num-bigint 0.4.8`, `num-complex 0.4.6`, `num-conv 0.2.2`, `num-derive 0.4.2`, `num-integer 0.1.47`, `num-rational 0.4.2`, `num-traits 0.2.19`, `num_cpus 1.17.0`, `once_cell 1.21.4`, `openssl-probe 0.2.2`, `ordered-stream 0.2.0`, `ort 2.0.0-rc.9`, `ort-sys 2.0.0-rc.9`, `parking_lot 0.12.5`, `parking_lot_core 0.9.12`, `paste 1.0.15`, `pastey 0.1.1`, `pastey 0.2.3`, `path_abs 0.5.1`, `percent-encoding 2.3.2`, `petgraph 0.8.3`, `piper 0.2.5`, `pkg-config 0.3.34`, `png 0.17.16`, `png 0.18.1`, `poll-promise 0.3.0`, `pollster 1.0.3`, `polycool 0.4.0`, `powerfmt 0.2.1`, `ppv-lite86 0.2.21`, `presser 0.3.1`, `prettyplease 0.3.0`, `proc-macro-crate 3.5.0`, `proc-macro2 1.0.107`, `profiling 1.0.18`, `profiling-procmacros 1.0.18`, `quinn 0.11.12`, `quinn-proto 0.11.19`, `quinn-udp 0.5.16`, `quote 1.0.47`, `rand 0.10.4`, `rand 0.8.8`, `rand 0.9.5`, `rand_chacha 0.3.1`, `rand_chacha 0.9.0`, `rand_core 0.10.1`, `rand_core 0.6.4`, `rand_core 0.9.5`, `rand_distr 0.5.1`, `rand_pcg 0.10.3`, `rand_xoshiro 0.7.0`, `range-alloc 0.1.5`, `raw-window-metal 1.1.0`, `rayon 1.12.0`, `rayon-core 1.13.0`, `read-fonts 0.41.0`, `read-fonts 0.43.3`, `read-fonts 0.46.0`, `ref-cast 1.0.27`, `ref-cast-impl 1.0.27`, `regex 1.13.2`, `regex-automata 0.4.19`, `regex-syntax 0.8.12`, `renderdoc-sys 1.1.0`, `reqwest 0.12.28`, `reqwest 0.13.5`, `rhai 1.27.0`, `rhai_codegen 3.3.0`, `roaring 0.11.5`, `roxmltree 0.20.0`, `roxmltree 0.21.2`, `rustc_version 0.4.1`, `rustls-pki-types 1.16.0`, `rustls-platform-verifier 0.7.1`, `rustls-platform-verifier-android 0.2.0`, `rustversion 1.0.23`, `scopeguard 1.2.0`, `security-framework 3.7.0`, `security-framework-sys 2.17.0`, `semver 1.0.28`, `seq-macro 0.3.6`, `serde 1.0.229`, `serde_core 1.0.229`, `serde_derive 1.0.229`, `serde_derive_internals 0.30.0`, `serde_json 1.0.154`, `serde_path_to_error 0.1.20`, `serde_repr 0.1.21`, `serde_spanned 1.1.3`, `serde_with 3.25.0`, `serde_with_macros 3.25.0`, `sha1 0.10.7`, `sha2 0.10.9`, `sha2 0.11.3`, `shlex 2.0.1`, `signal-hook-registry 1.4.8`, `simdutf8 0.1.5`, `siphasher 1.0.4`, `skrifa 0.44.0`, `skrifa 0.46.2`, `skrifa 0.49.0`, `smallvec 1.16.6`, `smol_str 0.2.2`, `snafu 0.8.9`, `snafu 0.9.2`, `snafu-derive 0.8.9`, `snafu-derive 0.9.2`, `socket2 0.6.5`, `stable_deref_trait 1.2.1`, `static_assertions 1.1.0`, `stfu8 0.2.7`, `syn 1.0.109`, `syn 2.0.119`, `syn 3.0.10`, `sys-locale 0.3.2`, `system-configuration 0.7.0`, `system-configuration-sys 0.6.0`, `target-features 0.1.6`, `tempfile 3.27.0`, `thin-vec 0.2.21`, `thiserror 1.0.69`, `thiserror 2.0.21`, `thiserror-impl 1.0.69`, `thiserror-impl 2.0.21`, `thread-tree 0.3.3`, `thread_local 1.1.10`, `time 0.3.55`, `time-core 0.1.9`, `time-macros 0.2.32`, `tokio-rustls 0.26.6`, `toml 1.2.3+spec-1.1.0`, `toml_datetime 1.1.3+spec-1.1.0`, `toml_edit 0.25.21+spec-1.1.0`, `toml_parser 1.1.7+spec-1.1.0`, `toml_writer 1.2.0+spec-1.1.0`, `ttf-parser 0.25.1`, `tungstenite 0.24.0`, `tungstenite 0.29.0`, `typed-path 0.13.0`, `typenum 1.20.1`, `unicase 2.10.0`, `unicode-bidi 0.3.18`, `unicode-script 0.5.9`, `unicode-segmentation 1.13.3`, `unicode-width 0.2.3`, `unicode_categories 0.1.1`, `ureq 2.12.1`, `ureq 3.5.2`, `ureq-proto 0.7.1`, `url 2.5.9`, `utf-8 0.7.6`, `utf8-zero 0.8.1`, `wasm-bindgen 0.2.130`, `wasm-bindgen-futures 0.4.80`, `wasm-bindgen-macro 0.2.130`, `wasm-bindgen-macro-support 0.2.130`, `wasm-bindgen-shared 0.2.130`, `wasm-bindgen-test 0.3.80`, `wasm-bindgen-test-macro 0.3.80`, `wasm-bindgen-test-shared 0.2.130`, `wasm-streams 0.4.2`, `wasm-streams 0.5.0`, `web-sys 0.3.107`, `web-time 1.1.0`, `webbrowser 1.2.7`, `weezl 0.1.12`, `wgpu 30.0.2`, `wgpu-core 30.0.2`, `wgpu-core-deps-apple 30.0.2`, `wgpu-core-deps-emscripten 30.0.2`, `wgpu-core-deps-wasm 30.0.2`, `wgpu-core-deps-windows-linux-android 30.0.2`, `wgpu-hal 30.0.2`, `wgpu-naga-bridge 30.0.2`, `wgpu-types 30.0.2`, `windows 0.62.2`, `windows-collections 0.3.2`, `windows-core 0.100.0`, `windows-core 0.62.2`, `windows-future 0.3.2`, `windows-implement 0.100.0`, `windows-implement 0.60.2`, `windows-interface 0.100.0`, `windows-interface 0.59.3`, `windows-link 0.100.0`, `windows-link 0.2.1`, `windows-numerics 0.3.1`, `windows-registry 0.6.1`, `windows-result 0.100.0`, `windows-result 0.4.1`, `windows-strings 0.100.0`, `windows-strings 0.5.1`, `windows-sys 0.52.0`, `windows-sys 0.59.0`, `windows-sys 0.60.2`, `windows-sys 0.61.2`, `windows-targets 0.52.6`, `windows-targets 0.53.5`, `windows-threading 0.2.1`, `windows_aarch64_gnullvm 0.52.6`, `windows_aarch64_gnullvm 0.53.1`, `windows_aarch64_msvc 0.52.6`, `windows_aarch64_msvc 0.53.1`, `windows_i686_gnu 0.52.6`, `windows_i686_gnu 0.53.1`, `windows_i686_gnullvm 0.52.6`, `windows_i686_gnullvm 0.53.1`, `windows_i686_msvc 0.52.6`, `windows_i686_msvc 0.53.1`, `windows_x86_64_gnu 0.52.6`, `windows_x86_64_gnu 0.53.1`, `windows_x86_64_gnullvm 0.52.6`, `windows_x86_64_gnullvm 0.53.1`, `windows_x86_64_msvc 0.52.6`, `windows_x86_64_msvc 0.53.1`, `wl-clipboard-rs 0.9.5`, `x11rb 0.13.2`, `x11rb-protocol 0.13.2`

### MIT (257)

`adobe-cmap-parser 0.4.1`, `aligned-vec 0.6.4`, `android-properties 0.2.2`, `arg_enum_proc_macro 0.3.4`, `async-stream 0.3.6`, `async-stream-impl 0.3.6`, `async_cell 0.2.3`, `atoi 2.0.0`, `av-scenechange 0.14.1`, `bitpacking 0.9.3`, `bitvec 1.1.1`, `block2 0.5.1`, `block2 0.6.2`, `built 0.8.1`, `bytecheck 0.8.3`, `bytecheck_derive 0.8.3`, `bytes 1.12.2`, `calloop 0.13.0`, `calloop 0.14.5`, `calloop-wayland-source 0.3.0`, `calloop-wayland-source 0.4.1`, `castaway 0.2.4`, `cfb 0.16.0`, `cfg_aliases 0.1.1`, `cfg_aliases 0.2.2`, `color_quant 1.1.0`, `combine 4.6.9`, `comfy-table 7.2.2`, `compact_str 0.9.1`, `console 0.15.11`, `convert_case 0.11.0`, `crunchy 0.2.4`, `darling 0.20.11`, `darling 0.24.1`, `darling_core 0.20.11`, `darling_core 0.24.1`, `darling_macro 0.20.11`, `darling_macro 0.24.1`, `dashmap 6.2.1`, `data-encoding 2.11.1`, `deepsize 0.2.0`, `deepsize_derive 0.1.2`, `dispatch 0.2.0`, `dlib 0.5.3`, `ecb 0.1.2`, `egui-notify 0.24.0`, `egui_dock 0.22.0`, `egui_ltreeview 0.10.0`, `endi 1.1.1`, `equator 0.4.2`, `equator-macro 0.4.2`, `fax 0.2.7`, `filedescriptor 0.8.3`, `float-cmp 0.9.0`, `fontconfig-parser 0.5.8`, `fontdb 0.24.0`, `fs_extra 1.3.0`, `funty 2.0.0`, `generic-array 0.14.7`, `glutin-winit 0.5.0`, `h2 0.4.21`, `harfrust 0.12.0`, `harfrust 0.15.0`, `http-body 1.1.0`, `http-body-util 0.1.5`, `hyper 1.13.0`, `hyper-util 0.1.21`, `hyperloglogplus 0.4.1`, `imagesize 0.15.0`, `indicatif 0.17.11`, `interpolate_name 0.2.4`, `jieba-macros 0.9.0`, `jieba-rs 0.9.0`, `kanaria 0.2.0`, `libm 0.2.16`, `libredox 0.1.25`, `lindera 3.0.7`, `lindera-dictionary 3.0.7`, `loom 0.7.3`, `loop9 0.1.5`, `lopdf 0.42.0`, `lz4 1.28.1`, `lz4-sys 1.11.1+lz4-1.10.0`, `lz4_flex 0.13.2`, `matchers 0.2.0`, `maybe-rayon 0.1.1`, `memoffset 0.9.1`, `mermaid-svg 0.7.0`, `mime_guess 2.0.5`, `mime_guess2 2.3.1`, `mio 1.2.5`, `munge 0.4.7`, `munge_macro 0.4.7`, `new_debug_unreachable 1.0.6`, `nix 0.28.0`, `nix 0.32.0`, `nom 7.1.3`, `nom 8.0.0`, `noop_proc_macro 0.3.0`, `nu-ansi-term 0.50.3`, `number_prefix 0.4.0`, `objc-sys 0.3.5`, `objc2 0.5.3`, `objc2 0.6.5`, `objc2-app-kit 0.2.2`, `objc2-cloud-kit 0.2.2`, `objc2-contacts 0.2.2`, `objc2-core-data 0.2.2`, `objc2-core-image 0.2.2`, `objc2-core-location 0.2.2`, `objc2-encode 4.1.0`, `objc2-foundation 0.2.2`, `objc2-foundation 0.3.2`, `objc2-link-presentation 0.2.2`, `objc2-metal 0.2.2`, `objc2-quartz-core 0.2.2`, `objc2-symbols 0.2.2`, `objc2-ui-kit 0.2.2`, `objc2-uniform-type-identifiers 0.2.2`, `objc2-user-notifications 0.2.2`, `onig 6.5.3`, `onig_sys 69.9.3`, `oorandom 11.1.5`, `orbclient 0.3.55`, `ordered-float 5.5.1`, `os_pipe 1.2.3`, `pdf-extract 0.12.1`, `phf 0.11.3`, `phf 0.12.1`, `phf 0.13.1`, `phf 0.14.0`, `phf_codegen 0.13.1`, `phf_generator 0.11.3`, `phf_generator 0.13.1`, `phf_generator 0.14.0`, `phf_macros 0.11.3`, `phf_macros 0.13.1`, `phf_macros 0.14.0`, `phf_shared 0.11.3`, `phf_shared 0.12.1`, `phf_shared 0.13.1`, `phf_shared 0.14.0`, `pico-args 0.5.0`, `pom 1.1.0`, `portable-pty 0.9.0`, `ptr_meta 0.3.2`, `ptr_meta_derive 0.3.2`, `pulldown-cmark 0.13.6`, `pulldown-latex 0.8.0`, `quick-xml 0.41.0`, `radium 0.7.0`, `rancor 0.1.3`, `random_word 0.5.3`, `redox_syscall 0.4.1`, `redox_syscall 0.5.18`, `redox_syscall 0.9.5`, `redox_users 0.5.3`, `rend 0.5.4`, `rfd 0.18.0`, `rgb 0.8.53`, `rig 0.47.1`, `rig-agent 0.47.1`, `rig-cassette 0.47.1`, `rig-core 0.47.1`, `rig-derive 0.47.1`, `rig-fastembed 0.47.1`, `rig-helixdb 0.47.1`, `rig-http 0.47.1`, `rig-lancedb 0.47.1`, `rig-memory 0.47.1`, `rig-milvus 0.47.1`, `rig-reqwest 0.47.1`, `rig-tungstenite 0.47.1`, `rig-typesafeai 0.47.1`, `rig-vectorize 0.47.1`, `rkyv 0.8.18`, `rkyv_derive 0.8.18`, `schannel 0.1.30`, `schemars 0.9.0`, `schemars 1.2.3`, `schemars_derive 1.2.3`, `sctk-adwaita 0.10.1`, `serde_yaml_ng 0.10.0`, `sharded-slab 0.1.7`, `simd-adler32 0.3.10`, `simd_helpers 0.1.1`, `slab 0.4.12`, `smithay-client-toolkit 0.19.2`, `smithay-client-toolkit 0.20.0`, `smithay-clipboard 0.7.3`, `std_prelude 0.2.12`, `strict-num 0.1.1`, `strsim 0.11.1`, `strum 0.26.3`, `strum 0.28.0`, `strum_macros 0.26.4`, `strum_macros 0.28.0`, `synstructure 0.14.0`, `tap 1.0.1`, `tiff 0.11.3`, `tokio 1.54.1`, `tokio-macros 2.7.2`, `tokio-stream 0.1.19`, `tokio-tungstenite 0.29.0`, `tokio-util 0.7.20`, `tower 0.5.3`, `tower-http 0.6.11`, `tower-layer 0.3.3`, `tower-service 0.3.3`, `tracing 0.1.44`, `tracing-attributes 0.1.31`, `tracing-core 0.1.36`, `tracing-futures 0.2.5`, `tracing-log 0.2.0`, `tracing-subscriber 0.3.23`, `tree_magic_mini 3.2.2`, `try-lock 0.2.5`, `twox-hash 2.1.5`, `type1-encoding-parser 0.1.1`, `uds_windows 1.2.1`, `unicode-blocks 0.1.11`, `unsafe-libyaml 0.2.11`, `valuable 0.1.1`, `want 0.3.2`, `wayland-backend 0.3.17`, `wayland-client 0.31.15`, `wayland-csd-frame 0.3.0`, `wayland-cursor 0.31.14`, `wayland-protocols 0.32.13`, `wayland-protocols-experimental 20250721.0.1`, `wayland-protocols-misc 0.3.12`, `wayland-protocols-plasma 0.3.12`, `wayland-protocols-wlr 0.3.12`, `wayland-scanner 0.31.11`, `wayland-sys 0.31.11`, `winnow 1.0.5`, `winreg 0.10.1`, `wyz 0.5.1`, `x11-dl 2.21.0`, `xcursor 0.3.11`, `xkbcommon-dl 0.4.2`, `xml-rs 0.8.29`, `xmlwriter 0.1.0`, `y4m 0.8.0`, `yeslogic-fontconfig-sys 6.0.2`, `zbus 5.19.0`, `zbus-lockstep 0.5.2`, `zbus-lockstep-macros 0.5.2`, `zbus_macros 5.19.0`, `zbus_names 4.3.5`, `zbus_xml 5.2.1`, `zcheapstr 1.4.0`, `zip 9.9.0`, `zmij 1.0.23`, `zvariant 5.15.1`, `zvariant_derive 5.15.1`, `zvariant_utils 4.2.0`

### Apache-2.0 (91)

`ab_glyph 0.2.32`, `ab_glyph_rasterizer 0.1.10`, `accesskit_winit 0.34.2`, `arrow 58.4.2`, `arrow-arith 58.4.2`, `arrow-buffer 58.4.2`, `arrow-cast 58.4.2`, `arrow-csv 58.4.2`, `arrow-data 58.4.2`, `arrow-ipc 58.4.2`, `arrow-json 58.4.2`, `arrow-ord 58.4.2`, `arrow-row 58.4.2`, `arrow-schema 58.4.2`, `arrow-select 58.4.2`, `arrow-string 58.4.2`, `codespan-reporting 0.13.1`, `datafusion 53.1.0`, `datafusion-catalog 53.1.0`, `datafusion-catalog-listing 53.1.0`, `datafusion-common 53.1.0`, `datafusion-common-runtime 53.1.0`, `datafusion-datasource 53.1.0`, `datafusion-datasource-arrow 53.1.0`, `datafusion-datasource-csv 53.1.0`, `datafusion-datasource-json 53.1.0`, `datafusion-doc 53.1.0`, `datafusion-execution 53.1.0`, `datafusion-expr 53.1.0`, `datafusion-expr-common 53.1.0`, `datafusion-functions 53.1.0`, `datafusion-functions-aggregate 53.1.0`, `datafusion-functions-aggregate-common 53.1.0`, `datafusion-functions-nested 53.1.0`, `datafusion-functions-table 53.1.0`, `datafusion-functions-window 53.1.0`, `datafusion-functions-window-common 53.1.0`, `datafusion-macros 53.1.0`, `datafusion-optimizer 53.1.0`, `datafusion-physical-expr 53.1.0`, `datafusion-physical-expr-adapter 53.1.0`, `datafusion-physical-expr-common 53.1.0`, `datafusion-physical-optimizer 53.1.0`, `datafusion-physical-plan 53.1.0`, `datafusion-pruning 53.1.0`, `datafusion-session 53.1.0`, `datafusion-sql 53.1.0`, `esaxx-rs 0.1.10`, `fastembed 4.9.1`, `flatbuffers 25.12.19`, `fsst 7.0.0`, `gethostname 1.1.0`, `gl_generator 0.14.0`, `glutin 0.32.3`, `glutin_egl_sys 0.7.1`, `glutin_glx_sys 0.6.1`, `glutin_wgl_sys 0.6.1`, `hf-hub 0.4.3`, `jsonb 0.5.6`, `khronos_api 3.1.0`, `lance 7.0.0`, `lance-arrow 7.0.0`, `lance-bitpacking 7.0.0`, `lance-core 7.0.0`, `lance-datafusion 7.0.0`, `lance-datagen 7.0.0`, `lance-encoding 7.0.0`, `lance-file 7.0.0`, `lance-index 7.0.0`, `lance-io 7.0.0`, `lance-linalg 7.0.0`, `lance-namespace 7.0.0`, `lance-namespace-impls 7.0.0`, `lance-namespace-reqwest-client 0.7.7`, `lance-table 7.0.0`, `lance-testing 7.0.0`, `lance-tokenizer 7.0.0`, `lancedb 0.30.0`, `owned_ttf_parser 0.25.1`, `prost 0.14.6`, `prost-build 0.14.6`, `prost-derive 0.14.6`, `prost-types 0.14.6`, `spirv 0.4.0+sdk-1.4.341.0`, `spm_precompiled 0.1.4`, `sqlparser 0.61.0`, `sqlparser_derive 0.5.0`, `sync_wrapper 1.0.2`, `tokenizers 0.21.4`, `unicode-general-category 1.1.0`, `winit 0.30.13`

### Apache-2.0 OR MIT (71)

`async-channel 2.5.0`, `async-executor 1.14.1`, `async-io 2.6.0`, `async-lock 3.5.0`, `async-process 2.5.0`, `async-signal 0.2.14`, `async-task 4.7.1`, `atomic-waker 1.1.2`, `atspi 0.29.0`, `atspi-common 0.13.0`, `atspi-proxies 0.13.0`, `autocfg 1.5.1`, `bit-set 0.10.0`, `bit-vec 0.9.1`, `blocking 1.7.0`, `color 0.3.3`, `concurrent-queue 2.5.0`, `const-oid 0.10.3`, `encode_unicode 1.0.0`, `equivalent 1.0.3`, `event-listener 5.4.2`, `event-listener-strategy 0.5.4`, `fastrand 2.5.0`, `fearless_simd 0.4.1`, `fearless_simd 0.7.0`, `fearless_simd 1.3.0`, `fontique 0.11.1`, `futures-lite 2.6.1`, `glifo 0.3.0`, `glifo 0.4.0`, `hayro 0.9.0`, `hayro-ccitt 0.5.0`, `hayro-cmap 0.1.1`, `hayro-font 0.5.0`, `hayro-interpret 0.9.0`, `hayro-jbig2 0.4.0`, `hayro-jpeg2000 0.5.0`, `hayro-postscript 0.2.0`, `hayro-syntax 0.9.0`, `idna_adapter 1.2.2`, `indexmap 1.9.3`, `indexmap 2.14.2`, `kurbo 0.13.1`, `linebender_resource_handle 0.1.1`, `multiversion_no_op 1.0.0`, `no_std_io2 0.9.4`, `nohash-hasher 0.2.0`, `parking 2.2.1`, `parlance 0.1.1`, `peniko 0.6.1`, `pin-project 1.2.0`, `pin-project-internal 1.2.0`, `pin-project-lite 0.2.18`, `polling 3.11.0`, `portable-atomic 1.15.0`, `portable-atomic-util 0.2.8`, `resvg 0.50.0`, `rustc-hash 2.1.3`, `simd_cesu8 1.2.0`, `simplecss 0.2.2`, `svgtypes 0.16.2`, `usvg 0.50.0`, `utf8_iter 1.1.0`, `utf_types 1.0.0`, `uuid 1.29.3`, `vello_common 0.2.0`, `vello_common 0.3.0`, `vello_cpu 0.2.0`, `vello_cpu 0.3.0`, `zeroize 1.9.2`, `zeroize_derive 1.5.0`

### MIT/Apache-2.0 (44)

`base64 0.13.1`, `bigdecimal 0.4.11`, `bitflags 1.3.2`, `bitstream-io 4.10.0`, `bs58 0.5.1`, `core_detect 1.0.0`, `downcast-rs 1.2.1`, `foreign-types 0.5.0`, `foreign-types-macros 0.2.4`, `foreign-types-shared 0.3.1`, `futures-timer 3.0.4`, `generator 0.8.13`, `guillotiere 0.7.0`, `ident_case 1.0.1`, `khronos-egl 6.0.0`, `lexical-core 1.0.6`, `lexical-parse-float 1.0.6`, `lexical-parse-integer 1.0.6`, `lexical-util 1.0.7`, `lexical-write-float 1.0.6`, `lexical-write-integer 1.0.6`, `matrixmultiply 0.3.11`, `minimal-lexical 0.2.1`, `object_store 0.13.2`, `plain 0.2.3`, `proc-macro2-diagnostics 0.10.1`, `qoi 0.4.1`, `quick-error 2.0.1`, `rangemap 1.9.0`, `rawpointer 0.2.1`, `scoped-tls 1.0.1`, `send_wrapper 0.6.0`, `serde_urlencoded 0.7.1`, `shell-words 1.1.1`, `socks 0.3.4`, `stringprep 0.1.5`, `tagptr 0.2.0`, `type-map 0.5.1`, `unicode-normalization-alignments 0.1.12`, `unicode-vo 0.1.0`, `version_check 0.9.5`, `winapi 0.3.9`, `winapi-i686-pc-windows-gnu 0.4.0`, `winapi-x86_64-pc-windows-gnu 0.4.0`

### Unicode-3.0 (18)

`icu_collections 2.4.0`, `icu_locale_core 2.4.0`, `icu_normalizer 2.4.0`, `icu_normalizer_data 2.4.0`, `icu_properties 2.4.0`, `icu_properties_data 2.4.0`, `icu_provider 2.4.0`, `litemap 0.8.3`, `potential_utf 0.1.6`, `tinystr 0.8.5`, `writeable 0.6.4`, `yoke 0.8.4`, `yoke-derive 0.8.4`, `zerofrom 0.1.8`, `zerofrom-derive 0.1.8`, `zerotrie 0.2.5`, `zerovec 0.11.9`, `zerovec-derive 0.11.7`

### Unlicense OR MIT (16)

`aho-corasick 1.1.5`, `byteorder 1.5.0`, `byteorder-lite 0.1.0`, `jiff 0.2.46`, `jiff 1.0.3`, `jiff-core 0.1.8`, `jiff-core 1.0.2`, `jiff-static 0.2.46`, `jiff-static 1.0.3`, `jiff-tzdb 0.1.10`, `jiff-tzdb 1.0.0`, `jiff-tzdb-platform 0.1.3`, `jiff-tzdb-platform 1.0.0`, `memchr 2.8.3`, `termcolor 1.4.1`, `winapi-util 0.1.11`

### BSD-3-Clause (15)

`alloc-no-stdlib 2.0.4`, `alloc-no-stdlib 3.0.0`, `alloc-stdlib 0.2.4`, `alloc-stdlib 0.3.0`, `avif-serialize 0.8.9`, `exr 1.74.3`, `lebe 0.5.3`, `ravif 0.13.0`, `subtle 2.6.1`, `tiny-skia 0.11.4`, `tiny-skia 0.12.0`, `tiny-skia-path 0.11.4`, `tiny-skia-path 0.12.0`, `zstd 0.13.6`, `zstd-safe 7.4.2`

### Zlib OR Apache-2.0 OR MIT (13)

`bytemuck 1.25.2`, `bytemuck_derive 1.12.1`, `dispatch2 0.3.1`, `objc2-app-kit 0.3.2`, `objc2-core-foundation 0.3.2`, `objc2-core-graphics 0.3.2`, `objc2-core-text 0.3.2`, `objc2-io-surface 0.3.2`, `objc2-metal 0.3.2`, `objc2-quartz-core 0.3.2`, `objc2-ui-kit 0.3.2`, `objc2-uniform-type-identifiers 0.3.2`, `tinyvec 1.13.3`

### MIT OR Apache-2.0 OR Zlib (8)

`cursor-icon 1.2.0`, `glow 0.17.0`, `lru-slab 0.1.3`, `raw-window-handle 0.6.2`, `xkeysym 0.2.1`, `zune-core 0.5.3`, `zune-inflate 0.2.54`, `zune-jpeg 0.5.15`

### Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT (7)

`linux-raw-sys 0.12.1`, `linux-raw-sys 0.4.15`, `rustix 0.38.44`, `rustix 1.1.6`, `wasi 0.11.1+wasi-snapshot-preview1`, `wasip2 1.0.4+wasi-0.2.12`, `wit-bindgen 0.57.1`

### Apache-2.0/MIT (6)

`minicov 0.3.8`, `permutation 0.4.1`, `postscript 0.14.1`, `rayon-cond 0.4.0`, `rustc-hash 1.1.0`, `shared_library 0.1.9`

### Unlicense/MIT (6)

`csv 1.4.0`, `csv-core 0.1.13`, `fst 0.4.7`, `same-file 1.0.6`, `utf8-ranges 1.0.5`, `walkdir 2.5.1`

### BSD-2-Clause (5)

`arrayref 0.3.9`, `av1-grain 0.2.5`, `cedarwood 0.4.6`, `rav1e 0.8.1`, `v_frame 0.3.9`

### Zlib (4)

`foldhash 0.1.5`, `foldhash 0.2.0`, `slotmap 1.1.1`, `zlib-rs 0.6.9`

### (MIT OR Apache-2.0) AND Unicode-3.0 (3)

`unicode-ident 1.0.27`, `unicode-normalization 0.1.26`, `unicode-properties 0.1.5`

### Apache-2.0 OR ISC OR MIT (3)

`hyper-rustls 0.27.10`, `rustls 0.23.46`, `rustls-native-certs 0.8.5`

### BSD-3-Clause OR Apache-2.0 (3)

`moxcms 0.8.1`, `pic-scale 0.7.14`, `pxfm 0.1.30`

### BSL-1.0 (3)

`clipboard-win 5.4.3`, `error-code 3.4.0`, `xxhash-rust 0.8.21`

### CDLA-Permissive-2.0 (3)

`webpki-root-certs 1.0.12`, `webpki-roots 0.26.11`, `webpki-roots 1.0.12`

### ISC (3)

`libloading 0.8.9`, `rustls-webpki 0.103.17`, `untrusted 0.9.0`

### Apache-2.0 AND MIT (2)

`arrow-array 58.4.2`, `dpi 0.1.2`

### Apache-2.0 OR MIT OR Zlib (2)

`macro_rules_attribute 0.2.3`, `macro_rules_attribute-proc_macro 0.2.3`

### BSD-2-Clause OR Apache-2.0 OR MIT (2)

`zerocopy 0.8.66`, `zerocopy-derive 0.8.66`

### BSD-3-Clause AND MIT (2)

`brotli 8.0.4`, `brotli 9.1.3`

### BSD-3-Clause OR MIT OR Apache-2.0 (2)

`num_enum 0.7.6`, `num_enum_derive 0.7.6`

### BSD-3-Clause/MIT (2)

`brotli-decompressor 5.0.3`, `brotli-decompressor 6.4.1`

### CC0-1.0 OR MIT-0 OR Apache-2.0 (2)

`constant_time_eq 0.6.2`, `dunce 1.0.5`

### MIT / Apache-2.0 (2)

`cgl 0.3.2`, `euclid 0.20.14`

### MIT OR Apache-2.0 OR LGPL-2.1-or-later (2)

`r-efi 5.3.0`, `r-efi 6.0.0`

### MIT OR Zlib OR Apache-2.0 (2)

`miniz_oxide 0.8.9`, `miniz_oxide 0.9.1`

### (Apache-2.0 OR MIT) AND BSD-3-Clause (1)

`encoding_rs 0.8.44`

### (MIT OR Apache-2.0) AND Apache-2.0 (1)

`moka 0.12.16`

### (MIT OR Apache-2.0) AND NCSA (1)

`libfuzzer-sys 0.4.13`

### (MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0 (1)

`epaint_default_fonts 0.37.0`

### 0BSD OR MIT OR Apache-2.0 (1)

`adler2 2.0.1`

### Apache-2.0 / MIT (1)

`fnv 1.0.7`

### Apache-2.0 AND ISC (1)

`ring 0.17.14`

### Apache-2.0 OR BSL-1.0 (1)

`ryu 1.0.23`

### Apache-2.0 OR GPL-2.0-only (1)

`self_cell 1.3.0`

### BSD-2-Clause OR Apache-2.0 (1)

`serial2 0.2.39`

### BSD-3-Clause AND BSD-2-Clause (1)

`zstd-sys 2.2.0+zstd.1.6.0`

### CC0-1.0 (1)

`tiny-keccak 2.0.2`

### CC0-1.0 OR Apache-2.0 (1)

`imgref 1.12.3`

### CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception (1)

`blake3 1.8.8`

### ISC AND (Apache-2.0 OR ISC) (1)

`aws-lc-rs 1.19.0`

### ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0) (1)

`aws-lc-sys 0.47.0`

### MIT AND ISC (1)

`lucide-static-svg 1.83.0`

### MIT/BSD-3-Clause (1)

`rust-stemmers 1.2.0`

### MPL-2.0 (1)

`option-ext 0.2.0`

### MPL-2.0+ (1)

`smartstring 1.0.1`

## Full license texts

The texts below live under `licenses/`; the original font licenses are also kept under `assets/`. Per-package copyright and attribution notices are in `THIRD_PARTY_NOTICES.md`.

- [`licenses/0BSD.txt`](licenses/0BSD.txt)
- [`licenses/Apache-2.0-LLVM-exception.txt`](licenses/Apache-2.0-LLVM-exception.txt)
- [`licenses/Apache-2.0.txt`](licenses/Apache-2.0.txt)
- [`licenses/BSD-2-Clause.txt`](licenses/BSD-2-Clause.txt)
- [`licenses/BSD-3-Clause.txt`](licenses/BSD-3-Clause.txt)
- [`licenses/BSL-1.0.txt`](licenses/BSL-1.0.txt)
- [`licenses/CC0-1.0.txt`](licenses/CC0-1.0.txt)
- [`licenses/CDLA-Permissive-2.0.txt`](licenses/CDLA-Permissive-2.0.txt)
- [`licenses/Emoji-Icon-Font-MIT.txt`](licenses/Emoji-Icon-Font-MIT.txt)
- [`licenses/Hack-MIT.txt`](licenses/Hack-MIT.txt)
- [`licenses/ISC.txt`](licenses/ISC.txt)
- [`licenses/Lucide-ISC.txt`](licenses/Lucide-ISC.txt)
- [`licenses/MIT-0.txt`](licenses/MIT-0.txt)
- [`licenses/MIT.txt`](licenses/MIT.txt)
- [`licenses/MPL-2.0.txt`](licenses/MPL-2.0.txt)
- [`licenses/NCSA.txt`](licenses/NCSA.txt)
- [`licenses/OFL-1.1.txt`](licenses/OFL-1.1.txt)
- [`licenses/Ubuntu-font-1.0.txt`](licenses/Ubuntu-font-1.0.txt)
- [`licenses/Unicode-3.0.txt`](licenses/Unicode-3.0.txt)
- [`licenses/Unlicense.txt`](licenses/Unlicense.txt)
- [`licenses/Zlib.txt`](licenses/Zlib.txt)

NOTICE file contents for Apache-2.0 dependencies are collected at the end of [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md#notice-files).
