# 文档解析适配器

「更多 → 文档」里的每个提供方都是一段可编辑的 Rhai 适配脚本。可以新建、查看、修改和删除；保存前会用示例文件执行 `request(ctx)` 校验，失败时不会写回配置。

## 一键配置

新增适配器后填写：

| 字段     | 含义                                                                                                                                    |
| -------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| 名称     | 只在设置页显示                                                                                                                          |
| 扩展名   | 逗号分隔，例如 `docx,pptx`；用于按文件扩展名匹配提供方                                                                                  |
| 端点     | API base；脚本里通过 `ctx.endpoint` 读取                                                                                                |
| API 密钥 | 通过 `ctx.api_key` 读取；Linux 使用系统钥匙串（配置中只有 `keyring:` 引用），Web 仅在当前页面内存（配置中只有 `memory:` 引用，刷新后重输）。脚本可把解密后的 key 发往任意端点，只运行可信脚本并人工审查 AI 生成的脚本 |
| 模型     | 通过 `ctx.model` 读取                                                                                                                   |
| 激活     | 同名扩展名有多个提供方时优先使用哪一个                                                                                                  |

## 完整的文档处理顺序

1. **模型服务商自带文件解析**：例如 DeepSeek Files API（PDF / Word / PowerPoint），或 OpenAI-compatible 的 PDF 文档 part；原始文件优先交给服务商解析。
2. **本地抽取**：PDF 文本层、DOCX 的 `word/document.xml`、PPTX 幻灯片文本；DOC/PPT 使用 OLE 只读扫描（尽力而为，复杂排版可能丢失）。
3. **PDF 页面图像识别**：本地没有文本层时，把页面渲染为图片交给主模型视觉；主模型不支持时调用「更多 → 图片」中的提供方。
4. **自定义 Rhai 解析**：前面都不可用或被拒绝时，才使用本页的提供方。

每一步失败或回退都会在 AI 回复区显示提示，并随该条回答持久化。

## 脚本契约

```rhai
fn request(ctx) -> #{
    method: "POST",
    url: ctx.endpoint,
    headers: #{
        "Content-Type": "application/json",
        "Authorization": "Bearer " + ctx.api_key
    },
    body: json_encode(#{
        file_name: ctx.file_name,
        format: ctx.format,
        data_base64: ctx.data_base64
    })
}

fn parse(ctx, response) -> "解析文本" | #{ text: "解析文本" }
```

`request(ctx)` 必须返回 `method`、`url`、`headers`；`body` 为字符串。只允许 `GET` / `POST`，URL 必须是 HTTPS（`localhost` 例外），不得包含用户名或密码。

`parse(ctx, response)` 收到 `#{ status: int, body: string }`，返回字符串或 `#{ text: "..." }`。

## ctx 字段

| 字段          | 含义                                                        |
| ------------- | ----------------------------------------------------------- |
| `file_name`   | 原始文件名，含扩展名                                        |
| `mime`        | 文件 MIME                                                   |
| `format`      | 小写扩展名，例如 `pdf`、`docx`、`pptx`、`doc`、`ppt`、`bin` |
| `size`        | 原始字节数                                                  |
| `data_base64` | 文件原始字节的 Base64                                       |
| `local_text`  | 本地抽取文本；没有则为空                                    |
| `endpoint`    | 设置页中填写的端点                                          |
| `api_key`     | 设置页中填写的密钥                                          |
| `model`       | 设置页中填写的模型                                          |

## 宿主函数

| 函数                  | 用途                                                                                                                           |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| `parse_json(text)`    | 解析 JSON 为 Rhai 值                                                                                                           |
| `json_encode(value)`  | 把 map/array 编码为 JSON 字符串                                                                                                |
| `url_encode(text)`    | URL 查询参数编码                                                                                                               |
| `strip_html(html)`    | 去标签、解码常见实体并折叠空白                                                                                                 |
| `eval_js(url, input)` | **仅 wasm**：同步获取公网 JS，调用其中的 `parse(input)` 或 `main(input)`，返回字符串。原生构建不内置 JS 引擎，会返回明确错误。 |

`eval_js` 会阻塞界面并让第三方脚本拥有页面权限，只应配置可信地址。脚本内部不能发起网络；所有 HTTP I/O 由 Rust 执行。

## 限制

- 脚本必须定义 `request` 与 `parse`。
- 响应超过 2 MiB 会被拒绝。
- 浏览器构建要求端点允许 CORS；原生构建不受 CORS 限制。
- 附件上限 12 MiB；超过时在选取阶段直接拒绝，不截断。

内置脚本 `custom_doc_parser.rhai` 提供最小可用的 `request` / `parse` 模板，可直接修改。
