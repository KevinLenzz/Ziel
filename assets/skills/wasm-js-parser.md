# Skill: wasm-js-parser

自定义文档解析适配器是 Rhai 脚本，Rust 在两个构建目标上都负责网络请求：
`request(ctx)` 构造请求，`parse(ctx, response)` 解析响应。

## 在线 JS（仅 wasm）

wasm 构建的共享 Rhai 引擎额外提供：

```rhai
let text = eval_js("https://example.test/parser.js", ctx.data_base64);
```

- 同步获取公网 JS 并在页面里执行。
- 脚本需要导出 `parse(input)` 或 `main(input)`，返回字符串或可 JSON 序列化的值。
- 原生构建**不内置 JS 引擎**，调用会返回明确错误；原生端请使用远程解析 API 的
  `request`/`parse`，不要把解析逻辑写死到本地。
- 该函数会阻塞 UI，并且第三方代码拥有页面权限；只配置可信地址。

## 推荐写法

优先让远端服务完成解析：

```rhai
fn request(ctx) {
    #{ method: "POST", url: ctx.endpoint,
       headers: #{ "Content-Type": "application/json" },
       body: json_encode(#{ file: ctx.file_name, data: ctx.data_base64 }) }
}

fn parse(ctx, response) {
    let data = parse_json(response.body);
    #{ text: data.text }
}
```

只有在服务只提供 JS 版解析器、且用户明确接受风险时，才在 wasm 适配器里使用 `eval_js`。
