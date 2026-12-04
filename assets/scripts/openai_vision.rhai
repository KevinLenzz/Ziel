// Built-in image-recognition adapter for OpenAI-compatible vision APIs.
//
// Rust passes ctx = #{ file_name, mime, image_base64, question, endpoint,
// api_key, model }. `endpoint` is the API base (for example
// https://api.openai.com/v1) and may already include /chat/completions.
fn request(ctx) {
    let url = ctx.endpoint + "/chat/completions";
    let instruction = if ctx.question == "" {
        "请逐字转写图片中的全部文字；没有文字时客观描述画面、界面与关键数据。只输出转写或描述正文，不要寒暄。"
    } else {
        "请逐字转写图片中的全部文字，并围绕用户问题提取相关信息。用户问题：" + ctx.question
    };
    #{
        method: "POST",
        url: url,
        headers: #{
            "Content-Type": "application/json",
            "Authorization": "Bearer " + ctx.api_key
        },
        body: json_encode(#{
            model: ctx.model,
            messages: [
                #{
                    role: "user",
                    content: [
                        #{ type: "text", text: instruction },
                        #{ type: "image_url", image_url: #{
                            url: "data:" + ctx.mime + ";base64," + ctx.image_base64
                        } }
                    ]
                }
            ],
            temperature: 0
        })
    }
}

fn parse(ctx, response) {
    let data = parse_json(response.body);
    let content = data.choices[0].message.content;
    if type_of(content) == "string" {
        #{ text: content }
    } else {
        #{ text: json_encode(content) }
    }
}
