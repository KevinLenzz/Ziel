// Tavily Search adapter.
//
// Rust passes ctx = #{ kind: "search", query: "...", count: 5, api_key: "..." }.
// Keep the returned map limited to method / url / headers / body; Rust performs
// the request and calls parse(ctx, #{ status, body }) with the response body.
fn request(ctx) {
    #{
        method: "POST",
        url: "https://api.tavily.com/search",
        headers: #{
            "Content-Type": "application/json",
            "Authorization": "Bearer " + ctx.api_key
        },
        body: json_encode(#{
            query: ctx.query,
            max_results: ctx.count,
            search_depth: "basic",
            include_answer: false
        })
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
