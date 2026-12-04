// Template for a custom document-parsing provider.
//
// Rust passes ctx = #{ file_name, mime, format, size, data_base64, local_text,
// endpoint, api_key, model }. It performs the HTTP request and then calls
// parse(ctx, #{ status, body }). Return either a string or #{ text: "..." }.
//
// On the wasm build the shared Rhai engine additionally exposes
// eval_js(url, input) for online parser scripts. Native builds intentionally
// contain no JS engine and return a clear error from eval_js.
fn request(ctx) {
    #{
        method: "POST",
        url: ctx.endpoint,
        headers: #{
            "Content-Type": "application/json",
            "Authorization": "Bearer " + ctx.api_key
        },
        body: json_encode(#{
            model: ctx.model,
            file_name: ctx.file_name,
            mime: ctx.mime,
            data_base64: ctx.data_base64,
            local_text: ctx.local_text
        })
    }
}

fn parse(ctx, response) {
    let data = parse_json(response.body);
    #{ text: data.text }
}
