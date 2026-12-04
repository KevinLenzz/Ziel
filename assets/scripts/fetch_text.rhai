// Plain GET + HTML-to-text adapter for webfetch. Works without an API key.
//
// Rust passes ctx = #{ kind: "fetch", url: "https://...", count: 1, api_key: "" }.
fn request(ctx) {
    #{
        method: "GET",
        url: ctx.url,
        headers: #{},
        body: ()
    }
}

fn parse(ctx, response) {
    let text = strip_html(response.body);
    [#{
        title: ctx.url,
        url: ctx.url,
        snippet: text,
        text: text
    }]
}
