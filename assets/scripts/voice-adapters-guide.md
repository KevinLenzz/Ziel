# 语音适配器编写规则

每个「语音」提供方由一份 Rhai 脚本驱动。Ziel 负责录音、真正的网络请求和平台差异；脚本只负责**构建请求**和**解析响应**，因此同一份脚本可以在原生和 wasm 上使用。

## 增删改查

- **新建**：点「添加语音提供方」创建带内置模板的适配器。
- **查看/修改**：点「编辑 Rhai 适配脚本」打开编辑器；保存前会执行校验。
- **删除**：点「删除」移除提供方及其脚本。
- **文档**：每行和分组顶部都有「文档」按钮，打开本页。

配置字段：名称、端点、API 密钥、识别语言。浏览器端的端点必须允许 CORS。

## 必须定义两个函数

```rhai
fn request(ctx) {
    let fields = #{ model: "whisper-1" };
    if ctx.language != "" {
        fields["language"] = ctx.language;
    }
    #{
        method: "POST",
        url: ctx.endpoint,
        headers: #{ "Authorization": "Bearer " + ctx.api_key },
        multipart: #{
            fields: fields,
            file: #{ field: "file", filename: "audio." + ctx.format }
        }
    }
}

fn parse(ctx, response) {
    let data = parse_json(response.body);
    #{ text: data.text }
}
```

保存脚本时会校验：

- 脚本必须能编译；
- 必须定义 `request` 与 `parse`；
- 用示例音频调用 `request` 必须返回合法的 `method`、`url` 与请求体。

校验失败时脚本不会写回提供方，错误显示在状态栏，修正后可再次保存。

## ctx 字段

| 字段           | 含义                                                  |
| -------------- | ----------------------------------------------------- |
| `endpoint`     | 设置页中填写的端点                                    |
| `api_key`      | 设置页中填写的密钥                                    |
| `language`     | 设置页中的识别语言；留空表示自动                      |
| `mime`         | 录音 MIME，例如 `audio/wav`、`audio/webm`             |
| `format`       | 文件名扩展名，例如 `wav`、`webm`、`ogg`、`m4a`        |
| `audio_base64` | 录音的 Base64；用于 JSON 内嵌音频或自定义二进制请求体 |
| `duration_ms`  | 录音时长（毫秒）                                      |

## 请求体三种写法

`request(ctx)` 返回的 map 中，`body`、`body_base64`、`multipart` 三选一：

```rhai
// 1. 普通字符串（JSON / 表单文本）
#{ method: "POST", url: "...", headers: #{}, body: json_encode(#{ model: "..." }) }

// 2. 原始二进制：Rust 先解码 Base64
#{ method: "POST", url: "...", headers: #{ "Content-Type": ctx.mime }, body_base64: ctx.audio_base64 }

// 3. multipart/form-data：Rust 生成边界并编码
#{
    method: "POST",
    url: "...",
    headers: #{},
    multipart: #{
        fields: #{ model: "whisper-1" },
        file: #{ field: "file", filename: "audio." + ctx.format }
    }
}
```

`multipart.file` 不写 `base64` 时直接使用刚录到的音频字节，避免音频在 Rhai 字符串中往返。也可以显式提供 `mime` 与 `base64`。

## response 字段

`parse(ctx, response)` 收到 `#{ status: int, body: string }`。`body` 是响应文本，通常用 `parse_json(body)` 变成 map/array。仅 HTTP 2xx 响应进入脚本；其他状态由 Ziel 报告，例如鉴权失败或限流。内置 Whisper 和 Deepgram 适配器指向各自官方端点时需要填写 API 密钥；自定义端点和脚本可自行处理鉴权。

返回字符串或 map：

```rhai
#{ text: "识别出的文字" }
```

如果提供方在 HTTP 200 的响应里报告业务错误，可以返回：

```rhai
#{ text: "", error: "提供方返回的错误信息" }
```

`error` 非空时 Ziel 会把它显示为失败，而不是静默写入空文本。识别成功但确实没有文字时返回空 `text` 即可。

## 宿主函数

| 函数                  | 用途                                                                                   |
| --------------------- | -------------------------------------------------------------------------------------- |
| `parse_json(text)`    | 解析 JSON 为 Rhai 值                                                                   |
| `json_encode(value)`  | 把 map/array 编码为 JSON 字符串                                                        |
| `url_encode(text)`    | URL 查询参数编码                                                                       |
| `strip_html(html)`    | 去标签、解码常见实体并折叠空白                                                         |
| `eval_js(url, input)` | **仅 wasm**：同步获取公网 JS 并调用其 `parse(input)` / `main(input)`；原生返回明确错误 |

`eval_js` 会阻塞界面且第三方脚本拥有页面权限，只应配置可信地址。

## 限制

- 只允许 `GET` / `POST`，URL 必须是 HTTPS（本机 `localhost` 例外）。
- URL 不得包含用户名或密码。
- 脚本内部不能发起网络请求；所有 I/O 和录音由 Rust 执行。
- 响应超过 2 MiB 会被拒绝。
- 浏览器构建要求端点允许 CORS；原生构建不受 CORS 限制。
- Linux 将密钥保存到系统钥匙串，配置中只有 `keyring:` 引用；Web 只在当前页面内存保存，配置中只有 `memory:` 引用，刷新后需重新输入。`ctx.api_key` 会在脚本调用时解密，脚本可把它发送到任意端点；只运行可信脚本，AI 生成的脚本必须人工审查。

## 录音与平台差异

- 原生：使用系统录音工具（`parec`、`arecord` 或 `pw-record`）录制 16 kHz 单声道 PCM，再包装为 WAV。三者都不可用时会在界面明确报错。
- wasm：使用浏览器 `MediaRecorder`，格式由浏览器决定（通常是 WebM/Opus，也可能是 OGG 或 MP4）；脚本应从 `ctx.mime` / `ctx.format` 取值，不要写死 WAV。
- 浏览器只在 HTTPS 或 `localhost` 下允许麦克风；权限被拒绝时会显示明确提示。
- 麦克风按钮开始/停止录音，识别文字写入输入框，不会自动发送。

## 测试按钮

「测试」会发送 1 秒静音 WAV，用于验证端点、密钥、CORS 与解析逻辑。静音可能得到空文本，这属于成功响应；认证或网络错误会显示失败原因。验证真实识别效果请用输入框旁的麦克风录音。

## 内置脚本

`assets/scripts` 下提供 OpenAI Whisper（multipart）与 Deepgram Pre-recorded（原始音频）两个脚本，可在「更多 → 语音」中直接打开、修改和测试。OpenAI 兼容端点通常只需修改端点，必要时在脚本中替换 `model`。
