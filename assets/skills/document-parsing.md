# Skill: document-parsing

Ziel 在把消息发给模型之前会按以下顺序处理文档附件：

1. **本地抽取**
   - PDF：抽取文本层；扫描件通常没有文本层。
   - DOCX：读取 `word/document.xml`。
   - PPTX：按页读取幻灯片文本。
   - DOC/PPT：对 OLE 流做兼容扫描，复杂排版可能丢失。
2. **回退解析**
   - 本地抽取失败、或文件格式未知时，Ziel 会尝试用户在「更多 → 文档」配置的 Rhai 解析提供方。
   - 提供方按扩展名匹配；脚本接口是 `request(ctx)` 与 `parse(ctx, response)`。
   - `ctx` 包含 `file_name`、`mime`、`format`、`size`、`data_base64`、`local_text`、`endpoint`、`api_key`、`model`。
3. **明确失败**
   - 没有可用提供方或解析失败时，回复区会出现回退提示，不会假装文件已被读取。

模型的职责：

- 如果用户在问一个附件但回复区提示“没有可用解析器”，请直接说明缺少哪种解析器，并请用户在「更多 → 文档」添加脚本。
- 不要声称自己直接读取了二进制文件，也不要虚构文件内容。
- 需要具体适配器写法时，调用 `read_skill("wasm-js-parser")` 或 `read_skill("vision-fallback")`。
