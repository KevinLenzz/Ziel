# Web 适配器编写规则

每个「联网」提供方由一份 Rhai 脚本驱动。Ziel 负责真正的网络请求，脚本只负责**构建请求**和**解析响应**，因此脚本在原生和 wasm 上行为一致，也不会阻塞 UI。

## 增删改查

- **新建**：在对应「搜索」或「抓取」分组下点「添加供应商」，会创建一条带内置模板的适配器。
- **查看/修改**：点「编辑 Rhai 适配脚本」在编辑器里查看和修改；保存前会执行校验。
- **删除**：点「删除」移除提供方及其脚本。
- **文档**：每行和分组顶部都有「文档」按钮，打开本页。

配置字段：名称、端点、API 密钥。浏览器端的端点必须允许 CORS。

## 必须定义两个函数

```rhai
fn request(ctx) {
    #{
        method: "GET", // "GET" 或 "POST"
        url: "https://example.com/search",
        headers: #{ "Accept": "application/json" },
        body: () // GET 用 ()，POST 用字符串
    }
}

fn parse(ctx, response) {
    let data = parse_json(response.body);
    let out = [];
    for item in data.results {
        out.push(#{
            title: item.title,
            url: item.url,
            snippet: item.content,
            text: item.content
        });
    }
    out
}
```

保存脚本时会校验：

- 脚本必须能编译；
- 必须定义 `request` 与 `parse`；
- 用示例上下文调用 `request` 必须返回合法的 `method`、`url` 和 `headers`。

校验失败时脚本不会写回提供方，错误显示在状态栏，修正后可再次保存。

## ctx 字段

| 字段       | 含义                     |
| ---------- | ------------------------ |
| `kind`     | `"search"` 或 `"fetch"`  |
| `query`    | 搜索关键词；抓取时为空   |
| `url`      | 抓取目标 URL；搜索时为空 |
| `count`    | 期望结果数（搜索默认 5） |
| `endpoint` | 设置页中填写的端点       |
| `api_key`  | 设置页中填写的密钥       |

## response 字段

`parse(ctx, response)` 收到 `#{ status: int, body: string }`。`body` 是响应文本，通常用 `parse_json(body)` 变成 map/array。

返回一个数组，每项是：

```rhai
#{ title: "...", url: "...", snippet: "...", text: "..." }
```

缺失字段会按空字符串处理。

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
- 脚本内部不能发起网络请求；所有 I/O 由 Rust 执行。
- 响应超过 2 MiB 会被拒绝。
- 浏览器构建要求端点允许 CORS；原生构建不受 CORS 限制。
- Linux 将密钥保存到系统钥匙串，配置中只有 `keyring:` 引用；Web 只在当前页面内存保存，配置中只有 `memory:` 引用，刷新后需重新输入。`ctx.api_key` 会在脚本调用时解密，脚本可把它发送到任意端点；只运行可信脚本，AI 生成的脚本必须人工审查。

## 内置脚本

`assets/scripts` 下提供 Tavily、Serper、DuckDuckGo Instant Answer、Tavily Extract 与通用抓取脚本，可在「更多 → 联网」中直接打开、修改和测试。
