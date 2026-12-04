// Tavily Extract adapter for webfetch.
//
// Rust passes ctx = #{ kind: "fetch", url: "https://...", count: 1, api_key: "..." }.
fn request(ctx) {
    #{
        method: "POST",
        url: "https://api.tavily.com/extract",
        headers: #{
            "Content-Type": "application/json",
            "Authorization": "Bearer " + ctx.api_key
        },
        body: json_encode(#{
            urls: [ctx.url]
        })
    }
}

fn parse(ctx, response) {
    let data = parse_json(response.body);
    let out = [];
    for item in data.results {
        out.push(#{
            title: ctx.url,
            url: item.url,
            snippet: item.raw_content,
            text: item.raw_content
        });
    }
    out
}
