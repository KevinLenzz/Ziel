# 图片识别适配器

「更多 → 图片」里的每个提供方都是一段可编辑的 Rhai 适配脚本。可以新建、查看、修改和删除；保存前会用示例上下文执行 `request(ctx)` 校验，失败时不会写回配置。

## 配置字段

| 字段     | 含义                                                                                                                                    |
| -------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| 名称     | 只在设置页显示，便于区分多个提供方                                                                                                      |
| 端点     | API base，例如 `https://api.openai.com/v1`；脚本里通过 `ctx.endpoint` 读取                                                              |
| API 密钥 | 通过 `ctx.api_key` 读取；Linux 使用系统钥匙串（配置中只有 `keyring:` 引用），Web 仅在当前页面内存（配置中只有 `memory:` 引用，刷新后重输）。脚本可把解密后的 key 发往任意端点，只运行可信脚本并人工审查 AI 生成的脚本 |
| 模型     | 通过 `ctx.model` 读取；内置脚本默认 `gpt-4o-mini`                                                                                       |
| 激活     | 回退时使用哪一个提供方；未显式选择时使用第一个                                                                                          |

## 脚本契约

Rust 负责真正的网络请求，脚本只构建请求和解析响应：

```rhai
fn request(ctx) -> #{
    method: "POST",
    url: ctx.endpoint + "/chat/completions",
    headers: #{
        "Content-Type": "application/json",
        "Authorization": "Bearer " + ctx.api_key
    },
    body: json_encode(#{
        model: ctx.model,
        messages: [#{
            role: "user",
            content: [
                #{ type: "text", text: "请转写图片中的文字" },
                #{ type: "image_url", image_url: #{ url: "data:" + ctx.mime + ";base64," + ctx.image_base64 } }
            ]
        }]
    })
}

fn parse(ctx, response) -> "转写文本" | #{ text: "转写文本" }
```

`request(ctx)` 必须返回 `method`、`url`、`headers`；`body` 为字符串。只允许 `GET` / `POST`，URL 必须是 HTTPS（`localhost` 例外），不得包含用户名或密码。

`parse(ctx, response)` 收到 `#{ status: int, body: string }`，返回字符串或 `#{ text: "..." }`。

## ctx 字段

| 字段           | 含义                             |
| -------------- | -------------------------------- |
| `file_name`    | 图片文件名                       |
| `mime`         | 图片 MIME，例如 `image/png`      |
| `image_base64` | 图片原始字节的 Base64            |
| `question`     | 用户本轮问题，可用于让转写更聚焦 |
| `endpoint`     | 设置页中填写的端点               |
| `api_key`      | 设置页中填写的密钥               |
| `model`        | 设置页中填写的模型               |

## 宿主函数

所有 Rhai 适配器共享同一组宿主函数：

| 函数                  | 用途                                                                                                                           |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| `parse_json(text)`    | 解析 JSON 为 Rhai 值                                                                                                           |
| `json_encode(value)`  | 把 map/array 编码为 JSON 字符串                                                                                                |
| `url_encode(text)`    | URL 查询参数编码                                                                                                               |
| `strip_html(html)`    | 去标签、解码常见实体并折叠空白                                                                                                 |
| `eval_js(url, input)` | **仅 wasm**：同步获取公网 JS，调用其中的 `parse(input)` 或 `main(input)`，返回字符串。原生构建不内置 JS 引擎，会返回明确错误。 |

`eval_js` 会阻塞界面并让第三方脚本拥有页面权限，只应配置可信地址。脚本内部不能发起网络；所有 HTTP I/O 由 Rust 执行。

## 回退顺序

1. 主模型原生视觉；
2. 主模型明确拒绝图片或声明无视觉时，调用当前激活的图片识别提供方；
3. 每一次回退都会在 AI 回复区留下提示，并随该条回答持久化。

## 限制

- 脚本必须定义 `request` 与 `parse`。
- 响应超过 2 MiB 会被拒绝。
- 浏览器构建要求端点允许 CORS；原生构建不受 CORS 限制。
- 图片附件上限 12 MiB；超过时在选取阶段直接拒绝，不截断。

内置脚本 `openai_vision.rhai` 适配 OpenAI-compatible 的 `/chat/completions`，可直接修改。
