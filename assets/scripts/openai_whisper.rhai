// OpenAI Whisper / OpenAI-compatible transcription adapter.
//
// Rust supplies endpoint, api_key, language, mime, format, audio_base64 and
// duration_ms. The recorded audio is attached as multipart/form-data: when the
// `base64` field is omitted, Rust uses the original clip bytes.
fn request(ctx) {
    let fields = #{
        model: "whisper-1",
        response_format: "json"
    };
    if ctx.language != "" {
        fields["language"] = ctx.language;
    }
    #{
        method: "POST",
        url: ctx.endpoint,
        headers: #{
            "Authorization": "Bearer " + ctx.api_key,
            "Accept": "application/json"
        },
        multipart: #{
            fields: fields,
            file: #{
                field: "file",
                filename: "audio." + ctx.format
            }
        }
    }
}

fn parse(ctx, response) {
    let data = parse_json(response.body);
    let text = data.text;
    if type_of(text) != "string" {
        text = "";
    }
    #{ text: text }
}
