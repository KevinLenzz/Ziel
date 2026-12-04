// Serper (Google) Search adapter.
//
// Rust passes ctx = #{ kind: "search", query: "...", count: 5, api_key: "..." }.
fn request(ctx) {
    #{
        method: "POST",
        url: "https://google.serper.dev/search",
        headers: #{
            "Content-Type": "application/json",
            "X-API-KEY": ctx.api_key
        },
        body: json_encode(#{
            q: ctx.query,
            num: ctx.count
        })
    }
}

fn parse(ctx, response) {
    let data = parse_json(response.body);
    let out = [];
    for item in data.organic {
        out.push(#{
            title: item.title,
            url: item.link,
            snippet: item.snippet,
            text: item.snippet
        });
    }
    out
}
