use std::{
    io::Read,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
};
use ureq::{
    Agent,
    config::Config,
    http::{self, Uri, header},
    unversioned::{
        resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
        transport::{DefaultConnector, NextTimeout},
    },
};

use super::protocol::{Operation, ReadEnd, count_bytes, error, http_error};
use super::*;

// ureq-proto's TRACE wire logs include raw Authorization bytes. This is a build-time
// constraint rather than depending on the host application's runtime logger settings.
const _: () = assert!(
    log::STATIC_MAX_LEVEL as usize <= log::LevelFilter::Info as usize,
    "provider transport requires log's max_level_info feature (or stricter)",
);

#[derive(Debug)]
struct LoopbackOnly;

impl Resolver for LoopbackOnly {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let mut result = self.empty();
        for &addr in &DefaultResolver::default().resolve(uri, config, timeout)? {
            if addr.ip().is_loopback() {
                result.push(addr);
            }
        }
        if result.is_empty() {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(result)
    }
}

pub(super) fn receive(
    endpoint: &Endpoint,
    operation: Operation<'_>,
    mut consume: impl FnMut(&[u8]) -> bool,
) -> Result<ReadEnd, ProviderError> {
    let config = Config::builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .proxy(None)
        .timeout_global(Some(REQUEST_TIMEOUT))
        .build();
    let agent = if endpoint.base.scheme() == "http" {
        // Even if the OS resolves localhost to another address, no plaintext request leaves loopback.
        Agent::with_parts(config, DefaultConnector::default(), LoopbackOnly)
    } else {
        Agent::new_with_config(config)
    };
    let url = endpoint.url(operation);
    let mut request = http::Request::builder()
        .uri(url)
        .header(header::ACCEPT, operation.accept());
    if let Some(authorization) = &endpoint.authorization {
        let mut value = header::HeaderValue::from_str(authorization)
            .map_err(|_| error(ErrorKind::Rejected, "Invalid authorization header"))?;
        value.set_sensitive(true);
        request = request.header(header::AUTHORIZATION, value);
    }
    let body = match operation {
        Operation::Models => "",
        Operation::Chat(body) => {
            request = request
                .method(http::Method::POST)
                .header(header::CONTENT_TYPE, "application/json");
            body
        }
    };
    let request = request
        .body(body)
        .map_err(|_| error(ErrorKind::Rejected, "Could not build endpoint request"))?;
    let mut response = agent.run(request).map_err(|err| match err {
        ureq::Error::Timeout(_) => error(ErrorKind::Disconnected, "Endpoint request timed out"),
        _ => error(
            ErrorKind::Disconnected,
            "Could not connect to the endpoint or read its response headers",
        ),
    })?;
    let status = response.status();
    if !status.is_success() {
        let retry_after = response
            .headers()
            .get(header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok());
        return Err(http_error(status.as_u16(), retry_after));
    }
    let mut remaining = operation.response_limit();
    let mut reader = response.body_mut().as_reader();
    let mut buf = [0; READ_SIZE];
    loop {
        let read = reader.read(&mut buf).map_err(|_| {
            error(
                ErrorKind::Disconnected,
                "Endpoint response was interrupted or timed out",
            )
        })?;
        if read == 0 {
            return Ok(ReadEnd::Eof);
        }
        count_bytes(&mut remaining, read)?;
        if !consume(&buf[..read]) {
            return Ok(ReadEnd::Stopped);
        }
    }
}

// Blocking HTTP jobs may run in parallel, but bursts must not create unbounded threads.
const MAX_WORKERS: usize = 8;
static ACTIVE_WORKERS: AtomicUsize = AtomicUsize::new(0);

struct WorkerSlot;

impl WorkerSlot {
    fn reserve() -> Option<Self> {
        ACTIVE_WORKERS
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |active| {
                (active < MAX_WORKERS).then_some(active + 1)
            })
            .ok()?;
        Some(Self)
    }
}

impl Drop for WorkerSlot {
    fn drop(&mut self) {
        ACTIVE_WORKERS.fetch_sub(1, Ordering::Relaxed);
    }
}

// Hand off the job only after a successful spawn so failure can still notify the caller.
pub(super) fn start<T: Send + 'static>(
    job: T,
    run: impl FnOnce(T) + Send + 'static,
) -> Result<(), (T, ProviderError)> {
    let Some(slot) = WorkerSlot::reserve() else {
        return Err((
            job,
            error(
                ErrorKind::Transient,
                "Endpoint workers are busy; no request was sent",
            ),
        ));
    };
    let worker_error = || {
        error(
            ErrorKind::Transient,
            "Endpoint worker could not start; no request was sent",
        )
    };
    let (tx, rx) = mpsc::channel();
    if thread::Builder::new()
        .name("provider-transport".into())
        .spawn(move || {
            let _slot = slot;
            if let Ok(job) = rx.recv() {
                run(job);
            }
        })
        .is_err()
    {
        return Err((job, worker_error()));
    }
    tx.send(job).map_err(|err| (err.0, worker_error()))
}
