// DuckDuckGo Instant Answer API adapter. No API key is required.
//
// Rust passes ctx = #{ kind: "search", query: "...", count: 5, api_key: "" }.
fn request(ctx) {
    #{
        method: "GET",
        url: "https://api.duckduckgo.com/?q="
            + url_encode(ctx.query)
            + "&format=json&no_html=1&skip_disambig=1",
        headers: #{},
        body: ()
    }
}

fn parse(ctx, response) {
    let data = parse_json(response.body);
    let out = [];
    let abstract = data.AbstractText;
    if type_of(abstract) == "string" && abstract != "" {
        out.push(#{
            title: data.Heading,
            url: data.AbstractURL,
            snippet: abstract,
            text: abstract
        });
    }
    if type_of(data.RelatedTopics) == "array" {
        for topic in data.RelatedTopics {
            if type_of(topic.Text) == "string" && topic.Text != "" {
                out.push(#{
                    title: topic.Text,
                    url: topic.FirstURL,
                    snippet: topic.Text,
                    text: topic.Text
                });
            }
        }
    }
    out
}
