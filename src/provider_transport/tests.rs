use super::protocol::{
    ChatStream, Operation, ReadEnd, count_bytes, decode_catalog, discovery_error, encode_chat,
    http_error,
};
use super::*;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn only_absolute_https_and_loopback_http_are_valid_bases() {
    for allowed in [
        "https://example.test/v1",
        "HTTPS://example.test",
        "http://localhost:8000/api/v1/",
        "http://127.0.0.2:8000/v1",
        "http://[::1]:8000/v1",
    ] {
        assert!(Endpoint::new(allowed, "test-key").is_ok(), "{allowed}");
    }
    for rejected in [
        "example.test/v1",
        "//example.test/v1",
        "https:example.test/v1",
        "https:///example.test/v1",
        "ftp://example.test/v1",
        "http://example.test/v1",
        "http://localhost.example.test",
        "http://192.168.0.1/v1",
        "http://[::]/v1",
        "https://user:password@example.test/v1",
        "https://@example.test/v1",
        "https://example.test/v1?token=query",
        "https://example.test/v1#fragment",
        "https://example.test\\v1",
        "https://exam\nple.test/v1",
    ] {
        assert!(Endpoint::new(rejected, "test-key").is_err(), "{rejected}");
    }
    assert!(Endpoint::new("https://example.test/v1", "bad\r\nkey").is_err());
    assert!(Endpoint::new("https://example.test/v1", " key").is_err());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn catalog_namespace_paths_and_chat_json_match() {
    let endpoint = Endpoint::new("https://example.test/api/v1/", "test-key").unwrap();
    assert_eq!(
        endpoint.url(Operation::Models),
        "https://example.test/api/v1/models"
    );
    let models = decode_catalog(&endpoint, br#"{"data":[{"id":"team/model:1"}]}"#).unwrap();
    assert_eq!(models[0].key.provider, Provider::id(&endpoint));

    let body = encode_chat(
        &endpoint,
        &models[0].key,
        [
            (Role::System, "Keep context"),
            (Role::User, "中文\n\"quote\""),
            (Role::Assistant, "Reply"),
        ]
        .into_iter(),
    )
    .unwrap();
    assert_eq!(
        endpoint.url(Operation::Chat(&body)),
        "https://example.test/api/v1/chat/completions"
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&body).unwrap(),
        json!({
            "model": "team/model:1",
            "messages": [
                {"role": "system", "content": "Keep context"},
                {"role": "user", "content": "中文\n\"quote\""},
                {"role": "assistant", "content": "Reply"},
            ],
            "stream": true,
        })
    );
    for key in [
        ModelKey::new("demo", "some-model"),
        ModelKey::new("compatible", "team/model:1"),
        ModelKey::new(Provider::id(&endpoint), " "),
    ] {
        assert_eq!(
            encode_chat(&endpoint, &key, std::iter::empty())
                .unwrap_err()
                .kind,
            ErrorKind::Rejected
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn model_keys_are_bound_to_the_canonical_base_not_the_api_key() {
    let original = Endpoint::new("HTTPS://EXAMPLE.test:443/api/../v1///", "original-key").unwrap();
    let same = Endpoint::new("https://example.test/v1", "rotated-key").unwrap();
    assert_eq!(Provider::id(&original), "https://example.test/v1");
    assert_eq!(Provider::id(&original), Provider::id(&same));
    let catalog = br#"{"data":[{"id":"shared-model"}]}"#;
    let original_key = &decode_catalog(&original, catalog).unwrap()[0].key;
    assert_eq!(
        serde_json::to_value(original_key).unwrap(),
        json!({
            "provider": "https://example.test/v1",
            "model": "shared-model",
        })
    );
    assert!(encode_chat(&same, original_key, std::iter::empty()).is_ok());
    for other in [
        "https://other.test/v1",
        "https://example.test:8443/v1",
        "https://example.test/v2",
    ] {
        let replacement = Endpoint::new(other, "replacement-key").unwrap();
        let models = decode_catalog(&replacement, catalog).unwrap();
        assert_eq!(models[0].key.model, original_key.model);
        assert_ne!(&models[0].key, original_key);
        let err = encode_chat(&replacement, original_key, std::iter::empty()).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Rejected);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn termination_is_single_and_errors_do_not_echo_service_text() {
    let mut events = Vec::new();
    let mut stream = ChatStream::new(|event| events.push(event));
    assert!(stream.push(b"data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n\n"));
    assert!(!stream.push(b"data: [DONE]\n\ndata: [DONE]\n\n"));
    stream.finish(Ok(ReadEnd::Stopped));
    assert_eq!(
        events,
        [
            ProviderEvent::Token("hello".into()),
            ProviderEvent::Done {
                finish_reason: None
            }
        ]
    );

    events.clear();
    let mut stream = ChatStream::new(|event| events.push(event));
    assert!(!stream.push(b"data: {\"error\":{\"message\":\"echoed-key\"}}\n\n"));
    stream.finish(Ok(ReadEnd::Stopped));
    assert!(
        matches!(events.as_slice(), [ProviderEvent::Error(err)] if !err.message.contains("echoed-key"))
    );

    events.clear();
    let stream = ChatStream::new(|event| events.push(event));
    stream.finish(Ok(ReadEnd::Eof));
    assert!(
        matches!(events.as_slice(), [ProviderEvent::Error(err)] if err.kind == ErrorKind::Disconnected)
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn retry_guidance_preserves_partial_chat_and_rate_limit_hints() {
    let limited = discovery_error(http_error(429, Some("120")));
    assert!(limited.message.contains("Retry-After: 120"));
    assert!(
        limited
            .message
            .contains("retry model discovery after the rate limit clears")
    );
    let unavailable = discovery_error(http_error(503, None));
    assert!(
        unavailable
            .message
            .contains("retry model discovery after a delay")
    );
    let rejected = http_error(401, None);
    assert_eq!(discovery_error(rejected.clone()), rejected);

    let mut events = Vec::new();
    let mut stream = ChatStream::new(|event| events.push(event));
    assert!(stream.push(b"data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\n"));
    stream.finish(Ok(ReadEnd::Eof));
    assert!(
        matches!(events.as_slice(), [ProviderEvent::Token(_), ProviderEvent::Error(err)] if err.message.contains("partial output kept; chat was not retried"))
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn rate_limit_hint_and_body_limit() {
    for hint in ["120", "Wed, 21 Oct 2015 07:28:00 GMT"] {
        let limited = http_error(429, Some(hint));
        assert_eq!(limited.kind, ErrorKind::RateLimited);
        assert!(limited.message.contains(hint));
    }
    assert!(
        !http_error(429, Some("echoed-key\n"))
            .message
            .contains("echoed-key")
    );
    let mut remaining = 5;
    assert!(count_bytes(&mut remaining, 5).is_ok());
    assert_eq!(
        count_bytes(&mut remaining, 1).unwrap_err().kind,
        ErrorKind::Protocol
    );
}

#[cfg(not(target_arch = "wasm32"))]
mod loopback {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::{TcpListener, TcpStream},
        sync::mpsc,
        thread,
    };

    use super::*;

    const WAIT: Duration = Duration::from_secs(5);

    fn request(listener: TcpListener) -> (String, TcpStream) {
        let (socket, _) = listener.accept().unwrap();
        socket.set_read_timeout(Some(WAIT)).unwrap();
        let mut reader = BufReader::new(socket);
        let mut headers = String::new();
        loop {
            let len = headers.len();
            assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
            if &headers[len..] == "\r\n" {
                break;
            }
        }
        let headers = headers.to_ascii_lowercase();
        if let Some(length) = headers
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
        {
            let mut body = vec![0; length.parse().unwrap()];
            reader.read_exact(&mut body).unwrap();
        }
        (headers, reader.into_inner())
    }

    #[test]
    fn worker_delivers_a_token_before_the_server_finishes() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = Endpoint::new(
            &format!("http://{}/v1", server.local_addr().unwrap()),
            "test-key",
        )
        .unwrap();
        let (allow_done, wait_for_token) = mpsc::channel();
        let server = thread::spawn(move || {
            let (headers, mut socket) = request(server);
            assert!(headers.starts_with("post /v1/chat/completions http/1.1\r\n"));
            assert!(headers.contains("\r\nauthorization: bearer test-key\r\n"));
            assert!(headers.contains("\r\ncontent-type: application/json\r\n"));
            socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n\n").unwrap();
            wait_for_token.recv_timeout(WAIT).unwrap();
            socket
                .write_all(b"data: [DONE]\n\ndata: [DONE]\n\n")
                .unwrap();
        });
        let (send, events) = mpsc::channel();
        endpoint.chat(
            ModelKey::new(Provider::id(&endpoint), "model"),
            vec![(Role::User, "hello".into())],
            move |event| {
                let _ = send.send(event);
            },
        );
        assert_eq!(
            events.recv_timeout(WAIT).unwrap(),
            ProviderEvent::Token("hello".into())
        );
        allow_done.send(()).unwrap();
        assert_eq!(
            events.recv_timeout(WAIT).unwrap(),
            ProviderEvent::Done {
                finish_reason: None
            }
        );
        assert_eq!(
            events.recv_timeout(WAIT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        server.join().unwrap();
    }

    #[test]
    fn an_old_catalog_key_does_not_connect_to_a_replacement_endpoint() {
        let original = TcpListener::bind("127.0.0.1:0").unwrap();
        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        target.set_nonblocking(true).unwrap();
        let endpoint = Endpoint::new(
            &format!("http://{}/v1/", original.local_addr().unwrap()),
            "",
        )
        .unwrap();
        let server = thread::spawn(move || {
            let (headers, mut socket) = request(original);
            assert!(headers.starts_with("get /v1/models http/1.1\r\n"));
            let body = r#"{"data":[{"id":"shared-model"}]}"#;
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        let (send, result) = mpsc::channel();
        endpoint.discover(move |result| {
            let _ = send.send(result);
        });
        let mut models = result.recv_timeout(WAIT).unwrap().unwrap();
        let key = models.remove(0).key;
        assert_eq!(key.provider, Provider::id(&endpoint));
        server.join().unwrap();

        let replacement =
            Endpoint::new(&format!("http://{}/v1", target.local_addr().unwrap()), "").unwrap();
        let (send, events) = mpsc::channel();
        replacement.chat(
            key,
            vec![(Role::User, "old session history".into())],
            move |event| {
                let _ = send.send(event);
            },
        );
        assert!(
            matches!(events.recv_timeout(WAIT).unwrap(), ProviderEvent::Error(err) if err.kind == ErrorKind::Rejected)
        );
        assert_eq!(
            events.recv_timeout(WAIT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        assert_eq!(
            target.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }

    #[test]
    fn discovery_does_not_follow_redirects() {
        let original = TcpListener::bind("127.0.0.1:0").unwrap();
        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        target.set_nonblocking(true).unwrap();
        let endpoint = Endpoint::new(
            &format!("http://{}/v1", original.local_addr().unwrap()),
            "test-key",
        )
        .unwrap();
        let target_addr = target.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (headers, mut socket) = request(original);
            assert!(headers.starts_with("get /v1/models http/1.1\r\n"));
            write!(socket, "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{target_addr}/elsewhere\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        });
        let (send, result) = mpsc::channel();
        endpoint.discover(move |result| {
            let _ = send.send(result);
        });
        let err = result.recv_timeout(WAIT).unwrap().unwrap_err();
        assert_eq!(err.kind, ErrorKind::Rejected);
        assert!(err.message.contains("HTTP 307"));
        assert_eq!(
            target.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        server.join().unwrap();
    }
}
