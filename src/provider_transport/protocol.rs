use super::*;

pub(super) fn encode_chat<'a>(
    endpoint: &Endpoint,
    model: &ModelKey,
    messages: impl Iterator<Item = (Role, &'a str)>,
) -> Result<String, ProviderError> {
    if model.provider != Provider::id(endpoint) || model.model.trim().is_empty() {
        return Err(error(
            ErrorKind::Rejected,
            "The selected model is not assigned to this endpoint; select a model before sending",
        ));
    }
    let messages: Vec<_> = messages
        .map(|(role, content)| {
            let role = match role {
                Role::System => "system",
                Role::User => "user",
                Role::Assistant => "assistant",
            };
            json!({"role": role, "content": content})
        })
        .collect();
    Ok(json!({"model": model.model, "messages": messages, "stream": true}).to_string())
}

#[derive(Clone, Copy)]
pub(super) enum Operation<'a> {
    Models,
    Chat(&'a str),
}

impl Operation<'_> {
    pub(super) fn accept(self) -> &'static str {
        match self {
            Self::Models => "application/json",
            Self::Chat(_) => "text/event-stream",
        }
    }

    pub(super) fn response_limit(self) -> usize {
        match self {
            Self::Models => 4 * 1024 * 1024,
            Self::Chat(_) => 32 * 1024 * 1024,
        }
    }
}

pub(super) enum ReadEnd {
    Eof,
    Stopped,
}

pub(super) fn count_bytes(remaining: &mut usize, count: usize) -> Result<(), ProviderError> {
    *remaining = remaining.checked_sub(count).ok_or_else(|| {
        error(
            ErrorKind::Protocol,
            "Endpoint response exceeds the size limit",
        )
    })?;
    Ok(())
}

pub(super) fn error(kind: ErrorKind, message: impl Into<String>) -> ProviderError {
    ProviderError {
        kind,
        message: message.into(),
    }
}

pub(super) fn http_error(status: u16, retry_after: Option<&str>) -> ProviderError {
    let mut message = format!("Endpoint returned HTTP {status}");
    if (300..400).contains(&status) {
        message.push_str("; redirects are disabled");
    } else if status == 429 {
        if let Some(hint) = retry_after.and_then(retry_after_hint) {
            message.push_str(&format!("; Retry-After: {hint}"));
        } else {
            message.push_str("; wait before trying again (no usable Retry-After header)");
        }
    }
    ProviderError::from_http_status(status, message)
}

// Accept delay-seconds or the standard IMF-fixdate form, not arbitrary server text.
pub(super) fn retry_after_hint(value: &str) -> Option<&str> {
    let value = value.trim_ascii();
    let digits = |s: &str, len| s.len() == len && s.bytes().all(|b| b.is_ascii_digit());
    if value.len() <= 20
        && value.bytes().all(|b| b.is_ascii_digit())
        && value.parse::<u64>().is_ok()
    {
        return Some(value);
    }
    if value.len() == 29
        && let [weekday, day, month, year, time, "GMT"] =
            value.split(' ').collect::<Vec<_>>().as_slice()
        && matches!(
            *weekday,
            "Mon," | "Tue," | "Wed," | "Thu," | "Fri," | "Sat," | "Sun,"
        )
        && matches!(
            *month,
            "Jan"
                | "Feb"
                | "Mar"
                | "Apr"
                | "May"
                | "Jun"
                | "Jul"
                | "Aug"
                | "Sep"
                | "Oct"
                | "Nov"
                | "Dec"
        )
        && digits(day, 2)
        && digits(year, 4)
        && let [h, m, s] = time.split(':').collect::<Vec<_>>().as_slice()
        && digits(h, 2)
        && digits(m, 2)
        && digits(s, 2)
    {
        return Some(value);
    }
    None
}

pub(super) fn decode_catalog(
    endpoint: &Endpoint,
    bytes: &[u8],
) -> Result<Vec<ModelDescriptor>, ProviderError> {
    decode_models(Provider::id(endpoint), bytes)
        .map_err(|err| error(err.kind, "Endpoint did not return a usable model catalog"))
}

pub(super) fn discovery_error(mut err: ProviderError) -> ProviderError {
    err.message.push_str(match err.retry_action(false) {
        RetryAction::Reconnect => "; check the connection and retry model discovery",
        RetryAction::Backoff => "; retry model discovery after a delay",
        RetryAction::RespectRateLimit => "; retry model discovery after the rate limit clears",
        RetryAction::Stop => "",
    });
    err
}

pub(super) struct ChatStream<F> {
    decoder: SseDecoder,
    emit: F,
}

impl<F: FnMut(ProviderEvent)> ChatStream<F> {
    pub(super) fn new(emit: F) -> Self {
        Self {
            decoder: SseDecoder::default(),
            emit,
        }
    }

    pub(super) fn push(&mut self, chunk: &[u8]) -> bool {
        for event in self.decoder.push(chunk) {
            let terminal = !event.is_output();
            let event = match event {
                // Service error text can echo credentials or request content. Keep its kind only.
                ProviderEvent::Error(err) => ProviderEvent::Error(error(
                    err.kind,
                    "Endpoint returned an invalid or failed chat stream",
                )),
                event => event,
            };
            self.report(event);
            if terminal {
                return false;
            }
        }
        true
    }

    pub(super) fn finish(mut self, result: Result<ReadEnd, ProviderError>) {
        let event = match result {
            Err(err) => Some(ProviderEvent::Error(err)),
            Ok(ReadEnd::Eof) => self.decoder.finish(),
            Ok(ReadEnd::Stopped) => None,
        };
        if let Some(event) = event {
            self.report(event);
        }
    }

    fn report(&mut self, mut event: ProviderEvent) {
        if let ProviderEvent::Error(err) = &mut event {
            let emitted_output = self.decoder.has_emitted_output();
            // Even without output, the server may already have processed the POST.
            err.message
                .push_str(match err.retry_action(emitted_output) {
                    RetryAction::Stop if emitted_output => {
                        "; partial output kept; chat was not retried"
                    }
                    RetryAction::Stop => "",
                    _ => "; chat was not retried",
                });
        }
        (self.emit)(event);
    }
}
