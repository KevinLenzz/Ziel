// Deepgram pre-recorded audio adapter.
//
// The recorded clip is sent as the raw request body. `body_base64` is decoded by
// Rust before the request, which keeps binary audio out of Rhai strings.
fn request(ctx) {
    let language = if ctx.language == "" { "multi" } else { ctx.language };
    #{
        method: "POST",
        url: ctx.endpoint
            + "?model=nova-3&smart_format=true&language="
            + url_encode(language),
        headers: #{
            "Authorization": "Token " + ctx.api_key,
            "Content-Type": ctx.mime
        },
        body_base64: ctx.audio_base64
    }
}

fn parse(ctx, response) {
    let data = parse_json(response.body);
    let channels = data.results.channels;
    if type_of(channels) != "array" || channels.len() == 0 {
        return #{ text: "" };
    }
    let alternatives = channels[0].alternatives;
    if type_of(alternatives) != "array" || alternatives.len() == 0 {
        return #{ text: "" };
    }
    let text = alternatives[0].transcript;
    if type_of(text) != "string" {
        text = "";
    }
    #{ text: text }
}
