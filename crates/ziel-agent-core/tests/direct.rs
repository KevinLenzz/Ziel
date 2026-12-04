#![cfg(not(target_family = "wasm"))]

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    ops::ControlFlow,
    thread,
    time::Duration,
};

use ziel_agent_core::{Agent, Content, Endpoint, Error, Request};

#[test]
fn direct_model_calls_return_307_and_308_without_replaying_the_post() {
    for (status, reason) in [(307, "Temporary Redirect"), (308, "Permanent Redirect")] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut socket = BufReader::new(socket);
            let mut headers = String::new();
            loop {
                let start = headers.len();
                assert_ne!(socket.read_line(&mut headers).unwrap(), 0);
                if &headers[start..] == "\r\n" {
                    break;
                }
            }
            let headers = headers.to_ascii_lowercase();
            assert!(headers.starts_with("post /v1/chat/completions http/1.1\r\n"));
            let length = headers
                .lines()
                .find_map(|line| line.strip_prefix("content-length: "))
                .unwrap()
                .parse::<usize>()
                .unwrap();
            let mut body = vec![0; length];
            socket.read_exact(&mut body).unwrap();
            assert!(String::from_utf8(body).unwrap().contains("test prompt"));
            // Close the listener after this reply. Following the redirect
            // would replace its HTTP status with a connection error.
            write!(
                socket.get_mut(),
                "HTTP/1.1 {status} {reason}\r\nLocation: /unexpected\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
        });
        let agent = Agent::new_direct(
            Endpoint {
                base_url: format!("http://{address}/v1"),
                api_key: "test-key".into(),
                model: "test-model".into(),
            },
            "",
            vec![],
        )
        .unwrap();
        let result = futures::executor::block_on(agent.run(
            Request::new(vec![Content::Text("test prompt".into())]),
            |_| ControlFlow::Continue(()),
        ));
        assert!(
            matches!(
                result,
                Err(Error::ProviderResponse { status: Some(actual), .. }) if actual == status
            ),
            "expected HTTP {status} to be terminal; got {result:?}"
        );
        server.join().unwrap();
    }
}
